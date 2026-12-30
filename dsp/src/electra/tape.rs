//! Electra X's Tape Delay (its effect 47), measured from a lone click through it
//! (E:/pypy/electra-work/ir1.py, td1.py to td3.py, and the tracks in notes.md).
//!
//! - No dry sound. Echoes at 1/8 beat times 16 to the first control, each 1.03 times the second
//!   control as loud as what went in, each fed back turned over by the second control: the echoes
//!   alternate in sign.
//! - Both the echoes and what is fed back lose their lows, a second-order highpass at 60 Hz, and
//!   what is fed back its highs, a one-pole lowpass from 3 kHz at the third control's 0 to 12 kHz at
//!   its half and open at 1. (Above a half Electra drives the tape as well; that is left out.)
//! - The delay wobbles, a sine at 0.43 Hz starting at its longest, 62 ms times the fourth control to
//!   its fourth power either way. Electra's also drifts by a fraction of a millisecond a second,
//!   not followed here.
//! - The mix crossfades from the dry sound.
//!
//! Tested below and in testing/tests/electra.rs.

use core::f32::consts::{PI, TAU};

use super::chorus::Line;

pub const LONGEST: f32 = 4.0;
pub const WOW_RATE: f32 = 0.43;
pub const WOW_MOST: f32 = 0.062;
pub const LEVEL: f32 = 1.03;
pub const LOW_CUT: f32 = 60.0;

/// The echoes' time in beats by the first control.
pub fn beats(control: f32) -> f32 {
    0.125 * libm::powf(16.0, control.clamp(0.0, 1.0))
}

/// The wobble's depth in seconds by the fourth control.
pub fn wow(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    WOW_MOST * c * c * c * c
}

/// Where the fed-back sound's lowpass turns, in Hz, by the third control.
pub fn tone(control: f32) -> f32 {
    3000.0 * libm::powf(16.0, control.clamp(0.0, 1.0))
}

fn length(rate: f32) -> usize {
    (rate * (LONGEST + WOW_MOST)) as usize + 8
}

#[derive(Clone, Copy, Debug, Default)]
struct Highpass {
    b: [f32; 3],
    a: [f32; 2],
    s: [f32; 2],
}

impl Highpass {
    fn new(rate: f32, corner: f32) -> Self {
        let k = libm::tanf(PI * corner / rate);
        let q = core::f32::consts::FRAC_1_SQRT_2;
        let norm = 1.0 / (1.0 + k / q + k * k);
        Self { b: [norm, -2.0 * norm, norm], a: [2.0 * (k * k - 1.0) * norm, (1.0 - k / q + k * k) * norm], s: [0.0; 2] }
    }

    fn next(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.s[0];
        self.s[0] = self.b[1] * x - self.a[0] * y + self.s[1];
        self.s[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}

#[derive(Clone, Debug)]
struct Side {
    line: Line,
    out: Highpass,
    lows: f32,
}

/// Electra's Tape Delay, stereo.
#[derive(Clone, Debug)]
pub struct TapeDelay {
    rate: f32,
    phase: f32,
    sides: [Side; 2],
}

impl TapeDelay {
    pub fn new(rate: f32) -> Self {
        let side = Side { line: Line::new(length(rate)), out: Highpass::new(rate, LOW_CUT), lows: 0.0 };
        Self { rate, phase: 0.0, sides: [side.clone(), side] }
    }

    /// The bytes `new` takes from the heap.
    pub fn bytes(rate: f32) -> usize {
        2 * 4 * length(rate).max(8)
    }

    pub fn clear(&mut self) {
        for side in self.sides.iter_mut() {
            side.line.clear();
            side.out.s = [0.0; 2];
            side.lows = 0.0;
        }
        self.phase = 0.0;
    }

    /// The next sample of `x`: echoes `seconds` apart at `level`, fed back by `feedback`, the fed
    /// back sound's lowpass at `tone` Hz, the delay wobbling by `wow` seconds.
    pub fn next(&mut self, x: [f32; 2], seconds: f32, level: f32, feedback: f32, tone: f32, wow: f32, mix: f32) -> [f32; 2] {
        let wobble = wow.clamp(0.0, WOW_MOST) * libm::cosf(TAU * self.phase);
        self.phase = (self.phase + WOW_RATE / self.rate) % 1.0;
        let back = ((seconds.clamp(0.0, LONGEST) + wobble) * self.rate).max(2.0);
        let a = libm::expf(-TAU * tone.clamp(20.0, 0.49 * self.rate) / self.rate);
        let a = if tone >= 0.45 * self.rate { 0.0 } else { a };
        let f = feedback.clamp(-1.0, 1.0);
        let m = mix.clamp(0.0, 1.0);
        let mut out = [0.0; 2];
        for (c, side) in self.sides.iter_mut().enumerate() {
            let heard = side.out.next(side.line.read(back));
            side.lows = heard + a * (side.lows - heard);
            side.line.push(x[c] + f * side.lows);
            out[c] = (1.0 - m) * x[c] + m * level * heard;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_echoes_alternate() {
        let sr = 48_000.0;
        let mut t = TapeDelay::new(sr);
        let y: Vec<f32> = (0..30_000).map(|n| t.next([if n == 0 { 1.0 } else { 0.0 }; 2], 0.25, 0.515, -0.5, 24_000.0, 0.0, 1.0)[0]).collect();
        let at = |s: f32| y[(s * sr) as usize - 3..(s * sr) as usize + 4].iter().sum::<f32>();
        assert!((at(0.25) - 0.515).abs() < 0.05, "{}", at(0.25));
        assert!((at(0.5) + 0.257).abs() < 0.05, "{}", at(0.5));
        assert!((beats(0.5) - 0.5).abs() < 1e-6);
    }
}
