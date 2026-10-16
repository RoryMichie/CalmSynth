//! The convolver: sound through an impulse response, a room's, a cabinet's, or anything's.

use std::sync::{Arc, Mutex};

use calmsynth_dsp::convolve::{Convolution, Impulse};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::samples::{CarriedSample, SampleAudio, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue};

/// A convolver (Rory, 4 October 2026): the sound convolved with an impulse response, a WAV file
/// loaded as a sampler's sample is, at no latency (calmsynth_dsp::convolve). A response of one
/// channel is heard on both sides; of two, each side its own. It is brought to the engine's
/// rate and, with normalize on, scaled so that the mean of its channels' energies is 1, white
/// noise coming out about as loud as it went in; it is cut at 30 seconds. Its gain, in dB, is on
/// what is convolved, and its mix mixes that with the sound; with no response, what is
/// convolved is silence. Global to begin with, as the reverb is: each voice of its own carries
/// the whole response's state.
#[derive(Clone, Debug)]
pub struct Convolver {
    pub reference: SampleReference,
    pub audio: Option<Arc<SampleAudio>>,
    pub embedded: bool,
    pub changed: bool,
    pub normalized: bool,
    pub gain: f32,
    pub mix: f32,
    /// The response made ready, and the rate it was made for: shared by the clones of one
    /// response, and made afresh by a new one.
    prepared: Arc<Mutex<Option<(f64, Arc<Impulse>)>>>,
}

impl Convolver {
    pub const AUDIO: usize = 0;
    pub const GAIN: usize = 1;
    pub const MIX: usize = 2;

    /// A convolver with no response, which gives out the sound times one less the mix.
    pub fn empty() -> Self {
        Self {
            reference: SampleReference {
                name: "no impulse response".into(),
                ..SampleReference::default()
            },
            audio: None,
            embedded: false,
            changed: false,
            normalized: true,
            gain: 0.0,
            mix: 1.0,
            prepared: Arc::default(),
        }
    }

    /// A convolver with `audio`, found at `reference`, as its response.
    pub fn with(audio: Arc<SampleAudio>, reference: SampleReference) -> Self {
        let mut convolver = Self::empty();
        convolver.take(Some(audio), reference, true);
        convolver
    }

    /// Takes a response: newly chosen, or found again, which says whether it is the one the
    /// patch was made with; or not found, where it was, and silence.
    fn take(&mut self, audio: Option<Arc<SampleAudio>>, reference: SampleReference, fresh: bool) {
        self.prepared = Arc::default();
        self.changed = false;
        let Some(audio) = audio else {
            self.reference = reference;
            self.audio = None;
            return;
        };
        if !fresh {
            if let Some(expected) = reference.hash.or(self.reference.hash) {
                self.changed = expected != audio.hash;
            }
        }
        self.reference = SampleReference {
            hash: Some(audio.hash),
            ..reference
        };
        self.audio = Some(audio);
    }

    /// The response made ready for `rate`, made once for each rate asked.
    fn impulse(&self, rate: f64) -> Option<Arc<Impulse>> {
        let audio = self.audio.as_ref()?;
        let mut prepared = self.prepared.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((made_for, impulse)) = &*prepared {
            if *made_for == rate {
                return Some(impulse.clone());
            }
        }
        let channels: Vec<&[f32]> = audio.channels.iter().map(Vec::as_slice).collect();
        let impulse = Arc::new(Impulse::new(&channels, audio.rate, rate, self.normalized));
        *prepared = Some((rate, impulse.clone()));
        Some(impulse)
    }
}

impl Default for Convolver {
    fn default() -> Self {
        Self::empty()
    }
}

struct ConvolverVoice {
    convolution: Option<Convolution>,
}

impl ModuleSpec for Convolver {
    fn name(&self) -> &'static str {
        "convolver"
    }

    fn samples(&self) -> Vec<CarriedSample> {
        vec![CarriedSample {
            setting: "sample",
            reference: self.reference.clone(),
            audio: self.audio.clone(),
            embedded: self.embedded,
        }]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "sample",
                value: SettingValue::Sample {
                    name: self.reference.name.clone(),
                    missing: self.audio.is_none() && self.reference.hash.is_some(),
                    changed: self.changed,
                    absolute: self.reference.absolute.clone(),
                    relative: self.reference.relative.clone(),
                },
            },
            Setting {
                category: "",
                name: "normalize",
                value: SettingValue::Switch(self.normalized),
            },
            Setting {
                category: "",
                name: "embedded",
                value: SettingValue::Switch(self.embedded),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "sample" => match change {
                SettingChange::Sample(sample) => {
                    changed.take(sample.audio.clone(), sample.reference.clone(), sample.fresh)
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "normalize" => {
                changed.normalized = change.switch()?;
                changed.prepared = Arc::default();
            }
            "embedded" => changed.embedded = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("gain", self.gain, Combines::Adds)
                .unit("dB")
                .depth(-6.0, 6.0)
                .nudged_by(1.0),
            Input::parameter("mix", self.mix, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let state = self.impulse(config.sample_rate).map_or(0, |i| i.state_memory());
        Each::<ConvolverVoice>::memory(voices) + voices * state
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let impulse = self.impulse(config.sample_rate);
        Each::build(numbering.count, || ConvolverVoice {
            convolution: impulse.clone().map(Convolution::new),
        })
    }
}

impl Voice for ConvolverVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Convolver::AUDIO);
        let gain = inputs.mono(Convolver::GAIN);
        let mix = inputs.mono(Convolver::MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let dry = [sound[0][at], sound[1][at]];
            let wet = match &mut self.convolution {
                Some(convolution) => convolution.next(dry),
                None => [0.0; 2],
            };
            let m = mix[at].clamp(0.0, 1.0);
            let g = libm::powf(10.0, gain[at] / 20.0) * m;
            left[at] = dry[0] * (1.0 - m) + wet[0] * g;
            right[at] = dry[1] * (1.0 - m) + wet[1] * g;
        }
    }
}
