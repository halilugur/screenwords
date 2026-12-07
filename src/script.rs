//! Building a film from a script: `screenwords run build.js --project DIR`.
//!
//! A film that is built the same way every time — a series' episode, an
//! example — is a short program: write the lines, give them a voice, place
//! the scenes on the words. That program is JavaScript, run in the Chrome
//! this binary already has ([`crate::chrome`]) on a small host
//! (assets/stage/script.js): `await call(tool, arguments)` is any tool of
//! the tool surface, applied to the bundle, and the script reads the answer
//! and goes on (`await words()` after the voice is in, to place things on
//! the words). No Node, no server to start.

use crate::chrome::Chrome;
use crate::json::Value;
use std::path::Path;

const HOST_JS: &str = include_str!("assets/stage/script.js");

/// Runs the script at `script` on the bundle at `bundle`; `args` are the
/// script's own. `say` gets each line the script prints.
pub fn run(script: &Path, bundle: &Path, args: &[String], say: &dyn Fn(&str)) -> Result<(), String> {
    let source = std::fs::read_to_string(script).map_err(|e| format!("cannot read {}: {e}", script.display()))?;
    let beside = script.parent().unwrap_or(Path::new("."));
    let mut chrome = Chrome::open()?;
    let args_json = Value::Array(args.iter().map(|a| Value::str(a)).collect());
    chrome.evaluate(&format!(
        "window.__script = {HOST_JS}; __script.start(async () => {{ const {{ call, read, words, console }} = __script, args = {args_json};\n{source}\n}})"
    ))?;
    loop {
        let ask = chrome.evaluate("__script.next()")?;
        let ask = ask.as_str().and_then(|text| Value::parse(text).ok()).ok_or("the script stopped answering")?;
        if let Some(line) = ask.get("log").and_then(Value::as_str) {
            say(line);
            continue;
        }
        if ask.get("done").is_some() {
            return match ask.get("error").and_then(Value::as_str) {
                Some(error) => Err(error.to_string()),
                None => Ok(()),
            };
        }
        let id = ask.get("id").and_then(Value::as_i64).unwrap_or(0);
        let tool = ask.get("tool").and_then(Value::as_str).unwrap_or("");
        let arguments = ask.get("arguments").cloned().unwrap_or_else(Value::obj);
        let answer: Result<Value, String> = if tool == "@read" {
            let path = arguments.get("path").and_then(Value::as_str).unwrap_or("");
            std::fs::read_to_string(beside.join(path)).map(|text| Value::str(&text)).map_err(|e| format!("cannot read {path}: {e}"))
        } else {
            crate::server::call_on_bundle(bundle, tool, &arguments).map_err(|refused| {
                let message = refused.get("error").and_then(|e| e.get("message")).or_else(|| refused.get("message")).and_then(Value::as_str).map(str::to_string);
                format!("{tool}: {}", message.unwrap_or_else(|| refused.to_string()))
            })
        };
        let (ok, value) = match answer {
            Ok(value) => (true, value),
            Err(message) => (false, Value::str(&message)),
        };
        chrome.evaluate(&format!("__script.reply({id}, {ok}, {value})"))?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_builds_a_film_tool_by_tool() {
        if !crate::chrome::chrome_for_tests() {
            return;
        }
        let dir = crate::chrome::temp_dir("sw-script-").unwrap();
        let bundle = dir.join("film");
        crate::server::create_bundle(&bundle, true).unwrap();
        std::fs::write(dir.join("lines.json"), r#"["Bir iki üç.", "Dört beş."]"#).unwrap();
        let script = dir.join("build.js");
        std::fs::write(
            &script,
            r#"const lines = JSON.parse(await read('lines.json'));
               await call('apply_edits', { edits: [{ tool: 'author_transcript', arguments: { text: lines.join('\n'), language: 'tr' } }] });
               const said = await words();
               console.log(args[0], said.length, 'words, the last is', said[said.length - 1].text);
               await call('apply_edits', { edits: [{ tool: 'add_component', arguments: { componentId: 'titleCard', start: { wordId: said[3].id }, end: { wordId: said[4].id, edge: 'end' }, params: { title: 'Dört' } } }] });
               try { await call('no_such_tool', {}); } catch (e) { console.log('refused:', e.message.split(':')[0]); }"#,
        )
        .unwrap();
        let lines = std::sync::Mutex::new(Vec::new());
        run(&script, &bundle, &["hello".to_string()], &|line| lines.lock().unwrap().push(line.to_string())).unwrap();
        assert_eq!(*lines.lock().unwrap(), ["hello 5 words, the last is beş.", "refused: no_such_tool"]);
        let project = crate::project::load_bundle(&bundle).unwrap();
        assert_eq!(project.words().len(), 5);
        assert!(project.tracks().iter().flat_map(|t| t.components().to_vec()).any(|c| c.get("componentId").and_then(Value::as_str) == Some("titleCard")));
        // A script that throws ends the run with what it threw.
        std::fs::write(&script, "throw new Error('no voice today');").unwrap();
        assert!(run(&script, &bundle, &[], &|_| {}).unwrap_err().contains("no voice today"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
