//! The noise (Electra X): Electra X's noise oscillator, white noise coloured by a filter that
//! follows the pitch, each colour as loud as the white whatever the pitch. The arithmetic is
//! calmsynth_dsp::electra::noise, which says what was measured; here are the module's ports.
//!
//! Its colours are Electra's noises as fitted: white, pink, brown, low (a two-pole low pass at
//! its times the pitch), band (a band pass there of its Q), held (held at its times the pitch,
//! then low passed at its low), soft (a one-pole low pass at its times the pitch), and square (a
//! square at the pitch whose cycles' lengths wander by its shape, Electra's Bandlimited), and
//! resonant (a two-pole low pass at its times the pitch, of its shape's Q). The import picks each of Electra's fourteen noises' colour
//! and level.
//!
//! Its sync output is 1 on each sample the oscillator after it is to begin its cycle again on,
//! for Electra's sync of a wave to a noise: where a noise of its own, a curve through a value each
//! half cycle of the pitch, crosses zero rising (calmsynth_dsp::electra::noise::SyncNoise).
//!
//! Tested in dsp/src/electra/noise.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::noise::{Colour, ElectraNoise, SyncNoise};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const COLOURS: &[&str] = &["white", "pink", "brown", "low", "band", "held", "soft", "square", "resonant"];

/// Electra X's noise oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraNoiseModule {
    pub colour: usize,
    /// The colour's filter, in times the pitch: the low pass's corner, the band's centre, or the
    /// hold's speed.
    pub times: f64,
    /// The band's or the resonant low pass's Q, the held noise's low pass in times the pitch, or
    /// the square's jitter.
    pub shape: f64,
    /// Semitones from the note, at rest.
    pub pitch: f32,
    pub tracking: f64,
    pub tone: f32,
}

impl ElectraNoiseModule {
    pub const PITCH: usize = 0;
    pub const TONE: usize = 3;
}

impl Default for ElectraNoiseModule {
    fn default() -> Self {
        // Low, so that a new one follows its pitch, as most of Electra's noises do.
        Self { colour: 3, times: 4.0, shape: 1.0, pitch: 0.0, tracking: 1.0, tone: 0.0 }
    }
}

impl ElectraNoiseModule {
    fn colour(&self) -> Colour {
        let (times, shape) = (self.times as f32, self.shape as f32);
        match self.colour {
            1 => Colour::Pink,
            2 => Colour::Brown,
            3 => Colour::Low(times),
            4 => Colour::Band(times, shape),
            5 => Colour::Held(times, shape),
            6 => Colour::Soft(times),
            7 => Colour::Square(shape),
            8 => Colour::Resonant(times, shape),
            _ => Colour::White,
        }
    }
}

struct NoiseVoice {
    noise: ElectraNoise,
    colour: Colour,
    sync: SyncNoise,
}

impl ModuleSpec for ElectraNoiseModule {
    fn name(&self) -> &'static str {
        "noise (Electra X)"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "colour", value: SettingValue::Choice { chosen: self.colour, options: COLOURS } },
            Setting { category: "", name: "times", value: SettingValue::Number { value: self.times, unit: "" } },
            Setting { category: "", name: "shape", value: SettingValue::Number { value: self.shape, unit: "" } },
            Setting { category: "", name: "key tracking", value: SettingValue::Number { value: self.tracking, unit: "" } },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        match self.colour {
            0..=2 => vec!["times", "shape"],
            3 | 6 => vec!["shape"],
            7 => vec!["times"],
            _ => Vec::new(),
        }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "colour" => changed.colour = change.choice(COLOURS)?,
            "times" => changed.times = change.number()?.clamp(0.01, 100.0),
            "shape" => changed.shape = change.number()?.clamp(0.01, 100.0),
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("tone", self.tone, Combines::Adds).range(-1.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio"), Output::mono("sync", 0.0, 1.0)]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<NoiseVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut own = 0;
        Each::build(numbering.count, || {
            // Each noise module its own: two in a patch, each its voice's seed alone, played the
            // same noise and summed 3 dB louder than Electra's two.
            let seed = (numbering.seed(own) as u32 + 1) ^ numbering.module.wrapping_mul(0x9E37_79B9);
            own += 1;
            NoiseVoice {
                noise: ElectraNoise::new(config.sample_rate, seed),
                colour: self.colour(),
                sync: SyncNoise::new(config.sample_rate, seed.rotate_left(16) ^ 0x5bd1_e995),
            }
        })
    }
}

impl Voice for NoiseVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type N = ElectraNoiseModule;
        let pitch = inputs.stereo(N::PITCH)[0];
        let tone = inputs.mono(N::TONE);
        let length = tone.len();
        // In runs, so that the sync each sample comes round on is kept on the stack.
        let mut from = 0;
        while from < length {
            let to = (from + 64).min(length);
            let mut came = [0.0f32; 64];
            {
                let [left, right] = outputs.stereo(0);
                for at in from..to {
                    let x = self.noise.next(self.colour, f64::from(pitch[at]), tone[at]);
                    left[at] = x;
                    right[at] = x;
                    came[at - from] = if self.sync.next(f64::from(pitch[at])) { 1.0 } else { 0.0 };
                }
            }
            outputs.mono(1)[from..to].copy_from_slice(&came[..to - from]);
            from = to;
        }
    }
}
