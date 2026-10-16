//! The looped low pass.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::LoopedLowPass;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Serum's French LP (dsp/src/chamberlin.rs, `LoopedLowPass`): two of the Chamberlin filter's
/// stages in a row, their sum fed back to the input through two short lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopedLowPassFilter {
    pub cutoff: f32,
    pub q: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for LoopedLowPassFilter {
    fn default() -> Self {
        Self { cutoff: 1_000.0, q: std::f32::consts::FRAC_1_SQRT_2, feedback: 0.5, tracking: 0.0 }
    }
}

impl LoopedLowPassFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct LoopedLowPassVoice {
    tracking: f64,
    period: f32,
    channels: [LoopedLowPass; 2],
}

impl ModuleSpec for LoopedLowPassFilter {
    fn name(&self) -> &'static str {
        "looped low pass"
    }

    fn short_name(&self) -> &'static str {
        "looped"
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

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 1.0),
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
        Each::<LoopedLowPassVoice>::memory(voices) + voices * 2 * LoopedLowPass::bytes()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || LoopedLowPassVoice {
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [LoopedLowPass::new(), LoopedLowPass::new()],
        })
    }
}

impl Voice for LoopedLowPassVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(LoopedLowPassFilter::AUDIO);
        let cutoff = inputs.stereo(LoopedLowPassFilter::CUTOFF);
        let [q, feedback, drive, dry, wet] = [
            LoopedLowPassFilter::Q,
            LoopedLowPassFilter::FEEDBACK,
            LoopedLowPassFilter::DRIVE,
            LoopedLowPassFilter::DRY,
            LoopedLowPassFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let scale = if self.tracking == 0.0 { 1.0 } else { (note.frequency / 440.0).powf(self.tracking) as f32 };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(audio[channel], cutoff[channel], scale, q, drive, feedback, dry, wet, self.period, made);
        }
    }
}
