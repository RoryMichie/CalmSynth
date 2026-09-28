//! The wavetable oscillator.

use std::sync::Arc;

use calmsynth_dsp::fft::{Complex, RealInverse};
use calmsynth_dsp::oscillator::{Phase, offset_of, step_of};
use calmsynth_dsp::pitch;
use calmsynth_dsp::wavetable::{BINS, FRAME, FRAME_BITS, MOST_HARMONICS, Wave, Wavetable};

use super::same;
use crate::module::{
    Combines, EngineConfig, Input, Inputs, Module, ModuleSpec, Output, Outputs, Voices, Voicing,
};

/// An oscillator that plays a wavetable, for sound and for modulating alike. Its output swings
/// from -1 to 1 as far as the table does.
///
/// Its parameters are its pitch, in semitones, and its phase, in cycles, as the
/// [`Oscillator`](super::Oscillator)'s are, with two channels each; and the frame, where in the
/// table it plays, from 0 at the first frame to 1 at the last, with one.
///
/// It plays each voice from a wave it builds for that voice, as Vital does: the table's spectrum
/// where the frame is, between two frames bin by bin in a straight line, with the harmonics that
/// would pass half the sample rate at the voice's pitch left out, made into one cycle by the
/// inverse Fourier transform. The wave is built at the note's first sample, and again every 7 ms,
/// counted in samples from the note's start and staggered by the voice's number, from the pitch
/// and frame at that sample, so that when it is built does not depend on how the host cuts its
/// blocks and the voices of a chord do not all build at once; and over the 7 ms after, the voice
/// fades from the wave before to the new one. Where neither the frame nor the number of harmonics has changed,
/// the wave would be the same, and it is not built again.
#[derive(Clone, Debug)]
pub struct WavetableOscillator {
    pub table: Arc<Wavetable>,
    /// Where the pitch rests, in semitones: from the note played with a key tracking of 1, and
    /// from 440 Hz with one of 0.
    pub pitch: f32,
    /// How far the pitch follows the keyboard, from 0 to 1.
    pub tracking: f64,
    /// Whether the wave carries on from where it was when a note begins. Otherwise it goes back
    /// to its start.
    pub free: bool,
    /// Where the frame rests, from 0 to 1.
    pub frame: f32,
}

impl WavetableOscillator {
    /// The pitch.
    pub const PITCH: usize = 0;
    /// The phase.
    pub const PHASE: usize = 1;
    /// Where in the table it plays.
    pub const FRAME: usize = 2;

    /// How long a wave is played before the next is built, and how long the fade to it takes.
    const REBUILT_EVERY_SECONDS: f64 = 0.007;

    /// A wavetable at a multiple of the note's frequency, which starts its wave with the note and
    /// rests at its first frame.
    pub fn ratio(table: Arc<Wavetable>, ratio: f64) -> Self {
        Self {
            table,
            pitch: pitch::semitones_between(1.0, ratio) as f32,
            tracking: 1.0,
            free: false,
            frame: 0.0,
        }
    }

    /// A wavetable at a fixed frequency, which notes do not disturb.
    pub fn hertz(table: Arc<Wavetable>, frequency: f64) -> Self {
        Self {
            table,
            pitch: pitch::semitones_between(440.0, frequency) as f32,
            tracking: 0.0,
            free: true,
            frame: 0.0,
        }
    }

    fn every(config: &EngineConfig) -> u32 {
        ((Self::REBUILT_EVERY_SECONDS * config.sample_rate).round() as u32).max(1)
    }
}

/// What a wave was built from: where in the table, to the bit, and how many harmonics.
type Built = (u32, usize);

struct WaveVoice {
    /// The phase of each channel.
    phases: [Phase; 2],
    /// The wave being faded to, or played, and the one before it.
    waves: [Wave; 2],
    /// Which of the two is being faded to.
    current: usize,
    built: Option<Built>,
    /// Samples until the next wave is looked at: at 0, it is looked at before the next sample.
    until: u32,
    /// Samples of the fade done; at the length of a fade or beyond, there is none.
    faded: u32,
}

struct Wavetables {
    table: Arc<Wavetable>,
    voices: Vec<WaveVoice>,
    inverse: RealInverse,
    spectrum: Box<[Complex]>,
    scratch: Box<[f32]>,
    /// One over the sample rate.
    period: f64,
    every: u32,
    free: bool,
}

impl ModuleSpec for WavetableOscillator {
    fn name(&self) -> &'static str {
        "wavetable oscillator"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            Input::stereo_parameter("phase", 0.0, Combines::Adds),
            Input::parameter("frame", self.frame, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        if self.tracking == 0.0 {
            Voicing::Global
        } else {
            Voicing::PerVoice
        }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        size_of::<Wavetables>()
            + voices * (size_of::<WaveVoice>() + 2 * Wave::MEMORY)
            + BINS * size_of::<Complex>()
            + FRAME * size_of::<f32>()
            + RealInverse::memory(FRAME_BITS)
    }

    fn build(&self, config: &EngineConfig, voices: usize) -> Box<dyn Module> {
        let every = WavetableOscillator::every(config);
        Box::new(Wavetables {
            table: Arc::clone(&self.table),
            voices: (0..voices)
                .map(|_| WaveVoice {
                    phases: [0; 2],
                    waves: [Wave::new(), Wave::new()],
                    current: 0,
                    built: None,
                    until: 0,
                    faded: every,
                })
                .collect(),
            inverse: RealInverse::new(FRAME_BITS),
            spectrum: vec![Complex::ZERO; BINS].into_boxed_slice(),
            scratch: vec![0.0; FRAME].into_boxed_slice(),
            period: 1.0 / config.sample_rate,
            every,
            free: self.free,
        })
    }
}

impl Wavetables {
    /// How far into the 7 ms a voice looks again at its wave, after its note's first: spread
    /// evenly over the voices the module has.
    fn stagger(&self, voice: usize) -> u32 {
        (voice as u64 * u64::from(self.every) / self.voices.len() as u64) as u32
    }

    /// Builds the voice's wave again if what it would be built from has changed: `position` in
    /// the table, and `fastest`, the greater of the two channels' steps in cycles a sample. The
    /// first wave a voice has since its note is played at once; any after, faded to.
    fn look_again(&mut self, voice: usize, position: f32, fastest: f64) {
        let harmonics = if fastest > 0.0 {
            (0.5 / fastest).min(MOST_HARMONICS as f64) as usize
        } else {
            MOST_HARMONICS
        };
        let position = position.clamp(0.0, 1.0);
        let built = (position.to_bits(), harmonics);
        let playing = &mut self.voices[voice];
        if playing.built == Some(built) {
            return;
        }
        playing.faded = if playing.built.is_some() {
            0
        } else {
            self.every
        };
        playing.built = Some(built);
        playing.current = 1 - playing.current;
        self.table
            .spectrum_at(position, harmonics, &mut self.spectrum);
        playing.waves[playing.current].build(&self.spectrum, &self.inverse, &mut self.scratch);
    }
}

impl Module for Wavetables {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            let pitch = inputs.stereo(WavetableOscillator::PITCH, voice);
            let phase = inputs.stereo(WavetableOscillator::PHASE, voice);
            let frame = inputs.mono(WavetableOscillator::FRAME, voice);
            let [left, right] = outputs.stereo(0, voice);
            let alike = same(pitch[0], pitch[1])
                && same(phase[0], phase[1])
                && self.voices[voice].phases[0] == self.voices[voice].phases[1];
            for n in 0..left.len() {
                let steps = [0, 1].map(|channel| f64::from(pitch[channel][n]) * self.period);
                if self.voices[voice].until == 0 {
                    let first = self.voices[voice].built.is_none();
                    let fastest = steps[0].abs().max(steps[1].abs());
                    self.look_again(voice, frame[n], fastest);
                    // After a note's first wave, each voice looks again at a different point of
                    // the 7 ms, by its number, so that a chord struck at once does not build
                    // all its waves in the same block for as long as it is held.
                    self.voices[voice].until = if first {
                        self.every - self.stagger(voice)
                    } else {
                        self.every
                    };
                }
                let every = self.every;
                let playing = &mut self.voices[voice];
                playing.until -= 1;
                let fade = (playing.faded < every).then(|| {
                    playing.faded += 1;
                    playing.faded as f32 / every as f32
                });
                let (now, before) = (
                    &playing.waves[playing.current],
                    &playing.waves[1 - playing.current],
                );
                let channels = if alike { 1 } else { 2 };
                for channel in 0..channels {
                    let at = playing.phases[channel].wrapping_add(offset_of(phase[channel][n]));
                    let sample = now.read(at);
                    let sample = match fade {
                        Some(share) => {
                            let was = before.read(at);
                            was + (sample - was) * share
                        }
                        None => sample,
                    };
                    let made = if channel == 0 {
                        &mut *left
                    } else {
                        &mut *right
                    };
                    made[n] = sample;
                    playing.phases[channel] =
                        playing.phases[channel].wrapping_add(step_of(steps[channel]));
                }
                if alike {
                    right[n] = left[n];
                    playing.phases[1] = playing.phases[0];
                }
            }
        }
    }

    fn note_on(&mut self, voice: usize, _: bool) {
        let playing = &mut self.voices[voice];
        playing.until = 0;
        if !self.free {
            playing.phases = [0; 2];
            playing.built = None;
        }
    }
}
