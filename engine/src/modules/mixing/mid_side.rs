//! The mid side split and join: mid and side as routing. The split turns a stereo sound into its mid
//! and its side, each a sound of one channel; the join turns a mid and a side back into left and
//! right. Whatever is connected between the two works on the mid or the side alone: an EQ on the
//! side, a compressor on the mid, a reverb on the side only. Both follow their inputs' voicing.
//!
//! They are two kinds and not one with a switch, so that each has the ports it means: a switch that
//! swapped a module's ports would leave its connections on ports of another meaning, or cut them.
//!
//! The split's mid is exactly a mono sound, and its side exactly nothing. Split and joined again, a
//! stereo sound comes back within a rounding of a float, not to the bit.
//!
//! Tested in testing/tests/effects.rs: two saws a fifth apart split and joined are the sound within
//! 1e-6; the mid alone joined is half the sum on both sides, the side alone half the difference and
//! its negative; one saw into the split has a side of exactly nothing and a mid that is the saw to
//! the bit.

use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};

/// Left and right turned into mid and side, each a sound of one channel.
///
/// ```text
/// mid = (left + right) / 2,  side = (left - right) / 2
/// left = mid + side,         right = mid - side
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidSideSplit;

impl MidSideSplit {
    pub const AUDIO: usize = 0;
    pub const MID: usize = 0;
    pub const SIDE: usize = 1;
}

struct MidSideSplitVoice;

impl ModuleSpec for MidSideSplit {
    fn name(&self) -> &'static str {
        "mid side split"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("mid", -1.0, 1.0).sound(),
            Output::mono("side", -1.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MidSideSplitVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MidSideSplitVoice)
    }
}

impl Voice for MidSideSplitVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(MidSideSplit::AUDIO);
        let [mid, side] = outputs.mono_pair(MidSideSplit::MID, MidSideSplit::SIDE);
        for at in 0..l.len() {
            mid[at] = 0.5 * (l[at] + r[at]);
            side[at] = 0.5 * (l[at] - r[at]);
        }
    }
}

/// The other end of [`MidSideSplit`]: a mid and a side, each a sound of one channel, turned back
/// into left and right. A mid alone is heard in the middle; a side alone is a sound whose middle
/// is gone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidSideJoin;

impl MidSideJoin {
    pub const MID: usize = 0;
    pub const SIDE: usize = 1;
}

struct MidSideJoinVoice;

impl ModuleSpec for MidSideJoin {
    fn name(&self) -> &'static str {
        "mid side join"
    }

    fn inputs(&self) -> Vec<Input> {
        // A sound of two channels connected to either is heard as the average of its sides.
        vec![Input::mono_audio("mid"), Input::mono_audio("side")]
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
        Each::<MidSideJoinVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MidSideJoinVoice)
    }
}

impl Voice for MidSideJoinVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let mid = inputs.mono(MidSideJoin::MID);
        let side = inputs.mono(MidSideJoin::SIDE);
        let [left, right] = outputs.stereo(0);
        for at in 0..mid.len() {
            left[at] = mid[at] + side[at];
            right[at] = mid[at] - side[at];
        }
    }
}
