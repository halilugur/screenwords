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

/// For tests: the script must end well. Without Chrome on this machine
/// there is nothing to run it with, and the test passes unrun.
#[cfg(test)]
pub(crate) fn must_pass(name: &str, args: &[&str]) {
    if !crate::chrome::chrome_path().exists() {
        eprintln!("skipped: no Chrome at {}", crate::chrome::chrome_path().display());
        return;
    }
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    let run = run(name, &args).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert_eq!(run.code, 0, "{name} failed:\n{}\n{}", run.out, run.err);
}
