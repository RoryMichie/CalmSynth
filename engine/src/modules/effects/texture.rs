//! The texture: a second sound, noise of its own or one connected, whose loudness is set by the
//! loudness of the sound passing through, and mixed with it. After Devious Machines' Texture:
//! sizzle that follows a snare, air that breathes with a pad, a click on every attack. The texture
//! alone is an output too.
//!
//! Each sample:
//!
//! ```text
//! size  = max(|left|, |right|)                       of the sound; not finite taken as 0
//! e     = the mode's envelope of size                below
//! layer = high cut(low cut(noise or texture input))  two 12 dB filters, each channel its own
//! texture = texture level * e * layer
//! audio   = dry level * sound + texture
//! ```
//!
//! The modes, with F a follower of attack and release (crate::modules::dynamics::FollowerVoice,
//! time constants in seconds), s the sensitivity as a gain, and c the curve:
//!
//! * **follow**: e = F(s size)^c.
//! * **duck**: e = 1 - min(1, F(s size)^c), the texture filling the gaps.
//! * **transient**: e = max(0, F(s size) - S(s size))^c, where S rises in the release rather
//!   than the attack: after a hit F is there in the attack and S catches it up in the release, so
//!   the texture is a burst on each attack that lasts about the release.
//! * **gate**: the size is held by a follower with no attack and the release; the gate opens when
//!   that reaches the threshold and closes when it is 3 dB under it, and e goes to 1 in the attack
//!   and to 0 in the release. Sensitivity and curve are not used.
//!
//! The curve is held from 0.1 to 8, and a curve of 1 costs no power function. The filters are the
//! state-variable filter at Butterworth's Q (calmsynth_dsp::svf), the low cut its high pass and
//! the high cut its low pass. Voice v draws its noise from random streams 2v + STREAMS and the one
//! after (modules/random.rs), each channel its own, apart from the noise oscillator's. Its voicing
//! follows its inputs, and it is not late. A voice told to forget keeps its place in its noise, as
//! an LFO keeps its phase: that is no sound held (testing/tests/forgetting.rs).
//!
//! Tested in testing/tests/effects.rs, `a_texture_follows_ducks_marks_attacks_and_gates`: with a
//! steady 1 connected as the texture, the texture output is the envelope itself: follow 63
//! percent of the way in its attack and at the level after, duck 1 less that, transient risen and
//! gone again, the gate open over its threshold and shut under it, the curve squaring; and
//! `a_texture_of_noise_is_silent_until_the_sound_comes_and_its_dry_is_the_sound`.

use std::sync::Arc;

use calmsynth_dsp::crossover::warped;
use calmsynth_dsp::svf::Svf;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::dynamics::{FollowerVoice, seconds_input};
use crate::modules::oscillators::{NoiseColour, NoiseStream};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// How the sound's loudness sets the texture's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureMode {
    Follow,
    Duck,
    Transient,
    Gate,
}

const MODES: [TextureMode; 4] = [TextureMode::Follow, TextureMode::Duck, TextureMode::Transient, TextureMode::Gate];
const MODE_NAMES: &[&str] = &["follow", "duck", "transient", "gate"];
const SOURCES: &[&str] = &["noise", "input"];
const COLOURS: [NoiseColour; 3] = [NoiseColour::White, NoiseColour::Pink, NoiseColour::Brown];

/// The texture: the times in seconds, the sensitivity, threshold, and levels in dB, and the cuts
/// in hertz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Texture {
    pub mode: TextureMode,
    /// Whether the texture is the texture input, in place of its own noise.
    pub input: bool,
    pub colour: NoiseColour,
    pub attack: f32,
    pub release: f32,
    pub sensitivity: f32,
    pub curve: f32,
    pub threshold: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub dry_level: f32,
    pub texture_level: f32,
}

impl Texture {
    pub const AUDIO: usize = 0;
    pub const ATTACK: usize = 1;
    pub const RELEASE: usize = 2;
    pub const SENSITIVITY: usize = 3;
    pub const CURVE: usize = 4;
    pub const THRESHOLD: usize = 5;
    pub const LOW_CUT: usize = 6;
    pub const HIGH_CUT: usize = 7;
    pub const DRY_LEVEL: usize = 8;
    pub const TEXTURE_LEVEL: usize = 9;
    pub const TEXTURE_INPUT: usize = 10;
    /// The texture output.
    pub const TEXTURE: usize = 1;
    /// How far under its threshold an open gate closes, as a gain: 3 dB.
    const CLOSES: f32 = 0.707_945_8;
    /// Where its voices' noise streams begin, apart from the noise oscillator's.
    const STREAMS: usize = 0x5458_0000;
}

impl Default for Texture {
    fn default() -> Self {
        Self {
            mode: TextureMode::Follow,
            input: false,
            colour: NoiseColour::White,
            attack: 0.005,
            release: 0.1,
            sensitivity: 0.0,
            curve: 1.0,
            threshold: -30.0,
            low_cut: 500.0,
            high_cut: 20_000.0,
            dry_level: 0.0,
            // White noise under a wide-open gate or duck peaks near 1.5: 12 dB down it leaves room.
            texture_level: -12.0,
        }
    }
}

struct TextureVoice {
    mode: TextureMode,
    input: bool,
    colour: NoiseColour,
    /// The follower, and the one that is the transient's slower or the gate's holder.
    fast: FollowerVoice,
    slow: FollowerVoice,
    open: bool,
    streams: [NoiseStream; 2],
    /// Each channel's low cut and high cut.
    cuts: [[Svf; 2]; 2],
    period: f32,
}

/// Butterworth's damping, 1 / Q.
const DAMPING: f32 = std::f32::consts::SQRT_2;

impl ModuleSpec for Texture {
    fn name(&self) -> &'static str {
        "texture"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice {
                    chosen: MODES.iter().position(|&mode| mode == self.mode).unwrap_or(0),
                    options: MODE_NAMES,
                },
            },
            Setting {
                category: "",
                name: "source",
                value: SettingValue::Choice { chosen: usize::from(self.input), options: SOURCES },
            },
            Setting {
                category: "",
                name: "colour",
                value: SettingValue::Choice {
                    chosen: COLOURS.iter().position(|&c| c == self.colour).unwrap_or(0),
                    options: options::COLOURS,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.mode = MODES[change.choice(MODE_NAMES)?],
            "source" => changed.input = change.choice(SOURCES)? == 1,
            "colour" => changed.colour = COLOURS[change.choice(options::COLOURS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let gated = self.mode == TextureMode::Gate;
        let cut = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("Hz")
                .range(20.0, 20_000.0)
                .depth(0.0, 1000.0)
                .nudged_by(50.0)
                .pitched()
        };
        vec![
            // Measured and, by the dry level, passed through.
            Input::audio("audio"),
            seconds_input("attack", self.attack, 0.001),
            seconds_input("release", self.release, 0.01),
            Input::decibels("sensitivity", self.sensitivity).range(-24.0, 24.0).used(!gated),
            Input::parameter("curve", self.curve, Combines::Adds)
                .range(0.25, 4.0)
                .depth(0.0, 1.0)
                .nudged_by(0.25)
                .used(!gated),
            Input::decibels("threshold", self.threshold).range(-60.0, 0.0).used(gated),
            cut("low cut", self.low_cut),
            cut("high cut", self.high_cut),
            Input::decibels("dry level", self.dry_level).range(-60.0, 12.0),
            Input::decibels("texture level", self.texture_level).range(-60.0, 12.0),
            Input::audio("texture input").used(self.input),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio"), Output::audio("texture")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<TextureVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let mut voice = 0;
        Each::build(numbering.count, || {
            let stream = Self::STREAMS + 2 * (numbering.number(voice) + 1);
            voice += 1;
            TextureVoice {
                mode: self.mode,
                input: self.input,
                colour: self.colour,
                fast: FollowerVoice::new(rate),
                slow: FollowerVoice::new(rate),
                open: false,
                streams: [NoiseStream::new(stream), NoiseStream::new(stream + 1)],
                cuts: [[Svf::new(); 2]; 2],
                period: 1.0 / rate,
            }
        })
    }
}

/// An envelope through the curve, held from 0.1 to 8; a curve of 1 is the envelope.
#[inline(always)]
fn curved(envelope: f32, curve: f32) -> f32 {
    if curve == 1.0 || curve.is_nan() { envelope } else { libm::powf(envelope.max(0.0), curve.clamp(0.1, 8.0)) }
}

/// A cut's frequency as the filter takes it; not finite, taken as the lowest.
#[inline(always)]
fn cut_at(hertz: f32, period: f32) -> f32 {
    warped(if hertz.is_finite() { hertz } else { 0.0 }, period)
}

impl Voice for TextureVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Texture::AUDIO);
        let connected = inputs.stereo(Texture::TEXTURE_INPUT);
        let [attack, release, sensitivity, curve, threshold, low_cut, high_cut, dry, level] = [
            Texture::ATTACK,
            Texture::RELEASE,
            Texture::SENSITIVITY,
            Texture::CURVE,
            Texture::THRESHOLD,
            Texture::LOW_CUT,
            Texture::HIGH_CUT,
            Texture::DRY_LEVEL,
            Texture::TEXTURE_LEVEL,
        ]
        .map(|port| inputs.mono(port));
        let [[left, right], [texture_left, texture_right]] = outputs.stereo_pair(0, Texture::TEXTURE);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let size = x[0].abs().max(x[1].abs());
            let size = if size.is_finite() { size } else { 0.0 };
            let envelope = match self.mode {
                TextureMode::Follow => {
                    curved(self.fast.follow(size * sensitivity[at], attack[at], release[at]), curve[at])
                }
                TextureMode::Duck => {
                    let followed = self.fast.follow(size * sensitivity[at], attack[at], release[at]);
                    1.0 - curved(followed, curve[at]).min(1.0)
                }
                TextureMode::Transient => {
                    let heard = size * sensitivity[at];
                    let fast = self.fast.follow(heard, attack[at], release[at]);
                    let slow = self.slow.follow(heard, release[at], release[at]);
                    curved((fast - slow).max(0.0), curve[at])
                }
                TextureMode::Gate => {
                    let held = self.slow.follow(size, 0.0, release[at]);
                    if held >= threshold[at] {
                        self.open = true;
                    } else if held < threshold[at] * Texture::CLOSES {
                        self.open = false;
                    }
                    self.fast.follow(if self.open { 1.0 } else { 0.0 }, attack[at], release[at])
                }
            };
            let envelope = if envelope.is_finite() { envelope } else { 0.0 };
            let (low, high) = (cut_at(low_cut[at], self.period), cut_at(high_cut[at], self.period));
            let mut heard = [0.0; 2];
            let mut alone = [0.0; 2];
            for channel in 0..2 {
                // The noise is drawn whichever the source, so that a source changed back is the
                // same noise.
                let noise = self.streams[channel].next(self.colour);
                let layer = if self.input { connected[channel][at] } else { noise };
                let layer = if layer.is_finite() { layer } else { 0.0 };
                let [low_cut, high_cut] = &mut self.cuts[channel];
                let (band, under) = low_cut.tick(layer, low, DAMPING);
                let over = layer - DAMPING * band - under;
                let (_, kept) = high_cut.tick(over, high, DAMPING);
                // Nothing of either sign is nothing: noise under an envelope of 0 is -0 half the
                // time, which a module built afresh, its noise elsewhere, would not match to the bit.
                alone[channel] = level[at] * envelope * kept + 0.0;
                heard[channel] = dry[at] * x[channel] + alone[channel];
            }
            left[at] = heard[0];
            right[at] = heard[1];
            texture_left[at] = alone[0];
            texture_right[at] = alone[1];
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its followers and
    /// filters hold, and its gate is shut; its noise carries on.
    fn ended(&mut self) {
        self.fast.level = 0.0;
        self.slow.level = 0.0;
        self.open = false;
        self.cuts = [[Svf::new(); 2]; 2];
    }
}
