//! Unbox, Airwindows' distortion that keeps only the low, slow part of what it adds (UnBox),
//! ported from Surge's copy (libs/airwindows/src/UnBox.h, UnBox.cpp, UnBoxProc.cpp; MIT, Chris
//! Johnson).
//!
//! The sound is smoothed by two moving averages of up to five samples, raised by the amount,
//! put through Spiral's curve (`sin(x |x|) / |x|`, clipped where it peaks), and brought back
//! down. What that changed, against the sound, is averaged over up to ten samples and high
//! passed by two one-pole filters at a very low corner, and then taken from the sound. So it
//! takes away only the part of the distortion that is neither very high nor very low: the
//! "boxy" midrange of a saturated sound, unboxing it, and adds the rest.
//!
//! ```text
//! unbox = (B + 1)^2;  input gain 2A;  output gain 2C
//! e: unbox taps of 1, the last a remainder, over max(unbox, 1)     (averaging 1 to 4 samples)
//! f: 2 unbox taps likewise over max(2 unbox, 1)                   (averaging 2 to 8 samples)
//! s = average_e(average_e(x));  s = curve(clamp(s unbox, 1.2533)) / unbox
//! d = average_f(x - s);  d -= lowpass(d) twice,  corner 0.00052 unbox / overallscale
//! y = (x - d) 2C
//! ```
//!
//! Input and output are plain levels from 0 to 1 (the plugin shows `2 A` and `2 C` in dB).
//!
//! Tested here (at its defaults a quiet sound comes through almost as it went in; the output
//! level is a plain gain) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "unbox",
    name: "Unbox",
    title: "Unbox",
    category: "airwindows/saturation",
    order: 395,
    about: "Airwindows' Unbox, as Surge XT carries it: distorts the sound and keeps only part of what the distortion changed, taking away the boxy, closed-in quality of a saturated sound while keeping its weight. Opens up and warms a sound in an unusual way.",
    parameters: &[
        Parameter::plain(
            "input",
            0.5,
            "The level going in, from 0, silent, through 0.5, as it comes, to 1, doubled (the plugin shows it in dB).",
        ),
        Parameter::plain("amount", 0.0, "How hard it is driven and how far it averages, from 0 to 1."),
        Parameter::plain(
            "output",
            0.5,
            "The level coming out, from 0, silent, through 0.5, as it comes, to 1, doubled (the plugin shows it in dB).",
        ),
    ],
    flush_denormals: false,
    make: |rate| Box::new(UnBox::new(rate)),
    memory: |_| size_of::<UnBox>(),
};

/// One channel's state, in the plugin's names.
#[derive(Clone, Copy, Default)]
struct Channel {
    a: [f64; 5],
    b: [f64; 5],
    c: [f64; 11],
    iir_sample_a: f64,
    iir_sample_b: f64,
}

/// The plugin's state.
pub struct UnBox {
    sample_rate: f64,
    pa: f32,
    pb: f32,
    pc: f32,
    left: Channel,
    right: Channel,
    e: [f64; 5],
    f: [f64; 11],
    // What `begin` works out for the loop.
    input: f64,
    unbox: f64,
    iir_amount: f64,
    output: f64,
}

/// Taps of 1 for as much of `treble` as there is, the last its remainder, scaled by `treble`
/// (at least 1), as the plugin sets them.
fn taps(weights: &mut [f64], count: usize, treble: f64) {
    let mut gain = treble;
    for w in weights.iter_mut().take(count) {
        if gain > 1.0 {
            *w = 1.0;
            gain -= 1.0;
        } else {
            *w = gain;
            gain = 0.0;
        }
    }
    let treble = if treble < 1.0 { 1.0 } else { treble };
    for w in weights.iter_mut().take(count) {
        *w /= treble;
    }
}

/// A moving average by `weights` of `x` and the samples before it in `history`.
#[inline(always)]
fn average(history: &mut [f64], weights: &[f64], count: usize, x: f64) -> f64 {
    history.copy_within(0..count - 1, 1);
    history[0] = x;
    let mut y = x * weights[0];
    for k in 1..count {
        y += history[k] * weights[k];
    }
    y
}

impl UnBox {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            pa: 0.5,
            pb: 0.0,
            pc: 0.5,
            left: Channel::default(),
            right: Channel::default(),
            e: [0.0; 5],
            f: [0.0; 11],
            input: 1.0,
            unbox: 1.0,
            iir_amount: 0.0,
            output: 1.0,
        }
    }

    #[inline(always)]
    fn channel(&self, ch: &mut Channel, x: f64) -> f64 {
        let mut x = x;
        if self.input != 1.0 {
            x *= self.input;
        }
        let dry = x;
        x = average(&mut ch.a, &self.e, 5, x);
        x = average(&mut ch.b, &self.e, 5, x);
        x *= self.unbox;
        x = x.clamp(-1.2533141373155, 1.2533141373155);
        x = libm::sin(x * x.abs()) / if x == 0.0 { 1.0 } else { x.abs() };
        x /= self.unbox;

        let mut acc = average(&mut ch.c, &self.f, 10, dry - x);
        let amount = self.iir_amount;
        ch.iir_sample_a = (ch.iir_sample_a * (1.0 - amount)) + (acc * amount);
        acc -= ch.iir_sample_a;
        ch.iir_sample_b = (ch.iir_sample_b * (1.0 - amount)) + (acc * amount);
        acc -= ch.iir_sample_b;

        let mut y = dry - acc;
        if self.output != 1.0 {
            y *= self.output;
        }
        y
    }
}

impl Effect for UnBox {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.pa = value,
            1 => self.pb = value,
            2 => self.pc = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let overallscale = super::common::overallscale(self.sample_rate);
        self.input = f64::from(self.pa) * 2.0;
        let mut unbox = f64::from(self.pb) + 1.0;
        unbox *= unbox;
        self.unbox = unbox;
        self.iir_amount = (unbox * 0.00052) / overallscale;
        self.output = f64::from(self.pc) * 2.0;
        taps(&mut self.e, 5, unbox);
        taps(&mut self.f, 10, unbox * 2.0);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let (mut l_ch, mut r_ch) = (self.left, self.right);
        let l = self.channel(&mut l_ch, f64::from(left));
        let r = self.channel(&mut r_ch, f64::from(right));
        (self.left, self.right) = (l_ch, r_ch);
        [l as f32, r as f32]
    }

    fn clear(&mut self) {
        let (a, b, c) = (self.pa, self.pb, self.pc);
        *self = Self::new(self.sample_rate);
        (self.pa, self.pb, self.pc) = (a, b, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(unbox: &mut UnBox, input: impl Fn(usize) -> f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    unbox.begin();
                }
                unbox.sample(input(t), input(t))[0]
            })
            .collect()
    }

    #[test]
    fn quiet_it_is_nearly_the_sound_and_the_output_is_a_gain() {
        // At its defaults the averages are a single tap and the curve near straight: a quiet
        // sound loses only the cube of itself, filtered.
        let input = |t: usize| libm::sinf(t as f32 * 0.05) * 0.01;
        let out = run(&mut UnBox::new(44_100.0), input, 4000);
        for (t, y) in out.iter().enumerate() {
            assert!((y - input(t)).abs() < 1e-5, "{t}");
        }
        // The output at 0.25 halves it, exactly.
        let mut half = UnBox::new(44_100.0);
        half.set(2, 0.25);
        let halved = run(&mut half, input, 4000);
        for (a, b) in out.iter().zip(&halved) {
            assert_eq!((f64::from(*a) * 0.5) as f32, *b);
        }
    }
}
