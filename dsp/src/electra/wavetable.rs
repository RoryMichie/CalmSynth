//! Electra X's wavetable oscillator, as measured (docs/electra.md, section 5.1).
//!
//! A table is Electra's frames, one cycle each, its positions in order. The position, 0 to 1,
//! steps from frame to frame with no crossfade: frame ceil(position N) - 1 of N, the first at 0,
//! as Electra plays them (each within 0.4 dB of its frame). The frame is read band-limited from
//! the table's mipmaps at the pitch.
//!
//! Its FM is Electra's: the modulating oscillator's sound moves the phase it reads at, the
//! amount Electra's FM control squared times 26.7 radians for its sine table at full (measured
//! within 1% from 0.1 to 1: a phase modulation, its sidebands Bessel's at every depth).
//!
//! The tone, -1 to 1, 0 untouched, is a one-pole low pass at 2.67 times the pitch, so that it
//! follows the harmonics and not the hertz: below 0 the sound is faded toward the low pass,
//! (1 - |t|) x + |t| lp(x), all of it at -1; above 0 that much of the low pass is taken away,
//! x - t lp(x), a one-pole high pass at 1. Measured within 0.3 dB on a saw at C3 and C4.

use crate::oscillator::{Phase, step_of};
use crate::wavetable::Wavetable;

/// The radians of phase Electra's FM moves for a unit of the modulator at full FM: 26.67 for its
/// sine table, whose peak is 0.531.
pub const FM_RADIANS: f32 = 26.67 / 0.531;

/// Where the tone's low pass sits, in harmonics of the pitch.
pub const TONE_HARMONICS: f32 = 2.67;

/// The frame Electra plays at a position.
pub fn frame_at(position: f32, frames: usize) -> usize {
    let n = frames.max(1);
    ((position.clamp(0.0, 1.0) * n as f32).ceil() as usize).saturating_sub(1).min(n - 1)
}

/// The most unison voices one oscillator plays, as Electra's hypersaws have.
pub const MOST_VOICES: usize = 9;

/// Where each unison voice begins in its cycle, apart from the note's start: fixed, so that a
/// chord of them sounds the same each time, and chosen so that the first 2 to 9 of them, their
/// saws undetuned, sum within 0.9 dB of the power of as many apart, as Electra's do (its own
/// starts move with the key; E:/pypy/electra-work/hs1.py). Evenly spread starts cancel the low
/// harmonics and leave a hypersaw at no detune 4 to 7 dB quiet.
const VOICE_STARTS: [f64; MOST_VOICES] = [0.0, 0.774, 0.082, 0.681, 0.175, 0.821, 0.15, 0.633, 0.586];

/// One voice's oscillator.
#[derive(Clone, Debug)]
pub struct ElectraWavetable {
    rate: f64,
    phases: [Phase; MOST_VOICES],
    /// The tone's low pass: its state.
    low: f32,
    /// Whether the first voice's cycle came round on the last sample, for another to sync to.
    wrapped: bool,
}

impl ElectraWavetable {
    pub fn new(rate: f64) -> Self {
        // The voices start apart as a note's would, so that a free-running oscillator, which
        // never begins a note, does not play them all in one phase, as Electra's do not.
        let mut phases = [0; MOST_VOICES];
        for (phase, offset) in phases.iter_mut().zip(VOICE_STARTS) {
            *phase = crate::oscillator::phase_of_cycles(offset);
        }
        Self { rate, phases, low: 0.0, wrapped: false }
    }

    /// Begins a note at `start` of the cycle (0 to 1), its tone at rest.
    pub fn start(&mut self, start: f64) {
        for (phase, offset) in self.phases.iter_mut().zip(VOICE_STARTS) {
            *phase = crate::oscillator::phase_of_cycles(start + offset);
        }
        self.low = 0.0;
    }

    /// Whether its cycle came round on the last sample.
    pub fn wrapped(&self) -> bool {
        self.wrapped
    }

    /// Hard sync: each voice's cycle begins again, as Electra's sync does when the oscillator
    /// before comes round.
    pub fn sync(&mut self) {
        for (phase, offset) in self.phases.iter_mut().zip(VOICE_STARTS) {
            *phase = crate::oscillator::phase_of_cycles(offset);
        }
    }

    /// The next sample at `hertz`, `position` 0 to 1, and `tone` -1 to 1.
    pub fn next(&mut self, table: &Wavetable, hertz: f64, position: f32, tone: f32) -> f32 {
        self.next_voices(table, hertz, position, tone, 1, 0.0, 0.0)
    }

    /// The next sample of `voices` unison voices, spread evenly over `detune` cents either side
    /// of `hertz`, together as loud as one voice's power times the square root of their number;
    /// each read `shift` cycles on from where it is, as Electra's FM moves its phase.
    #[allow(clippy::too_many_arguments)]
    pub fn next_voices(
        &mut self,
        table: &Wavetable,
        hertz: f64,
        position: f32,
        tone: f32,
        voices: usize,
        detune: f32,
        shift: f32,
    ) -> f32 {
        let maps = table.mipmaps();
        let frame = frame_at(position, maps.frames());
        // Played below nothing it runs backwards, as fast; what is not a number is nothing.
        let hertz = if hertz.is_finite() { hertz.clamp(-0.5 * self.rate, 0.5 * self.rate) } else { 0.0 };
        let speed = hertz.abs();
        let voices = voices.clamp(1, MOST_VOICES);
        let mut x = 0.0;
        for k in 0..voices {
            let spread = if voices > 1 { 2.0 * k as f64 / (voices - 1) as f64 - 1.0 } else { 0.0 };
            let hz = hertz * (f64::from(detune) * spread / 1200.0).exp2();
            let harmonics = if hz != 0.0 { (0.5 * self.rate / hz.abs()) as usize } else { usize::MAX };
            let level = maps.level_for(harmonics.max(1));
            let at = if shift != 0.0 && shift.is_finite() {
                self.phases[k].wrapping_add(crate::oscillator::offset_of(shift))
            } else {
                self.phases[k]
            };
            x += maps.read(frame, frame, 0.0, level, at);
            let was = self.phases[k];
            self.phases[k] = was.wrapping_add(step_of(hz / self.rate));
            if k == 0 {
                self.wrapped = if hz >= 0.0 { self.phases[0] < was } else { self.phases[0] > was };
            }
        }
        if voices > 1 {
            x /= (voices as f32).sqrt();
        }
        // The one-pole low pass, by the bilinear transform with its corner prewarped.
        let corner = (TONE_HARMONICS as f64 * speed).clamp(1.0, 0.49 * self.rate);
        tone_of(&mut self.low, x, corner, self.rate, tone)
    }
}

/// Electra's tone on `x`, its low pass's state in `low`, the low pass at `corner` hertz.
pub fn tone_of(low: &mut f32, x: f32, corner: f64, rate: f64, tone: f32) -> f32 {
    let g = (std::f64::consts::PI * corner / rate).tan() as f32;
    let a = g / (1.0 + g);
    let v = (x - *low) * a;
    let lp = v + *low;
    *low = lp + v;
    let t = tone.clamp(-1.0, 1.0);
    if t < 0.0 { (1.0 + t) * x - t * lp } else { x - t * lp }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_position_steps_through_the_frames_as_electras_does() {
        // Measured on WT Waves 1, 16 frames: 0.0625 the first, 0.078 the second, 0.97 the last.
        assert_eq!(frame_at(0.0, 16), 0);
        assert_eq!(frame_at(0.0625, 16), 0);
        assert_eq!(frame_at(0.078, 16), 1);
        assert_eq!(frame_at(0.25, 16), 3);
        assert_eq!(frame_at(0.9, 16), 14);
        assert_eq!(frame_at(0.97, 16), 15);
        assert_eq!(frame_at(1.0, 16), 15);
        assert_eq!(frame_at(0.25, 64), 15);
    }

    /// A saw's harmonics played at `hertz` through the tone, each harmonic's level in dB
    /// against the untouched saw's.
    fn tone_gains(tone: f32, hertz: f64) -> Vec<f32> {
        let rate = 48_000.0;
        let saw: Vec<f32> = (0..2048).map(|n| 1.0 - 2.0 * n as f32 / 2048.0).collect();
        let table = Wavetable::from_frames(&[saw]);
        let play = |t: f32| {
            let mut o = ElectraWavetable::new(rate);
            o.start(0.0);
            let n = (rate * 2.0) as usize;
            let x: Vec<f32> = (0..n).map(|_| o.next(&table, hertz, 0.0, t)).collect();
            x[n / 2..].to_vec()
        };
        let (a, b) = (play(0.0), play(tone));
        (1..=8)
            .map(|k| {
                let level = |x: &[f32]| {
                    let w = std::f64::consts::TAU * hertz * k as f64 / rate;
                    let (s, c) = x.iter().enumerate().fold((0.0, 0.0), |(s, c), (i, &v)| {
                        (s + v as f64 * (w * i as f64).sin(), c + v as f64 * (w * i as f64).cos())
                    });
                    (s * s + c * c).sqrt()
                };
                (20.0 * (level(&b) / level(&a)).log10()) as f32
            })
            .collect()
    }

    #[test]
    fn the_tone_tilts_by_harmonics_as_electras_does() {
        // Measured at tone -100: -0.6, -2.0, -3.6, -5.2 dB on harmonics 1 to 4; at +100, -9.1,
        // -4.5, -2.6, -1.7; at -50 the top half as loud.
        for hertz in [130.81, 261.63] {
            let dark = tone_gains(-1.0, hertz);
            for (got, want) in dark.iter().zip([-0.6, -2.0, -3.6, -5.2]) {
                assert!((got - want).abs() < 0.5, "{hertz} Hz dark: {dark:?}");
            }
            let bright = tone_gains(1.0, hertz);
            for (got, want) in bright.iter().zip([-9.1, -4.5, -2.6, -1.7]) {
                assert!((got - want).abs() < 0.5, "{hertz} Hz bright: {bright:?}");
            }
            let half = tone_gains(-0.5, hertz);
            assert!((half[7] + 5.2).abs() < 0.8, "{half:?}");
        }
    }
}
