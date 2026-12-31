//! The reverb (Electra X): Electra X's reverbs, a feedback delay network with Electra's decay at
//! three bands, its predelay, and its level. calmsynth_dsp::electra::reverb holds the network and
//! the measured readings of each of Electra's reverb types; the import works out these inputs
//! from them. Here are the module's ports.
//!
//! Tested in dsp/src/electra/reverb.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::reverb::{ElectraReverb, Shape};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// The longest predelay, in seconds.
const LONGEST: f32 = 1.0;

/// Electra X's reverb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraReverbModule {
    pub shape: Shape,
    pub mix: f32,
}

impl ElectraReverbModule {
    pub const AUDIO: usize = 0;
    pub const LOW: usize = 1;
    pub const MID: usize = 2;
    pub const HIGH: usize = 3;
    pub const PREDELAY: usize = 4;
    pub const LEVEL: usize = 5;
    pub const MIX: usize = 6;
    pub const HIGH_CUT: usize = 7;
    pub const LOW_CUT: usize = 8;
}

impl Default for ElectraReverbModule {
    fn default() -> Self {
        Self { shape: Shape { low: 2.5, mid: 2.2, high: 1.6, predelay: 0.01, level: -3.0, high_cut: 0.0, low_cut: 0.0 }, mix: 0.3 }
    }
}

struct ReverbVoice {
    reverb: ElectraReverb,
}

impl ModuleSpec for ElectraReverbModule {
    fn name(&self) -> &'static str {
        "reverb (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        let s = self.shape;
        let time = |name, v: f32| {
            Input::parameter(name, v, Combines::Adds).unit("seconds").range(0.05, 30.0).depth(0.0, 1.0).nudged_by(0.1)
        };
        vec![
            Input::audio("audio"),
            time("low decay", s.low),
            time("decay", s.mid),
            time("high decay", s.high),
            Input::parameter("predelay", s.predelay, Combines::Adds).unit("seconds").range(0.0, LONGEST).nudged_by(0.01),
            Input::parameter("level", s.level, Combines::Adds).unit("dB").range(-40.0, 20.0).nudged_by(0.5),
            Input::parameter("mix", self.mix, Combines::Adds).range(0.0, 1.0),
            Input::parameter("high cut", s.high_cut, Combines::Adds).unit("Hz").range(0.0, 40_000.0).nudged_by(100.0),
            Input::parameter("low cut", s.low_cut, Combines::Adds).unit("Hz").range(0.0, 2_000.0).nudged_by(10.0),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<ReverbVoice>::memory(voices) + voices * ElectraReverb::bytes(config.sample_rate as f32, LONGEST)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ReverbVoice { reverb: ElectraReverb::new(config.sample_rate as f32, LONGEST) })
    }
}

impl Voice for ReverbVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type R = ElectraReverbModule;
        let [in_left, in_right] = inputs.stereo(R::AUDIO);
        let (low, mid, high) = (inputs.mono(R::LOW), inputs.mono(R::MID), inputs.mono(R::HIGH));
        let predelay = inputs.mono(R::PREDELAY);
        let level = inputs.mono(R::LEVEL);
        let mix = inputs.mono(R::MIX);
        let (high_cut, low_cut) = (inputs.mono(R::HIGH_CUT), inputs.mono(R::LOW_CUT));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let shape = Shape {
                low: low[at],
                mid: mid[at],
                high: high[at],
                predelay: predelay[at],
                level: level[at],
                high_cut: high_cut[at],
                low_cut: low_cut[at],
            };
            let [l, r] = self.reverb.next([in_left[at], in_right[at]], &shape, mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.reverb.clear();
    }
}
