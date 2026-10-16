//! The EQ band: one band of an equalizer, a bell (the gain at its frequency, 0 dB far from it, as
//! wide as its Q says), a low shelf (the gain below its frequency, half of it there), or a high
//! shelf (the gain above). The arithmetic, Andrew Simper's equalizer forms of the state-variable
//! filter as Surge's CytomicSVF has them, is dsp/src/eq.rs, its coefficients worked out every
//! sample. It is a module of its own, not a response of the core filter, so that the filter's
//! ports stay as they are.
//!
//! Tested in testing/tests/effects.rs: each band at 0 dB gives back the sound within 1e-5; each
//! band's gains in dsp/src/eq.rs.

use std::sync::Arc;

use calmsynth_dsp::eq::{Band, Equalizer};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// An EQ band. The player's list shows it as three shortcuts, bell, low shelf, and high shelf; a
/// new one is a bell at 1000 Hz, 0 dB, Q 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqBand {
    pub band: Band,
    pub frequency: f32,
    pub gain: f32,
    pub q: f32,
}

impl EqBand {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const GAIN: usize = 2;
    pub const Q: usize = 3;
}

const BANDS: [Band; 3] = [Band::Bell, Band::LowShelf, Band::HighShelf];

struct EqVoice {
    band: Band,
    period: f32,
    channels: [Equalizer; 2],
}

impl ModuleSpec for EqBand {
    fn name(&self) -> &'static str {
        "EQ band"
    }

    fn short_name(&self) -> &'static str {
        "EQ"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "band",
            value: SettingValue::Choice {
                chosen: BANDS.iter().position(|&b| b == self.band).unwrap_or(0),
                options: options::EQ_BANDS,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "band" => Ok(Arc::new(Self {
                band: BANDS[change.choice(options::EQ_BANDS)?],
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            // Held from 0 to 0.499 of the rate.
            Input::stereo_parameter("frequency", self.frequency, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            // A plain number in dB, worked into the coefficients, not an input mapped to a gain;
            // held within 36 dB either way.
            Input::stereo_parameter("gain", self.gain, Combines::Adds)
                .unit("dB")
                .depth(-6.0, 6.0)
                .nudged_by(1.0),
            // Held from 0.1 to 25.
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0),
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
        Each::<EqVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || EqVoice {
            band: self.band,
            period: (1.0 / config.sample_rate) as f32,
            channels: [Equalizer::new(); 2],
        })
    }
}

impl Voice for EqVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(EqBand::AUDIO);
        let frequency = inputs.stereo(EqBand::FREQUENCY);
        let gain = inputs.stereo(EqBand::GAIN);
        let q = inputs.mono(EqBand::Q);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let eq = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                *out = eq.next(
                    self.band,
                    sound[channel][at],
                    frequency[channel][at],
                    gain[channel][at],
                    q[at],
                    self.period,
                );
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.channels = [Equalizer::new(); 2];
    }
}
