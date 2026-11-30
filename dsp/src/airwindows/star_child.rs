//! Star Child, Airwindows' grainy, glittering ambience: up to 163 taps on a mono delay line,
//! each panned and coarsened to whole numbers, then a groove-wear filter, ported from Surge's
//! copy (libs/airwindows/src/StarChild.h, StarChild.cpp, StarChildProc.cpp; MIT, Chris Johnson).
//!
//! The two channels are summed into one line (written twice, so a tap never needs to wrap).
//! `range` taps read it at delays of primes times `scale`; each tap's sample is multiplied by a
//! pan, a number as big as its prime given to the left, the right, or split between them by
//! its last digit, and truncated to a whole number before it is summed: so the fewer the taps,
//! the coarser the result, a bit crusher made of echoes. Every `scale` samples one tap's delay
//! moves by a sample, in turn, which within a call of the plugin gives a slight vibrato. The
//! sums go through Groove Wear's moving average of differences, strongest when the grain is
//! coarsest, and are scaled back down by the number of taps.
//!
//! ```text
//! range = floor(156 B^2 + 7) taps;  scale = A^2 3280 / range + 2  (floats)
//! tap i = line[now + floor(prime_i scale)]
//! sum = sum over i <= range of trunc(tap i * pan_i)
//! wear: 10 B-dependent factors, ((1 - B) 9 + 1) of them in use
//! out = wear(sum) / (4 range sqrt(range)) C + dry (1 - C)
//! ```
//!
//! Its parameters are all from 0 to 1, as the plugin takes them (it shows them as percent).
//! The plugin's taps' delays are worked out afresh at the start of each call, which Surge makes
//! every 4 samples, so their vibrato never gets more than a sample or so; the port does the same.
//! Its `accumulatorSample`, `correction`, `scaleDirect`, `outputPad`, and the wetness are floats,
//! as the plugin has them.
//!
//! The line is a ring of 22051 places written twice, 22050 apart, so a tap whose read runs past
//! the first copy hears its sound a sample late; which taps do at any moment depends on where
//! the ring's place began, and which tap the vibrato moves depends on everything since the
//! plugin was made. Each tap's sample is truncated to a whole number, so the least difference
//! in what comes in can now and then move one by a step.
//!
//! Where it differs from the plugin: the plugin never sets its place in the line (`dCount`)
//! before it is first used, where this starts it at 0, which is where Surge's begins (it matches
//! Surge so, and not begun anywhere else); and it clears the line whole, where the
//! plugin's constructor clears only its first 44101 samples (the rest are reached only at the
//! longest delays).
//!
//! Tested here (fully dry it is the sound itself, and a click comes back from the first tap
//! at its prime's delay, truncated) and with every Airwindows kind in mod.rs.

use super::{Effect, Info, Parameter};

const LINE: usize = 45102;
const TAPS: usize = 171;

/// The plugin's primes, `p[]`, the first being 1 and the last two 998 and 999.
const P: [i32; 167] = [
    1, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73, 79, 83, 89, 97, 101, 103, 107, 109, 113,
    127, 131, 137, 139, 149, 151, 157, 163, 167, 173, 179, 181, 191, 193, 197, 199, 211, 223, 227, 229, 233, 239, 241,
    251, 257, 263, 269, 271, 277, 281, 283, 293, 307, 311, 313, 317, 331, 337, 347, 349, 353, 359, 367, 373, 379, 383,
    389, 397, 401, 409, 419, 421, 431, 433, 439, 443, 449, 457, 461, 463, 467, 479, 487, 491, 499, 503, 509, 521, 523,
    541, 547, 557, 563, 569, 571, 577, 587, 593, 599, 601, 607, 613, 617, 619, 631, 641, 643, 647, 653, 659, 661, 673,
    677, 683, 691, 701, 709, 719, 727, 733, 739, 743, 751, 757, 761, 769, 773, 787, 797, 809, 811, 821, 823, 827, 829,
    839, 853, 857, 859, 863, 877, 881, 883, 887, 907, 911, 919, 929, 937, 941, 947, 953, 967, 971, 977, 983, 991, 997,
    998, 999,
];

pub const INFO: Info = Info {
    key: "star child",
    name: "Star Child",
    title: "Star Child",
    category: "airwindows/ambience",
    order: 260,
    about: "Airwindows' Star Child, ported directly from Surge XT. It's a glittering, grainy ambience made of many panned echoes, each rounded to whole steps. With few echoes it crunches like a bit crusher, and with many it shimmers. Sustain sets how far the echoes reach. Grain sets how many there are, and so how fine or coarse it sounds.",
    parameters: &[
        Parameter::plain(
            "sustain",
            1.0,
            "How far apart the echoes are spread, from 0 (close together) to 1 (reaching about half a second).",
        ),
        Parameter::plain(
            "grain",
            0.7,
            "How many echoes there are, from 0 (7 echoes, very coarse) to 1 (163 echoes, fine).",
        ),
        Parameter::plain("mix", 0.2, "How much of the ambience is in the output, from 0 (dry) to 1 (all ambience)."),
    ],
    flush_denormals: false,
    make: |_| Box::new(StarChild::new()),
    memory: |_| size_of::<StarChild>() + LINE * size_of::<f64>(),
};

pub struct StarChild {
    a: f32,
    b: f32,
    c: f32,
    d: Box<[f64]>,
    d_count: i32,
    t: [i32; TAPS],
    out_l: [f64; TAPS],
    out_r: [f64; TAPS],
    pitch_counter: i32,
    increment: i32,
    duty_cycle: i32,
    wear_l: [f64; 11],
    wear_r: [f64; 11],
    factor: [f64; 11],
    wear_l_prev: f64,
    wear_r_prev: f64,
    // What `begin` works out for the loop.
    range_direct: i32,
    scale_direct: f32,
    output_pad: f32,
    wetness: f32,
    dryness: f32,
}

impl StarChild {
    pub fn new() -> Self {
        Self { d: super::common::zeros(LINE), ..Self::unbuffered() }
    }

    /// Everything as the constructor sets it but the line, which is empty. The taps the
    /// constructor leaves unset (165 on) are never used, and start at 0.
    fn unbuffered() -> Self {
        let mut t = [0; TAPS];
        let mut out_l = [0.0; TAPS];
        let mut out_r = [0.0; TAPS];
        for count in 0..165 {
            let p = P[count];
            t[count] = p;
            let p = f64::from(p);
            match P[count] % 10 {
                1 => (out_l[count], out_r[count]) = (0.0, p),
                3 => (out_l[count], out_r[count]) = (p * 0.25, p * 0.75),
                7 => (out_l[count], out_r[count]) = (p * 0.75, p * 0.25),
                9 => (out_l[count], out_r[count]) = (p, 0.0),
                _ => {}
            }
        }
        Self {
            a: 1.0,
            b: 0.7,
            c: 0.2,
            d: Box::default(),
            d_count: 0,
            t,
            out_l,
            out_r,
            pitch_counter: 2,
            increment: 1,
            duty_cycle: 1,
            wear_l: [0.0; 11],
            wear_r: [0.0; 11],
            factor: [0.0; 11],
            wear_l_prev: 0.0,
            wear_r_prev: 0.0,
            range_direct: 7,
            scale_direct: 2.0,
            output_pad: 1.0,
            wetness: 0.0,
            dryness: 1.0,
        }
    }

    /// Every tap's delay at the scale, as the plugin sets them.
    fn reset_taps(&mut self) {
        for count in 1..165 {
            self.t[count] = (P[count] as f32 * self.scale_direct) as i32;
        }
    }
}

impl Default for StarChild {
    fn default() -> Self {
        Self::new()
    }
}

/// Groove Wear on one channel: the difference from the last sample, averaged over the last ten
/// by the factors, added back. `accumulatorSample` and `correction` are floats, as the plugin's.
#[inline(always)]
fn wear(x: f64, wear: &mut [f64; 11], prev: &mut f64, factor: &[f64; 11]) -> f64 {
    for i in (1..10).rev() {
        wear[i] = wear[i - 1];
    }
    let mut accumulator = (x - *prev) as f32;
    wear[0] = f64::from(accumulator);
    accumulator = (f64::from(accumulator) * factor[0]) as f32;
    for i in 1..10 {
        accumulator = (f64::from(accumulator) + (wear[i] * factor[i])) as f32;
    }
    let correction = ((x - *prev) + f64::from(accumulator)) as f32;
    *prev = x;
    x + f64::from(correction)
}

impl Effect for StarChild {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        let a = f64::from(self.a);
        let b = f64::from(self.b);
        let range_direct = ((libm::pow(b, 2.0) * 156.0) + 7.0) as i32;
        self.range_direct = range_direct;
        self.scale_direct = ((libm::pow(a, 2.0) * (3280.0 / f64::from(range_direct))) + 2.0) as f32;
        self.output_pad = (f64::from(4 * range_direct) * libm::sqrt(f64::from(range_direct))) as f32;

        let mut overallscale = (((1.0 - b) * 9.0) + 1.0) as f32;
        let mut gain = overallscale;
        for factor in self.factor.iter_mut().take(10) {
            if gain > 1.0 {
                *factor = 1.0;
                gain = (f64::from(gain) - 1.0) as f32;
            } else {
                *factor = f64::from(gain);
                gain = 0.0;
            }
        }
        if overallscale < 1.0 {
            overallscale = 1.0;
        }
        for factor in self.factor.iter_mut().take(10) {
            *factor /= f64::from(overallscale);
        }
        self.wetness = self.c;
        self.dryness = (1.0 - f64::from(self.wetness)) as f32;
        self.reset_taps();
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut dry_l = f64::from(left);
        let mut dry_r = f64::from(right);

        if self.d_count < 0 || self.d_count > 22050 {
            self.d_count = 22050;
        }
        let at = self.d_count as usize;
        let summed = dry_l + dry_r;
        self.d[at] = summed;
        self.d[at + 22050] = summed;
        self.d_count -= 1;

        // The hypervibrato: every `scale` samples, one tap's delay moves by a sample.
        self.duty_cycle += 1;
        if self.duty_cycle as f32 > self.scale_direct {
            self.duty_cycle = 1;
            self.t[self.pitch_counter as usize] += self.increment;
            self.pitch_counter += 1;
            if self.pitch_counter > self.range_direct {
                self.pitch_counter = 1;
                if self.increment == 1 {
                    if self.t[1] as f32 > ((11.0 * self.scale_direct) + 1000.0) {
                        self.increment = -1;
                    }
                } else if (self.t[1] as f32) < (11.0 * self.scale_direct) {
                    self.increment = 1;
                    self.reset_taps();
                }
            }
        }

        let mut buffer_l = 0i32;
        let mut buffer_r = 0i32;
        for count in (1..=self.range_direct.min(164) as usize).rev() {
            let tap = self.d[(self.d_count + self.t[count]) as usize];
            buffer_l = buffer_l.wrapping_add((tap * self.out_l[count]) as i32);
            buffer_r = buffer_r.wrapping_add((tap * self.out_r[count]) as i32);
        }
        let mut input_l = f64::from(buffer_l);
        let mut input_r = f64::from(buffer_r);

        input_r = wear(input_r, &mut self.wear_r, &mut self.wear_r_prev, &self.factor);
        input_l = wear(input_l, &mut self.wear_l, &mut self.wear_l_prev, &self.factor);

        input_l /= f64::from(self.output_pad);
        input_r /= f64::from(self.output_pad);

        dry_l *= f64::from(self.dryness);
        dry_r *= f64::from(self.dryness);
        input_l *= f64::from(self.wetness);
        input_r *= f64::from(self.wetness);
        input_l += dry_l;
        input_r += dry_r;
        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered();
        std::mem::swap(&mut fresh.d, &mut self.d);
        fresh.d.fill(0.0);
        (fresh.a, fresh.b, fresh.c) = (self.a, self.b, self.c);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut StarChild, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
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
        let mut child = StarChild::new();
        child.c = 0.0;
        let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
        for (t, s) in run(&mut child, input, 4800).iter().enumerate() {
            assert_eq!(s[0], input(t));
        }
    }

    #[test]
    fn a_click_comes_back_from_the_first_tap() {
        // Sustain at 0: the scale is 2, so the first tap, at prime 11, is 22 places behind the
        // place written, read after the place has moved on, so 21 samples (22 when the vibrato,
        // set back every call, has just moved it). Grain at 0: 7
        // taps, the first panned right (11 ends in 1) by 11, the sum 2 in each channel, so 22
        // comes back on the right, over 4 7 sqrt(7), with the wear's difference added.
        let mut child = StarChild::new();
        (child.a, child.b, child.c) = (0.0, 0.0, 1.0);
        let out = run(&mut child, |t| if t == 4 { 1.0 } else { 0.0 }, 64);
        let first = out.iter().position(|s| s[1] != 0.0).unwrap();
        assert!(first == 4 + 21 || first == 4 + 22, "{first}");
        assert!(out[..first].iter().all(|s| s[0] == 0.0));
        let pad = (28.0 * 7.0f64.sqrt()) as f32;
        // The wear at grain 0 is a moving average of all ten differences: the first difference,
        // 22, is added back once in full and once a tenth (the first factor of ten).
        let expected = (22.0 + 22.0 + f64::from(22.0f32 * 0.1)) / f64::from(pad);
        assert!((f64::from(out[first][1]) - expected).abs() < 1e-6, "{} {expected}", out[first][1]);
    }
}
