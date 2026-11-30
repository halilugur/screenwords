//! Word timing from a recognizer, written onto the words we already know.
//!
//! A narration recorded or synthesized outside the editor arrives as audio
//! plus the script it reads. The script's words are right; their times are
//! not known. A speech recognizer (Whisper) hears the audio and returns words
//! with times — but it misspells, splits and merges them ("tokun" for
//! "token", "yapayız ekâneğiz" for "yapay zekâ ne ezber"). So the two are
//! aligned letter by letter, not word by word: both texts are folded to plain
//! lowercase ASCII letters and digits, a banded edit-distance alignment pairs
//! the letters that agree, every script letter takes the time of its partner
//! (interpolated across the letters that found none), and each script word
//! spans its first to its last letter.

use crate::json::Value;
use std::path::Path;

/// A heard word: its text and its start / end in seconds.
pub type Heard = (String, f64, f64);

/// How the alignment went, for a caller that cannot listen.
#[derive(Debug, Clone, PartialEq)]
pub struct AlignStats {
    /// Script letters paired with a heard letter, 0..1.
    pub coverage: f64,
    /// Script words none of whose letters were paired (timed by interpolation).
    pub interpolated_words: usize,
    /// Per script word, what the recognizer heard there: the voice's
    /// check-list, since a word heard differently was misread by the voice
    /// or misheard by the recognizer, and only a listen tells which.
    pub words: Vec<WordHeard>,
}

/// What was heard where a script word was meant to be.
#[derive(Debug, Clone, PartialEq)]
pub struct WordHeard {
    /// The heard words over it, as the recognizer wrote them.
    pub heard: String,
    /// Share of the word's letters found in what was heard, 0..1.
    pub agreement: f64,
    /// Letters to change to turn the (folded) word into what was heard.
    pub distance: usize,
}

/// One letter folded for matching: lowercase ASCII, Turkish and Latin
/// accents dropped (ı İ I → i, ğ → g, ş → s, ç → c, ö → o, ü → u, â → a …);
/// anything that is not a letter or digit folds to nothing.
pub fn fold_char(c: char) -> Option<char> {
    let c = match c {
        'ı' | 'İ' | 'I' | 'î' | 'Î' | 'í' | 'ì' | 'ï' => 'i',
        'ğ' | 'Ğ' => 'g',
        'ş' | 'Ş' | 'ß' => 's',
        'ç' | 'Ç' => 'c',
        'ö' | 'Ö' | 'ó' | 'ò' | 'ô' | 'õ' => 'o',
        'ü' | 'Ü' | 'û' | 'Û' | 'ú' | 'ù' => 'u',
        'â' | 'Â' | 'á' | 'à' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' => 'e',
        'ñ' => 'n',
        c => c.to_ascii_lowercase(),
    };
    (c.is_ascii_alphanumeric()).then_some(c)
}

fn folded(text: &str) -> Vec<char> {
    text.chars().filter_map(fold_char).collect()
}

/// Pairs equal letters of `a` and `b` along a minimum edit-distance path,
/// searched in a band around the diagonal (both texts read the same speech,
/// so they never drift far apart). Returns, for every index of `a`, the
/// index of its partner in `b`.
fn pair_letters(a: &[char], b: &[char]) -> Vec<Option<usize>> {
    let (n, m) = (a.len(), b.len());
    let mut pairs = vec![None; n];
    if n == 0 || m == 0 {
        return pairs;
    }
    let ratio = m as f64 / n as f64;
    let band = (n.max(m) / 10).clamp(64, 2000);
    let lo = |i: usize| ((i as f64 * ratio) as usize).saturating_sub(band);
    let hi = |i: usize| (((i as f64 * ratio) as usize) + band).min(m);
    let width = 2 * band + 2;
    const INF: u32 = u32::MAX / 2;
    // cost[i][j - lo(i)], move[i][...]: 0 diagonal, 1 up (skip a), 2 left (skip b)
    let mut cost = vec![INF; (n + 1) * width];
    let mut mv = vec![0u8; (n + 1) * width];
    let at = |i: usize, j: usize| -> Option<usize> {
        let (l, h) = (lo(i), hi(i));
        (j >= l && j <= h && j - l < width).then(|| i * width + (j - l))
    };
    for j in lo(0)..=hi(0) {
        if let Some(k) = at(0, j) {
            cost[k] = j as u32;
            mv[k] = 2;
        }
    }
    for i in 1..=n {
        for j in lo(i)..=hi(i) {
            let Some(k) = at(i, j) else { continue };
            let mut best = INF;
            let mut how = 1u8;
            if let Some(up) = at(i - 1, j) {
                if cost[up] + 1 < best {
                    best = cost[up] + 1;
                    how = 1;
                }
            }
            if j > 0 {
                if let Some(d) = at(i - 1, j - 1) {
                    let c = cost[d] + if a[i - 1] == b[j - 1] { 0 } else { 1 };
                    if c < best {
                        best = c;
                        how = 0;
                    }
                }
                if let Some(left) = at(i, j - 1) {
                    if cost[left] + 1 < best {
                        best = cost[left] + 1;
                        how = 2;
                    }
                }
            }
            cost[k] = best;
            mv[k] = how;
        }
    }
    // Walk back from (n, m), or the nearest reachable end of the last row.
    let (mut i, mut j) = (n, m.min(hi(n)));
    while i > 0 || j > 0 {
        let Some(k) = at(i, j) else { break };
        match mv[k] {
            0 if i > 0 && j > 0 => {
                if a[i - 1] == b[j - 1] {
                    pairs[i - 1] = Some(j - 1);
                }
                i -= 1;
                j -= 1;
            }
            1 if i > 0 => i -= 1,
            _ if j > 0 => j -= 1,
            _ => i -= 1,
        }
    }
    pairs
}

/// Times for `script` words from `heard` words: `(start, end)` seconds per
/// script word, in order, never overlapping and never going backwards.
pub fn align_words(script: &[String], heard: &[Heard]) -> (Vec<(f64, f64)>, AlignStats) {
    // Script letters and the word each belongs to.
    let mut a: Vec<char> = Vec::new();
    let mut owner: Vec<usize> = Vec::new();
    for (wi, w) in script.iter().enumerate() {
        for c in folded(w) {
            a.push(c);
            owner.push(wi);
        }
    }
    // Heard letters, each timed across its word, and the word each is from.
    let mut b: Vec<char> = Vec::new();
    let mut bt: Vec<(f64, f64)> = Vec::new();
    let mut bowner: Vec<usize> = Vec::new();
    for (hi, (text, start, end)) in heard.iter().enumerate() {
        let f = folded(text);
        let n = f.len().max(1) as f64;
        for (k, c) in f.into_iter().enumerate() {
            let s = start + (end - start) * k as f64 / n;
            b.push(c);
            bt.push((s, start + (end - start) * (k as f64 + 1.0) / n));
            bowner.push(hi);
        }
    }
    let pairs = pair_letters(&a, &b);
    let matched = pairs.iter().filter(|p| p.is_some()).count();
    // Every script letter gets a time: its partner's, else interpolated
    // between the nearest paired letters on each side.
    let known: Vec<(usize, (f64, f64))> = pairs.iter().enumerate().filter_map(|(i, p)| p.map(|j| (i, bt[j]))).collect();
    let fallback_end = heard.last().map(|h| h.2).unwrap_or(0.0);
    let mut times: Vec<(f64, f64)> = vec![(0.0, 0.0); a.len()];
    let mut next = 0usize;
    for i in 0..a.len() {
        while next < known.len() && known[next].0 < i {
            next += 1;
        }
        times[i] = if next < known.len() && known[next].0 == i {
            known[next].1
        } else {
            let left = next.checked_sub(1).map(|k| known[k]);
            let right = known.get(next).copied();
            match (left, right) {
                (Some((li, lt)), Some((ri, rt))) => {
                    let f = (i - li) as f64 / (ri - li) as f64;
                    let t = lt.1 + (rt.0 - lt.1) * f;
                    (t, t)
                }
                (Some((li, lt)), None) => {
                    let per = (fallback_end - lt.1).max(0.0) / (a.len() - li) as f64;
                    let t = lt.1 + per * (i - li) as f64;
                    (t, t + per)
                }
                (None, Some((_, rt))) => (rt.0, rt.0),
                (None, None) => (0.0, 0.0),
            }
        };
    }
    // Word spans: first letter's start to last letter's end.
    let mut spans: Vec<Option<(f64, f64)>> = vec![None; script.len()];
    let mut paired_words = vec![false; script.len()];
    for (i, &w) in owner.iter().enumerate() {
        let t = times[i];
        spans[w] = Some(match spans[w] {
            None => t,
            Some((s, _)) => (s, t.1),
        });
        if pairs[i].is_some() {
            paired_words[w] = true;
        }
    }
    // Words with no letters (a dash, a number sign) sit at their neighbour.
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(script.len());
    let mut last_end = 0.0f64;
    for (wi, span) in spans.iter().enumerate() {
        let (s, e) = span.unwrap_or_else(|| {
            let after = spans[wi + 1..].iter().flatten().next().map(|x| x.0).unwrap_or(last_end);
            (last_end, after.max(last_end))
        });
        let s = s.max(last_end);
        let e = e.max(s + 0.06);
        out.push((s, e));
        last_end = s;
    }
    // A word ends where the next one starts at the latest.
    for wi in 0..out.len().saturating_sub(1) {
        let next_start = out[wi + 1].0;
        if out[wi].1 > next_start {
            out[wi].1 = next_start.max(out[wi].0 + 0.02);
        }
    }
    // What was heard over each script word: the heard words its paired
    // letters came from, or, with none paired, those over its time.
    let mut heard_range: Vec<Option<(usize, usize)>> = vec![None; script.len()];
    let mut paired_letters = vec![0usize; script.len()];
    for (i, &w) in owner.iter().enumerate() {
        if let Some(j) = pairs[i] {
            let h = bowner[j];
            paired_letters[w] += 1;
            heard_range[w] = Some(heard_range[w].map_or((h, h), |(lo, hi)| (lo.min(h), hi.max(h))));
        }
    }
    let words = script
        .iter()
        .enumerate()
        .map(|(w, text)| {
            let range = heard_range[w].or_else(|| {
                let (s, e) = out[w];
                let over: Vec<usize> = heard.iter().enumerate().filter(|(_, h)| h.1 < e && h.2 > s).map(|(i, _)| i).collect();
                Some((*over.first()?, *over.last()?))
            });
            let heard_text = range.map(|(lo, hi)| heard[lo..=hi].iter().map(|h| h.0.trim()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
            let letters = folded(text).len();
            WordHeard {
                agreement: if letters == 0 { 1.0 } else { paired_letters[w] as f64 / letters as f64 },
                distance: edit_distance(&folded(text), &folded(&heard_text)),
                heard: heard_text,
            }
        })
        .collect();
    let stats = AlignStats {
        coverage: if a.is_empty() { 0.0 } else { matched as f64 / a.len() as f64 },
        interpolated_words: script.iter().enumerate().filter(|(i, w)| !folded(w).is_empty() && !paired_words[*i]).count(),
        words,
    };
    (out, stats)
}

/// A word the voice was meant to say and what was heard instead.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// Its index in the script.
    pub index: usize,
    pub written: String,
    /// How the voice was told to say it, where that differs from the spelling.
    pub said: Option<String>,
    pub heard: String,
    pub agreement: f64,
    /// Letters to change between what was said and what was heard.
    pub distance: usize,
}

/// Aligns a script, read with its `say_as` readings, to what was heard:
/// the words' times, the stats, and every word heard otherwise than said.
pub fn check(script: &[String], say_as: &[(String, String)], heard: &[Heard]) -> (Vec<(f64, f64)>, AlignStats, Vec<Difference>) {
    let spoken: Vec<String> = script.iter().map(|w| spoken_form(w, say_as)).collect();
    let (spans, stats) = align_words(&spoken, heard);
    let differences = stats
        .words
        .iter()
        .enumerate()
        .filter(|(_, w)| w.distance > 0)
        .map(|(i, w)| Difference {
            index: i,
            written: script[i].clone(),
            said: (spoken[i] != script[i]).then(|| spoken[i].clone()),
            heard: w.heard.clone(),
            agreement: w.agreement,
            distance: w.distance,
        })
        .collect();
    (spans, stats, differences)
}

/// A difference as JSON: {written, said?, heard, agreement}.
pub fn difference_json(d: &Difference) -> Value {
    let mut o = Value::obj();
    o.set("written", Value::str(&d.written));
    if let Some(said) = &d.said {
        o.set("said", Value::str(said));
    }
    o.set("heard", Value::str(&d.heard));
    o.set("agreement", Value::from_f64((d.agreement * 100.0).round() / 100.0));
    o.set("distance", Value::Int(d.distance as i64));
    o
}

fn edit_distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

/// A script word as the voice was told to say it: `say_as` maps a written
/// form to its reading ("ChatGPT" → "Çet Ci Pi Ti"), matched at the start of
/// the word so suffixes follow ("ChatGPT'yi" → "Çet Ci Pi Ti'yi").
pub fn spoken_form(word: &str, say_as: &[(String, String)]) -> String {
    say_as
        .iter()
        .filter(|(written, _)| word.starts_with(written.as_str()))
        .max_by_key(|(written, _)| written.len())
        .map(|(written, said)| format!("{said}{}", &word[written.len()..]))
        .unwrap_or_else(|| word.to_string())
}

/// Heard words from a Whisper JSON result (`segments[].words[]` with
/// `word`, `start`, `end`, as `whisper --word_timestamps True` writes).
pub fn whisper_words(json: &Value) -> Vec<Heard> {
    let mut out = Vec::new();
    for seg in json.get("segments").and_then(Value::as_array).into_iter().flatten() {
        for w in seg.get("words").and_then(Value::as_array).into_iter().flatten() {
            let num = |k: &str| w.get(k).and_then(|x| x.as_f64().or_else(|| x.as_i64().map(|v| v as f64)));
            if let (Some(text), Some(s), Some(e)) = (w.get("word").and_then(Value::as_str), num("start"), num("end")) {
                out.push((text.trim().to_string(), s, e));
            }
        }
    }
    out
}

/// Runs the local Whisper (`pip install openai-whisper`) on `audio` with word
/// timestamps and returns what it heard. `model` is a Whisper model name
/// (tiny, base, small, medium, large-v3); the language is given so a short
/// clip is not misdetected.
pub fn run_whisper(audio: &Path, language: &str, model: &str) -> Result<Vec<Heard>, String> {
    let out_dir = std::env::temp_dir().join(format!(
        "screenwords-whisper-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
    ));
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("temp dir: {e}"))?;
    let status = std::process::Command::new("whisper")
        .arg(audio)
        .args(["--model", model, "--language", language, "--word_timestamps", "True", "--output_format", "json", "--fp16", "False", "--verbose", "False", "--output_dir"])
        .arg(&out_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output();
    let output = match status {
        Ok(o) => o,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let _ = std::fs::remove_dir_all(&out_dir);
            return Err("the `whisper` command is not installed (pip install openai-whisper), or pass words [{text, start, end}] from another recognizer".into());
        }
        Err(e) => return Err(format!("whisper: {e}")),
    };
    let stem = audio.file_stem().and_then(|s| s.to_str()).unwrap_or("audio");
    let json_path = out_dir.join(format!("{stem}.json"));
    let result = std::fs::read_to_string(&json_path);
    let _ = std::fs::remove_dir_all(&out_dir);
    let text = result.map_err(|_| {
        let err = String::from_utf8_lossy(&output.stderr);
        format!("whisper wrote no result: {}", err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("no output"))
    })?;
    let json = Value::parse(&text).map_err(|e| format!("whisper json: {e}"))?;
    Ok(whisper_words(&json))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn folds_turkish_letters_to_plain_ascii() {
        let f: String = "ÇEŞME ığdır İstanbul Şükrü zekâ".chars().filter_map(fold_char).collect();
        assert_eq!(f, "cesmeigdiristanbulsukruzeka");
    }

    #[test]
    fn the_check_list_names_words_heard_otherwise_but_not_readings_asked_for() {
        // A real Derin Dalış line: the voice was told to say ChatGPT as "Çet
        // Ci Pi Ti" (heard "çetçi piti": as asked), and "gizlemiyor" came back
        // "gizleniyor" — one letter that turns the sentence around.
        let say_as = vec![("ChatGPT".to_string(), "Çet Ci Pi Ti".to_string())];
        let script = words("ChatGPT'yi bilerek gizlemiyor sadece");
        assert_eq!(spoken_form("ChatGPT'yi", &say_as), "Çet Ci Pi Ti'yi");
        assert_eq!(spoken_form("Claude'u", &say_as), "Claude'u");
        let spoken: Vec<String> = script.iter().map(|w| spoken_form(w, &say_as)).collect();
        let heard: Vec<Heard> = [("çetçi", 0.0, 0.4), ("pitiyi", 0.4, 0.8), ("bilerek", 0.9, 1.3), ("gizleniyor", 1.3, 1.9), ("sadece", 2.0, 2.4)]
            .iter()
            .map(|(w, s, e)| (w.to_string(), *s, *e))
            .collect();
        let (_, stats) = align_words(&spoken, &heard);
        let off: Vec<(&str, &str)> = stats.words.iter().zip(&script).filter(|(w, _)| w.distance > 0).map(|(w, s)| (s.as_str(), w.heard.as_str())).collect();
        assert_eq!(off, vec![("gizlemiyor", "gizleniyor")], "{:?}", stats.words);
        assert_eq!(stats.words[2].distance, 1);
    }

    #[test]
    fn aligns_a_real_turkish_narration_despite_misheard_words() {
        // The opening of a real Short (cloned voice, Whisper base): Whisper
        // heard "Çet çipi tiye" for "ChatGPT'ye" (read as "Çet Ci Pi Ti'ye"),
        // "metnik" for "metni", "tokun" for "token".
        let script = words("ChatGPT'ye bir şey sorduğunda aslında ne yapıyor biliyor musun? Sadece tahmin. Hepsi bu. Önce yazdığın metni küçük parçalara bölüyor, bunlara token deniyor.");
        let heard: Vec<Heard> = [
            ("Çet", 0.0, 0.24), ("çipi", 0.24, 0.56), ("tiye", 0.56, 0.82), ("bir", 0.82, 0.9), ("şey", 0.9, 1.12),
            ("sorduğunda", 1.12, 1.6), ("aslında", 1.6, 1.88), ("ne", 1.88, 2.0), ("yapıyor", 2.0, 2.36), ("biliyor", 2.36, 2.7),
            ("musun,", 2.7, 3.0), ("sadece", 3.3, 3.66), ("tahmin", 3.66, 4.04), ("hepsi", 4.3, 4.56), ("bu.", 4.56, 4.74),
            ("Önce", 5.1, 5.36), ("yazdığın", 5.36, 5.8), ("metnik", 5.8, 6.12), ("küçük", 6.12, 6.42), ("parçalara", 6.42, 6.96),
            ("bölüyor,", 6.96, 7.4), ("bunlara", 7.6, 7.96), ("tokun", 7.96, 8.26), ("deniyor.", 8.26, 8.72),
        ]
        .iter()
        .map(|(w, s, e)| (w.to_string(), *s, *e))
        .collect();
        let (spans, stats) = align_words(&script, &heard);
        assert_eq!(spans.len(), script.len());
        let at = |w: &str| spans[script.iter().position(|x| x == w).unwrap()];
        assert!((at("sorduğunda").0 - 1.12).abs() < 0.05, "{:?}", at("sorduğunda"));
        assert!((at("tahmin.").0 - 3.66).abs() < 0.05, "{:?}", at("tahmin."));
        assert!((at("token").0 - 7.96).abs() < 0.12, "misheard 'tokun' still lands on token: {:?}", at("token"));
        assert!((at("metni").0 - 5.8).abs() < 0.05);
        assert!(at("deniyor.").1 <= 8.8);
        for pair in spans.windows(2) {
            assert!(pair[0].0 <= pair[1].0 && pair[0].1 <= pair[1].0 + 1e-9, "words overlap or go back: {pair:?}");
        }
        assert!(stats.coverage > 0.8, "{stats:?}");
    }

    #[test]
    fn split_and_merged_words_still_find_their_times() {
        // "yapay zekâ ne ezberliyor" heard as "yapayız ekâneğiz verliyor".
        let script = words("Kısacası yapay zekâ ne ezberliyor ne de bizim gibi düşünüyor.");
        let heard: Vec<Heard> = [
            ("Kısacası", 10.0, 10.5), ("yapayız", 10.5, 11.0), ("ekâneğiz", 11.0, 11.6), ("verliyor,", 11.6, 12.1),
            ("ne", 12.2, 12.3), ("de", 12.3, 12.4), ("bizim", 12.4, 12.7), ("gibi", 12.7, 12.9), ("düşünüyor.", 12.9, 13.5),
        ]
        .iter()
        .map(|(w, s, e)| (w.to_string(), *s, *e))
        .collect();
        let (spans, _) = align_words(&script, &heard);
        assert!((spans[0].0 - 10.0).abs() < 0.05);
        assert!(spans[1].0 >= 10.4 && spans[1].0 <= 10.6, "yapay {:?}", spans[1]);
        assert!(spans[2].0 > spans[1].0 && spans[2].0 < 11.4, "zekâ {:?}", spans[2]);
        assert!(spans[4].0 > 11.0 && spans[4].0 < 11.9, "ezberliyor {:?}", spans[4]);
        assert!((spans[7].0 - 12.4).abs() < 0.08, "bizim {:?}", spans[7]);
    }

    #[test]
    fn reads_whisper_json() {
        let j = Value::parse(r#"{"segments":[{"words":[{"word":" Merhaba","start":0.1,"end":0.5},{"word":" dünya.","start":0.5,"end":1.0}]}]}"#).unwrap();
        assert_eq!(whisper_words(&j), vec![("Merhaba".to_string(), 0.1, 0.5), ("dünya.".to_string(), 0.5, 1.0)]);
    }

    #[test]
    fn a_long_narration_aligns_in_bounded_memory() {
        // ~15 minutes of speech: 2,000 words, the recognizer one second late
        // throughout. The band keeps the table small; times follow the audio.
        let base = "teknoloji gündemi bugün yapay zekâ ile başlıyor ve devam ediyor";
        let script: Vec<String> = (0..2000).map(|i| base.split(' ').nth(i % 9).unwrap().to_string()).collect();
        let heard: Vec<Heard> = script.iter().enumerate().map(|(i, w)| (w.clone(), 1.0 + i as f64 * 0.45, 1.0 + i as f64 * 0.45 + 0.4)).collect();
        let (spans, stats) = align_words(&script, &heard);
        assert!(stats.coverage > 0.99);
        assert!((spans[1500].0 - (1.0 + 1500.0 * 0.45)).abs() < 0.01);
    }
}
