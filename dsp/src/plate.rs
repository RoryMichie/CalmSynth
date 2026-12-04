//! Serum's reverb in its Plate mode, as its code builds it (serum-notes/serum-reverb.md, section
//! 3): each side through a high shelf and a low shelf, three allpasses whose lengths an LFO
//! sweeps, and a long line back into the other side's input, the two sides a loop through each
//! other. Each sample of a sound l, r, lengths in milliseconds (s the size, o a side's offsets):
//!
//! ```text
//! x_l = low shelf(high shelf(l + back_l));  x_r likewise with back_r
//! x_l through allpasses of s 2^(-8/12), s 2^(-4/12), s, each + lfo_i;  x_r of s 2^(-10/12),
//!     s 2^(-6/12), s 2^(-2/12), each - lfo_i;  each length glided toward its own by 1/3001
//! back_r = clamp(line_l[n - m_l] 10^(-3 m_l / T), -1, 1),  m_l = s 2^(7/12) + lfo_4, as samples
//! back_l likewise of the right, m_r = s 2^(5/12) - lfo_4
//! lfo_i = depth sin(2 pi (phase - (i - 1)/14)),  phase += rate / sample rate
//! out = dry (l, r) + wet (x_l, x_r)
//! ```
//!
//! An allpass is Schroeder's of gain 0.625, its line read between samples by a first-order
//! allpass of 1 less the fraction; the long lines read straight between two samples. Serum takes
//! the long lines' milliseconds as samples, so they are short, a few milliseconds at 44.1 kHz;
//! they are kept so, scaled by the rate. Serum's arithmetic rounds toward zero, so its glides stop
//! about 1/3001 of a step short of where they head (0.011 ms below 32 to 64 ms); the glides here
//! are made so in single precision, so that the lengths sit where Serum's do.

use libm::{powf, sinf, sqrtf, tanf};

/// Serum's allpass lines, 1049 ms long.
const LONGEST_ALLPASS: f64 = 1.049;
/// The longest size, in seconds.
pub const LONGEST_SIZE: f32 = 1.0;
/// The deepest sweep, in seconds.
pub const DEEPEST: f32 = 0.01;
const GAIN: f32 = 0.625;
/// The glide's share of the way a sample at 44.1 kHz.
const GLIDE: f32 = 0.000_333_222_27;
/// The allpasses' offsets in semitones, left then right, and the long lines'.
const OFFSETS: [[f32; 3]; 2] = [[8.0, 4.0, 0.0], [10.0, 6.0, 2.0]];
const LONG: [f32; 2] = [-7.0, -5.0];

#[derive(Clone, Copy, Debug)]
pub struct PlateSettings {
    /// Seconds: the middle left allpass's length, which sets the others.
    pub size: f32,
    /// Seconds to fall 60 dB once round the loop.
    pub decay: f32,
    pub low_cut: f32,
    /// As a multiplier, at and below the low cut.
    pub low_gain: f32,
    pub high_cut: f32,
    /// As a multiplier, at and above the high cut.
    pub high_gain: f32,
    /// Hertz.
    pub rate: f32,
    /// Seconds each length swings either way.
    pub depth: f32,
}

/// The value nearest x in single precision toward zero, as Serum's arithmetic rounds.
#[inline(always)]
fn toward_zero(x: f64) -> f32 {
    let f = x as f32;
    if f64::from(f).abs() > x.abs() { f32::from_bits(f.to_bits() - 1) } else { f }
}

/// A glide of Serum's: a share of the way to the target each sample, in single precision
/// rounding toward zero.
#[derive(Clone, Copy, Default)]
struct Glide(f32);

impl Glide {
    #[inline(always)]
    fn toward(&mut self, target: f32, share: f32) -> f32 {
        let gap = toward_zero(f64::from(target) - f64::from(self.0));
        let step = toward_zero(f64::from(gap) * f64::from(share));
        self.0 = toward_zero(f64::from(self.0) + f64::from(step));
        self.0
    }

    /// Where a glide from 0 toward `target` stops: the first place, walking up a unit of the
    /// last place at a time as it does at the end, where the step rounds to nothing.
    fn settled(target: f32, share: f32) -> f32 {
        if target <= 0.0 {
            return 0.0;
        }
        let mut s = Glide(toward_zero(f64::from(target) - 4.0 * f64::from(ulp(target)) / f64::from(share)).max(0.0));
        loop {
            let before = s.0;
            let gap = toward_zero(f64::from(target) - f64::from(before));
            let step = toward_zero(f64::from(gap) * f64::from(share));
            if step < ulp(before) {
                return before;
            }
            s.0 = f32::from_bits(before.to_bits() + 1);
        }
    }
}

fn ulp(x: f32) -> f32 {
    f32::from_bits(x.abs().to_bits() + 1) - x.abs()
}

/// Simper's state-variable shelf, high or low.
#[derive(Clone, Copy, Default)]
struct Shelf {
    key: (f32, f32),
    a1: f32,
    a2: f32,
    a3: f32,
    m: [f32; 3],
    ic1: f32,
    ic2: f32,
}

impl Shelf {
    fn set(&mut self, cutoff: f32, gain: f32, high: bool, per_hertz: f32) {
        if self.key == (cutoff, gain) {
            return;
        }
        self.key = (cutoff, gain);
        // Simper's A, the square root of the shelf's gain.
        let a = sqrtf(gain.max(1e-6));
        let t = tanf((cutoff * per_hertz).clamp(1e-6, 1.57));
        let k = 1.0 / 0.3;
        let g = if high { t * sqrtf(a) } else { t / sqrtf(a) };
        self.a1 = 1.0 / (1.0 + g * (g + k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
        self.m = if high { [a * a, k * (1.0 - a) * a, 1.0 - a * a] } else { [1.0, k * (a - 1.0), a * a - 1.0] };
    }

    #[inline(always)]
    fn run(&mut self, v0: f32) -> f32 {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        self.m[0] * v0 + self.m[1] * v1 + self.m[2] * v2
    }
}

struct Line {
    start: usize,
    length: usize,
    at: usize,
    last: f32,
}

pub struct Plate {
    buffer: Vec<f32>,
    allpasses: [[Line; 3]; 2],
    long: [Line; 2],
    shelves: [[Shelf; 2]; 2],
    glides: [[Glide; 4]; 2],
    settled: bool,
    phase: f32,
    back: [f32; 2],
    /// Samples a millisecond is.
    per_ms: f32,
    /// Samples at this rate a sample at 44.1 kHz is.
    scale: f32,
    per_hertz: f32,
    per_sample: f32,
    share: f32,
}

impl Plate {
    fn lengths(sample_rate: f64) -> [usize; 2] {
        let allpass = (LONGEST_ALLPASS * sample_rate) as usize + 4;
        let longest = f64::from(LONGEST_SIZE) * 1000.0 * 2f64.powf(7.0 / 12.0) + f64::from(DEEPEST) * 1000.0;
        let long = (longest * sample_rate / 44_100.0) as usize + 4;
        [allpass, long]
    }

    /// The bytes [`Plate::new`] takes at `sample_rate`.
    pub fn bytes(sample_rate: f64) -> usize {
        let [allpass, long] = Self::lengths(sample_rate);
        (6 * allpass + 2 * long) * size_of::<f32>()
    }

    pub fn new(sample_rate: f64) -> Self {
        let [allpass, long] = Self::lengths(sample_rate);
        let mut start = 0;
        let mut line = |length: usize| {
            let l = Line { start, length, at: 0, last: 0.0 };
            start += length;
            l
        };
        let allpasses = [(); 2].map(|_| [(); 3].map(|_| line(allpass)));
        let long = [(); 2].map(|_| line(long));
        Self {
            buffer: vec![0.0; start],
            allpasses,
            long,
            shelves: [[Shelf::default(); 2]; 2],
            glides: [[Glide::default(); 4]; 2],
            settled: false,
            phase: 0.0,
            back: [0.0; 2],
            per_ms: (sample_rate / 1000.0) as f32,
            scale: (sample_rate / 44_100.0) as f32,
            per_hertz: (core::f64::consts::PI / sample_rate) as f32,
            per_sample: (1.0 / sample_rate) as f32,
            share: (1.0 - (1.0 - f64::from(GLIDE)).powf(44_100.0 / sample_rate)) as f32,
        }
    }

    /// Silence, as when it was made: every line emptied and back at its start, the shelves still,
    /// and the glides and the sweep where they began.
    pub fn clear(&mut self) {
        self.buffer.fill(0.0);
        for line in self.allpasses.iter_mut().flatten().chain(&mut self.long) {
            line.at = 0;
            line.last = 0.0;
        }
        self.shelves = [[Shelf::default(); 2]; 2];
        self.glides = [[Glide::default(); 4]; 2];
        self.settled = false;
        self.phase = 0.0;
        self.back = [0.0; 2];
    }

    #[inline(always)]
    fn allpass(buffer: &mut [f32], line: &mut Line, x: f32, samples: f32) -> f32 {
        let whole = samples.floor();
        let back = (whole as usize).clamp(1, line.length - 2);
        let eta = 1.0 - (samples - whole);
        let from = if line.at >= back { line.at - back } else { line.at + line.length - back };
        let before = if from == 0 { line.length - 1 } else { from - 1 };
        let y = eta * buffer[line.start + from] + buffer[line.start + before] - eta * line.last;
        line.last = y;
        let v = x + GAIN * y;
        buffer[line.start + line.at] = v;
        line.at += 1;
        if line.at == line.length {
            line.at = 0;
        }
        y - GAIN * v
    }

    #[inline(always)]
    fn long(buffer: &mut [f32], line: &mut Line, x: f32, samples: f32) -> f32 {
        let samples = samples.clamp(1.0, (line.length - 2) as f32);
        let mut t = line.at as f32 - samples;
        if t < 0.0 {
            t += line.length as f32;
        }
        // A reading a hair behind the start, in a line long enough that adding its length
        // rounds to the length in single precision, is the start.
        if t >= line.length as f32 {
            t -= line.length as f32;
        }
        let i = t as usize;
        let j = if i + 1 == line.length { 0 } else { i + 1 };
        let f = t - i as f32;
        let y = (1.0 - f) * buffer[line.start + i] + f * buffer[line.start + j];
        buffer[line.start + line.at] = x;
        line.at += 1;
        if line.at == line.length {
            line.at = 0;
        }
        y
    }

    /// The wet sound of a sample.
    pub fn next(&mut self, [l, r]: [f32; 2], s: &PlateSettings) -> [f32; 2] {
        let size = s.size.clamp(0.001, LONGEST_SIZE) * 1000.0;
        let depth = s.depth.clamp(0.0, DEEPEST) * 1000.0;
        let decay = s.decay.max(0.001) * 1000.0;
        // Rounding toward zero, as Serum's sum does, which runs it a little slow.
        let step = toward_zero(f64::from(s.rate.max(0.0)) * f64::from(self.per_sample));
        self.phase = toward_zero(f64::from(self.phase) + f64::from(step));
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let lfo = [0.0, 1.0, 2.0, 3.0].map(|i| depth * sinf(core::f32::consts::TAU * (self.phase - i / 14.0)));
        let targets = |side: usize, i: usize| {
            let sign = if side == 0 { 1.0 } else { -1.0 };
            size * powf(2.0, -OFFSETS[side][i] / 12.0) + sign * lfo[i]
        };
        let long_targets = [0, 1].map(|side| size * powf(2.0, -LONG[side] / 12.0));
        if !self.settled {
            // Where Serum's glides stand once settled from nothing.
            self.settled = true;
            for side in 0..2 {
                for i in 0..3 {
                    self.glides[side][i] = Glide(Glide::settled(targets(side, i), self.share));
                }
                self.glides[side][3] = Glide(Glide::settled(long_targets[side], self.share));
            }
        }
        for side in 0..2 {
            let [high, low] = &mut self.shelves[side];
            high.set(s.high_cut, s.high_gain, true, self.per_hertz);
            low.set(s.low_cut, s.low_gain, false, self.per_hertz);
        }
        let buffer = &mut self.buffer[..];
        let mut x = [l + self.back[0], r + self.back[1]];
        for side in 0..2 {
            let [high, low] = &mut self.shelves[side];
            x[side] = low.run(high.run(x[side]));
            for i in 0..3 {
                let ms = self.glides[side][i].toward(targets(side, i), self.share);
                x[side] = Self::allpass(buffer, &mut self.allpasses[side][i], x[side], ms * self.per_ms);
            }
        }
        for side in 0..2 {
            let sign = if side == 0 { 1.0 } else { -1.0 };
            let m = self.glides[side][3].toward(long_targets[side], self.share) + sign * lfo[3];
            let y = Self::long(buffer, &mut self.long[side], x[side], m * self.scale);
            let g = powf(10.0, -3.0 * m / decay);
            self.back[1 - side] = (y * g).clamp(-1.0, 1.0);
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> PlateSettings {
        PlateSettings {
            size: 0.05,
            decay: 2.0,
            low_cut: 90.0,
            low_gain: 1.0,
            high_cut: 3330.0,
            high_gain: 0.5,
            rate: 0.5,
            depth: 0.0005,
        }
    }

    #[test]
    fn a_glide_stops_where_serum_s_does() {
        // Copied from Serum: lengths of 42.7472 and 101.6705 ms stood at 42.7358 and 101.6477.
        for (target, serum) in [(42.747_196, 42.7358), (101.670_54, 101.6477), (38.083_424, 38.072)] {
            let settled = Glide::settled(target, GLIDE);
            assert!((settled - serum).abs() < 2e-4, "{target}: {settled} against {serum}");
            let mut g = Glide(0.0);
            for _ in 0..200_000 {
                g.toward(target, GLIDE);
            }
            assert_eq!(g.0, settled);
        }
    }

    #[test]
    fn a_long_line_read_a_hair_behind_its_start_reads_the_start() {
        // 280,608 samples, the long line at 96 kHz: 5 less a step above 5 is a few ten-millionths
        // behind the start, which added to the length rounds to the length in single precision,
        // and read past the line's end (two Serum presets' plates panicked).
        let length = 280_608;
        let mut buffer = vec![0.0; length];
        buffer[4] = 1.0;
        let mut line = Line { start: 0, length, at: 5, last: 0.0 };
        let y = Plate::long(&mut buffer, &mut line, 0.0, f32::from_bits(5.0f32.to_bits() + 1));
        assert_eq!(y, 0.0);
    }

    #[test]
    fn the_first_sound_is_the_three_allpasses_turned_over() {
        // Each allpass gives -0.625 of what comes in at once, so the first sample out is
        // -0.244 of the first in, the shelves passing it whole at a gain of 1.
        let mut p = Plate::new(44_100.0);
        let s = PlateSettings { high_gain: 1.0, ..settings() };
        let out = p.next([0.5, 0.25], &s);
        assert!((out[0] + 0.5 * 0.625f32.powi(3)).abs() < 1e-6, "{out:?}");
        assert!((out[1] + 0.25 * 0.625f32.powi(3)).abs() < 1e-6, "{out:?}");
    }

    #[test]
    fn the_tail_lasts_longer_with_a_longer_decay() {
        let tail = |decay: f32| {
            let mut p = Plate::new(48_000.0);
            let s = PlateSettings { decay, ..settings() };
            let out: Vec<f32> =
                (0..96_000).map(|i| p.next(if i == 0 { [0.5, 0.5] } else { [0.0; 2] }, &s)[0]).collect();
            let late: f32 = out[72_000..].iter().map(|v| v * v).sum();
            let early: f32 = out[..24_000].iter().map(|v| v * v).sum();
            10.0 * (late / early).log10()
        };
        assert!(tail(8.0) > tail(0.5) + 20.0, "{} {}", tail(8.0), tail(0.5));
    }

    #[test]
    fn finite_at_every_extreme() {
        for size in [0.0, 1.0] {
            for decay in [0.0, 200.0] {
                for (rate, depth) in [(0.0, 0.0), (20.0, 0.01)] {
                    let mut p = Plate::new(96_000.0);
                    let s = PlateSettings {
                        size,
                        decay,
                        low_cut: 20_000.0,
                        low_gain: 16.0,
                        high_cut: 10.0,
                        high_gain: 0.0,
                        rate,
                        depth,
                    };
                    for i in 0..30_000 {
                        let x = if i < 500 { ((i * 7919) % 13) as f32 - 6.0 } else { 0.0 };
                        let o = p.next([x, -x], &s);
                        assert!(o[0].is_finite() && o[1].is_finite(), "{size} {decay} {rate}");
                    }
                }
            }
        }
    }
}
