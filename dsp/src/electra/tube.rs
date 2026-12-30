//! Electra X's Tube Amp (its effect 19), measured with a saw at six levels (E:/pypy/electra-work/ta*.py):
//!
//! - A one-pole low pass, a soft clip A x / (1 + k |x|), and another one-pole low pass, then a gain.
//! - The first control (drive) sets A, k, and the low passes' corner (DRIVE); at 0 it does nothing.
//!   The second is the gain after, 69.6 dB over its range and none at the middle; the third and
//!   fourth do nothing. The mix crossfades.
//! - It holds within 1 dB of Electra's bands, but for its highest drive on a quiet sound, whose top
//!   octave comes out about 4 dB bright.
//!
//! Tested below and in testing/tests/electra.rs.

/// By drive at 0, 1/8, ... 1: A in dB, k, and the corner in Hz.
const DRIVE: [(f32, f32, f32, f32); 9] = [
    (0.0, 0.0, 0.0, 1.0e6),
    (0.125, 0.21, 0.079, 40000.0),
    (0.25, 1.53, 0.631, 29107.0),
    (0.375, 4.35, 2.125, 24810.0),
    (0.5, 8.06, 4.998, 21140.0),
    (0.625, 11.93, 9.619, 17552.0),
    (0.75, 15.58, 16.257, 13984.0),
    (0.875, 18.85, 25.055, 10138.0),
    (1.0, 21.74, 35.988, 5461.0),
];

/// The low pass before the clip, and after it, as times the corner.
const BEFORE: f32 = 0.8;
const AFTER: f32 = 1.3;

/// The gain's span in dB.
pub const GAIN_SPAN: f32 = 69.6;

/// A (as a gain), k, and the corner by drive.
pub fn drive(control: f32) -> (f32, f32, f32) {
    let v = control.clamp(0.0, 1.0);
    let i = DRIVE.iter().rposition(|d| d.0 <= v).unwrap_or(0).min(DRIVE.len() - 2);
    let (a, b) = (DRIVE[i], DRIVE[i + 1]);
    let f = (v - a.0) / (b.0 - a.0);
    let lerp = |p: f32, q: f32| p + (q - p) * f;
    // The corner goes between in octaves.
    let corner = libm::exp2f(lerp(libm::log2f(a.3), libm::log2f(b.3)));
    (libm::powf(10.0, lerp(a.1, b.1) / 20.0), lerp(a.2, b.2), corner)
}

/// Electra's Tube Amp, one side.
#[derive(Clone, Copy, Debug)]
pub struct Tube {
    rate: f32,
    before: f32,
    after: f32,
}

impl Tube {
    pub fn new(rate: f32) -> Self {
        Self { rate, before: 0.0, after: 0.0 }
    }

    pub fn clear(&mut self) {
        self.before = 0.0;
        self.after = 0.0;
    }

    fn coefficient(&self, hz: f32) -> f32 {
        1.0 - libm::expf(-core::f32::consts::TAU * hz / self.rate)
    }

    /// The next sample of `x` by drive, gain (both 0..1), and mix.
    pub fn next(&mut self, x: f32, drive_control: f32, gain_control: f32, mix: f32) -> f32 {
        let (a, k, corner) = drive(drive_control);
        let (b1, b2) = (self.coefficient(corner * BEFORE), self.coefficient(corner * AFTER));
        self.before += b1 * (x - self.before);
        let u = self.before;
        let clipped = a * u / (1.0 + k * u.abs());
        self.after += b2 * (clipped - self.after);
        let gain = libm::powf(10.0, GAIN_SPAN * (gain_control - 0.5) / 20.0);
        let m = mix.clamp(0.0, 1.0);
        (1.0 - m) * x + m * gain * self.after
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_sound_comes_up_by_its_drive() {
        // Electra, a saw a hundredth as loud: drive 0.5 lifts it 8 dB, 1 by 21.7.
        for (d, db) in [(0.5, 8.06), (1.0, 21.74)] {
            let mut t = Tube::new(48000.0);
            let mut peak: f32 = 0.0;
            for i in 0..4800 {
                let x = 0.001 * libm::sinf(i as f32 * 0.01);
                let y = t.next(x, d, 0.5, 1.0);
                if i > 2400 {
                    peak = peak.max(y.abs());
                }
            }
            assert!((20.0 * libm::log10f(peak / 0.001) - db).abs() < 0.5, "{d}: {peak}");
        }
    }

    #[test]
    fn a_loud_one_is_held_back() {
        let mut t = Tube::new(48000.0);
        let mut peak: f32 = 0.0;
        for i in 0..4800 {
            peak = peak.max(t.next(0.5 * libm::sinf(i as f32 * 0.01), 1.0, 0.5, 1.0).abs());
        }
        assert!(peak < 0.5 * 2.0, "{peak}");
    }
}
