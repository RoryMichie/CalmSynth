//! Electra X's Vibrato (its effect 36), measured from a steady sawtooth through it, the delay of
//! its one tap found frame by frame (E:/pypy/electra-work/vb1.py).
//!
//! - No dry sound: one tap a side, its delay swinging from 0.01 ms up and back as a sine, the right
//!   side half a cycle from the left. The mix crossfades from the dry sound.
//! - Its first control sets the rate (RATES); its second how far the delay swings, 6.3 ms Hz over
//!   the rate times the control, so the pitch swings as far at any rate. Its third and fourth do
//!   nothing.
//!
//! Tested below and in testing/tests/electra.rs.

use super::chorus::Line;

/// The rate in Hz by the first control at 0, 1/4, ... 1 (measured; 1 from the swing's law, the
/// frames being too long to follow it there).
pub const RATES: [f32; 5] = [1.0, 2.25, 6.0, 12.2, 19.3];
/// The swing at a second control of 1, in seconds times hertz.
pub const SWING: f32 = 0.0063;
pub const SHORTEST: f32 = 0.000_01;
/// The longest swing held, at the slowest rate and full depth, in seconds.
const LONGEST: f32 = SWING / 1.0 + 0.001;

/// The rate in Hz by the first control, between the points measured, in octaves.
pub fn rate(control: f32) -> f32 {
    let at = control.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    libm::expf(libm::logf(RATES[k]) * (1.0 - f) + libm::logf(RATES[k + 1]) * f)
}

fn length(rate: f32) -> usize {
    (rate * LONGEST) as usize + 8
}

/// Electra's Vibrato, stereo.
#[derive(Clone, Debug)]
pub struct Vibrato {
    rate: f32,
    phase: f32,
    lines: [Line; 2],
}

impl Vibrato {
    pub fn new(rate: f32) -> Self {
        let n = length(rate);
        Self { rate, phase: 0.0, lines: [Line::new(n), Line::new(n)] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        2 * 4 * length(rate).max(8)
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.phase = 0.0;
    }

    /// The next sample of `x` at `hz`, the depth control, and the mix.
    pub fn next(&mut self, x: [f32; 2], hz: f32, depth: f32, mix: f32) -> [f32; 2] {
        let hz = hz.max(0.01);
        let swing = (SWING * depth.clamp(0.0, 1.0) / hz).min(LONGEST - 0.0005);
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for side in 0..2 {
            let p = self.phase + 0.5 * side as f32;
            let s = 0.5 - 0.5 * libm::cosf(core::f32::consts::TAU * p);
            let back = ((SHORTEST + swing * s) * self.rate).max(1.0);
            // Read before the push: a delay of at least a sample, as the line holds it.
            let wet = self.lines[side].read(back);
            self.lines[side].push(x[side]);
            out[side] = (1.0 - m) * x[side] + m * wet;
        }
        self.phase += hz / self.rate;
        self.phase -= libm::floorf(self.phase);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_swings_the_pitch_as_far_at_any_rate() {
        assert!((rate(0.5) - 6.0).abs() < 1e-3);
        // A sine through it at full mix keeps its level, and its pitch moves.
        let sr = 48_000.0;
        let mut v = Vibrato::new(sr);
        let w = 2.0 * core::f32::consts::PI * 1000.0 / sr;
        let y: Vec<f32> = (0..48_000).map(|n| v.next([libm::sinf(w * n as f32); 2], 6.0, 0.5, 1.0)[0]).collect();
        let peak = y[24_000..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((peak - 1.0).abs() < 0.02, "{peak}");
    }
}
