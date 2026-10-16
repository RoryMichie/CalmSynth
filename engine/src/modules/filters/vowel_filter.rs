//! The vowel filter.

use std::sync::Arc;

use calmsynth_dsp::formant::{Formant as Vowels, FormantSettings, FormantTable};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const VOWEL_TABLES: [FormantTable; 3] = [FormantTable::Sung, FormantTable::Spoken, FormantTable::Shifted];

/// Serum's formant filters (dsp/src/formant.rs): band passes at a vowel's formants, the vowel
/// chosen by the frequency's note and a second axis by the voice, summed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VowelFilter {
    pub frequency: f32,
    pub voice: f32,
    pub resonance: f32,
    pub dry: f32,
    pub wet: f32,
    pub table: FormantTable,
}

impl Default for VowelFilter {
    fn default() -> Self {
        Self { frequency: 1_000.0, voice: 0.5, resonance: 0.5, dry: 0.0, wet: 1.0, table: FormantTable::Sung }
    }
}

impl VowelFilter {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const VOICE: usize = 2;
    pub const RESONANCE: usize = 3;
    pub const GAIN: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct VowelVoice {
    table: FormantTable,
    rate: f32,
    channels: [Vowels; 2],
}

impl ModuleSpec for VowelFilter {
    fn name(&self) -> &'static str {
        "vowel filter"
    }

    fn short_name(&self) -> &'static str {
        "vowel"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "table",
            value: SettingValue::Choice {
                chosen: VOWEL_TABLES.iter().position(|&k| k == self.table).unwrap_or(0),
                options: options::VOWEL_TABLES,
            },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "table" => changed.table = VOWEL_TABLES[change.choice(options::VOWEL_TABLES)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(8.0, 22_000.0),
            Input::parameter("voice", self.voice, Combines::Adds).range(0.0, 1.0),
            Input::parameter("resonance", self.resonance, Combines::Adds).range(0.0, 1.0),
            Input::decibels("gain", 0.0).range(-24.0, 24.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<VowelVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || VowelVoice { table: self.table, rate: config.sample_rate as f32, channels: [Vowels::new(); 2] })
    }
}

impl Voice for VowelVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [Vowels::new(); 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(VowelFilter::AUDIO);
        let [frequency, voice, resonance, gain, dry, wet] = [
            VowelFilter::FREQUENCY,
            VowelFilter::VOICE,
            VowelFilter::RESONANCE,
            VowelFilter::GAIN,
            VowelFilter::DRY,
            VowelFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = FormantSettings { frequency: frequency[at], voice: voice[at], resonance: resonance[at], gain: gain[at], dry: dry[at], wet: wet[at] };
                out[at] = self.channels[c].next(sound[c][at], &s, self.table, self.rate);
            }
        }
    }
}
