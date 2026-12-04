//! Serum's reverb in its Hall mode, as its code builds it (serum-notes/serum-reverb.md, section 2):
//! the two sides summed into a pre-delay, an allpass, a high cut and a low cut, then five combs
//! for each side with a low pass in each loop, their sums each through six allpasses in a row,
//! and the two sides crossed by the width. Each sample of a sound l, r, the lengths in samples at
//! 44.1 kHz and scaled by the rate:
//!
//! ```text
//! x = pre-delay(l + r), d = floor(1 + 11,025 (rate / 44,100) pre-delay seconds / 0.25) samples back
//! v = ap[n - 661];  w = x + 0.68 v;  ap[n] = w;  a = v - 0.68 w
//! u = 0.2 x + 0.04 a
//! u = high cut(u), then u = u - low cut'(u)      each two one-poles in a row, its input held to +-1
//! comb i, for each side:  y = line[n - d_i];  low = (1 - damping) y + damping low;
//!                        line[n] = 0.97 size low + u;  sum += y
//! d_i = floor(1 + (N_i - 2)(0.582 size + 0.395)), 0.398 on the right
//! allpass j, six in a row on each side's sum: as the first, of gain 0.68
//! left = (1 + width)/2 L + (1 - width)/2 R, and the right likewise
//! ```
//!
//! A one-pole at a cutoff f is the bilinear one, y = (1 - p)/2 (x + x') + p y', p = tan(pi/4 -
//! pi f / rate): Serum's coefficient law, 3.6 c^2 - 1.6 c^4 - 1 of its knob c, is this at 44.1 kHz
//! for the f its knob gives, which the import works out, so the reverb sounds the same at any rate.

use libm::tanf;

/// The combs' lengths at 44.1 kHz, left and right, as Serum makes them.
const COMBS: [[usize; 5]; 2] = [[1889, 2003, 2141, 2269, 2437], [1879, 2011, 2131, 2281, 2417]];
/// The allpasses' lengths after the combs.
const ALLPASSES: [[usize; 6]; 2] = [[509, 541, 577, 613, 653, 701], [541, 569, 607, 643, 691, 733]];
/// The allpass before the filters.
const DIFFUSER: usize = 661;
/// The pre-delay's line at 44.1 kHz: 250 ms and two.
const PRE_DELAY: usize = 11_027;
/// The longest pre-delay, in seconds.
pub const LONGEST_PRE_DELAY: f32 = 0.25;
const GAIN: f32 = 0.68;

#[derive(Clone, Copy, Debug)]
pub struct HallSettings {
    /// 0 to 1: the combs' feedback 0.97 size, and how much of their lines they use.
    pub size: f32,
    /// Seconds, 0 to 0.25.
    pub pre_delay: f32,
    /// 0 to 1: how much of the last sample each comb's low pass keeps.
    pub damping: f32,
    /// Hertz: the high pass's cutoff, at half the rate silence.
    pub low_cut: f32,
    /// Hertz: the low pass's cutoff, at half the rate everything through.
    pub high_cut: f32,
    /// 0 for both sides the same, 1 for each its own.
    pub width: f32,
}

/// A line read at a distance from where it is written.
struct Line {
    at: usize,
    start: usize,
    length: usize,
}

/// A one-pole low pass twice over, Serum's reverb's filter.
#[derive(Default)]
struct TwoPoles {
    cutoff: f32,
    pole: f32,
    previous: f32,
    first: f32,
    second: f32,
}

impl TwoPoles {
    fn new() -> Self {
        Self { cutoff: -1.0, ..Self::default() }
    }

    /// The low pass of x, held to +-1 first, and that x.
    #[inline(always)]
    fn low(&mut self, x: f32, cutoff: f32, per_sample: f32) -> (f32, f32) {
        if cutoff != self.cutoff {
            self.cutoff = cutoff;
            let theta = (cutoff * per_sample).clamp(0.0, core::f32::consts::FRAC_PI_2);
            self.pole = tanf(core::f32::consts::FRAC_PI_4 - theta);
        }
        let x = x.clamp(-1.0, 1.0);
        let (p, b) = (self.pole, 0.5 * (1.0 - self.pole));
        let first = b * (x + self.previous) + p * self.first;
        let second = b * (first + self.first) + p * self.second;
        self.previous = x;
        self.first = first;
        self.second = second;
        (second, x)
    }
}

pub struct Hall {
    buffer: Vec<f32>,
    pre: Line,
    diffuser: Line,
    combs: [[Line; 5]; 2],
    allpasses: [[Line; 6]; 2],
    lows: [[f32; 5]; 2],
    high: TwoPoles,
    low: TwoPoles,
    /// Radians a hertz is, pi over the rate.
    per_hertz: f32,
}

impl Hall {
    fn scaled(length: usize, sample_rate: f64) -> usize {
        ((length as f64 * sample_rate / 44_100.0).round() as usize).max(2)
    }

    fn lengths(sample_rate: f64) -> impl Iterator<Item = usize> {
        [PRE_DELAY, DIFFUSER]
            .into_iter()
            .chain(COMBS.into_iter().flatten())
            .chain(ALLPASSES.into_iter().flatten())
            .map(move |n| Self::scaled(n, sample_rate))
    }

    /// The bytes [`Hall::new`] takes at `sample_rate`.
    pub fn bytes(sample_rate: f64) -> usize {
        Self::lengths(sample_rate).sum::<usize>() * size_of::<f32>()
    }

    pub fn new(sample_rate: f64) -> Self {
        let mut start = 0;
        let mut lines = Self::lengths(sample_rate).map(|length| {
            let line = Line { at: 0, start, length };
            start += length;
            line
        });
        let mut next = || lines.next().expect("as many lines as lengths");
        let pre = next();
        let diffuser = next();
        let combs = [(); 2].map(|_| [(); 5].map(|_| next()));
        let allpasses = [(); 2].map(|_| [(); 6].map(|_| next()));
        Self {
            buffer: vec![0.0; start],
            pre,
            diffuser,
            combs,
            allpasses,
            lows: [[0.0; 5]; 2],
            high: TwoPoles::new(),
            low: TwoPoles::new(),
            per_hertz: (core::f64::consts::PI / sample_rate) as f32,
        }
    }

    /// Silence, as when it was made: every line emptied and back at its start, every filter still.
    pub fn clear(&mut self) {
        self.buffer.fill(0.0);
        let lines = [&mut self.pre, &mut self.diffuser].into_iter();
        for line in lines.chain(self.combs.iter_mut().flatten()).chain(self.allpasses.iter_mut().flatten()) {
            line.at = 0;
        }
        self.lows = [[0.0; 5]; 2];
        self.high = TwoPoles::new();
        self.low = TwoPoles::new();
    }

    /// Reads `back` samples behind the line's place, writes `x` there, and moves it on.
    #[inline(always)]
    fn delay(buffer: &mut [f32], line: &mut Line, back: usize, x: f32) -> f32 {
        let from = if line.at >= back { line.at - back } else { line.at + line.length - back };
        let y = buffer[line.start + from];
        buffer[line.start + line.at] = x;
        line.at += 1;
        if line.at == line.length {
            line.at = 0;
        }
        y
    }

    #[inline(always)]
    fn allpass(buffer: &mut [f32], line: &mut Line, x: f32) -> f32 {
        let v = buffer[line.start + line.at];
        let w = x + GAIN * v;
        buffer[line.start + line.at] = w;
        line.at += 1;
        if line.at == line.length {
            line.at = 0;
        }
        v - GAIN * w
    }

    /// The wet sound of a sample.
    pub fn next(&mut self, [l, r]: [f32; 2], s: &HallSettings) -> [f32; 2] {
        let buffer = &mut self.buffer[..];
        let span = (self.pre.length - 2) as f32;
        let seconds = s.pre_delay.clamp(0.0, LONGEST_PRE_DELAY);
        let back = ((1.0 + span * seconds / LONGEST_PRE_DELAY) as usize).min(self.pre.length - 1);
        let x = Self::delay(buffer, &mut self.pre, back, l + r);
        let a = Self::allpass(buffer, &mut self.diffuser, x);
        let u = 0.2 * x + 0.04 * a;
        let (u, _) = self.high.low(u, s.high_cut, self.per_hertz);
        let (low, u) = self.low.low(u, s.low_cut, self.per_hertz);
        let u = u - low;
        let size = s.size.clamp(0.0, 1.0);
        let feedback = 0.97 * size;
        let damping = s.damping.clamp(0.0, 1.0);
        let mut sums = [0.0; 2];
        for (side, offset) in [0.395, 0.398].into_iter().enumerate() {
            let along = 0.582 * size + offset;
            for (i, line) in self.combs[side].iter_mut().enumerate() {
                let back = ((1.0 + (line.length - 2) as f32 * along) as usize).min(line.length - 1);
                let from = if line.at >= back { line.at - back } else { line.at + line.length - back };
                let y = buffer[line.start + from];
                let held = &mut self.lows[side][i];
                *held = (1.0 - damping) * y + damping * *held;
                buffer[line.start + line.at] = feedback * *held + u;
                line.at += 1;
                if line.at == line.length {
                    line.at = 0;
                }
                sums[side] += y;
            }
            for line in &mut self.allpasses[side] {
                sums[side] = Self::allpass(buffer, line, sums[side]);
            }
        }
        let width = s.width.clamp(0.0, 1.0);
        let (own, other) = (0.5 + 0.5 * width, 0.5 - 0.5 * width);
        [own * sums[0] + other * sums[1], own * sums[1] + other * sums[0]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> HallSettings {
        HallSettings { size: 0.8, pre_delay: 0.0, damping: 0.3, low_cut: 50.0, high_cut: 10_000.0, width: 1.0 }
    }

    #[test]
    fn a_click_comes_back_after_the_shortest_comb_and_its_allpasses() {
        // At 44.1 kHz and size 0, the shortest comb, 1889 on the left, is 1 + 1887 * 0.395 = 746
        // samples back, after the pre-delay's 1; nothing comes out before.
        let mut h = Hall::new(44_100.0);
        let s = HallSettings { size: 0.0, ..settings() };
        let out: Vec<[f32; 2]> = (0..2000).map(|i| h.next(if i == 0 { [0.5, 0.0] } else { [0.0; 2] }, &s)).collect();
        let first = out.iter().position(|o| o[0].abs() + o[1].abs() > 1e-9).unwrap();
        assert_eq!(first, 1 + 746);
    }

    #[test]
    fn the_tail_lasts_longer_at_a_larger_size() {
        let tail = |size: f32| {
            let mut h = Hall::new(44_100.0);
            let s = HallSettings { size, ..settings() };
            let out: Vec<f32> =
                (0..88_200).map(|i| h.next(if i == 0 { [0.5, 0.5] } else { [0.0; 2] }, &s)[0]).collect();
            let late: f32 = out[66_150..].iter().map(|v| v * v).sum();
            let early: f32 = out[..22_050].iter().map(|v| v * v).sum();
            10.0 * (late / early).log10()
        };
        assert!(tail(0.95) > tail(0.6) + 20.0, "{} {}", tail(0.95), tail(0.6));
    }

    #[test]
    fn with_no_width_both_sides_are_the_same() {
        let mut h = Hall::new(48_000.0);
        let s = HallSettings { width: 0.0, ..settings() };
        for i in 0..20_000 {
            let o = h.next(if i % 977 == 0 { [0.5, -0.2] } else { [0.0; 2] }, &s);
            assert_eq!(o[0], o[1]);
        }
    }

    #[test]
    fn a_low_cut_at_half_the_rate_is_silence_and_a_high_cut_there_lets_all_through() {
        let mut h = Hall::new(44_100.0);
        let s = HallSettings { low_cut: 22_050.0, ..settings() };
        for i in 0..10_000 {
            let o = h.next(if i % 300 == 0 { [0.5, 0.5] } else { [0.0; 2] }, &s);
            assert!(o[0].abs() < 1e-6 && o[1].abs() < 1e-6);
        }
        let mut f = TwoPoles::new();
        for x in [0.3, -0.5, 0.9, 0.1] {
            let (y, _) = f.low(x, 22_050.0, core::f32::consts::PI / 44_100.0);
            assert!((y - x).abs() < 1e-5, "{y} {x}");
        }
    }

    #[test]
    fn finite_at_every_extreme() {
        for size in [0.0, 1.0] {
            for damping in [0.0, 1.0] {
                for (low_cut, high_cut) in [(0.0, 0.0), (0.0, 30_000.0), (20.0, 20_000.0)] {
                    let mut h = Hall::new(96_000.0);
                    let s = HallSettings { size, pre_delay: 1.0, damping, low_cut, high_cut, width: 0.5 };
                    for i in 0..50_000 {
                        let x = if i < 1000 { 4.0 * ((i * 7919) % 13) as f32 - 24.0 } else { 0.0 };
                        let o = h.next([x, -x], &s);
                        assert!(o[0].is_finite() && o[1].is_finite() && o[0].abs() < 1e3);
                    }
                }
            }
        }
    }
}
