//! The stdio MCP proxy: newline-delimited JSON-RPC 2.0 on stdin/stdout,
//! forwarded to a running editor's Streamable-HTTP endpoint under the
//! proxy's own single session.
//!
//! The client is never kept waiting for the editor: `initialize`, `ping` and
//! `tools/list` are answered at once from the same tables the editor serves
//! (one binary, one tool list), so an agent session started before the
//! editor still connects and sees every tool. A tool call needs the editor:
//! the proxy connects then — launching `screenwords app <project>` itself
//! when `SCREENWORDS_PROJECT` names one and nothing answers — and an editor
//! restarted mid-session (its old session id gone) is re-joined once.

use crate::json::Value;
use crate::mcp::Client;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;

pub struct ProxyOptions {
    /// May the proxy launch the editor (`project` must be set too)?
    pub launch_app: bool,
    /// The project to open when the proxy launches the editor.
    pub project: Option<PathBuf>,
    /// How long a tool call waits for the editor (launched or not).
    pub launch_timeout: Duration,
    pub poll_interval: Duration,
    pub client_name: String,
}

impl Default for ProxyOptions {
    fn default() -> Self {
        ProxyOptions {
            launch_app: true,
            project: None,
            launch_timeout: Duration::from_secs(20),
            poll_interval: Duration::from_millis(250),
            client_name: "screenwords-mcp".into(),
        }
    }
}

/// The upstream session and whether the proxy already launched an editor.
struct Upstream {
    client: Client,
    joined: bool,
    launched: bool,
}

/// Reads JSON-RPC lines from `input`, writes responses to `output`.
/// Returns the process exit code.
pub fn run<R: BufRead, W: Write>(
    client: Client,
    options: &ProxyOptions,
    input: R,
    mut output: W,
    stderr: &mut dyn std::io::Write,
) -> i32 {
    let mut up = Upstream { client, joined: false, launched: false };
    // Join a running editor straight away (quietly; a missing one is fine).
    let _ = join(&mut up, options, stderr, Duration::ZERO, false);

    for line in input.lines() {
        let Ok(line) = line else {
            break; // EOF: the client closed the pipe
        };
        if line.trim().is_empty() {
            continue;
        }
        let Ok(msg) = Value::parse(&line) else {
            let _ = writeln!(stderr, "screenwords-mcp: stdin: not JSON: {}", truncate(&line, 120));
            continue;
        };
        let Some(method) = msg.get("method").and_then(Value::as_str).map(str::to_string) else {
            continue; // a response to nothing we asked; drop it
        };
        let params = msg.get("params").cloned();
        let id = msg.get("id").cloned();
        let Some(id) = id else {
            // Notification: forward when an editor is joined, else drop.
            if up.joined {
                let _ = up.client.notify(&method);
            }
            continue;
        };
        let reply = match method.as_str() {
            "initialize" => Ok(crate::server::initialize_result()),
            "ping" => Ok(Value::obj()),
            "tools/list" => Ok(crate::server::tools_list_result()),
            _ => forward(&mut up, options, stderr, &method, params),
        };
        let mut r = Value::obj();
        r.set("jsonrpc", Value::str("2.0"));
        r.set("id", id);
        match reply {
            Ok(result) => r.set("result", result),
            Err(message) => {
                let mut err = Value::obj();
                err.set("code", Value::Int(-32000));
                err.set("message", Value::str(&message));
                r.set("error", err);
            }
        }
        let _ = writeln!(output, "{r}");
        let _ = output.flush();
    }
    0
}

/// One request to the editor: joins it first (launching it when allowed),
/// and re-joins once when the editor was restarted under us.
fn forward(up: &mut Upstream, options: &ProxyOptions, stderr: &mut dyn std::io::Write, method: &str, params: Option<Value>) -> Result<Value, String> {
    join(up, options, stderr, options.launch_timeout, true)?;
    match up.client.request(method, params.clone()) {
        Ok(result) => Ok(result),
        Err(first) => {
            // A restarted editor no longer knows our session: join again.
            up.joined = false;
            if join(up, options, stderr, options.launch_timeout, true).is_err() {
                return Err(first.0);
            }
            up.client.request(method, params).map_err(|e| e.0)
        }
    }
}

fn port_open(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(400)).is_ok()
}

/// Makes sure an editor answers and our session is open in it. Waits up to
/// `wait`; with `may_launch`, starts `screenwords app <project>` (same token
/// and port, from this process's environment) once when nothing answers.
fn join(up: &mut Upstream, options: &ProxyOptions, stderr: &mut dyn std::io::Write, wait: Duration, may_launch: bool) -> Result<(), String> {
    if up.joined {
        return Ok(());
    }
    let port = up.client.port();
    let start = std::time::Instant::now();
    loop {
        if port_open(port) {
            let mut last = String::new();
            // A freshly launched editor may take a moment past its port.
            while start.elapsed() <= wait.max(Duration::from_millis(500)) {
                match up.client.initialize(&options.client_name) {
                    Ok(_) => {
                        up.joined = true;
                        return Ok(());
                    }
                    Err(e) => last = e.0,
                }
                std::thread::sleep(options.poll_interval);
            }
            return Err(format!("the editor on port {port} did not accept the session: {last}"));
        }
        if may_launch && options.launch_app && !up.launched {
            if let Some(project) = &options.project {
                up.launched = true;
                match launch_editor(project, port) {
                    Ok(()) => {
                        let _ = writeln!(stderr, "screenwords-mcp: started the editor for {} on port {port}", project.display());
                    }
                    Err(e) => {
                        let _ = writeln!(stderr, "screenwords-mcp: could not start the editor: {e}");
                    }
                }
            }
        }
        if start.elapsed() >= wait {
            return Err(match &options.project {
                Some(p) if options.launch_app => format!(
                    "no editor answered on port {port} within {} s (tried `screenwords app {}`)",
                    wait.as_secs(),
                    p.display()
                ),
                _ => format!(
                    "the editor is not running on port {port}: start it with `screenwords app <project>` (or set SCREENWORDS_PROJECT so the MCP server starts it)"
                ),
            });
        }
        std::thread::sleep(options.poll_interval);
    }
}

/// `screenwords app <project> --port <port>`, detached, with this process's
/// environment (so SCREENWORDS_MCP_TOKEN — the client's token — carries over).
fn launch_editor(project: &std::path::Path, port: u16) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| format!("own path: {e}"))?;
    let log = std::env::temp_dir().join(format!("screenwords-app-{port}.log"));
    let out = std::fs::File::create(&log).map_err(|e| format!("log {}: {e}", log.display()))?;
    let err = out.try_clone().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .arg("app")
        .arg(project)
        .args(["--port", &port.to_string()])
        .stdin(std::process::Stdio::null())
        .stdout(out)
        .stderr(err)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        let mut end = max;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        format!("{}…", &s[..end])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free_port() -> u16 {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    }

    #[test]
    fn a_client_connects_and_lists_tools_while_no_editor_runs() {
        // The session that started before the editor used to wait 30 s for
        // it and time out; now initialize and tools/list answer at once and
        // a tool call says how to start the editor.
        let port = free_port();
        let client = Client::new(&format!("http://127.0.0.1:{port}/mcp"), "0123456789abcdef0123").unwrap();
        let options = ProxyOptions { launch_timeout: Duration::from_millis(600), ..ProxyOptions::default() };
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#, "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, "\n",
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#, "\n",
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"get_project","arguments":{}}}"#, "\n",
        );
        let mut out = Vec::new();
        let mut err = Vec::new();
        let t0 = std::time::Instant::now();
        let code = run(client, &options, input.as_bytes(), &mut out, &mut err);
        assert_eq!(code, 0);
        assert!(t0.elapsed() < Duration::from_secs(5), "took {:?}", t0.elapsed());
        let lines: Vec<Value> = String::from_utf8(out).unwrap().lines().map(|l| Value::parse(l).unwrap()).collect();
        assert_eq!(lines.len(), 3, "one reply per request, none for the notification");
        let init = lines[0].get("result").unwrap();
        assert_eq!(init.get("serverInfo").and_then(|i| i.get("name")).and_then(Value::as_str), Some("screenwords"));
        assert!(init.get("capabilities").and_then(|c| c.get("tools")).is_some(), "tools capability declared");
        let tools = lines[1].get("result").and_then(|r| r.get("tools")).and_then(Value::as_array).unwrap();
        for name in ["get_project", "import_audio", "align_transcript", "render_video"] {
            assert!(tools.iter().any(|t| t.get("name").and_then(Value::as_str) == Some(name)), "missing {name}");
        }
        let msg = lines[2].get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap();
        assert!(msg.contains("screenwords app"), "{msg}");
    }

    #[test]
    fn truncate_keeps_whole_characters() {
        assert_eq!(truncate("çğıöşü", 3), "ç…");
    }
}
