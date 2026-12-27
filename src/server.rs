//! The embedded MCP server — the Rust alternative's version of the role the
//! Swift app plays: hosting the tool surface agents connect to. Same wire
//! protocol (Streamable HTTP, Bearer token, session id, JSON or SSE), the
//! document-local tool set implemented on [`crate::edits`] and
//! [`crate::reads`], and the `ready.json` first line `screenwords-server`
//! prints (`{"port","project","token","url"}`).

use crate::edits::{Document, EditOp, EditError};
use crate::httpd::{self, Request, Response};
use crate::json::Value;
use crate::mcp::PROTOCOL_VERSION;
use crate::project::Project;
use crate::reads;
use std::io::{Read, Write};
use std::net::ToSocketAddrs;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub struct McpServer {
    pub document: std::sync::Arc<Mutex<Document>>,
    /// The project bundle on disk, shared with the editor: when set, every
    /// committed change is written back to `<bundle>/project.json` +
    /// `revision.json`, and open_project points both at another bundle.
    pub place: Place,
    pub token: String,
    session_id: String,
}

/// A blank 9:16 project, like `screenwords-server --create --blank --format 9:16`.
pub fn blank_project(name: &str, vertical: bool) -> Project {
    let (width, height) = if vertical { (1080, 1920) } else { (1920, 1080) };
    let mut root = Value::obj();
    root.set("analysis", Value::parse(r#"{"audio":[],"masks":[],"scenes":[]}"#).unwrap());
    root.set("assets", Value::Array(Vec::new()));
    root.set("id", Value::str("prj_blank001"));
    root.set("name", Value::str(name));
    root.set("schemaVersion", Value::Int(2));
    let mut settings = Value::obj();
    settings.set("audioSampleRate", Value::Int(48000));
    settings.set("frameRate", Value::parse(r#"{"denominator":1,"numerator":30}"#).unwrap());
    settings.set("hdrPolicy", Value::str("toneMapToSDR"));
    settings.set(
        "loudness",
        Value::parse(r#"{"integratedLUFS":-14,"normalizeOnExport":true,"truePeakDBTP":-1}"#).unwrap(),
    );
    settings.set(
        "outputColor",
        Value::parse(
            r#"{"bitDepth":8,"fullRange":false,"matrix":"bt709","primaries":"bt709","transfer":"bt709"}"#,
        )
        .unwrap(),
    );
    settings.set(
        "resolution",
        Value::parse(&format!(r#"{{"height":{height},"width":{width}}}"#)).unwrap(),
    );
    settings.set("targetDuration", Value::parse(r#"{"timescale":30,"value":300}"#).unwrap());
    root.set("settings", settings);
    let mut tracks = Vec::new();
    let track_specs = [
        ("video", "Video", None),
        ("overlay", "Scenes", Some("scenes")),
        ("overlay", "Overlays", None),
        ("caption", "Captions", None),
        ("audio", "Voice", Some("voice")),
        ("audio", "Music", Some("music")),
        ("audio", "SFX", Some("sfx")),
    ];
    for (n, (kind, name, role)) in track_specs.iter().enumerate() {
        let mut t = Value::obj();
        t.set("audioEvents", Value::Array(Vec::new()));
        t.set("clips", Value::Array(Vec::new()));
        t.set("components", Value::Array(Vec::new()));
        t.set("id", Value::str(&format!("trk_blank{n}")));
        t.set("isHidden", Value::Bool(false));
        t.set("isMuted", Value::Bool(false));
        t.set("kind", Value::str(kind));
        t.set("name", Value::str(name));
        if let Some(r) = role {
            t.set("role", Value::str(r));
        }
        tracks.push(t);
    }
    root.set("tracks", Value::Array(tracks));
    root.set("transcripts", Value::Array(Vec::new()));
    root.set("wordCounter", Value::Int(0));
    Project::parse(&root.to_string()).unwrap().with_revision(1)
}

/// Where the open project lives (its bundle folder), shared by the MCP
/// server and the editor so switching projects moves both.
pub type Place = Arc<Mutex<Option<std::path::PathBuf>>>;

impl McpServer {
    /// The open project's bundle folder, if it is on disk.
    pub fn bundle(&self) -> Option<std::path::PathBuf> {
        self.place.lock().unwrap().clone()
    }
}

/// The project as `args.format` asks for it (its 16:9 or other version), or
/// as it is.
fn in_format(project: &Project, args: &Value) -> Result<Project, EditError> {
    match args.get("format").and_then(Value::as_str) {
        Some(f) => crate::edits::project_for_format(project, f).map_err(|m| bad("format", m)),
        None => Ok(project.clone()),
    }
}

/// open_project: switches the editor and this server to another bundle
/// (created blank with create: true), or, without a path, lists the
/// bundles next to the open one.
fn open_project(server: &McpServer, doc: &mut Document, args: &Value) -> Result<Value, EditError> {
    let current = server.bundle();
    let root = current.as_ref().and_then(|b| b.parent().map(std::path::Path::to_path_buf));
    let Some(path) = args.get("path").and_then(Value::as_str) else {
        let root = root.ok_or_else(|| bad("path", "no project is open on disk: give path"))?;
        let mut found: Vec<Value> = std::fs::read_dir(&root)
            .map_err(|e| bad("path", format!("{}: {e}", root.display())))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.join("project.json").is_file())
            .map(|p| {
                let mut o = Value::obj();
                o.set("name", Value::str(&p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()));
                o.set("path", Value::str(&p.to_string_lossy()));
                o.set("open", Value::Bool(current.as_deref() == Some(p.as_path())));
                o
            })
            .collect();
        found.sort_by(|a, b| a.get("name").and_then(Value::as_str).cmp(&b.get("name").and_then(Value::as_str)));
        let mut r = Value::obj();
        r.set("folder", Value::str(&root.to_string_lossy()));
        r.set("projects", Value::Array(found));
        return Ok(r);
    };
    let target = if std::path::Path::new(path).is_absolute() {
        std::path::PathBuf::from(path)
    } else {
        root.ok_or_else(|| bad("path", "a relative path is resolved next to the open project, and none is open on disk: give an absolute path"))?.join(path)
    };
    if !target.join("project.json").is_file() {
        if args.get("create").and_then(Value::as_bool) != Some(true) {
            return Err(EditError::NotFound { path: "path".into(), message: format!("no project at {} (create: true makes a blank one)", target.display()) });
        }
        let vertical = args.get("format").and_then(Value::as_str) != Some("16:9");
        create_bundle(&target, vertical).map_err(|m| bad("path", m))?;
    }
    let project = crate::project::load_bundle(&target).map_err(|m| bad("path", m))?;
    *doc = Document::new(project);
    *server.place.lock().unwrap() = Some(target.clone());
    let mut r = project_summary(doc);
    r.set("path", Value::str(&target.to_string_lossy()));
    Ok(r)
}

/// Writes a blank project bundle (9:16 or 16:9) named after its folder.
pub fn create_bundle(path: &std::path::Path, vertical: bool) -> Result<(), String> {
    std::fs::create_dir_all(path).map_err(|e| format!("create {}: {e}", path.display()))?;
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Blank".into());
    std::fs::write(path.join("project.json"), blank_project(&name, vertical).to_json_string()).map_err(|e| format!("write project.json: {e}"))?;
    std::fs::write(path.join("revision.json"), "{\"revision\":1}\n").map_err(|e| format!("write revision.json: {e}"))
}

struct ToolSpec {
    name: &'static str,
    description: &'static str,
}

/// The arguments of a tool as JSON-schema properties, so an MCP client shows
/// (and a model fills) the right fields instead of guessing from the prose.
fn tool_properties(name: &str) -> &'static str {
    match name {
        "get_transcript" => r#"{"start": {"type": "number", "description": "window start, seconds"}, "end": {"type": "number", "description": "window end, seconds"}, "segmentId": {"type": "string"}}"#,
        "find_in_transcript" => r#"{"query": {"type": "string", "description": "a phrase"}, "queries": {"type": "array", "items": {"type": "string"}}, "kind": {"type": "string", "enum": ["number", "filler", "pause"]}}"#,
        "list_components" => r#"{"componentId": {"type": "string", "description": "one id: what it draws and every param its renderer reads, with defaults"}, "category": {"type": "string", "description": "only this category: title | caption | graphic | background | transform | effect | transition | lottie | scene | showpiece"}}"#,
        "export_subtitles" => r#"{"format": {"type": "string", "enum": ["srt", "vtt"]}, "maxChars": {"type": "number"}}"#,
        "get_history" => r#"{"limit": {"type": "number"}}"#,
        "apply_edits" => r#"{"edits": {"type": "array", "description": "in order, all or nothing", "items": {"type": "object", "properties": {"tool": {"type": "string", "description": "add_component | update_component | remove_component | add_music | add_sound | update_audio | remove_audio | set_project_settings | set_theme | add_chapter | cut_range | snap_cuts_to_beats | ..."}, "arguments": {"type": "object", "description": "add_component: {componentId, start, end | duration, params, zIndex?, keyframes?, formats?, ref?}; start / end are {seconds} or {wordId, edge?, offset?}. update_component: {instanceId, params (merge patch), formats? (merge patch per format), start?, end?}. remove_component: {instanceId}. add_music: {mood: calm | wonder | drive, gainDB?, start?, duration?} (to the end of the film, ducked under speech). add_sound: {kind: whoosh | impact | pop | rise | tick | shimmer, start: {seconds} | {wordId}, gainDB?}. update_audio / remove_audio: {eventId, ...}. snap_cuts_to_beats: {maxShift?} moves every scene change (and the transition across it) onto the add_music bed's nearest beat, keeping it on its word (default up to half a beat, at most 0.35 s)."}}, "required": ["tool", "arguments"]}}, "label": {"type": "string", "description": "the undo step's name"}, "ifRevision": {"type": "number"}}"#,
        "author_transcript" => r#"{"text": {"type": "string", "description": "the narration"}, "seconds": {"type": "number", "description": "how long the narration runs, when the voice's pace is known (default: an estimate from the letters)"}, "turns": {"type": "array", "description": "a conversation instead of text", "items": {"type": "object", "properties": {"speaker": {"type": "string"}, "text": {"type": "string"}, "gap": {"type": "number"}}}}, "language": {"type": "string", "description": "e.g. tr, en"}}"#,
        "set_theme" => r#"{"preset": {"type": "string", "enum": ["midnight", "editorial", "meadow", "noir", "candy", "sunset", "glacier"]}, "paper": {"type": "string"}, "ink": {"type": "string"}, "accent": {"type": "string"}, "accent2": {"type": "string"}, "accentInk": {"type": "string"}, "look": {"description": "the film's finish over every frame: a preset (film | golden | monochrome | silent | storybook | paper | ink | vhs | glossy | scope), none, or an object merged onto the current look (preset? as its base; null removes a key): tone {lift, knee, contrast, split}, grade {exposure, contrast, saturation, warmth}, bloom {threshold, intensity, radius, halation}, lens {chromatic, distortion, vignette}, grain {amount, size, hold, chroma}, texture {kind: paper | scanlines | halftone, amount}, shutter {angle, samples}, weave, hold, matte", "anyOf": [{"type": "string"}, {"type": "object"}]}}"#,
        "synthesize_speech" => r#"{"lang": {"type": "string", "description": "e.g. tr, en"}, "text": {"type": "string", "description": "instead of the transcript"}, "voice": {"type": "string"}, "voices": {"type": "object", "description": "{speakerId: voice}"}, "seed": {"type": "number"}, "rate": {"type": "number", "description": "0.6 (slow) to 1.5 (brisk); 1 = calm narration"}, "bed": {"type": "string", "enum": ["calm", "wonder", "drive"], "description": "music under the speech"}}"#,
        "find_background" => r#"{"query": {"type": "string"}, "url": {"type": "string"}, "file": {"type": "string"}, "provider": {"type": "string", "enum": ["unsplash", "pexels"]}, "motion": {"type": "string"}, "atmosphere": {"type": "string"}, "grade": {"type": "string"}, "start": {"type": "number"}, "duration": {"type": "number"}}"#,
        "check_film" => r#"{"format": {"type": "string", "enum": ["9:16", "16:9", "1:1", "4:5"], "description": "check the film in another frame shape"}}"#,
        "preview_frames" => r#"{"times": {"type": "array", "items": {"type": "number"}, "description": "seconds on the timeline; omit to look once inside every distinct stretch of the film (at most 12)"}, "scale": {"type": "number", "description": "0.1-1 of the frame size; chosen to fit the sheet when omitted"}, "format": {"type": "string", "enum": ["9:16", "16:9", "1:1", "4:5"], "description": "look at the film in another frame shape (its formats overrides applied)"}, "elements": {"type": "boolean", "description": "also list what each HTML scene shows, piece by piece: elements [{what, x, y, w, h}] in the scene's 1080-wide pixels, to compare edges and gaps as numbers"}, "name": {"type": "string", "description": "names this look's sheet and frames (<name>-sheet.png; default frame); a look under another name is kept, so two rounds can be compared"}}"#,
        "import_image" => r#"{"page": {"type": "string", "description": "an http(s) page to screenshot"}, "url": {"type": "string", "description": "an image URL"}, "file": {"type": "string", "description": "a local image path"}, "name": {"type": "string", "description": "the file name to keep it under"}, "width": {"type": "number", "description": "page: viewport width, CSS px (default 1280)"}, "height": {"type": "number", "description": "page: viewport height (default 800)"}, "scale": {"type": "number", "description": "page: device pixels per CSS px, 1-3 (default 2)"}, "wait": {"type": "number", "description": "page: ms to wait after load (default 1200)"}, "full": {"type": "boolean", "description": "page: the whole page, not the first screen"}}"#,
        "set_map" => r#"{"name": {"type": "string", "description": "the map's slug (map_<name>); a map of that name is replaced"}, "map": {"type": "object", "description": "the map as data: {projection, ocean, land, border, graticule, camera, countries, moves, labels, animate} (list_components {componentId: 'map_x'} for every field)"}, "at": {"type": "string", "description": "the word id it starts on (default: the film's start)"}, "until": {"type": "string", "description": "the word id it ends on (default: the film's end)"}, "start": {"type": "number"}, "end": {"type": "number"}, "z": {"type": "number"}}"#,
        "set_scene3d" => r#"{"name": {"type": "string", "description": "the scene's slug (scene3d_<name>); a scene of that name is replaced"}, "scene": {"type": "object", "description": "the scene as data: {background, fog, environment, camera, lights, ground, objects, animate} (list_components {componentId: 'scene3d_x'} for every field)"}, "at": {"type": "string", "description": "the word id it starts on (0.12 s before it); without it, start (seconds) or 0"}, "until": {"type": "string", "description": "the word id it ends on; without it, end (seconds) or the film's end"}, "start": {"type": "number"}, "end": {"type": "number"}, "z": {"type": "number", "description": "zIndex among the canvas components"}}"#,
        "update_scene3d" => r#"{"name": {"type": "string"}, "set": {"type": "object", "description": "{path: value}: a path runs through the scene's keys, and under objects (and children) through ids: camera.fov, objects.phone.position, objects.phone.material.color, lights.0.intensity"}, "add": {"type": "array", "description": "objects to add", "items": {"type": "object"}}, "remove": {"type": "array", "description": "ids of objects to take away (and their animate steps)", "items": {"type": "string"}}, "animate": {"type": "array", "description": "the scene's animate steps, replacing the ones it has", "items": {"type": "object"}}}"#,
        "set_scenes" => r#"{"scenes": {"type": "array", "description": "in order", "items": {"type": "object", "properties": {"name": {"type": "string", "description": "the scene's slug (htmlOverlay_<name>)"}, "at": {"type": "string", "description": "the word id the scene starts on; the first scene may leave it out and start at 0"}, "html": {"type": "string"}, "css": {"type": "string", "description": "this scene's own CSS"}, "lead": {"type": "number", "description": "seconds this scene opens before its cut, over the scene before it (an iris, a push)"}, "z": {"type": "number", "description": "zIndex, to sit above the scene it opens over"}, "captionColor": {"type": "string", "description": "the spoken caption word's colour (RRGGBB hex with its leading hash) while this scene is on show, from the scene's palette"}, "timeline": {"type": "string", "description": "a GSAP timeline as a function body run once: (root, gsap, ctx) => a paused timeline; root is the scene's shadow root, ctx {duration, at(wordId) seconds into the scene, vars, width, height}; every frame seeks it to the film's time"}, "vars": {"type": "object", "description": "values the timeline reads as ctx.vars"}}, "required": ["name", "html"]}}, "css": {"description": "CSS every scene shares (a type scale, entrance classes): a string, or several in order"}}"#,
        "undo" => r#"{"expectLabel": {"type": "string"}}"#,
        "import_audio" => r#"{"file": {"type": "string", "description": "a local audio file (wav, m4a, mp3, flac, aiff…)"}, "role": {"type": "string", "enum": ["voice", "music", "sfx"], "description": "default voice"}, "start": {"type": "number", "description": "seconds on the timeline (default 0)"}, "gainDB": {"type": "number"}, "name": {"type": "string"}, "align": {"type": "boolean", "description": "voice: time the transcript's words to it (default true)"}, "replace": {"type": "boolean", "description": "voice: take the place of the narration already in the film (default true; false keeps both)"}, "language": {"type": "string"}, "model": {"type": "string", "description": "Whisper model for align (default base), or tinyasr"}, "sayAs": {"type": "object", "description": "voice: {written: reading} for words it was told to say otherwise (align_transcript)"}, "heard": {"type": "string", "description": "voice: the file check-voice --heard-out wrote for this recording; its words are timed from it and Whisper does not run again"}, "bpm": {"type": "number", "description": "music: the tempo it was made at, when known; the beat is measured within 2 BPM of it (without it, between 60 and 180)"}, "firstBeat": {"type": "number", "description": "music: seconds into the file of the first beat; with bpm, both are taken as told instead of measured"}, "fadeIn": {"type": "number", "description": "music: seconds (default 0.3)"}, "fadeOut": {"type": "number", "description": "music: seconds, at the end of the film (default 1.8)"}, "replace": {"type": "boolean", "description": "voice and music: false keeps the one already there (default true)"}}"#,
        "import_video" => r#"{"file": {"type": "string", "description": "a local video file (mp4, mov, webm…)"}, "name": {"type": "string"}, "fps": {"type": "number", "description": "frames kept per second (default 24)"}, "width": {"type": "number", "description": "frame width in px (default 1080)"}, "start": {"type": "number", "description": "seconds into the file (default 0)"}, "duration": {"type": "number", "description": "seconds to keep (default: to the end, at most 20)"}}"#,
        "render_video" => r#"{"wait": {"type": "boolean", "description": "block until the MP4 is written instead of returning a task"}, "format": {"type": "string", "enum": ["9:16", "16:9", "1:1", "4:5"], "description": "render the film in another frame shape: each component's formats override applies; the MP4 is <name>-16x9.mp4 etc."}}"#,
        "start_from_template" => r#"{"template": {"type": "string", "description": "a template's id; call without template for the list"}, "sections": {"type": "array", "description": "the narration, beat by beat", "items": {"type": "object", "properties": {"beat": {"type": "string"}, "text": {"type": "string"}, "title": {"type": "string", "description": "the chapter's name (a deep-dive chapter's question)"}}, "required": ["beat", "text"]}}, "language": {"type": "string", "description": "e.g. tr, en"}}"#,
        "open_project" => r#"{"path": {"type": "string", "description": "a bundle folder, absolute or next to the open project"}, "create": {"type": "boolean", "description": "make a blank project there when there is none"}, "format": {"type": "string", "enum": ["9:16", "16:9"], "description": "for create (default 9:16)"}}"#,
        "get_task" => r#"{"taskId": {"type": "string"}, "waitSeconds": {"type": "number", "description": "wait up to this long (≤ 60) for it to finish"}}"#,
        "align_transcript" => r#"{"assetId": {"type": "string", "description": "default: the audio on the Voice track"}, "language": {"type": "string", "description": "default: the transcript's language"}, "model": {"type": "string", "description": "Whisper model: tiny | base | small | medium | large-v3-turbo (default base), or tinyasr (when built with it)"}, "words": {"type": "array", "description": "heard words [{text, start, end}] (seconds on the timeline) from another recognizer, instead of running Whisper", "items": {"type": "object"}}, "sayAs": {"type": "object", "description": "{written: reading} for words the voice was told to say otherwise, e.g. {\"ChatGPT\": \"Çet Ci Pi Ti\"}"}, "heard": {"type": "string", "description": "a file of heard words [{text, start, end}], as check-voice --heard-out writes it, instead of running Whisper again"}}"#,
        _ => "{}",
    }
}

const TOOLS: &[ToolSpec] = &[
    ToolSpec { name: "get_project", description: "Project summary: settings, revision, assets, tracks with clips/components/audio, undo state." },
    ToolSpec { name: "get_transcript", description: "Transcript words with ids and times; a window or segmentId on long videos." },
    ToolSpec { name: "find_in_transcript", description: "Phrase search (case/diacritic-insensitive) or kind sweeps: number | filler | pause." },
    ToolSpec { name: "list_components", description: "The built-in component catalog (id, category, what it draws; category? narrows it), design (how to design a film scene by scene — read it first) and howTo for characters and conversations; componentId? returns that component's params." },
    ToolSpec { name: "list_chapters", description: "Chapters in timeline order with the YouTube description and issues." },
    ToolSpec { name: "list_notes", description: "The user's timeline notes." },
    ToolSpec { name: "export_subtitles", description: "SRT / WebVTT of the edited transcript (<= 2 lines, 1-7 s cues)." },
    ToolSpec { name: "get_history", description: "Undo / redo steps newest first: label, by, revision." },
    ToolSpec { name: "apply_edits", description: "Several edit tools as ONE atomic undo step; edits [{tool, arguments}] (<= 200), label?, ifRevision?. Tools include add_component / update_component / remove_component, add_music {mood} / add_sound {kind, start} (generated sound, mixed into the film's one track with the narration) and set_project_settings {name?, width?, height?, fps?, chapterTitles? (false: no chapter title over the picture, for films with their own chapter cards), cast? {name: character | null}} — the cast is the project's characters (see list_components howTo)." },
    ToolSpec { name: "author_transcript", description: "From-zero authoring: create the transcript from plain text (or turns [{speaker, text, gap?}] for a conversation; a negative gap overlaps the previous turn) with TTS-like timing (the stand-in for the TTS job)." },
    ToolSpec { name: "set_map", description: "A map of the world's countries (Natural Earth, public domain), replacing one of the same name: {name, map, at? (word id), until? (word id), start?, end?, z?}. map is data: a projection (mercator, equalEarth), a camera {center: [lon, lat], zoom}, countries to colour and name by ISO A3 code, moves that carry a copy of a country over the globe keeping its true size (on Mercator it shrinks towards the equator), labels at [lon, lat], and animate steps on a word ({target, at, duration, ease, to: {center, zoom, opacity, progress}}). Every move is a function of the film's time." },
    ToolSpec { name: "set_scene3d", description: "A 3D scene drawn with three.js, replacing one of the same name: {name, scene, at? (word id), until? (word id), start?, end?, z?}. scene is data: a camera, lights, a ground, objects (box with rounded edges, sphere, cylinder, cone, torus, capsule, plane, text set in the page's fonts, image, phone with a picture on its screen, group) and animate steps that move the camera or an object on a word ({target, at: word id, duration, ease, to: {position, rotation, scale, opacity, target, fov}}). Every move is a function of the film's time, so the render is the same frame after frame. Returns the scene's id, start and end. See list_components {componentId: 'scene3d_x'} for every field; look at it with preview_frames." },
    ToolSpec { name: "update_scene3d", description: "Changes part of a 3D scene made with set_scene3d: set {path: value} (camera.fov, objects.phone.position, objects.phone.material.color), add [objects], remove [ids], animate [steps] (replaces them). The scene is checked again; nothing changes when it fails." },
    ToolSpec { name: "set_scenes", description: "The film's HTML scenes in one step, replacing the HTML scenes it has: scenes [{name, at (word id), html, css?, lead?, z?, captionColor?, timeline?, vars?}] in order and css? they all share. Each scene starts 0.12 s before its word (the first at 0) and runs to the next one's start, the last to the end of the film; lead opens a scene that many seconds earlier, over the scene before it. When the film has music with a known beat the cuts are put on it (a scene opening over another keeps its lead). Returns each scene's id, start and end in seconds. Call it again with the whole list after any change; sounds and captions stay. Motion CSS cannot carry (a staggered text slam, a scramble, a race of bars) goes in timeline: GSAP code building a paused timeline from elements under root, timed with ctx.at(wordId); it is seeked to every frame, never played." },
    ToolSpec { name: "set_theme", description: "Set the project's visual theme (document data, not engine defaults): preset? (midnight | editorial | meadow | noir | candy | sunset | glacier) and/or overrides paper/ink/accent/accent2/accentInk (hex) and bg.{style} color arrays, and look? — the film's finish laid over every frame of the picture (captions, titles and HTML scenes stay exact on top): a preset (film: photographed, not rendered | golden | monochrome | silent | storybook | paper | ink | vhs | glossy | scope: 2.39 bars for 16:9), none, or an object of overrides (see the look property). Keep each device subtle: none should be noticed on its own. Motion blur (shutter {angle: 180, samples: 8}) and gate weave are the film's choice, off in the presets: the shutter draws each moving frame samples times, only in renders and paused frames. hold 12 draws the picture on twos (paper, ink, stop motion). A palette preset keeps the look. Component colour params still win over the theme." },
    ToolSpec { name: "synthesize_speech", description: "On-device TTS (ONNX): speak the transcript (or text?) in lang, voice?, seed?, rate? (0.6 slow to 1.5 brisk; 1, the default, is calm narration for every voice — the text is spoken sentence by sentence with a breath after each, and captions are re-timed onto the voice; the result reports sentences, wordsPerMinute while speaking and pauseSeconds in total); writes a WAV asset into the bundle, places it on the Voice track and fits the project duration. English uses Phonon; Turkish uses Antalia-2 Mini (a male voice) when tts-models/antalia is staged, and Ahenk Cep (a female voice) when voice names one of its speaking styles (neutral, angry, calm, cheerful, empathetic, sad, surprised) or Antalia is not staged; a Supertonic voice overrides both; Supertonic 3 covers 31 languages with voices M1-M5 / F1-F5 (voices? {speakerId: voice} speaks a transcript authored with turns in one voice per speaker, levelled to one loudness; bed? calm | wonder | drive adds that music under the speech, as apply_edits add_music does): en ko ja ar bg cs da de el es et fi fr hi hr hu id it lt lv nl pl pt ro ru sk sl sv tr uk vi (anything else falls back to <na>)." },
    ToolSpec { name: "find_background", description: "Place a real photo behind the story as a full-frame, moving background. Providers: unsplash (Unsplash License, commercial use, no attribution required) or pexels; a query is searched with UNSPLASH_ACCESS_KEY / PEXELS_API_KEY in the environment. Or pass url (an image URL) or file (a local image path). The image is embedded as a data URI and animated: motion kenburns | zoomin | zoomout | panleft | panright | drift | parallax | ripple | pulse, atmosphere sheen | rain | snow | dust | embers | bokeh | rays | fog | none, grade dark | warm | cool | violet | green | light | none. Motion and atmosphere are inferred from the query when omitted." },
    ToolSpec { name: "export_html", description: "Write the self-contained HTML5 player next to the project (<name>.html): plays anywhere, narration embedded. Returns path, bytes, durationSeconds." },
    ToolSpec { name: "render_video", description: "Render the project to MP4 next to it (<name>.mp4): every frame drawn deterministically at the project fps and encoded by headless Chrome (H.264, else VP9), with the film's sound (AAC, else Opus). Runs in the background: returns a task at once ({taskId, status: working, pollIntervalMs}); get_task {taskId, waitSeconds?} reports progress (frames done / total) and, when completed, the result: path, bytes, durationSeconds and what the file was measured to hold — width, height, fps, frames and sound {integratedLUFS, truePeakDBTP, gainDB, silences [{start, end}] of 0.8 s or more}. The sound is brought to the project's loudness (set_project_settings {loudnessTargetLUFS}, default -14; {normalizeLoudness: false} leaves it as mixed) under its true-peak ceiling, and the numbers are measured on the encoded sound. One render at a time; wait: true blocks until it is done instead." },
    ToolSpec { name: "start_from_template", description: "Start an episode of a recurring format on a fresh project in one undo step: template (an id from this tool's own list: call it without template) and sections [{beat, text, title?}] in the template's beat order (title names the beat's chapter) (hook … cta; mechanism / chapter may repeat), language?. Sets the frame, writes the narration section by section, a chapter per beat, captions and music for the template's energy, and returns the storyboard: each beat's firstWord..lastWord, times, rule, visual (concept | real | type | brand) and the cut into it. Without template: the templates and their beats. Templates are data: a channel adds its own, or replaces a built-in one by its id, with *.json files in the folder SCREENWORDS_TEMPLATES names, a project with files in its bundle's templates/ folder ({id, what, format, length, energy, scene, music, musicGainDB, captions: 'shorts' | {size, y, width} | null, beats: [{id, repeats?, rule, visual, enter}]}, opening on hook and ending on cta)." },
    ToolSpec { name: "open_project", description: "Switch the editor (and every tool) to another project bundle: path (a folder with project.json; a bare name is looked up next to the open project), create: true makes a blank one there (format 9:16 default, or 16:9). Without path: the projects next to the open one, the open one marked. The editor page follows on its own." },
    ToolSpec { name: "get_task", description: "A background task (render_video starts one): {taskId, waitSeconds? (≤ 60, wait for it to finish first)} returns status working | completed | failed, progress {done, total, percent}, elapsedSeconds, and result or error once done. Without taskId: every recent task." },
    ToolSpec { name: "check_film", description: "One verdict on the whole film before render_video: {ok, problems, warnings, durationSeconds, picture: {moments}, sound: {integratedLUFS, truePeakDBTP, voiceSeconds, musicUnderVoiceDB}}. Looks at a moment every second (preview_frames' findings over the whole film: what leaves the frame or sits under a Short's controls, what painted nothing, text over text, footage that freezes or starts late) and measures the sound (words with no voice, words that run past the voice or are timed where it is silent, a level that would clip). problems are faults no viewer should meet: the film is ok only without any. warnings are judgements to make (a bare frame, a still stretch, an overlap, dead air, music less than 8 dB under the voice, a Short without captions or over 180 s). A pipeline with no person in it renders and publishes on ok alone. Takes about as long as a render. format? checks another frame shape." },
    ToolSpec { name: "preview_frames", description: "LOOK at the film before rendering it: draws moments exactly as render_video would and returns sheet (one PNG with every moment side by side, each under its time — open it), frames [{time, path, detail, components [{id, componentId, box}]}], problems (a component runs off the frame or sits against its edge — unless its params say bleed: true — painted nothing, or threw; read from the pixels each component really painted; in an HTML scene, a piece spilling out of its card or pressed against the card's border) overlaps (two placed components covering each other) and sparse (frames that are mostly bare backdrop: detail, the share of the drawn frame with anything on it — on a 9:16 Short, of the part the phone shows clear of YouTube's controls — below 22 % — add a picture made for the topic or a bigger visual). times? [seconds]; without it, one moment inside every distinct stretch of the film. A few seconds per call: check after every round of edits, fix, look again. elements: true adds, for every HTML scene, the box of each piece it shows in the scene's own 1080-wide pixels (the units its CSS is written in): check an alignment or a gap by comparing numbers instead of reading the picture. name keeps this look's sheet apart from the next one." },
    ToolSpec { name: "import_image", description: "Bring a picture into the project: page (an http(s) URL — a screenshot of the real page, width? x height? CSS px at scale? 2, full? for the whole page), url (an image URL) or file (a local image). Saved under media/ in the project; returns src (e.g. media/home.png) for imageOverlay {src} or, in a code overlay, sw.image(ctx, params.image, x, y, w, h, {radius, fit, focus, zoom})." },
    ToolSpec { name: "import_audio", description: "Bring a recorded or generated sound into the film: file (WAV, AIFF, or any format Chrome plays: MP3, M4A, OGG, FLAC; it is converted to 48 kHz WAV, music keeping its stereo, and kept as a file under the project's media/, so project.json stays small), role voice | music | sfx (default voice), start? seconds, gainDB?, name?. A voice becomes the transcript's audio and, unless align is false, its words are timed to it (align_transcript); the film is lengthened to fit. Music takes the place of the music there (replace: false keeps both), runs to the end of the film and fades out (fadeIn 0.3 s, fadeOut 1.8 s unless given), and its beat is measured from the recording so snap_cuts_to_beats and set_scenes can cut on it: bpm (the tempo it was made at, when known) narrows the search, bpm with firstBeat is taken as told. Returns assetId, eventId, durationSeconds, the alignment (voice) or bpm, firstBeat, beatClarity and fullUntilSeconds (music: where it ends or fades for good — it should outlast the voice). A new voice takes the place of the narration already in the film, whose embedded audio leaves the project (replace: false keeps both)." },
    ToolSpec { name: "import_video", description: "Bring footage into the film (an AI-generated clip, B-roll): file (a format Chrome plays: MP4 or WebM with H.264, VP9 or AV1), fps? (default 24), width? (default 1080), start? / duration? seconds (at most 20 s are kept). The clip is written as still frames under media/<name>/ and played frame by frame by the videoClip component (deterministic in renders, embedded on export). Returns frames (the src list), fps, durationSeconds, width, height, and the add_component call to place it." },
    ToolSpec { name: "align_transcript", description: "Time the transcript's words to their audio: Whisper (run here: the model is fetched once into ~/.screenwords/models; model? default base, language? default the transcript's) hears the voice, and its words — misspelled, split or merged as they may be — are aligned letter by letter onto the words you wrote, so captions and word anchors land on the voice. Or pass words [{text, start, end}] from another recognizer, or heard: the file check-voice --heard-out wrote when it heard this recording (import_audio takes heard too), so one recording is recognized once. sayAs {written: reading} gives words the voice was told to say otherwise (ChatGPT read as Çet Ci Pi Ti), so they match as said. Returns coverage (share of letters paired), interpolatedWords and differences [{wordId, at, written, said?, heard, agreement, distance}]: every word heard otherwise than written — the voice misread it or the recognizer misheard it (numbers said as words come back as digits); listen to those, and re-record the lines that are really wrong." },
    ToolSpec { name: "undo", description: "One undo step; expectLabel? refuses unless the step has this label." },
    ToolSpec { name: "redo", description: "One redo step." },
];

/// The server's own `SCREENWORDS_MCP_TOKEN`: unset or blank means "draw a
/// random token"; otherwise it must be 16-128 characters of `A-Z a-z 0-9 - _`
/// (it is printed inside the ready line and compared with the Bearer header).
pub fn fixed_token(value: Option<&str>) -> Result<Option<String>, String> {
    let Some(token) = value.map(str::trim).filter(|t| !t.is_empty()) else {
        return Ok(None);
    };
    let ok_chars = token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    if !(16..=128).contains(&token.len()) || !ok_chars {
        return Err("SCREENWORDS_MCP_TOKEN must be 16-128 characters of A-Z a-z 0-9 - _".into());
    }
    Ok(Some(token.to_string()))
}

impl McpServer {
    pub fn new(document: Document) -> (Arc<McpServer>, String) {
        Self::new_shared(std::sync::Arc::new(Mutex::new(document)), None)
    }

    pub fn new_shared(
        document: std::sync::Arc<Mutex<Document>>,
        bundle_path: Option<std::path::PathBuf>,
    ) -> (Arc<McpServer>, String) {
        Self::new_with_token(document, bundle_path, None)
    }

    /// Like `new_shared`, with the Bearer token chosen by the caller: `Some`
    /// (already checked by `fixed_token`) stays the same across restarts, so
    /// an MCP client configured once keeps working; `None` draws a fresh one.
    pub fn new_with_token(
        document: std::sync::Arc<Mutex<Document>>,
        bundle_path: Option<std::path::PathBuf>,
        fixed: Option<String>,
    ) -> (Arc<McpServer>, String) {
        // Noted now, at the start, to tell later whether the program was rebuilt since.
        let _ = outdated_build();
        // Token: 32 hex chars of entropy, printed in ready.json.
        let mut seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x51ED270B)
            ^ (std::process::id() as u64) << 32;
        let mut token = String::new();
        for _ in 0..32 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            token.push(format!("{:x}", seed % 16).chars().next().unwrap());
        }
        let session_id = format!("sess-{:016x}", seed);
        let server = Arc::new(McpServer {
            document,
            place: Arc::new(Mutex::new(bundle_path)),
            token: fixed.unwrap_or(token),
            session_id,
        });
        let ready = serde_ready(&server);
        (server, ready)
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }
}

/// One spoken segment of a multi-speaker transcript.
struct Turn {
    /// The words with their punctuation.
    text: String,
    voice: String,
    speaker: String,
    /// The authored pause before the segment (negative overlaps), if any.
    gap: Option<f64>,
}

/// The segments of a transcript authored with turns, each with the voice
/// its speaker maps to. Empty when no word carries a speaker.
fn speaker_segments(p: &crate::project::Project, voices: &Value, fallback: &str) -> Vec<Turn> {
    let Some(t) = p.transcripts().first() else { return Vec::new() };
    let words = t.get("words").and_then(Value::as_array).unwrap_or(&[]);
    if !words.iter().any(|w| w.get("speaker").is_some()) {
        return Vec::new();
    }
    let by_id: std::collections::HashMap<&str, &Value> =
        words.iter().filter_map(|w| Some((w.get("id")?.as_str()?, w))).collect();
    let mut out = Vec::new();
    for seg in t.get("segments").and_then(Value::as_array).unwrap_or(&[]) {
        let ids = seg.get("wordIds").and_then(Value::as_array).unwrap_or(&[]);
        let ws: Vec<&Value> = ids.iter().filter_map(|id| by_id.get(id.as_str()?).copied()).collect();
        let text = ws.iter().filter_map(|w| w.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join(" ");
        let speaker = ws
            .first()
            .and_then(|w| w.get("speaker"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let voice = voices.get(&speaker).and_then(Value::as_str).unwrap_or(fallback).to_string();
        let gap = seg.get("gap").and_then(|g| g.as_f64().or_else(|| g.as_i64().map(|v| v as f64)));
        out.push(Turn { text, voice, speaker, gap });
    }
    out
}

/// The pause before a segment when the script gives none, the way people
/// take turns: a short breath inside a turn; between speakers an answer
/// follows a question quickly and other replies a little later, varied so
/// the rhythm never sounds metronomic.
fn natural_gap(index: usize, prev: Option<&Turn>, this: &Turn) -> f64 {
    let Some(prev) = prev else { return 0.0 };
    if prev.speaker == this.speaker {
        return 0.16;
    }
    let base = if prev.text.trim_end().ends_with('?') { 0.2 } else { 0.32 };
    // Deterministic jitter in [-0.08, 0.08] from the segment index.
    let h = (index as u32).wrapping_mul(2_654_435_761) >> 16;
    base + (h % 1000) as f64 / 1000.0 * 0.16 - 0.08
}

/// Speak each segment in its own voice and lay them on one track: the
/// model's leading and trailing near-silence is trimmed, every clip is
/// levelled to one speech loudness, segments follow with their authored or
/// natural gap, and an overlapping one (negative gap) is mixed over the
/// previous voice through a soft limiter. Returns each segment's
/// `(start, duration)` window like a chunked backend does.
fn synthesize_turns(
    lang: &str,
    turns: &[Turn],
    seed: u32,
    pace: crate::tts::Pace,
) -> Result<(crate::tts::Audio, crate::tts::ChunkWindows), String> {
    let mut samples: Vec<f32> = Vec::new();
    let mut rate = 0u32;
    let mut windows = Vec::new();
    let mut cursor = 0.0f64;
    for (i, turn) in turns.iter().enumerate() {
        let audio = crate::tts::synthesize(lang, &turn.text, &turn.voice, seed, pace)?;
        if rate == 0 {
            rate = audio.rate;
        } else if audio.rate != rate {
            return Err(format!("voice '{}' speaks at {} Hz, the others at {rate} Hz", turn.voice, audio.rate));
        }
        let r = rate as f64;
        let dur = audio.samples.len() as f64 / r;
        let (a, b) = speech_span(&audio.samples, rate, 0.0, dur);
        let a = (a - 0.03).max(0.0);
        let b = (b + 0.06).min(dur);
        let mut clip = audio.samples[(a * r) as usize..((b * r) as usize).max((a * r) as usize)].to_vec();
        crate::audio::level_speech(&mut clip, rate, 0.1);
        let gap = turn.gap.unwrap_or_else(|| natural_gap(i, i.checked_sub(1).map(|j| &turns[j]), turn));
        let start = if i == 0 { 0.0 } else { (cursor + gap).max(0.0) };
        let s0 = (start * r) as usize;
        if samples.len() < s0 + clip.len() {
            samples.resize(s0 + clip.len(), 0.0);
        }
        for (k, v) in clip.iter().enumerate() {
            samples[s0 + k] += v;
        }
        let len = clip.len() as f64 / r;
        windows.push((start, len));
        cursor = cursor.max(start + len);
    }
    for s in samples.iter_mut() {
        *s = crate::audio::soft_limit(*s);
    }
    Ok((crate::tts::Audio { samples, rate: rate.max(1) }, windows))
}

/// The spoken part of a TTS chunk window: an energy-based trim of the
/// near-silence the model emits before and after the sentence. 20 ms
/// analysis frames; a frame counts as speech when its peak passes 6% of the
/// chunk's own peak, so a quiet voice trims as tightly as a loud one.
fn speech_span(samples: &[f32], rate: u32, wa: f64, wd: f64) -> (f64, f64) {
    let rate = rate as usize;
    let a = ((wa * rate as f64) as usize).min(samples.len());
    let b = (((wa + wd) * rate as f64) as usize).min(samples.len());
    if a >= b {
        return (wa, wa + wd);
    }
    let win = (rate / 50).max(1);
    let peak = samples[a..b].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    let thresh = peak * 0.06;
    let n = (b - a) / win;
    let loud = |i: usize| {
        let s = a + i * win;
        let e = (s + win).min(b);
        samples[s..e].iter().fold(0.0f32, |m, x| m.max(x.abs())) > thresh
    };
    let first = (0..n).find(|&i| loud(i));
    let last = (0..n).rev().find(|&i| loud(i));
    match (first, last) {
        (Some(f), Some(l)) if l > f => (
            wa + f as f64 * win as f64 / rate as f64,
            wa + (l + 1) as f64 * win as f64 / rate as f64,
        ),
        _ => (wa, wa + wd),
    }
}

fn serde_ready(server: &McpServer) -> String {    // The ready.json first line the scripts expect.
    format!(
        "{{\"port\":__PORT__,\"project\":{{\"name\":\"{}\"}},\"token\":\"{}\",\"url\":\"http://127.0.0.1:__PORT__/mcp\"}}",
        server.document.lock().unwrap().project().name().replace('"', "\\\""),
        server.token
    )
}

fn rpc_ok(id: &Value, result: Value) -> String {
    let mut r = Value::obj();
    r.set("jsonrpc", Value::str("2.0"));
    r.set("id", id.clone());
    r.set("result", result);
    r.to_string()
}

fn rpc_error(id: &Value, code: i64, message: &str) -> String {
    let mut r = Value::obj();
    r.set("jsonrpc", Value::str("2.0"));
    r.set("id", id.clone());
    let mut e = Value::obj();
    e.set("code", Value::Int(code));
    e.set("message", Value::str(message));
    r.set("error", e);
    r.to_string()
}

/// Handles one HTTP request against the MCP endpoint (JSON responses; SSE not
/// needed for single answers).
pub fn handle_mcp(server: &Arc<McpServer>, request: &Request) -> Response {
    if request.path != "/mcp" {
        return Response::text(404, "not found");
    }
    if request.method != "POST" {
        return Response::text(405, "POST only");
    }
    let auth = request.header("authorization").unwrap_or("");
    let Some(token) = auth.strip_prefix("Bearer ").map(str::trim) else {
        return Response::text(401, "missing or invalid Authorization: Bearer token");
    };
    if token != server.token {
        return Response::text(403, "HTTP 403: check the token / URL");
    }
    follow_disk(&server.place, &server.document);
    let body = match String::from_utf8(request.body.clone()).ok().and_then(|s| Value::parse(&s).ok()) {
        Some(v) => v,
        None => return Response::text(400, "Bad Request: body is not JSON-RPC"),
    };
    let id = body.get("id").cloned().unwrap_or(Value::Null);
    let Some(method) = body.get("method").and_then(Value::as_str).map(str::to_string) else {
        return Response::json(200, rpc_error(&id, -32600, "not a JSON-RPC request"));
    };
    let params = body.get("params").cloned().unwrap_or_else(Value::obj);

    match method.as_str() {
        "initialize" => {
            let mut response = Response::json(200, rpc_ok(&id, initialize_result()));
            response
                .extra_headers
                .push(("Mcp-Session-Id".into(), server.session_id().to_string()));
            response
        }
        "ping" => Response::json(200, rpc_ok(&id, Value::obj())),
        "notifications/initialized" | "notifications/cancelled" => Response::json(202, String::new()),
        "tools/list" => Response::json(200, rpc_ok(&id, tools_list_result())),
        "tasks/get" => match params.get("taskId").and_then(Value::as_str).and_then(crate::tasks::get) {
            Some(task) => Response::json(200, rpc_ok(&id, task)),
            None => Response::json(200, rpc_error(&id, -32602, "unknown taskId")),
        },
        "tasks/list" => {
            let mut r = Value::obj();
            r.set("tasks", crate::tasks::list());
            Response::json(200, rpc_ok(&id, r))
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            let arguments = params.get("arguments").cloned().unwrap_or_else(Value::obj);
            // Rendering and previewing take minutes and only read: they work
            // on a copy, so the editor (and other tools) are not locked out
            // while Chrome draws frames.
            let outcome = if READ_ONLY_SLOW_TOOLS.contains(&name.as_str()) {
                let snapshot = server.document.lock().unwrap().project().clone();
                call_tool(server, &mut Document::new(snapshot), &name, &arguments)
            } else {
                let mut doc = server.document.lock().unwrap();
                call_tool(server, &mut doc, &name, &arguments)
            };
            match outcome {
                Ok(mut result) => {
                    // An editor left running across a rebuild keeps answering
                    // with the old program: say so where the caller reads.
                    if let Some(note) = outdated_build() {
                        if result.as_object().is_some() {
                            result.set("editorOutdated", Value::str(&note));
                        }
                    }
                    let mut r = Value::obj();
                    r.set("isError", Value::Bool(false));
                    r.set(
                        "content",
                        Value::Array(vec![{
                            let mut c = Value::obj();
                            c.set("type", Value::str("text"));
                            c.set("text", Value::str(&result.to_string_pretty(false)));
                            c
                        }]),
                    );
                    Response::json(200, rpc_ok(&id, r))
                }
                Err(e) => {
                    let mut r = Value::obj();
                    r.set("isError", Value::Bool(true));
                    r.set(
                        "content",
                        Value::Array(vec![{
                            let mut c = Value::obj();
                            c.set("type", Value::str("text"));
                            c.set("text", Value::str(&error_value(&e).to_string_pretty(false)));
                            c
                        }]),
                    );
                    Response::json(200, rpc_ok(&id, r))
                }
            }
        }
        other => Response::json(200, rpc_error(&id, -32601, &format!("unknown method {other}"))),
    }
}

/// When another process changed the bundle (`screenwords call --project`
/// while the editor has it open), the open document takes that state: the
/// revision on disk is ahead of its own. Its undo history starts over.
pub fn follow_disk(place: &Place, document: &Mutex<Document>) {
    let Some(bundle) = place.lock().unwrap().clone() else { return };
    let on_disk = std::fs::read_to_string(bundle.join("revision.json"))
        .ok()
        .and_then(|text| Value::parse(&text).ok())
        .and_then(|v| v.get("revision").and_then(Value::as_i64))
        .unwrap_or(0) as u64;
    let mut doc = document.lock().unwrap();
    if on_disk > doc.revision() {
        if let Ok(project) = crate::project::load_bundle(&bundle) {
            *doc = Document::new(project);
        }
    }
}

/// When this program's file was last written, as it was when the process
/// started (None where the file cannot be read).
fn build_time() -> Option<std::time::SystemTime> {
    std::fs::metadata(std::env::current_exe().ok()?).ok()?.modified().ok()
}

/// Says so when the program's file on disk is newer than the one this
/// process was started from: it was rebuilt, and this editor still runs the
/// old code until it is started again.
pub fn outdated_build() -> Option<String> {
    static STARTED_FROM: std::sync::OnceLock<Option<std::time::SystemTime>> = std::sync::OnceLock::new();
    let started = (*STARTED_FROM.get_or_init(build_time))?;
    let now = build_time()?;
    (now > started).then(|| "this editor was started from an older build of screenwords than the one now on disk: restart it (screenwords app <project>) to use the new one".to_string())
}

/// A refused tool call as the caller reads it: `{error, message}`.
fn error_value(e: &EditError) -> Value {
    let mut err = Value::obj();
    err.set("error", Value::str(e.code()));
    err.set("message", Value::str(&e.message()));
    err
}

/// One tool call on a bundle with no editor running (`screenwords call
/// --project`): load, call, write back. A render waits for its MP4, since
/// a background task would end with the process.
pub fn call_on_bundle(bundle: &std::path::Path, tool: &str, args: &Value) -> Result<Value, Value> {
    let refused = |message: String| error_value(&EditError::Validation { path: "project".into(), message });
    let project = crate::project::load_bundle(bundle).map_err(refused)?;
    let (server, _) = McpServer::new_shared(Arc::new(Mutex::new(Document::new(project))), Some(bundle.to_path_buf()));
    let mut args = args.clone();
    if tool == "render_video" {
        args.set("wait", Value::Bool(true));
    }
    let mut doc = server.document.lock().unwrap();
    call_tool(&server, &mut doc, tool, &args).map_err(|e| error_value(&e))
}

/// The version of the tool surface: the tools' names and the arguments each
/// takes, which callers (an agent's prompts, a channel's pipeline) are
/// written against. It goes up by one when a tool or an argument is taken
/// away or changes its meaning; adding a tool or an argument leaves it. A
/// caller written for one number works with every binary that says the same
/// number. The surface itself is recorded in tests/golden/tools.json, and
/// `cargo test` fails when it changes without the record — and without this
/// number, when the change takes something away.
pub const TOOLS_VERSION: i64 = 1;

/// The tool surface as data: {toolsVersion, tools: {name: [argument names]},
/// edits: [the tools apply_edits takes]}, names sorted.
pub fn tool_surface() -> Value {
    let mut names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
    names.sort_unstable();
    let mut tools = Value::obj();
    for name in names {
        let mut args: Vec<String> = Value::parse(tool_properties(name)).ok().and_then(|p| p.as_object().map(|o| o.iter().map(|(k, _)| k.clone()).collect())).unwrap_or_default();
        args.sort_unstable();
        tools.set(name, Value::Array(args.iter().map(|a| Value::str(a)).collect()));
    }
    let mut surface = Value::obj();
    surface.set("toolsVersion", Value::Int(TOOLS_VERSION));
    surface.set("tools", tools);
    surface.set("edits", Value::Array(crate::edits::EDIT_TOOLS.iter().map(|t| Value::str(t)).collect()));
    surface
}

/// What a caller written for the surface `was` would miss in `is`: tools and
/// arguments that are gone.
pub fn surface_losses(was: &Value, is: &Value) -> Vec<String> {
    let tools = |v: &Value| -> Vec<(String, Vec<String>)> {
        v.get("tools").and_then(Value::as_object).unwrap_or(&[]).iter().map(|(name, args)| (name.clone(), args.as_array().unwrap_or(&[]).iter().filter_map(Value::as_str).map(str::to_string).collect())).collect()
    };
    let now = tools(is);
    let edits = |v: &Value| -> Vec<String> { v.get("edits").and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_str).map(str::to_string).collect() };
    let kept = edits(is);
    let mut gone: Vec<String> = edits(was).into_iter().filter(|e| !kept.contains(e)).map(|e| format!("the edit {e}")).collect();
    for (name, args) in tools(was) {
        match now.iter().find(|(n, _)| *n == name) {
            None => gone.push(format!("the tool {name}")),
            Some((_, kept)) => gone.extend(args.iter().filter(|a| !kept.contains(a)).map(|a| format!("{name}'s argument {a}"))),
        }
    }
    gone
}

/// The `initialize` result: also answered by the stdio proxy while the
/// editor is still starting, so both must say the same.
pub fn initialize_result() -> Value {
    let mut info = Value::obj();
    info.set("name", Value::str("screenwords"));
    info.set("version", Value::str(crate::VERSION));
    info.set("toolsVersion", Value::Int(TOOLS_VERSION));
    let mut caps = Value::obj();
    caps.set("tools", Value::obj());
    let mut result = Value::obj();
    result.set("protocolVersion", Value::str(PROTOCOL_VERSION));
    result.set("capabilities", caps);
    result.set("serverInfo", info);
    result
}

/// The `tools/list` result, from the one tool table (the proxy lists the same
/// tools before the editor answers).
pub fn tools_list_result() -> Value {
    let tools: Vec<Value> = TOOLS
        .iter()
        .map(|t| {
            let mut o = Value::obj();
            o.set("name", Value::str(t.name));
            o.set("description", Value::str(t.description));
            let mut schema = Value::obj();
            schema.set("type", Value::str("object"));
            schema.set("properties", Value::parse(tool_properties(t.name)).unwrap_or_else(|_| Value::obj()));
            o.set("inputSchema", schema);
            o
        })
        .collect();
    let mut result = Value::obj();
    result.set("tools", Value::Array(tools));
    // MCP 2026-07-28 caching: the list is the same for every caller and
    // changes only with the binary, so a client may keep it for an hour.
    result.set("ttlMs", Value::Int(TOOLS_TTL_MS));
    result.set("cacheScope", Value::str("public"));
    result
}

const TOOLS_TTL_MS: i64 = 3_600_000;

/// The document-local tool dispatch (single-edit tools route through
/// `apply_edits` so every change is one undo step, like the app).
///
/// `pub(crate)` because the web editor's `/api/synthesize` drives the same
/// tool: one implementation of narration for MCP and the UI.
pub(crate) fn call_tool(server: &McpServer, doc: &mut Document, name: &str, args: &Value) -> Result<Value, EditError> {
    match name {
        "get_project" => Ok(project_summary(doc)),
        "get_transcript" => reads::get_transcript(doc.project(), args),
        "find_in_transcript" => reads::find_in_transcript(doc.project(), args),
        "list_chapters" => Ok(reads::list_chapters(doc.project())),
        "list_notes" => {
            let include = args.get("includeResolved").and_then(Value::as_bool).unwrap_or(false);
            Ok(reads::list_notes(doc.project(), include))
        }
        "export_subtitles" => reads::export_subtitles(doc.project(), args),
        "get_history" => Ok(reads::get_history(doc, args.get("limit").and_then(Value::as_i64).map(|l| l as usize))),
        "export_html" | "render_video" => {
            let Some(base) = server.bundle() else {
                return Err(EditError::Validation {
                    path: "project".into(),
                    message: "exporting needs an on-disk project (screenwords app or screenwords mcp <bundle>)".into(),
                });
            };
            let project = in_format(doc.project(), args)?;
            if name == "export_html" {
                return crate::ui::export_player(&project, &base).map_err(|message| EditError::Validation { path: "project".into(), message });
            }
            if args.get("wait").and_then(Value::as_bool) == Some(true) {
                return crate::ui::render_video(&project, &base, &|_, _| {}).map_err(|message| EditError::Validation { path: "project".into(), message });
            }
            if let Some(id) = crate::tasks::running("render_video") {
                return Err(EditError::Validation { path: "project".into(), message: format!("a render is already running: get_task {{taskId: \"{id}\"}}") });
            }
            let id = crate::tasks::spawn("render_video", move |progress| crate::ui::render_video(&project, &base, progress));
            Ok(crate::tasks::get(&id).unwrap_or_else(Value::obj))
        }
        "open_project" => open_project(server, doc, args),
        "start_from_template" => {
            let r = crate::templates::start(doc, server.bundle().as_deref(), args)?;
            persist(server, doc);
            Ok(r)
        }
        "get_task" => match args.get("taskId").and_then(Value::as_str) {
            None => {
                let mut r = Value::obj();
                r.set("tasks", crate::tasks::list());
                Ok(r)
            }
            Some(id) => {
                let wait = args.get("waitSeconds").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 60.0);
                crate::tasks::wait(id, std::time::Duration::from_secs_f64(wait))
                    .ok_or_else(|| EditError::NotFound { path: "taskId".into(), message: format!("no task '{id}' (get_task without taskId lists them)") })
            }
        },
        "check_film" => {
            let Some(base) = server.bundle() else {
                return Err(EditError::Validation { path: "project".into(), message: "this needs an on-disk project (screenwords app <project>)".into() });
            };
            crate::check::check(&in_format(doc.project(), args)?, &base).map_err(|message| EditError::Validation { path: name.to_string(), message })
        }
        "preview_frames" | "import_image" => {
            let Some(base) = server.bundle() else {
                return Err(EditError::Validation {
                    path: "project".into(),
                    message: "this needs an on-disk project (screenwords app <project>)".into(),
                });
            };
            let out = if name == "preview_frames" {
                crate::preview::preview_frames(&in_format(doc.project(), args)?, &base, args)
            } else {
                crate::preview::import_image(&base, args, &|url| fb_fetch(url, &[]).map_err(|e| e.message()))
            };
            out.map_err(|message| EditError::Validation { path: name.to_string(), message })
        }
        "list_components" => {
            if let Some(id) = args.get("componentId").and_then(Value::as_str) {
                if !crate::catalog::exists(id) {
                    return Err(EditError::NotFound { path: "componentId".into(), message: crate::catalog::not_found_message(id) });
                }
                return Ok(crate::catalog::describe(id));
            }
            let only = args.get("category").and_then(Value::as_str);
            let mut items = Vec::new();
            for id in crate::catalog::all_ids() {
                let category = crate::catalog::category_of(id).unwrap_or("other");
                if only.is_some_and(|c| c != category) {
                    continue;
                }
                let mut o = Value::obj();
                o.set("componentId", Value::str(id));
                o.set("category", Value::str(category));
                if let Some(draws) = crate::catalog::draws(id) {
                    o.set("draws", Value::str(draws));
                }
                items.push(o);
            }
            let mut r = Value::obj();
            r.set("components", Value::Array(items));
            r.set("design", Value::str(crate::catalog::DESIGN_HOW_TO));
            r.set("howTo", Value::str(crate::catalog::HOW_TO));
            Ok(r)
        }
        "author_transcript" => {
            let result = doc.apply_edits(
                Some("author_transcript"),
                args.get("ifRevision").and_then(Value::as_i64).map(|r| r as u64),
                &[EditOp::new("author_transcript", args.clone())],
            )?;
            persist(server, doc);
            let mut r = Value::obj();
            r.set("revision", Value::Int(result.revision as i64));
            Ok(r)
        }
        "apply_edits" => {
            let edits: Vec<EditOp> = args
                .get("edits")
                .and_then(Value::as_array)
                .ok_or_else(|| EditError::Validation { path: "edits".into(), message: "required".into() })?
                .iter()
                .map(|e| {
                    EditOp::new(
                        e.get("tool").and_then(Value::as_str).unwrap_or(""),
                        e.get("arguments").cloned().unwrap_or_else(Value::obj),
                    )
                })
                .collect();
            let label = args.get("label").and_then(Value::as_str);
            let if_revision = args.get("ifRevision").and_then(Value::as_i64).map(|r| r as u64);
            let result = doc.apply_edits(label, if_revision, &edits)?;
            persist(server, doc);
            let mut r = Value::obj();
            r.set("revision", Value::Int(result.revision as i64));
            r.set(
                "createdIds",
                Value::Array(result.created_ids.iter().map(|(n, id)| {
                    let mut pair = Value::obj();
                    pair.set(n.as_str(), Value::str(id));
                    pair
                }).collect()),
            );
            // Every id the batch made, in edit order, so a follow-up
            // update_component / remove_component needs no ref and no re-read.
            r.set(
                "created",
                Value::Array(result.created.iter().map(|(index, tool, id)| {
                    let mut one = Value::obj();
                    one.set("edit", Value::Int(*index as i64));
                    one.set("tool", Value::str(tool));
                    one.set("id", Value::str(id));
                    one
                }).collect()),
            );
            if !result.removed_ids.is_empty() {
                r.set(
                    "removedIds",
                    Value::Array(result.removed_ids.iter().map(|id| Value::str(id)).collect()),
                );
            }
            if !result.warnings.is_empty() {
                r.set("warnings", Value::Array(result.warnings.iter().map(|w| Value::str(w)).collect()));
            }
            Ok(r)
        }
        "set_map" | "set_scene3d" | "update_scene3d" => {
            let result = doc.apply_edits(Some(name), None, &[EditOp::new(name, args.clone())])?;
            persist(server, doc);
            let project = doc.project();
            let wanted = format!("{}{}", if name == "set_map" { "map_" } else { "scene3d_" }, args.get("name").and_then(Value::as_str).unwrap_or(""));
            let mut r = Value::obj();
            r.set("revision", Value::Int(result.revision as i64));
            if let Some(c) = project.tracks().iter().flat_map(|t| t.components().to_vec()).find(|c| c.get("componentId").and_then(Value::as_str) == Some(wanted.as_str())) {
                r.set("id", c.get("id").cloned().unwrap_or(Value::Null));
                if let Some((start, end)) = project.component_window(&c) {
                    r.set("start", Value::from_f64((start.seconds() * 100.0).round() / 100.0));
                    r.set("end", end.map(|e| Value::from_f64((e.seconds() * 100.0).round() / 100.0)).unwrap_or(Value::Null));
                }
            }
            if !result.warnings.is_empty() {
                r.set("warnings", Value::Array(result.warnings.iter().map(|w| Value::str(w)).collect()));
            }
            Ok(r)
        }
        "set_scenes" => {
            let result = doc.apply_edits(Some("set_scenes"), None, &[EditOp::new("set_scenes", args.clone())])?;
            persist(server, doc);
            let project = doc.project();
            let scenes = project
                .tracks()
                .iter()
                .flat_map(|t| t.components().to_vec())
                .filter(|c| c.get("componentId").and_then(Value::as_str).unwrap_or("").starts_with("htmlOverlay_"))
                .filter_map(|c| {
                    let (start, end) = project.component_window(&c)?;
                    let mut one = Value::obj();
                    one.set("name", Value::str(&c.get("componentId")?.as_str()?["htmlOverlay_".len()..]));
                    one.set("id", c.get("id")?.clone());
                    one.set("start", Value::from_f64((start.seconds() * 100.0).round() / 100.0));
                    one.set("end", Value::from_f64((end?.seconds() * 100.0).round() / 100.0));
                    Some(one)
                })
                .collect();
            let mut r = Value::obj();
            r.set("revision", Value::Int(result.revision as i64));
            r.set("scenes", Value::Array(scenes));
            if !result.warnings.is_empty() {
                r.set("warnings", Value::Array(result.warnings.iter().map(|w| Value::str(w)).collect()));
            }
            Ok(r)
        }
        "set_theme" => {
            doc.apply_edits(Some("set_theme"), None, &[EditOp::new("set_theme", args.clone())])?;
            persist(server, doc);
            let mut applied = doc
                .project()
                .root
                .get("settings")
                .and_then(|s| s.get("theme"))
                .cloned()
                .unwrap_or_else(Value::obj);
            applied.set("revision", Value::Int(doc.revision() as i64));
            Ok(applied)
        }
        "synthesize_speech" => {
            let lang = args.get("lang").and_then(Value::as_str).unwrap_or("en").to_string();
            let voice = args.get("voice").and_then(Value::as_str).unwrap_or("easton").to_string();
            let seed = args.get("seed").and_then(Value::as_i64).unwrap_or(42) as u32;
            let pace = match args.get("rate").and_then(|r| r.as_f64().or_else(|| r.as_i64().map(|n| n as f64))) {
                Some(rate) => crate::tts::Pace::new(rate).map_err(|message| EditError::Validation { path: "rate".into(), message })?,
                None => crate::tts::Pace::NARRATION,
            };
            // bed: a quiet music bed under the speech — the generated music
            // add_music places ('ambient' is the calm mood), checked before
            // the minutes of synthesis rather than after.
            let bed = args.get("bed").and_then(Value::as_str).map(|b| if b == "ambient" { "calm" } else { b });
            if let Some(mood) = bed.filter(|m| !crate::audio::MOODS.contains(m)) {
                return Err(EditError::Validation { path: "bed".into(), message: format!("'{mood}' is not a mood (one of: {})", crate::audio::MOODS.join(", ")) });
            }
            let text = match args.get("text").and_then(Value::as_str) {
                Some(t) => t.to_string(),
                None => {
                    let p = doc.project();
                    let mut words: Vec<String> = Vec::new();
                    for t in p.transcripts() {
                        for w in t.get("words").and_then(Value::as_array).unwrap_or(&Vec::new()) {
                            if let Some(x) = w.get("text").and_then(Value::as_str) {
                                words.push(x.to_string());
                            }
                        }
                    }
                    if words.is_empty() {
                        return Err(EditError::Validation {
                            path: "text".into(),
                            message: "no transcript; pass text".into(),
                        });
                    }
                    words.join(" ")
                }
            };
            // A conversation (`voices: {speaker: voice}` over a transcript
            // authored with turns): every segment is spoken by its speaker's
            // voice, and its window feeds the same sentence alignment below.
            let turns = args
                .get("voices")
                .filter(|v| matches!(v, Value::Object(_)))
                .map(|voices| speaker_segments(doc.project(), voices, &voice))
                .filter(|t| !t.is_empty());
            // The voices it is read in stay with the project: the Script panel
            // shows them and the next take sounds the same.
            let spoken_voices = match (&turns, args.get("voices")) {
                (Some(_), Some(voices)) => voices.clone(),
                _ => {
                    let mut one = Value::obj();
                    one.set("narrator", Value::str(&voice));
                    one
                }
            };
            let crate::tts::Speech { audio, sentences: chunk_windows, words: word_spans } = match turns {
                // Several voices are levelled and trimmed into one take, which
                // moves every word; their times are not carried through.
                Some(turns) => synthesize_turns(&lang, &turns, seed, pace).map(|(audio, sentences)| crate::tts::Speech { audio, sentences, words: None }),
                None => crate::tts::synthesize_timed(&lang, &text, &voice, seed, pace),
            }
            .map_err(|e| EditError::Validation { path: "lang".into(), message: format!("tts failed: {e}") })?;
            if server.bundle().is_none() {
                return Err(EditError::Validation {
                    path: "lang".into(),
                    message: "speech needs an on-disk project (screenwords app)".into(),
                });
            }
            // The speech lives in the document, like the photo backgrounds:
            // a data URI, no sidecar file. A bundle opened anywhere (or copied
            // alone) still plays and renders.
            let wav = crate::tts::wav::wav_bytes(&audio.samples, audio.rate);
            let duration = audio.samples.len() as f64 / audio.rate as f64;
            let mut root = doc.project().root.clone();
            if let Some(settings) = root.get_mut("settings") {
                let mut kept = settings.get("voices").filter(|v| matches!(v, Value::Object(_))).cloned().unwrap_or_else(Value::obj);
                for (speaker, name) in spoken_voices.as_object().unwrap_or(&[]) {
                    if name.as_str().is_some() {
                        kept.set(speaker, name.clone());
                    }
                }
                settings.set("voices", kept);
            }
            let mut asset = Value::obj();
            let asset_id = format!("ast_{lang}");
            asset.set("id", Value::str(&asset_id));
            asset.set("kind", Value::str("audio"));
            asset.set("duration", crate::rational::RationalTime::from_seconds(duration, 1000).to_json());
            let mut source = Value::obj();
            source.set(
                "dataUri",
                Value::str(&format!("data:audio/wav;base64,{}", crate::render::base64_encode(&wav))),
            );
            asset.set("source", source);
            let mut assets: Vec<Value> = root.get("assets").and_then(Value::as_array).map(|a| a.to_vec()).unwrap_or_default();
            assets.retain(|a| a.get("id").and_then(Value::as_str) != Some(&asset_id));
            assets.push(asset);
            root.set("assets", Value::Array(assets));
            // voice-track event covering the narration
            let mut event = Value::obj();
            event.set("assetId", Value::str(&asset_id));
            event.set("duration", crate::rational::RationalTime::from_seconds(duration, 1000).to_json());
            event.set("fadeIn", crate::rational::RationalTime::ZERO.to_json());
            event.set("fadeOut", crate::rational::RationalTime::ZERO.to_json());
            event.set("gainDB", Value::from_f64(0.0));
            event.set("id", Value::str(&format!("aud_narration_{lang}")));
            event.set("loop", Value::Bool(false));
            event.set("role", Value::str("voice"));
            event.set("sourceStart", crate::rational::RationalTime::ZERO.to_json());
            event.set("start", crate::rational::RationalTime::ZERO.to_json());
            if let Some(tracks) = root.get_mut("tracks").and_then(Value::as_array_mut) {
                let idx = tracks
                    .iter()
                    .position(|t| t.get("role").and_then(Value::as_str) == Some("voice"))
                    .or_else(|| tracks.iter().position(|t| t.get("kind").and_then(Value::as_str) == Some("audio")));
                if let Some(i) = idx {
                    let tr = &mut tracks[i];
                    let mut events = tr.get("audioEvents").cloned().unwrap_or(Value::Array(Vec::new()));
                    if let Value::Array(list) = &mut events {
                        list.retain(|e| e.get("id").and_then(Value::as_str) != Some(event.get("id").and_then(Value::as_str).unwrap_or("")));
                        list.push(event);
                    }
                    tr.set("audioEvents", events);
                }
            }
            // Fit the timeline to the real speech. Every voice speaks sentence
            // by sentence with exactly known audio windows, so each SENTENCE
            // is mapped to its true window (piecewise-linear through the
            // boundaries) and captions land on the voice. Only when the
            // spoken sentences and the transcript's segments differ in number
            // (speech of a text other than the transcript) is one global
            // factor used instead.
            let segs: Vec<(f64, f64)> = root
                .get("transcripts")
                .and_then(Value::as_array)
                .and_then(|ts| ts.first())
                .and_then(|t| t.get("segments"))
                .and_then(Value::as_array)
                .map(|ss| {
                    ss.iter()
                        .map(|g| {
                            let s0 = g.get("start").and_then(|x| x.get("value")).and_then(Value::as_f64).unwrap_or(0.0) / 1000.0;
                            let e0 = g.get("end").and_then(|x| x.get("value")).and_then(Value::as_f64).unwrap_or(0.0) / 1000.0;
                            (s0, e0)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let speech_end = segs.last().map(|(_, e)| *e).unwrap_or(0.0);
            // A sentence's window is its full audio span, including the
            // near-silence the model emits around it. Mapping onto the raw
            // window stretched every sentence over speech + pause, so captions
            // drifted late by up to the pause length. Trim each window to the
            // spoken part first; the pause then lands between sentences,
            // where no word needs it.
            let piecewise: Vec<((f64, f64), (f64, f64))> = if chunk_windows.len() == segs.len() {
                segs.iter()
                    .zip(chunk_windows.iter())
                    .map(|(seg, (start, length))| (*seg, speech_span(&audio.samples, audio.rate, *start, *length)))
                    .collect()
            } else {
                Vec::new()
            };
            let map_time = |secs: f64| -> f64 {
                if !piecewise.is_empty() {
                    // inside a sentence: linear to its window; in the gaps
                    // between sentences: carry the boundary offset
                    for ((s0, e0), (na, nb)) in &piecewise {
                        if secs <= *e0 + 1e-9 {
                            if secs < *s0 {
                                // before this sentence's start (a gap): clamp to window start
                                return *na;
                            }
                            let k = if (*e0 - *s0).abs() > 1e-9 { (secs - *s0) / (*e0 - *s0) } else { 0.0 };
                            return na + (nb - *na) * k;
                        }
                    }
                    let ((_, e0), (_, nb)) = piecewise[piecewise.len() - 1];
                    let _ = e0;
                    return nb + (secs - speech_end).max(0.0);
                }
                if speech_end > 0.05 && duration > 0.05 {
                    secs * (duration / speech_end)
                } else {
                    secs
                }
            };
            let rescale_doc = |root: &mut Value| {
                let scale_time = |t: &mut Value| {
                    let number = |x: &Value| x.as_f64().or_else(|| x.as_i64().map(|v| v as f64));
                    if let Some(ms) = t.get("value").and_then(&number) {
                        let mapped = map_time(ms / 1000.0) * 1000.0;
                        // integer ticks: the document model stores whole ms
                        *t.get_mut("value").unwrap() = Value::Int(mapped.round() as i64);
                    }
                };
                if let Some(ts) = root.get_mut("transcripts").and_then(Value::as_array_mut) {
                    for t in ts {
                        if let Some(words) = t.get_mut("words").and_then(Value::as_array_mut) {
                            for w in words {
                                if let Some(st) = w.get_mut("start") { scale_time(st); }
                                if let Some(en) = w.get_mut("end") { scale_time(en); }
                            }
                        }
                        if let Some(ss) = t.get_mut("segments").and_then(Value::as_array_mut) {
                            for seg in ss {
                                if let Some(st) = seg.get_mut("start") { scale_time(st); }
                                if let Some(en) = seg.get_mut("end") { scale_time(en); }
                            }
                        }
                    }
                }
                if let Some(chs) = root.get_mut("chapters").and_then(Value::as_array_mut) {
                    for c in chs {
                        if c.get("time").map(|t| t.get("seconds").is_some()).unwrap_or(false) {
                            if let Some(v) = c.get("time").and_then(|t| t.get("seconds")).and_then(Value::as_f64) {
                                let mapped = map_time(v);
                                *c.get_mut("time").unwrap().get_mut("seconds").unwrap() = Value::from_f64((mapped * 100.0).round() / 100.0);
                            }
                        }
                    }
                }
                if let Some(tracks) = root.get_mut("tracks").and_then(Value::as_array_mut) {
                    for tr in tracks {
                        if let Some(clips) = tr.get_mut("clips").and_then(Value::as_array_mut) {
                            for cl in clips {
                                let number = |x: &Value| x.as_f64().or_else(|| x.as_i64().map(|v| v as f64));
                                let start_s = cl
                                    .get("timelineStart")
                                    .and_then(|t| t.get("value"))
                                    .and_then(&number)
                                    .map(|ms| ms / 1000.0);
                                if let Some(st) = cl.get_mut("timelineStart") {
                                    scale_time(st);
                                }
                                // A duration stretches over the window it covers,
                                // measured from the clip's own timeline start.
                                if let Some(d) = cl.get_mut("sourceRange").and_then(|r| r.get_mut("duration")) {
                                    if let Some(ms) = d.get("value").and_then(&number) {
                                        let base = start_s.unwrap_or(0.0);
                                        let new_dur =
                                            (map_time(base + ms / 1000.0) - map_time(base)).max(0.0);
                                        *d.get_mut("value").unwrap() =
                                            Value::Int((new_dur * 1000.0).round() as i64);
                                    }
                                }
                            }
                        }
                        if let Some(comps) = tr.get_mut("components").and_then(Value::as_array_mut) {
                            for c in comps {
                                let anchored = c.get("timing")
                                    .and_then(|t| t.get("start"))
                                    .map(|x| x.get("wordId").is_some() || x.get("anchor").is_some())
                                    .unwrap_or(false);
                                if anchored { continue; }
                                if let Some(timing) = c.get_mut("timing") {
                                    let number = |x: &Value| x.as_f64().or_else(|| x.as_i64().map(|v| v as f64));
                                    // Read the start before writing: the duration's
                                    // factor depends on where the component begins.
                                    let start_s = timing
                                        .get("start")
                                        .and_then(|t| t.get("value"))
                                        .and_then(&number)
                                        .map(|ms| ms / 1000.0);
                                    if let Some(s) = start_s {
                                        *timing.get_mut("start").unwrap().get_mut("value").unwrap() =
                                            Value::Int((map_time(s) * 1000.0).round() as i64);
                                    }
                                    if let Some(ms) = timing.get("duration").and_then(|t| t.get("value")).and_then(&number) {
                                        let base = start_s.unwrap_or(0.0);
                                        let new_dur =
                                            (map_time(base + ms / 1000.0) - map_time(base)).max(0.0);
                                        *timing.get_mut("duration").unwrap().get_mut("value").unwrap() =
                                            Value::Int((new_dur * 1000.0).round() as i64);
                                    }
                                    if let Some(ms) = timing.get("end").and_then(|t| t.get("value")).and_then(&number) {
                                        *timing.get_mut("end").unwrap().get_mut("value").unwrap() =
                                            Value::Int((map_time(ms / 1000.0) * 1000.0).round() as i64);
                                    }
                                }
                            }
                        }
                        if let Some(evs) = tr.get_mut("audioEvents").and_then(Value::as_array_mut) {
                            for e in evs {
                                if e.get("id").and_then(Value::as_str)
                                    == Some(&format!("aud_narration_{lang}")) { continue; }
                                let number = |x: &Value| x.as_f64().or_else(|| x.as_i64().map(|v| v as f64));
                                let start_s = e
                                    .get("start")
                                    .and_then(|t| t.get("value"))
                                    .and_then(&number)
                                    .map(|ms| ms / 1000.0);
                                if let Some(st) = e.get_mut("start") {
                                    scale_time(st);
                                }
                                if let Some(ms) = e.get("duration").and_then(|t| t.get("value")).and_then(&number) {
                                    let base = start_s.unwrap_or(0.0);
                                    let new_dur =
                                        (map_time(base + ms / 1000.0) - map_time(base)).max(0.0);
                                    *e.get_mut("duration").unwrap().get_mut("value").unwrap() =
                                        Value::Int((new_dur * 1000.0).round() as i64);
                                }
                            }
                        }
                    }
                }
            };
            if speech_end > 0.05 {
                rescale_doc(&mut root);
            }
            // Word-exact sync: write the true time of every word straight into
            // the transcript. English force-aligns the known words to the
            // audio; a voice that reports its own word times (Turkish) is
            // taken at its word. Only when the count matches the transcript —
            // otherwise the sentence-exact mapping above stands.
            let doc_words: Vec<String> = root
                .get("transcripts")
                .and_then(Value::as_array)
                .and_then(|ts| ts.first())
                .and_then(|t| t.get("words"))
                .and_then(Value::as_array)
                .map(|ws| ws.iter().filter_map(|w| w.get("text").and_then(Value::as_str).map(str::to_string)).collect())
                .unwrap_or_default();
            let exact = if lang == "en" {
                let spoken_count = crate::tts::en_phonon::normalize_english(&text).split_whitespace().count();
                (doc_words.len() == spoken_count && !doc_words.is_empty())
                    .then(|| crate::tts::align::Aligner::new().and_then(|mut a| a.align(&audio.samples, &doc_words)).ok())
                    .flatten()
                    .map(|spans| spans.into_iter().map(|(a, b)| (a as f64, b as f64)).collect::<Vec<(f64, f64)>>())
            } else {
                word_spans.filter(|spans| spans.len() == doc_words.len() && !spans.is_empty())
            };
            if let Some(spans) = &exact {
                set_word_times(&mut root, spans);
            }
            // The story ends with the audio, or with the last spoken word
            // when the aligner put one past the tail sample.
            let mut total = duration;
            if let Some(words) = root
                .get("transcripts")
                .and_then(Value::as_array)
                .and_then(|ts| ts.first())
                .and_then(|t| t.get("words"))
                .and_then(Value::as_array)
            {
                for w in words {
                    if let Some(e) = w.get("end").and_then(|x| x.get("value")).and_then(Value::as_f64) {
                        total = total.max(e / 1000.0);
                    }
                }
            }
            if let Some(settings) = root.get_mut("settings") {
                settings.set(
                    "targetDuration",
                    crate::rational::RationalTime::from_seconds(total, 1000).to_json(),
                );
            }
            doc.set_root(root);
            // One bed per film: asking again with speech re-made adds none.
            let has_music = doc.project().tracks().iter().any(|t| t.audio_events().iter().any(|e| e.get("role").and_then(Value::as_str) == Some("music")));
            if let Some(mood) = bed.filter(|_| !has_music) {
                let mut music = Value::obj();
                music.set("mood", Value::str(mood));
                doc.apply_edits(Some("music bed"), None, &[EditOp::new("add_music", music)])?;
            }
            persist(server, doc);
            let mut r = Value::obj();
            r.set("assetId", Value::str(&asset_id));
            r.set("embedded", Value::Bool(true));
            r.set("bytes", Value::Int(wav.len() as i64));
            r.set("durationSeconds", Value::from_f64((duration * 100.0).round() / 100.0));
            r.set("sampleRate", Value::Int(audio.rate as i64));
            r.set("lang", Value::str(&lang));
            r.set("voice", Value::str(&voice));
            // How it was read, for a caller that cannot listen: the pace
            // while speaking and the silence between sentences.
            let speaking: f64 = chunk_windows.iter().map(|w| w.1).sum();
            let spoken_words = text.split_whitespace().count() as f64;
            r.set("sentences", Value::Int(chunk_windows.len() as i64));
            r.set("wordTiming", Value::str(if exact.is_some() { "exact" } else { "spread within each sentence" }));
            if speaking > 0.0 {
                r.set("wordsPerMinute", Value::Int((spoken_words / speaking * 60.0).round() as i64));
                r.set("pauseSeconds", Value::from_f64(((duration - speaking).max(0.0) * 100.0).round() / 100.0));
            }
            Ok(r)
        }
        "find_background" => {
            let r = find_background(doc, args)?;
            persist(server, doc);
            Ok(r)
        }
        "import_audio" => {
            let r = import_audio(doc, server.bundle().as_deref(), args)?;
            persist(server, doc);
            Ok(r)
        }
        "import_video" => {
            let Some(base) = server.bundle() else {
                return Err(bad("project", "this needs an on-disk project (screenwords app <project>)"));
            };
            import_video(&base, args)
        }
        "align_transcript" => {
            let r = align_transcript(doc, server.bundle().as_deref(), args)?;
            persist(server, doc);
            Ok(r)
        }
        "undo" => {
            let label = doc.undo(args.get("expectLabel").and_then(Value::as_str))?;
            persist(server, doc);
            let mut r = Value::obj();
            r.set("undone", Value::str(&label));
            r.set("revision", Value::Int(doc.revision() as i64));
            Ok(r)
        }
        "redo" => {
            let label = doc.redo()?;
            persist(server, doc);
            let mut r = Value::obj();
            r.set("redone", Value::str(&label));
            r.set("revision", Value::Int(doc.revision() as i64));
            Ok(r)
        }
        other => Err(EditError::Unsupported {
            path: "name".into(),
            message: format!(
                "'{other}' needs the media stack; this server hosts the document-local tools"
            ),
        }),
    }
}

fn fb_err(path: &str, message: impl Into<String>) -> EditError {
    EditError::Validation { path: path.into(), message: message.into() }
}

fn fb_url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push_str("%20"),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn fb_parse_url(url: &str) -> Result<(bool, String, u16, String), EditError> {
    let (https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err(fb_err("url", format!("unsupported URL '{url}'; use http(s)")));
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() {
        return Err(fb_err("url", "missing host"));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (
            h.to_string(),
            p.parse::<u16>().map_err(|_| fb_err("url", format!("bad port in '{authority}'")))?,
        ),
        None => (authority.to_string(), if https { 443 } else { 80 }),
    };
    Ok((https, host, port, path))
}

fn fb_resolve_location(base: &str, location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_string();
    }
    if let Ok((https, host, port, _)) = fb_parse_url(base) {
        let scheme = if https { "https" } else { "http" };
        let default_port = (https && port == 443) || (!https && port == 80);
        let authority = if default_port {
            host
        } else {
            format!("{host}:{port}")
        };
        if location.starts_with('/') {
            return format!("{scheme}://{authority}{location}");
        }
        return format!("{scheme}://{authority}/{location}");
    }
    location.to_string()
}

/// One HTTPS (or HTTP) GET. TLS is done in-process with rustls and the webpki
/// roots, so no external binary is involved.
fn fb_get_once(url: &str, headers: &[(String, String)]) -> Result<(Vec<u8>, Option<String>), EditError> {
    let (https, host, port, path) = fb_parse_url(url)?;
    let addr = format!("{host}:{port}");
    let sock = addr
        .to_socket_addrs()
        .map_err(|e| fb_err("url", format!("cannot resolve {host}: {e}")))?
        .next()
        .ok_or_else(|| fb_err("url", format!("no address for {host}")))?;
    let stream = std::net::TcpStream::connect_timeout(&sock, Duration::from_secs(10))
        .map_err(|e| fb_err("url", format!("cannot connect to {host}: {e}")))?;
    stream.set_read_timeout(Some(Duration::from_secs(25))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(10))).ok();

    let mut request = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: screenwords/0.7 background-fetch\r\nAccept: image/*,*/*\r\nConnection: close\r\n"
    );
    for (k, v) in headers {
        request.push_str(&format!("{k}: {v}\r\n"));
    }
    request.push_str("\r\n");

    let raw = if https {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let config = rustls::ClientConfig::builder()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let name = rustls::pki_types::ServerName::try_from(host.clone())
            .map_err(|_| fb_err("tls", "invalid TLS server name"))?;
        let conn = rustls::ClientConnection::new(Arc::new(config), name)
            .map_err(|e| fb_err("tls", format!("TLS setup failed: {e}")))?;
        let mut tls = rustls::StreamOwned::new(conn, stream);
        tls.write_all(request.as_bytes())
            .and_then(|_| tls.flush())
            .map_err(|e| fb_err("tls", format!("TLS write failed: {e}")))?;
        let mut buf = Vec::new();
        tls.read_to_end(&mut buf)
            .map_err(|e| fb_err("tls", format!("TLS read failed: {e}")))?;
        buf
    } else {
        let mut plain = stream;
        plain
            .write_all(request.as_bytes())
            .and_then(|_| plain.flush())
            .map_err(|e| fb_err("url", format!("write failed: {e}")))?;
        let mut buf = Vec::new();
        plain
            .read_to_end(&mut buf)
            .map_err(|e| fb_err("url", format!("read failed: {e}")))?;
        buf
    };

    let resp = crate::http::parse_response(&raw)
        .map_err(|e| fb_err("url", format!("bad HTTP response: {e}")))?;
    if (300..400).contains(&resp.status) {
        if let Some(loc) = resp.header("location") {
            return Ok((Vec::new(), Some(loc.to_string())));
        }
        return Err(fb_err("url", format!("redirect {} without Location", resp.status)));
    }
    if !(200..300).contains(&resp.status) {
        return Err(fb_err("url", format!("HTTP {}", resp.status)));
    }
    Ok((resp.body, None))
}

fn fb_fetch(url: &str, headers: &[(String, String)]) -> Result<Vec<u8>, EditError> {
    let mut current = url.to_string();
    for _ in 0..5 {
        let (body, next) = fb_get_once(&current, headers)?;
        match next {
            Some(location) => current = fb_resolve_location(&current, &location),
            None => {
                if body.len() > 4 * 1024 * 1024 {
                    return Err(fb_err("url", "image is larger than 4 MB; pick a smaller size"));
                }
                return Ok(body);
            }
        }
    }
    Err(fb_err("url", "too many redirects"))
}

/// Picks the first portrait result out of a Pexels or Unsplash search response.
fn fb_provider_image(provider: &str, body: &str) -> Result<(String, String, String), EditError> {
    let v = Value::parse(body).map_err(|_| fb_err("provider", "the provider returned invalid JSON"))?;
    if provider == "unsplash" {
        let first = v
            .get("results")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .ok_or_else(|| fb_err("query", "no Unsplash photo matched the query"))?;
        let url = first
            .get("urls")
            .and_then(|u| u.get("regular"))
            .and_then(Value::as_str)
            .ok_or_else(|| fb_err("provider", "Unsplash result has no image URL"))?;
        let credit = first
            .get("user")
            .and_then(|u| u.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("Unsplash contributor");
        let link = first
            .get("links")
            .and_then(|l| l.get("html"))
            .and_then(Value::as_str)
            .unwrap_or("");
        Ok((url.to_string(), credit.to_string(), link.to_string()))
    } else {
        let first = v
            .get("photos")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .ok_or_else(|| fb_err("query", "no Pexels photo matched the query"))?;
        let url = first
            .get("src")
            .and_then(|s| s.get("large2x").or_else(|| s.get("portrait")).or_else(|| s.get("original")))
            .and_then(Value::as_str)
            .ok_or_else(|| fb_err("provider", "Pexels result has no image URL"))?;
        let credit = first.get("photographer").and_then(Value::as_str).unwrap_or("Pexels contributor");
        let link = first.get("url").and_then(Value::as_str).unwrap_or("");
        Ok((url.to_string(), credit.to_string(), link.to_string()))
    }
}

fn fb_infer_motion(query: &str) -> &'static str {
    let q = query.to_lowercase();
    if q.contains("driv") || q.contains("road") || q.contains("travel") || q.contains("train") {
        "panleft"
    } else if q.contains("ocean") || q.contains("wave") || q.contains("calm") || q.contains("lake") {
        "drift"
    } else if q.contains("product") || q.contains("studio") || q.contains("architecture") {
        "parallax"
    } else if q.contains("water") || q.contains("rain") || q.contains("reflection") {
        "ripple"
    } else {
        "kenburns"
    }
}

fn fb_infer_atmosphere(query: &str) -> &'static str {
    let q = query.to_lowercase();
    if q.contains("rain") || q.contains("storm") || q.contains("umbrella") {
        "rain"
    } else if q.contains("snow") || q.contains("winter") || q.contains("ski") {
        "snow"
    } else if q.contains("fire") || q.contains("ember") || q.contains("lava") || q.contains("candle") {
        "embers"
    } else if q.contains("night") || q.contains("city") || q.contains("neon") || q.contains("traffic") {
        "bokeh"
    } else if q.contains("forest") || q.contains("sun") || q.contains("light") || q.contains("window") {
        "rays"
    } else if q.contains("desert") || q.contains("dust") || q.contains("sand") || q.contains("fog") || q.contains("mist") {
        "dust"
    } else {
        "sheen"
    }
}

fn find_background(doc: &mut Document, args: &Value) -> Result<Value, EditError> {
    let provider = args.get("provider").and_then(Value::as_str).unwrap_or("unsplash").to_lowercase();
    let grade = args.get("grade").and_then(Value::as_str).unwrap_or("dark").to_lowercase();
    if !["dark", "warm", "cool", "violet", "green", "light", "none"].contains(&grade.as_str()) {
        return Err(fb_err("grade", "grade must be dark, warm, cool, violet, green, light or none"));
    }
    let motion_arg = args.get("motion").and_then(Value::as_str).unwrap_or("").to_lowercase();
    let atmo_arg = args.get("atmosphere").and_then(Value::as_str).unwrap_or("").to_lowercase();

    let mut credit = String::new();
    let mut source = String::new();
    let is_file = args.get("file").and_then(Value::as_str).is_some();
    let image_url: String;

    if let Some(file) = args.get("file").and_then(Value::as_str) {
        image_url = file.to_string();
    } else if let Some(url) = args.get("url").and_then(Value::as_str) {
        image_url = url.to_string();
    } else {
        let query = args.get("query").and_then(Value::as_str).unwrap_or("").trim();
        if query.is_empty() {
            return Err(fb_err("query", "pass query (with an API key), url, or file"));
        }
        let orientation = args.get("orientation").and_then(Value::as_str).unwrap_or("portrait");
        let (key_env, host, path, header_name) = if provider == "unsplash" {
            (
                "UNSPLASH_ACCESS_KEY",
                "api.unsplash.com",
                format!("/search/photos?query={}&orientation={}&per_page=1", fb_url_encode(query), orientation),
                "Authorization",
            )
        } else if provider == "pexels" {
            (
                "PEXELS_API_KEY",
                "api.pexels.com",
                format!("/v1/search?query={}&orientation={}&per_page=1", fb_url_encode(query), orientation),
                "Authorization",
            )
        } else {
            return Err(fb_err("provider", "provider must be unsplash or pexels"));
        };
        let key = std::env::var(key_env)
            .map_err(|_| fb_err("provider", format!("{key_env} is not set; pass url or file instead")))?;
        let auth = if provider == "unsplash" {
            format!("Client-ID {key}")
        } else {
            key
        };
        let body = fb_fetch(&format!("https://{host}{path}"), &[(header_name.to_string(), auth)])?;
        let text = String::from_utf8_lossy(&body);
        let (u, c, l) = fb_provider_image(&provider, &text)?;
        image_url = u;
        credit = c;
        source = l;
    }

    let bytes = if is_file {
        std::fs::read(&image_url).map_err(|e| fb_err("file", format!("cannot read {image_url}: {e}")))?
    } else {
        let fetched = fb_fetch(&image_url, &[])?;
        let head = &fetched[..fetched.len().min(64)];
        let text = String::from_utf8_lossy(head).to_lowercase();
        if text.contains("<!doctype") || text.contains("<html") {
            return Err(fb_err("url", "that URL is a page, not an image; use the image URL or query"));
        }
        fetched
    };
    if bytes.len() > 4 * 1024 * 1024 {
        return Err(fb_err("url", "image is larger than 4 MB"));
    }
    let mime = if bytes.starts_with(&[0xFF, 0xD8]) {
        "image/jpeg"
    } else if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        "image/png"
    } else if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    };
    let data_uri = format!("data:{mime};base64,{}", crate::render::base64_encode(&bytes));

    let start = args.get("start").and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
    let duration = args
        .get("duration")
        .and_then(Value::as_f64)
        .unwrap_or_else(|| doc.project().settings().target_duration().map(|t| t.seconds()).unwrap_or(6.0))
        .max(0.1);

    let query_text = args.get("query").and_then(Value::as_str).unwrap_or("");
    let motion = if motion_arg.is_empty() {
        fb_infer_motion(query_text).to_string()
    } else {
        motion_arg
    };
    if !["kenburns", "zoomin", "zoomout", "panleft", "panright", "drift", "parallax", "ripple", "pulse"]
        .contains(&motion.as_str())
    {
        return Err(fb_err(
            "motion",
            "motion must be kenburns, zoomin, zoomout, panleft, panright, drift, parallax, ripple or pulse",
        ));
    }
    let atmosphere = if atmo_arg.is_empty() {
        fb_infer_atmosphere(query_text).to_string()
    } else {
        atmo_arg
    };
    if !["sheen", "rain", "snow", "dust", "embers", "bokeh", "rays", "fog", "none"]
        .contains(&atmosphere.as_str())
    {
        return Err(fb_err(
            "atmosphere",
            "atmosphere must be sheen, rain, snow, dust, embers, bokeh, rays, fog or none",
        ));
    }
    let intensity = args.get("intensity").and_then(Value::as_f64).unwrap_or(0.7).clamp(0.0, 1.5);

    let mut params = Value::obj();
    params.set("image", Value::str(&data_uri));
    params.set("grade", Value::str(&grade));
    params.set("motion", Value::str(&motion));
    params.set("atmosphere", Value::str(&atmosphere));
    params.set("intensity", Value::from_f64(intensity));
    params.set("style", Value::str("gradientWaves"));
    params.set("mode", Value::str(if grade == "light" { "light" } else { "dark" }));

    let mut add = Value::obj();
    add.set("componentId", Value::str("gradientBackground"));
    add.set("start", Value::from_f64(start));
    add.set("duration", Value::from_f64(duration));
    add.set("params", params);
    doc.apply_edits(Some("find_background"), None, &[EditOp::new("add_component", add)])?;

    let id = doc
        .project()
        .components()
        .iter()
        .rev()
        .find(|c| {
            c.get("componentId").and_then(Value::as_str) == Some("gradientBackground")
                && c.get("params").and_then(|p| p.get("image")).is_some()
        })
        .and_then(|c| c.get("id"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let mut r = Value::obj();
    r.set("componentId", Value::str(&id));
    r.set(
        "provider",
        Value::str(if is_file { "file" } else if source.is_empty() && credit.is_empty() { "url" } else { &provider }),
    );
    r.set("credit", Value::str(&credit));
    r.set("source", Value::str(&source));
    r.set("bytes", Value::Int(bytes.len() as i64));
    r.set("grade", Value::str(&grade));
    r.set("motion", Value::str(&motion));
    r.set("atmosphere", Value::str(&atmosphere));
    r.set("intensity", Value::from_f64(intensity));
    r.set("start", Value::from_f64(start));
    r.set("duration", Value::from_f64(duration));
    r.set(
        "license",
        Value::str("Unsplash License / Pexels License: free for commercial use, attribution not required (credit appreciated)."),
    );
    r.set("revision", Value::Int(doc.revision() as i64));
    Ok(r)
}

/// Writes the document back to its bundle, like the app does on every change.
/// Writes `(start, end)` seconds onto the transcript's words, in order, and
/// makes every segment span exactly its own words.
/// Tools that only read the project and run for a long time (headless
/// Chrome): served from a snapshot instead of holding the document lock.
const READ_ONLY_SLOW_TOOLS: [&str; 4] = ["render_video", "export_html", "preview_frames", "check_film"];

/// Seconds the picture stays after the narration ends: the closing card
/// holds while the music fades out (its 1.8 s fade ends with the film).
/// Half a second cut the ending short, a still frame and gone (Halil, 4 Dec 2026).
const VOICE_TAIL_S: f64 = 2.0;

/// Where the last voice event ends on the timeline, if there is one.
fn voice_end(root: &Value) -> Option<f64> {
    let secs = |e: &Value, k: &str| e.get(k).and_then(crate::rational::RationalTime::from_json).map(|r| r.seconds());
    root.get("tracks")?
        .as_array()?
        .iter()
        .filter_map(|t| t.get("audioEvents").and_then(Value::as_array))
        .flatten()
        .filter(|e| e.get("role").and_then(Value::as_str) == Some("voice"))
        .filter_map(|e| Some(secs(e, "start").unwrap_or(0.0) + secs(e, "duration")?))
        .reduce(f64::max)
}

fn set_word_times(root: &mut Value, spans: &[(f64, f64)]) {
    let Some(transcript) = root.get_mut("transcripts").and_then(Value::as_array_mut).and_then(|ts| ts.first_mut()) else {
        return;
    };
    let ms = |seconds: f64| Value::Int((seconds * 1000.0).round() as i64);
    let mut times: std::collections::HashMap<String, (f64, f64)> = std::collections::HashMap::new();
    if let Some(words) = transcript.get_mut("words").and_then(Value::as_array_mut) {
        for (word, (start, end)) in words.iter_mut().zip(spans) {
            for (key, at) in [("start", start), ("end", end)] {
                if let Some(value) = word.get_mut(key).and_then(|t| t.get_mut("value")) {
                    *value = ms(*at);
                }
            }
            if let Some(id) = word.get("id").and_then(Value::as_str) {
                times.insert(id.to_string(), (*start, *end));
            }
        }
    }
    for segment in transcript.get_mut("segments").and_then(Value::as_array_mut).into_iter().flatten() {
        let own: Vec<(f64, f64)> = segment
            .get("wordIds")
            .and_then(Value::as_array)
            .map(|ids| ids.iter().filter_map(|id| times.get(id.as_str()?).copied()).collect())
            .unwrap_or_default();
        let (Some(first), Some(last)) = (own.first(), own.last()) else {
            continue;
        };
        for (key, at) in [("start", first.0), ("end", last.1)] {
            if let Some(value) = segment.get_mut(key).and_then(|t| t.get_mut("value")) {
                *value = ms(at);
            }
        }
    }
}

fn bad(path: &str, message: impl Into<String>) -> EditError {
    EditError::Validation { path: path.into(), message: message.into() }
}

fn arg_f64(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(|x| x.as_f64().or_else(|| x.as_i64().map(|v| v as f64)))
}

pub(crate) fn temp_path(stem: &str, ext: &str) -> std::path::PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    std::env::temp_dir().join(format!("screenwords-{stem}-{}-{stamp}.{ext}", std::process::id()))
}

/// Any audio file as mono samples and their rate.
pub fn audio_samples(path: &std::path::Path) -> Result<(Vec<f32>, u32), String> {
    crate::audio::decode_wav(&audio_file_as_wav(path, false)?).ok_or_else(|| format!("{} did not convert to 16-bit PCM WAV", path.display()))
}

/// Any audio file as 16-bit PCM WAV bytes at 48 kHz (decoded by Chrome
/// unless it already is 16-bit PCM WAV): a voice or an effect as one
/// channel, music with its left and right kept.
fn audio_file_as_wav(path: &std::path::Path, stereo: bool) -> Result<Vec<u8>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    // AIFF is the one common format Chrome does not play: read here.
    let bytes = crate::audio::aiff_as_wav(&bytes).unwrap_or(bytes);
    if crate::audio::decode_wav(&bytes).is_some() {
        return Ok(bytes);
    }
    let pcm = crate::media::decode_audio(&bytes).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let wav = if stereo || pcm.channels.len() == 1 {
        crate::tts::wav::wav_bytes_of(&pcm.channels.iter().map(Vec::as_slice).collect::<Vec<_>>(), pcm.rate)
    } else {
        let mono: Vec<f32> = (0..pcm.frames()).map(|i| pcm.channels.iter().map(|c| c[i]).sum::<f32>() / pcm.channels.len() as f32).collect();
        crate::tts::wav::wav_bytes(&mono, pcm.rate)
    };
    // Music that turns out to be one sound on both sides is kept once.
    Ok(match crate::audio::decode_wav_channels(&wav) {
        Some((channels, rate)) if stereo && channels.len() == 1 => crate::tts::wav::wav_bytes(&channels[0], rate),
        _ => wav,
    })
}

fn slug(text: &str) -> String {
    let s: String = text.chars().filter_map(crate::align::fold_char).take(32).collect();
    if s.is_empty() { "audio".into() } else { s }
}

/// import_audio: a sound file embedded as an asset and placed on its track.
/// A recording's place in a project: a file under the bundle's media/ (named
/// after its content, so a re-import of other sound never overwrites what an
/// undo step still points at), or embedded when the project is not on disk.
fn audio_source(base: Option<&std::path::Path>, name: &str, wav: &[u8]) -> Result<Value, String> {
    let mut source = Value::obj();
    match base {
        Some(base) => {
            // FNV-1a over the bytes: eight hex digits tell two recordings apart.
            let hash = wav.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
            let file = format!("media/{}-{:08x}.wav", slug(name), hash as u32);
            let path = base.join(&file);
            std::fs::create_dir_all(base.join("media")).and_then(|_| std::fs::write(&path, wav)).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            source.set("path", Value::str(&file));
        }
        None => source.set("dataUri", Value::str(&format!("data:audio/wav;base64,{}", crate::render::base64_encode(wav)))),
    }
    Ok(source)
}

fn import_audio(doc: &mut Document, base: Option<&std::path::Path>, args: &Value) -> Result<Value, EditError> {
    let file = args.get("file").and_then(Value::as_str).ok_or_else(|| bad("file", "required: a local audio file"))?;
    let path = std::path::Path::new(file);
    let role = args.get("role").and_then(Value::as_str).unwrap_or("voice");
    if !["voice", "music", "sfx"].contains(&role) {
        return Err(bad("role", format!("'{role}' is not a role (voice, music, sfx)")));
    }
    let start = arg_f64(args, "start").unwrap_or(0.0).max(0.0);
    let gain = arg_f64(args, "gainDB").unwrap_or(0.0);
    let wav = audio_file_as_wav(path, role == "music").map_err(|m| bad("file", m))?;
    let (samples, rate) = crate::audio::decode_wav(&wav).ok_or_else(|| bad("file", "the converted audio is not 16-bit PCM WAV"))?;
    let duration = samples.len() as f64 / rate.max(1) as f64;
    if duration < 0.05 {
        return Err(bad("file", "the audio is empty"));
    }
    let name = args.get("name").and_then(Value::as_str).map(str::to_string)
        .unwrap_or_else(|| path.file_stem().and_then(|s| s.to_str()).unwrap_or("audio").to_string());
    let mut root = doc.project().root.clone();
    // A film has one narration and one music bed: a new one takes the place
    // of the one there (replace: false keeps both, for a voice brought in
    // piece by piece or a second piece of music).
    let replaced = role != "sfx" && args.get("replace").and_then(Value::as_bool).unwrap_or(true);
    if replaced {
        for track in root.get_mut("tracks").and_then(Value::as_array_mut).into_iter().flatten() {
            if let Some(events) = track.get_mut("audioEvents").and_then(Value::as_array_mut) {
                events.retain(|e| e.get("role").and_then(Value::as_str) != Some(role));
            }
        }
    }
    let taken = |root: &Value, key: &str, id: &str| -> bool {
        match key {
            "asset" => root.get("assets").and_then(Value::as_array).map(|a| a.iter().any(|x| x.get("id").and_then(Value::as_str) == Some(id))).unwrap_or(false),
            _ => root.get("tracks").and_then(Value::as_array).map(|ts| ts.iter().any(|t| t.get("audioEvents").and_then(Value::as_array).map(|es| es.iter().any(|e| e.get("id").and_then(Value::as_str) == Some(id))).unwrap_or(false))).unwrap_or(false),
        }
    };
    let unique = |root: &Value, key: &str, base: String| -> String {
        let mut id = base.clone();
        let mut n = 2;
        while taken(root, key, &id) {
            id = format!("{base}_{n}");
            n += 1;
        }
        id
    };
    let asset_id = unique(&root, "asset", format!("ast_{}", slug(&name)));
    let event_id = unique(&root, "event", format!("aud_{}", slug(&name)));
    let dur = crate::rational::RationalTime::from_seconds(duration, 1000).to_json();
    let mut asset = Value::obj();
    asset.set("id", Value::str(&asset_id));
    asset.set("kind", Value::str("audio"));
    asset.set("name", Value::str(&name));
    asset.set("duration", dur.clone());
    asset.set("source", audio_source(base, &name, &wav).map_err(|m| bad("file", m))?);
    let mut assets: Vec<Value> = root.get("assets").and_then(Value::as_array).map(|a| a.to_vec()).unwrap_or_default();
    assets.push(asset);
    root.set("assets", Value::Array(assets));
    let zero = crate::rational::RationalTime::ZERO.to_json();
    let mut event = Value::obj();
    event.set("assetId", Value::str(&asset_id));
    event.set("duration", dur);
    event.set("fadeIn", zero.clone());
    event.set("fadeOut", zero.clone());
    event.set("gainDB", Value::from_f64(gain));
    event.set("id", Value::str(&event_id));
    event.set("loop", Value::Bool(false));
    event.set("role", Value::str(role));
    event.set("sourceStart", zero);
    event.set("start", crate::rational::RationalTime::from_seconds(start, 1000).to_json());
    let said_bpm = args.get("bpm").and_then(Value::as_f64);
    if said_bpm.is_some_and(|bpm| role != "music" || !(30.0..=300.0).contains(&bpm)) {
        return Err(bad("bpm", "the tempo of a music file, 30-300"));
    }
    // Music carries its beat, so cuts can be put on it: as told (bpm and
    // firstBeat), or measured from the recording (bpm, when given, is the
    // tempo it was made at and narrows the search). It runs to the end of
    // the film and fades out there.
    let mut beat_found = None;
    if role == "music" {
        let fade = |key: &str, default: f64| crate::rational::RationalTime::from_seconds(arg_f64(args, key).unwrap_or(default).max(0.0), 1000).to_json();
        event.set("fadeIn", fade("fadeIn", 0.3));
        event.set("fadeOut", fade("fadeOut", 1.8));
        event.set("toEnd", Value::Bool(true));
        let measured = crate::audio::beat(&samples, rate, said_bpm);
        let grid = match (said_bpm, arg_f64(args, "firstBeat")) {
            (Some(bpm), Some(first)) => Some((bpm, first)),
            _ => measured.as_ref().filter(|b| said_bpm.is_some() || b.clarity >= STEADY_BEAT).map(|b| (b.bpm, b.first)),
        };
        if let Some((bpm, first)) = grid {
            event.set("bpm", Value::from_f64(bpm));
            event.set("firstBeat", Value::from_f64(first));
        }
        beat_found = measured.map(|b| (grid, b));
    }
    {
        let tracks = root.get_mut("tracks").and_then(Value::as_array_mut).ok_or_else(|| bad("project", "the project has no tracks"))?;
        let idx = tracks.iter().position(|t| t.get("role").and_then(Value::as_str) == Some(role))
            .or_else(|| tracks.iter().position(|t| t.get("kind").and_then(Value::as_str) == Some("audio")))
            .ok_or_else(|| bad("project", "the project has no audio track"))?;
        let mut events: Vec<Value> = tracks[idx].get("audioEvents").and_then(Value::as_array).map(|a| a.to_vec()).unwrap_or_default();
        events.push(event);
        tracks[idx].set("audioEvents", Value::Array(events));
    }
    if role == "voice" {
        if let Some(t) = root.get_mut("transcripts").and_then(Value::as_array_mut).and_then(|ts| ts.first_mut()) {
            t.set("assetId", Value::str(&asset_id));
        }
    }
    if replaced {
        crate::edits::drop_unused_audio(&mut root);
    }
    let end = start + duration;
    let current = root.get("settings").and_then(|s| s.get("targetDuration")).and_then(crate::rational::RationalTime::from_json).map(|r| r.seconds()).unwrap_or(0.0);
    // The narration is the length of a narrated video: an authored script's
    // estimate (often far too long or short) gives way to the real voice, and
    // music that runs on past it is cut (it fades out). An effect laid on a
    // narrated film leaves its length as it is: that length may have been set
    // on purpose (a short that ends on its last word). Without a voice, music
    // and effects may lengthen the film.
    let target = match voice_end(&root) {
        Some(_) if role == "sfx" => current,
        Some(voice) => voice + VOICE_TAIL_S,
        None => current.max(end),
    };
    if let Some(settings) = root.get_mut("settings") {
        settings.set("targetDuration", crate::rational::RationalTime::from_seconds(target, 1000).to_json());
    }
    doc.set_root(root);
    let mut r = Value::obj();
    r.set("assetId", Value::str(&asset_id));
    r.set("eventId", Value::str(&event_id));
    r.set("role", Value::str(role));
    r.set("durationSeconds", Value::from_f64((duration * 1000.0).round() / 1000.0));
    r.set("bytes", Value::Int(wav.len() as i64));
    if let Some((grid, measured)) = beat_found {
        match grid {
            Some((bpm, first)) => {
                r.set("bpm", Value::from_f64(bpm));
                r.set("firstBeat", Value::from_f64(first));
            }
            None => r.set("note", Value::str("no steady beat was found in this music, so snap_cuts_to_beats cannot use it; say bpm (and firstBeat) if you know them")),
        }
        r.set("beatClarity", Value::from_f64((measured.clarity * 10.0).round() / 10.0));
        // A piece that ends or fades before the film does leaves the last lines bare.
        r.set("fullUntilSeconds", Value::from_f64(measured.full_until));
    }
    let has_words = doc.project().transcripts().iter().any(|t| t.get("words").and_then(Value::as_array).map(|w| !w.is_empty()).unwrap_or(false));
    if role == "voice" && has_words && args.get("align").and_then(Value::as_bool).unwrap_or(true) {
        let mut a = Value::obj();
        a.set("assetId", Value::str(&asset_id));
        for k in ["language", "model", "sayAs", "words", "heard"] {
            if let Some(v) = args.get(k) {
                a.set(k, v.clone());
            }
        }
        match align_transcript(doc, base, &a) {
            Ok(al) => r.set("alignment", al),
            Err(e) => {
                let mut al = Value::obj();
                al.set("error", Value::str(&format!("{e}")));
                r.set("alignment", al);
            }
        }
    }
    Ok(r)
}

/// From this clarity up (see [`crate::audio::Beat`]) a measured beat is
/// steady enough to cut on.
const STEADY_BEAT: f64 = 2.0;

/// import_video: footage as still frames under media/<name>/, for videoClip.
fn import_video(base: &std::path::Path, args: &Value) -> Result<Value, EditError> {
    let file = args.get("file").and_then(Value::as_str).ok_or_else(|| bad("file", "required: a local video file"))?;
    let path = std::path::Path::new(file);
    if !path.is_file() {
        return Err(bad("file", format!("no such file: {file}")));
    }
    let fps = arg_f64(args, "fps").unwrap_or(24.0).clamp(1.0, 60.0);
    let width = arg_f64(args, "width").unwrap_or(1080.0).clamp(64.0, 2160.0).round() as i64;
    let start = arg_f64(args, "start").unwrap_or(0.0).max(0.0);
    let duration = arg_f64(args, "duration").unwrap_or(20.0).clamp(0.1, 20.0);
    let name = args.get("name").and_then(Value::as_str).map(str::to_string)
        .unwrap_or_else(|| path.file_stem().and_then(|s| s.to_str()).unwrap_or("clip").to_string());
    let mut folder = slug(&name);
    let media = base.join("media");
    let mut n = 2;
    while media.join(&folder).exists() {
        folder = format!("{}_{n}", slug(&name));
        n += 1;
    }
    let dir = media.join(&folder);
    std::fs::create_dir_all(&dir).map_err(|e| bad("file", format!("cannot create {}: {e}", dir.display())))?;
    if let Err(e) = crate::media::video_stills(path, start, duration, fps, width, &dir) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(bad("file", format!("cannot read {file}: {e}")));
    }
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .map(|it| it.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().map(str::to_string)).filter(|f| f.ends_with(".jpg")).collect())
        .unwrap_or_default();
    names.sort();
    if names.is_empty() {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(bad("file", format!("{file} has no picture between {start} s and {} s", start + duration)));
    }
    let (w, h) = jpeg_size(&dir.join(&names[0])).unwrap_or((width, 0));
    let frames: Vec<Value> = names.iter().map(|f| Value::str(&format!("media/{folder}/{f}"))).collect();
    let mut r = Value::obj();
    r.set("durationSeconds", Value::from_f64((names.len() as f64 / fps * 100.0).round() / 100.0));
    r.set("fps", Value::from_f64(fps));
    r.set("width", Value::Int(w));
    r.set("height", Value::Int(h));
    r.set("frameCount", Value::Int(names.len() as i64));
    r.set("use", Value::str(&format!("add_component videoClip {{start, end, params: {{frames: <this frames list>, fps: {fps}, fit: 'cover', dim?: 0.4}}}}")));
    r.set("frames", Value::Array(frames));
    Ok(r)
}

/// Width and height from a JPEG's SOF marker.
fn jpeg_size(path: &std::path::Path) -> Option<(i64, i64)> {
    let b = std::fs::read(path).ok()?;
    let mut i = 2;
    while i + 9 < b.len() {
        if b[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = b[i + 1];
        let len = ((b[i + 2] as usize) << 8) | b[i + 3] as usize;
        if (0xC0..=0xC3).contains(&marker) {
            let h = ((b[i + 5] as i64) << 8) | b[i + 6] as i64;
            let w = ((b[i + 7] as i64) << 8) | b[i + 8] as i64;
            return Some((w, h));
        }
        i += 2 + len;
    }
    None
}

/// align_transcript: the transcript's words timed to their audio.
fn align_transcript(doc: &mut Document, base: Option<&std::path::Path>, args: &Value) -> Result<Value, EditError> {
    let project = doc.project();
    let (ids, script): (Vec<String>, Vec<String>) = project
        .transcripts()
        .first()
        .and_then(|t| t.get("words"))
        .and_then(Value::as_array)
        .map(|ws| {
            ws.iter()
                .filter_map(|w| Some((w.get("id").and_then(Value::as_str)?.to_string(), w.get("text").and_then(Value::as_str)?.to_string())))
                .unzip()
        })
        .unwrap_or_default();
    // How the voice was told to say some words ("ChatGPT" → "Çet Ci Pi Ti"):
    // what it said is matched against that, not against the spelling.
    let say_as: Vec<(String, String)> = args
        .get("sayAs")
        .and_then(Value::as_object)
        .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).collect())
        .unwrap_or_default();

    if script.is_empty() {
        return Err(bad("transcript", "the project has no transcript words to time (author_transcript first)"));
    }
    // Words already heard: given in the call, or in the file check-voice wrote
    // when it heard this recording, so the same voice is not recognized twice.
    let from_file = match args.get("heard").and_then(Value::as_str) {
        Some(path) => {
            let text = std::fs::read_to_string(path).map_err(|e| bad("heard", format!("cannot read {path}: {e}")))?;
            Some(Value::parse(&text).map_err(|e| bad("heard", format!("{path}: {e}")))?)
        }
        None => None,
    };
    let (heard, recognizer) = if let Some(given) = from_file.as_ref().or_else(|| args.get("words")).and_then(Value::as_array) {
        let heard: Vec<crate::align::Heard> = given
            .iter()
            .filter_map(|w| Some((w.get("text").and_then(Value::as_str)?.to_string(), arg_f64(w, "start")?, arg_f64(w, "end")?)))
            .collect();
        if heard.is_empty() {
            return Err(bad(if from_file.is_some() { "heard" } else { "words" }, "no {text, start, end} items"));
        }
        (heard, "given".to_string())
    } else {
        // The voice: the asset named, else the first event on the Voice track.
        let voice_event = project.tracks().iter().flat_map(|t| t.audio_events().to_vec()).find(|e| {
            e.get("role").and_then(Value::as_str) == Some("voice")
                && args.get("assetId").and_then(Value::as_str).map_or(true, |id| e.get("assetId").and_then(Value::as_str) == Some(id))
        });
        let asset_id = args.get("assetId").and_then(Value::as_str).map(str::to_string)
            .or_else(|| voice_event.as_ref().and_then(|e| e.get("assetId").and_then(Value::as_str).map(str::to_string)))
            .ok_or_else(|| bad("assetId", "no voice audio in the project (import_audio or synthesize_speech first)"))?;
        let offset = voice_event.as_ref().and_then(|e| e.get("start")).and_then(crate::rational::RationalTime::from_json).map(|r| r.seconds()).unwrap_or(0.0);
        let voice = project.asset(&asset_id).and_then(|asset| crate::audio::recorded(asset, base))
            .ok_or_else(|| bad("assetId", format!("asset '{asset_id}' has no audio that can be read")))?;
        let tmp = temp_path("align", "wav");
        std::fs::write(&tmp, &voice.bytes).map_err(|e| bad("assetId", format!("temp file: {e}")))?;
        let language = args.get("language").and_then(Value::as_str).map(str::to_string)
            .or_else(|| project.transcripts().first().and_then(|t| t.get("language")).and_then(Value::as_str).map(str::to_string))
            .unwrap_or_else(|| "en".into());
        let model = args.get("model").and_then(Value::as_str).unwrap_or("base").to_string();
        let heard = crate::whisper::hear(&tmp, &language, &model);
        let _ = std::fs::remove_file(&tmp);
        let heard = heard.map_err(|m| bad("model", m))?;
        if heard.is_empty() {
            return Err(bad("assetId", "no words were heard in the voice"));
        }
        (heard.into_iter().map(|(w, s, e)| (w, s + offset, e + offset)).collect(), if model == crate::tinyasr::MODEL { model } else { format!("whisper {model}") })
    };
    let (spans, stats, differences) = crate::align::check(&script, &say_as, &heard);
    let mut root = doc.project().root.clone();
    set_word_times(&mut root, &spans);
    let last = spans.last().map(|s| s.1).unwrap_or(0.0);
    // Timed words replace the script's estimate: the video ends with the
    // voice (or the last word, when the voice is not in the project).
    let target = voice_end(&root).unwrap_or(0.0).max(last) + VOICE_TAIL_S;
    if let Some(settings) = root.get_mut("settings") {
        settings.set("targetDuration", crate::rational::RationalTime::from_seconds(target, 1000).to_json());
    }
    doc.set_root(root);
    let mut r = Value::obj();
    r.set("words", Value::Int(spans.len() as i64));
    r.set("recognizer", Value::str(&recognizer));
    r.set("coverage", Value::from_f64((stats.coverage * 1000.0).round() / 1000.0));
    r.set("interpolatedWords", Value::Int(stats.interpolated_words as i64));
    // The voice's check-list: words heard otherwise than written, in order.
    let differences: Vec<Value> = differences
        .iter()
        .map(|d| {
            let mut o = crate::align::difference_json(d);
            o.set("wordId", Value::str(&ids[d.index]));
            o.set("at", Value::from_f64((spans[d.index].0 * 100.0).round() / 100.0));
            o
        })
        .collect();
    r.set("differenceCount", Value::Int(differences.len() as i64));
    r.set("differences", Value::Array(differences));
    r.set("firstWordStart", Value::from_f64((spans[0].0 * 1000.0).round() / 1000.0));
    r.set("lastWordEnd", Value::from_f64((last * 1000.0).round() / 1000.0));
    Ok(r)
}

fn persist(server: &McpServer, doc: &Document) {
    let Some(bundle) = server.bundle() else {
        return;
    };
    let _ = std::fs::write(bundle.join("project.json"), doc.project().to_json_string());
    let mut rev = Value::obj();
    rev.set("revision", Value::Int(doc.revision() as i64));
    let _ = std::fs::write(bundle.join("revision.json"), format!("{rev}\n"));
}

pub fn project_summary(doc: &Document) -> Value {
    let p = doc.project();
    let s = p.settings();
    let mut r = Value::obj();
    r.set("name", Value::str(p.name()));
    r.set("id", Value::str(p.id()));
    r.set("revision", Value::Int(doc.revision() as i64));
    r.set("width", Value::Int(s.width()));
    r.set("height", Value::Int(s.height()));
    r.set("fps", Value::from_f64(s.fps()));
    r.set("loudnessTargetLUFS", Value::from_f64(s.lufs()));
    r.set("canUndo", Value::Bool(doc.can_undo()));
    r.set("canRedo", Value::Bool(doc.can_redo()));
    let mut tracks = Vec::new();
    for t in p.tracks() {
        let mut o = Value::obj();
        o.set("id", Value::str(t.id()));
        o.set("kind", Value::str(t.kind()));
        o.set("name", Value::str(t.name()));
        if let Some(role) = t.role() {
            o.set("role", Value::str(role));
        }
        o.set("isHidden", Value::Bool(t.is_hidden()));
        o.set("isMuted", Value::Bool(t.is_muted()));
        o.set("clips", Value::Int(t.clips().len() as i64));
        o.set("components", Value::Int(t.components().len() as i64));
        o.set("audioEvents", Value::Int(t.audio_events().len() as i64));
        tracks.push(o);
    }
    r.set("tracks", Value::Array(tracks));
    r.set("assets", Value::Int(p.assets().len() as i64));
    r.set("words", Value::Int(p.words().len() as i64));
    r
}

/// Runs the server on `listener`; `ready` is printed with the real port.
pub fn run_server(server: Arc<McpServer>, listener: std::net::TcpListener, mut ready_line: String, extra: Option<fn(&Request) -> Option<Response>>) {
    if let Ok(addr) = listener.local_addr() {
        ready_line = ready_line.replace("__PORT__", &addr.port().to_string());
    }
    println!("{ready_line}");
    let handler_server = server.clone();
    httpd::serve(listener, move |request| {
        if request.path.starts_with("/mcp") {
            return handle_mcp(&handler_server, request);
        }
        if let Some(extra) = extra {
            if let Some(response) = extra(request) {
                return response;
            }
        }
        Response::text(404, "not found")
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_token_survives_restarts_and_guards_the_endpoint() {
        // Unset / blank keeps the random token; a bad one is refused, not ignored.
        assert_eq!(fixed_token(None), Ok(None));
        assert_eq!(fixed_token(Some("  ")), Ok(None));
        for bad in ["short", "has space in the token!", "quote\"in-the-token-value", &"x".repeat(129)] {
            assert!(fixed_token(Some(bad)).is_err(), "{bad} accepted");
        }
        let fixed = fixed_token(Some(" 0123456789abcdef-FIXED_token ")).unwrap().unwrap();
        assert_eq!(fixed, "0123456789abcdef-FIXED_token");

        let post = |server: &Arc<McpServer>, bearer: &str| {
            let request = Request {
                method: "POST".into(),
                path: "/mcp".into(),
                query: Vec::new(),
                headers: vec![("authorization".into(), format!("Bearer {bearer}"))],
                body: br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_vec(),
            };
            handle_mcp(server, &request)
        };
        // Two "restarts" with the same fixed token: the same client header works on both.
        for _ in 0..2 {
            let doc = std::sync::Arc::new(Mutex::new(Document::new(blank_project("t", true))));
            let (server, ready) = McpServer::new_with_token(doc, None, Some(fixed.clone()));
            assert!(ready.contains("\"token\":\"0123456789abcdef-FIXED_token\""), "{ready}");
            let ok = post(&server, &fixed);
            assert_eq!(ok.status, 200);
            assert!(String::from_utf8(ok.body).unwrap().contains("get_project"));
            assert_eq!(post(&server, "0123456789abcdef-WRONG_token").status, 403);
        }
        // Without one, two servers never share a token.
        let (a, _) = McpServer::new(Document::new(blank_project("t", true)));
        std::thread::sleep(std::time::Duration::from_millis(2));
        let (b, _) = McpServer::new(Document::new(blank_project("t", true)));
        assert_ne!(a.token, b.token);
        assert_eq!(post(&b, &a.token).status, 403);
    }

    #[test]
    fn exact_word_times_are_written_and_segments_follow_their_words() {
        // A transcript as author_transcript leaves it (evenly guessed times),
        // then the times the Turkish voice reported for the same five words.
        let mut doc = Document::new(blank_project("t", true));
        let mut args = Value::obj();
        args.set("text", Value::str("Merkezinde Güneş yandı. Dünya doğdu."));
        args.set("language", Value::str("tr"));
        doc.apply_edits(None, None, &[EditOp::new("author_transcript", args)]).unwrap();
        let mut root = doc.project().root.clone();
        let spans = [(0.0, 0.62), (0.62, 1.04), (1.04, 1.48), (1.93, 2.33), (2.33, 2.81)];
        set_word_times(&mut root, &spans);
        let transcript = &root.get("transcripts").and_then(Value::as_array).unwrap()[0];
        let ms = |v: &Value, key: &str| v.get(key).and_then(|t| t.get("value")).and_then(Value::as_i64).unwrap();
        let words = transcript.get("words").and_then(Value::as_array).unwrap();
        assert_eq!(words.iter().map(|w| (ms(w, "start"), ms(w, "end"))).collect::<Vec<_>>(), vec![(0, 620), (620, 1040), (1040, 1480), (1930, 2330), (2330, 2810)]);
        // Each sentence spans its own words, the breath between them left out.
        let segments = transcript.get("segments").and_then(Value::as_array).unwrap();
        assert_eq!(segments.iter().map(|g| (ms(g, "start"), ms(g, "end"))).collect::<Vec<_>>(), vec![(0, 1480), (1930, 2810)]);
        // Fewer spans than words: the words that have one get it, nothing panics.
        set_word_times(&mut root, &spans[..2]);
    }

    #[test]
    fn tools_declare_their_arguments_and_the_catalog_teaches_design() {
        let (server, _) = McpServer::new(Document::new(blank_project("t", true)));
        let token = server.token.clone();
        let request = Request {
            method: "POST".into(),
            path: "/mcp".into(),
            query: Vec::new(),
            headers: vec![("authorization".into(), format!("Bearer {token}"))],
            body: br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.to_vec(),
        };
        let listed = Value::parse(&String::from_utf8(handle_mcp(&server, &request).body).unwrap()).unwrap();
        let tools = listed.get("result").and_then(|r| r.get("tools")).and_then(Value::as_array).unwrap();
        let schema = |name: &str| {
            tools.iter().find(|t| t.get("name").and_then(Value::as_str) == Some(name)).and_then(|t| t.get("inputSchema")).cloned().unwrap_or_else(|| panic!("{name} is not listed"))
        };
        for (tool, arg) in [("apply_edits", "edits"), ("preview_frames", "times"), ("import_image", "page"), ("author_transcript", "text"), ("synthesize_speech", "lang"), ("list_components", "componentId")] {
            assert!(schema(tool).get("properties").and_then(|p| p.get(arg)).is_some(), "{tool} does not declare {arg}");
        }
        for spec in TOOLS {
            assert!(Value::parse(tool_properties(spec.name)).is_ok(), "{} has a broken schema", spec.name);
        }
        let theme_spec = TOOLS.iter().find(|t| t.name == "set_theme").unwrap();
        for name in crate::look::preset_names() {
            assert!(theme_spec.description.contains(name), "set_theme does not offer the {name} look");
            assert!(tool_properties("set_theme").contains(name), "the look property does not offer {name}");
        }

        let mut doc = server.document.lock().unwrap();
        let all = call_tool(&server, &mut doc, "list_components", &Value::obj()).unwrap();
        let design = all.get("design").and_then(Value::as_str).unwrap();
        for needle in ["codeOverlay_", "preview_frames", "import_image", "transition", "animate", "set_theme {look"] {
            assert!(design.contains(needle), "design misses {needle}");
        }
        let items = all.get("components").and_then(Value::as_array).unwrap();
        let pill = items.iter().find(|c| c.get("componentId").and_then(Value::as_str) == Some("badgePill")).unwrap();
        assert_eq!(pill.get("draws").and_then(Value::as_str), Some("Pill badge"));
        let mut only = Value::obj();
        only.set("category", Value::str("transition"));
        let transitions = call_tool(&server, &mut doc, "list_components", &only).unwrap();
        let listed = transitions.get("components").and_then(Value::as_array).unwrap();
        assert!(listed.len() > 20 && listed.iter().all(|c| c.get("category").and_then(Value::as_str) == Some("transition")));

        // Looking and importing write next to the project, so they need one.
        for tool in ["preview_frames", "import_image"] {
            let err = call_tool(&server, &mut doc, tool, &Value::obj()).unwrap_err();
            assert!(err.message().contains("on-disk project"), "{}", err.message());
        }
    }

    #[test]
    fn export_html_is_an_mcp_tool_and_needs_a_bundle() {
        let (server, _) = McpServer::new(Document::new(blank_project("Bundle Test", true)));
        {
            let mut doc = server.document.lock().unwrap();
            let err = call_tool(&server, &mut doc, "export_html", &Value::obj()).unwrap_err();
            assert!(err.message().contains("on-disk project"), "{}", err.message());
        }
        let dir = std::env::temp_dir().join(format!("sw-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shared = std::sync::Arc::new(Mutex::new(Document::new(blank_project("Bundle Test", true))));
        let (server, _) = McpServer::new_shared(shared, Some(dir.clone()));
        let mut doc = server.document.lock().unwrap();
        let out = call_tool(&server, &mut doc, "export_html", &Value::obj()).unwrap();
        let path = out.get("path").and_then(Value::as_str).unwrap().to_string();
        let html = std::fs::read_to_string(&path).unwrap();
        assert!(html.contains("<canvas") && html.len() as i64 == out.get("bytes").and_then(Value::as_i64).unwrap());
        assert!(TOOLS.iter().any(|t| t.name == "render_video"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn authored(text: &str) -> (std::sync::Arc<McpServer>, std::path::PathBuf) {
        // One bundle per call: tests run in parallel, and two texts can have the same length.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("sw-audio-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let shared = std::sync::Arc::new(Mutex::new(Document::new(blank_project("Audio Test", true))));
        let (server, _) = McpServer::new_shared(shared, Some(dir.clone()));
        {
            let mut doc = server.document.lock().unwrap();
            let mut a = Value::obj();
            a.set("text", Value::str(text));
            a.set("language", Value::str("tr"));
            call_tool(&server, &mut doc, "author_transcript", &a).unwrap();
        }
        (server, dir)
    }

    #[test]
    fn import_audio_embeds_places_and_times_words_from_given_timings() {
        // A 3 s voice recorded elsewhere (16-bit WAV, no conversion needed),
        // timed with words a recognizer heard — one misheard ("tokun").
        let (server, dir) = authored("Bunlara token deniyor.");
        let samples: Vec<f32> = (0..72_000).map(|i| (i as f32 * 0.03).sin() * 0.3).collect();
        let wav_path = dir.join("ses.wav");
        std::fs::write(&wav_path, crate::tts::wav::wav_bytes(&samples, 24_000)).unwrap();
        let mut doc = server.document.lock().unwrap();
        let mut a = Value::obj();
        a.set("file", Value::str(wav_path.to_str().unwrap()));
        a.set("align", Value::Bool(false));
        a.set("start", Value::from_f64(0.5));
        let r = call_tool(&server, &mut doc, "import_audio", &a).unwrap();
        let asset = r.get("assetId").and_then(Value::as_str).unwrap().to_string();
        assert!((r.get("durationSeconds").and_then(Value::as_f64).unwrap() - 3.0).abs() < 0.01, "{r}");
        let p = doc.project();
        let voice = p.tracks().into_iter().find(|t| t.role() == Some("voice")).unwrap();
        let ev = &voice.audio_events()[0];
        assert_eq!(ev.get("assetId").and_then(Value::as_str), Some(asset.as_str()));
        assert_eq!(crate::rational::RationalTime::from_json(ev.get("start").unwrap()).unwrap().seconds(), 0.5);
        // On disk the recording is a file in the bundle, not text in project.json.
        let file = p.asset(&asset).and_then(|a| a.get("source")).and_then(|s| s.get("path")).and_then(Value::as_str).unwrap().to_string();
        assert!(file.starts_with("media/ses-") && file.ends_with(".wav"), "{file}");
        assert_eq!(std::fs::read(dir.join(&file)).unwrap(), std::fs::read(&wav_path).unwrap());
        assert!(p.to_json_string().len() < 20_000, "the project stays small");
        assert_eq!(crate::audio::narration(p, Some(&dir)).map(|s| s.bytes.len()), Some(std::fs::metadata(&wav_path).unwrap().len() as usize));
        assert_eq!(p.transcripts()[0].get("assetId").and_then(Value::as_str), Some(asset.as_str()));
        let words = Value::parse(r#"{"words":[{"text":"Bunlara","start":0.6,"end":1.1},{"text":"tokun","start":1.2,"end":1.6},{"text":"deniyor.","start":1.7,"end":2.3}]}"#).unwrap();
        let al = call_tool(&server, &mut doc, "align_transcript", &words).unwrap();
        assert_eq!(al.get("recognizer").and_then(Value::as_str), Some("given"));
        let t = reads::get_transcript(doc.project(), &Value::obj()).unwrap();
        let text = t.get("transcript").and_then(Value::as_str).unwrap().to_string();
        assert!(text.contains("1.200") && text.contains("token"), "token takes tokun's time: {text}");
        let diffs = al.get("differences").and_then(Value::as_array).unwrap();
        assert_eq!(diffs.len(), 1, "{diffs:?}");
        assert_eq!(diffs[0].get("written").and_then(Value::as_str), Some("token"));
        assert_eq!(diffs[0].get("heard").and_then(Value::as_str), Some("tokun"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_audio_times_words_from_the_file_check_voice_wrote() {
        // check-voice heard the take already; importing it must not run Whisper
        // again (three recognitions of one recording locked a 16 GB machine).
        // Its own text, so its bundle is not the one the test above writes.
        let (server, dir) = authored("Bunlara token diyoruz.");
        let samples: Vec<f32> = (0..72_000).map(|i| (i as f32 * 0.03).sin() * 0.3).collect();
        let wav_path = dir.join("ses.wav");
        std::fs::write(&wav_path, crate::tts::wav::wav_bytes(&samples, 24_000)).unwrap();
        let heard = dir.join("duyulan.json");
        std::fs::write(&heard, r#"[{"text":"Bunlara","start":0.6,"end":1.1},{"text":"tokun","start":1.2,"end":1.6},{"text":"diyoruz.","start":1.7,"end":2.3}]"#).unwrap();
        let mut doc = server.document.lock().unwrap();
        let mut a = Value::obj();
        a.set("file", Value::str(wav_path.to_str().unwrap()));
        a.set("heard", Value::str(heard.to_str().unwrap()));
        let r = call_tool(&server, &mut doc, "import_audio", &a).unwrap();
        let al = r.get("alignment").unwrap();
        assert_eq!(al.get("recognizer").and_then(Value::as_str), Some("given"), "{r}");
        assert_eq!(al.get("differenceCount").and_then(Value::as_i64), Some(1), "{r}");
        let t = reads::get_transcript(doc.project(), &Value::obj()).unwrap();
        let text = t.get("transcript").and_then(Value::as_str).unwrap().to_string();
        assert!(text.contains("1.200") && text.contains("1.700"), "{text}");
        // A file that is not there is said, not silently replaced by Whisper.
        a.set("heard", Value::str(dir.join("yok.json").to_str().unwrap()));
        let r = call_tool(&server, &mut doc, "import_audio", &a).unwrap();
        assert!(r.get("alignment").and_then(|al| al.get("error")).and_then(Value::as_str).unwrap_or("").contains("cannot read"), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_voice_replaces_the_old_one_and_its_embedded_audio() {
        // A re-voiced 8-minute film kept both narrations in project.json
        // (58 MB each) and would have played both.
        let (server, dir) = authored("Bir iki üç dört.");
        let mut doc = server.document.lock().unwrap();
        let voices = |doc: &Document| -> (usize, usize) {
            let p = doc.project();
            let events = p.tracks().iter().flat_map(|t| t.audio_events().to_vec()).filter(|e| e.get("role").and_then(Value::as_str) == Some("voice")).count();
            let assets = p.root.get("assets").and_then(Value::as_array).map(|a| a.iter().filter(|x| x.get("kind").and_then(Value::as_str) == Some("audio")).count()).unwrap_or(0);
            (events, assets)
        };
        for (name, seconds) in [("ilk", 2), ("yeni", 3)] {
            let samples: Vec<f32> = (0..24_000 * seconds).map(|i| (i as f32 * 0.03).sin() * 0.3).collect();
            let path = dir.join(format!("{name}.wav"));
            std::fs::write(&path, crate::tts::wav::wav_bytes(&samples, 24_000)).unwrap();
            let mut a = Value::obj();
            a.set("file", Value::str(path.to_str().unwrap()));
            a.set("align", Value::Bool(false));
            call_tool(&server, &mut doc, "import_audio", &a).unwrap();
            assert_eq!(voices(&doc), (1, 1), "after {name}");
        }
        assert!((doc.project().settings().target_duration().unwrap().seconds() - (3.0 + VOICE_TAIL_S)).abs() < 0.01, "the new voice sets the length");
        // an effect keeps a length that was set on purpose
        let settle = Value::parse(r#"{"edits":[{"tool":"set_project_settings","arguments":{"durationSeconds":3.2}}]}"#).unwrap();
        call_tool(&server, &mut doc, "apply_edits", &settle).unwrap();
        let mut fx = Value::obj();
        fx.set("file", Value::str(dir.join("ilk.wav").to_str().unwrap()));
        fx.set("role", Value::str("sfx"));
        fx.set("start", Value::from_f64(1.0));
        let fx_event = call_tool(&server, &mut doc, "import_audio", &fx).unwrap().get("eventId").and_then(Value::as_str).unwrap().to_string();
        assert!((doc.project().settings().target_duration().unwrap().seconds() - 3.2).abs() < 0.01, "the effect left the length as set");
        let drop_fx = Value::parse(&format!(r#"{{"edits":[{{"tool":"remove_audio","arguments":{{"eventId":"{fx_event}"}}}}]}}"#)).unwrap();
        call_tool(&server, &mut doc, "apply_edits", &drop_fx).unwrap();
        // removing an audio event drops its asset too
        let mut m = Value::obj();
        m.set("file", Value::str(dir.join("ilk.wav").to_str().unwrap()));
        m.set("role", Value::str("music"));
        let event = call_tool(&server, &mut doc, "import_audio", &m).unwrap().get("eventId").and_then(Value::as_str).unwrap().to_string();
        assert_eq!(voices(&doc).1, 2);
        let edits = Value::parse(&format!(r#"{{"edits":[{{"tool":"remove_audio","arguments":{{"eventId":"{event}"}}}}]}}"#)).unwrap();
        call_tool(&server, &mut doc, "apply_edits", &edits).unwrap();
        assert_eq!(voices(&doc), (1, 1), "the removed music's audio left the project");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn imported_music_with_a_tempo_gives_the_cuts_their_beat() {
        let (server, dir) = authored("Bir iki üç dört beş altı yedi sekiz dokuz on on bir on iki");
        let music: Vec<f32> = (0..24_000 * 8).map(|i| (i as f32 * 0.02).sin() * 0.2).collect();
        let path = dir.join("muzik.wav");
        std::fs::write(&path, crate::tts::wav::wav_bytes(&music, 24_000)).unwrap();
        let mut doc = server.document.lock().unwrap();
        let mut m = Value::obj();
        m.set("file", Value::str(path.to_str().unwrap()));
        m.set("role", Value::str("voice"));
        m.set("bpm", Value::from_f64(120.0));
        assert!(call_tool(&server, &mut doc, "import_audio", &m).is_err(), "a voice has no tempo");
        m.set("role", Value::str("music"));
        m.set("firstBeat", Value::from_f64(0.1));
        call_tool(&server, &mut doc, "import_audio", &m).unwrap();
        let edits = Value::parse(r#"{"edits":[
            {"tool":"add_component","arguments":{"componentId":"htmlOverlay_a","start":{"seconds":0},"end":{"wordId":"w5","offset":-0.13},"params":{"html":"a"}}},
            {"tool":"add_component","arguments":{"componentId":"htmlOverlay_b","start":{"wordId":"w5","offset":-0.13},"end":{"wordId":"w12"},"params":{"html":"b"}}},
            {"tool":"snap_cuts_to_beats","arguments":{}}]}"#).unwrap();
        call_tool(&server, &mut doc, "apply_edits", &edits).unwrap();
        let p = doc.project();
        let b = p.components().into_iter().find(|c| c.get("componentId").and_then(Value::as_str) == Some("htmlOverlay_b")).unwrap().clone();
        let cut = p.component_window(&b).unwrap().0.seconds();
        let k = (cut - 0.1) / 0.5;
        assert!((k - k.round()).abs() < 1e-3, "the cut {cut} sits on the 120 BPM grid from 0.1 s");
        drop(doc);

        // Music with a beat of its own is measured, replaces the music there,
        // and runs to the end of the film with a fade.
        let mut clicks = vec![0.0f32; 24_000 * 12];
        for beat in 0..22 {
            let at = (0.2 + beat as f64 * 0.5) * 24_000.0;
            for i in 0..1200 {
                clicks[at as usize + i] = 0.6 * (i as f32 * 0.016).sin() * (-(i as f32) / 300.0).exp();
            }
        }
        std::fs::write(&path, crate::tts::wav::wav_bytes(&clicks, 24_000)).unwrap();
        let mut doc = server.document.lock().unwrap();
        let mut m = Value::obj();
        m.set("file", Value::str(path.to_str().unwrap()));
        m.set("role", Value::str("music"));
        let r = call_tool(&server, &mut doc, "import_audio", &m).unwrap();
        assert!((r.get("bpm").and_then(Value::as_f64).unwrap() - 120.0).abs() < 0.2, "{r}");
        assert!((r.get("firstBeat").and_then(Value::as_f64).unwrap() - 0.2).abs() < 0.03, "{r}");
        let music: Vec<Value> = doc.project().tracks().iter().flat_map(|t| t.audio_events().to_vec()).filter(|e| e.get("role").and_then(Value::as_str) == Some("music")).collect();
        assert_eq!(music.len(), 1, "the new music replaced the old");
        assert_eq!(music[0].get("toEnd").and_then(Value::as_bool), Some(true));
        assert_eq!(music[0].get("fadeOut").and_then(crate::rational::RationalTime::from_json).map(|t| t.seconds()), Some(1.8));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_open_editor_takes_what_another_process_wrote_to_its_bundle() {
        let bundle = std::env::temp_dir().join(format!("sw-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&bundle);
        create_bundle(&bundle, true).unwrap();
        let open = Arc::new(Mutex::new(Document::new(crate::project::load_bundle(&bundle).unwrap())));
        let (server, _) = McpServer::new_shared(open.clone(), Some(bundle.clone()));
        let text = Value::parse(r#"{"text":"Bir iki üç.","language":"tr"}"#).unwrap();
        call_on_bundle(&bundle, "author_transcript", &text).unwrap();
        assert!(open.lock().unwrap().project().transcripts().iter().all(|t| t.get("words").and_then(Value::as_array).map_or(true, |w| w.is_empty())), "not seen yet");
        follow_disk(&server.place, &open);
        let doc = open.lock().unwrap();
        assert_eq!(doc.revision(), 2);
        assert_eq!(doc.project().transcripts()[0].get("words").and_then(Value::as_array).map(|w| w.len()), Some(3), "the editor now shows the other process's words");
        drop(doc);
        // its own, newer state is never replaced by an older file
        open.lock().unwrap().set_root(crate::project::load_bundle(&bundle).unwrap().root);
        follow_disk(&server.place, &open);
        assert_eq!(open.lock().unwrap().revision(), 3);
        let _ = std::fs::remove_dir_all(&bundle);
    }

    #[test]
    fn one_call_on_a_bundle_changes_it_on_disk_without_an_editor() {
        let bundle = std::env::temp_dir().join(format!("sw-call-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&bundle);
        create_bundle(&bundle, true).unwrap();
        let text = Value::parse(r#"{"text":"Bir iki üç dört beş altı.","language":"tr"}"#).unwrap();
        call_on_bundle(&bundle, "author_transcript", &text).unwrap();
        let scenes = Value::parse(r#"{"scenes":[{"name":"a","html":"<b>a</b>"},{"name":"b","at":"w4","html":"<b>b</b>"}]}"#).unwrap();
        let r = call_on_bundle(&bundle, "set_scenes", &scenes).unwrap();
        let listed = r.get("scenes").and_then(Value::as_array).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[1].get("name").and_then(Value::as_str), Some("b"));
        assert_eq!(listed[0].get("end").and_then(Value::as_f64), listed[1].get("start").and_then(Value::as_f64), "the scenes meet");
        // the next call starts from what the last one wrote
        let saved = crate::project::load_bundle(&bundle).unwrap();
        assert_eq!(saved.components().len(), 2);
        assert_eq!(saved.revision, r.get("revision").and_then(Value::as_i64).unwrap() as u64);
        let refused = call_on_bundle(&bundle, "set_scenes", &Value::obj()).unwrap_err();
        assert_eq!(refused.get("error").and_then(Value::as_str), Some("validationFailed"));
        let _ = std::fs::remove_dir_all(&bundle);
    }

    #[test]
    fn open_project_switches_lists_and_creates_bundles() {
        let root = std::env::temp_dir().join(format!("sw-open-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        create_bundle(&root.join("gun01"), true).unwrap();
        let shared = std::sync::Arc::new(Mutex::new(Document::new(crate::project::load_bundle(&root.join("gun01")).unwrap())));
        let (server, _) = McpServer::new_shared(shared, Some(root.join("gun01")));
        let mut doc = server.document.lock().unwrap();
        let mut a = Value::obj();
        a.set("path", Value::str("gun02"));
        let err = call_tool(&server, &mut doc, "open_project", &a).unwrap_err();
        assert!(err.message().contains("create: true"), "{}", err.message());
        a.set("create", Value::Bool(true));
        a.set("format", Value::str("16:9"));
        let r = call_tool(&server, &mut doc, "open_project", &a).unwrap();
        assert_eq!(r.get("name").and_then(Value::as_str), Some("gun02"));
        assert_eq!(r.get("width").and_then(Value::as_i64), Some(1920));
        assert_eq!(server.bundle(), Some(root.join("gun02")));
        let list = call_tool(&server, &mut doc, "open_project", &Value::obj()).unwrap();
        let names: Vec<(String, bool)> = list.get("projects").and_then(Value::as_array).unwrap().iter()
            .map(|p| (p.get("name").and_then(Value::as_str).unwrap().to_string(), p.get("open").and_then(Value::as_bool).unwrap()))
            .collect();
        assert_eq!(names, vec![("gun01".to_string(), false), ("gun02".to_string(), true)]);
        let tools = tools_list_result();
        assert_eq!(tools.get("cacheScope").and_then(Value::as_str), Some("public"));
        assert!(tools.get("ttlMs").and_then(Value::as_i64).unwrap() > 0);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_real_voice_sets_the_length_not_the_script_estimate() {
        // A rehearsal rendered 92 s of a 52 s voice: author_transcript's
        // estimate stayed because import/align only ever lengthened it.
        let long = "Bu cümle sesin gerçek süresinden çok daha uzun tahmin edilecek. ".repeat(12);
        let (server, dir) = authored(&long);
        let est = server.document.lock().unwrap().project().settings().target_duration().unwrap().seconds();
        assert!(est > 20.0, "estimate {est}");
        let samples: Vec<f32> = (0..72_000).map(|i| (i as f32 * 0.03).sin() * 0.3).collect();
        let wav_path = dir.join("ses.wav");
        std::fs::write(&wav_path, crate::tts::wav::wav_bytes(&samples, 24_000)).unwrap();
        let mut doc = server.document.lock().unwrap();
        let mut a = Value::obj();
        a.set("file", Value::str(wav_path.to_str().unwrap()));
        a.set("align", Value::Bool(false));
        call_tool(&server, &mut doc, "import_audio", &a).unwrap();
        let td = |doc: &Document| doc.project().settings().target_duration().unwrap().seconds();
        assert!((td(&doc) - 5.0).abs() < 0.01, "voice 3 s + the 2 s closing hold: {}", td(&doc));
        // Music, shorter or longer than the voice, leaves the length alone:
        // a 58 s track under a 52 s narration once made a 58 s film.
        let music: Vec<f32> = (0..24_000 * 6).map(|i| (i as f32 * 0.01).sin() * 0.1).collect();
        let m_path = dir.join("muzik.wav");
        std::fs::write(&m_path, crate::tts::wav::wav_bytes(&music, 24_000)).unwrap();
        let mut m = Value::obj();
        m.set("file", Value::str(m_path.to_str().unwrap()));
        m.set("role", Value::str("music"));
        call_tool(&server, &mut doc, "import_audio", &m).unwrap();
        assert!((td(&doc) - 5.0).abs() < 0.01, "{}", td(&doc));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_video_writes_frames_videoclip_can_play() {
        // A real 2 s clip — the start of the sample film, rendered here —
        // becomes 24 fps stills under media/, named in order, sized, and
        // listed for videoClip. Needs Chrome, like every render.
        if !crate::chrome::chrome_for_tests() {
            return;
        }
        let (server, dir) = authored("Kısa bir klip.");
        let clip = dir.join("klip.mp4");
        let film = Project::parse(include_str!("../examples/hello/project.json")).unwrap();
        let page = dir.join("klip.html");
        std::fs::write(&page, crate::render::render_html(&film)).unwrap();
        crate::mp4::render(&page, &clip, &crate::mp4::Options { max_frames: 60, ..Default::default() }, &|_| {}).unwrap();
        let mut doc = server.document.lock().unwrap();
        let mut a = Value::obj();
        a.set("file", Value::str(clip.to_str().unwrap()));
        a.set("width", Value::from_f64(320.0));
        let r = call_tool(&server, &mut doc, "import_video", &a).unwrap();
        let frames = r.get("frames").and_then(Value::as_array).unwrap();
        assert!((47..=49).contains(&frames.len()), "2 s at 24 fps: {}", frames.len());
        assert_eq!(frames[0].as_str(), Some("media/klip/f00001.jpg"));
        assert_eq!(r.get("width").and_then(Value::as_i64), Some(320));
        assert_eq!(r.get("height").and_then(Value::as_i64), Some(568), "1080 x 1920 at 320 wide, the height even");
        assert!(dir.join("media/klip/f00048.jpg").exists() || dir.join("media/klip/f00047.jpg").exists());
        // A second import of the same name gets its own folder.
        let r2 = call_tool(&server, &mut doc, "import_video", &a).unwrap();
        assert_eq!(r2.get("frames").and_then(Value::as_array).unwrap()[0].as_str(), Some("media/klip_2/f00001.jpg"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn import_audio_reads_real_speech_and_whisper_times_it() {
        // End to end on real speech: macOS `say` speaks a Turkish sentence
        // into AIFF, it is read here, Whisper hears it, the words we wrote
        // get its times. Skipped where those tools are missing.
        let have = |cmd: &str, arg: &str| std::process::Command::new(cmd).arg(arg).output().map(|o| o.status.success() || !o.stdout.is_empty() || !o.stderr.is_empty()).unwrap_or(false);
        if !have("say", "-v?") || !crate::whisper::model_dir("base").join("decoder_model_merged.onnx").exists() {
            eprintln!("skipped: needs say and the Whisper base model (fetched on first use)");
            return;
        }
        let text = "Önce yazdığın metni küçük parçalara bölüyor. Sonra sıradaki parçayı tahmin ediyor.";
        let (server, dir) = authored(text);
        let aiff = dir.join("konusma.aiff");
        let ok = std::process::Command::new("say").args(["-v", "Yelda", "-o"]).arg(&aiff).arg(text).status().map(|s| s.success()).unwrap_or(false);
        if !ok {
            eprintln!("skipped: no Turkish voice for say");
            return;
        }
        let mut doc = server.document.lock().unwrap();
        let mut a = Value::obj();
        a.set("file", Value::str(aiff.to_str().unwrap()));
        a.set("model", Value::str("base"));
        let r = call_tool(&server, &mut doc, "import_audio", &a).unwrap();
        let al = r.get("alignment").unwrap();
        assert!(al.get("error").is_none(), "{al}");
        assert!(al.get("coverage").and_then(Value::as_f64).unwrap() > 0.6, "{al}");
        let dur = r.get("durationSeconds").and_then(Value::as_f64).unwrap();
        let last = al.get("lastWordEnd").and_then(Value::as_f64).unwrap();
        assert!(last > dur * 0.7 && last <= dur + 0.3, "words end near the audio's end: {last} of {dur}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_components_teaches_characters_and_component_params() {
        let (server, _) = McpServer::new(Document::new(blank_project("t", true)));
        let mut doc = server.document.lock().unwrap();
        let all = call_tool(&server, &mut doc, "list_components", &Value::obj()).unwrap();
        let how = all.get("howTo").and_then(Value::as_str).unwrap();
        for needle in ["cast", "kit: 'editorial'", "turns", "voices", "conversation"] {
            assert!(how.contains(needle), "howTo misses {needle}");
        }
        let mut one = Value::obj();
        one.set("componentId", Value::str("conversation"));
        let conv = call_tool(&server, &mut doc, "list_components", &one).unwrap();
        assert!(conv.get("notes").and_then(Value::as_str).unwrap().contains("seats"));
        assert!(conv.get("params").and_then(|p| p.get("seats")).is_some(), "the params the renderer reads are listed");
        one.set("componentId", Value::str("codeOverlay_presenter"));
        let code = call_tool(&server, &mut doc, "list_components", &one).unwrap();
        assert!(code.get("notes").and_then(Value::as_str).unwrap().contains("sw.character"));
        one.set("componentId", Value::str("noSuchThing"));
        assert!(call_tool(&server, &mut doc, "list_components", &one).is_err());
    }

    #[test]
    fn speech_span_trims_the_pause_around_a_sentence() {
        // 1.0 s silence, 1.0 s speech at half amplitude, 1.0 s silence at
        // 24 kHz — the chunk window covers all three; only the middle may
        // survive the trim (within one 20 ms frame).
        let rate = 24000u32;
        let mut samples = vec![0.0f32; rate as usize * 3];
        for s in samples.iter_mut().take(rate as usize * 2).skip(rate as usize) {
            *s = 0.5;
        }
        let (a, b) = speech_span(&samples, rate, 0.0, 3.0);
        assert!((a - 0.98).abs() < 0.03, "leading silence kept: {a}");
        assert!((b - 2.02).abs() < 0.03, "trailing silence kept: {b}");
        // A degenerate window (all silence) must not collapse to a point.
        let (a, b) = speech_span(&[0.0f32; 480], rate, 0.0, 0.02);
        assert_eq!((a, b), (0.0, 0.02));
    }

    #[test]
    fn provider_search_picks_the_first_portrait_photo() {
        let pexels = r#"{"photos":[{"src":{"large2x":"https://images.pexels.com/a.jpg"},"photographer":"Host","url":"https://pexels.com/p/1"}]}"#;
        let (url, credit, link) = fb_provider_image("pexels", pexels).unwrap();
        assert_eq!(url, "https://images.pexels.com/a.jpg");
        assert_eq!(credit, "Host");
        assert_eq!(link, "https://pexels.com/p/1");

        let unsplash = r#"{"results":[{"urls":{"regular":"https://images.unsplash.com/b.jpg"},"user":{"name":"Grace"},"links":{"html":"https://unsplash.com/photos/2"}}]}"#;
        let (url, credit, link) = fb_provider_image("unsplash", unsplash).unwrap();
        assert_eq!(url, "https://images.unsplash.com/b.jpg");
        assert_eq!(credit, "Grace");
        assert_eq!(link, "https://unsplash.com/photos/2");
    }

    #[test]
    fn provider_search_without_results_is_a_validation_error() {
        let err = fb_provider_image("unsplash", r#"{"results":[]}"#).unwrap_err();
        assert_eq!(err.code(), "validationFailed");
    }

    #[test]
    fn motion_and_atmosphere_are_inferred_from_the_topic() {
        assert_eq!(fb_infer_atmosphere("rainy Tokyo street at night"), "rain");
        assert_eq!(fb_infer_atmosphere("snowy mountain cabin"), "snow");
        assert_eq!(fb_infer_atmosphere("bonfire in a forest"), "embers");
        assert_eq!(fb_infer_atmosphere("calm desert dunes"), "dust");
        assert_eq!(fb_infer_atmosphere("modern office interior"), "sheen");
        assert_eq!(fb_infer_motion("driving down a mountain road"), "panleft");
        assert_eq!(fb_infer_motion("ocean waves at sunset"), "drift");
        assert_eq!(fb_infer_motion("studio product shot"), "parallax");
        assert_eq!(fb_infer_motion("rainy street"), "ripple");
    }

    #[test]
    fn url_parsing_and_redirect_resolution() {
        let (https, host, port, path) =
            fb_parse_url("https://images.unsplash.com/photo-1?w=900&q=70").unwrap();
        assert!(https);
        assert_eq!(host, "images.unsplash.com");
        assert_eq!(port, 443);
        assert_eq!(path, "/photo-1?w=900&q=70");

        let (https, host, port, path) = fb_parse_url("http://example.com:8080/a").unwrap();
        assert!(!https);
        assert_eq!(host, "example.com");
        assert_eq!(port, 8080);
        assert_eq!(path, "/a");

        assert_eq!(fb_resolve_location("https://a.com/x", "/b"), "https://a.com/b");
        assert_eq!(fb_resolve_location("https://a.com/x", "b"), "https://a.com/b");
        assert_eq!(fb_resolve_location("https://a.com/x", "https://b.com/y"), "https://b.com/y");
        assert_eq!(fb_resolve_location("http://a.com:8080/x", "/b"), "http://a.com:8080/b");
    }

    #[test]
    fn query_encoding_escapes_spaces() {
        assert_eq!(fb_url_encode("rainy tokyo street"), "rainy%20tokyo%20street");
        assert_eq!(fb_url_encode("café"), "caf%C3%A9");
    }
}
