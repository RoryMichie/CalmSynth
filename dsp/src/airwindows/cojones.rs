//! Cojones, Airwindows' splitter of a sound into its breath, its edge, and its body, ported from
//! Surge's copy (libs/airwindows/src/Cojones.h, Cojones.cpp, CojonesProc.cpp; MIT, Chris
//! Johnson).
//!
//! It follows the sound by its slope: each sample's difference from the last, and the averages
//! of the last two to six differences. Of these it keeps the two smallest in a running search
//! (the plain difference, then each average smaller than the one before), and steps a smoothed
//! copy of the sound by their mean. That smoothed copy is the body; what it misses, less the
//! three-sample average slope, is the "cojones", the edge and grit; the three-sample average
//! slope is the breath. Each is set from nothing to twice as much and they are summed.
//!
//! ```text
//! diff[0] = x - smoothed;  average[k] = (diff[0] + ... + diff[k + 1]) / (k + 2)
//! smoothed += mean of the two smallest found
//! y = 2C smoothed + 2B ((x - smoothed) - average[1]) + 2A average[1]
//! ```
//!
//! Then the output level (heard below 1) and the mix. Output is a plain level from 0 to 1 (the
//! plugin shows it in dB, minus infinity at 0).
//!
//! Tested here (at its defaults the three parts sum to the sound; with only the body, the
//! highest frequencies are smoothed away) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "cojones",
    name: "Cojones",
    title: "Cojones",
    category: "airwindows/saturation",
    order: 290,
    about: "Airwindows' Cojones, ported directly from Surge XT. It splits a sound into its breathiness, its edge and grit, and its smooth body, by following how steeply the wave moves. You can turn each part up or down. It's a strange tone shaper for bringing out the bite of a sound or rounding it off.",
    parameters: &[
        Parameter::plain(
            "breathy",
            0.5,
            "The breath, which is the averaged slope of the sound, from 0 (none) through 0.5 (unchanged) to 1 (doubled).",
        ),
        Parameter::plain(
            "cojones",
            0.5,
            "The edge and grit that the smoothing misses, from 0 (none) through 0.5 (unchanged) to 1 (doubled).",
        ),
        Parameter::plain(
            "body",
            0.5,
            "The smooth body of the sound, from 0 (none) through 0.5 (unchanged) to 1 (doubled).",
        ),
        Parameter::plain(
            "output",
            1.0,
            "The output level, from 0 (silent) to 1 (unchanged). The plugin shows it in dB.",
        ),
        Parameter::plain("mix", 1.0, "How much of the effect is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |_| Box::new(Cojones::new()),
    memory: |_| size_of::<Cojones>(),
};

/// One channel's state, in the plugin's names.
#[derive(Clone, Copy, Default)]
struct Channel {
    stored: [f64; 2],
    diff: [f64; 6],
}

/// The plugin's state.
pub struct Cojones {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    e: f32,
    left: Channel,
    right: Channel,
    // What `begin` works out for the loop.
    breathy: f64,
    cojones: f64,
    body: f64,
    output: f64,
    wet: f64,
}

impl Cojones {
    pub fn new() -> Self {
        Self {
            a: 0.5,
            b: 0.5,
            c: 0.5,
            d: 1.0,
            e: 1.0,
            left: Channel::default(),
            right: Channel::default(),
            breathy: 1.0,
            cojones: 1.0,
            body: 1.0,
            output: 1.0,
            wet: 1.0,
        }
    }

    #[inline(always)]
    fn channel(&self, ch: &mut Channel, x: f64) -> f64 {
        ch.stored[1] = ch.stored[0];
        ch.stored[0] = x;
        ch.diff.copy_within(0..5, 1);
        ch.diff[0] = ch.stored[0] - ch.stored[1];

        let mut average = [0.0f64; 5];
        average[0] = ch.diff[0] + ch.diff[1];
        for k in 1..5 {
            average[k] = average[k - 1] + ch.diff[k + 1];
        }
        for (k, a) in average.iter_mut().enumerate() {
            *a /= (k + 2) as f64;
        }

        let mut mean_a = ch.diff[0];
        let mut mean_b = ch.diff[0];
        for k in (0..5).rev() {
            if average[k].abs() < mean_b.abs() {
                mean_a = mean_b;
                mean_b = average[k];
            }
        }
        let mean_out = (mean_a + mean_b) / 2.0;
        ch.stored[0] = ch.stored[1] + mean_out;

        let mut output = ch.stored[0] * self.body;
        output += ((x - ch.stored[0]) - average[1]) * self.cojones;
        output += average[1] * self.breathy;
        output
    }
}

impl Default for Cojones {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for Cojones {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            4 => self.e = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.breathy = f64::from(self.a) * 2.0;
        self.cojones = f64::from(self.b) * 2.0;
        self.body = f64::from(self.c) * 2.0;
        self.output = f64::from(self.d);
        self.wet = f64::from(self.e);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_l = f64::from(left);
        let dry_r = f64::from(right);
        let (mut l, mut r) = (self.left, self.right);
        let mut input_l = self.channel(&mut l, dry_l);
        let mut input_r = self.channel(&mut r, dry_r);
        (self.left, self.right) = (l, r);
        if self.output < 1.0 {
            input_l *= self.output;
            input_r *= self.output;
        }
        if self.wet < 1.0 {
            input_l = (input_l * self.wet) + (dry_l * (1.0 - self.wet));
            input_r = (input_r * self.wet) + (dry_r * (1.0 - self.wet));
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c, d, e) = (self.a, self.b, self.c, self.d, self.e);
        *self = Self::new();
        (self.a, self.b, self.c, self.d, self.e) = (a, b, c, d, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cojones: &mut Cojones, input: impl Fn(usize) -> f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    cojones.begin();
                }
                cojones.sample(input(t), input(t))[0]
            })
            .collect()
    }

    #[test]
    fn at_its_defaults_the_parts_sum_to_the_sound_and_the_body_alone_is_smooth() {
        // Body + (x - body - breath) + breath: the sound, to rounding.
        let mut cojones = Cojones::new();
        let input = |t: usize| libm::sinf(t as f32 * 0.37) * 0.5 + libm::sinf(t as f32 * 2.9) * 0.2;
        for (t, y) in run(&mut cojones, input, 4000).iter().enumerate() {
            assert!((y - input(t)).abs() < 1e-6, "{t}");
        }
        // The body alone, against a tone at half the sample rate: smoothed down.
        let mut cojones = Cojones::new();
        cojones.set(0, 0.0);
        cojones.set(1, 0.0);
        let high = run(&mut cojones, |t| if t % 2 == 0 { 0.5 } else { -0.5 }, 4000);
        let most = high[2000..].iter().fold(0.0f32, |m, y| m.max(y.abs()));
        assert!(most < 0.35, "{most}");
    }
}
