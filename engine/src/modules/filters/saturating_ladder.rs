//! The saturating ladder.

use std::sync::Arc;

use calmsynth_dsp::saturating_ladder::SaturatingLadder;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Serum's German LP (dsp/src/saturating_ladder.rs): Voipio's nonlinear zero-delay ladder, each
/// stage bent by tanh of its state, after Serum's drive and soft clip, twice a sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaturatingLadderFilter {
    pub cutoff: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for SaturatingLadderFilter {
    fn default() -> Self {
        Self { cutoff: 1_000.0, feedback: 0.0, tracking: 0.0 }
    }
}

impl SaturatingLadderFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DRIVE: usize = 3;
    pub const DRY: usize = 4;
    pub const WET: usize = 5;
}

struct SaturatingLadderVoice {
    tracking: f64,
    period: f32,
    channels: [SaturatingLadder; 2],
}

impl ModuleSpec for SaturatingLadderFilter {
    fn name(&self) -> &'static str {
        "saturating ladder"
    }

    fn short_name(&self) -> &'static str {
        "sladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "key tracking",
            value: SettingValue::Number { value: self.tracking, unit: "" },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 5.0).nudged_by(0.25),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", 0.0, Combines::Adds),
            Input::parameter("wet", 1.0, Combines::Adds),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<SaturatingLadderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SaturatingLadderVoice {
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [SaturatingLadder::new(); 2],
        })
    }
}

impl Voice for SaturatingLadderVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [SaturatingLadder::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(SaturatingLadderFilter::AUDIO);
        let cutoff = inputs.stereo(SaturatingLadderFilter::CUTOFF);
        let [feedback, drive, dry, wet] = [
            SaturatingLadderFilter::FEEDBACK,
            SaturatingLadderFilter::DRIVE,
            SaturatingLadderFilter::DRY,
            SaturatingLadderFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let scale = if self.tracking == 0.0 { 1.0 } else { (note.frequency / 440.0).powf(self.tracking) as f32 };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(audio[channel], cutoff[channel], scale, feedback, drive, dry, wet, self.period, made);
        }
    }
}
