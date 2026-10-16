//! The pickup.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::shaper::{Shape, Shaper};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// An electric piano's pickup (Rory, 3 October 2026: a module of its own): what a magnet and
/// coil make of a tine swinging past them, the flux through the coil for where the tine is,
///
/// ```text
/// flux(x) = 1 / (1 + ((x + offset) / distance)^2)
/// ```
///
/// which is greatest with the tine right before the pickup and falls away either side. The
/// distance is how far off the pickup is, and the offset how far to one side of it the tine
/// rests, both in the measure the sound is in, where a sound of full scale swings 1. What is
/// given out is the flux less what it is at rest, times the distance and the number that makes
/// its steepest slope 1 (calmsynth_dsp::shaper::Shape::Pickup): a quiet sound resting where the
/// slope is steepest, the distance over the square root of 3 to the side, comes out as it went
/// in, whatever the distance, so that the distance sets how much the sound is bent and not how
/// loud it is. At an offset of 0 the tine swings across the middle, each way alike, and the
/// note comes out an octave up.
///
/// It is antialiased and oversampled as the distortion is, whose shaper it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pickup {
    pub distance: f32,
    pub offset: f32,
    pub oversampling: Factor,
}

/// The nearest a pickup is brought, so that nothing is divided by nothing.
const NEAREST: f32 = 0.001;

/// The oversampling factors, in the order the setting lists them, which is the distortion's.
const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];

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
