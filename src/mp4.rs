//! The deterministic MP4 render of a player page.
//!
//! The story is drawn frame by frame at t = i / fps — not captured from
//! playback — in ONE headless Chrome whose viewport is exactly the project's
//! frame ([`crate::chrome::Stage`]), at a lowered priority so the machine
//! stays usable while a render runs. Chrome is the only other program a
//! render needs.
//!
//! Picture: the page encodes it itself (assets/stage/fast.js). Each frame's
//! canvas is composited with the DOM overlays (captions, titles, HTML
//! scenes) and handed to a VideoEncoder — H.264 where this Chrome has it,
//! else VP9. The overlays are painted into the frame inside the page where
//! Chrome can (the pinned one does), else snapshotted — a transparent
//! screenshot — and either way only when they actually change. They are
//! rendered with reduced motion, so a CSS transition never leaves a frame
//! half-faded depending on how fast it was drawn.
//!
//! The film is cut into parts of ten seconds, each encoded on its own, and
//! several pages draw parts at once: the same page gives the same frames,
//! and the same file whether one page drew it or three.
//!
//! Sound: the page decodes the film's track (assets/stage/audio.js), this
//! side brings it to the project's loudness ([`crate::loudness`]), the page
//! encodes it (AAC, else Opus) and decodes it again, and what comes back is
//! measured: the report says what the file really holds, and a peak the
//! encoder pushed over the ceiling is limited lower and encoded again.
//!
//! [`crate::mux`] writes the two into the MP4.

use crate::chrome::Stage;
use crate::json::Value;
use crate::loudness::Measured;
use crate::media::{bytes_of, framed, told};
use crate::mux::{Audio, AudioCodec, Video, VideoCodec, Writer};
use std::path::Path;
use std::time::Instant;

pub struct Options {
    pub fps: f64,
    /// Stop after this many frames (0: the whole film).
    pub max_frames: u64,
    /// Bring the film's sound to this integrated loudness (LUFS) under this
    /// true peak (dBTP). None leaves the sound as the page made it.
    pub loudness: Option<(f64, f64)>,
}

impl Default for Options {
    fn default() -> Options {
        Options { fps: 30.0, max_frames: 0, loudness: None }
    }
}

/// What the render reports while it works.
pub enum Progress<'a> {
    /// How the frames are being made, once that is known.
    Started(&'a str),
    Frame { done: u64, total: u64 },
}

/// The bitrate a frame this size is encoded at, in kbit/s.
fn bitrate_kbps(width: f64, height: f64, fps: f64) -> u64 {
    (width * height * fps * 0.12 / 1000.0).round() as u64
}

/// An encoder adds a little overshoot of its own, so the sound is held this
/// far under the ceiling before it is encoded.
const ENCODER_HEADROOM: f64 = 0.5;

/// The film's sound, encoded for the MP4, and what it measures.
struct Sound {
    track: Audio,
    measured: Measured,
    /// The gain levelling took, in dB.
    gain: Option<f64>,
}

/// Decodes, levels, encodes and measures the film's sound in the page.
/// None when the film is silent.
fn encode_sound(stage: &mut Stage, seconds: f64, loudness: Option<(f64, f64)>) -> Result<Option<Sound>, String> {
    let Some(mut source) = crate::media::decode(&mut stage.chrome, None)? else { return Ok(None) };
    // The film's length, whatever the sound's: cut, or silence to the end.
    let film = (seconds * crate::media::RATE as f64).round() as usize;
    for channel in source.channels.iter_mut() {
        channel.resize(film, 0.0);
    }
    let mut level = loudness.map(|(lufs, true_peak)| crate::loudness::level(&source, lufs, true_peak - ENCODER_HEADROOM));
    for attempt in 0..3 {
        let encoded = crate::media::encode(&mut stage.chrome, level.as_ref().map_or(&source, |l| &l.pcm))?;
        let measured = crate::loudness::measure(&encoded.heard);
        if let (Some(level), Some((_, true_peak))) = (level.as_mut(), loudness) {
            // An encoder can overshoot a limited sound by several decibels on
            // one sharp consonant: while the encoded peak passes the ceiling,
            // the sound is limited lower and encoded again.
            if measured.peak > true_peak && attempt < 2 {
                level.limit_db -= measured.peak - true_peak + 0.3;
                level.pcm = crate::loudness::gain_and_limit(&source, level.gain_db, Some(level.limit_db), 1.0, 60.0);
                continue;
            }
        }
        return Ok(Some(Sound { track: encoded.track, measured, gain: level.as_ref().map(|l| l.gain_db) }));
    }
    unreachable!("the third try always returns")
}

/// The picture side of the page: compose, encode, hand over the stream.
const FAST_JS: &str = include_str!("assets/stage/fast.js");

/// One page set up to draw and encode parts of the film.
struct Painter {
    stage: Stage,
    /// 'avc' or 'vp9'.
    codec: String,
    /// The encoder and the way overlays are painted, for the progress line.
    how: String,
}

/// A part of the film, encoded: its frames (bytes, whether a player can
/// start there), the H.264 configuration record (empty for VP9), and the
/// frames' fingerprints when they were asked for.
struct Part {
    frames: Vec<(Vec<u8>, bool)>,
    record: Vec<u8>,
    prints: Vec<i64>,
    snapshots: u64,
}

impl Painter {
    fn start(mut stage: Stage, fps: f64) -> Result<Painter, String> {
        let kbps = bitrate_kbps(stage.width, stage.height, fps);
        let only = std::env::var("SW_VIDEO_CODEC").unwrap_or_default();
        // SW_OVERLAYS: gpu paints the overlays on the graphics card, screenshot keeps them out of the page's own painting.
        let overlays = std::env::var("SW_OVERLAYS").unwrap_or_default();
        let prints = if std::env::var_os("SW_RENDER_STATS").is_some() { "[]" } else { "null" };
        let how = stage.chrome.evaluate(&format!("window.__videoCodec = {}; window.__overlays = {}; window.__prints = {prints}; window.__fast = {FAST_JS}; __fast.init({fps}, {kbps})", Value::str(&only), Value::str(&overlays)))?;
        let how = told(how).ok_or("this Chrome cannot encode video (no VideoEncoder for H.264 or VP9)")?;
        let text = |key: &str| how.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        stage.chrome.send("Emulation.setDefaultBackgroundColorOverride", Value::parse(r#"{"color": {"r": 0, "g": 0, "b": 0, "a": 0}}"#).expect("valid JSON"))?;
        Ok(Painter { codec: text("codec"), how: text("how"), stage })
    }

    /// Draws and encodes frames `from..to`; `tick(n)` hears of every n more frames done.
    fn part(&mut self, from: u64, to: u64, tick: &dyn Fn(u64)) -> Result<Part, String> {
        let stage = &mut self.stage;
        stage.chrome.evaluate(&format!("__fast.begin({from})"))?;
        let mut part = Part { frames: Vec::with_capacity((to - from) as usize), record: Vec::new(), prints: Vec::new(), snapshots: 0 };
        let take = |stage: &mut Stage, part: &mut Part| -> Result<(), String> {
            let bytes = bytes_of(&stage.chrome.evaluate("__fast.take()")?)?;
            part.frames.extend(framed(&bytes, 1)?.into_iter().map(|(flags, frame)| (frame.to_vec(), flags[0] == 1)));
            Ok(())
        };
        let mut i = from;
        while i < to {
            let run = stage.chrome.evaluate(&format!("__fast.run({i}, {})", to.min(i + 90)))?;
            let next = run.get("next").and_then(Value::as_i64).ok_or("the page lost count of its frames")? as u64;
            let before = i;
            if run.get("need").and_then(Value::as_bool) == Some(true) {
                let shot = stage.screenshot(1.0, None, true)?;
                stage.chrome.evaluate(&format!("__fast.overlay({next}, '{shot}')"))?;
                part.snapshots += 1;
                i = next + 1;
            } else {
                i = next;
            }
            take(stage, &mut part)?;
            tick(i - before);
        }
        stage.chrome.evaluate("__fast.finish()")?;
        take(stage, &mut part)?;
        if part.frames.len() as u64 != to - from {
            return Err(format!("the encoder gave {} frames for {from}..{to}", part.frames.len()));
        }
        if self.codec == "avc" {
            part.record = bytes_of(&stage.chrome.evaluate("__fast.record()")?)?;
            if part.record.is_empty() {
                return Err("the H.264 encoder gave no configuration".into());
            }
        }
        if std::env::var_os("SW_RENDER_STATS").is_some() {
            part.prints = told(stage.chrome.evaluate("__fast.prints()")?).and_then(|p| p.as_array().map(|l| l.iter().filter_map(Value::as_i64).collect())).unwrap_or_default();
        }
        Ok(part)
    }
}

/// How many pages draw at once: SW_RENDER_WORKERS, else three on a machine
/// with eight or more cores, two with four or more, else one. More than
/// that and the pages fight each other for the machine.
fn workers() -> usize {
    if let Some(asked) = std::env::var("SW_RENDER_WORKERS").ok().and_then(|w| w.parse::<usize>().ok()) {
        return asked.clamp(1, 8);
    }
    match std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) {
        n if n >= 8 => 3,
        n if n >= 4 => 2,
        _ => 1,
    }
}

/// Seconds of film in one part. The film is cut into parts of this length
/// whatever the number of pages drawing them, and each part is encoded on
/// its own: the file is the same from one page or from three.
const PART_SECONDS: f64 = 10.0;

/// What a drawing page tells the one that writes the file.
enum Word {
    Drawn(u64),
    Part(usize, Box<Part>),
    Failed(String),
}

/// Draws and encodes every frame into `writer`, part by part on several
/// pages at once (`first` is one of them, already open on `html`); returns
/// the codec used.
fn encode_picture(first: Stage, html: &Path, fps: f64, frames: u64, writer: &mut Writer, started: Instant, progress: &dyn Fn(Progress)) -> Result<VideoCodec, String> {
    let lead = Painter::start(first, fps)?;
    let length = ((fps * PART_SECONDS).round() as u64).max(1);
    let parts = frames.div_ceil(length) as usize;
    let pages = workers().min(parts).max(1);
    let (width, height) = (lead.stage.width, lead.stage.height);
    progress(Progress::Started(&format!("rendering {frames} frames at {width:.0}x{height:.0} {fps}fps (in-page {}, {pages} page{} at once)", lead.how, if pages == 1 { "" } else { "s" })));
    let codec = lead.codec.clone();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let (say, hear) = std::sync::mpsc::channel::<Word>();
    let mut lead = Some(lead);
    let outcome = std::thread::scope(|scope| -> Result<Vec<u8>, String> {
        for _ in 0..pages {
            let (say, next, stop) = (say.clone(), &next, &stop);
            let own = lead.take();
            scope.spawn(move || {
                let work = || -> Result<(), String> {
                    let mut painter = match own {
                        Some(painter) => painter,
                        None => Painter::start(Stage::open(html)?, fps)?,
                    };
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        if index >= parts || stop.load(std::sync::atomic::Ordering::SeqCst) {
                            return Ok(());
                        }
                        let from = index as u64 * length;
                        let part = painter.part(from, frames.min(from + length), &|n| {
                            let _ = say.send(Word::Drawn(n));
                        })?;
                        let _ = say.send(Word::Part(index, Box::new(part)));
                    }
                };
                if let Err(why) = work() {
                    let _ = say.send(Word::Failed(why));
                }
            });
        }
        drop(say);
        // The parts arrive as they finish and are written in the film's order.
        let mut waiting: std::collections::BTreeMap<usize, Part> = std::collections::BTreeMap::new();
        let (mut written, mut drawn, mut shown) = (0usize, 0u64, 0u64);
        let (mut record, mut prints, mut snapshots): (Vec<u8>, Vec<i64>, u64) = (Vec::new(), Vec::new(), 0);
        let mut failure: Option<String> = None;
        for word in hear {
            match word {
                Word::Failed(why) => {
                    stop.store(true, std::sync::atomic::Ordering::SeqCst);
                    failure.get_or_insert(why);
                }
                Word::Drawn(n) => {
                    drawn += n;
                    if drawn - shown >= 90 || drawn == frames {
                        shown = drawn;
                        progress(Progress::Frame { done: drawn, total: frames });
                    }
                }
                Word::Part(index, part) => {
                    waiting.insert(index, *part);
                    while let Some(part) = waiting.remove(&written) {
                        if written > 0 && part.record != record {
                            failure.get_or_insert("two parts of the film were encoded with different settings".into());
                            stop.store(true, std::sync::atomic::Ordering::SeqCst);
                        }
                        for (frame, key) in &part.frames {
                            writer.frame(frame, *key)?;
                        }
                        record = part.record;
                        prints.extend(part.prints);
                        snapshots += part.snapshots;
                        written += 1;
                    }
                }
            }
        }
        if let Some(why) = failure {
            return Err(why);
        }
        if std::env::var_os("SW_RENDER_STATS").is_some() {
            // One number for all the frames as they went to the encoder: two renders of a film agree on it.
            let all = prints.iter().fold(2166136261u32, |h, p| (h ^ *p as u32).wrapping_mul(16777619));
            eprintln!("frames: fingerprint {all} of {} frames; {snapshots} overlay snapshots; {:.1} s in all", prints.len(), started.elapsed().as_secs_f64());
            // SW_RENDER_STATS=some.txt keeps the fingerprints, one a line.
            if let Some(file) = std::env::var("SW_RENDER_STATS").ok().filter(|v| v.ends_with(".txt")) {
                let _ = std::fs::write(file, prints.iter().map(|p| p.to_string()).collect::<Vec<_>>().join("\n"));
            }
        }
        Ok(record)
    });
    let record = outcome?;
    Ok(if codec == "avc" { VideoCodec::Avc(record) } else { VideoCodec::Vp9 })
}

/// Renders the player page at `html` to the MP4 `out`, and returns what the
/// file holds: {width, height, fps, frames, seconds, video: 'h264' | 'vp9',
/// sound: {codec, integratedLUFS, truePeakDBTP, gainDB?, silences} | null}.
/// The sound's numbers are measured on the encoded sound, decoded again.
pub fn render(html: &Path, out: &Path, options: &Options, progress: &dyn Fn(Progress)) -> Result<Value, String> {
    if options.fps.is_nan() || options.fps <= 0.0 {
        return Err("fps must be above 0".into());
    }
    let started = Instant::now();
    let tmp = crate::chrome::temp_dir("sw-mp4-")?;
    let result = (|| -> Result<Value, String> {
        let mut stage = Stage::open(html)?;
        let fps = options.fps;
        // Round UP: the audio can run a hair past the last whole frame, and a
        // rounded-down count left the video shorter than the audio.
        let frames = if options.max_frames > 0 { options.max_frames } else { (stage.duration * fps - 1e-9).ceil().max(0.0) as u64 };
        if frames == 0 {
            return Err("the film has no length: nothing to render".into());
        }
        let sound = encode_sound(&mut stage, frames as f64 / fps, options.loudness)?;
        let mut writer = Writer::new(&tmp)?;
        let (width, height) = (stage.width as u32, stage.height as u32);
        let codec = encode_picture(stage, html, fps, frames, &mut writer, started, progress)?;
        if writer.frames() != frames {
            return Err(format!("the encoder gave {} frames, not {frames}", writer.frames()));
        }
        let video = Video { codec, width, height, fps };
        writer.finish(out, &video, sound.as_ref().map(|s| &s.track))?;
        let round = |v: f64| Value::from_f64((v * 100.0).round() / 100.0);
        let mut report = Value::obj();
        report.set("width", Value::Int(video.width as i64));
        report.set("height", Value::Int(video.height as i64));
        report.set("fps", Value::from_f64(fps));
        report.set("frames", Value::Int(frames as i64));
        report.set("seconds", round(started.elapsed().as_secs_f64()));
        report.set("video", Value::str(if video.codec == VideoCodec::Vp9 { "vp9" } else { "h264" }));
        let sound = sound.map(|sound| {
            let mut s = Value::obj();
            s.set("codec", Value::str(if sound.track.codec == AudioCodec::Opus { "opus" } else { "aac" }));
            s.set("integratedLUFS", Value::from_f64(sound.measured.lufs));
            s.set("truePeakDBTP", Value::from_f64(sound.measured.peak));
            if let Some(gain) = sound.gain {
                s.set("gainDB", round(gain));
            }
            let silences = sound.measured.silences.iter().map(|(start, end)| {
                let mut row = Value::obj();
                row.set("start", Value::from_f64(*start));
                row.set("end", end.map(Value::from_f64).unwrap_or(Value::Null));
                row
            });
            s.set("silences", Value::Array(silences.collect()));
            s
        });
        report.set("sound", sound.unwrap_or(Value::Null));
        Ok(report)
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}
