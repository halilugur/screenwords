//! Reading and writing sound and footage with Chrome's own codecs.
//!
//! Chrome already decodes every audio and video format a browser plays and
//! encodes AAC and Opus; this module asks it (assets/stage/audio.js,
//! stills.js) instead of a separate converter. An audio file becomes
//! samples ([`decode_audio`]) or a small M4A ([`to_m4a`]), a
//! video file becomes still frames ([`video_stills`]); the MP4 render
//! encodes its sound through [`decode`] and [`encode`] on the page it
//! already has open.

use crate::chrome::Chrome;
use crate::json::Value;
use crate::loudness::Pcm;
use crate::mux::{Audio, AudioCodec};
use std::path::Path;

/// The sound side of a page.
const AUDIO_JS: &str = include_str!("assets/stage/audio.js");
/// Frames moved between the page and here in one message.
const PIECE: usize = 1_500_000;
/// Everything is decoded to, and encoded at, this rate.
pub const RATE: u32 = 48_000;

/// A page value that is JSON in a string.
pub(crate) fn told(value: Value) -> Option<Value> {
    value.as_str().and_then(|text| Value::parse(text).ok())
}

/// A page value that is bytes in base64.
pub(crate) fn bytes_of(text: &Value) -> Result<Vec<u8>, String> {
    text.as_str().and_then(crate::render::base64_decode).ok_or_else(|| "the page handed over a broken stream".to_string())
}

/// The pieces of `bytes`, each behind its 4-byte length and `extra` more
/// bytes of its own: (the extra bytes, the piece).
pub(crate) fn framed(bytes: &[u8], extra: usize) -> Result<Vec<(&[u8], &[u8])>, String> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let head = at + 4 + extra;
        let len = bytes.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize).filter(|len| head + len <= bytes.len()).ok_or("the page handed over a broken stream")?;
        out.push((&bytes[at + 4..head], &bytes[head..head + len]));
        at = head + len;
    }
    Ok(out)
}

/// Gives the page its sound side. `SW_AUDIO_CODEC` (aac, opus) narrows the
/// encoder's choice, for testing.
fn install(chrome: &mut Chrome) -> Result<(), String> {
    let only = match std::env::var("SW_AUDIO_CODEC").unwrap_or_default().as_str() {
        "aac" => "mp4a",
        "opus" => "opus",
        _ => "",
    };
    chrome.evaluate(&format!("if (!window.__audio) {{ window.__audioCodec = '{only}'; window.__audio = {AUDIO_JS}; }} true")).map(|_| ())
}

/// A held sound of the page ('source', 'decoded'), `scale` applied on the way.
fn read_sound(chrome: &mut Chrome, which: &str, channels: usize, frames: usize, scale: f32) -> Result<Pcm, String> {
    let mut bytes = Vec::with_capacity(frames * channels * 2);
    let mut at = 0;
    while at < frames {
        bytes.extend(bytes_of(&chrome.evaluate(&format!("__audio.read('{which}', {at}, {PIECE}, {scale})"))?)?);
        at += PIECE;
    }
    Ok(Pcm::from_s16(&bytes, channels, RATE, scale))
}

/// Decodes `file` (an audio file's bytes) in the page — or, with None, the
/// sound the player page embeds — at 48 kHz, one channel or two. None when
/// there is nothing to decode.
pub fn decode(chrome: &mut Chrome, file: Option<&[u8]>) -> Result<Option<Pcm>, String> {
    install(chrome)?;
    for piece in file.unwrap_or(&[]).chunks(6 << 20) {
        chrome.evaluate(&format!("__audio.feed('{}')", crate::render::base64_encode(piece)))?;
    }
    let Some(info) = told(chrome.evaluate("__audio.decode()").map_err(|e| format!("Chrome could not decode the sound: {e}"))?) else { return Ok(None) };
    let count = |key: &str| info.get(key).and_then(Value::as_i64).unwrap_or(0) as usize;
    read_sound(chrome, "source", count("channels").max(1), count("frames"), 1.0).map(Some)
}

/// How many samples the encoded sound runs behind the sound that went in:
/// what a decoder gives out before the sound begins. Found by sliding the
/// decoded sound over the first half second that has something in it.
fn lead_in(target: &Pcm, heard: &Pcm) -> usize {
    let mono = |pcm: &Pcm| -> Vec<f32> { (0..pcm.frames()).map(|i| pcm.channels.iter().map(|c| c[i]).sum::<f32>()).collect() };
    let (a, b) = (mono(target), mono(heard));
    let Some(from) = a.iter().position(|s| s.abs() > 0.01) else { return 0 };
    let window = 24_000.min(a.len() - from);
    let mut best = (f64::MAX, 0usize);
    for lag in 0..=4096usize {
        if from + lag + window > b.len() {
            break;
        }
        let miss: f64 = a[from..from + window].iter().zip(&b[from + lag..from + lag + window]).map(|(x, y)| ((x - y) as f64).powi(2)).sum();
        if miss < best.0 {
            best = (miss, lag);
        }
    }
    best.1
}

/// A sound as the page encoded it.
pub struct Encoded {
    pub track: Audio,
    /// The encoded sound decoded again, lined up with what went in and as
    /// long: what a listener gets. It may pass full scale where the sound
    /// that went in did not.
    pub heard: Pcm,
}

/// Encodes `target` (48 kHz) in the page: AAC where this Chrome has it,
/// else Opus.
pub fn encode(chrome: &mut Chrome, target: &Pcm) -> Result<Encoded, String> {
    install(chrome)?;
    let (channels, frames) = (target.channels.len(), target.frames());
    chrome.evaluate(&format!("__audio.begin({channels}, {frames})"))?;
    for (i, piece) in target.to_s16(1.0).chunks(PIECE * channels * 2).enumerate() {
        chrome.evaluate(&format!("__audio.put('{}', {})", crate::render::base64_encode(piece), i * PIECE))?;
    }
    let made = told(chrome.evaluate("__audio.encode()")?).ok_or("this Chrome cannot encode sound (no AudioEncoder for AAC or Opus)")?;
    let number = |key: &str| made.get(key).and_then(Value::as_i64).unwrap_or(0);
    let heard_frames = chrome.evaluate("__audio.hear()")?.as_i64().unwrap_or(0) as usize;
    // Half scale on the way back: an encoded wave may pass full scale, and
    // a caller that holds a peak is looking for exactly that.
    let mut heard = read_sound(chrome, "decoded", channels, heard_frames, 0.5)?;
    let lead = lead_in(target, &heard);
    if std::env::var_os("SW_RENDER_STATS").is_some() {
        eprintln!("sound: {} in {} packets, {lead} samples of lead-in", made.get("codec").and_then(Value::as_str).unwrap_or("?"), number("packets"));
    }
    for channel in heard.channels.iter_mut() {
        channel.drain(..lead.min(channel.len()));
        channel.resize(frames, 0.0);
    }
    let count = number("packets") as usize;
    let mut packets = Vec::with_capacity(count);
    for from in (0..count).step_by(4000) {
        let bytes = bytes_of(&chrome.evaluate(&format!("__audio.take({from}, {})", from + 4000))?)?;
        packets.extend(framed(&bytes, 0)?.into_iter().map(|(_, packet)| packet.to_vec()));
    }
    let aac = made.get("codec").and_then(Value::as_str) == Some("aac");
    let config = made.get("config").and_then(Value::as_str).and_then(crate::render::base64_decode).unwrap_or_default();
    if aac && config.is_empty() {
        return Err("the AAC encoder gave no configuration".into());
    }
    let track = Audio {
        codec: if aac { AudioCodec::Aac(config) } else { AudioCodec::Opus },
        rate: RATE,
        channels: channels as u16,
        packet_samples: number("packetSamples").max(1) as u32,
        lead_in: lead as u32,
        bitrate: number("bitrate") as u32,
        packets,
    };
    Ok(Encoded { track, heard })
}

/// Any audio file Chrome can play (MP3, M4A, OGG, FLAC, WAV of any depth…)
/// as samples at 48 kHz, one channel or two.
pub fn decode_audio(file: &[u8]) -> Result<Pcm, String> {
    decode(&mut Chrome::open()?, Some(file))?.ok_or_else(|| "there is no sound in the file".to_string())
}

/// Any audio file Chrome can play as an M4A (AAC, or Opus where this Chrome
/// has no AAC encoder), at 48 kHz.
pub fn to_m4a(file: &[u8]) -> Result<Vec<u8>, String> {
    let mut chrome = Chrome::open()?;
    let pcm = decode(&mut chrome, Some(file))?.ok_or("there is no sound in the file")?;
    let encoded = encode(&mut chrome, &pcm)?;
    let dir = crate::chrome::temp_dir("sw-m4a-")?;
    let out = dir.join("sound.m4a");
    let bytes = crate::mux::write_sound(&out, &encoded.track, pcm.frames() as f64 / pcm.rate as f64).and_then(|_| std::fs::read(&out).map_err(|e| e.to_string()));
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

/// The video side of a page that shows a media file.
const STILLS_JS: &str = include_str!("assets/stage/stills.js");

/// Footage as JPEG stills in `dir`, named f00001.jpg on: `fps` frames a
/// second from `start` for at most `duration` seconds, `width` wide at most.
/// Returns how many were written. The file must be one Chrome plays
/// (MP4 or WebM with H.264, VP9 or AV1).
pub fn video_stills(file: &Path, start: f64, duration: f64, fps: f64, width: i64, dir: &Path) -> Result<usize, String> {
    let mut chrome = Chrome::open()?;
    // Chrome shows a media file on a page of its own; a file it cannot play
    // is offered as a download instead and no page comes.
    chrome.navigate(&crate::chrome::file_url(file), std::time::Duration::from_secs(8))?;
    chrome.evaluate(&format!("window.__stills = {STILLS_JS}; true"))?;
    let info = told(chrome.evaluate(&format!("__stills.open({start}, {duration}, {fps}, {width})"))?).ok_or("the page did not open the video")?;
    let count = info.get("count").and_then(Value::as_i64).unwrap_or(0) as usize;
    for i in 0..count {
        let jpeg = bytes_of(&chrome.evaluate(&format!("__stills.grab({i})"))?)?;
        let path = dir.join(format!("f{:05}.jpg", i + 1));
        std::fs::write(&path, jpeg).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_is_cut_back_into_its_pieces() {
        let stream = [&[0, 0, 0, 2, 1][..], b"ab", &[0, 0, 0, 0, 0], &[0, 0, 0, 1, 0], b"c"].concat();
        let pieces = framed(&stream, 1).unwrap();
        assert_eq!(pieces, vec![(&[1u8][..], &b"ab"[..]), (&[0u8][..], &b""[..]), (&[0u8][..], &b"c"[..])]);
        assert!(framed(&stream[..stream.len() - 1], 1).is_err(), "a piece cut short is not passed on");
        assert!(framed(&[], 0).unwrap().is_empty());
    }

    #[test]
    fn the_lead_in_is_found_by_ear() {
        // The same sound 2112 samples late, a little changed as an encoder changes it.
        let tone: Vec<f32> = (0..48_000).map(|i| 0.3 * ((i as f32) * 0.05).sin() * ((i as f32) * 0.0031).cos()).collect();
        let mut late = vec![0.0f32; 2112];
        late.extend(tone.iter().map(|s| s * 0.97 + 0.001));
        let pcm = |samples: Vec<f32>| Pcm { channels: vec![samples], rate: RATE };
        assert_eq!(lead_in(&pcm(tone.clone()), &pcm(late)), 2112);
        assert_eq!(lead_in(&pcm(vec![0.0; 48_000]), &pcm(tone)), 0, "a silent film has nothing to line up");
    }

    #[test]
    fn a_sound_survives_chromes_encoder_and_decoder() {
        // Encoded to M4A and decoded again by Chrome: the same length, lined
        // up to the sample, and the same sound within what a codec changes.
        if !crate::chrome::chrome_for_tests() {
            return;
        }
        let tone: Vec<f32> = (0..RATE as usize * 2).map(|i| 0.4 * (i as f32 * 0.03).sin() * (i as f32 * 0.0007).sin()).collect();
        let m4a = to_m4a(&crate::tts::wav::wav_bytes(&tone, RATE)).unwrap();
        assert_eq!(&m4a[4..8], b"ftyp");
        let back = decode_audio(&m4a).unwrap();
        assert_eq!(back.channels.len(), 1);
        assert!((back.frames() as i64 - tone.len() as i64).abs() <= 1024, "{} frames came back for {}", back.frames(), tone.len());
        // AAC comes back on the sample. Opus in an MP4 comes back 312 samples
        // early from Chrome's own file decoder, which drops the lead-in twice
        // (the file's edit list and the Opus header both name it, as the
        // format asks and as ffmpeg writes it; ffmpeg's files come back the
        // same way). So the sound is looked for within that distance.
        let miss_at = |lag: i64| -> f32 {
            let sum: f32 = (4800..52_800i64).map(|i| (tone[i as usize] - back.channels[0].get((i + lag) as usize).copied().unwrap_or(0.0)).powi(2)).sum();
            (sum / 48_000.0).sqrt()
        };
        let (miss, lag) = (-400..=400i64).map(|lag| (miss_at(lag), lag)).fold((f32::MAX, 0), |best, now| if now.0 < best.0 { now } else { best });
        assert!(miss < 0.02, "the sound came back {miss} off (RMS) at its best, {lag} samples away");
        assert!(lag == 0 || lag == -312, "the sound came back {lag} samples away");
    }
}
