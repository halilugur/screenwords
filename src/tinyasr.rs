//! Hearing a recording with tinyasr: the model named `tinyasr`.
//!
//! A small recognizer (about 35 MB a language pack) that hears Turkish better
//! than Whisper small and takes a second for a minute of speech. It is
//! GPL-3.0, so it is not linked in: `tinyasr-hear`, a program of its own,
//! reads the sound on its standard input and prints the words. The models are
//! fetched once into `~/.screenwords/models/tinyasr`.

use crate::json::Value;
use crate::whisper::Heard;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The name this recognizer is asked for by, beside Whisper's models.
pub const MODEL: &str = "tinyasr";
const PROGRAM: &str = "tinyasr-hear";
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
pub fn hear(samples: &[f32], language: &str) -> Result<Vec<Heard>, String> {
    let (model, vad) = ensure(language)?;
    let program = std::env::var_os("SCREENWORDS_TINYASR").filter(|p| !p.is_empty()).unwrap_or_else(|| PROGRAM.into());
    run(Path::new(&program), &[model.as_os_str(), vad.as_os_str(), language.as_ref()], samples)
}

fn run(program: &Path, arguments: &[&std::ffi::OsStr], samples: &[f32]) -> Result<Vec<Heard>, String> {
    let mut child = Command::new(program).args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| {
        format!("{} did not start ({e}): install tinyasr-hear, or name it in SCREENWORDS_TINYASR", program.display())
    })?;
    let sound: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    // A program that stops early says why on its standard error, which is worth more than the broken pipe.
    let sent = child.stdin.take().expect("a piped input").write_all(&sound);
    let out = child.wait_with_output().map_err(|e| format!("{}: {e}", program.display()))?;
    if !out.status.success() {
        return Err(format!("{} failed: {}", program.display(), String::from_utf8_lossy(&out.stderr).trim()));
    }
    sent.map_err(|e| format!("{} did not take the sound: {e}", program.display()))?;
    words(&String::from_utf8_lossy(&out.stdout))
}

fn words(printed: &str) -> Result<Vec<Heard>, String> {
    let list = Value::parse(printed).map_err(|e| format!("tinyasr-hear printed no words: {e}"))?;
    list.as_array()
        .ok_or("tinyasr-hear printed no list of words")?
        .iter()
        .map(|w| Some((w.get("text")?.as_str()?.to_string(), w.get("start")?.as_f64()?, w.get("end")?.as_f64()?)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "tinyasr-hear printed a word without its text or times".into())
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

    #[test]
    fn printed_words_are_read_and_half_ones_refused() {
        assert_eq!(words("[{\"text\": \"Çağ'dan\", \"start\": 0.5, \"end\": 1}]").unwrap(), vec![("Çağ'dan".to_string(), 0.5, 1.0)]);
        assert!(words("[]").unwrap().is_empty());
        assert!(words("[{\"text\": \"a\", \"start\": 0.5}]").is_err());
        assert!(words("").is_err());
    }

    #[test]
    fn a_missing_program_says_how_to_get_it() {
        let error = run(Path::new("no-such-tinyasr-hear"), &[], &[0.0]).unwrap_err();
        assert!(error.contains("SCREENWORDS_TINYASR"), "{error}");
    }
}
