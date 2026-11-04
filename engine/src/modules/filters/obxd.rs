//! The OB-Xd filters, ported from Surge XT's sst-filters OBXDFilter.h: three modules, as Surge's
//! menu has three entries, sharing one arithmetic (calmsynth_dsp::surge::obxd).
//!
//! * The OB-Xd 12 dB filter, Surge's "OB-Xd 12 dB" under each of its low pass, band pass, high
//!   pass, and notch menus (fut_obxd_2pole_lp, _bp, _hp, _n), its subtypes standard and pushed a
//!   switch. Surge's four types are one filter read four ways, so here they are one module with a
//!   response; and as the OB-Xd's own filter slides from low pass through notch to high pass,
//!   morph is a fifth, its multimode an input (Surge's synth never reaches it).
//! * The OB-Xd 24 dB filter, Surge's "OB-Xd 24 dB" (fut_obxd_4pole), its slopes 6, 12, 18, and
//!   24 dB, 24 dB legacy (Surge 1's), and morph, which Surge's code has and its synth does not
//!   reach: the pole morph input slides from 6 dB at 0 to 24 dB at 1.
//! * The Xpander filter, Surge's "Xpander" under Multi (fut_obxd_xpander), its fifteen modes.
//!
//! The 24 dB and the Xpander are the same 4-pole read differently; they are two modules because
//! Surge shows them as two, and its presets name them so.
//!
//! Each runs at twice the host's rate with Surge's coefficient smoothing (super::surge_unit).
//!
//! For the importer: the cutoff is hertz, Surge's cutoff c in semitones from 440 Hz being
//! 440 * 2^(c / 12); the resonance is Surge's, 0 to 1. The 12 dB response is the type (lp, bp,
//! hp, n) and pushed its subtype 1; the 24 dB slope is its subtype 0 to 4 in order; the Xpander's
//! mode is its subtype 0 to 14 in order: LP1, LP2, LP3, LP4, HP1, HP2, HP3, BP2, BP4, N2, PH3,
//! HP2+LP1, HP3+LP1, N2+LP1, PH3+LP1. Key tracking is Surge's keytrack (0 to 1, 1 an octave an
//! octave) about A 440 where Surge's is about its keytrack root.
//!
//! Tested in dsp/src/surge/obxd.rs and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::obxd::{FourPoleMode, Obxd, ObxdState, TwoPoleMode};

use super::surge_unit::UnitVoice;
use super::{analog_inputs, tracking_setting};
use crate::document::EditError;
use crate::module::{Combines, Each, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Which of the three.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObxdPoles {
    Twelve,
    TwentyFour,
    Xpander,
}

pub const OBXD_12_RESPONSES: &[&str] = &["low pass", "band pass", "high pass", "notch", "morph"];
pub const OBXD_24_SLOPES: &[&str] = &["6 dB", "12 dB", "18 dB", "24 dB", "24 dB legacy", "morph"];
pub const XPANDER_MODES: &[&str] = &[
    "low pass 6 dB",
    "low pass 12 dB",
    "low pass 18 dB",
    "low pass 24 dB",
    "high pass 6 dB",
    "high pass 12 dB",
    "high pass 18 dB",
    "band pass 12 dB",
    "band pass 24 dB",
    "notch",
    "phaser",
    "high pass 12 dB and low pass 6 dB",
    "high pass 18 dB and low pass 6 dB",
    "notch and low pass 6 dB",
    "phaser and low pass 6 dB",
];

/// An OB-Xd filter: a new one is low pass, standard, at Surge's 523 Hz without resonance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObxdFilter {
    pub poles: ObxdPoles,
    /// The response, slope, or mode, an index into the list for `poles`.
    pub mode: usize,
    pub pushed: bool,
    pub cutoff: f32,
    pub resonance: f32,
    /// The 12 dB's multimode or the 24 dB's pole morph, 0 to 1.
    pub morph: f32,
    pub tracking: f64,
}

impl ObxdFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;
    pub const MORPH: usize = 3;

    pub fn new(poles: ObxdPoles) -> Self {
        Self { poles, mode: 0, pushed: false, cutoff: 523.25, resonance: 0.0, morph: 0.0, tracking: 0.0 }
    }

    fn modes(&self) -> &'static [&'static str] {
        match self.poles {
            ObxdPoles::Twelve => OBXD_12_RESPONSES,
            ObxdPoles::TwentyFour => OBXD_24_SLOPES,
            ObxdPoles::Xpander => XPANDER_MODES,
        }
    }

    fn setting_name(&self) -> &'static str {
        match self.poles {
            ObxdPoles::Twelve => "response",
            ObxdPoles::TwentyFour => "slope",
            ObxdPoles::Xpander => "mode",
        }
    }

    fn morphs(&self) -> bool {
        self.poles != ObxdPoles::Xpander && self.mode == self.modes().len() - 1
    }

    /// What the arithmetic is to be.
    pub fn setup(&self) -> Obxd {
        use FourPoleMode::*;
        let mode = self.mode.min(self.modes().len() - 1);
        match self.poles {
            ObxdPoles::Twelve => Obxd::TwoPole(
                [TwoPoleMode::LowPass, TwoPoleMode::BandPass, TwoPoleMode::HighPass, TwoPoleMode::Notch, TwoPoleMode::Morph]
                    [mode],
                self.pushed,
            ),
            ObxdPoles::TwentyFour => Obxd::FourPole([Lp6, Lp12, Lp18, Lp24, Lp24Broken, Morph][mode]),
            ObxdPoles::Xpander => Obxd::FourPole(
                [Lp6, Lp12, Lp18, Lp24, Hp1, Hp2, Hp3, Bp2, Bp4, N2, Ph3, Hp2Lp1, Hp3Lp1, N2Lp1, Ph3Lp1][mode],
            ),
        }
    }
}

impl ModuleSpec for ObxdFilter {
    fn name(&self) -> &'static str {
        match self.poles {
            ObxdPoles::Twelve => "OB-Xd 12 dB filter",
            ObxdPoles::TwentyFour => "OB-Xd 24 dB filter",
            ObxdPoles::Xpander => "Xpander filter",
        }
    }

    fn short_name(&self) -> &'static str {
        match self.poles {
            ObxdPoles::Xpander => "Xpander",
            _ => "OB-Xd",
        }
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![Setting {
            category: "",
            name: self.setting_name(),
            value: SettingValue::Choice { chosen: self.mode.min(self.modes().len() - 1), options: self.modes() },
        }];
        if self.poles == ObxdPoles::Twelve {
            settings.push(Setting { category: "", name: "pushed", value: SettingValue::Switch(self.pushed) });
        }
        settings.push(tracking_setting(self.tracking));
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            _ if name == self.setting_name() => changed.mode = change.choice(self.modes())?,
            "pushed" if self.poles == ObxdPoles::Twelve => changed.pushed = change.switch()?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = analog_inputs(self.cutoff, self.resonance);
        match self.poles {
            ObxdPoles::Twelve => inputs.push(
                Input::parameter("multimode", self.morph, Combines::Adds).nudged_by(0.05).used(self.morphs()),
            ),
            ObxdPoles::TwentyFour => inputs.push(
                Input::parameter("pole morph", self.morph, Combines::Adds).nudged_by(0.05).used(self.morphs()),
            ),
            ObxdPoles::Xpander => {}
        }
        inputs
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
        Each::<UnitVoice<ObxdState>>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let setup = self.setup();
        let extra: Option<fn(f32) -> f32> = (self.poles != ObxdPoles::Xpander).then_some(|x| x);
        Each::build(numbering.count, || UnitVoice::<ObxdState>::new(setup, self.tracking, extra, config.sample_rate))
    }
}
