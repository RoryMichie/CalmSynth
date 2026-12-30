//! Electra X's Vocoder (its effect 22), measured with sines and noise on each side
//! (E:/pypy/electra-work/vc*.py):
//!
//! - The left side is the modulator and the right the carrier: either alone is silent, and one
//!   sound on both is vocoded by itself, coming out as the square of its level.
//! - 25 bands, their centres 128 Hz times 1.2195 to the band (about 3.4 semitones apart), to
//!   15 kHz. Each band on each side is two band passes of Q 4, unity at the centre, in a row. A
//!   band's level is followed from the modulator's band (about 8 ms), and turns the carrier's.
//!   Bands are louder going up, as the centre to the 0.145.
//! - The first control (formant) moves the modulator's bands against the carrier's: a modulator
//!   at f opens the carrier's band at 2^(1.5 (formant - 0.5)) f, 1.68 f at the top and 0.59 f at
//!   the bottom. The second (stereo) pans the bands, the odd ones from the lowest (156 Hz, 232 Hz, ...) to the right and
//!   the even ones to the left, at constant power: at 0 every band is in the middle. The third and
//!   fourth do nothing here. The mix crossfades.
//!
//! Tested below and in testing/tests/electra.rs.

use crate::svf::Svf;

pub const BANDS: usize = 25;
const LOWEST: f32 = 128.0;
const RATIO: f32 = 1.2195;
/// Each band: so many band passes in a row of this Q, on the carrier and on the modulator.
const Q: f32 = 6.0;
const IN_A_ROW: usize = 2;
const Q_MODULATOR: f32 = 2.0;
const IN_A_ROW_MODULATOR: usize = 4;
const TILT: f32 = 0.145;
/// The level follower's time constant, in seconds.
const FOLLOW: f32 = 0.008;
/// The wet level, against Electra's.
pub const GAIN: f32 = 60.0;

/// How far the formant control moves the carrier's bands from the modulator's, as a ratio.
pub fn shift(formant: f32) -> f32 {
    libm::exp2f(1.5 * (formant.clamp(0.0, 1.0) - 0.5))
}

/// Band `b`'s centre in Hz, the carrier's.
pub fn centre(b: usize) -> f32 {
    LOWEST * libm::powf(RATIO, b as f32)
}

#[derive(Clone, Copy, Debug, Default)]
struct Band {
    modulator: [Svf; IN_A_ROW_MODULATOR],
    carrier: [Svf; IN_A_ROW],
    level: f32,
}

#[derive(Clone, Copy, Debug, Default)]
struct Warped {
    a1: f32,
    a2: f32,
    a3: f32,
}

impl Warped {
    fn new(f: f32, q: f32, rate: f32) -> Self {
        let g = libm::tanf(core::f32::consts::PI * f.clamp(1.0, 0.49 * rate) / rate);
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        Self { a1, a2: g * a1, a3: g * g * a1 }
    }
}

/// Electra's Vocoder, both sides.
#[derive(Clone, Debug)]
pub struct Vocoder {
    rate: f32,
    bands: [Band; BANDS],
    carriers: [Warped; BANDS],
    modulators: [Warped; BANDS],
    gains: [f32; BANDS],
    formant: f32,
    stereo: f32,
    /// A band's share to its own side and to the other.
    own: f32,
    other: f32,
    follow: f32,
}

impl Vocoder {
    pub fn new(rate: f32) -> Self {
        let mut v = Self {
            rate,
            bands: [Band::default(); BANDS],
            carriers: [Warped::default(); BANDS],
            modulators: [Warped::default(); BANDS],
            gains: [0.0; BANDS],
            formant: f32::NAN,
            stereo: f32::NAN,
            own: 0.0,
            other: 0.0,
            follow: 1.0 - libm::expf(-1.0 / (FOLLOW * rate)),
        };
        for b in 0..BANDS {
            v.carriers[b] = Warped::new(centre(b), Q, rate);
            v.gains[b] = GAIN * libm::powf(centre(b) / 1000.0, TILT);
        }
        v
    }

    pub fn clear(&mut self) {
        self.bands = [Band::default(); BANDS];
    }

    fn settle(&mut self, formant: f32, stereo: f32) {
        if formant != self.formant {
            self.formant = formant;
            let s = shift(formant);
            for b in 0..BANDS {
                self.modulators[b] = Warped::new(centre(b) / s, Q_MODULATOR, self.rate);
            }
        }
        if stereo != self.stereo {
            self.stereo = stereo;
            let angle = core::f32::consts::FRAC_PI_4 * (1.0 - stereo.clamp(0.0, 1.0));
            self.own = libm::cosf(angle);
            self.other = libm::sinf(angle);
        }
    }

    /// A sample of the left (modulator) and right (carrier) sides, giving both sides out.
    pub fn next(&mut self, left: f32, right: f32, formant: f32, stereo: f32, mix: f32) -> (f32, f32) {
        self.settle(formant, stereo);
        let (k, km) = (1.0 / Q, 1.0 / Q_MODULATOR);
        let (mut out_left, mut out_right) = (0.0, 0.0);
        for b in 0..BANDS {
            let band = &mut self.bands[b];
            let (m, c) = (self.modulators[b], self.carriers[b]);
            let mut x = left;
            for svf in &mut band.modulator {
                x = km * svf.tick_with(x, m.a1, m.a2, m.a3).0;
            }
            band.level += self.follow * (x.abs() - band.level);
            let mut y = right;
            for svf in &mut band.carrier {
                y = k * svf.tick_with(y, c.a1, c.a2, c.a3).0;
            }
            let y = y * band.level * self.gains[b];
            if b % 2 == 1 {
                out_right += self.own * y;
                out_left += self.other * y;
            } else {
                out_left += self.own * y;
                out_right += self.other * y;
            }
        }
        let mix = mix.clamp(0.0, 1.0);
        (left + mix * (out_left - left), right + mix * (out_right - right))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, n: usize, rate: f32) -> Vec<f32> {
        (0..n).map(|i| libm::sinf(2.0 * core::f32::consts::PI * f * i as f32 / rate)).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        libm::sqrtf(x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32)
    }

    #[test]
    fn either_side_alone_is_silent_and_one_sound_on_both_comes_out_as_its_square() {
        let rate = 48000.0;
        let x = sine(1000.0, 24000, rate);
        let run = |l: f32, r: f32| {
            let mut v = Vocoder::new(rate);
            let out: Vec<f32> = x.iter().map(|&s| v.next(l * s, r * s, 0.5, 0.0, 1.0).0).collect();
            rms(&out[12000..])
        };
        assert_eq!(run(1.0, 0.0), 0.0);
        assert_eq!(run(0.0, 1.0), 0.0);
        let (full, quarter) = (run(1.0, 1.0), run(0.25, 0.25));
        assert!((20.0 * libm::log10f(full / quarter) - 24.08).abs() < 0.3, "{full} {quarter}");
    }

    #[test]
    fn the_formant_moves_the_carrier_band_a_modulator_opens() {
        // A modulator at 1 kHz over a carrier at 1.68 kHz: heard at the top, hardly at the middle.
        let rate = 48000.0;
        let (m, c) = (sine(1000.0, 24000, rate), sine(1680.0, 24000, rate));
        let run = |formant: f32| {
            let mut v = Vocoder::new(rate);
            let out: Vec<f32> = m.iter().zip(&c).map(|(&l, &r)| v.next(l, r, formant, 0.0, 1.0).0).collect();
            rms(&out[12000..])
        };
        assert!(20.0 * libm::log10f(run(1.0) / run(0.5)) > 12.0);
    }
}
