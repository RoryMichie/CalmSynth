//! The ladder filter.

use std::sync::Arc;

use calmsynth_dsp::ladder::{Ladder as LadderStages, LadderResponse};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const LADDER_RESPONSES: [LadderResponse; 6] = [
    LadderResponse::LowPass24,
    LadderResponse::LowPass12,
    LadderResponse::BandPass,
    LadderResponse::HighPass,
    LadderResponse::LowPass6,
    LadderResponse::LowPass18,
];

/// The ladder filter: four poles in a loop, 24 dB an octave, with a tanh where the loop begins, so
/// that it saturates as a transistor ladder does. Its cutoff and key tracking are the core
/// filter's; its Q is too, the gain at the cutoff over the passband, from 0.25, no resonance, to
/// 100; and its drive, in dB, resting at 0 and added to by what is connected (Rory, 2 October
/// 2026), which the filter is given as the gain the dB are, is how hard the signal meets the
/// tanh, which changes how it saturates and not how loud it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ladder {
    pub response: LadderResponse,
    /// Where the cutoff rests, in hertz.
    pub cutoff: f32,
    /// Where the Q rests.
    pub q: f32,
    /// Where the drive rests, in dB.
    pub drive: f32,
    /// How far the cutoff follows the keyboard, from 0 to 1.
    pub tracking: f64,
}

impl Ladder {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const DRIVE: usize = 3;

    /// A 24 dB low pass at `cutoff` hertz, with a little resonance, driven gently.
    pub fn low_pass(cutoff: f32) -> Self {
        Self {
            response: LadderResponse::LowPass24,
            cutoff,
            q: std::f32::consts::FRAC_1_SQRT_2,
            drive: 0.0,
            tracking: 0.0,
        }
    }
}

struct LadderVoice {
    response: LadderResponse,
    tracking: f64,
    period: f32,
    channels: [LadderStages; 2],
}

impl ModuleSpec for Ladder {
    fn name(&self) -> &'static str {
        "ladder filter"
    }

    fn short_name(&self) -> &'static str {
        "ladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: LADDER_RESPONSES
                        .iter()
                        .position(|&r| r == self.response)
                        .unwrap_or(0),
                    options: options::LADDER_RESPONSES,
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
            "response" => {
                changed.response = LADDER_RESPONSES[change.choice(options::LADDER_RESPONSES)?]
            }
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
            Input::decibels("drive", self.drive).range(-24.0, 24.0),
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
        Each::<LadderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || LadderVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [LadderStages::new(); 2],
        })
    }
}

impl Voice for LadderVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [LadderStages::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(Ladder::AUDIO);
        let cutoff = inputs.stereo(Ladder::CUTOFF);
        let q = inputs.mono(Ladder::Q);
        let drive = inputs.mono(Ladder::DRIVE);
        let scale = if self.tracking == 0.0 {
            1.0
        } else {
            (note.frequency / 440.0).powf(self.tracking) as f32
        };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(
                self.response,
                audio[channel],
                cutoff[channel],
                scale,
                q,
                drive,
                self.period,
                made,
            );
        }
    }
}
