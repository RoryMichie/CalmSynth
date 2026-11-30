//! Bit Glitter, Airwindows' crude old sampler (BitGlitter), ported from Surge's copy
//! (libs/airwindows/src/BitGlitter.h, BitGlitter.cpp, BitGlitterProc.cpp; MIT, Chris Johnson).
//!
//! The sound, raised by the input gain and clipped, goes through a sine saturator, and then two
//! sample rate reducers at once, each holding a sample until its phase passes 1 and softening the
//! edge, each quantising to a fixed step: one on the sound itself, the other on the average of
//! this sample and the last (a crude half-sample interpolation) at the golden ratio's rate of the
//! first. The two are averaged, darkened by an average with the last output to the extent of the
//! mix, raised by the makeup gain, and mixed.
//!
//! ```text
//! ingain = 10^((36 A - 18) / 14)                 A shown as -18 to 18 dB; outgain likewise from C
//! x = clamp(x ingain, -1, 1) 1.2533141373155;  x = sin(x |x|) / |x|
//! divvy = int(((1 + B)^7 + 2) overallscale)      samples per held sample
//! rateA = 1 / divvy;  rateB = 1.61803398875 / divvy
//! steps 0.0016666666666667 and 0.0026666666666667, counted towards 0, then times 1 - step
//! ```
//!
//! Input gain and makeup gain are in dB as the plugin shows them, `A = (dB + 18) / 36`, though
//! the plugin's gain is `10^(dB / 14)`, a little more than the dB it shows.
//!
//! The plugin never updates its last input sample (`lastSampleL`), so each new held sample is
//! the input itself scaled by `1 - position`, not a blend with the one before; so it is here.
//!
//! Tested here (silence stays silence; the output takes only multiples of the fixed steps'
//! levels) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter, Unit};

const DB: Unit = Unit::Natural {
    unit: "dB",
    lowest: -18.0,
    highest: 18.0,
    to_plain: |db| (db + 18.0) / 36.0,
    from_plain: |a| (a * 36.0) - 18.0,
};

pub const INFO: Info = Info {
    key: "bit glitter",
    name: "Bit Glitter",
    title: "Bit Glitter",
    category: "airwindows/lo-fi",
    order: 140,
    about: "Airwindows' Bit Glitter, ported directly from Surge XT. It's the crunch of an old sampler: a soft saturation, followed by two coarse sample rate reducers at odd rates working against each other, and a fixed bit depth. The glitter control lowers the sample rate for more aliased sparkle. It's good for a vintage, grainy drum or keys sound.",
    parameters: &[
        Parameter {
            name: "input gain",
            rest: 0.5,
            unit: DB,
            about: "How hard the sound is driven into it, in dB, from -18 to 18.",
        },
        Parameter::plain(
            "glitter",
            0.0,
            "How low the sample rate goes, from 0 (about a third of the host's) to 1 (about 1/130 of it).",
        ),
        Parameter { name: "makeup gain", rest: 0.5, unit: DB, about: "The output level, in dB, from -18 to 18." },
        Parameter::plain("mix", 1.0, "How much of the crunched sound is in the output, from 0 (dry) to 1."),
    ],
    flush_denormals: false,
    make: |rate| Box::new(BitGlitter::new(rate)),
    memory: |_| size_of::<BitGlitter>(),
};

/// One channel's state, in the plugin's names.
#[derive(Clone, Copy, Default)]
struct Channel {
    ata_last_sample: f64,
    ata_halfway_sample: f64,
    /// Never written by the plugin while it runs: always 0.
    last_sample: f64,
    held_sample_a: f64,
    held_sample_b: f64,
    position_a: f64,
    position_b: f64,
    last_output_sample: f64,
}

/// The plugin's state.
pub struct BitGlitter {
    sample_rate: f64,
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    left: Channel,
    right: Channel,
    // What `begin` works out for the loop.
    rate_a: f64,
    rate_b: f64,
    ingain: f64,
    outgain: f64,
    wet: f64,
}

const REZ_A: f64 = 0.0016666666666667;
const REZ_B: f64 = 0.0026666666666667;

impl BitGlitter {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.5,
            b: 0.0,
            c: 0.5,
            d: 1.0,
            left: Channel::default(),
            right: Channel::default(),
            rate_a: 0.0,
            rate_b: 0.0,
            ingain: 1.0,
            outgain: 1.0,
            wet: 1.0,
        }
    }
}

/// A held sample at `rate` from `x`, softened and quantised to `rez`.
#[inline(always)]
fn reduce(position: &mut f64, held: &mut f64, last: f64, x: f64, rate: f64, rez: f64) -> f64 {
    *position += rate;
    let mut output = *held;
    if *position > 1.0 {
        *position -= 1.0;
        *held = (last * *position) + (x * (1.0 - *position));
        output = (output * 0.5) + (*held * 0.5);
    }
    if output > 0.0 {
        let mut offset = output;
        while offset > 0.0 {
            offset -= rez;
        }
        output -= offset;
    }
    if output < 0.0 {
        let mut offset = output;
        while offset < 0.0 {
            offset += rez;
        }
        output -= offset;
    }
    output *= 1.0 - rez;
    if output.abs() < rez {
        output = 0.0;
    }
    output
}

impl BitGlitter {
    #[inline(always)]
    fn channel(ch: &mut Channel, x: f64, rates: [f64; 2], gains: [f64; 2], wet: f64) -> f64 {
        let [rate_a, rate_b] = rates;
        let [ingain, outgain] = gains;
        let dry = x;
        let mut x = x * ingain;
        if x > 1.0 {
            x = 1.0;
        }
        if x < -1.0 {
            x = -1.0;
        }
        x *= 1.2533141373155;
        x = libm::sin(x * x.abs()) / if x == 0.0 { 1.0 } else { x.abs() };

        ch.ata_halfway_sample = (x + ch.ata_last_sample) / 2.0;
        ch.ata_last_sample = x;

        let mut out = reduce(&mut ch.position_a, &mut ch.held_sample_a, ch.last_sample, x, rate_a, REZ_A);
        ch.ata_halfway_sample =
            reduce(&mut ch.position_b, &mut ch.held_sample_b, ch.last_sample, ch.ata_halfway_sample, rate_b, REZ_B);
        out += ch.ata_halfway_sample;
        out /= 2.0;

        let mut output = (out * (1.0 - (wet / 2.0))) + (ch.last_output_sample * (wet / 2.0));
        ch.last_output_sample = out;
        output *= outgain;
        if wet < 1.0 {
            output = (dry * (1.0 - wet)) + (output * wet);
        }
        output
    }
}

impl Effect for BitGlitter {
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
        let overallscale = super::common::overallscale(self.sample_rate);
        let mut factor = f64::from(self.b) + 1.0;
        factor = libm::pow(factor, 7.0) + 2.0;
        let divvy = (factor * overallscale) as i32;
        self.rate_a = 1.0 / f64::from(divvy);
        self.rate_b = 1.61803398875 / f64::from(divvy);
        self.ingain = libm::pow(10.0, ((f64::from(self.a) * 36.0) - 18.0) / 14.0);
        self.outgain = libm::pow(10.0, ((f64::from(self.c) * 36.0) - 18.0) / 14.0);
        self.wet = f64::from(self.d);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let rates = [self.rate_a, self.rate_b];
        let gains = [self.ingain, self.outgain];
        let l = Self::channel(&mut self.left, f64::from(left), rates, gains, self.wet);
        let r = Self::channel(&mut self.right, f64::from(right), rates, gains, self.wet);
        [l as f32, r as f32]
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

    #[test]
    fn silence_stays_silence_and_each_reducer_takes_its_steps() {
        let mut glitter = BitGlitter::new(44_100.0);
        glitter.begin();
        for _ in 0..1000 {
            assert_eq!(glitter.sample(0.0, 0.0), [0.0, 0.0]);
        }
        // Each reducer gives a multiple of its step times 1 - step, or 0.
        let (mut position, mut held) = (0.0, 0.0);
        for t in 0..10_000 {
            let x = libm::sin(t as f64 * 0.01) * 0.7;
            let out = reduce(&mut position, &mut held, 0.0, x, 1.0 / 3.0, REZ_A);
            let steps = out / (1.0 - REZ_A) / REZ_A;
            assert!((steps - steps.round()).abs() < 1e-6, "{out}");
        }
    }
}
