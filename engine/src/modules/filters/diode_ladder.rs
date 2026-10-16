//! The diode ladder.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};
use super::{analog_inputs, tracked, tracking_setting};

/// The diode ladder of the TB-303, ported from Surge XT: four one-poles coupled as diodes couple
/// them, taken after one to four of them, 6 to 24 dB an octave; its resonance from 0 to 1.
/// Cutoff and key tracking as the core filter's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiodeLadder {
    /// How many poles it is taken after, 1 to 4.
    pub poles: usize,
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl DiodeLadder {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;
}

struct DiodeVoice {
    poles: usize,
    tracking: f64,
    period: f32,
    channels: [calmsynth_dsp::analog::DiodeLadder; 2],
}

impl ModuleSpec for DiodeLadder {
    fn name(&self) -> &'static str {
        "diode ladder"
    }

    fn short_name(&self) -> &'static str {
        "diode"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: self.poles.clamp(1, 4) - 1,
                    options: options::DIODE_RESPONSES,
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
            "response" => changed.poles = change.choice(options::DIODE_RESPONSES)? + 1,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        analog_inputs(self.cutoff, self.resonance)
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
        Each::<DiodeVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DiodeVoice {
            poles: self.poles.clamp(1, 4),
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [calmsynth_dsp::analog::DiodeLadder::new(); 2],
        })
    }
}

impl Voice for DiodeVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [calmsynth_dsp::analog::DiodeLadder::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(DiodeLadder::AUDIO);
        let cutoff = inputs.stereo(DiodeLadder::CUTOFF);
        let resonance = inputs.mono(DiodeLadder::RESONANCE);
        let scale = tracked(note, self.tracking);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let filter = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                *out = filter.next(
                    self.poles,
                    audio[channel][at],
                    cutoff[channel][at] * scale,
                    resonance[at],
                    self.period,
                );
            }
        }
    }
}
