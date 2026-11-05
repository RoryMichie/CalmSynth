//! The vintage ladder: Surge XT's "Lowpass - Vintage Ladder" (fut_vintageladder), three models of
//! the Moog ladder Surge adapted from the MoogLadders collection: type 1, Miller Puckette's
//! Runge-Kutta solution of the ladder's equations; type 2, Huovilainen's 2004 model as Victor
//! Lazzarini wrote it for Csound; type 3, Huovilainen's improved 2010 model. Each may compensate
//! the bass a ladder's resonance takes away. The arithmetic is calmsynth_dsp::surge::ladders; it
//! runs as every Surge filter here runs (sxt_filter.rs): at twice the rate between Surge's
//! halfbands, its coefficients once every 32 samples counted from the voice, eased across each
//! block.
//!
//! The controls, for the importer: cutoff in semitones from 440 Hz, Surge's cutoff (held from 5 Hz
//! to 0.3 of the twice rate, as Surge holds it); key tracking a share of the note's distance from
//! the A at 440 Hz, Surge's keytrack (an importer adds keytrack × (69 − root key) semitones to the
//! cutoff); resonance 0 to 1, Surge's 0% to 100%. Surge's subtype s is the model s / 2 (type 1, 2,
//! 3) and gain compensation on where s is odd.
//!
//! Tested in calmsynth_dsp::surge::ladders, and in testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::ladders::{Vintage, VintageLadder as Design};

use calmsynth_dsp::surge::filter_types::Model;

use super::surge_unit::{AUDIO, CUTOFF, RESONANCE, UnitVoice, unit_inputs};
use super::tracking_setting;
use crate::document::EditError;
use crate::module::{Each, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The models, Surge's types in order.
const MODELS: &[&str] = &["type 1", "type 2", "type 3"];

/// Surge's vintage ladder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VintageLadder {
    pub model: Vintage,
    pub compensated: bool,
    /// Semitones from 440 Hz.
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl VintageLadder {
    pub const AUDIO: usize = AUDIO;
    pub const CUTOFF: usize = CUTOFF;
    pub const RESONANCE: usize = RESONANCE;
}

impl Default for VintageLadder {
    /// Type 1, uncompensated, as Surge's first subtype; at Surge's default cutoff, 523 Hz.
    fn default() -> Self {
        Self { model: Vintage::RungeKutta, compensated: false, cutoff: 3.0, resonance: 0.0, tracking: 0.0 }
    }
}

fn model_choice(model: Vintage) -> usize {
    match model {
        Vintage::RungeKutta => 0,
        Vintage::Huovilainen => 1,
        Vintage::Huovilainen2010 => 2,
    }
}

impl VintageLadder {
    fn unit_model(&self) -> Model {
        Model::VintageLadder(Design { model: self.model, compensated: self.compensated })
    }
}

impl ModuleSpec for VintageLadder {
    fn name(&self) -> &'static str {
        "filters/surge xt/vintage ladder"
    }

    fn short_name(&self) -> &'static str {
        "vintage ladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "model",
                value: SettingValue::Choice { chosen: model_choice(self.model), options: MODELS },
            },
            Setting { category: "", name: "gain compensation", value: SettingValue::Switch(self.compensated) },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "model" => {
                changed.model =
                    [Vintage::RungeKutta, Vintage::Huovilainen, Vintage::Huovilainen2010][change.choice(MODELS)?]
            }
            "gain compensation" => changed.compensated = change.switch()?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        unit_inputs(self.cutoff, self.resonance, self.tracking)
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
        UnitVoice::memory(self.unit_model(), voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let model = self.unit_model();
        Each::build(numbering.count, || UnitVoice::new(model, None, config))
    }
}
