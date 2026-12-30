//! The delay (Electra X): Electra X's delays, Delay, Ping Pong, Band, and Diffuse, as its insert
//! and master effects have them. The arithmetic is calmsynth_dsp::electra::delay, which says what
//! was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/delay.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::delay::{ElectraDelay, Kind};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const KINDS: &[&str] = &["delay", "ping pong", "band", "diffuse"];

/// The longest time it holds, in seconds: two beats at 30 beats a minute.
const LONGEST: f32 = 4.0;

/// Electra X's delay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraDelayModule {
    pub kind: usize,
    pub time: f32,
    pub feedback: f32,
    pub damping: f32,
    pub mix: f32,
}

impl ElectraDelayModule {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DAMPING: usize = 3;
    pub const MIX: usize = 4;
}

impl Default for ElectraDelayModule {
    fn default() -> Self {
        Self { kind: 0, time: 0.25, feedback: 0.5, damping: 0.5, mix: 0.3 }
    }
}

struct DelayVoice {
    delay: ElectraDelay,
    kind: Kind,
}

impl ModuleSpec for ElectraDelayModule {
    fn name(&self) -> &'static str {
        "delay (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting { category: "", name: "type", value: SettingValue::Choice { chosen: self.kind, options: KINDS } }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "type" => changed.kind = change.choice(KINDS)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("time", self.time, Combines::Adds).unit("seconds").range(0.0, LONGEST).depth(0.0, 0.1).nudged_by(0.01),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 1.0),
            Input::parameter("damping", self.damping, Combines::Adds).range(0.0, 1.0),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<DelayVoice>::memory(voices) + voices * 2 * 4 * (config.sample_rate as usize * LONGEST as usize + 4)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let kind = Kind::ALL[self.kind.min(Kind::ALL.len() - 1)];
        Each::build(numbering.count, || DelayVoice { delay: ElectraDelay::new(config.sample_rate as f32, LONGEST), kind })
    }
}

impl Voice for DelayVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type D = ElectraDelayModule;
        let [in_left, in_right] = inputs.stereo(D::AUDIO);
        let time = inputs.mono(D::TIME);
        let feedback = inputs.mono(D::FEEDBACK);
        let damping = inputs.mono(D::DAMPING);
        let mix = inputs.mono(D::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let [l, r] =
                self.delay.next(self.kind, [in_left[at], in_right[at]], time[at], feedback[at], damping[at], mix[at]);
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.delay.clear();
    }
}
