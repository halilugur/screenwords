//! The repository's own upkeep, run from the binary: `screenwords dev …`.
//!
//! The component library is JavaScript, so what checks it and what reads
//! documentation off it is JavaScript too (tools/*.js). Those scripts run in
//! the same headless Chrome that renders the films ([`crate::chrome`]), on a
//! small host (tools/host.js) that hands them the repository's files and
//! collects what they print and write. Nothing but Chrome is needed.
//!
//!   test-draw    the drawing toolkit's math and every catalog id through
//!                the shared chain (also run by `cargo test`)
//!   param-docs   component-params.json and toolkit-api.json, read off the
//!                renderers; --check only says whether they are stale
//!   fonts        src/assets/fonts.css from the Google Fonts API
//!   golden       what the renderers draw, against tests/golden: every
//!                catalog component's painted box in both frame shapes, and
//!                the sample film's frames; --update records them anew
//!   tools        the tool surface (names and arguments) against
//!                tests/golden/tools.json; --update records it, and refuses
//!                when something was taken away under the same TOOLS_VERSION

use crate::json::Value;
use std::path::{Path, PathBuf};

/// What a script left behind.
pub struct Run {
    pub out: String,
    pub err: String,
    pub code: i64,
    /// Files it wrote, by repository-relative path. Written to disk only
    /// when the script ended well.
    pub written: Vec<(String, String)>,
}

/// The scripts by name: source file and the files and folders each reads.
const SCRIPTS: &[(&str, &str, &[&str])] = &[
    ("test-draw", "tools/test-draw.js", &["src/assets/components", "examples/cast/ada.json"]),
    ("param-docs", "tools/param-docs.js", &["src/assets/components", "src/assets/player.html", "COMPONENTS.md", "src/assets/component-params.json", "src/assets/toolkit-api.json"]),
    ("fonts", "tools/fonts.js", &[]),
];

pub fn names() -> Vec<&'static str> {
    SCRIPTS.iter().map(|s| s.0).collect()
}

/// The source tree this binary was built from, when it is still there.
fn root() -> Result<PathBuf, String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if root.join("tools/host.js").exists() {
        Ok(root.to_path_buf())
    } else {
        Err(format!("the source tree is not at {}: `dev` runs from a checkout of the repository", root.display()))
    }
}

/// Runs the script `name` with `args` in headless Chrome.
pub fn run(name: &str, args: &[String]) -> Result<Run, String> {
    let Some((_, source, reads)) = SCRIPTS.iter().find(|s| s.0 == name) else {
        return Err(format!("no such script: {name} (there are: {})", names().join(", ")));
    };
    let root = root()?;
    let text = |path: &str| std::fs::read_to_string(root.join(path)).map_err(|e| format!("cannot read {path}: {e}"));
    let mut files = Value::obj();
    for path in *reads {
        let full = root.join(path);
        if full.is_dir() {
            let mut inside: Vec<String> = std::fs::read_dir(&full).map_err(|e| format!("cannot read {path}: {e}"))?.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
            inside.sort();
            for file in inside {
                let path = format!("{path}/{file}");
                files.set(&path, Value::str(&text(&path)?));
            }
        } else if full.exists() {
            files.set(path, Value::str(&text(path)?));
        }
    }
    let args_json = Value::Array(args.iter().map(|a| Value::str(a)).collect());
    let expression = format!(
        "(async () => {{ const __files = {files}, __args = {args_json};\n{host}\nlet __code = 0;\ntry {{ await (async () => {{\n{script}\n}})(); }} catch (e) {{ if (e instanceof __Exit) __code = e.code; else {{ __code = 1; __err.push(String(e && e.stack || e)); }} }}\nreturn JSON.stringify({{ out: __out, err: __err, code: __code, written: __written }}); }})()",
        host = text("tools/host.js")?,
        script = text(source)?,
    );
    let mut chrome = crate::chrome::Chrome::open()?;
    let report = chrome.evaluate(&expression)?;
    let report = report.as_str().and_then(|r| Value::parse(r).ok()).ok_or("the script reported nothing")?;
    let lines = |key: &str| report.get(key).and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_str).collect::<Vec<_>>().join("\n");
    let run = Run {
        out: lines("out"),
        err: lines("err"),
        code: report.get("code").and_then(Value::as_i64).unwrap_or(1),
        written: report.get("written").and_then(Value::as_object).unwrap_or(&[]).iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect(),
    };
    if run.code == 0 {
        for (path, text) in &run.written {
            if path.contains("..") || Path::new(path).is_absolute() {
                return Err(format!("{name} tried to write outside the repository: {path}"));
            }
            std::fs::write(root.join(path), text).map_err(|e| format!("cannot write {path}: {e}"))?;
        }
    }
    Ok(run)
}

/// Params most components show something with.
const TYPICAL_PARAMS: &str = r#"{"text": "Hello world again", "title": "Title", "subtitle": "Sub", "value": 42, "label": "L", "items": [{"label": "a", "value": 3}, {"label": "b", "value": 7}]}"#;
/// How far a box's edge may move (0-1 of the frame) before it counts as changed.
const BOX_SLACK: f64 = 0.015;
/// A frame's look has changed when more than this share of its cells differ
/// by more than [`LOOK_STEP`] levels of brightness.
const LOOK_SHARE: f64 = 0.04;
const LOOK_STEP: f64 = 24.0;

fn box_list(b: Option<&Value>) -> Value {
    match b.filter(|b| !b.is_null()) {
        Some(b) => Value::Array(["x", "y", "w", "h"].iter().map(|k| Value::from_f64(b.get(k).and_then(Value::as_f64).unwrap_or(0.0))).collect()),
        None => Value::Null,
    }
}

/// Every catalog component alone on a frame of this shape, one a second,
/// with [`TYPICAL_PARAMS`]: {componentId: [x, y, w, h] | null}.
fn catalog_boxes(vertical: bool, dir: &Path) -> Result<Value, String> {
    use crate::edits::{Document, EditOp};
    let ids = crate::catalog::all_ids();
    let mut doc = Document::new(crate::server::blank_project("catalog", vertical));
    let mut placed: Vec<&str> = Vec::new();
    for id in &ids {
        let mut args = Value::obj();
        args.set("componentId", Value::str(id));
        args.set("start", Value::from_f64(placed.len() as f64));
        args.set("end", Value::from_f64(placed.len() as f64 + 1.0));
        args.set("params", Value::parse(TYPICAL_PARAMS).expect("valid JSON"));
        // An id that cannot be placed bare (it needs content of its own) is left out.
        if doc.apply_edits(None, None, &[EditOp::new("add_component", args)]).is_ok() {
            placed.push(id);
        }
    }
    let page = dir.join("catalog.html");
    std::fs::write(&page, crate::render::render_html(doc.project())).map_err(|e| format!("cannot write {}: {e}", page.display()))?;
    let times: Vec<f64> = (0..placed.len()).map(|i| i as f64 + 0.6).collect();
    let rows = crate::preview::measure_boxes(&page, &times)?;
    let mut out = Value::obj();
    for (id, row) in placed.iter().zip(&rows) {
        let own = row.as_array().and_then(|list| list.iter().find(|c| c.get("componentId").and_then(Value::as_str) == Some(id)));
        if let Some(error) = own.and_then(|c| c.get("error")).and_then(Value::as_str) {
            return Err(format!("{id} threw while drawing: {error}"));
        }
        out.set(id, box_list(own.and_then(|c| c.get("box"))));
    }
    Ok(out)
}

/// The sample film's frames: [{time, look, boxes: {id: [x, y, w, h] | null}}].
fn film_frames(root: &Path, name: &str, dir: &Path) -> Result<Value, String> {
    let base = root.join("examples").join(name);
    let project = crate::project::load_bundle(&base)?;
    let data = crate::render::render_data_in(&project, Some(&base));
    let page = dir.join(format!("{name}.html"));
    std::fs::write(&page, crate::render::render_html_in(&project, Some(&base))).map_err(|e| format!("cannot write {}: {e}", page.display()))?;
    let report = crate::preview::measure_frames(&page, &dir.join(name), "golden", 0.25, &crate::preview::auto_times(&data, 10), false)?;
    let frames = report.get("frames").and_then(Value::as_array).unwrap_or(&[]).iter().map(|frame| {
        let mut boxes = Value::obj();
        for c in frame.get("components").and_then(Value::as_array).unwrap_or(&[]) {
            boxes.set(c.get("id").and_then(Value::as_str).unwrap_or("?"), box_list(c.get("settled").or(c.get("box"))));
        }
        let mut f = Value::obj();
        f.set("time", frame.get("time").cloned().unwrap_or(Value::Null));
        f.set("look", frame.get("look").cloned().unwrap_or(Value::Null));
        f.set("boxes", boxes);
        f
    });
    Ok(Value::Array(frames.collect()))
}

fn boxes_differ(was: &Value, is: &Value) -> bool {
    match (was.as_array(), is.as_array()) {
        (Some(a), Some(b)) => a.len() != b.len() || a.iter().zip(b).any(|(x, y)| (x.as_f64().unwrap_or(0.0) - y.as_f64().unwrap_or(0.0)).abs() > BOX_SLACK),
        (None, None) => false,
        _ => true,
    }
}

/// What changed between two {name: box} maps, each line starting with `what`.
fn box_changes(what: &str, was: &Value, is: &Value, out: &mut Vec<String>) {
    let (was, is) = (was.as_object().unwrap_or(&[]), is.as_object().unwrap_or(&[]));
    for (name, old) in was {
        match is.iter().find(|(n, _)| n == name) {
            None => out.push(format!("{what} {name}: no longer drawn")),
            Some((_, new)) if boxes_differ(old, new) => out.push(format!("{what} {name}: painted {old}, now {new}")),
            _ => {}
        }
    }
    for (name, _) in is {
        if !was.iter().any(|(n, _)| n == name) {
            out.push(format!("{what} {name}: new, not in the record"));
        }
    }
}

/// The films in tests/golden/films.json: canvas components on word anchors
/// (hello) and HTML scenes with elements that come in on their words (scenes).
const GOLDEN_FILMS: &[&str] = &["hello", "scenes"];

/// Draws the catalog and the sample films and compares them with the record
/// in tests/golden (`update` writes the record instead). Returns what
/// changed, one line each; nothing when all is as recorded.
pub fn golden(update: bool) -> Result<Vec<String>, String> {
    let root = root()?;
    let dir = crate::chrome::temp_dir("sw-golden-")?;
    let drawn = (|| -> Result<(Value, Value), String> {
        let mut catalog = Value::obj();
        catalog.set("9:16", catalog_boxes(true, &dir)?);
        catalog.set("16:9", catalog_boxes(false, &dir)?);
        let mut films = Value::obj();
        for name in GOLDEN_FILMS {
            films.set(name, film_frames(&root, name, &dir)?);
        }
        Ok((catalog, films))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    let (catalog, films) = drawn?;
    let folder = root.join("tests/golden");
    // One entry a line, so a change to one component is one line of the diff.
    let lines = |v: &Value| -> String {
        let groups = v.as_object().unwrap_or(&[]).iter().map(|(group, entries)| {
            let rows: Vec<String> = match entries {
                Value::Array(list) => list.iter().map(|e| format!("  {e}")).collect(),
                other => other.as_object().unwrap_or(&[]).iter().map(|(k, e)| format!("  {}: {e}", Value::str(k))).collect(),
            };
            let (open, close) = if matches!(entries, Value::Array(_)) { ('[', ']') } else { ('{', '}') };
            format!("{}: {open}\n{}\n{close}", Value::str(group), rows.join(",\n"))
        });
        format!("{{\n{}\n}}\n", groups.collect::<Vec<_>>().join(",\n"))
    };
    if update {
        std::fs::create_dir_all(&folder).map_err(|e| format!("cannot create {}: {e}", folder.display()))?;
        for (file, value) in [("catalog.json", &catalog), ("films.json", &films)] {
            std::fs::write(folder.join(file), lines(value)).map_err(|e| format!("cannot write {file}: {e}"))?;
        }
        return Ok(Vec::new());
    }
    let record = |file: &str| -> Result<Value, String> {
        let text = std::fs::read_to_string(folder.join(file)).map_err(|e| format!("no record at tests/golden/{file} ({e}): run `screenwords dev golden --update`"))?;
        Value::parse(&text).map_err(|e| format!("tests/golden/{file}: {e}"))
    };
    let mut changes = Vec::new();
    let was = record("catalog.json")?;
    for shape in ["9:16", "16:9"] {
        box_changes(shape, was.get(shape).unwrap_or(&Value::Null), catalog.get(shape).unwrap_or(&Value::Null), &mut changes);
    }
    let was = record("films.json")?;
    for name in GOLDEN_FILMS {
        let (old, new) = (was.get(name).and_then(Value::as_array).unwrap_or(&[]), films.get(name).and_then(Value::as_array).unwrap_or(&[]));
        if old.len() != new.len() {
            changes.push(format!("{name}: {} moments recorded, {} now (the film's timeline changed)", old.len(), new.len()));
            continue;
        }
        for (a, b) in old.iter().zip(new) {
            let at = format!("{name} at {} s", b.get("time").and_then(Value::as_f64).unwrap_or(0.0));
            box_changes(&at, a.get("boxes").unwrap_or(&Value::Null), b.get("boxes").unwrap_or(&Value::Null), &mut changes);
            let cells = |f: &Value| -> Vec<f64> { f.get("look").and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_f64).collect() };
            let (x, y) = (cells(a), cells(b));
            let moved = x.iter().zip(&y).filter(|(p, q)| (*p - *q).abs() > LOOK_STEP).count();
            if x.len() != y.len() || moved as f64 > x.len() as f64 * LOOK_SHARE {
                changes.push(format!("{at}: the picture changed ({moved} of {} cells)", x.len()));
            }
        }
    }
    Ok(changes)
}

/// The tool surface against its record (tests/golden/tools.json). Ok(None)
/// when they agree; Ok(Some(why)) when they do not. `update` writes the
/// record instead — unless a tool or an argument is gone and TOOLS_VERSION
/// is still the recorded one: callers written for that number would break
/// without being told.
pub fn tools(update: bool) -> Result<Option<String>, String> {
    let path = root()?.join("tests/golden/tools.json");
    let now = crate::server::tool_surface();
    let recorded = std::fs::read_to_string(&path).ok().and_then(|text| Value::parse(&text).ok());
    let version = |v: &Value| v.get("toolsVersion").and_then(Value::as_i64).unwrap_or(0);
    let losses = recorded.as_ref().map(|was| crate::server::surface_losses(was, &now)).unwrap_or_default();
    let unannounced = recorded.as_ref().is_some_and(|was| !losses.is_empty() && version(was) == version(&now));
    if unannounced {
        return Ok(Some(format!("{} gone from the tool surface with TOOLS_VERSION still {}: callers written for it would break. Bring it back, or raise TOOLS_VERSION in src/server.rs and record with `screenwords dev tools --update`", losses.join(", "), version(&now))));
    }
    if update {
        // One tool a line, so a change is one line of the diff.
        let rows: Vec<String> = now.get("tools").and_then(Value::as_object).unwrap_or(&[]).iter().map(|(name, args)| format!("  {}: {args}", Value::str(name))).collect();
        let text = format!("{{\n\"toolsVersion\": {},\n\"tools\": {{\n{}\n}},\n\"edits\": {}\n}}\n", version(&now), rows.join(",\n"), now.get("edits").unwrap_or(&Value::Null));
        std::fs::create_dir_all(path.parent().expect("a folder")).and_then(|_| std::fs::write(&path, text)).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
        return Ok(None);
    }
    match recorded {
        Some(was) if was == now => Ok(None),
        Some(_) => Ok(Some("the tool surface changed (a tool or an argument was added, or TOOLS_VERSION raised): record it with `screenwords dev tools --update`".into())),
        None => Ok(Some("no record at tests/golden/tools.json: run `screenwords dev tools --update`".into())),
    }
}

/// For tests: the script must end well. Without Chrome on this machine
/// there is nothing to run it with, and the test passes unrun.
#[cfg(test)]
pub(crate) fn must_pass(name: &str, args: &[&str]) {
    if !crate::chrome::chrome_for_tests() {
        return;
    }
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let run = run(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(run.code, 0, "{name} failed:\n{}\n{}", run.out, run.err);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_component_and_the_sample_film_draw_as_recorded() {
        // tests/golden holds the painted box of every catalog component in
        // both frame shapes and the sample film's frames. A renderer that
        // now draws elsewhere, or nothing, fails here; a change that is
        // meant is recorded with `screenwords dev golden --update`. The
        // record was made on macOS: type sits a pixel or two differently
        // under another system's rasterizer, so it is compared there only.
        if !cfg!(target_os = "macos") || !crate::chrome::chrome_for_tests() {
            return;
        }
        let changes = golden(false).unwrap();
        assert!(changes.is_empty(), "{} change(s):\n{}", changes.len(), changes.join("\n"));
    }

    #[test]
    fn the_tool_surface_is_as_recorded() {
        assert_eq!(tools(false).unwrap(), None);
    }

    #[test]
    fn a_tool_or_an_argument_taken_away_is_a_loss_and_an_added_one_is_not() {
        let was = Value::parse(r#"{"toolsVersion": 1, "tools": {"a": ["x", "y"], "b": []}}"#).unwrap();
        let is = Value::parse(r#"{"toolsVersion": 1, "tools": {"a": ["x", "z"], "c": ["n"]}}"#).unwrap();
        assert_eq!(crate::server::surface_losses(&was, &is), vec!["a's argument y", "the tool b"]);
        let edits = |list: &str| Value::parse(&format!(r#"{{"tools": {{}}, "edits": {list}}}"#)).unwrap();
        assert_eq!(crate::server::surface_losses(&edits(r#"["cut_range", "set_theme"]"#), &edits(r#"["set_theme", "new_one"]"#)), vec!["the edit cut_range"]);
        assert!(crate::server::surface_losses(&is, &Value::parse(r#"{"tools": {"a": ["x", "z", "more"], "c": ["n"], "d": []}}"#).unwrap()).is_empty());
    }

    #[test]
    fn a_moved_box_and_a_missing_component_are_changes() {
        let was = Value::parse(r#"{"a": [0.1, 0.1, 0.5, 0.2], "b": null, "c": [0, 0, 1, 1]}"#).unwrap();
        let is = Value::parse(r#"{"a": [0.11, 0.1, 0.5, 0.2], "b": [0, 0, 0.1, 0.1], "d": null}"#).unwrap();
        let mut changes = Vec::new();
        box_changes("9:16", &was, &is, &mut changes);
        assert_eq!(changes.len(), 3, "{changes:?}");
        assert!(changes[0].starts_with("9:16 b: painted null") && changes[1] == "9:16 c: no longer drawn" && changes[2] == "9:16 d: new, not in the record", "{changes:?}");
        let moved = Value::parse(r#"{"a": [0.13, 0.1, 0.5, 0.2]}"#).unwrap();
        changes.clear();
        box_changes("9:16", &Value::parse(r#"{"a": [0.1, 0.1, 0.5, 0.2]}"#).unwrap(), &moved, &mut changes);
        assert_eq!(changes.len(), 1, "3 % of the frame is a move");
    }
}
