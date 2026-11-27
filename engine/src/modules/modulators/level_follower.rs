//! The level follower: a peak envelope follower, how loud a sound is given out as a modulator, for
//! ducking one sound under another, a drum opening a filter, or an auto-wah. With fast times it
//! traces the waveform itself. Its voicing follows its inputs. Its following, which the compressors
//! share, is `FollowerVoice::follow` in engine/src/modules/dynamics.rs: the larger side's size, not
//! finite taken as 0, approached by its attack when louder and its release when quieter.
//!
//! Its times are time constants, the seconds to go 63 percent of the way, as most followers' and
//! compressors' are (docs/principles.md, section 1); until 28 November 2026 they were the seconds
//! to go 60 dB of the way, 6.908 times as long. Below a release of about 7 ms it follows the cycles of low notes rather than their loudness. The level is not
//! clamped: peaks past 1 give a level past the declared 1. It is called "level follower" so as not
//! to be taken for an envelope; a patch that calls it "follower" still loads.
//!
//! Tested in testing/tests/effects.rs, `a_follower_rises_63_percent_of_the_way_in_its_attack`: a steady
//! 1 is 1 - 1/e of the way at the end of its attack, within 1e-3, and never outside 0 to 1.

use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::dynamics::{FollowerVoice, seconds_input};

/// An envelope follower: how loud the sound is, the larger of its two sides' sizes, rising to a
/// louder sound in its attack and falling from a quieter one in its release, each a time constant
/// in seconds. Its level is a modulator, from 0 to 1, and sound as every modulator is: so a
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
        "envelope follower"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            // Measured, not passed through.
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
