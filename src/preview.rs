//! Looking at the film before rendering it, and bringing pictures into it.
//!
//! `preview_frames` draws a handful of moments exactly as the MP4 render
//! would (the same player page on the same [`crate::chrome::Stage`], the
//! same deterministic `t`) and returns them as one contact sheet, together with
//! what the pixels say: every component is also painted alone and the box it
//! really covered is measured, so "the title runs off the right edge" or
//! "this painted nothing" is a fact read from the frame, not an estimate
//! from its params. A component whose design is to cross the edge says so
//! with `params.bleed` and is not reported for it.
//!
//! `import_image` puts a picture into the bundle's `media/` folder — a local
//! file, an image URL, or a screenshot of a web page
//! ([`capture_page`]) — and returns the short relative `src` a
//! component takes; the renderer embeds it when the film is exported.

use crate::json::Value;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// The moments worth looking at when the caller names none: one inside every
/// stretch of the timeline where the set of components on screen is the same,
/// a little past its middle so entrance animations have finished. At most
/// `max`, spread evenly over the film.
pub fn auto_times(data: &Value, max: usize) -> Vec<f64> {
    let duration = data.get("duration").and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
    let mut cuts: Vec<f64> = vec![0.0, duration];
    for c in data.get("components").and_then(Value::as_array).unwrap_or(&[]) {
        for key in ["start", "end"] {
            if let Some(t) = c.get(key).and_then(Value::as_f64) {
                cuts.push(t.clamp(0.0, duration));
            }
        }
    }
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut times: Vec<f64> = Vec::new();
    for pair in cuts.windows(2) {
        let len = pair[1] - pair[0];
        if len >= 0.3 {
            times.push(((pair[0] + len * 0.6) * 100.0).round() / 100.0);
        }
    }
    if times.is_empty() {
        times.push((duration / 2.0 * 100.0).round() / 100.0);
    }
    if times.len() > max && max > 0 {
        let n = times.len();
        times = (0..max).map(|i| times[i * (n - 1) / (max - 1).max(1)]).collect();
        times.dedup();
    }
    times
}

struct Seen {
    id: String,
    component_id: String,
    rect: Option<[f64; 4]>,
    cover: f64,
    start: f64,
    end: f64,
    /// `params.bleed`: it is meant to run to, or past, the frame's edge.
    bleed: bool,
    /// Its box a moment later ([`SETTLE_S`]), when it is
    /// still on screen: entrances overshoot by design, so the frame's edge is
    /// judged on this box when there is one.
    settled: Option<[f64; 4]>,
    error: Option<String>,
}

fn seen_of(row: &Value) -> Seen {
    let rect = row.get("box").filter(|b| !b.is_null()).map(|b| {
        let n = |k: &str| b.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        [n("x"), n("y"), n("w"), n("h")]
    });
    Seen {
        id: row.get("id").and_then(Value::as_str).unwrap_or("").to_string(),
        component_id: row.get("componentId").and_then(Value::as_str).unwrap_or("").to_string(),
        rect,
        cover: row.get("cover").and_then(Value::as_f64).unwrap_or(0.0),
        start: row.get("start").and_then(Value::as_f64).unwrap_or(0.0),
        end: row.get("end").and_then(Value::as_f64).unwrap_or(f64::MAX),
        bleed: row.get("bleed").and_then(Value::as_bool).unwrap_or(false),
        settled: row.get("settled").map(|b| {
            let n = |k: &str| b.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            [n("x"), n("y"), n("w"), n("h")]
        }),
        error: row.get("error").and_then(Value::as_str).map(str::to_string),
    }
}

/// Whether a component is something placed in the frame (a title, a card, a
/// drawing) rather than the frame itself (a background, a camera move, an
/// effect, a transition, a whole scene).
fn is_placed(s: &Seen) -> bool {
    let whole_frame = matches!(
        crate::catalog::category_of(&s.component_id),
        Some("background" | "transform" | "effect" | "transition" | "scene")
    );
    !whole_frame && s.cover < 0.8
}

/// A figure cannot be read as a person under this share of the frame's
/// short side, nor under this share of its height (a tall frame leaves a
/// figure sized for its width lost in it).
const FIGURE_MIN_SHARE: f64 = 0.2;
const FIGURE_MIN_OF_HEIGHT: f64 = 0.16;
/// A figure with more than this share of its head painted over is buried.
const FIGURE_COVERED: f64 = 0.3;

/// What is wrong with the figures the frames' components drew (`figures`
/// in a component's row, from the engine's own watch of its stage): one
/// that stands on nothing, one too small to read, one whose head a code
/// overlay paints over after drawing it. `width` and `height` are the frame's, in pixels;
/// positions are said in the 1080-wide space scenes are written in. One
/// line per figure and fault, at the first moment it shows.
pub fn figure_notes(frames: &[Value], width: f64, height: f64) -> Vec<String> {
    let tall_enough = (1080.0 * (height / width).min(1.0) * FIGURE_MIN_SHARE).max(1080.0 * height / width * FIGURE_MIN_OF_HEIGHT);
    let mut out: Vec<(String, String)> = Vec::new();
    for frame in frames {
        let t = frame.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        for row in frame.get("components").and_then(Value::as_array).unwrap_or(&[]) {
            let text = |k: &str| row.get(k).and_then(Value::as_str).unwrap_or("");
            let who = format!("{} ({})", text("componentId"), text("id"));
            for figure in row.get("figures").and_then(Value::as_array).unwrap_or(&[]) {
                let name = figure.get("name").and_then(Value::as_str).unwrap_or("a figure");
                let number = |k: &str| figure.get(k).and_then(Value::as_f64);
                let is = |k: &str| figure.get(k).and_then(Value::as_bool).unwrap_or(false);
                let mut note = |fault: &str, said: String| {
                    let key = format!("{}:{name}:{fault}", text("id"));
                    if !out.iter().any(|(k, _)| *k == key) {
                        out.push((key, said));
                    }
                };
                let (x, y) = (number("x").unwrap_or(0.0), number("y").unwrap_or(0.0));
                if !is("grounded") && !is("seated") && !is("floating") {
                    let nearest = match number("gap") {
                        Some(gap) => format!("the nearest ground is {gap:.0} px away"),
                        None => "no ground is declared under it".to_string(),
                    };
                    note("ground", format!("{who}: {name} stands on nothing at {t}s (feet at x {x:.0}, y {y:.0}; {nearest}): put its feet on the scenery's floor, or draw the surface it stands on and declare it with sw.ground(ctx, y) — floating: true for one that swims, flies or falls"));
                }
                let tall = number("tall").unwrap_or(0.0);
                if !is("distant") && tall > 0.0 && tall < tall_enough {
                    note("small", format!("{who}: {name} is {tall:.0} px tall at {t}s, too small to read as a person in this frame (under {tall_enough:.0} px): scale it up and frame the shot on it — distant: true for one meant as a far-off figure"));
                }
                // Judged where the drawing is the scene's own code: the engine's
                // own scenes (a story, a conversation) order their figures and
                // furniture themselves, and cross from one scene to the next
                // by painting over the last.
                let covered = number("covered").unwrap_or(0.0);
                if covered > FIGURE_COVERED && text("componentId").starts_with("codeOverlay_") {
                    note("covered", format!("{who}: {:.0} % of {name}'s head is painted over at {t}s by what the component draws after it: draw the figure later, or move what covers it", covered * 100.0));
                }
            }
        }
    }
    out.into_iter().map(|(_, said)| said).collect()
}

/// What the measured frames say is wrong (`problems`: a component leaves the
/// frame, painted nothing, or threw) and what is worth a look (`overlaps`:
/// two placed components covering each other — wanted for text on a card,
/// a mistake for a title under the captions). One line per finding, at the
/// first moment it shows.
/// The part of a 9:16 frame a phone shows clear of YouTube's own controls,
/// in 1080 × 1920 pixels: an iPhone crops about 97 px off each side to fill
/// its taller screen, the top bar (back, search) covers down to about 230,
/// the channel name, title and buttons cover from about 1433 down (1400 keeps
/// a margin), and the like / comment column covers the right edge. Measured on
/// an iPhone screenshot of a live Short (4 Dec 2026).
pub const SHORTS_SAFE: [f64; 4] = [120.0, 230.0, 960.0, 1400.0];
/// Where the like / comment / share column begins: right of this x and below
/// this y, text sits under the buttons.
pub const SHORTS_BUTTONS: [f64; 2] = [870.0, 940.0];

/// Text a Short shows where YouTube's buttons or the phone's crop would hide
/// it: an HTML scene's words, or the captions. Judged once a scene has been
/// on for a moment (an entrance may pass through the edge).
pub fn shorts_safe_notes(frames: &[Value]) -> Vec<String> {
    let mut out: Vec<(String, String)> = Vec::new();
    let [left, top, right, bottom] = SHORTS_SAFE;
    for frame in frames {
        let t = frame.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        for row in frame.get("components").and_then(Value::as_array).unwrap_or(&[]) {
            let id = row.get("id").and_then(Value::as_str).unwrap_or("");
            let component = row.get("componentId").and_then(Value::as_str).unwrap_or("");
            let start = row.get("start").and_then(Value::as_f64).unwrap_or(0.0);
            let end = row.get("end").and_then(Value::as_f64).unwrap_or(f64::MAX);
            let caption = component == "kineticWords" || component == "captions";
            let Some(b) = row.get(if caption { "box" } else { "text" }).filter(|b| !b.is_null()) else { continue };
            if !caption && (t - start < 0.6 || end - t < 0.3) {
                continue;
            }
            let n = |k: &str| b.get(k).and_then(Value::as_f64).unwrap_or(0.0);
            let (x0, y0, x1, y1) = (n("x") * 1080.0, n("y") * 1920.0, (n("x") + n("w")) * 1080.0, (n("y") + n("h")) * 1920.0);
            let mut sides = Vec::new();
            if x0 < left { sides.push(format!("left edge at x {}", x0.round())) }
            if x1 > right { sides.push(format!("right edge at x {}", x1.round())) }
            if y0 < top { sides.push(format!("top at y {}", y0.round())) }
            if y1 > bottom { sides.push(format!("bottom at y {}", y1.round())) }
            if let Some(u) = row.get("underButtons").filter(|u| !u.is_null()) {
                let what = u.get("what").and_then(Value::as_str).unwrap_or("");
                let at = |k: &str| u.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                sides.push(format!("“{what}” under the like / comment column (reaches x {}, y {}; keep x ≤ {} below y {})", at("x"), at("y"), SHORTS_BUTTONS[0], SHORTS_BUTTONS[1]))
            }
            if !sides.is_empty() && !out.iter().any(|(k, _)| k == id) {
                let what = if caption { "captions" } else { "text" };
                out.push((id.to_string(), format!("{component} ({id}) puts {what} under YouTube's Shorts controls at {t}s ({}; keep it within x {left}-{right}, y {top}-{bottom})", sides.join(", "))));
            }
        }
    }
    out.into_iter().map(|(_, text)| text).collect()
}

pub fn layout_notes(frames: &[Value]) -> (Vec<String>, Vec<String>) {
    let mut problems: Vec<(String, String)> = Vec::new();
    let mut overlaps: Vec<(String, String)> = Vec::new();
    let note = |list: &mut Vec<(String, String)>, key: String, text: String| {
        if !list.iter().any(|(k, _)| *k == key) {
            list.push((key, text));
        }
    };
    for frame in frames {
        let t = frame.get("time").and_then(Value::as_f64).unwrap_or(0.0);
        let rows: Vec<Seen> = frame.get("components").and_then(Value::as_array).unwrap_or(&[]).iter().map(seen_of).collect();
        for s in &rows {
            let who = format!("{} ({})", s.component_id, s.id);
            if let Some(err) = &s.error {
                note(&mut problems, format!("{}:threw", s.id), format!("{who} threw at {t}s: {err}"));
            }
            if !is_placed(s) {
                continue;
            }
            // Judged where it reaches least, now and once settled: something
            // on its way in now (an overshoot) or a moment later (the next
            // piece arriving from outside) is not left past the edge.
            let judged = match (s.rect, s.settled) {
                (Some([x, y, w, h]), Some([sx, sy, sw, sh])) => {
                    let (left, top) = (x.max(sx), y.max(sy));
                    Some([left, top, (x + w).min(sx + sw) - left, (y + h).min(sy + sh) - top])
                }
                (now, settled) => settled.or(now),
            };
            match judged {
                // Where it sits against the edge is its design, not a slip.
                Some(_) if s.bleed => {}
                Some([x, y, w, h]) => {
                    // How far it is reported past an edge: where it stays.
                    let [rx, ry, rw, rh] = s.settled.or(s.rect).unwrap_or([x, y, w, h]);
                    let mut sides: Vec<String> = Vec::new();
                    let pct = |v: f64| (v * 100.0).round() as i64;
                    if x < -0.01 {
                        sides.push(format!("{}% of the width past the left edge", pct(-rx)));
                    }
                    if x + w > 1.01 {
                        sides.push(format!("{}% of the width past the right edge", pct(rx + rw - 1.0)));
                    }
                    if y < -0.01 {
                        sides.push(format!("{}% of the height past the top edge", pct(-ry)));
                    }
                    if y + h > 1.01 {
                        sides.push(format!("{}% of the height past the bottom edge", pct(ry + rh - 1.0)));
                    }
                    if !sides.is_empty() {
                        note(
                            &mut problems,
                            format!("{}:off", s.id),
                            format!("{who} runs off the frame at {t}s: {} (make it smaller or move it)", sides.join(", ")),
                        );
                    } else {
                        // Inside the frame but hard against one side: glow,
                        // stroke and the emphasised word's scale spill over,
                        // and a phone's rounded corners eat the rest.
                        let mut tight: Vec<&str> = Vec::new();
                        // Something that spans the frame evenly is meant to;
                        // one that is off-centre into a side is not.
                        let (left, right) = (x, 1.0 - (x + w));
                        if left < 0.015 && right - left > 0.02 {
                            tight.push("left");
                        }
                        if right < 0.015 && left - right > 0.02 {
                            tight.push("right");
                        }
                        if !tight.is_empty() {
                            note(
                                &mut problems,
                                format!("{}:tight", s.id),
                                format!("{who} sits against the {} edge at {t}s with no margin (make it smaller)", tight.join(" and ")),
                            );
                        }
                    }
                }
                None => {
                    // Captions are empty between phrases; anything else that
                    // is well inside its window and shows nothing is broken.
                    let caption = crate::catalog::category_of(&s.component_id) == Some("caption");
                    if !caption && t - s.start > 0.6 && s.end - t > 0.6 {
                        note(
                            &mut problems,
                            format!("{}:blank", s.id),
                            format!("{who} painted nothing at {t}s (list_components {{componentId}} shows the params it reads)"),
                        );
                    }
                }
            }
        }
        // An HTML scene's piece outside its card, or pressed against the card's
        // border (measured in the page, kept only when it stays so once settled).
        for row in frame.get("components").and_then(Value::as_array).unwrap_or(&[]) {
            let id = row.get("id").and_then(Value::as_str).unwrap_or("");
            let who = format!("{} ({id})", row.get("componentId").and_then(Value::as_str).unwrap_or(""));
            for c in row.get("cramped").and_then(Value::as_array).unwrap_or(&[]) {
                let text = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                let gap = c.get("gap").and_then(Value::as_f64).unwrap_or(0.0);
                let (what, card, side) = (text("what"), text("box"), text("side"));
                let finding = if text("kind") == "spills" {
                    format!("“{what}” spills {} px out of the {side} of its box “{card}” in {who} at {t}s (make the box bigger or the piece smaller)", -gap)
                } else {
                    format!("“{what}” touches the {side} border of its box “{card}” in {who} at {t}s ({gap} px; leave at least 12)")
                };
                note(&mut problems, format!("{id}:cramped:{}", text("key")), finding);
            }
            for c in row.get("crossed").and_then(Value::as_array).unwrap_or(&[]) {
                let text = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                let share = c.get("share").and_then(Value::as_f64).unwrap_or(0.0);
                note(
                    &mut problems,
                    format!("{id}:crossed:{}", text("key")),
                    format!("“{}” and “{}” lie over each other in {who} at {t}s ({share}% of the smaller; move one or time them apart)", text("a"), text("b")),
                );
            }
        }
        // A scene still opening over the one before it (set_scenes lead)
        // passes over everything on its way in: a transition, not a collision.
        let is_html = |s: &Seen| s.component_id.starts_with("htmlOverlay_");
        let opening = |s: &Seen| is_html(s) && t - s.start < OPENING_S && rows.iter().any(|o| is_html(o) && o.start < s.start - 0.001);
        let placed: Vec<&Seen> = rows.iter().filter(|s| is_placed(s) && s.rect.is_some() && !opening(s)).collect();
        for (i, a) in placed.iter().enumerate() {
            for b in placed.iter().skip(i + 1) {
                let (ra, rb) = (a.rect.unwrap(), b.rect.unwrap());
                let ix = (ra[0] + ra[2]).min(rb[0] + rb[2]) - ra[0].max(rb[0]);
                let iy = (ra[1] + ra[3]).min(rb[1] + rb[3]) - ra[1].max(rb[1]);
                let smaller = (ra[2] * ra[3]).min(rb[2] * rb[3]);
                if ix <= 0.0 || iy <= 0.0 || smaller <= 0.0 {
                    continue;
                }
                let share = ix * iy / smaller;
                if share >= 0.3 {
                    note(
                        &mut overlaps,
                        format!("{}+{}", a.id, b.id),
                        format!(
                            "{} ({}) and {} ({}) overlap at {t}s ({}% of the smaller one)",
                            a.component_id,
                            a.id,
                            b.component_id,
                            b.id,
                            (share * 100.0).round() as i64
                        ),
                    );
                }
            }
        }
    }
    (problems.into_iter().map(|(_, t)| t).collect(), overlaps.into_iter().map(|(_, t)| t).collect())
}

/// How long a scene that opens over the one before it counts as arriving.
const OPENING_S: f64 = 1.0;

/// Below this share of the drawn frame carrying anything, a frame reads as
/// empty on a phone: a short line of text alone on a plain backdrop.
const SPARSE_DETAIL: f64 = 0.22;

/// Frames that are mostly bare backdrop (`detail` from the preview tool:
/// the share of the canvas, captions excluded, with anything on it), each
/// with what is on screen, so the fix is to add a picture or a bigger
/// element, not to move things around.
pub fn sparse_notes(frames: &[Value]) -> Vec<String> {
    frames
        .iter()
        .filter_map(|f| {
            let detail = f.get("detail").and_then(Value::as_f64)?;
            if detail >= SPARSE_DETAIL {
                return None;
            }
            // A transition covers the frame on purpose for a moment.
            let rows = f.get("components").and_then(Value::as_array).map(|a| a.to_vec()).unwrap_or_default();
            if rows.iter().map(seen_of).any(|s| crate::catalog::category_of(&s.component_id) == Some("transition")) {
                return None;
            }
            let t = f.get("time").and_then(Value::as_f64).unwrap_or(0.0);
            let on: Vec<String> = f
                .get("components")
                .and_then(Value::as_array)
                .unwrap_or(&[])
                .iter()
                .map(seen_of)
                .filter(|s| s.rect.is_some() && crate::catalog::category_of(&s.component_id) != Some("caption"))
                .map(|s| s.component_id)
                .collect();
            Some(format!(
                "the frame at {t}s is mostly empty ({}% of it carries anything; on screen: {}): put a picture behind it (a Scenes background or footage made for the topic) or give the moment a bigger visual",
                (detail * 100.0).round() as i64,
                if on.is_empty() { "nothing but the backdrop".to_string() } else { on.join(", ") }
            ))
        })
        .collect()
}

/// How long a Short may hold one picture before something new must arrive
/// (Halil, 4 Dec 2026: professional Shorts change what is on screen every
/// 2-3 s; a held frame is where viewers swipe away).
const STILL_SECONDS: f64 = 4.0;
/// Two frames whose looks differ by less than this (mean brightness change
/// per grid cell, 0-255) show the same picture: a slow camera drift or the
/// captions changing does not reach it, a new element or a cut does.
const STILL_DIFF: f64 = 3.0;

/// Stretches of the film where the picture does not change for
/// [`STILL_SECONDS`] or more, measured from frames sampled at most a second
/// apart (sparser samples cannot tell).
pub fn still_notes(frames: &[Value]) -> Vec<String> {
    let looks: Vec<(f64, Vec<f64>)> = frames
        .iter()
        .filter_map(|f| {
            let t = f.get("time").and_then(Value::as_f64)?;
            let look = f.get("look").and_then(Value::as_array)?.iter().filter_map(Value::as_f64).collect::<Vec<_>>();
            (!look.is_empty()).then_some((t, look))
        })
        .collect();
    let same = |a: &[f64], b: &[f64]| {
        a.len() == b.len() && a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / (a.len() as f64) < STILL_DIFF
    };
    let mut notes = Vec::new();
    let mut run_start = 0;
    for i in 1..=looks.len() {
        let held = i < looks.len() && looks[i].0 - looks[i - 1].0 <= 1.05 && same(&looks[i].1, &looks[i - 1].1);
        if held {
            continue;
        }
        let (from, to) = (looks[run_start].0, looks[i - 1].0);
        if to - from >= STILL_SECONDS {
            notes.push(format!(
                "nothing new on screen from {from}s to {to}s ({:.1} s): bring something in on a word inside it (a new element, a number, a cut or a camera move)",
                to - from
            ));
        }
        run_start = i;
    }
    notes
}

/// How long a clip's last frame may stand before it reads as a still: the
/// footage stops and the picture freezes while the scene goes on (Halil,
/// 4 Dec 2026: "video sürerken birden duruyor ve resim gibi kalıyor").
/// The picture leaves footage at least this long before it ends: generated
/// clips slow to a stop in their last moments, and a cut on the very end
/// still reads as a pause ("tam video bitmeden önce o ekrandan ayrılmış
/// olmamız lazım", Halil, 4 Dec 2026).
const CLIP_LEAVE_S: f64 = 0.4;

/// Footage (`videoClip`, not looping) still on screen in its last
/// [`CLIP_LEAVE_S`] or after it has played out: until the component ends or
/// the next scene cuts over it, whichever comes first. The fix is
/// footage long enough for its scene (Halil: no slowing it down, no reshaping
/// the scene around it).
pub fn frozen_clip_notes(data: &Value) -> Vec<String> {
    let comps = data.get("components").and_then(Value::as_array).map(|a| a.to_vec()).unwrap_or_default();
    let duration = data.get("duration").and_then(Value::as_f64).unwrap_or(f64::MAX);
    let num = |c: &Value, k: &str| c.get(k).and_then(Value::as_f64);
    let mut notes = Vec::new();
    for c in comps.iter().filter(|c| c.get("componentId").and_then(Value::as_str) == Some("videoClip")) {
        let p = c.get("params").cloned().unwrap_or_else(Value::obj);
        if p.get("loop").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let frames = p.get("frames").and_then(Value::as_array).map(|f| f.len()).unwrap_or(0);
        if frames == 0 {
            continue;
        }
        let fps = num(&p, "fps").filter(|f| *f > 0.0).unwrap_or(24.0);
        let speed = num(&p, "speed").filter(|s| *s > 0.0).unwrap_or(1.0);
        let (Some(start), Some(end)) = (num(c, "start"), num(c, "end")) else { continue };
        let start = num(&p, "atSeconds").unwrap_or(start);
        let played = frames as f64 / fps / speed;
        let clip_end = start + played;
        // A full-frame HTML scene that opens while the footage runs covers it.
        let cut = comps
            .iter()
            .filter(|o| o.get("componentId").and_then(Value::as_str).is_some_and(|id| id.starts_with("htmlOverlay_")))
            .filter_map(|o| num(o, "start"))
            .filter(|t| *t > start + 0.1 && *t < end)
            .fold(end.min(duration), f64::min);
        let late = cut - (clip_end - CLIP_LEAVE_S);
        if late > 0.0 {
            let what = if cut > clip_end {
                format!("its last frame stands still for {:.1} s", cut - clip_end)
            } else {
                format!("the cut comes {:.2} s before its end, as it slows to a stop", clip_end - cut)
            };
            notes.push(format!(
                "videoClip ({}) plays out at {:.2}s and the picture leaves it at {:.2}s: {what}; the scene needs footage at least {:.1} s long from {:.2}s (make a longer clip; slowing it down or reshaping the scene to fit is not the fix)",
                c.get("id").and_then(Value::as_str).unwrap_or(""),
                clip_end,
                cut,
                (cut + CLIP_LEAVE_S - start) * speed,
                start
            ));
        }
    }
    notes
}

/// A clip that starts a moment after the scene laid over it: the scene is
/// open while nothing is under it yet, so the film's bare backdrop shows (the
/// DoorDash Short, 4 Dec 2026: a grey frame for 0.3 s under "Aldıkları",
/// whose door clip began 0.296 s after the scene). Starting the footage with
/// its scene is the fix.
pub fn late_clip_notes(data: &Value) -> Vec<String> {
    let comps = data.get("components").and_then(Value::as_array).map(|a| a.to_vec()).unwrap_or_default();
    let num = |c: &Value, k: &str| c.get(k).and_then(Value::as_f64);
    let is = |c: &Value, f: &dyn Fn(&str) -> bool| c.get("componentId").and_then(Value::as_str).is_some_and(f);
    let clips: Vec<&Value> = comps.iter().filter(|c| is(c, &|id| id == "videoClip")).collect();
    let mut notes = Vec::new();
    for c in &clips {
        let Some(start) = num(c, "start") else { continue };
        for scene in comps.iter().filter(|o| is(o, &|id| id.starts_with("htmlOverlay_"))) {
            let Some(opens) = num(scene, "start") else { continue };
            if !(opens < start - 0.02 && opens > start - 1.0) || num(scene, "end").is_some_and(|e| e <= start) {
                continue;
            }
            let covered = clips.iter().any(|o| num(o, "start").is_some_and(|s| s <= opens + 0.02) && num(o, "end").is_some_and(|e| e >= start - 0.02));
            if !covered {
                notes.push(format!(
                    "videoClip ({}) starts at {start:.2}s but the scene over it ({}) opens at {opens:.2}s: for {:.2} s nothing is under the scene and the bare backdrop shows; start the clip with the scene",
                    c.get("id").and_then(Value::as_str).unwrap_or(""),
                    scene.get("componentId").and_then(Value::as_str).unwrap_or("").trim_start_matches("htmlOverlay_"),
                    start - opens
                ));
            }
        }
    }
    notes
}

static PREVIEW_BUSY: AtomicBool = AtomicBool::new(false);

/// `preview_frames {times?, scale?}`: PNGs of the given moments (or of every
/// distinct stretch of the film) in `<bundle>/.preview/`, one contact sheet
/// of all of them, the measured box of every component in each, and the
/// problems and overlaps read from those boxes.
pub fn preview_frames(project: &crate::project::Project, base: &Path, args: &Value) -> Result<Value, String> {
    let data = crate::render::render_data_in(project, Some(base));
    let duration = data.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
    let mut times: Vec<f64> = match args.get("times") {
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_f64).filter(|t| *t >= 0.0).collect(),
        Some(other) if !other.is_null() => return Err("times must be an array of seconds, e.g. [0.8, 3.2]".into()),
        _ => Vec::new(),
    };
    if times.is_empty() {
        times = auto_times(&data, 12);
    }
    if times.len() > 24 {
        return Err(format!("{} times; at most 24 per call", times.len()));
    }
    let width = project.settings().width().max(1) as f64;
    let height = project.settings().height().max(1) as f64;
    // A sheet about 2400 px wide however many frames it holds.
    let per_row = times.len().min(if width > height { 3 } else { 6 }) as f64;
    let scale = match args.get("scale").and_then(Value::as_f64) {
        Some(s) => s.clamp(0.1, 1.0),
        None => (2400.0 / per_row / width).clamp(0.15, 0.5),
    };
    if PREVIEW_BUSY.swap(true, Ordering::SeqCst) {
        return Err("a preview is already running".into());
    }
    let result = (|| -> Result<Value, String> {
        let html = crate::render::render_html_in(project, Some(base));
        let player = base.join(".preview-player.html");
        std::fs::write(&player, html.as_bytes()).map_err(|e| format!("cannot write the player: {e}"))?;
        let out_dir = base.join(".preview");
        // A name keeps its latest call: looks under other names stay to be compared.
        let name = args.get("name").and_then(Value::as_str).unwrap_or("frame");
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err("name: letters, digits and '-' (it names the sheet and the frames)".into());
        }
        for old in std::fs::read_dir(&out_dir).into_iter().flatten().flatten() {
            let file = old.file_name().to_string_lossy().into_owned();
            let stamp = file.strip_prefix(name).and_then(|rest| rest.strip_prefix('-')).and_then(|rest| rest.strip_suffix(".png"));
            if stamp.is_some_and(|s| s == "sheet" || s.chars().all(|c| c.is_ascii_digit())) {
                let _ = std::fs::remove_file(old.path());
            }
        }
        let with_elements = args.get("elements").and_then(Value::as_bool) == Some(true);
        let report = measure_frames(&player, &out_dir, name, scale, &times, with_elements);
        let _ = std::fs::remove_file(&player);
        let report = report.map_err(|e| format!("preview failed: {e}"))?;
        let frames: Vec<Value> = report.get("frames").and_then(Value::as_array).map(|f| f.to_vec()).unwrap_or_default();
        let (mut problems, overlaps) = layout_notes(&frames);
        problems.extend(figure_notes(&frames, width, height));
        problems.extend(frozen_clip_notes(&data));
        problems.extend(late_clip_notes(&data));
        // A 9:16 film is a Short: what YouTube lays over it hides text there.
        if (height / width - 16.0 / 9.0).abs() < 0.01 {
            problems.extend(shorts_safe_notes(&frames));
        }
        let mut r = Value::obj();
        r.set("sheet", report.get("sheet").cloned().unwrap_or(Value::Null));
        r.set("durationSeconds", Value::from_f64((duration * 100.0).round() / 100.0));
        r.set("frames", Value::Array(frames.iter().map(slim_frame).collect()));
        r.set("problems", Value::Array(problems.iter().map(|p| Value::str(p)).collect()));
        r.set("overlaps", Value::Array(overlaps.iter().map(|p| Value::str(p)).collect()));
        r.set("sparse", Value::Array(sparse_notes(&frames).iter().map(|p| Value::str(p)).collect()));
        r.set("still", Value::Array(still_notes(&frames).iter().map(|p| Value::str(p)).collect()));
        r.set(
            "next",
            Value::str("Open the sheet image and look at it: the boxes catch what leaves the frame sparse catches bare frames and still catches stretches of 4 s or more where the picture does not change (sample at most 1 s apart for it), not what looks dull or crowded. box is {x, y, w, h} in 0-1 of the frame, measured from the pixels the component painted; elements (with elements: true) are an HTML scene's pieces in its own 1080-wide pixels."),
        );
        Ok(r)
    })();
    PREVIEW_BUSY.store(false, Ordering::SeqCst);
    result
}

/// How long after a moment a component counts as settled (`Seen::settled`).
const SETTLE_S: f64 = 0.9;

/// The in-page halves of a preview (assets/stage): the painted box of every
/// component, how much of a captured frame is drawn on, a frame's coarse
/// look, and the contact sheet.
const MEASURE_JS: &str = include_str!("assets/stage/measure.js");
const DETAIL_JS: &str = include_str!("assets/stage/detail.js");
const LOOK_JS: &str = include_str!("assets/stage/look.js");
const SHEET_JS: &str = include_str!("assets/stage/sheet.js");

/// Draws each of `times` on the player page at `html` exactly as the MP4
/// render draws it, writes it as `<name>-<ms>.png` in `out_dir` and all of
/// them side by side, each under its time, as `<name>-sheet.png`. Returns
/// {width, height, duration, sheet, frames: [{time, path, components,
/// detail, look}]}.
///
/// Every component on screen at a time is also drawn ALONE on a canvas with
/// a margin around the frame, and the box of the pixels it really painted is
/// reported (0-1 of the frame, beyond that where it leaves it). `settled` is
/// the same component's box [`SETTLE_S`] later, when it is still on screen
/// then: entrances overshoot (springs, pops, particles flying in), so
/// leaving the frame is judged on the settled box.
pub(crate) fn measure_frames(html: &Path, out_dir: &Path, name: &str, scale: f64, times: &[f64], with_elements: bool) -> Result<Value, String> {
    measure_frames_kept(html, Some((out_dir, name)), scale, times, with_elements)
}

/// [`measure_frames`], writing the pictures and the sheet only when told
/// where (`keep`: folder and name): a check of the whole film looks at
/// hundreds of moments and keeps none.
pub(crate) fn measure_frames_kept(html: &Path, keep: Option<(&Path, &str)>, scale: f64, times: &[f64], with_elements: bool) -> Result<Value, String> {
    if let Some((out_dir, _)) = keep {
        std::fs::create_dir_all(out_dir).map_err(|e| format!("cannot create {}: {e}", out_dir.display()))?;
    }
    let mut stage = crate::chrome::Stage::open(html)?;
    stage.chrome.evaluate(&format!("window.__measure = {MEASURE_JS}; window.__detail = {DETAIL_JS}; window.__look = {LOOK_JS}; window.__shots = []; true"))?;
    let last = (stage.duration - 0.001).max(0.0);
    let measured = |stage: &mut crate::chrome::Stage, at: f64, elements: bool| -> Result<Vec<Value>, String> {
        let rows = stage.chrome.evaluate(&format!("JSON.stringify(__measure({at:.5}, {elements}))"))?;
        let rows = rows.as_str().and_then(|text| Value::parse(text).ok()).ok_or("the page measured nothing")?;
        Ok(rows.as_array().map(|r| r.to_vec()).unwrap_or_default())
    };
    let mut frames = Vec::new();
    for raw in times {
        let at = raw.min(last);
        stage.draw(at)?;
        // images a component asked for load after its first draw
        stage.chrome.evaluate("__stage.loaded(4000)")?;
        let mut components = measured(&mut stage, at, with_elements)?;
        let shot = stage.screenshot(scale, None, false)?;
        // The picture stays in the page for the sheet; detail and look are read from it there.
        let hold = if keep.is_some() { format!("__shots.push({{ png, label: '{at:.2} s' }}); ") } else { String::new() };
        let seen = stage.chrome.evaluate(&format!("(async () => {{ const png = '{shot}'; {hold}return JSON.stringify({{ detail: await __detail(png), look: await __look(png) }}); }})()"))?;
        let seen = seen.as_str().and_then(|text| Value::parse(text).ok()).unwrap_or(Value::Null);
        let mut path = Value::Null;
        if let Some((out_dir, name)) = keep {
            let file = out_dir.join(format!("{name}-{:06}.png", (at * 1000.0).round() as u64));
            std::fs::write(&file, crate::render::base64_decode(&shot).ok_or("Chrome returned a broken picture")?).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
            path = Value::str(&file.to_string_lossy());
        }
        let later = (at + SETTLE_S).min(last);
        if later > at + 0.05 {
            stage.draw(later)?;
            let settled = measured(&mut stage, later, false)?;
            for row in &mut components {
                let id = row.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                let stays = row.get("end").and_then(Value::as_f64).unwrap_or(0.0) - later > 0.02;
                let Some(then) = settled.iter().find(|s| s.get("id").and_then(Value::as_str) == Some(id.as_str())).filter(|_| stays) else { continue };
                if let Some(b) = then.get("box").filter(|b| !b.is_null()) {
                    row.set("settled", b.clone());
                }
                // a card still popping in is not cramped: only what stays so counts
                for key in ["cramped", "crossed"] {
                    let still: Vec<&str> = then.get(key).and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(|d| d.get("key").and_then(Value::as_str)).collect();
                    if let Some(list) = row.get_mut(key).and_then(Value::as_array_mut) {
                        list.retain(|c| c.get("key").and_then(Value::as_str).is_some_and(|k| still.contains(&k)));
                    }
                }
            }
        }
        let mut frame = Value::obj();
        frame.set("time", Value::from_f64((at * 1000.0).round() / 1000.0));
        frame.set("path", path);
        frame.set("components", Value::Array(components));
        frame.set("detail", seen.get("detail").cloned().unwrap_or(Value::Null));
        frame.set("look", seen.get("look").cloned().unwrap_or(Value::Null));
        frames.push(frame);
    }
    let mut sheet_path = Value::Null;
    if let Some((out_dir, name)) = keep {
        let sheet_png = stage.chrome.evaluate(&format!("({SHEET_JS})(__shots)"))?;
        let sheet = out_dir.join(format!("{name}-sheet.png"));
        std::fs::write(&sheet, sheet_png.as_str().and_then(crate::render::base64_decode).ok_or("the page drew no sheet")?).map_err(|e| format!("cannot write {}: {e}", sheet.display()))?;
        sheet_path = Value::str(&sheet.to_string_lossy());
    }
    let mut report = Value::obj();
    report.set("width", Value::from_f64(stage.width));
    report.set("height", Value::from_f64(stage.height));
    report.set("duration", Value::from_f64(stage.duration));
    report.set("sheet", sheet_path);
    report.set("frames", Value::Array(frames));
    Ok(report)
}

/// The painted box of every component on screen at each of `times`, on the
/// player page at `html`: one list of [`measure_frames`]' component rows per
/// time, without the pictures. Fast enough for hundreds of moments.
pub(crate) fn measure_boxes(html: &Path, times: &[f64]) -> Result<Vec<Value>, String> {
    let mut stage = crate::chrome::Stage::open(html)?;
    let list = times.iter().map(|t| format!("{t:.3}")).collect::<Vec<_>>().join(",");
    let rows = stage.chrome.evaluate(&format!("window.__measure = {MEASURE_JS}; JSON.stringify([{list}].map(at => {{ t = at; safeDraw(); return __measure(at, false); }}))"))?;
    let rows = rows.as_str().and_then(|text| Value::parse(text).ok()).ok_or("the page measured nothing")?;
    Ok(rows.as_array().map(|r| r.to_vec()).unwrap_or_default())
}

/// A picture of a web page, for a video that shows the real thing: headless
/// Chrome loads `url` at `width` x `height` CSS pixels, waits for load plus
/// `wait_ms` for late content, and returns the PNG at `scale` device pixels
/// per CSS pixel (2 = crisp when the video zooms in) with the page's title.
/// `full` captures the whole page height, at most 4 screens: a longer page
/// is a strip nobody can read in a frame.
pub fn capture_page(url: &str, width: f64, height: f64, scale: f64, wait_ms: u64, full: bool) -> Result<(Vec<u8>, String), String> {
    let (width, height, scale) = (width.clamp(320.0, 3840.0).round(), height.clamp(240.0, 3840.0).round(), scale.clamp(1.0, 3.0));
    let mut chrome = crate::chrome::Chrome::open()?;
    chrome.set_size(width, height, scale)?;
    chrome.navigate(url, std::time::Duration::from_secs(30))?;
    std::thread::sleep(std::time::Duration::from_millis(wait_ms.min(15_000)));
    let title = chrome.evaluate("document.title || ''")?.as_str().unwrap_or("").to_string();
    let mut h = height;
    if full {
        let page = chrome.evaluate("Math.ceil(document.documentElement.scrollHeight)")?.as_f64().unwrap_or(height);
        h = page.clamp(height, height * 4.0);
        chrome.set_size(width, h, scale)?;
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let png = crate::render::base64_decode(&chrome.screenshot(width, h, 1.0, None, false)?).unwrap_or_default();
    if png.len() < 200 {
        return Err("the page gave an empty picture".into());
    }
    Ok((png, title))
}

/// A frame of the report without the fields only `layout_notes` needs.
fn slim_frame(frame: &Value) -> Value {
    let mut f = Value::obj();
    f.set("time", frame.get("time").cloned().unwrap_or(Value::Null));
    f.set("path", frame.get("path").cloned().unwrap_or(Value::Null));
    if let Some(d) = frame.get("detail").filter(|d| !d.is_null()) {
        f.set("detail", d.clone());
    }
    let rows = frame.get("components").and_then(Value::as_array).unwrap_or(&[]);
    f.set(
        "components",
        Value::Array(
            rows.iter()
                .map(|row| {
                    let mut o = Value::obj();
                    o.set("id", row.get("id").cloned().unwrap_or(Value::Null));
                    o.set("componentId", row.get("componentId").cloned().unwrap_or(Value::Null));
                    o.set("box", row.get("box").cloned().unwrap_or(Value::Null));
                    if let Some(elements) = row.get("elements") {
                        o.set("elements", elements.clone());
                    }
                    // Where each figure stands and how tall it is, in the scene's 1080-wide pixels.
                    if let Some(figures) = row.get("figures") {
                        o.set("figures", figures.clone());
                    }
                    o
                })
                .collect(),
        ),
    );
    f
}

/// The image kinds a component can show, by the bytes they start with.
pub(crate) fn image_kind(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        Some(("png", "image/png"))
    } else if bytes.starts_with(&[0xFF, 0xD8]) {
        Some(("jpg", "image/jpeg"))
    } else if bytes.starts_with(b"RIFF") && bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        Some(("webp", "image/webp"))
    } else if bytes.starts_with(b"GIF8") {
        Some(("gif", "image/gif"))
    } else {
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(400)]).to_lowercase();
        (head.contains("<svg")).then_some(("svg", "image/svg+xml"))
    }
}

/// The mime type of a bundle image path, from its extension.
pub(crate) fn image_mime_of(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "svg" => Some("image/svg+xml"),
        _ => None,
    }
}

/// PNG pixel size, read from the header.
fn png_size(bytes: &[u8]) -> Option<(i64, i64)> {
    if bytes.len() < 24 || !bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return None;
    }
    let n = |i: usize| i64::from(u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]));
    Some((n(16), n(20)))
}

const MAX_IMAGE_BYTES: usize = 12 * 1024 * 1024;

/// `import_image {file | url | page, name?, width?, height?, full?}`: the
/// picture lands in `<bundle>/media/<name>.<ext>` and the result carries the
/// relative `src` to give a component. `fetch` downloads an image URL (the
/// server's HTTPS client).
pub fn import_image(
    base: &Path,
    args: &Value,
    fetch: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Value, String> {
    let text = |k: &str| args.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let (file, url, page) = (text("file"), text("url"), text("page"));
    if [file, url, page].iter().filter(|s| s.is_some()).count() != 1 {
        return Err("give exactly one of file (a local image), url (an image URL) or page (a web page to screenshot)".into());
    }
    let mut title = String::new();
    let bytes: Vec<u8> = if let Some(page) = page {
        if !(page.starts_with("https://") || page.starts_with("http://")) {
            return Err("page must be an http(s) URL".into());
        }
        let number = |key: &str, fallback: f64| args.get(key).and_then(Value::as_f64).filter(|n| *n > 0.0).unwrap_or(fallback);
        let wait = args.get("wait").and_then(Value::as_f64).unwrap_or(1200.0).max(0.0) as u64;
        let full = args.get("full").and_then(Value::as_bool).unwrap_or(false);
        let (bytes, said) = capture_page(page, number("width", 1280.0), number("height", 800.0), number("scale", 2.0), wait, full).map_err(|e| format!("capture failed: {e}"))?;
        title = said;
        bytes
    } else if let Some(file) = file {
        std::fs::read(file).map_err(|e| format!("cannot read {file}: {e}"))?
    } else {
        fetch(url.unwrap())?
    };
    if bytes.len() > MAX_IMAGE_BYTES {
        return Err(format!("the image is {} MB; at most 12 MB", bytes.len() / (1024 * 1024)));
    }
    let Some((ext, _)) = image_kind(&bytes) else {
        return Err("that is not a PNG, JPEG, WebP, GIF or SVG image".into());
    };
    let wanted = text("name").map(str::to_string).unwrap_or_else(|| {
        let from = file.or(url).or(page).unwrap_or("image");
        let last = from.trim_end_matches('/').rsplit('/').next().unwrap_or("image");
        let last = last.split(['?', '#']).next().unwrap_or(last);
        let stem = last.rsplit_once('.').map(|(s, _)| s).unwrap_or(last);
        if page.is_some() { format!("page-{}", from.split("//").nth(1).unwrap_or(from)) } else { stem.to_string() }
    });
    let mut name = crate::ui::slug(&wanted);
    name.truncate(48);
    let dir = base.join("media");
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join(format!("{name}.{ext}"));
    std::fs::write(&path, &bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let src = format!("media/{name}.{ext}");
    let mut r = Value::obj();
    r.set("src", Value::str(&src));
    r.set("path", Value::str(&path.to_string_lossy()));
    r.set("bytes", Value::Int(bytes.len() as i64));
    if let Some((w, h)) = png_size(&bytes) {
        r.set("width", Value::Int(w));
        r.set("height", Value::Int(h));
    }
    if !title.is_empty() {
        r.set("title", Value::str(&title));
    }
    r.set(
        "use",
        Value::str(&format!(
            "add_component imageOverlay {{params: {{src: '{src}', width, height}}}} shows it framed; in a code overlay pass it as a param ({{image: '{src}'}}) and draw it with sw.image(ctx, params.image, x, y, w, h, {{radius, fit: 'cover' | 'contain', focus: {{x, y}}, zoom}}) — focus and zoom move across a screenshot. It is embedded when the film is exported."
        )),
    );
    Ok(r)
}

/// A bundle-relative image path (`media/shot.png`) as the image itself, a
/// data URI. None for anything else: a URL, a data URI, a path that climbs
/// out of the bundle or is absolute, a missing or oversized file.
fn local_image_uri(path: &str, base: &Path) -> Option<String> {
    let local = !path.contains("://") && !path.starts_with("data:") && !path.contains("..") && path.len() < 300 && !path.contains('\n');
    let mime = image_mime_of(path).filter(|_| local && !Path::new(path).is_absolute())?;
    let bytes = std::fs::read(base.join(path)).ok().filter(|b| b.len() <= MAX_IMAGE_BYTES)?;
    Some(format!("data:{mime};base64,{}", crate::render::base64_encode(&bytes)))
}

/// Markup or CSS with the bundle images it points at (`src="media/a.png"`,
/// `url(media/a.png)`) embedded. None when it points at none.
fn embed_in_markup(text: &str, base: &Path) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some(at) = ["src=\"", "src='", "url(\"", "url('", "url("].iter().filter_map(|open| rest.find(open).map(|i| (i, *open))).min() {
        let (index, open) = at;
        let close = match open.chars().last() {
            Some('(') => ')',
            Some(quote) => quote,
            None => break,
        };
        let from = index + open.len();
        let Some(length) = rest[from..].find(close) else {
            break;
        };
        out.push_str(&rest[..from]);
        let path = &rest[from..from + length];
        match local_image_uri(path, base) {
            Some(uri) => {
                out.push_str(&uri);
                changed = true;
            }
            None => out.push_str(path),
        }
        rest = &rest[from + length..];
    }
    out.push_str(rest);
    changed.then_some(out)
}

/// Replaces every bundle-relative image path in a component's params — a
/// param that is one (`media/shot.png`), or one named inside markup or CSS —
/// with the image itself, so the exported player and the rendered video
/// carry their pictures with them.
pub(crate) fn embed_local_images(value: &mut Value, base: &Path) {
    match value {
        Value::Str(s) => {
            if let Some(embedded) = local_image_uri(s, base).or_else(|| embed_in_markup(s, base)) {
                *s = embedded;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| embed_local_images(v, base)),
        Value::Object(entries) => entries.iter_mut().for_each(|(_, v)| embed_local_images(v, base)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(time: f64, rows: &str) -> Value {
        Value::parse(&format!(r#"{{"time": {time}, "path": "f.png", "components": {rows}}}"#)).unwrap()
    }

    #[test]
    fn text_and_captions_under_the_shorts_controls_are_problems() {
        // As on an iPhone: a label at the left edge (cropped), captions at 78 %
        // of the height (under the channel name), a title in the top bar.
        let rows = r#"[{"id": "cmp_s", "componentId": "htmlOverlay_kaynak", "start": 10, "end": 20, "box": {"x": 0, "y": 0, "w": 1, "h": 1},
                         "text": {"x": 0.02, "y": 0.05, "w": 0.8, "h": 0.2}},
                        {"id": "cmp_k", "componentId": "kineticWords", "start": 0, "end": 60, "box": {"x": 0.2, "y": 0.75, "w": 0.6, "h": 0.05}},
                        {"id": "cmp_ok", "componentId": "htmlOverlay_ic", "start": 10, "end": 20, "text": {"x": 0.15, "y": 0.2, "w": 0.7, "h": 0.4}},
                        {"id": "cmp_r", "componentId": "htmlOverlay_ayar", "start": 10, "end": 20, "text": {"x": 0.15, "y": 0.4, "w": 0.72, "h": 0.15}, "underButtons": {"what": "Ödemede onay iste", "x": 945, "y": 1000}}]"#;
        let notes = shorts_safe_notes(&[frame(12.0, rows)]);
        assert_eq!(notes.len(), 3, "{notes:?}");
        assert!(notes[2].contains("cmp_r") && notes[2].contains("“Ödemede onay iste” under the like / comment column"), "{notes:?}");
        assert!(notes[0].contains("cmp_s") && notes[0].contains("left edge at x 22") && notes[0].contains("top at y 96"), "{notes:?}");
        assert!(notes[1].contains("captions") && notes[1].contains("bottom at y 1536"), "{notes:?}");
        // A scene just opening is not judged yet.
        assert!(shorts_safe_notes(&[frame(10.2, rows)]).iter().all(|n| !n.contains("cmp_s")));
    }

    #[test]
    fn a_piece_outside_its_card_or_against_its_border_is_a_problem() {
        // Seen in a 16:9 film: a speech bubble wider than its card, and the
        // last row of a list sitting on the card's bottom border.
        let rows = r#"[{"id": "cmp_k", "componentId": "htmlOverlay_b4", "box": {"x": 0.05, "y": 0.2, "w": 0.9, "h": 0.5}, "cover": 0.45, "start": 280, "end": 300,
            "cramped": [{"what": "Nasıl yardım edebilirim?", "box": "1 İnsanlar önce örnek konuşmalar", "side": "right", "kind": "spills", "gap": -38, "key": "a|b"},
                        {"what": "3", "box": "2 Cevapları iyiden kötüye sırala", "side": "bottom", "kind": "touches", "gap": 1, "key": "c|d"}]}]"#;
        let problems = layout_notes(&[frame(290.0, rows), frame(292.0, rows)]).0;
        assert_eq!(problems.len(), 2, "one line per piece, not per frame: {problems:?}");
        assert!(problems[0].contains("spills 38 px out of the right") && problems[0].contains("Nasıl yardım"), "{problems:?}");
        assert!(problems[1].contains("touches the bottom border") && problems[1].contains("1 px"), "{problems:?}");
        let crossed = r#"[{"id": "cmp_c", "componentId": "htmlOverlay_dar", "box": {"x": 0.1, "y": 0.2, "w": 0.8, "h": 0.3}, "cover": 0.24, "start": 0, "end": 9,
            "crossed": [{"a": "Siteye gir", "b": "Tarihi seç", "key": "s|t", "share": 64}]}]"#;
        let found = layout_notes(&[frame(4.0, crossed)]).0;
        assert!(found.iter().any(|p| p.contains("“Siteye gir” and “Tarihi seç” lie over each other") && p.contains("64%")), "{found:?}");
    }

    #[test]
    fn a_moment_is_picked_inside_every_distinct_stretch() {
        // The sample film: a background for all of it, a title over the
        // first words, four badges that pile up, a closing title.
        let data = Value::parse(
            r#"{"duration": 12.4, "components": [
            {"start": 0, "end": 12.4}, {"start": 0, "end": 1.68}, {"start": 1.85, "end": 4.23},
            {"start": 4.4, "end": 9.47}, {"start": 5.53, "end": 9.47}, {"start": 6.69, "end": 9.47},
            {"start": 8.18, "end": 9.47}, {"start": 9.64, "end": 12.3}]}"#,
        )
        .unwrap();
        let times = auto_times(&data, 12);
        // One per stretch that lasts: title, statement, 1..4 badges, closing.
        assert_eq!(times.len(), 7, "{times:?}");
        assert!(times[0] > 0.5 && times[0] < 1.68, "the first look is inside the title: {times:?}");
        assert!(times.iter().any(|t| *t > 8.18 && *t < 9.47), "all four badges are seen together: {times:?}");
        assert!(times.windows(2).all(|p| p[0] < p[1]));
        // A long film is thinned to the cap, first and last kept.
        let mut many = String::from(r#"{"duration": 100, "components": ["#);
        for i in 0..40 {
            many.push_str(&format!(r#"{{"start": {}, "end": {}}},"#, i * 2, i * 2 + 2));
        }
        many.push_str(r#"{"start": 80, "end": 100}]}"#);
        let thinned = auto_times(&Value::parse(&many).unwrap(), 12);
        assert!(thinned.len() <= 12 && thinned[0] < 2.0 && *thinned.last().unwrap() > 80.0, "{thinned:?}");
        assert_eq!(auto_times(&Value::parse(r#"{"duration": 4}"#).unwrap(), 12), vec![2.4]);
    }

    #[test]
    fn html_scene_text_beside_child_elements_is_measured() {
        // "→ konuşmayı<br>öğreniyor" has a <br> child, so it was not a leaf
        // and its text was never measured: it sat on the frame's bottom edge
        // and nothing reported it.
        let tool = MEASURE_JS;
        assert!(tool.contains("n.nodeType === 3 && n.textContent.trim()"), "an element's own text nodes are not looked at");
        assert!(tool.contains("if (el.firstElementChild && !own.length) continue;"), "elements with children and text of their own are skipped");
        assert!(!tool.contains("el.tagName === 'STYLE' || el.firstElementChild) continue"), "the old leaf-only rule is back");
        // a picture cropped by a frame inside the scene is measured as the frame shows it
        assert!(tool.contains("const w = windowOf(el);") && tool.contains("if (qr <= ql || qb <= qt) continue;"), "a cropped element is measured at its full size");
        // --elements lists a scene's pieces in the pixels its CSS is written in
        assert!(tool.contains("row.elements = row.elements || []") && tool.contains("Math.round(v / stage.width * W)"), "a scene's pieces are not listed");
    }

    #[test]
    fn a_bare_frame_is_called_out_with_what_is_on_it() {
        // The first rehearsal: "Hangi kelime" alone on flat espresso.
        let frames = vec![
            Value::parse(r#"{"time": 23.1, "detail": 0.08, "components": [
                {"id": "k", "componentId": "kineticType", "box": {"x": 0.3, "y": 0.35, "w": 0.4, "h": 0.05}, "cover": 0.02},
                {"id": "c", "componentId": "kineticWords", "box": {"x": 0.2, "y": 0.78, "w": 0.6, "h": 0.03}, "cover": 0.02}]}"#).unwrap(),
            Value::parse(r#"{"time": 2.0, "detail": 0.91, "components": []}"#).unwrap(),
            Value::parse(r#"{"time": 4.0, "components": []}"#).unwrap(),
            Value::parse(r#"{"time": 4.6, "detail": 0.02, "components": [{"id": "t", "componentId": "transitionPush", "box": null, "cover": 0}]}"#).unwrap(),
        ];
        let notes = sparse_notes(&frames);
        assert_eq!(notes.len(), 1, "a transition's covered moment is not a bare frame: {notes:?}");
        assert!(notes[0].contains("23.1s") && notes[0].contains("8%") && notes[0].contains("kineticType"), "{}", notes[0]);
        assert!(!notes[0].contains("kineticWords"), "captions are not the frame's content: {}", notes[0]);
    }

    #[test]
    fn what_arrives_from_outside_a_moment_later_is_not_off_the_frame() {
        // Blocks slide in from the left 0.9 s after this moment: in the frame
        // now, past its edge in the settled look.
        let arriving = r#"[{"id": "cmp_s", "componentId": "htmlOverlay_pist", "box": {"x": 0.07, "y": 0.1, "w": 0.6, "h": 0.4}, "settled": {"x": -0.3, "y": 0.1, "w": 0.97, "h": 0.4}, "cover": 0.24, "start": 33, "end": 47}]"#;
        assert!(layout_notes(&[frame(40.3, arriving)]).0.is_empty());
        let left_there = r#"[{"id": "cmp_s", "componentId": "htmlOverlay_pist", "box": {"x": -0.3, "y": 0.1, "w": 0.97, "h": 0.4}, "settled": {"x": -0.25, "y": 0.1, "w": 0.92, "h": 0.4}, "cover": 0.38, "start": 33, "end": 47}]"#;
        let problems = layout_notes(&[frame(40.3, left_there)]).0;
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("25% of the width past the left edge"), "{problems:?}");
    }

    #[test]
    fn a_scene_opening_over_another_is_not_an_overlap() {
        // 0.3 s into a push: the new scene crosses the captions on its way in.
        let rows = |t_start: f64| format!(
            r#"[{{"id": "cmp_a", "componentId": "htmlOverlay_a", "box": {{"x": 0.05, "y": 0.1, "w": 0.9, "h": 0.5}}, "cover": 0.45, "start": 0, "end": 19.4}},
            {{"id": "cmp_b", "componentId": "htmlOverlay_b", "box": {{"x": 0.05, "y": 0.7, "w": 0.9, "h": 0.2}}, "cover": 0.18, "start": {t_start}, "end": 33}},
            {{"id": "cmp_k", "componentId": "kineticWords", "box": {{"x": 0.1, "y": 0.75, "w": 0.8, "h": 0.05}}, "cover": 0.04, "start": 0, "end": 50}}]"#
        );
        assert!(layout_notes(&[frame(19.1, &rows(18.8))]).1.is_empty(), "the scene is still arriving");
        let settled = layout_notes(&[frame(19.1, &rows(12.0))]).1;
        assert_eq!(settled.len(), 1, "once it has arrived, covering the captions is a finding: {settled:?}");
        assert!(settled[0].contains("htmlOverlay_b") && settled[0].contains("kineticWords"), "{settled:?}");
    }

    #[test]
    fn measured_boxes_become_problems_and_overlaps() {
        // Boxes as assets/stage/measure.js measured them on the sample film
        // while its title was too large: 104 px type ran off both sides.
        let frames = vec![
            frame(
                0.8,
                r#"[{"id": "cmp_bg", "componentId": "meshBackground", "box": null, "cover": 0, "start": 0, "end": 12.4},
                {"id": "cmp_t", "componentId": "kickerTitle", "box": {"x": -0.031, "y": 0.26, "w": 1.062, "h": 0.063}, "cover": 0.06, "start": 0, "end": 1.68},
                {"id": "cmp_k", "componentId": "kineticWords", "box": {"x": 0.082, "y": 0.771, "w": 0.85, "h": 0.051}, "cover": 0.043, "start": 0, "end": 12.2}]"#,
            ),
            frame(
                1.2,
                r#"[{"id": "cmp_t", "componentId": "kickerTitle", "box": {"x": -0.031, "y": 0.26, "w": 1.062, "h": 0.063}, "cover": 0.06, "start": 0, "end": 1.68}]"#,
            ),
        ];
        let (problems, overlaps) = layout_notes(&frames);
        assert_eq!(problems.len(), 1, "one line per component, not per frame: {problems:?}");
        assert!(problems[0].contains("kickerTitle (cmp_t)") && problems[0].contains("left edge") && problems[0].contains("right edge"), "{problems:?}");
        assert!(overlaps.is_empty(), "{overlaps:?}");

        // A title set where the captions are, a card that shows nothing, a
        // drawing that threw, and a background that is never a problem.
        let frames = vec![frame(
            5.0,
            r#"[{"id": "cmp_bg", "componentId": "auroraBackground", "box": {"x": -0.3, "y": -0.3, "w": 1.6, "h": 1.6}, "cover": 1, "start": 0, "end": 12},
            {"id": "cmp_t", "componentId": "gradientTitle", "box": {"x": 0.1, "y": 0.76, "w": 0.8, "h": 0.05}, "cover": 0.04, "start": 4, "end": 9},
            {"id": "cmp_k", "componentId": "kineticWords", "box": {"x": 0.08, "y": 0.75, "w": 0.85, "h": 0.1}, "cover": 0.085, "start": 0, "end": 12},
            {"id": "cmp_s", "componentId": "statBadge", "box": null, "cover": 0, "start": 2, "end": 9},
            {"id": "cmp_c", "componentId": "codeOverlay_intro", "box": null, "cover": 0, "start": 4.8, "end": 9, "error": "x is not defined"},
            {"id": "cmp_p", "componentId": "punchIn", "box": null, "cover": 0, "start": 2, "end": 9}]"#,
        )];
        let (problems, overlaps) = layout_notes(&frames);
        assert_eq!(overlaps.len(), 1, "{overlaps:?}");
        assert!(overlaps[0].contains("gradientTitle") && overlaps[0].contains("kineticWords") && overlaps[0].contains("100%"), "{overlaps:?}");
        assert!(problems.iter().any(|p| p.contains("statBadge (cmp_s) painted nothing")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("codeOverlay_intro (cmp_c) threw") && p.contains("x is not defined")), "{problems:?}");
        assert!(!problems.iter().any(|p| p.contains("auroraBackground") || p.contains("punchIn")), "{problems:?}");
        // A caption whose emphasised last word reaches the right edge (as the
        // sample film's did at 12.55 s), next to one with room on both sides.
        let frames = vec![frame(
            12.55,
            r#"[{"id": "cmp_k", "componentId": "kineticWords", "box": {"x": 0.045, "y": 0.797, "w": 0.954, "h": 0.072}, "cover": 0.07, "start": 0, "end": 17},
            {"id": "cmp_ok", "componentId": "kickerTitle", "box": {"x": 0.08, "y": 0.3, "w": 0.84, "h": 0.06}, "cover": 0.05, "start": 0, "end": 17}]"#,
        )];
        let (tight, _) = layout_notes(&frames);
        assert_eq!(tight.len(), 1, "{tight:?}");
        assert!(tight[0].contains("kineticWords (cmp_k) sits against the right edge"), "{tight:?}");
        // A film strip that scrolls across the whole width and a body flying
        // in from outside the frame, both marked as meant to: no finding. The
        // same boxes unmarked are two.
        let rows = |bleed: bool| {
            vec![frame(
                13.4,
                &format!(
                    r#"[{{"id": "cmp_strip", "componentId": "codeOverlay_render", "box": {{"x": -0.3, "y": 0.5, "w": 1.54, "h": 0.12}}, "cover": 0.12, "start": 12, "end": 15, "bleed": {bleed}}},
                    {{"id": "cmp_theia", "componentId": "codeOverlay_gezegen", "box": {{"x": 0.004, "y": 0.2, "w": 0.6, "h": 0.4}}, "cover": 0.24, "start": 12, "end": 15, "bleed": {bleed}}}]"#
                ),
            )]
        };
        assert!(layout_notes(&rows(true)).0.is_empty());
        assert_eq!(layout_notes(&rows(false)).0.len(), 2);
        // A headline caught mid-pop (scaled 108 %, 4 % past each side) that
        // sits inside the frame once settled is not reported; one that is
        // still too wide when settled is.
        let pop = |settled_w: f64| {
            vec![frame(
                3.5,
                &format!(
                    r#"[{{"id": "cmp_pop", "componentId": "heroTitle", "box": {{"x": -0.04, "y": 0.4, "w": 1.08, "h": 0.1}}, "cover": 0.1, "start": 0, "end": 5,
                        "settled": {{"x": {x}, "y": 0.4, "w": {settled_w}, "h": 0.1}}}}]"#,
                    x = (1.0 - settled_w) / 2.0
                ),
            )]
        };
        assert!(layout_notes(&pop(0.9)).0.is_empty(), "{:?}", layout_notes(&pop(0.9)).0);
        let wide = layout_notes(&pop(1.1)).0;
        assert_eq!(wide.len(), 1, "{wide:?}");
        assert!(wide[0].contains("5% of the width past the left edge"), "{wide:?}");
        // The drawing only just started: blank is its entrance, not a fault.
        assert!(!problems.iter().any(|p| p.contains("cmp_c) painted nothing")), "{problems:?}");
    }

    #[test]
    fn a_clip_that_plays_out_before_its_scene_ends_is_flagged() {
        // The prova's café clip: 107 frames at 24 fps (4.46 s) from 32.25 s,
        // the component to 38.62 s, the closing scene cutting over it at 37.78 s.
        let frames = (0..107).map(|i| format!("\"media/k/f{i:05}.jpg\"")).collect::<Vec<_>>().join(",");
        let data = |speed: &str| Value::parse(&format!(r#"{{"duration": 42.3, "components": [
            {{"id": "clip", "componentId": "videoClip", "start": 32.25, "end": 38.62, "params": {{"fps": 24, {speed} "frames": [{frames}]}}}},
            {{"id": "s1", "componentId": "htmlOverlay_sirada", "start": 31.08, "end": 37.78, "params": {{}}}},
            {{"id": "s2", "componentId": "htmlOverlay_kapanis", "start": 37.78, "end": 42.3, "params": {{}}}}]}}"#)).unwrap();
        let notes = frozen_clip_notes(&data(""));
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("plays out at 36.71s") && notes[0].contains("stands still for 1.1 s") && notes[0].contains("at least 5.9 s long from 32.25s"), "{notes:?}");
        // Slowed to just reach the cut, it is still on its last moments there.
        let tight = frozen_clip_notes(&data(r#""speed": 0.8,"#));
        assert!(tight.len() == 1 && tight[0].contains("as it slows to a stop"), "{tight:?}");
        // Leaving it 0.6 s before its end: nothing to say.
        assert!(frozen_clip_notes(&data(r#""speed": 0.7,"#)).is_empty());
        // A looping clip never stops.
        assert!(frozen_clip_notes(&data(r#""loop": true,"#)).is_empty());
    }

    #[test]
    fn a_clip_that_starts_after_its_scene_opens_is_flagged() {
        // The DoorDash Short: "Aldıkları" opens at 15.10 s, the door clip under it at 15.40 s,
        // and the hook clip before them ended at 8.0 s.
        let data = |clip_start: f64| Value::parse(&format!(r#"{{"duration": 42.2, "components": [
            {{"id": "kanca", "componentId": "videoClip", "start": 0, "end": 8.0, "params": {{}}}},
            {{"id": "kapi", "componentId": "videoClip", "start": {clip_start}, "end": 20.0, "params": {{}}}},
            {{"id": "s1", "componentId": "htmlOverlay_kaynak", "start": 7.9, "end": 15.1, "params": {{}}}},
            {{"id": "s2", "componentId": "htmlOverlay_alinanlar", "start": 15.1, "end": 18.6, "params": {{}}}}]}}"#)).unwrap();
        let notes = late_clip_notes(&data(15.396));
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("(kapi) starts at 15.40s") && notes[0].contains("(alinanlar) opens at 15.10s") && notes[0].contains("for 0.30 s"), "{notes:?}");
        // Starting with the scene, or before it: nothing to say.
        assert!(late_clip_notes(&data(15.1)).is_empty());
        assert!(late_clip_notes(&data(14.8)).is_empty());
    }

    #[test]
    fn a_held_picture_is_flagged_and_a_changing_one_is_not() {
        let frame = |t: f64, level: f64| {
            let mut f = Value::obj();
            f.set("time", Value::from_f64(t));
            f.set("look", Value::Array((0..40).map(|i| Value::from_f64(level + (i % 3) as f64)).collect()));
            f
        };
        // 2-7 s: the same picture, drifting by a point (a slow camera move); a cut at 8 s.
        let held: Vec<Value> = (0..10).map(|t| frame(t as f64, if t < 2 { 40.0 } else if t < 8 { 120.0 + t as f64 * 0.5 } else { 200.0 })).collect();
        let notes = still_notes(&held);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].contains("from 2s to 7s"), "{notes:?}");
        // Something new every two seconds: nothing to say.
        let lively: Vec<Value> = (0..10).map(|t| frame(t as f64, (t / 2) as f64 * 30.0)).collect();
        assert!(still_notes(&lively).is_empty());
        // Samples further apart than a second cannot tell a held picture.
        let sparse: Vec<Value> = (0..5).map(|t| frame(t as f64 * 3.0, 100.0)).collect();
        assert!(still_notes(&sparse).is_empty());
    }

    #[test]
    fn an_imported_image_lands_in_media_and_is_embedded_on_export() {
        let dir = std::env::temp_dir().join(format!("sw-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A real 1x1 PNG, written as a file the user might hand over.
        let png: Vec<u8> = vec![
            0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, 0x49, 0x48, 0x44, 0x52, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0,
            0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0, 0x1F, 0, 5, 0, 1,
            0xFF, 0x89, 0x99, 0x3D, 0x1D, 0, 0, 0, 0, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
        ];
        let source = dir.join("Ana Ekran @2x.png");
        std::fs::write(&source, &png).unwrap();
        let no_fetch = |_: &str| -> Result<Vec<u8>, String> { Err("offline".into()) };

        let mut args = Value::obj();
        args.set("file", Value::str(&source.to_string_lossy()));
        let out = import_image(&dir, &args, &no_fetch).unwrap();
        assert_eq!(out.get("src").and_then(Value::as_str), Some("media/ana-ekran-2x.png"));
        assert_eq!(out.get("width").and_then(Value::as_i64), Some(1));
        assert_eq!(std::fs::read(dir.join("media/ana-ekran-2x.png")).unwrap(), png);

        // The same bytes from a URL, named by the caller.
        let mut args = Value::obj();
        args.set("url", Value::str("https://example.com/a/logo.png?v=3"));
        args.set("name", Value::str("Marka Logosu"));
        let fetched = import_image(&dir, &args, &|_| Ok(png.clone())).unwrap();
        assert_eq!(fetched.get("src").and_then(Value::as_str), Some("media/marka-logosu.png"));

        // Not an image, two sources, a non-web page: refused with the reason.
        let mut bad = Value::obj();
        bad.set("url", Value::str("https://example.com/page"));
        assert!(import_image(&dir, &bad, &|_| Ok(b"<!doctype html><html>".to_vec())).unwrap_err().contains("not a PNG"));
        bad.set("file", Value::str("x.png"));
        assert!(import_image(&dir, &bad, &no_fetch).unwrap_err().contains("exactly one"));
        let mut page = Value::obj();
        page.set("page", Value::str("file:///etc/passwd"));
        assert!(import_image(&dir, &page, &no_fetch).unwrap_err().contains("http(s)"));

        // On export the short path becomes the picture; code and URLs do not.
        let mut params = Value::parse(
            r#"{"src": "media/ana-ekran-2x.png", "layers": [{"image": "media/marka-logosu.png"}],
            "url": "https://example.com/a.png", "missing": "media/none.png", "up": "../secret.png",
            "code": "sw.image(ctx, 'media/ana-ekran-2x.png', 0, 0, 10, 10)"}"#,
        )
        .unwrap();
        embed_local_images(&mut params, &dir);
        let s = |k: &str| params.get(k).and_then(Value::as_str).unwrap().to_string();
        assert!(s("src").starts_with("data:image/png;base64,iVBORw0KGgo"), "{}", s("src"));
        let layer = params.get("layers").and_then(Value::as_array).unwrap()[0].get("image").and_then(Value::as_str).unwrap();
        assert!(layer.starts_with("data:image/png;base64,"));
        assert_eq!(s("url"), "https://example.com/a.png");
        assert_eq!(s("missing"), "media/none.png");
        assert_eq!(s("up"), "../secret.png");
        assert!(s("code").contains("'media/ana-ekran-2x.png'"));
        // An HTML scene names its pictures in markup and CSS; those are
        // embedded in place, and what is not a bundle image is left alone.
        let mut scene = Value::parse(
            r#"{"html": "<img src=\"media/ana-ekran-2x.png\" alt=\"a\"><img src='https://example.com/b.png'><img src=\"media/none.png\">",
            "css": ".hero { background: url(media/marka-logosu.png) center / cover; } .x { background: url('../up.png'); }"}"#,
        )
        .unwrap();
        embed_local_images(&mut scene, &dir);
        let html = scene.get("html").and_then(Value::as_str).unwrap();
        assert!(html.starts_with("<img src=\"data:image/png;base64,iVBORw0KGgo"), "{html}");
        assert!(html.contains("alt=\"a\"><img src='https://example.com/b.png'><img src=\"media/none.png\">"), "{html}");
        let css = scene.get("css").and_then(Value::as_str).unwrap();
        assert!(css.contains("url(data:image/png;base64,") && css.ends_with(".x { background: url('../up.png'); }"), "{css}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_figure_on_nothing_too_small_or_buried_is_a_problem() {
        let frame = |figure: &str| {
            let row = format!(r#"{{"id": "cmp_1", "componentId": "codeOverlay_dawn", "box": {{"x": 0, "y": 0, "w": 1, "h": 1}}, "cover": 1, "start": 0, "end": 9, "figures": [{figure}]}}"#);
            Value::parse(&format!(r#"{{"time": 2, "components": [{row}]}}"#)).unwrap()
        };
        let stands = r#"{"name": "keeper", "x": 430, "y": 1380, "tall": 420, "grounded": true, "gap": 0, "covered": 0.05, "seated": false, "floating": false, "distant": false}"#;
        assert!(figure_notes(&[frame(stands)], 1080.0, 1920.0).is_empty());
        // On the sea, a tenth of the frame tall, half under a glowing page: three findings.
        let wrong = r#"{"name": "keeper", "x": 430, "y": 1380, "tall": 150, "grounded": false, "gap": null, "covered": 0.52, "seated": false, "floating": false, "distant": false}"#;
        let notes = figure_notes(&[frame(wrong), frame(wrong)], 1080.0, 1920.0);
        assert_eq!(notes.len(), 3, "once each, however many frames show it: {notes:?}");
        assert!(notes[0].contains("keeper stands on nothing at 2s") && notes[0].contains("no ground is declared") && notes[0].contains("sw.ground"), "{}", notes[0]);
        assert!(notes[1].contains("150 px tall") && notes[1].contains("under 307 px"), "{}", notes[1]);
        assert!(notes[2].contains("52 % of keeper's head is painted over"), "{}", notes[2]);
        // What is meant is said, and then not reported: swimming, seated, far away.
        for meant in [wrong.replace(r#""floating": false"#, r#""floating": true"#), wrong.replace(r#""seated": false"#, r#""seated": true"#)] {
            assert!(!figure_notes(&[frame(&meant)], 1080.0, 1920.0).iter().any(|n| n.contains("stands on nothing")));
        }
        assert!(!figure_notes(&[frame(&wrong.replace(r#""distant": false"#, r#""distant": true"#))], 1080.0, 1920.0).iter().any(|n| n.contains("too small")));
        // In a landscape frame the short side is its height: 1080 x 607.5 in scene pixels.
        assert!(figure_notes(&[frame(&stands.replace("420", "230"))], 1920.0, 1080.0).is_empty(), "230 px is enough of 607");
        assert!(!figure_notes(&[frame(&stands.replace("420", "230"))], 1080.0, 1920.0).is_empty(), "and lost in 1920");
        let near = stands.replace(r#""grounded": true, "gap": 0"#, r#""grounded": false, "gap": 46"#);
        assert!(figure_notes(&[frame(&near)], 1080.0, 1920.0)[0].contains("the nearest ground is 46 px away"));
    }

    /// One preview at a time, as the editor allows: the tests that take one wait their turn.
    static ONE_PREVIEW: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn the_engine_says_where_its_figures_stand() {
        // The same figure three ways in a code overlay: over a declared
        // ground, over nothing, and under a slab drawn after it.
        if !crate::chrome::chrome_for_tests() {
            return;
        }
        let _turn = ONE_PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::chrome::temp_dir("sw-figures-").unwrap();
        let look = |code: &str| -> Vec<String> {
            let mut doc = crate::edits::Document::new(crate::server::blank_project("t", true));
            let mut args = Value::parse(r#"{"componentId": "codeOverlay_room", "start": 0, "end": 4, "params": {}}"#).unwrap();
            args.get_mut("params").unwrap().set("code", Value::str(code));
            doc.apply_edits(None, None, &[crate::edits::EditOp::new("add_component", args)]).unwrap();
            let report = preview_frames(doc.project(), &dir, &Value::parse(r#"{"times": [1]}"#).unwrap()).unwrap();
            report.get("problems").and_then(Value::as_array).unwrap().iter().filter_map(Value::as_str).map(str::to_string).collect()
        };
        let room = "ctx.fillStyle = '#E8DCC0'; ctx.fillRect(0, 0, W, H); ctx.fillStyle = '#8A6A45'; ctx.fillRect(0, 1400, W, 520);";
        let figure = "sw.character(ctx, { x: 540, y: 1400 - 170 * 2.2, scale: 2.2, label: 'usta' });";
        let stands = look(&format!("{room} sw.ground(ctx, 1400); {figure}"));
        assert!(!stands.iter().any(|p| p.contains("usta")), "{stands:?}");
        let floats = look(&format!("{room} {figure}"));
        assert!(floats.iter().any(|p| p.contains("usta stands on nothing")), "{floats:?}");
        let buried = look(&format!("{room} sw.ground(ctx, 1400); {figure} ctx.fillStyle = '#FFF4C2'; ctx.fillRect(300, 700, 480, 420);"));
        assert!(buried.iter().any(|p| p.contains("of usta's head is painted over")), "{buried:?}");
        // A desk over its legs hides nothing a viewer needs.
        let desk = look(&format!("{room} sw.ground(ctx, 1400); {figure} ctx.fillStyle = '#5A4028'; ctx.fillRect(300, 1180, 480, 220);"));
        assert!(!desk.iter().any(|p| p.contains("painted over")), "{desk:?}");
        let tiny = look(&format!("{room} sw.ground(ctx, 1400); sw.character(ctx, {{ x: 540, y: 1400 - 170 * 0.8, scale: 0.8, label: 'usta' }});"));
        assert!(tiny.iter().any(|p| p.contains("too small to read")), "{tiny:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_3d_scene_is_drawn_from_the_films_time_and_the_same_frame_twice() {
        // A blue box and a phone under a sun, the camera pushing in at 2 s:
        // three.js in the same Chrome. The frame at 1 s and the one at 3 s
        // differ (the camera moved); the frame at 3 s drawn by a second page
        // is the same, pixel for pixel.
        if !crate::chrome::chrome_for_tests() {
            return;
        }
        let _turn = ONE_PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::chrome::temp_dir("sw-3d-").unwrap();
        let mut doc = crate::edits::Document::new(crate::server::blank_project("t", true));
        let scene = Value::parse(
            r##"{"name": "kutu", "start": 0, "end": 4, "scene": {"background": "#101218", "camera": {"position": [0, 1.5, 7], "target": [0, 1, 0]},
                "ground": {"color": "#2A2D35"}, "objects": [{"id": "kutu", "type": "box", "size": [1.6, 1.6, 1.6], "radius": 0.2, "position": [0, 0.8, 0], "material": {"color": "#3987E5"}, "spin": [0, 30, 0]},
                {"id": "tel", "type": "phone", "height": 2, "position": [1.8, 1, 0]}],
                "animate": [{"target": "camera", "at": 2, "duration": 0.5, "to": {"position": [0, 1.3, 4]}}]}}"##,
        )
        .unwrap();
        doc.apply_edits(None, None, &[crate::edits::EditOp::new("set_scene3d", scene)]).unwrap();
        let shot = |t: &str| {
            let report = preview_frames(doc.project(), &dir, &Value::parse(&format!(r#"{{"times": [{t}]}}"#)).unwrap()).unwrap();
            let problems = report.get("problems").and_then(Value::as_array).unwrap().to_vec();
            assert!(problems.is_empty(), "{problems:?}");
            let frame = &report.get("frames").and_then(Value::as_array).unwrap()[0];
            let path = frame.get("path").and_then(Value::as_str).unwrap().to_string();
            (std::fs::read(path).unwrap(), frame.get("components").and_then(Value::as_array).unwrap()[0].get("box").cloned().unwrap())
        };
        let (early, painted) = shot("1");
        assert!(painted.get("w").and_then(Value::as_f64).unwrap() > 0.9, "the scene fills the frame: {painted}");
        let (late, _) = shot("3");
        let (again, _) = shot("3");
        assert_ne!(early, late, "the camera moved between 1 s and 3 s");
        assert_eq!(late, again, "the same frame drawn twice is the same picture");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solid_things_are_drawn_where_the_camera_sees_them() {
        // A red box on a ground, lit: WebGL in the same Chrome that draws
        // everything else. It paints inside the part of the frame it was
        // given, and the box's top is brighter than the side turned from
        // the light.
        if !crate::chrome::chrome_for_tests() {
            return;
        }
        let _turn = ONE_PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
        let dir = crate::chrome::temp_dir("sw-solid-").unwrap();
        let code = "const r = sw.solid(ctx, { box: { x: 0, y: 400, w: W, h: 800 }, camera: { yaw: 30, pitch: 25, distance: 8, target: [0, 1, 0] }, light: { yaw: -40, pitch: 60 }, ground: false, things: [{ shape: 'box', size: [2, 2, 2], at: [0, 1, 0], color: '#D9534F' }] });                     if (!r.ok) throw new Error('no WebGL');";
        let mut doc = crate::edits::Document::new(crate::server::blank_project("t", true));
        let mut args = Value::parse(r#"{"componentId": "codeOverlay_solid", "start": 0, "end": 4, "params": {}}"#).unwrap();
        args.get_mut("params").unwrap().set("code", Value::str(code));
        doc.apply_edits(None, None, &[crate::edits::EditOp::new("add_component", args)]).unwrap();
        let report = preview_frames(doc.project(), &dir, &Value::parse(r#"{"times": [1]}"#).unwrap()).unwrap();
        let problems = report.get("problems").and_then(Value::as_array).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        let painted = report.get("frames").and_then(Value::as_array).unwrap()[0].get("components").and_then(Value::as_array).unwrap()[0].get("box").cloned().unwrap();
        let n = |k: &str| painted.get(k).and_then(Value::as_f64).unwrap();
        assert!(n("y") > 0.2 && n("y") + n("h") < 0.63 && n("w") > 0.25 && n("w") < 0.9 && n("h") > 0.12, "the box was painted at {painted}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
