//! Electra X's Flanger (its effect 14), measured from a steady sawtooth through it, its response
//! turned back into echoes (E:/pypy/electra-work/fl14b.py to fl14e.py, irs2.py). Both sides alike.
//!
//! - Out of it come 0.47 of the sound and 0.55 of its echo `D` later; the mix crossfades from the
//!   dry sound to that.
//! - Each later echo is `a` times the last plus `b` times the one before (`b` negative), so the
//!   echoes rise and fall back in turn: by the third control, from none at 0 to
//!   0.63 and -0.70 at 1 (FEEDBACK).
//! - `D` is 0.01 ms plus 1.5 ms times one less the fourth control, swept up from there by a
//!   triangle 2.2 ms times the square of the second control at 0.05 Hz plus 5 Hz times the cube of
//!   the first. Where the triangle starts differs from one render of Electra's to the next; here it
//!   starts at its lowest.
//!
//! Tested below and in testing/tests/electra.rs.

use super::chorus::Line;

/// `a` and `b` by the third control at 0, 1/4, ... 1 (measured).
pub const FEEDBACK: [[f32; 2]; 5] = [[0.0, 0.0], [0.288, -0.289], [0.479, -0.513], [0.592, -0.650], [0.627, -0.696]];
pub const DRY: f32 = 0.47;
pub const WET: f32 = 0.55;
/// The shortest delay and the most the fourth control adds, the most the sweep adds, in seconds.
pub const SHORTEST: f32 = 0.000_01;
pub const SPAN: f32 = 0.0015;
pub const SWEEP: f32 = 0.0022;

/// The sweep's rate in Hz by the first control.
pub fn rate(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    0.05 + 5.0 * c * c * c
}

/// `a` and `b` by the third control, between the points measured.
pub fn feedback(control: f32) -> [f32; 2] {
    let at = control.clamp(0.0, 1.0) * 4.0;
    let k = (at.floor() as usize).min(3);
    let f = at - k as f32;
    let (x, y) = (FEEDBACK[k], FEEDBACK[k + 1]);
    [x[0] + (y[0] - x[0]) * f, x[1] + (y[1] - x[1]) * f]
}

fn length(rate: f32) -> usize {
    (rate * 2.0 * (SHORTEST + SPAN + SWEEP)) as usize + 8
}

/// Electra's Flanger, stereo.
#[derive(Clone, Debug)]
pub struct Flanger {
    rate: f32,
    phase: f32,
    input: [Line; 2],
    echoes: [Line; 2],
}

impl Flanger {
    pub fn new(rate: f32) -> Self {
        let n = length(rate);
        Self { rate, phase: 0.0, input: [Line::new(n), Line::new(n)], echoes: [Line::new(n), Line::new(n)] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        4 * 4 * length(rate).max(8)
    }

    pub fn clear(&mut self) {
        self.input.iter_mut().chain(self.echoes.iter_mut()).for_each(Line::clear);
        self.phase = 0.0;
    }

    /// The next sample of `x`, at the sweep's `hz`, and Electra's depth, feedback, and delay
    /// controls (its second, third, and fourth), and the mix.
    pub fn next(&mut self, x: [f32; 2], hz: f32, depth: f32, feedback_control: f32, delay: f32, mix: f32) -> [f32; 2] {
        let tri = 1.0 - (2.0 * self.phase - 1.0).abs();
        self.phase += hz.max(0.0) / self.rate;
        self.phase -= libm::floorf(self.phase);
        let d = depth.clamp(0.0, 1.0);
        let seconds = SHORTEST + SPAN * (1.0 - delay.clamp(0.0, 1.0)) + SWEEP * d * d * tri;
        // At least the two samples the line reads back, so the second echo stays twice the first:
        // clamped apart, the recursion can run away.
        let back = (seconds * self.rate).max(2.0);
        let [a, b] = feedback(feedback_control);
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for side in 0..2 {
            let w = self.input[side].read(back) + a * self.echoes[side].read(back) + b * self.echoes[side].read(2.0 * back);
            self.input[side].push(x[side]);
            self.echoes[side].push(w);
            out[side] = (1.0 - m) * x[side] + m * (DRY * x[side] + WET * w);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_echoes_are_electras() {
        // Delay control 0.5 (0.76 ms), no sweep, feedback control 0.5: Electra's echoes 0.55,
        // 0.27, -0.15, -0.21, -0.02, 0.10.
        let rate = 48_000.0;
        let mut f = Flanger::new(rate);
        let y: Vec<f32> = (0..400).map(|n| f.next(if n == 0 { [1.0; 2] } else { [0.0; 2] }, 0.0, 0.0, 0.5, 0.5, 1.0)[0]).collect();
        let d = 0.00076 * rate;
        let echo = |k: usize| {
            let at = (k as f32 * d).round() as usize;
            y[at - 2..=at + 2].iter().sum::<f32>()
        };
        assert!((y[0] - DRY).abs() < 1e-3);
        for (k, want) in [(1, 0.55), (2, 0.27), (3, -0.15), (4, -0.21), (6, 0.10)] {
            assert!((echo(k) - want).abs() < 0.05, "echo {k}: {} for {want}", echo(k));
        }
        assert!((super::rate(0.5) - 0.675).abs() < 0.01);
        // The shortest delay at full feedback stays bounded.
        let mut f = Flanger::new(rate);
        let most = (0..96_000).map(|n| f.next([if n % 4800 == 0 { 1.0 } else { 0.0 }; 2], 0.15, 1.0, 1.0, 1.0, 1.0)[0].abs()).fold(0.0f32, f32::max);
        assert!(most < 4.0, "{most}");
    }
}
