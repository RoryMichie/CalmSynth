//! Voice Of The Starship, Airwindows' deep space noise generator, ported from Surge's copy
//! (libs/airwindows/src/VoiceOfTheStarship.h, VoiceOfTheStarship.cpp,
//! VoiceOfTheStarshipProc.cpp; MIT, Chris Johnson).
//!
//! It ignores the sound coming in and makes its own: a random walk, pulled back towards 0 at
//! moments set by a scrambled quadratic sequence, so that it rumbles without drifting off into
//! DC. The algorithm sets the sequence's moduli, so how often the walk is pulled back: often
//! (type 1) gives a bright hiss, rarely (type 17) a deep, booming rumble that wanders. The walk goes through two one-pole low
//! passes in turn, then a moving average, both set by the filter.
//!
//! ```text
//! cutoff = (0.89 A + 0.1)^3
//! walk += or -= rand() / RAND_MAX, its direction flipped every sample, and set towards 0 when
//!     the quadratic sequence comes round (its last moduli by the algorithm, 2 to 1151)
//! noise = the walk through two one-poles at cutoff in turn, through a moving average over
//!     1 + 9 (1 - A) samples
//! out = noise 0.1 (1 - cutoff) / sqrt(the algorithm's last modulus)
//! ```
//!
//! The filter is from 0 to 1, as the plugin's percent. The algorithm is a choice of seventeen,
//! "type 1" to "type 17"; changing it sets the noise back to 0, as the plugin does, against loud
//! pops. It has no dither.
//!
//! Where it differs from the plugin: the plugin draws its noise from C's rand(), whose state is
//! shared by everything in the process that calls it, so no two runs of Surge give the same
//! noise. The port draws it from its own copy of Windows' rand() (deck_wrecka.rs's `Rand`, the
//! same numbers and distribution), so that it is the same every time. The quadratic sequence's
//! squares overflow a C int, which C leaves undefined; they wrap here, as they do on the machines
//! Surge runs on.
//!
//! Tested here (it ignores the sound, and its noise is steady and without DC, but for type 17's wandering) and with every
//! Airwindows kind in testing/tests/airwindows.rs.

use super::deck_wrecka::Rand;
use super::{Effect, Info, Parameter};

const TYPES: &[&str] = &[
    "type 1", "type 2", "type 3", "type 4", "type 5", "type 6", "type 7", "type 8", "type 9", "type 10", "type 11",
    "type 12", "type 13", "type 14", "type 15", "type 16", "type 17",
];

pub const INFO: Info = Info {
    key: "voice of the starship",
    name: "Voice Of The Starship",
    title: "Voice Of The Starship",
    category: "airwindows/noise",
    order: 210,
    about: "Airwindows' Voice Of The Starship, ported directly from Surge XT. It's a noise generator that replaces the incoming sound, from a deep space rumble like a starship's engines to a bright hiss. The algorithm sets how deep and booming it is, and the filter sets how dark it is.",
    parameters: &[
        Parameter::plain("filter", 0.5, "How bright the noise is, from 0 (a dark rumble) to 1 (open)."),
        Parameter::choice(
            "algorithm",
            0,
            TYPES,
            "The kind of noise, set by how often its random walk is pulled back to the middle. Type 1 pulls it back most often, for a bright hiss. Type 17 pulls it back least often, for a deep, booming rumble.",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(VoiceOfTheStarship::new()),
    memory: |_| size_of::<VoiceOfTheStarship>(),
};

/// The plugin's state, in its names.
pub struct VoiceOfTheStarship {
    a: f32,
    b: f32,
    noise_al: f64,
    noise_bl: f64,
    noise_cl: f64,
    noise_ar: f64,
    noise_br: f64,
    noise_cr: f64,
    position: i32,
    quadratic: i32,
    flip_l: bool,
    flip_r: bool,
    filterflip: bool,
    b_l: [f64; 11],
    b_r: [f64; 11],
    f: [f64; 11],
    last_algorithm: i32,
    rand: Rand,
    // What `begin` works out for the loop.
    cutoff: f64,
    invcutoff: f64,
    lowcut: i32,
    dcut: i32,
    rumbletrim: f64,
}

impl VoiceOfTheStarship {
    pub fn new() -> Self {
        Self {
            a: 0.5,
            b: 0.0,
            noise_al: 0.0,
            noise_bl: 0.0,
            noise_cl: 0.0,
            noise_ar: 0.0,
            noise_br: 0.0,
            noise_cr: 0.0,
            position: 99999999,
            quadratic: 0,
            flip_l: false,
            flip_r: false,
            filterflip: false,
            b_l: [0.0; 11],
            b_r: [0.0; 11],
            f: [0.0; 11],
            last_algorithm: 0,
            rand: Rand::new(),
            cutoff: 0.0,
            invcutoff: 1.0,
            lowcut: 1,
            dcut: 11,
            rumbletrim: 1.0,
        }
    }
}

impl Default for VoiceOfTheStarship {
    fn default() -> Self {
        Self::new()
    }
}

/// The plugin's moduli by algorithm, `floor(16.9 B)` from 0 to 16 (16 standing for any above 15):
/// (lowcut, dcut).
const MODULI: [(i32, i32); 17] = [
    (1, 11),
    (2, 23),
    (3, 37),
    (4, 43),
    (5, 59),
    (6, 67),
    (7, 79),
    (11, 113),
    (13, 131),
    (17, 173),
    (19, 191),
    (23, 233),
    (31, 311),
    (53, 541),
    (71, 719),
    (113, 1151),
    (1151, 11517),
];

/// The moving average over `b`, with `x` its newest.
#[inline(always)]
fn average(b: &mut [f64; 11], f: &[f64; 11], mut x: f64) -> f64 {
    for n in (1..10).rev() {
        b[n] = b[n - 1];
    }
    b[0] = x;
    x *= f[0];
    for n in 1..10 {
        x += b[n] * f[n];
    }
    x
}

impl Effect for VoiceOfTheStarship {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let a = f64::from(self.a);
        let mut cutoff = libm::pow((a * 0.89) + 0.1, 3.0);
        if cutoff > 1.0 {
            cutoff = 1.0;
        }
        self.cutoff = cutoff;
        self.invcutoff = 1.0 - cutoff;

        let mut overallscale = ((1.0 - a) * 9.0) + 1.0;
        let mut gain = overallscale;
        for slot in self.f.iter_mut().take(10) {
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
        for slot in self.f.iter_mut().take(10) {
            *slot /= overallscale;
        }

        let lowcut = libm::floor(f64::from(self.b) * 16.9) as i32;
        if self.last_algorithm != lowcut {
            self.noise_al = 0.0;
            self.noise_bl = 0.0;
            self.noise_cl = 0.0;
            self.noise_ar = 0.0;
            self.noise_br = 0.0;
            self.noise_cr = 0.0;
            self.b_l = [0.0; 11];
            self.b_r = [0.0; 11];
            self.last_algorithm = lowcut;
        }
        (self.lowcut, self.dcut) = MODULI[lowcut.clamp(0, 16) as usize];
        self.rumbletrim = libm::sqrt(f64::from(self.lowcut));
    }

    fn sample(&mut self, _left: f32, _right: f32) -> [f32; 2] {
        self.quadratic -= 1;
        if self.quadratic < 0 {
            self.position = self.position.wrapping_add(1);
            let mut quadratic = self.position.wrapping_mul(self.position);
            quadratic %= 170003;
            quadratic = quadratic.wrapping_mul(quadratic);
            quadratic %= 17011;
            quadratic = quadratic.wrapping_mul(quadratic);
            quadratic %= 1709;
            quadratic = quadratic.wrapping_mul(quadratic);
            quadratic %= self.dcut;
            quadratic = quadratic.wrapping_mul(quadratic);
            quadratic %= self.lowcut;
            self.quadratic = quadratic;
            self.flip_l = self.noise_al < 0.0;
            self.flip_r = self.noise_ar < 0.0;
        }

        if self.flip_l {
            self.noise_al += self.rand.unit();
        } else {
            self.noise_al -= self.rand.unit();
        }
        if self.flip_r {
            self.noise_ar += self.rand.unit();
        } else {
            self.noise_ar -= self.rand.unit();
        }

        let (cutoff, invcutoff) = (self.cutoff, self.invcutoff);
        let (mut input_l, mut input_r);
        if self.filterflip {
            self.noise_bl *= invcutoff;
            self.noise_bl += self.noise_al * cutoff;
            input_l = self.noise_bl;
            self.noise_br *= invcutoff;
            self.noise_br += self.noise_ar * cutoff;
            input_r = self.noise_br;
        } else {
            self.noise_cl *= invcutoff;
            self.noise_cl += self.noise_al * cutoff;
            input_l = self.noise_cl;
            self.noise_cr *= invcutoff;
            self.noise_cr += self.noise_ar * cutoff;
            input_r = self.noise_cr;
        }

        input_l = average(&mut self.b_l, &self.f, input_l);
        input_r = average(&mut self.b_r, &self.f, input_r);

        input_l *= 0.1;
        input_r *= 0.1;
        input_l *= invcutoff;
        input_r *= invcutoff;
        input_l /= self.rumbletrim;
        input_r /= self.rumbletrim;

        self.flip_l = !self.flip_l;
        self.flip_r = !self.flip_r;
        self.filterflip = !self.filterflip;
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b) = (self.a, self.b);
        *self = Self::new();
        (self.a, self.b) = (a, b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut VoiceOfTheStarship, input: f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                effect.sample(input, -input)
            })
            .collect()
    }

    #[test]
    fn it_ignores_the_sound() {
        for choice in [0, 8, 16] {
            let mut quiet = VoiceOfTheStarship::new();
            let mut loud = VoiceOfTheStarship::new();
            for effect in [&mut quiet, &mut loud] {
                effect.set(1, Parameter::choice_value(TYPES, choice));
            }
            assert_eq!(run(&mut quiet, 0.0, 4800), run(&mut loud, 0.9, 4800));
        }
    }

    #[test]
    fn its_noise_is_steady_and_without_dc() {
        // Type 17's walk is pulled back so rarely that it wanders, as the plugin's does.
        for choice in [0, 4, 8] {
            let mut effect = VoiceOfTheStarship::new();
            effect.set(1, Parameter::choice_value(TYPES, choice));
            let out = run(&mut effect, 0.0, 96_000);
            let half = |range: std::ops::Range<usize>| {
                let n = range.len() as f64;
                let mean = out[range.clone()].iter().map(|s| f64::from(s[0])).sum::<f64>() / n;
                let rms = (out[range].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>() / n).sqrt();
                (mean, rms)
            };
            let (mean_a, rms_a) = half(0..48_000);
            let (mean_b, rms_b) = half(48_000..96_000);
            assert!(rms_a > 1e-3 && rms_b > 1e-3, "{choice} {rms_a} {rms_b}");
            assert!((rms_a / rms_b).ln().abs() < 1.0, "{choice} {rms_a} {rms_b}");
            assert!(mean_a.abs() < rms_a && mean_b.abs() < rms_b, "{choice} {mean_a} {mean_b}");
        }
    }
}
