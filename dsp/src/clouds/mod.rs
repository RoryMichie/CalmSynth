//! Nimbus: Surge XT's wrapping of Mutable Instruments' Clouds, Emilie Gillet's texture
//! synthesizer, ported from Surge's sst-effects NimbusImpl.h (GPL-3.0-or-later) and from Clouds'
//! own code (MIT), as Surge builds it, with stmlib's pieces (MIT; CREDITS.md). Rory, 5 October
//! 2026.
//!
//! Clouds runs at 32 kHz in blocks of 8 frames of 16-bit stereo, as on the module: the sound is
//! taken to 32 kHz by a Lanczos resampler of four lobes, as Surge's is, made 16-bit, run through
//! Clouds, and brought back to the engine's rate by another. Clouds records what comes in, at 16
//! bits and 32 kHz, or 8-bit mu-law at 16 kHz in its low qualities, in stereo or mono, and plays
//! it back in one of four modes: as grains, stretched by WSOLA, as a looping delay, or through a
//! phase vocoder; then through its diffuser, pitch shifter, filters, and reverb, with its
//! feedback.
//!
//! Everything is worked out a sample of the engine's rate at a time, each block of Clouds' run as
//! its eighth frame comes in, so it is the same whatever the host's blocks. The way back waits for
//! 24 frames of Clouds' before it begins, which keeps it ahead of what it reads: 0.75 ms late at
//! most, not declared, as Surge declares none. Clouds' random numbers are this instance's own
//! stream, seeded, where stmlib's is one for the program.

mod buffer;
mod fx;
mod granular;
mod looping;
mod processor;
mod pvoc;
mod util;
mod wsola;

use processor::Processor;
use util::Lanczos;

/// Clouds' memory: its large and small blocks, in bytes, as Surge gives them.
const LARGE: usize = 118_784;
const SMALL: usize = 65_536 - 128;
/// The most frames Clouds processes at once.
const MAX_BLOCK: usize = 32;
/// The frames Surge gives Clouds at once.
const BLOCK: usize = 8;
/// Clouds' rate.
const CLOUDS_RATE: f64 = 32_000.0;
/// Frames of Clouds' the way back waits for before it reads.
const CUSHION: f64 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct FloatFrame {
    pub l: f32,
    pub r: f32,
}

/// Clouds' playback modes, in Surge's order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Granularizer.
    #[default]
    Granular,
    /// Pitch shifter and time stretcher, by WSOLA.
    Stretch,
    LoopingDelay,
    /// Spectral madness.
    Spectral,
}

/// What Clouds is set to, as its parameters struct.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Parameters {
    pub position: f32,
    pub size: f32,
    pub pitch: f32,
    pub density: f32,
    pub texture: f32,
    pub dry_wet: f32,
    pub stereo_spread: f32,
    pub feedback: f32,
    pub reverb: f32,
    pub freeze: bool,
    pub trigger: bool,
    pub gate: bool,
    pub granular: Granular,
    pub spectral: Spectral,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Granular {
    pub overlap: f32,
    pub window_shape: f32,
    pub use_deterministic_seed: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Spectral {
    pub quantization: f32,
    pub refresh_rate: f32,
    pub phase_randomization: f32,
    pub warp: f32,
}

/// What Nimbus is set to: Surge's controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub mode: Mode,
    /// 0 to 3: 32 kHz 16-bit stereo, mono; 16 kHz 8-bit stereo, mono.
    pub quality: u32,
    /// Each 0 to 1.
    pub position: f32,
    pub size: f32,
    /// In semitones, from -48 to 48.
    pub pitch: f32,
    /// Each -1 to 1, Surge's, Clouds' 0 to 1.
    pub density: f32,
    pub texture: f32,
    /// Each 0 to 1.
    pub spread: f32,
    pub feedback: f32,
    pub reverb: f32,
    pub freeze: bool,
    /// Open, a gate: a trigger to Clouds as it opens, for one block. Clouds' own trigger input,
    /// which Surge's effect leaves unconnected: a grain in the granularizer, the window begun
    /// again in the stretcher, a tapped loop length in the looping delay.
    pub trigger: bool,
}

/// Nimbus, stereo, at the engine's rate.
pub struct Nimbus {
    processor: Box<Processor>,
    to_clouds: Lanczos,
    from_clouds: Lanczos,
    block: [[i16; 2]; BLOCK],
    filled: usize,
    started: bool,
    trigger_open: bool,
    trigger_due: bool,
}

/// A sample as Surge gives it to Clouds: held to plus or minus 1, in 16 bits.
fn short(x: f32) -> i16 {
    let x = if x.is_finite() { x } else { 0.0 };
    (x.clamp(-1.0, 1.0) * 32767.0) as i16
}

impl Nimbus {
    /// A silent one at `rate`, its random numbers seeded by `seed`.
    pub fn new(rate: f64, seed: u32) -> Self {
        Self {
            processor: Box::new(Processor::new(seed)),
            to_clouds: Lanczos::new(rate, CLOUDS_RATE),
            from_clouds: Lanczos::new(CLOUDS_RATE, rate),
            block: [[0; 2]; BLOCK],
            filled: 0,
            started: false,
            trigger_open: false,
            trigger_due: false,
        }
    }

    /// Bytes one allocates.
    pub const fn memory() -> usize {
        size_of::<Processor>() + Processor::memory() + 2 * Lanczos::MEMORY
    }

    fn run_block(&mut self, s: &Settings) {
        let p = &mut self.processor;
        p.mode = s.mode;
        p.set_quality(s.quality.min(3));
        let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
        let unit = |x: f32| finite(x).clamp(0.0, 1.0);
        let parameters = &mut p.parameters;
        parameters.position = unit(s.position);
        parameters.size = unit(s.size);
        parameters.density = unit((finite(s.density) + 1.0) * 0.5);
        parameters.texture = unit((finite(s.texture) + 1.0) * 0.5);
        parameters.pitch = finite(s.pitch).clamp(-48.0, 48.0);
        parameters.stereo_spread = unit(s.spread);
        parameters.feedback = unit(s.feedback);
        parameters.freeze = s.freeze;
        parameters.reverb = unit(s.reverb);
        // Surge's: a little short of all wet, as Clouds reads past its crossfade's end at 1.
        parameters.dry_wet = 0.99999;
        parameters.trigger = std::mem::take(&mut self.trigger_due);
        parameters.gate = parameters.freeze;
        p.prepare();
        let mut output = [[0i16; 2]; BLOCK];
        let input = self.block;
        p.process(&input, &mut output);
        for frame in output {
            self.from_clouds.push(f32::from(frame[0]) / 32767.0, f32::from(frame[1]) / 32767.0);
        }
    }

    /// One sample of Nimbus alone, left and right, of one sample of sound.
    pub fn next(&mut self, x: [f32; 2], settings: &Settings) -> [f32; 2] {
        if settings.trigger && !self.trigger_open {
            self.trigger_due = true;
        }
        self.trigger_open = settings.trigger;
        self.to_clouds.push(x[0], x[1]);
        while let Some((l, r)) = self.to_clouds.next() {
            self.block[self.filled] = [short(l), short(r)];
            self.filled += 1;
            if self.filled == BLOCK {
                self.filled = 0;
                self.run_block(settings);
            }
        }
        if !self.started && self.from_clouds.behind() >= CUSHION {
            self.started = true;
        }
        if !self.started {
            return [0.0; 2];
        }
        match self.from_clouds.next() {
            Some((l, r)) => [l, r],
            None => [0.0; 2],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(mode: Mode) -> Settings {
        Settings {
            mode,
            quality: 0,
            // The newest of the recording: further back, at the start, the grains read the
            // silence recorded before the sound, and the longer recordings of mono and 8 bits
            // reach further back.
            position: 0.0,
            size: 0.5,
            pitch: 0.0,
            density: 0.3,
            texture: 0.2,
            spread: 0.5,
            feedback: 0.2,
            reverb: 0.3,
            freeze: false,
            trigger: false,
        }
    }

    /// Half a second of a sine at 220 Hz, then a second and a half of silence, through Nimbus
    /// at 48 kHz.
    fn played(s: Settings) -> Vec<[f32; 2]> {
        let mut nimbus = Nimbus::new(48_000.0, 5);
        (0..96_000)
            .map(|n| {
                let x =
                    if n < 24_000 { 0.5 * (std::f32::consts::TAU * 220.0 * n as f32 / 48_000.0).sin() } else { 0.0 };
                nimbus.next([x, x], &s)
            })
            .collect()
    }

    fn rms(frames: &[[f32; 2]]) -> f64 {
        (frames.iter().map(|f| f64::from(f[0]).powi(2)).sum::<f64>() / frames.len() as f64).sqrt()
    }

    #[test]
    fn every_mode_and_quality_makes_sound_and_stays_finite() {
        for mode in [Mode::Granular, Mode::Stretch, Mode::LoopingDelay, Mode::Spectral] {
            for quality in 0..4 {
                let out = played(Settings { quality, ..settings(mode) });
                assert!(out.iter().all(|f| f[0].is_finite() && f[1].is_finite()), "{mode:?} {quality}");
                assert!(out.iter().all(|f| f[0].abs() <= 1.0 && f[1].abs() <= 1.0), "{mode:?} {quality}");
                let heard = rms(&out[4_800..30_000]);
                assert!(heard > 1e-3, "{mode:?} quality {quality}: {heard}");
            }
        }
    }

    #[test]
    fn frozen_the_granularizer_plays_on_over_what_it_held() {
        // Frozen after the sine: grains of it go on through the silence.
        let mut nimbus = Nimbus::new(48_000.0, 9);
        let s = Settings { density: 0.6, feedback: 0.0, reverb: 0.0, ..settings(Mode::Granular) };
        let out: Vec<[f32; 2]> = (0..96_000)
            .map(|n| {
                let x =
                    if n < 24_000 { 0.5 * (std::f32::consts::TAU * 220.0 * n as f32 / 48_000.0).sin() } else { 0.0 };
                nimbus.next([x, x], &Settings { freeze: n >= 20_000, ..s })
            })
            .collect();
        assert!(rms(&out[72_000..]) > 1e-3, "{}", rms(&out[72_000..]));
        // Not frozen, it falls silent once the sound has gone by.
        let open = played(Settings { density: 0.6, feedback: 0.0, reverb: 0.0, size: 0.2, ..settings(Mode::Granular) });
        assert!(rms(&open[84_000..]) < 1e-3, "{}", rms(&open[84_000..]));
    }

    #[test]
    fn the_same_seed_plays_the_same() {
        let s = settings(Mode::Granular);
        assert_eq!(played(s), played(s));
    }
}
