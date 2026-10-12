//! Dynamics: an envelope follower, which turns sound into a modulation, and a compressor.
//!
//! Both give their times as an envelope's decay is given: the seconds to go 60 dB of the way, a
//! factor of a thousand, to where they are going, c = 10^(-3 / (seconds * rate)) a sample.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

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

// ── The compressor ──

/// A compressor: above its threshold, in dB, the sound rises 1 dB for every ratio dB it would
/// have, across a soft knee so many dB wide, the reduction reached in its attack and let go in its
/// release, each in seconds to go 60 dB of the way, worked out in dB as Giannoulis, Massberg, and
/// Reiss set it out; then raised by the makeup. Both sides are turned down alike, by the louder.
///
/// It compresses upward too (docs/modules/effects/compressor.md), as OTT does: below its upward
/// threshold the sound is raised, falling 1 dB for every upward ratio dB it would have, across the
/// same knee, and raised by no more than the upward limit, so that silence and a noise floor are
/// not raised without end. An upward ratio of 1 does nothing, and is where it rests. The raising
/// is let go in the attack, as a sound rises, and comes in the release, as it falls.
/// With its sidechain on, it listens to the sidechain input instead of the sound. Its reduction,
/// in dB, is an output too.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compressor {
    pub threshold: f32,
    pub ratio: f32,
    pub attack: f32,
    pub release: f32,
    pub knee: f32,
    pub makeup: f32,
    pub sidechain: bool,
    pub upward_threshold: f32,
    pub upward_ratio: f32,
    pub upward_limit: f32,
}

impl Compressor {
    pub const AUDIO: usize = 0;
    pub const THRESHOLD: usize = 1;
    pub const RATIO: usize = 2;
    pub const ATTACK: usize = 3;
    pub const RELEASE: usize = 4;
    pub const KNEE: usize = 5;
    pub const MAKEUP: usize = 6;
    pub const SIDECHAIN: usize = 7;
    pub const UPWARD_THRESHOLD: usize = 8;
    pub const UPWARD_RATIO: usize = 9;
    pub const UPWARD_LIMIT: usize = 10;
    /// The reduction output.
    pub const REDUCTION: usize = 1;
}

impl Default for Compressor {
    fn default() -> Self {
        Self {
            threshold: -18.0,
            ratio: 4.0,
            attack: 0.02,
            release: 0.25,
            knee: 6.0,
            makeup: 0.0,
            sidechain: false,
            upward_threshold: -40.0,
            upward_ratio: 1.0,
            upward_limit: 24.0,
        }
    }
}

struct CompressorVoice {
    follower: FollowerVoice,
    sidechain: bool,
}

/// The dB a sound of `x` dB comes out at, above `threshold` by the `ratio` across a `knee`.
#[inline]
pub fn compressed(x: f32, threshold: f32, ratio: f32, knee: f32) -> f32 {
    let ratio = ratio.max(1.0);
    let over = x - threshold;
    if 2.0 * over < -knee {
        x
    } else if knee > 0.0 && 2.0 * over.abs() <= knee {
        x + (1.0 / ratio - 1.0) * (over + knee / 2.0).powi(2) / (2.0 * knee)
    } else {
        threshold + over / ratio
    }
}

/// The dB a sound of `x` dB is raised by, below `threshold` by the `ratio` across a `knee`, and by
/// no more than `limit`: the mirror of [`compressed`].
#[inline]
pub fn raised(x: f32, threshold: f32, ratio: f32, knee: f32, limit: f32) -> f32 {
    let ratio = ratio.max(1.0);
    let under = threshold - x;
    let by = if 2.0 * under < -knee {
        0.0
    } else if knee > 0.0 && 2.0 * under.abs() <= knee {
        (1.0 - 1.0 / ratio) * (under + knee / 2.0).powi(2) / (2.0 * knee)
    } else {
        (1.0 - 1.0 / ratio) * under
    };
    by.min(limit.max(0.0))
}

impl ModuleSpec for Compressor {
    fn name(&self) -> &'static str {
        "compressor"
    }

    fn short_name(&self) -> &'static str {
        "comp"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "sidechain",
            value: SettingValue::Switch(self.sidechain),
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "sidechain" => Ok(Arc::new(Self {
                sidechain: change.switch()?,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let decibels = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("dB")
                .depth(-6.0, 6.0)
                .nudged_by(1.0)
        };
        vec![
            Input::audio("audio"),
            decibels("threshold", self.threshold),
            Input::parameter("ratio", self.ratio, Combines::Adds)
                .range(1.0, 20.0)
                .depth(0.0, 2.0)
                .nudged_by(0.5),
            seconds_input("attack", self.attack, 0.001),
            seconds_input("release", self.release, 0.01),
            decibels("knee", self.knee),
            decibels("makeup", self.makeup),
            Input::audio("sidechain").used(self.sidechain),
            decibels("upward threshold", self.upward_threshold).in_category("upward"),
            Input::parameter("upward ratio", self.upward_ratio, Combines::Adds)
                .range(1.0, 20.0)
                .depth(0.0, 2.0)
                .nudged_by(0.5)
                .in_category("upward"),
            decibels("upward limit", self.upward_limit).in_category("upward"),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::audio("audio"),
            Output::mono("reduction", 0.0, 24.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<CompressorVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || CompressorVoice {
            follower: FollowerVoice {
                level: 0.0,
                rate: config.sample_rate as f32,
                heard: [f32::NAN; 2],
                left: [0.0; 2],
            },
            sidechain: self.sidechain,
        })
    }
}

impl Voice for CompressorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Compressor::AUDIO);
        let listened = inputs.stereo(if self.sidechain {
            Compressor::SIDECHAIN
        } else {
            Compressor::AUDIO
        });
        let [threshold, ratio, attack, release, knee, makeup, up_threshold, up_ratio, up_limit] = [
            Compressor::THRESHOLD,
            Compressor::RATIO,
            Compressor::ATTACK,
            Compressor::RELEASE,
            Compressor::KNEE,
            Compressor::MAKEUP,
            Compressor::UPWARD_THRESHOLD,
            Compressor::UPWARD_RATIO,
            Compressor::UPWARD_LIMIT,
        ]
        .map(|port| inputs.mono(port));
        let mut reduction = [0.0f32; crate::module::CHUNK];
        {
            let [left, right] = outputs.stereo(0);
            for at in 0..sound[0].len() {
                let size = listened[0][at].abs().max(listened[1][at].abs());
                let x = if size > 1e-10 && size.is_finite() {
                    20.0 * size.log10()
                } else {
                    -200.0
                };
                let knee = knee[at].max(0.0);
                let target = x - compressed(x, threshold[at], ratio[at], knee)
                    - raised(x, up_threshold[at], up_ratio[at], knee, up_limit[at]);
                // The reduction rises in the attack and falls in the release.
                let reduced = self.follower.follow(target, attack[at], release[at]);
                let gain = libm::powf(10.0, (makeup[at] - reduced) / 20.0);
                left[at] = sound[0][at] * gain;
                right[at] = sound[1][at] * gain;
                reduction[at] = reduced;
            }
        }
        let span = sound[0].len();
        outputs.mono(Compressor::REDUCTION).copy_from_slice(&reduction[..span]);
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.follower.ended();
    }
}
