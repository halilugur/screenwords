//! The `screenwords` CLI: offline linting, project inspection and anchor math,
//! plus the MCP stdio proxy / direct tool call against the running app.

use screenwords::edits::{Document, EditOp};
use screenwords::swanim;
use screenwords::json::Value;
use screenwords::mcp::{config_from_env, Client};
use screenwords::project::Project;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
screenwords — the engine contracts of the Screenwords macOS video editor, in Rust

Usage:
  screenwords validate <package>... [--json] [--strict] [--quiet]
      Lint .swanim animation packages (folders, .swanim.zip, or a folder of
      packages). Exit 0 = ok, 1 = errors, 2 = unreadable input.
  screenwords project <path> [info|tracks|words|components|audio]
      Read a .screenwords bundle (or a bare project.json). Default: info.
  screenwords anchor <project> <wordId> [--edge start|end] [--offset-ms N]
      Resolve a word anchor to absolute seconds.
  screenwords cut <project> <start> <end> [--label L] [--if-revision N]
                 [--out DIR]
      Apply a ripple cut_range to the document model and write the result
      (project.json + revision.json) to DIR; prints the diff summary. Without
      --out the plan is only printed (dry run).
  screenwords serve <project|--blank> [--port N] [--host ADDR] [--format 9:16|16:9]
      Host the MCP server (the app's role) on 127.0.0.1; prints the
      ready.json first line with port / project / token / url.
  screenwords app <project> [--port N] [--host ADDR]
      One process, one document: the web UI AND the MCP server on the same
      port, every committed change autosaved to <project>/ (project.json +
      revision.json). This is the Rust alternative's editor.
      serve and app draw a new token on every start unless
      SCREENWORDS_MCP_TOKEN (16-128 of A-Z a-z 0-9 - _) is set for them.
  screenwords ui <project> [--port N] [--host ADDR]
      The web editor UI on 127.0.0.1: overview, timeline, transcript, find,
      chapters, subtitles, dry-run cut.
  screenwords render <project> [--out FILE.html]
      Render the project to a self-contained animated HTML file (kinetic
      words on word timings, title cards, counters, punch-ins, chapters).
  screenwords render <project | player.html> --out FILE.mp4 [--fps N]
                 [--max-frames N] [--loudness LUFS [--true-peak -1]]
      Render the film to MP4: headless Chrome draws every frame at i/fps
      (the same frames on every run) and encodes picture (H.264, else VP9)
      and sound (AAC, else Opus); the file is written here. A project
      renders at its own fps and loudness setting unless told otherwise.
      The last line printed is `report {…}`: what the file holds, the
      sound measured after encoding. Needs only Chrome (CHROME_PATH;
      CHROME_FLAGS adds flags, e.g. --no-sandbox in a container).
  screenwords check <project> [--json]
      One verdict on the whole film before it is rendered: looks at a moment
      every second and measures the sound. Prints the problems (faults no
      viewer should meet) and the warnings (judgements to make); exits 0
      when there is no problem, 1 otherwise. --json prints check_film's
      result instead. Needs Chrome.
  screenwords transcript <project> [--start S] [--end S] [--segment ID]
      get_transcript over the document.
  screenwords find <project> <query> | --kind number|filler|pause
      find_in_transcript: phrase search or the kind sweeps.
  screenwords chapters <project>
      list_chapters with the YouTube description and issues.
  screenwords srt <project> [--format srt|vtt] [--max-chars N] [--out FILE]
      export_subtitles of the edited transcript.
  screenwords check-voice <audio>... (--text T | --text-file F) [--language tr]
                 [--model base] [--say-as FILE.json] [--heard-out FILE.json]
      Hear a recording with Whisper (run here; the model is fetched on its
      first use) and compare it to the text it reads:
      prints JSON {seconds, wordsPerSecond, pitchSpread (semitones: flat near
      2, lively above 3), coverage, largeDifferences, differenceCount,
      differences [{index, written, said?, heard, agreement, distance}]}, the
      words heard otherwise than written. Several recordings of the same text
      print {best, takes}: the take with the fewest large differences (more
      than two letters, digits aside), then a natural pace (1.9-2.9 words a
      second), then the liveliest pitch.
      --say-as holds {written: reading} for words read otherwise on purpose.
      --model is a Whisper model (tiny, base, small, medium, large-v3-turbo)
      or tinyasr: smaller, faster and closer to the words in Turkish, run by
      the separate program tinyasr-hear (SCREENWORDS_TINYASR names it when
      it is not on the PATH).
      --heard-out writes what was heard in the take to use, as
      [{text, start, end}]: import_audio {heard: FILE} times the words from
      it, so the recording is recognized once.
  screenwords mcp
      The stdio MCP proxy (the screenwords-mcp helper's role). Env:
      SCREENWORDS_MCP_TOKEN (required), SCREENWORDS_MCP_PORT (default 47823),
      SCREENWORDS_MCP_URL.
  screenwords call [--project DIR [--create] [--format=16:9]] <tool> [json | @file.json]
      Call one MCP tool and print the JSON result: on the running app, or with
      --project on a bundle directly (loaded, changed, written back;
      render_video waits for the MP4; an editor that has the bundle open
      takes the change). --create makes a blank bundle when there is none. A string value that reads @file:PATH in the arguments is replaced by
      that file's text (relative to the arguments file, else to the current
      folder), so a scene's HTML and CSS can live in files of their own.
  screenwords dev test-draw | param-docs [--check] | fonts | golden [--update]
                 | tools [--update]
      The repository's own upkeep, from a checkout: the component library's
      checks, the param and toolkit documents read off the renderers, the
      embedded fonts, and golden: what every component and the sample film
      draw, against the record in tests/golden; tools: the tool surface
      against its record. Runs in headless Chrome.
  screenwords run <script.js> --project DIR [--new] [--format=16:9] [args...]
      Build a film from a script: JavaScript run in the binary's own Chrome,
      where `await call(tool, arguments)` is any tool applied to the bundle,
      `await words()` the film's words [{id, start, end, text, speaker?}], `await
      read(path)` a file beside the script, `args` what follows here, and
      console.log prints. --new starts from a blank project even when one
      is there (9:16 unless --format=16:9); without it a missing bundle is
      made and an existing one built on.
  screenwords setup [--whisper MODEL]... [--tinyasr LANGUAGE]... [--tts MODEL]...
      Fetch now what would otherwise be fetched on first use, so no render,
      alignment or narration waits for a download: the pinned Chrome (about
      200 MB), for each --whisper (tiny, base, small, medium, large-v3-turbo) that
      Whisper model, for each --tinyasr (tr, en…) that language's tinyasr
      model, and for each --tts (en, tr, s3, align) that voice model.
      Everything lands in ~/.screenwords (SCREENWORDS_HOME), voice models in
      ./tts-models when that folder is there.
  screenwords tools
      The tool surface as JSON: {toolsVersion, tools: {name: [arguments]},
      edits: [the tools apply_edits takes]}.
      toolsVersion goes up only when a tool or an argument is taken away or
      changes its meaning; a caller written for one number works with every
      binary that says it. SCREENWORDS_TOOLS=N in the environment makes any
      command stop at once when this binary's number is not N.
  screenwords --help | --version
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // A caller written for one tool surface stops here, with the reason,
    // rather than somewhere inside a tool that has changed.
    if let Some(wanted) = std::env::var("SCREENWORDS_TOOLS").ok().filter(|w| !w.is_empty()) {
        if wanted.trim().parse::<i64>().ok() != Some(screenwords::server::TOOLS_VERSION) {
            eprintln!("screenwords: SCREENWORDS_TOOLS asks for tools {wanted}; this binary has tools {} (screenwords tools lists them)", screenwords::server::TOOLS_VERSION);
            return ExitCode::from(3);
        }
    }
    match run(args) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("screenwords: {message}");
            eprintln!("Run `screenwords --help` for usage.");
            ExitCode::from(2)
        }
    }
}

fn run(args: Vec<String>) -> Result<ExitCode, String> {
    let Some(command) = args.first() else {
        print!("{USAGE}");
        return Ok(ExitCode::from(2));
    };
    match command.as_str() {
        "--help" | "-h" | "help" => {
            print!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        "--version" | "-V" => {
            println!("screenwords {} (tools {})", screenwords::VERSION, screenwords::server::TOOLS_VERSION);
            Ok(ExitCode::SUCCESS)
        }
        "validate" => cmd_validate(&args[1..]),
        "project" => cmd_project(&args[1..]),
        "anchor" => cmd_anchor(&args[1..]),
        "cut" => cmd_cut(&args[1..]),
        "serve" => cmd_serve(&args[1..]),
        "ui" => cmd_ui(&args[1..]),
        "app" => cmd_app(&args[1..]),
        "render" => cmd_render(&args[1..]),
        "transcript" => cmd_transcript(&args[1..]),
        "find" => cmd_find(&args[1..]),
        "chapters" => cmd_chapters(&args[1..]),
        "srt" => cmd_srt(&args[1..]),
        "tts" => cmd_tts(&args[1..]),
        "check-voice" => cmd_check_voice(&args[1..]),
        "tools" => {
            println!("{}", screenwords::server::tool_surface().to_string_pretty(false));
            Ok(ExitCode::SUCCESS)
        }
        "check" => cmd_check(&args[1..]),
        "run" => cmd_run(&args[1..]),
        "setup" => cmd_setup(&args[1..]),
        "dev" => cmd_dev(&args[1..]),
        "mcp" => cmd_mcp(),
        "call" => cmd_call(&args[1..]),
        other => Err(format!("unknown command '{other}'")),
    }
}

// --- check-voice ------------------------------------------------------------------------

/// A take is unusable past a difference this large: a missing, extra or
/// plainly different word. Smaller ones are mostly the recogniser's.
const LARGE_DIFFERENCE: usize = 2;

/// The pace a narration should read at, in words a second.
const NATURAL_PACE: std::ops::RangeInclusive<f64> = 1.9..=2.9;

fn cmd_check_voice(args: &[String]) -> Result<ExitCode, String> {
    let takes: Vec<&String> = args.iter().take_while(|a| !a.starts_with("--")).collect();
    if takes.is_empty() {
        return Err("check-voice needs an audio file".into());
    }
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let text = match (opt("--text"), opt("--text-file")) {
        (Some(t), _) => t,
        (None, Some(f)) => std::fs::read_to_string(&f).map_err(|e| format!("cannot read {f}: {e}"))?,
        (None, None) => return Err("check-voice needs --text or --text-file".into()),
    };
    let say_as: Vec<(String, String)> = match opt("--say-as") {
        Some(f) => {
            let v = Value::parse(&std::fs::read_to_string(&f).map_err(|e| format!("cannot read {f}: {e}"))?).map_err(|e| format!("{f}: {e}"))?;
            v.as_object().ok_or(format!("{f}: expected {{written: reading}}"))?.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect()
        }
        None => Vec::new(),
    };
    let language = opt("--language").unwrap_or_else(|| "tr".into());
    let model = opt("--model").unwrap_or_else(|| "base".into());
    let script: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    // (large differences, off the natural pace, -pitch spread): smallest is best.
    let mut ranked: Vec<((usize, bool, f64), Value, Vec<screenwords::align::Heard>)> = Vec::new();
    for audio in &takes {
        let heard = screenwords::whisper::hear(Path::new(audio), &language, &model)?;
        let (_, stats, differences) = screenwords::align::check(&script, &say_as, &heard);
        let (samples, rate) = screenwords::server::audio_samples(Path::new(audio))?;
        let seconds = screenwords::audio::speaking_seconds(&samples, rate);
        let pace = script.len() as f64 / seconds.max(0.1);
        let spread = screenwords::audio::pitch_spread(&samples, rate);
        let digits = |d: &screenwords::align::Difference| d.written.chars().chain(d.heard.chars()).any(|c| c.is_ascii_digit());
        let large = differences.iter().filter(|d| d.distance > LARGE_DIFFERENCE && !digits(d)).count();
        let mut r = Value::obj();
        r.set("file", Value::str(audio));
        r.set("words", Value::Int(script.len() as i64));
        r.set("seconds", Value::from_f64((seconds * 10.0).round() / 10.0));
        r.set("wordsPerSecond", Value::from_f64((pace * 100.0).round() / 100.0));
        r.set("pitchSpread", Value::from_f64((spread * 100.0).round() / 100.0));
        r.set("coverage", Value::from_f64((stats.coverage * 1000.0).round() / 1000.0));
        r.set("largeDifferences", Value::Int(large as i64));
        r.set("differenceCount", Value::Int(differences.len() as i64));
        r.set(
            "differences",
            Value::Array(
                differences
                    .iter()
                    .map(|d| {
                        let mut o = screenwords::align::difference_json(d);
                        o.set("index", Value::Int(d.index as i64));
                        o
                    })
                    .collect(),
            ),
        );
        ranked.push(((large, !NATURAL_PACE.contains(&pace), -spread), r, heard));
    }
    let best = ranked.iter().min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)).expect("at least one take");
    // What was heard in the take that will be used, for import_audio {heard}.
    if let Some(out) = opt("--heard-out") {
        let words = best.2.iter().map(|(text, start, end)| {
            let mut w = Value::obj();
            w.set("text", Value::str(text));
            w.set("start", Value::from_f64(*start));
            w.set("end", Value::from_f64(*end));
            w
        });
        std::fs::write(&out, Value::Array(words.collect()).to_string_pretty(false)).map_err(|e| format!("cannot write {out}: {e}"))?;
    }
    if ranked.len() == 1 {
        println!("{}", best.1.to_string_pretty(false));
        return Ok(ExitCode::SUCCESS);
    }
    let mut r = Value::obj();
    r.set("best", best.1.get("file").cloned().unwrap_or(Value::Null));
    r.set("takes", Value::Array(ranked.iter().map(|(_, take, _)| take.clone()).collect()));
    println!("{}", r.to_string_pretty(false));
    Ok(ExitCode::SUCCESS)
}

// --- validate ---------------------------------------------------------------------------

fn cmd_validate(args: &[String]) -> Result<ExitCode, String> {
    let mut json = false;
    let mut strict = false;
    let mut quiet = false;
    let mut packages: Vec<PathBuf> = Vec::new();
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            "--strict" => strict = true,
            "--quiet" => quiet = true,
            _ if a.starts_with('-') => return Err(format!("unknown flag {a}")),
            _ => packages.push(PathBuf::from(a)),
        }
    }
    if packages.is_empty() {
        return Err("validate needs at least one package".into());
    }
    let expanded = swanim::expand(&packages);
    let reports: Vec<swanim::Report> = expanded.iter().map(|p| swanim::check_package(p)).collect();
    if json {
        let out: Vec<Value> = reports
            .iter()
            .map(|r| {
                let mut o = Value::obj();
                o.set("package", Value::str(&r.target));
                o.set("ok", Value::Bool(!r.has_errors()));
                o.set(
                    "items",
                    Value::Array(
                        r.items
                            .iter()
                            .map(|i| {
                                let mut it = Value::obj();
                                it.set("level", Value::str(i.level));
                                it.set("where", Value::str(&i.where_));
                                it.set("message", Value::str(&i.message));
                                it
                            })
                            .collect(),
                    ),
                );
                o
            })
            .collect();
        println!("{}", Value::Array(out).to_string_pretty(false));
    } else {
        for r in &reports {
            let status = if r.has_errors() {
                "FAIL"
            } else if r.has_warnings() {
                "WARN"
            } else {
                "OK"
            };
            let errors = r.items.iter().filter(|i| i.level == "error").count();
            let warnings = r.items.iter().filter(|i| i.level == "warning").count();
            println!("{status}  {}  ({errors} errors, {warnings} warnings)", r.target);
            for item in &r.items {
                if quiet && item.level == "info" {
                    continue;
                }
                println!("  {:<7} {}: {}", item.level, item.where_, item.message);
            }
        }
    }
    let failed =
        reports.iter().any(|r| r.has_errors()) || (strict && reports.iter().any(|r| r.has_warnings()));
    Ok(if failed { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

// --- project ----------------------------------------------------------------------------

fn load_project(path: &Path) -> Result<Project, String> {
    screenwords::project::load_bundle(path)
}

fn cmd_project(args: &[String]) -> Result<ExitCode, String> {
    let Some(path) = args.first() else {
        return Err("project needs a .screenwords bundle or project.json".into());
    };
    let what = args.get(1).map(String::as_str).unwrap_or("info");
    let p = load_project(Path::new(path))?;
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    match what {
        "info" => {
            let s = p.settings();
            let words = p.words();
            let spoken: f64 =
                words.last().map(|w| w.end().seconds()).unwrap_or(0.0) - words.first().map(|w| w.start().seconds()).unwrap_or(0.0);
            writeln!(out, "name       {}", p.name()).ok();
            writeln!(out, "id         {}", p.id()).ok();
            writeln!(out, "revision   {}", p.revision).ok();
            writeln!(out, "size       {}x{}", s.width(), s.height()).ok();
            writeln!(out, "fps        {}", s.fps()).ok();
            writeln!(out, "assets     {}", p.assets().len()).ok();
            writeln!(out, "tracks     {}", p.tracks().len()).ok();
            writeln!(out, "components {}", p.components().len()).ok();
            writeln!(out, "words      {} ({:.1} s spoken)", words.len(), spoken.max(0.0)).ok();
            writeln!(out, "lufs       {}", s.lufs()).ok();
        }
        "tracks" => {
            for t in p.tracks() {
                let role = t.role().map(|r| format!("  role={r}")).unwrap_or_default();
                writeln!(
                    out,
                    "{:<20} {:<8} {:<14} {} clips, {} components, {} audio{role}",
                    t.id(),
                    t.kind(),
                    t.name(),
                    t.clips().len(),
                    t.components().len(),
                    t.audio_events().len()
                )
                .ok();
            }
        }
        "words" => {
            for w in p.words() {
                writeln!(
                    out, "{:<6} {:>8.3} → {:<8.3}  {}",
                    w.id(), w.start().seconds(), w.end().seconds(), w.text()
                ).ok();
            }
        }
        "components" => {
            for c in p.components() {
                let id = c.get("id").and_then(Value::as_str).unwrap_or("?");
                let cid = c.get("componentId").and_then(Value::as_str).unwrap_or("?");
                let enabled = c.get("isEnabled").and_then(Value::as_bool).unwrap_or(true);
                let window = p
                    .component_window(c)
                    .map(|(s, e)| {
                        format!("{:.3}s–{:.3}s", s.seconds(), e.map(|x| x.seconds()).unwrap_or(f64::NAN))
                    })
                    .unwrap_or_else(|| "unresolved".into());
                writeln!(out, "{:<14} {:<20} {:<24} enabled={enabled}", id, cid, window).ok();
            }
        }
        "audio" => {
            for t in p.tracks() {
                for ev in t.audio_events() {
                    let id = ev.get("id").and_then(Value::as_str).unwrap_or("?");
                    let asset = ev.get("assetId").and_then(Value::as_str).unwrap_or("?");
                    let role = ev.get("role").and_then(Value::as_str).unwrap_or("-");
                    let start = p
                        .resolve_time(ev.get("start").unwrap_or(&Value::Null))
                        .map(|t| format!("{:.3}s", t.seconds()))
                        .unwrap_or_else(|| "?".into());
                    writeln!(out, "{:<14} {:<10} {:<12} start={start} asset={asset}", id, role, t.name()).ok();
                }
            }
        }
        other => return Err(format!("unknown project view '{other}'")),
    }
    Ok(ExitCode::SUCCESS)
}

// --- anchor -----------------------------------------------------------------------------

fn cmd_anchor(args: &[String]) -> Result<ExitCode, String> {
    let mut edge = "start".to_string();
    let mut offset_ms: i64 = 0;
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--edge" => {
                i += 1;
                edge = args.get(i).cloned().ok_or("--edge needs start|end")?;
                if edge != "start" && edge != "end" {
                    return Err("--edge must be start or end".into());
                }
            }
            "--offset-ms" => {
                i += 1;
                offset_ms = args
                    .get(i)
                    .and_then(|v| v.parse().ok())
                    .ok_or("--offset-ms needs an integer (may be negative)")?;
            }
            a => positional.push(a.to_string()),
        }
        i += 1;
    }
    let (project_path, word_id) = (
        positional.first().ok_or("anchor needs a project and a wordId")?,
        positional.get(1).ok_or("anchor needs a wordId")?,
    );
    let p = load_project(Path::new(project_path))?;
    let word = p.word(word_id).ok_or_else(|| format!("no word '{word_id}' in any transcript"))?;
    let base = if edge == "end" { word.end() } else { word.start() };
    let resolved = base.add(&screenwords::rational::RationalTime::new(offset_ms, 1000));
    println!(
        "{word_id} {edge} + {offset_ms} ms = {:.3} s ({}) — \"{}\"",
        resolved.seconds(),
        screenwords::rational::format_clock(resolved.seconds().max(0.0)),
        word.text()
    );
    Ok(ExitCode::SUCCESS)
}

// --- cut --------------------------------------------------------------------------------

fn cmd_cut(args: &[String]) -> Result<ExitCode, String> {
    let mut label = None;
    let mut if_revision = None;
    let mut out_dir: Option<PathBuf> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--label" => {
                i += 1;
                label = Some(args.get(i).cloned().ok_or("--label needs a value")?);
            }
            "--if-revision" => {
                i += 1;
                if_revision = Some(
                    args.get(i)
                        .and_then(|v| v.parse().ok())
                        .ok_or("--if-revision needs a number")?,
                );
            }
            "--out" => {
                i += 1;
                out_dir = Some(PathBuf::from(args.get(i).cloned().ok_or("--out needs a directory")?));
            }
            a => positional.push(a.to_string()),
        }
        i += 1;
    }
    if positional.len() < 3 {
        return Err("cut needs <project> <start> <end> (seconds)".into());
    }
    let project_path = PathBuf::from(&positional[0]);
    let start: f64 = positional[1].parse().map_err(|_| "start must be seconds")?;
    let end: f64 = positional[2].parse().map_err(|_| "end must be seconds")?;
    let p = load_project(&project_path)?;
    let mut doc = Document::new(p);
    let before_words = doc.project().words().len();

    let mut arguments = Value::obj();
    arguments.set("start", Value::from_f64(start));
    arguments.set("end", Value::from_f64(end));
    let result = doc
        .apply_edits(label.as_deref(), if_revision, &[EditOp::new("cut_range", arguments)])
        .map_err(|e| format!("{}: {}", e.code(), e.message()))?;

    let after = doc.project();
    println!(
        "✓ cut {:.3}–{:.3} s — {} → {} words, revision {} → {}",
        start,
        end,
        before_words,
        after.words().len(),
        if_revision.unwrap_or(result.revision - 1),
        result.revision
    );
    if let Some(dir) = out_dir {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("project.json"), after.to_json_string())
            .map_err(|e| format!("write project.json: {e}"))?;
        let mut rev = Value::obj();
        rev.set("revision", Value::Int(result.revision as i64));
        std::fs::write(dir.join("revision.json"), format!("{rev}\n"))
            .map_err(|e| format!("write revision.json: {e}"))?;
        println!("📁 written to {}", dir.display());
    } else {
        println!("(dry run: pass --out DIR to write project.json + revision.json)");
    }
    Ok(ExitCode::SUCCESS)
}

// --- serve & ui --------------------------------------------------------------------

fn parse_port(args: &[String], default: u16) -> Result<u16, String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--port" {
            let port: u16 = args
                .get(i + 1)
                .and_then(|v| v.parse().ok())
                .ok_or_else(|| "--port needs 1024-65535".to_string())?;
            if port < 1024 {
                return Err("--port needs 1024-65535".into());
            }
            return Ok(port);
        }
        i += 1;
    }
    Ok(default)
}

/// `--host ADDR`: where the editor listens. 127.0.0.1 (this machine only) unless asked; `--host 0.0.0.0`
/// opens it to the network, as on the channel's server, where the owner opens it from another computer
/// on his home network (4 Dec 2026). The editor has no password: open it only on a network you trust.
fn parse_host(args: &[String]) -> Result<std::net::IpAddr, String> {
    match args.iter().position(|a| a == "--host") {
        Some(i) => args.get(i + 1).and_then(|v| v.parse().ok()).ok_or_else(|| "--host needs an address, e.g. 0.0.0.0".to_string()),
        None => Ok(std::net::IpAddr::from([127, 0, 0, 1])),
    }
}

/// `SCREENWORDS_MCP_TOKEN` in the server's own environment pins the Bearer
/// token, so a client configured once survives restarts.
fn server_token() -> Result<Option<String>, String> {
    screenwords::server::fixed_token(std::env::var("SCREENWORDS_MCP_TOKEN").ok().as_deref())
}

/// The folder a bundle-relative asset path resolves against (None for --blank).
fn bundle_base(target: &str) -> Option<PathBuf> {
    if target == "--blank" || target == "blank" {
        return None;
    }
    let path = Path::new(target);
    Some(if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().unwrap_or(Path::new(".")).to_path_buf()
    })
}

fn doc_from_arg(arg: &str) -> Result<Document, String> {
    if arg == "--blank" || arg == "blank" {
        return Ok(Document::new(screenwords::server::blank_project("Blank", true)));
    }
    let p = load_project(Path::new(arg))?;
    Ok(Document::new(p))
}

fn cmd_serve(args: &[String]) -> Result<ExitCode, String> {
    let Some(target) = args.first() else {
        return Err("serve needs a project path or --blank".into());
    };
    let mut doc = doc_from_arg(target)?;
    if target == "--blank" || target == "blank" {
        // respect --format
        let vertical = !args.iter().any(|a| a == "--format=16:9");
        doc = Document::new(screenwords::server::blank_project("Blank", vertical));
    }
    let port = parse_port(args, 47999)?;
    let host = parse_host(args)?;
    let listener = std::net::TcpListener::bind((host, port))
        .map_err(|e| format!("cannot bind {host}:{port}: {e}"))?;
    let (server, ready) = screenwords::server::McpServer::new_with_token(
        std::sync::Arc::new(std::sync::Mutex::new(doc)),
        None,
        server_token()?,
    );
    println!("screenwords {} — MCP server (Ctrl-C to stop)", screenwords::VERSION);
    screenwords::server::run_server(server, listener, ready, None);
    Ok(ExitCode::SUCCESS)
}

fn cmd_ui(args: &[String]) -> Result<ExitCode, String> {
    let Some(target) = args.first() else {
        return Err("ui needs a project path (or --blank)".into());
    };
    let doc = doc_from_arg(target)?;
    let port = parse_port(args, 7846)?;
    let host = parse_host(args)?;
    let listener = std::net::TcpListener::bind((host, port))
        .map_err(|e| format!("cannot bind {host}:{port}: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let ui = std::sync::Arc::new(screenwords::ui::Ui::new(
        std::sync::Arc::new(std::sync::Mutex::new(doc)),
        std::sync::Arc::new(std::sync::Mutex::new(bundle_base(target))),
    ));
    println!("screenwords {} — web editor (Ctrl-C to stop)", screenwords::VERSION);
    println!("UI: http://{}:{}/", if host.is_unspecified() { "127.0.0.1".to_string() } else { host.to_string() }, addr.port());
    screenwords::httpd::serve(listener, move |request| screenwords::ui::handle(&ui, request));
    Ok(ExitCode::SUCCESS)
}

fn cmd_app(args: &[String]) -> Result<ExitCode, String> {
    let Some(target) = args.first() else {
        return Err("app needs a project path (or --blank)".into());
    };
    // `--create`: a brand-new bundle at the path (like screenwords-server
    // --project X --create --blank --format 9:16).
    let target = target.to_string();
    if args.iter().any(|a| a == "--create") && target != "--blank" && target != "blank" {
        let path = Path::new(&target);
        if !path.join("project.json").exists() {
            let vertical = !args.iter().any(|a| a == "--format=16:9");
            screenwords::server::create_bundle(path, vertical)?;
            println!("created {} (blank, {})", path.display(), if vertical { "9:16" } else { "16:9" });
        }
    }
    let doc = doc_from_arg(&target)?;
    let bundle_path = if target == "--blank" || target == "blank" {
        None
    } else {
        let path = Path::new(&target);
        Some(if path.is_dir() { path.to_path_buf() } else { path.parent().unwrap_or(Path::new(".")).to_path_buf() })
    };
    let port = parse_port(args, 7846)?;
    let host = parse_host(args)?;
    let listener = std::net::TcpListener::bind((host, port))
        .map_err(|e| format!("cannot bind {host}:{port}: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let shared = std::sync::Arc::new(std::sync::Mutex::new(doc));
    let (server, mut ready) =
        screenwords::server::McpServer::new_with_token(shared.clone(), bundle_path, server_token()?);
    ready = ready.replace("__PORT__", &addr.port().to_string());
    let ui = std::sync::Arc::new(screenwords::ui::Ui::new(shared, server.place.clone()));
    ui.prepare_sound();
    println!("screenwords {} — editor (UI + MCP on one document, Ctrl-C to stop)", screenwords::VERSION);
    println!("UI:  http://{}:{}/", if host.is_unspecified() { "127.0.0.1".to_string() } else { host.to_string() }, addr.port());
    println!("MCP: {ready}");
    screenwords::httpd::serve(listener, move |request| {
        if request.path.starts_with("/mcp") {
            return screenwords::server::handle_mcp(&server, request);
        }
        screenwords::ui::handle(&ui, request)
    });
    Ok(ExitCode::SUCCESS)
}

fn cmd_render(args: &[String]) -> Result<ExitCode, String> {
    let Some(target) = args.first() else {
        return Err("render needs a project".into());
    };
    let flag = |name: &str| -> Result<Option<&String>, String> {
        match args.iter().position(|a| a == name) {
            Some(i) => args.get(i + 1).map(Some).ok_or_else(|| format!("{name} needs a value")),
            None => Ok(None),
        }
    };
    let number = |name: &str| -> Result<Option<f64>, String> {
        flag(name)?.map(|v| v.parse::<f64>().map_err(|_| format!("{name} needs a number, not {v}"))).transpose()
    };
    let out = flag("--out")?;
    let to_mp4 = out.is_some_and(|o| o.to_lowercase().ends_with(".mp4"));
    let a_page = target.to_lowercase().ends_with(".html");
    if a_page && !to_mp4 {
        return Err("a player page renders to video: --out FILE.mp4".into());
    }
    let (doc, base) = if a_page { (None, None) } else { (Some(doc_from_arg(target)?), bundle_base(target)) };
    if !to_mp4 {
        let p = doc.as_ref().expect("a project").project();
        let html = screenwords::render::render_html_in(p, base.as_deref());
        match out {
            Some(path) => {
                std::fs::write(path, &html).map_err(|e| format!("write {path}: {e}"))?;
                println!(
                    "📁 rendered {} — {:.1}s story → {} ({} KB, self-contained)",
                    p.name(),
                    screenwords::render::render_data_in(p, base.as_deref()).get("duration").and_then(Value::as_f64).unwrap_or(0.0),
                    path,
                    html.len() / 1024
                );
            }
            None => print!("{html}"),
        }
        return Ok(ExitCode::SUCCESS);
    }
    use screenwords::mp4::{Options, Progress};
    let out = Path::new(out.expect("an mp4 path"));
    let settings = doc.as_ref().map(|d| (d.project().settings().fps(), d.project().settings().export_loudness()));
    let loudness = match number("--loudness")? {
        Some(lufs) => Some((lufs, number("--true-peak")?.unwrap_or(-1.0))),
        None => settings.and_then(|s| s.1),
    };
    let options = Options { fps: number("--fps")?.or(settings.map(|s| s.0)).unwrap_or(30.0), max_frames: number("--max-frames")?.unwrap_or(0.0).max(0.0) as u64, loudness };
    // A project's page is written beside the film and removed again.
    let (page, written) = match &doc {
        None => (PathBuf::from(target), false),
        Some(doc) => {
            let page = out.with_extension("player.html");
            std::fs::write(&page, screenwords::render::render_html_in(doc.project(), base.as_deref())).map_err(|e| format!("write {}: {e}", page.display()))?;
            (page, true)
        }
    };
    let started = std::time::Instant::now();
    let rendered = screenwords::mp4::render(&page, out, &options, &|step| match step {
        Progress::Started(how) => println!("{how}"),
        Progress::Frame { done, total } => println!("frame {done}/{total} ({:.1} fps)", done as f64 / started.elapsed().as_secs_f64().max(0.001)),
    });
    if written {
        let _ = std::fs::remove_file(&page);
    }
    let report = rendered.map_err(|e| format!("render failed: {e}"))?;
    println!("report {report}");
    println!("done {} in {:.1}s", out.display(), started.elapsed().as_secs_f64());
    Ok(ExitCode::SUCCESS)
}

/// `check <project> [--json]`: check_film's verdict, as lines or as JSON.
fn cmd_check(args: &[String]) -> Result<ExitCode, String> {
    let Some(target) = args.first() else {
        return Err("check needs a project".into());
    };
    let project = load_project(Path::new(target))?;
    let base = bundle_base(target).ok_or("check needs a project folder (a bundle), not a bare project.json")?;
    let verdict = screenwords::check::check(&project, &base)?;
    let ok = verdict.get("ok").and_then(Value::as_bool).unwrap_or(false);
    if args.iter().any(|a| a == "--json") {
        println!("{}", verdict.to_string_pretty(false));
    } else {
        for (key, mark) in [("problems", "✗"), ("warnings", "!")] {
            for line in verdict.get(key).and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_str) {
                println!("{mark} {line}");
            }
        }
        let count = |key: &str| verdict.get(key).and_then(Value::as_array).map_or(0, |a| a.len());
        println!(
            "{} {} — {:.1} s, {} moments looked at, {} problem(s), {} warning(s)",
            if ok { "✓ ok" } else { "✗ not ok" },
            project.name(),
            verdict.get("durationSeconds").and_then(Value::as_f64).unwrap_or(0.0),
            verdict.get("picture").and_then(|p| p.get("moments")).and_then(Value::as_i64).unwrap_or(0),
            count("problems"),
            count("warnings")
        );
    }
    Ok(if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// `run <script.js> --project DIR [--new] [--format=16:9] [args...]`.
fn cmd_run(args: &[String]) -> Result<ExitCode, String> {
    let Some(script) = args.first() else {
        return Err("run needs a script".into());
    };
    let at = args.iter().position(|a| a == "--project").ok_or("run needs --project DIR")?;
    let bundle = PathBuf::from(args.get(at + 1).ok_or("--project needs a bundle folder")?);
    let own: Vec<String> = args.iter().enumerate().skip(1).filter(|(i, a)| *i != at && *i != at + 1 && !matches!(a.as_str(), "--new" | "--format=16:9" | "--format=9:16")).map(|(_, a)| a.clone()).collect();
    let fresh = args.iter().any(|a| a == "--new");
    if fresh {
        for file in ["project.json", "revision.json"] {
            let _ = std::fs::remove_file(bundle.join(file));
        }
    }
    if !bundle.join("project.json").exists() {
        screenwords::server::create_bundle(&bundle, !args.iter().any(|a| a == "--format=16:9"))?;
    }
    screenwords::script::run(Path::new(script), &bundle, &own, &|line| println!("{line}"))?;
    Ok(ExitCode::SUCCESS)
}

/// `setup [--whisper MODEL]... [--tinyasr LANGUAGE]... [--tts MODEL]...`: fetches Chrome and the named models now.
fn cmd_setup(args: &[String]) -> Result<ExitCode, String> {
    let chrome = screenwords::chrome::ensure_chrome()?;
    println!("Chrome: {}", chrome.display());
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--whisper" => {
                i += 1;
                let model = args.get(i).ok_or("--whisper needs a model name")?;
                screenwords::whisper::Whisper::load(model)?;
                println!("Whisper {model}: {}", screenwords::whisper::model_dir(model).display());
            }
            "--tinyasr" => {
                i += 1;
                let language = args.get(i).ok_or("--tinyasr needs a language")?;
                println!("tinyasr {language}: {}", screenwords::tinyasr::ensure(language)?.0.display());
            }
            "--tts" => {
                i += 1;
                let model = args.get(i).ok_or("--tts needs a model name")?;
                screenwords::tts::ensure(model)?;
                println!("Voice model {model}: {}", screenwords::tts::models_dir().join(model).display());
            }
            other => return Err(format!("setup does not know '{other}'")),
        }
        i += 1;
    }
    Ok(ExitCode::SUCCESS)
}

/// `dev <script> [args]`: one of the repository's upkeep scripts.
fn cmd_dev(args: &[String]) -> Result<ExitCode, String> {
    let Some(name) = args.first() else {
        return Err(format!("dev needs a script: {}", screenwords::devtools::names().join(", ")));
    };
    if name == "tools" {
        let update = args.iter().any(|a| a == "--update");
        return Ok(match screenwords::devtools::tools(update)? {
            None => {
                println!("{}", if update { "recorded tests/golden/tools.json" } else { "tools: the surface is as recorded" });
                ExitCode::SUCCESS
            }
            Some(why) => {
                eprintln!("{why}");
                ExitCode::FAILURE
            }
        });
    }
    if name == "golden" {
        let update = args.iter().any(|a| a == "--update");
        let changes = screenwords::devtools::golden(update)?;
        for line in &changes {
            eprintln!("{line}");
        }
        println!("{}", if update { "recorded tests/golden".to_string() } else if changes.is_empty() { "golden: everything draws as recorded".to_string() } else { format!("golden: {} change(s); if they are meant, run `screenwords dev golden --update`", changes.len()) });
        return Ok(if changes.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let run = screenwords::devtools::run(name, &args[1..])?;
    if !run.out.is_empty() {
        println!("{}", run.out);
    }
    if !run.err.is_empty() {
        eprintln!("{}", run.err);
    }
    Ok(if run.code == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

// --- reads -----------------------------------------------------------------------

fn cmd_transcript(args: &[String]) -> Result<ExitCode, String> {
    let Some(path) = args.first() else {
        return Err("transcript needs a project".into());
    };
    let p = load_project(Path::new(path))?;
    let mut a = Value::obj();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--start" => {
                i += 1;
                a.set("start", Value::from_f64(args.get(i).and_then(|v| v.parse().ok()).ok_or("--start needs seconds")?));
            }
            "--end" => {
                i += 1;
                a.set("end", Value::from_f64(args.get(i).and_then(|v| v.parse().ok()).ok_or("--end needs seconds")?));
            }
            "--segment" => {
                i += 1;
                a.set("segmentId", Value::str(args.get(i).ok_or("--segment needs an id")?));
            }
            other => return Err(format!("unknown flag {other}")),
        }
        i += 1;
    }
    let r = screenwords::reads::get_transcript(&p, &a).map_err(|e| e.to_string())?;
    print!("{}", r.get("transcript").unwrap().as_str().unwrap_or(""));
    Ok(ExitCode::SUCCESS)
}

fn cmd_find(args: &[String]) -> Result<ExitCode, String> {
    let Some(path) = args.first() else {
        return Err("find needs a project".into());
    };
    let p = load_project(Path::new(path))?;
    let mut a = Value::obj();
    if let Some(kind) = args.get(1).and_then(|v| v.strip_prefix("--kind=")) {
        a.set("kind", Value::str(kind));
    } else if let Some(query) = args.get(1) {
        a.set("query", Value::str(query));
    } else {
        return Err("find needs a query or --kind=number|filler|pause".into());
    }
    let r = screenwords::reads::find_in_transcript(&p, &a).map_err(|e| e.to_string())?;
    println!("{}", r.to_string_pretty(false));
    Ok(ExitCode::SUCCESS)
}

fn cmd_chapters(args: &[String]) -> Result<ExitCode, String> {
    let Some(path) = args.first() else {
        return Err("chapters needs a project".into());
    };
    let p = load_project(Path::new(path))?;
    let r = screenwords::reads::list_chapters(&p);
    println!("{}", r.to_string_pretty(false));
    Ok(ExitCode::SUCCESS)
}

fn cmd_srt(args: &[String]) -> Result<ExitCode, String> {
    let Some(path) = args.first() else {
        return Err("srt needs a project".into());
    };
    let p = load_project(Path::new(path))?;
    let mut a = Value::obj();
    let mut out_file: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--format" => {
                i += 1;
                a.set("format", Value::str(args.get(i).ok_or("--format needs srt|vtt")?));
            }
            "--max-chars" => {
                i += 1;
                a.set("maxCharsPerLine", Value::Int(args.get(i).and_then(|v| v.parse().ok()).ok_or("--max-chars needs a number")?));
            }
            "--out" => {
                i += 1;
                out_file = Some(args.get(i).cloned().ok_or("--out needs a path")?);
            }
            other => return Err(format!("unknown flag {other}")),
        }
        i += 1;
    }
    let r = screenwords::reads::export_subtitles(&p, &a).map_err(|e| e.to_string())?;
    let text = r.get("text").unwrap().as_str().unwrap_or("");
    match out_file {
        Some(path) => {
            std::fs::write(&path, text).map_err(|e| format!("write {path}: {e}"))?;
            println!("📁 {} cues → {}", r.get("cueCount").unwrap().as_i64().unwrap_or(0), path);
        }
        None => print!("{text}"),
    }
    Ok(ExitCode::SUCCESS)
}

// --- mcp --------------------------------------------------------------------------------

fn cmd_mcp() -> Result<ExitCode, String> {
    let config = config_from_env().map_err(|e| e.0)?;
    let client = Client::new(&config.url, &config.token).map_err(|e| e.0)?;
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut stderr = std::io::stderr();
    // SCREENWORDS_PROJECT: the project the proxy opens when a tool is called
    // and no editor answers (so an agent can start without the app running).
    let options = screenwords::mcp_proxy::ProxyOptions {
        project: std::env::var_os("SCREENWORDS_PROJECT").filter(|p| !p.is_empty()).map(std::path::PathBuf::from),
        ..screenwords::mcp_proxy::ProxyOptions::default()
    };
    let code = screenwords::mcp_proxy::run(client, &options, stdin.lock(), stdout.lock(), &mut stderr);
    Ok(ExitCode::from(code as u8))
}

/// Replaces every string value `"@file:PATH"` by the text of that file.
fn expand_files(value: &mut Value, base: &Path) -> Result<(), String> {
    match value {
        Value::Str(text) => {
            if let Some(path) = text.strip_prefix("@file:") {
                let path = base.join(path);
                *text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            }
        }
        Value::Array(items) => {
            for item in items {
                expand_files(item, base)?;
            }
        }
        Value::Object(fields) => {
            for (_, field) in fields {
                expand_files(field, base)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn cmd_call(args: &[String]) -> Result<ExitCode, String> {
    let mut project = None;
    let mut rest = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            "--project" => project = Some(PathBuf::from(words.next().ok_or("--project needs a bundle folder")?)),
            "--create" | "--format=16:9" | "--format=9:16" => {}
            _ => rest.push(word),
        }
    }
    let Some(tool) = rest.first() else {
        return Err("call needs a tool name".into());
    };
    let mut arguments = match rest.get(1) {
        None => Value::obj(),
        Some(text) => {
            let (text, base) = match text.strip_prefix('@') {
                Some(file) => (
                    std::fs::read_to_string(file).map_err(|e| format!("cannot read {file}: {e}"))?,
                    Path::new(file).parent().unwrap_or(Path::new(".")).to_path_buf(),
                ),
                None => (text.to_string(), PathBuf::from(".")),
            };
            let mut value = Value::parse(&text).map_err(|e| format!("arguments are not JSON: {e}"))?;
            expand_files(&mut value, &base)?;
            value
        }
    };
    let (is_error, result) = match project {
        Some(bundle) => {
            if args.iter().any(|a| a == "--create") && !bundle.join("project.json").exists() {
                screenwords::server::create_bundle(&bundle, !args.iter().any(|a| a == "--format=16:9"))?;
            }
            match screenwords::server::call_on_bundle(&bundle, tool, &arguments) {
                Ok(result) => (false, result),
                Err(refused) => (true, refused),
            }
        }
        None => {
            let config = config_from_env().map_err(|e| e.0)?;
            let mut client = Client::new(&config.url, &config.token).map_err(|e| e.0)?;
            client.initialize("screenwords-cli").map_err(|e| format!("initialize: {e}"))?;
            client.call(tool, Some(std::mem::replace(&mut arguments, Value::obj()))).map_err(|e| format!("{tool}: {e}"))?
        }
    };
    println!("{}", result.to_string_pretty(false));
    Ok(if is_error { ExitCode::from(1) } else { ExitCode::SUCCESS })
}

fn cmd_tts(args: &[String]) -> Result<ExitCode, String> {
    let mut lang = "en".to_string();
    let mut voice = "easton".to_string();
    let mut seed = 0u32;
    let mut pace = screenwords::tts::Pace::NARRATION;
    let mut text = String::new();
    let mut out = std::path::PathBuf::from("speech.wav");
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--lang" => { lang = args.get(i + 1).ok_or("--lang needs a value")?.clone(); i += 2; }
            "--voice" => { voice = args.get(i + 1).ok_or("--voice needs a value")?.clone(); i += 2; }
            "--seed" => { seed = args.get(i + 1).ok_or("--seed needs a value")?.parse().map_err(|_| "--seed: number")?; i += 2; }
            "--rate" => { pace = screenwords::tts::Pace::new(args.get(i + 1).and_then(|v| v.parse().ok()).ok_or("--rate needs a number")?)?; i += 2; }
            "--out" | "-o" => { out = std::path::PathBuf::from(args.get(i + 1).ok_or("--out needs a value")?); i += 2; }
            other if !other.starts_with("--") => { text = other.to_string(); i += 1; }
            other => return Err(format!("unknown flag {other}")),
        }
    }
    if text.is_empty() {
        return Err("usage: screenwords tts --lang <en|tr|...31 codes> [--voice NAME (e.g. M1)] [--seed N] [--rate 0.6-1.5] [--out FILE] \"TEXT\"".into());
    }
    let audio = screenwords::tts::synthesize(&lang, &text, &voice, seed, pace)?;
    screenwords::tts::wav::write_wav(&out, &audio.samples, audio.rate)?;
    println!(
        "{}: {} samples, {:.2}s at {} Hz -> {}",
        lang,
        audio.samples.len(),
        audio.samples.len() as f32 / audio.rate as f32,
        audio.rate,
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}
