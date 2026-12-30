//! Electra X's Haas Effect (its effect 76), Stereo Flanger (66), and Chorus S (65), measured from
//! clicks and a steady sawtooth through them (E:/pypy/electra-work/fxprobe.py, sf1.py, cs1.py).
//!
//! - Haas: one side delayed by 40 ms times the first control, the left below a half on the second,
//!   the right from it. The mix crossfades that side from the dry sound. The third and fourth
//!   controls do nothing.
//! - Stereo Flanger: no dry sound; each side a delay sweeping as a triangle from nothing to 6.4 ms
//!   times the square of the second control, the right falling while the left rises, at 0.05 Hz plus
//!   2.95 Hz times the cube of the first, fed back by -0.85 times the third. The fourth does nothing.
//!   The mix crossfades from the dry sound.
//! - Chorus S: no dry sound; each side a delay of 15 ms swinging as a triangle 5 ms times the
//!   second control either way, the right falling while the left rises, at 0.25 Hz plus 3 Hz times
//!   the square of the first. The third and fourth do nothing. Its mix crossfades by MIX_CURVE.
//!
//! Tested below and in testing/tests/electra.rs.

use super::chorus::Line;

pub const HAAS_LONGEST: f32 = 0.040;
pub const FLANGE_LONGEST: f32 = 0.0064;
pub const FLANGE_FEEDBACK: f32 = -0.85;

/// The Haas effect's delay in seconds by its first control.
pub fn haas_time(control: f32) -> f32 {
    HAAS_LONGEST * control.clamp(0.0, 1.0)
}

/// The stereo flanger's rate in Hz by its first control.
pub fn flange_rate(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    0.05 + 2.95 * c * c * c
}

/// The stereo flanger's longest delay in seconds by its second control.
pub fn flange_depth(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    FLANGE_LONGEST * c * c
}

pub const CHORUS_MIDDLE: f32 = 0.015;
pub const CHORUS_SWING: f32 = 0.005;
/// Chorus S's dry share by its mix at 0, 0.1, 0.25, 0.5, 0.75, 0.9, 1; its wet share is the dry
/// share at one less the mix (measured).
pub const MIX_CURVE: [(f32, f32); 7] = [(0.0, 1.0), (0.1, 0.99), (0.25, 0.937), (0.5, 0.749), (0.75, 0.312), (0.9, 0.109), (1.0, 0.0)];

/// Chorus S's dry share by its mix.
pub fn mix_share(m: f32) -> f32 {
    let m = m.clamp(0.0, 1.0);
    let k = MIX_CURVE.iter().position(|&(x, _)| x >= m).unwrap_or(6).max(1);
    let ((x0, y0), (x1, y1)) = (MIX_CURVE[k - 1], MIX_CURVE[k]);
    y0 + (y1 - y0) * (m - x0) / (x1 - x0)
}

/// Chorus S's rate in Hz by its first control.
pub fn chorus_rate(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    0.25 + 3.0 * c * c
}

fn length(rate: f32, seconds: f32) -> usize {
    (rate * seconds) as usize + 8
}

/// Electra's Haas Effect, stereo.
#[derive(Clone, Debug)]
pub struct Haas {
    rate: f32,
    line: Line,
}

impl Haas {
    pub fn new(rate: f32) -> Self {
        Self { rate, line: Line::new(length(rate, HAAS_LONGEST)) }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        4 * length(rate, HAAS_LONGEST).max(8)
    }

    pub fn clear(&mut self) {
        self.line.clear();
    }

    /// The next sample of `x` with the `right` side (or the left) delayed by `seconds`.
    pub fn next(&mut self, x: [f32; 2], seconds: f32, right: bool, mix: f32) -> [f32; 2] {
        let side = usize::from(right);
        let m = mix.clamp(0.0, 1.0);
        let late = self.line.read((seconds.clamp(0.0, HAAS_LONGEST) * self.rate).max(2.0));
        self.line.push(x[side]);
        // Below two samples the line can't hold it: the dry sound, as Electra's is at no delay.
        let late = if seconds * self.rate < 2.0 { x[side] } else { late };
        let mut out = x;
        out[side] = (1.0 - m) * x[side] + m * late;
        out
    }
}

/// Electra's Stereo Flanger, stereo.
#[derive(Clone, Debug)]
pub struct StereoFlanger {
    rate: f32,
    phase: f32,
    input: [Line; 2],
    echoes: [Line; 2],
}

impl StereoFlanger {
    pub fn new(rate: f32) -> Self {
        let n = length(rate, FLANGE_LONGEST);
        Self { rate, phase: 0.0, input: [Line::new(n), Line::new(n)], echoes: [Line::new(n), Line::new(n)] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        4 * 4 * length(rate, FLANGE_LONGEST).max(8)
    }

    pub fn clear(&mut self) {
        self.input.iter_mut().chain(self.echoes.iter_mut()).for_each(Line::clear);
        self.phase = 0.0;
    }

    /// The next sample of `x` at `hz`, sweeping up to `longest` seconds, fed back by `feedback`.
    pub fn next(&mut self, x: [f32; 2], hz: f32, longest: f32, feedback: f32, mix: f32) -> [f32; 2] {
        let tri = 1.0 - (2.0 * self.phase - 1.0).abs();
        self.phase = (self.phase + hz.max(0.0) / self.rate) % 1.0;
        let longest = longest.clamp(0.0, FLANGE_LONGEST);
        let f = feedback.clamp(-0.95, 0.95);
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for (side, share) in [tri, 1.0 - tri].into_iter().enumerate() {
            let samples = longest * share * self.rate;
            let w = if samples < 2.0 {
                // Too short for the line: as Electra's is at no delay, x / (1 - f).
                x[side] / (1.0 - f)
            } else {
                self.input[side].read(samples) + f * self.echoes[side].read(samples)
            };
            self.input[side].push(x[side]);
            self.echoes[side].push(w);
            out[side] = (1.0 - m) * x[side] + m * w;
        }
        out
    }
}

/// Electra's Chorus S, stereo.
#[derive(Clone, Debug)]
pub struct ChorusS {
    rate: f32,
    phase: f32,
    lines: [Line; 2],
}

impl ChorusS {
    pub fn new(rate: f32) -> Self {
        let n = length(rate, CHORUS_MIDDLE + CHORUS_SWING);
        Self { rate, phase: 0.0, lines: [Line::new(n), Line::new(n)] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        2 * 4 * length(rate, CHORUS_MIDDLE + CHORUS_SWING).max(8)
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.phase = 0.0;
    }

    /// The next sample of `x` at `hz`, swinging `depth` (0 to 1) of 5 ms either way.
    pub fn next(&mut self, x: [f32; 2], hz: f32, depth: f32, mix: f32) -> [f32; 2] {
        // A triangle from -1 to 1, the left's rising from the middle.
        let tri = 1.0 - 4.0 * ((self.phase + 0.25) % 1.0 - 0.5).abs();
        self.phase = (self.phase + hz.max(0.0) / self.rate) % 1.0;
        let swing = CHORUS_SWING * depth.clamp(0.0, 1.0);
        let (dry, wet) = (mix_share(mix), mix_share(1.0 - mix));
        let mut out = [0.0; 2];
        for (side, sign) in [1.0, -1.0].into_iter().enumerate() {
            let w = self.lines[side].read((CHORUS_MIDDLE + sign * swing * tri) * self.rate);
            self.lines[side].push(x[side]);
            out[side] = dry * x[side] + wet * w;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haas_delays_one_side_and_the_flanger_feeds_back() {
        let sr = 48_000.0;
        let mut h = Haas::new(sr);
        let y: Vec<[f32; 2]> = (0..2000).map(|n| h.next([if n == 0 { 1.0 } else { 0.0 }; 2], 0.02, true, 1.0)).collect();
        assert!((y[0][0] - 1.0).abs() < 1e-6 && y[0][1].abs() < 1e-6);
        let at = (0.02 * sr) as usize;
        assert!((y[at - 2..at + 3].iter().map(|s| s[1]).sum::<f32>() - 1.0).abs() < 0.02);
        // No depth: the flanger is x / (1 + 0.425) at the third control's half.
        let mut f = StereoFlanger::new(sr);
        let g = f.next([1.0; 2], 0.4, 0.0, FLANGE_FEEDBACK * 0.5, 1.0)[0];
        assert!((g - 0.7018).abs() < 1e-3, "{g}");
        assert!((flange_rate(0.5) - 0.41875).abs() < 1e-4);
    }
}

/// Electra's filter pan, measured with a sine: the left side (1 - p)(3 + p)/3 and the right
/// (1 + p)(3 - p)/3, p from -1, left, to 1, right. Electra does not stop it at the ends: the
/// matrix carries p to 2 either way, where the far side is turned over at 5/3.
#[derive(Clone, Debug, Default)]
pub struct Pan;

/// The left and right gains at `p`.
pub fn pan_gains(p: f32) -> [f32; 2] {
    let p = p.clamp(-2.0, 2.0);
    [(1.0 - p) * (3.0 + p) / 3.0, (1.0 + p) * (3.0 - p) / 3.0]
}

impl Pan {
    pub fn new(_rate: f32) -> Self {
        Self
    }

    /// The bytes `new` takes from the heap: none.
    pub fn bytes(_rate: f32) -> usize {
        0
    }

    pub fn clear(&mut self) {}

    pub fn next(&mut self, x: [f32; 2], p: f32) -> [f32; 2] {
        let [l, r] = pan_gains(p);
        [x[0] * l, x[1] * r]
    }
}

#[cfg(test)]
mod pan_tests {
    use super::*;

    #[test]
    fn its_pan_runs_past_the_ends_as_electras_does() {
        // Measured: p 0.5 gives 0.583 and 1.25; p 1, 0 and 1.333; p 2, -1.667 and 1.
        for (p, l, r) in [(0.0, 1.0, 1.0), (0.5, 0.583, 1.25), (1.0, 0.0, 1.333), (1.5, -0.75, 1.25), (2.0, -1.667, 1.0), (-2.0, 1.0, -1.667)] {
            let [a, b] = pan_gains(p);
            assert!((a - l).abs() < 0.005 && (b - r).abs() < 0.005, "{p}: {a} {b}");
        }
    }
}
