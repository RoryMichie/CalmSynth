//! The modules a patch is made of.

use calmsynth_dsp::{envelope, oscillator, pitch};

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Inputs, LANES, Module, ModuleSpec, Note, Numbering,
    Output as OutputPort, Outputs, Voice, VoiceInputs, VoiceOutputs, Voices, Voicing,
};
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
    /// frequency is.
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
pub use calmsynth_dsp::ladder::LadderResponse;
pub use calmsynth_dsp::svf::Response;
pub use chaos::Lorenz;
pub use filters::{
    ChamberlinFilter, Comb, CombReverbFilter, DigitalLadderFilter, DiodeLadder, Disperser, DistortedCombFilter, EqBand,
    FeedbackCombFilter, Filter, Formant, Korg35, Ladder, LoopedLowPassFilter, MOST_STRINGS, ModeFormula, Resonator,
    ResonatorKind, RingModulator, SaturatingLadderFilter, ScreamFilter, Splitter, StagePhaserFilter, StaticPhaser,
    StringResonator, Tube, VowelFilter,
};
pub use distortion::{Crusher, Distortion, Pickup};
pub use logic::{
    Alternator, AlternatorOrder, Comparator, Counter, FlipFlop, Logic, LogicOperator, Math,
    MathOperator, ProbabilityGate,
};
pub use noise::{HoldSource, Noise, NoiseColour, SampleAndHold};
pub use probe::{Probe, ProbeReads, ProbeWhen};
pub use stereo::{BinauralPan, Imager};
pub use supertap::{MOST_TAPS, Supertap, Tap, Tape};
pub use multiband::{Multiband, MultibandBand};
pub use three_band::ThreeBandCompressor;
pub use convolver::Convolver;
pub use glitch::BufferGlitch;
pub use granular::{GrainRests, GranularOscillator, Granulator};
pub use spectral::{SpectralCompressor, SpectralWay};
pub use calmsynth_dsp::spectral_compressor::Mode as SpectralMode;
pub use delays::{Chorus, Delay, Echo, Flanger, PitchShifter, QuadChorusEffect, SpreadPhaserEffect, SweepFlangerEffect, UnisonEffect};
pub use reverb::{HallReverb, PlateReverb, Reverb};
pub use surge_reverbs::{Reverb1, Reverb2, SpringReverb};
pub use nimbus::Nimbus;
pub use tone::{FrequencyShifter, Vocoder};
pub use dynamics::{Compressor, Follower, compressed, raised};
pub use calmsynth_dsp::eq::Band as EqResponse;
pub use effects::{DcBlocker, MidSideJoin, MidSideSplit, PhaseInverter, Phaser, Width};
pub use instrument::Mallet;
pub use calmsynth_dsp::mallet::BlowShape;
pub use wind::{Bow, Breath, BreathKind};
pub use calmsynth_dsp::tube::Mouth as TubeMouth;
pub use calmsynth_dsp::shaper::Shape as DistortionShape;
pub use calmsynth_dsp::oversample::Factor as Oversampling;
pub use calmsynth_dsp::crossover::Split;
pub use wavetable::{
    ALIASED, FrameInterpolation, SyncMode, SyncSmoothing, WavetableOscillator,
};
pub use sampler::Sampler;
pub use unison::SpreadMode;
pub use fm::{Destination, FmKit, Operator, Wave as FmWave};
pub use kit::{Exciter, Instrument, InstrumentKit, KitBody, Part};
pub use mseg::{Mseg, MsegCurve, MsegMode, MsegPoint, MsegRange};
pub use sequencer::{PolySequencer, Root, SequencedNote, Step, StepKind, StepSequencer};
pub use stack::Stack;
pub use notes::{ArpMode, Arpeggiator};
pub use transport::TransportSignals;
pub use flow::{CHOICE_FADE_SECONDS, Control, ControlType, Distribution, Flow, MOST_OPTIONS, MOST_SNAPSHOTS, MOST_TARGETS, Morph, MorphSpace, MorphTarget, UNITS, unit_index, unit_is_exponential};
pub use mapping::{Constant, FUNCTION_PLACES, Function, FunctionRange, Lookup, MOST_ENTRIES, Map};

mod chaos;
mod flow;
mod delays;
mod kit;
mod mapping;
mod dynamics;
mod effects;
mod filters;
mod distortion;
mod fm;
pub mod dx7;
mod instrument;
mod logic;
mod mseg;
pub mod sequencer;
mod notes;
pub mod stack;
mod transport;
mod noise;
mod probe;
mod stereo;
mod supertap;
mod multiband;
mod three_band;
mod convolver;
mod glitch;
mod granular;
mod spectral;
mod tone;
mod random;
mod reverb;
mod surge_reverbs;
mod nimbus;
mod sampler;
mod unison;
mod wavetable;
mod wind;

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

/// How far a modulator moves the input it is connected to: a minimum, heard where the modulator
/// is at its lowest, and a maximum, heard where it is at its highest, with a straight line
/// between and beyond. Whether the input adds what arrives or is multiplied by it is the
/// connection's affair, not the modulation's.
///
/// The minimum and maximum are parameters, and may be modulated in their turn. The modulator's
/// lowest and highest are taken from its output when the modulation is made, by
/// [`Document::modulate`](crate::Document::modulate), and kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Modulation {
    /// Where the modulator usually lies.
    pub lowest: f32,
    pub highest: f32,
    /// What the minimum and maximum rest at.
    pub minimum: f32,
    pub maximum: f32,
}

impl Modulation {
    /// The modulator.
    pub const SIGNAL: usize = 0;
    /// The parameters.
    pub const MINIMUM: usize = 1;
    pub const MAXIMUM: usize = 2;

    /// One over how far apart the modulator's lowest and highest are, or 0 where they meet.
    pub fn scale(&self) -> f32 {
        let apart = self.highest - self.lowest;
        if apart == 0.0 { 0.0 } else { 1.0 / apart }
    }

    /// What a modulation of `lowest` and `scale` gives for `heard` between `minimum` and
    /// `maximum`: what it gives as it runs, to the bit, and what the plan asks of a gate
    /// (docs/engine/planning.md, section 9.1).
    #[inline(always)]
    pub fn gives(lowest: f32, scale: f32, heard: f32, minimum: f32, maximum: f32) -> f32 {
        let along = (heard - lowest) * scale;
        minimum + (maximum - minimum) * along
    }
}

struct ModulationVoice {
    lowest: f32,
    /// One over how far apart the modulator's lowest and highest are.
    scale: f32,
}

impl ModuleSpec for Modulation {
    fn name(&self) -> &'static str {
        "modulation"
    }

    fn short_name(&self) -> &'static str {
        "mod"
    }

    fn is_modulation(&self) -> bool {
        true
    }

    fn as_modulation(&self) -> Option<&Modulation> {
        Some(self)
    }

    /// Where the modulator usually lies: what it was made with, and what a saved patch keeps.
    fn settings(&self) -> Vec<Setting> {
        let number = |value| SettingValue::Number {
            value: f64::from(value),
            unit: "",
        };
        vec![
            Setting {
                category: "",
                name: "lowest",
                value: number(self.lowest),
            },
            Setting {
                category: "",
                name: "highest",
                value: number(self.highest),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        let value = change.number()? as f32;
        if !value.is_finite() {
            return Err(EditError::OutOfRange);
        }
        match name {
            "lowest" => changed.lowest = value,
            "highest" => changed.highest = value,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("signal"),
            Input::parameter("minimum", self.minimum, Combines::Adds),
            Input::parameter("maximum", self.maximum, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::stereo(
            "modulation",
            self.minimum.min(self.maximum),
            self.minimum.max(self.maximum),
        )]
    }

    fn pure(&self) -> bool {
        true
    }

    fn ticks(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ModulationVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let scale = self.scale();
        Each::build(voices, || ModulationVoice {
            lowest: self.lowest,
            scale,
        })
    }
}

impl Voice for ModulationVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let minimum = inputs.mono(Modulation::MINIMUM);
        let maximum = inputs.mono(Modulation::MAXIMUM);
        let heard = inputs.stereo(Modulation::SIGNAL);
        let channels = if same(heard[0], heard[1]) { 1 } else { 2 };
        let made = outputs.stereo(0);
        for (made, heard) in made.into_iter().zip(heard).take(channels) {
            let ends = minimum.iter().zip(maximum);
            for ((sample, &heard), (&minimum, &maximum)) in made.iter_mut().zip(heard).zip(ends) {
                *sample = Modulation::gives(self.lowest, self.scale, heard, minimum, maximum);
            }
        }
        if channels == 1 {
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
        }
    }

    /// Signal left and right, minimum, maximum.
    fn tick(&mut self, _: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        let (minimum, maximum) = (inputs[2][lane], inputs[3][lane]);
        outputs[0][lane] = Modulation::gives(self.lowest, self.scale, inputs[0][lane], minimum, maximum);
        outputs[1][lane] = Modulation::gives(self.lowest, self.scale, inputs[1][lane], minimum, maximum);
    }
}

/// Whether two runs of samples are alike in every bit.
pub(crate) fn same(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// Multiplies sound by its two parameters, the amplitude and the dB: sound * amplitude *
/// 10^(dB / 20) (Rory, 2 October 2026). The amplitude is a plain multiplier, which can rest at
/// 0, silence, as no number of dB can, so it is where an envelope goes; what is connected to it
/// multiplies it unless the patch says otherwise, so that an envelope connected there shapes the
/// sound. The dB is where a player says how loud, and what is connected to it adds, in dB; the
/// module is given the gain they are, by the input's map, as a pitch is given hertz. The
/// amplitude was called the gain until the dB came, when Rory judged that name, and "level",
/// to lead a player's mind the wrong way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    /// What the amplitude rests at: 1 leaves the sound as it is, and 0 is silence.
    pub amplitude: f32,
}

impl Gain {
    /// The sound.
    pub const AUDIO: usize = 0;
    /// The amplitude.
    pub const AMPLITUDE: usize = 1;
    /// The dB, which rests at 0.
    pub const DB: usize = 2;

    fn ports(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("amplitude", self.amplitude, Combines::Multiplies).range(0.0, 2.0),
            // Named for its unit, so it has none to be said after it.
            Input::decibels("dB", 0.0).unit("").range(-60.0, 24.0).depth(-6.0, 6.0),
        ]
    }
}

struct GainVoice;

impl ModuleSpec for Gain {
    fn name(&self) -> &'static str {
        "gain"
    }

    fn short_name(&self) -> &'static str {
        "gain"
    }

    fn inputs(&self) -> Vec<Input> {
        self.ports()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    /// The sound times an amplitude of exactly 0 is 0, whatever the sound.
    fn silences(&self) -> Vec<(usize, usize)> {
        vec![(Gain::AMPLITUDE, Gain::AUDIO)]
    }

    fn pure(&self) -> bool {
        true
    }

    fn ticks(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<GainVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || GainVoice)
    }
}

impl Voice for GainVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let amplitude = inputs.mono(Gain::AMPLITUDE);
        // The dB as the gain they are, by the input's map: at 0 dB exactly 1, which leaves every
        // bit as it was before there were dB.
        let trim = inputs.mono(Gain::DB);
        let heard = inputs.stereo(Gain::AUDIO);
        for (made, heard) in outputs.stereo(0).into_iter().zip(heard) {
            let gained = made.iter_mut().zip(heard).zip(amplitude).zip(trim);
            for (((sample, &heard), &amplitude), &trim) in gained {
                *sample = heard * amplitude * trim;
            }
        }
    }

    /// Sound left and right, amplitude, dB as the gain they are.
    fn tick(&mut self, _: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        let (amplitude, trim) = (inputs[2][lane], inputs[3][lane]);
        outputs[0][lane] = inputs[0][lane] * amplitude * trim;
        outputs[1][lane] = inputs[1][lane] * amplitude * trim;
    }
}

/// A dry sound and a wet one mixed, each at its own level: dry * dry level + wet * wet level.
/// Bypassed, the dry alone goes past it unchanged, so an effect made as several modules ending
/// in one is switched off whole by one bypass (an imported Serum effect that is off).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DryWet {
    pub dry: f32,
    pub wet: f32,
}

impl DryWet {
    /// The sound before the effect, which a bypass passes.
    pub const DRY: usize = 0;
    /// The sound after it.
    pub const WET: usize = 1;
    pub const DRY_LEVEL: usize = 2;
    pub const WET_LEVEL: usize = 3;
}

struct DryWetVoice;

impl ModuleSpec for DryWet {
    fn name(&self) -> &'static str {
        "dry wet"
    }

    fn short_name(&self) -> &'static str {
        "dry wet"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("dry"),
            Input::audio("wet"),
            Input::parameter("dry level", self.dry, Combines::Adds).range(0.0, 2.0),
            Input::parameter("wet level", self.wet, Combines::Adds).range(0.0, 2.0),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn pure(&self) -> bool {
        true
    }

    fn ticks(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<DryWetVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DryWetVoice)
    }
}

impl Voice for DryWetVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (dry_level, wet_level) = (inputs.mono(DryWet::DRY_LEVEL), inputs.mono(DryWet::WET_LEVEL));
        let (dry, wet) = (inputs.stereo(DryWet::DRY), inputs.stereo(DryWet::WET));
        for ((made, dry), wet) in outputs.stereo(0).into_iter().zip(dry).zip(wet) {
            for (at, sample) in made.iter_mut().enumerate() {
                *sample = dry[at] * dry_level[at] + wet[at] * wet_level[at];
            }
        }
    }

    /// Dry left and right, wet left and right, dry level, wet level.
    fn tick(&mut self, _: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        let (dry_level, wet_level) = (inputs[4][lane], inputs[5][lane]);
        outputs[0][lane] = inputs[0][lane] * dry_level + inputs[2][lane] * wet_level;
        outputs[1][lane] = inputs[1][lane] * dry_level + inputs[3][lane] * wet_level;
    }
}

/// Where the voices are summed: a gain for every voice, whose output is all the sounding voices
/// added together. It is the end of the voice, and what comes after it is global.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SummedVoices {
    /// What the amplitude of each voice rests at.
    pub amplitude: f32,
}

impl SummedVoices {
    /// The sound.
    pub const AUDIO: usize = Gain::AUDIO;
    /// The amplitude.
    pub const AMPLITUDE: usize = Gain::AMPLITUDE;
    /// The dB.
    pub const DB: usize = Gain::DB;
}

impl ModuleSpec for SummedVoices {
    fn name(&self) -> &'static str {
        "summed voices"
    }

    fn short_name(&self) -> &'static str {
        "voice sum"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn inputs(&self) -> Vec<Input> {
        Gain { amplitude: self.amplitude }.ports()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn sums_voices(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<GainVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || GainVoice)
    }
}

/// Moves sound to the left or the right by turning the other side down. Its parameter has two
/// channels: the left of the sound is turned down by the left of the pan, and the right by the
/// right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pan {
    /// What the parameter rests at: -1 is the left alone, 0 both as they are, 1 the right alone.
    pub pan: f32,
}

impl Pan {
    /// The sound.
    pub const AUDIO: usize = 0;
    /// The parameter.
    pub const PAN: usize = 1;
}

struct PanVoice;

impl ModuleSpec for Pan {
    fn name(&self) -> &'static str {
        "pan"
    }

    fn short_name(&self) -> &'static str {
        "pan"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("pan", self.pan, Combines::Adds).range(-1.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PanVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || PanVoice)
    }
}

impl Voice for PanVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [pan_left, pan_right] = inputs.stereo(Pan::PAN);
        let [heard_left, heard_right] = inputs.stereo(Pan::AUDIO);
        let [left, right] = outputs.stereo(0);
        for (sample, (&heard, &pan)) in left.iter_mut().zip(heard_left.iter().zip(pan_left)) {
            *sample = heard * (1.0 - pan.clamp(0.0, 1.0));
        }
        for (sample, (&heard, &pan)) in right.iter_mut().zip(heard_right.iter().zip(pan_right)) {
            *sample = heard * (1.0 + pan.clamp(-1.0, 0.0));
        }
    }
}

/// When an oscillator goes back to the start of its wave, or an envelope that is already open
/// begins again. It matters most to a global module, which hears every key, and to a voice that is
/// taken for a new note while its key is still held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retrigger {
    /// Never: an oscillator runs free, and nothing a key does moves it. Not for envelopes.
    Never,
    /// Whenever a key is pressed.
    EveryNote,
    /// Only when a key is pressed and none was held.
    FirstNote,
    /// Whenever the module's trigger input opens, and never for a key: a sample played when an
    /// envelope ends, or a wave begun on each step of a rhythm. Not for envelopes.
    Trigger,
}

impl Retrigger {
    /// Whether a key pressed, `first` where none was held before it, sends an oscillator back to
    /// the start of its wave.
    pub fn restarts(self, first: bool) -> bool {
        match self {
            Self::Never | Self::Trigger => false,
            Self::EveryNote => true,
            Self::FirstNote => first,
        }
    }

    /// As the setting chooses it, from [`options::OSCILLATOR_RETRIGGERS`].
    pub(crate) fn for_oscillator(chosen: usize) -> Self {
        [Self::Never, Self::EveryNote, Self::FirstNote, Self::Trigger][chosen]
    }

    /// Where it is in [`options::OSCILLATOR_RETRIGGERS`].
    pub(crate) fn oscillator_choice(self) -> usize {
        match self {
            Self::Never => 0,
            Self::EveryNote => 1,
            Self::FirstNote => 2,
            Self::Trigger => 3,
        }
    }

    /// As the setting of a source that always begins with a note unless told otherwise chooses
    /// it, from [`options::SOURCE_RETRIGGERS`].
    pub(crate) fn for_source(chosen: usize) -> Self {
        [Self::EveryNote, Self::FirstNote, Self::Trigger][chosen]
    }

    /// Where it is in [`options::SOURCE_RETRIGGERS`].
    pub(crate) fn source_choice(self) -> usize {
        match self {
            Self::EveryNote | Self::Never => 0,
            Self::FirstNote => 1,
            Self::Trigger => 2,
        }
    }

    /// The trigger input: a gate resting closed, what is connected adding, in use only while the
    /// module is begun again by it. Last among a module's inputs, so that the rest keep their
    /// numbers.
    pub(crate) fn input(self) -> Input {
        Input::gate("trigger", 0.0, Combines::Adds).used(self == Self::Trigger)
    }

    /// `module`, of `voices` voices, begun again by its trigger at its input `port`, where it is
    /// retriggered so; otherwise as it is.
    pub(crate) fn wrap(self, module: Box<dyn Module>, port: usize, numbering: Numbering) -> Box<dyn Module> {
        if self == Self::Trigger {
            crate::module::Triggered::wrap(module, port, numbering.count, numbering.hears_numbers(port))
        } else {
            module
        }
    }

    /// What [`Retrigger::wrap`] allocates.
    pub(crate) fn memory(self, voices: usize) -> usize {
        if self == Self::Trigger { crate::module::Triggered::memory(voices) } else { 0 }
    }
}

/// An envelope of attack, decay, sustain, and release. Its output runs from 0 to 1, and may be
/// connected to any parameter.
///
/// It opens and closes by the gate it hears, which is the key held and its gate input open,
/// together (Rory, 29 September 2026). The gate input rests at 1 and what is connected to it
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
/// a half a straight line, and it takes its time and curve when it begins (Rory, 30 September
/// 2026; the share, where it was dB, 2 October 2026).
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
    /// new note, whatever `retrigger` says (Rory, 30 September 2026).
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
    /// and every stage straight (Rory, 2 October 2026).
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

/// The note being played, as signals: its velocity, from 0 to 1; its gate, 1 while its key is
/// held and 0 after; its key, the key played in whole semitones from the A above middle C,
/// which moves at once to a key glided to; its pitch, in semitones from the same A, which
/// glides and is bent by the pitch wheel; the pedal, 1 while the sustain pedal is down; the mod
/// wheel, the pitch wheel, and channel pressure, which are the patch's and not the note's; the
/// pressure on the note's own key; a random number drawn when the note began; and its order,
/// how many keys were held (or voices sounded, by its setting) when it began, plus one. Per
/// voice, each voice hears its own note; global, the note most lately pressed, with a gate open
/// while any key is held. Every module is told its note without this; the note module is for
/// sending the note where a connection can take it, such as velocity to a level.
///
/// Its bend range is the semitones the pitch wheel bends every note at its ends, which every
/// module playing a pitch follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteSignals {
    pub bend_range: f32,
    /// Where the mod wheel is, 0 to 1, until the first message that moves it: a patch's, as a
    /// Serum preset keeps its wheel's place.
    pub wheel_start: f32,
    /// Whether the order counts the voices sounding, their tails among them, rather than the
    /// keys held.
    pub order_sounding: bool,
    /// Where the notes' random values begin: at `seed` every time the patch is loaded, or by the
    /// clock when the instance is made.
    pub seed_by_time: bool,
    pub seed: u32,
    /// How its group's notes become voices (docs/ideas.md, section 2.6).
    pub voices: crate::polyphony::VoiceSettings,
}

impl Default for NoteSignals {
    fn default() -> Self {
        Self {
            bend_range: 2.0,
            wheel_start: 0.0,
            order_sounding: false,
            seed_by_time: false,
            seed: 0,
            voices: crate::polyphony::VoiceSettings::default(),
        }
    }
}

/// The most semitones the pitch wheel may bend.
pub const MOST_BEND: f64 = 48.0;

impl NoteSignals {
    /// The velocity.
    pub const VELOCITY: usize = 0;
    /// The gate.
    pub const GATE: usize = 1;
    /// The key, a whole number.
    pub const KEY: usize = 2;
    /// The pitch, which glides.
    pub const PITCH: usize = 3;
    /// The sustain pedal, 1 while it is down.
    pub const PEDAL: usize = 4;
    /// The mod wheel, 0 to 1.
    pub const MOD_WHEEL: usize = 5;
    /// The pitch wheel, -1 to 1.
    pub const PITCH_BEND: usize = 6;
    /// Channel pressure, 0 to 1.
    pub const AFTERTOUCH: usize = 7;
    /// The pressure on the note's key, 0 to 1.
    pub const PRESSURE: usize = 8;
    /// Drawn when the note began, -1 to 1.
    pub const RANDOM: usize = 9;
    /// 1 for the first note, 2 for one begun while another was held, and so on.
    pub const ORDER: usize = 10;
    /// A second random value drawn when the note began, -1 to 1, apart from the first.
    pub const RANDOM_2: usize = 11;

    /// The notes in (docs/ideas.md, section 2.4): where its gate is connected from something
    /// copied for a source's notes, its group plays the notes those cables bring, and not the
    /// keys; their pitch, in semitones from the A above middle C, their gate, their velocity, and
    /// their pressure, each of the channel the gate's note came by.
    pub const PITCH_IN: usize = 0;
    pub const GATE_IN: usize = 1;
    pub const VELOCITY_IN: usize = 2;
    pub const PRESSURE_IN: usize = 3;
}

/// The keys the host plays, as notes (docs/ideas.md, section 2): a channel for each key, its
/// pitch, its gate, its velocity, and its pressure, each module after it copied once for every
/// key held ("per input note"). The gate carries the note's number, counted over every key from
/// 1, while the key is held, and 0 once it is let go; a new number is a new note. It is the
/// patch's, one, and every patch may have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidiNotes;

impl MidiNotes {
    /// The pitch, in semitones from the A above middle C.
    pub const PITCH: usize = 0;
    /// The gate: the note's number while its key is held, and 0 after.
    pub const GATE: usize = 1;
    /// The velocity, 0 to 1.
    pub const VELOCITY: usize = 2;
    /// The pressure on the key, 0 to 1.
    pub const PRESSURE: usize = 3;
    /// How many channels it has: one for every key.
    pub const CHANNELS: usize = 128;
}

struct MidiNotesVoice;

impl ModuleSpec for MidiNotes {
    fn name(&self) -> &'static str {
        "MIDI notes"
    }

    fn short_name(&self) -> &'static str {
        "MIDI notes"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![
            OutputPort::mono("pitch", -69.0, 58.0).sound(),
            OutputPort::mono("gate", 0.0, 1.0).sound().giving_numbers(),
            OutputPort::mono("velocity", 0.0, 1.0).sound(),
            OutputPort::mono("pressure", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerInputNote
    }

    fn note_channels(&self) -> Option<usize> {
        Some(Self::CHANNELS)
    }

    fn plays_keys(&self) -> bool {
        true
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MidiNotesVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MidiNotesVoice)
    }
}

impl Voice for MidiNotesVoice {
    fn process(&mut self, note: &Note, _: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        outputs.mono(MidiNotes::PITCH).fill(f32::from(note.key) - 69.0);
        // A note's number as the float it is held in: every whole number to 2^24 exactly.
        let gate = if note.gate { note.number as f32 } else { 0.0 };
        outputs.mono(MidiNotes::GATE).fill(gate);
        outputs.mono(MidiNotes::VELOCITY).fill(note.velocity);
        outputs.mono(MidiNotes::PRESSURE).fill(note.pressure);
    }
}

/// A voice of the note: where its mod wheel, channel pressure, and key pressure are on their way,
/// each gliding to a new value as a macro does, as their seven bits would otherwise step; none
/// before the voice's first sample of a note, which takes the value at once.
struct NoteVoice {
    glides: [Option<crate::module::Rest>; 3],
    length: u32,
    order_sounding: bool,
}

impl ModuleSpec for NoteSignals {
    fn name(&self) -> &'static str {
        "note"
    }

    fn short_name(&self) -> &'static str {
        "note"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn bend_range(&self) -> Option<f32> {
        Some(self.bend_range)
    }

    fn wheel_start(&self) -> Option<f32> {
        Some(self.wheel_start)
    }

    fn note_seed(&self) -> Option<crate::module::NoteSeed> {
        Some(if self.seed_by_time { crate::module::NoteSeed::ByTime } else { crate::module::NoteSeed::Fixed(self.seed) })
    }

    fn voice_settings(&self) -> Option<crate::polyphony::VoiceSettings> {
        Some(self.voices)
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = self.voices.unused();
        if self.seed_by_time {
            unused.push("seed");
        }
        unused
    }

    fn setting_nudge(&self, name: &str) -> Option<f64> {
        crate::polyphony::VoiceSettings::nudge(name)
    }

    fn with_voice_settings(&self, voices: crate::polyphony::VoiceSettings) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self { voices, ..*self }))
    }

    fn settings(&self) -> Vec<Setting> {
        let own = vec![
            Setting {
                category: "",
                name: "bend range",
                value: SettingValue::Number {
                    value: f64::from(self.bend_range),
                    unit: "semitones",
                },
            },
            Setting {
                category: "",
                name: "mod wheel at start",
                value: SettingValue::Number {
                    value: f64::from(self.wheel_start),
                    unit: "",
                },
            },
            Setting {
                category: "",
                name: "order counts",
                value: SettingValue::Choice {
                    chosen: usize::from(self.order_sounding),
                    options: options::ORDER_COUNTS,
                },
            },
            Setting {
                category: "",
                name: "random seed",
                value: SettingValue::Choice {
                    chosen: usize::from(self.seed_by_time),
                    options: options::NOTE_SEEDS,
                },
            },
            Setting {
                category: "",
                name: "seed",
                value: SettingValue::Number {
                    value: f64::from(self.seed),
                    unit: "",
                },
            },
        ];
        own.into_iter().chain(self.voices.settings()).collect()
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        if let Some(voices) = self.voices.with_setting(name, change) {
            changed.voices = voices?;
            return Ok(Arc::new(changed));
        }
        match name {
            "bend range" => {
                changed.bend_range = match change.number()? {
                    semitones if (0.0..=MOST_BEND).contains(&semitones) => semitones as f32,
                    _ => return Err(EditError::OutOfRange),
                }
            }
            "mod wheel at start" => {
                changed.wheel_start = match change.number()? {
                    at if (0.0..=1.0).contains(&at) => at as f32,
                    _ => return Err(EditError::OutOfRange),
                }
            }
            "order counts" => changed.order_sounding = change.choice(options::ORDER_COUNTS)? == 1,
            "random seed" => changed.seed_by_time = change.choice(options::NOTE_SEEDS)? == 1,
            "seed" => {
                changed.seed = match change.number()? {
                    seed if (0.0..=options::MOST_SEED).contains(&seed) && seed.fract() == 0.0 => seed as u32,
                    _ => return Err(EditError::OutOfRange),
                }
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        // Cables: what is connected arrives as it is, never by way of a modulation.
        let notes_in = |name| Input { straight: true, ..Input::parameter(name, 0.0, Combines::Adds) }.in_category("notes in");
        vec![
            notes_in("pitch in").unit("semitones"),
            notes_in("gate in"),
            notes_in("velocity in"),
            notes_in("pressure in"),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![
            OutputPort::mono("velocity", 0.0, 1.0).sound(),
            OutputPort::mono("gate", 0.0, 1.0).sound(),
            // The keys of a keyboard, from its lowest to its highest.
            OutputPort::mono("key", -69.0, 58.0).sound(),
            OutputPort::mono("pitch", -69.0, 58.0).sound(),
            OutputPort::mono("pedal", 0.0, 1.0).sound(),
            OutputPort::mono("mod wheel", 0.0, 1.0).sound(),
            OutputPort::mono("pitch bend", -1.0, 1.0).sound(),
            OutputPort::mono("aftertouch", 0.0, 1.0).sound(),
            OutputPort::mono("pressure", 0.0, 1.0).sound(),
            OutputPort::mono("random", -1.0, 1.0).sound(),
            // A chord of up to eight, for a modulation to spread.
            OutputPort::mono("order", 1.0, 8.0).sound(),
            OutputPort::mono("random 2", -1.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<NoteVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let length = crate::module::rest_glide_samples(config.sample_rate);
        Each::build(voices, || NoteVoice {
            glides: [None; 3],
            length,
            order_sounding: self.order_sounding,
        })
    }
}

impl Voice for NoteVoice {
    fn note_on(&mut self, _: bool) {
        self.glides = [None; 3];
    }

    fn process(&mut self, note: &Note, _: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let gate = if note.gate { 1.0 } else { 0.0 };
        let key = f32::from(note.key) - 69.0;
        let pitch = pitch::semitones_between(440.0, note.frequency) as f32;
        outputs.mono(NoteSignals::VELOCITY).fill(note.velocity);
        outputs.mono(NoteSignals::GATE).fill(gate);
        outputs.mono(NoteSignals::KEY).fill(key);
        outputs.mono(NoteSignals::PITCH).fill(pitch);
        outputs.mono(NoteSignals::PEDAL).fill(if note.pedal { 1.0 } else { 0.0 });
        outputs.mono(NoteSignals::PITCH_BEND).fill(note.bend);
        outputs.mono(NoteSignals::RANDOM).fill(note.random);
        outputs.mono(NoteSignals::RANDOM_2).fill(note.random_2);
        let order = if self.order_sounding { note.sounding_order } else { note.held_order };
        outputs.mono(NoteSignals::ORDER).fill(order);
        let targets = [note.wheel, note.aftertouch, note.pressure];
        let ports = [NoteSignals::MOD_WHEEL, NoteSignals::AFTERTOUCH, NoteSignals::PRESSURE];
        for ((glide, target), port) in self.glides.iter_mut().zip(targets).zip(ports) {
            let mut value = glide.unwrap_or(crate::module::Rest::at(target));
            if value.target() != target {
                value.set(target, self.length);
            }
            let samples = outputs.mono(port);
            let length = samples.len();
            for (ahead, sample) in samples.iter_mut().enumerate() {
                *sample = value.ahead(ahead);
            }
            value.advance(length);
            *glide = Some(value);
        }
    }
}

/// A macro: what the host has set one of the [`MACROS`](crate::MACROS) to, from 0 to 1, or
/// from -1 to 1 where its range says, gliding to each new value over a few milliseconds so that
/// turning it does not click. It has no inputs, and is global and cannot be told otherwise;
/// connect it, by way of a modulation, to whatever the macro is to move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Macro {
    /// Which macro, from 0.
    pub index: usize,
    /// Whether it gives out -1 to 1, the host's 0 to 1 taken as 2 v - 1, so that the middle of
    /// the host's travel is 0.
    pub bipolar: bool,
}

impl Macro {
    /// Macro `index`, from 0, giving out 0 to 1.
    pub fn new(index: usize) -> Self {
        Macro {
            index,
            bipolar: false,
        }
    }

    /// What it gives out when the host has it at `value`, from 0 to 1.
    pub fn heard(&self, value: f32) -> f32 {
        if self.bipolar { 2.0 * value - 1.0 } else { value }
    }

    /// Where the host has it to give out `heard`, the inverse of [`Macro::heard`], held to 0
    /// to 1.
    pub fn host_value(&self, heard: f32) -> f32 {
        let value = if self.bipolar { (heard + 1.0) / 2.0 } else { heard };
        value.clamp(0.0, 1.0)
    }
}

struct MacroState {
    index: usize,
    bipolar: bool,
    /// Where it is and where it is going, in a straight line over the time a rest takes, so that
    /// a macro and a rest turned alike move alike; nothing before its first sample, which takes
    /// the macro's value at once.
    value: Option<crate::module::Rest>,
    /// Samples a new value takes to arrive.
    glide: u32,
}

impl ModuleSpec for Macro {
    fn name(&self) -> &'static str {
        "macro"
    }

    fn short_name(&self) -> &'static str {
        "macro"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "macro",
                value: SettingValue::Whole {
                    value: self.index as i64 + 1,
                    least: 1,
                    most: crate::MACROS as i64,
                },
            },
            Setting {
                category: "",
                name: "range",
                value: SettingValue::Choice {
                    chosen: usize::from(self.bipolar),
                    options: options::MACRO_RANGES,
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
            "macro" => Ok(Arc::new(Macro {
                index: change.whole(1, crate::MACROS as i64)? as usize - 1,
                ..*self
            })),
            "range" => Ok(Arc::new(Macro {
                bipolar: change.choice(options::MACRO_RANGES)? == 1,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn modulations_follow_range(&self) -> bool {
        true
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        let lowest = if self.bipolar { -1.0 } else { 0.0 };
        vec![OutputPort::mono("value", lowest, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<MacroState>()
    }

    fn build(&self, config: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(MacroState {
            index: self.index.min(crate::MACROS - 1),
            bipolar: self.bipolar,
            value: None,
            glide: crate::module::rest_glide_samples(config.sample_rate),
        })
    }
}

impl Module for MacroState {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        let target = voices.macro_value(self.index);
        let target = if self.bipolar { 2.0 * target - 1.0 } else { target };
        let mut value = self.value.unwrap_or(crate::module::Rest::at(target));
        if value.target() != target {
            value.set(target, self.glide);
        }
        let samples = outputs.mono(0, 0);
        let length = samples.len();
        for (ahead, sample) in samples.iter_mut().enumerate() {
            *sample = value.ahead(ahead);
        }
        value.advance(length);
        self.value = Some(value);
    }
}

/// A MIDI controller: what the player's controller of that number most lately sent on the
/// channel, or on any channel, from 0 to 1, gliding to each new value as a macro does. Controllers
/// 0 to 31 take their fine parts, 32 to 63, as fourteen bits. Global, and cannot be told
/// otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MidiController {
    pub number: u8,
    /// 1 to 16, or none for any.
    pub channel: Option<u8>,
}

impl Default for MidiController {
    /// The mod wheel, on any channel.
    fn default() -> Self {
        Self {
            number: 1,
            channel: None,
        }
    }
}

/// The names MIDI gives the controllers most used, beside their numbers.
const CONTROLLER_NAMES: [(u8, &str); 19] = [
    (0, "bank select"),
    (1, "mod wheel"),
    (2, "breath"),
    (4, "foot"),
    (5, "portamento time"),
    (7, "volume"),
    (8, "balance"),
    (10, "pan"),
    (11, "expression"),
    (64, "sustain"),
    (65, "portamento"),
    (66, "sostenuto"),
    (67, "soft pedal"),
    (71, "resonance"),
    (72, "release time"),
    (73, "attack time"),
    (74, "brightness"),
    (120, "all sound off"),
    (123, "all notes off"),
];

impl MidiController {
    /// The controllers, by number with a name where MIDI gives one: "1 mod wheel", "3".
    fn controllers() -> &'static [&'static str] {
        crate::module::lasting_options((0..128u8).map(|number| {
            match CONTROLLER_NAMES.iter().find(|(n, _)| *n == number) {
                Some((_, name)) => format!("{number} {name}"),
                None => number.to_string(),
            }
        }))
    }

    /// Any channel, then 1 to 16.
    fn channels() -> &'static [&'static str] {
        crate::module::lasting_options(
            std::iter::once("any".to_string()).chain((1..=16).map(|c| c.to_string())),
        )
    }
}

struct MidiControllerState {
    place: usize,
    value: Option<crate::module::Rest>,
    glide: u32,
}

impl ModuleSpec for MidiController {
    fn name(&self) -> &'static str {
        "MIDI controller"
    }

    fn short_name(&self) -> &'static str {
        "MIDI"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "controller",
                value: SettingValue::Choice {
                    chosen: usize::from(self.number),
                    options: Self::controllers(),
                },
            },
            Setting {
                category: "",
                name: "channel",
                value: SettingValue::Choice {
                    chosen: self.channel.map_or(0, usize::from),
                    options: Self::channels(),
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
            "controller" => changed.number = change.choice(Self::controllers())? as u8,
            "channel" => {
                changed.channel = match change.choice(Self::channels())? {
                    0 => None,
                    channel => Some(channel as u8),
                }
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::mono("value", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<MidiControllerState>()
    }

    fn build(&self, config: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(MidiControllerState {
            place: crate::module::midi_place(self.channel, self.number),
            value: None,
            glide: crate::module::rest_glide_samples(config.sample_rate),
        })
    }
}

impl Module for MidiControllerState {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        let target = voices.midi_at(self.place);
        let mut value = self.value.unwrap_or(crate::module::Rest::at(target));
        if value.target() != target {
            value.set(target, self.glide);
        }
        let samples = outputs.mono(0, 0);
        let length = samples.len();
        for (ahead, sample) in samples.iter_mut().enumerate() {
            *sample = value.ahead(ahead);
        }
        value.advance(length);
        self.value = Some(value);
    }
}

/// Where the patch's sound leaves it. A document has exactly one, made with the document, and
/// what arrives at its input is what the engine gives the host. It is always global.
#[derive(Debug)]
pub struct Output {
    pub(crate) _made_by_the_document: (),
}

impl Output {
    /// The sound.
    pub const AUDIO: usize = 0;
}

struct OutputVoice;

impl ModuleSpec for Output {
    fn name(&self) -> &'static str {
        "output"
    }

    /// "master", so that typing m finds it, where too many kinds begin "out" (Rory, 5 October
    /// 2026); its kind is still the output, as a patch file has it.
    fn short_name(&self) -> &'static str {
        "master"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        Vec::new()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<OutputVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || OutputVoice)
    }
}

impl Voice for OutputVoice {
    fn process(&mut self, _: &Note, _: VoiceInputs<'_>, _: VoiceOutputs<'_>) {}
}

#[cfg(test)]
mod ticks {
    use super::*;
    use crate::module::{Buffer, Inputs, LANES, Layout, MACROS, Numbering, Outputs, Voices};

    /// Each kind that ticks gives, a sample at a time by its tick, the same bits as by its process
    /// over spans of one sample, over inputs that wander and leap, with its state carried on.
    fn ticks_as_it_processes(spec: &dyn ModuleSpec) {
        assert!(spec.ticks(), "{}", spec.name());
        let config = EngineConfig { sample_rate: 48_000.0 };
        let (inputs, outputs) = (spec.inputs(), spec.outputs());
        let in_channels: Vec<usize> = inputs.iter().map(|input| input.signal.channels()).collect();
        let out_channels: Vec<usize> = outputs.iter().map(|output| output.signal.channels()).collect();
        let (in_firsts, out_firsts) = (Layout::firsts(in_channels.iter().copied(), 1), Layout::firsts(out_channels.iter().copied(), 1));
        let (in_count, out_count) = (in_channels.iter().sum::<usize>(), out_channels.iter().sum::<usize>());
        let mut processed = spec.build(&config, Numbering::all(1));
        let mut ticked = spec.build(&config, Numbering::all(1));
        let mut in_buffers: Vec<Buffer> = vec![[0.0; crate::module::CHUNK]; in_count];
        let mut out_buffers: Vec<Buffer> = vec![[0.0; crate::module::CHUNK]; out_count];
        let (notes, macros) = ([Note::NONE], [0.0f32; MACROS]);
        let mut seed = 12345u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32
        };
        for sample in 0..2000 {
            let at = sample % crate::module::CHUNK;
            // Inputs near their rests, now and then far off, as a loop hears them.
            let values: Vec<f32> = (0..in_count)
                .map(|n| if next() < 0.05 { next() * 40.0 - 20.0 } else { next() * 0.01 + 0.001 * n as f32 })
                .collect();
            for (buffer, &value) in in_buffers.iter_mut().zip(&values) {
                buffer[at] = value;
            }
            processed.process(
                &Voices::new(&[0], &notes, &macros),
                Inputs::new(&in_buffers, Layout::new(&in_firsts, 1), at, at + 1),
                Outputs::new(&mut out_buffers, Layout::new(&out_firsts, 1), at, at + 1),
            );
            let lanes: Vec<[f32; LANES]> = values.iter().map(|&value| [value; LANES]).collect();
            let mut out = vec![[0.0f32; LANES]; out_count];
            ticked.tick_lanes(&[0], &notes, &lanes, &mut out);
            for (channel, value) in out.iter().enumerate() {
                assert_eq!(value[0].to_bits(), out_buffers[channel][at].to_bits(), "{} sample {sample} output {channel}", spec.name());
            }
        }
    }

    #[test]
    fn the_kinds_that_tick_tick_as_they_process() {
        ticks_as_it_processes(&Gain { amplitude: 1.0 });
        ticks_as_it_processes(&DryWet { dry: 1.0, wet: 0.5 });
        ticks_as_it_processes(&Modulation { lowest: -1.0, highest: 1.0, minimum: 0.0, maximum: 0.5 });
        ticks_as_it_processes(&crate::modules::delays::Delay { time: 0.01, longest: 0.2 });
    }
}
