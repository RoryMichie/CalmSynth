//! The core filter.

use std::sync::Arc;

use calmsynth_dsp::svf::{Response, Svf};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const RESPONSES: [Response; 7] = [
    Response::LowPass,
    Response::BandPass,
    Response::HighPass,
    Response::Notch,
    Response::Peak,
    Response::LowPass6,
    Response::HighPass6,
];

/// The core filter: low pass, band pass, high pass, notch, or peak, two poles, 12 dB an octave.
/// Its cutoff is in hertz and what is connected to it adds (Rory, 29 September 2026), a new
/// modulation reaching 1000 Hz above; its Q is 1 over its damping, 0.7071 the flattest low pass
/// that does not rise before it falls, and higher ringing more, from 0.1 to a million, where it is
/// all but lossless and rings until the note ends. With key tracking,
/// the cutoff is where it is for the A at 440 Hz, and moves with the note by that share of the
/// note's distance from it: at 1, an octave up doubles it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub response: Response,
    /// Where the cutoff rests, in hertz.
    pub cutoff: f32,
    /// Where the Q rests.
    pub q: f32,
    /// How far the cutoff follows the keyboard, from 0 to 1.
    pub tracking: f64,
}

impl Filter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;

    /// A low pass at `cutoff` hertz, as flat as it can be, following nothing.
    pub fn low_pass(cutoff: f32) -> Self {
        Self {
            response: Response::LowPass,
            cutoff,
            q: std::f32::consts::FRAC_1_SQRT_2,
            tracking: 0.0,
        }
    }
}

struct FilterVoice {
    response: Response,
    tracking: f64,
    period: f32,
    channels: [Svf; 2],
}

impl ModuleSpec for Filter {
    fn name(&self) -> &'static str {
        "filter"
    }

    fn short_name(&self) -> &'static str {
        "filter"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: RESPONSES
                        .iter()
                        .position(|&r| r == self.response)
                        .unwrap_or(0),
                    options: options::RESPONSES,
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
            "response" => changed.response = RESPONSES[change.choice(options::RESPONSES)?],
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
            Input::parameter("Q", self.q, Combines::Adds)
                .range(0.0, 30.0)
                .used(!matches!(self.response, Response::LowPass6 | Response::HighPass6)),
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
        Each::<FilterVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || FilterVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [Svf::new(); 2],
        })
    }
}

impl Voice for FilterVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [Svf::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(Filter::AUDIO);
        let cutoff = inputs.stereo(Filter::CUTOFF);
        let q = inputs.mono(Filter::Q);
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
                self.period,
                made,
            );
        }
    }
}
