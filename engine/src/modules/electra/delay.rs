//! The delay (Electra X): Electra X's delays, Delay, Ping Pong, Band, Diffuse, Wide, Fat, and
//! Dual, as its insert and master effects have them. The low cut is Wide's and Fat's; the right
//! time is Dual's, its left side's being the time; the wobble Fat's. The arithmetic is calmsynth_dsp::electra::delay, which says what
//! was measured; here are the module's ports.
//!
//! Tested in dsp/src/electra/delay.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::delay::{ElectraDelay, Kind, WIDE_OFFSET};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const KINDS: &[&str] = &["delay", "ping pong", "band", "diffuse", "wide", "fat", "dual", "echo"];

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
    pub low_cut: f32,
    pub right_time: f32,
    pub wobble: f32,
}

impl ElectraDelayModule {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DAMPING: usize = 3;
    pub const MIX: usize = 4;
    pub const LOW_CUT: usize = 5;
    pub const RIGHT_TIME: usize = 6;
    pub const WOBBLE: usize = 7;
}

impl Default for ElectraDelayModule {
    fn default() -> Self {
        Self { kind: 0, time: 0.25, feedback: 0.5, damping: 0.5, mix: 0.3, low_cut: 0.0, right_time: 0.25, wobble: 0.0 }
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
            Input::parameter("low cut", self.low_cut, Combines::Adds).range(0.0, 1.0).used(matches!(self.kind, 4 | 5)),
            Input::parameter("right time", self.right_time, Combines::Adds)
                .unit("seconds")
                .range(0.0, LONGEST)
                .depth(0.0, 0.1)
                .nudged_by(0.01)
                .used(matches!(self.kind, 6 | 7)),
            Input::parameter("wobble", self.wobble, Combines::Adds).range(0.0, 1.0).used(self.kind == 5),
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
        let rate = config.sample_rate as f32;
        Each::<DelayVoice>::memory(voices)
            + voices * 2 * 4 * ((rate * LONGEST) as usize + 4)
            + voices * 4 * ((rate * WIDE_OFFSET) as usize + 4)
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
        let low_cut = inputs.mono(D::LOW_CUT);
        let right_time = inputs.mono(D::RIGHT_TIME);
        let wobble = inputs.mono(D::WOBBLE);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let x = [in_left[at], in_right[at]];
            let [l, r] = match self.kind {
                Kind::Wide | Kind::Fat | Kind::Dual | Kind::Echo => self.delay.next_more(
                    self.kind,
                    x,
                    time[at],
                    right_time[at],
                    feedback[at],
                    damping[at],
                    low_cut[at],
                    mix[at],
                    wobble[at],
                ),
                _ => self.delay.next(self.kind, x, time[at], feedback[at], damping[at], mix[at]),
            };
            left[at] = l;
            right[at] = r;
        }
    }

    fn ended(&mut self) {
        self.delay.clear();
    }
}
