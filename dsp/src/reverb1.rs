//! Surge XT's Reverb 1, ported from sst-effects' Reverb1.h (GPL-3.0-or-later; CREDITS.md), with
//! its controls in natural units (Rory, 5 October 2026).
//!
//! Sixteen delay lines, each read through a one-pole low pass, the damping, and fed back through
//! a Householder matrix, I - (2 / 16) 1 1^T, with the sound: every line takes
//!
//! ```text
//! line_t <- g_t (fb + y_t),   fb = -(2 / 16) sum_t y_t + pre-delayed input
//! g_t = 0.001 ^ (length_t / T60)
//! ```
//!
//! so that each falls 60 dB in the decay whatever its length. Four room shapes are four sets of
//! lengths, Surge's own, in 256ths of a sample at 48 kHz (the rate Surge is heard at here, its
//! own lengths being samples at whatever the rate is), scaled by the size. The lines are
//! panned evenly from left to right and summed; the wet sound then passes a low cut, a peaking
//! band two octaves wide (Orfanidis's design, as Surge's peakEQ), and a high cut, each a biquad,
//! and its side is scaled by the width.
//!
//! Surge works out its control values once a block of 32; so does this, at its own count of
//! samples, so that it is the same whatever the host's blocks. The EQ's filters are aimed only
//! every 32nd block, and their coefficients glide there by a one-pole lag of 0.004 a sample, as
//! Surge's BiquadFilter's do; a cut switched off neither runs nor glides.

use crate::line::Line;

/// The lines.
const TAPS: usize = 16;
/// The rate the shapes' lengths are counted at: Surge counts them in samples at whatever its
/// rate is, so they are its own at 48 kHz.
const DESIGN_RATE: f64 = 48_000.0;
/// Samples between control values, as Surge's block.
pub const CONTROL: usize = 32;
/// Control steps between aims of the EQ's filters: Surge's `b`, counting blocks to 32.
const FILTER_STEPS: usize = 32;
/// How far a filter's coefficients move towards their aim each sample, Surge's `d_lp`.
const GLIDE: f64 = 0.004;

/// Each shape's lengths, in 256ths of a sample at 48 kHz and a size of 1, Surge's own.
const SHAPES: [[u32; TAPS]; 4] = [
    [
        1339934, 962710, 1004427, 1103966, 1198575, 1743348, 1033425, 933313, 949407, 1402754, 1379894, 1225304,
        1135598, 1402107, 956152, 1137737,
    ],
    [
        1265607, 844703, 856159, 1406425, 786608, 1163557, 1091206, 1129434, 1270379, 896997, 1415393, 782808, 868582,
        1234463, 1000336, 968299,
    ],
    [
        1293101, 1334867, 1178781, 1850949, 1663760, 1982922, 1211021, 1824481, 1520266, 1351822, 1102711, 1513696,
        1057618, 1671799, 1406360, 1170468,
    ],
    [
        1833435, 2462309, 2711583, 2219764, 1664194, 2109157, 1626137, 1434473, 2271242, 1621375, 1831218, 2640903,
        1577737, 1871624, 2439164, 1427343,
    ],
];

/// How many shapes there are.
pub const SHAPE_COUNT: usize = SHAPES.len();
/// The least and most size, a multiplier of the shape's lengths: Surge's size of 0 to 100
/// percent is 0 to 2 of it, 50 percent being 1. At 0 every line is a sample long, as in Surge,
/// which reads each line before it writes it (Thump Basses and Octaban, their rooms 0 and 0.8
/// percent, rang at other resonances when held to a least of 0.05; the sweep, 5 November 2026).
pub const LEAST_SIZE: f64 = 0.0;
pub const MOST_SIZE: f64 = 2.0;
/// The longest pre-delay, in seconds.
pub const LONGEST_PRE_DELAY: f64 = 1.0;

/// What a reverb is set to, at a control step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Seconds before the reverb begins.
    pub pre_delay: f32,
    /// Seconds to fall 60 dB.
    pub decay: f32,
    /// Where the one-pole low pass in each line is, in hertz: its pole is exp(-2 pi f / rate),
    /// as Surge's damping is, held from 0.01 to 0.99.
    pub damping: f32,
    /// The low cut's frequency, a high pass of Q 0.5; at nothing or below, none.
    pub low_cut: f32,
    /// The peaking band's frequency and gain in dB.
    pub peak_frequency: f32,
    pub peak_gain: f32,
    /// The high cut's frequency; past half the rate, none, as Surge's.
    pub high_cut: f32,
    /// What the side is multiplied by.
    pub width: f32,
}

/// A biquad in Surge's form, transposed direct form II in double precision, its coefficients
/// gliding to their aim by a one-pole lag, as Surge's BiquadFilter's `vlag`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Biquad {
    /// b0, b1, b2, a1, a2 now, and where they go.
    now: [f64; 5],
    target: [f64; 5],
    started: bool,
    registers: [[f64; 2]; 2],
}

impl Biquad {
    /// Sets where the coefficients go, from a0, a1, a2, b0, b1, b2; the first time, at once.
    pub(crate) fn aim(&mut self, a: [f64; 3], b: [f64; 3]) {
        let inverse = 1.0 / a[0];
        self.target = [b[0] * inverse, b[1] * inverse, b[2] * inverse, a[1] * inverse, a[2] * inverse];
        if !self.started {
            self.now = self.target;
            self.started = true;
        }
    }

    /// The coefficients a sample on: Surge's `v = v (1 - 0.004) + target 0.004`.
    #[inline(always)]
    pub(crate) fn advance(&mut self) {
        for i in 0..5 {
            self.now[i] = self.now[i] * (1.0 - GLIDE) + self.target[i] * GLIDE;
        }
    }

    #[inline(always)]
    pub(crate) fn run(&mut self, side: usize, x: f32) -> f32 {
        let [b0, b1, b2, a1, a2] = self.now;
        let x = f64::from(x);
        let [r0, r1] = &mut self.registers[side];
        let out = x * b0 + *r0;
        *r0 = x * b1 - a1 * out + *r1;
        *r1 = x * b2 - a2 * out;
        out as f32
    }
}

/// Surge's high pass: a, b of the RBJ high pass at `omega` and `q`; none past pi.
pub(crate) fn high_pass(omega: f64, q: f64) -> ([f64; 3], [f64; 3]) {
    if omega > std::f64::consts::PI {
        return ([1.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    }
    let (cosi, sinu) = (omega.cos(), omega.sin());
    let alpha = sinu / (2.0 * q);
    ([1.0 + alpha, -2.0 * cosi, 1.0 - alpha], [(1.0 + cosi) * 0.5, -(1.0 + cosi), (1.0 + cosi) * 0.5])
}

/// Surge's LP2B: a low pass that keeps a little more of the top than the RBJ one, by a gain
/// G1 at half the rate matched to the analog filter's; none past pi.
pub(crate) fn low_pass_2b(omega: f64, q: f64) -> ([f64; 3], [f64; 3]) {
    use std::f64::consts::PI;
    if omega > PI {
        return ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    }
    let w_sq = omega * omega;
    let den = w_sq * w_sq + PI.powi(4) + w_sq * PI * PI * (1.0 / q - 2.0);
    let g1 = (((w_sq * w_sq) / den).sqrt() * 0.5).min(1.0);
    let (cosi, sinu) = (omega.cos(), omega.sin());
    let alpha = sinu / (2.0 * q);
    let a = 2.0 * g1.sqrt() * (2.0 - g1).sqrt();
    (
        [1.0 + alpha, -2.0 * cosi, 1.0 - alpha],
        [
            (1.0 - cosi + g1 * (1.0 + cosi) + a * sinu) * 0.5,
            1.0 - cosi - g1 * (1.0 + cosi),
            (1.0 - cosi + g1 * (1.0 + cosi) - a * sinu) * 0.5,
        ],
    )
}

/// Surge's peakEQ: Orfanidis's peaking band at `omega`, `bandwidth` octaves wide, `gain` dB,
/// its gain at half the rate matched to the analog band's.
pub(crate) fn peak(omega: f64, bandwidth: f64, gain: f64) -> ([f64; 3], [f64; 3]) {
    use std::f64::consts::PI;
    let square = |x: f64| x * x;
    let (mut g, gb, g0) = (10f64.powf(gain / 20.0), 10f64.powf(gain * 0.5 / 20.0), 1.0);
    if (g - g0).abs() <= 0.00001 {
        return ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    }
    let mut w0 = omega;
    let bandwidth = bandwidth.max(0.0001);
    let dww = 2.0 * w0 * ((2f64.ln() / 2.0) * bandwidth).sinh();
    let f = (g * g - gb * gb).abs();
    let mut g00 = (g * g - g0 * g0).abs();
    let mut f00 = (gb * gb - g0 * g0).abs();
    let num = g0 * g0 * square(w0 * w0 - PI * PI) + g * g * f00 * PI * PI * dww * dww / f;
    let den = square(w0 * w0 - PI * PI) + f00 * PI * PI * dww * dww / f;
    let g1 = (num / den).sqrt();
    if omega > PI {
        g = g1 * 0.9999;
        w0 = PI - 0.00001;
        g00 = (g * g - g0 * g0).abs();
        f00 = (gb * gb - g0 * g0).abs();
    }
    let g01 = (g * g - g0 * g1).abs();
    let g11 = (g * g - g1 * g1).abs();
    let f01 = (gb * gb - g0 * g1).abs();
    let f11 = (gb * gb - g1 * g1).abs();
    let w2 = (g11 / g00).sqrt() * square((w0 / 2.0).tan());
    let w_lower = w0 * 2f64.powf(-0.5 * bandwidth);
    let w_upper =
        2.0 * ((f00 / f11).sqrt() * (g11 / g00).sqrt() * square((w0 / 2.0).tan()) / (w_lower / 2.0).tan()).atan();
    let dw = (w_upper - w_lower).abs();
    let dw_big = (1.0 + (f00 / f11).sqrt() * w2) * (dw / 2.0).tan();
    let c = f11 * dw_big * dw_big - 2.0 * w2 * (f01 - (f00 * f11).sqrt());
    let d = 2.0 * w2 * (g01 - (g00 * g11).sqrt());
    let a = ((c + d) / f).sqrt();
    let b = ((g * g * c + gb * gb * d) / f).sqrt();
    ([1.0 + w2 + a, -2.0 * (1.0 - w2), 1.0 + w2 - a], [g1 + g0 * w2 + b, -2.0 * (g1 - g0 * w2), g1 - b + g0 * w2])
}

/// A one-pole coefficient from a frequency, exp(-2 pi f / rate), held from 0.01 to 0.99 as
/// Surge holds its own.
pub(crate) fn pole(hertz: f32, rate: f64) -> f32 {
    let hertz = if hertz.is_finite() { f64::from(hertz).max(0.0) } else { 0.0 };
    (-std::f64::consts::TAU * hertz / rate).exp().clamp(0.01, 0.99) as f32
}

/// Surge's Reverb 1.
pub struct Reverb1 {
    lines: [Line; TAPS],
    pre: Line,
    /// Each line's length in 256ths of a sample, as Surge keeps it, and its gain.
    lengths: [u32; TAPS],
    gains: [f32; TAPS],
    taps: [f32; TAPS],
    pans: [[f32; TAPS]; 2],
    low_cut: Biquad,
    band: Biquad,
    high_cut: Biquad,
    cutting: (bool, bool),
    rate: f64,
    /// Samples until the next control step, and control steps until the filters are aimed.
    countdown: usize,
    filter_countdown: usize,
    heard_decay: f32,
    pre_samples: usize,
    damping: f32,
    width: f32,
}

impl Reverb1 {
    /// How long each line is, in 256ths of a sample, for `shape` and `size` at `rate`.
    fn lengths(shape: usize, size: f64, rate: f64) -> [u32; TAPS] {
        // In single precision, as Surge's (int)((float)(2 * size) * delay_time), so that at 48 kHz
        // each length is Surge's to the 256th of a sample.
        let size = size.clamp(LEAST_SIZE, MOST_SIZE) as f32;
        let scale = (rate / DESIGN_RATE) as f32;
        SHAPES[shape.min(SHAPE_COUNT - 1)].map(|t| (size * t as f32 * scale) as u32)
    }

    fn pre_longest(rate: f64) -> usize {
        (LONGEST_PRE_DELAY * rate).ceil() as usize + 2
    }

    /// Samples of storage a reverb of `shape` and `size` takes at `rate`.
    pub fn storage(shape: usize, size: f64, rate: f64) -> usize {
        Self::lengths(shape, size, rate).iter().map(|&l| Line::storage_len((l >> 8) as usize + 2)).sum::<usize>()
            + Line::storage_len(Self::pre_longest(rate))
    }

    pub fn new(shape: usize, size: f64, rate: f64) -> Self {
        let lengths = Self::lengths(shape, size, rate);
        let pans = [-1.0f64, 1.0].map(|sign| {
            std::array::from_fn(|t| {
                let x = t as f64 / (TAPS as f64 - 1.0);
                (0.5 + sign * 0.495 * (-1.0 + 2.0 * x)).sqrt() as f32
            })
        });
        Self {
            lines: lengths.map(|l| Line::new((l >> 8) as usize + 2)),
            pre: Line::new(Self::pre_longest(rate)),
            lengths,
            gains: [0.0; TAPS],
            taps: [0.0; TAPS],
            pans,
            low_cut: Biquad::default(),
            band: Biquad::default(),
            high_cut: Biquad::default(),
            cutting: (false, false),
            rate,
            countdown: 0,
            filter_countdown: 0,
            heard_decay: f32::NAN,
            pre_samples: 0,
            damping: 0.5,
            width: 1.0,
        }
    }

    /// Silence, as when it was made: every line and filter emptied, and the controls worked
    /// out afresh at the next sample.
    pub fn clear(&mut self) {
        for line in self.lines.iter_mut().chain([&mut self.pre]) {
            line.clear();
        }
        self.taps = [0.0; TAPS];
        self.low_cut = Biquad::default();
        self.band = Biquad::default();
        self.high_cut = Biquad::default();
        self.cutting = (false, false);
        self.countdown = 0;
        self.filter_countdown = 0;
        self.heard_decay = f32::NAN;
        self.pre_samples = 0;
        self.damping = 0.5;
        self.width = 1.0;
    }

    fn control(&mut self, s: &Settings) {
        if s.decay != self.heard_decay {
            self.heard_decay = s.decay;
            let decay = f64::from(s.decay).clamp(0.01, 1000.0);
            for t in 0..TAPS {
                let seconds = f64::from(self.lengths[t]) / (256.0 * self.rate);
                self.gains[t] = 0.001f64.powf(seconds / decay) as f32;
            }
        }
        let pre = f64::from(s.pre_delay);
        let pre = if pre.is_finite() { pre.clamp(0.0, LONGEST_PRE_DELAY) } else { 0.0 };
        self.pre_samples = (pre * self.rate) as usize;
        self.damping = pole(s.damping, self.rate);
        self.width = if s.width.is_finite() { s.width } else { 1.0 };
        let finite = |x: f32, or: f32| if x.is_finite() { x } else { or };
        let (low, high) = (finite(s.low_cut, 0.0), finite(s.high_cut, f32::INFINITY));
        let omega = |hertz: f32| std::f64::consts::TAU * f64::from(hertz) / self.rate;
        // Whether a cut is switched off is read every block, as Surge's isDeactivated; where
        // they are, every 32nd.
        self.cutting = (low > 0.0, omega(high) <= std::f64::consts::PI);
        if self.filter_countdown > 0 {
            self.filter_countdown -= 1;
            return;
        }
        self.filter_countdown = FILTER_STEPS - 1;
        let (a, b) = high_pass(omega(low.max(1.0)), 0.5);
        self.low_cut.aim(a, b);
        let (a, b) = peak(omega(finite(s.peak_frequency, 440.0).max(1.0)), 2.0, f64::from(finite(s.peak_gain, 0.0)));
        self.band.aim(a, b);
        let (a, b) = low_pass_2b(omega(high.min(1e9)), 0.5);
        self.high_cut.aim(a, b);
    }

    /// One sample of the reverb alone, left and right, of one sample of sound; `settings` is
    /// read at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], settings: &Settings) -> [f32; 2] {
        if self.countdown == 0 {
            self.control(settings);
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        let damp = self.damping;
        let mut sum = 0.0f32;
        for t in 0..TAPS {
            let read = self.lines[t].at((self.lengths[t] >> 8) as usize);
            self.taps[t] = damp * self.taps[t] + (1.0 - damp) * read;
            sum += self.taps[t];
        }
        let fb = -(2.0 / TAPS as f32) * sum + self.pre.at(self.pre_samples);
        self.pre.push(0.5 * (x[0] + x[1]));
        let mut wet = [0.0f32; 2];
        for t in 0..TAPS {
            let tap = self.taps[t];
            self.lines[t].push(self.gains[t] * (fb + tap));
            wet[0] += tap * self.pans[0][t];
            wet[1] += tap * self.pans[1][t];
        }
        if self.cutting.0 {
            self.low_cut.advance();
        }
        self.band.advance();
        if self.cutting.1 {
            self.high_cut.advance();
        }
        for side in 0..2 {
            if self.cutting.0 {
                wet[side] = self.low_cut.run(side, wet[side]);
            }
            wet[side] = self.band.run(side, wet[side]);
            if self.cutting.1 {
                wet[side] = self.high_cut.run(side, wet[side]);
            }
        }
        let (mid, side) = (0.5 * (wet[0] + wet[1]), 0.5 * (wet[0] - wet[1]) * self.width);
        [mid + side, mid - side]
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn settings(decay: f32) -> Settings {
        Settings {
            pre_delay: 0.0,
            decay,
            damping: 20_000.0,
            low_cut: 0.0,
            peak_frequency: 440.0,
            peak_gain: 0.0,
            high_cut: 1e9,
            width: 1.0,
        }
    }

    /// The level in dB of each tenth of a second of `samples` at 48 kHz.
    pub(crate) fn levels(samples: &[f32]) -> Vec<f64> {
        samples
            .chunks(4800)
            .map(|chunk| {
                let power: f64 = chunk.iter().map(|&s| f64::from(s).powi(2)).sum();
                10.0 * (power / chunk.len() as f64).log10()
            })
            .collect()
    }

    /// The decay measured from the straight fall in dB from a quarter of a second on.
    pub(crate) fn measured_decay(levels: &[f64]) -> f64 {
        let (from, to) = (3, levels.len() - 1);
        let slope = (levels[to] - levels[from]) / ((to - from) as f64 * 0.1);
        -60.0 / slope
    }

    #[test]
    fn it_falls_60_db_in_its_decay_in_every_shape() {
        for shape in 0..SHAPE_COUNT {
            for decay in [0.5f32, 2.0] {
                let mut reverb = Reverb1::new(shape, 1.0, 48_000.0);
                let s = settings(decay);
                let tail: Vec<f32> = (0..(decay as f64 * 48_000.0 * 1.5) as usize)
                    .map(|n| reverb.next(if n == 0 { [1.0; 2] } else { [0.0; 2] }, &s)[0])
                    .collect();
                let measured = measured_decay(&levels(&tail));
                assert!((measured / f64::from(decay) - 1.0).abs() < 0.12, "shape {shape}: {decay} s is {measured}");
            }
        }
    }

    #[test]
    fn a_flat_band_passes_and_a_boost_boosts_at_its_frequency() {
        // Orfanidis's band at 0 dB is no filter; at +12 dB it is 12 dB at its centre.
        let (a, b) = peak(std::f64::consts::TAU * 1000.0 / 48_000.0, 2.0, 12.0);
        let w = std::f64::consts::TAU * 1000.0 / 48_000.0;
        let z = |c: [f64; 3]| {
            let (re, im) = (c[0] + c[1] * w.cos() + c[2] * (2.0 * w).cos(), -(c[1] * w.sin() + c[2] * (2.0 * w).sin()));
            (re * re + im * im).sqrt()
        };
        let db = 20.0 * (z(b) / z(a)).log10();
        assert!((db - 12.0).abs() < 0.1, "{db}");
        assert_eq!(peak(1.0, 2.0, 0.0), ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]));
    }
}
