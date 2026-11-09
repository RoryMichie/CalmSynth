//! The stack: unison within the partials. Every partial becomes so many copies, detuned evenly
//! across the detune and spread evenly across the stereo field, each starting at a phase of its
//! own, so a single voice gets the thickness of a unison of oscillators. Unlike a unison of
//! oscillators, copies of partials can be chosen: thicken the highs and keep the bass a single
//! clean partial, or detune only the 2 to 4 kHz band.
//!
//! Copy j of n, j from 0, sits at x = 2 j / (n - 1) - 1, from -1 to 1 (0 for one copy):
//!
//! ```text
//! frequency = f * 2^(detune * x / 1200)        detune in cents, the outermost copies' distance
//! amplitude = a / sqrt(n)                       the copies' power the partial's
//! pan       = pan + spread * x, held from -1 to 1
//! phase     = phase + a fixed draw from the partial's place and the copy's
//! ```
//!
//! A partial not chosen is kept as one copy at its full level, its other copies empty. Each
//! partial's copies take slots of their own, so a list keeps its capacity / n partials: of 1024,
//! 341 at 3 copies, 128 at 8.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::partials::{Context, List, Partial, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::choose::Choose;

/// The most copies of a partial.
pub const MOST_COPIES: usize = 8;

/// Every partial as so many detuned copies.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub copies: usize,
    pub choose: Choose,
    /// A partial none of whose copies can sound, at or above half the rate, takes no slots.
    pub skip_unheard: bool,
}

impl Default for Stack {
    fn default() -> Self {
        Self { copies: 3, choose: Choose::default(), skip_unheard: true }
    }
}

impl Stack {
    pub const PARTIALS: usize = 0;
    pub const DETUNE: usize = 1;
    pub const SPREAD: usize = 2;
}

struct StackUnit {
    copies: usize,
    choose: Choose,
    /// Where a copy can no longer sound: half the rate, or past every frequency where none is skipped.
    unheard: f32,
}

/// A phase from 0 to 1 drawn from a slot and a copy.
fn drawn_phase(at: usize, copy: usize) -> f32 {
    let mut z = ((at as u64) << 8 | copy as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

impl ModuleSpec for Stack {
    fn name(&self) -> &'static str {
        "stack (additive)"
    }

    fn short_name(&self) -> &'static str {
        "stack"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "copies",
                value: SettingValue::Whole { value: self.copies as i64, least: 1, most: MOST_COPIES as i64 },
            },
            Setting { category: "", name: "skip unheard", value: SettingValue::Switch(self.skip_unheard) },
        ];
        settings.extend(self.choose.settings());
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        self.choose.unused()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        if let Some(choose) = self.choose.with(name, change) {
            return Ok(Arc::new(Self { choose: choose?, ..self.clone() }));
        }
        match name {
            "copies" => Ok(Arc::new(Self { copies: change.whole(1, MOST_COPIES as i64)? as usize, ..self.clone() })),
            "skip unheard" => Ok(Arc::new(Self { skip_unheard: change.switch()?, ..self.clone() })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::partials("partials"),
            Input::parameter("detune", 15.0, Combines::Adds).unit("cents").range(0.0, 100.0).depth(-5.0, 5.0),
            Input::parameter("spread", 0.7, Combines::Adds).range(0.0, 1.0),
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

    fn partial_unit(&self, config: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(StackUnit {
            copies: self.copies,
            choose: self.choose.clone(),
            unheard: crate::partials::unheard(config, self.skip_unheard),
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<StackUnit>() + self.choose.memory()
    }
}

impl Unit for StackUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let heard = context.list();
        let [detune, spread, from, to, edge] = [0, 1, 2, 3, 4].map(|at| context.values[at]);
        let n = self.copies;
        let room = out.capacity() / n;
        let share = 1.0 / (n as f32).sqrt();
        // The lowest copy's share of its partial's frequency, the partial itself where it is lower.
        let lowest = libm::exp2f(-detune.abs() / 1200.0).min(1.0);
        let mut kept = 0;
        for at in 0..heard.len {
            if kept == room {
                break;
            }
            let p = heard.get(at);
            if p.frequency.abs() * lowest >= self.unheard {
                continue;
            }
            let first = kept * n;
            kept += 1;
            if p.empty() {
                for copy in 0..n {
                    out.set(first + copy, Partial::default());
                }
                continue;
            }
            let chosen = self.choose.weight(&p, from, to, edge);
            for copy in 0..n {
                let x = if n == 1 { 0.0 } else { 2.0 * copy as f32 / (n - 1) as f32 - 1.0 };
                let copied = Partial {
                    frequency: p.frequency * libm::exp2f(detune * x / 1200.0),
                    amplitude: p.amplitude * share,
                    pan: (p.pan + spread * x).clamp(-1.0, 1.0),
                    phase: p.phase + drawn_phase(at, copy),
                    number: p.number,
                };
                // Not chosen: the partial whole in the first copy's slot, and nothing in the rest.
                let alone = if copy == 0 { p } else { Partial { amplitude: 0.0, ..p } };
                out.set(first + copy, alone.towards(copied, chosen));
            }
        }
        out.len = kept * n;
    }
}
