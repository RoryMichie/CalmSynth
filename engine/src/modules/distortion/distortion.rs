//! The distortion: a waveshaper. The sound times its drive goes through a shape and is mixed with
//! the sound. Its voicing follows its inputs. The player's list shows a shortcut for each shape:
//! soft clipper, hard clipper, wavefolder, lopsided shaper, and Serum's, tube shaper, soft knee
//! clipper, diode clipper, diode sine shaper, linear wavefolder, sine wavefolder, zero square
//! shaper, asymmetric shaper, rectifier, sine shaper, stomp box, tape saturator. A new one is soft,
//! drive 6 dB, bias 0.2, mix 1, oversampled 4 times.
//!
//! The shapes and their antialiasing are calmsynth_dsp::shaper: the four of its own by their
//! antiderivatives, Serum's sample by sample as Serum's are (reference/serum-distortion.md). A
//! shape makes harmonics far above half the rate that fold back as tones that are no harmonic of
//! anything, so it is oversampled too, by the halfbands of calmsynth_dsp::oversample, Laurent de
//! Soras's polyphase IIR with Surge XT's steep coefficients. Being IIR they are late by a few
//! samples that differ with frequency, so no latency is declared; and the dry sound is mixed in at
//! the higher rate, so that dry and wet pass the same filters and do not comb.
//!
//! Tested in testing/tests/effects.rs: oversampled 4 times, a 3700 Hz sine driven four times over
//! folds back at least 80 dB less (45 for hard) than with none, measured 87.4 soft, 48.9 hard
//! (68.8 at 8 times, hard clipping's harmonics falling only as 1 / k^2), 86.3 fold, 87.1
//! lopsided; mixed to nothing with no oversampling it is the sound to the bit. dsp/src/shaper.rs
//! and dsp/src/oversample.rs hold the antialiasing and the halfbands. A saw at 8 voices costs 1.48
//! percent of real time with no oversampling, 4.17 at 2 times, 7.91 at 4, and 14.5 at 8, most of
//! it the antiderivatives' exponentials and logarithms at the higher rate.
//!
//! Open: the lopsided shape leaves an offset, as any curve that is not odd does (driven 17 dB with
//! a bias of 0.5, an FM bass came out with a mean of -0.36), wasting headroom and thumping where a
//! note starts and stops; a patch puts a DC blocker after it. Taking it out here, as hardware
//! does with a capacitor, would change saved patches by their offset.
//!
//! Oversampled, a shape held within 1 is not a ceiling: the halfbands' phase is not linear, so they
//! spread a sound's peaks as they pass. Bright noise is the worst of it, white noise within 1
//! coming back with the peaks of Gaussian noise of the same power, about 1.7 at 4 times with no
//! drive and 3.1 at 24 dB; music, whose peaks are already near that spread, moves far less. A clip
//! after the halfbands would hold 1 but bring back the folding the oversampling is for, so a
//! ceiling is a limiter's job, after the distortion.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::shaper::{self, Shaper};

use super::FACTORS;
use crate::document::EditError;
use crate::minimixer::{Reckoned, static_makeup};
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::mixing::mixed;
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// A waveshaper, its shape soft (tanh), hard (held at 1), fold (sin, folding back past 1),
/// lopsided (tanh moved by the bias, for even harmonics), or one of Serum's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distortion {
    pub shape: shaper::Shape,
    /// Where the drive rests, in dB; what is connected adds in dB, and the module is given the
    /// gain the dB are (docs/engine/modulation.md).
    pub drive: f32,
    /// Where the lopsided shape is moved along its curve; no other shape uses it.
    pub bias: f32,
    pub mix: f32,
    pub oversampling: Factor,
    /// Serum's shapes' drive, inside the shape, from 0 to 1 (dsp/src/shaper.rs).
    pub amount: f32,
}

impl Distortion {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const BIAS: usize = 2;
    pub const MIX: usize = 3;
    pub const AMOUNT: usize = 4;
    /// How many inputs of its own it has: the minimixer's input gain is the next, where it hears it.
    const OWN: usize = 5;
}

/// The shapes, in the order the shape setting lists them.
pub(crate) const SHAPES: [shaper::Shape; 16] = [
    shaper::Shape::Soft,
    shaper::Shape::Hard,
    shaper::Shape::Fold,
    shaper::Shape::Lopsided,
    shaper::Shape::Tube,
    shaper::Shape::SoftKnee,
    shaper::Shape::Diode,
    shaper::Shape::DiodeSine,
    shaper::Shape::LinearFold,
    shaper::Shape::SineFold,
    shaper::Shape::ZeroSquare,
    shaper::Shape::Asymmetric,
    shaper::Shape::Rectify,
    shaper::Shape::SineShaper,
    shaper::Shape::StompBox,
    shaper::Shape::Tape,
];

/// Whether a shape takes the amount, as Serum's do.
pub(crate) fn takes_amount(shape: shaper::Shape) -> bool {
    !matches!(
        shape,
        shaper::Shape::Soft
            | shaper::Shape::Hard
            | shaper::Shape::Fold
            | shaper::Shape::Lopsided
            | shaper::Shape::Pickup
    )
}

struct DistortionVoice {
    shape: shaper::Shape,
    factor: Factor,
    channels: [Shaper; 2],
    oversamplers: [Oversampler; 2],
    reckoned: Reckoned,
}

impl ModuleSpec for Distortion {
    fn name(&self) -> &'static str {
        "distortion/distortion"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice {
                    chosen: SHAPES.iter().position(|&s| s == self.shape).unwrap_or(0),
                    options: options::DISTORTIONS,
                },
            },
            Setting {
                category: "",
                name: "oversampling",
                value: SettingValue::Choice {
                    chosen: FACTORS.iter().position(|&f| f == self.oversampling).unwrap_or(0),
                    options: options::OVERSAMPLING,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "shape" => changed.shape = SHAPES[change.choice(options::DISTORTIONS)?],
            "oversampling" => changed.oversampling = FACTORS[change.choice(options::OVERSAMPLING)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::decibels("drive", self.drive).range(-24.0, 36.0),
            Input::parameter("bias", self.bias, Combines::Adds)
                .range(-1.0, 1.0)
                .used(self.shape == shaper::Shape::Lopsided),
            Input::parameter("mix", self.mix, Combines::Adds),
            Input::parameter("amount", self.amount, Combines::Adds).used(takes_amount(self.shape)),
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
        Each::<DistortionVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DistortionVoice {
            shape: self.shape,
            factor: config.beyond(self.oversampling),
            channels: [Shaper::new(); 2],
            oversamplers: [Oversampler::new(); 2],
            reckoned: Reckoned::new(config.sample_rate),
        })
    }
}

impl Voice for DistortionVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Distortion::AUDIO);
        let [drive, bias, mix, amount] =
            [Distortion::DRIVE, Distortion::BIAS, Distortion::MIX, Distortion::AMOUNT].map(|port| inputs.mono(port));
        // Serum's shapes take their amount where the others take the bias.
        let bias = if takes_amount(self.shape) { amount } else { bias };
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let shaper = &mut self.channels[channel];
            let oversampler = &mut self.oversamplers[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let (drive, bias, mix, shape) = (drive[at], bias[at], mix[at], self.shape);
                *out = oversampler
                    .run(self.factor, sound[channel][at], |x| mixed(x, shaper.next(shape, x * drive, bias), mix));
            }
        }
        // Static auto gain's makeup, where the minimixer asks: the reference sine through the
        // plain curve at the drive, mixed as the sound is.
        if let Some(gain) = Reckoned::input_gain(&inputs, &outputs, Distortion::OWN) {
            let shape = self.shape;
            for (at, made) in outputs.mono(1).iter_mut().enumerate() {
                let (drive, bias, mix) = (drive[at], bias[at], mix[at]);
                *made = self.reckoned.next([gain[at], drive], [bias, mix, 0.0, 0.0, 0.0, 0.0], || {
                    static_makeup(gain[at], |y| {
                        let made =
                            f64::from(mixed(y as f32, shape.curve(y * f64::from(drive), f64::from(bias)) as f32, mix));
                        [made, made]
                    })
                });
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.channels = [Shaper::new(); 2];
        self.oversamplers = [Oversampler::new(); 2];
        self.reckoned.reset();
    }
}
