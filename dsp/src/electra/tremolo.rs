//! Electra X's two Tremolos (its effects 37 and 38), measured from a steady sine through each
//! (E:/pypy/electra-work/trem1.py).
//!
//! - The gain goes from 1 down to nothing and back, (1/2 + 1/2 cos)^0.9, at 0.267 Hz plus 22.99 Hz
//!   times the square of the first control. The others do nothing. The mix crossfades.
//! - 37 turns both sides together; 38 turns the right half a cycle after the left.
//! - Electra's runs on between notes, so where a note begins in its cycle cannot be known; this one
//!   starts at full gain.
//!
//! Tested below and in testing/tests/electra.rs.

use core::f32::consts::TAU;

pub const SLOWEST: f32 = 0.267;
pub const FASTER: f32 = 22.99;
pub const SHAPE: f32 = 0.9;

/// The rate, in Hz, by the first control.
pub fn rate(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    SLOWEST + FASTER * c * c
}

/// The gain at phase `p` of its cycle, 0 to 1.
pub fn gain(p: f32) -> f32 {
    libm::powf((0.5 + 0.5 * libm::cosf(TAU * p)).max(0.0), SHAPE)
}

/// Electra's Tremolo, stereo.
#[derive(Clone, Debug)]
pub struct Tremolo {
    rate: f32,
    phase: f32,
}

impl Tremolo {
    pub fn new(rate: f32) -> Self {
        Self { rate, phase: 0.0 }
    }

    /// The bytes `new` takes from the heap: none.
    pub fn bytes(_rate: f32) -> usize {
        0
    }

    pub fn clear(&mut self) {
        self.phase = 0.0;
    }

    /// The next sample of `x` at `hz`, the right side half a cycle behind if `opposite`.
    pub fn next(&mut self, x: [f32; 2], hz: f32, opposite: bool, mix: f32) -> [f32; 2] {
        let m = mix.clamp(0.0, 1.0);
        let left = gain(self.phase);
        let right = if opposite { gain(self.phase + 0.5) } else { left };
        self.phase += hz.clamp(0.0, 1000.0) / self.rate;
        self.phase -= libm::floorf(self.phase);
        [x[0] * (1.0 - m + m * left), x[1] * (1.0 - m + m * right)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_turns_the_sides_as_electras_do() {
        assert!((rate(0.5) - 6.0).abs() < 0.02);
        let sr = 48_000.0;
        let mut t = Tremolo::new(sr);
        let per = (sr / rate(0.5)) as usize;
        let y: Vec<[f32; 2]> = (0..per).map(|_| t.next([1.0, 1.0], rate(0.5), true, 1.0)).collect();
        assert!(y[0][0] > 0.99 && y[0][1] < 0.01);
        assert!(y[per / 2][0] < 0.01 && y[per / 2][1] > 0.99);
        assert!((y[per / 4][0] - 0.5f32.powf(SHAPE)).abs() < 0.01);
        let mut t = Tremolo::new(sr);
        let h = t.next([1.0, 1.0], 1.0, false, 0.5);
        assert!(h[0] == h[1]);
    }
}
