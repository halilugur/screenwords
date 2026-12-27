//! Hearing a recording: Whisper, run here.
//!
//! [`hear`] gives the words of a recording with the time each was said —
//! what `check-voice` compares with the script and `import_audio` times the
//! transcript from. The model is OpenAI's Whisper as ONNX graphs (encoder
//! and decoder, from the onnx-community exports that also give out the
//! decoder's cross-attention), fetched once into
//! `~/.screenwords/models/whisper-<name>` and run with ONNX Runtime. No
//! Python, no `whisper` command.
//!
//! The method is the reference implementation's, step for step:
//!
//! - the sound at 16 kHz becomes a log-mel spectrogram, 30 s at a time;
//! - the decoder writes each window greedily, with Whisper's timestamp
//!   rules (timestamps in pairs, never going back), and the next window
//!   starts where the last finished sentence ended;
//! - each word's time comes from the cross-attention of the model's
//!   alignment heads: one more pass over the window's text, the attention
//!   normalized and median-filtered, and dynamic time warping between the
//!   tokens and the audio frames.

use crate::json::Value;
use ort::execution_providers::CUDAExecutionProvider;
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;
use std::path::{Path, PathBuf};

/// A heard word: (text, start seconds, end seconds).
pub type Heard = (String, f64, f64);

const RATE: usize = 16_000;
const N_FFT: usize = 400;
const HOP: usize = 160;
/// Mel frames in one 30 s window.
const N_FRAMES: usize = 3000;
/// Seconds of audio one encoder output frame stands for.
const FRAME_S: f64 = 0.02;
/// The models that can be asked for by name.
pub const MODELS: [&str; 5] = ["tiny", "base", "small", "medium", "large-v3-turbo"];

/// Where a model's files live.
pub fn model_dir(model: &str) -> PathBuf {
    crate::fetch::home().join("models").join(format!("whisper-{model}"))
}

/// The files of a model, fetched on its first use (small: about 970 MB,
/// large-v3-turbo: about 3.2 GB, its encoder's weights in a file of their own).
fn ensure_model(model: &str) -> Result<PathBuf, String> {
    if !MODELS.contains(&model) {
        return Err(format!("model is one of {}, {}", MODELS.join(", "), crate::tinyasr::MODEL));
    }
    let dir = model_dir(model);
    let repo = format!("https://huggingface.co/onnx-community/whisper-{model}_timestamped/resolve/main");
    let mut files = vec![("config.json", "config.json"), ("generation_config.json", "generation_config.json"), ("vocab.json", "vocab.json"), ("onnx/encoder_model.onnx", "encoder_model.onnx"), ("onnx/decoder_model_merged.onnx", "decoder_model_merged.onnx")];
    if model.starts_with("large") {
        files.push(("onnx/encoder_model.onnx_data", "encoder_model.onnx_data"));
    }
    if files.iter().any(|(_, name)| !dir.join(name).exists()) {
        eprintln!("screenwords: fetching the Whisper {model} model (once) into {}", dir.display());
    }
    for (remote, name) in files {
        crate::fetch::download(&format!("{repo}/{remote}"), &dir.join(name), &crate::fetch::say_progress(name)).map_err(|e| format!("the Whisper {model} model could not be fetched: {e}"))?;
    }
    Ok(dir)
}

/// `samples` at `from` Hz as 16 kHz: each new sample is read off the old
/// ones through a windowed sinc, low-passed first when the rate goes down.
fn to_16k(samples: &[f32], from: u32) -> Vec<f32> {
    if from as usize == RATE || samples.is_empty() {
        return samples.to_vec();
    }
    let step = from as f64 / RATE as f64;
    // Going down, nothing above the new rate's half may stay.
    let cutoff = (1.0 / step).min(1.0);
    let reach = (8.0 / cutoff).ceil() as isize;
    (0..(samples.len() as f64 / step) as usize)
        .map(|i| {
            let at = i as f64 * step;
            let centre = at.floor() as isize;
            let (mut sum, mut weight) = (0.0f64, 0.0f64);
            for k in centre - reach..=centre + reach {
                if k < 0 || k as usize >= samples.len() {
                    continue;
                }
                let x = (at - k as f64) * cutoff;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
                let window = 0.5 + 0.5 * (std::f64::consts::PI * x / 8.0).cos();
                let w = if x.abs() < 8.0 { sinc * window } else { 0.0 };
                sum += samples[k as usize] as f64 * w;
                weight += w;
            }
            if weight.abs() > 1e-9 { (sum / weight) as f32 } else { 0.0 }
        })
        .collect()
}

/// The mel filters Whisper was trained with (Slaney's scale, each triangle
/// of unit area): `n_mels` rows over the 201 frequencies of a 400-point FFT.
fn mel_filters(n_mels: usize) -> Vec<Vec<f32>> {
    let to_mel = |hz: f64| if hz < 1000.0 { hz * 3.0 / 200.0 } else { 15.0 + (hz / 1000.0).ln() / (6.4f64.ln() / 27.0) };
    let to_hz = |mel: f64| if mel < 15.0 { mel * 200.0 / 3.0 } else { 1000.0 * ((mel - 15.0) * (6.4f64.ln() / 27.0)).exp() };
    let top = to_mel(RATE as f64 / 2.0);
    let points: Vec<f64> = (0..n_mels + 2).map(|i| to_hz(top * i as f64 / (n_mels + 1) as f64)).collect();
    (0..n_mels)
        .map(|m| {
            let (low, mid, high) = (points[m], points[m + 1], points[m + 2]);
            let area = 2.0 / (high - low);
            (0..=N_FFT / 2)
                .map(|k| {
                    let hz = k as f64 * RATE as f64 / N_FFT as f64;
                    let rise = (hz - low) / (mid - low);
                    let fall = (high - hz) / (high - mid);
                    (rise.min(fall).max(0.0) * area) as f32
                })
                .collect()
        })
        .collect()
}

/// The log-mel spectrogram of `audio` (16 kHz) as Whisper reads it: one row
/// of `n_mels` values per 10 ms, the audio followed by 30 s of silence so
/// every window is whole.
fn log_mel(audio: &[f32], n_mels: usize) -> Vec<Vec<f32>> {
    let mut padded = audio.to_vec();
    padded.resize(audio.len() + N_FRAMES * HOP, 0.0);
    // The frames are centred on their time: the ends are mirrored.
    let half = N_FFT / 2;
    let at = |i: isize| -> f32 {
        let n = padded.len() as isize;
        let j = if i < 0 { -i } else if i >= n { 2 * (n - 1) - i } else { i };
        padded[j.clamp(0, n - 1) as usize]
    };
    let window: Vec<f32> = (0..N_FFT).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N_FFT as f32).cos()).collect();
    let turn = |i: usize| std::f32::consts::TAU * i as f32 / N_FFT as f32;
    let (cos, sin): (Vec<f32>, Vec<f32>) = ((0..N_FFT).map(|i| turn(i).cos()).collect(), (0..N_FFT).map(|i| turn(i).sin()).collect());
    let filters = mel_filters(n_mels);
    let frames = padded.len() / HOP;
    let mut rows = Vec::with_capacity(frames);
    let mut frame = [0f32; N_FFT];
    let mut power = [0f32; N_FFT / 2 + 1];
    for f in 0..frames {
        for (i, v) in frame.iter_mut().enumerate() {
            *v = at((f * HOP + i) as isize - half as isize) * window[i];
        }
        // Silence needs no transform (and a film's last window is mostly silence).
        if frame.iter().all(|v| *v == 0.0) {
            rows.push(vec![-10.0; n_mels]);
            continue;
        }
        for (k, p) in power.iter_mut().enumerate() {
            let (mut re, mut im) = (0f32, 0f32);
            for (i, v) in frame.iter().enumerate() {
                let turn = (k * i) % N_FFT;
                re += v * cos[turn];
                im -= v * sin[turn];
            }
            *p = re * re + im * im;
        }
        rows.push(filters.iter().map(|filter| filter.iter().zip(&power).map(|(a, b)| a * b).sum::<f32>().max(1e-10).log10()).collect::<Vec<f32>>());
    }
    let top = rows.iter().flatten().fold(f32::MIN, |m, v| m.max(*v));
    for v in rows.iter_mut().flatten() {
        *v = (v.max(top - 8.0) + 4.0) / 4.0;
    }
    rows
}

/// The token table: each token's bytes, and the ids the decoder is steered with.
struct Tokens {
    bytes: Vec<Vec<u8>>,
    sot: i64,
    eot: i64,
    transcribe: i64,
    no_timestamps: i64,
    /// The first timestamp token, `<|0.00|>`; each next one is 20 ms later.
    timestamp_begin: i64,
    languages: Vec<(String, i64)>,
    suppress: Vec<i64>,
    begin_suppress: Vec<i64>,
    /// (layer, head) of the cross-attention heads that follow the audio.
    alignment_heads: Vec<(usize, usize)>,
}

impl Tokens {
    fn load(dir: &Path) -> Result<Tokens, String> {
        let read = |name: &str| -> Result<Value, String> {
            let text = std::fs::read_to_string(dir.join(name)).map_err(|e| format!("cannot read {name}: {e}"))?;
            Value::parse(&text).map_err(|e| format!("{name}: {e}"))
        };
        // The table writes each byte as a letter: the printable ones as
        // themselves, the others as the letters from U+0100 on, in order.
        let mut letter_of_byte = [0u32; 256];
        let mut next = 256;
        for (b, letter) in letter_of_byte.iter_mut().enumerate() {
            let own = (0x21..=0x7E).contains(&b) || (0xA1..=0xAC).contains(&b) || (0xAE..=0xFF).contains(&b);
            *letter = if own { b as u32 } else { next };
            if !own {
                next += 1;
            }
        }
        let byte_of = |c: char| letter_of_byte.iter().position(|l| *l == c as u32).map(|b| b as u8);
        let vocab = read("vocab.json")?;
        let entries = vocab.as_object().ok_or("vocab.json is not a table")?;
        let mut bytes = vec![Vec::new(); entries.len()];
        for (token, id) in entries {
            let id = id.as_i64().unwrap_or(-1);
            if id >= 0 && (id as usize) < bytes.len() {
                bytes[id as usize] = token.chars().filter_map(byte_of).collect();
            }
        }
        let generation = read("generation_config.json")?;
        let id = |key: &str| generation.get(key).and_then(Value::as_i64).ok_or_else(|| format!("generation_config.json has no {key}"));
        let list = |key: &str| -> Vec<i64> { generation.get(key).and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(Value::as_i64).collect() };
        let no_timestamps = id("no_timestamps_token_id")?;
        Ok(Tokens {
            bytes,
            sot: id("decoder_start_token_id")?,
            eot: id("eos_token_id")?,
            transcribe: generation.get("task_to_id").and_then(|t| t.get("transcribe")).and_then(Value::as_i64).ok_or("generation_config.json has no transcribe task")?,
            no_timestamps,
            timestamp_begin: no_timestamps + 1,
            languages: generation.get("lang_to_id").and_then(Value::as_object).unwrap_or(&[]).iter().filter_map(|(k, v)| Some((k.trim_matches(|c| c == '<' || c == '>' || c == '|').to_string(), v.as_i64()?))).collect(),
            suppress: list("suppress_tokens"),
            begin_suppress: list("begin_suppress_tokens"),
            alignment_heads: generation.get("alignment_heads").and_then(Value::as_array).unwrap_or(&[]).iter().filter_map(|h| Some((h.as_array()?.first()?.as_i64()? as usize, h.as_array()?.get(1)?.as_i64()? as usize))).collect(),
        })
    }

    fn text(&self, tokens: &[i64]) -> String {
        let bytes: Vec<u8> = tokens.iter().filter(|t| **t < self.eot).flat_map(|t| self.bytes.get(*t as usize).cloned().unwrap_or_default()).collect();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    /// The text tokens gathered into words: (word, its tokens). A word
    /// starts at a token that begins with a space or is punctuation; a
    /// letter spread over several tokens stays whole.
    fn words(&self, tokens: &[i64]) -> Vec<(String, Vec<i64>)> {
        let mut pieces: Vec<(String, Vec<i64>)> = Vec::new();
        let mut pending: Vec<i64> = Vec::new();
        for token in tokens {
            pending.push(*token);
            let said = self.text(&pending);
            if *token >= self.eot || !said.contains('\u{FFFD}') {
                pieces.push((said, std::mem::take(&mut pending)));
            }
        }
        let mut words: Vec<(String, Vec<i64>)> = Vec::new();
        for (said, tokens) in pieces {
            let special = tokens[0] >= self.eot;
            let mark = !said.trim().is_empty() && said.trim().chars().all(|c| c.is_ascii_punctuation());
            if special || said.starts_with(' ') || mark || words.is_empty() {
                words.push((said, tokens));
            } else {
                let last = words.last_mut().expect("a word");
                last.0.push_str(&said);
                last.1.extend(tokens);
            }
        }
        words
    }
}

/// An f32 tensor as it travels between runs: (shape, values).
type Owned = (Vec<usize>, Vec<f32>);

fn owned(outputs: &ort::session::SessionOutputs, name: &str) -> Result<Owned, String> {
    let array = outputs[name].try_extract_array::<f32>().map_err(|e| format!("{name}: {e}"))?;
    Ok((array.shape().to_vec(), array.iter().copied().collect()))
}

fn tensor(value: &Owned) -> Result<SessionInputValue<'static>, String> {
    Tensor::from_array((value.0.clone(), value.1.clone())).map(|t| t.into()).map_err(|e| e.to_string())
}

/// A loaded model.
pub struct Whisper {
    encoder: Session,
    decoder: Session,
    tokens: Tokens,
    n_mels: usize,
    layers: usize,
    /// The names of the decoder's inputs that carry what it has already worked out.
    past_names: Vec<String>,
}

/// Opens a model on the graphics card when `SCREENWORDS_WHISPER_GPU` is set
/// and the card starts, on the processor otherwise (said once when it was
/// the card that failed).
fn on_best_device(path: &std::path::Path) -> ort::Result<Session> {
    if std::env::var_os("SCREENWORDS_WHISPER_GPU").is_some() {
        let cuda = CUDAExecutionProvider::default().build().error_on_failure();
        match Session::builder().and_then(|b| b.with_execution_providers([cuda])).and_then(|b| b.commit_from_file(path)) {
            Ok(session) => return Ok(session),
            Err(e) => {
                static SAID: std::sync::Once = std::sync::Once::new();
                SAID.call_once(|| eprintln!("screenwords: Whisper runs on the processor; the graphics card did not start: {e}"));
            }
        }
    }
    Session::builder().and_then(|b| b.commit_from_file(path))
}

impl Whisper {
    /// Loads `model` (tiny, base, small, medium, large-v3-turbo), fetching it first when need be.
    pub fn load(model: &str) -> Result<Whisper, String> {
        let dir = ensure_model(model)?;
        let session = |name: &str| on_best_device(&dir.join(name)).map_err(|e| format!("{name}: {e}"));
        let config = Value::parse(&std::fs::read_to_string(dir.join("config.json")).map_err(|e| format!("config.json: {e}"))?).map_err(|e| format!("config.json: {e}"))?;
        let decoder = session("decoder_model_merged.onnx")?;
        let past_names: Vec<String> = decoder.inputs.iter().map(|i| i.name.clone()).filter(|n| n.starts_with("past_key_values.")).collect();
        Ok(Whisper {
            encoder: session("encoder_model.onnx")?,
            decoder,
            tokens: Tokens::load(&dir)?,
            n_mels: config.get("num_mel_bins").and_then(Value::as_i64).unwrap_or(80) as usize,
            layers: config.get("decoder_layers").and_then(Value::as_i64).unwrap_or(0) as usize,
            past_names,
        })
    }

    /// What the encoder makes of one window of the spectrogram.
    fn encode(&mut self, mel: &[Vec<f32>]) -> Result<Owned, String> {
        let mut features = vec![0f32; self.n_mels * N_FRAMES];
        for (f, row) in mel.iter().take(N_FRAMES).enumerate() {
            for (m, v) in row.iter().enumerate() {
                features[m * N_FRAMES + f] = *v;
            }
        }
        let input = Tensor::from_array(([1usize, self.n_mels, N_FRAMES], features)).map_err(|e| e.to_string())?;
        let out = self.encoder.run(ort::inputs!["input_features" => input]).map_err(|e| format!("the encoder failed: {e}"))?;
        owned(&out, "last_hidden_state")
    }

    /// One run of the decoder over `ids`: afresh over the whole of them, or,
    /// with `past`, over the newest one alone. Returns the logits of the
    /// last position, what to carry to the next run, and — when asked —
    /// the cross-attention of every layer ([heads, positions, frames]).
    #[allow(clippy::type_complexity)]
    fn decode(&mut self, ids: &[i64], audio: &Owned, past: Option<&[(String, Owned)]>, attention: bool) -> Result<(Vec<f32>, Vec<(String, Owned)>, Vec<Owned>), String> {
        let fed = if past.is_some() { &ids[ids.len() - 1..] } else { ids };
        let mut inputs: Vec<(String, SessionInputValue<'static>)> = vec![
            ("input_ids".into(), Tensor::from_array(([1usize, fed.len()], fed.to_vec())).map_err(|e| e.to_string())?.into()),
            ("encoder_hidden_states".into(), tensor(audio)?),
            ("use_cache_branch".into(), Tensor::from_array(([1usize], vec![past.is_some()])).map_err(|e| e.to_string())?.into()),
        ];
        for name in &self.past_names {
            let value = match past.and_then(|p| p.iter().find(|(n, _)| n == name)) {
                Some((_, value)) => tensor(value)?,
                // Nothing worked out yet: the fresh branch of the graph does
                // not read these, but each must still be a tensor of its shape.
                None => {
                    let heads = audio.0[2] / 64;
                    Tensor::from_array(([1usize, heads, 1, 64], vec![0f32; heads * 64])).map(|t| t.into()).map_err(|e| e.to_string())?
                }
            };
            inputs.push((name.clone(), value));
        }
        let out = self.decoder.run(inputs).map_err(|e| format!("the decoder failed: {e}"))?;
        let (shape, logits) = owned(&out, "logits")?;
        let vocab = shape[2];
        let last = logits[logits.len() - vocab..].to_vec();
        let mut carry = Vec::with_capacity(self.past_names.len());
        for name in &self.past_names {
            let from = name.replacen("past_key_values.", "present.", 1);
            // What was read off the audio is the same at every step: the
            // first run's is kept (a later run gives it back empty).
            match past.and_then(|p| p.iter().find(|(n, _)| n == name)).filter(|_| name.contains(".encoder.")) {
                Some(kept) => carry.push(kept.clone()),
                None => carry.push((name.clone(), owned(&out, &from)?)),
            }
        }
        let mut attentions = Vec::new();
        if attention {
            for layer in 0..self.layers {
                let (shape, values) = owned(&out, &format!("cross_attentions.{layer}"))?;
                attentions.push((shape[1..].to_vec(), values));
            }
        }
        Ok((last, carry, attentions))
    }

    /// Writes one window greedily — text tokens and timestamp tokens, as
    /// they come — by Whisper's rules for timestamps: the text opens on one,
    /// they come in pairs around each stretch of text, and they never go back.
    fn write(&mut self, audio: &Owned, language: i64) -> Result<Vec<i64>, String> {
        let t = &self.tokens;
        let (eot, begin, no_timestamps) = (t.eot, t.timestamp_begin, t.no_timestamps);
        let (suppress, begin_suppress) = (t.suppress.clone(), t.begin_suppress.clone());
        let prompt = vec![t.sot, language, t.transcribe];
        let mut ids = prompt.clone();
        let mut past: Option<Vec<(String, Owned)>> = None;
        // At most half of the model's 448 positions are written in one window.
        while ids.len() < prompt.len() + 224 {
            let (mut logits, carry, _) = self.decode(&ids, audio, past.as_deref(), false)?;
            past = Some(carry);
            let written = &ids[prompt.len()..];
            for token in suppress.iter().chain(written.is_empty().then_some(&begin_suppress).into_iter().flatten()) {
                logits[*token as usize] = f32::NEG_INFINITY;
            }
            logits[no_timestamps as usize] = f32::NEG_INFINITY;
            let is_time = |token: Option<&i64>| token.is_some_and(|t| *t >= begin);
            let (last, before) = (written.last(), written.len().checked_sub(2).map(|i| &written[i]));
            let b = begin as usize;
            if is_time(last) {
                if written.len() < 2 || is_time(before) {
                    // a pair is complete: text comes next
                    logits[b..].iter_mut().for_each(|v| *v = f32::NEG_INFINITY);
                } else {
                    // text has just been closed by one: its pair or the end
                    logits[..eot as usize].iter_mut().for_each(|v| *v = f32::NEG_INFINITY);
                }
            }
            if let Some(latest) = written.iter().rev().find(|t| **t >= begin) {
                // never back in time; a new stretch may start where the last ended
                let floor = if is_time(last) && !is_time(before) { *latest } else { *latest + 1 };
                let until = (floor as usize).min(logits.len());
                logits[b..until].iter_mut().for_each(|v| *v = f32::NEG_INFINITY);
            }
            if written.is_empty() {
                // the window opens on a timestamp, within its first second
                logits[..b].iter_mut().for_each(|v| *v = f32::NEG_INFINITY);
                logits[b + 51..].iter_mut().for_each(|v| *v = f32::NEG_INFINITY);
            }
            // When the timestamps together are likelier than any text, a timestamp it is.
            let top = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let total: f32 = logits.iter().map(|v| (v - top).exp()).sum();
            let time_share: f32 = logits[b..].iter().map(|v| (v - top).exp()).sum::<f32>() / total;
            let text_best = logits[..b].iter().map(|v| (v - top).exp()).fold(0f32, f32::max) / total;
            if time_share > text_best {
                logits[..b].iter_mut().for_each(|v| *v = f32::NEG_INFINITY);
            }
            let next = logits.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map(|(i, _)| i as i64).unwrap_or(eot);
            if next == eot {
                break;
            }
            ids.push(next);
        }
        Ok(ids[prompt.len()..].to_vec())
    }

    /// When each word of `text` (a window's text tokens) is said, in
    /// seconds from the window's start: (word, start, end). `frames` is how
    /// many encoder frames of the window hold sound.
    fn align(&mut self, audio: &Owned, language: i64, text: &[i64], frames: usize) -> Result<Vec<Heard>, String> {
        if text.is_empty() || frames == 0 {
            return Ok(Vec::new());
        }
        let t = &self.tokens;
        let (eot, heads) = (t.eot, t.alignment_heads.clone());
        let mut ids = vec![t.sot, language, t.transcribe, t.no_timestamps];
        ids.extend_from_slice(text);
        ids.push(eot);
        let (_, _, attentions) = self.decode(&ids, audio, None, true)?;
        // Rows: the positions that write the text and its end; columns: the frames with sound.
        let (rows, first) = (text.len() + 1, 3usize);
        let mut matrix = vec![0f32; rows * frames];
        for (layer, head) in &heads {
            let (shape, values) = attentions.get(*layer).ok_or("the model gives out no cross-attention for its alignment heads")?;
            let (positions, width) = (shape[1], shape[2]);
            let at = |row: usize, frame: usize| values[(head * positions + first + row) * width + frame];
            let mut own = vec![0f32; rows * frames];
            // each frame's attention against the other tokens' attention to it
            for frame in 0..frames {
                let mean = (0..rows).map(|r| at(r, frame)).sum::<f32>() / rows as f32;
                let spread = ((0..rows).map(|r| (at(r, frame) - mean).powi(2)).sum::<f32>() / rows as f32).sqrt().max(1e-9);
                for r in 0..rows {
                    own[r * frames + frame] = (at(r, frame) - mean) / spread;
                }
            }
            // a median over 7 frames takes the specks out
            for r in 0..rows {
                let row = &own[r * frames..(r + 1) * frames];
                for frame in 0..frames {
                    let mut near = [0f32; 7];
                    for (k, v) in near.iter_mut().enumerate() {
                        let i = frame as isize + k as isize - 3;
                        let i = if i < 0 { -i } else if i >= frames as isize { 2 * (frames as isize - 1) - i } else { i };
                        *v = row[i.clamp(0, frames as isize - 1) as usize];
                    }
                    near.sort_by(|a, b| a.total_cmp(b));
                    matrix[r * frames + frame] += near[3] / heads.len() as f32;
                }
            }
        }
        // The cheapest path through tokens and frames, both only going forward.
        let cost = |r: usize, f: usize| -matrix[r * frames + f];
        let mut best = vec![f32::INFINITY; (rows + 1) * (frames + 1)];
        let mut step = vec![0u8; (rows + 1) * (frames + 1)];
        best[0] = 0.0;
        for r in 1..=rows {
            for f in 1..=frames {
                let (both, token, frame) = (best[(r - 1) * (frames + 1) + f - 1], best[(r - 1) * (frames + 1) + f], best[r * (frames + 1) + f - 1]);
                let (least, how) = if both <= token && both <= frame { (both, 0) } else if token <= frame { (token, 1) } else { (frame, 2) };
                best[r * (frames + 1) + f] = cost(r - 1, f - 1) + least;
                step[r * (frames + 1) + f] = how;
            }
        }
        // The frame at which the path first reaches each token.
        let mut reached = vec![0usize; rows + 1];
        let (mut r, mut f) = (rows, frames);
        while r > 0 && f > 0 {
            reached[r - 1] = f - 1;
            match step[r * (frames + 1) + f] {
                0 => {
                    r -= 1;
                    f -= 1;
                }
                1 => r -= 1,
                _ => f -= 1,
            }
        }
        reached[rows] = frames;
        let mut with_end = text.to_vec();
        with_end.push(eot);
        let mut out = Vec::new();
        let mut token = 0usize;
        for (word, tokens) in self.tokens.words(&with_end) {
            let (from, to) = (token, token + tokens.len());
            token = to;
            if tokens[0] >= eot || word.trim().is_empty() {
                continue;
            }
            out.push((word, reached[from] as f64 * FRAME_S, reached[to.min(rows)] as f64 * FRAME_S));
        }
        Ok(merge_marks(out))
    }

    /// The words of `samples` (mono, at `rate` Hz) in `language` (tr, en…),
    /// each with when it was said.
    pub fn hear(&mut self, samples: &[f32], rate: u32, language: &str) -> Result<Vec<Heard>, String> {
        let language_id = self.tokens.languages.iter().find(|(name, _)| name == language).map(|(_, id)| *id).ok_or_else(|| format!("Whisper does not know the language '{language}'"))?;
        let audio = to_16k(samples, rate);
        let mel = log_mel(&audio, self.n_mels);
        let content = audio.len() / HOP;
        let begin = self.tokens.timestamp_begin;
        let mut heard: Vec<Heard> = Vec::new();
        let mut seek = 0usize;
        while seek < content {
            let window = &mel[seek..(seek + N_FRAMES).min(mel.len())];
            let size = N_FRAMES.min(content - seek);
            let hidden = self.encode(window)?;
            let written = self.write(&hidden, language_id)?;
            // Two timestamps in a row are a sentence's end and the next one's
            // start. When the window stops in the middle of a sentence, what
            // was finished is kept and the next window starts at the last
            // such place, so the cut sentence is heard again, whole.
            let is_time = |i: usize| written[i] >= begin;
            let pairs: Vec<usize> = (1..written.len()).filter(|i| is_time(i - 1) && is_time(*i)).collect();
            let ends_on_one = written.len() == 1 && is_time(0) || written.len() >= 2 && is_time(written.len() - 1) && !is_time(written.len() - 2);
            let (kept, advance) = match pairs.last() {
                Some(&cut) if !ends_on_one && written[cut - 1] > begin => (&written[..cut], ((written[cut - 1] - begin) as usize * 2).min(size)),
                _ => (&written[..], size),
            };
            let kept: Vec<i64> = kept.iter().copied().filter(|t| *t < begin).collect();
            let offset = seek as f64 * HOP as f64 / RATE as f64;
            for (word, start, end) in self.align(&hidden, language_id, &kept, size.div_ceil(2))? {
                heard.push((word.trim().to_string(), ((offset + start) * 100.0).round() / 100.0, ((offset + end) * 100.0).round() / 100.0));
            }
            seek += advance.max(1);
        }
        Ok(heard)
    }
}

/// Punctuation joins the word it belongs to: an opening mark the next
/// word, a closing one the word before.
fn merge_marks(words: Vec<Heard>) -> Vec<Heard> {
    const OPENING: &str = "\"'“¿([{-";
    const CLOSING: &str = "\"'.。,，!！?？:：”)]}、";
    let mut out: Vec<Heard> = Vec::new();
    let mut opening: Option<Heard> = None;
    for (word, start, end) in words {
        let bare = word.trim();
        let all = |set: &str| !bare.is_empty() && bare.chars().all(|c| set.contains(c));
        if word.starts_with(' ') && all(OPENING) {
            opening = Some((word, start, end));
        } else if !word.starts_with(' ') && all(CLOSING) && !out.is_empty() {
            let last = out.last_mut().expect("a word");
            last.0.push_str(bare);
        } else if let Some((mark, from, _)) = opening.take() {
            out.push((format!("{}{bare}", mark.trim()), from, end));
        } else {
            out.push((word, start, end));
        }
    }
    out
}

/// What is said in the audio file at `audio`, word by word, heard by the
/// Whisper `model`, or by tinyasr when that is the one named. The file is
/// read as `import_audio` reads it.
pub fn hear(audio: &Path, language: &str, model: &str) -> Result<Vec<Heard>, String> {
    let (samples, rate) = crate::server::audio_samples(audio)?;
    if model == crate::tinyasr::MODEL {
        return crate::tinyasr::hear(&to_16k(&samples, rate), language);
    }
    Whisper::load(model)?.hear(&samples, rate, language)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mel_filters_are_the_ones_whisper_was_trained_with() {
        // Against librosa.filters.mel(sr=16000, n_fft=400, n_mels=80): the
        // first filter peaks at the second FFT bin, every filter has unit
        // area in hertz, and the last one ends at 8 kHz.
        let filters = mel_filters(80);
        assert_eq!((filters.len(), filters[0].len()), (80, 201));
        assert!((filters[0][1] - 0.02486).abs() < 1e-4, "{}", filters[0][1]);
        assert_eq!(filters[0][0], 0.0);
        assert!(filters[79][200] == 0.0 && filters[79][199] > 0.0);
        let peak = |row: &[f32]| row.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert!((0..79).all(|m| peak(&filters[m]) <= peak(&filters[m + 1])), "the filters climb the scale");
    }

    #[test]
    fn a_tone_lights_its_own_mel_band_and_silence_is_flat() {
        let tone: Vec<f32> = (0..RATE).map(|i| (std::f32::consts::TAU * 1000.0 * i as f32 / RATE as f32).sin() * 0.5).collect();
        let mel = log_mel(&tone, 80);
        assert_eq!(mel.len(), 100 + N_FRAMES, "a row every 10 ms, and 30 s of silence after");
        let row = &mel[50];
        let loudest = row.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        // 1 kHz is 15 mel of 0..~45.2, so about band 26 of 80
        assert!((24..=28).contains(&loudest), "1 kHz landed in band {loudest}");
        let quiet = &mel[2000];
        assert!(quiet.iter().all(|v| (*v - quiet[0]).abs() < 1e-6) && quiet[0] < row[loudest] - 1.0);
    }

    #[test]
    fn resampling_keeps_a_tone_and_drops_what_the_new_rate_cannot_hold() {
        let tone = |hz: f32, rate: u32| -> Vec<f32> { (0..rate).map(|i| (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin()).collect() };
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        let kept = to_16k(&tone(1000.0, 48_000), 48_000);
        assert_eq!(kept.len(), 16_000);
        assert!((rms(&kept[1000..15_000]) - 0.707).abs() < 0.02);
        let gone = to_16k(&tone(12_000.0, 48_000), 48_000);
        assert!(rms(&gone[1000..15_000]) < 0.02, "12 kHz cannot live at 16 kHz: {}", rms(&gone[1000..15_000]));
        assert!((rms(&to_16k(&tone(440.0, 24_000), 24_000)[500..15_000]) - 0.707).abs() < 0.02);
    }

    #[test]
    fn marks_join_their_words() {
        let words = vec![(" Merhaba".to_string(), 0.0, 0.4), (",".to_string(), 0.4, 0.42), (" \"".to_string(), 0.5, 0.52), (" dünya".to_string(), 0.52, 0.9), (".".to_string(), 0.9, 0.92)];
        let merged = merge_marks(words);
        assert_eq!(merged, vec![(" Merhaba,".to_string(), 0.0, 0.4), ("\"dünya.".to_string(), 0.5, 0.9)]);
    }

    #[test]
    fn a_spoken_sentence_is_heard_word_for_word_with_its_times() {
        // The round trip on this machine's own voice: the Turkish voice
        // says a sentence, Whisper small hears it. Run where both models
        // are staged (neither is fetched for a test).
        let staged = model_dir("small").join("decoder_model_merged.onnx").exists() && crate::tts::models_dir().join("tr/step.onnx").exists();
        if !staged {
            eprintln!("skipped: needs the Whisper small model and the Turkish voice");
            return;
        }
        let said = "Bugün hava çok güzel. Yarın yağmur yağacak.";
        let voice = crate::tts::synthesize("tr", said, "", 1, crate::tts::Pace::NARRATION).unwrap();
        let heard = Whisper::load("small").unwrap().hear(&voice.samples, voice.rate, "tr").unwrap();
        let fold = |w: &str| w.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect::<String>();
        let words: Vec<String> = heard.iter().map(|h| fold(&h.0)).collect();
        assert_eq!(words, said.split_whitespace().map(fold).collect::<Vec<_>>(), "{heard:?}");
        let length = voice.samples.len() as f64 / voice.rate as f64;
        assert!(heard.windows(2).all(|w| w[0].1 <= w[0].2 && w[0].2 <= w[1].1 + 0.01), "the words follow one another: {heard:?}");
        assert!(heard[0].1 < 1.0 && heard.last().unwrap().2 <= length + 0.1 && heard.last().unwrap().2 > length * 0.6, "{heard:?} in {length} s");
    }
}
