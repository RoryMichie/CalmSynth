//! Deck Wrecka, Airwindows' wrecked tape deck, ported from Surge's copy
//! (libs/airwindows/src/DeckWrecka.h, DeckWrecka.cpp, DeckWreckaProc.cpp; class Deckwrecka; MIT,
//! Chris Johnson).
//!
//! The sound is multiplied by a fresh random gain every sample and fed, a sample at a time in
//! turn, into three leaky accumulators that each lose their cube a little: a head bump of noisy,
//! rumbling low end made of the sound itself. That is high passed far below hearing by 26
//! one-pole stages to keep it from wandering off, softly clipped by a quarter sine, and blended
//! in as the sound is turned down.
//!
//! ```text
//! wreck = A^2
//! randy = wreck (mean of six rand() / RAND_MAX)        every sample, in each channel
//! bump[n] += x randy; bump[n] -= bump[n]^3 0.01 / overallscale,  n = 1, 2, 3 in turn
//! head = sum(bump) less its very lowest frequencies (26 stages at 0.0000014 / overallscale)
//! head = head (1 - wreck / 2), then sin(|head|) with its sign, |head| at most pi / 2
//! out = x (1 - wreck) + head wreck
//! ```
//!
//! Its one parameter is from 0 to 1, as the plugin's percent; at 0, its default, the sound passes
//! untouched.
//!
//! Where it differs from the plugin: the plugin draws its noise from C's rand(), whose state is
//! shared by everything in the process that calls it, so no two runs of Surge give the same
//! noise. The port draws it from its own copy of Windows' rand() ([`Rand`], the same numbers and
//! distribution, started where Windows' starts), so that it is the same every time.
//!
//! Tested here (at 0 it is the sound, and turned up the low end it adds is noisy and stays within
//! 1) and with every Airwindows kind in testing/tests/airwindows.rs.

use super::common;
use super::{Effect, Info, Parameter};

/// The high pass's stages.
const STAGES: usize = 26;

pub const INFO: Info = Info {
    key: "deck wrecka",
    name: "Deck Wrecka",
    title: "Deck Wrecka",
    category: "airwindows/lo-fi",
    order: 170,
    about: "Airwindows' Deck Wrecka, ported directly from Surge XT. It's a tape deck falling apart. The sound is thinned out and replaced with a rumbling, crackling, noisy low end made from the sound itself. A little roughens a sound. At full, the sound barely holds together.",
    parameters: &[Parameter::plain(
        "amount",
        0.0,
        "How wrecked the deck is, from 0 (the sound unchanged) to 1 (mostly noisy rumble).",
    )],
    flush_denormals: false,
    make: |rate| Box::new(DeckWrecka::new(rate)),
    memory: |_| size_of::<DeckWrecka>(),
};

/// Windows' rand(), as Microsoft's C runtime has it: a linear congruential generator taking the
/// state by `214013 s + 2531011` and giving its bits 16 to 30, from 0 to 32767 ([`Rand::MAX`]).
/// Started at 1, as Windows' is, its first numbers are 41, 18467, 6334...
#[derive(Clone, Copy, Debug)]
pub struct Rand {
    state: u32,
}

impl Rand {
    /// RAND_MAX.
    pub const MAX: i32 = 32767;

    pub const fn new() -> Self {
        Self { state: 1 }
    }

    /// rand().
    #[inline(always)]
    pub fn next(&mut self) -> i32 {
        self.state = self.state.wrapping_mul(214013).wrapping_add(2531011);
        ((self.state >> 16) & 0x7fff) as i32
    }

    /// rand() / (double)RAND_MAX.
    #[inline(always)]
    pub fn unit(&mut self) -> f64 {
        f64::from(self.next()) / f64::from(Self::MAX)
    }
}

impl Default for Rand {
    fn default() -> Self {
        Self::new()
    }
}

/// The plugin's state, in its names, but its `fpd`, which it sets to 17 and never uses.
pub struct DeckWrecka {
    sample_rate: f64,
    a: f32,
    bflip: i32,
    /// iirHeadBumpAL, BL, CL; and the right's.
    iir_head_bump_l: [f64; 3],
    iir_head_bump_r: [f64; 3],
    /// iirSampleAL to iirSampleZL; and the right's.
    iir_sample_l: [f64; STAGES],
    iir_sample_r: [f64; STAGES],
    rand: Rand,
    // What `begin` works out for the loop.
    wreck: f64,
    head_bump_freq: f64,
    iir_hp_amount: f64,
    alt_hp_amount: f64,
}

impl DeckWrecka {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            sample_rate,
            a: 0.0,
            bflip: 1,
            iir_head_bump_l: [0.0; 3],
            iir_head_bump_r: [0.0; 3],
            iir_sample_l: [0.0; STAGES],
            iir_sample_r: [0.0; STAGES],
            rand: Rand::new(),
            wreck: 0.0,
            head_bump_freq: 0.0,
            iir_hp_amount: 0.0,
            alt_hp_amount: 0.0,
        }
    }

    /// The mean of six of rand()'s, times wreck.
    #[inline(always)]
    fn randy(&mut self) -> f64 {
        let mut randy = self.rand.unit();
        for _ in 0..5 {
            randy += self.rand.unit();
        }
        randy /= 6.0;
        randy * self.wreck
    }
}

/// The head bump's high pass and clip, in one channel.
#[inline(always)]
fn head(stages: &mut [f64; STAGES], mut head_bump: f64, amount: f64, alt: f64, wreck: f64) -> f64 {
    let mut temp = head_bump;
    let mut correction = 0.0;
    for (n, stage) in stages.iter_mut().enumerate() {
        *stage = (*stage * alt) + (temp * amount);
        temp -= *stage;
        if n == 0 {
            correction = *stage;
        } else {
            correction += *stage;
        }
    }
    head_bump -= correction;
    head_bump *= 1.0 - (wreck / 2.0);
    let mut bridgerectifier = head_bump.abs();
    if bridgerectifier > 1.57079633 {
        bridgerectifier = 1.57079633;
    }
    bridgerectifier = libm::sin(bridgerectifier);
    if head_bump > 0.0 { bridgerectifier } else { -bridgerectifier }
}

impl Effect for DeckWrecka {
    fn set(&mut self, index: usize, value: f32) {
        if index == 0 {
            self.a = value;
        }
    }

    fn begin(&mut self) {
        let overallscale = common::overallscale(self.sample_rate);
        self.wreck = libm::pow(f64::from(self.a), 2.0);
        self.head_bump_freq = 0.01 / overallscale;
        self.iir_hp_amount = 0.0000014 / overallscale;
        self.alt_hp_amount = 1.0 - self.iir_hp_amount;
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);

        self.bflip += 1;
        if self.bflip < 1 || self.bflip > 3 {
            self.bflip = 1;
        }
        let randy_l = self.randy();
        let randy_r = self.randy();

        let n = (self.bflip - 1) as usize;
        let freq = self.head_bump_freq;
        let bump = &mut self.iir_head_bump_l[n];
        *bump += input_l * randy_l;
        *bump -= *bump * *bump * *bump * freq;
        let bump = &mut self.iir_head_bump_r[n];
        *bump += input_r * randy_r;
        *bump -= *bump * *bump * *bump * freq;
        let head_bump_l = self.iir_head_bump_l[0] + self.iir_head_bump_l[1] + self.iir_head_bump_l[2];
        let head_bump_r = self.iir_head_bump_r[0] + self.iir_head_bump_r[1] + self.iir_head_bump_r[2];

        let (amount, alt, wreck) = (self.iir_hp_amount, self.alt_hp_amount, self.wreck);
        let head_bump_l = head(&mut self.iir_sample_l, head_bump_l, amount, alt, wreck);
        let head_bump_r = head(&mut self.iir_sample_r, head_bump_r, amount, alt, wreck);

        input_l *= 1.0 - wreck;
        input_l += head_bump_l * wreck;
        input_r *= 1.0 - wreck;
        input_r += head_bump_r * wreck;
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let a = self.a;
        *self = Self::new(self.sample_rate);
        self.a = a;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rand_is_windows() {
        let mut rand = Rand::new();
        assert_eq!([rand.next(), rand.next(), rand.next(), rand.next()], [41, 18467, 6334, 26500]);
        assert_eq!(common::seeds(), (0u32.wrapping_sub(41), 0u32.wrapping_sub(18467)));
    }

    #[test]
    fn at_0_it_is_the_sound() {
        let mut effect = DeckWrecka::new(48_000.0);
        effect.begin();
        for t in 0..4800 {
            let x = libm::sinf(t as f32 * 0.01) * 0.8;
            assert_eq!(effect.sample(x, -x), [x, -x]);
        }
    }

    #[test]
    fn turned_up_it_is_noisy_and_held_within_1() {
        let mut effect = DeckWrecka::new(48_000.0);
        effect.set(0, 1.0);
        let mut out = Vec::new();
        for t in 0..48_000 {
            if t % 4 == 0 {
                effect.begin();
            }
            let x = libm::sinf(t as f32 * 0.01) * 0.8;
            out.push(effect.sample(x, x));
        }
        // At 1, all of it is the head bump: clipped by the sine within 1, and the two channels'
        // noise is their own.
        assert!(out.iter().all(|s| s[0].abs() <= 1.0 && s[1].abs() <= 1.0));
        assert!(out.iter().any(|s| s[0] != s[1]));
        assert!(out.iter().map(|s| s[0].abs()).fold(0.0, f32::max) > 0.01);
    }
}
