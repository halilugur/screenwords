//! One verdict on a film before it is rendered and published.
//!
//! `check_film` (the `screenwords check` command) looks at the whole film
//! the way a careful person would, and answers `ok` or not with the reasons:
//!
//! - the picture, a moment every second: what leaves the frame or sits under
//!   a Short's controls, what painted nothing, text over text, footage that
//!   freezes ([`crate::preview`]'s findings, over the whole film);
//! - the sound, measured ([`crate::loudness`]): a voice that is missing or
//!   shorter than its words, words timed where nothing is said, dead air,
//!   music loud under the voice, a level that would clip;
//! - the film itself: a length, captions on a Short.
//!
//! `problems` are things no viewer should see or hear: a film with any is
//! not ok. `warnings` are a judgement to make (a bare frame, a still
//! stretch, an overlap): they do not fail the film. A pipeline with no
//! person in it renders and publishes on `ok` alone.

use crate::json::Value;
use crate::loudness::Pcm;
use crate::project::Project;
use std::path::Path;

/// At most this many moments are looked at, spread over the film.
const MAX_MOMENTS: usize = 240;
/// A word is spoken where the voice is above this level (dBFS, RMS).
const SPOKEN_FLOOR_DB: f64 = -50.0;
/// Music and effects should sit at least this far under the voice.
const MUSIC_UNDER_VOICE_DB: f64 = 8.0;
/// Nothing to hear for this long, inside the film, is dead air.
const DEAD_AIR_S: f64 = 2.0;
/// A Short opens at once: this much silence at its start is too much.
const LATE_START_S: f64 = 1.0;
/// YouTube's limit for a Short.
const SHORT_LIMIT_S: f64 = 180.0;

/// The moments to look at: one a second (fewer in a long film), and one
/// inside every distinct stretch of the timeline.
fn moments(data: &Value, duration: f64) -> Vec<f64> {
    let step = (duration / (MAX_MOMENTS as f64 * 0.75)).max(1.0);
    let mut times: Vec<f64> = (0..).map(|i| 0.5 + i as f64 * step).take_while(|t| *t < duration).collect();
    times.extend(crate::preview::auto_times(data, MAX_MOMENTS / 4));
    times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut kept: Vec<f64> = Vec::new();
    for t in times {
        if kept.last().is_none_or(|last| t - last >= 0.2) {
            kept.push(t);
        }
    }
    kept
}

/// Bare frames, a note for every stretch of them instead of one a second:
/// frames that follow one another with the same things on screen are one
/// finding, from its first moment to its last.
fn bare_stretches(notes: &[String]) -> Vec<String> {
    // A note reads "the frame at 4.5s is mostly empty (18% of it …; on screen: X): advice".
    let parts = |note: &str| -> Option<(f64, String)> {
        let time: f64 = note.strip_prefix("the frame at ")?.split('s').next()?.parse().ok()?;
        Some((time, note.split_once("on screen: ")?.1.to_string()))
    };
    let mut out: Vec<String> = Vec::new();
    let mut run: Option<(f64, f64, String)> = None;
    let close = |run: Option<(f64, f64, String)>, out: &mut Vec<String>| {
        if let Some((from, to, rest)) = run {
            out.push(if to > from { format!("bare: mostly empty from {from}s to {to}s (on screen: {rest}") } else { format!("bare: mostly empty at {from}s (on screen: {rest}") });
        }
    };
    for note in notes {
        match (parts(note), &mut run) {
            (Some((time, rest)), Some((_, to, same))) if *same == rest && time - *to <= 1.6 => *to = time,
            (Some((time, rest)), _) => {
                close(run.take(), &mut out);
                run = Some((time, time, rest));
            }
            (None, _) => out.push(format!("bare: {note}")),
        }
    }
    close(run.take(), &mut out);
    out
}

/// A sound's RMS over `from..to` seconds, all channels together.
fn rms(pcm: &Pcm, from: f64, to: f64) -> f64 {
    let (a, b) = ((from.max(0.0) * pcm.rate as f64) as usize, ((to * pcm.rate as f64) as usize).min(pcm.frames()));
    if b <= a {
        return 0.0;
    }
    let sum: f64 = pcm.channels.iter().map(|c| c[a..b].iter().map(|s| (*s as f64).powi(2)).sum::<f64>()).sum();
    (sum / ((b - a) * pcm.channels.len()) as f64).sqrt()
}

fn pcm_of(sound: &crate::audio::Sound) -> Option<Pcm> {
    crate::audio::decode_wav_channels(&sound.bytes).map(|(channels, rate)| Pcm { channels, rate })
}

/// What the sound says about the film: (problems, warnings, numbers).
fn sound_notes(project: &Project, base: &Path, duration: f64, short: bool) -> (Vec<String>, Vec<String>, Value) {
    let (mut problems, mut warnings, mut numbers) = (Vec::new(), Vec::new(), Value::obj());
    let words: Vec<(String, f64, f64)> = project.words().iter().map(|w| (w.text().to_string(), w.start().seconds(), w.end().seconds())).collect();
    let voice = crate::audio::narration(project, Some(base));
    let track = crate::audio::film_sound(project, Some(base), duration);
    for note in &track.notes {
        problems.push(format!("sound: {note}"));
    }
    let Some(mix) = track.sound else {
        if !words.is_empty() {
            problems.push(format!("the film has {} words to say and no voice: the times are estimates until a voice is in (synthesize_speech or import_audio)", words.len()));
        } else {
            warnings.push("the film is silent".into());
        }
        return (problems, warnings, numbers);
    };
    let round = |v: f64| Value::from_f64((v * 10.0).round() / 10.0);
    if let Some(voice) = voice.as_ref().and_then(pcm_of) {
        let seconds = voice.frames() as f64 / voice.rate as f64;
        numbers.set("voiceSeconds", round(seconds));
        if let Some((text, _, end)) = words.last().filter(|w| w.2 > seconds + 0.3) {
            problems.push(format!("the words run {:.1} s past the voice (\"{text}\" ends at {end:.1} s, the voice at {seconds:.1} s): the words are not timed to this voice (align_transcript)", end - seconds));
        }
        // Words timed where nothing is said: the alignment has slipped.
        let floor = 10f64.powf(SPOKEN_FLOOR_DB / 20.0);
        let timed: Vec<&(String, f64, f64)> = words.iter().filter(|w| w.2 - w.1 >= 0.08 && w.2 <= seconds).collect();
        let unsaid: Vec<&&(String, f64, f64)> = timed.iter().filter(|w| rms(&voice, w.1, w.2) < floor).collect();
        if unsaid.len() >= 3 && unsaid.len() as f64 > timed.len() as f64 * 0.08 {
            let some = unsaid.iter().take(3).map(|w| format!("\"{}\" at {:.1} s", w.0, w.1)).collect::<Vec<_>>().join(", ");
            problems.push(format!("{} of {} words are timed where the voice is silent ({some}…): captions and scenes will not follow the speech (align_transcript)", unsaid.len(), timed.len()));
        }
        // Music under the voice: how far the whole mix stands above the voice while someone speaks.
        if let Some(mix_pcm) = pcm_of(&mix).filter(|m| m.frames() > 0 && !timed.is_empty()) {
            let power = |pcm: &Pcm| -> f64 { timed.iter().map(|w| rms(pcm, w.1, w.2).powi(2) * (w.2 - w.1)).sum::<f64>() };
            let (voice_power, mix_power) = (power(&voice), power(&mix_pcm));
            let has_music = project.tracks().iter().filter(|t| !t.is_muted()).flat_map(|t| t.audio_events().iter()).any(|e| matches!(e.get("role").and_then(Value::as_str), Some("music" | "sfx")));
            if has_music && voice_power > 0.0 && mix_power > voice_power * 1.001 {
                let under = -10.0 * (mix_power / voice_power - 1.0).log10();
                numbers.set("musicUnderVoiceDB", round(under));
                if under < MUSIC_UNDER_VOICE_DB {
                    warnings.push(format!("music and effects sit only {under:.1} dB under the voice while someone speaks (at least {MUSIC_UNDER_VOICE_DB:.0} dB keeps the words clear): lower their gainDB"));
                }
            }
        }
    } else if voice.is_some() {
        warnings.push("the voice is not a 16-bit WAV, so it could not be checked against the words".into());
    } else if !words.is_empty() {
        problems.push(format!("the film has {} words to say and no voice: the times are estimates until a voice is in (synthesize_speech or import_audio)", words.len()));
    }
    if let Some(mix_pcm) = pcm_of(&mix) {
        let measured = crate::loudness::measure(&mix_pcm);
        numbers.set("integratedLUFS", Value::from_f64(measured.lufs));
        numbers.set("truePeakDBTP", Value::from_f64(measured.peak));
        let target = project.settings().lufs();
        match project.settings().export_loudness() {
            // The render brings the sound to the target itself; only a source
            // so quiet that its noise comes up with it is worth a word.
            Some(_) if target - measured.lufs > 24.0 => warnings.push(format!("the sound is very quiet ({} LUFS): bringing it to {target} LUFS raises its noise by {:.0} dB", measured.lufs, target - measured.lufs)),
            Some(_) => {}
            None => {
                if measured.peak > -1.0 {
                    problems.push(format!("the sound peaks at {} dBTP and the project does not level it on export: it will clip on some players (set_project_settings {{normalizeLoudness: true}})", measured.peak));
                }
                if (measured.lufs - target).abs() > 2.0 {
                    warnings.push(format!("the sound is at {} LUFS, {:.1} from the project's {target} LUFS, and is not levelled on export", measured.lufs, (measured.lufs - target).abs()));
                }
            }
        }
        let length = mix_pcm.frames() as f64 / mix_pcm.rate as f64;
        for (start, end) in &measured.silences {
            let until = end.unwrap_or(length);
            if *start <= 0.01 {
                if short && until > LATE_START_S {
                    warnings.push(format!("the first {until:.1} s are silent: a Short opens on its first word"));
                }
            } else if end.is_some() && until - start >= DEAD_AIR_S && until < duration - 0.5 {
                warnings.push(format!("nothing to hear from {start:.1} s to {until:.1} s"));
            }
        }
    }
    (problems, warnings, numbers)
}

/// `check_film`: the whole film looked at and listened to. Returns {ok,
/// problems, warnings, durationSeconds, picture: {moments}, sound: {…}}.
pub fn check(project: &Project, base: &Path) -> Result<Value, String> {
    let data = crate::render::render_data_in(project, Some(base));
    let duration = data.get("duration").and_then(Value::as_f64).unwrap_or(0.0);
    let (width, height) = (project.settings().width().max(1) as f64, project.settings().height().max(1) as f64);
    let short = (height / width - 16.0 / 9.0).abs() < 0.01;
    let (mut problems, mut warnings) = (Vec::new(), Vec::new());
    let mut picture = Value::obj();
    if duration <= 0.0 {
        problems.push("the film has no length: nothing is placed on its timeline".into());
    } else {
        let times = moments(&data, duration);
        let page = base.join(".check-player.html");
        std::fs::write(&page, crate::render::render_html_in(project, Some(base))).map_err(|e| format!("cannot write the player: {e}"))?;
        let report = crate::preview::measure_frames_kept(&page, None, (270.0 / width).clamp(0.1, 0.5), &times, false);
        let _ = std::fs::remove_file(&page);
        let report = report.map_err(|e| format!("the picture could not be looked at: {e}"))?;
        let frames: Vec<Value> = report.get("frames").and_then(Value::as_array).map(|f| f.to_vec()).unwrap_or_default();
        let (found, overlaps) = crate::preview::layout_notes(&frames);
        problems.extend(found);
        problems.extend(crate::preview::figure_notes(&frames, width, height));
        problems.extend(crate::preview::frozen_clip_notes(&data));
        problems.extend(crate::preview::late_clip_notes(&data));
        if short {
            problems.extend(crate::preview::shorts_safe_notes(&frames));
        }
        warnings.extend(overlaps.into_iter().map(|o| format!("overlap: {o}")));
        warnings.extend(bare_stretches(&crate::preview::sparse_notes(&frames)));
        warnings.extend(crate::preview::still_notes(&frames).into_iter().map(|s| format!("still: {s}")));
        picture.set("moments", Value::Int(frames.len() as i64));
    }
    let (sound_problems, sound_warnings, sound) = sound_notes(project, base, duration, short);
    problems.extend(sound_problems);
    warnings.extend(sound_warnings);
    if short {
        if duration > SHORT_LIMIT_S {
            warnings.push(format!("a 9:16 film of {duration:.0} s is over YouTube's {SHORT_LIMIT_S:.0} s for a Short"));
        }
        let captioned = project.tracks().iter().flat_map(|t| t.components().to_vec()).any(|c| matches!(c.get("componentId").and_then(Value::as_str), Some("kineticWords" | "captions" | "subtitleBar")));
        if !captioned && !project.words().is_empty() {
            warnings.push("a Short with speech and no captions: most are watched with the sound off (add_component kineticWords)".into());
        }
    }
    let list = |items: &[String]| Value::Array(items.iter().map(|i| Value::str(i)).collect());
    let mut r = Value::obj();
    r.set("ok", Value::Bool(problems.is_empty()));
    r.set("problems", list(&problems));
    r.set("warnings", list(&warnings));
    r.set("durationSeconds", Value::from_f64((duration * 100.0).round() / 100.0));
    r.set("picture", picture);
    r.set("sound", sound);
    r.set(
        "next",
        Value::str(if problems.is_empty() {
            "No problems: render_video. Warnings are judgements to make, not faults; preview_frames {times} shows any moment named here."
        } else {
            "Fix the problems and check again; preview_frames {times: [...]} shows a moment named here, with every component's measured box."
        }),
    );
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f64, amplitude: f32) -> Vec<f32> {
        (0..(seconds * 48_000.0) as usize).map(|i| amplitude * (i as f32 * 0.05).sin()).collect()
    }

    #[test]
    fn a_long_film_is_looked_at_in_a_bounded_number_of_moments() {
        let data = Value::parse(r#"{"components": [], "duration": 1200}"#).unwrap();
        let times = moments(&data, 1200.0);
        assert!(times.len() <= MAX_MOMENTS && times.len() >= 150, "{} moments", times.len());
        assert!(times.windows(2).all(|w| w[1] - w[0] >= 0.2));
        let short = moments(&Value::parse(r#"{"components": [], "duration": 40}"#).unwrap(), 40.0);
        assert!(short.len() >= 40, "a Short is looked at every second: {}", short.len());
    }

    #[test]
    fn bare_frames_in_a_row_are_one_finding() {
        let note = |t: &str, on: &str| format!("the frame at {t}s is mostly empty (18% of it carries anything; on screen: {on}): put a picture behind it");
        let notes = vec![note("4.5", "htmlOverlay_a"), note("5.5", "htmlOverlay_a"), note("6.5", "htmlOverlay_a"), note("13.5", "htmlOverlay_b"), note("20.5", "htmlOverlay_a")];
        let merged = bare_stretches(&notes);
        assert_eq!(merged.len(), 3, "{merged:?}");
        assert!(merged[0].starts_with("bare: mostly empty from 4.5s to 6.5s (on screen: htmlOverlay_a): put a picture") && merged[1].starts_with("bare: mostly empty at 13.5s"), "{merged:?}");
    }

    #[test]
    fn the_level_of_a_stretch_is_read_from_its_samples() {
        let mut samples = tone(1.0, 0.5);
        samples.extend(vec![0.0; 48_000]);
        let pcm = Pcm { channels: vec![samples], rate: 48_000 };
        assert!((rms(&pcm, 0.0, 1.0) - 0.3535).abs() < 0.01);
        assert_eq!(rms(&pcm, 1.1, 1.9), 0.0);
        assert_eq!(rms(&pcm, 5.0, 6.0), 0.0, "past the end there is nothing");
    }

    #[test]
    fn words_without_a_voice_and_a_film_without_length_are_problems() {
        let dir = crate::chrome::temp_dir("sw-check-").unwrap();
        let empty = crate::server::blank_project("t", true);
        let (problems, _, _) = sound_notes(&empty, &dir, 0.0, true);
        assert!(problems.is_empty(), "a blank project has nothing to say: {problems:?}");
        let mut doc = crate::edits::Document::new(crate::server::blank_project("t", true));
        let said = Value::parse(r#"{"text": "Bir iki üç dört.", "language": "tr"}"#).unwrap();
        doc.apply_edits(None, None, &[crate::edits::EditOp::new("author_transcript", said)]).unwrap();
        let (problems, _, _) = sound_notes(doc.project(), &dir, 3.0, true);
        assert!(problems.iter().any(|p| p.contains("4 words to say and no voice")), "{problems:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
