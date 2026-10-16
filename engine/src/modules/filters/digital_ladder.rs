//! The digital ladder.

use std::sync::Arc;

use calmsynth_dsp::digital_ladder::{DigitalLadder, DigitalLadderResponse};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const DIGITAL_LADDER_RESPONSES: [DigitalLadderResponse; 4] = [
    DigitalLadderResponse::LowPass6,
    DigitalLadderResponse::LowPass12,
    DigitalLadderResponse::LowPass18,
    DigitalLadderResponse::LowPass24,
];

/// Serum's ladder (dsp/src/digital_ladder.rs): the sound times its drive through Serum's soft
/// clip, times its level, into four one-poles in a loop fed back a step late and held at the
/// loop's input, at four steps a sample. Its feedback is a plain multiplier, 4 where it rings on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DigitalLadderFilter {
    pub response: DigitalLadderResponse,
    pub cutoff: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for DigitalLadderFilter {
    fn default() -> Self {
        Self { response: DigitalLadderResponse::LowPass24, cutoff: 1_000.0, feedback: 0.0, tracking: 0.0 }
    }
}

impl DigitalLadderFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DRIVE: usize = 3;
    pub const LEVEL: usize = 4;
}

struct DigitalLadderVoice {
    response: DigitalLadderResponse,
    tracking: f64,
    period: f32,
    channels: [DigitalLadder; 2],
}

impl ModuleSpec for DigitalLadderFilter {
    fn name(&self) -> &'static str {
        "digital ladder"
    }

    fn short_name(&self) -> &'static str {
        "dladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: DIGITAL_LADDER_RESPONSES.iter().position(|&r| r == self.response).unwrap_or(3),
                    options: options::DIGITAL_LADDER_RESPONSES,
                },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.response = DIGITAL_LADDER_RESPONSES[change.choice(options::DIGITAL_LADDER_RESPONSES)?],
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
            Input::decibels("level", 0.0).range(-24.0, 24.0),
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
        Each::<DigitalLadderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DigitalLadderVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [DigitalLadder::new(); 2],
        })
    }
}

impl Voice for DigitalLadderVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [DigitalLadder::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(DigitalLadderFilter::AUDIO);
        let cutoff = inputs.stereo(DigitalLadderFilter::CUTOFF);
        let feedback = inputs.mono(DigitalLadderFilter::FEEDBACK);
        let drive = inputs.mono(DigitalLadderFilter::DRIVE);
        let level = inputs.mono(DigitalLadderFilter::LEVEL);
        let scale = if self.tracking == 0.0 {
            1.0
        } else {
            (note.frequency / 440.0).powf(self.tracking) as f32
        };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(self.response, audio[channel], cutoff[channel], scale, feedback, drive, level, self.period, made);
        }
    }
}
