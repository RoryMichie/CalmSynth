//! The time multiplier (Rory, 29 November 2026, after Ableton's global time): a metamodule that
//! plays the modules it governs so many times as fast. Every input of theirs in hertz is
//! multiplied by what its multiplier hears, and every one in seconds, milliseconds, or beats
//! divided by it, after everything else the input hears, as tempo sync takes its pace
//! (docs/engine/tempo.md): an LFO at 2 Hz under a multiplier of 2 plays at 4, and an envelope's
//! second lasts half of one. A pitch is not a time and is left in tune, as tempo sync leaves it.
//!
//! The multiplier is an input like any other, so it rests where the player sets it, is moved by
//! the host, and is modulated from the patch, per voice where what moves it is: a key or a
//! velocity into it shortens the envelopes of high or hard notes. It may be moved by a module it
//! governs, with a delayed connection on the way as any loop has.
//!
//! It is a warper: what it does is a signal, heard while the patch plays. The player's module
//! has no outputs. The patch as it is played ([`Document::with_metas`](crate::Document::with_metas))
//! has the module [`TimeMultiplier::played`] in its place, which gives the multiplier and one
//! over it, and a multiplying connection from one or the other to each input governed; so the
//! planner and the reference know nothing of metamodules, and blocks, voices, shards, zones, and
//! loops are what they are for any connection.
//!
//! With its tempo sync on, every module it governs follows the host's tempo too, as if its own
//! tempo sync were on; the multiplier is then of the tempo's pace.
//!
//! What it hears is held from a 1024th to 1024, and anything not a number is 1, so that no time
//! is ever divided by nothing.
//!
//! Tested in testing/tests/metamodules.rs.

use crate::module::{
    Combines, Each, EngineConfig, Governs, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};

/// The time multiplier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TimeMultiplier {
    /// Whether it is the module as played, with the outputs the governed inputs hear, and not
    /// the player's, which has none.
    played: bool,
}

impl TimeMultiplier {
    /// What every input of a governed module in hertz is multiplied by.
    pub const MULTIPLIER: usize = 0;
    /// The played module's output for inputs in hertz: the multiplier.
    pub const RATE: usize = 0;
    /// The played module's output for inputs in seconds, milliseconds, or beats: one over it.
    pub const DURATION: usize = 1;
    /// The least and the most the multiplier is heard as.
    pub const LEAST: f32 = 1.0 / 1024.0;
    pub const MOST: f32 = 1024.0;

    /// The module as the patch is played: with its two outputs.
    pub fn played() -> Self {
        Self { played: true }
    }

    /// The multiplier as it is taken: held to its range, and 1 where it is not a number.
    #[inline]
    pub fn held(multiplier: f32) -> f32 {
        if multiplier.is_nan() { 1.0 } else { multiplier.clamp(Self::LEAST, Self::MOST) }
    }
}

struct TimeMultiplierVoice {
    played: bool,
}

impl ModuleSpec for TimeMultiplier {
    fn name(&self) -> &'static str {
        "time multiplier"
    }

    fn governs(&self) -> Option<Governs> {
        Some(Governs::Time)
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![Input::parameter("multiplier", 1.0, Combines::Multiplies).range(0.0625, 16.0).nudged_by(0.05)]
    }

    fn outputs(&self) -> Vec<Output> {
        if self.played {
            vec![Output::mono("rate", Self::LEAST, Self::MOST), Output::mono("duration", Self::LEAST, Self::MOST)]
        } else {
            Vec::new()
        }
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<TimeMultiplierVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let played = self.played;
        Each::build(numbering.count, || TimeMultiplierVoice { played })
    }
}

impl Voice for TimeMultiplierVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        if !self.played {
            return;
        }
        let heard = inputs.mono(TimeMultiplier::MULTIPLIER);
        let [rate, duration] = outputs.mono_pair(TimeMultiplier::RATE, TimeMultiplier::DURATION);
        for ((rate, duration), &heard) in rate.iter_mut().zip(duration.iter_mut()).zip(heard) {
            let multiplier = TimeMultiplier::held(heard);
            *rate = multiplier;
            *duration = 1.0 / multiplier;
        }
    }
}
