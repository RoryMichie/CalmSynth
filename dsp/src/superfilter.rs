//! The superfilter's sections and the path between its snapshots (Rory and Claude, 19 October
//! 2026, after an idea of Virtual Riot's): many filters in series, each set at every snapshot by
//! a frequency, a gain, and a Q, the morph moving through the snapshots.
//!
//! Every section takes the same three numbers and is the sound itself at 0 dB, so a snapshot
//! can leave a filter out by its gain alone and the morph never passes through anything but a
//! filter:
//!
//! ```text
//! bell, shelves   Simper's equalizer forms, as dsp/src/eq.rs has them
//! comb            c = x + g c(n - D),  D = rate / f,  g = exp(-pi / Q)
//!                 y = x + (A - 1) (1 - g) c,          A = 10^(dB / 20)
//! vowel           the sung table's five formants at the place f's note over 128 gives, as the
//!                 vowel filter's (dsp/src/formant.rs), each a bell of the gain, its Q the
//!                 formant's frequency over its width times Q, one after another
//! ```
//!
//! The comb's (1 - g) c peaks at 1 at every multiple of f and falls to (1 - g) / (1 + g) between,
//! so the comb is A at its teeth and 1 + (A - 1) (1 - g) / (1 + g) between, near the sound for a
//! sharp comb (1.8 dB under 12 dB teeth at Q 20): a boost of teeth, or with a gain below 0 dB a
//! row of notches. Its teeth are about pi / (1 - g) wide in Q, which g = exp(-pi / Q)
//! makes Q for a sharp comb.
//!
//! Between snapshots each number moves in the space it is heard in: the frequency and the Q in
//! their logarithms, the gain in dB, as in docs/engine/randomize.md. The path is the Catmull-Rom
//! cubic through the snapshots, which passes through each and turns without a corner, or straight
//! lines; looped, the morph's 1 comes back round to the first snapshot, for an LFO to drive.

use crate::eq::MOST_GAIN;
use crate::formant::{FormantTable, bands};
use crate::line::Line;
use crate::svf::{LEAST_Q, MOST_Q, fast_tan};

/// What a section is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Response {
    Bell,
    LowShelf,
    HighShelf,
    Comb,
    Vowel,
}

/// The lowest comb, and so the longest delay a comb keeps, rate / LOWEST_COMB.
pub const LOWEST_COMB: f32 = 20.0;

/// The most formants a vowel has.
const FORMANTS: usize = 5;

/// One section at one snapshot: hertz, dB, and Q.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub frequency: f32,
    pub gain: f32,
    pub q: f32,
}

/// A point as the path moves it: the frequency's and the Q's logarithms, base 2, and the gain in
/// dB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Heard {
    pub octaves: f32,
    pub gain: f32,
    pub q_octaves: f32,
}

impl Heard {
    pub fn of(point: Point) -> Self {
        Self {
            octaves: libm::log2f(point.frequency.max(1.0)),
            gain: point.gain,
            q_octaves: libm::log2f(point.q.clamp(LEAST_Q, MOST_Q)),
        }
    }

    pub fn point(self) -> Point {
        Point {
            frequency: libm::exp2f(self.octaves),
            gain: self.gain,
            q: libm::exp2f(self.q_octaves).clamp(LEAST_Q, MOST_Q),
        }
    }
}

/// How the morph moves through the snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Path {
    /// Through the snapshots by the cubic, or straight between them.
    pub smooth: bool,
    /// The morph's 1 back at the first snapshot, the last going on to it.
    pub looped: bool,
}

impl Path {
    /// The snapshot before `morph` and how far from it to the next, as places among `count`:
    /// evenly from the first at 0 to the last at 1, or looped, a step of 1 / count each.
    #[inline]
    fn place(self, morph: f32, count: usize) -> (usize, f32) {
        if count < 2 {
            return (0, 0.0);
        }
        let morph = if morph.is_nan() { 0.0 } else { morph };
        if self.looped {
            let at = (morph - libm::floorf(morph)) * count as f32;
            let i = (at as usize).min(count - 1);
            (i, (at - i as f32).clamp(0.0, 1.0))
        } else {
            let at = morph.clamp(0.0, 1.0) * (count - 1) as f32;
            let i = (at as usize).min(count - 2);
            (i, (at - i as f32).clamp(0.0, 1.0))
        }
    }

    /// The snapshot `k` steps on from `i`, round the loop or held at the ends.
    #[inline]
    fn neighbour(self, i: usize, k: isize, count: usize) -> usize {
        let at = i as isize + k;
        if self.looped { at.rem_euclid(count as isize) as usize } else { at.clamp(0, count as isize - 1) as usize }
    }

    /// Where the path is at `morph` through `count` snapshots, `snapshot(j)` the j-th. Held at
    /// its ends, the cubic leaves the first snapshot and reaches the last at rest.
    #[inline]
    pub fn at(self, morph: f32, count: usize, snapshot: impl Fn(usize) -> Heard) -> Heard {
        let (i, t) = self.place(morph, count);
        if count < 2 {
            return snapshot(0);
        }
        let p1 = snapshot(i);
        let p2 = snapshot(self.neighbour(i, 1, count));
        if !self.smooth {
            let line = |a: f32, b: f32| a + (b - a) * t;
            return Heard {
                octaves: line(p1.octaves, p2.octaves),
                gain: line(p1.gain, p2.gain),
                q_octaves: line(p1.q_octaves, p2.q_octaves),
            };
        }
        let p0 = snapshot(self.neighbour(i, -1, count));
        let p3 = snapshot(self.neighbour(i, 2, count));
        let cubic = |a: f32, b: f32, c: f32, d: f32| {
            b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
        };
        Heard {
            octaves: cubic(p0.octaves, p1.octaves, p2.octaves, p3.octaves),
            gain: cubic(p0.gain, p1.gain, p2.gain, p3.gain),
            q_octaves: cubic(p0.q_octaves, p1.q_octaves, p2.q_octaves, p3.q_octaves),
        }
    }
}

/// The state-variable filter's solved coefficients at g = tan(pi f / rate) and k = 1 / Q, as
/// dsp/src/svf.rs has them, worked out once for every sample they are held, and its output
/// m0 x + m1 v1 + m2 v2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    a1: f32,
    a2: f32,
    a3: f32,
    m0: f32,
    m1: f32,
    m2: f32,
}

impl Stage {
    fn new(g: f32, k: f32, m0: f32, m1: f32, m2: f32) -> Self {
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1, m0, m1, m2 }
    }

    const FLAT: Self = Self { a1: 1.0, a2: 0.0, a3: 0.0, m0: 1.0, m1: 0.0, m2: 0.0 };
}

/// A section's coefficients for a while: worked out from a point, then run sample by sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    /// One state-variable filter.
    Svf(Stage),
    /// The comb: its delay in samples, its feedback, and what its peaks add.
    Comb { delay: f32, feedback: f32, wet: f32 },
    /// Bells one after another, the first `count`.
    Vowel { stages: [Stage; FORMANTS], count: usize },
}

impl Default for Shape {
    fn default() -> Self {
        Shape::Svf(Stage::FLAT)
    }
}

/// g = tan(pi f / rate), f held from 1 Hz to 0.499 of the rate.
#[inline]
fn warped(hertz: f32, period: f32) -> f32 {
    fast_tan(std::f32::consts::PI * (hertz * period).clamp(period, 0.499))
}

impl Shape {
    /// `response` at `point`, `period` one over the rate.
    pub fn new(response: Response, point: Point, period: f32) -> Self {
        let gain = if point.gain.is_nan() { 0.0 } else { point.gain.clamp(-MOST_GAIN, MOST_GAIN) };
        let q = if point.q.is_nan() { 1.0 } else { point.q.clamp(LEAST_Q, MOST_Q) };
        let hertz = if point.frequency.is_nan() { 1000.0 } else { point.frequency };
        let a = libm::powf(10.0, gain / 40.0);
        match response {
            Response::Bell => {
                let k = 1.0 / (q * a);
                Shape::Svf(Stage::new(warped(hertz, period), k, 1.0, k * (a * a - 1.0), 0.0))
            }
            Response::LowShelf => {
                let k = 1.0 / q;
                Shape::Svf(Stage::new(warped(hertz, period) / a.sqrt(), k, 1.0, k * (a - 1.0), a * a - 1.0))
            }
            Response::HighShelf => {
                let k = 1.0 / q;
                Shape::Svf(Stage::new(warped(hertz, period) * a.sqrt(), k, a * a, k * (1.0 - a) * a, 1.0 - a * a))
            }
            Response::Comb => {
                let rate = 1.0 / period;
                let hertz = hertz.clamp(LOWEST_COMB, 0.45 * rate);
                let feedback = libm::expf(-std::f32::consts::PI / q);
                Shape::Comb { delay: rate / hertz, feedback, wet: (a * a - 1.0) * (1.0 - feedback) }
            }
            Response::Vowel => {
                let note = 12.0 * libm::log2f(hertz.max(1e-3) / 8.175_8);
                let (formants, count) = bands(FormantTable::Sung, (note / 128.0).clamp(0.0, 1.0), 0.5);
                let mut stages = [Stage::FLAT; FORMANTS];
                for (stage, &(f, width)) in stages.iter_mut().zip(&formants).take(count) {
                    let k = 1.0 / ((f / width.max(1e-3)) * q * a).clamp(LEAST_Q, MOST_Q);
                    *stage = Stage::new(warped(f, period), k, 1.0, k * (a * a - 1.0), 0.0);
                }
                Shape::Vowel { stages, count }
            }
        }
    }
}

/// A section's state in one channel: the integrators of its filters. A comb's line is the
/// caller's, as only combs keep one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Section {
    /// Each stage's two integrators.
    states: [[f32; 2]; FORMANTS],
}

impl Section {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next sample of `x` through `shape`; a comb reads and feeds `line`, which must keep
    /// rate / [`LOWEST_COMB`] samples, and passes the sound where there is none.
    #[inline(always)]
    pub fn next(&mut self, shape: &Shape, x: f32, line: Option<&mut Line>) -> f32 {
        match *shape {
            Shape::Svf(stage) => tick(&mut self.states[0], &stage, x),
            Shape::Comb { delay, feedback, wet } => {
                let Some(line) = line else { return x };
                // Read before the sample goes in, so D samples back is D - 1 before the newest.
                let c = x + feedback * line.read(delay - 1.0);
                line.push(c);
                x + wet * c
            }
            Shape::Vowel { stages, count } => {
                let mut y = x;
                for (state, stage) in self.states.iter_mut().zip(&stages).take(count) {
                    y = tick(state, stage, y);
                }
                y
            }
        }
    }
}

/// The makeup gain that keeps the chain as loud as the sound it is given: the weighted power of
/// what comes in over that of what goes out, each smoothed over [`MAKEUP_SECONDS`], its square
/// root the gain, held within [`MOST_MAKEUP`] dB either way.
///
/// ```text
/// p_in  <- p_in  + c (w(x_l)^2 + w(x_r)^2 - p_in)       c = 1 - exp(-1 / (seconds rate))
/// p_out <- p_out + c (w(y_l)^2 + w(y_r)^2 - p_out)
/// gain   = sqrt(p_in / p_out)
/// ```
///
/// Measured on the sound itself, not on the chain's curve, so a boost counts only where the
/// sound has something to boost, as it is heard. w is the K weighting of loudness meters
/// (ITU-R BS.1770: a shelf about 4 dB up above 1.7 kHz and a high pass at 38 Hz, here in the
/// state-variable filter's forms), so the bass, which carries the power but not the loudness,
/// does not rule it. Both sides are measured together, so the image holds. Below -90 dB of
/// sound coming in the gain is held, so a tail ringing on after the sound does not swell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Makeup {
    shelf: Stage,
    high_pass: Stage,
    /// The weighting's states: coming in and going out, each side, each of its two stages.
    states: [[[[f32; 2]; 2]; 2]; 2],
    coefficient: f32,
    power: [f32; 2],
    gain: f32,
}

/// How long the makeup's powers are smoothed over.
pub const MAKEUP_SECONDS: f32 = 0.05;
/// The most makeup either way, in dB.
pub const MOST_MAKEUP: f32 = 24.0;

impl Makeup {
    pub fn new(period: f32) -> Self {
        let shelf = Shape::new(Response::HighShelf, Point { frequency: 1682.0, gain: 4.0, q: 0.707 }, period);
        let Shape::Svf(shelf) = shelf else { unreachable!("a shelf is one stage") };
        let k = 1.0 / 0.5;
        let high_pass = Stage::new(warped(38.0, period), k, 1.0, -k, -1.0);
        Self {
            shelf,
            high_pass,
            states: [[[[0.0; 2]; 2]; 2]; 2],
            coefficient: 1.0 - libm::expf(-period / MAKEUP_SECONDS),
            power: [0.0; 2],
            gain: 1.0,
        }
    }

    /// The gain for this sample, the sound coming in `x` and going out `y`, a side each.
    #[inline(always)]
    pub fn next(&mut self, x: [f32; 2], y: [f32; 2]) -> f32 {
        for (way, sides) in [x, y].into_iter().enumerate() {
            let mut power = 0.0;
            for (side, &s) in sides.iter().enumerate() {
                let [shelf, high_pass] = &mut self.states[way][side];
                let w = tick(high_pass, &self.high_pass, tick(shelf, &self.shelf, s));
                power += w * w;
            }
            self.power[way] += self.coefficient * (power - self.power[way]);
        }
        let [coming, going] = self.power;
        if coming > 1e-9 && going > 1e-20 {
            let most = libm::powf(10.0, MOST_MAKEUP / 20.0);
            self.gain = libm::sqrtf(coming / going).clamp(1.0 / most, most);
        }
        self.gain
    }
}

/// One sample of `x` through a stage, Simper's trapezoidal state-variable filter.
#[inline(always)]
fn tick(state: &mut [f32; 2], s: &Stage, x: f32) -> f32 {
    let [ic1, ic2] = *state;
    let v3 = x - ic2;
    let v1 = s.a1 * ic1 + s.a2 * v3;
    let v2 = ic2 + s.a2 * ic1 + s.a3 * v3;
    *state = [2.0 * v1 - ic1, 2.0 * v2 - ic2];
    s.m0 * x + s.m1 * v1 + s.m2 * v2
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn line() -> Line {
        Line::new((RATE / LOWEST_COMB) as usize + 2)
    }

    /// The gain in dB of a sine at `frequency` through `response` at `point`.
    fn gain_at(response: Response, frequency: f64, point: Point) -> f64 {
        let shape = Shape::new(response, point, 1.0 / RATE);
        let mut section = Section::new();
        let mut line = line();
        let n = 48_000;
        let mut power = 0.0;
        for k in 0..n {
            let x = (std::f64::consts::TAU * frequency * k as f64 / f64::from(RATE)).sin() as f32;
            let y = section.next(&shape, x, Some(&mut line));
            if k >= n / 2 {
                power += f64::from(y).powi(2);
            }
        }
        10.0 * (power / (n / 2) as f64 * 2.0).log10()
    }

    #[test]
    fn every_response_at_no_gain_is_the_sound() {
        for response in [Response::Bell, Response::LowShelf, Response::HighShelf, Response::Comb, Response::Vowel] {
            let shape = Shape::new(response, Point { frequency: 700.0, gain: 0.0, q: 3.0 }, 1.0 / RATE);
            let (mut section, mut line) = (Section::new(), line());
            for k in 0..4000 {
                let x = ((k * 7919) % 97) as f32 / 48.0 - 1.0;
                let y = section.next(&shape, x, Some(&mut line));
                assert!((y - x).abs() < 1e-5, "{response:?} at {k}: {y} for {x}");
            }
        }
    }

    #[test]
    fn a_bell_is_its_gain_at_its_frequency() {
        let at = gain_at(Response::Bell, 1000.0, Point { frequency: 1000.0, gain: 9.0, q: 2.0 });
        assert!((at - 9.0).abs() < 0.1, "{at}");
    }

    #[test]
    fn a_comb_is_its_gain_at_its_teeth_and_nearly_nothing_between() {
        let point = Point { frequency: 200.0, gain: 12.0, q: 20.0 };
        for tooth in [200.0, 400.0, 1000.0] {
            let at = gain_at(Response::Comb, tooth, point);
            assert!((at - 12.0).abs() < 0.3, "{tooth}: {at}");
        }
        // Halfway between teeth, 1 + (A - 1) (1 - g) / (1 + g): 1.8 dB at Q 20.
        let g = (-std::f64::consts::PI / 20.0).exp();
        let expected = 20.0 * (1.0 + (10f64.powf(0.6) - 1.0) * (1.0 - g) / (1.0 + g)).log10();
        let between = gain_at(Response::Comb, 300.0, point);
        assert!((between - expected).abs() < 0.1, "{between} for {expected}");
        let notched = gain_at(Response::Comb, 400.0, Point { gain: -12.0, ..point });
        assert!((notched + 12.0).abs() < 0.5, "{notched}");
    }

    #[test]
    fn a_vowel_boosts_its_formants() {
        let point = Point { frequency: 200.0, gain: 12.0, q: 1.0 };
        let note = 12.0 * (200.0f32 / 8.175_8).log2();
        let (formants, _) = bands(FormantTable::Sung, note / 128.0, 0.5);
        let at = gain_at(Response::Vowel, f64::from(formants[0].0), point);
        assert!(at > 9.0, "{at}");
    }

    #[test]
    fn the_makeup_brings_a_boost_back_to_the_level_it_was() {
        // A sine at 1 kHz boosted 12 dB by a bell: the makeup settles at a quarter.
        let shape = Shape::new(Response::Bell, Point { frequency: 1000.0, gain: 12.0, q: 1.0 }, 1.0 / RATE);
        let (mut section, mut makeup) = (Section::new(), Makeup::new(1.0 / RATE));
        let mut gain = 0.0;
        for k in 0..48_000 {
            let x = (std::f32::consts::TAU * 1000.0 * k as f32 / RATE).sin() * 0.5;
            let y = section.next(&shape, x, None);
            gain = makeup.next([x, x], [y, y]);
        }
        assert!((20.0 * gain.log10() + 12.0).abs() < 0.2, "{gain}");
        // Silence holds it.
        for _ in 0..48_000 {
            gain = makeup.next([0.0; 2], [0.0; 2]);
        }
        assert!((20.0 * gain.log10() + 12.0).abs() < 0.2, "{gain}");
    }

    fn snapshots() -> Vec<Heard> {
        [(100.0, -6.0, 1.0), (1000.0, 6.0, 4.0), (300.0, 0.0, 0.5), (5000.0, 12.0, 2.0)]
            .map(|(frequency, gain, q)| Heard::of(Point { frequency, gain, q }))
            .to_vec()
    }

    #[test]
    fn the_path_passes_through_every_snapshot() {
        let snapshots = snapshots();
        for smooth in [false, true] {
            for looped in [false, true] {
                let path = Path { smooth, looped };
                let count = snapshots.len();
                for (j, snapshot) in snapshots.iter().enumerate() {
                    let morph = if looped { j as f32 / count as f32 } else { j as f32 / (count - 1) as f32 };
                    let at = path.at(morph, count, |k| snapshots[k]);
                    assert!((at.octaves - snapshot.octaves).abs() < 1e-4, "{path:?} {j}");
                    assert!((at.gain - snapshot.gain).abs() < 1e-4, "{path:?} {j}");
                }
            }
        }
    }

    #[test]
    fn looped_the_morph_comes_back_round_to_the_first() {
        let snapshots = snapshots();
        let path = Path { smooth: true, looped: true };
        let first = path.at(0.0, 4, |k| snapshots[k]);
        let round = path.at(1.0, 4, |k| snapshots[k]);
        let nearly = path.at(0.9999, 4, |k| snapshots[k]);
        assert_eq!(first, round);
        assert!((nearly.gain - first.gain).abs() < 0.01, "{nearly:?}");
    }

    #[test]
    fn straight_halfway_is_the_middle_in_octaves_and_db() {
        let snapshots = snapshots();
        let at = Path { smooth: false, looped: false }.at(1.0 / 6.0, 4, |k| snapshots[k]).point();
        assert!((at.frequency - 316.23).abs() < 0.1, "{at:?}");
        assert!(at.gain.abs() < 1e-4, "{at:?}");
        assert!((at.q - 2.0).abs() < 1e-3, "{at:?}");
    }
}
