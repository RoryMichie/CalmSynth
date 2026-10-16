//! The comb reverb.

use std::sync::Arc;

use calmsynth_dsp::comb_reverb::{CombReverb, ReverbForm, ReverbSettings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const REVERB_FORMS: [ReverbForm; 3] = [ReverbForm::Both, ReverbForm::Combs, ReverbForm::Allpasses];

/// Serum's Reverb, Combs, and Allpasses filter types (dsp/src/comb_reverb.rs): Freeverb's combs
/// and allpasses shrunk to a frequency, a small room tuned by it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombReverbFilter {
    pub frequency: f32,
    pub feedback: f32,
    pub damping: f32,
    pub dry: f32,
    pub wet: f32,
    pub form: ReverbForm,
}

impl Default for CombReverbFilter {
    fn default() -> Self {
        Self { frequency: 200.0, feedback: 0.7, damping: 0.5, dry: 1.0, wet: 0.25, form: ReverbForm::Both }
    }
}

impl CombReverbFilter {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DAMPING: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

impl ModuleSpec for CombReverbFilter {
    fn name(&self) -> &'static str {
        "comb reverb"
    }

    fn short_name(&self) -> &'static str {
        "creverb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "form",
            value: SettingValue::Choice {
                chosen: REVERB_FORMS.iter().position(|&f| f == self.form).unwrap_or(0),
                options: options::COMB_REVERB_FORMS,
            },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "form" => changed.form = REVERB_FORMS[change.choice(options::COMB_REVERB_FORMS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(16.0, 22_000.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 0.999),
            Input::parameter("damping", self.damping, Combines::Adds).range(0.0, 1.0),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<CombReverbVoice>::memory(voices) + voices * 2 * CombReverb::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let form = self.form;
        Each::build(numbering.count, || CombReverbVoice {
            form,
            channels: [CombReverb::new(config.sample_rate), CombReverb::new(config.sample_rate)],
        })
    }
}

struct CombReverbVoice {
    form: ReverbForm,
    channels: [CombReverb; 2],
}

impl Voice for CombReverbVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(CombReverbFilter::AUDIO);
        let [frequency, feedback, damping, drive, dry, wet] = [
            CombReverbFilter::FREQUENCY,
            CombReverbFilter::FEEDBACK,
            CombReverbFilter::DAMPING,
            CombReverbFilter::DRIVE,
            CombReverbFilter::DRY,
            CombReverbFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = ReverbSettings { frequency: frequency[at], feedback: feedback[at], damping: damping[at], drive: drive[at], dry: dry[at], wet: wet[at] };
                out[at] = self.channels[c].next(sound[c][at], &s, self.form);
            }
        }
    }
}
