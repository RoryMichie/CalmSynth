//! The Chamberlin filter: Hal Chamberlin's state-variable filter as Serum runs its own
//! (reference/serum-filter.md; the arithmetic in dsp/src/chamberlin.rs, `Chamberlin`). The sound
//! times its drive goes through a cubic soft clip, times its level into the filter at four steps
//! a sample, its band's integrator saturating, so a loud resonance is held back and at the most
//! resonance it sings at a level of its own. Its responses are the 12 dB ones, Serum's one-pole
//! 6 dB ones, Serum's blends of three responses crossfaded by the morph, add bass, and Serum's EQ
//! shelves and bell, each described at `ChamberlinResponse`. The Serum import makes Serum's
//! state-variable, blend, EQ, and add bass types with it. Its voicing follows its inputs.
//!
//! It is the core filter's sibling rather than a setting of it: the core filter is linear and
//! solved as it runs, so it may move at audio rate cleanly; this is the older explicit form, run
//! fast enough to stay in tune to 0.48 of the rate, and bent on purpose. The band and the peak
//! are not brought to 0 dB: at the centre they are the input times the Q.
//!
//! Tested in dsp/src/chamberlin.rs (the clip, the one-pole's slope, the gain at the cutoff, the
//! ring at no damping, the level held at a negative Q, the blends' weights and glide, add bass)
//! and testing/tests/kinds.rs (the same bits in any blocks).
//!
//! Open: Serum's way from its doubled rate back to the host's is not read, and the averaging of
//! each pair of steps is a stand-in; the tables behind Serum's frequency coefficient are known only
//! as measured; at full resonance, where it rings up of itself, PP 12 and a driven Low 12 come
//! within 1.4 to 5.6 dB heard of Serum where lower resonances come within 0.2 to 0.4, as how a
//! ring starts from nothing, and Serum's 1e-18 against denormals, are not matched.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::{Chamberlin, ChamberlinResponse};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};
use super::{tracked, tracking_setting};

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

/// The Chamberlin filter. Its cutoff and key tracking are the core filter's. Its Q is one over the
/// damping, held half or more from nothing either way: 0 is no damping at all, and a negative Q a
/// filter that rings up of itself until its saturation holds it, as Serum's at full resonance.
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
            tracking_setting(self.tracking),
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
            // The gain into the soft clip, and after it into the filter.
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::decibels("level", 0.0).range(-24.0, 24.0),
            // Where a blend sits between its three; for add bass, how much of the input is kept.
            Input::parameter("morph", 0.0, Combines::Adds)
                .range(0.0, 1.0)
                .used(self.response.blend() || self.response == ChamberlinResponse::AddBass),
            // How much of a shelf's or the bell's word is added: -1 takes the band out, 0 passes
            // the sound as it is, 8 lifts it about 19 dB.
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
        let scale = tracked(note, self.tracking);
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
