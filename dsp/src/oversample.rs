//! Oversampling for a module whose sound depends on it (Rory, 30 September 2026: none unless a
//! player asks, but where an algorithm leans on it, it may have its own): the sound raised to 2,
//! 4, or 8 times the rate by halfband filters, worked on there, and brought back down.
//!
//! Each halfband is Laurent de Soras's polyphase IIR, as Surge XT's HalfRateFilter has it, with
//! Surge's steep coefficients of order 12: 104 dB of rejection, and a transition band of 0.01 of
//! the higher rate. At the lower rate each path is a chain of first-order allpasses,
//!
//! ```text
//! y[n] = c (x[n] - y[n-1]) + x[n-1]
//! ```
//!
//! the even coefficients one path and the odd the other. Going up, both paths take the sample
//! and give the two samples in turn; going down, each takes one of a pair, and the output is half
//! their sum. Being IIR the halfbands are late by a few samples, by a delay that is not the same at
//! every frequency, so it is not declared; which is why a module mixes its dry sound in at the
//! higher rate too, so that dry and wet pass the same filters and do not comb when mixed.

/// Surge's steep coefficients of order 12, interleaved: even ones path 0, odd ones path 1.
const COEFFICIENTS: [f32; 12] = [
    0.036_681_502,
    0.136_547_62,
    0.274_631_76,
    0.423_138_62,
    0.561_098_97,
    0.677_540_05,
    0.769_741_83,
    0.839_889_6,
    0.892_260_8,
    0.931_541_96,
    0.962_094_55,
    0.987_816_37,
];

/// One halfband's state: each allpass's input and output before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Halfband {
    x: [f32; 12],
    y: [f32; 12],
}

impl Halfband {
    #[inline(always)]
    fn paths(&mut self, mut path0: f32, mut path1: f32) -> (f32, f32) {
        for (i, &c) in COEFFICIENTS.iter().enumerate() {
            let s = if i % 2 == 0 { &mut path0 } else { &mut path1 };
            let y = (*s - self.y[i]) * c + self.x[i];
            self.x[i] = *s;
            self.y[i] = y;
            *s = y;
        }
        (path0, path1)
    }

    /// Two samples at twice the rate from one.
    #[inline(always)]
    fn up(&mut self, x: f32) -> [f32; 2] {
        let (a, b) = self.paths(x, x);
        [a, b]
    }

    /// One sample from two at twice the rate, the earlier first.
    #[inline(always)]
    fn down(&mut self, [earlier, later]: [f32; 2]) -> f32 {
        let (a, b) = self.paths(later, earlier);
        0.5 * (a + b)
    }
}

/// How many times the rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Factor {
    One,
    Two,
    Four,
    Eight,
}

impl Factor {
    pub fn times(self) -> usize {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Four => 4,
            Self::Eight => 8,
        }
    }

    /// So many times the rate: 1, 2, 4, or 8; nothing for any other.
    pub fn of_times(times: usize) -> Option<Self> {
        match times {
            1 => Some(Self::One),
            2 => Some(Self::Two),
            4 => Some(Self::Four),
            8 => Some(Self::Eight),
            _ => None,
        }
    }

    /// What is left to do of this oversampling where the sound is already at `done` times the
    /// rate: this over `done`, and one where `done` is as much or more. A module wanting 4 within
    /// a flow at 2 raises by 2 more; wanting 2 there, by nothing, its raising and lowering at one
    /// passing the sound straight through.
    pub fn beyond(self, done: Self) -> Self {
        Self::of_times((self.times() / done.times()).max(1)).expect("a power of two up to 8")
    }

    fn stages(self) -> usize {
        self.times().trailing_zeros() as usize
    }
}

/// One channel's oversampling: up to three halfbands up and three down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Oversampler {
    ups: [Halfband; 3],
    downs: [Halfband; 3],
}

impl Oversampler {
    pub fn new() -> Self {
        Self::default()
    }

    /// One sample at the host's rate: raised by `factor`, each of the samples at the higher rate
    /// made by `work`, and brought back down.
    #[inline]
    pub fn run(&mut self, factor: Factor, x: f32, mut work: impl FnMut(f32) -> f32) -> f32 {
        let stages = factor.stages();
        if stages == 0 {
            return work(x);
        }
        let mut high = [0.0f32; 8];
        high[0] = x;
        let mut count = 1;
        for stage in 0..stages {
            // In the order they came: a halfband remembers.
            let lower = high;
            for k in 0..count {
                let [a, b] = self.ups[stage].up(lower[k]);
                high[2 * k] = a;
                high[2 * k + 1] = b;
            }
            count *= 2;
        }
        for sample in &mut high[..count] {
            *sample = work(*sample);
        }
        for stage in (0..stages).rev() {
            count /= 2;
            for k in 0..count {
                high[k] = self.downs[stage].down([high[2 * k], high[2 * k + 1]]);
            }
        }
        high[0]
    }
}

/// One channel raised alone, for work of several inputs and outputs, each its own: what an
/// [`Oversampler`] does on the way up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Raiser {
    ups: [Halfband; 3],
}

impl Raiser {
    /// One that has heard `value` for ever, where `value` is finite and not -0: every allpass
    /// holds it, and each gives (value - value) c + value, which is `value` to the bit. So while
    /// it hears `value` it gives `value` and stays as it is, and a caller that knows it rests
    /// there may write `value` without running it and have the same bits. One begun so does not
    /// ring its way from nothing to where its input already stands.
    pub fn resting_at(value: f32) -> Self {
        Self { ups: [Halfband { x: [value; 12], y: [value; 12] }; 3] }
    }

    /// The samples at `factor` times the rate made of one, into `high`, which is at least
    /// `factor` long.
    #[inline]
    pub fn raise(&mut self, factor: Factor, x: f32, high: &mut [f32]) {
        let stages = factor.stages();
        high[0] = x;
        let mut count = 1;
        for stage in 0..stages {
            let mut lower = [0.0f32; 8];
            lower[..count].copy_from_slice(&high[..count]);
            for k in 0..count {
                let [a, b] = self.ups[stage].up(lower[k]);
                high[2 * k] = a;
                high[2 * k + 1] = b;
            }
            count *= 2;
        }
    }
}

/// One channel brought back down alone: what an [`Oversampler`] does on the way down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lowerer {
    downs: [Halfband; 3],
}

impl Lowerer {
    /// One sample at the host's rate of `factor` at the higher, from `high`, which they are
    /// worked in.
    #[inline]
    pub fn lower(&mut self, factor: Factor, high: &mut [f32]) -> f32 {
        let mut count = factor.times();
        for stage in (0..factor.stages()).rev() {
            count /= 2;
            for k in 0..count {
                high[k] = self.downs[stage].down([high[2 * k], high[2 * k + 1]]);
            }
        }
        high[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn sine(frequency: f64, rate: f64, n: usize) -> Vec<f32> {
        (0..n).map(|k| (std::f64::consts::TAU * frequency * k as f64 / rate).sin() as f32).collect()
    }

    /// The level in dB of `frequency` in `samples` at `rate`, over their second half.
    fn level(samples: &[f32], frequency: f64, rate: f64) -> f64 {
        let half = &samples[samples.len() / 2..];
        let (mut re, mut im) = (0.0, 0.0);
        for (k, &s) in half.iter().enumerate() {
            let w = std::f64::consts::TAU * frequency * k as f64 / rate;
            re += f64::from(s) * w.cos();
            im += f64::from(s) * w.sin();
        }
        20.0 * (2.0 * (re * re + im * im).sqrt() / half.len() as f64).log10()
    }

    #[test]
    fn beyond_leaves_what_is_not_yet_done() {
        use Factor::*;
        assert_eq!(Two.beyond(One), Two);
        assert_eq!(Two.beyond(Two), One);
        assert_eq!(Two.beyond(Four), One);
        assert_eq!(Four.beyond(Two), Two);
        assert_eq!(Eight.beyond(Two), Four);
        assert_eq!(One.beyond(Eight), One);
        // At one, raising and lowering pass the sound straight through.
        let (mut up, mut down) = (Raiser::default(), Lowerer::default());
        let mut high = [0.0f32; 8];
        for x in [0.25f32, -0.5, 1.0, -0.0] {
            up.raise(One, x, &mut high);
            assert_eq!(high[0].to_bits(), x.to_bits());
            assert_eq!(down.lower(One, &mut high).to_bits(), x.to_bits());
        }
    }

    #[test]
    fn a_raiser_resting_at_a_value_gives_it_to_the_bit_and_stays() {
        for value in [0.0f32, 0.25, -0.731, 1.0e-30, 123_456.79] {
            for factor in [Factor::Two, Factor::Four, Factor::Eight] {
                let mut raiser = Raiser::resting_at(value);
                let mut high = [0.0f32; 8];
                for _ in 0..3 {
                    raiser.raise(factor, value, &mut high);
                    for &sample in &high[..factor.times()] {
                        assert_eq!(sample.to_bits(), value.to_bits(), "{value} at {factor:?}");
                    }
                }
                assert_eq!(raiser, Raiser::resting_at(value));
            }
        }
        assert_eq!(Raiser::resting_at(0.0), Raiser::default());
    }

    #[test]
    fn raised_and_lowered_apart_is_the_oversampler_to_the_bit() {
        let x = sine(3700.0, 48_000.0, 500);
        for factor in [Factor::One, Factor::Two, Factor::Four, Factor::Eight] {
            let mut whole = Oversampler::new();
            let (mut up, mut down) = (Raiser::default(), Lowerer::default());
            let mut high = [0.0f32; 8];
            for &sample in &x {
                let together = whole.run(factor, sample, |s| libm::tanhf(3.0 * s));
                up.raise(factor, sample, &mut high);
                for s in &mut high[..factor.times()] {
                    *s = libm::tanhf(3.0 * *s);
                }
                assert_eq!(down.lower(factor, &mut high).to_bits(), together.to_bits(), "{factor:?}");
            }
        }
    }

    #[test]
    fn up_and_down_again_is_the_sound_in_level_below_20_khz() {
        for factor in [Factor::Two, Factor::Four, Factor::Eight] {
            for frequency in [100.0, 5000.0, 18_000.0] {
                let mut oversampler = Oversampler::new();
                let out: Vec<f32> =
                    sine(frequency, RATE, 48_000).into_iter().map(|x| oversampler.run(factor, x, |s| s)).collect();
                let gain = level(&out, frequency, RATE);
                assert!(gain.abs() < 0.01, "{factor:?} at {frequency} Hz: {gain} dB");
            }
        }
    }

    #[test]
    fn going_up_leaves_no_image_worth_hearing() {
        // A 5 kHz sine raised to 96 kHz: its image at 43 kHz is 100 dB down.
        let mut halfband = Halfband::default();
        let high: Vec<f32> = sine(5000.0, RATE, 48_000).into_iter().flat_map(|x| halfband.up(x)).collect();
        assert!(level(&high, 5000.0, 2.0 * RATE).abs() < 0.01);
        let image = level(&high, 43_000.0, 2.0 * RATE);
        assert!(image < -100.0, "{image} dB");
    }

    #[test]
    fn going_down_keeps_what_would_fold_back_out() {
        // 30 kHz at 96 kHz would fold to 18 kHz at 48: it is 100 dB down.
        let mut halfband = Halfband::default();
        let high = sine(30_000.0, 2.0 * RATE, 96_000);
        let low: Vec<f32> = high.chunks(2).map(|pair| halfband.down([pair[0], pair[1]])).collect();
        let folded = level(&low, 18_000.0, RATE);
        assert!(folded < -100.0, "{folded} dB");
    }
}
