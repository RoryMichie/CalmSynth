//! The mid-side tool: Surge XT's Mid-Side Tool, the sound taken apart into mid and side, each
//! with a low cut, a peaking band, a high cut, and a gain of its own, put back together, and
//! balanced. Global when made, and not late. The arithmetic is
//! calmsynth_dsp::surge::effects::ms_tool.
//!
//! How each control maps to Surge's stored value, for the importer:
//!
//! * matrix (setting): Surge's Matrix, 0 L-R > M-S > L-R, 1 L-R > M-S, 2 M-S > L-R.
//! * mid low cut, mid band frequency, mid high cut, and the side's: hertz, 440 * 2^(v / 12) of
//!   Surge's semitones v. Each cut's and band's deactivation is a switch setting ("mid low cut",
//!   "mid band", ...), on where Surge's is not deactivated; Surge's band frequency follows its
//!   gain's deactivation.
//! * mid band gain, side band gain: dB as Surge's, -24 to 24.
//! * mid gain, side gain: dB as Surge's, -48 to 12.
//! * balance: Surge's -100 to 100 percent as -1 to 1.
//!
//! Where it differs from Surge: nothing but units (calmsynth_dsp has the left side's start upside
//! down, kept from Surge). Tested in calmsynth_dsp and testing/tests/surge_effects.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::effects::ms_tool::{Controls, Matrix, MsTool, Switches};

use super::fx_ports::{audible, decibels};
use crate::document::EditError;
use crate::module::{
    Combines, EngineConfig, Each, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const MATRICES: &[&str] = &["L-R > M-S > L-R", "L-R > M-S", "M-S > L-R"];
const SWITCHES: [&str; 6] = ["mid low cut", "mid band", "mid high cut", "side low cut", "side band", "side high cut"];

/// The mid-side tool.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SurgeMsTool {
    pub switches: Switches,
    pub controls: Controls,
}

impl SurgeMsTool {
    pub const AUDIO: usize = 0;
    pub const MID_LOW_CUT: usize = 1;
    pub const MID_BAND_GAIN: usize = 2;
    pub const MID_BAND_FREQUENCY: usize = 3;
    pub const MID_HIGH_CUT: usize = 4;
    pub const SIDE_LOW_CUT: usize = 5;
    pub const SIDE_BAND_GAIN: usize = 6;
    pub const SIDE_BAND_FREQUENCY: usize = 7;
    pub const SIDE_HIGH_CUT: usize = 8;
    pub const MID_GAIN: usize = 9;
    pub const SIDE_GAIN: usize = 10;
    pub const BALANCE: usize = 11;

    fn switch(&mut self, index: usize) -> &mut bool {
        let s = &mut self.switches;
        match index {
            0 => &mut s.mid_low_cut,
            1 => &mut s.mid_band,
            2 => &mut s.mid_high_cut,
            3 => &mut s.side_low_cut,
            4 => &mut s.side_band,
            _ => &mut s.side_high_cut,
        }
    }
}

struct MsToolVoice {
    tool: MsTool,
    switches: Switches,
    rests: Controls,
}

impl ModuleSpec for SurgeMsTool {
    fn name(&self) -> &'static str {
        "mixing/surge xt/mid-side tool"
    }

    fn settings(&self) -> Vec<Setting> {
        let chosen = match self.switches.matrix {
            Matrix::Through => 0,
            Matrix::Encode => 1,
            Matrix::Decode => 2,
        };
        let mut settings =
            vec![Setting { category: "", name: "matrix", value: SettingValue::Choice { chosen, options: MATRICES } }];
        let mut copy = *self;
        for (i, name) in SWITCHES.iter().enumerate() {
            settings.push(Setting { category: "", name, value: SettingValue::Switch(*copy.switch(i)) });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        if name == "matrix" {
            changed.switches.matrix = [Matrix::Through, Matrix::Encode, Matrix::Decode][change.choice(MATRICES)?];
        } else if let Some(i) = SWITCHES.iter().position(|&s| s == name) {
            *changed.switch(i) = change.switch()?;
        } else {
            return Err(EditError::NoSuchSetting);
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let (c, on) = (&self.controls, &self.switches);
        vec![
            Input::audio("audio"),
            audible("mid low cut", c.mid_low_cut).used(on.mid_low_cut),
            decibels("mid band gain", c.mid_band_gain, -24.0, 24.0).used(on.mid_band),
            audible("mid band frequency", c.mid_band_frequency).used(on.mid_band),
            audible("mid high cut", c.mid_high_cut).used(on.mid_high_cut),
            audible("side low cut", c.side_low_cut).used(on.side_low_cut),
            decibels("side band gain", c.side_band_gain, -24.0, 24.0).used(on.side_band),
            audible("side band frequency", c.side_band_frequency).used(on.side_band),
            audible("side high cut", c.side_high_cut).used(on.side_high_cut),
            decibels("mid gain", c.mid_gain, -48.0, 12.0),
            decibels("side gain", c.side_gain, -48.0, 12.0),
            Input::parameter("balance", c.balance, Combines::Adds).range(-1.0, 1.0),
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
        Each::<MsToolVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MsToolVoice {
            tool: MsTool::new(config.sample_rate, &self.controls),
            switches: self.switches,
            rests: self.controls,
        })
    }
}

impl Voice for MsToolVoice {
    fn ended(&mut self) {
        self.tool.reset(&self.rests);
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type S = SurgeMsTool;
        let sound = inputs.stereo(S::AUDIO);
        let ports = [
            S::MID_LOW_CUT,
            S::MID_BAND_GAIN,
            S::MID_BAND_FREQUENCY,
            S::MID_HIGH_CUT,
            S::SIDE_LOW_CUT,
            S::SIDE_BAND_GAIN,
            S::SIDE_BAND_FREQUENCY,
            S::SIDE_HIGH_CUT,
            S::MID_GAIN,
            S::SIDE_GAIN,
            S::BALANCE,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let c = Controls {
                mid_low_cut: ports[0][at],
                mid_band_gain: ports[1][at],
                mid_band_frequency: ports[2][at],
                mid_high_cut: ports[3][at],
                side_low_cut: ports[4][at],
                side_band_gain: ports[5][at],
                side_band_frequency: ports[6][at],
                side_high_cut: ports[7][at],
                mid_gain: ports[8][at],
                side_gain: ports[9][at],
                balance: ports[10][at],
            };
            let [l, r] = self.tool.next([sound[0][at], sound[1][at]], &c, &self.switches);
            left[at] = l;
            right[at] = r;
        }
    }
}
