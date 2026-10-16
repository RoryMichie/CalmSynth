//! The flanger: one copy of the sound, delayed by a short time swinging slowly about its delay,
//! fed back into itself and mixed with the sound. The feedback's sign chooses which harmonics of
//! the swept comb ring. For a flange that stands still at a pitch, the feedback comb's flange
//! form. Its voicing follows its inputs, and it has no latency.
//!
//! It is the chorus's swing (effects/swing.rs) with one copy and no rate spread, its line keeping
//! 25 ms, and what it reads fed back.
//!
//! Tested in testing/tests/effects.rs: `a_chorus_or_flanger_mixed_to_nothing_is_the_sound`, to the
//! bit.

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use super::swing::{SwingVoice, swing_inputs};

/// A flanger: one copy delayed by a short time swinging about its delay, fed back into itself by
/// the feedback, a factor from -0.95 to 0.95 whose sign chooses which harmonics ring, and mixed
/// with the sound. Its right channel's swing is a quarter of a cycle behind the left's. The delay
/// swings from delay - depth to delay + depth, held from 0 to 25 ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flanger {
    pub rate: f32,
    pub delay: f32,
    pub depth: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl Flanger {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DELAY: usize = 2;
    pub const DEPTH: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const MIX: usize = 5;
    const LONGEST_MS: f32 = 25.0;
    const MOST_FEEDBACK: f32 = 0.95;
}

impl Default for Flanger {
    fn default() -> Self {
        Self {
            rate: 0.2,
            delay: 2.0,
            depth: 1.5,
            feedback: 0.5,
            mix: 0.5,
        }
    }
}

impl ModuleSpec for Flanger {
    fn name(&self) -> &'static str {
        "flanger"
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = swing_inputs(self.rate, self.delay, self.depth);
        inputs.push(Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0));
        inputs.push(Input::parameter("mix", self.mix, Combines::Adds));
        inputs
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<FlangerVoice>::memory(voices) + voices * SwingVoice::memory(Self::LONGEST_MS, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || {
            FlangerVoice(SwingVoice::new(Self::LONGEST_MS, 1, true, config))
        })
    }
}

struct FlangerVoice(SwingVoice);

impl Voice for FlangerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Flanger::AUDIO);
        let (rate, delay, depth, feedback, mix) = (
            inputs.mono(Flanger::RATE),
            inputs.mono(Flanger::DELAY),
            inputs.mono(Flanger::DEPTH),
            inputs.mono(Flanger::FEEDBACK),
            inputs.mono(Flanger::MIX),
        );
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let back = feedback[at].clamp(-Flanger::MOST_FEEDBACK, Flanger::MOST_FEEDBACK);
            let wet = self.0.next(x, rate[at], delay[at], depth[at], back, 0.0, Flanger::LONGEST_MS);
            let m = mix[at].clamp(0.0, 1.0);
            left[at] = x[0] * (1.0 - m) + wet[0] * m;
            right[at] = x[1] * (1.0 - m) + wet[1] * m;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.0.clear();
    }
}
