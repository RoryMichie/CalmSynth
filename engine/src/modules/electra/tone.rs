//! The tone (Electra X): Electra X's oscillator tone as an effect, for what plays a sample, whose
//! oscillator has no tone of its own: a one-pole low pass at 2.67 times the pitch, faded in below
//! 0 and taken away above it, as calmsynth_dsp::electra::wavetable measures it. Electra's sample
//! oscillator has the same tone as its wavetables (measured on a sample at C3, tone 0 to 100).
//!
//! Tested in dsp/src/electra/wavetable.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::wavetable::{TONE_HARMONICS, tone_of};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Electra X's tone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraTone {
    /// Semitones from the note, at rest, of the pitch it follows.
    pub pitch: f32,
    pub tracking: f64,
    pub tone: f32,
}

impl ElectraTone {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const TONE: usize = 4;
}

impl Default for ElectraTone {
    fn default() -> Self {
        Self { pitch: 0.0, tracking: 1.0, tone: 0.0 }
    }
}

struct ToneVoice {
    rate: f64,
    low: [f32; 2],
}

impl ModuleSpec for ElectraTone {
    fn name(&self) -> &'static str {
        "tone (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting { category: "", name: "key tracking", value: SettingValue::Number { value: self.tracking, unit: "" } }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("tone", self.tone, Combines::Adds).range(-1.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ToneVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ToneVoice { rate: config.sample_rate, low: [0.0; 2] })
    }
}

impl Voice for ToneVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type T = ElectraTone;
        let [in_left, in_right] = inputs.stereo(T::AUDIO);
        let pitch = inputs.stereo(T::PITCH)[0];
        let tone = inputs.mono(T::TONE);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let hertz = f64::from(pitch[at]);
            let hertz = if hertz.is_finite() { hertz.abs() } else { 0.0 };
            let corner = (f64::from(TONE_HARMONICS) * hertz).clamp(1.0, 0.49 * self.rate);
            left[at] = tone_of(&mut self.low[0], in_left[at], corner, self.rate, tone[at]);
            right[at] = tone_of(&mut self.low[1], in_right[at], corner, self.rate, tone[at]);
        }
    }
}
