//! The phaser (Electra X): Electra X's Phaser F as its insert and master effects have it. The
//! arithmetic is calmsynth_dsp::electra::phaser, which says what was measured; here are the
//! module's ports.
//!
//! Tested in dsp/src/electra/phaser.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::phaser::PhaserF;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's phaser: its settings as calmsynth_dsp::electra::phaser::settings gives them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraPhaserModule {
    pub settings: [f32; 6],
    pub mix: f32,
}

impl ElectraPhaserModule {
    pub const AUDIO: usize = 0;
    pub const DRY: usize = 1;
    pub const WET: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const TOP: usize = 4;
    pub const OCTAVES: usize = 5;
    pub const RATE: usize = 6;
    pub const MIX: usize = 7;
}

impl Default for ElectraPhaserModule {
    fn default() -> Self {
        Self { settings: calmsynth_dsp::electra::phaser::settings(0.5, 0.5, 0.5, 0.5), mix: 0.5 }
    }
}

struct PhaserVoice {
    phaser: PhaserF,
}

impl ModuleSpec for ElectraPhaserModule {
    fn name(&self) -> &'static str {
        "phaser (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        let [dry, wet, feedback, top, octaves, rate] = self.settings;
        vec![
            Input::audio("audio"),
            Input::parameter("dry", dry, Combines::Adds).range(0.0, 1.0),
            Input::parameter("wet", wet, Combines::Adds).range(0.0, 1.0),
            Input::parameter("feedback", feedback, Combines::Adds).range(-0.95, 0.95),
            Input::parameter("top", top, Combines::Adds).unit("Hz").range(20.0, 20_000.0).nudged_by(10.0),
            Input::parameter("octaves", octaves, Combines::Adds).range(0.0, 10.0).nudged_by(0.1),
            Input::parameter("rate", rate, Combines::Adds).unit("Hz").range(0.0, 20.0).nudged_by(0.01),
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
        Each::<PhaserVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, move || PhaserVoice { phaser: PhaserF::new(rate) })
    }
}

impl Voice for PhaserVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type P = ElectraPhaserModule;
        let [in_left, in_right] = inputs.stereo(P::AUDIO);
        let ins = [P::DRY, P::WET, P::FEEDBACK, P::TOP, P::OCTAVES, P::RATE].map(|i| inputs.mono(i));
        let mix = inputs.mono(P::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let s = ins.map(|b| b[at]);
            let [l, r] = self.phaser.next([in_left[at], in_right[at]], &s, mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.phaser.clear();
    }
}
