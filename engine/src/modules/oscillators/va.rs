//! The VA oscillator: a sine, triangle, saw, or square, swinging from -1 to 1, as a sound and as
//! an LFO alike. Inserted on its own it is a sound that follows the keys, per voice; inserted free
//! of anything it is a 2 Hz LFO with no key tracking, running free, global. Its voicing is per
//! voice with key tracking and global without.
//!
//! The phase, the shapes, and their polyBLEP and polyBLAMP corrections are
//! calmsynth_dsp::oscillator, whose `Oscillator::fill` makes each run; this module chooses the
//! input that sets the frequency, restarts the wave, and copies the left channel to the right
//! where both are alike to the bit. Edge smoothing is on for a sound and off for a modulator,
//! because the correction pulls the samples nearest a jump toward the middle, which anything that
//! reads the value sees once a cycle (calmsynth_dsp::oscillator::Smoothing). The 64-bit phase
//! costs about a tenth more than a 32-bit one in the sine benchmark, and is kept because the
//! wavetable oscillator needs it.
//!
//! Tested in dsp/src/oscillator.rs: the sine within 2e-7 of libm's, runs the same as single
//! samples, each shape plain away from its jumps and with no smoothing at every sample, backwards,
//! phase modulation corrected, and less aliasing than a plain saw; in testing/tests/signals.rs,
//! each channel following its own pitch, octaves, and running backwards; in
//! testing/tests/gestures.rs, smoothing off for one inserted free and on for one as a sound.
//!
//! Open: a retrigger locked to the host's transport, which needs the host's position reaching
//! modules; a once-through mode, one cycle and stop; a phase output and a sync input, as the
//! wavetable oscillator has.

use std::sync::Arc;

use calmsynth_dsp::{oscillator, pitch};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering,
    Output as OutputPort, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::{Retrigger, same};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// An oscillator, for sound and for modulating alike. Its output swings from -1 to 1.
///
/// Its parameters are its pitch, in semitones, and its phase, in cycles, which rests at nothing
/// and is added to. Both have two channels, and each channel of the output follows its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oscillator {
    pub shape: Shape,
    /// Where the pitch rests, in semitones: from the note played with a key tracking of 1, and
    /// from 440 Hz with one of 0.
    pub pitch: f32,
    /// How far the pitch follows the keyboard, from 0 to 1. At 0 the pitch is not used, and the
    /// frequency is; between, the note moves the pitch by that share of its distance from 440 Hz
    /// (calmsynth_dsp::pitch::tracked).
    pub tracking: f64,
    /// Where the frequency rests, in hertz, for a key tracking of 0.
    pub frequency: f32,
    /// When the wave goes back to its start; free running, it carries on from where it was.
    pub retrigger: Retrigger,
    /// Whether the saw's and square's jumps and the triangle's corners are smoothed over the
    /// sample either side, as a sound wants, or left plain, as a modulator wants: smoothed, a
    /// saw's sample nearest its jump sits anywhere between its ends.
    pub smoothing: Smoothing,
}

pub use calmsynth_dsp::oscillator::{Shape, Smoothing};

/// The smoothings, in the order the edge smoothing setting lists them.
const SMOOTHINGS_IN_ORDER: [Smoothing; 2] = [Smoothing::Smooth, Smoothing::None];

/// The shapes, in the order the shape setting lists them.
const SHAPES_IN_ORDER: [Shape; 4] = [Shape::Sine, Shape::Triangle, Shape::Saw, Shape::Square];

impl Oscillator {
    /// The pitch.
    pub const PITCH: usize = 0;
    /// The phase.
    pub const PHASE: usize = 1;
    /// The frequency, used instead of the pitch with a key tracking of 0.
    pub const FREQUENCY: usize = 2;
    /// The trigger, used where the retrigger is every trigger.
    pub const TRIGGER: usize = 3;

    /// A sine at a fixed frequency, which notes do not disturb: a modulator, its edges plain.
    pub fn hertz(frequency: f64) -> Self {
        Self {
            shape: Shape::Sine,
            pitch: 0.0,
            tracking: 0.0,
            frequency: frequency as f32,
            retrigger: Retrigger::Never,
            smoothing: Smoothing::None,
        }
    }

    /// A sine at a multiple of the note's frequency, which starts its wave with the note: a
    /// sound, its edges smoothed.
    pub fn ratio(ratio: f64) -> Self {
        Self {
            shape: Shape::Sine,
            pitch: pitch::semitones_between(1.0, ratio) as f32,
            tracking: 1.0,
            frequency: 440.0,
            retrigger: Retrigger::EveryNote,
            smoothing: Smoothing::Smooth,
        }
    }

    /// The same oscillator with another shape.
    pub fn shaped(self, shape: Shape) -> Self {
        Self { shape, ..self }
    }
}

struct OscillatorVoice {
    channels: [oscillator::Oscillator; 2],
    shape: Shape,
    smoothing: Smoothing,
    /// One over the sample rate.
    period: f64,
    retrigger: Retrigger,
    /// Which input gives the frequency: the pitch, or the frequency itself.
    by: usize,
}

impl ModuleSpec for Oscillator {
    fn name(&self) -> &'static str {
        "VA oscillator"
    }

    fn short_name(&self) -> &'static str {
        "VA"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    /// Free of anything, it is an LFO: at 2 Hz for all voices, which notes do not disturb, and
    /// its edges plain, so that a saw is a ramp at every sample.
    fn freed(&self) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self {
            tracking: 0.0,
            frequency: 2.0,
            retrigger: Retrigger::Never,
            smoothing: Smoothing::None,
            ..*self
        }))
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.shape == Shape::Sine { vec!["edge smoothing"] } else { Vec::new() }
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice {
                    chosen: SHAPES_IN_ORDER
                        .iter()
                        .position(|&shape| shape == self.shape)
                        .unwrap_or(0),
                    options: options::SHAPES,
                },
            },
            Setting {
                category: "",
                name: "edge smoothing",
                value: SettingValue::Choice {
                    chosen: SMOOTHINGS_IN_ORDER
                        .iter()
                        .position(|&smoothing| smoothing == self.smoothing)
                        .unwrap_or(0),
                    options: options::SMOOTHINGS,
                },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
            Setting {
                category: "",
                name: "retrigger",
                value: SettingValue::Choice {
                    chosen: self.retrigger.oscillator_choice(),
                    options: options::OSCILLATOR_RETRIGGERS,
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
            "shape" => changed.shape = SHAPES_IN_ORDER[change.choice(options::SHAPES)?],
            "edge smoothing" => {
                changed.smoothing = SMOOTHINGS_IN_ORDER[change.choice(options::SMOOTHINGS)?]
            }
            "key tracking" => changed.tracking = change.number()?,
            "retrigger" => {
                changed.retrigger =
                    Retrigger::for_oscillator(change.choice(options::OSCILLATOR_RETRIGGERS)?)
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking).used(self.tracking != 0.0),
            Input::stereo_parameter("phase", 0.0, Combines::Adds).unit("cycles"),
            Input::frequency("frequency", self.frequency).used(self.tracking == 0.0),
            self.retrigger.input(),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        if self.tracking == 0.0 {
            Voicing::Global
        } else {
            Voicing::PerVoice
        }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<OscillatorVoice>::memory(voices) + self.retrigger.memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let module = Each::build(voices, || OscillatorVoice {
            channels: [oscillator::Oscillator::new(); 2],
            shape: self.shape,
            smoothing: self.smoothing,
            period: 1.0 / config.sample_rate,
            retrigger: self.retrigger,
            by: if self.tracking == 0.0 {
                Oscillator::FREQUENCY
            } else {
                Oscillator::PITCH
            },
        });
        self.retrigger.wrap(module, Oscillator::TRIGGER, numbering)
    }
}

impl Voice for OscillatorVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(self.by);
        let phase = inputs.stereo(Oscillator::PHASE);
        let [left, right] = outputs.stereo(0);
        // Where the two sides are alike in every bit, the right is the left, and is copied.
        let alike = same(pitch[0], pitch[1])
            && same(phase[0], phase[1])
            && self.channels[0].same_as(&self.channels[1]);
        let channels = if alike { 1 } else { 2 };
        let made = [left, right];
        for (channel, made) in made.into_iter().enumerate().take(channels) {
            let (hertz, offsets) = (pitch[channel], phase[channel]);
            self.channels[channel].fill(self.shape, self.smoothing, made, hertz, self.period, offsets);
        }
        if alike {
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
            self.channels[1] = self.channels[0];
        }
    }

    fn note_on(&mut self, first: bool) {
        if self.retrigger.restarts(first) {
            self.restart();
        }
    }

    fn restart(&mut self) {
        self.channels = [oscillator::Oscillator::new(); 2];
    }
}
