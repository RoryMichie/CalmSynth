//! Airwindows Noise (Noise in Airwindows' own list), a noise generator that the sound coming in
//! shapes, ported from Surge's copy (libs/airwindows/src/Noise.h, Noise.cpp, NoiseProc.cpp; MIT,
//! Chris Johnson). Named "Airwindows Noise" here because CalmSynth already has a noise.
//!
//! A random walk, pulled back towards 0 at moments set by a scrambled quadratic sequence (the low
//! cut and its shape: how often and how irregularly), is low passed by a one-pole filter whose
//! cutoff follows a random envelope of the input (surge), so that the noise opens up with the
//! sound and closes in silence; its rumble is taken out, and it is blended with the dry sound and
//! put through a short moving average, the distance, that dulls the highs of both.
//!
//! ```text
//! surge moves towards |x| by a random share each sample (falling by decay = 0.001 (1 - D)^3,
//!     or 0.1 at D = 0)
//! cutoff = (3.5 A surge)^5, at most 1
//! walk += or -= rand() / RAND_MAX, its direction flipped every sample, and set towards 0 when
//!     the quadratic sequence comes round (its moduli from C, 3 to 1151, and B, 1 to 23)
//! noise = the walk through two one-poles at cutoff in turn, less its rumble (cutoff 0.0175 A)
//! out = noise F / 100 + x (1 - F), through a moving average over 1 + 9 E samples
//! ```
//!
//! All six parameters are from 0 to 1, as the plugin's percent. It has no dither.
//!
//! Where it differs from the plugin: the plugin draws its noise from C's rand(), whose state is
//! shared by everything in the process that calls it, so no two runs of Surge give the same
//! noise. The port draws it from its own copy of Windows' rand() (deck_wrecka.rs's `Rand`, the
//! same numbers and distribution), so that it is the same every time. The quadratic sequence's
//! squares overflow a C int, which C leaves undefined; they wrap here, as they do on the machines
//! Surge runs on.
//!
//! Tested here (at mix 0 and distance 0 it is the sound, the distance alone is its moving average,
//! and the noise is louder with a louder sound) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::deck_wrecka::Rand;
use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "airwindows noise",
    name: "Airwindows Noise",
    title: "Airwindows Noise",
    category: "airwindows/noise",
    order: 200,
    about: "Airwindows' Noise, ported directly from Surge XT. It's a noise controlled by the input sound. The noise gets brighter as the sound gets louder, and stops when the sound is silent. It ranges from a soft hiss to a rumbling, crackling texture. The noise is blended with the sound, and a distance control dulls both of them.",
    parameters: &[
        Parameter::plain(
            "high cut",
            0.5,
            "How bright the noise can get as the sound gets louder, from 0 (dark) to 1 (bright).",
        ),
        Parameter::plain(
            "low cut",
            0.5,
            "How strongly the noise is kept from drifting into a low rumble, from 0 to 1. Higher values let more low end through.",
        ),
        Parameter::plain(
            "low cut shape",
            0.5,
            "How irregular the low cut's effect is, from 0 to 1. It changes the noise's texture.",
        ),
        Parameter::plain(
            "decay",
            1.0,
            "How slowly the noise fades after the sound gets quieter, from 0 (it lingers) to 1 (it follows immediately).",
        ),
        Parameter::plain(
            "distance",
            0.0,
            "How far away everything sounds, from 0 to 1. It dulls the highs of both the sound and the noise.",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the noise is in the output, from 0 (only the dry sound) to 1 (only the noise).",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(Noise::new()),
    memory: |_| size_of::<Noise>(),
};

/// The plugin's state, in its names.
pub struct Noise {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f_param: f32,
    noise_al: f64,
    noise_bl: f64,
    noise_cl: f64,
    rumble_al: f64,
    rumble_bl: f64,
    surge_l: f64,
    noise_ar: f64,
    noise_br: f64,
    noise_cr: f64,
    rumble_ar: f64,
    rumble_br: f64,
    surge_r: f64,
    position: i32,
    quadratic: i32,
    flip_l: bool,
    flip_r: bool,
    filterflip: bool,
    b_l: [f64; 11],
    b_r: [f64; 11],
    f: [f64; 11],
    rand: Rand,
    // What `begin` works out for the loop.
    cutofftarget: f64,
    rumblecutoff: f64,
    dcut: i32,
    lowcut: i32,
    decay: f64,
    wet: f64,
    dry: f64,
}

impl Noise {
    pub fn new() -> Self {
        Self {
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 1.0,
            e: 0.0,
            f_param: 1.0,
            noise_al: 0.0,
            noise_bl: 0.0,
            noise_cl: 0.0,
            rumble_al: 0.0,
            rumble_bl: 0.0,
            surge_l: 0.0,
            noise_ar: 0.0,
            noise_br: 0.0,
            noise_cr: 0.0,
            rumble_ar: 0.0,
            rumble_br: 0.0,
            surge_r: 0.0,
            position: 99999999,
            quadratic: 0,
            flip_l: false,
            flip_r: false,
            filterflip: false,
            b_l: [0.0; 11],
            b_r: [0.0; 11],
            f: [0.0; 11],
            rand: Rand::new(),
            cutofftarget: 0.0,
            rumblecutoff: 0.0,
            dcut: 3,
            lowcut: 1,
            decay: 0.0,
            wet: 0.0,
            dry: 0.0,
        }
    }
}

impl Default for Noise {
    fn default() -> Self {
        Self::new()
    }
}

/// The plugin's moduli for its low cut shape, by `floor(38 C)` from 2 to 37 (3 below, 1151
/// above).
const DCUT: [i32; 36] = [
    5, 7, 11, 13, 17, 19, 23, 27, 31, 53, 71, 113, 131, 173, 191, 233, 293, 311, 373, 419, 431, 479, 541, 593, 613,
    673, 719, 733, 797, 839, 907, 971, 1013, 1031, 1087, 1091,
];

/// The surge, the random envelope, moved towards `level`; and the cutoff it gives.
#[inline(always)]
fn follow(surge: &mut f64, level: f64, decay: f64, cutofftarget: f64, rand: &mut Rand) -> (f64, f64) {
    if *surge < level {
        *surge += rand.unit() * (level - *surge);
        if *surge > 1.0 {
            *surge = 1.0;
        }
    } else {
        *surge -= rand.unit() * (*surge - level) * decay;
        if *surge < 0.0 {
            *surge = 0.0;
        }
    }
    let mut cutoff = libm::pow(cutofftarget * *surge, 5.0);
    if cutoff > 1.0 {
        cutoff = 1.0;
    }
    (cutoff, 1.0 - cutoff)
}

/// The distance's moving average over `b`, with `x` its newest.
#[inline(always)]
fn distance(b: &mut [f64; 11], f: &[f64; 11], x: f64) -> f64 {
    for n in (1..10).rev() {
        b[n] = b[n - 1];
    }
    b[0] = x;
    let mut accumulator = x;
    accumulator *= f[0];
    for n in 1..10 {
        accumulator += b[n] * f[n];
    }
    let correction = x - accumulator;
    x - correction
}

impl Effect for Noise {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            5 => self.f_param = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.cutofftarget = f64::from(self.a) * 3.5;
        self.rumblecutoff = self.cutofftarget * 0.005;
        let highpass = f64::from(self.c) * 38.0;
        let lowcut = libm::floor(highpass) as i32;
        self.dcut = match lowcut {
            l if l > 37 => 1151,
            l if l < 2 => 3,
            l => DCUT[(l - 2) as usize],
        };
        let highpass = f64::from(self.b) * 22.0;
        self.lowcut = (libm::floor(highpass) + 1.0) as i32;

        let mut decay = 0.001 - ((1.0 - libm::pow(1.0 - f64::from(self.d), 3.0)) * 0.001);
        if decay == 0.001 {
            decay = 0.1;
        }
        self.decay = decay;
        let mut wet = f64::from(self.f_param);
        self.dry = 1.0 - wet;
        wet *= 0.01;
        self.wet = wet;

        let mut overallscale = (f64::from(self.e) * 9.0) + 1.0;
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
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let dry_l = input_l;
        let dry_r = input_r;

        let (cutoff_l, invcutoff_l) =
            follow(&mut self.surge_l, input_l.abs(), self.decay, self.cutofftarget, &mut self.rand);
        let (cutoff_r, invcutoff_r) =
            follow(&mut self.surge_r, input_r.abs(), self.decay, self.cutofftarget, &mut self.rand);

        self.flip_l = !self.flip_l;
        self.flip_r = !self.flip_r;
        self.filterflip = !self.filterflip;
        self.quadratic -= 1;
        if self.quadratic < 0 {
            self.position = self.position.wrapping_add(1);
            let mut quadratic = self.position.wrapping_mul(self.position);
            quadratic %= 170003;
            quadratic = quadratic.wrapping_mul(quadratic);
            quadratic %= 17011;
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

        let rumblecutoff = self.rumblecutoff;
        if self.filterflip {
            self.noise_bl *= invcutoff_l;
            self.noise_bl += self.noise_al * cutoff_l;
            input_l = self.noise_bl + self.noise_cl;
            self.rumble_al *= 1.0 - rumblecutoff;
            self.rumble_al += input_l * rumblecutoff;

            self.noise_br *= invcutoff_r;
            self.noise_br += self.noise_ar * cutoff_r;
            input_r = self.noise_br + self.noise_cr;
            self.rumble_ar *= 1.0 - rumblecutoff;
            self.rumble_ar += input_r * rumblecutoff;
        } else {
            self.noise_cl *= invcutoff_l;
            self.noise_cl += self.noise_al * cutoff_l;
            input_l = self.noise_bl + self.noise_cl;
            self.rumble_bl *= 1.0 - rumblecutoff;
            self.rumble_bl += input_l * rumblecutoff;

            self.noise_cr *= invcutoff_r;
            self.noise_cr += self.noise_ar * cutoff_r;
            input_r = self.noise_br + self.noise_cr;
            self.rumble_br *= 1.0 - rumblecutoff;
            self.rumble_br += input_r * rumblecutoff;
        }

        input_l -= self.rumble_al + self.rumble_bl;
        input_l *= 1.0 - rumblecutoff;
        input_r -= self.rumble_ar + self.rumble_br;
        input_r *= 1.0 - rumblecutoff;

        input_l *= self.wet;
        input_l += dry_l * self.dry;
        input_r *= self.wet;
        input_r += dry_r * self.dry;

        input_l = distance(&mut self.b_l, &self.f, input_l);
        input_r = distance(&mut self.b_r, &self.f, input_r);
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e, f) = (self.a, self.b, self.c, self.d, self.e, self.f_param);
        *self = Self::new();
        (self.a, self.b, self.c, self.d, self.e, self.f_param) = (a, b, c, d, e, f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Noise, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = input(t);
                effect.sample(x, x)
            })
            .collect()
    }

    #[test]
    fn at_mix_0_it_is_the_sound_and_the_distance_its_moving_average() {
        let input = |t: usize| libm::sinf(t as f32 * 0.05) * 0.5;
        let mut effect = Noise::new();
        effect.set(5, 0.0);
        for (t, s) in run(&mut effect, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
        // At distance 1, the mean of the last ten samples.
        let mut effect = Noise::new();
        effect.set(5, 0.0);
        effect.set(4, 1.0);
        let out = run(&mut effect, input, 4800);
        for t in 10..4800 {
            let mean = (t - 9..=t).map(|u| f64::from(input(u))).sum::<f64>() / 10.0;
            assert!((f64::from(out[t][0]) - mean).abs() < 1e-6, "{t}");
        }
    }

    #[test]
    fn a_louder_sound_makes_louder_noise() {
        let level = |amplitude: f32| {
            let mut effect = Noise::new();
            let out = run(&mut effect, |t| libm::sinf(t as f32 * 0.05) * amplitude, 48_000);
            out[24_000..].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>()
        };
        let (quiet, loud) = (level(0.1), level(0.9));
        assert!(quiet > 0.0 && loud > 10.0 * quiet, "{quiet} {loud}");
    }
}
