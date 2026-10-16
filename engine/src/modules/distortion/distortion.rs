//! The distortion.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::shaper::{self, Shaper};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};
use crate::modules::effects::mixed;

/// A waveshaper: the sound times its drive, an input in dB that what is connected adds to and
/// that the module is given as a gain (Rory, 2 October 2026), through a shape, soft (tanh), hard (held at 1),
/// fold (sin, folding back past 1), or lopsided (tanh moved by the bias, for even harmonics),
/// antialiased by its antiderivative, and mixed with the sound. A shape makes harmonics far above
/// half the rate, which fold back as tones that are no harmonic of anything, so it is oversampled,
/// 4 times to begin with (Rory, 30 September 2026: an algorithm that leans on oversampling may
/// have its own), a setting from none to 8 times; the sound is mixed in at the higher rate too,
/// so that dry and wet pass the same filters. It is late by a few samples, not declared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distortion {
    pub shape: shaper::Shape,
    /// Where the drive rests, in dB.
    pub drive: f32,
    pub bias: f32,
    pub mix: f32,
    pub oversampling: Factor,
    /// Serum's shapes' drive, inside the shape, from 0 to 1 (dsp/src/shaper.rs).
    pub amount: f32,
}

const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];

impl Distortion {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const BIAS: usize = 2;
    pub const MIX: usize = 3;
    pub const AMOUNT: usize = 4;
}

const SHAPES: [shaper::Shape; 16] = [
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
fn takes_amount(shape: shaper::Shape) -> bool {
    !matches!(shape, shaper::Shape::Soft | shaper::Shape::Hard | shaper::Shape::Fold | shaper::Shape::Lopsided | shaper::Shape::Pickup)
}

struct DistortionVoice {
    shape: shaper::Shape,
    factor: Factor,
    channels: [Shaper; 2],
    oversamplers: [Oversampler; 2],
}

impl ModuleSpec for Distortion {
    fn name(&self) -> &'static str {
        "distortion"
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

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "shape" => changed.shape = SHAPES[change.choice(options::DISTORTIONS)?],
            "oversampling" => {
                changed.oversampling = FACTORS[change.choice(options::OVERSAMPLING)?]
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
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

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DistortionVoice {
            shape: self.shape,
            factor: self.oversampling,
            channels: [Shaper::new(); 2],
            oversamplers: [Oversampler::new(); 2],
        })
    }
}

impl Voice for DistortionVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Distortion::AUDIO);
        let [drive, bias, mix, amount] = [Distortion::DRIVE, Distortion::BIAS, Distortion::MIX, Distortion::AMOUNT]
            .map(|port| inputs.mono(port));
        // Serum's shapes take their amount where the others take the bias.
        let bias = if takes_amount(self.shape) { amount } else { bias };
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let shaper = &mut self.channels[channel];
            let oversampler = &mut self.oversamplers[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let (drive, bias, mix, shape) = (drive[at], bias[at], mix[at], self.shape);
                *out = oversampler.run(self.factor, sound[channel][at], |x| {
                    mixed(x, shaper.next(shape, x * drive, bias), mix)
                });
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.channels = [Shaper::new(); 2];
        self.oversamplers = [Oversampler::new(); 2];
    }
}
