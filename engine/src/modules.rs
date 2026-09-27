//! The modules a patch is made of.

use calmsynth_dsp::{envelope, sine};

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Output as OutputPort, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// How an oscillator comes by its frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tuning {
    /// A fixed frequency, whatever is played.
    Hertz(f64),
    /// A multiple of the frequency of the note.
    Ratio(f64),
}

/// A sine oscillator. Its parameter is its phase, in cycles, which rests at nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sine {
    pub tuning: Tuning,
    /// Whether the wave carries on from where it was when a note begins. Otherwise it goes back
    /// to its start.
    pub free: bool,
}

impl Sine {
    /// The parameter.
    pub const PHASE: usize = 0;

    /// An oscillator at a fixed frequency, which notes do not disturb: a modulator.
    pub fn hertz(frequency: f64) -> Self {
        Self {
            tuning: Tuning::Hertz(frequency),
            free: true,
        }
    }

    /// An oscillator at a multiple of the note's frequency, which starts its wave with the note.
    pub fn ratio(ratio: f64) -> Self {
        Self {
            tuning: Tuning::Ratio(ratio),
            free: false,
        }
    }
}

struct SineVoice {
    oscillator: sine::Sine,
    /// The tuning, divided through by the sample rate.
    tuning: Tuning,
    free: bool,
}

impl ModuleSpec for Sine {
    fn name(&self) -> &'static str {
        "sine"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::parameter("phase", 0.0, Combines::Adds)]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        match self.tuning {
            Tuning::Hertz(_) => Voicing::Global,
            Tuning::Ratio(_) => Voicing::PerVoice,
        }
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<SineVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, voices: usize) -> Box<dyn Module> {
        let tuning = match self.tuning {
            Tuning::Hertz(frequency) => Tuning::Hertz(frequency / config.sample_rate),
            Tuning::Ratio(ratio) => Tuning::Ratio(ratio / config.sample_rate),
        };
        Each::build(voices, || SineVoice {
            oscillator: sine::Sine::new(),
            tuning,
            free: self.free,
        })
    }
}

impl Voice for SineVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let increment = match self.tuning {
            Tuning::Hertz(increment) => increment,
            Tuning::Ratio(ratio) => note.frequency * ratio,
        };
        let phase = inputs.control(Sine::PHASE);
        let [left, right] = outputs.audio(0);
        for (sample, &phase) in left.iter_mut().zip(phase) {
            *sample = self.oscillator.next(increment, f64::from(phase));
        }
        right.copy_from_slice(left);
    }

    fn note_on(&mut self, _: bool) {
        if !self.free {
            self.oscillator = sine::Sine::new();
        }
    }
}

/// Multiplies sound by its parameter, the gain. What is connected to the gain multiplies it
/// unless the patch says otherwise, so that an envelope connected there shapes the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    /// What the gain rests at: 1 leaves the sound as it is, and 0 is silence.
    pub gain: f32,
}

impl Gain {
    /// The sound.
    pub const AUDIO: usize = 0;
    /// The parameter.
    pub const GAIN: usize = 1;

    fn ports(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("gain", self.gain, Combines::Multiplies),
        ]
    }
}

struct GainVoice;

impl ModuleSpec for Gain {
    fn name(&self) -> &'static str {
        "gain"
    }

    fn inputs(&self) -> Vec<Input> {
        self.ports()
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
        Each::<GainVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Each::build(voices, || GainVoice)
    }
}

impl Voice for GainVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let gain = inputs.control(Gain::GAIN);
        let heard = inputs.audio(Gain::AUDIO);
        for (made, heard) in outputs.audio(0).into_iter().zip(heard) {
            for ((sample, &heard), &gain) in made.iter_mut().zip(heard).zip(gain) {
                *sample = heard * gain;
            }
        }
    }
}

/// Where the voices are summed: a gain for every voice, whose output is all the sounding voices
/// added together. It is the end of the voice, and what comes after it is global.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SummedVoices {
    /// What the gain of each voice rests at.
    pub gain: f32,
}

impl SummedVoices {
    /// The sound.
    pub const AUDIO: usize = Gain::AUDIO;
    /// The parameter.
    pub const GAIN: usize = Gain::GAIN;
}

impl ModuleSpec for SummedVoices {
    fn name(&self) -> &'static str {
        "summed voices"
    }

    fn inputs(&self) -> Vec<Input> {
        Gain { gain: self.gain }.ports()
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

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Each::build(voices, || GainVoice)
    }
}

/// Moves sound to the left or the right by turning the other side down.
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

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("pan", self.pan, Combines::Adds),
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

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Each::build(voices, || PanVoice)
    }
}

impl Voice for PanVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pan = inputs.control(Pan::PAN);
        let [heard_left, heard_right] = inputs.audio(Pan::AUDIO);
        let [left, right] = outputs.audio(0);
        for (sample, (&heard, &pan)) in left.iter_mut().zip(heard_left.iter().zip(pan)) {
            *sample = heard * (1.0 - pan.clamp(0.0, 1.0));
        }
        for (sample, (&heard, &pan)) in right.iter_mut().zip(heard_right.iter().zip(pan)) {
            *sample = heard * (1.0 + pan.clamp(-1.0, 0.0));
        }
    }
}

/// When an envelope that is already open begins again. It matters to a global envelope, which
/// hears every key, and to a voice that is taken for a new note while its key is still held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retrigger {
    /// Whenever a key is pressed.
    EveryNote,
    /// Only when a key is pressed and none was held.
    FirstNote,
}

/// An envelope of attack, decay, sustain, and release. It has no inputs; it follows the gate of
/// its voice. Its output runs from 0 to 1, and may be connected to any parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Envelope {
    /// Seconds to rise from nothing to full, in a straight line.
    pub attack: f64,
    /// Seconds to fall 60 dB of the way from full to the sustain level.
    pub decay: f64,
    /// The level held while the key is, from 0 to 1.
    pub sustain: f32,
    /// Seconds to fall 60 dB once the key is released.
    pub release: f64,
    pub retrigger: Retrigger,
}

struct EnvelopeVoice {
    envelope: envelope::Envelope,
    shape: envelope::Shape,
    gate_was: bool,
    /// Set by a note that is to begin the envelope again though the gate never closed.
    again: bool,
    retrigger: Retrigger,
}

impl ModuleSpec for Envelope {
    fn name(&self) -> &'static str {
        "envelope"
    }

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::control("level")]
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

    fn build(&self, config: &EngineConfig, voices: usize) -> Box<dyn Module> {
        let shape = envelope::Shape::new(
            self.attack,
            self.decay,
            self.sustain,
            self.release,
            config.sample_rate,
        );
        Each::build(voices, || EnvelopeVoice {
            envelope: envelope::Envelope::new(),
            shape,
            gate_was: false,
            again: false,
            retrigger: self.retrigger,
        })
    }
}

impl Voice for EnvelopeVoice {
    fn process(&mut self, note: &Note, _: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        // The gate does not change within a span, so its edges are looked for once.
        if note.gate && (!self.gate_was || self.again) {
            self.envelope.open();
        } else if !note.gate && self.gate_was {
            self.envelope.close();
        }
        self.gate_was = note.gate;
        self.again = false;
        for sample in outputs.control(0) {
            *sample = self.envelope.next(&self.shape);
        }
    }

    fn note_on(&mut self, first: bool) {
        self.again = first || self.retrigger == Retrigger::EveryNote;
    }

    fn holds(&self) -> bool {
        !self.envelope.at_rest()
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

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Each::build(voices, || OutputVoice)
    }
}

impl Voice for OutputVoice {
    fn process(&mut self, _: &Note, _: VoiceInputs<'_>, _: VoiceOutputs<'_>) {}
}
