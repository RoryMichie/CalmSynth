//! Melt, Airwindows' wobbly chorus-like ambience: thirty taps on a delay line that creep back
//! and forth, summed alternately added and taken away into a leaky accumulator, ported from
//! Surge's copy (libs/airwindows/src/Melt.h, Melt.cpp, MeltProc.cpp; MIT, Chris Johnson).
//!
//! Each channel writes the sound into a line of floats (written twice, so a tap never needs to
//! wrap). Thirty taps read it, each at a place that steps one sample at a time between a least
//! and a most delay, a multiple by a prime of `depth`; only one tap steps at a time, in turn,
//! every `rate` samples. The taps are summed in pairs, one taken away and the next added, into
//! an accumulator scaled down a touch before each pair, whose scale itself drifts with how loud
//! the accumulator is: a slowly smeared, melting copy of the sound.
//!
//! ```text
//! rate = 1 / (A^2 + 0.001) samples between steps
//! most = (139.5 B + 2) prime;  least = most (1 - A)       for the primes 2, 3, 5 ... 113
//! scale = scale 0.9999 + (100 - |sum|) 0.000001
//! sum = (...((sum scale - tap29 + tap28) scale - tap27 + tap26) ... ) scale - tap1 + tap0
//! out = sum C 0.05 D + dry (1 - D)
//! ```
//!
//! Its parameters are all from 0 to 1, as the plugin takes them: the plugin shows depth, range,
//! and mix as percent, and output as `20 log10(C)` dB (so 0 dB at 1), though what it does is
//! scale the sum by `C / 20`. The accumulator, its scale, and the line are floats, as the
//! plugin's are.
//!
//! The plugin's line is a ring of 16001 places written twice, 16000 apart, so a tap whose read
//! runs past the first copy hears its sound a sample late, and what goes in at place 0 is
//! written over by its copy a sample later and never heard; the port keeps both. Where its taps
//! are depends on everything since it was made (each steps from where it was, within limits
//! that move with depth and range), so two of them made at different times or whose parameters
//! came by different paths sound alike but not sample for sample, until their taps have all
//! reached the same ends.
//!
//! Where it differs from the plugin: its line is cleared whole, where the plugin's constructor
//! clears all but its last sample (which no tap reaches).
//!
//! Tested here (fully dry it is the sound itself, and a click comes back from the first tap to move) and
//! with every Airwindows kind in mod.rs.

use super::{Effect, Info, Parameter};

const LINE: usize = 32002;
const PRIMES: [f64; 31] = [
    2.0, 3.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0, 23.0, 29.0, 31.0, 37.0, 41.0, 43.0, 47.0, 53.0, 59.0, 61.0, 67.0, 71.0,
    73.0, 79.0, 83.0, 89.0, 97.0, 101.0, 103.0, 107.0, 109.0, 113.0, 117.0,
];

pub const INFO: Info = Info {
    key: "melt",
    name: "Melt",
    title: "Melt",
    category: "airwindows/ambience",
    order: 240,
    about: "Airwindows' Melt, ported directly from Surge XT. It sums thirty echoes whose delay times drift slowly. The result is a smeared, wobbling, melting copy of the sound, somewhere between a chorus, a reverb, and a tape left in the sun. Depth sets how slowly and how far the echoes drift, and range sets how long they are.",
    parameters: &[
        Parameter::plain(
            "depth",
            0.25,
            "How far and how slowly the echoes drift, from 0 (quickly over the whole range) to 1 (almost fixed at the longest time).",
        ),
        Parameter::plain(
            "range",
            0.75,
            "How long the echoes are, from 0 (a few milliseconds) to 1 (up to about a third of a second).",
        ),
        Parameter::plain(
            "output",
            1.0,
            "The level of the melted sound, from 0 (silent) to 1 (the plugin's full level). The plugin shows 1 as 0 dB and 0 as -inf.",
        ),
        Parameter::plain(
            "mix",
            1.0,
            "How much of the melted sound is in the output, from 0 (only the dry sound) to 1 (only the melted sound).",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(Melt::new()),
    memory: |_| size_of::<Melt>() + 2 * LINE * size_of::<f32>(),
};

pub struct Melt {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    d_l: Box<[f32]>,
    d_r: Box<[f32]>,
    combine_l: f32,
    combine_r: f32,
    scalefactor_l: f32,
    scalefactor_r: f32,
    min_tap: [i32; 32],
    max_tap: [i32; 32],
    position: [i32; 32],
    step_tap: [i32; 32],
    step_count: i32,
    slow_count: i32,
    gcount: i32,
    // What `begin` works out for the loop.
    rate: f64,
    output: f64,
    wet: f64,
    dry: f64,
}

impl Melt {
    pub fn new() -> Self {
        Self { d_l: vec![0.0; LINE].into_boxed_slice(), d_r: vec![0.0; LINE].into_boxed_slice(), ..Self::unbuffered() }
    }

    /// Everything as the constructor sets it but the lines, which are empty. The 32nd of each
    /// array of taps, which the constructor leaves unset, is never used.
    fn unbuffered() -> Self {
        Self {
            a: 0.25,
            b: 0.75,
            c: 1.0,
            d: 1.0,
            d_l: Box::default(),
            d_r: Box::default(),
            combine_l: 0.0,
            combine_r: 0.0,
            scalefactor_l: 0.999,
            scalefactor_r: 0.999,
            min_tap: [0; 32],
            max_tap: [0; 32],
            position: [1; 32],
            step_tap: [1; 32],
            step_count: 0,
            slow_count: 0,
            gcount: 0,
            rate: 0.0,
            output: 0.0,
            wet: 0.0,
            dry: 0.0,
        }
    }
}

impl Default for Melt {
    fn default() -> Self {
        Self::new()
    }
}

/// One channel's accumulator over the thirty taps, in the plugin's order and in floats.
#[inline(always)]
fn melt(line: &[f32], gcount: i32, position: &[i32; 32], combine: &mut f32, scalefactor: &mut f32) -> f32 {
    *scalefactor = (f64::from(*scalefactor) * 0.9999) as f32;
    *scalefactor = (f64::from(*scalefactor) + (100.0 - f64::from(combine.abs())) * 0.000001) as f32;
    for pair in (0..15).rev() {
        *combine *= *scalefactor;
        *combine -= line[(gcount + position[2 * pair + 1]) as usize];
        *combine += line[(gcount + position[2 * pair]) as usize];
    }
    *combine
}

impl Effect for Melt {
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
        let a = f64::from(self.a);
        self.rate = 1.0 / (libm::pow(a, 2.0) + 0.001);
        let depth_b = (f64::from(self.b) * 139.5) + 2.0;
        let depth_a = depth_b * (1.0 - a);
        self.output = f64::from(self.c) * 0.05;
        self.wet = f64::from(self.d);
        self.dry = 1.0 - self.wet;
        for (n, prime) in PRIMES.iter().enumerate() {
            self.min_tap[n] = libm::floor(prime * depth_a) as i32;
            self.max_tap[n] = libm::floor(prime * depth_b) as i32;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_l = f64::from(left);
        let dry_r = f64::from(right);

        if self.gcount < 0 || self.gcount > 16000 {
            self.gcount = 16000;
        }
        let g = self.gcount as usize;
        self.d_l[g] = left;
        self.d_l[g + 16000] = left;
        self.d_r[g] = right;
        self.d_r[g + 16000] = right;

        if f64::from(self.slow_count) > self.rate || self.slow_count < 0 {
            self.slow_count = 0;
            self.step_count += 1;
            if self.step_count > 29 || self.step_count < 0 {
                self.step_count = 0;
            }
            let s = self.step_count as usize;
            self.position[s] += self.step_tap[s];
            if self.position[s] < self.min_tap[s] {
                self.position[s] = self.min_tap[s];
                self.step_tap[s] = 1;
            }
            if self.position[s] > self.max_tap[s] {
                self.position[s] = self.max_tap[s];
                self.step_tap[s] = -1;
            }
        }

        let mut input_l =
            f64::from(melt(&self.d_l, self.gcount, &self.position, &mut self.combine_l, &mut self.scalefactor_l));
        let mut input_r =
            f64::from(melt(&self.d_r, self.gcount, &self.position, &mut self.combine_r, &mut self.scalefactor_r));

        self.gcount -= 1;
        self.slow_count += 1;

        if self.output < 1.0 {
            input_l *= self.output;
            input_r *= self.output;
        }
        if self.wet < 1.0 {
            input_l = (dry_l * self.dry) + (input_l * self.wet);
            input_r = (dry_r * self.dry) + (input_r * self.wet);
        }
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered();
        std::mem::swap(&mut fresh.d_l, &mut self.d_l);
        std::mem::swap(&mut fresh.d_r, &mut self.d_r);
        fresh.d_l.fill(0.0);
        fresh.d_r.fill(0.0);
        (fresh.a, fresh.b, fresh.c, fresh.d) = (self.a, self.b, self.c, self.d);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut Melt, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
    fn fully_dry_it_is_the_sound() {
        let mut melt = Melt::new();
        melt.d = 0.0;
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut melt, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }

    #[test]
    fn a_click_comes_back_from_the_first_tap_to_move() {
        // The taps all start at 1 and cancel in pairs; the first step, 16 samples in, moves
        // tap 1 (taken away) to its least, floor(3 depth) = 239 samples at the rests. Nothing
        // else is heard till then. (The click is at 2: what goes in when the place in the line
        // is 0, as it is first, is written over by its copy a sample later, and never heard.)
        let mut melt = Melt::new();
        let out = run(&mut melt, |t| if t == 2 { 1.0 } else { 0.0 }, 300);
        for (t, s) in out.iter().enumerate().take(242) {
            assert_eq!(s[0], if t == 241 { (-1.0f64 * 0.05) as f32 } else { 0.0 }, "{t}");
        }
        assert!(out[242][0] < 0.0 && out[242][0] > out[241][0]);
    }
}
