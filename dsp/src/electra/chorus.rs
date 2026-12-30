//! Electra X's modulation effects. Measured by passing a train of clicks through each and finding
//! its echoes each period (E:/pypy/electra-work/ch2.py to ch4.py).
//!
//! Chorus Wide (Electra's effect 32): each side a delay of 0.15 ms plus up to 3.9 ms times the
//! depth, swept by a triangle, the right side's opposite the left's, inside an all-pass: out =
//! c x + (1 - c^2) of the delayed sound, fed back by -c, with c 0.7 times the third control. Its
//! first control sets its rate (RATES), its second the depth; its fourth does nothing. The mix
//! crossfades.
//!
//! Chorus (Electra's effect 11): one tap a side, no dry sound, swept by a triangle at 0.6 Hz plus
//! 4.85 Hz times the first control: the right from 0 up, the left down from 4.04 ms plus the sweep,
//! the sweep 4.2 ms Hz over the rate at the middle depth (its pitch moving alike at any rate), half
//! as far again for each half of the depth control, and no more than 2.2 ms at the middle depth.
//!
//! Ensemble (Electra's effect 12): four taps, two a side, each a delay swept by a triangle at its
//! own rate, with no dry sound in it. The left's start at 2.0 and 8.05 ms, the right's at 0.03 and
//! 7.06 ms; their rates are 1, 1.75, 1.29, and 1.97 times the first control's (ENSEMBLE_RATES), and
//! each sweeps as far as keeps its pitch moving by the same amount whatever its rate (span times
//! rate constant), half as far again for each half of the depth control. Each tap is 0.64 loud (the clicks read 0.85, the sound 2.4 dB less).
//! Its third and fourth controls are near always in the middle, and are left out. The mix
//! crossfades.
//!
//! Tested below and in testing/tests/electra.rs.

/// Chorus Wide's rate in Hz by its first control, at 0, 1/8, 1/4, ... 1 (measured; 0 is
/// extrapolated).
pub const RATES: [f32; 9] = [0.17, 0.30, 0.43, 0.68, 1.0, 1.45, 1.94, 2.6, 3.27];

/// The shortest delay, in seconds.
pub const SHORTEST: f32 = 0.000_15;
/// The longest sweep, in seconds, at the depth control's top.
pub const DEPTH: f32 = 0.003_9;
/// The all-pass coefficient at the third control's top.
pub const COEFFICIENT: f32 = 0.7;

/// Chorus Wide's rate by its first control.
pub fn rate(control: f32) -> f32 {
    let at = control.clamp(0.0, 1.0) * 8.0;
    let k = (at.floor() as usize).min(7);
    let f = at - k as f32;
    RATES[k] + (RATES[k + 1] - RATES[k]) * f
}

/// A delay line read between samples (cubic).
#[derive(Clone, Debug)]
pub(crate) struct Line {
    samples: Vec<f32>,
    at: usize,
}

impl Line {
    pub(crate) fn new(length: usize) -> Self {
        Self { samples: vec![0.0; length.max(8)], at: 0 }
    }

    pub(crate) fn push(&mut self, x: f32) {
        self.samples[self.at] = x;
        self.at = (self.at + 1) % self.samples.len();
    }

    /// The sound `back` samples ago, `back` at least 2: the cubic reads a sample either side, and
    /// below 2 the newer one would be the oldest in the line.
    pub(crate) fn read(&self, back: f32) -> f32 {
        let n = self.samples.len();
        let back = back.clamp(2.0, (n - 3) as f32);
        let whole = back.floor();
        let f = back - whole;
        let i = whole as usize;
        let s = |k: usize| self.samples[(self.at + 2 * n - k) % n];
        // Samples at back i-1, i, i+1, i+2, interpolated at i + f.
        // back is at least 2, so i - 1 is at least 1: the newest sample.
        let (y0, y1, y2, y3) = (s(i - 1), s(i), s(i + 1), s(i + 2));
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * f + c2) * f + c1) * f + y1
    }

    pub(crate) fn clear(&mut self) {
        self.samples.iter_mut().for_each(|s| *s = 0.0);
    }
}

/// One side's modulated all-pass.
#[derive(Clone, Debug)]
struct Side {
    input: Line,
    output: Line,
}

impl Side {
    fn new(length: usize) -> Self {
        Self { input: Line::new(length), output: Line::new(length) }
    }

    fn next(&mut self, x: f32, back: f32, c: f32) -> f32 {
        // y[n] = c x[n] + x[n-d] - c y[n-d]: an all-pass whose first sound is c, its echo 1 - c^2,
        // and each later one -c times the last, as Electra's.
        let y = c * x + self.input.read(back) - c * self.output.read(back);
        self.input.push(x);
        self.output.push(y);
        y
    }
}

/// Electra's Chorus Wide, stereo.
#[derive(Clone, Debug)]
pub struct ChorusWide {
    rate: f32,
    phase: f32,
    sides: [Side; 2],
}

impl ChorusWide {
    pub fn new(rate: f32) -> Self {
        let length = (rate * (SHORTEST + DEPTH) * 1.5) as usize + 8;
        // Measured: the left side starts at its longest delay.
        Self { rate, phase: 0.5, sides: [Side::new(length), Side::new(length)] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        4 * 4 * ((rate * (SHORTEST + DEPTH) * 1.5) as usize + 8).max(8)
    }

    pub fn clear(&mut self) {
        for s in self.sides.iter_mut() {
            s.input.clear();
            s.output.clear();
        }
        self.phase = 0.5;
    }

    /// The next sample of `x`, at the LFO's `hz`, `depth` 0 to 1, all-pass `coefficient`, and mix.
    pub fn next(&mut self, x: [f32; 2], hz: f32, depth: f32, coefficient: f32, mix: f32) -> [f32; 2] {
        let tri = |p: f32| 1.0 - (2.0 * p - 1.0).abs();
        let phases = [self.phase, (self.phase + 0.5) % 1.0];
        self.phase = (self.phase + hz.max(0.0) / self.rate) % 1.0;
        let m = mix.clamp(0.0, 1.0);
        let c = coefficient.clamp(-0.95, 0.95);
        let mut out = [0.0; 2];
        for s in 0..2 {
            let seconds = SHORTEST + DEPTH * depth.clamp(0.0, 1.5) * tri(phases[s]);
            let wet = self.sides[s].next(x[s], seconds * self.rate, c);
            out[s] = (1.0 - m) * x[s] + m * wet;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_echo_is_one_less_the_coefficient_squared() {
        let mut c = ChorusWide::new(48_000.0);
        let y: Vec<f32> = (0..400).map(|n| c.next(if n == 0 { [1.0, 1.0] } else { [0.0; 2] }, 0.0, 0.0, 0.35, 1.0)[0]).collect();
        assert!((y[0] - 0.35).abs() < 1e-4, "{}", y[0]);
        let echo: f32 = y[1..40].iter().map(|v| v.abs()).fold(0.0, f32::max);
        assert!((echo - (1.0 - 0.35 * 0.35)).abs() < 0.1, "{echo}");
    }

    #[test]
    fn ensemble_has_two_taps_a_side() {
        let mut e = Ensemble::new(48_000.0);
        let y: Vec<[f32; 2]> = (0..600).map(|n| e.next(if n == 0 { [1.0, 1.0] } else { [0.0; 2] }, 2.28, 0.5, 1.0)).collect();
        let loud = |s: usize| y.iter().filter(|v| v[s].abs() > 0.2).count();
        assert!(loud(0) >= 2 && loud(0) <= 8 && loud(1) >= 2 && loud(1) <= 8, "{} {}", loud(0), loud(1));
    }

    #[test]
    fn its_rate_rises_with_its_control() {
        assert!(rate(0.0) < rate(0.5) && rate(0.5) < rate(1.0));
        assert!((rate(0.5) - 1.0).abs() < 1e-6);
    }
}

/// Ensemble's first tap's rate in Hz by its first control, at 0, 1/4, ... 1 (measured).
pub const ENSEMBLE_RATES: [f32; 5] = [0.43, 1.39, 2.28, 3.41, 4.41];

/// Each tap: its side, its shortest delay in seconds, its rate as a share of the first's, its
/// sweep times its rate in seconds per second at the middle depth, and where its triangle starts.
const TAPS: [(usize, f32, f32, f32, f32); 4] = [
    (0, 0.002_02, 1.0, 0.002_05, 0.30),
    (0, 0.008_05, 1.754, 0.005_08, 0.92),
    (1, 0.000_03, 1.289, 0.002_82, 0.32),
    (1, 0.007_06, 1.969, 0.007_59, 0.21),
];

/// How loud each of Ensemble's taps is.
pub const ENSEMBLE_GAIN: f32 = 0.64;

/// Ensemble's rate by its first control.
pub fn ensemble_rate(control: f32) -> f32 {
    let at = control.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    ENSEMBLE_RATES[k] + (ENSEMBLE_RATES[k + 1] - ENSEMBLE_RATES[k]) * f
}

/// Electra's Ensemble, stereo.
#[derive(Clone, Debug)]
pub struct Ensemble {
    rate: f32,
    phases: [f32; 4],
    lines: [Line; 2],
}

impl Ensemble {
    pub fn new(rate: f32) -> Self {
        let length = (rate * 0.05) as usize + 8;
        Self { rate, phases: TAPS.map(|t| t.4), lines: [Line::new(length), Line::new(length)] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        2 * 4 * ((rate * 0.05) as usize + 8).max(8)
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.phases = TAPS.map(|t| t.4);
    }

    /// The next sample of `x`, the first tap at `hz`, `depth` 0 to 1, and mix.
    pub fn next(&mut self, x: [f32; 2], hz: f32, depth: f32, mix: f32) -> [f32; 2] {
        let tri = |p: f32| 1.0 - (2.0 * p - 1.0).abs();
        for s in 0..2 {
            self.lines[s].push(x[s]);
        }
        let hz = hz.max(0.01);
        let reach = 0.5 * (1.0 + 2.0 * depth.clamp(0.0, 1.5));
        let mut wet = [0.0; 2];
        for (i, &(side, shortest, share, sweep, _)) in TAPS.iter().enumerate() {
            let rate = hz * share;
            let seconds = shortest + reach * sweep / rate * tri(self.phases[i]);
            wet[side] += ENSEMBLE_GAIN * self.lines[side].read(seconds * self.rate + 1.0);
            self.phases[i] = (self.phases[i] + rate / self.rate) % 1.0;
        }
        let m = mix.clamp(0.0, 1.0);
        let (dry, gain) = (1.0 - m, m);
        [dry * x[0] + gain * wet[0], dry * x[1] + gain * wet[1]]
    }
}

/// Electra's Chorus: the right tap's shortest delay, the left's, the sweep times the rate at the
/// middle depth, and the longest sweep there, in seconds.
const CHORUS_LEFT: f32 = 0.004_04;
const CHORUS_SWEEP: f32 = 0.004_2;
const CHORUS_LONGEST: f32 = 0.002_2;

/// Electra's Chorus's rate by its first control.
pub fn chorus_rate(control: f32) -> f32 {
    0.6 + 4.85 * control.clamp(0.0, 1.0)
}

/// Electra's Chorus, stereo.
#[derive(Clone, Debug)]
pub struct Chorus {
    rate: f32,
    phase: f32,
    lines: [Line; 2],
}

impl Chorus {
    pub fn new(rate: f32) -> Self {
        let length = (rate * 0.012) as usize + 8;
        Self { rate, phase: 0.0, lines: [Line::new(length), Line::new(length)] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        2 * 4 * ((rate * 0.012) as usize + 8).max(8)
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.phase = 0.0;
    }

    /// The next sample of `x` at `hz`, `depth` 0 to 1, and mix.
    pub fn next(&mut self, x: [f32; 2], hz: f32, depth: f32, mix: f32) -> [f32; 2] {
        let tri = 1.0 - (2.0 * self.phase - 1.0).abs();
        let hz = hz.max(0.01);
        let reach = 0.5 * (1.0 + 2.0 * depth.clamp(0.0, 1.5));
        let sweep = reach * (CHORUS_SWEEP / hz).min(CHORUS_LONGEST);
        self.phase = (self.phase + hz / self.rate) % 1.0;
        let delays = [CHORUS_LEFT + sweep * (1.0 - tri), sweep * tri];
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for s in 0..2 {
            self.lines[s].push(x[s]);
            out[s] = (1.0 - m) * x[s] + m * self.lines[s].read(delays[s] * self.rate + 1.0);
        }
        out
    }
}
