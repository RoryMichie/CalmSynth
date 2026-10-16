//! The feedback comb.

use std::sync::Arc;

use calmsynth_dsp::feedback_comb::{CombLoop, CombSettings, FeedbackComb};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const COMB_LOOPS: [CombLoop; 4] = [CombLoop::Plain, CombLoop::LowPass, CombLoop::HighPass, CombLoop::Both];

/// Serum's comb filters (dsp/src/feedback_comb.rs): the sound through Serum's soft clip into a
/// line, what comes back a period later times the feedback, held, through a filter in the loop,
/// added back and heard as the wet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedbackCombFilter {
    pub frequency: f32,
    pub feedback: f32,
    pub filter: f32,
    pub dry: f32,
    pub wet: f32,
    pub kind: CombLoop,
    /// Hears the delayed sound itself, the feedback on what goes back in: Serum's Flg types.
    pub flange: bool,
    /// Two allpasses after the loop's filter: Serum's FPhs types.
    pub phased: bool,
}

impl Default for FeedbackCombFilter {
    fn default() -> Self {
        Self { frequency: 440.0, feedback: 0.5, filter: 0.0, dry: 0.5, wet: 0.5, kind: CombLoop::Plain, flange: false, phased: false }
    }
}

impl FeedbackCombFilter {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const FILTER: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

impl ModuleSpec for FeedbackCombFilter {
    fn name(&self) -> &'static str {
        "feedback comb"
    }

    fn short_name(&self) -> &'static str {
        "fcomb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "form",
                value: SettingValue::Choice { chosen: usize::from(self.flange), options: options::COMB_FORMS },
            },
            Setting {
                category: "",
                name: "loop filter",
                value: SettingValue::Choice {
                    chosen: COMB_LOOPS.iter().position(|&k| k == self.kind).unwrap_or(0),
                    options: options::COMB_LOOP_FILTERS,
                },
            },
            Setting { category: "", name: "phased", value: SettingValue::Switch(self.phased) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "form" => changed.flange = change.choice(options::COMB_FORMS)? == 1,
            "loop filter" => changed.kind = COMB_LOOPS[change.choice(options::COMB_LOOP_FILTERS)?],
            "phased" => changed.phased = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("filter", self.filter, Combines::Adds)
                .unit("octaves")
                .range(-12.0, 12.0)
                .nudged_by(0.5)
                .used(self.kind != CombLoop::Plain),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<FeedbackCombVoice>::memory(voices) + voices * 2 * FeedbackComb::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (kind, flange, phased) = (self.kind, self.flange, self.phased);
        Each::build(numbering.count, || FeedbackCombVoice {
            kind,
            flange,
            phased,
            channels: [FeedbackComb::new(config.sample_rate), FeedbackComb::new(config.sample_rate)],
        })
    }
}

struct FeedbackCombVoice {
    kind: CombLoop,
    flange: bool,
    phased: bool,
    channels: [FeedbackComb; 2],
}

impl Voice for FeedbackCombVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(FeedbackCombFilter::AUDIO);
        let [frequency, feedback, filter, drive, dry, wet] = [
            FeedbackCombFilter::FREQUENCY,
            FeedbackCombFilter::FEEDBACK,
            FeedbackCombFilter::FILTER,
            FeedbackCombFilter::DRIVE,
            FeedbackCombFilter::DRY,
            FeedbackCombFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = CombSettings { frequency: frequency[at], feedback: feedback[at], filter: filter[at], drive: drive[at], dry: dry[at], wet: wet[at], phased: self.phased };
                out[at] = self.channels[c].next(sound[c][at], &s, self.kind, self.flange);
            }
        }
    }
}
