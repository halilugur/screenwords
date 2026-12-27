//! Hearing a recording with tinyasr: the model named `tinyasr`.
//!
//! A small recognizer (about 35 MB a language pack) that hears Turkish better
//! than Whisper small and takes a second for a minute of speech. It is
//! in the binary when built with the `tinyasr` feature. The models are fetched
//! once into `~/.screenwords/models/tinyasr`.

use crate::whisper::Heard;
use std::path::PathBuf;

/// The name this recognizer is asked for by, beside Whisper's models.
pub const MODEL: &str = "tinyasr";
const REPO: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/7a22af6ecb5b28aab96afb92be6b528b079a4d7d/models";
/// The language packs known here, each with the languages it hears.
const PACKS: [(&str, &[&str]); 2] = [("tr-az", &["tr", "az"]), ("en-ru-uk", &["en", "ru", "uk"])];

/// Where the models live.
pub fn models_dir() -> PathBuf {
    crate::fetch::home().join("models").join("tinyasr")
}

fn pack(language: &str) -> Result<&'static str, String> {
    PACKS.iter().find(|(_, languages)| languages.contains(&language)).map(|(name, _)| *name).ok_or_else(|| {
        let known: Vec<&str> = PACKS.iter().flat_map(|(_, languages)| languages.iter().copied()).collect();
        format!("tinyasr hears {} here, not '{language}'", known.join(", "))
    })
}

/// The recognizer and the voice detector for `language`, fetched on first use.
pub fn ensure(language: &str) -> Result<(PathBuf, PathBuf), String> {
    let model = format!("{}.tzf", pack(language)?);
    Ok((ensure_file(&model)?, ensure_file("silero_vad.onnx")?))
}

fn ensure_file(name: &str) -> Result<PathBuf, String> {
    let file = models_dir().join(name);
    if file.exists() {
        return Ok(file);
    }
    let packed = models_dir().join(format!("{name}.gz"));
    let failed = |e: String| format!("the tinyasr model {name} could not be fetched: {e}");
    crate::fetch::download(&format!("{REPO}/{name}.gz"), &packed, &crate::fetch::say_progress(name)).map_err(failed)?;
    let plain = std::fs::read(&packed).map_err(|e| e.to_string()).and_then(|bytes| gunzip(&bytes));
    let _ = std::fs::remove_file(&packed);
    let part = models_dir().join(format!("{name}.{}.part", std::process::id()));
    std::fs::write(&part, plain.map_err(failed)?).and_then(|_| std::fs::rename(&part, &file)).map_err(|e| failed(format!("cannot write {}: {e}", file.display())))?;
    Ok(file)
}

/// The one member of a gzip file, checked against its CRC and length.
fn gunzip(data: &[u8]) -> Result<Vec<u8>, String> {
    const NAME: u8 = 8;
    let broken = || "not a whole gzip file".to_string();
    if data.len() < 18 || data[..3] != [0x1f, 0x8b, 8] || data[3] & !NAME != 0 {
        return Err(broken());
    }
    let (body, tail) = data[10..].split_at(data.len() - 18);
    let body = if data[3] & NAME == 0 { body } else { &body[body.iter().position(|b| *b == 0).ok_or_else(broken)? + 1..] };
    let plain = crate::inflate::inflate(body)?;
    let number = |at: usize| u32::from_le_bytes([tail[at], tail[at + 1], tail[at + 2], tail[at + 3]]);
    if crate::inflate::crc32(&plain) != number(0) || plain.len() as u32 != number(4) {
        return Err(broken());
    }
    Ok(plain)
}

/// The words of `samples` (mono, 16 kHz) in `language`, each with when it was said.
#[cfg(feature = "tinyasr")]
pub fn hear(samples: &[f32], language: &str) -> Result<Vec<Heard>, String> {
    /// More threads than this gain little on so small a model.
    const THREADS: usize = 2;
    let (model, vad) = ensure(language)?;
    let read = |file: PathBuf| std::fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()));
    let mut models = ::tinyasr::Models::load(::tinyasr::Files { asr: &read(model)?, vad: &read(vad)? })?;
    models.set_threads(THREADS);
    let transcription = ::tinyasr::Transcription::new(&models, samples, &[language], ::tinyasr::DEFAULT_BEAM);
    // To a hundredth of a second, as --heard-out writes them.
    let round = |seconds: f64| (seconds * 100.0).round() / 100.0;
    Ok(transcription.flatten().map(|w| (w.text, round(w.start.into()), round(w.end.into()))).collect())
}

#[cfg(not(feature = "tinyasr"))]
pub fn hear(_: &[f32], _: &str) -> Result<Vec<Heard>, String> {
    Err("this screenwords was built without tinyasr: build it with `cargo build --release --features tinyasr`, or name a Whisper model".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_finds_its_pack() {
        assert_eq!(pack("tr").unwrap(), "tr-az");
        assert_eq!(pack("en").unwrap(), "en-ru-uk");
        assert!(pack("xx").unwrap_err().contains("tr, az, en"));
    }

    #[test]
    fn a_gzip_file_opens_and_a_damaged_one_does_not() {
        // "merhaba" stored, as gzip writes it, with and without a file name.
        let crc = crate::inflate::crc32(b"merhaba").to_le_bytes();
        let file = |flags: u8, name: &[u8]| [&[0x1f, 0x8b, 8, flags, 0, 0, 0, 0, 0, 3][..], name, &[1, 7, 0, 0xf8, 0xff], b"merhaba", &crc, &[7, 0, 0, 0]].concat();
        assert_eq!(gunzip(&file(0, b"")).unwrap(), b"merhaba");
        assert_eq!(gunzip(&file(8, b"a.tzf\0")).unwrap(), b"merhaba");
        let mut damaged = file(0, b"");
        damaged[16] ^= 1;
        assert!(gunzip(&damaged).is_err());
        assert!(gunzip(&file(0, b"")[..12]).is_err());
    }

    #[cfg(not(feature = "tinyasr"))]
    #[test]
    fn a_build_without_it_says_how_to_get_it() {
        assert!(hear(&[0.0], "tr").unwrap_err().contains("--features tinyasr"));
    }
}
