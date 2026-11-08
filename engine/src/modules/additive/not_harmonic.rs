//! The pitch changer (absolutely not the harmonic series until 9 November 2026): the chosen partials moved, by semitones and then by hertz.
//! A square's fifth harmonic, its major third two octaves up, chosen by number and moved down a
//! semitone, is a minor third: a bass's overtones made the ones wanted rather than the ones the
//! series gives (Rory, 8 November 2026; named by Rory).
//!
//! ```text
//! f' = f * 2^(w * semitones / 12) + w * hertz,   w the partial's choosing, 0 to 1
//! ```
//!
//! so a partial chosen part way moves that share of the way, in pitch and in hertz. A partial
//! keeps its number, so what comes after chooses it as before: the fifth harmonic moved is still
//! partial 5. Semitones keep a harmonic sound harmonic if every partial moves; hertz never do, as
//! the stretch's shift.
//!
//! On a resynthesis it moves the frequencies the render is told but not the phases a resynthesis
//! steers its bins by, so a sine made of bins drifts apart, as a phase vocoder without locking
//! does: move a resynthesis by its own pitch, which keeps them together, or choose by frequency
//! about one sine of the sines model.

use std::sync::Arc;

use super::choose::Choose;
use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, List, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange};

/// The chosen partials moved by semitones and hertz.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct NotHarmonic {
    pub choose: Choose,
}

impl NotHarmonic {
    pub const PARTIALS: usize = 0;
    pub const SEMITONES: usize = 1;
    pub const HERTZ: usize = 2;
}

struct NotHarmonicUnit {
    choose: Choose,
}

impl ModuleSpec for NotHarmonic {
    fn name(&self) -> &'static str {
        "additive/pitch changer"
    }

    fn short_name(&self) -> &'static str {
        "pitch changer"
    }

    fn settings(&self) -> Vec<Setting> {
        self.choose.settings()
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        self.choose.unused()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match self.choose.with(name, change) {
            Some(choose) => Ok(Arc::new(Self { choose: choose? })),
            None => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::partials("partials"),
            Input::parameter("semitones", 0.0, Combines::Adds).unit("semitones").range(-48.0, 48.0).depth(-1.0, 1.0),
            Input { signal: Signal::Mono, ..Input::frequency("hertz", 0.0) }.range(-1000.0, 1000.0).depth(-10.0, 10.0),
        ];
        inputs.extend(self.choose.inputs());
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, _: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(NotHarmonicUnit { choose: self.choose.clone() }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<NotHarmonicUnit>() + self.choose.memory()
    }
}

impl Unit for NotHarmonicUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let heard = context.list();
        let [semitones, hertz, from, to, edge] = [0, 1, 2, 3, 4].map(|at| context.values[at]);
        for at in 0..heard.len {
            let mut p = heard.get(at);
            if !p.empty() {
                let w = self.choose.weight(&p, from, to, edge).clamp(0.0, 1.0);
                if w > 0.0 {
                    p.frequency = p.frequency * libm::exp2f(w * semitones / 12.0) + w * hertz;
                }
            }
            out.set(at, p);
        }
        out.len = heard.len;
    }
}
