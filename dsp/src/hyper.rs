//! Serum's Hyper and Dimension, as its code builds them (serum-notes/serum-hyper.md).
//!
//! Hyper: each channel through a high pass at 240 Hz, Q 0.731 (Chamberlin's state-variable
//! filter at two steps a sample, its band bent by a cubic), into a line read by up to seven
//! copies. Copy i's delay is 1 + |p - 1/2| D samples behind the newest, p its phase running from 0
//! to 1 at its own rate, so the delay rises and falls in straight lines and the copy is held a
//! steady way sharp, then flat, by D times its rate; the copies are read between samples in a
//! straight line, summed at full level each, and mixed with the sound by a dry and a wet gain.
//!
//! Dimension, after it: the two channels' sum into four delays, 1.18 times one another, weighted
//! by a sine and a cosine turning at 5/11 Hz, half that added to the left and taken from the right.

/// The most copies a channel has.
pub const MOST_COPIES: usize = 7;

/// Each copy's rate at a rate of 1 Hz, each channel its own, as Serum's tables have them.
pub const RATES: [[f64; 8]; 2] = [
    [0.980476, 1.062165, 0.889977, 1.296840, 0.707107, 1.542211, 0.594604, 1.834008],
    [1.019912, 0.937116, 1.107452, 0.773782, 1.414214, 0.648420, 1.681793, 0.545254],
];

/// Where each copy's phase begins, and where a retrigger puts it.
pub const PHASES: [[f64; 8]; 2] = [
    [0.995, 0.942, 0.827, 0.436, 0.391, 0.604, 0.902, 0.153],
    [0.292, 0.382, 0.421, 0.716, 0.718, 0.895, 0.447, 0.726],
];

/// The Dimension's turning, in hertz, and how much longer each of its delays is than the last.
pub const DIMENSION_HZ: f64 = 5.0 / 11.0;
pub const DIMENSION_STEP: f64 = 1.18;

/// The longest depth and Dimension delay kept, in milliseconds: Serum's at full.
pub const LONGEST_DEPTH_MS: f64 = 40.4;
pub const LONGEST_DIMENSION_MS: f64 = 115.0;

/// A ring of samples, read between them in a straight line.
struct Ring {
    samples: Box<[f32]>,
    mask: usize,
    newest: usize,
}

impl Ring {
    fn new(longest: usize) -> Self {
        let len = (longest + 4).next_power_of_two();
        Self { samples: vec![0.0; len].into_boxed_slice(), mask: len - 1, newest: 0 }
    }

    fn bytes(longest: usize) -> usize {
        (longest + 4).next_power_of_two() * size_of::<f32>()
    }

    /// `delay` samples before the sample about to be pushed: 1 is the newest.
    #[inline(always)]
    fn read(&self, delay: f64) -> f32 {
        let at = self.newest as f64 + 1.0 - delay;
        let whole = at.floor();
        let frac = (at - whole) as f32;
        let i = (whole as isize as usize) & self.mask;
        let a = self.samples[i];
        let b = self.samples[(i + 1) & self.mask];
        a * (1.0 - frac) + b * frac
    }

    #[inline(always)]
    fn push(&mut self, x: f32) {
        self.newest = (self.newest + 1) & self.mask;
        self.samples[self.newest] = x;
    }

    fn clear(&mut self) {
        self.samples.fill(0.0);
    }
}

/// What the Hyper is given for a sample.
#[derive(Clone, Copy, Debug)]
pub struct HyperSettings {
    pub copies: usize,
    /// Hertz, each copy's rate times this.
    pub rate: f64,
    /// Milliseconds, D.
    pub depth: f64,
    pub dry: f32,
    pub wet: f32,
    /// Milliseconds, the Dimension's first delay.
    pub dimension: f64,
    pub dimension_mix: f32,
}

pub struct Hyper {
    lines: [Ring; 2],
    highs: [[f32; 2]; 2],
    phases: [[f64; 8]; 2],
    dimension: Ring,
    turn: f64,
    rate: f64,
    high_f: f32,
}

impl Hyper {
    pub fn new(sample_rate: f64) -> Self {
        let depth = (LONGEST_DEPTH_MS * sample_rate / 1000.0).ceil() as usize + 2;
        let dim = (LONGEST_DIMENSION_MS * DIMENSION_STEP.powi(3) * sample_rate / 1000.0).ceil() as usize + 2;
        Self {
            lines: [Ring::new(depth), Ring::new(depth)],
            highs: [[0.0; 2]; 2],
            phases: PHASES,
            dimension: Ring::new(dim),
            turn: 0.0,
            rate: sample_rate,
            high_f: 2.0 * (std::f64::consts::PI * 240.0 / (2.0 * sample_rate)).sin() as f32,
        }
    }

    /// The bytes [`Hyper::new`] takes at `sample_rate`.
    pub fn bytes(sample_rate: f64) -> usize {
        let depth = (LONGEST_DEPTH_MS * sample_rate / 1000.0).ceil() as usize + 2;
        let dim = (LONGEST_DIMENSION_MS * DIMENSION_STEP.powi(3) * sample_rate / 1000.0).ceil() as usize + 2;
        2 * Ring::bytes(depth) + Ring::bytes(dim)
    }

    /// Puts every copy's phase back where it begins.
    pub fn retrigger(&mut self) {
        self.phases = PHASES;
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Ring::clear);
        self.dimension.clear();
        self.highs = [[0.0; 2]; 2];
        self.phases = PHASES;
        self.turn = 0.0;
    }

    /// One sample of both channels.
    pub fn next(&mut self, x: [f32; 2], s: &HyperSettings) -> [f32; 2] {
        let copies = s.copies.min(MOST_COPIES);
        let depth = (s.depth.clamp(0.0, LONGEST_DEPTH_MS) * self.rate / 1000.0).max(0.0);
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            // The high pass, two steps: l += f b, h = x - q b - l, b += f h - 0.15 b^3.
            let [low, band] = &mut self.highs[c];
            let mut high = 0.0;
            for _ in 0..2 {
                let before = x[c] - 1.367_54 * *band;
                *low += self.high_f * *band;
                high = before - *low;
                *band = *band + self.high_f * high - 0.15 * *band * *band * *band;
            }
            let mut wet = 0.0f32;
            for i in 0..copies {
                let p = &mut self.phases[c][i];
                *p += RATES[c][i] * s.rate / self.rate;
                if *p >= 1.0 {
                    *p -= 1.0;
                }
                wet += self.lines[c].read(1.0 + ((*p as f32 - 0.5).abs() as f64) * depth);
            }
            self.lines[c].push(high);
            out[c] = s.dry * x[c] + s.wet * wet;
        }
        // The Dimension.
        self.turn += DIMENSION_HZ / self.rate;
        if self.turn >= 1.0 {
            self.turn -= 1.0;
        }
        let sine = 0.5 * (std::f64::consts::TAU * self.turn).sin() as f32;
        let cosine = 0.5 * (std::f64::consts::TAU * (self.turn + 0.25)).sin() as f32;
        let first = s.dimension.clamp(0.0, LONGEST_DIMENSION_MS) * self.rate / 1000.0;
        let mut taps = [0.0f32; 4];
        let mut d = first;
        for tap in &mut taps {
            *tap = self.dimension.read(1.0 + d);
            d *= DIMENSION_STEP;
        }
        self.dimension.push(out[0] + out[1]);
        let turned = taps[0] * sine - taps[1] * cosine - taps[2] * sine + taps[3] * cosine;
        let side = s.dimension_mix * 0.5 * turned;
        [out[0] + side, out[1] - side]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(copies: usize) -> HyperSettings {
        HyperSettings { copies, rate: 0.1, depth: 17.0, dry: 0.0, wet: 1.0, dimension: 15.0, dimension_mix: 0.0 }
    }

    #[test]
    fn a_copy_is_held_a_steady_way_sharp_then_flat() {
        // One copy of a 1 kHz sine: its pitch moves by D times its rate either way, steadily,
        // so over a stretch where its delay only rises the sine comes out flat by that much.
        let rate = 48_000.0;
        let mut h = Hyper::new(rate);
        let s = HyperSettings { copies: 1, rate: 1.0, depth: 10.0, ..settings(1) };
        let n = 48_000;
        let out: Vec<f32> = (0..n)
            .map(|i| h.next([(std::f64::consts::TAU * 1000.0 * i as f64 / rate).sin() as f32; 2], &s)[0])
            .collect();
        // The copy's delay |p - 1/2| D changes by D = 480 samples a cycle of its phase, at 0.98 Hz:
        // 470.6 samples a second, a pitch 0.98 percent off either way.
        let crossings = |a: &[f32]| a.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f64;
        // Its phase starts at 0.995: the delay falls (sharp) for half a cycle of its phase.
        let half = (0.5 / 0.980476 * rate) as usize;
        let sharp = crossings(&out[2_000..2_000 + 24_000]) / 0.5;
        assert!(half > 24_000 && (sharp / 1000.0 - 1.0098).abs() < 0.002, "{sharp} Hz");
    }

    #[test]
    fn no_copies_leave_only_the_dry_sound() {
        let mut h = Hyper::new(48_000.0);
        let s = HyperSettings { dry: 0.5, ..settings(0) };
        for i in 0..1000 {
            let x = (i as f32 * 0.01).sin();
            assert_eq!(h.next([x, -x], &s), [0.5 * x, -0.5 * x]);
        }
    }

    #[test]
    fn the_dimension_widens_without_touching_the_middle() {
        // A mono sound: what the Dimension adds to the left it takes from the right.
        let mut h = Hyper::new(48_000.0);
        let s = HyperSettings { copies: 0, dry: 1.0, wet: 0.0, dimension: 20.0, dimension_mix: 1.0, ..settings(0) };
        for i in 0..20_000 {
            let x = (i as f32 * 0.05).sin();
            let [l, r] = h.next([x, x], &s);
            assert!(((l + r) - 2.0 * x).abs() < 1e-5);
        }
    }

    #[test]
    fn it_stays_finite_however_far_it_is_pushed() {
        let mut h = Hyper::new(44_100.0);
        let s = HyperSettings {
            copies: 7,
            rate: 1.0,
            depth: 40.4,
            dry: 1.0,
            wet: 1.0,
            dimension: 115.0,
            dimension_mix: 1.0,
        };
        for i in 0..100_000 {
            let x = if i % 97 < 48 { 1.0 } else { -1.0 };
            let y = h.next([x, x], &s);
            assert!(y[0].is_finite() && y[1].is_finite());
        }
    }
}
