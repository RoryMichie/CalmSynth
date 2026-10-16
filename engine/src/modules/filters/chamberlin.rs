//! Chamberlin's filter.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::{Chamberlin, ChamberlinResponse};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const CHAMBERLIN_RESPONSES: [ChamberlinResponse; 17] = [
    ChamberlinResponse::LowPass,
    ChamberlinResponse::BandPass,
    ChamberlinResponse::HighPass,
    ChamberlinResponse::Notch,
    ChamberlinResponse::Peak,
    ChamberlinResponse::LowPass6,
    ChamberlinResponse::HighPass6,
    ChamberlinResponse::LowBandHigh,
    ChamberlinResponse::LowPeakHigh,
    ChamberlinResponse::LowNotchHigh,
    ChamberlinResponse::BandPeakNotch,
    ChamberlinResponse::AddBass,
    ChamberlinResponse::LowShelf,
    ChamberlinResponse::Bell,
    ChamberlinResponse::HighShelf,
    ChamberlinResponse::LowShelf6,
    ChamberlinResponse::HighShelf6,
];

/// Chamberlin's state-variable filter, as Serum runs its own (dsp/src/chamberlin.rs): the sound
/// times its drive through a cubic soft clip, times its level, into the filter at four steps a
/// sample, the band's integrator saturating. Its cutoff and key tracking are the core filter's;
/// its Q is one over the damping, held half or more from nothing either way, negative for a
/// filter that rings up of itself and is held by its saturation, and 0 for no damping at all. Its
/// band and peak are not brought to 0 dB: at the centre they are the input times the Q.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChamberlinFilter {
    pub response: ChamberlinResponse,
    pub cutoff: f32,
    pub q: f32,
    pub tracking: f64,
}

impl ChamberlinFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const DRIVE: usize = 3;
    pub const LEVEL: usize = 4;
    pub const MORPH: usize = 5;
    pub const AMOUNT: usize = 6;

    /// A low pass at `cutoff` hertz, as flat as it can be, following nothing.
    pub fn low_pass(cutoff: f32) -> Self {
        Self {
            response: ChamberlinResponse::LowPass,
            cutoff,
            q: std::f32::consts::FRAC_1_SQRT_2,
            tracking: 0.0,
        }
    }
}

struct ChamberlinVoice {
    response: ChamberlinResponse,
    tracking: f64,
    period: f32,
    channels: [Chamberlin; 2],
}

impl ModuleSpec for ChamberlinFilter {
    fn name(&self) -> &'static str {
        "Chamberlin filter"
    }

    fn short_name(&self) -> &'static str {
        "chamberlin"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: CHAMBERLIN_RESPONSES
                        .iter()
                        .position(|&r| r == self.response)
                        .unwrap_or(0),
                    options: options::CHAMBERLIN_RESPONSES,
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
            "response" => changed.response = CHAMBERLIN_RESPONSES[change.choice(options::CHAMBERLIN_RESPONSES)?],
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
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0).used(!self.response.one_pole()),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::decibels("level", 0.0).range(-24.0, 24.0),
            Input::parameter("morph", 0.0, Combines::Adds)
                .range(0.0, 1.0)
                .used(self.response.blend() || self.response == ChamberlinResponse::AddBass),
            Input::parameter("amount", 0.0, Combines::Adds).range(-1.0, 8.0).used(self.response.shelf()),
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
        Each::<ChamberlinVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ChamberlinVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [Chamberlin::new(); 2],
        })
    }
}

impl Voice for ChamberlinVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [Chamberlin::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(ChamberlinFilter::AUDIO);
        let cutoff = inputs.stereo(ChamberlinFilter::CUTOFF);
        let q = inputs.mono(ChamberlinFilter::Q);
        let drive = inputs.mono(ChamberlinFilter::DRIVE);
        let level = inputs.mono(ChamberlinFilter::LEVEL);
        let morph = inputs.mono(ChamberlinFilter::MORPH);
        let amount = inputs.mono(ChamberlinFilter::AMOUNT);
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
                level,
                morph,
                amount,
                self.period,
                made,
            );
        }
    }
}
