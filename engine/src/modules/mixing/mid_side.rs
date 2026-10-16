//! Mid and side: the split and the join.

use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};

/// Mid and side as routing: the split turns left and right into mid and side, each a sound of one
/// channel, so that what is put between it and the join works on the mid or the side alone; the
/// join turns them back.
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
