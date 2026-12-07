//! How loud a sound is, and bringing it to a wanted loudness.
//!
//! [`measure`] reads a sound the way broadcast meters do (ITU-R BS.1770-4,
//! EBU R 128): integrated loudness in LUFS over gated 400 ms blocks of the
//! K-weighted signal, and the true peak in dBTP — the highest point of the
//! wave between the samples too, found at four times the sample rate. It
//! also lists the silences. [`level`] is the gain that reaches a target
//! loudness, with a look-ahead limiter only where a peak would pass the
//! ceiling. The MP4 render levels a film's sound with these.

/// Sound as channels of samples (one, or left and right) at one rate.
#[derive(Clone, Debug, PartialEq)]
pub struct Pcm {
    pub channels: Vec<Vec<f32>>,
    pub rate: u32,
}

impl Pcm {
    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    /// Interleaved 16-bit samples, `scale` applied first (0.5 leaves room
    /// for a wave that passes full scale).
    pub fn to_s16(&self, scale: f32) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.frames() * self.channels.len() * 2);
        for i in 0..self.frames() {
            for channel in &self.channels {
                let v = (channel[i] * scale).clamp(-1.0, 1.0);
                out.extend_from_slice(&((v * 32767.0).round() as i16).to_le_bytes());
            }
        }
        out
    }

    /// The inverse of [`Pcm::to_s16`].
    pub fn from_s16(bytes: &[u8], channels: usize, rate: u32, scale: f32) -> Pcm {
        let channels = channels.max(1);
        let mut out = vec![Vec::with_capacity(bytes.len() / (2 * channels)); channels];
        for frame in bytes.chunks_exact(2 * channels) {
            for (c, channel) in out.iter_mut().enumerate() {
                channel.push(i16::from_le_bytes([frame[2 * c], frame[2 * c + 1]]) as f32 / 32767.0 / scale);
            }
        }
        Pcm { channels: out, rate }
    }
}

/// What a sound measures.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    /// Integrated loudness in LUFS; -70 for a sound with nothing above the gate.
    pub lufs: f64,
    /// True peak in dBTP.
    pub peak: f64,
    /// Stretches of 0.8 s or more under -45 dBFS: (start, end) in seconds;
    /// the end is None when the sound ends silent.
    pub silences: Vec<(f64, Option<f64>)>,
}

/// One second-order filter section, direct form II transposed.
#[derive(Clone, Copy)]
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    fn run(&self, samples: impl Iterator<Item = f64>) -> Vec<f64> {
        let (mut z1, mut z2) = (0.0f64, 0.0f64);
        samples
            .map(|x| {
                let y = self.b[0] * x + z1;
                z1 = self.b[1] * x - self.a[0] * y + z2;
                z2 = self.b[2] * x - self.a[1] * y;
                y
            })
            .collect()
    }
}

/// The K-weighting of BS.1770 for any sample rate: a high shelf (the head's
/// acoustic effect) then a high-pass (the ear's low-frequency roll-off).
fn k_weighting(rate: u32) -> [Biquad; 2] {
    let fs = rate as f64;
    let (f0, gain, q) = (1681.974450955533, 3.999843853973347, 0.7071752369554196);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let vh = 10f64.powf(gain / 20.0);
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad { b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0] };
    let (f0, q) = (38.13547087602444, 0.5003270373238773);
    let k = (std::f64::consts::PI * f0 / fs).tan();
    let a0 = 1.0 + k / q + k * k;
    let high = Biquad { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0] };
    [shelf, high]
}

/// Integrated loudness in LUFS: the mean power of the K-weighted channels
/// over 400 ms blocks (75 % overlap), without the blocks under -70 LUFS and
/// then without those more than 10 LU under the rest.
fn integrated(pcm: &Pcm) -> f64 {
    let [shelf, high] = k_weighting(pcm.rate);
    let weighted: Vec<Vec<f64>> = pcm.channels.iter().map(|c| high.run(shelf.run(c.iter().map(|v| *v as f64)).into_iter())).collect();
    let block = (pcm.rate as usize * 2) / 5;
    let step = block / 4;
    let frames = pcm.frames();
    if block == 0 || frames < block {
        return -70.0;
    }
    // Running sums of squares, so each block's power is two reads.
    let mut sums = vec![0.0f64; frames + 1];
    for channel in &weighted {
        let mut total = 0.0;
        for (i, v) in channel.iter().enumerate() {
            total += v * v;
            sums[i + 1] += total;
        }
    }
    let powers: Vec<f64> = (0..=(frames - block) / step).map(|j| (sums[j * step + block] - sums[j * step]) / block as f64).collect();
    let loudness = |power: f64| -0.691 + 10.0 * power.max(1e-12).log10();
    let mean = |list: &[f64]| list.iter().sum::<f64>() / list.len() as f64;
    let heard: Vec<f64> = powers.iter().copied().filter(|p| loudness(*p) > -70.0).collect();
    if heard.is_empty() {
        return -70.0;
    }
    let gate = loudness(mean(&heard)) - 10.0;
    let counted: Vec<f64> = heard.iter().copied().filter(|p| loudness(*p) > gate).collect();
    if counted.is_empty() {
        return -70.0;
    }
    loudness(mean(&counted))
}

/// The four phases of a 4x interpolation filter: a windowed sinc, 12 taps a phase.
fn interpolation_phases() -> [[f64; 12]; 4] {
    let mut phases = [[0.0f64; 12]; 4];
    for (p, phase) in phases.iter_mut().enumerate() {
        let mut sum = 0.0;
        for (t, tap) in phase.iter_mut().enumerate() {
            // The sample this tap reads sits (t - 5) samples from the output
            // point, which is p/4 of a sample past the centre one.
            let x = t as f64 - 5.0 - p as f64 / 4.0;
            let sinc = if x.abs() < 1e-9 { 1.0 } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
            let window = 0.5 + 0.5 * (std::f64::consts::PI * x / 6.0).cos();
            *tap = sinc * if x.abs() < 6.0 { window } else { 0.0 };
            sum += *tap;
        }
        for tap in phase.iter_mut() {
            *tap /= sum;
        }
    }
    phases
}

/// The highest point of the wave, between the samples too (linear, not dB).
fn true_peak(pcm: &Pcm) -> f64 {
    let phases = interpolation_phases();
    let mut peak = 0.0f64;
    for channel in &pcm.channels {
        for (i, s) in channel.iter().enumerate() {
            peak = peak.max(s.abs() as f64);
            // Only where the wave is already near its peak can a point
            // between this sample and the next pass it.
            let next = channel.get(i + 1).map_or(0.0, |n| n.abs());
            if (s.abs().max(next) as f64) < peak * 0.5 {
                continue;
            }
            for phase in &phases[1..] {
                let mut v = 0.0;
                for (t, tap) in phase.iter().enumerate() {
                    let at = i as isize + t as isize - 5;
                    if at >= 0 && (at as usize) < channel.len() {
                        v += channel[at as usize] as f64 * tap;
                    }
                }
                peak = peak.max(v.abs());
            }
        }
    }
    peak
}

/// Stretches of `min_seconds` or more where every channel stays under `floor_db`.
fn silences(pcm: &Pcm, floor_db: f64, min_seconds: f64) -> Vec<(f64, Option<f64>)> {
    let floor = 10f64.powf(floor_db / 20.0) as f32;
    let (rate, frames) = (pcm.rate as f64, pcm.frames());
    let round = |v: f64| (v * 100.0).round() / 100.0;
    let mut out = Vec::new();
    let mut since: Option<usize> = None;
    for i in 0..=frames {
        let quiet = i < frames && pcm.channels.iter().all(|c| c[i].abs() < floor);
        match (quiet, since) {
            (true, None) => since = Some(i),
            (false, Some(from)) => {
                if (i - from) as f64 / rate >= min_seconds {
                    out.push((round(from as f64 / rate), if i < frames { Some(round(i as f64 / rate)) } else { None }));
                }
                since = None;
            }
            _ => {}
        }
    }
    out
}

pub fn measure(pcm: &Pcm) -> Measured {
    let peak = true_peak(pcm);
    Measured { lufs: (integrated(pcm) * 10.0).round() / 10.0, peak: (20.0 * peak.max(1e-6).log10() * 10.0).round() / 10.0, silences: silences(pcm, -45.0, 0.8) }
}

/// `pcm` times `gain_db`, held under `limit_db` by a limiter that sees
/// `attack_ms` ahead: the gain is already down when a peak arrives and comes
/// back over `release_ms`, so nothing is clipped and nothing pumps.
pub fn gain_and_limit(pcm: &Pcm, gain_db: f64, limit_db: Option<f64>, attack_ms: f64, release_ms: f64) -> Pcm {
    let gain = 10f64.powf(gain_db / 20.0) as f32;
    let mut out = Pcm { channels: pcm.channels.iter().map(|c| c.iter().map(|s| s * gain).collect()).collect(), rate: pcm.rate };
    let Some(limit) = limit_db.map(|db| 10f64.powf(db / 20.0) as f32) else { return out };
    let frames = out.frames();
    let ahead = ((attack_ms / 1000.0 * pcm.rate as f64) as usize).max(1);
    // What each sample needs on its own…
    let mut need: Vec<f32> = (0..frames)
        .map(|i| {
            let level = out.channels.iter().fold(0.0f32, |m, c| m.max(c[i].abs()));
            if level > limit { limit / level } else { 1.0 }
        })
        .collect();
    if need.iter().all(|g| *g >= 1.0) {
        return out;
    }
    // …let go slowly after a peak…
    let recover = (-1.0 / (release_ms / 1000.0 * pcm.rate as f64)).exp() as f32;
    let mut held = 1.0f32;
    for g in need.iter_mut() {
        held = (1.0 - (1.0 - held) * recover).min(*g);
        *g = held;
    }
    // …taken `ahead` samples early (the lowest of what is coming)…
    let mut early = vec![1.0f32; frames];
    let mut window: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
    for i in 0..frames + ahead {
        if i < frames {
            while window.back().is_some_and(|b| need[*b] >= need[i]) {
                window.pop_back();
            }
            window.push_back(i);
        }
        if i >= ahead {
            let at = i - ahead;
            while window.front().is_some_and(|f| *f < at) {
                window.pop_front();
            }
            early[at] = window.front().map_or(1.0, |f| need[*f]);
        }
    }
    // …and reached smoothly: the mean of the last `ahead` values never
    // overshoots the lowest of them.
    let mut sum = 0.0f64;
    let mut smooth = vec![1.0f32; frames];
    for i in 0..frames {
        sum += early[i] as f64;
        if i >= ahead {
            sum -= early[i - ahead] as f64;
        }
        let count = (i + 1).min(ahead) as f64;
        smooth[i] = ((sum / count) as f32).min(early[i]);
    }
    for channel in out.channels.iter_mut() {
        for (s, g) in channel.iter_mut().zip(&smooth) {
            *s *= g;
        }
    }
    out
}

/// A sound brought to a loudness, and what it took.
pub struct Levelled {
    pub pcm: Pcm,
    pub gain_db: f64,
    /// The limiter's ceiling in dBFS.
    pub limit_db: f64,
}

/// `pcm` at `loudness` LUFS with its true peak under `ceiling` dBTP: a plain
/// gain, with a limiter only when a peak would pass the ceiling. The limiter
/// works on samples, so the result is measured again (three tries at most):
/// what the limiter took off the loudness is put back, and a peak still too
/// high lowers the limit.
pub fn level(pcm: &Pcm, loudness: f64, ceiling: f64) -> Levelled {
    let before = measure(pcm);
    let mut out = pcm.clone();
    // Nothing above the gate: there is no loudness to bring anywhere, and
    // the gain that "reaches" the target would only raise the noise floor.
    if before.lufs <= -70.0 {
        return Levelled { pcm: out, gain_db: 0.0, limit_db: ceiling };
    }
    let (mut gain, mut limit) = (loudness - before.lufs, ceiling - 0.3);
    for _ in 0..3 {
        out = gain_and_limit(pcm, gain, (before.peak + gain > ceiling).then_some(limit), 3.0, 60.0);
        let after = measure(&out);
        let (quiet, over) = (loudness - after.lufs, after.peak - ceiling);
        if quiet.abs() <= 0.3 && over <= 0.0 {
            break;
        }
        gain += quiet;
        if over > 0.0 {
            limit -= over + 0.1;
        }
    }
    Levelled { pcm: out, gain_db: gain, limit_db: limit }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f64, amplitude: f64, seconds: f64, rate: u32) -> Vec<f32> {
        (0..(seconds * rate as f64) as usize).map(|i| (amplitude * (std::f64::consts::TAU * hz * i as f64 / rate as f64).sin()) as f32).collect()
    }

    #[test]
    fn a_full_scale_1_khz_tone_reads_as_the_standard_says() {
        // BS.1770: a 0 dBFS 997 Hz sine in one channel is -3.01 LKFS; in
        // both channels of a stereo sound, 3 dB more.
        for rate in [48_000, 44_100, 24_000] {
            let tone = sine(997.0, 1.0, 5.0, rate);
            let mono = measure(&Pcm { channels: vec![tone.clone()], rate });
            assert!((mono.lufs - -3.0).abs() <= 0.1, "{rate} Hz mono: {}", mono.lufs);
            let stereo = measure(&Pcm { channels: vec![tone.clone(), tone], rate });
            assert!((stereo.lufs - 0.0).abs() <= 0.1, "{rate} Hz stereo: {}", stereo.lufs);
            assert!(mono.peak.abs() <= 0.1, "{rate} Hz peak: {}", mono.peak);
        }
        // 20 dB quieter reads 20 LU lower.
        assert!((measure(&Pcm { channels: vec![sine(997.0, 0.1, 5.0, 48_000)], rate: 48_000 }).lufs - -23.0).abs() <= 0.1);
    }

    #[test]
    fn quiet_stretches_do_not_pull_the_loudness_down() {
        // The gate: speech with long pauses is as loud as the speech itself.
        let mut sound = sine(997.0, 0.1, 4.0, 48_000);
        sound.extend(vec![0.0f32; 48_000 * 6]);
        sound.extend(sine(997.0, 0.1, 4.0, 48_000));
        let m = measure(&Pcm { channels: vec![sound], rate: 48_000 });
        assert!((m.lufs - -23.0).abs() <= 0.2, "{}", m.lufs);
        assert_eq!(m.silences, vec![(4.0, Some(10.0))]);
        assert_eq!(measure(&Pcm { channels: vec![vec![0.0; 48_000]], rate: 48_000 }).lufs, -70.0);
    }

    #[test]
    fn the_true_peak_is_found_between_the_samples() {
        // A sine at a quarter of the rate, sampled 45 degrees off its peaks:
        // every sample is 0.707 of the wave's real height.
        let rate = 48_000;
        let wave: Vec<f32> = (0..rate).map(|i| (std::f64::consts::TAU * (i as f64 / 4.0 + 0.125)).sin() as f32).collect();
        let highest = wave.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((highest - 0.7071).abs() < 0.001);
        let m = measure(&Pcm { channels: vec![wave], rate: rate as u32 });
        assert!(m.peak > -0.3 && m.peak < 0.2, "{} dBTP for a wave of height 1", m.peak);
    }

    #[test]
    fn levelling_reaches_the_loudness_under_the_ceiling() {
        // A quiet voice-like sound with one sharp peak: the gain that makes
        // it -14 LUFS would put the peak far over the ceiling.
        let rate = 48_000;
        let mut sound: Vec<f32> = sine(220.0, 0.05, 6.0, rate).iter().zip(sine(1800.0, 0.02, 6.0, rate)).map(|(a, b)| a + b).collect();
        for (i, s) in sound.iter_mut().enumerate().skip(rate as usize * 3).take(200) {
            *s += 0.6 * (std::f32::consts::PI * (i % 200) as f32 / 200.0).sin();
        }
        let pcm = Pcm { channels: vec![sound], rate };
        let levelled = level(&pcm, -14.0, -1.5);
        let after = measure(&levelled.pcm);
        assert!((after.lufs - -14.0).abs() <= 0.4, "loudness {}", after.lufs);
        assert!(after.peak <= -1.5, "peak {}", after.peak);
        assert!(levelled.gain_db > 5.0, "gain {}", levelled.gain_db);
        // The limiter does not touch what is far from the peak.
        let untouched = levelled.pcm.channels[0][rate as usize] / pcm.channels[0][rate as usize];
        assert!((20.0 * (untouched as f64).log10() - levelled.gain_db).abs() < 0.01);
        // A film with nothing to hear is left alone: no gain turns its hiss into sound.
        let hiss = Pcm { channels: vec![(0..rate as usize * 2).map(|i| if i % 2 == 0 { 0.00002 } else { -0.00002 }).collect()], rate };
        let left = level(&hiss, -14.0, -1.5);
        assert_eq!((left.gain_db, &left.pcm), (0.0, &hiss));
        // A sound that fits needs no limiter: it is the same wave, louder.
        let calm = Pcm { channels: vec![sine(440.0, 0.05, 3.0, rate)], rate };
        let up = level(&calm, -20.0, -1.0);
        let ratio = up.pcm.channels[0][1000] / calm.channels[0][1000];
        assert!(up.pcm.channels[0].iter().zip(&calm.channels[0]).all(|(a, b)| (a - b * ratio).abs() < 1e-4));
    }

    #[test]
    fn samples_survive_the_trip_to_16_bit_and_back() {
        let pcm = Pcm { channels: vec![vec![0.0, 0.5, -0.5, 1.2], vec![0.25, -0.25, 0.0, -1.4]], rate: 48_000 };
        let back = Pcm::from_s16(&pcm.to_s16(0.5), 2, 48_000, 0.5);
        for (a, b) in pcm.channels.iter().flatten().zip(back.channels.iter().flatten()) {
            assert!((a - b).abs() < 0.0002, "{a} came back as {b}");
        }
    }
}
