//! Electra X's Resonator (its effect 49), measured from clicks through it (work/electra irx.py,
//! res49b.py to res49f.py, mixlaw.py).
//!
//! Each side on its own: a delay of the square of the first control in seconds, fed back turned
//! over by the second control's distance from a half, doubled (at 0 or 1 all of it, at a half
//! none, and silent there), the sound out that same share of what the delay gives. Each pass goes
//! through a one-pole low pass falling from none at the third control's 0 to 165 Hz at 1, a
//! one-pole low cut at 9 Hz plus 1780 Hz times the fourth control's square, and a little
//! smoothing of 0.111 a sample. The right side's delay is half a sample shorter than the left's
//! (Electra runs it at twice the rate). The mix crossfades from the dry sound.
//!
//! Tested below and in testing/tests/electra.rs.

/// The low pass's corner in hertz by the third control, at 0, 0.1, 0.25, 0.4, 0.5, 0.6, 0.75,
/// 0.9, 1 (measured; at 0 none).
pub const LOW_PASS: [(f32, f32); 9] = [
    (0.0, 30000.0),
    (0.1, 15350.0),
    (0.25, 6400.0),
    (0.4, 2860.0),
    (0.5, 1720.0),
    (0.6, 1030.0),
    (0.75, 477.0),
    (0.9, 229.0),
    (1.0, 165.0),
];
pub const SMOOTHING: f32 = 0.111;
pub const LONGEST: f32 = 1.0;

/// The delay in seconds by the first control.
pub fn time(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    c * c
}

/// The feedback by the second control: the sound out is this share of the delay's, and the
/// delay is fed back this share turned over.
pub fn feedback(control: f32) -> f32 {
    2.0 * control.clamp(0.0, 1.0) - 1.0
}

/// The low pass's corner in hertz by the third control.
pub fn low_pass(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    let k = LOW_PASS.iter().position(|&(x, _)| x >= c).unwrap_or(8).max(1);
    let ((x0, y0), (x1, y1)) = (LOW_PASS[k - 1], LOW_PASS[k]);
    libm::expf(libm::logf(y0) + (libm::logf(y1) - libm::logf(y0)) * (c - x0) / (x1 - x0))
}

/// The low cut's corner in hertz by the fourth control.
pub fn low_cut(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    9.0 + 1780.0 * c * c
}

fn length(rate: f32) -> usize {
    (rate * LONGEST) as usize + 8
}

#[derive(Clone, Debug)]
struct Side {
    line: Vec<f32>,
    at: usize,
    /// The smoothing's last sample, the low pass, the low cut's last in and out, and the half
    /// sample all-pass's last in and out.
    last: f32,
    low: f32,
    cut: [f32; 2],
    half: [f32; 2],
    /// The pass's output, fed back.
    out: f32,
}

impl Side {
    fn new(n: usize) -> Self {
        Self { line: vec![0.0; n.max(8)], at: 0, last: 0.0, low: 0.0, cut: [0.0; 2], half: [0.0; 2], out: 0.0 }
    }

    fn clear(&mut self) {
        self.line.iter_mut().for_each(|s| *s = 0.0);
        self.last = 0.0;
        self.low = 0.0;
        self.cut = [0.0; 2];
        self.half = [0.0; 2];
        self.out = 0.0;
    }

    /// One pass: `back` samples of delay, the low pass's `k`, the low cut's `a`, and whether
    /// this side is half a sample shorter.
    fn next(&mut self, x: f32, back: usize, s: f32, k: f32, a: f32, shorter: bool) -> f32 {
        let n = self.line.len();
        self.line[self.at] = x - s * self.out;
        let mut y = self.line[(self.at + n - back.clamp(1, n - 1)) % n];
        self.at = (self.at + 1) % n;
        if shorter {
            // Thiran's first-order all-pass, a delay of half a sample: with the read a sample
            // sooner, half a sample shorter in all.
            const A: f32 = 1.0 / 3.0;
            let z = A * y + self.half[0] - A * self.half[1];
            self.half = [y, z];
            y = z;
        }
        let smooth = (1.0 - SMOOTHING) * y + SMOOTHING * self.last;
        self.last = y;
        self.low += k * (smooth - self.low);
        let cut = a * (self.cut[1] + self.low - self.cut[0]);
        self.cut = [self.low, cut];
        self.out = cut;
        s * cut
    }
}

/// Electra's Resonator, stereo.
#[derive(Clone, Debug)]
pub struct Resonator {
    rate: f32,
    sides: [Side; 2],
}

impl Resonator {
    pub fn new(rate: f32) -> Self {
        Self { rate, sides: [Side::new(length(rate)), Side::new(length(rate))] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        2 * 4 * length(rate).max(8)
    }

    pub fn clear(&mut self) {
        self.sides.iter_mut().for_each(Side::clear);
    }

    /// One frame: the delay in seconds, the feedback (-1 to 1), the low pass's and low cut's
    /// corners in hertz, and the mix.
    pub fn next(&mut self, x: [f32; 2], seconds: f32, feedback: f32, low_pass: f32, low_cut: f32, mix: f32) -> [f32; 2] {
        let whole = (seconds.clamp(0.0, LONGEST) * self.rate).round() as usize;
        let s = feedback.clamp(-1.0, 1.0);
        let k = if low_pass >= 0.42 * self.rate { 1.0 } else { 1.0 - libm::expf(-core::f32::consts::TAU * low_pass.max(1.0) / self.rate) };
        let a = libm::expf(-core::f32::consts::TAU * low_cut.max(0.0) / self.rate);
        let l = self.sides[0].next(x[0], whole.max(2), s, k, a, false);
        let r = self.sides[1].next(x[1], whole.max(2) - 1, s, k, a, true);
        let m = mix.clamp(0.0, 1.0);
        [x[0] + m * (l - x[0]), x[1] + m * (r - x[1])]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electra_resonator_echoes_turned_over_at_its_time() {
        let rate = 48000.0;
        let mut r = Resonator::new(rate);
        let mut out = Vec::new();
        for n in 0..6000 {
            let x = if n == 0 { 1.0 } else { 0.0 };
            out.push(r.next([x, x], time(0.2), feedback(0.97), low_pass(0.0), 0.0, 1.0)[0]);
        }
        // Measured: echoes every 1920 samples, the first 0.94 of the click, then turned over.
        let peak = |from: usize| out[from - 4..from + 4].iter().copied().fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
        let (a, b) = (peak(1921), peak(3841));
        assert!((a - 0.94 * (1.0 - SMOOTHING)).abs() < 0.02, "{a}");
        assert!(b < 0.0 && (b / a + 0.94 * (1.0 - SMOOTHING)).abs() < 0.05, "{a} {b}");
    }

    #[test]
    fn electra_resonator_is_silent_at_a_half() {
        let mut r = Resonator::new(48000.0);
        for n in 0..4000 {
            let x = if n % 100 == 0 { 1.0 } else { 0.0 };
            assert_eq!(r.next([x, x], 0.04, feedback(0.5), 1000.0, 100.0, 1.0), [0.0, 0.0]);
        }
    }

    #[test]
    fn electra_resonator_controls_map_as_measured() {
        assert!((low_pass(0.5) - 1720.0).abs() < 1.0);
        assert!((low_pass(0.3) - 4800.0).abs() < 600.0);
        assert!((low_cut(0.5) - 454.0).abs() < 1.0);
        assert!((time(0.5) - 0.25).abs() < 1e-6);
    }
}
