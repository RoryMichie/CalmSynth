//! The worst interpolator ever: two sounds in, and out comes one sample of the first, then one of
//! the second, then the first again, and on, every sample taken whole from one or the other and
//! nothing in between. Its hold says how many samples each side plays before it gives way:
//!
//! ```text
//! hold = max(1, round(hold input))
//! out = a while the side is a, b while it is b
//! after each sample: count += 1; when count >= hold, the side turns and count = 0
//! ```
//!
//! At a hold of 1 it is the two sounds multiplied by square waves at half the sample rate, each the
//! other's opposite: their sum, halved, and their difference, halved, mirrored up to the Nyquist
//! frequency. At a hold of h the square is at rate / (2 h), so its harmonics fold the difference
//! into a comb of images. Each channel turns with the other, and the hold is heard at once, never
//! smoothed. Its voicing follows its inputs; a voice let go starts again on a.
//!
//! Tested in testing/tests/kinds.rs (the same bits in any blocks) and testing/tests/allocation.rs.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange};

/// The worst interpolator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorstInterpolator {
    /// Samples each side plays before the other.
    pub hold: f32,
}

impl Default for WorstInterpolator {
    fn default() -> Self {
        Self { hold: 1.0 }
    }
}

impl WorstInterpolator {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const HOLD: usize = 2;
    /// The longest hold a host's automation reaches.
    pub const LONGEST: f32 = 4800.0;
}

struct WorstVoice {
    /// Whether b is playing.
    on_b: bool,
    /// Samples played of this side.
    count: u32,
}

impl ModuleSpec for WorstInterpolator {
    fn name(&self) -> &'static str {
        "worst interpolator"
    }

    fn short_name(&self) -> &'static str {
        "worst"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("a"),
            Input::audio("b"),
            Input::parameter("hold", self.hold, Combines::Adds)
                .unit("samples")
                .range(1.0, Self::LONGEST)
                .depth(0.0, 16.0)
                .nudged_by(1.0)
                .stepping(),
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
        Each::<WorstVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || WorstVoice { on_b: false, count: 0 })
    }
}

impl Voice for WorstVoice {
    fn ended(&mut self) {
        self.on_b = false;
        self.count = 0;
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [a_left, a_right] = inputs.stereo(WorstInterpolator::A);
        let [b_left, b_right] = inputs.stereo(WorstInterpolator::B);
        let hold = inputs.mono(WorstInterpolator::HOLD);
        let [left, right] = outputs.stereo(0);
        for i in 0..left.len() {
            let (l, r) = if self.on_b { (b_left[i], b_right[i]) } else { (a_left[i], a_right[i]) };
            left[i] = l;
            right[i] = r;
            // Not a number holds for one sample; past the longest, for the longest.
            let samples = hold[i].round().clamp(1.0, WorstInterpolator::LONGEST) as u32;
            self.count += 1;
            if self.count >= samples {
                self.on_b = !self.on_b;
                self.count = 0;
            }
        }
    }
}
