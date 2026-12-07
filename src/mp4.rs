//! The deterministic MP4 render of a player page.
//!
//! The story is drawn frame by frame at t = i / fps — not captured from
//! playback — in ONE headless Chrome whose viewport is exactly the project's
//! frame ([`crate::chrome::Stage`]). Chrome and ffmpeg run at a lowered
//! priority, so the machine stays usable while a render runs.
//!
//! fast (the default where Chrome has WebCodecs): the page encodes H.264
//! itself (assets/stage/fast.js). Each frame's canvas is composited with the
//! DOM overlays (captions, titles, lower thirds) and handed to a
//! VideoEncoder; the overlays are snapshotted — a transparent screenshot —
//! only when the DOM actually changes (a caption word lights up), not every
//! frame. ffmpeg only muxes the stream with the narration.
//!
//! screenshot (the fallback): every frame is a screenshot streamed into
//! ffmpeg, which encodes with the hardware H.264 encoder where it has one,
//! else libx264 on two threads.
//!
//! DOM overlays are rendered with reduced motion, so a CSS transition never
//! leaves a frame half-faded depending on how fast the capture happened to
//! be: the same page gives the same frames.

use crate::chrome::{forget_child, lower_priority, remember_child, Stage};
use crate::json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

/// How the frames become H.264.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// In-page where Chrome can, screenshots otherwise.
    Auto,
    Fast,
    Screenshot,
}

/// Which encoder the screenshot mode gives its frames to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Encoder {
    /// The hardware one when ffmpeg has it and it works here.
    Auto,
    Hardware,
    X264,
}

pub struct Options {
    pub fps: f64,
    /// Stop after this many frames (0: the whole film).
    pub max_frames: u64,
    /// JPEG quality of the screenshot mode's frames, 50-100.
    pub quality: u32,
    pub mode: Mode,
    pub encoder: Encoder,
    /// Bring the film's sound to this integrated loudness (LUFS) under this
    /// true peak (dBTP). None leaves the sound as the page made it.
    pub loudness: Option<(f64, f64)>,
}

impl Default for Options {
    fn default() -> Options {
        Options { fps: 30.0, max_frames: 0, quality: 90, mode: Mode::Auto, encoder: Encoder::Auto, loudness: None }
    }
}

/// What the render reports while it works.
pub enum Progress<'a> {
    /// How the frames are being made, once that is known.
    Started(&'a str),
    Frame { done: u64, total: u64 },
}

fn ffmpeg_path() -> PathBuf {
    std::env::var_os("FFMPEG_PATH").filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("ffmpeg"))
}

fn ffprobe_path() -> PathBuf {
    let ffmpeg = ffmpeg_path();
    match ffmpeg.file_name().and_then(|n| n.to_str()) {
        Some(name) if name.starts_with("ffmpeg") => ffmpeg.with_file_name(name.replacen("ffmpeg", "ffprobe", 1)),
        _ => PathBuf::from("ffprobe"),
    }
}

/// Runs ffmpeg quietly to the end; true when it succeeded.
fn ffmpeg_ok(args: &[&str]) -> bool {
    Command::new(ffmpeg_path())
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// The numbers that follow `key` in ffmpeg's report, in order.
fn numbers_after(text: &str, key: &str) -> Vec<f64> {
    text.match_indices(key)
        .filter_map(|(at, _)| {
            let rest = text[at + key.len()..].trim_start();
            let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(rest.len());
            rest[..end].parse().ok()
        })
        .collect()
}

/// How a sound file measures: integrated loudness (LUFS), true peak (dBTP)
/// and its silences of 0.8 s or more, in one ffmpeg pass.
struct Measured {
    lufs: f64,
    peak: f64,
    silences: Vec<(f64, Option<f64>)>,
}

fn measured_in(report: &str) -> Option<Measured> {
    let summary = &report[report.rfind("Summary:")?..];
    let lufs = *numbers_after(summary, "I:").first()?;
    let peak = numbers_after(summary, "Peak:").first().copied().unwrap_or(f64::NAN);
    let ends = numbers_after(report, "silence_end:");
    let silences = numbers_after(report, "silence_start:").iter().enumerate().map(|(i, s)| (s.max(0.0), ends.get(i).copied())).collect();
    Some(Measured { lufs, peak, silences })
}

fn measure_sound(path: &Path) -> Option<Measured> {
    let out = Command::new(ffmpeg_path())
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(path)
        .args(["-vn", "-af", "ebur128=peak=true,silencedetect=noise=-45dB:d=0.8", "-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .output()
        .ok()?;
    measured_in(&String::from_utf8_lossy(&out.stderr))
}

/// The levelled sound and what it took to get there.
struct Level {
    path: PathBuf,
    gain: f64,
    limit: f64,
}

fn limiter(limit_db: f64, attack: u32) -> String {
    format!("alimiter=limit={:.4}:level=false:attack={attack}:release=60", 10f64.powf(limit_db / 20.0))
}

/// AAC adds a little overshoot of its own, so the WAV is held this far under
/// the ceiling.
const AAC_HEADROOM: f64 = 0.5;

/// The film's sound at the wanted loudness, as a WAV of its own: a plain
/// gain, with a limiter only when a peak would pass the ceiling. The limiter
/// works on samples, so the WAV is measured again after each try (three at
/// most): what the limiter took off the loudness is put back, and a peak
/// still too high lowers the limit. None when ffmpeg could not do it.
fn level_sound(path: &Path, tmp: &Path, loudness: f64, true_peak: f64) -> Option<Level> {
    let before = measure_sound(path)?;
    let out = tmp.join("levelled.wav");
    let ceiling = true_peak - AAC_HEADROOM;
    let (mut gain, mut limit) = (loudness - before.lufs, ceiling - 0.3);
    for _ in 0..3 {
        let mut filter = format!("volume={gain:.2}dB");
        if before.peak + gain > ceiling {
            filter.push(',');
            filter.push_str(&limiter(limit, 3));
        }
        if !ffmpeg_ok(&["-i", &path.to_string_lossy(), "-af", &filter, "-c:a", "pcm_s16le", &out.to_string_lossy()]) {
            return None;
        }
        let after = measure_sound(&out)?;
        let (quiet, over) = (loudness - after.lufs, after.peak - ceiling);
        if quiet.abs() <= 0.3 && over <= 0.0 {
            break;
        }
        gain += quiet;
        if over > 0.0 {
            limit -= over + 0.1;
        }
    }
    Some(Level { path: out, gain, limit })
}

/// AAC can overshoot a limited WAV by several decibels on one sharp consonant
/// (a 10-minute film whose WAV peaked at -1.5 dBTP came out at +2.5), so the
/// MP4 itself is measured: while its peak passes the ceiling, the levelled
/// sound is limited lower and encoded again under the same picture, which is
/// copied, not re-encoded (three tries at most).
fn hold_peak(level: &mut Level, out: &Path, tmp: &Path, true_peak: f64, seconds: f64) {
    for _ in 0..3 {
        let Some(made) = measure_sound(out).filter(|m| m.peak > true_peak) else { return };
        level.limit -= made.peak - true_peak + 0.3;
        let (wav, mp4) = (tmp.join("held.wav"), tmp.join("held.mp4"));
        let (wav_s, mp4_s) = (wav.to_string_lossy().into_owned(), mp4.to_string_lossy().into_owned());
        let limited = ffmpeg_ok(&["-i", &level.path.to_string_lossy(), "-af", &limiter(level.limit, 1), "-c:a", "pcm_s16le", &wav_s]);
        let length = format!("{seconds:.4}");
        if !limited || !ffmpeg_ok(&["-i", &out.to_string_lossy(), "-i", &wav_s, "-map", "0:v", "-map", "1:a", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-t", &length, &mp4_s]) {
            return;
        }
        // Across file systems a rename fails; the copy still lands the file.
        if std::fs::rename(&mp4, out).is_err() && std::fs::copy(&mp4, out).is_err() {
            return;
        }
    }
}

/// Whether ffmpeg has a hardware H.264 encoder that works on this machine.
fn has_hardware_encoder() -> bool {
    ffmpeg_ok(&["-f", "lavfi", "-i", "color=c=black:s=64x64:d=0.1", "-c:v", "h264_videotoolbox", "-f", "null", "-"])
}

/// The bitrate a frame this size is encoded at, in kbit/s.
fn bitrate_kbps(width: f64, height: f64, fps: f64) -> u64 {
    (width * height * fps * 0.12 / 1000.0).round() as u64
}

/// How ffmpeg is fed.
#[derive(Clone, Copy, PartialEq)]
enum Feed {
    /// H.264 the page encoded: copied, only stamped and muxed.
    H264,
    /// JPEG frames for the hardware encoder.
    JpegHardware,
    /// JPEG frames for libx264.
    JpegX264,
}

/// The ffmpeg arguments that turn the fed frames (and the sound) into `out`.
fn encoder_args(feed: Feed, width: f64, height: f64, fps: f64, frames: u64, audio: Option<&Path>, out: &Path) -> Vec<String> {
    let s = |v: &str| v.to_string();
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y"].map(s).to_vec();
    let rate = format!("{fps}");
    if feed == Feed::H264 {
        a.extend(["-f", "h264", "-r", &rate, "-i", "pipe:0"].map(s));
    } else {
        a.extend(["-f", "image2pipe", "-c:v", "mjpeg", "-framerate", &rate, "-i", "pipe:0"].map(s));
    }
    if let Some(audio) = audio {
        a.extend([s("-i"), audio.to_string_lossy().into_owned(), s("-map"), s("0:v"), s("-map"), s("1:a")]);
    }
    match feed {
        // Raw H.264 carries no timestamps: stamp frame N at N / fps (the
        // in-page encoder makes no B-frames, so decode order is display
        // order). Without them the muxer dropped the narration.
        Feed::H264 => a.extend([s("-c:v"), s("copy"), s("-bsf:v"), format!("setts=ts=N/({fps}*TB)")]),
        Feed::JpegHardware => {
            let kbps = bitrate_kbps(width, height, fps);
            a.extend([s("-c:v"), s("h264_videotoolbox"), s("-b:v"), format!("{kbps}k"), s("-maxrate"), format!("{}k", (kbps * 3 + 1) / 2), s("-bufsize"), format!("{}k", kbps * 2), s("-profile:v"), s("high")]);
        }
        Feed::JpegX264 => a.extend(["-c:v", "libx264", "-preset", "veryfast", "-crf", "18", "-threads", "2"].map(s)),
    }
    if feed != Feed::H264 {
        a.extend(["-pix_fmt", "yuv420p"].map(s));
    }
    // The video's own length, not -shortest: the narration is cut to it.
    if audio.is_some() {
        a.extend([s("-c:a"), s("aac"), s("-b:a"), s("192k"), s("-t"), format!("{:.4}", frames as f64 / fps)]);
    }
    a.extend([s("-movflags"), s("+faststart"), out.to_string_lossy().into_owned()]);
    a
}

/// A running ffmpeg that reads frames from its stdin. Writes block while
/// the encoder is busy, so frames never pile up in memory.
struct Sink {
    child: Child,
    errors: Option<std::thread::JoinHandle<String>>,
}

impl Sink {
    fn start(args: &[String]) -> Result<Sink, String> {
        let mut child = Command::new(ffmpeg_path())
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("cannot start ffmpeg: {e}. Install ffmpeg or set FFMPEG_PATH"))?;
        remember_child(&child);
        lower_priority(&child);
        let mut stderr = child.stderr.take().expect("piped stderr");
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = std::io::Read::read_to_string(&mut stderr, &mut text);
            text
        });
        Ok(Sink { child, errors: Some(errors) })
    }

    fn said(&mut self) -> String {
        let text = self.errors.take().and_then(|t| t.join().ok()).unwrap_or_default();
        let tail = text.trim();
        tail[tail.len().saturating_sub(600)..].to_string()
    }

    fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let written = self.child.stdin.as_mut().expect("piped stdin").write_all(bytes);
        written.map_err(|_| {
            let _ = self.child.wait();
            format!("ffmpeg closed its input: {}", self.said())
        })
    }

    /// Closes the input and waits for the file to be written.
    fn finish(mut self) -> Result<(), String> {
        drop(self.child.stdin.take());
        let status = self.child.wait().map_err(|e| format!("ffmpeg: {e}"))?;
        forget_child(&self.child);
        if status.success() {
            Ok(())
        } else {
            Err(format!("ffmpeg exited with {status}: {}", self.said()))
        }
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        if self.child.stdin.is_some() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        forget_child(&self.child);
    }
}

/// The fast path's in-page half: compose, encode, hand over the stream.
const FAST_JS: &str = include_str!("assets/stage/fast.js");

/// The in-page render. Ok(false) when this Chrome has no usable H.264
/// VideoEncoder (nothing was written then).
#[allow(clippy::too_many_arguments)]
fn render_fast(stage: &mut Stage, fps: f64, frames: u64, audio: Option<&Path>, out: &Path, started: Instant, progress: &dyn Fn(Progress)) -> Result<bool, String> {
    let kbps = bitrate_kbps(stage.width, stage.height, fps);
    let how = stage.chrome.evaluate(&format!("window.__fast = {FAST_JS}; __fast.init({fps}, {kbps})"))?;
    let Some(how) = how.as_str() else { return Ok(false) };
    progress(Progress::Started(&format!("rendering {frames} frames at {:.0}x{:.0} {fps}fps (in-page {how})", stage.width, stage.height)));
    stage.chrome.send("Emulation.setDefaultBackgroundColorOverride", Value::parse(r#"{"color": {"r": 0, "g": 0, "b": 0, "a": 0}}"#).expect("valid JSON"))?;
    let mut sink = Sink::start(&encoder_args(Feed::H264, stage.width, stage.height, fps, frames, audio, out))?;
    let (mut i, mut shown) = (0u64, 0u64);
    while i < frames {
        let run = stage.chrome.evaluate(&format!("__fast.run({i}, {})", frames.min(i + 90)))?;
        let next = run.get("next").and_then(Value::as_i64).ok_or("the page lost count of its frames")? as u64;
        if run.get("need").and_then(Value::as_bool) == Some(true) {
            let shot = stage.screenshot(1.0, None, true)?;
            stage.chrome.evaluate(&format!("__fast.overlay({next}, '{shot}')"))?;
            i = next + 1;
        } else {
            i = next;
        }
        flush(stage, &mut sink)?;
        if i - shown >= 90 || i == frames {
            shown = i;
            progress(Progress::Frame { done: i, total: frames });
        }
    }
    stage.chrome.evaluate("__fast.finish()")?;
    if std::env::var_os("SW_RENDER_STATS").is_some() {
        let stats = stage.chrome.evaluate("JSON.stringify(__fast.stats())")?;
        eprintln!("page ms: {} ({:.1} s in all)", stats.as_str().unwrap_or(""), started.elapsed().as_secs_f64());
    }
    flush(stage, &mut sink)?;
    sink.finish()?;
    Ok(true)
}

/// Moves what the page has encoded so far into ffmpeg.
fn flush(stage: &mut Stage, sink: &mut Sink) -> Result<(), String> {
    let chunk = stage.chrome.evaluate("__fast.take()")?;
    match chunk.as_str().filter(|c| !c.is_empty()) {
        Some(text) => sink.write(&crate::render::base64_decode(text).ok_or("the page handed over a broken stream")?),
        None => Ok(()),
    }
}

/// The screenshot render: every frame a JPEG, encoded by ffmpeg.
fn render_screenshots(stage: &mut Stage, options: &Options, frames: u64, audio: Option<&Path>, out: &Path, progress: &dyn Fn(Progress)) -> Result<(), String> {
    let hardware = match options.encoder {
        Encoder::X264 => false,
        Encoder::Hardware => true,
        Encoder::Auto => has_hardware_encoder(),
    };
    let fps = options.fps;
    progress(Progress::Started(&format!(
        "rendering {frames} frames at {:.0}x{:.0} {fps}fps (screenshots, {})",
        stage.width,
        stage.height,
        if hardware { "hardware H.264" } else { "libx264" }
    )));
    let feed = if hardware { Feed::JpegHardware } else { Feed::JpegX264 };
    let mut sink = Sink::start(&encoder_args(feed, stage.width, stage.height, fps, frames, audio, out))?;
    for i in 0..frames {
        stage.draw(i as f64 / fps)?;
        let shot = stage.screenshot(1.0, Some(options.quality.clamp(50, 100)), true)?;
        sink.write(&crate::render::base64_decode(&shot).ok_or("Chrome returned a broken picture")?)?;
        if (i + 1) % 60 == 0 || i + 1 == frames {
            progress(Progress::Frame { done: i + 1, total: frames });
        }
    }
    sink.finish()
}

/// The output must hold what was asked for: every frame and, when the page
/// has narration, the sound. Without ffprobe there is nothing to check with.
fn verify(out: &Path, frames: u64, want_audio: bool) -> Result<(), String> {
    let Ok(probe) = Command::new(ffprobe_path()).args(["-v", "error", "-show_entries", "stream=codec_type,nb_frames", "-of", "csv=p=0"]).arg(out).stdin(Stdio::null()).output() else {
        return Ok(());
    };
    let text = String::from_utf8_lossy(&probe.stdout);
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.trim().split(',').collect()).collect();
    let Some(video) = rows.iter().find(|r| r[0] == "video") else {
        return Err("the video has no picture stream".into());
    };
    if let Some(count) = video.get(1).and_then(|n| n.parse::<u64>().ok()) {
        if count != frames {
            return Err(format!("the video has {count} frames, not {frames}"));
        }
    }
    if want_audio && !rows.iter().any(|r| r[0] == "audio") {
        return Err("the narration is missing from the video".into());
    }
    Ok(())
}

/// Renders the player page at `html` to the MP4 `out`, and returns what the
/// file was measured to hold: {width, height, fps, frames, mode, seconds,
/// sound: {integratedLUFS, truePeakDBTP, gainDB?, silences} | null}.
pub fn render(html: &Path, out: &Path, options: &Options, progress: &dyn Fn(Progress)) -> Result<Value, String> {
    if !(options.fps > 0.0) {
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
        let mut level = None;
        let mut audio: Option<PathBuf> = None;
        if let Some(sound) = crate::chrome::embedded_sound(html) {
            let path = tmp.join("narration.wav");
            std::fs::write(&path, sound).map_err(|e| format!("cannot write the sound: {e}"))?;
            if let Some((loudness, true_peak)) = options.loudness {
                level = level_sound(&path, &tmp, loudness, true_peak);
            }
            audio = Some(level.as_ref().map(|l| l.path.clone()).unwrap_or(path));
        }
        let mut mode = "fast";
        if options.mode == Mode::Screenshot || !render_fast(&mut stage, fps, frames, audio.as_deref(), out, started, progress)? {
            if options.mode == Mode::Fast {
                return Err("this Chrome has no usable H.264 VideoEncoder (try --mode screenshot)".into());
            }
            mode = "screenshot";
            render_screenshots(&mut stage, options, frames, audio.as_deref(), out, progress)?;
        }
        let (width, height) = (stage.width, stage.height);
        drop(stage);
        verify(out, frames, audio.is_some())?;
        if let (Some(level), Some((_, true_peak))) = (level.as_mut(), options.loudness) {
            hold_peak(level, out, &tmp, true_peak, frames as f64 / fps);
        }
        let round = |v: f64| Value::from_f64((v * 100.0).round() / 100.0);
        let mut report = Value::obj();
        report.set("width", Value::Int(width as i64));
        report.set("height", Value::Int(height as i64));
        report.set("fps", Value::from_f64(fps));
        report.set("frames", Value::Int(frames as i64));
        report.set("mode", Value::str(mode));
        report.set("seconds", round(started.elapsed().as_secs_f64()));
        // What came out, measured from the file itself.
        let sound = audio.as_ref().and_then(|_| measure_sound(out)).map(|m| {
            let mut s = Value::obj();
            s.set("integratedLUFS", Value::from_f64(m.lufs));
            s.set("truePeakDBTP", if m.peak.is_finite() { Value::from_f64(m.peak) } else { Value::Null });
            if let Some(level) = &level {
                s.set("gainDB", round(level.gain));
            }
            let silences = m.silences.iter().map(|(start, end)| {
                let mut row = Value::obj();
                row.set("start", round(*start));
                row.set("end", end.map(round).unwrap_or(Value::Null));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loudness_and_silences_are_read_from_ffmpegs_report() {
        let report = "[silencedetect @ 0x1] silence_start: -0.01\n[silencedetect @ 0x1] silence_end: 0.95 | silence_duration: 0.96\n\
                      [silencedetect @ 0x1] silence_start: 12.5\n[Parsed_ebur128_0 @ 0x2] Summary:\n\n  Integrated loudness:\n    I:         -14.2 LUFS\n    Threshold: -24.4 LUFS\n\n  True peak:\n    Peak:       -1.3 dBFS\n";
        let m = measured_in(report).unwrap();
        assert_eq!((m.lufs, m.peak), (-14.2, -1.3));
        assert_eq!(m.silences, vec![(0.0, Some(0.95)), (12.5, None)]);
        assert!(measured_in("no summary here").is_none());
    }

    #[test]
    fn the_page_encoded_stream_is_stamped_and_copied() {
        let args = encoder_args(Feed::H264, 1080.0, 1920.0, 30.0, 90, Some(Path::new("/tmp/a.wav")), Path::new("/tmp/o.mp4"));
        let line = args.join(" ");
        assert!(line.contains("-f h264 -r 30 -i pipe:0 -i /tmp/a.wav -map 0:v -map 1:a -c:v copy -bsf:v setts=ts=N/(30*TB)"), "{line}");
        assert!(line.contains("-c:a aac -b:a 192k -t 3.0000 -movflags +faststart /tmp/o.mp4"), "{line}");
        assert!(!line.contains("pix_fmt"), "a copied stream is not converted");
        let silent = encoder_args(Feed::JpegX264, 1080.0, 1920.0, 30.0, 90, None, Path::new("o.mp4")).join(" ");
        assert!(silent.contains("-f image2pipe -c:v mjpeg -framerate 30") && silent.contains("libx264") && silent.contains("-pix_fmt yuv420p") && !silent.contains("aac"), "{silent}");
        let hardware = encoder_args(Feed::JpegHardware, 1080.0, 1920.0, 30.0, 90, None, Path::new("o.mp4")).join(" ");
        assert!(hardware.contains("h264_videotoolbox -b:v 7465k -maxrate 11198k -bufsize 14930k"), "{hardware}");
    }
}
