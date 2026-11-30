//! Surge, Airwindows' compressor that sucks the sound in and lets it swell back (not to be
//! confused with Surge XT, which carries it), ported from Surge XT's copy
//! (libs/airwindows/src/Surge.h, Surge.cpp, SurgeProc.cpp; MIT, Chris Johnson).
//!
//! The louder channel's level, driven, is followed by a chain of four integrators, each a slope
//! of the one before held to small steps, so the envelope cannot jump: it accelerates up when
//! the sound is louder than it, and down when quieter, and the largest of the four is taken. The
//! sound less itself times that envelope is what is heard, so a loud sound is pulled down in a
//! slow, rubbery swell rather than a clamp.
//!
//! ```text
//! intensity = (1 - (1 - A)^2) 0.7
//! attack = (intensity + 0.1) 0.0005 / overallscale;  decay = (intensity + 0.001) 0.00005 / ...
//! sense = max(|L|, |R|) 8 intensity
//! chaseA += attack where max < sense, -= decay where max > sense, held to -attack..decay
//! chaseB += chaseA / overallscale, held likewise; chaseC likewise; chaseD likewise, to 0..1
//! max = the largest of the four
//! y = x - x 8 intensity max intensity, mixed with the dry sound by B
//! ```
//!
//! Its two parameters are from 0 to 1: amount and mix.
//!
//! As the plugin has it, the largest of the four (`chaseMax`) is a local of `processReplacing`
//! that hides the member of the same name and starts at 0 at each call (four samples, as Surge
//! XT calls it), so the first sample of each call compares the level with 0.
//!
//! Tested here (at no amount it is the sound itself, and a held loud tone is pulled down) and
//! with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "surge",
    name: "Surge",
    title: "Surge",
    category: "airwindows/dynamics",
    order: 120,
    about: "Airwindows' Surge, ported directly from Surge XT. It's a compressor whose gain moves on a smooth, accelerating envelope. Loud sound is pulled down and swells back slowly and elastically instead of being clamped. It's good for a pumping, breathing feel on pads, loops, and mixes.",
    parameters: &[
        Parameter::plain("amount", 0.0, "How strongly it pulls the sound down, from 0 (no change) to 1."),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the effect is in the output compared with the dry sound, from 0 to 1.",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(Surge::new(rate)),
    memory: |_| size_of::<Surge>(),
};

/// The plugin's state, in its names.
pub struct Surge {
    sample_rate: f64,
    a: f32,
    b: f32,
    chase_a: f64,
    chase_b: f64,
    chase_c: f64,
    chase_d: f64,
    // What `begin` works out for the loop, and the local `chaseMax` it keeps through it.
    overallscale: f64,
    chase_max: f64,
    intensity: f64,
    attack: f64,
    decay: f64,
    wet: f64,
    dry: f64,
}

impl Surge {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            b: 1.0,
            chase_a: 0.0,
            chase_b: 0.0,
            chase_c: 0.0,
            chase_d: 0.0,
            overallscale: 1.0,
            chase_max: 0.0,
            intensity: 0.0,
            attack: 0.0,
            decay: 0.0,
            wet: 1.0,
            dry: 0.0,
        }
    }
}

impl Effect for Surge {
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
        self.chase_max = 0.0;
        self.intensity = (1.0 - libm::pow(1.0 - f64::from(self.a), 2.0)) * 0.7;
        self.attack = ((self.intensity + 0.1) * 0.0005) / overallscale;
        self.decay = ((self.intensity + 0.001) * 0.00005) / overallscale;
        self.wet = f64::from(self.b);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_sample_l = f64::from(left);
        let dry_sample_r = f64::from(right);
        let (intensity, attack, decay, overallscale) = (self.intensity, self.attack, self.decay, self.overallscale);
        let mut input_l = dry_sample_l * 8.0;
        let mut input_r = dry_sample_r * 8.0;
        input_l *= intensity;
        input_r *= intensity;
        let mut input_sense = input_l.abs();
        if input_r.abs() > input_sense {
            input_sense = input_r.abs();
        }
        if self.chase_max < input_sense {
            self.chase_a += attack;
        }
        if self.chase_max > input_sense {
            self.chase_a -= decay;
        }
        if self.chase_a > decay {
            self.chase_a = decay;
        }
        if self.chase_a < -attack {
            self.chase_a = -attack;
        }
        self.chase_b += self.chase_a / overallscale;
        if self.chase_b > decay {
            self.chase_b = decay;
        }
        if self.chase_b < -attack {
            self.chase_b = -attack;
        }
        self.chase_c += self.chase_b / overallscale;
        if self.chase_c > decay {
            self.chase_c = decay;
        }
        if self.chase_c < -attack {
            self.chase_c = -attack;
        }
        self.chase_d += self.chase_c / overallscale;
        if self.chase_d > 1.0 {
            self.chase_d = 1.0;
        }
        if self.chase_d < 0.0 {
            self.chase_d = 0.0;
        }
        let mut chase_max = self.chase_a;
        if chase_max < self.chase_b {
            chase_max = self.chase_b;
        }
        if chase_max < self.chase_c {
            chase_max = self.chase_c;
        }
        if chase_max < self.chase_d {
            chase_max = self.chase_d;
        }
        self.chase_max = chase_max;
        input_l *= chase_max;
        input_l = dry_sample_l - (input_l * intensity);
        input_l = (dry_sample_l * self.dry) + (input_l * self.wet);
        input_r *= chase_max;
        input_r = dry_sample_r - (input_r * intensity);
        input_r = (dry_sample_r * self.dry) + (input_r * self.wet);
        [input_l as f32, input_r as f32]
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

    fn run(effect: &mut Surge, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn no_amount_is_the_sound_and_a_held_loud_tone_is_drawn_down() {
        let x = |t: usize| 0.8 * libm::sinf(t as f32 * 0.02);
        let mut surge = Surge::new(44_100.0);
        for (t, s) in run(&mut surge, x, 5000).iter().enumerate() {
            assert_eq!(*s, [x(t), -x(t)]);
        }
        let mut surge = Surge::new(44_100.0);
        surge.set(0, 1.0);
        let out = run(&mut surge, x, 100_000);
        let peak = out[90_000..].iter().fold(0.0f32, |m, s| m.max(s[0].abs()));
        assert!(peak < 0.7, "{peak}");
    }
}
