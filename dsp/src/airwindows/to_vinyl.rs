//! To Vinyl, Airwindows' mastering helper for cutting a lacquer (ToVinyl4), ported from Surge's
//! copy (libs/airwindows/src/ToVinyl4.h, ToVinyl4.cpp, ToVinyl4Proc.cpp; MIT, Chris Johnson).
//!
//! It does the four things a mix needs before it goes to vinyl: a de-esser that softens sharp
//! high frequencies, a steep high pass on the mid (left plus right) and a steeper one on the side
//! (left less right) so that the bass is mono and the groove stays cuttable, and Groove Wear, a
//! gentle slew softening of the highs as a worn groove has.
//!
//! ```text
//! intensity = C^3 * 32 / overallscale                 the HF limiter
//! sense = intensity^2 |m1 - m2|, m1 and m2 the last two slopes times the slope / 1.3,
//!         the most of the last three; at most 1
//! x = x (1 - sense) + (mean of the last three inputs) sense
//! mid = l + r, side = l - r
//! each through 26 one-pole stages, stage n's amount (hz / 50000 / overallscale) 0.992^n,
//!     each taking out what it keeps: a steep high pass at hz = 290 A^2 + 10 (B for the side)
//! groove wear: the change in mid (and side) through two moving averages of up to 10
//!     (1 + 9 D for the mid, 1 + 4.5 D for the side, the last part a fraction), what they take
//!     out subtracted from the sound
//! l = (mid + side) / 2, r = (mid - side) / 2
//! out = last out * sense / 2 + out (1 - sense / 2)
//! ```
//!
//! Its high passes are in hertz, as the plugin shows them: `hz = 290 A^2 + 10`, so
//! `A = sqrt((hz - 10) / 290)`, from 10 to 300 Hz (B the same for the side). The HF limiter and
//! groove wear are from 0 to 1, as the plugin's percent.
//!
//! The plugin squares A and B in floats before it widens them, and so does the port.
//!
//! Tested here (a low tone in the side is taken out far more than in the mid, and at no limiting
//! and no wear a high tone passes) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter, Unit};

/// The one-pole stages in each high pass.
const STAGES: usize = 26;

pub const INFO: Info = Info {
    key: "to vinyl",
    name: "To Vinyl",
    title: "To Vinyl",
    category: "airwindows/lo-fi",
    order: 195,
    about: "Airwindows' To Vinyl, ported directly from Surge XT. It does what a mix needs before it is cut to a record. It has a steep high pass on the middle and a steeper one on the sides, so that the bass is mono. It also has a de-esser that softens harsh highs, and a gentle softening of the highs like a worn groove. Used lightly, it tightens the low end and softens harshness. Pushed hard, it sounds like a worn record.",
    parameters: &[
        Parameter {
            name: "mid highpass",
            rest: 0.203419,
            unit: Unit::Natural {
                unit: "Hz",
                lowest: 10.0,
                highest: 300.0,
                to_plain: |hz| libm::sqrtf((hz - 10.0).max(0.0) / 290.0),
                from_plain: |a| a * a * 290.0 + 10.0,
            },
            about: "Where the steep high pass on the middle (left and right together) begins, in hertz, from 10 to 300.",
        },
        Parameter {
            name: "side highpass",
            rest: 0.3424051,
            unit: Unit::Natural {
                unit: "Hz",
                lowest: 10.0,
                highest: 300.0,
                to_plain: |hz| libm::sqrtf((hz - 10.0).max(0.0) / 290.0),
                from_plain: |b| b * b * 290.0 + 10.0,
            },
            about: "Where the steep high pass on the sides (left minus right) begins, in hertz, from 10 to 300. Set it above the middle's so that the bass is mono.",
        },
        Parameter::plain(
            "hf limiter",
            0.33,
            "How strongly sharp high frequencies are softened, from 0 (not at all) to 1. This is a de-esser.",
        ),
        Parameter::plain(
            "groove wear",
            0.1,
            "How worn the groove is, from 0 to 1. It softens the highs, more in the middle than on the sides.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(ToVinyl::new(rate)),
    memory: |_| size_of::<ToVinyl>(),
};

/// The plugin's state, in its names.
pub struct ToVinyl {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    ata_last_out_l: f64,
    ata_last_out_r: f64,
    s1_l: f64,
    s2_l: f64,
    s3_l: f64,
    o1_l: f64,
    o2_l: f64,
    o3_l: f64,
    m1_l: f64,
    m2_l: f64,
    s1_r: f64,
    s2_r: f64,
    s3_r: f64,
    o1_r: f64,
    o2_r: f64,
    o3_r: f64,
    m1_r: f64,
    m2_r: f64,
    /// midSampleA to midSampleZ, and the side's.
    mid_sample: [f64; STAGES],
    side_sample: [f64; STAGES],
    a_mid: [f64; 11],
    b_mid: [f64; 11],
    f_mid: [f64; 11],
    a_side: [f64; 11],
    b_side: [f64; 11],
    f_side: [f64; 11],
    a_mid_prev: f64,
    a_side_prev: f64,
    b_mid_prev: f64,
    b_side_prev: f64,
    fpd_l: u32,
    fpd_r: u32,
    // What `begin` works out for the loop.
    mid_amount: [f64; STAGES],
    midalt_amount: [f64; STAGES],
    side_amount: [f64; STAGES],
    sidealt_amount: [f64; STAGES],
    intensity: f64,
}

impl ToVinyl {
    pub fn new(sample_rate: f64) -> Self {
        let (fpd_l, fpd_r) = common::seeds();
        Self {
            sample_rate,
            a: 0.203419,
            b: 0.3424051,
            c: 0.33,
            d: 0.1,
            ata_last_out_l: 0.0,
            ata_last_out_r: 0.0,
            s1_l: 0.0,
            s2_l: 0.0,
            s3_l: 0.0,
            o1_l: 0.0,
            o2_l: 0.0,
            o3_l: 0.0,
            m1_l: 0.0,
            m2_l: 0.0,
            s1_r: 0.0,
            s2_r: 0.0,
            s3_r: 0.0,
            o1_r: 0.0,
            o2_r: 0.0,
            o3_r: 0.0,
            m1_r: 0.0,
            m2_r: 0.0,
            mid_sample: [0.0; STAGES],
            side_sample: [0.0; STAGES],
            a_mid: [0.0; 11],
            b_mid: [0.0; 11],
            f_mid: [0.0; 11],
            a_side: [0.0; 11],
            b_side: [0.0; 11],
            f_side: [0.0; 11],
            a_mid_prev: 0.0,
            a_side_prev: 0.0,
            b_mid_prev: 0.0,
            b_side_prev: 0.0,
            fpd_l,
            fpd_r,
            mid_amount: [0.0; STAGES],
            midalt_amount: [0.0; STAGES],
            side_amount: [0.0; STAGES],
            sidealt_amount: [0.0; STAGES],
            intensity: 0.0,
        }
    }
}

/// The moving average with a remainder the plugin builds for groove wear: `overallscale` ones,
/// the last a fraction, each divided by `overallscale` (at least 1).
fn groove(f: &mut [f64; 11], mut overallscale: f64) {
    let mut gain = overallscale;
    for slot in f.iter_mut().take(10) {
        if gain > 1.0 {
            *slot = 1.0;
            gain -= 1.0;
        } else {
            *slot = gain;
            gain = 0.0;
        }
    }
    if overallscale < 1.0 {
        overallscale = 1.0;
    }
    for slot in f.iter_mut().take(10) {
        *slot /= overallscale;
    }
}

/// The cascade of one-pole stages, each taking out what it keeps; gives what is left.
#[inline(always)]
fn cascade(samples: &mut [f64; STAGES], amount: &[f64; STAGES], alt: &[f64; STAGES], x: f64) -> f64 {
    let mut temp = x;
    for n in 0..STAGES {
        samples[n] = (samples[n] * alt[n]) + (temp * amount[n]);
        temp -= samples[n];
    }
    temp
}

/// One moving average of the change in `x`: what it takes out.
#[inline(always)]
fn wear(history: &mut [f64; 11], f: &[f64; 11], prev: f64, x: f64) -> f64 {
    for n in (1..10).rev() {
        history[n] = history[n - 1];
    }
    let mut accumulator = x - prev;
    history[0] = accumulator;
    accumulator *= f[0];
    for n in 1..10 {
        accumulator += history[n] * f[n];
    }
    (x - prev) - accumulator
}

impl Effect for ToVinyl {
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
        let mut overallscale = common::overallscale(self.sample_rate);
        let fusswithscale = 50000.0;
        let resonance = 0.992;
        let mut cutofffreq = f64::from(self.a * self.a) * 290.0 + 10.0;
        let mut mid_amount = cutofffreq / fusswithscale;
        mid_amount /= overallscale;
        let mut amount = mid_amount;
        for n in 0..STAGES {
            amount *= resonance;
            self.mid_amount[n] = amount;
            self.midalt_amount[n] = 1.0 - amount;
        }
        cutofffreq = f64::from(self.b * self.b) * 290.0 + 10.0;
        let mut side_amount = cutofffreq / fusswithscale;
        side_amount /= overallscale;
        let mut amount = side_amount;
        for n in 0..STAGES {
            amount *= resonance;
            self.side_amount[n] = amount;
            self.sidealt_amount[n] = 1.0 - amount;
        }
        self.intensity = libm::pow(f64::from(self.c), 3.0) * (32.0 / overallscale);

        overallscale = (f64::from(self.d) * 9.0) + 1.0;
        groove(&mut self.f_mid, overallscale);
        overallscale = (f64::from(self.d) * 4.5) + 1.0;
        groove(&mut self.f_side, overallscale);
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
        let intensity = self.intensity;

        self.s3_l = self.s2_l;
        self.s2_l = self.s1_l;
        self.s1_l = input_l;
        let smooth_l = (self.s3_l + self.s2_l + self.s1_l) / 3.0;
        self.m1_l = (self.s1_l - self.s2_l) * ((self.s1_l - self.s2_l) / 1.3);
        self.m2_l = (self.s2_l - self.s3_l) * ((self.s1_l - self.s2_l) / 1.3);
        let mut sense_l = (self.m1_l - self.m2_l).abs();
        sense_l = intensity * intensity * sense_l;
        self.o3_l = self.o2_l;
        self.o2_l = self.o1_l;
        self.o1_l = sense_l;
        if self.o2_l > sense_l {
            sense_l = self.o2_l;
        }
        if self.o3_l > sense_l {
            sense_l = self.o3_l;
        }

        self.s3_r = self.s2_r;
        self.s2_r = self.s1_r;
        self.s1_r = input_r;
        let smooth_r = (self.s3_r + self.s2_r + self.s1_r) / 3.0;
        self.m1_r = (self.s1_r - self.s2_r) * ((self.s1_r - self.s2_r) / 1.3);
        self.m2_r = (self.s2_r - self.s3_r) * ((self.s1_r - self.s2_r) / 1.3);
        let mut sense_r = (self.m1_r - self.m2_r).abs();
        sense_r = intensity * intensity * sense_r;
        self.o3_r = self.o2_r;
        self.o2_r = self.o1_r;
        self.o1_r = sense_r;
        if self.o2_r > sense_r {
            sense_r = self.o2_r;
        }
        if self.o3_r > sense_r {
            sense_r = self.o3_r;
        }

        if sense_l > 1.0 {
            sense_l = 1.0;
        }
        if sense_r > 1.0 {
            sense_r = 1.0;
        }
        input_l *= 1.0 - sense_l;
        input_r *= 1.0 - sense_r;
        input_l += smooth_l * sense_l;
        input_r += smooth_r * sense_r;

        let mut mid = input_l + input_r;
        let mut side = input_l - input_r;
        let temp_mid = mid;
        let temp_side = side;

        let left_over = cascade(&mut self.mid_sample, &self.mid_amount, &self.midalt_amount, mid);
        let mut correction = mid - left_over;
        let mut mid_correction = correction;
        mid -= correction;

        let left_over = cascade(&mut self.side_sample, &self.side_amount, &self.sidealt_amount, side);
        correction = side - left_over;
        let mut side_correction = correction;
        side -= correction;

        correction = wear(&mut self.a_mid, &self.f_mid, self.a_mid_prev, mid);
        mid_correction += correction;
        self.a_mid_prev = mid;
        mid -= correction;

        correction = wear(&mut self.a_side, &self.f_side, self.a_side_prev, side);
        side_correction += correction;
        self.a_side_prev = side;
        side -= correction;

        correction = wear(&mut self.b_mid, &self.f_mid, self.b_mid_prev, mid);
        mid_correction += correction;
        self.b_mid_prev = mid;

        correction = wear(&mut self.b_side, &self.f_side, self.b_side_prev, side);
        side_correction += correction;
        self.b_side_prev = side;

        mid = temp_mid - mid_correction;
        side = temp_side - side_correction;
        input_l = (mid + side) / 2.0;
        input_r = (mid - side) / 2.0;

        sense_l /= 2.0;
        sense_r /= 2.0;
        let accumulator = (self.ata_last_out_l * sense_l) + (input_l * (1.0 - sense_l));
        self.ata_last_out_l = input_l;
        input_l = accumulator;
        let accumulator = (self.ata_last_out_r * sense_r) + (input_r * (1.0 - sense_r));
        self.ata_last_out_r = input_r;
        input_r = accumulator;

        input_l = common::stepped_dither(input_l, &mut self.fpd_l);
        input_r = common::stepped_dither(input_r, &mut self.fpd_r);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d) = (self.a, self.b, self.c, self.d);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c, self.d) = (a, b, c, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level of a sine at `step` radians a sample, in left and right as `pan` has it, after
    /// the effect, over its last half second.
    fn level(effect: &mut ToVinyl, step: f32, pan: [f32; 2]) -> [f64; 2] {
        let n = 48_000;
        let mut sum = [0.0f64; 2];
        for t in 0..n {
            if t % 4 == 0 {
                effect.begin();
            }
            let x = 0.25 * libm::sinf(t as f32 * step);
            let out = effect.sample(x * pan[0], x * pan[1]);
            if t >= n / 2 {
                for c in 0..2 {
                    sum[c] += f64::from(out[c]).powi(2);
                }
            }
        }
        sum.map(|s| (s / (n / 2) as f64).sqrt())
    }

    #[test]
    fn the_bass_is_taken_out_of_the_side_far_more_than_the_middle() {
        // 40 Hz at 48 kHz, with both high passes at 100 Hz.
        let step = 2.0 * std::f32::consts::PI * 40.0 / 48_000.0;
        let mut mid = ToVinyl::new(48_000.0);
        let mut side = ToVinyl::new(48_000.0);
        for effect in [&mut mid, &mut side] {
            effect.set(0, 0.0);
            effect.set(2, 0.0);
            effect.set(3, 0.0);
        }
        let in_mid = level(&mut mid, step, [1.0, 1.0])[0];
        side.set(1, 1.0);
        let in_side = level(&mut side, step, [1.0, -1.0])[0];
        let dry = 0.25 / 2f64.sqrt();
        // The middle's high pass at 10 Hz lets it through; the side's at 300 Hz stops it.
        assert!(in_mid > 0.8 * dry, "{in_mid}");
        assert!(in_side < 0.01 * dry, "{in_side}");
    }

    #[test]
    fn a_high_tone_passes_without_limiting_or_wear() {
        let step = 2.0 * std::f32::consts::PI * 3000.0 / 48_000.0;
        let mut effect = ToVinyl::new(48_000.0);
        effect.set(2, 0.0);
        effect.set(3, 0.0);
        let out = level(&mut effect, step, [1.0, 0.5]);
        let dry = [0.25 / 2f64.sqrt(), 0.125 / 2f64.sqrt()];
        for c in 0..2 {
            assert!((out[c] / dry[c] - 1.0).abs() < 0.01, "{out:?}");
        }
        // And the HF limiter at full softens a higher one, 8 kHz, which it lets by when off.
        let step = 2.0 * std::f32::consts::PI * 8000.0 / 48_000.0;
        let mut open = ToVinyl::new(48_000.0);
        let mut limited = ToVinyl::new(48_000.0);
        open.set(2, 0.0);
        limited.set(2, 1.0);
        for effect in [&mut open, &mut limited] {
            effect.set(3, 0.0);
        }
        let open = level(&mut open, step, [1.0, 0.5])[0];
        assert!((open / dry[0] - 1.0).abs() < 0.01, "{open}");
        assert!(level(&mut limited, step, [1.0, 0.5])[0] < 0.8 * dry[0]);
    }
}
