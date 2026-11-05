//! The conditioner: Surge XT's Conditioner, a bass and a treble band, a stereo width with a
//! low cut on the side, a balance, and a limiter that looks ahead 128 samples. The arithmetic is
//! calmsynth_dsp::surge::conditioner; here are the module's ports. It is global when made, and
//! late by the limiter's 128 samples, which it declares.
//!
//! For the importer, Surge's parameters map so:
//!
//! * Bass and Treble (-12 to 12 dB, deactivatable): the bass and treble inputs in dB, the same
//!   number; deactivated is the setting of the same name off.
//! * Width and Balance (-100 to 100%): the inputs, -1 to 1.
//! * Side Low Cut (semitones from 440 Hz, -60 to 70, deactivatable): the side low cut input in
//!   hertz, 440 * 2^(v / 12); deactivated (as Surge's Init has it) is the side low cut setting
//!   off.
//! * Threshold (-48 to 0 dB), Gain (-48 to 0 dB): the inputs, the same number.
//! * Attack Rate and Release Rate (-100 to 100%): the inputs, -1 to 1.
//!
//! Where it differs from Surge: frequencies in hertz; the limiter's reciprocal exact; it always
//! runs, where Surge stops an effect some blocks after its input falls silent; no meters.
//!
//! Tested in dsp/src/surge/conditioner.rs (a quiet sound passes late and unchanged, a loud one
//! is brought down, a width of 0 is mono) and testing/tests/surge_eq_tone.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::conditioner::{Conditioner, Controls, LOOKAHEAD, Switches};

use super::eq::{bipolar, hertz_of, surge_db, surge_hertz};
use crate::document::EditError;
use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge XT's Conditioner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeConditioner {
    pub switches: Switches,
    pub controls: Controls,
}

impl SurgeConditioner {
    pub const AUDIO: usize = 0;
    pub const BASS: usize = 1;
    pub const TREBLE: usize = 2;
    pub const WIDTH: usize = 3;
    pub const BALANCE: usize = 4;
    pub const THRESHOLD: usize = 5;
    pub const ATTACK: usize = 6;
    pub const RELEASE: usize = 7;
    pub const GAIN: usize = 8;
    pub const SIDE_CUT: usize = 9;
}

impl Default for SurgeConditioner {
    /// Surge's Conditioner as it comes when chosen, its Init snapshot: flat, full width, the
    /// threshold at -6 dB, the side's low cut off at 13.75 Hz.
    fn default() -> Self {
        Self {
            switches: Switches { bass: true, treble: true, side_cut: false },
            controls: Controls {
                bass: 0.0,
                treble: 0.0,
                width: 1.0,
                balance: 0.0,
                side_cut: hertz_of(-60.0),
                threshold: -6.0,
                attack: 0.0,
                release: 0.0,
                gain: 0.0,
            },
        }
    }
}

struct ConditionerVoice(Conditioner);

impl ModuleSpec for SurgeConditioner {
    fn name(&self) -> &'static str {
        "effects/surge xt/conditioner"
    }

    fn short_name(&self) -> &'static str {
        "conditioner"
    }

    fn settings(&self) -> Vec<Setting> {
        let s = self.switches;
        vec![
            Setting { category: "", name: "bass", value: SettingValue::Switch(s.bass) },
            Setting { category: "", name: "treble", value: SettingValue::Switch(s.treble) },
            Setting { category: "", name: "side low cut", value: SettingValue::Switch(s.side_cut) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "bass" => changed.switches.bass = change.switch()?,
            "treble" => changed.switches.treble = change.switch()?,
            "side low cut" => changed.switches.side_cut = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let (c, s) = (self.controls, self.switches);
        vec![
            Input::audio("audio"),
            surge_db("bass", c.bass, -12.0, 12.0).used(s.bass),
            surge_db("treble", c.treble, -12.0, 12.0).used(s.treble),
            bipolar("width", c.width),
            bipolar("balance", c.balance),
            surge_db("threshold", c.threshold, -48.0, 0.0),
            bipolar("attack rate", c.attack),
            bipolar("release rate", c.release),
            surge_db("gain", c.gain, -48.0, 0.0),
            surge_hertz("side low cut", c.side_cut).used(s.side_cut),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        LOOKAHEAD
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ConditionerVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (switches, rate) = (self.switches, config.sample_rate);
        Each::build(numbering.count, move || ConditionerVoice(Conditioner::new(switches, rate)))
    }
}

impl Voice for ConditionerVoice {
    /// A voice let go, or heard again after standing still, begins afresh.
    fn ended(&mut self) {
        self.0 = self.0.fresh();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type C = SurgeConditioner;
        let sound = inputs.stereo(C::AUDIO);
        let [bass, treble, width, balance, threshold, attack, release, gain, side] =
            [C::BASS, C::TREBLE, C::WIDTH, C::BALANCE, C::THRESHOLD, C::ATTACK, C::RELEASE, C::GAIN, C::SIDE_CUT]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let c = Controls {
                bass: bass[at],
                treble: treble[at],
                width: width[at],
                balance: balance[at],
                side_cut: side[at],
                threshold: threshold[at],
                attack: attack[at],
                release: release[at],
                gain: gain[at],
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &c);
        }
    }
}
