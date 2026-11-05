//! The bonsai: Surge XT's Bonsai, a tape-ish saturator with a distorting bass boost before
//! it, a hiss that answers the sound's transients, and a dull that ages it. The arithmetic is
//! calmsynth_dsp::surge::bonsai; here are the module's ports. It is global when made, and not
//! late.
//!
//! For the importer, Surge's parameters map so:
//!
//! * 0, Input Gain (-24 to 24 dB): the input gain, the same number.
//! * 1, Bass Boost Amount (-24 to 24 dB, extendable to three times): the bass boost, the stored
//!   value, times 3 where extended (so -72 to 72 dB). Its deform type is the bass routing
//!   setting: 0 Stereo, 1 Mono.
//! * 2, Bass Distort (0 to 100%): 0 to 1.
//! * 3, Bias Filter (0 Tilt, 1 Pull Mids): the bias filter setting.
//! * 4, Saturation Type (0 Gentle, 1 Normal, 2 Hard, 3 Harsh): the saturation type setting.
//! * 5, Saturation Amount (0 to 100%): 0 to 1.
//! * 6, Noise Sensitivity (0 to 100%): 0 to 1. 7, Noise Gain (-24 to 24 dB): the same number.
//! * 8, Dull (0 to 100%): 0 to 1. 9, Output Gain (-24 to 24 dB): the same number.
//! * 10, Mix (0 to 100%): 0 to 1.
//!
//! It rests at Surge's Init snapshot for Bonsai: a bass boost of -6 dB, a quarter distortion,
//! Tilt and Gentle, half saturation, half sensitivity, the noise at 0 dB, a quarter dull, all
//! wet.
//!
//! Where it differs from Surge: nothing the importer needs.
//!
//! Tested in dsp/src/surge/bonsai.rs and testing/tests/surge_eq_tone.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::bonsai::{Bias, Bonsai, Clip, Controls};

use super::eq::{percent, surge_db};
use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const ROUTINGS: &[&str] = &["stereo", "mono"];
const BIASES: &[&str] = &["tilt", "pull mids"];
const TYPES: &[&str] = &["gentle", "normal", "hard", "harsh"];

/// Surge XT's Bonsai.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeBonsai {
    /// Whether the bass boost is of the mid (and added to the left alone, as Surge's is).
    pub mono_bass: bool,
    pub bias: Bias,
    pub clip: Clip,
    pub controls: Controls,
}

impl SurgeBonsai {
    pub const AUDIO: usize = 0;
    pub const GAIN_IN: usize = 1;
    pub const BASS_BOOST: usize = 2;
    pub const BASS_DISTORT: usize = 3;
    pub const SATURATION: usize = 4;
    pub const NOISE_SENSITIVITY: usize = 5;
    pub const NOISE_GAIN: usize = 6;
    pub const DULL: usize = 7;
    pub const GAIN_OUT: usize = 8;
    pub const MIX: usize = 9;
}

impl Default for SurgeBonsai {
    /// Surge's Init snapshot for Bonsai.
    fn default() -> Self {
        Self {
            mono_bass: false,
            bias: Bias::Tilt,
            clip: Clip::Gentle,
            controls: Controls {
                gain_in: 0.0,
                bass_boost: -6.0,
                bass_distort: 0.25,
                saturation: 0.5,
                noise_sensitivity: 0.5,
                noise_gain: 0.0,
                dull: 0.25,
                gain_out: 0.0,
                mix: 1.0,
            },
        }
    }
}

fn bias_index(b: Bias) -> usize {
    match b {
        Bias::Tilt => 0,
        Bias::PullMids => 1,
    }
}

fn clip_index(c: Clip) -> usize {
    match c {
        Clip::Gentle => 0,
        Clip::Normal => 1,
        Clip::Hard => 2,
        Clip::Harsh => 3,
    }
}

struct BonsaiVoice(Bonsai);

impl ModuleSpec for SurgeBonsai {
    fn name(&self) -> &'static str {
        "effects/surge xt/bonsai"
    }

    fn short_name(&self) -> &'static str {
        "bonsai"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "bass routing",
                value: SettingValue::Choice { chosen: usize::from(self.mono_bass), options: ROUTINGS },
            },
            Setting {
                category: "",
                name: "bias filter",
                value: SettingValue::Choice { chosen: bias_index(self.bias), options: BIASES },
            },
            Setting {
                category: "",
                name: "saturation type",
                value: SettingValue::Choice { chosen: clip_index(self.clip), options: TYPES },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "bass routing" => changed.mono_bass = change.choice(ROUTINGS)? == 1,
            "bias filter" => {
                changed.bias = if change.choice(BIASES)? == 1 { Bias::PullMids } else { Bias::Tilt };
            }
            "saturation type" => {
                changed.clip = match change.choice(TYPES)? {
                    0 => Clip::Gentle,
                    1 => Clip::Normal,
                    2 => Clip::Hard,
                    _ => Clip::Harsh,
                };
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = self.controls;
        vec![
            Input::audio("audio"),
            surge_db("input gain", c.gain_in, -24.0, 24.0),
            surge_db("bass boost", c.bass_boost, -72.0, 72.0),
            percent("bass distort", c.bass_distort),
            percent("saturation", c.saturation),
            percent("noise sensitivity", c.noise_sensitivity),
            surge_db("noise gain", c.noise_gain, -24.0, 24.0),
            percent("dull", c.dull),
            surge_db("output gain", c.gain_out, -24.0, 24.0),
            percent("mix", c.mix),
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
        Each::<BonsaiVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (mono, bias, clip, rate) = (self.mono_bass, self.bias, self.clip, config.sample_rate);
        Each::build(numbering.count, move || BonsaiVoice(Bonsai::new(mono, bias, clip, rate)))
    }
}

impl Voice for BonsaiVoice {
    /// A voice let go, or heard again after standing still, begins afresh.
    fn ended(&mut self) {
        self.0 = self.0.fresh();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type T = SurgeBonsai;
        let sound = inputs.stereo(T::AUDIO);
        let ports: [&[f32]; 9] = std::array::from_fn(|i| inputs.mono(T::GAIN_IN + i));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let v = |i: usize| ports[i][at];
            let c = Controls {
                gain_in: v(0),
                bass_boost: v(1),
                bass_distort: v(2),
                saturation: v(3),
                noise_sensitivity: v(4),
                noise_gain: v(5),
                dull: v(6),
                gain_out: v(7),
                mix: v(8),
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &c);
        }
    }
}
