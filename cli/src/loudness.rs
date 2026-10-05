//! Loudness as ITU-R BS.1770-4 and EBU R128 have it: K-weighted, gated integrated loudness in
//! LUFS, the most momentary (400 ms) and short-term (3 s), the loudness range by EBU Tech
//! 3342, and the true peak, four times oversampled, in dBTP.

use serde::Serialize;

#[derive(Serialize, Debug, Clone, Copy, PartialEq)]
pub struct Loudness {
    /// Integrated, gated at -70 LUFS and then 10 LU under the loudness of what passed; none
    /// where nothing passes, as for silence.
    pub integrated: Option<f64>,
    /// The loudest 400 ms and 3 s windows, every 100 ms; none where the sound is shorter.
    pub momentary_max: Option<f64>,
    pub short_term_max: Option<f64>,
    /// The loudness range in LU: the 10th to the 95th percentile of the short-term loudness,
    /// gated at -70 LUFS and 20 LU under; none for a sound under 3 s or too few windows.
    pub range: Option<f64>,
    /// The true peak of either channel, in dBTP.
    pub true_peak: f64,
}

/// A second-order filter, as BS.1770 gives its two stages.
struct Biquad {
    b: [f64; 3],
    a: [f64; 2],
}

impl Biquad {
    fn run(&self, samples: &[f64]) -> Vec<f64> {
        let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
        samples
            .iter()
            .map(|&x| {
                let y = self.b[0] * x + self.b[1] * x1 + self.b[2] * x2 - self.a[0] * y1 - self.a[1] * y2;
                (x2, x1, y2, y1) = (x1, x, y1, y);
                y
            })
            .collect()
    }
}

/// The two stages of the K-weighting at any rate, from their analogue prototypes by the
/// bilinear transform, as libebur128 derives them: they are BS.1770's own at 48 kHz.
fn k_weighting(rate: f64) -> [Biquad; 2] {
    // The head's high shelf, about 4 dB above 1.5 kHz.
    let (f0, gain, q) = (1681.974_450_955_533, 3.999_843_853_973_347, 0.707_175_236_955_419_6);
    let k = (std::f64::consts::PI * f0 / rate).tan();
    let vh = 10f64.powf(gain / 20.0);
    let vb = vh.powf(0.499_666_774_154_541_6);
    let a0 = 1.0 + k / q + k * k;
    let shelf = Biquad {
        b: [(vh + vb * k / q + k * k) / a0, 2.0 * (k * k - vh) / a0, (vh - vb * k / q + k * k) / a0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    };
    // The high pass at 38 Hz.
    let (f0, q) = (38.135_470_876_024_44, 0.500_327_037_323_877_3);
    let k = (std::f64::consts::PI * f0 / rate).tan();
    let a0 = 1.0 + k / q + k * k;
    let high_pass = Biquad {
        b: [1.0, -2.0, 1.0],
        a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0],
    };
    [shelf, high_pass]
}

fn lufs(power: f64) -> f64 {
    -0.691 + 10.0 * power.max(1e-30).log10()
}

/// The power of each window of `length` samples every `step`, the two channels' mean squares
/// summed, from the running sums of their squares.
fn windows(sums: &[f64], length: usize, step: usize) -> Vec<f64> {
    let n = sums.len() - 1;
    let mut out = Vec::new();
    let mut at = 0;
    while at + length <= n {
        out.push((sums[at + length] - sums[at]) / length as f64);
        at += step;
    }
    out
}

/// Gated as BS.1770 gates: at -70 LUFS, then `relative` LU under the loudness of what passed;
/// the powers that pass both.
fn gated(powers: &[f64], relative: f64) -> Vec<f64> {
    let loud: Vec<f64> = powers.iter().copied().filter(|&p| lufs(p) > -70.0).collect();
    if loud.is_empty() {
        return loud;
    }
    let threshold = lufs(loud.iter().sum::<f64>() / loud.len() as f64) - relative;
    loud.into_iter().filter(|&p| lufs(p) > threshold).collect()
}

/// The true peak of a channel: its samples four times oversampled by a windowed sinc of 64
/// taps, 16 a phase, as BS.1770's Annex 2 asks for at least, in dBTP.
fn true_peak(samples: &[f64]) -> f64 {
    const FACTOR: usize = 4;
    const TAPS: usize = 64;
    let taps: Vec<f64> = (0..TAPS)
        .map(|n| {
            let t = (n as f64 - (TAPS - 1) as f64 / 2.0) / FACTOR as f64;
            let sinc = if t.abs() < 1e-12 { 1.0 } else { (std::f64::consts::PI * t).sin() / (std::f64::consts::PI * t) };
            let x = std::f64::consts::TAU * n as f64 / (TAPS - 1) as f64;
            sinc * (0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos())
        })
        .collect();
    let mut most = samples.iter().fold(0.0f64, |m, s| m.max(s.abs()));
    let per = TAPS / FACTOR;
    for m in 0..samples.len() + per {
        for phase in 0..FACTOR {
            let mut y = 0.0;
            for k in 0..per {
                if let Some(&x) = m.checked_sub(k).and_then(|i| samples.get(i)) {
                    y += x * taps[k * FACTOR + phase];
                }
            }
            most = most.max(y.abs());
        }
    }
    20.0 * most.max(1e-30).log10()
}

/// The loudness of two channels at a rate.
pub fn loudness(left: &[f32], right: &[f32], rate: u32) -> Loudness {
    let rate_f = f64::from(rate);
    let clean = |s: &[f32]| s.iter().map(|&x| if x.is_finite() { f64::from(x) } else { 0.0 }).collect::<Vec<f64>>();
    let (left, right) = (clean(left), clean(right));
    let [shelf, high_pass] = k_weighting(rate_f);
    let weighted = |s: &[f64]| high_pass.run(&shelf.run(s));
    let (kl, kr) = (weighted(&left), weighted(&right));
    let sums: Vec<f64> = std::iter::once(0.0)
        .chain(kl.iter().zip(&kr).scan(0.0, |s, (l, r)| {
            *s += l * l + r * r;
            Some(*s)
        }))
        .collect();
    let step = (0.1 * rate_f).round() as usize;
    let block = (0.4 * rate_f).round() as usize;
    let short = (3.0 * rate_f).round() as usize;
    let mut momentary = windows(&sums, block, step);
    // A sound shorter than a block is one block of itself, as a meter would show it once.
    if momentary.is_empty() && kl.len() > 0 {
        momentary.push(sums[kl.len()] / kl.len() as f64);
    }
    let passed = gated(&momentary, 10.0);
    let integrated = (!passed.is_empty()).then(|| lufs(passed.iter().sum::<f64>() / passed.len() as f64));
    let short_term = windows(&sums, short, step);
    let most = |powers: &[f64]| powers.iter().copied().reduce(f64::max).map(lufs);
    let range = {
        let mut kept: Vec<f64> = gated(&short_term, 20.0).into_iter().map(lufs).collect();
        kept.sort_by(f64::total_cmp);
        (kept.len() >= 2).then(|| {
            let at = |share: f64| kept[((kept.len() - 1) as f64 * share).round() as usize];
            at(0.95) - at(0.10)
        })
    };
    Loudness {
        integrated,
        momentary_max: most(&windows(&sums, block, step)),
        short_term_max: most(&short_term),
        range,
        true_peak: true_peak(&left).max(true_peak(&right)),
    }
}

/// The loudness said in a line, as a meter shows it.
pub fn line(l: &Loudness) -> String {
    let lu = |v: Option<f64>, unit: &str| v.map_or("none".into(), |v| format!("{v:.1} {unit}"));
    format!(
        "loudness: {} integrated; momentary at most {}, short-term at most {}; range {}; true peak {:.1} dBTP",
        lu(l.integrated, "LUFS"),
        lu(l.momentary_max, "LUFS"),
        lu(l.short_term_max, "LUFS"),
        lu(l.range, "LU"),
        l.true_peak
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// A stereo sine of `hertz` at `db` from full scale for `seconds` at `rate`.
    fn sine(hertz: f64, db: f64, seconds: f64, rate: u32) -> Vec<f32> {
        let a = 10f64.powf(db / 20.0);
        (0..(seconds * f64::from(rate)) as usize)
            .map(|i| (a * (TAU * hertz * i as f64 / f64::from(rate)).sin()) as f32)
            .collect()
    }

    #[test]
    fn a_sine_at_minus_23_dbfs_is_minus_23_lufs() {
        // EBU Tech 3341's first case, at both rates.
        for rate in [48_000, 44_100] {
            let s = sine(1000.0, -23.0, 20.0, rate);
            let l = loudness(&s, &s, rate);
            assert!((l.integrated.unwrap() + 23.0).abs() < 0.1, "{rate}: {l:?}");
            assert!((l.momentary_max.unwrap() + 23.0).abs() < 0.1, "{rate}: {l:?}");
            assert!((l.short_term_max.unwrap() + 23.0).abs() < 0.1, "{rate}: {l:?}");
        }
    }

    #[test]
    fn the_gate_leaves_out_what_is_quiet() {
        // Tech 3341's third: -36 dBFS for 10 s, -23 for 60, -36 for 10, read as -23: the first
        // pass is -24.2, so the relative gate at -34.2 leaves the -36 out. (With only 10 s at -23
        // the gate is at -37.4, and the -36 rightly counts.)
        let rate = 48_000;
        let s: Vec<f32> = [(-36.0, 10.0), (-23.0, 60.0), (-36.0, 10.0)]
            .iter()
            .flat_map(|&(db, seconds)| sine(1000.0, db, seconds, rate))
            .collect();
        let l = loudness(&s, &s, rate);
        assert!((l.integrated.unwrap() + 23.0).abs() < 0.1, "{l:?}");
        // And silence is none.
        let quiet = vec![0.0f32; 48_000];
        assert_eq!(loudness(&quiet, &quiet, rate).integrated, None);
    }

    #[test]
    fn the_range_is_between_two_levels() {
        // Tech 3342's first case: 20 s at -20 dBFS and 20 s at -30, a range of 10 LU.
        let rate = 48_000;
        let s: Vec<f32> = [-20.0, -30.0].iter().flat_map(|&db| sine(1000.0, db, 20.0, rate)).collect();
        let l = loudness(&s, &s, rate);
        assert!((l.range.unwrap() - 10.0).abs() < 1.0, "{l:?}");
    }

    #[test]
    fn the_true_peak_is_between_the_samples() {
        // A quarter of the rate, a quarter turned: every sample is at 0.707 of the peak, which
        // is full scale, so the sample peak is -3 dB and the true peak 0.
        let rate = 48_000;
        let s: Vec<f32> = (0..rate as usize)
            .map(|i| (TAU * 0.25 * i as f64 + TAU / 8.0).sin() as f32)
            .collect();
        let l = loudness(&s, &s, rate);
        let sample_peak = s.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((20.0 * f64::from(sample_peak).log10() + 3.01).abs() < 0.05);
        assert!(l.true_peak.abs() < 0.3, "{l:?}");
    }

    #[test]
    fn the_low_end_counts_less() {
        // K-weighting: 30 Hz far quieter than 1 kHz at one level, 4 kHz about 4 dB louder.
        let rate = 48_000;
        let at = |hertz: f64| {
            let s = sine(hertz, -23.0, 5.0, rate);
            loudness(&s, &s, rate).integrated.unwrap()
        };
        assert!(at(30.0) < at(1000.0) - 5.0);
        assert!((at(4000.0) - at(1000.0) - 3.6).abs() < 0.6, "{} {}", at(4000.0), at(1000.0));
    }
}
