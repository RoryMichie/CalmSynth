//! The step LFO (Electra X): Electra X's step LFO, up to 16 levels played in turn, each step drawn
//! by one of its shapes. The arithmetic is calmsynth_dsp::electra::steps, which says what was
//! measured; here are the module's ports.
//!
//! Its rate is in steps a second, which tempo sync holds to the host's tempo, as Electra's speeds
//! are beat lengths. Electra's Trigger, Mono, and Envelope modes begin it again with each note,
//! and Envelope plays it once; its Free mode runs on.
//!
//! Tested in dsp/src/electra/steps.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::steps::{SHAPES, StepLfo};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const SHAPE_NAMES: [&str; 33] = [
    "hold",
    "smooth 1",
    "smooth 2",
    "smooth 5",
    "smooth 10",
    "linear",
    "cubic",
    "analog slow",
    "analog medium",
    "analog fast",
    "analog reverse",
    "saw down",
    "saw up",
    "triangle",
    "pulse",
    "pulse late",
    "cosine",
    "cosine early",
    "decay 1",
    "decay 2",
    "attack 1",
    "attack 2",
    "half cosine",
    "half sine",
    "sine swing",
    "noise",
    "triangle early",
    "triangle late",
    "FM sine",
    "FM square",
    "FM saw down",
    "FM saw up",
    "diffusion",
];

const LEVELS: [&str; 16] = [
    "step 1", "step 2", "step 3", "step 4", "step 5", "step 6", "step 7", "step 8", "step 9", "step 10", "step 11",
    "step 12", "step 13", "step 14", "step 15", "step 16",
];

/// Electra X's step LFO.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraStepLfo {
    pub levels: [f32; 16],
    pub steps: usize,
    pub shape: usize,
    pub speed: f32,
    /// Each note begins it again at the first step.
    pub retrigger: bool,
    /// It plays its steps once and holds the last.
    pub once: bool,
}

impl ElectraStepLfo {
    pub const RATE: usize = 0;
}

impl Default for ElectraStepLfo {
    fn default() -> Self {
        let mut levels = [0.0; 16];
        for (k, v) in levels.iter_mut().enumerate() {
            *v = [1.0, 0.25, 0.75, 0.5][k % 4];
        }
        Self { levels, steps: 8, shape: 0, speed: 8.0, retrigger: true, once: false }
    }
}

struct StepVoice {
    lfo: StepLfo,
    spec: ElectraStepLfo,
    begin: bool,
}

impl ModuleSpec for ElectraStepLfo {
    fn name(&self) -> &'static str {
        "step LFO (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut all = vec![
            Setting { category: "", name: "steps", value: SettingValue::Number { value: self.steps as f64, unit: "" } },
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice { chosen: self.shape, options: &SHAPE_NAMES },
            },
            Setting { category: "", name: "retrigger", value: SettingValue::Switch(self.retrigger) },
            Setting { category: "", name: "once", value: SettingValue::Switch(self.once) },
        ];
        for (k, name) in LEVELS.iter().enumerate() {
            all.push(Setting {
                category: "steps",
                name,
                value: SettingValue::Number { value: f64::from(self.levels[k]), unit: "" },
            });
        }
        all
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "steps" => changed.steps = (change.number()?.round() as usize).clamp(1, 16),
            "shape" => changed.shape = change.choice(&SHAPE_NAMES)?,
            "retrigger" => changed.retrigger = change.switch()?,
            "once" => changed.once = change.switch()?,
            _ => match LEVELS.iter().position(|n| *n == name) {
                Some(k) => changed.levels[k] = (change.number()? as f32).clamp(0.0, 1.0),
                None => return Err(EditError::NoSuchSetting),
            },
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![Input::parameter("rate", self.speed, Combines::Adds).unit("Hz").range(0.0, 200.0).depth(0.0, 4.0).nudged_by(0.5)]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("level", 0.0, 1.0)]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<StepVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut own = 0;
        Each::build(numbering.count, || {
            let seed = numbering.seed(own) as u32 + 1;
            own += 1;
            StepVoice { lfo: StepLfo::new(config.sample_rate as f32, seed), spec: *self, begin: true }
        })
    }
}

impl Voice for StepVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        if self.begin && self.spec.retrigger {
            self.lfo.restart();
        }
        self.begin = false;
        let shape = SHAPES[self.spec.shape.min(SHAPES.len() - 1)].2;
        let rate = inputs.mono(ElectraStepLfo::RATE);
        let level = outputs.mono(0);
        for at in 0..level.len() {
            level[at] = self.lfo.next(&self.spec.levels, self.spec.steps, shape, rate[at], self.spec.once);
        }
    }

    fn note_on(&mut self, _: bool) {
        self.begin = true;
    }
}
