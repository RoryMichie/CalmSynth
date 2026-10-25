//! The comb reverb: Serum's Reverb, Combs, and Allpasses filter types, Freeverb's eight combs and
//! four allpasses with their lengths shrunk to a frequency, so that it is a small room, or a metal
//! box, ringing at pitches the frequency sets. The arithmetic, which runs at twice the rate as
//! Serum's voices do, is calmsynth_dsp::comb_reverb, read from Serum's code
//! (reference/serum-filter.md, section 4). Its voicing follows its inputs; the Serum import makes
//! Serum's three types with it.
//!
//! Tested in dsp/src/comb_reverb.rs: a click first comes back after the shortest comb, the tail
//! longer with feedback and shorter with damping, finite at every input's most. Against Serum on
//! one saw voice, within 0.2 to 1.0 dB heard and 0.1 LU at cutoffs from 0.45 up; 1.0 to 2.8 dB
//! and up to 1.9 LU at low cutoffs and high resonance.
//!
//! Open: Serum's lengths follow its cutoff a little more steeply than 64.6 over it, 0.9 percent
//! shorter at 90 Hz and 1 percent longer at 2 kHz, rounded its own way. At low cutoffs and high
//! resonance it is 1 to 2.8 dB apart from Serum and its ring up to 1.9 LU louder, not understood.

use std::sync::Arc;

use calmsynth_dsp::comb_reverb::{CombReverb, ReverbForm, ReverbSettings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const REVERB_FORMS: [ReverbForm; 3] = [ReverbForm::Both, ReverbForm::Combs, ReverbForm::Allpasses];

/// A comb reverb. Its frequency sets every line's length, its tuning times 64.6 over it at
/// 88.2 kHz; its feedback is the combs', or with the allpasses alone their gain; its damping moves
/// each loop's low pass by 1 less it of the way a step, so that at 1 nothing comes round.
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

    fn own_inputs(&self) -> Vec<Input> {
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
                let s = ReverbSettings {
                    frequency: frequency[at],
                    feedback: feedback[at],
                    damping: damping[at],
                    drive: drive[at],
                    dry: dry[at],
                    wet: wet[at],
                };
                out[at] = self.channels[c].next(sound[c][at], &s, self.form);
            }
        }
    }
}
