//! The laser (Electra X): Electra X's Laser Pu effect as its insert and master effects have it.
//! The arithmetic is calmsynth_dsp::electra::laser, which says what was measured; here are the
//! module's ports.
//!
//! Tested in dsp/src/electra/laser.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::laser::{coefficient, stages, Laser};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's laser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraLaserModule {
    pub length: f32,
    pub brightness: f32,
    pub mix: f32,
}

impl ElectraLaserModule {
    pub const AUDIO: usize = 0;
    pub const LENGTH: usize = 1;
    pub const BRIGHTNESS: usize = 2;
    pub const MIX: usize = 3;
}

impl Default for ElectraLaserModule {
    fn default() -> Self {
        Self { length: 0.5, brightness: 0.5, mix: 1.0 }
    }
}

struct LaserVoice {
    laser: Laser,
}

impl ModuleSpec for ElectraLaserModule {
    fn name(&self) -> &'static str {
        "laser (Electra X)"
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
            Input::parameter("length", self.length, Combines::Adds).range(0.0, 1.0),
            Input::parameter("brightness", self.brightness, Combines::Adds).range(0.0, 1.0),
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
        Each::<LaserVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || LaserVoice { laser: Laser::default() })
    }
}

impl Voice for LaserVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type L = ElectraLaserModule;
        let [in_left, in_right] = inputs.stereo(L::AUDIO);
        let (length, brightness, mix) = (inputs.mono(L::LENGTH), inputs.mono(L::BRIGHTNESS), inputs.mono(L::MIX));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] = self.laser.next([in_left[at], in_right[at]], stages(length[at]), coefficient(brightness[at]), mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.laser.clear();
    }
}
