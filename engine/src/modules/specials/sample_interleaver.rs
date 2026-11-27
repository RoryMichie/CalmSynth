//! The sample interleaver, once the worst interpolator ever (renamed 3 November 2026, at Rory's
//! word that it had earned it): two sounds in, and out comes one sample of the first, then one of
//! the second, then the first again, and on, every sample taken whole from one or the other and
//! nothing in between. Its hold says how many samples each side plays before it gives way:
//!
//! ```text
//! hold = max(1, round(hold input))
//! out = a while the side is a, b * gain while it is b
//! after each sample: count += 1; when count >= hold, the side turns and count = 0
//! ```
//!
//! At a hold of 1 it is the two sounds multiplied by square waves at half the sample rate, each the
//! other's opposite: their sum, halved, and their difference, halved, mirrored up to the Nyquist
//! frequency. At a hold of h the square is at rate / (2 h), so its harmonics fold the difference
//! into a comb of images. Each channel turns with the other, and the hold is heard at once, never
//! smoothed. Its voicing follows its inputs; a voice let go starts again on a.
//!
//! Its follower is the level follower's own following (`FollowerVoice::follow`, in
//! engine/src/modules/dynamics.rs), always listening to a, both channels' larger size, whichever
//! side is playing. Follow sets how far it reaches b:
//!
//! ```text
//! follow = clamp(follow input, 0, 1), not a number taken as 0
//! gain = 1 - follow + follow * level of a
//! ```
//!
//! so b is untouched at 0 and rides a's loudness at 1, and a quiet a takes b down with it.
//!
//! Smoothing is off, polyBLEP, or fade.
//!
//! PolyBLEP puts polyBLEP on every turn, as the flip-flop does its steps
//! (engine/src/modules/logic/flip_flop.rs): the turn is a step of the square that chooses the side,
//! of the size of the new side less the old, and it falls between two samples, half a sample from
//! each. PolyBLEP's residual there is an eighth of the step, added to the sample before and taken
//! from the sample after; the step is the difference of the two sides averaged over those samples.
//! It is one sample late, declared, so the sample before can still be changed; off, and fade, are
//! on time. It takes the aliasing out of the chopping square's harmonics above the Nyquist
//! frequency, and the click off a long hold's edges, and leaves the chopping itself; at a hold of
//! 1, where every sample turns, it halves the fizz mirrored at the Nyquist frequency, that being
//! polyBLEP's weakness so high.
//!
//! Fade turns the square into a crossfade, its edges raised cosines as long as fade says, a share
//! of the hold, so that the shape of the chopping stays as the hold moves:
//!
//! ```text
//! fade = clamp(fade input, 0, 1), not a number taken as 0
//! length = max(1, fade * hold) samples
//! each sample, before it is heard: place moves 1 / length towards 1 on b, towards 0 on a,
//!     and stops there
//! mix = (1 - cos(pi * place)) / 2
//! out = a * (1 - mix) + b * gain * mix
//! ```
//!
//! A fade begins on the sample the side turns, so the middle of it is (length - 1) / 2 samples
//! after the hard turn; nothing is delayed, and the sounds pass through as they are. At a fade of
//! 0, or wherever the length is 1, it is the turn of off. At 1 each fade ends as the next begins,
//! place is a triangle wave, and mix is a sine at rate / (2 h): the chopping square's harmonics
//! gone, leaving the two sounds amplitude-modulated in opposition, their sum, halved, and their
//! difference, halved, shifted up and down by the square's frequency alone. Between, the edges'
//! harmonics fall away faster as fade grows, a raised cosine's sidelobes falling as the cube of
//! the frequency. Equal gain, the mix and its complement summing to 1, as an interpolator should:
//! a and b the same sound, it passes unchanged, whatever the fade.
//!
//! Tested in testing/tests/specials.rs, testing/tests/kinds.rs (the same bits in any blocks) and
//! testing/tests/allocation.rs.

use std::f32::consts::PI;
use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::dynamics::{FollowerVoice, seconds_input};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// How the sample interleaver's turns are smoothed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InterleaverSmoothing {
    /// Hard turns, on time.
    #[default]
    Off,
    /// PolyBLEP on each turn, one sample late.
    PolyBlep,
    /// A raised-cosine crossfade, as long as fade says, on time.
    Fade,
}

impl InterleaverSmoothing {
    const ALL: [Self; 3] = [Self::Off, Self::PolyBlep, Self::Fade];

    fn index(self) -> usize {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(0)
    }
}

/// The sample interleaver.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleInterleaver {
    /// Samples each side plays before the other.
    pub hold: f32,
    /// How far b follows a's level, from 0 to 1.
    pub follow: f32,
    /// The follower's times, time constants in seconds.
    pub attack: f32,
    pub release: f32,
    /// How much of each hold a fade takes, from 0 to 1, when smoothing is fade.
    pub fade: f32,
    pub smoothing: InterleaverSmoothing,
}

impl Default for SampleInterleaver {
    fn default() -> Self {
        Self {
            hold: 1.0,
            follow: 0.0,
            attack: 0.00007,
            release: 0.007,
            fade: 0.5,
            smoothing: InterleaverSmoothing::Off,
        }
    }
}

impl SampleInterleaver {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const HOLD: usize = 2;
    pub const FOLLOW: usize = 3;
    pub const ATTACK: usize = 4;
    pub const RELEASE: usize = 5;
    pub const FADE: usize = 6;
    /// The longest hold a host's automation reaches.
    pub const LONGEST: f32 = 4800.0;
}

struct InterleaverVoice {
    /// Whether b is playing.
    on_b: bool,
    /// Samples played of this side.
    count: u32,
    follower: FollowerVoice,
    smoothing: InterleaverSmoothing,
    /// Whether b played the sample before.
    was_b: bool,
    /// The sample before, of a and of b as heard, each channel, when polyBLEP.
    a_before: [f32; 2],
    b_before: [f32; 2],
    /// The sample before as given out, smoothed as far as is known, when polyBLEP.
    out_before: [f32; 2],
    /// How far the fade is towards b, from 0 to 1, when fade.
    place: f32,
}

impl InterleaverVoice {
    fn new(rate: f32, smoothing: InterleaverSmoothing) -> Self {
        Self {
            on_b: false,
            count: 0,
            follower: FollowerVoice::new(rate),
            smoothing,
            was_b: false,
            a_before: [0.0; 2],
            b_before: [0.0; 2],
            out_before: [0.0; 2],
            place: 0.0,
        }
    }
}

impl ModuleSpec for SampleInterleaver {
    fn name(&self) -> &'static str {
        "sample interleaver"
    }

    fn short_name(&self) -> &'static str {
        "interleaver"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "smoothing",
            value: SettingValue::Choice { chosen: self.smoothing.index(), options: options::INTERLEAVER_SMOOTHING },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "smoothing" => {
                let smoothing = InterleaverSmoothing::ALL[change.choice(options::INTERLEAVER_SMOOTHING)?];
                Ok(Arc::new(Self { smoothing, ..*self }))
            }
            _ => Err(EditError::NoSuchSetting),
        }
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
            Input::parameter("follow", self.follow, Combines::Adds)
                .range(0.0, 1.0)
                .nudged_by(0.1)
                .in_category("follower"),
            seconds_input("attack", self.attack, 0.00001).in_category("follower"),
            seconds_input("release", self.release, 0.001).in_category("follower"),
            Input::parameter("fade", self.fade, Combines::Adds).range(0.0, 1.0).nudged_by(0.1),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        usize::from(self.smoothing == InterleaverSmoothing::PolyBlep)
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<InterleaverVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let smoothing = self.smoothing;
        Each::build(numbering.count, || InterleaverVoice::new(rate, smoothing))
    }
}

impl Voice for InterleaverVoice {
    fn ended(&mut self) {
        self.on_b = false;
        self.count = 0;
        self.follower.level = 0.0;
        self.was_b = false;
        self.a_before = [0.0; 2];
        self.b_before = [0.0; 2];
        self.out_before = [0.0; 2];
        self.place = 0.0;
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let a = inputs.stereo(SampleInterleaver::A);
        let b = inputs.stereo(SampleInterleaver::B);
        let hold = inputs.mono(SampleInterleaver::HOLD);
        let follow = inputs.mono(SampleInterleaver::FOLLOW);
        let attack = inputs.mono(SampleInterleaver::ATTACK);
        let release = inputs.mono(SampleInterleaver::RELEASE);
        let fade = inputs.mono(SampleInterleaver::FADE);
        let [left, right] = outputs.stereo(0);
        let out = [left, right];
        for i in 0..out[0].len() {
            let size = a[0][i].abs().max(a[1][i].abs());
            let size = if size.is_finite() { size } else { 0.0 };
            let level = self.follower.follow(size, attack[i], release[i]);
            // Not a number follows not at all.
            let reach = if follow[i] >= 0.0 { follow[i].min(1.0) } else { 0.0 };
            let gain = 1.0 - reach + reach * level;
            // Not a number holds for one sample; past the longest, for the longest.
            let samples = hold[i].round().clamp(1.0, SampleInterleaver::LONGEST);
            match self.smoothing {
                InterleaverSmoothing::Off => {
                    for c in 0..2 {
                        out[c][i] = if self.on_b { b[c][i] * gain } else { a[c][i] };
                    }
                }
                InterleaverSmoothing::PolyBlep => {
                    let turned = self.on_b != self.was_b;
                    for c in 0..2 {
                        let a_now = a[c][i];
                        let b_now = b[c][i] * gain;
                        let mut now = if self.on_b { b_now } else { a_now };
                        if turned {
                            // The step from the old side to the new, between this sample and the
                            // one before, half a sample from each: polyBLEP's residual there is an
                            // eighth of it, before the step and after.
                            let to_b = (b_now + self.b_before[c] - a_now - self.a_before[c]) / 2.0;
                            let step = if self.on_b { to_b } else { -to_b };
                            self.out_before[c] += step / 8.0;
                            now -= step / 8.0;
                        }
                        out[c][i] = std::mem::replace(&mut self.out_before[c], now);
                        self.a_before[c] = a_now;
                        self.b_before[c] = b_now;
                    }
                    self.was_b = self.on_b;
                }
                InterleaverSmoothing::Fade => {
                    // Not a number fades not at all.
                    let share = if fade[i] >= 0.0 { fade[i].min(1.0) } else { 0.0 };
                    let length = (share * samples).max(1.0);
                    self.place = if self.on_b {
                        (self.place + 1.0 / length).min(1.0)
                    } else {
                        (self.place - 1.0 / length).max(0.0)
                    };
                    let mix = (1.0 - (PI * self.place).cos()) / 2.0;
                    for c in 0..2 {
                        // Either end is one side whole, as off has it, the other unheard even
                        // where it is not a number.
                        out[c][i] = match self.place {
                            0.0 => a[c][i],
                            1.0 => b[c][i] * gain,
                            _ => a[c][i] * (1.0 - mix) + b[c][i] * gain * mix,
                        };
                    }
                }
            }
            self.count += 1;
            if self.count >= samples as u32 {
                self.on_b = !self.on_b;
                self.count = 0;
            }
        }
    }
}
