//! The treemonster: Surge XT's Treemonster, a pitch tracker that plays a sine at the pitch it
//! hears, shaped by the sound's envelope or ring-modulating the sound. The arithmetic is
//! calmsynth_dsp::surge::treemonster; here are the module's ports. It is global when made, and not
//! late.
//!
//! For the importer, Surge's parameters map so (by index, as Surge's labels for 2 and 3 are
//! swapped, the high pass shown as High Cut and the low pass as Low Cut):
//!
//! * 0, Threshold (-96 to 0 dB): the same number.
//! * 1, Speed (0 to 100%): 0 to 1.
//! * 2, tm_hp, the detection's high pass (semitones from 440 Hz, deactivatable): the low cut input
//!   in hertz, 440 * 2^(v / 12), and the low cut setting off where deactivated.
//! * 3, tm_lp, its low pass: the high cut input and setting likewise.
//! * 4, Pitch (semitones): the same number. 5, Ring Modulation (0 to 100%): 0 to 1.
//! * 6, Width (-100 to 100%): the width input, -1 to 1, which Surge takes as dB of the side.
//! * 7, Mix (0 to 100%): 0 to 1.
//!
//! Where it differs from Surge: frequencies in hertz.
//!
//! Tested in dsp/src/surge/treemonster.rs (a sine is tracked to its pitch and followed in level;
//! below the threshold nothing is taken) and testing/tests/surge_eq_tone.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::treemonster::{Controls, Treemonster};

use super::eq::{bipolar, hertz_of, percent, surge_db, surge_hertz};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge XT's Treemonster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeTreemonster {
    /// Whether the detection's low cut and high cut are on.
    pub low_cut_on: bool,
    pub high_cut_on: bool,
    pub controls: Controls,
}

impl SurgeTreemonster {
    pub const AUDIO: usize = 0;
    pub const THRESHOLD: usize = 1;
    pub const SPEED: usize = 2;
    pub const LOW_CUT: usize = 3;
    pub const HIGH_CUT: usize = 4;
    pub const PITCH: usize = 5;
    pub const RING: usize = 6;
    pub const WIDTH: usize = 7;
    pub const MIX: usize = 8;
}

impl Default for SurgeTreemonster {
    /// Surge's Init snapshot: the threshold at -24 dB, half speed, the cuts open at 13.75 Hz and
    /// 25,087.71 Hz, the sine at the pitch heard, half ring modulation, full width, all wet.
    fn default() -> Self {
        Self {
            low_cut_on: true,
            high_cut_on: true,
            controls: Controls {
                threshold: -24.0,
                speed: 0.5,
                low_cut: hertz_of(-60.0),
                high_cut: hertz_of(70.0),
                pitch: 0.0,
                ring: 0.5,
                width: 1.0,
                mix: 1.0,
            },
        }
    }
}

struct TreemonsterVoice(Treemonster);

impl ModuleSpec for SurgeTreemonster {
    fn name(&self) -> &'static str {
        "effects/surge xt/treemonster"
    }

    fn short_name(&self) -> &'static str {
        "treemonster"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "low cut", value: SettingValue::Switch(self.low_cut_on) },
            Setting { category: "", name: "high cut", value: SettingValue::Switch(self.high_cut_on) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "low cut" => changed.low_cut_on = change.switch()?,
            "high cut" => changed.high_cut_on = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = self.controls;
        vec![
            Input::audio("audio"),
            surge_db("threshold", c.threshold, -96.0, 0.0),
            percent("speed", c.speed),
            surge_hertz("low cut", c.low_cut).used(self.low_cut_on),
            surge_hertz("high cut", c.high_cut).used(self.high_cut_on),
            Input::parameter("pitch", c.pitch, Combines::Adds).unit("semitones").range(-60.0, 60.0).nudged_by(1.0),
            percent("ring modulation", c.ring),
            bipolar("width", c.width),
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
        Each::<TreemonsterVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (cuts, rate) = ((self.low_cut_on, self.high_cut_on), config.sample_rate);
        Each::build(numbering.count, move || TreemonsterVoice(Treemonster::new(cuts, rate)))
    }
}

impl Voice for TreemonsterVoice {
    /// A voice let go, or heard again after standing still, begins afresh.
    fn ended(&mut self) {
        self.0 = self.0.fresh();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type T = SurgeTreemonster;
        let sound = inputs.stereo(T::AUDIO);
        let ports: [&[f32]; 8] = std::array::from_fn(|i| inputs.mono(T::THRESHOLD + i));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let v = |i: usize| ports[i][at];
            let c = Controls {
                threshold: v(0),
                speed: v(1),
                low_cut: v(2),
                high_cut: v(3),
                pitch: v(4),
                ring: v(5),
                width: v(6),
                mix: v(7),
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &c);
        }
    }
}
