//! The envelope: attack, decay, sustain, and release, from 0 to 1, over the stages of
//! calmsynth_dsp::envelope, which holds their arithmetic: the timed curves and their halfway
//! levels, the exponential falls of 60 dB, stages timed from full, and holding at the sustain. Per
//! voice to begin with; it may be global or follow (docs/engine/voices.md). A per-voice envelope
//! holds its voice until it comes to rest, so its release is what ends a voice (`Voice::holds`).
//!
//! A new envelope is timed, attack 0.005 s, decay 0.3 s, sustain 0.7, release 0.3 s, every stage
//! straight: exponential times, a fall of 60 dB, are routinely taken for a fault by new players, a
//! "0.3 s" exponential release being audible for far less. A stage timed from full lasts its share
//! of a fall from full to nothing, as an analog envelope's does: a release from half the level
//! lasts half its time. A patch rebuilding an analog envelope could feed the level back into the
//! release, a sample late, times the time, and play the same samples to the bit, but that puts the
//! envelope on a cycle, run a sample at a time.
//!
//! The times, sustain, halfways, and hold are inputs, so they may be modulated (velocity on the
//! decay); exponential stages take a change at once, and timed stages keep what they began with.
//! The setting names attack, decay, sustain, and release are still accepted, as those inputs'
//! rests, so that a patch saved when they were settings loads. The hold is last among the inputs,
//! so that the others keep their numbers; Serum's envelopes have it (docs/cli/import.md).
//!
//! Tested in dsp/src/envelope.rs (each stage's length, curve, and halfway; timed from full; an
//! attack opened again on its curve) and testing/tests/envelope.rs (a sustain turned mid-note,
//! holding its sustain the same as working every sample, velocity on the decay, times saved as
//! settings, a new envelope's shapes, which halfways are in use, timed releases, timed from full
//! as a release fed its own level, to the bit); testing/tests/modulators.rs (one-shot, gated, and
//! looping, and the end output); testing/tests/logic.rs (the gate input, straight, following the
//! key, and a retriggering note waiting for its gate). The random patches include envelopes with
//! timed stages and halfways.

use std::sync::Arc;

use calmsynth_dsp::envelope;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering,
    Output as OutputPort, Voice, VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::Retrigger;
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// An envelope of attack, decay, sustain, and release. Its output runs from 0 to 1, and may be
/// connected to any parameter.
///
/// It opens and closes by the gate it hears, which is the key held and its gate input open,
/// together, the input heard through a gate (`Gate`). The gate input rests at 1 and what is connected to it
/// multiplies, so that with nothing connected the envelope follows the key; with a rhythm
/// connected, it follows the rhythm while the key is held and closes with the key, so no gate
/// keeps a released voice sounding.
///
/// Its mode says what happens once the decay has run its time: gated, it goes on to the sustain
/// level and holds there until the gate closes; one-shot, it releases whatever the gate does, so
/// a gate of any length plays attack, decay, and release, as a drum or a pluck wants; looping, it
/// attacks again from where it is, for as long as the gate is open, and releases when it closes.
/// Its end output gives out 1 for the one sample at which the release comes to its end, a
/// trigger for a one-shot envelope after it. Both outputs are sound.
///
/// The decay and release are each timed, their times the seconds to reach the sustain level or
/// nothing exactly, or exponential, their times a fall of 60 dB; the attack is always timed.
/// A timed stage's curve is its level halfway through, as a share of its height from 0 to 1,
/// a half a straight line, and it takes its time and curve when it begins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Envelope {
    /// Seconds to rise from nothing to full.
    pub attack: f64,
    /// Seconds to fall 60 dB of the way from full to the sustain level, or, timed, all of it.
    pub decay: f64,
    /// The level held while the key is, from 0 to 1.
    pub sustain: f32,
    /// Seconds to fall 60 dB once the key is released, or, timed, to nothing.
    pub release: f64,
    /// Seconds the level is held at full between the attack and the decay.
    pub hold: f64,
    pub retrigger: Retrigger,
    pub mode: EnvelopeMode,
    /// Whether it begins again when its note glides to another key, legato, as it would for a
    /// new note, whatever `retrigger` says.
    pub retrigger_on_glide: bool,
    pub curves: EnvelopeCurves,
}

/// How an envelope's stages run: the decay and release each timed or exponential, and where the
/// three halfway inputs rest, each a share of its stage's height from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EnvelopeCurves {
    pub decay: StageShape,
    pub release: StageShape,
    pub attack_halfway: f32,
    pub decay_halfway: f32,
    pub release_halfway: f32,
}

impl EnvelopeCurves {
    /// The halfway level of a straight line.
    pub const STRAIGHT: f32 = 0.5;
    /// Straight, and exponential: the envelope as it was first made.
    pub const EXPONENTIAL: Self = Self {
        decay: StageShape::Exponential,
        release: StageShape::Exponential,
        attack_halfway: Self::STRAIGHT,
        decay_halfway: Self::STRAIGHT,
        release_halfway: Self::STRAIGHT,
    };
}

impl Default for EnvelopeCurves {
    /// A new envelope's: the decay and release timed, so that each lasts the seconds it says,
    /// and every stage straight.
    fn default() -> Self {
        Self {
            decay: StageShape::Timed,
            release: StageShape::Timed,
            ..Self::EXPONENTIAL
        }
    }
}

/// Whether a stage's time is the whole of it, a fall of 60 dB, or the whole of a fall from full,
/// of which a shorter fall lasts its share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageShape {
    Exponential,
    Timed,
    TimedFromFull,
}

impl StageShape {
    /// Whether the stage lasts a time it reaches its end at, along the curve its halfway sets.
    pub fn timed(self) -> bool {
        self != Self::Exponential
    }
}

const STAGE_SHAPES: [StageShape; 3] = [StageShape::Timed, StageShape::Exponential, StageShape::TimedFromFull];

pub use calmsynth_dsp::envelope::Mode as EnvelopeMode;

const ENVELOPE_MODES: [EnvelopeMode; 3] = [
    EnvelopeMode::Gated,
    EnvelopeMode::OneShot,
    EnvelopeMode::Looping,
];

impl Envelope {
    /// The gate input.
    pub const GATE: usize = 0;
    /// The attack, decay, and release, in seconds, and the sustain level: inputs, so that they
    /// move while a note sounds and may be modulated.
    pub const ATTACK: usize = 1;
    pub const DECAY: usize = 2;
    pub const SUSTAIN: usize = 3;
    pub const RELEASE: usize = 4;
    /// The halfway levels of the attack, decay, and release, each a share from 0 to 1.
    pub const ATTACK_HALFWAY: usize = 5;
    pub const DECAY_HALFWAY: usize = 6;
    pub const RELEASE_HALFWAY: usize = 7;
    /// The hold, in seconds: last, so that the ports before it keep their numbers.
    pub const HOLD: usize = 8;
    /// The longest a stage may be, in seconds.
    pub const LONGEST: f64 = 60.0;
    /// The level output.
    pub const LEVEL: usize = 0;
    /// The end output.
    pub const END: usize = 1;
}

struct EnvelopeVoice {
    envelope: envelope::Envelope,
    shape: envelope::Shape,
    /// The attack, decay, sustain, release, halfway levels, and hold the shape was made from, as
    /// heard.
    made_from: [f32; 8],
    mode: EnvelopeMode,
    decay_shape: StageShape,
    release_shape: StageShape,
    sample_rate: f64,
    /// The gate input, as heard.
    heard: Gate,
    /// The gate the envelope follows, the key and the input together, as it was at the sample
    /// before.
    gate_was: bool,
    /// Set by a note that is to begin the envelope again though the gate never closed.
    again: bool,
    retrigger: Retrigger,
    on_glide: bool,
    /// Whether closing the gate is ignored, as a one-shot envelope ignores it.
    one_shot: bool,
    /// Whether the gate input hears note numbers, and the number it last heard: a change to
    /// another that is not 0 begins the envelope again.
    numbered: bool,
    number: f32,
}

impl ModuleSpec for Envelope {
    fn name(&self) -> &'static str {
        "envelope"
    }

    fn short_name(&self) -> &'static str {
        "env"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice {
                    chosen: ENVELOPE_MODES
                        .iter()
                        .position(|&m| m == self.mode)
                        .unwrap_or(0),
                    options: options::ENVELOPE_MODES,
                },
            },
            Setting {
                category: "",
                name: "retrigger",
                value: SettingValue::Choice {
                    chosen: match self.retrigger {
                        // An envelope is never made free running; were it, it would begin with
                        // every note.
                        Retrigger::EveryNote | Retrigger::Never | Retrigger::Trigger => 0,
                        Retrigger::FirstNote => 1,
                    },
                    options: options::RETRIGGERS,
                },
            },
            Setting {
                category: "",
                name: "retrigger on glide",
                value: SettingValue::Switch(self.retrigger_on_glide),
            },
            stage_shape("decay shape", self.curves.decay),
            stage_shape("release shape", self.curves.release),
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        let time = |change: &SettingChange| {
            let seconds = change.number()?;
            if (0.0..=60.0).contains(&seconds) {
                Ok(seconds)
            } else {
                Err(EditError::OutOfRange)
            }
        };
        match name {
            // Settings once, and inputs now: a patch saved when they were settings gives them as
            // settings, which are taken as where the inputs rest.
            "attack" => changed.attack = time(change)?,
            "decay" => changed.decay = time(change)?,
            "release" => changed.release = time(change)?,
            "hold" => changed.hold = time(change)?,
            "sustain" => {
                let level = change.number()?;
                if !(0.0..=1.0).contains(&level) {
                    return Err(EditError::OutOfRange);
                }
                changed.sustain = level as f32;
            }
            "mode" => changed.mode = ENVELOPE_MODES[change.choice(options::ENVELOPE_MODES)?],
            "retrigger" => {
                changed.retrigger = match change.choice(options::RETRIGGERS)? {
                    0 => Retrigger::EveryNote,
                    _ => Retrigger::FirstNote,
                };
            }
            "retrigger on glide" => changed.retrigger_on_glide = change.switch()?,
            "decay shape" => {
                changed.curves.decay = STAGE_SHAPES[change.choice(options::STAGE_SHAPES)?];
            }
            "release shape" => {
                changed.curves.release = STAGE_SHAPES[change.choice(options::STAGE_SHAPES)?];
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let time = |name, rest: f64| {
            Input::parameter(name, rest as f32, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.1)
                .nudged_by(0.01)
        };
        // A halfway is used only where its stage is timed, as an exponential stage has no curve
        // to set.
        let halfway = |name, rest: f32, shape: StageShape| {
            Input::parameter(name, rest, Combines::Adds)
                .depth(0.0, 0.25)
                .nudged_by(0.05)
                .used(shape.timed())
        };
        vec![
            Input::gate("gate", 1.0, Combines::Multiplies),
            time("attack", self.attack),
            time("decay", self.decay),
            Input::parameter("sustain", self.sustain, Combines::Adds)
                .depth(0.0, 0.25)
                .nudged_by(0.05),
            time("release", self.release),
            halfway("attack halfway", self.curves.attack_halfway, StageShape::Timed),
            halfway("decay halfway", self.curves.decay_halfway, self.curves.decay),
            halfway("release halfway", self.curves.release_halfway, self.curves.release),
            time("hold", self.hold),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![
            OutputPort::mono("level", 0.0, 1.0).sound(),
            OutputPort::mono("end", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<EnvelopeVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        // Made from the rests as the inputs hear them, so that the shape depends on nothing else.
        let made_from = [
            self.attack as f32,
            self.decay as f32,
            self.sustain,
            self.release as f32,
            self.curves.attack_halfway,
            self.curves.decay_halfway,
            self.curves.release_halfway,
            self.hold as f32,
        ];
        let [decay_shape, release_shape] = [self.curves.decay, self.curves.release];
        let shape = shape_of(made_from, [decay_shape, release_shape], config.sample_rate)
            .with_mode(self.mode);
        Each::build(voices, || EnvelopeVoice {
            envelope: envelope::Envelope::new(),
            shape,
            made_from,
            mode: self.mode,
            decay_shape,
            release_shape,
            sample_rate: config.sample_rate,
            heard: Gate::default(),
            gate_was: false,
            again: false,
            retrigger: self.retrigger,
            on_glide: self.retrigger_on_glide,
            one_shot: self.mode == EnvelopeMode::OneShot,
            numbered: numbering.hears_numbers(Envelope::GATE),
            number: 0.0,
        })
    }
}

fn stage_shape(name: &'static str, shape: StageShape) -> Setting {
    Setting {
        category: "",
        name,
        value: SettingValue::Choice {
            chosen: STAGE_SHAPES.iter().position(|&s| s == shape).unwrap_or(0),
            options: options::STAGE_SHAPES,
        },
    }
}

/// The shape of an envelope from its attack, decay, sustain, release, and halfway levels as
/// heard: times held from nothing to [`Envelope::LONGEST`], the sustain from 0 to 1, anything
/// not a number as nothing, and a halfway not a number as straight.
fn shape_of(
    [attack, decay, sustain, release, attack_halfway, decay_halfway, release_halfway, hold]: [f32; 8],
    [decay_shape, release_shape]: [StageShape; 2],
    sample_rate: f64,
) -> envelope::Shape {
    let time = |seconds: f32| {
        let seconds = f64::from(seconds);
        if seconds.is_nan() {
            0.0
        } else {
            seconds.clamp(0.0, Envelope::LONGEST)
        }
    };
    let level = if sustain.is_nan() { 0.0 } else { sustain.clamp(0.0, 1.0) };
    // A share of the stage's height, which the curve holds from 0.001 to 0.999.
    let timed = |shape: StageShape, share: f32| {
        shape.timed().then(|| f64::from(share))
    };
    envelope::Shape::new(time(attack), time(decay), level, time(release), sample_rate).with_curves(
        envelope::Curves {
            attack: f64::from(attack_halfway),
            decay: timed(decay_shape, decay_halfway),
            release: timed(release_shape, release_halfway),
        },
    )
    .with_hold(time(hold), sample_rate)
    .from_full(decay_shape == StageShape::TimedFromFull, release_shape == StageShape::TimedFromFull)
}

impl Voice for EnvelopeVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        // The key does not change within a span, but the gate input may at any sample.
        let heard = inputs.mono(Envelope::GATE);
        let stages = [
            Envelope::ATTACK,
            Envelope::DECAY,
            Envelope::SUSTAIN,
            Envelope::RELEASE,
            Envelope::ATTACK_HALFWAY,
            Envelope::DECAY_HALFWAY,
            Envelope::RELEASE_HALFWAY,
            Envelope::HOLD,
        ]
        .map(|port| inputs.mono(port));
        // Stages that stand still through the span are looked at once, at its first sample.
        let still = stages.iter().all(|stage| crate::module::steady(stage).is_some());
        let gate_still = crate::module::steady(heard).is_some();
        let [level, end] = outputs.mono_pair(Envelope::LEVEL, Envelope::END);
        for at in 0..level.len() {
            let input = heard[at];
            let now = stages.map(|stage| stage[if still { 0 } else { at }]);
            if (!still || at == 0) && now.map(f32::to_bits) != self.made_from.map(f32::to_bits) {
                self.made_from = now;
                self.shape = shape_of(
                    now,
                    [self.decay_shape, self.release_shape],
                    self.sample_rate,
                )
                .with_mode(self.mode);
            }
            self.heard.hear(input);
            if self.numbered {
                self.again |= input != self.number && input != 0.0 && self.number != 0.0;
                self.number = input;
            }
            let gate = note.gate && self.heard.open;
            if gate && (!self.gate_was || self.again) {
                self.envelope.open();
            } else if !gate && self.gate_was && !self.one_shot {
                self.envelope.close();
            }
            self.gate_was = gate;
            // A note that begins the envelope again does so where the gate is open: at once, or
            // when it opens.
            self.again &= !gate;
            level[at] = self.envelope.next(&self.shape);
            end[at] = if self.envelope.ended() { 1.0 } else { 0.0 };
            // Holding its sustain, with nothing it hears moving for the rest of the span, every
            // sample after is this one: the same as working each out.
            if still && gate_still && !self.again && self.envelope.holding(&self.shape) {
                let rest = at + 1..level.len();
                let held = level[at];
                self.envelope.hold(rest.len() as u32);
                level[rest.clone()].fill(held);
                end[rest].fill(0.0);
                break;
            }
        }
    }

    /// Begins again where retrigger says, at the next sample where the gate is open: this matters
    /// to a global envelope, which hears every key, and to a voice taken for a new note while its
    /// gate is still open; a fresh voice opens on its gate's rising edge whatever it says.
    fn note_on(&mut self, first: bool) {
        self.again = first || self.retrigger == Retrigger::EveryNote;
    }

    fn note_moved(&mut self) {
        self.again |= self.on_glide;
    }

    fn holds(&self) -> bool {
        !self.envelope.at_rest()
    }
}
