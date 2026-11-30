//! Dust Bunny, Airwindows' crackle made from the sound's own bits, ported from Surge's copy
//! (libs/airwindows/src/DustBunny.h, DustBunny.cpp, DustBunnyProc.cpp; MIT, Chris Johnson).
//!
//! Each sample (and a sample halfway to the last, for an oversampled pass) is looked at as the
//! bits of a float: where none of the bits of a mask are set, the sample drops to silence. Which
//! samples drop is set by their exact values, so the dropouts come as a scatter of clicks and
//! dust through the sound, more as the amount is turned up (a mask of fewer bits). What is taken
//! out goes through the plugin's antialiasing, two leaky alternating accumulators, and is added
//! back to the dry sound as a difference.
//!
//! ```text
//! bunny = (floor((1.255 - A)^5 1000))^2              the mask, as an unsigned int
//! halfway = (x + last + (last3 - last2) 0.0414) / 2
//! halfway, then x: drop it to 0 where (its bits & bunny) == 0
//! the drop, x' - x, through the antialiasing accumulators (decay 0.9160, Catalan's constant)
//! out = x + (diff + halfway diff + previous diff / 2) / 2.5
//! ```
//!
//! Its one parameter is from 0 to 1, as the plugin's percent. It works in floats, as the plugin
//! does, and has no dither. It has no randomness: the same sound gives the same dust.
//!
//! Which samples drop turns on the last bits of each sample, so a sound one least bit different
//! gets its dust at other moments; checked against Surge on the render Surge makes with its effect
//! off, which is so close to the effect's own input but not always the same to the last bit, the
//! port's dropouts come as many and as loud as Surge's, and its spectrograms agree, but they fall
//! at other samples.
//!
//! Tested here (silence stays silence, and more amount drops more samples) and with every
//! Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

pub const INFO: Info = Info {
    key: "dust bunny",
    name: "Dust Bunny",
    title: "Dust Bunny",
    category: "airwindows/noise",
    order: 180,
    about: "Airwindows' Dust Bunny, ported directly from Surge XT. It adds crackle and dust like an old record's. It works by dropping out single samples of the sound itself according to their exact values, so it follows the sound and is silent during silence. A little is a faint sprinkle of clicks. At full, it is a gritty, broken crackle.",
    parameters: &[Parameter::plain(
        "amount",
        0.0,
        "How much dust, from 0 (a faint sprinkle of clicks) to 1 (a dense crackle).",
    )],
    flush_denormals: false,
    make: |_| Box::new(DustBunny::new()),
    memory: |_| size_of::<DustBunny>(),
};

/// One channel's antialiasing state: the plugin's `Lata...` (and `Rata...`) variables.
#[derive(Clone, Copy)]
struct Ata {
    last3_sample: f32,
    last2_sample: f32,
    last1_sample: f32,
    halfway_sample: f32,
    half_dry_sample: f32,
    half_diff_sample: f32,
    a: f32,
    b: f32,
    c: f32,
    decay: f32,
    upsample_high_tweak: f32,
    dry_sample: f32,
    diff_sample: f32,
    prev_diff_sample: f32,
    flip: bool,
}

impl Ata {
    const fn new() -> Self {
        Self {
            last3_sample: 0.0,
            last2_sample: 0.0,
            last1_sample: 0.0,
            halfway_sample: 0.0,
            half_dry_sample: 0.0,
            half_diff_sample: 0.0,
            a: 0.0,
            b: 0.0,
            c: 0.0,
            decay: 0.915965594177219015,
            upsample_high_tweak: 0.0414213562373095048801688,
            dry_sample: 0.0,
            diff_sample: 0.0,
            prev_diff_sample: 0.0,
            flip: false,
        }
    }

    /// One turn of the plugin's leaky alternating accumulators on `c`, giving the difference.
    #[inline(always)]
    fn accumulate(&mut self, c: f32) -> f32 {
        self.c = c;
        if self.flip {
            self.a *= self.decay;
            self.b *= self.decay;
            self.a += self.c;
            self.b -= self.c;
            self.c = self.a;
        } else {
            self.b *= self.decay;
            self.a *= self.decay;
            self.b += self.c;
            self.a -= self.c;
            self.c = self.b;
        }
        self.flip = !self.flip;
        self.c * self.decay
    }

    /// One sample through, its dropouts by `bunny`.
    #[inline(always)]
    fn sample(&mut self, mut input: f32, bunny: u32) -> f32 {
        self.dry_sample = input;
        self.halfway_sample = (f64::from(
            input + self.last1_sample + ((-self.last2_sample + self.last3_sample) * self.upsample_high_tweak),
        ) / 2.0) as f32;
        self.half_dry_sample = self.halfway_sample;
        self.last3_sample = self.last2_sample;
        self.last2_sample = self.last1_sample;
        self.last1_sample = input;

        if self.halfway_sample.to_bits() & bunny == 0 {
            self.halfway_sample = 0.0;
        }
        self.half_diff_sample = self.accumulate(self.halfway_sample - self.half_dry_sample);

        if input.to_bits() & bunny == 0 {
            input = 0.0;
        }
        self.diff_sample = self.accumulate(input - self.dry_sample);
        input = self.dry_sample;
        input = (f64::from(input) + f64::from(self.diff_sample + self.half_diff_sample + self.prev_diff_sample) / 2.5)
            as f32;
        self.prev_diff_sample = (f64::from(self.diff_sample) / 2.0) as f32;
        input
    }
}

/// The plugin's state, in its names.
pub struct DustBunny {
    a: f32,
    l: Ata,
    r: Ata,
    // What `begin` works out for the loop.
    bunny: u32,
}

impl DustBunny {
    pub fn new() -> Self {
        Self { a: 0.0, l: Ata::new(), r: Ata::new(), bunny: 0 }
    }
}

impl Default for DustBunny {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for DustBunny {
    fn set(&mut self, index: usize, value: f32) {
        if index == 0 {
            self.a = value;
        }
    }

    fn begin(&mut self) {
        let bunny = (libm::pow(1.255 - f64::from(self.a), 5.0) * 1000.0) as u32;
        self.bunny = bunny.wrapping_mul(bunny);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        [self.l.sample(left, self.bunny), self.r.sample(right, self.bunny)]
    }

    fn clear(&mut self) {
        let a = self.a;
        *self = Self::new();
        self.a = a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many samples of a sine the effect changes, out of 48000.
    fn changed(amount: f32) -> usize {
        let mut effect = DustBunny::new();
        effect.set(0, amount);
        (0..48_000)
            .filter(|&t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = libm::sinf(t as f32 * 0.013) * 0.5;
                effect.sample(x, x)[0] != x
            })
            .count()
    }

    #[test]
    fn silence_stays_silence() {
        let mut effect = DustBunny::new();
        effect.set(0, 1.0);
        for t in 0..1000 {
            if t % 4 == 0 {
                effect.begin();
            }
            assert_eq!(effect.sample(0.0, 0.0), [0.0, 0.0]);
        }
    }

    #[test]
    fn more_amount_drops_more_samples() {
        let (none, some, most) = (changed(0.0), changed(0.6), changed(1.0));
        assert!(none < some && some < most, "{none} {some} {most}");
        assert!(most > 1000, "{most}");
    }
}
