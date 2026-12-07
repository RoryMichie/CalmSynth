//! The autostack metamodule's work (docs/engine/metamodules.md, section 5.4; Rory, 29 November
//! 2026): the modules an autostack applies to, played as so many copies of themselves, in a row,
//! in turn, or side by side.
//!
//! The patch as played ([`Document::with_stacks`](crate::Document::with_stacks)) has the copies
//! as modules: the first is the module itself, and each other a hidden module beside it, with
//! its rests, its minimixer, and what governs it, and with every connection it is played by
//! made again (Rory, 3 December 2026: "autostack works at the planner level anyway"). So a
//! stack is what the player would have made by hand, and the planner and the reference play it
//! knowing nothing of stacks.
//!
//! With members A and B joined first sound output to first sound input, and a count of 3, where
//! `in` is what A's first input for sound hears:
//!
//! ```text
//! in turn (alternating serial):  in -> A1 -> B1 -> A2 -> B2 -> A3 -> B3
//! side by side (parallel):       in -> A1 -> B1 \
//!                                in -> A2 -> B2  + added, or their mean
//!                                in -> A3 -> B3 /
//! in a row (serial):             in -> A1 -> A2 -> A3 -> B1 -> B2 -> B3
//! ```
//!
//! Whatever else joins two modules of one stack joins copy to copy: a modulator stacked with
//! what it moves moves the first copy by its first and the second by its second, the modulation
//! between them copied with them. What comes from outside the stack every copy hears alike, but
//! at the first input for sound of a module in a row or in turn, which its first copy hears.
//! What a stack gives to outside it is its last copy's in a row or in turn, and otherwise what
//! [`Outward`] says.
//!
//! A function of the autostack connected to a member's input multiplies what that input hears,
//! for each copy by the function's value at that copy and member: the autostack as played
//! ([`Factors`]) gives each value at an output, and a multiplying connection brings it.
//!
//! Each copy is built with its number ([`Numbering::copy`]), so what the copies draw at random
//! they draw apart.

use crate::module::{
    EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Signal, Voices, Voicing,
};

/// The kind of a [`Sum`]: never in a document the player has, nor in the list of kinds.
pub const SUM: &str = "stack sum";

/// The most copies an autostack makes, and the most members whose number a function may ask.
pub const MOST_COPIES: usize = 64;
pub const MOST_MEMBERS: usize = 16;

/// How an autostack plays the copies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Each module's copies in a row, one module after another.
    #[default]
    Serial,
    /// The modules in turn, so many times over.
    Alternating,
    /// Every copy hearing what the first would, their outputs added.
    Parallel,
    /// The same, their outputs' mean.
    ParallelMean,
}

impl Mode {
    /// Whether modules joined to one another are stacked together, as one run.
    pub fn together(self) -> bool {
        self != Self::Serial
    }
}

/// What a stacked module that is not in a row or in turn gives to what is outside the stack,
/// or to the first input for sound of a row (Rory, 3 December 2026: "we could have three modes
/// for that: either first copy, total, or average").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Outward {
    /// The first copy's, as if it were not stacked.
    #[default]
    First,
    /// Every copy's added.
    Total,
    /// Every copy's mean.
    Mean,
}

/// The first input for sound and the first output for sound a module is stacked by, of one
/// channel or two.
pub fn main_ports(spec: &dyn ModuleSpec) -> (Option<usize>, Option<usize>) {
    let plain = |signal: Signal| matches!(signal, Signal::Mono | Signal::Stereo);
    (
        spec.inputs().iter().position(|input| input.audio && input.used && plain(input.signal)),
        spec.outputs().iter().position(|output| output.audio && plain(output.signal)),
    )
}

/// Whether an autostack may apply to a module of `spec`: one that gives anything, of one half,
/// not one every patch has, a flow, a metamodule, a modulation, a source of notes, where the
/// voices are summed, nor one of partials. A modulation between two modules of one stack is
/// copied with them unasked.
pub fn may_stack(spec: &dyn ModuleSpec) -> bool {
    crate::slowed::may_slow(spec) && !spec.outputs().is_empty()
}

/// A stacked module's copies added at one output, or their mean: a hidden module every copy's
/// output is connected to, which what is outside the stack hears in the module's place.
#[derive(Clone, Debug)]
pub struct Sum {
    /// The output it stands for, as the module has it.
    pub output: Output,
    /// What the sum is multiplied by: 1, or one over the count for the mean.
    pub scale: f32,
}

impl Sum {
    /// A number that differs where what it is built as does.
    pub fn stamp(&self) -> u32 {
        (self.scale.to_bits() ^ (self.output.signal.channels() as u32) << 3).wrapping_mul(0x0100_0193) | 1
    }
}

impl ModuleSpec for Sum {
    fn name(&self) -> &'static str {
        SUM
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![Input { signal: self.output.signal, ..Input::audio("copies") }]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output { name: "sum", category: "", half: crate::module::Half::Voice, ..self.output }]
    }

    fn pure(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<Scaled>()
    }

    fn build(&self, _: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(Scaled { channels: self.output.signal.channels(), scale: self.scale })
    }
}

struct Scaled {
    channels: usize,
    scale: f32,
}

impl Module for Scaled {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            let mut out = outputs.voice(voice);
            for channel in 0..self.channels {
                let heard = inputs.channel(0, channel, voice);
                let into = out.channel(0, channel);
                if self.scale == 1.0 {
                    into.copy_from_slice(heard);
                } else {
                    for (sample, &heard) in into.iter_mut().zip(heard) {
                        *sample = heard * self.scale;
                    }
                }
            }
        }
    }
}

/// The autostack as it is played where it stacks anything: each function's own output gives 1,
/// as the autostack's does, so that connected to anything it does not stack it changes nothing,
/// and after them an output for each value a function has at a copy of a member it is connected
/// to, which a multiplying connection brings to that copy's input.
#[derive(Clone, Debug)]
pub struct Factors {
    /// How many functions the autostack has.
    pub functions: usize,
    pub values: Vec<f32>,
    /// What the metamodule it stands for governs by: an autostack, or a mid side processor
    /// working on both parts, which is found by it still.
    pub governs: crate::module::Governs,
    /// What a function's own output gives: 1 for an autostack's, which multiplies, and 0 for a
    /// mid side processor's, which says the part.
    pub unheard: f32,
}

impl Factors {
    /// A number that differs where what it is built as does.
    pub fn stamp(&self) -> u32 {
        let mut hash: u32 = 0x811C_9DC5;
        let mut mix = |value: u32| hash = (hash ^ value).wrapping_mul(0x0100_0193);
        mix(self.functions as u32);
        mix(self.unheard.to_bits());
        self.values.iter().for_each(|value| mix(value.to_bits()));
        hash
    }
}

impl ModuleSpec for Factors {
    fn name(&self) -> &'static str {
        "autostack"
    }

    fn governs(&self) -> Option<crate::module::Governs> {
        Some(self.governs)
    }

    fn own_inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<Output> {
        let ones = (0..self.functions).map(|_| Output::mono("function", 0.0, 2.0));
        ones.chain(self.values.iter().map(|&value| Output::mono("factor", value.min(0.0), value.max(0.0)))).collect()
    }

    fn pure(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<Constants>() + self.values.len() * size_of::<f32>()
    }

    fn build(&self, _: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        let ones = std::iter::repeat_n(self.unheard, self.functions);
        Box::new(Constants { values: ones.chain(self.values.iter().copied()).collect() })
    }
}

struct Constants {
    values: Box<[f32]>,
}

impl Module for Constants {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            for port in 0..self.values.len().min(outputs.ports()) {
                outputs.mono(port, voice).fill(self.values[port]);
            }
        }
    }
}
