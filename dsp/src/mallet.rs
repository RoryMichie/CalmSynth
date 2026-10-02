//! A mallet's blow: a short pulse of force, as long as the mallet and what it strikes are in
//! touch.
//!
//! The pulse is a raised cosine, the hump 0.5 - 0.5 cos(2 pi t / T) over a contact of T. Its
//! spectrum is level up to about half of 1 / T, 6 dB down at 1 / T, and nothing at 2 / T, so the
//! contact is what a mallet's hardness is to the ear, and 1 / T in hertz is the number a player
//! sets: felt on a low string is in touch for 4 ms, 250 Hz; a hard stick on a bar for 0.2 ms,
//! 5 kHz. The blow carries the same push however hard the mallet, its area, and so is taller as
//! it is shorter: full scale at [`REFERENCE`] hertz. What it strikes then rings as loud below
//! whatever the hardness, and brighter as the mallet hardens (calmsynth_dsp::modal, a pulse
//! rings a mode by its area).
//!
//! A share of noise may be mixed into the pulse, under the same hump: the rasp of felt and the
//! click of wood, which reaches far above where the pulse itself has anything, and makes no two
//! blows alike.

use crate::oscillator::{Phase, offset_of, sin_of_phase};

/// The hardness, in hertz, at which a blow of amplitude 1 peaks at full scale.
pub const REFERENCE: f32 = 1000.0;

/// A quarter of a cycle, as a phase.
const QUARTER: Phase = 1 << 62;

/// How long a blow of `hardness` hertz is in touch, in samples at `rate`: the rate over the
/// hardness, never under two samples nor over half a second.
pub fn contact(hardness: f32, rate: f32) -> f32 {
    let hardness = if hardness.is_finite() { hardness } else { REFERENCE };
    (rate / hardness.max(2.0)).clamp(2.0, 0.5 * rate)
}

/// How tall a blow of `hardness` hertz is, for an amplitude of 1: its area is the same whatever
/// the hardness, so it is as tall as it is hard, and full scale at [`REFERENCE`].
pub fn height(hardness: f32, rate: f32) -> f32 {
    (rate / contact(hardness, rate)) / REFERENCE
}

/// One blow as it is given out, a sample at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blow {
    /// Samples given so far.
    given: u32,
    /// How long it is in touch, in samples.
    length: f32,
    peak: f32,
    /// The share of it that is noise, from 0 to 1.
    noise: f32,
    going: bool,
}

impl Blow {
    /// Begins a blow in touch for `length` samples, `peak` tall, with a share of `noise`. One
    /// already going is given up for it.
    pub fn begin(&mut self, length: f32, peak: f32, noise: f32) {
        let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
        *self = Self {
            given: 0,
            length: finite(length, 2.0).max(2.0),
            peak: finite(peak, 0.0),
            noise: finite(noise, 0.0).clamp(0.0, 1.0),
            going: true,
        };
    }

    /// Whether it has more to give.
    pub fn going(&self) -> bool {
        self.going
    }

    /// How many samples it is in touch for.
    pub fn length(&self) -> f32 {
        self.length
    }

    /// The blow's next sample; nothing once it is over. `draw` is a number from -1 to 1, a
    /// new one for each sample, used where the blow has noise in it.
    #[inline]
    pub fn next(&mut self, draw: f32) -> f32 {
        if !self.going {
            return 0.0;
        }
        // Read at the middle of the sample, so that the hump is the same either way round.
        let along = (self.given as f32 + 0.5) / self.length;
        self.given += 1;
        if (self.given as f32 + 0.5) >= self.length {
            self.going = false;
        }
        let hump = 0.5 - 0.5 * sin_of_phase(offset_of(along).wrapping_add(QUARTER));
        // Noise as loud as the pulse it takes the place of: even from -1 to 1 has a root mean
        // square of 1 over the square root of 3.
        let noise = self.noise * (3.0f32.sqrt() * draw);
        self.peak * hump * ((1.0 - self.noise) + noise)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn blow(hardness: f32) -> Vec<f32> {
        let mut blow = Blow::default();
        blow.begin(contact(hardness, RATE), height(hardness, RATE), 0.0);
        let mut out = Vec::new();
        while blow.going() {
            out.push(blow.next(0.0));
        }
        assert_eq!(blow.next(0.0), 0.0);
        out
    }

    #[test]
    fn a_blow_lasts_its_contact_and_peaks_at_full_scale_at_the_reference() {
        let reference = blow(1000.0);
        assert_eq!(reference.len(), 48);
        let peak = reference.iter().fold(0.0f32, |m, s| m.max(*s));
        assert!((peak - 1.0).abs() < 0.01, "{peak}");
        assert!(reference.iter().all(|&s| s >= 0.0));
        // The same from either end.
        for (a, b) in reference.iter().zip(reference.iter().rev()) {
            assert!((a - b).abs() < 1e-5);
        }
    }

    #[test]
    fn a_blow_has_the_same_area_however_hard() {
        let area = |hardness: f32| blow(hardness).iter().sum::<f32>() / RATE;
        let reference = area(1000.0);
        assert!((reference - 0.0005).abs() < 1e-5, "{reference}");
        for hardness in [100.0, 250.0, 3000.0, 8000.0] {
            let area = area(hardness);
            assert!((area / reference - 1.0).abs() < 0.05, "{hardness} Hz: {area}");
        }
    }

    /// 6 dB down at its hardness beside far below it, and next to nothing at twice it.
    #[test]
    fn a_blow_is_half_as_strong_at_its_hardness_and_gone_at_twice_it() {
        let pulse = blow(500.0);
        let at = |hertz: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (n, &sample) in pulse.iter().enumerate() {
                let w = std::f64::consts::TAU * hertz * (n as f64 + 0.5) / f64::from(RATE);
                re += f64::from(sample) * w.cos();
                im += f64::from(sample) * w.sin();
            }
            (re * re + im * im).sqrt()
        };
        let below = at(10.0);
        assert!((at(500.0) / below - 0.5).abs() < 0.01, "{}", at(500.0) / below);
        assert!(at(1000.0) / below < 0.01, "{}", at(1000.0) / below);
    }

    #[test]
    fn noise_takes_the_pulses_place_under_the_same_hump() {
        let mut clean = Blow::default();
        let mut noisy = Blow::default();
        clean.begin(96.0, 1.0, 0.0);
        noisy.begin(96.0, 1.0, 1.0);
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let (mut clean_power, mut noisy_power) = (0.0f64, 0.0f64);
        while clean.going() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let draw = ((seed >> 11) as f64 / (1u64 << 52) as f64 - 1.0) as f32;
            let (a, b) = (clean.next(draw), noisy.next(draw));
            clean_power += f64::from(a * a);
            noisy_power += f64::from(b * b);
        }
        let ratio = noisy_power / clean_power;
        assert!((0.5..2.0).contains(&ratio), "{ratio}");
    }

    #[test]
    fn a_blow_is_held_to_what_can_be_played() {
        assert_eq!(contact(1e9, RATE), 2.0);
        assert_eq!(contact(0.0, RATE), 24_000.0);
        assert_eq!(contact(f32::NAN, RATE), 48.0);
        let mut blow = Blow::default();
        blow.begin(f32::NAN, f32::INFINITY, f32::NAN);
        assert!(blow.next(0.3).is_finite());
    }
}
