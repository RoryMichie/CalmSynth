//! The compressor, short name "comp": downward and upward. Above its threshold the sound rises
//! 1 dB for every ratio dB it would have; below its upward threshold it is raised, falling 1 dB for
//! every upward ratio dB it would have, by no more than the upward limit, as OTT does. Both share a
//! soft knee. The gain change comes in the attack and goes in the release, then the makeup is
//! added. Both sides are turned down alike, by the louder. With its sidechain on it listens to the
//! sidechain input instead of the sound. Its reduction in dB is an output too, below 0 where it
//! raises. It follows what feeds it, and is not late.
//!
//! Its times, as every time in CalmSynth, are the seconds to go 60 dB of the way, not the usual
//! time constant of 63 percent: an attack of 20 ms here does what one of about 3 ms does on most
//! compressors, a trap for settings brought from elsewhere.
//!
//! It works in dB after Giannoulis, Massberg, and Reiss. The level is the sample's size, not a
//! mean, and the gain, not the level, is smoothed, by the level follower's smoothing
//! (crate::modules::dynamics::FollowerVoice). The multiband compressor follows the level instead,
//! as OTT does, and shares the curves [`compressed`] and [`raised`].
//!
//! Tested in testing/tests/effects.rs: a steady 0.5 held to Giannoulis's curve within 0.01 dB, its
//! reduction likewise, all but a thousandth reached in the attack
//! (`a_compressor_holds_a_steady_sound_to_its_curve`); the upward curve hard and across its knee,
//! the limit, and an upward ratio of 1 doing nothing, to the bit
//! (`a_compressor_raises_a_quiet_sound_to_its_upward_curve_and_no_further_than_its_limit`).
//!
//! Open: the reduction output's declared range is 0 to 24 dB, so a modulation from it maps only
//! the turning down; the raising takes it below 0, which a modulation clamps or not as it does any
//! modulator past its range.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};
use crate::modules::dynamics::{FollowerVoice, seconds_input};

/// A compressor. The upward limit keeps silence and a noise floor from being raised without end;
/// an upward ratio of 1 does nothing, and is where it rests.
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

/// The dB a sound of `x` dB comes out at, above `threshold` by the `ratio` across a `knee`,
/// Giannoulis, Massberg, and Reiss's curve:
///
/// ```text
/// 2 (x - T) < -W      ->  x
/// |2 (x - T)| <= W    ->  x + (1/R - 1) (x - T + W/2)^2 / (2W)
/// otherwise           ->  T + (x - T) / R
/// ```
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
            follower: FollowerVoice::new(config.sample_rate as f32),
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
                // dB of reduction, below 0 to raise; so the raising goes in the attack as the
                // sound rises and comes in the release as it falls.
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
