//! The modules a patch is made of.

use calmsynth_dsp::{envelope, sine};

use crate::module::{
    Each, EngineConfig, Module, ModuleSpec, Note, Voice, VoiceInputs, VoiceOutputs, Voicing,
};

/// How an oscillator comes by its frequency.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tuning {
    /// A fixed frequency, whatever is played.
    Hertz(f64),
    /// A multiple of the frequency of the note.
    Ratio(f64),
}

/// A sine oscillator. Its one input is phase modulation, in cycles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sine {
    pub tuning: Tuning,
    /// Whether the wave carries on from where it was when a note begins. Otherwise it goes back
    /// to its start.
    pub free: bool,
}

impl Sine {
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

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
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
        let modulation = inputs.port(0);
        for (sample, &modulation) in outputs.port(0).iter_mut().zip(modulation) {
            *sample = self.oscillator.next(increment, f64::from(modulation));
        }
    }

    fn note_on(&mut self, _: bool) {
        if !self.free {
            self.oscillator = sine::Sine::new();
        }
    }
}

/// Multiplies its input by a fixed amount.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    pub amount: f32,
}

struct GainVoice {
    amount: f32,
}

impl ModuleSpec for Gain {
    fn name(&self) -> &'static str {
        "gain"
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<GainVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Each::build(voices, || GainVoice {
            amount: self.amount,
        })
    }
}

impl Voice for GainVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let input = inputs.port(0);
        for (sample, &input) in outputs.port(0).iter_mut().zip(input) {
            *sample = input * self.amount;
        }
    }
}

/// Multiplies its two inputs together, as when an envelope shapes an oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Multiply;

struct MultiplyVoice;

impl ModuleSpec for Multiply {
    fn name(&self) -> &'static str {
        "multiply"
    }

    fn inputs(&self) -> usize {
        2
    }

    fn outputs(&self) -> usize {
        1
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MultiplyVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Each::build(voices, || MultiplyVoice)
    }
}

impl Voice for MultiplyVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (left, right) = (inputs.port(0), inputs.port(1));
        for ((sample, &left), &right) in outputs.port(0).iter_mut().zip(left).zip(right) {
            *sample = left * right;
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
/// its voice. Its output runs from 0 to 1.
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

    fn inputs(&self) -> usize {
        0
    }

    fn outputs(&self) -> usize {
        1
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
        for sample in outputs.port(0) {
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

struct OutputVoice;

impl ModuleSpec for Output {
    fn name(&self) -> &'static str {
        "output"
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        0
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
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
