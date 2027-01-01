//! The tube amp (Electra X): Electra X's Tube Amp as its insert and master effects have it. The
//! arithmetic is calmsynth_dsp::electra::tube, which says what was measured; here are the module's
//! ports.
//!
//! Tested in dsp/src/electra/tube.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::tube::Tube;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's tube amp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraTubeModule {
    pub drive: f32,
    pub gain: f32,
    pub mix: f32,
}

impl ElectraTubeModule {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const GAIN: usize = 2;
    pub const MIX: usize = 3;
}

impl Default for ElectraTubeModule {
    fn default() -> Self {
        Self { drive: 0.5, gain: 0.5, mix: 1.0 }
    }
}

struct TubeVoice {
    sides: [Tube; 2],
}

impl ModuleSpec for ElectraTubeModule {
    fn name(&self) -> &'static str {
        "tube amp (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("drive", self.drive, Combines::Adds).range(0.0, 1.0),
            Input::parameter("gain", self.gain, Combines::Adds).range(0.0, 1.0),
            Input::parameter("mix", self.mix, Combines::Adds).range(0.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<TubeVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || TubeVoice { sides: [Tube::new(rate); 2] })
    }
}

impl Voice for TubeVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type T = ElectraTubeModule;
        let [in_left, in_right] = inputs.stereo(T::AUDIO);
        let (drive, gain, mix) = (inputs.mono(T::DRIVE), inputs.mono(T::GAIN), inputs.mono(T::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            left[at] = self.sides[0].next(in_left[at], drive[at], gain[at], mix[at]);
            right[at] = self.sides[1].next(in_right[at], drive[at], gain[at], mix[at]);
        }
    }

    fn ended(&mut self) {
        self.sides.iter_mut().for_each(Tube::clear);
    }
}
