//! Triple Spread, Airwindows' stereo widener that pitch-shifts the left channel one way and the
//! right the other and mixes them against the dry sound, ported from Surge's copy
//! (libs/airwindows/src/TripleSpread.h, TripleSpread.cpp, TripleSpreadProc.cpp; MIT, Chris
//! Johnson).
//!
//! Each channel is written as 24-bit integers into a circular buffer `width + 1` samples long
//! (written twice, at `count` and `count + width`, so that reads past the end need no wrap), and
//! read back by a tap that drifts through it at `speed` samples per sample, the left tap backwards
//! and the right forwards, which shifts their pitches apart. When a tap runs off either end of the
//! buffer it splices: it jumps to the zero crossing of the input, among the last 256 it noted,
//! whose neighbouring samples best match the tap's own last four, biased towards recent ones, and
//! averages the first sample after the jump with the tap's trajectory.
//!
//! ```text
//! speed = (2 spread - 1) / 24               samples per sample, either way
//! width = (int)(65536 - (1 - (1 - tighten)^2) 65530)   the buffer, 65536 down to 6 samples
//! bias  = tighten^3                         how strongly a splice favours recent crossings
//! x += air(x)                               a little treble, to make up the interpolation's loss
//! tap = (p[c] (1 - frac) + p[c+1] + p[c+2] frac - (second difference) / 50) / 2   in integers
//! out = dry (1 - mix) + tap / 8388352 mix,  held within -4 to 4
//! ```
//!
//! The parameters stay as the plugin takes them, 0 to 1 (its display shows spread as -100% to
//! 100%, tighten and mix as percentages).
//!
//! Where it differs from the plugin: its buffers are cleared whole, where the constructor clears
//! all but the last two places of each, which the plugin never reaches. Its integer sums wrap as
//! two's complement and its conversions to integers saturate, where the plugin's would be
//! undefined for inputs past about 128; within that they are the same. The plugin works out a mid
//! and side it never uses, and keeps a `fourth` register of each zero crossing that it never
//! writes, so that it is always 0 in the splice's comparison: both as here.
//!
//! Tested here (dry at mix 0; silence stays silence; the two channels shifted apart) and with
//! every Airwindows kind in testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

/// The length of each channel's buffer.
const LENGTH: usize = 131076;
/// The length of each register of zero crossings.
const CROSSES: usize = 258;

pub const INFO: Info = Info {
    key: "triple spread",
    name: "Triple Spread",
    title: "Triple Spread",
    category: "airwindows/stereo",
    order: 440,
    about: "Airwindows' Triple Spread, ported directly from Surge XT. It's a widener that pitch-shifts the left channel one way and the right channel the other, splicing at zero crossings. It mixes the pair with the dry sound in the middle. Small spreads give a wide, chorus-like doubling. Large spreads give a detuned, glitchy shimmer.",
    parameters: &[
        Parameter::plain(
            "spread",
            0.5,
            "How far apart the two channels are shifted, from 0 to 1. At 0.5 neither is shifted. Towards either end, the left goes one way and the right the other, up to about a semitone and a half.",
        ),
        Parameter::plain(
            "tighten",
            0.5,
            "How short the splicing buffer is, from 0 (long and smooth, about a second and a half) to 1 (a few samples, grainy). Higher values also favour the most recent zero crossings for splices.",
        ),
        Parameter::plain(
            "mix",
            0.5,
            "How much of the shifted sound is in the output, from 0 (dry) to 1 (all shifted).",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(TripleSpread::new()),
    memory: |_| size_of::<TripleSpread>() + 2 * LENGTH * size_of::<i32>(),
};

/// One channel's state, in the plugin's names without their L or R.
struct Channel {
    p: Box<[i32]>,
    offset: [i32; CROSSES],
    pastzero: [i32; CROSSES],
    previous: [i32; CROSSES],
    third: [i32; CROSSES],
    fourth: [i32; CROSSES],
    temp: i32,
    lasttemp: i32,
    thirdtemp: i32,
    fourthtemp: i32,
    sincezerocross: i32,
    crosses: i32,
    realzeroes: i32,
    position: f64,
    splicing: bool,
    air_prev: f64,
    air_even: f64,
    air_odd: f64,
    air_factor: f64,
}

impl Channel {
    /// As the constructor leaves it, its buffer `p` empty.
    fn unbuffered() -> Self {
        Self {
            p: Box::default(),
            offset: [0; CROSSES],
            pastzero: [0; CROSSES],
            previous: [0; CROSSES],
            third: [0; CROSSES],
            fourth: [0; CROSSES],
            temp: 0,
            lasttemp: 0,
            thirdtemp: 0,
            fourthtemp: 0,
            sincezerocross: 0,
            crosses: 0,
            realzeroes: 0,
            position: 0.0,
            splicing: false,
            air_prev: 0.0,
            air_even: 0.0,
            air_odd: 0.0,
            air_factor: 0.0,
        }
    }

    /// The air: a sample with its treble lift added.
    #[inline(always)]
    fn air(&mut self, mut input: f64, flip: bool) -> f64 {
        self.air_factor = self.air_prev - input;
        if flip {
            self.air_even += self.air_factor;
            self.air_odd -= self.air_factor;
            self.air_factor = self.air_even;
        } else {
            self.air_odd += self.air_factor;
            self.air_even -= self.air_factor;
            self.air_factor = self.air_odd;
        }
        self.air_odd = (self.air_odd - ((self.air_odd - self.air_even) / 256.0)) / 1.0001;
        self.air_even = (self.air_even - ((self.air_even - self.air_odd) / 256.0)) / 1.0001;
        self.air_prev = input;
        input += self.air_factor;
        input
    }

    /// Write a sample at `count` (and its mirror), noting a zero crossing of the source.
    #[inline(always)]
    fn write(&mut self, input: f64, count: usize, countone: usize, counttwo: usize, width: usize) {
        let x = (input * 8388352.0) as i32;
        self.p[count] = x;
        self.p[count + width] = x;
        let (now, before) = (self.p[count], self.p[countone]);
        if (before > 0 && now < 0) || (before < 0 && now > 0) {
            self.crosses += 1;
            self.realzeroes += 1;
            if self.crosses > 256 {
                self.crosses = 0;
            }
            if self.realzeroes > 256 {
                self.realzeroes = 256;
            }
            let c = self.crosses as usize;
            self.offset[c] = count as i32;
            self.pastzero[c] = now;
            self.previous[c] = before;
            self.third[c] = self.p[counttwo];
        }
    }

    /// The zero crossing the tap splices to: the best match to its last four samples.
    #[inline(always)]
    fn best(&self, bias: f64) -> usize {
        let mut diff = 99999999.0;
        let mut best = 0;
        for scan in (0..self.realzeroes).rev() {
            let mut scanone = scan + self.crosses;
            if scanone > 256 {
                scanone -= 256;
            }
            let s = scanone as usize;
            let mut howdiff = f64::from(
                (self.temp.wrapping_sub(self.pastzero[s]))
                    .wrapping_add(self.lasttemp.wrapping_sub(self.previous[s]))
                    .wrapping_add(self.thirdtemp.wrapping_sub(self.third[s]))
                    .wrapping_add(self.fourthtemp.wrapping_sub(self.fourth[s])),
            );
            howdiff -= f64::from(scan) * bias;
            if howdiff < diff {
                diff = howdiff;
                best = s;
            }
        }
        best
    }

    /// The tap moved on by `step`, and spliced where it has run off either end of the buffer.
    #[inline(always)]
    fn travel(&mut self, step: f64, width: i32, bias: f64) {
        self.position += step;
        if self.position > f64::from(width) {
            self.splice(bias, -f64::from(width));
        }
        if self.position < 0.0 {
            self.splice(bias, f64::from(width));
        }
    }

    /// A splice: to the best zero crossing if any are noted, otherwise by `jump`.
    #[inline(always)]
    fn splice(&mut self, bias: f64, jump: f64) {
        if self.realzeroes > 0 {
            self.position = 0.0;
            let best = self.best(bias);
            self.position = f64::from(self.offset[best].wrapping_sub(self.sincezerocross));
        } else {
            self.position += jump;
        }
        self.crosses = 0;
        self.realzeroes = 0;
        self.splicing = true;
    }

    /// The tap's sample, read at its position behind `gcount`.
    #[inline(always)]
    fn tap(&mut self, gcount: i32, width: i32) {
        let floor = libm::floor(self.position);
        let mut count = gcount.wrapping_sub(floor as i32);
        while count < 0 {
            count += width;
        }
        while count > width {
            count -= width;
        }
        let c = count as usize;
        let frac = self.position - floor;
        let p = &self.p;
        let mut temp: i32 = 0;
        temp = temp.wrapping_add((f64::from(p[c]) * (1.0 - frac)) as i32);
        temp = temp.wrapping_add(p[c + 1]);
        temp = temp.wrapping_add((f64::from(p[c + 2]) * frac) as i32);
        temp = temp.wrapping_sub((p[c].wrapping_sub(p[c + 1])).wrapping_sub(p[c + 1].wrapping_sub(p[c + 2])) / 50);
        temp /= 2;
        if f64::from(temp.wrapping_abs()) > 8388352.0 {
            temp = self.lasttemp.wrapping_add(self.lasttemp.wrapping_sub(self.thirdtemp));
        }
        self.sincezerocross += 1;
        if self.sincezerocross < 0 || self.sincezerocross > width {
            self.sincezerocross = 0;
        }
        if self.splicing {
            temp = temp.wrapping_add(self.lasttemp.wrapping_add(self.lasttemp.wrapping_sub(self.thirdtemp))) / 2;
            self.splicing = false;
        }
        if (self.lasttemp > 0 && temp < 0) || (self.lasttemp < 0 && temp > 0) {
            self.sincezerocross = 0;
        }
        self.temp = temp;
    }

    /// The tap's history moved on.
    #[inline(always)]
    fn remember(&mut self) {
        self.fourthtemp = self.thirdtemp;
        self.thirdtemp = self.lasttemp;
        self.lasttemp = self.temp;
    }
}

/// The plugin's state, in its names.
pub struct TripleSpread {
    a: f32,
    b: f32,
    c: f32,
    left: Channel,
    right: Channel,
    gcount: i32,
    lastwidth: i32,
    flip: bool,
    // What `begin` works out for the loop.
    speed: f64,
    width: i32,
    bias: f64,
    wet: f64,
}

impl TripleSpread {
    pub fn new() -> Self {
        let mut fresh = Self::unbuffered();
        fresh.left.p = vec![0; LENGTH].into_boxed_slice();
        fresh.right.p = vec![0; LENGTH].into_boxed_slice();
        fresh
    }

    /// Everything as the constructor sets it but the buffers, which are empty.
    fn unbuffered() -> Self {
        Self {
            a: 0.5,
            b: 0.5,
            c: 0.5,
            left: Channel::unbuffered(),
            right: Channel::unbuffered(),
            gcount: 0,
            lastwidth: 16386,
            flip: false,
            speed: 0.0,
            width: 16386,
            bias: 0.0,
            wet: 0.0,
        }
    }
}

impl Default for TripleSpread {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for TripleSpread {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.speed = ((f64::from(self.a) * 2.0) - 1.0) * 0.041666666666667;
        // `1-B` is a float, then squared in double.
        self.width = (65536.0 - ((1.0 - libm::pow(f64::from(1.0 - self.b), 2.0)) * 65530.0)) as i32;
        self.bias = libm::pow(f64::from(self.b), 3.0);
        self.wet = f64::from(self.c);
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let dry_l = f64::from(left);
        let dry_r = f64::from(right);
        let input_l = self.left.air(dry_l, self.flip);
        let input_r = self.right.air(dry_r, self.flip);
        self.flip = !self.flip;

        let width = self.width;
        if self.lastwidth != width {
            for channel in [&mut self.left, &mut self.right] {
                channel.crosses = 0;
                channel.realzeroes = 0;
            }
            self.lastwidth = width;
        }
        self.gcount += 1;
        if self.gcount < 0 || self.gcount > width {
            self.gcount = 0;
        }
        let wrap = |mut n: i32| {
            while n < 0 {
                n += width;
            }
            while n > width {
                n -= width;
            }
            n as usize
        };
        let count = wrap(self.gcount);
        let countone = wrap(self.gcount - 1);
        let counttwo = wrap(self.gcount - 2);
        self.left.write(input_l, count, countone, counttwo, width as usize);
        self.right.write(input_r, count, countone, counttwo, width as usize);

        // The left tap goes back through the buffer, the right forwards.
        self.left.travel(-self.speed, width, self.bias);
        self.right.travel(self.speed, width, self.bias);
        self.left.tap(self.gcount, width);
        self.right.tap(self.gcount, width);
        self.left.remember();
        self.right.remember();

        let wet = self.wet;
        let mut out_l = (dry_l * (1.0 - wet)) + ((f64::from(self.left.temp) / 8388352.0) * wet);
        out_l = out_l.clamp(-4.0, 4.0);
        let mut out_r = (dry_r * (1.0 - wet)) + ((f64::from(self.right.temp) / 8388352.0) * wet);
        out_r = out_r.clamp(-4.0, 4.0);
        [out_l as f32, out_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered();
        std::mem::swap(&mut fresh.left.p, &mut self.left.p);
        std::mem::swap(&mut fresh.right.p, &mut self.right.p);
        fresh.left.p.fill(0);
        fresh.right.p.fill(0);
        (fresh.a, fresh.b, fresh.c) = (self.a, self.b, self.c);
        *self = fresh;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut TripleSpread, input: impl Fn(usize) -> [f32; 2], n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let [l, r] = input(t);
                effect.sample(l, r)
            })
            .collect()
    }

    fn sine(t: usize) -> f32 {
        0.5 * libm::sinf(t as f32 * 0.03)
    }

    #[test]
    fn at_mix_0_it_is_the_sound_itself() {
        let mut spread = TripleSpread::new();
        spread.set(0, 1.0);
        spread.set(2, 0.0);
        let out = run(&mut spread, |t| [sine(t), -sine(t + 7)], 20_000);
        for (t, o) in out.iter().enumerate() {
            assert_eq!(*o, [sine(t), -sine(t + 7)]);
        }
    }

    #[test]
    fn silence_stays_silence() {
        let mut spread = TripleSpread::new();
        spread.set(0, 0.9);
        spread.set(2, 1.0);
        assert!(run(&mut spread, |_| [0.0, 0.0], 50_000).iter().all(|o| *o == [0.0, 0.0]));
    }

    #[test]
    fn spread_shifts_the_channels_apart() {
        // The same sound in both channels comes out different in each once spread, and the same
        // in each at the centre (where neither tap moves).
        let difference = |spread_value: f32| {
            let mut spread = TripleSpread::new();
            spread.set(0, spread_value);
            spread.set(1, 0.9);
            spread.set(2, 1.0);
            let out = run(&mut spread, |t| [sine(t), sine(t)], 40_000);
            out[20_000..].iter().map(|o| f64::from(o[0] - o[1]).powi(2)).sum::<f64>()
        };
        assert_eq!(difference(0.5), 0.0);
        assert!(difference(1.0) > 1.0);
    }
}
