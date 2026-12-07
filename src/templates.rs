//! Video formats a channel makes again and again, as templates: the frame,
//! the length, the energy, the music and captions, and the beats in order
//! with what each must do. `start_from_template` lays one onto a fresh
//! project in one undo step — the narration section by section, a chapter
//! per beat, captions and music — and answers with the storyboard, so every
//! episode starts from the same structure and only the story changes.
//!
//! Templates are data, not code. The ones that come with the program are
//! in assets/templates.json; a channel adds its own, or replaces one of
//! those by its id, with `*.json` files (one template, or a list) in the
//! folder SCREENWORDS_TEMPLATES names, and a project with files in its
//! bundle's `templates/` folder. The nearest one wins: bundle, channel,
//! built-in. A template file reads:
//!
//! ```json
//! {"id": "my-short", "what": "…", "format": "9:16", "length": "30-50 s",
//!  "energy": "punchy", "scene": "1.5-3 s per scene", "music": "drive",
//!  "musicGainDB": -8, "captions": "shorts",
//!  "beats": [{"id": "hook", "rule": "…", "visual": "real", "enter": "…"},
//!            {"id": "step", "repeats": true, "rule": "…", "visual": "concept", "enter": "…"},
//!            {"id": "cta", "rule": "…", "visual": "brand", "enter": "…"}]}
//! ```
//!
//! `captions` is "shorts" (burned in where a phone shows them), an object
//! {size, y, width}, or null (none in the picture). `"free": true` makes
//! the structure free: the story names and orders its own sections, and the
//! three beats are the roles of the first, the middle and the last one.

use crate::edits::{Document, EditError, EditOp};
use crate::json::Value;
use std::path::Path;

#[derive(Clone, Debug)]
struct Beat {
    id: String,
    /// May several sections in a row be this beat (steps, chapters)?
    repeats: bool,
    /// What the beat must do on screen.
    rule: String,
    /// concept: draw the idea itself (diagram, parts, data); real: a photo,
    /// footage or a screenshot of the actual thing; type: words alone;
    /// brand: the channel's own marks.
    visual: String,
    /// The cut into this beat, chosen from what the change means.
    enter: String,
}

/// Where a Short's captions sit: above what the YouTube Shorts player lays
/// over the bottom of the picture (the channel row starts at about y 1433 of
/// 1920, measured on an iPhone screenshot of a live Short on 4 Dec 2026) and
/// clear of the button column on the right (the spoken word grows 10 %, so the
/// box stays short of x 870); a phone also crops about 4 % off each side.
/// At 0.645 three caption lines end near y 1330, about 100 px above the channel row.
const SHORTS_CAPTIONS: (i64, f64, f64) = (60, 0.645, 0.58);

#[derive(Clone, Debug)]
struct Template {
    id: String,
    what: String,
    format: String,
    length: String,
    energy: String,
    /// How long one scene holds at this energy.
    scene: String,
    music: String,
    music_gain: f64,
    /// Captions drawn into the picture (size, height in the frame, width),
    /// or None: a long video's viewers switch YouTube's captions on, fed an
    /// exact SRT from export_subtitles, and its designed scenes stay uncluttered.
    burned_captions: Option<(i64, f64, f64)>,
    beats: Vec<Beat>,
    /// A free structure: the sections are named and ordered by the story itself (no fixed beats); the first is
    /// the opening and the last the ending — the template's three beats, in that order. A channel that must not
    /// look templated tells each story its own way (Halil, 4 Dec 2026: "tamamen herşey özgün olmalı o videoya").
    free: bool,
}

/// The templates that come with the program.
const BUILT_IN: &str = include_str!("assets/templates.json");
/// What a beat's picture may be.
const VISUALS: [&str; 4] = ["concept", "real", "type", "brand"];

/// One template from its JSON, or what is wrong with it.
fn parse_template(v: &Value) -> Result<Template, String> {
    let text = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    let id = text(v, "id").ok_or("a template needs an id")?;
    let need = |key: &str| text(v, key).ok_or_else(|| format!("{id}: {key} is required"));
    let format = need("format")?;
    if !crate::edits::FORMATS.iter().any(|(f, _, _)| *f == format) {
        return Err(format!("{id}: format is one of {}", crate::edits::FORMATS.iter().map(|(f, _, _)| *f).collect::<Vec<_>>().join(", ")));
    }
    let music = need("music")?;
    if !crate::audio::MOODS.contains(&music.as_str()) {
        return Err(format!("{id}: music is one of {}", crate::audio::MOODS.join(", ")));
    }
    let burned_captions = match v.get("captions") {
        None | Some(Value::Null) => None,
        Some(Value::Str(s)) if s == "shorts" => Some(SHORTS_CAPTIONS),
        Some(c) => match (c.get("size").and_then(Value::as_f64), c.get("y").and_then(Value::as_f64), c.get("width").and_then(Value::as_f64)) {
            (Some(size), Some(y), Some(width)) if size > 0.0 && (0.0..=1.0).contains(&y) && width > 0.0 && width <= 1.0 => Some((size.round() as i64, y, width)),
            _ => return Err(format!("{id}: captions is \"shorts\", null, or {{size, y (0-1), width (0-1)}}")),
        },
    };
    let free = v.get("free").and_then(Value::as_bool).unwrap_or(false);
    let mut beats = Vec::new();
    for (i, b) in v.get("beats").and_then(Value::as_array).unwrap_or(&[]).iter().enumerate() {
        let part = |key: &str| text(b, key).ok_or_else(|| format!("{id}: beats[{i}].{key} is required"));
        let beat = Beat { id: part("id")?, repeats: b.get("repeats").and_then(Value::as_bool).unwrap_or(false), rule: part("rule")?, visual: part("visual")?, enter: part("enter")? };
        if !VISUALS.contains(&beat.visual.as_str()) {
            return Err(format!("{id}: beats[{i}].visual is one of {}", VISUALS.join(", ")));
        }
        if beats.iter().any(|o: &Beat| o.id == beat.id) {
            return Err(format!("{id}: the beat {} is listed twice", beat.id));
        }
        beats.push(beat);
    }
    if free && beats.len() != 3 {
        return Err(format!("{id}: a free structure has three beats: the roles of the first, the middle and the last section"));
    }
    // Every episode opens on a hook and ends on one action: start_from_template asks for both sections.
    if !free && (beats.first().map(|b| b.id.as_str()) != Some("hook") || beats.last().map(|b| b.id.as_str()) != Some("cta")) {
        return Err(format!("{id}: the beats open on hook and end on cta"));
    }
    let (what, length, energy, scene) = (need("what")?, need("length")?, need("energy")?, need("scene")?);
    Ok(Template { id, what, format, length, energy, scene, music, music_gain: v.get("musicGainDB").and_then(Value::as_f64).unwrap_or(-8.0), burned_captions, beats, free })
}

/// The templates in one file's text: one template or a list of them.
fn parse_templates(text: &str, from: &str) -> Result<Vec<Template>, String> {
    let value = Value::parse(text).map_err(|e| format!("{from}: {e}"))?;
    let list = match &value {
        Value::Array(list) => list.iter().collect::<Vec<_>>(),
        one => vec![one],
    };
    list.into_iter().map(|v| parse_template(v).map_err(|e| format!("{from}: {e}"))).collect()
}

/// Every template a project at `bundle` can start from: the built-in ones,
/// then the channel's (SCREENWORDS_TEMPLATES), then the bundle's own
/// (`templates/`), a later one taking the place of an earlier one with its
/// id. A file that cannot be read as a template is an error, not skipped:
/// a channel's format silently missing would start the wrong film.
fn templates(bundle: Option<&Path>) -> Result<Vec<Template>, String> {
    let mut all = parse_templates(BUILT_IN, "assets/templates.json")?;
    let channel = std::env::var_os("SCREENWORDS_TEMPLATES").filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    for dir in [channel, bundle.map(|b| b.join("templates"))].into_iter().flatten() {
        let mut files: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        files.sort();
        for file in files {
            let text = std::fs::read_to_string(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
            for template in parse_templates(&text, &file.to_string_lossy())? {
                match all.iter_mut().find(|t| t.id == template.id) {
                    Some(old) => *old = template,
                    None => all.push(template),
                }
            }
        }
    }
    Ok(all)
}

fn bad(path: &str, message: impl Into<String>) -> EditError {
    EditError::Validation { path: path.into(), message: message.into() }
}

fn describe(t: &Template) -> Value {
    let mut o = Value::obj();
    o.set("template", Value::str(&t.id));
    o.set("what", Value::str(&t.what));
    o.set("format", Value::str(&t.format));
    o.set("length", Value::str(&t.length));
    o.set("energy", Value::str(&t.energy));
    o.set("scene", Value::str(&t.scene));
    o.set("captions", Value::str(if t.burned_captions.is_some() { "burned into the picture" } else { "none in the picture: export_subtitles {format: srt} for the platform's captions" }));
    o.set(
        "beats",
        Value::Array(
            t.beats
                .iter()
                .map(|b| {
                    let mut v = Value::obj();
                    v.set("beat", Value::str(&b.id));
                    if b.repeats {
                        v.set("repeats", Value::Bool(true));
                    }
                    v.set("rule", Value::str(&b.rule));
                    v.set("visual", Value::str(&b.visual));
                    v.set("enter", Value::str(&b.enter));
                    v
                })
                .collect(),
        ),
    );
    o
}

/// The sections, checked against the template: every beat known, in the
/// template's order, a beat repeated only where it may be, hook and cta
/// present.
fn check_sections<'a>(t: &'a Template, sections: &[Value]) -> Result<Vec<(&'a Beat, String, Option<String>)>, EditError> {
    if t.free {
        return check_free_sections(t, sections);
    }
    let mut out: Vec<(&Beat, String, Option<String>)> = Vec::new();
    let mut at = 0usize;
    for (i, s) in sections.iter().enumerate() {
        let id = s.get("beat").and_then(Value::as_str).ok_or_else(|| bad(&format!("sections[{i}].beat"), "required"))?;
        let text = s.get("text").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).ok_or_else(|| bad(&format!("sections[{i}].text"), "required: what is said in this beat"))?;
        let pos = t.beats.iter().position(|b| b.id == id).ok_or_else(|| {
            bad(&format!("sections[{i}].beat"), format!("{} has the beats {}", t.id, t.beats.iter().map(|b| b.id.as_str()).collect::<Vec<_>>().join(", ")))
        })?;
        let repeat = out.last().map(|(b, _, _)| b.id == id).unwrap_or(false);
        if pos < at || (pos == at && !out.is_empty() && !(repeat && t.beats[pos].repeats)) {
            return Err(bad(&format!("sections[{i}].beat"), format!("'{id}' is out of order: the beats run {}", t.beats.iter().map(|b| b.id.as_str()).collect::<Vec<_>>().join(" → "))));
        }
        at = pos;
        let title = s.get("title").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).map(str::to_string);
        out.push((&t.beats[pos], text.split_whitespace().collect::<Vec<_>>().join(" "), title));
    }
    for must in ["hook", "cta"] {
        if !out.iter().any(|(b, _, _)| b.id == must) {
            return Err(bad("sections", format!("a {} needs a {must} section", t.id)));
        }
    }
    Ok(out)
}

/// A free structure's sections: each names itself (`beat` is the writer's own label, e.g. "neden-onemli"),
/// in the story's order; at least an opening and an ending. The name becomes the chapter's title.
fn check_free_sections<'a>(t: &'a Template, sections: &[Value]) -> Result<Vec<(&'a Beat, String, Option<String>)>, EditError> {
    if sections.len() < 2 {
        return Err(bad("sections", "a free structure needs at least an opening and an ending"));
    }
    let last = sections.len() - 1;
    sections
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let name = s.get("beat").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).ok_or_else(|| bad(&format!("sections[{i}].beat"), "required: this section's own name"))?;
            let text = s.get("text").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).ok_or_else(|| bad(&format!("sections[{i}].text"), "required: what is said in this section"))?;
            let title = s.get("title").and_then(Value::as_str).map(str::trim).filter(|x| !x.is_empty()).unwrap_or(name);
            let role = &t.beats[if i == 0 { 0 } else if i == last { 2 } else { 1 }];
            Ok((role, text.split_whitespace().collect::<Vec<_>>().join(" "), Some(title.to_string())))
        })
        .collect()
}

/// `start_from_template {template, sections: [{beat, text, title?}], language?}`
/// (title names the beat's chapter, e.g. a deep-dive chapter's question);
/// without a template, the templates themselves. `bundle` is the project's
/// folder, where it may keep templates of its own.
pub fn start(doc: &mut Document, bundle: Option<&Path>, args: &Value) -> Result<Value, EditError> {
    let all = templates(bundle).map_err(|e| bad("template", e))?;
    let Some(id) = args.get("template").and_then(Value::as_str) else {
        let mut r = Value::obj();
        r.set("templates", Value::Array(all.iter().map(describe).collect()));
        return Ok(r);
    };
    let t = all.iter().find(|t| t.id == id).ok_or_else(|| bad("template", format!("one of {}", all.iter().map(|t| t.id.as_str()).collect::<Vec<_>>().join(", "))))?;
    let p = doc.project();
    if !p.words().is_empty() || p.tracks().iter().any(|tr| !tr.components().is_empty()) {
        return Err(bad("project", "a template starts a fresh project: open_project {path, create: true} first"));
    }
    let sections = check_sections(t, args.get("sections").and_then(Value::as_array).ok_or_else(|| bad("sections", "required: [{beat, text}]"))?)?;
    let (_, width, height) = crate::edits::FORMATS.iter().find(|(f, _, _)| *f == t.format).expect("template formats are known");
    let language = args.get("language").and_then(Value::as_str).unwrap_or("en");

    // Word ids restart at w1 with replace, one per whitespace-separated
    // word, so each section's first and last word are known before writing.
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut next = 1usize;
    for (_, text, _) in &sections {
        let n = text.split_whitespace().count();
        ranges.push((next, next + n - 1));
        next += n;
    }
    let mut ops = vec![
        // Beats are the film's structure, not titles to show: a template's
        // scenes carry their own chapter cards.
        EditOp::new("set_project_settings", Value::parse(&format!(r#"{{"width":{width},"height":{height},"chapterTitles":false}}"#)).unwrap()),
        EditOp::new("author_transcript", {
            let mut a = Value::obj();
            a.set("text", Value::str(&sections.iter().map(|(_, s, _)| s.as_str()).collect::<Vec<_>>().join("\n")));
            a.set("language", Value::str(language));
            a.set("replace", Value::Bool(true));
            a
        }),
    ];
    let mut count = std::collections::HashMap::new();
    for ((beat, _, named), (first, _)) in sections.iter().zip(&ranges) {
        let n = count.entry(beat.id.as_str()).or_insert(0);
        *n += 1;
        let title = named.clone().unwrap_or_else(|| if beat.repeats { format!("{} {}", beat.id, n) } else { beat.id.to_string() });
        let mut chapter = Value::obj();
        chapter.set("title", Value::str(&title));
        chapter.set("time", Value::parse(&format!(r#"{{"wordId":"w{first}"}}"#)).unwrap());
        ops.push(EditOp::new("add_chapter", chapter));
    }
    if let Some((size, y, width)) = t.burned_captions {
        ops.push(EditOp::new(
            "add_component",
            Value::parse(&format!(
                r#"{{"componentId":"kineticWords","start":{{"seconds":0}},"end":{{"wordId":"w{}","offset":0.3}},"params":{{"position":{{"x":0.5,"y":{y}}},"width":{width},"size":{size}}}}}"#,
                next - 1
            ))
            .unwrap(),
        ));
    }
    ops.push(EditOp::new("add_music", Value::parse(&format!(r#"{{"mood":"{}","gainDB":{}}}"#, t.music, t.music_gain)).unwrap()));
    let result = doc.apply_edits(Some(&format!("start from {}", t.id)), None, &ops)?;

    let words = doc.project().words();
    let at = |n: usize| words.get(n - 1).map(|w| (w.start().seconds(), w.end().seconds())).unwrap_or((0.0, 0.0));
    let storyboard: Vec<Value> = sections
        .iter()
        .zip(&ranges)
        .map(|((beat, text, title), (first, last))| {
            let mut v = Value::obj();
            v.set("beat", Value::str(if t.free { title.as_deref().unwrap_or(&beat.id) } else { &beat.id }));
            v.set("role", Value::str(&beat.id));
            if let Some(title) = title {
                v.set("title", Value::str(title));
            }
            v.set("firstWord", Value::str(&format!("w{first}")));
            v.set("lastWord", Value::str(&format!("w{last}")));
            v.set("start", Value::from_f64((at(*first).0 * 100.0).round() / 100.0));
            v.set("end", Value::from_f64((at(*last).1 * 100.0).round() / 100.0));
            v.set("text", Value::str(text));
            v.set("rule", Value::str(&beat.rule));
            v.set("visual", Value::str(&beat.visual));
            v.set("enter", Value::str(&beat.enter));
            v
        })
        .collect();
    let mut r = describe(t);
    r.set("revision", Value::Int(result.revision as i64));
    r.set("storyboard", Value::Array(storyboard));
    r.set(
        "next",
        Value::str("Times are estimates until the voice is in: import_audio {file} aligns every word and the beats follow. Then build each beat's scene on its words (firstWord..lastWord) by its rule, visual and enter, write down why each choice, and look with preview_frames before render_video."),
    );
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sections(json: &str) -> Value {
        let mut a = Value::obj();
        a.set("template", Value::str("explainer-short"));
        a.set("language", Value::str("tr"));
        a.set("sections", Value::parse(json).unwrap());
        a
    }

    #[test]
    fn a_template_lays_out_beats_chapters_captions_and_music() {
        let mut doc = Document::new(crate::server::blank_project("Gün 2", true));
        let r = start(&mut doc, None, &sections(r#"[
            {"beat":"hook","text":"Telefonun seni dinliyor mu?"},
            {"beat":"setup","text":"Üç ayar var."},
            {"beat":"mechanism","text":"Birincisi mikrofon izni.","title":"Mikrofon"},
            {"beat":"mechanism","text":"İkincisi konum geçmişi."},
            {"beat":"cta","text":"Yarın görüşürüz."}]"#)).unwrap();
        let board = r.get("storyboard").and_then(Value::as_array).unwrap();
        assert_eq!(board.len(), 5);
        assert_eq!(board[0].get("firstWord").and_then(Value::as_str), Some("w1"));
        assert_eq!(board[0].get("lastWord").and_then(Value::as_str), Some("w4"));
        assert_eq!(board[2].get("firstWord").and_then(Value::as_str), Some("w8"));
        assert_eq!(board[4].get("lastWord").and_then(Value::as_str), Some("w15"));
        let p = doc.project();
        assert_eq!(p.words().len(), 15);
        assert_eq!(p.words()[7].text(), "Birincisi");
        let chapters = crate::reads::list_chapters(p);
        let titles: Vec<String> = chapters.get("chapters").and_then(Value::as_array).unwrap().iter()
            .map(|c| c.get("title").and_then(Value::as_str).unwrap().to_string()).collect();
        assert_eq!(titles, ["hook", "setup", "Mikrofon", "mechanism 2", "cta"]);
        assert!(p.tracks().iter().flat_map(|t| t.components().to_vec()).any(|c| c.get("componentId").and_then(Value::as_str) == Some("kineticWords")));
        assert!(p.tracks().iter().any(|t| t.role() == Some("music") && !t.audio_events().is_empty()));
        assert!(!p.settings().chapter_titles(), "beat names (hook, cta) must not show over the picture");
        assert!(start(&mut doc, None, &sections(r#"[{"beat":"hook","text":"x"},{"beat":"cta","text":"y"}]"#)).is_err(), "only on a fresh project");
        let mut long = Document::new(crate::server::blank_project("Derin", false));
        let mut a = Value::obj();
        a.set("template", Value::str("deep-dive"));
        a.set("sections", Value::parse(r#"[{"beat":"hook","text":"Bir iki."},{"beat":"chapter","text":"Üç dört.","title":"Soru"},{"beat":"cta","text":"Beş."}]"#).unwrap());
        let r = start(&mut long, None, &a).unwrap();
        assert!(r.get("captions").and_then(Value::as_str).unwrap().contains("export_subtitles"));
        assert!(!long.project().tracks().iter().flat_map(|t| t.components().to_vec()).any(|c| c.get("componentId").and_then(Value::as_str) == Some("kineticWords")), "a long video keeps captions out of the picture");
    }

    #[test]
    fn a_free_short_takes_the_story_s_own_sections() {
        let mut doc = Document::new(crate::server::blank_project("Free", true));
        let mut a = Value::obj();
        a.set("template", Value::str("short-free"));
        a.set("language", Value::str("tr"));
        a.set("sections", Value::parse(r#"[{"beat":"soru","text":"Telefonun seni dinliyor mu?"},{"beat":"deney","text":"Bir hafta boyunca kahve dedim."},{"beat":"cevap","text":"Reklamlar başka yerden geliyor."},{"beat":"dongu","text":"Peki telefonun seni dinliyor mu?"}]"#).unwrap());
        let r = start(&mut doc, None, &a).unwrap();
        let board = r.get("storyboard").and_then(Value::as_array).unwrap();
        let names: Vec<&str> = board.iter().filter_map(|b| b.get("beat").and_then(Value::as_str)).collect();
        assert_eq!(names, ["soru", "deney", "cevap", "dongu"], "the writer's own sections, in the story's order");
        let roles: Vec<&str> = board.iter().filter_map(|b| b.get("role").and_then(Value::as_str)).collect();
        assert_eq!(roles, ["opening", "part", "part", "ending"]);
        let chapters: Vec<String> = doc.project().root.get("chapters").and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(|c| c.get("title").and_then(Value::as_str).map(str::to_string)).collect();
        assert_eq!(chapters, ["soru", "deney", "cevap", "dongu"]);
        // One section is not a story.
        let mut one = a.clone();
        one.set("sections", Value::parse(r#"[{"beat":"tek","text":"Bir cümle."}]"#).unwrap());
        let mut doc2 = Document::new(crate::server::blank_project("Free", true));
        assert!(start(&mut doc2, None, &one).is_err());
    }

    #[test]
    fn sections_must_follow_the_template() {
        let mut doc = Document::new(crate::server::blank_project("t", true));
        for (json, why) in [
            (r#"[{"beat":"setup","text":"a"},{"beat":"hook","text":"b"},{"beat":"cta","text":"c"}]"#, "out of order"),
            (r#"[{"beat":"hook","text":"a"},{"beat":"hook","text":"b"},{"beat":"cta","text":"c"}]"#, "out of order"),
            (r#"[{"beat":"hook","text":"a"},{"beat":"setup","text":"b"}]"#, "needs a cta"),
            (r#"[{"beat":"hook","text":"a"},{"beat":"twist","text":"b"},{"beat":"cta","text":"c"}]"#, "has the beats"),
        ] {
            let err = start(&mut doc, None, &sections(json)).unwrap_err();
            assert!(err.message().contains(why), "{json}: {}", err.message());
        }
        let list = start(&mut doc, None, &Value::obj()).unwrap();
        assert_eq!(list.get("templates").and_then(Value::as_array).map(|a| a.len()), Some(templates(None).unwrap().len()));
    }

    #[test]
    fn every_built_in_template_takes_one_section_per_beat() {
        let all = templates(None).unwrap();
        assert!(all.len() >= 23, "{} templates", all.len());
        for (i, t) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|o| o.id != t.id), "{} is listed twice", t.id);
            if t.free {
                continue;
            }
            // One section per beat, a repeating beat twice: what a writer following the beats sends.
            let mut list = Vec::new();
            for b in &t.beats {
                for _ in 0..if b.repeats { 2 } else { 1 } {
                    list.push(format!(r#"{{"beat":"{}","text":"{} words here"}}"#, b.id, b.id));
                }
            }
            let mut doc = Document::new(crate::server::blank_project("t", true));
            let mut args = Value::parse(&format!("{{\"template\":\"{}\",\"language\":\"tr\"}}", t.id)).unwrap();
            args.set("sections", Value::parse(&format!("[{}]", list.join(","))).unwrap());
            let board = start(&mut doc, None, &args).unwrap_or_else(|e| panic!("{}: {}", t.id, e.message()));
            assert!(board.get("storyboard").is_some(), "{}: {board:?}", t.id);
        }
    }

    #[test]
    fn a_project_brings_its_own_templates_and_replaces_built_in_ones() {
        let dir = crate::chrome::temp_dir("sw-templates-").unwrap();
        std::fs::create_dir_all(dir.join("templates")).unwrap();
        let beats = r#""beats": [{"id": "hook", "rule": "the question", "visual": "real", "enter": "open on it"}, {"id": "answer", "repeats": true, "rule": "one answer", "visual": "concept", "enter": "hard cut"}, {"id": "cta", "rule": "one action", "visual": "brand", "enter": "hard cut"}]"#;
        let own = format!(r#"{{"id": "soru-cevap", "what": "a question and its answers", "format": "1:1", "length": "20-30 s", "energy": "calm", "scene": "3 s", "music": "calm", "musicGainDB": -10, "captions": {{"size": 48, "y": 0.8, "width": 0.7}}, {beats}}}"#);
        std::fs::write(dir.join("templates/soru-cevap.json"), &own).unwrap();
        // The same id as a built-in one: this project's news short is square.
        std::fs::write(dir.join("templates/news.json"), format!(r#"[{{"id": "news-short", "what": "square news", "format": "1:1", "length": "20 s", "energy": "calm", "scene": "2 s", "music": "calm", {beats}}}]"#)).unwrap();
        let all = templates(Some(&dir)).unwrap();
        assert_eq!(all.len(), templates(None).unwrap().len() + 1);
        assert_eq!(all.iter().find(|t| t.id == "news-short").map(|t| t.format.as_str()), Some("1:1"));
        let mut doc = Document::new(crate::server::blank_project("t", true));
        let mut args = Value::parse(r#"{"template": "soru-cevap", "sections": [{"beat": "hook", "text": "Neden?"}, {"beat": "answer", "text": "Çünkü böyle."}, {"beat": "cta", "text": "Sen ne dersin?"}]}"#).unwrap();
        let board = start(&mut doc, Some(&dir), &args).unwrap();
        assert_eq!(board.get("format").and_then(Value::as_str), Some("1:1"));
        assert_eq!((doc.project().settings().width(), doc.project().settings().height()), (1080, 1080));
        let captions = doc.project().tracks().iter().flat_map(|t| t.components().to_vec()).find(|c| c.get("componentId").and_then(Value::as_str) == Some("kineticWords")).unwrap();
        assert_eq!(captions.get("params").and_then(|p| p.get("size")).and_then(Value::as_f64), Some(48.0));
        // Without the bundle the template is not there, and the error names the ones that are.
        args.set("template", Value::str("soru-cevap"));
        let mut other = Document::new(crate::server::blank_project("t", true));
        assert!(start(&mut other, None, &args).unwrap_err().message().contains("explainer-short"));
        // A file that is not a template stops the call and says which file and why.
        for (broken, why) in [
            (r#"{"id": "x", "what": "w", "format": "3:2", "length": "l", "energy": "e", "scene": "s", "music": "calm", "beats": []}"#, "format is one of"),
            (r#"{"id": "x", "what": "w", "format": "9:16", "length": "l", "energy": "e", "scene": "s", "music": "jazz", "beats": []}"#, "music is one of"),
            (r#"{"id": "x", "what": "w", "format": "9:16", "length": "l", "energy": "e", "scene": "s", "music": "calm", "beats": [{"id": "intro", "rule": "r", "visual": "real", "enter": "e"}]}"#, "open on hook and end on cta"),
            (r#"{"id": "x", "what": "w", "format": "9:16", "length": "l", "energy": "e", "scene": "s", "music": "calm", "beats": [{"id": "hook", "rule": "r", "visual": "photo", "enter": "e"}]}"#, "visual is one of"),
            ("not json", "bozuk.json"),
        ] {
            std::fs::write(dir.join("templates/bozuk.json"), broken).unwrap();
            let err = templates(Some(&dir)).unwrap_err();
            assert!(err.contains("bozuk.json") && err.contains(why), "{err}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
