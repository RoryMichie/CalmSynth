//! The core filter: a two-pole state-variable filter, 12 dB an octave, giving low pass, band
//! pass, high pass, notch, or peak; or a one-pole, 6 dB an octave, low or high pass. It is clean,
//! with no saturation, and stays well behaved however fast its cutoff and Q move, so any input may
//! be swept at audio rate.
//!
//! It is Andrew Simper's form, as Surge XT's CytomicSVF (dsp/src/svf.rs, `Svf`, which has the
//! analog responses and the arithmetic). Each channel has its own integrators, and the right's
//! cutoff may differ from the left's. Its voicing follows its inputs.
//!
//! The player's list does not show it by its own name: it shows seven shortcuts under filters/state
//! variable, one a response (engine/src/kinds.rs, `shortcuts`). A new one is a low pass at
//! 1000 Hz, Q 0.7071. The 6 dB low pass is also a lag for a modulation, its time constant
//! 1 / (2 pi cutoff) seconds: the Serum import smooths an LFO with it.
//!
//! Tested in testing/tests/filter.rs: full key tracking an octave up is the cutoff doubled, to the
//! bit; a low pass darkens and a high pass brightens noise. dsp/src/svf.rs holds each response to
//! the analog formula, and the lossless ring.
//!
//! Open: key tracking is meant as 0 to 1, but any number is taken and works as the formula says.

use std::sync::Arc;

use calmsynth_dsp::svf::{Response, Svf};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};
use super::{tracked, tracking_setting};

const RESPONSES: [Response; 7] = [
    Response::LowPass,
    Response::BandPass,
    Response::HighPass,
    Response::Notch,
    Response::Peak,
    Response::LowPass6,
    Response::HighPass6,
];

/// The core filter. Its cutoff is in hertz, held from 0 to 0.499 of the rate, still at or below 0.
/// Its Q is 1 over the damping, 0.7071 the flattest low pass that does not rise before it falls,
/// held from 0.1 to a million (`calmsynth_dsp::svf::LOSSLESS_Q`): a struck filter falls 60 dB in
/// 6.91 Q / (pi f) seconds, so at a million and 20 Hz in about a day, ringing until the note ends,
/// as Serum's filters at full resonance do (docs/cli/import.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub response: Response,
    /// Where the cutoff rests, in hertz.
    pub cutoff: f32,
    /// Where the Q rests.
    pub q: f32,
    /// How far the cutoff follows the keyboard: it is where it rests for the A at 440 Hz, times
    /// (note / 440) ^ tracking, so at 1 an octave up doubles it.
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
            // A host's automation reaches to 30; what is connected takes it on to the lossless Q.
            // The one-poles have no Q.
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
        let scale = tracked(note, self.tracking);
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
