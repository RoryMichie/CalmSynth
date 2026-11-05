//! The chow: Surge XT's CHOW, Jatin Chowdhury's truculent distortion, a compressor with no
//! memory that squashes one side of the wave past a threshold, at four times the rate. The
//! arithmetic is calmsynth_dsp::surge::effects::chow. It is global when made, and not late.
//!
//! Its controls are Surge's, in Surge's units, so the importer copies them across:
//!
//! * threshold: dB, -96 to 0, Surge's Threshold as stored (default -24);
//! * ratio: 1 to 20, Surge's Ratio as stored (default 10);
//! * mix: 0 to 1, Surge's Mix as stored (its percent over 100);
//! * flip: a setting, Surge's Flip (a switch Surge does not modulate).
//!
//! Where it differs from Surge: nothing.
//!
//! Tested in the dsp file (one side held near the threshold, the other free) and
//! testing/tests/surge_effects_chow.rs (the same whatever the blocks with its inputs moved).

use std::sync::Arc;

use calmsynth_dsp::surge::effects::chow::{Chow, Controls};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge XT's CHOW.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeChow {
    pub threshold: f32,
    pub ratio: f32,
    pub mix: f32,
    pub flip: bool,
}

impl SurgeChow {
    pub const AUDIO: usize = 0;
    pub const THRESHOLD: usize = 1;
    pub const RATIO: usize = 2;
    pub const MIX: usize = 3;
}

impl Default for SurgeChow {
    /// Surge's defaults.
    fn default() -> Self {
        Self { threshold: -24.0, ratio: 10.0, mix: 1.0, flip: false }
    }
}

/// The effect, and whether it is flipped.
struct ChowVoice(Chow, bool);

impl ModuleSpec for SurgeChow {
    fn name(&self) -> &'static str {
        "effects/surge xt/chow"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting { category: "", name: "flip", value: SettingValue::Switch(self.flip) }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "flip" => changed.flip = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("threshold", self.threshold, Combines::Adds)
                .unit("dB")
                .range(-96.0, 0.0)
                .depth(0.0, 24.0)
                .nudged_by(1.0),
            Input::parameter("ratio", self.ratio, Combines::Adds).range(1.0, 20.0).depth(0.0, 10.0).nudged_by(0.5),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ChowVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ChowVoice(Chow::default(), self.flip))
    }
}

impl Voice for ChowVoice {
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SurgeChow::AUDIO);
        let [threshold, ratio, mix] = [SurgeChow::THRESHOLD, SurgeChow::RATIO, SurgeChow::MIX].map(|p| inputs.mono(p));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = Controls { threshold: threshold[at], ratio: ratio[at], mix: mix[at] };
            let y = self.0.next([sound[0][at], sound[1][at]], &controls, self.1);
            left[at] = y[0];
            right[at] = y[1];
        }
    }
}
