//! The imager: a stereo widener whose mono sum is the sound. It makes a side from the mid and adds
//! it, and a side cancels when the channels are summed, so mono is neither combed nor quieter at
//! any width. Below the spread frequency the made side is a quarter of a cycle from the mid, so
//! both channels stay flat and as loud as each other; above it the side is turned further, so the
//! highs lean left and right in turn, `density` corners an octave, as the ear hears level there and
//! not phase. Why that is the one side to make, and how the two are joined, is
//! calmsynth_dsp::imager's header.
//!
//! A stereo sound keeps its own side, turned in phase as its mid is, and the made side is added to
//! it. Below the mono-below frequency the whole side is cut, by the width module's Butterworth high
//! pass (width.rs). The drift wanders the made side's corners, so which highs lean which way moves
//! and the mono sum does not; each voice's wanders are seeded by its number. Its voicing follows its
//! inputs, and it offers tempo sync by its mono below and drift rate. Changing a setting rebuilds it.
//!
//! In stereo it is louder by 10 log10(1 + width^2) dB, 0.97 dB at 0.5 and 3 dB at 1, and in mono not
//! at all. That is not made up: turning the sides down would turn mono down with them.
//!
//! Tested in dsp/src/imager.rs (the mono sum within 0.02 dB at ten frequencies; both channels flat
//! below the spread and leaning above it; drift moving the channels and not their sum) and
//! testing/tests/stereo.rs: a saw's mono sum within 0.05 dB of the saw's power, and at no width a
//! mono sound the same on both sides to the bit.
//!
//! Open: the narrowing around the spread frequency could be lessened by a steeper crossover, or by
//! starting the chain where its phase at the spread is a whole number of half cycles; a correlation
//! readout beside it, for checking mono (docs/ideas.md, section 1.3); the spread above 1 kHz and the
//! density of 3 are chosen, not settled by ear.

use std::sync::Arc;

use calmsynth_dsp::crossover::warped;
use calmsynth_dsp::imager::{self, MOST_CORNERS};

use crate::modules::random::seed;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// A stereo imager whose mono sum is the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Imager {
    /// The made side's size against the mid, 0 to 2.
    pub width: f32,
    /// Hertz below which the side is cut; at 0 or below, none.
    pub mono_below: f32,
    /// Octaves each corner wanders either way.
    pub drift: f32,
    /// About how often each corner's wander turns, in hertz.
    pub drift_rate: f32,
    /// A setting: where the highs begin to lean, in hertz. At 20 kHz, or above 0.45 of the rate,
    /// nothing leans and the whole side is the quarter cycle.
    pub spread: f32,
    /// A setting: the corners an octave.
    pub density: usize,
}

impl Imager {
    pub const AUDIO: usize = 0;
    pub const WIDTH: usize = 1;
    pub const MONO_BELOW: usize = 2;
    pub const DRIFT: usize = 3;
    pub const DRIFT_RATE: usize = 4;
    pub const MOST_DENSITY: usize = 8;
    pub const LOWEST_SPREAD: f64 = 100.0;
    pub const HIGHEST_SPREAD: f64 = 20_000.0;
}

impl Default for Imager {
    fn default() -> Self {
        Self {
            width: 0.5,
            mono_below: 100.0,
            drift: 0.0,
            drift_rate: 0.2,
            spread: 1000.0,
            density: 3,
        }
    }
}

struct ImagerVoice {
    imager: imager::Imager,
    period: f32,
}

impl ModuleSpec for Imager {
    fn name(&self) -> &'static str {
        "imager"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "spread above",
                value: SettingValue::Number {
                    value: f64::from(self.spread),
                    unit: "Hz",
                },
            },
            Setting {
                category: "",
                name: "density",
                value: SettingValue::Whole {
                    value: self.density as i64,
                    least: 1,
                    most: Self::MOST_DENSITY as i64,
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "spread above" => match change.number()? {
                hertz if (Self::LOWEST_SPREAD..=Self::HIGHEST_SPREAD).contains(&hertz) => {
                    Ok(Arc::new(Self {
                        spread: hertz as f32,
                        ..*self
                    }))
                }
                _ => Err(EditError::OutOfRange),
            },
            "density" => Ok(Arc::new(Self {
                density: change.whole(1, Self::MOST_DENSITY as i64)? as usize,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("width", self.width, Combines::Adds).range(0.0, 2.0),
            Input::parameter("mono below", self.mono_below, Combines::Adds)
                .unit("Hz")
                .range(0.0, 500.0)
                .depth(0.0, 100.0)
                .nudged_by(10.0),
            Input::parameter("drift", self.drift, Combines::Adds)
                .unit("octaves")
                .range(0.0, 2.0)
                .depth(0.0, 0.5)
                .nudged_by(0.1),
            Input::parameter("drift rate", self.drift_rate, Combines::Adds)
                .unit("Hz")
                .range(0.0, 10.0)
                .depth(0.0, 1.0)
                .nudged_by(0.1),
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
        Each::<ImagerVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        let density = self.density.clamp(1, Self::MOST_DENSITY);
        debug_assert!(density as f64 * (Self::HIGHEST_SPREAD / Self::LOWEST_SPREAD).log2() < MOST_CORNERS as f64);
        Each::build(numbering.count, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            ImagerVoice {
                imager: imager::Imager::new(
                    f64::from(self.spread),
                    density,
                    config.sample_rate,
                    seed(number),
                ),
                period: (1.0 / config.sample_rate) as f32,
            }
        })
    }
}

impl Voice for ImagerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(Imager::AUDIO);
        let width = inputs.mono(Imager::WIDTH);
        let below = inputs.mono(Imager::MONO_BELOW);
        let drift = inputs.mono(Imager::DRIFT);
        let drift_rate = inputs.mono(Imager::DRIFT_RATE);
        let [left, right] = outputs.stereo(0);
        for at in 0..l.len() {
            let g = if below[at] > 0.0 {
                warped(below[at], self.period)
            } else {
                0.0
            };
            [left[at], right[at]] =
                self.imager
                    .next(l[at], r[at], width[at], g, drift[at], drift_rate[at]);
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.imager.clear();
    }
}
