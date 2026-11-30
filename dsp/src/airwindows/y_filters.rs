//! YLowpass, YBandpass, YHighpass, and YNotch, Airwindows' resonant biquad filters wrapped in a
//! curve that colours their resonance, ported from Surge's copies (libs/airwindows/src/
//! YLowpass.h, YLowpass.cpp, YLowpassProc.cpp, and the same for YBandpass, YHighpass, and YNotch;
//! MIT, Chris Johnson). The four plugins are the same but for their biquad's coefficients (and
//! YNotch's least resonance), so here they are one struct with a [`Kind`], each its own [`Info`].
//!
//! ```text
//! x = x gain 10                                       gain at 0.1 is unity
//! x = fixed low pass at 20 kHz (Butterworth)          ultrasonics out
//! x = 1 - (1 - x)^power   (mirrored below 0, held within -1 to 1)    power = (edge + 0.9)^4
//! x = biquad(x)           cutoff^3 20 kHz (at least 15 Hz), Q = 15 resonance^2 + 0.5571
//! x = 1 - (1 - x)^(1/power)                           the curve undone
//! x = x output, the fixed low pass again, then the mix against the dry
//! ```
//!
//! The curve before the filter and its inverse after it are torridgristle's encode and decode
//! (MIT): at edge 0.1 the power is 1 and they are nothing; above it they squash the sound into
//! the filter and expand it after, so that the resonance distorts and grits as it rings.
//!
//! The biquad's coefficients, its gain and output glide across each call of 4 samples from the
//! last call's values to this one's, as the plugin's do across a buffer: the plugin takes the
//! share by `sampleFrames / inFramesToProcess`, which with Surge's calls of 4 samples is 3/4,
//! 2/4, 1/4, 0 of the way from the old.
//!
//! The kinds' coefficients, with `K = tan(pi f / rate)` and `norm = 1 / (1 + K / Q + K^2)`:
//!
//! ```text
//! low pass    a0 = K^2 norm          a1 = 2 a0          a2 = a0
//! band pass   a0 = K / Q norm        (a1 = 0, left out)  a2 = -a0
//! high pass   a0 = norm              a1 = -2 a0         a2 = a0
//! notch       a0 = (1 + K^2) norm    a1 = 2 (K^2 - 1) norm   a2 = a0      Q from 0.0001
//! b1 = 2 (K^2 - 1) norm,  b2 = (1 - K / Q + K^2) norm
//! ```
//!
//! Every parameter stays as the plugin takes it, 0 to 1 (its display shows them as percentages).
//! Silence is replaced by the random state times 1.18e-17 at the start, and the usual
//! floating-point dither ends the loop, as in the plugins.
//!
//! Tested here (each passes and stops what it should; dry at mix 0) and with every Airwindows
//! kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter, SUB_BLOCK};

/// Which of the four.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Lowpass,
    Bandpass,
    Highpass,
    Notch,
}

const PARAMETERS: &[Parameter] = &[
    Parameter::plain(
        "gain",
        0.1,
        "How hard the sound is driven into the filter: 0 is silent, 0.1 is unchanged, and 1 is ten times louder. This is what makes the edge bite.",
    ),
    Parameter::plain(
        "cutoff",
        0.5,
        "Where the filter's cutoff is, from 0 to 1. Its frequency is 20 kHz times the cube of this value, which is 2.5 kHz at 0.5. It never goes below 15 Hz.",
    ),
    Parameter::plain(
        "resonance",
        0.1,
        "How sharply it rings at the cutoff, from 0 to 1. Its Q is 15 times the square of this value plus about 0.56. For the notch, it is plus 0.0001 instead, so the notch is wide at 0.",
    ),
    Parameter::plain(
        "edge",
        0.1,
        "How much the curve around the filter squashes the sound going in and expands it coming out, from 0 to 1. At 0.1 it does nothing. Above that, the resonance gets gritty and distorts.",
    ),
    Parameter::plain("output", 1.0, "The level after the filter, from 0 (silent) to 1 (unchanged)."),
    Parameter::plain("mix", 1.0, "How much of the filtered sound is in the output, from 0 (dry) to 1 (all filtered)."),
];

pub const YLOWPASS: Info = Info {
    key: "ylowpass",
    name: "YLowpass",
    title: "YLowpass",
    category: "airwindows/filter",
    order: 430,
    about: "Airwindows' YLowpass, ported directly from Surge XT. It's a resonant low pass whose resonance can be made gritty and distorted, by a curve that squashes the sound going into the filter and expands it coming out. It's clean at its default settings. Turn up edge and gain for an aggressive, singing synth filter.",
    parameters: PARAMETERS,
    flush_denormals: false,
    make: |rate| Box::new(YFilter::new(rate, Kind::Lowpass)),
    memory: |_| size_of::<YFilter>(),
};

pub const YBANDPASS: Info = Info {
    key: "ybandpass",
    name: "YBandpass",
    title: "YBandpass",
    category: "airwindows/filter",
    order: 431,
    about: "Airwindows' YBandpass, ported directly from Surge XT. It's a resonant band pass whose resonance can be made gritty and distorted, by a curve that squashes the sound going into the filter and expands it coming out. It picks out a band of the sound, from a soft hump to a ringing, nasal peak.",
    parameters: PARAMETERS,
    flush_denormals: false,
    make: |rate| Box::new(YFilter::new(rate, Kind::Bandpass)),
    memory: |_| size_of::<YFilter>(),
};

pub const YHIGHPASS: Info = Info {
    key: "yhighpass",
    name: "YHighpass",
    title: "YHighpass",
    category: "airwindows/filter",
    order: 432,
    about: "Airwindows' YHighpass, ported directly from Surge XT. It's a resonant high pass whose resonance can be made gritty and distorted, by a curve that squashes the sound going into the filter and expands it coming out. It thins a sound from below, with a ringing edge at the cutoff.",
    parameters: PARAMETERS,
    flush_denormals: false,
    make: |rate| Box::new(YFilter::new(rate, Kind::Highpass)),
    memory: |_| size_of::<YFilter>(),
};

pub const YNOTCH: Info = Info {
    key: "ynotch",
    name: "YNotch",
    title: "YNotch",
    category: "airwindows/filter",
    order: 433,
    about: "Airwindows' YNotch, ported directly from Surge XT. It's a notch that cuts a band out of the sound, from very wide at no resonance to a narrow sliver. It has the same curve around it as the other Y filters, to add grit. Sweep it for a phaser-like hollow sound.",
    parameters: PARAMETERS,
    flush_denormals: false,
    make: |rate| Box::new(YFilter::new(rate, Kind::Notch)),
    memory: |_| size_of::<YFilter>(),
};

// The places in the plugin's `biquad` array.
const FREQ: usize = 0;
const RESO: usize = 1;
const A0: usize = 2;
const A1: usize = 3;
const A2: usize = 4;
const B1: usize = 5;
const B2: usize = 6;
const AA0: usize = 7;
const AA1: usize = 8;
const AA2: usize = 9;
const BA1: usize = 10;
const BA2: usize = 11;
const AB0: usize = 12;
const AB1: usize = 13;
const AB2: usize = 14;
const BB1: usize = 15;
const BB2: usize = 16;
const SL1: usize = 17;
const SR1: usize = 19;
const BIQ_TOTAL: usize = 21;
/// The places in the plugin's `fixA` and `fixB`: freq, reso, a0, a1, a2, b1, b2, then the states.
const FIX_TOTAL: usize = 11;

/// The plugins' state, in their names.
pub struct YFilter {
    kind: Kind,
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    biquad: [f64; BIQ_TOTAL],
    pow_factor_a: f64,
    pow_factor_b: f64,
    in_trim_a: f64,
    in_trim_b: f64,
    out_trim_a: f64,
    out_trim_b: f64,
    fix_a: [f64; FIX_TOTAL],
    fix_b: [f64; FIX_TOTAL],
    fpd_l: u32,
    fpd_r: u32,
    // What `begin` works out for the loop.
    wet: f64,
    in_frames_to_process: i32,
    sample_frames: i32,
}

impl YFilter {
    pub fn new(sample_rate: f64, kind: Kind) -> Self {
        let (fpd_l, fpd_r) = common::seeds();
        Self {
            kind,
            sample_rate,
            a: 0.1,
            b: 0.5,
            c: 0.1,
            d: 0.1,
            e: 1.0,
            f: 1.0,
            biquad: [0.0; BIQ_TOTAL],
            pow_factor_a: 1.0,
            pow_factor_b: 1.0,
            in_trim_a: 0.1,
            in_trim_b: 0.1,
            out_trim_a: 1.0,
            out_trim_b: 1.0,
            fix_a: [0.0; FIX_TOTAL],
            fix_b: [0.0; FIX_TOTAL],
            fpd_l,
            fpd_r,
            wet: 1.0,
            in_frames_to_process: SUB_BLOCK as i32,
            sample_frames: SUB_BLOCK as i32,
        }
    }
}

/// One sample through a biquad whose coefficients are at 2 to 6 of `c` and its states at `s1`
/// and `s1 + 1`.
#[inline(always)]
fn biquad(c: &mut [f64], s1: usize, x: f64) -> f64 {
    let temp = (x * c[2]) + c[s1];
    c[s1] = (x * c[3]) - (temp * c[5]) + c[s1 + 1];
    c[s1 + 1] = (x * c[4]) - (temp * c[6]);
    temp
}

/// The band pass's biquad, which leaves out `x * a1`, a1 being 0.
#[inline(always)]
fn biquad_without_a1(c: &mut [f64], s1: usize, x: f64) -> f64 {
    let temp = (x * c[2]) + c[s1];
    c[s1] = -(temp * c[5]) + c[s1 + 1];
    c[s1 + 1] = (x * c[4]) - (temp * c[6]);
    temp
}

/// torridgristle's encode (with `power`) or decode (with its inverse).
#[inline(always)]
fn curve(mut x: f64, power: f64) -> f64 {
    if x > 1.0 {
        x = 1.0;
    } else if x > 0.0 {
        x = 1.0 - libm::pow(1.0 - x, power);
    }
    if x < -1.0 {
        x = -1.0;
    } else if x < 0.0 {
        x = -1.0 + libm::pow(1.0 + x, power);
    }
    x
}

impl Effect for YFilter {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            5 => self.f = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let rate = self.sample_rate;
        self.in_frames_to_process = SUB_BLOCK as i32;
        self.sample_frames = self.in_frames_to_process;
        self.in_trim_a = self.in_trim_b;
        self.in_trim_b = f64::from(self.a) * 10.0;
        let bq = &mut self.biquad;
        bq[FREQ] = libm::pow(f64::from(self.b), 3.0) * 20000.0;
        if bq[FREQ] < 15.0 {
            bq[FREQ] = 15.0;
        }
        bq[FREQ] /= rate;
        let least = if self.kind == Kind::Notch { 0.0001 } else { 0.5571 };
        bq[RESO] = (libm::pow(f64::from(self.c), 2.0) * 15.0) + least;
        bq[AA0] = bq[AB0];
        if self.kind != Kind::Bandpass {
            bq[AA1] = bq[AB1];
        }
        bq[AA2] = bq[AB2];
        bq[BA1] = bq[BB1];
        bq[BA2] = bq[BB2];
        let k = libm::tan(std::f64::consts::PI * bq[FREQ]);
        let norm = 1.0 / (1.0 + k / bq[RESO] + k * k);
        match self.kind {
            Kind::Lowpass => {
                bq[AB0] = k * k * norm;
                bq[AB1] = 2.0 * bq[AB0];
                bq[AB2] = bq[AB0];
                bq[BB1] = 2.0 * (k * k - 1.0) * norm;
            }
            Kind::Bandpass => {
                bq[AB0] = k / bq[RESO] * norm;
                bq[AB2] = -bq[AB0];
                bq[BB1] = 2.0 * (k * k - 1.0) * norm;
            }
            Kind::Highpass => {
                bq[AB0] = norm;
                bq[AB1] = -2.0 * bq[AB0];
                bq[AB2] = bq[AB0];
                bq[BB1] = 2.0 * (k * k - 1.0) * norm;
            }
            Kind::Notch => {
                bq[AB0] = (1.0 + k * k) * norm;
                bq[AB1] = 2.0 * (k * k - 1.0) * norm;
                bq[AB2] = bq[AB0];
                bq[BB1] = bq[AB1];
            }
        }
        bq[BB2] = (1.0 - k / bq[RESO] + k * k) * norm;
        self.pow_factor_a = self.pow_factor_b;
        self.pow_factor_b = libm::pow(f64::from(self.d) + 0.9, 4.0);
        self.out_trim_a = self.out_trim_b;
        self.out_trim_b = f64::from(self.e);
        self.wet = f64::from(self.f);
        for fix in [&mut self.fix_a, &mut self.fix_b] {
            fix[FREQ] = 20000.0 / rate;
            fix[RESO] = 0.7071;
        }
        let k = libm::tan(std::f64::consts::PI * self.fix_a[FREQ]);
        let norm = 1.0 / (1.0 + k / self.fix_a[RESO] + k * k);
        for fix in [&mut self.fix_a, &mut self.fix_b] {
            fix[A0] = k * k * norm;
            fix[A1] = 2.0 * fix[A0];
            fix[A2] = fix[A0];
            fix[B1] = 2.0 * (k * k - 1.0) * norm;
            fix[B2] = (1.0 - k / fix[RESO] + k * k) * norm;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        if input_l.abs() < 1.18e-23 {
            input_l = f64::from(self.fpd_l) * 1.18e-17;
        }
        if input_r.abs() < 1.18e-23 {
            input_r = f64::from(self.fpd_r) * 1.18e-17;
        }
        let dry_l = input_l;
        let dry_r = input_r;

        self.sample_frames -= 1;
        let temp = f64::from(self.sample_frames) / f64::from(self.in_frames_to_process);
        let bq = &mut self.biquad;
        bq[A0] = (bq[AA0] * temp) + (bq[AB0] * (1.0 - temp));
        if self.kind != Kind::Bandpass {
            bq[A1] = (bq[AA1] * temp) + (bq[AB1] * (1.0 - temp));
        }
        bq[A2] = (bq[AA2] * temp) + (bq[AB2] * (1.0 - temp));
        bq[B1] = (bq[BA1] * temp) + (bq[BB1] * (1.0 - temp));
        bq[B2] = (bq[BA2] * temp) + (bq[BB2] * (1.0 - temp));
        let pow_factor = (self.pow_factor_a * temp) + (self.pow_factor_b * (1.0 - temp));
        let in_trim = (self.in_trim_a * temp) + (self.in_trim_b * (1.0 - temp));
        let out_trim = (self.out_trim_a * temp) + (self.out_trim_b * (1.0 - temp));
        input_l *= in_trim;
        input_r *= in_trim;

        input_l = biquad(&mut self.fix_a, 7, input_l);
        input_r = biquad(&mut self.fix_a, 9, input_r);

        input_l = curve(input_l, pow_factor);
        input_r = curve(input_r, pow_factor);

        if self.kind == Kind::Bandpass {
            input_l = biquad_without_a1(&mut self.biquad, SL1, input_l);
            input_r = biquad_without_a1(&mut self.biquad, SR1, input_r);
        } else {
            input_l = biquad(&mut self.biquad, SL1, input_l);
            input_r = biquad(&mut self.biquad, SR1, input_r);
        }

        input_l = curve(input_l, 1.0 / pow_factor);
        input_r = curve(input_r, 1.0 / pow_factor);

        input_l *= out_trim;
        input_r *= out_trim;

        input_l = biquad(&mut self.fix_b, 7, input_l);
        input_r = biquad(&mut self.fix_b, 9, input_r);

        if self.wet < 1.0 {
            input_l = (input_l * self.wet) + (dry_l * (1.0 - self.wet));
            input_r = (input_r * self.wet) + (dry_r * (1.0 - self.wet));
        }
        input_l = common::stepped_dither(input_l, &mut self.fpd_l);
        input_r = common::stepped_dither(input_r, &mut self.fpd_r);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e, f) = (self.a, self.b, self.c, self.d, self.e, self.f);
        *self = Self::new(self.sample_rate, self.kind);
        (self.a, self.b, self.c, self.d, self.e, self.f) = (a, b, c, d, e, f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level of a sine of `frequency` Hz after the filter, against its level before.
    fn gain(kind: Kind, cutoff: f32, frequency: f64) -> f64 {
        let rate = 48_000.0;
        let mut filter = YFilter::new(rate, kind);
        filter.set(1, cutoff);
        let n = 48_000;
        let mut energy = 0.0;
        for t in 0..n {
            if t % SUB_BLOCK == 0 {
                filter.begin();
            }
            let x = (0.25 * libm::sin(std::f64::consts::TAU * frequency * t as f64 / rate)) as f32;
            let y = filter.sample(x, x)[0];
            if t >= n / 2 {
                energy += f64::from(y) * f64::from(y);
            }
        }
        (energy / (n / 2) as f64).sqrt() / (0.25 / std::f64::consts::SQRT_2)
    }

    #[test]
    fn each_passes_and_stops_what_it_should() {
        // Cutoff 0.5 is 2.5 kHz.
        assert!(gain(Kind::Lowpass, 0.5, 200.0) > 0.9);
        assert!(gain(Kind::Lowpass, 0.5, 15_000.0) < 0.05);
        assert!(gain(Kind::Highpass, 0.5, 15_000.0) > 0.9);
        assert!(gain(Kind::Highpass, 0.5, 200.0) < 0.05);
        assert!(gain(Kind::Bandpass, 0.5, 2_500.0) > 0.4);
        assert!(gain(Kind::Bandpass, 0.5, 100.0) < 0.1);
        assert!(gain(Kind::Bandpass, 0.5, 18_000.0) < 0.1);
        assert!(gain(Kind::Notch, 0.5, 2_500.0) < 0.05);
        assert!(gain(Kind::Notch, 0.5, 20.0) > 0.9);
    }

    #[test]
    fn at_mix_0_it_is_the_sound_itself() {
        for kind in [Kind::Lowpass, Kind::Bandpass, Kind::Highpass, Kind::Notch] {
            let mut filter = YFilter::new(48_000.0, kind);
            filter.set(5, 0.0);
            for t in 0..1000 {
                if t % SUB_BLOCK == 0 {
                    filter.begin();
                }
                let x = 0.5 * libm::sinf(t as f32 * 0.1);
                let [l, r] = filter.sample(x, -x);
                assert!((l - x).abs() < 1e-6 && (r + x).abs() < 1e-6);
            }
        }
    }
}
