//! Long work run in the background, the MCP Tasks way: the call that starts
//! it answers at once with a task id, the work reports how far it got, and
//! `get_task` (or the protocol's `tasks/get`) reads its state and, once it
//! is done, its result. A render no longer holds a tool call open for
//! minutes, and a client that gave up waiting can still collect it.

use crate::json::Value;
use std::sync::Mutex;
use std::time::{Duration, Instant};

enum State {
    Working,
    Completed(Value),
    Failed(String),
}

struct Task {
    id: String,
    tool: String,
    started: Instant,
    finished: Option<Instant>,
    done: u64,
    total: u64,
    state: State,
}

/// Recent tasks, newest last; the oldest finished ones drop off past `KEEP`.
static TASKS: Mutex<Vec<Task>> = Mutex::new(Vec::new());
const KEEP: usize = 20;
/// How often a client should look again while a task works.
const POLL_MS: i64 = 3000;

/// Starts `work` on its own thread and returns the new task's id. The work
/// gets a `progress(done, total)` callback.
pub fn spawn<F>(tool: &str, work: F) -> String
where
    F: FnOnce(&dyn Fn(u64, u64)) -> Result<Value, String> + Send + 'static,
{
    let id = {
        let mut tasks = TASKS.lock().unwrap();
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let id = format!("task_{:x}", (nanos as u64) ^ (tasks.len() as u64));
        tasks.push(Task { id: id.clone(), tool: tool.to_string(), started: Instant::now(), finished: None, done: 0, total: 0, state: State::Working });
        while tasks.len() > KEEP {
            match tasks.iter().position(|t| !matches!(t.state, State::Working)) {
                Some(i) => {
                    tasks.remove(i);
                }
                None => break,
            }
        }
        id
    };
    let task_id = id.clone();
    std::thread::spawn(move || {
        let report = |done: u64, total: u64| with_task(&task_id, |t| {
            t.done = done;
            t.total = total;
        });
        let outcome = work(&report);
        with_task(&task_id, |t| {
            t.finished = Some(Instant::now());
            t.state = match outcome {
                Ok(v) => State::Completed(v),
                Err(e) => State::Failed(e),
            };
        });
    });
    id
}

fn with_task(id: &str, f: impl FnOnce(&mut Task)) {
    if let Some(t) = TASKS.lock().unwrap().iter_mut().find(|t| t.id == id) {
        f(t);
    }
}

/// The id of a task of this tool that is still working, if any.
pub fn running(tool: &str) -> Option<String> {
    TASKS.lock().unwrap().iter().find(|t| t.tool == tool && matches!(t.state, State::Working)).map(|t| t.id.clone())
}

/// A task's state as the client sees it: status working | completed |
/// failed, progress, and the result or error once it is done.
pub fn get(id: &str) -> Option<Value> {
    TASKS.lock().unwrap().iter().find(|t| t.id == id).map(describe)
}

/// Like [`get`], but waits up to `wait` for the task to finish first.
pub fn wait(id: &str, wait: Duration) -> Option<Value> {
    let until = Instant::now() + wait;
    loop {
        let working = TASKS.lock().unwrap().iter().find(|t| t.id == id).map(|t| matches!(t.state, State::Working))?;
        if !working || Instant::now() >= until {
            return get(id);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Every task still kept, newest first.
pub fn list() -> Value {
    Value::Array(TASKS.lock().unwrap().iter().rev().map(describe).collect())
}

fn describe(t: &Task) -> Value {
    let mut o = Value::obj();
    o.set("taskId", Value::str(&t.id));
    o.set("tool", Value::str(&t.tool));
    let end = t.finished.unwrap_or_else(Instant::now);
    o.set("elapsedSeconds", Value::from_f64(((end - t.started).as_secs_f64() * 10.0).round() / 10.0));
    if t.total > 0 {
        let mut p = Value::obj();
        p.set("done", Value::Int(t.done as i64));
        p.set("total", Value::Int(t.total as i64));
        p.set("percent", Value::Int((t.done * 100 / t.total) as i64));
        o.set("progress", p);
    }
    match &t.state {
        State::Working => {
            o.set("status", Value::str("working"));
            o.set("pollIntervalMs", Value::Int(POLL_MS));
        }
        State::Completed(v) => {
            o.set("status", Value::str("completed"));
            o.set("result", v.clone());
        }
        State::Failed(e) => {
            o.set("status", Value::str("failed"));
            o.set("error", Value::str(e));
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_reports_progress_then_its_result_or_its_error() {
        let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
        let id = spawn("test_work", move |progress| {
            progress(30, 120);
            go_rx.recv().unwrap();
            let mut v = Value::obj();
            v.set("path", Value::str("out.mp4"));
            Ok(v)
        });
        std::thread::sleep(Duration::from_millis(100));
        let t = get(&id).unwrap();
        assert_eq!(t.get("status").and_then(Value::as_str), Some("working"));
        assert_eq!(t.get("progress").and_then(|p| p.get("percent")).and_then(Value::as_i64), Some(25));
        assert!(t.get("pollIntervalMs").is_some());
        assert_eq!(running("test_work").as_deref(), Some(id.as_str()));
        go_tx.send(()).unwrap();
        let done = wait(&id, Duration::from_secs(5)).unwrap();
        assert_eq!(done.get("status").and_then(Value::as_str), Some("completed"));
        assert_eq!(done.get("result").and_then(|r| r.get("path")).and_then(Value::as_str), Some("out.mp4"));
        assert!(running("test_work").is_none());

        let bad = spawn("test_fail", |_| Err("ffmpeg is missing".into()));
        let t = wait(&bad, Duration::from_secs(5)).unwrap();
        assert_eq!(t.get("status").and_then(Value::as_str), Some("failed"));
        assert_eq!(t.get("error").and_then(Value::as_str), Some("ffmpeg is missing"));
        assert!(get("task_nope").is_none());
    }
}
