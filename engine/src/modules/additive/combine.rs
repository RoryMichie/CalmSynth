//! Two lists of partials made one: the mix, which keeps every partial of both, and the morph, which
//! moves each partial of one towards the same slot of the other.
//!
//! **The mix** interleaves: slot s of the first list goes to slot 2 s, of the second to 2 s + 1,
//! each at its level. So it keeps 512 of each, the first 512 slots of either, which a source
//! fills from its lowest number. Each partial keeps its number, so a module after it choosing by
//! number chooses from both alike.
//!
//! **The morph** moves each partial of the first list towards the partial in the same slot of the
//! second, by the morph input times how far the partial is chosen (choose.rs):
//!
//! ```text
//! frequency = fa * (fb / fa)^x       evenly in pitch, where both are above 0; in hertz otherwise
//! amplitude = aa + (ab - aa) x
//! pan       = pa + (pb - pa) x
//! phase     = qa + d x,  d the way from qa to qb the shorter way round the cycle
//! ```
//!
//! A slot empty in one list fades the other's partial in or out where it is. Chosen by frequency,
//! the morph is the way to a sound that is one wave in one band and another elsewhere: a saw
//! into the first, a square into the second, the morph at 1 chosen from 1 to 2 kHz.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::partials::{Context, List, Partial, Unit, alone};
use crate::settings::{Setting, SettingChange};

use super::choose::Choose;

/// Two lists interleaved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mix;

impl Mix {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const A_LEVEL: usize = 2;
    pub const B_LEVEL: usize = 3;
}

struct MixUnit;

impl ModuleSpec for Mix {
    fn name(&self) -> &'static str {
        "additive/mix"
    }

    fn short_name(&self) -> &'static str {
        "mix"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::partials("a"),
            Input::partials("b"),
            Input::parameter("a level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("b level", 1.0, Combines::Multiplies).range(0.0, 2.0),
        ]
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
        crate::partials::alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, _: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(MixUnit))
    }
}

impl Unit for MixUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let (a, b) = (context.lists[0], context.lists[1]);
        let levels = [context.values[0], context.values[1]];
        let len = (2 * a.len.max(b.len)).min(out.capacity());
        for at in 0..len {
            let (from, level) = if at % 2 == 0 { (a, levels[0]) } else { (b, levels[1]) };
            let mut p = from.get(at / 2);
            p.amplitude *= level;
            out.set(at, p);
        }
        out.len = len;
    }
}

/// One list moved towards another, slot by slot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Morph {
    pub choose: Choose,
}

impl Morph {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const MORPH: usize = 2;
}

struct MorphUnit {
    choose: Choose,
}

impl ModuleSpec for Morph {
    fn name(&self) -> &'static str {
        "additive/morph"
    }

    fn short_name(&self) -> &'static str {
        "morph"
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
            Input::partials("a"),
            Input::partials("b"),
            Input::parameter("morph", 0.5, Combines::Adds).range(0.0, 1.0),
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
        crate::partials::alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, _: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(MorphUnit { choose: self.choose.clone() }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<MorphUnit>() + self.choose.memory()
    }
}

/// Partial `a` moved `x` of the way towards `b`.
#[inline]
pub(super) fn morphed(a: Partial, b: Partial, x: f32) -> Partial {
    match (a.empty(), b.empty()) {
        (true, true) => a,
        (true, false) => Partial { amplitude: b.amplitude * x, ..b },
        (false, true) => Partial { amplitude: a.amplitude * (1.0 - x), ..a },
        (false, false) => {
            let frequency = if a.frequency > 0.0 && b.frequency > 0.0 {
                a.frequency * libm::exp2f(x * libm::log2f(b.frequency / a.frequency))
            } else {
                a.frequency + (b.frequency - a.frequency) * x
            };
            let way = (b.phase - a.phase + 0.5).rem_euclid(1.0) - 0.5;
            Partial {
                frequency,
                amplitude: a.amplitude + (b.amplitude - a.amplitude) * x,
                pan: a.pan + (b.pan - a.pan) * x,
                phase: a.phase + way * x,
                number: a.number,
            }
        }
    }
}

impl Unit for MorphUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let (a, b) = (context.lists[0], context.lists[1]);
        let [amount, from, to, edge] = [0, 1, 2, 3].map(|at| context.values[at]);
        let len = a.len.max(b.len);
        for at in 0..len {
            let (here, there) = (a.get(at), b.get(at));
            // Chosen by the partial of the first list, or where it is empty by the second's.
            let judged = if here.empty() { &there } else { &here };
            let x = (amount.clamp(0.0, 1.0) * self.choose.weight(judged, from, to, edge)).clamp(0.0, 1.0);
            out.set(at, if x == 0.0 { here } else { morphed(here, there, x) });
        }
        out.len = len;
    }
}
