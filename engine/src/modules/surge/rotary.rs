//! The rotary speaker: Surge XT's Leslie, a spinning horn heard through a delay line and a
//! tremolo, a rotor swinging the low mids, and a drive through one of eight waveshapers. The
//! arithmetic is calmsynth_dsp::surge::rotary; here are the module's ports. It is global when made,
//! and not late.
//!
//! For the importer, Surge's parameters (sst-effects' RotarySpeaker.h) map so:
//!
//! * Horn Rate (`rot_horn_rate`, log2 of hertz, -7 to 9): the horn rate input in hertz, 2^x.
//! * Doppler, Tremolo (0 to 1), Rotor Rate (0 to 2), Drive (0 to 1), Mix (0 to 1): the same
//!   numbers. Drive deactivated (as it is by default) is the "drive on" setting off.
//! * Model (`rot_waveshape`, 0 to 7: Soft, Hard, Asymmetric, Sine, Digital, OJD, Full Wave, Fuzz
//!   Soft Clip): the model setting of the same index.
//! * Width (dB, -24 to 24): the same number.
//!
//! Where it differs from Surge: its width and mix start where they are set rather than rising
//! from a quarter when it is loaded; tempo sync is the whole module's.
//!
//! Tested in dsp/src/surge/rotary.rs (still, it passes the sound; the horn swings the top; every
//! model driven finite) and testing/tests/surge_modulation.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::rotary;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The models' names, Surge's.
const MODELS: &[&str] = &["soft", "hard", "asymmetric", "sine", "digital", "OJD", "full wave", "fuzz soft clip"];

/// Surge XT's rotary speaker.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SurgeRotary {
    /// Which of the drive's waveshapers, from 0, and whether the drive is on.
    pub model: usize,
    pub driven: bool,
    pub controls: rotary::Controls,
}

impl SurgeRotary {
    pub const AUDIO: usize = 0;
    pub const HORN_RATE: usize = 1;
    pub const DOPPLER: usize = 2;
    pub const TREMOLO: usize = 3;
    pub const ROTOR_RATE: usize = 4;
    pub const DRIVE: usize = 5;
    pub const WIDTH: usize = 6;
    pub const MIX: usize = 7;
}

struct RotaryVoice(Box<rotary::Rotary>);

impl ModuleSpec for SurgeRotary {
    fn name(&self) -> &'static str {
        "effects/surge xt/rotary speaker"
    }

    fn short_name(&self) -> &'static str {
        "rotary"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "model",
                value: SettingValue::Choice { chosen: self.model.min(MODELS.len() - 1), options: MODELS },
            },
            Setting { category: "", name: "drive on", value: SettingValue::Switch(self.driven) },
        ]
    }

    /// The model is the drive's waveshaper, nothing with the drive off.
    fn unused_settings(&self) -> Vec<&'static str> {
        if self.driven { Vec::new() } else { vec!["model"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "model" => changed.model = change.choice(MODELS)?,
            "drive on" => changed.driven = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = &self.controls;
        vec![
            Input::audio("audio"),
            Input::parameter("horn rate", c.horn_rate, Combines::Multiplies).unit("Hz").range(0.0078, 512.0),
            Input::parameter("doppler", c.doppler, Combines::Adds),
            Input::parameter("tremolo", c.tremolo, Combines::Adds),
            Input::parameter("rotor rate", c.rotor_rate, Combines::Adds).range(0.0, 2.0),
            Input::parameter("drive", c.drive, Combines::Adds).used(self.driven),
            Input::parameter("width", c.width, Combines::Adds).unit("dB").range(-24.0, 24.0).nudged_by(1.0),
            Input::parameter("mix", c.mix, Combines::Adds),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<RotaryVoice>::memory(voices)
            + voices * (size_of::<rotary::Rotary>() + rotary::Rotary::storage() * size_of::<f32>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (model, driven) = (self.model, self.driven);
        Each::build(numbering.count, || RotaryVoice(Box::new(rotary::Rotary::new(config.sample_rate, model, driven))))
    }
}

impl Voice for RotaryVoice {
    /// A voice let go, or heard again after standing still, forgets what its line held.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type R = SurgeRotary;
        let sound = inputs.stereo(R::AUDIO);
        let [horn, doppler, tremolo, rotor, drive, width, mix] =
            [R::HORN_RATE, R::DOPPLER, R::TREMOLO, R::ROTOR_RATE, R::DRIVE, R::WIDTH, R::MIX]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = rotary::Controls {
                horn_rate: horn[at],
                doppler: doppler[at],
                tremolo: tremolo[at],
                rotor_rate: rotor[at],
                drive: drive[at],
                width: width[at],
                mix: mix[at],
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &controls);
        }
    }
}
