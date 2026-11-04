//! The distortion XT: Surge XT's Distortion, a peaking band, a waveshaper with feedback between
//! two high cuts at four times the rate, a gain, and a peaking band after. The arithmetic is
//! calmsynth_dsp::surge::distortion, with the shapes of calmsynth_dsp::surge::waveshapers; here
//! are the module's ports. It is global when made, and not late (its halfbands' few samples of
//! delay, not the same at every frequency, are not declared, as Surge declares none).
//!
//! For the importer, Surge's parameters map so:
//!
//! * Pre-EQ and Post-EQ Gain (-48 to 48 dB, extended -144 to 144): the gain inputs in dB, the
//!   stored value times 3 where extended.
//! * Pre-EQ and Post-EQ Frequency (semitones from 440 Hz): the frequency inputs in hertz,
//!   440 * 2^(v / 12). Bandwidth (octaves): the same number.
//! * Pre-EQ and Post-EQ High Cut (semitones from 440 Hz, deactivatable): the high cut inputs in
//!   hertz, and the settings of the same name off where deactivated.
//! * Drive (-24 to 24 dB, extended -120 to 120): the drive input in dB, times 5 where extended.
//! * Feedback (-100 to 100%): -1 to 1. Gain (-24 to 24 dB): the same number.
//! * Model (its index in Surge's FXWaveShapers): the model setting's choice of the same index.
//!
//! Where it differs from Surge: frequencies in hertz; decibels past 127 are held there, where
//! Surge's table would wrap; it always runs, where Surge fades and stops an effect once its input
//! has been silent a while.
//!
//! Tested in dsp/src/surge/distortion.rs (a quiet sine passes at its level, a loud one is held,
//! every model finite with feedback) and testing/tests/surge_eq_tone.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::distortion::{Controls, Distortion, MODELS};

use super::eq::{bipolar, hertz_of, surge_db, surge_hertz};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The models' names, in Surge's menu's order.
const MODEL_NAMES: &[&str] = &["soft", "hard", "asymmetric", "sine", "digital", "OJD", "full wave", "fuzz soft clip"];

/// Surge XT's Distortion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeDistortion {
    /// The model, an index into Surge's menu.
    pub model: usize,
    /// Whether the high cuts before and after the shape are on.
    pub pre_cut: bool,
    pub post_cut: bool,
    pub controls: Controls,
}

impl SurgeDistortion {
    pub const AUDIO: usize = 0;
    pub const PRE_GAIN: usize = 1;
    pub const PRE_FREQUENCY: usize = 2;
    pub const PRE_BANDWIDTH: usize = 3;
    pub const PRE_HIGH_CUT: usize = 4;
    pub const DRIVE: usize = 5;
    pub const FEEDBACK: usize = 6;
    pub const POST_GAIN: usize = 7;
    pub const POST_FREQUENCY: usize = 8;
    pub const POST_BANDWIDTH: usize = 9;
    pub const POST_HIGH_CUT: usize = 10;
    pub const GAIN: usize = 11;
}

impl Default for SurgeDistortion {
    /// Surge's Distortion as it comes when chosen, its Init snapshot: Soft at 0 dB, the bands
    /// flat, the high cuts on at 38.42 and 30.54 semitones over 440 Hz.
    fn default() -> Self {
        Self {
            model: 0,
            pre_cut: true,
            post_cut: true,
            controls: Controls {
                pre_gain: 0.0,
                pre_frequency: hertz_of(3.817_86),
                pre_bandwidth: 1.944_644,
                pre_high_cut: hertz_of(38.421_448),
                drive: 0.0,
                feedback: 0.0,
                post_gain: 0.0,
                post_frequency: hertz_of(3.0),
                post_bandwidth: 2.031_25,
                post_high_cut: hertz_of(30.535_736),
                gain: 0.0,
            },
        }
    }
}

struct DistortionVoice(Distortion);

fn octaves(name: &'static str, rest: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds).unit("octaves").range(0.0, 5.0)
}

impl ModuleSpec for SurgeDistortion {
    fn name(&self) -> &'static str {
        "distortion XT"
    }

    fn short_name(&self) -> &'static str {
        "distortion XT"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "model",
                value: SettingValue::Choice { chosen: self.model.min(MODEL_NAMES.len() - 1), options: MODEL_NAMES },
            },
            Setting { category: "", name: "pre high cut", value: SettingValue::Switch(self.pre_cut) },
            Setting { category: "", name: "post high cut", value: SettingValue::Switch(self.post_cut) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "model" => changed.model = change.choice(MODEL_NAMES)?,
            "pre high cut" => changed.pre_cut = change.switch()?,
            "post high cut" => changed.post_cut = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = self.controls;
        vec![
            Input::audio("audio"),
            surge_db("pre gain", c.pre_gain, -144.0, 144.0),
            surge_hertz("pre frequency", c.pre_frequency),
            octaves("pre bandwidth", c.pre_bandwidth),
            surge_hertz("pre high cut", c.pre_high_cut).used(self.pre_cut),
            surge_db("drive", c.drive, -120.0, 120.0),
            bipolar("feedback", c.feedback),
            surge_db("post gain", c.post_gain, -144.0, 144.0),
            surge_hertz("post frequency", c.post_frequency),
            octaves("post bandwidth", c.post_bandwidth),
            surge_hertz("post high cut", c.post_high_cut).used(self.post_cut),
            surge_db("gain", c.gain, -24.0, 24.0),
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
        Each::<DistortionVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let model = MODELS[self.model.min(MODELS.len() - 1)];
        let (cuts, rate) = ((self.pre_cut, self.post_cut), config.sample_rate);
        Each::build(numbering.count, move || DistortionVoice(Distortion::new(model, cuts, rate)))
    }
}

impl Voice for DistortionVoice {
    /// A voice let go, or heard again after standing still, begins afresh.
    fn ended(&mut self) {
        self.0 = self.0.fresh();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type D = SurgeDistortion;
        let sound = inputs.stereo(D::AUDIO);
        let ports: [&[f32]; 11] = std::array::from_fn(|i| inputs.mono(D::PRE_GAIN + i));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let v = |i: usize| ports[i][at];
            let c = Controls {
                pre_gain: v(0),
                pre_frequency: v(1),
                pre_bandwidth: v(2),
                pre_high_cut: v(3),
                drive: v(4),
                feedback: v(5),
                post_gain: v(6),
                post_frequency: v(7),
                post_bandwidth: v(8),
                post_high_cut: v(9),
                gain: v(10),
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &c);
        }
    }
}
