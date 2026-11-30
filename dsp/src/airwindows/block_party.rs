//! Block Party, Airwindows' brickwall limiter in the manner of a broadcast one, ported from Surge's
//! copy (libs/airwindows/src/BlockParty.h, BlockParty.cpp, BlockPartyProc.cpp; MIT, Chris
//! Johnson).
//!
//! Each channel runs two limiters in a row, each a vari-mu gain that chases `threshold / level`.
//! The first has three sets of gain and speed taken in turn (A, B, C, one each sample), the
//! second two (D and E, on alternate samples). A sample past a limiter's threshold is pulled
//! towards the target threshold by the voicing (the golden ratio at 44.1 kHz, less at higher
//! rates), and the threshold follows it there. The gains, squared and smoothed by how hard it
//! was limiting the sample before, are averaged into one; the sound is gained up before by the
//! inverse of the threshold and after by its square root, so the louder it limits, the louder it
//! sits, and it is held to 0.999 at the last.
//!
//! ```text
//! target = 1.01 - (1 - (1 - A/2)^4)
//! release = merged 32768 / overallscale;  fastest = sqrt(release)
//! makeup = (1 / threshold + sqrt(1 / threshold)) / 2 before, sqrt(1 / threshold) after
//! past threshold: x = x voicing + target (1 - voicing), signed;  threshold = |x|
//! merged = (A, B, or C's gain^2, and E's gain^2, each with the last of them) / 4
//! ```
//!
//! Its two parameters are from 0 to 1: pound and mix.
//!
//! As the plugin has it, the second limiter's squared gain is always E's, on the samples D
//! limits as well as on E's own.
//!
//! Tested here (a quiet sound at no pound passes untouched, and a loud one is held to 0.999) and
//! with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "block party",
    name: "Block Party",
    title: "Block Party",
    category: "airwindows/dynamics",
    order: 20,
    about: "Airwindows' Block Party, ported directly from Surge XT. It's a brickwall limiter in the style of a broadcast limiter: two vari-mu limiters in series that clamp hard and raise the level as they do. Pound sets how far it is pushed, from a safety limiter to a squashed, pumping wall of sound.",
    parameters: &[
        Parameter::plain("pound", 0.0, "How hard it limits, from 0 (catching only peaks) to 1 (squashed flat)."),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(BlockParty::new(rate)),
    memory: |_| size_of::<BlockParty>(),
};

/// One channel's state: the plugin's `muVaryL`, `muAttackL`, `muNewSpeedL`, `muSpeedAL` to
/// `muSpeedEL`, `muCoefficientAL` to `muCoefficientEL`, `lastCoefficientAL` to
/// `lastCoefficientDL`, `mergedCoefficientsL`, `thresholdL`, `thresholdBL` (and `R`).
#[derive(Clone, Copy)]
struct Channel {
    mu_vary: f64,
    mu_attack: f64,
    mu_new_speed: f64,
    mu_speed: [f64; 5],
    mu_coefficient: [f64; 5],
    last_coefficient: [f64; 4],
    merged_coefficients: f64,
    threshold: f64,
    threshold_b: f64,
}

const CHANNEL: Channel = Channel {
    mu_vary: 1.0,
    mu_attack: 0.0,
    mu_new_speed: 0.0,
    mu_speed: [10000.0; 5],
    mu_coefficient: [1.0; 5],
    last_coefficient: [1.0; 4],
    merged_coefficients: 1.0,
    threshold: 1.0,
    threshold_b: 1.0,
};

/// The indices of A, B, C, D, E (and of the last coefficients A to D).
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;
const D: usize = 3;
const E: usize = 4;

/// What one channel works out at the start of a sample from where it was.
#[derive(Clone, Copy)]
struct Start {
    mu_makeup_gain: f64,
    out_makeup_gain: f64,
    release: f64,
    fastest: f64,
    last_correction: f64,
}

impl Channel {
    fn start(&self, overallscale: f64) -> Start {
        let mut mu_makeup_gain = 1.0 / self.threshold;
        let out_makeup_gain = libm::sqrt(mu_makeup_gain);
        mu_makeup_gain += out_makeup_gain;
        mu_makeup_gain *= 0.5;
        let mut release = self.merged_coefficients * 32768.0;
        release /= overallscale;
        Start {
            mu_makeup_gain,
            out_makeup_gain,
            release,
            fastest: libm::sqrt(release),
            last_correction: self.merged_coefficients,
        }
    }

    /// One limiter's gain `k` on `x`, against the first threshold (`second` false) or the
    /// second.
    #[inline(always)]
    fn limit(&mut self, x: &mut f64, k: usize, second: bool, target: f64, voicing: f64, start: &Start) {
        let threshold = if second { &mut self.threshold_b } else { &mut self.threshold };
        if x.abs() > *threshold {
            if *x > 0.0 {
                *x = (*x * voicing) + (target * (1.0 - voicing));
            } else {
                *x = (*x * voicing) - (target * (1.0 - voicing));
            }
            *threshold = x.abs();
            self.mu_vary = target / x.abs();
            self.mu_attack = libm::sqrt(self.mu_speed[k].abs());
            self.mu_coefficient[k] *= self.mu_attack - 1.0;
            if self.mu_vary < *threshold {
                self.mu_coefficient[k] += target;
            } else {
                self.mu_coefficient[k] += self.mu_vary;
            }
            self.mu_coefficient[k] /= self.mu_attack;
        } else {
            *threshold = target;
            let speed = self.mu_speed[k];
            self.mu_coefficient[k] *= (speed * speed) - 1.0;
            self.mu_coefficient[k] += 1.0;
            self.mu_coefficient[k] /= speed * speed;
        }
        self.mu_new_speed = self.mu_speed[k] * (self.mu_speed[k] - 1.0);
        self.mu_new_speed = self.mu_new_speed + (*x * start.release).abs() + start.fastest;
        self.mu_speed[k] = self.mu_new_speed / self.mu_speed[k];
    }

    /// The first limiter, with gain `k` (A, B, or C), and its share of the merged gain.
    #[inline(always)]
    fn first(&mut self, x: &mut f64, k: usize, target: f64, voicing: f64, start: &Start) {
        self.limit(x, k, false, target, voicing, start);
        let lc = start.last_correction;
        let last = &mut self.last_coefficient;
        last[A] = libm::pow(self.mu_coefficient[k], 2.0);
        self.merged_coefficients = last[B];
        self.merged_coefficients += last[A];
        last[A] *= 1.0 - lc;
        last[A] += self.mu_coefficient[k] * lc;
        last[B] = last[A];
    }

    /// The second limiter, with gain `k` (D or E), and its share of the merged gain, whose
    /// square is always E's.
    #[inline(always)]
    fn second(&mut self, x: &mut f64, k: usize, target: f64, voicing: f64, start: &Start) {
        self.limit(x, k, true, target, voicing, start);
        let lc = start.last_correction;
        let last = &mut self.last_coefficient;
        last[C] = libm::pow(self.mu_coefficient[E], 2.0);
        self.merged_coefficients += last[D];
        self.merged_coefficients += last[C];
        last[C] *= 1.0 - lc;
        last[C] += self.mu_coefficient[k] * lc;
        last[D] = last[C];
    }
}

/// The plugin's state, in its names.
pub struct BlockParty {
    sample_rate: f64,
    a: f32,
    b: f32,
    left: Channel,
    right: Channel,
    count: i32,
    fp_flip: bool,
    // What `begin` works out for the loop.
    overallscale: f64,
    targetthreshold: f64,
    wet: f64,
    voicing: f64,
}

impl BlockParty {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 1.0,
            left: CHANNEL,
            right: CHANNEL,
            count: 1,
            fp_flip: true,
            overallscale: 1.0,
            targetthreshold: 1.0,
            wet: 1.0,
            voicing: 1.0,
        }
    }
}

impl Effect for BlockParty {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        self.overallscale = overallscale;
        self.targetthreshold = 1.01 - (1.0 - libm::pow(1.0 - (f64::from(self.a) * 0.5), 4.0));
        self.wet = f64::from(self.b);
        let mut voicing = 0.618033988749894848204586;
        if overallscale > 0.0 {
            voicing /= overallscale;
        }
        self.voicing = voicing.clamp(0.0, 1.0);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_sample_l = f64::from(left);
        let dry_sample_r = f64::from(right);
        let start_l = self.left.start(self.overallscale);
        let start_r = self.right.start(self.overallscale);
        let mut input_l = dry_sample_l;
        let mut input_r = dry_sample_r;
        if start_l.mu_makeup_gain != 1.0 {
            input_l *= start_l.mu_makeup_gain;
        }
        if start_r.mu_makeup_gain != 1.0 {
            input_r *= start_r.mu_makeup_gain;
        }
        if self.count < 1 || self.count > 3 {
            self.count = 1;
        }
        let (target, voicing) = (self.targetthreshold, self.voicing);
        let k = (self.count - 1) as usize;
        self.left.first(&mut input_l, k, target, voicing, &start_l);
        self.right.first(&mut input_r, k, target, voicing, &start_r);
        self.count += 1;
        let k = if self.fp_flip { D } else { E };
        self.left.second(&mut input_l, k, target, voicing, &start_l);
        self.right.second(&mut input_r, k, target, voicing, &start_r);
        self.left.merged_coefficients *= 0.25;
        input_l *= self.left.merged_coefficients;
        self.right.merged_coefficients *= 0.25;
        input_r *= self.right.merged_coefficients;
        if start_l.out_makeup_gain != 1.0 {
            input_l *= start_l.out_makeup_gain;
        }
        if start_r.out_makeup_gain != 1.0 {
            input_r *= start_r.out_makeup_gain;
        }
        self.fp_flip = !self.fp_flip;
        if self.wet < 1.0 {
            input_l = (input_l * self.wet) + (dry_sample_l * (1.0 - self.wet));
            input_r = (input_r * self.wet) + (dry_sample_r * (1.0 - self.wet));
        }
        [input_l.clamp(-0.999, 0.999) as f32, input_r.clamp(-0.999, 0.999) as f32]
    }

    fn clear(&mut self) {
        let (a, b) = (self.a, self.b);
        *self = Self::new(self.sample_rate);
        (self.a, self.b) = (a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut BlockParty, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = input(t);
                effect.sample(x, -x)
            })
            .collect()
    }

    #[test]
    fn a_quiet_sound_passes_and_a_loud_one_is_held_under_the_wall() {
        // At no pound the thresholds rest at 1.01 - 1 + 1 = 1.01 and the gains at 1.
        let quiet = |t: usize| 0.3 * libm::sinf(t as f32 * 0.02);
        let mut party = BlockParty::new(44_100.0);
        let out = run(&mut party, quiet, 5000);
        // Gained by the makeups alone: (1/1.01 + sqrt(1/1.01)) / 2 before, sqrt(1/1.01) after.
        let gain = ((1.0 / 1.01 + libm::sqrt(1.0 / 1.01)) / 2.0 * libm::sqrt(1.0 / 1.01)) as f32;
        for (t, s) in out.iter().enumerate().skip(10) {
            assert!((s[0] - quiet(t) * gain).abs() < 1e-6, "{t} {} {}", s[0], quiet(t) * gain);
        }
        let loud = |t: usize| 3.0 * libm::sinf(t as f32 * 0.02);
        let mut party = BlockParty::new(44_100.0);
        party.set(0, 1.0);
        let out = run(&mut party, loud, 20_000);
        assert!(out.iter().all(|s| s[0].abs() <= 0.999));
        let peak = out[10_000..].iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
        // Ten dB past full scale, pounded to well under it, but still sounding.
        assert!(peak > 0.1 && peak < 0.9, "{peak}");
    }
}
