//! Dynamics: an envelope follower, which turns sound into a modulation, and its following, which
//! the compressors share (engine/src/modules/effects/compressor.rs).
//!
//! They give their times as an envelope's decay is given: the seconds to go 60 dB of the way, a
//! factor of a thousand, to where they are going, c = 10^(-3 / (seconds * rate)) a sample.

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// What a time in seconds leaves of the way each sample: nothing for no time.
#[inline(always)]
fn left_each_sample(seconds: f32, rate: f32) -> f32 {
    if seconds.is_nan() || seconds <= 0.0 {
        0.0
    } else {
        libm::powf(10.0, -3.0 / (seconds * rate))
    }
}

// ── The follower ──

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

pub(crate) struct FollowerVoice {
    level: f32,
    rate: f32,
    /// The times the coefficients were worked out for, and the coefficients.
    heard: [f32; 2],
    left: [f32; 2],
}

pub(crate) fn seconds_input(name: &'static str, rest: f32, nudge: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds)
        .unit("seconds")
        .depth(0.0, 0.1)
        .nudged_by(nudge)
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
        Each::build(numbering.count, || FollowerVoice {
            level: 0.0,
            rate: config.sample_rate as f32,
            heard: [f32::NAN; 2],
            left: [0.0; 2],
        })
    }
}

impl FollowerVoice {
    pub(crate) fn new(rate: f32) -> Self {
        Self {
            level: 0.0,
            rate,
            heard: [f32::NAN; 2],
            left: [0.0; 2],
        }
    }

    #[inline]
    pub(crate) fn follow(&mut self, size: f32, attack: f32, release: f32) -> f32 {
        if attack.to_bits() != self.heard[0].to_bits() {
            self.heard[0] = attack;
            self.left[0] = left_each_sample(attack, self.rate);
        }
        if release.to_bits() != self.heard[1].to_bits() {
            self.heard[1] = release;
            self.left[1] = left_each_sample(release, self.rate);
        }
        let left = if size > self.level { self.left[0] } else { self.left[1] };
        self.level = size + (self.level - size) * left;
        self.level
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

