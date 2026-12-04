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
//! layer = e * (noise or texture input)               each channel its own
//! texture = texture level * high cut(low cut(layer)) two 12 dB filters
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
//! With more than one band, the sound and the layer are each split by the same row of band
//! passes, and each band of the layer has the envelope of the same band of the sound: a small
//! vocoder, so a bright hit has bright noise and a dull one dull.
//!
//! ```text
//! f_b = 100 * 100^(b / (bands - 1)) Hz           b from 0; 100 Hz to 10 kHz, evenly in octaves
//! k   = 1.554 (r - 1) / sqrt(r),  r = f_1 / f_0  1 / Q of each of a band's two band passes
//! size_b = max(|band_b(left)|, |band_b(right)|)
//! layer  = high cut(low cut(sum over b of e_b * band_b(noise or texture input)))
//! ```
//!
//! A band is two of the state-variable band passes one after the other, 12 dB an octave either
//! side: one alone lets a tone two octaves off through only 15 dB down, and the texture would be
//! nearly everywhere whatever the sound. Two in a row are narrower than one, by
//! sqrt(2^(1/2) - 1) = 1 / 1.554, so each is made that much wider and neighbours still cross 3 dB
//! down, where two bands of noise add to what one is at its centre.
//!
//! Each band's envelope is the mode's, with followers and a gate of its own. A band pass is 0 dB
//! at its centre, so a sine there has the envelope it would have whole; a sound spread over many
//! bands has less in each than it has whole, which the sensitivity makes up.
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
//! `a_texture_of_noise_is_silent_until_the_sound_comes_and_its_dry_is_the_sound`; and
//! `a_texture_in_bands_is_where_the_sound_is`, noise under a 1 kHz sine 20 dB or more louder about
//! 1.2 kHz than about 8 kHz in eight bands, and within 6 dB in one.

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
    /// How many bands the sound is followed in, from 1, the whole sound, to [`Texture::MOST_BANDS`].
    pub bands: usize,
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
    /// The most bands: 64, a quarter of a tone apart less than a ninth of an octave, past what
    /// Ableton's vocoder, at 40, and most others have. They are boxed with the voice, as many as
    /// are set, and declared in its memory.
    pub const MOST_BANDS: usize = 64;
    /// The first and last bands' centres, in hertz.
    const LOWEST: f32 = 100.0;
    const HIGHEST: f32 = 10_000.0;
    /// How much wider each of two band passes in a row is, for the two to be as wide as one:
    /// 1 / sqrt(2^(1/2) - 1).
    const WIDER: f32 = 1.553_774;
    /// How far under its threshold an open gate closes, as a gain: 3 dB.
    const CLOSES: f32 = 0.707_945_8;
    /// Where its voices' noise streams begin, apart from the noise oscillator's.
    const STREAMS: usize = 0x5458_0000;
}

impl Texture {
    /// How many bands are made: none where the sound is followed whole.
    fn split(&self) -> usize {
        if self.bands > 1 { self.bands.min(Self::MOST_BANDS) } else { 0 }
    }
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
            bands: 1,
        }
    }
}

/// What turns a size into an envelope: the followers, the second the transient's slower or the
/// gate's holder, and whether the gate is open.
struct Detector {
    fast: FollowerVoice,
    slow: FollowerVoice,
    open: bool,
}

/// A sample of the inputs an envelope is made by.
#[derive(Clone, Copy)]
struct Shaping {
    attack: f32,
    release: f32,
    sensitivity: f32,
    curve: f32,
    threshold: f32,
}

impl Detector {
    fn new(rate: f32) -> Self {
        Self { fast: FollowerVoice::new(rate), slow: FollowerVoice::new(rate), open: false }
    }

    fn forget(&mut self) {
        self.fast.level = 0.0;
        self.slow.level = 0.0;
        self.open = false;
    }

    #[inline(always)]
    fn envelope(&mut self, mode: TextureMode, size: f32, by: Shaping) -> f32 {
        let size = if size.is_finite() { size } else { 0.0 };
        let envelope = match mode {
            TextureMode::Follow => curved(self.fast.follow(size * by.sensitivity, by.attack, by.release), by.curve),
            TextureMode::Duck => {
                let followed = self.fast.follow(size * by.sensitivity, by.attack, by.release);
                1.0 - curved(followed, by.curve).min(1.0)
            }
            TextureMode::Transient => {
                let heard = size * by.sensitivity;
                let fast = self.fast.follow(heard, by.attack, by.release);
                let slow = self.slow.follow(heard, by.release, by.release);
                curved((fast - slow).max(0.0), by.curve)
            }
            TextureMode::Gate => {
                let held = self.slow.follow(size, 0.0, by.release);
                if held >= by.threshold {
                    self.open = true;
                } else if held < by.threshold * Texture::CLOSES {
                    self.open = false;
                }
                self.fast.follow(if self.open { 1.0 } else { 0.0 }, by.attack, by.release)
            }
        };
        if envelope.is_finite() { envelope } else { 0.0 }
    }
}

/// One band of the split: its two band passes in a row for each channel of the sound and of the
/// layer, and its detector.
struct Band {
    g: f32,
    hears: [[Svf; 2]; 2],
    layer: [[Svf; 2]; 2],
    detector: Detector,
}

impl Band {
    /// A sample through two band passes in a row, each 0 dB at the centre.
    #[inline(always)]
    fn pass(stages: &mut [Svf; 2], x: f32, g: f32, k: f32) -> f32 {
        let (first, _) = stages[0].tick(x, g, k);
        let (second, _) = stages[1].tick(k * first, g, k);
        k * second
    }
}

struct TextureVoice {
    mode: TextureMode,
    input: bool,
    colour: NoiseColour,
    whole: Detector,
    /// How many of the bands are used, none where the sound is followed whole, and their damping.
    split: usize,
    k: f32,
    bands: Box<[Band]>,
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
            Setting {
                category: "",
                name: "bands",
                value: SettingValue::Whole { value: self.bands as i64, least: 1, most: Self::MOST_BANDS as i64 },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.mode = MODES[change.choice(MODE_NAMES)?],
            "source" => changed.input = change.choice(SOURCES)? == 1,
            "colour" => changed.colour = COLOURS[change.choice(options::COLOURS)?],
            "bands" => changed.bands = change.whole(1, Self::MOST_BANDS as i64)? as usize,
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
        Each::<TextureVoice>::memory(voices) + voices * self.split() * size_of::<Band>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let period = 1.0 / rate;
        let split = self.split();
        // Evenly in octaves from the lowest to the highest, neighbours crossing 3 dB down.
        let ratio = libm::powf(Self::HIGHEST / Self::LOWEST, 1.0 / (split.max(2) - 1) as f32);
        let mut voice = 0;
        Each::build(numbering.count, || {
            let stream = Self::STREAMS + 2 * (numbering.seed(voice) + 1);
            voice += 1;
            TextureVoice {
                mode: self.mode,
                input: self.input,
                colour: self.colour,
                whole: Detector::new(rate),
                split,
                k: Self::WIDER * (ratio - 1.0) / libm::sqrtf(ratio),
                bands: (0..split)
                    .map(|band| Band {
                        g: warped((Self::LOWEST * libm::powf(ratio, band as f32)).min(0.45 * rate), period),
                        hears: [[Svf::new(); 2]; 2],
                        layer: [[Svf::new(); 2]; 2],
                        detector: Detector::new(rate),
                    })
                    .collect(),
                streams: [NoiseStream::new(stream), NoiseStream::new(stream + 1)],
                cuts: [[Svf::new(); 2]; 2],
                period,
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
            let by = Shaping {
                attack: attack[at],
                release: release[at],
                sensitivity: sensitivity[at],
                curve: curve[at],
                threshold: threshold[at],
            };
            // The noise is drawn whichever the source, so that a source changed back is the same
            // noise.
            let noise = [self.streams[0].next(self.colour), self.streams[1].next(self.colour)];
            let layer = if self.input { [connected[0][at], connected[1][at]] } else { noise };
            let layer = layer.map(|sample| if sample.is_finite() { sample } else { 0.0 });
            let shaped = if self.split == 0 {
                let envelope = self.whole.envelope(self.mode, x[0].abs().max(x[1].abs()), by);
                [envelope * layer[0], envelope * layer[1]]
            } else {
                let k = self.k;
                let heard = x.map(|sample| if sample.is_finite() { sample } else { 0.0 });
                let mut sum = [0.0; 2];
                for band in self.bands.iter_mut() {
                    let left = Band::pass(&mut band.hears[0], heard[0], band.g, k);
                    let right = Band::pass(&mut band.hears[1], heard[1], band.g, k);
                    let envelope = band.detector.envelope(self.mode, left.abs().max(right.abs()), by);
                    for channel in 0..2 {
                        sum[channel] += envelope * Band::pass(&mut band.layer[channel], layer[channel], band.g, k);
                    }
                }
                sum
            };
            let (low, high) = (cut_at(low_cut[at], self.period), cut_at(high_cut[at], self.period));
            let mut heard = [0.0; 2];
            let mut alone = [0.0; 2];
            for channel in 0..2 {
                let [low_cut, high_cut] = &mut self.cuts[channel];
                let (band, under) = low_cut.tick(shaped[channel], low, DAMPING);
                let over = shaped[channel] - DAMPING * band - under;
                let (_, kept) = high_cut.tick(over, high, DAMPING);
                // Nothing of either sign is nothing: noise under an envelope of 0 is -0 half the
                // time, which a module built afresh, its noise elsewhere, would not match to the bit.
                alone[channel] = level[at] * kept + 0.0;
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
        self.whole.forget();
        for band in self.bands.iter_mut() {
            band.detector.forget();
            band.hears = [[Svf::new(); 2]; 2];
            band.layer = [[Svf::new(); 2]; 2];
        }
        self.cuts = [[Svf::new(); 2]; 2];
    }
}
