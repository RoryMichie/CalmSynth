//! Electra X's Reflections (its effect 50), measured from a lone click through it
//! (E:/pypy/electra-work/ir1.py).
//!
//! - Each side has two feedback combs, C = z^-T / (1 + k z^-T), of a and b: on the left a and
//!   1.7275 a, on the right 1.182 a and 2.091 a, where a is 60.3 ms plus 1085.5 ms times the square
//!   of the first control. Every echo Electra makes sits at a sum of those delays.
//! - Out come the dry sound, the two combs' sum, and the combs in series (DRY, EACH, BOTH by the
//!   second control, which also sets k, 0.72 times it). The series path loses its lows below about
//!   20 Hz. In steady sound the echoes come out 2.1 times as loud as a click's echoes show
//!   (WET), and lose their lows below 170 Hz. Seven tenths of them lose their highs, a two-pole
//!   lowpass by the third control (DAMPING), the rest not. The fourth does nothing.
//! - The mix crossfades from the dry sound.
//!
//! Tested below and in testing/tests/electra.rs.

use core::f32::consts::TAU;

use super::chorus::Line;

pub const SHORTEST: f32 = 0.0603;
pub const LONGER: f32 = 1.0855;
/// The combs' delays as shares of a: the left's two, the right's two.
pub const SHARES: [[f32; 2]; 2] = [[1.0, 1.7275], [1.182, 2.091]];
pub const FEEDBACK: f32 = 0.72;
pub const WET: f32 = 2.1;
pub const LOW_CUT: f32 = 170.0;
/// Where the damped share's highs go, in Hz, by the third control at 0, 1/4, ... 1 (measured on a
/// steady sawtooth; at 0 nothing goes).
pub const DAMPING: [f32; 5] = [40_000.0, 9462.0, 2889.0, 1209.0, 499.0];
pub const UNDAMPED: f32 = 0.3;
/// By the second control at 0, 1/4, ... 1: the dry sound's share, each comb's, and the combs in
/// series' (measured).
pub const LEVELS: [[f32; 3]; 5] = [[0.0, 0.0, 0.44], [0.0, 0.08, 0.41], [0.06, 0.14, 0.33], [0.14, 0.17, 0.23], [0.25, 0.16, 0.11]];
const LONGEST: f32 = (SHORTEST + LONGER) * 2.091;

/// a, in seconds, by the first control.
pub fn time(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    SHORTEST + LONGER * c * c
}

/// The dry, each comb's, and the series' shares by the second control.
pub fn levels(control: f32) -> [f32; 3] {
    let at = control.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    core::array::from_fn(|i| LEVELS[k][i] + (LEVELS[k + 1][i] - LEVELS[k][i]) * f)
}

/// Where the highs start to go, in Hz, by the third control.
pub fn damping(control: f32) -> f32 {
    let at = control.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    libm::expf(libm::logf(DAMPING[k]) * (1.0 - f) + libm::logf(DAMPING[k + 1]) * f)
}

fn length(rate: f32) -> usize {
    (rate * LONGEST) as usize + 8
}

#[derive(Clone, Debug)]
struct Comb {
    line: Line,
}

impl Comb {
    fn next(&mut self, x: f32, back: f32, k: f32) -> f32 {
        let y = self.line.read(back);
        self.line.push(x - k * y);
        y
    }
}

#[derive(Clone, Debug)]
struct Side {
    first: Comb,
    second: Comb,
    series: Comb,
    lows: f32,
    cut: f32,
    highs: [f32; 2],
}

/// Electra's Reflections, stereo.
#[derive(Clone, Debug)]
pub struct Reflections {
    rate: f32,
    sides: [Side; 2],
}

impl Reflections {
    pub fn new(rate: f32) -> Self {
        let comb = || Comb { line: Line::new(length(rate)) };
        let side = || Side { first: comb(), second: comb(), series: comb(), lows: 0.0, cut: 0.0, highs: [0.0; 2] };
        Self { rate, sides: [side(), side()] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        6 * 4 * length(rate).max(8)
    }

    pub fn clear(&mut self) {
        for side in self.sides.iter_mut() {
            for comb in [&mut side.first, &mut side.second, &mut side.series] {
                comb.line.clear();
            }
            side.lows = 0.0;
            side.cut = 0.0;
            side.highs = [0.0; 2];
        }
    }

    /// The next sample of `x` with a of `seconds`, feedback `k`, the three shares, the highs going
    /// from `damping` Hz, and the mix.
    pub fn next(&mut self, x: [f32; 2], seconds: f32, k: f32, [dry, each, both]: [f32; 3], damping: f32, mix: f32) -> [f32; 2] {
        let a = seconds.clamp(0.001, SHORTEST + LONGER) * self.rate;
        let k = k.clamp(-0.95, 0.95);
        let pole = if damping >= 0.45 * self.rate { 0.0 } else { libm::expf(-TAU * damping.max(20.0) / self.rate) };
        let low = libm::expf(-TAU * 20.0 / self.rate);
        let cut = libm::expf(-TAU * LOW_CUT / self.rate);
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for (c, side) in self.sides.iter_mut().enumerate() {
            let [s1, s2] = SHARES[c];
            let one = side.first.next(x[c], a * s1, k);
            let two = side.second.next(x[c], a * s2, k);
            // The series: the first comb's output through a comb of the second's length.
            let series = side.series.next(one, a * s2, k);
            side.lows = low * side.lows + (1.0 - low) * series;
            let late = series - side.lows;
            let wet = WET * (each * (one + two) + both * late);
            side.cut = cut * side.cut + (1.0 - cut) * wet;
            let wet = wet - side.cut;
            let mut damped = wet;
            for h in side.highs.iter_mut() {
                *h = damped + pole * (*h - damped);
                damped = *h;
            }
            let wet = UNDAMPED * wet + (1.0 - UNDAMPED) * damped;
            out[c] = (1.0 - m) * x[c] + m * (dry * x[c] + wet);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_echoes_sit_at_sums_of_the_combs() {
        let sr = 48_000.0;
        let mut r = Reflections::new(sr);
        let a = time(0.5);
        assert!((a - 0.3317).abs() < 1e-3);
        let n = (2.0 * sr) as usize;
        let y: Vec<f32> = (0..n).map(|i| r.next([if i == 0 { 1.0 } else { 0.0 }; 2], a, 0.36, levels(0.5), 40_000.0, 1.0)[0]).collect();
        let at = |s: f32| y[(s * sr) as usize - 1..(s * sr) as usize + 2].iter().sum::<f32>() / WET;
        // The echoes keep Electra's proportions: the series near twice the single, and the
        // next echo of the series turned over by the feedback.
        let (single, series, next) = (at(a), at(a * 2.7275), at(a * 3.7275));
        assert!(single > 0.08 && series > 1.6 * single, "{single} {series}");
        assert!((next / series + 0.4).abs() < 0.1, "{}", next / series);
    }
}
