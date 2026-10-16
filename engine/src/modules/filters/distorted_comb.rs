//! The distorted comb.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::{DistortedComb, DistortedCombForm, DistortedCombSettings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// Serum's Dist.Comb types (dsp/src/chamberlin.rs, `DistortedComb`): a comb fed back, driven into
/// a hard clip and gated, through the Chamberlin filter's stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistortedCombFilter {
    pub form: DistortedCombForm,
}

impl Default for DistortedCombFilter {
    fn default() -> Self {
        Self { form: DistortedCombForm { filtered: false, band: false } }
    }
}

impl DistortedCombFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const FREQUENCY: usize = 3;
    pub const GAIN: usize = 4;
    pub const FEEDBACK: usize = 5;
    pub const DAMPING: usize = 6;
    pub const DRY: usize = 7;
    pub const WET: usize = 8;
}

struct DistortedCombVoice {
    form: DistortedCombForm,
    period: f32,
    channels: [DistortedComb; 2],
}

impl ModuleSpec for DistortedCombFilter {
    fn name(&self) -> &'static str {
        "distorted comb"
    }

    fn short_name(&self) -> &'static str {
        "dcomb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "lines",
                value: SettingValue::Choice { chosen: usize::from(self.form.filtered), options: options::DISTORTED_COMB_LINES },
            },
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice { chosen: usize::from(self.form.band), options: options::DISTORTED_COMB_RESPONSES },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "lines" => changed.form.filtered = change.choice(options::DISTORTED_COMB_LINES)? == 1,
            "response" => changed.form.band = change.choice(options::DISTORTED_COMB_RESPONSES)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("cutoff", 2_000.0, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("Q", 0.7, Combines::Adds).range(0.0, 30.0),
            Input::parameter("frequency", 110.0, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("gain", 0.5, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("feedback", 0.25, Combines::Adds).range(0.0, 2.0),
            Input::parameter("damping", 0.5, Combines::Adds).range(0.0, 1.0).used(self.form.filtered),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<DistortedCombVoice>::memory(voices) + voices * 2 * DistortedComb::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DistortedCombVoice {
            form: self.form,
            period: (1.0 / config.sample_rate) as f32,
            channels: [DistortedComb::new(config.sample_rate), DistortedComb::new(config.sample_rate)],
        })
    }
}

impl Voice for DistortedCombVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(DistortedCombFilter::AUDIO);
        let [cutoff, q, frequency, gain, feedback, damping, dry, wet] = [
            DistortedCombFilter::CUTOFF,
            DistortedCombFilter::Q,
            DistortedCombFilter::FREQUENCY,
            DistortedCombFilter::GAIN,
            DistortedCombFilter::FEEDBACK,
            DistortedCombFilter::DAMPING,
            DistortedCombFilter::DRY,
            DistortedCombFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = DistortedCombSettings {
                    cutoff: cutoff[at],
                    q: q[at],
                    frequency: frequency[at],
                    gain: gain[at],
                    feedback: feedback[at],
                    damping: damping[at],
                    dry: dry[at],
                    wet: wet[at],
                };
                out[at] = self.channels[c].next(sound[c][at], &s, self.form, self.period);
            }
        }
    }
}
