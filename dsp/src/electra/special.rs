//! Electra X's filter types that are not a low, band, or high pass, each measured from white noise
//! through it at nine cutoffs and five resonances (E:/pypy/electra-work/fl*.py), and found to be:
//!
//! - EQ Peak: an RBJ peaking section of 39.5 r dB at Q 3.7 - 2.1 r, and the whole -13.5 r^2 dB.
//! - EQ Notch: an RBJ peaking section of -25 dB at Q 12 e^(-3.95 r), and the whole +2.3 dB.
//!   Both at EQ_CORNERS by the cutoff.
//! - Phaser: half the sound and half of it through N first-order all passes at PHASER_CORNERS,
//!   N = 2 + 2 ceil(6 r - 1), 2 to 12: notches at the corner times tan((2k + 1) 90 / N degrees).
//! - Comb+ and Comb-: w = x + b w[n - D], y = g (w + w[n - D]), D = 1.13 + 320 (1 - cut)^2
//!   samples, b and g by the resonance (COMB). The two measure alike; Comb- is turned over.
//! - Vocals: 0.595 of the sound with two formants, band passes of gain 3.59 at Q 6.65 and 4.17 at
//!   Q 8.6,
//!   at VOWELS by the cutoff, both raised by 2^(1.22 r).
//!
//! - Aliaser: a sample and hold at 150 times 400 to the cutoff Hz, times the rate over 3 kHz
//!   below it; from the rate of sampling on, the sound passes as it is. The resonance does
//!   nothing.
//! - Ringmod: the sound times a sine at 24.8 times 400 to the cutoff Hz (9.92 kHz at the
//!   top), crossfaded with the sound by the resonance.
//!
//! Each holds to within the noise of the measurement (about 1.2 dB). r is the resonance, 0 to 1.
//!
//! Tested below and in testing/tests/electra.rs.

/// The types here: Electra's index for each and its name.
pub const SPECIAL: &[(usize, &str)] =
    &[(20, "EQ Peak"), (21, "EQ Notch"), (23, "Phaser"), (24, "Comb+"), (25, "Comb-"), (26, "Vocals"), (27, "Aliaser"), (28, "Ringmod")];

/// The place in [`SPECIAL`] of Electra's type `index`, where it is made here.
pub fn special(index: usize) -> Option<usize> {
    SPECIAL.iter().position(|&(i, _)| i == index)
}

/// The EQ types' corner by the cutoff at 0, 1/8, ... 1, in Hz.
const EQ_CORNERS: [f32; 9] = [49.0, 103.0, 228.0, 478.0, 1009.0, 2125.0, 4496.0, 9490.0, 19361.0];
/// The phaser's corner by the cutoff at 0, 1/16, ... 1, in Hz.
const PHASER_CORNERS: [f32; 17] = [
    52.7, 76.2, 117.2, 164.1, 240.2, 345.7, 509.8, 744.1, 1095.7, 1611.3, 2384.8, 3562.5, 5337.9, 8214.8, 12556.6,
    19716.8, 22248.0,
];
/// The combs' feedback and gain by the resonance at 0, 1/4, ... 1.
const COMB: [(f32, f32); 5] = [(0.0, 0.499), (0.344, 0.471), (0.581, 0.396), (0.718, 0.289), (0.760, 0.189)];
/// The vowels' two formants by the cutoff at 0, 1/8, ... 1, in Hz, at no resonance.
const VOWELS: [(f32, f32); 9] = [
    (273.2, 827.8),
    (413.2, 934.2),
    (561.2, 1049.0),
    (660.5, 1173.9),
    (698.7, 1345.0),
    (650.2, 1548.9),
    (548.6, 1784.2),
    (405.4, 2034.7),
    (269.5, 2291.3),
];

/// The longest comb, in samples, with room to read between.
const COMB_LENGTH: usize = 328;

/// A value from a table over 0 to 1, going between in octaves.
fn octaves(table: &[f32], x: f32) -> f32 {
    let steps = (table.len() - 1) as f32;
    let v = x.clamp(0.0, 1.0) * steps;
    let i = (v as usize).min(table.len() - 2);
    let f = v - i as f32;
    libm::exp2f(libm::log2f(table[i]) * (1.0 - f) + libm::log2f(table[i + 1]) * f)
}

/// A biquad's coefficients, normalised: b0 b1 b2 a1 a2.
#[derive(Clone, Copy, Debug, Default)]
struct Coefficients([f32; 5]);

impl Coefficients {
    fn peaking(rate: f32, hertz: f32, q: f32, db: f32) -> Self {
        let a = libm::powf(10.0, db / 40.0);
        let w = core::f32::consts::TAU * hertz.min(0.45 * rate) / rate;
        let alpha = libm::sinf(w) / (2.0 * q.max(0.05));
        let c = libm::cosf(w);
        let a0 = 1.0 + alpha / a;
        Self([(1.0 + alpha * a) / a0, -2.0 * c / a0, (1.0 - alpha * a) / a0, -2.0 * c / a0, (1.0 - alpha / a) / a0])
    }

    /// A band pass whose peak is 1.
    fn band(rate: f32, hertz: f32, q: f32) -> Self {
        let w = core::f32::consts::TAU * hertz.min(0.45 * rate) / rate;
        let alpha = libm::sinf(w) / (2.0 * q);
        let c = libm::cosf(w);
        let a0 = 1.0 + alpha;
        Self([alpha / a0, 0.0, -alpha / a0, -2.0 * c / a0, (1.0 - alpha) / a0])
    }
}

/// A biquad, transposed direct form II.
#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    s1: f32,
    s2: f32,
}

impl Biquad {
    #[inline]
    fn run(&mut self, x: f32, k: &Coefficients) -> f32 {
        let [b0, b1, b2, a1, a2] = k.0;
        let y = b0 * x + self.s1;
        self.s1 = b1 * x - a1 * y + self.s2;
        self.s2 = b2 * x - a2 * y;
        y
    }
}

/// What a type needs at a cutoff and resonance, worked out when they change.
#[derive(Clone, Copy, Debug, Default)]
struct Settings {
    first: Coefficients,
    second: Coefficients,
    level: f32,
    /// The phaser's all-pass coefficient and stages.
    allpass: f32,
    stages: usize,
    /// The comb's length, feedback, and gain.
    length: f32,
    feedback: f32,
    gain: f32,
    /// The aliaser's rate of sampling, and the ring modulator's sine, each a share of the rate.
    step: f32,
}

/// One voice's filter of one of these types.
#[derive(Clone, Debug)]
pub struct Special {
    rate: f32,
    was: (usize, f32, f32),
    settings: Settings,
    a: Biquad,
    b: Biquad,
    allpasses: [f32; 12],
    comb: [f32; COMB_LENGTH],
    at: usize,
    /// The aliaser's or the sine's phase, and the value held.
    phase: f32,
    held: f32,
}

impl Special {
    pub fn new(rate: f64) -> Self {
        Self {
            rate: rate as f32,
            was: (usize::MAX, f32::NAN, f32::NAN),
            settings: Settings::default(),
            a: Biquad::default(),
            b: Biquad::default(),
            allpasses: [0.0; 12],
            comb: [0.0; COMB_LENGTH],
            at: 0,
            phase: 0.0,
            held: 0.0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(f64::from(self.rate));
    }

    fn settle(&mut self, t: usize, cut: f32, r: f32) {
        let rate = self.rate;
        let mut s = Settings { level: 1.0, ..Settings::default() };
        match SPECIAL[t].0 {
            20 => {
                s.first = Coefficients::peaking(rate, octaves(&EQ_CORNERS, cut), 3.7 - 2.1 * r, 39.5 * r);
                s.level = libm::powf(10.0, -13.5 * r * r / 20.0);
            }
            21 => {
                s.first = Coefficients::peaking(rate, octaves(&EQ_CORNERS, cut), 12.0 * libm::expf(-3.95 * r), -25.0);
                s.level = libm::powf(10.0, 2.3 / 20.0);
            }
            23 => {
                let k = libm::tanf(core::f32::consts::PI * octaves(&PHASER_CORNERS, cut).min(0.49 * rate) / rate);
                s.allpass = (k - 1.0) / (k + 1.0);
                s.stages = 2 + 2 * (libm::ceilf(6.0 * r - 1.0).max(0.0) as usize).min(5);
            }
            24 | 25 => {
                s.length = (1.13 + 320.0 * (1.0 - cut) * (1.0 - cut)) * rate / 48000.0;
                let v = r * 4.0;
                let i = (v as usize).min(3);
                let f = v - i as f32;
                s.feedback = COMB[i].0 + (COMB[i + 1].0 - COMB[i].0) * f;
                s.gain = COMB[i].1 + (COMB[i + 1].1 - COMB[i].1) * f;
                if SPECIAL[t].0 == 25 {
                    s.gain = -s.gain;
                }
            }
            27 => {
                let hertz = 150.0 * libm::powf(400.0, cut);
                s.step = hertz / rate;
                s.level = (hertz / 3000.0).min(1.0);
            }
            28 => {
                s.step = 24.8 * libm::powf(400.0, cut) / rate;
                s.gain = 1.0;
                s.level = r;
            }
            _ => {
                let v = cut * 8.0;
                let i = (v as usize).min(7);
                let f = v - i as f32;
                let between = |p: f32, q: f32| libm::exp2f(libm::log2f(p) * (1.0 - f) + libm::log2f(q) * f);
                let lift = libm::exp2f(1.22 * r);
                s.first = Coefficients::band(rate, between(VOWELS[i].0, VOWELS[i + 1].0) * lift, 6.65);
                s.second = Coefficients::band(rate, between(VOWELS[i].1, VOWELS[i + 1].1) * lift, 8.6);
            }
        }
        self.settings = s;
    }

    /// The comb line `back` samples ago, between samples.
    #[inline]
    fn back(&self, back: f32) -> f32 {
        let whole = back as usize;
        let f = back - whole as f32;
        let n = COMB_LENGTH;
        let a = self.comb[(self.at + n - whole.min(n - 2)) % n];
        let b = self.comb[(self.at + n - (whole + 1).min(n - 1)) % n];
        a + (b - a) * f
    }

    /// The next sample of type `t` (its place in [`SPECIAL`]) by the cutoff and resonance controls.
    pub fn next(&mut self, t: usize, x: f32, cut: f32, reso: f32) -> f32 {
        let (cut, reso) = (cut.clamp(0.0, 1.0), reso.clamp(0.0, 1.0));
        if (t, cut, reso) != self.was {
            self.settle(t, cut, reso);
            self.was = (t, cut, reso);
        }
        let s = self.settings;
        let y = match SPECIAL[t].0 {
            20 | 21 => s.level * self.a.run(x, &s.first),
            23 => {
                let mut u = x;
                for state in self.allpasses.iter_mut().take(s.stages) {
                    let y = s.allpass * u + *state;
                    *state = u - s.allpass * y;
                    u = y;
                }
                0.5 * (x + u)
            }
            24 | 25 => {
                let delayed = self.back(s.length);
                let w = x + s.feedback * delayed;
                self.at = (self.at + 1) % COMB_LENGTH;
                self.comb[self.at] = w;
                s.gain * (w + delayed)
            }
            27 => {
                if s.step >= 1.0 {
                    x
                } else {
                    self.phase += s.step;
                    if self.phase >= 1.0 {
                        self.phase -= 1.0;
                        self.held = x;
                    }
                    s.level * self.held
                }
            }
            28 => {
                self.phase += s.step;
                if self.phase >= 1.0 {
                    self.phase -= 1.0;
                }
                let ring = x * s.gain * libm::sinf(core::f32::consts::TAU * self.phase);
                (1.0 - s.level) * x + s.level * ring
            }
            _ => 0.595 * x + 3.59 * self.a.run(x, &s.first) + 4.17 * self.b.run(x, &s.second),
        };
        if y.is_finite() {
            y
        } else {
            self.reset();
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(index: usize, cut: f32, reso: f32, hertz: f32) -> f32 {
        let t = special(index).unwrap();
        let mut f = Special::new(48_000.0);
        let w = core::f32::consts::TAU * hertz / 48_000.0;
        let (mut a, mut b) = (0.0f64, 0.0f64);
        for i in 0..96_000 {
            let x = libm::sinf(w * i as f32);
            let y = f.next(t, x, cut, reso);
            if i >= 48_000 {
                a += f64::from(x * x);
                b += f64::from(y * y);
            }
        }
        (10.0 * (b / a).log10()) as f32
    }

    #[test]
    fn each_is_as_electra_measured() {
        // Electra, from white noise: the EQ peak at cutoff 0.5 lifts 1 kHz 16 dB at half resonance.
        assert!((gain(20, 0.5, 0.5, 1009.0) - 16.2).abs() < 1.0);
        // The notch takes 1 kHz down 22 dB with its +2.3.
        assert!((gain(21, 0.5, 0.5, 1004.0) + 22.7).abs() < 1.5);
        // The phaser's notch at its corner, the sound untouched an octave and more away.
        assert!(gain(23, 0.5, 0.0, 1096.0) < -25.0);
        assert!(gain(23, 0.5, 0.0, 8000.0).abs() < 1.0);
        // The comb's notches at odd multiples of half 591.6 Hz.
        assert!(gain(24, 0.5, 0.0, 295.8) < -20.0);
        assert!(gain(24, 0.5, 0.0, 591.6).abs() < 0.5);
        // The aliaser leaves 880 Hz alone from cutoff 0.9; at 0.375 Electra's 880 Hz and what it
        // folds to come to 6.5 dB under it.
        assert!(gain(27, 0.9, 0.0, 880.0).abs() < 0.1);
        assert!((gain(27, 0.375, 0.0, 880.0) + 6.5).abs() < 1.5);
        // The ring modulator at full: two sidebands each 6 dB under, 3 dB in all.
        assert!((gain(28, 0.0, 1.0, 220.0) + 3.0).abs() < 0.5);
        // The vocal's first formant at the middle, 698.7 Hz, 14.5 dB up (12.5 to 14.7 across
        // Electra's settings, which one shape holds within the noise).
        assert!((gain(26, 0.5, 0.0, 698.7) - 14.5).abs() < 2.5);
    }

    #[test]
    fn they_stay_finite_at_their_ends() {
        for t in 0..SPECIAL.len() {
            let mut f = Special::new(44_100.0);
            for &(cut, reso) in &[(0.0, 1.0), (1.0, 1.0), (0.5, 1.0), (1.0, 0.0), (0.0, 0.0)] {
                for i in 0..20_000 {
                    let x = if i % 100 < 50 { 1.0 } else { -1.0 };
                    let y = f.next(t, x, cut, reso);
                    assert!(y.is_finite() && y.abs() < 1e3, "{} {cut} {reso}: {y}", SPECIAL[t].1);
                }
            }
        }
    }
}
