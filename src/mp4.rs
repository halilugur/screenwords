//! The deterministic MP4 render of a player page.
//!
//! The story is drawn frame by frame at t = i / fps — not captured from
//! playback — in ONE headless Chrome whose viewport is exactly the project's
//! frame ([`crate::chrome::Stage`]), at a lowered priority so the machine
//! stays usable while a render runs. Chrome is the only other program a
//! render needs.
//!
//! Picture: the page encodes it itself (assets/stage/fast.js). Each frame's
//! canvas is composited with the DOM overlays (captions, titles, lower
//! thirds) and handed to a VideoEncoder — H.264 where this Chrome has it,
//! else VP9; the overlays are snapshotted — a transparent screenshot — only
//! when the DOM actually changes (a caption word lights up), not every
//! frame. DOM overlays are rendered with reduced motion, so a CSS transition
//! never leaves a frame half-faded depending on how fast the capture
//! happened to be: the same page gives the same frames.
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

/// Draws and encodes every frame into `writer`; returns the codec used.
fn encode_picture(stage: &mut Stage, fps: f64, frames: u64, writer: &mut Writer, started: Instant, progress: &dyn Fn(Progress)) -> Result<VideoCodec, String> {
    let kbps = bitrate_kbps(stage.width, stage.height, fps);
    let only = std::env::var("SW_VIDEO_CODEC").unwrap_or_default();
    // SW_OVERLAYS=screenshot keeps the overlays out of the page's own painting, for comparing the two ways.
    let overlays = std::env::var("SW_OVERLAYS").unwrap_or_default();
    let how = stage.chrome.evaluate(&format!("window.__videoCodec = {}; window.__overlays = {}; window.__prints = {}; window.__cpuOut = {}; window.__fast = {FAST_JS}; __fast.init({fps}, {kbps})", Value::str(&only), Value::str(&overlays), if std::env::var_os("SW_RENDER_STATS").is_some() { "[]" } else { "null" }, std::env::var_os("SW_CPU_OUT").is_some()))?;
    let how = told(how).ok_or("this Chrome cannot encode video (no VideoEncoder for H.264 or VP9)")?;
    let text = |key: &str| how.get(key).and_then(Value::as_str).unwrap_or("");
    progress(Progress::Started(&format!("rendering {frames} frames at {:.0}x{:.0} {fps}fps (in-page {})", stage.width, stage.height, text("how"))));
    stage.chrome.send("Emulation.setDefaultBackgroundColorOverride", Value::parse(r#"{"color": {"r": 0, "g": 0, "b": 0, "a": 0}}"#).expect("valid JSON"))?;
    let mut flush = |stage: &mut Stage| -> Result<(), String> {
        let bytes = bytes_of(&stage.chrome.evaluate("__fast.take()")?)?;
        for (flags, frame) in framed(&bytes, 1)? {
            writer.frame(frame, flags[0] == 1)?;
        }
        Ok(())
    };
    let (mut i, mut shown) = (0u64, 0u64);
    // Where the time goes, for SW_RENDER_STATS: snapshots taken, and the seconds in taking them and in handing them back.
    let (mut snapshots, mut taking, mut handing) = (0u64, 0f64, 0f64);
    while i < frames {
        let run = stage.chrome.evaluate(&format!("__fast.run({i}, {})", frames.min(i + 90)))?;
        let next = run.get("next").and_then(Value::as_i64).ok_or("the page lost count of its frames")? as u64;
        if run.get("need").and_then(Value::as_bool) == Some(true) {
            let before = Instant::now();
            let shot = stage.screenshot(1.0, None, true)?;
            taking += before.elapsed().as_secs_f64();
            let before = Instant::now();
            stage.chrome.evaluate(&format!("__fast.overlay({next}, '{shot}')"))?;
            handing += before.elapsed().as_secs_f64();
            snapshots += 1;
            i = next + 1;
        } else {
            i = next;
        }
        flush(stage)?;
        if i - shown >= 90 || i == frames {
            shown = i;
            progress(Progress::Frame { done: i, total: frames });
        }
    }
    stage.chrome.evaluate("__fast.finish()")?;
    if std::env::var_os("SW_RENDER_STATS").is_some() {
        let stats = stage.chrome.evaluate("JSON.stringify(__fast.stats())")?;
        // The frames' fingerprints: two renders can be compared frame by frame.
        if let Some(prints) = told(stage.chrome.evaluate("__fast.prints()")?) {
            eprintln!("frames: fingerprint {} of {} frames", prints.get("all").and_then(Value::as_i64).unwrap_or(0), prints.get("frames").and_then(Value::as_array).map_or(0, |f| f.len()));
            let list: Vec<String> = prints.get("frames").and_then(Value::as_array).unwrap_or(&[]).iter().map(|p| p.to_string()).collect();
            // SW_RENDER_STATS=some.txt keeps them, one a line.
            if let Some(file) = std::env::var("SW_RENDER_STATS").ok().filter(|v| v.ends_with(".txt")) {
                let _ = std::fs::write(file, list.join("\n"));
            }
        }
        eprintln!("page ms: {} ({:.1} s in all); {snapshots} snapshots of {frames} frames: {taking:.1} s taking them, {handing:.1} s handing them back", stats.as_str().unwrap_or(""), started.elapsed().as_secs_f64());
    }
    flush(stage)?;
    if text("codec") != "avc" {
        return Ok(VideoCodec::Vp9);
    }
    let record = bytes_of(&stage.chrome.evaluate("__fast.record()")?)?;
    if record.is_empty() {
        return Err("the H.264 encoder gave no configuration".into());
    }
    Ok(VideoCodec::Avc(record))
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
        let codec = encode_picture(&mut stage, fps, frames, &mut writer, started, progress)?;
        if writer.frames() != frames {
            return Err(format!("the encoder gave {} frames, not {frames}", writer.frames()));
        }
        let video = Video { codec, width: stage.width as u32, height: stage.height as u32, fps };
        drop(stage);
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
