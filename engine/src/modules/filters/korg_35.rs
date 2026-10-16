//! The Korg 35.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};
use super::{analog_inputs, tracked, tracking_setting};

/// The Korg 35 of the MS-20, ported from Surge XT: low pass, 12 dB an octave, or high pass; its
/// resonance from 0 to 1, where it sings; its saturation from 0 to 4 in the loop, Surge's none to
/// extreme. Cutoff and key tracking as the core filter's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Korg35 {
    pub high_pass: bool,
    pub cutoff: f32,
    pub resonance: f32,
    pub saturation: f32,
    pub tracking: f64,
}

impl Korg35 {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;
    pub const SATURATION: usize = 3;
}

struct Korg35Voice {
    high_pass: bool,
    tracking: f64,
    period: f32,
    channels: [calmsynth_dsp::analog::Korg35; 2],
}

impl ModuleSpec for Korg35 {
    fn name(&self) -> &'static str {
        "Korg 35"
    }

    fn short_name(&self) -> &'static str {
        // Not "K35": its first would be "K351", heard as a number (Rory, 2 October 2026).
        "korg"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: usize::from(self.high_pass),
                    options: options::PASSES,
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
            "response" => changed.high_pass = change.choice(options::PASSES)? == 1,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = analog_inputs(self.cutoff, self.resonance);
        inputs.push(
            Input::parameter("saturation", self.saturation, Combines::Adds)
                .range(0.0, 10.0)
                .depth(0.0, 1.0)
                .nudged_by(0.5),
        );
        inputs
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
        Each::<Korg35Voice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || Korg35Voice {
            high_pass: self.high_pass,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [calmsynth_dsp::analog::Korg35::new(); 2],
        })
    }
}

impl Voice for Korg35Voice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [calmsynth_dsp::analog::Korg35::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(Korg35::AUDIO);
        let cutoff = inputs.stereo(Korg35::CUTOFF);
        let resonance = inputs.mono(Korg35::RESONANCE);
        let saturation = inputs.mono(Korg35::SATURATION);
        let scale = tracked(note, self.tracking);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let filter = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                *out = filter.next(
                    self.high_pass,
                    audio[channel][at],
                    cutoff[channel][at] * scale,
                    resonance[at],
                    saturation[at],
                    self.period,
                );
            }
        }
    }
}
