//! The width: stereo width by mid and side. The side, half the difference of the two channels, is
//! scaled by the width, 0 for mono, 1 as it was, 2 twice as wide; and below the mono-below
//! frequency the bass is made mono by a high pass on the side. A new width is 1 with no mono below,
//! which leaves the sound as it is. Its voicing follows its inputs.
//!
//! It scales the side there is, and does its own mid and side rather than the mid side split's. A
//! widener whose mono sum is the sound is the imager (imager.rs).
//!
//! Tested in testing/tests/effects.rs: a width of 0 gives two identical sides, a width of 1 the
//! sound within 1e-6; with mono below far above two saws a fifth apart, the sides differ by under
//! 5 percent of the power they did.

use calmsynth_dsp::crossover::{Section, warped};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};

/// Stereo width by mid and side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Width {
    pub width: f32,
    pub mono_below: f32,
}

impl Width {
    pub const AUDIO: usize = 0;
    pub const WIDTH: usize = 1;
    pub const MONO_BELOW: usize = 2;
}

struct WidthVoice {
    /// The mono below's high pass on the side: one two-pole section of Q 1 / sqrt 2, a
    /// Butterworth of 12 dB an octave, the band splitter's. Not run while mono below is 0 or
    /// below, and keeping the state it had.
    section: Section,
    period: f32,
}

impl ModuleSpec for Width {
    fn name(&self) -> &'static str {
        "mixing/width"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("width", self.width, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("mono below", self.mono_below, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 100.0)
                .nudged_by(10.0),
        ]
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
        Each::<WidthVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || WidthVoice {
            section: Section::default(),
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

impl Voice for WidthVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(Width::AUDIO);
        let width = inputs.mono(Width::WIDTH);
        let below = inputs.mono(Width::MONO_BELOW);
        let [left, right] = outputs.stereo(0);
        for at in 0..l.len() {
            let (mid, mut side) = (0.5 * (l[at] + r[at]), 0.5 * (l[at] - r[at]));
            if below[at] > 0.0 {
                side = self.section.high_pass(side, warped(below[at], self.period));
            }
            side *= width[at];
            left[at] = mid + side;
            right[at] = mid - side;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.section = Section::default();
    }
}
