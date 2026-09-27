//! A sine oscillator.

use std::f64::consts::TAU;

/// A sine oscillator with phase modulation.
///
/// Phase is kept in cycles, in double precision, so that pitch does not drift over a long note.
#[derive(Default)]
pub struct Sine {
    phase: f64,
}

impl Sine {
    pub const fn new() -> Self {
        Self { phase: 0.0 }
    }

    /// The next sample. `increment` is frequency over sample rate, in cycles per sample, and
    /// `offset` is added to the phase for this sample only, in cycles.
    pub fn next(&mut self, increment: f64, offset: f64) -> f32 {
        let sample = libm::sin(TAU * (self.phase + offset));
        self.phase += increment;
        self.phase -= self.phase.floor();
        sample as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quarter_of_the_sample_rate_visits_the_four_corners() {
        let mut sine = Sine::new();
        let samples: Vec<f32> = (0..8).map(|_| sine.next(0.25, 0.0)).collect();
        let corners = [0.0, 1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0];
        for (sample, corner) in samples.iter().zip(corners) {
            assert!((sample - corner).abs() < 1e-6, "{sample} is not {corner}");
        }
    }

    #[test]
    fn an_offset_of_a_quarter_cycle_is_a_cosine() {
        let mut sine = Sine::new();
        assert!((sine.next(0.0, 0.25) - 1.0).abs() < 1e-6);
    }
}
