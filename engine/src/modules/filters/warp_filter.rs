//! The cutoff warp and resonance warp filters, Jatin Chowdhury's, ported from Surge XT's
//! sst-filters CutoffWarp.h and ResonanceWarp.h: two modules, as Surge names two filters, sharing
//! one arithmetic (calmsynth_dsp::surge::warp). Surge lists each under five menus, low pass, high
//! pass, notch, band pass, and its effects for the allpass (fut_cutoffwarp_lp, _hp, _n, _bp, _ap;
//! fut_resonancewarp_ likewise); they are one filter read five ways, so here each is one module
//! with a response. Surge's subtypes are a stage count and a saturator packed together; here they
//! are two settings, stages 1 to 4 and the saturator: tanh, soft clip, or OJD for the cutoff warp,
//! tanh or soft clip for the resonance warp.
//!
//! Each runs at twice the host's rate with Surge's coefficient smoothing (super::surge_unit).
//!
//! For the importer: the cutoff is hertz, Surge's cutoff c in semitones from 440 Hz being
//! 440 * 2^(c / 12); the resonance is Surge's, 0 to 1. The response is the type (lp, hp, n, bp,
//! ap in that order); Surge's subtype s is stages s % 4 + 1 and saturator s / 4 (0 tanh, 1 soft
//! clip, 2 OJD). Key tracking is Surge's keytrack about A 440.
//!
//! Tested in dsp/src/surge/warp.rs and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::warp::{Saturator, Warp, WarpResponse, WarpSetup, WarpState};

use super::surge_unit::UnitVoice;
use super::{analog_inputs, tracking_setting};
use crate::document::EditError;
use crate::module::{Each, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

pub const WARP_RESPONSES: &[&str] = &["low pass", "high pass", "notch", "band pass", "allpass"];
pub const CUTOFF_WARP_SATURATORS: &[&str] = &["tanh", "soft clip", "OJD"];
pub const RESONANCE_WARP_SATURATORS: &[&str] = &["tanh", "soft clip"];

/// A warp filter: a new one is a low pass of one stage, tanh, at Surge's 523 Hz without
/// resonance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WarpFilter {
    pub warp: Warp,
    pub response: usize,
    pub stages: usize,
    pub saturator: usize,
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl WarpFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;

    pub fn new(warp: Warp) -> Self {
        Self { warp, response: 0, stages: 1, saturator: 0, cutoff: 523.25, resonance: 0.0, tracking: 0.0 }
    }

    fn saturators(&self) -> &'static [&'static str] {
        match self.warp {
            Warp::Cutoff => CUTOFF_WARP_SATURATORS,
            Warp::Resonance => RESONANCE_WARP_SATURATORS,
        }
    }

    pub fn setup(&self) -> WarpSetup {
        use WarpResponse::*;
        WarpSetup {
            warp: self.warp,
            response: [LowPass, HighPass, Notch, BandPass, AllPass][self.response.min(4)],
            stages: self.stages.clamp(1, 4),
            saturator: [Saturator::Tanh, Saturator::SoftClip, Saturator::Ojd][self.saturator.min(self.saturators().len() - 1)],
        }
    }
}

impl ModuleSpec for WarpFilter {
    fn name(&self) -> &'static str {
        match self.warp {
            Warp::Cutoff => "cutoff warp filter",
            Warp::Resonance => "resonance warp filter",
        }
    }

    fn short_name(&self) -> &'static str {
        match self.warp {
            Warp::Cutoff => "cutoff warp",
            Warp::Resonance => "resonance warp",
        }
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice { chosen: self.response.min(4), options: WARP_RESPONSES },
            },
            Setting {
                category: "",
                name: "stages",
                value: SettingValue::Whole { value: self.stages.clamp(1, 4) as i64, least: 1, most: 4 },
            },
            Setting {
                category: "",
                name: "saturator",
                value: SettingValue::Choice {
                    chosen: self.saturator.min(self.saturators().len() - 1),
                    options: self.saturators(),
                },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.response = change.choice(WARP_RESPONSES)?,
            "stages" => changed.stages = change.whole(1, 4)? as usize,
            "saturator" => changed.saturator = change.choice(self.saturators())?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        analog_inputs(self.cutoff, self.resonance)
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
        Each::<UnitVoice<WarpState>>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let setup = self.setup();
        Each::build(numbering.count, || UnitVoice::<WarpState>::new(setup, self.tracking, None, config.sample_rate))
    }
}
