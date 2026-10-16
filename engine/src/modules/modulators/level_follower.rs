//! The level follower.

use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::modules::dynamics::{FollowerVoice, seconds_input};

/// An envelope follower: how loud the sound is, the larger of its two sides' sizes, rising to a
/// louder sound in its attack and falling from a quieter one in its release, each in seconds to go
/// 60 dB of the way. Its level is a modulator, from 0 to 1, and sound as every modulator is: so a
/// drum may open a filter, or a bass duck a pad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follower {
    pub attack: f32,
    pub release: f32,
}

impl Follower {
    pub const AUDIO: usize = 0;
    pub const ATTACK: usize = 1;
    pub const RELEASE: usize = 2;
}

impl ModuleSpec for Follower {
    fn name(&self) -> &'static str {
        "level follower"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            seconds_input("attack", self.attack, 0.001),
            seconds_input("release", self.release, 0.001),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("level", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<FollowerVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || FollowerVoice::new(config.sample_rate as f32))
    }
}

impl Voice for FollowerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(Follower::AUDIO);
        let attack = inputs.mono(Follower::ATTACK);
        let release = inputs.mono(Follower::RELEASE);
        let level = outputs.mono(0);
        for at in 0..l.len() {
            let size = l[at].abs().max(r[at].abs());
            let size = if size.is_finite() { size } else { 0.0 };
            level[at] = self.follow(size, attack[at], release[at]);
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.level = 0.0;
    }
}

