//! The pickup: what an electric piano's magnet and coil make of a tine swinging past them. The
//! flux through the coil is greatest with the tine right before the pickup and falls away either
//! side, so the shape bends the sound by where it swings. Resting to one side, the note itself
//! comes through, and nearer, more of its harmonics; swinging across the middle, each way alike,
//! the note comes out an octave up, as a Rhodes's bell tone does. It is a shaper, so it is among
//! the distortion modules; a resonator's tine (engine/src/modules/filters/resonator.rs) struck by
//! a mallet is what it is made for. Its voicing follows its inputs.
//!
//! It is the distortion's shaper, calmsynth_dsp::shaper::Shape::Pickup, antialiased by its
//! antiderivative and oversampled as the distortion is.
//!
//! Tested in testing/tests/instrument.rs: a quiet sine resting the distance over sqrt 3 to the side
//! comes out as loud as it went in within 3 percent at distances of 1, a quarter, and a twentieth;
//! one swinging across the middle comes out an octave up with under a ten-thousandth at its own
//! pitch; a quarter the distance gives two and a half times the octave in a sound to the side; a
//! distance of nothing with an offset that is no number gives numbers. dsp/src/shaper.rs holds the
//! shape itself.
//!
//! Open: it gives the flux and not its rate of change, which a real coil gives and which is
//! brighter by 6 dB an octave. A real pickup is louder the nearer it is; this one is not, by
//! design. It has no mix.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::shaper::{Shape, Shaper};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};
use super::FACTORS;

/// A pickup, the flux through its coil for where the tine is,
///
/// ```text
/// flux(x) = 1 / (1 + ((x + offset) / distance)^2)
/// ```
///
/// given out less what it is at rest, times the distance and the number that makes its steepest
/// slope 1: a quiet sound resting where the slope is steepest, the distance over sqrt 3 to the
/// side, comes out as it went in, whatever the distance, so that the distance sets how much the
/// sound is bent and not how loud it is. A loud sound close to is quieter for it, squeezed under
/// the distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickup {
    /// How far off the pickup is, in the measure the sound is in, where a sound of full scale
    /// swings 1.
    pub distance: f32,
    /// How far to one side of the pickup the sound rests, in the same measure.
    pub offset: f32,
    pub oversampling: Factor,
}

/// The nearest a pickup is brought, so that nothing is divided by nothing.
const NEAREST: f32 = 0.001;

impl Pickup {
    pub const AUDIO: usize = 0;
    pub const DISTANCE: usize = 1;
    pub const OFFSET: usize = 2;
}

impl Default for Pickup {
    fn default() -> Self {
        Self {
            distance: 0.25,
            offset: 0.1,
            oversampling: Factor::Four,
        }
    }
}

struct PickupVoice {
    factor: Factor,
    channels: [Shaper; 2],
    oversamplers: [Oversampler; 2],
}

impl ModuleSpec for Pickup {
    fn name(&self) -> &'static str {
        "pickup"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "oversampling",
            value: SettingValue::Choice {
                chosen: FACTORS.iter().position(|&f| f == self.oversampling).unwrap_or(0),
                options: options::OVERSAMPLING,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "oversampling" => Ok(Arc::new(Self {
                oversampling: FACTORS[change.choice(options::OVERSAMPLING)?],
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("distance", self.distance, Combines::Adds)
                .range(0.01, 2.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::parameter("offset", self.offset, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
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
        Each::<PickupVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || PickupVoice {
            factor: self.oversampling,
            channels: [Shaper::new(); 2],
            oversamplers: [Oversampler::new(); 2],
        })
    }
}

impl Voice for PickupVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Pickup::AUDIO);
        let (distance, offset) = (inputs.mono(Pickup::DISTANCE), inputs.mono(Pickup::OFFSET));
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let shaper = &mut self.channels[channel];
            let oversampler = &mut self.oversamplers[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                // The shape takes the sound and the offset each as a share of the distance.
                let far = if distance[at].is_finite() { distance[at].max(NEAREST) } else { 1.0 };
                let near = 1.0 / far;
                let bias = if offset[at].is_finite() { offset[at] * near } else { 0.0 };
                *out = oversampler.run(self.factor, sound[channel][at], |x| {
                    far * shaper.next(Shape::Pickup, x * near, bias)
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
