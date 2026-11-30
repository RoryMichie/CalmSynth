//! Pye Wacket, Airwindows' brickwall limiter that is really a waveshaper chasing the level,
//! ported from Surge's copy (libs/airwindows/src/PyeWacket.h, PyeWacket.cpp, PyeWacketProc.cpp,
//! class Pyewacket; MIT, Chris Johnson).
//!
//! One envelope (chase) follows the louder channel's level, rising fast and falling slowly at
//! rates set by release. The louder it is, the more of the sound is replaced by `1 - cos|x|`, a
//! curve that is fat near full scale and flat near nothing, blurred against its value at the
//! sample before; the amount of that curve rises with chase to the golden ratio (0.618) and
//! falls again past it, so the sound is pulled down hardest just short of full scale.
//!
//! ```text
//! x = x 10^((24 A - 12) / 20)
//! chase += attack where below max(|L|, |R|), -= decay where above, held to 0..1
//! attack = (B + 0.5) 0.006 / overallscale;  decay = (B + 0.01) 0.0004 / overallscale
//! curve = blur of (1 - cos min(|x|, pi/2)) with the last, by chase (1 - golden ratio)
//! y = (clamp(x, pi/2) (1 - chase) + curve out) 10^((24 C - 12) / 20), signed as x
//! out = chase, folded back past 0.618
//! ```
//!
//! Its input and output gains are in dB, as the plugin shows them: `A = (dB + 12) / 24` and
//! `C = (dB + 12) / 24`, from -12 to 12. Release is from 0 to 1.
//!
//! Tested here (a quiet sound is nearly the sound itself, a loud one is pulled down, and silence
//! stays silent) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter, Unit};

const FP_OLD: f64 = 0.618033988749894848204586;
const FP_NEW: f64 = 1.0 - FP_OLD;

pub const INFO: Info = Info {
    key: "pye wacket",
    name: "Pye Wacket",
    title: "Pye Wacket",
    category: "airwindows/dynamics",
    order: 110,
    about: "Airwindows' Pye Wacket, ported directly from Surge XT. It's a brickwall limiter that works by waveshaping. It switches to a fatter curve as the level rises, so loud peaks are rounded off below full scale with a dense, saturated sound. Input gain drives it, and release sets how fast it lets go.",
    parameters: &[
        Parameter {
            name: "input gain",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -12.0,
                highest: 12.0,
                to_plain: |db| (db + 12.0) / 24.0,
                from_plain: |a| a * 24.0 - 12.0,
            },
            about: "How hard the sound is driven into the limiter, in dB, from -12 to 12.",
        },
        Parameter::plain("release", 0.5, "How fast it reacts and releases, from 0 (slow and smooth) to 1 (fast)."),
        Parameter {
            name: "output gain",
            rest: 0.5,
            unit: Unit::Natural {
                unit: "dB",
                lowest: -12.0,
                highest: 12.0,
                to_plain: |db| (db + 12.0) / 24.0,
                from_plain: |c| c * 24.0 - 12.0,
            },
            about: "The level after the limiter, in dB, from -12 to 12.",
        },
    ],
    flush_denormals: false,
    make: |rate| Box::new(PyeWacket::new(rate)),
    memory: |_| size_of::<PyeWacket>(),
};

/// The plugin's state, in its names.
pub struct PyeWacket {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    chase: f64,
    lastrectifier_l: f64,
    lastrectifier_r: f64,
    // What `begin` works out for the loop.
    input_gain: f64,
    attack: f64,
    decay: f64,
    output_gain: f64,
}

impl PyeWacket {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.5,
            c: 0.5,
            chase: 1.0,
            lastrectifier_l: 0.0,
            lastrectifier_r: 0.0,
            input_gain: 1.0,
            attack: 0.0,
            decay: 0.0,
            output_gain: 1.0,
        }
    }
}

/// One channel's sample through the curve.
#[inline(always)]
fn shape(mut x: f64, last: &mut f64, dry: f64, out: f64, maxblur: f64, blurdry: f64) -> f64 {
    x = x.clamp(-1.57079633, 1.57079633);
    let mut bridgerectifier = x.abs();
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    let temprectifier = 1.0 - libm::cos(bridgerectifier);
    bridgerectifier = (*last * maxblur) + (temprectifier * blurdry);
    *last = temprectifier;
    if x > 0.0 { (x * dry) + (bridgerectifier * out) } else { (x * dry) - (bridgerectifier * out) }
}

impl Effect for PyeWacket {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        let (a, b, c) = (f64::from(self.a), f64::from(self.b), f64::from(self.c));
        self.input_gain = libm::pow(10.0, ((a * 24.0) - 12.0) / 20.0);
        self.attack = ((b + 0.5) * 0.006) / overallscale;
        self.decay = ((b + 0.01) * 0.0004) / overallscale;
        self.output_gain = libm::pow(10.0, ((c * 24.0) - 12.0) / 20.0);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        if self.input_gain != 1.0 {
            input_l *= self.input_gain;
            input_r *= self.input_gain;
        }
        let mut input_sense = input_l.abs();
        if input_r.abs() > input_sense {
            input_sense = input_r.abs();
        }
        if self.chase < input_sense {
            self.chase += self.attack;
        }
        if self.chase > 1.0 {
            self.chase = 1.0;
        }
        if self.chase > input_sense {
            self.chase -= self.decay;
        }
        if self.chase < 0.0 {
            self.chase = 0.0;
        }
        let mut out = self.chase;
        let mut wet = self.chase;
        if wet > 1.0 {
            wet = 1.0;
        }
        let maxblur = wet * FP_NEW;
        let blurdry = 1.0 - maxblur;
        if out > FP_OLD {
            out = FP_OLD - (out - FP_OLD);
        }
        if out < 0.0 {
            out = 0.0;
        }
        let dry = 1.0 - wet;
        input_l = shape(input_l, &mut self.lastrectifier_l, dry, out, maxblur, blurdry);
        input_r = shape(input_r, &mut self.lastrectifier_r, dry, out, maxblur, blurdry);
        if self.output_gain != 1.0 {
            input_l *= self.output_gain;
            input_r *= self.output_gain;
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c) = (self.a, self.b, self.c);
        *self = Self::new(self.sample_rate);
        (self.a, self.b, self.c) = (a, b, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut PyeWacket, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn a_quiet_sound_is_nearly_itself_and_a_loud_one_is_pulled_down() {
        // Quiet, chase falls to near the level and the curve, 1 - cos x, is near x^2 / 2.
        let quiet = |t: usize| 0.05 * libm::sinf(t as f32 * 0.02);
        let mut pye = PyeWacket::new(44_100.0);
        let out = run(&mut pye, quiet, 100_000);
        for (t, s) in out.iter().enumerate().skip(90_000) {
            assert!((s[0] - quiet(t)).abs() < 0.005, "{t} {} {}", s[0], quiet(t));
        }
        let loud = |t: usize| 1.5 * libm::sinf(t as f32 * 0.02);
        let mut pye = PyeWacket::new(44_100.0);
        let out = run(&mut pye, loud, 20_000);
        let peak = out[10_000..].iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
        assert!(peak < 1.0, "{peak}");
        let mut pye = PyeWacket::new(44_100.0);
        assert!(run(&mut pye, |_| 0.0, 1000).iter().all(|s| s[0] == 0.0));
    }
}
