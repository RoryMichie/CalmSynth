//! ZLowpass, ZBandpass, ZHighpass, and ZNotch, Airwindows' filters modelled on a hardware synth
//! filter's clipping stages and op-amp, ported from Surge's copies of their second versions
//! (libs/airwindows/src/ZLowpass2.h, ZLowpass2.cpp, ZLowpass2Proc.cpp, and the same for
//! ZBandpass2, ZHighpass2, and ZNotch2; MIT, Chris Johnson). The four plugins are the same but
//! for their cutoff's range, Q, and biquad coefficients, and ZHighpass leaving out the division
//! by `clipFactor`, so here they are one struct with a [`Kind`], each its own [`Info`].
//!
//! ```text
//! x = x (10 input)^4, held within -1 to 1, times trim     input at 0.1 is unity
//! up to four biquads in a row, each fed x / clipFactor and its output held within -1 to 1:
//!     stages = 4 poles^2; the first always, and the second to fourth each faded in as
//!     stages passes 1, 2, 3; below 1 the whole is faded against the dry at the end
//! x = x / clipFactor; less a very slow one-pole low pass (a DC blocker, 0.00069 at 44.1 kHz)
//! x = fixed low pass at 15.5 kHz (Q 0.935); held within -1 to 1; x - 0.1768 x^5;
//! the fixed low pass again; times output 10
//! ```
//!
//! | kind     | frequency (share of the rate)        | Q      | clipFactor            |
//! |----------|--------------------------------------|--------|-----------------------|
//! | low pass | cutoff^3 18930 Hz / rate + 0.00162   | 0.7071 | 1.212 - (1 - c) 0.496 |
//! | band     | cutoff^4 14300 Hz / rate + 0.00079   | 0.314  | 1 - (1 - c) 0.304     |
//! | high     | cutoff^4 9500 Hz / rate + 0.00076    | 1      | none                  |
//! | notch    | cutoff^3 4700 Hz / rate + 0.0009963  | 0.618… | 0.91 - (1 - c) 0.15   |
//!
//! with `trim = 0.1 + 3.712 f`, `f` the frequency as a share of the rate. The biquads'
//! coefficients are the textbook ones of each kind (`K = tan(pi f)`), as in the Y filters; the
//! band pass keeps its `a1` of 0 in the sum here. The coefficients, input, output, and poles
//! glide across each call of 4 samples from the last call's values to this one's, as the plugin's
//! do across a buffer: with Surge's calls of 4 samples, 3/4, 2/4, 1/4, 0 of the way from the old.
//!
//! Every parameter stays as the plugin takes it, 0 to 1 (its display shows them as percentages).
//! Silence is replaced by the random state times 1.18e-17 at the start, and the usual
//! floating-point dither ends the loop, as in the plugins.
//!
//! Tested here (each passes and stops what it should; the poles fade in) and with every
//! Airwindows kind in testing/tests/airwindows.rs.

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
        "input",
        0.1,
        "How hard the sound is driven into the filter's clipping stages: 0 is silent, 0.1 is unchanged, and 1 is ten thousand times louder. The gain rises with the fourth power of this value.",
    ),
    Parameter::plain(
        "cutoff",
        0.5,
        "Where the filter's cutoff is, from 0 to 1. It rises with the cube of this value for the low pass and notch, or the fourth power for the band pass and high pass, from a few tens of Hz to the top of its range.",
    ),
    Parameter::plain(
        "output",
        1.0,
        "The level after the filter, from 0 (silent) to 1 (ten times). At its default of 1 it makes up for the level the stages remove.",
    ),
    Parameter::plain(
        "poles",
        0.5,
        "How many biquad stages are in the chain. At 0 the filter is faded out to dry, at 0.5 there is one stage, and at 1 there are four. Each stage fades in as this rises, with the square of this value.",
    ),
];

pub const ZLOWPASS: Info = Info {
    key: "zlowpass",
    name: "ZLowpass",
    title: "ZLowpass",
    category: "airwindows/filter",
    order: 434,
    about: "Airwindows' ZLowpass, ported directly from Surge XT. It's a low pass with up to four clipping stages and an op-amp's colour, modelled on the filters of a classic hardware synth. When driven, it saturates warmly and gets thick. Poles sets how steep it is.",
    parameters: PARAMETERS,
    flush_denormals: false,
    make: |rate| Box::new(ZFilter::new(rate, Kind::Lowpass)),
    memory: |_| size_of::<ZFilter>(),
};

pub const ZBANDPASS: Info = Info {
    key: "zbandpass",
    name: "ZBandpass",
    title: "ZBandpass",
    category: "airwindows/filter",
    order: 435,
    about: "Airwindows' ZBandpass, ported directly from Surge XT. It's a band pass with up to four clipping stages and an op-amp's colour, modelled on the filters of a classic hardware synth. It picks out a band of the sound, which narrows as poles rises, and it saturates when driven.",
    parameters: PARAMETERS,
    flush_denormals: false,
    make: |rate| Box::new(ZFilter::new(rate, Kind::Bandpass)),
    memory: |_| size_of::<ZFilter>(),
};

pub const ZHIGHPASS: Info = Info {
    key: "zhighpass",
    name: "ZHighpass",
    title: "ZHighpass",
    category: "airwindows/filter",
    order: 436,
    about: "Airwindows' ZHighpass, ported directly from Surge XT. It's a high pass with up to four clipping stages and an op-amp's colour, modelled on the filters of a classic hardware synth. It thins a sound from below, more steeply as poles rises, and it saturates when driven.",
    parameters: PARAMETERS,
    flush_denormals: false,
    make: |rate| Box::new(ZFilter::new(rate, Kind::Highpass)),
    memory: |_| size_of::<ZFilter>(),
};

pub const ZNOTCH: Info = Info {
    key: "znotch",
    name: "ZNotch",
    title: "ZNotch",
    category: "airwindows/filter",
    order: 437,
    about: "Airwindows' ZNotch, ported directly from Surge XT. It's a notch with up to four clipping stages and an op-amp's colour, modelled on the filters of a classic hardware synth. It cuts a band out of the sound, deeper and wider as poles rises. Sweep it for a hollow, phaser-like tone.",
    parameters: PARAMETERS,
    flush_denormals: false,
    make: |rate| Box::new(ZFilter::new(rate, Kind::Notch)),
    memory: |_| size_of::<ZFilter>(),
};

// The places in the plugin's `biquadA` to `biquadD`.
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
pub struct ZFilter {
    kind: Kind,
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    iir_sample_al: f64,
    iir_sample_ar: f64,
    biquad_a: [f64; BIQ_TOTAL],
    biquad_b: [f64; BIQ_TOTAL],
    biquad_c: [f64; BIQ_TOTAL],
    biquad_d: [f64; BIQ_TOTAL],
    in_trim_a: f64,
    in_trim_b: f64,
    out_trim_a: f64,
    out_trim_b: f64,
    wet_a: f64,
    wet_b: f64,
    fix_a: [f64; FIX_TOTAL],
    fix_b: [f64; FIX_TOTAL],
    fpd_l: u32,
    fpd_r: u32,
    // What `begin` works out for the loop.
    clip_factor: f64,
    iir_amount_a: f64,
    trim: f64,
    in_frames_to_process: i32,
    sample_frames: i32,
}

impl ZFilter {
    pub fn new(sample_rate: f64, kind: Kind) -> Self {
        let (fpd_l, fpd_r) = common::seeds();
        Self {
            kind,
            sample_rate,
            a: 0.1,
            b: 0.5,
            c: 1.0,
            d: 0.5,
            iir_sample_al: 0.0,
            iir_sample_ar: 0.0,
            biquad_a: [0.0; BIQ_TOTAL],
            biquad_b: [0.0; BIQ_TOTAL],
            biquad_c: [0.0; BIQ_TOTAL],
            biquad_d: [0.0; BIQ_TOTAL],
            in_trim_a: 0.1,
            in_trim_b: 0.1,
            out_trim_a: 1.0,
            out_trim_b: 1.0,
            wet_a: 0.5,
            wet_b: 0.5,
            fix_a: [0.0; FIX_TOTAL],
            fix_b: [0.0; FIX_TOTAL],
            fpd_l,
            fpd_r,
            clip_factor: 1.0,
            iir_amount_a: 0.0,
            trim: 0.0,
            in_frames_to_process: SUB_BLOCK as i32,
            sample_frames: SUB_BLOCK as i32,
        }
    }

    /// The input divided by `clipFactor`, but in ZHighpass, which leaves the divisions out.
    #[inline(always)]
    fn clipped(&self, x: f64) -> f64 {
        if self.kind == Kind::Highpass { x } else { x / self.clip_factor }
    }
}

/// One sample through a stage: a biquad whose coefficients are at 2 to 6 of `c` and its states
/// at `s1` and `s1 + 1`, its output held within -1 to 1.
#[inline(always)]
fn stage(c: &mut [f64; BIQ_TOTAL], s1: usize, x: f64) -> f64 {
    let mut out = (x * c[A0]) + c[s1];
    out = out.clamp(-1.0, 1.0);
    c[s1] = (x * c[A1]) - (out * c[B1]) + c[s1 + 1];
    c[s1 + 1] = (x * c[A2]) - (out * c[B2]);
    out
}

/// One sample through a fixed biquad, states at `s1` and `s1 + 1`.
#[inline(always)]
fn fixed(c: &mut [f64; FIX_TOTAL], s1: usize, x: f64) -> f64 {
    let out = (x * c[A0]) + c[s1];
    c[s1] = (x * c[A1]) - (out * c[B1]) + c[s1 + 1];
    c[s1 + 1] = (x * c[A2]) - (out * c[B2]);
    out
}

impl Effect for ZFilter {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let rate = self.sample_rate;
        self.in_frames_to_process = SUB_BLOCK as i32;
        self.sample_frames = self.in_frames_to_process;
        let overallscale = common::overallscale(rate);
        let b = f64::from(self.b);
        let bq = &mut self.biquad_a;
        match self.kind {
            Kind::Lowpass => {
                bq[FREQ] = ((libm::pow(b, 3.0) * 18930.0) / rate) + 0.00162;
                self.clip_factor = 1.212 - ((1.0 - b) * 0.496);
                bq[RESO] = 0.7071;
            }
            Kind::Bandpass => {
                bq[FREQ] = ((libm::pow(b, 4.0) * 14300.0) / rate) + 0.00079;
                self.clip_factor = 1.0 - ((1.0 - b) * 0.304);
                bq[RESO] = 0.314;
            }
            Kind::Highpass => {
                bq[FREQ] = ((libm::pow(b, 4.0) * 9500.0) / rate) + 0.00076;
                bq[RESO] = 1.0;
            }
            Kind::Notch => {
                bq[FREQ] = ((libm::pow(b, 3.0) * 4700.0) / rate) + 0.0009963;
                self.clip_factor = 0.91 - ((1.0 - b) * 0.15);
                bq[RESO] = 0.618033988749894848204586;
            }
        }
        bq[AA0] = bq[AB0];
        bq[AA1] = bq[AB1];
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
                bq[AB1] = 0.0;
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
        self.in_trim_a = self.in_trim_b;
        self.in_trim_b = f64::from(self.a) * 10.0;
        self.in_trim_b *= self.in_trim_b;
        self.in_trim_b *= self.in_trim_b;
        self.out_trim_a = self.out_trim_b;
        self.out_trim_b = f64::from(self.c) * 10.0;
        self.wet_a = self.wet_b;
        self.wet_b = libm::pow(f64::from(self.d), 2.0);
        self.iir_amount_a = 0.00069 / overallscale;
        for fix in [&mut self.fix_a, &mut self.fix_b] {
            fix[FREQ] = 15500.0 / rate;
            fix[RESO] = 0.935;
        }
        let k = libm::tan(std::f64::consts::PI * self.fix_b[FREQ]);
        let norm = 1.0 / (1.0 + k / self.fix_b[RESO] + k * k);
        for fix in [&mut self.fix_a, &mut self.fix_b] {
            fix[A0] = k * k * norm;
            fix[A1] = 2.0 * fix[A0];
            fix[A2] = fix[A0];
            fix[B1] = 2.0 * (k * k - 1.0) * norm;
            fix[B2] = (1.0 - k / fix[RESO] + k * k) * norm;
        }
        self.trim = 0.1 + (3.712 * self.biquad_a[FREQ]);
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
        let overall_dry_l = input_l;
        let overall_dry_r = input_r;

        self.sample_frames -= 1;
        let t = f64::from(self.sample_frames) / f64::from(self.in_frames_to_process);
        let bq = &mut self.biquad_a;
        bq[A0] = (bq[AA0] * t) + (bq[AB0] * (1.0 - t));
        bq[A1] = (bq[AA1] * t) + (bq[AB1] * (1.0 - t));
        bq[A2] = (bq[AA2] * t) + (bq[AB2] * (1.0 - t));
        bq[B1] = (bq[BA1] * t) + (bq[BB1] * (1.0 - t));
        bq[B2] = (bq[BA2] * t) + (bq[BB2] * (1.0 - t));
        let coefficients: [f64; 7] = bq[..7].try_into().unwrap();
        for other in [&mut self.biquad_b, &mut self.biquad_c, &mut self.biquad_d] {
            other[..7].copy_from_slice(&coefficients);
        }
        let in_trim = (self.in_trim_a * t) + (self.in_trim_b * (1.0 - t));
        let out_trim = (self.out_trim_a * t) + (self.out_trim_b * (1.0 - t));
        let wet = (self.wet_a * t) + (self.wet_b * (1.0 - t));
        let mut a_wet = 1.0;
        let mut b_wet = 1.0;
        let mut c_wet = 1.0;
        let mut d_wet = wet * 4.0;
        if d_wet < 1.0 {
            a_wet = d_wet;
            b_wet = 0.0;
            c_wet = 0.0;
            d_wet = 0.0;
        } else if d_wet < 2.0 {
            b_wet = d_wet - 1.0;
            c_wet = 0.0;
            d_wet = 0.0;
        } else if d_wet < 3.0 {
            c_wet = d_wet - 2.0;
            d_wet = 0.0;
        } else {
            d_wet -= 3.0;
        }

        if in_trim != 1.0 {
            input_l *= in_trim;
            input_r *= in_trim;
        }
        input_l = input_l.clamp(-1.0, 1.0);
        input_r = input_r.clamp(-1.0, 1.0);
        input_l *= self.trim;
        input_r *= self.trim;
        input_l = self.clipped(input_l);
        input_r = self.clipped(input_r);
        input_l = stage(&mut self.biquad_a, SL1, input_l);
        input_r = stage(&mut self.biquad_a, SR1, input_r);
        let mut dry_l = input_l;
        let mut dry_r = input_r;
        for (n, amount) in [b_wet, c_wet, d_wet].into_iter().enumerate() {
            if amount > 0.0 {
                let l = self.clipped(input_l);
                let r = self.clipped(input_r);
                let bq = match n {
                    0 => &mut self.biquad_b,
                    1 => &mut self.biquad_c,
                    _ => &mut self.biquad_d,
                };
                let out = stage(bq, SL1, l);
                input_l = (out * amount) + (dry_l * (1.0 - amount));
                dry_l = input_l;
                let out = stage(bq, SR1, r);
                input_r = (out * amount) + (dry_r * (1.0 - amount));
                dry_r = input_r;
            }
        }
        input_l = self.clipped(input_l);
        input_r = self.clipped(input_r);

        // The op-amp.
        let iir_amount_a = self.iir_amount_a;
        if self.iir_sample_al.abs() < 1.18e-37 {
            self.iir_sample_al = 0.0;
        }
        self.iir_sample_al = (self.iir_sample_al * (1.0 - iir_amount_a)) + (input_l * iir_amount_a);
        input_l -= self.iir_sample_al;
        if self.iir_sample_ar.abs() < 1.18e-37 {
            self.iir_sample_ar = 0.0;
        }
        self.iir_sample_ar = (self.iir_sample_ar * (1.0 - iir_amount_a)) + (input_r * iir_amount_a);
        input_r -= self.iir_sample_ar;
        input_l = fixed(&mut self.fix_a, 7, input_l);
        input_r = fixed(&mut self.fix_a, 9, input_r);
        input_l = input_l.clamp(-1.0, 1.0);
        input_l -= input_l * input_l * input_l * input_l * input_l * 0.1768;
        input_r = input_r.clamp(-1.0, 1.0);
        input_r -= input_r * input_r * input_r * input_r * input_r * 0.1768;
        input_l = fixed(&mut self.fix_b, 7, input_l);
        input_r = fixed(&mut self.fix_b, 9, input_r);
        if out_trim != 1.0 {
            input_l *= out_trim;
            input_r *= out_trim;
        }

        if a_wet != 1.0 {
            input_l = (input_l * a_wet) + (overall_dry_l * (1.0 - a_wet));
            input_r = (input_r * a_wet) + (overall_dry_r * (1.0 - a_wet));
        }
        input_l = common::stepped_dither(input_l, &mut self.fpd_l);
        input_r = common::stepped_dither(input_r, &mut self.fpd_r);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d) = (self.a, self.b, self.c, self.d);
        *self = Self::new(self.sample_rate, self.kind);
        (self.a, self.b, self.c, self.d) = (a, b, c, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level of a sine of `frequency` Hz after the filter at `poles`, against its level
    /// before.
    fn gain(kind: Kind, poles: f32, frequency: f64) -> f64 {
        let rate = 48_000.0;
        let mut filter = ZFilter::new(rate, kind);
        filter.set(3, poles);
        let n = 48_000;
        let mut energy = 0.0;
        for t in 0..n {
            if t % SUB_BLOCK == 0 {
                filter.begin();
            }
            let x = (0.1 * libm::sin(std::f64::consts::TAU * frequency * t as f64 / rate)) as f32;
            let y = filter.sample(x, x)[0];
            if t >= n / 2 {
                energy += f64::from(y) * f64::from(y);
            }
        }
        (energy / (n / 2) as f64).sqrt() / (0.1 / std::f64::consts::SQRT_2)
    }

    #[test]
    fn each_passes_and_stops_what_it_should() {
        // At cutoff 0.5: the low pass at about 2.4 kHz, the band pass at 0.9 kHz, the high pass
        // at 0.63 kHz, the notch at 0.63 kHz.
        let pass = gain(Kind::Lowpass, 1.0, 200.0);
        assert!(gain(Kind::Lowpass, 1.0, 15_000.0) < pass * 1e-3);
        let pass = gain(Kind::Highpass, 1.0, 8_000.0);
        assert!(gain(Kind::Highpass, 1.0, 60.0) < pass * 1e-3);
        let pass = gain(Kind::Bandpass, 1.0, 900.0);
        assert!(gain(Kind::Bandpass, 1.0, 50.0) < pass * 0.01);
        assert!(gain(Kind::Bandpass, 1.0, 14_000.0) < pass * 0.01);
        let pass = gain(Kind::Notch, 1.0, 8_000.0);
        assert!(gain(Kind::Notch, 1.0, 630.0) < pass * 0.01);
    }

    #[test]
    fn more_poles_cut_more_steeply() {
        let one = gain(Kind::Lowpass, 0.5, 10_000.0) / gain(Kind::Lowpass, 0.5, 200.0);
        let four = gain(Kind::Lowpass, 1.0, 10_000.0) / gain(Kind::Lowpass, 1.0, 200.0);
        assert!(four < one * 0.01, "{one} {four}");
    }

    #[test]
    fn at_no_poles_it_is_the_sound_itself() {
        let mut filter = ZFilter::new(48_000.0, Kind::Lowpass);
        filter.set(3, 0.0);
        for t in 0..1000 {
            if t % SUB_BLOCK == 0 {
                filter.begin();
            }
            let x = 0.5 * libm::sinf(t as f32 * 0.1);
            let [l, r] = filter.sample(x, -x);
            // Once the poles have glided to 0 in the first call.
            if t >= SUB_BLOCK {
                assert!((l - x).abs() < 1e-6 && (r + x).abs() < 1e-6);
            }
        }
    }
}
