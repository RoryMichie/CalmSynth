//! The tape XT: Surge XT's Tape, Jatin Chowdhury's CHOW Tape Model, with its hysteresis, loss,
//! and degrade sections. The arithmetic is calmsynth_dsp::surge::effects::tape. It is global when
//! made, and not late.
//!
//! Its controls are Surge's, in Surge's units, so the importer copies each stored value across:
//!
//! * drive, saturation, bias: 0 to 1 (Surge's percent over 100; defaults 0.85, 0.5, 0.5);
//! * tone: -1 to 1 (Surge's bipolar percent over 100; default 0);
//! * speed: inches a second, 1 to 30 (Surge stores 1 to 50 but holds it to 30; default 30);
//! * gap, spacing, thickness: microns as Surge stores them (1 to 50, 0.1 to 20, 0.1 to 50;
//!   defaults 1, 0.1, 0.1);
//! * depth, amount, variance: 0 to 1 (Surge's percent over 100; defaults 0);
//! * mix: 0 to 1 (default 1).
//!
//! Settings: "hysteresis", "loss" and "degrade", each on unless Surge's Drive, Speed, or Depth is
//! deactivated; "solver", Drive's deform type, RK2, RK4, NR4 or NR8 (Surge's 0 to 3; RK4 by
//! default).
//!
//! Where it differs from Surge: its randomness is seeded, so a render is the same each time
//! (calmsynth_dsp's header has the rest, and Surge's oddities kept).
//!
//! Tested in the dsp file and testing/tests/surge_effects_chow.rs (the same whatever the blocks
//! with its inputs moved, each section switched on).

use std::sync::Arc;

use calmsynth_dsp::surge::effects::tape::{Controls, Sections, Solver, Tape};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const SOLVERS: &[&str] = &["RK2", "RK4", "NR4", "NR8"];

/// Surge XT's Tape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeTape {
    pub controls: Controls,
    pub sections: Sections,
}

impl SurgeTape {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const SATURATION: usize = 2;
    pub const BIAS: usize = 3;
    pub const TONE: usize = 4;
    pub const SPEED: usize = 5;
    pub const GAP: usize = 6;
    pub const SPACING: usize = 7;
    pub const THICKNESS: usize = 8;
    pub const DEPTH: usize = 9;
    pub const AMOUNT: usize = 10;
    pub const VARIANCE: usize = 11;
    pub const MIX: usize = 12;
}

impl Default for SurgeTape {
    fn default() -> Self {
        Self { controls: Controls::default(), sections: Sections::default() }
    }
}

fn solver_index(solver: Solver) -> usize {
    match solver {
        Solver::Rk2 => 0,
        Solver::Rk4 => 1,
        Solver::Nr4 => 2,
        Solver::Nr8 => 3,
    }
}

struct TapeVoice(Box<Tape>, Sections);

impl ModuleSpec for SurgeTape {
    fn name(&self) -> &'static str {
        "effects/surge xt/tape"
    }

    fn settings(&self) -> Vec<Setting> {
        let s = self.sections;
        vec![
            Setting { category: "", name: "hysteresis", value: SettingValue::Switch(s.hysteresis) },
            Setting {
                category: "",
                name: "solver",
                value: SettingValue::Choice { chosen: solver_index(s.solver), options: SOLVERS },
            },
            Setting { category: "", name: "loss", value: SettingValue::Switch(s.loss) },
            Setting { category: "", name: "degrade", value: SettingValue::Switch(s.degrade) },
        ]
    }

    /// The solver is the hysteresis's, nothing with it off.
    fn unused_settings(&self) -> Vec<&'static str> {
        if self.sections.hysteresis { Vec::new() } else { vec!["solver"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        let s = &mut changed.sections;
        match name {
            "hysteresis" => s.hysteresis = change.switch()?,
            "solver" => {
                s.solver = [Solver::Rk2, Solver::Rk4, Solver::Nr4, Solver::Nr8][change.choice(SOLVERS)?];
            }
            "loss" => s.loss = change.switch()?,
            "degrade" => s.degrade = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let (c, s) = (self.controls, self.sections);
        let microns = |name, rest, lo, hi| {
            Input::parameter(name, rest, Combines::Adds).unit("microns").range(lo, hi).depth(0.0, 10.0).nudged_by(0.5)
        };
        vec![
            Input::audio("audio"),
            Input::parameter("drive", c.drive, Combines::Adds).used(s.hysteresis),
            Input::parameter("saturation", c.saturation, Combines::Adds).used(s.hysteresis),
            Input::parameter("bias", c.bias, Combines::Adds).used(s.hysteresis),
            Input::parameter("tone", c.tone, Combines::Adds).range(-1.0, 1.0).used(s.hysteresis),
            Input::parameter("speed", c.speed, Combines::Adds)
                .unit("ips")
                .range(1.0, 30.0)
                .depth(0.0, 10.0)
                .nudged_by(1.0)
                .used(s.loss),
            microns("gap", c.gap, 1.0, 50.0).used(s.loss),
            microns("spacing", c.spacing, 0.1, 20.0).used(s.loss),
            microns("thickness", c.thickness, 0.1, 50.0).used(s.loss),
            Input::parameter("depth", c.depth, Combines::Adds).used(s.degrade),
            Input::parameter("amount", c.amount, Combines::Adds).used(s.degrade),
            Input::parameter("variance", c.variance, Combines::Adds).used(s.degrade),
            Input::parameter("mix", c.mix, Combines::Adds),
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
        Each::<TapeVoice>::memory(voices) + voices * size_of::<Tape>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut seed = 0;
        Each::build(numbering.count, || {
            seed += 1;
            TapeVoice(Box::new(Tape::new(config.sample_rate, 0x7a9e + seed)), self.sections)
        })
    }
}

impl Voice for TapeVoice {
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type T = SurgeTape;
        let sound = inputs.stereo(T::AUDIO);
        let ports = [
            T::DRIVE,
            T::SATURATION,
            T::BIAS,
            T::TONE,
            T::SPEED,
            T::GAP,
            T::SPACING,
            T::THICKNESS,
            T::DEPTH,
            T::AMOUNT,
            T::VARIANCE,
            T::MIX,
        ]
        .map(|p| inputs.mono(p));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let [drive, saturation, bias, tone, speed, gap, spacing, thickness, depth, amount, variance, mix] =
                ports.map(|p| p[at]);
            let controls = Controls {
                drive,
                saturation,
                bias,
                tone,
                speed,
                gap,
                spacing,
                thickness,
                depth,
                amount,
                variance,
                mix,
            };
            let y = self.0.next([sound[0][at], sound[1][at]], &controls, self.1);
            left[at] = y[0];
            right[at] = y[1];
        }
    }
}
