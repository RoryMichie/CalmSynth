//! Electra X's reverbs: a feedback delay network whose decay at 250 Hz, 1 kHz, and 4 kHz, its
//! predelay, and its level are Electra's, as measured for each of its reverb types over their
//! controls (reverb_tables.rs). Electra's first control sets each type's decay; its second, its
//! damping (and on some types its bass); its fourth, its predelay on some types and its size on
//! the others; its third does next to nothing, and is left out.
//!
//! The network: the sound, summed to mono, through the predelay and four all-passes that thicken
//! it, into eight delay lines mixed by a Householder matrix, each line losing what its time asks of
//! each band. Left and right take the lines with different signs, so they are unrelated, as
//! Electra's are.
//!
//! Electra's reverbs are darker than the network on its own, and most are thinner: each type's
//! wet sound goes through a one-pole low pass, whose corner its damping moves, and a one-pole low
//! cut, both fitted with the level to Electra's on noise, band by band (reverb_tones.rs).
//!
//! Tested below and in testing/tests/electra.rs.

use super::reverb_tables::{Reading, TYPES};
use super::reverb_tones::TONES;

/// What a reverb is set to: its decay times at 250 Hz, 1 kHz, and 4 kHz, its predelay in seconds,
/// its level in dB (the energy of its response over the sound's, before its tone), and its wet
/// sound's low pass and low cut in hertz (none at 0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub low: f32,
    pub mid: f32,
    pub high: f32,
    pub predelay: f32,
    pub level: f32,
    pub high_cut: f32,
    pub low_cut: f32,
}

/// Where the network's first sound arrives without predelay, in seconds: its shortest line.
pub const FIRST: f32 = 1031.0 / 48_000.0;

fn reading(rows: &[Reading; 5], v: f32) -> Reading {
    let at = v.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    let (a, b) = (rows[k], rows[k + 1]);
    let mut out = [0.0; 5];
    for i in 0..5 {
        out[i] = if i < 3 {
            // Decay times between readings, geometrically.
            libm::expf(libm::logf(a[i]) * (1.0 - f) + libm::logf(b[i]) * f)
        } else {
            a[i] + (b[i] - a[i]) * f
        };
    }
    out
}

/// Electra's reverb of effect `index` at its first, second, and fourth controls, where it is one.
pub fn shape(index: usize, first: f32, second: f32, fourth: f32) -> Option<Shape> {
    let (_, rows) = TYPES.iter().find(|(i, _)| *i == index)?;
    let base = rows[0][2];
    let r = [reading(&rows[0], first), reading(&rows[1], second), reading(&rows[2], fourth)];
    // Each control's share, as it changed each reading from the middle, all together.
    let decay = |b: usize| (r[0][b] / base[b] * r[1][b] / base[b] * r[2][b] / base[b] * base[b]).clamp(0.05, 30.0);
    let sum = |c: usize| base[c] + (r[0][c] - base[c]) + (r[1][c] - base[c]) + (r[2][c] - base[c]);
    let (gain, high_cut, low_cut) = match TONES.iter().find(|(i, _, _)| *i == index) {
        Some((_, low_cut, tones)) => {
            let t = [tone(&tones[0], first), tone(&tones[1], second), tone(&tones[2], fourth)];
            let mid = tones[0][2];
            let gain = mid.0 + (t[0].0 - mid.0) + (t[1].0 - mid.0) + (t[2].0 - mid.0);
            let corner = (mid.1 * t[0].1 / mid.1 * t[1].1 / mid.1 * t[2].1 / mid.1).clamp(200.0, 40_000.0);
            (gain, corner, *low_cut)
        }
        None => (0.0, 0.0, 0.0),
    };
    Some(Shape {
        low: decay(0),
        mid: decay(1),
        high: decay(2),
        predelay: (sum(3) - FIRST).max(0.0),
        level: sum(4) + gain,
        high_cut,
        low_cut,
    })
}

/// A tone reading between Electra's: the gain in dB straight, the corner geometrically.
fn tone(rows: &[(f32, f32); 5], v: f32) -> (f32, f32) {
    let at = v.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    let (a, b) = (rows[k], rows[k + 1]);
    (a.0 + (b.0 - a.0) * f, libm::expf(libm::logf(a.1) * (1.0 - f) + libm::logf(b.1) * f))
}

/// Whether Electra's effect `index` is one of its reverbs.
pub fn is_reverb(index: usize) -> bool {
    TYPES.iter().any(|(i, _)| *i == index)
}

const LINES: usize = 8;
const LENGTHS: [usize; LINES] = [1031, 1327, 1523, 1801, 2053, 2311, 2539, 2803];
const DIFFUSERS: [usize; 4] = [142, 107, 379, 277];
const SIGNS_LEFT: [f32; LINES] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
const SIGNS_RIGHT: [f32; LINES] = [1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, -1.0];
const SIGNS_IN: [f32; LINES] = [1.0, 1.0, 1.0, 1.0, -1.0, -1.0, -1.0, -1.0];
/// How far each line's length wanders, in samples at 48 kHz, and how fast, in hertz, so that the
/// tail's modes move and smear as Electra's do rather than ringing on as fixed tones: 30 takes A
/// Space Worm MF's 30 second tail to Electra's flatness, 0.006 to 0.011 from 300 Hz to 3 kHz,
/// where fixed lines left it nearer 0.0001 (work/electra wand.py).
const WANDER: f32 = 30.0;
const WANDER_HZ: [f32; LINES] = [0.31, 0.47, 0.59, 0.73, 0.37, 0.53, 0.67, 0.83];

fn wander() -> f32 {
    WANDER
}

#[derive(Clone, Debug)]
struct Line {
    samples: Vec<f32>,
    at: usize,
}

impl Line {
    fn new(length: usize) -> Self {
        Self { samples: vec![0.0; length.max(1)], at: 0 }
    }

    /// The sound `back` ago, between samples.
    fn read_between(&self, back: f32) -> f32 {
        let whole = back.floor();
        let f = back - whole;
        let w = whole as usize;
        self.read(w) * (1.0 - f) + self.read(w + 1) * f
    }

    /// The sample `back` ago (1 to the length).
    fn read(&self, back: usize) -> f32 {
        let n = self.samples.len();
        self.samples[(self.at + n - back.clamp(1, n)) % n]
    }

    fn push(&mut self, x: f32) {
        self.samples[self.at] = x;
        self.at = (self.at + 1) % self.samples.len();
    }

    fn clear(&mut self) {
        self.samples.iter_mut().for_each(|s| *s = 0.0);
    }
}

/// An Electra reverb, stereo.
#[derive(Clone, Debug)]
pub struct ElectraReverb {
    rate: f32,
    lengths: [usize; LINES],
    lines: Vec<Line>,
    diffusers: Vec<(Line, usize)>,
    predelay: Line,
    lows: [f32; LINES],
    mids: [f32; LINES],
    /// The settings the gains were worked out for, and the gains: each line's at the three bands,
    /// and the input's.
    held: [f32; 4],
    gains: [[f32; 3]; LINES],
    input: f32,
    /// The wet sound's low pass and low cut, each side.
    tone: [[f32; 2]; 2],
    /// Each line's wander, in turns, and its depth in samples.
    phases: [f32; LINES],
    depth: f32,
}

impl ElectraReverb {
    /// A reverb with up to `longest` seconds of predelay.
    pub fn new(rate: f32, longest: f32) -> Self {
        let scale = rate / 48_000.0;
        let lengths = LENGTHS.map(|n| ((n as f32 * scale) as usize).max(2));
        Self {
            rate,
            lengths,
            lines: lengths.iter().map(|&n| Line::new(n + (wander() * scale) as usize + 4)).collect(),
            diffusers: DIFFUSERS.iter().map(|&n| ((n as f32 * scale) as usize).max(2)).map(|n| (Line::new(n), n)).collect(),
            predelay: Line::new((rate * longest) as usize + 2),
            lows: [0.0; LINES],
            mids: [0.0; LINES],
            held: [-1.0; 4],
            gains: [[0.0; 3]; LINES],
            input: 0.0,
            tone: [[0.0; 2]; 2],
            phases: core::array::from_fn(|i| i as f32 / LINES as f32),
            depth: wander() * scale,
        }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32, longest: f32) -> usize {
        let scale = rate / 48_000.0;
        let samples = |n: usize| ((n as f32 * scale) as usize).max(2).max(1) * 4;
        LINES * core::mem::size_of::<Line>()
            + LENGTHS.iter().map(|&n| samples(n) + ((wander() * scale) as usize + 4) * 4).sum::<usize>()
            + DIFFUSERS.len() * core::mem::size_of::<(Line, usize)>()
            + DIFFUSERS.iter().map(|&n| samples(n)).sum::<usize>()
            + ((rate * longest) as usize + 2) * 4
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.diffusers.iter_mut().for_each(|(l, _)| l.clear());
        self.predelay.clear();
        self.lows = [0.0; LINES];
        self.mids = [0.0; LINES];
        self.tone = [[0.0; 2]; 2];
        self.phases = core::array::from_fn(|i| i as f32 / LINES as f32);
    }

    fn work_out(&mut self, low: f32, mid: f32, high: f32, level: f32) {
        self.held = [low, mid, high, level];
        let mut means = [0.0f32; 3];
        for (i, &n) in self.lengths.iter().enumerate() {
            let seconds = n as f32 / self.rate;
            let gain = |t: f32| libm::powf(10.0, -3.0 * seconds / t.max(0.01));
            self.gains[i] = [gain(low), gain(mid), gain(high)];
            for b in 0..3 {
                means[b] += self.gains[i][b] * self.gains[i][b] / LINES as f32;
            }
        }
        // Each unit of energy in passes the lines' ends g^2 / (1 - g^2) times over, g each pass's
        // gain at 1 kHz, and the outputs hear an eighth of it; the input is scaled so that the
        // response has the level asked.
        // The bands weighed as a sound's energy mostly is, lows first (fitted to Electra's levels
        // where its bass dies first).
        let total: f32 = [0.6, 0.3, 0.1]
            .iter()
            .zip(means)
            .map(|(w, mean)| w * mean / (LINES as f32 * (1.0 - mean).max(1e-4)))
            .sum();
        // 0.6 dB more, fitted: the network's estimate falls that short of its real response.
        self.input = libm::sqrtf(libm::powf(10.0, (level + 0.6) / 10.0) / total);
    }

    /// The next stereo sample of `x`, by its shape, and its mix.
    pub fn next(&mut self, x: [f32; 2], shape: &Shape, mix: f32) -> [f32; 2] {
        if [shape.low, shape.mid, shape.high, shape.level] != self.held {
            self.work_out(shape.low, shape.mid, shape.high, shape.level);
        }
        let m = mix.clamp(0.0, 1.0);
        self.predelay.push(0.5 * (x[0] + x[1]));
        let mut s = self.predelay.read(((shape.predelay * self.rate) as usize).max(1));
        for (line, n) in self.diffusers.iter_mut() {
            let delayed = line.read(*n);
            let v = s + 0.7 * delayed;
            line.push(v);
            s = delayed - 0.7 * v;
        }
        let k_low = 1.0 - libm::expf(-core::f32::consts::TAU * 500.0 / self.rate);
        let k_mid = 1.0 - libm::expf(-core::f32::consts::TAU * 2500.0 / self.rate);
        let mut outs = [0.0f32; LINES];
        let mut sum = 0.0;
        for i in 0..LINES {
            self.phases[i] += WANDER_HZ[i] / self.rate;
            self.phases[i] -= libm::floorf(self.phases[i]);
            let swing = 0.5 + 0.5 * libm::sinf(core::f32::consts::TAU * self.phases[i]);
            let y = self.lines[i].read_between(self.lengths[i] as f32 + self.depth * swing);
            // Split into three bands, each losing its own share.
            self.lows[i] += k_low * (y - self.lows[i]);
            self.mids[i] += k_mid * (y - self.mids[i]);
            let [gl, gm, gh] = self.gains[i];
            let v = gl * self.lows[i] + gm * (self.mids[i] - self.lows[i]) + gh * (y - self.mids[i]);
            outs[i] = v;
            sum += v;
        }
        let mix_back = 2.0 / LINES as f32 * sum;
        let (mut left, mut right) = (0.0, 0.0);
        let scale = 1.0 / libm::sqrtf(LINES as f32);
        for i in 0..LINES {
            left += SIGNS_LEFT[i] * outs[i];
            right += SIGNS_RIGHT[i] * outs[i];
            self.lines[i].push(outs[i] - mix_back + SIGNS_IN[i] * scale * self.input * s);
        }
        let mut wet = [left * scale, right * scale];
        let pole = |hz: f32| 1.0 - libm::expf(-core::f32::consts::TAU * hz.min(0.45 * self.rate) / self.rate);
        if shape.high_cut > 0.0 && shape.high_cut < 0.45 * self.rate {
            let k = pole(shape.high_cut);
            for c in 0..2 {
                self.tone[c][0] += k * (wet[c] - self.tone[c][0]);
                wet[c] = self.tone[c][0];
            }
        }
        if shape.low_cut > 0.0 {
            let k = pole(shape.low_cut);
            for c in 0..2 {
                self.tone[c][1] += k * (wet[c] - self.tone[c][1]);
                wet[c] -= self.tone[c][1];
            }
        }
        [(1.0 - m) * x[0] + m * wet[0], (1.0 - m) * x[1] + m * wet[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_type_has_a_shape_and_its_controls_move_its_decay() {
        for &(index, _) in TYPES {
            let a = shape(index, 0.0, 0.5, 0.5).unwrap();
            let b = shape(index, 1.0, 0.5, 0.5).unwrap();
            assert!(b.mid > a.mid, "{index}");
        }
        assert!(shape(6, 0.5, 0.5, 0.5).is_none());
    }

    fn decay_of(rt: f32) -> f32 {
        let rate = 8000.0;
        let mut r = ElectraReverb::new(rate, 0.5);
        let s = Shape { low: rt, mid: rt, high: rt, predelay: 0.0, level: 0.0, high_cut: 0.0, low_cut: 0.0 };
        let y: Vec<f32> = (0..(rate * rt * 1.5) as usize)
            .map(|n| r.next(if n == 0 { [1.0, 1.0] } else { [0.0, 0.0] }, &s, 1.0)[0])
            .collect();
        // Energy from the end back, and the time it takes to fall from -5 dB to -25 dB, times 3.
        let mut e: Vec<f32> = y.iter().rev().scan(0.0, |acc, v| { *acc += v * v; Some(*acc) }).collect();
        e.reverse();
        let first = e[0];
        let at = |db: f32| e.iter().position(|&v| 10.0 * (v / first).log10() < db).unwrap() as f32 / rate;
        3.0 * (at(-25.0) - at(-5.0))
    }

    #[test]
    fn its_decay_is_the_time_asked() {
        for rt in [0.5, 2.0] {
            let got = decay_of(rt);
            assert!((got / rt - 1.0).abs() < 0.2, "{rt}: {got}");
        }
    }
}
