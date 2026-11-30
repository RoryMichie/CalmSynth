//! Air, Airwindows' extreme treble boost and cut, ported from Surge's copy
//! (libs/airwindows/src/Air.h, Air.cpp, AirProc.cpp; MIT, Chris Johnson).
//!
//! Three very high shelves made not of conventional filters but of the differences between
//! neighbouring samples, kept in pairs or threes of accumulators that take turns: one in a cycle
//! of three samples (about 15 kHz at 44.1 kHz), one in a cycle of four, two pairs alternating on
//! alternate samples (about 11 kHz), and one in a cycle of two (about 22 kHz). Each accumulator
//! is divided by the resonance's `filterQ` every sample; each stage's output is added to the
//! sound.
//!
//! ```text
//! factor = prev - x
//! the stage's accumulator in turn += factor, its neighbour -= factor
//! correction += accumulator * intensity
//! accumulators /= filterQ                     (pairs also drawn 1/256 towards each other)
//! intensities: 22 kHz -2 (2A - 1)^3, 15 kHz -(2B - 1)^3, 11 kHz -(2C - 1)^3 / 2
//! filterQ = 2.1 - D
//! ```
//!
//! As in the plugin, the "22 kHz" control sets the stage in a cycle of two samples, and the
//! "11 kHz" one the stage whose two pairs take turns, though the plugin's comments name them the
//! other way round.
//!
//! Output is a plain level from 0 to 1 (the plugin shows it in dB, minus infinity at 0), heard
//! only below 1.
//!
//! Tested here (at its defaults it is the sound; the 22 kHz control moves a tone at half the
//! sample rate a long way and a low one hardly at all) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "air",
    name: "Air",
    title: "Air",
    category: "airwindows/filter",
    order: 400,
    about: "Airwindows' Air, ported directly from Surge XT. It's a treble control for the very top of the sound. It has three shelves around 11, 15, and 22 kHz, made from the differences between samples rather than ordinary filters. It adds sheen and openness, or removes harshness, without affecting the rest of the sound.",
    parameters: &[
        Parameter::plain(
            "22 khz",
            0.5,
            "The very top, from 0 (a boost, +100%) through 0.5 (unchanged) to 1 (a cut, -100%).",
        ),
        Parameter::plain(
            "15 khz",
            0.5,
            "The upper treble, from 0 (a boost, +100%) through 0.5 (unchanged) to 1 (a cut, -100%).",
        ),
        Parameter::plain(
            "11 khz",
            0.5,
            "The lower air band, from 0 (a boost, +100%) through 0.5 (unchanged) to 1 (a cut, -100%).",
        ),
        Parameter::plain("resonance", 0.0, "How much the shelves resonate, from 0 (smooth) to 1 (sharp)."),
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 (silent) to 1 (unchanged). The plugin shows it in dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |_| Box::new(Air::new()),
    memory: |_| size_of::<Air>(),
};

/// One channel's accumulators, in the plugin's names.
#[derive(Clone, Copy, Default)]
struct Channel {
    air_prev_a: f64,
    air_even_a: f64,
    air_odd_a: f64,
    air_prev_b: f64,
    air_even_b: f64,
    air_odd_b: f64,
    air_prev_c: f64,
    air_even_c: f64,
    air_odd_c: f64,
    triplet_prev: f64,
    triplet_mid: f64,
    triplet_a: f64,
    triplet_b: f64,
    triplet_c: f64,
}

/// The plugin's state.
pub struct Air {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    f: f32,
    left: Channel,
    right: Channel,
    flip_a: bool,
    flip_b: bool,
    flop: bool,
    count: i32,
    // What `begin` works out for the loop.
    hi_intensity: f64,
    tripletintensity: f64,
    air_intensity: f64,
    filter_q: f64,
    output: f64,
    wet: f64,
    dry: f64,
}

impl Air {
    pub fn new() -> Self {
        Self {
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 0.0,
            e: 1.0,
            f: 1.0,
            left: Channel::default(),
            right: Channel::default(),
            flip_a: false,
            flip_b: false,
            flop: false,
            count: 1,
            hi_intensity: 0.0,
            tripletintensity: 0.0,
            air_intensity: 0.0,
            filter_q: 2.1,
            output: 1.0,
            wet: 1.0,
            dry: 0.0,
        }
    }
}

impl Default for Air {
    fn default() -> Self {
        Self::new()
    }
}

/// One pair's turn: `on` the accumulator whose turn it is, `off` its neighbour. Returns the
/// stage's correction; the pair is then divided by `q`, odd first, as the plugin has it.
#[inline(always)]
fn pair(prev: &mut f64, even: &mut f64, odd: &mut f64, even_turn: bool, x: f64, intensity: f64, q: f64) -> f64 {
    let mut factor = *prev - x;
    if even_turn {
        *even += factor;
        *odd -= factor;
        factor = *even * intensity;
    } else {
        *odd += factor;
        *even -= factor;
        factor = *odd * intensity;
    }
    *odd = (*odd - ((*odd - *even) / 256.0)) / q;
    *even = (*even - ((*even - *odd) / 256.0)) / q;
    *prev = x;
    factor
}

impl Air {
    #[inline(always)]
    fn channel(&self, ch: &mut Channel, x: f64) -> f64 {
        let q = self.filter_q;
        let mut correction = 0.0;
        let mut factor = ch.triplet_prev - x;
        let (on, behind) = match self.count {
            1 => (&mut ch.triplet_a, &mut ch.triplet_c),
            2 => (&mut ch.triplet_b, &mut ch.triplet_a),
            _ => (&mut ch.triplet_c, &mut ch.triplet_b),
        };
        *on += factor;
        *behind -= factor;
        factor = *on * self.tripletintensity;
        ch.triplet_prev = ch.triplet_mid;
        ch.triplet_mid = x;
        ch.triplet_a /= q;
        ch.triplet_b /= q;
        ch.triplet_c /= q;
        correction += factor;

        if self.flop {
            correction +=
                pair(&mut ch.air_prev_a, &mut ch.air_even_a, &mut ch.air_odd_a, self.flip_a, x, self.air_intensity, q);
        } else {
            correction +=
                pair(&mut ch.air_prev_b, &mut ch.air_even_b, &mut ch.air_odd_b, self.flip_b, x, self.air_intensity, q);
        }
        correction +=
            pair(&mut ch.air_prev_c, &mut ch.air_even_c, &mut ch.air_odd_c, self.flop, x, self.hi_intensity, q);

        let mut x = x + correction;
        if self.output < 1.0 {
            x *= self.output;
        }
        x
    }
}

impl Effect for Air {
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
        self.hi_intensity = -libm::pow((f64::from(self.a) * 2.0) - 1.0, 3.0) * 2.0;
        self.tripletintensity = -libm::pow((f64::from(self.b) * 2.0) - 1.0, 3.0);
        self.air_intensity = -libm::pow((f64::from(self.c) * 2.0) - 1.0, 3.0) / 2.0;
        self.filter_q = 2.1 - f64::from(self.d);
        self.output = f64::from(self.e);
        self.wet = f64::from(self.f);
        self.dry = 1.0 - self.wet;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_l = f64::from(left);
        let dry_r = f64::from(right);
        if self.count < 1 || self.count > 3 {
            self.count = 1;
        }
        let (mut l_ch, mut r_ch) = (self.left, self.right);
        let mut input_l = self.channel(&mut l_ch, dry_l);
        let mut input_r = self.channel(&mut r_ch, dry_r);
        (self.left, self.right) = (l_ch, r_ch);
        self.count += 1;
        if self.flop {
            self.flip_a = !self.flip_a;
        } else {
            self.flip_b = !self.flip_b;
        }
        self.flop = !self.flop;

        if self.wet < 1.0 {
            input_l = (dry_l * self.dry) + (input_l * self.wet);
            input_r = (dry_r * self.dry) + (input_r * self.wet);
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e, f) = (self.a, self.b, self.c, self.d, self.e, self.f);
        *self = Self::new();
        (self.a, self.b, self.c, self.d, self.e, self.f) = (a, b, c, d, e, f);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(air: &mut Air, n: usize, x: impl Fn(usize) -> f32) -> f64 {
        let mut sum = 0.0;
        for t in 0..n {
            if t % 4 == 0 {
                air.begin();
            }
            let y = air.sample(x(t), x(t))[0];
            if t >= n / 2 {
                sum += f64::from(y).powi(2);
            }
        }
        sum / (n / 2) as f64
    }

    #[test]
    fn at_its_defaults_it_is_the_sound_and_the_top_control_moves_only_the_top() {
        let mut air = Air::new();
        air.begin();
        for x in [0.5f32, -0.25, 0.1] {
            assert_eq!(air.sample(x, x), [x, x]);
        }
        // A tone at half the sample rate, at a level of 0.01, is moved a long way; a low one
        // (at about 7 Hz) is all but untouched, as the stages work on differences of samples.
        let nyquist = |t: usize| if t % 2 == 0 { 0.1 } else { -0.1 };
        let low = |t: usize| libm::sinf(t as f32 * 0.001) * 0.1;
        for a in [0.0, 1.0] {
            let mut air = Air::new();
            air.set(0, a);
            let top = level(&mut air, 4000, nyquist);
            assert!((top / 0.01).log10().abs() > 0.3, "{a} {top}");
            let mut air = Air::new();
            air.set(0, a);
            let bottom = level(&mut air, 40_000, low);
            assert!((bottom / 0.005 - 1.0).abs() < 0.1, "{a} {bottom}");
        }
    }
}
