//! What a module is, to the engine.

use std::fmt::Debug;

/// The most samples a module is ever asked for at once.
pub const CHUNK: usize = 32;

/// The most voices a patch can have.
pub const MOST_VOICES: usize = 64;

/// One port's samples, for one voice, for one chunk.
pub type Buffer = [f32; CHUNK];

/// What the engine is running at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineConfig {
    /// Samples per second, as the host gives it.
    pub sample_rate: f64,
}

/// Whether there is one of a module for every voice, or one for the whole patch.
///
/// Where the two kinds meet, a signal from a global module is heard alike by every voice of a
/// per-voice one, and a signal from a per-voice module reaches a global one as the sum of the
/// voices that are sounding, added in the order of their numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voicing {
    PerVoice,
    Global,
}

/// The note a voice is playing.
///
/// A global module has one voice, and its note is made of all of them: the pitch and velocity of
/// the key pressed most lately, and a gate that is open while any key is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Note {
    /// In hertz.
    pub frequency: f64,
    /// From 0 to 1.
    pub velocity: f32,
    /// Whether the key is held.
    pub gate: bool,
}

impl Note {
    pub const NONE: Self = Self {
        frequency: 440.0,
        velocity: 0.0,
        gate: false,
    };
}

/// The voices a module is to advance, and what each is playing.
pub struct Voices<'a> {
    sounding: &'a [usize],
    notes: &'a [Note],
}

impl<'a> Voices<'a> {
    /// `sounding` is the numbers of the voices to advance, rising; `notes` has a note for every
    /// voice the module has, sounding or not.
    pub fn new(sounding: &'a [usize], notes: &'a [Note]) -> Self {
        Self { sounding, notes }
    }

    /// The numbers of the voices to advance, rising.
    pub fn sounding(&self) -> &'a [usize] {
        self.sounding
    }

    pub fn note(&self, voice: usize) -> &'a Note {
        &self.notes[voice]
    }
}

/// The input ports of a module for one span. Every port has a buffer for every voice the module
/// has, and each is as long as the span.
pub struct Inputs<'a> {
    buffers: &'a [Buffer],
    voices: usize,
    from: usize,
    to: usize,
}

impl<'a> Inputs<'a> {
    /// The span `from..to` of `buffers`, which holds each port's voices side by side and the
    /// ports one after another.
    pub fn new(buffers: &'a [Buffer], voices: usize, from: usize, to: usize) -> Self {
        Self {
            buffers,
            voices,
            from,
            to,
        }
    }

    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    pub fn port(&self, port: usize, voice: usize) -> &'a [f32] {
        &self.buffers[port * self.voices + voice][self.from..self.to]
    }

    /// The ports of one voice.
    pub fn voice(&self, voice: usize) -> VoiceInputs<'a> {
        VoiceInputs {
            buffers: self.buffers,
            voices: self.voices,
            voice,
            from: self.from,
            to: self.to,
        }
    }
}

/// The input ports of one voice of a module for one span.
pub struct VoiceInputs<'a> {
    buffers: &'a [Buffer],
    voices: usize,
    voice: usize,
    from: usize,
    to: usize,
}

impl<'a> VoiceInputs<'a> {
    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    pub fn port(&self, port: usize) -> &'a [f32] {
        &self.buffers[port * self.voices + self.voice][self.from..self.to]
    }
}

/// The output ports of a module for one span, laid out as its inputs are.
pub struct Outputs<'a> {
    buffers: &'a mut [Buffer],
    voices: usize,
    from: usize,
    to: usize,
}

impl<'a> Outputs<'a> {
    /// The span `from..to` of `buffers`, which holds each port's voices side by side and the
    /// ports one after another.
    pub fn new(buffers: &'a mut [Buffer], voices: usize, from: usize, to: usize) -> Self {
        Self {
            buffers,
            voices,
            from,
            to,
        }
    }

    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    pub fn port(&mut self, port: usize, voice: usize) -> &mut [f32] {
        &mut self.buffers[port * self.voices + voice][self.from..self.to]
    }

    /// The ports of one voice.
    pub fn voice(&mut self, voice: usize) -> VoiceOutputs<'_> {
        VoiceOutputs {
            buffers: self.buffers,
            voices: self.voices,
            voice,
            from: self.from,
            to: self.to,
        }
    }
}

/// The output ports of one voice of a module for one span.
pub struct VoiceOutputs<'a> {
    buffers: &'a mut [Buffer],
    voices: usize,
    voice: usize,
    from: usize,
    to: usize,
}

impl VoiceOutputs<'_> {
    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    pub fn port(&mut self, port: usize) -> &mut [f32] {
        &mut self.buffers[port * self.voices + self.voice][self.from..self.to]
    }
}

/// A running module: its state for every voice it has, and the code that advances them.
///
/// A module is handed all its sounding voices at once so that it may compute several together.
/// One that has no use for that is written as a [`Voice`] and wrapped in [`Each`].
pub trait Module: Send {
    /// Advances the sounding voices by one span of between 1 and [`CHUNK`] samples.
    ///
    /// Four rules, each of which the test suite holds every module to:
    ///
    /// * The samples produced must not depend on how the stream is cut into spans. A span of 32
    ///   and 32 spans of 1 give the same bits.
    /// * Nor on which voices are advanced together. All of them at once and each by itself give
    ///   the same bits.
    /// * Every sample of every output port of every sounding voice is written. What the ports
    ///   hold beforehand is leftover from an earlier span.
    /// * Nothing is allocated, freed, locked, or waited for.
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, outputs: Outputs<'_>);

    /// A key has been pressed, and this voice is to play it. For a global module the voice is
    /// always 0 and every key pressed is reported. `first` is true where no key was held
    /// beforehand. What the module makes of it is its own affair: an oscillator may go back to
    /// the start of its wave, an envelope may begin again, and most modules do nothing.
    fn note_on(&mut self, voice: usize, first: bool) {
        let _ = (voice, first);
    }

    /// Whether the voice has more to say after its key is released. A voice is kept sounding
    /// while its key is held or any of its modules holds it, and an envelope holds it until its
    /// release has run out. A global module is never asked.
    fn holds(&self, voice: usize) -> bool {
        let _ = voice;
        false
    }
}

/// One voice of a module, for modules that compute their voices one at a time.
pub trait Voice: Send {
    /// As [`Module::process`], for the one voice.
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, outputs: VoiceOutputs<'_>);

    /// As [`Module::note_on`].
    fn note_on(&mut self, first: bool) {
        let _ = first;
    }

    /// As [`Module::holds`].
    fn holds(&self) -> bool {
        false
    }
}

/// A module made of so many voices, each advanced by itself.
pub struct Each<V> {
    voices: Vec<V>,
}

impl<V: Voice + 'static> Each<V> {
    /// How many bytes [`Each::build`] allocates, beyond what `make` does.
    pub const fn memory(voices: usize) -> usize {
        size_of::<Self>() + voices * size_of::<V>()
    }

    pub fn build(voices: usize, make: impl FnMut() -> V) -> Box<dyn Module> {
        let mut each = Vec::with_capacity(voices);
        each.extend(std::iter::repeat_with(make).take(voices));
        Box::new(Self { voices: each })
    }
}

impl<V: Voice> Module for Each<V> {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            self.voices[voice].process(
                voices.note(voice),
                inputs.voice(voice),
                outputs.voice(voice),
            );
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.voices[voice].note_on(first);
    }

    fn holds(&self, voice: usize) -> bool {
        self.voices[voice].holds()
    }
}

/// What a document holds for each module: what it costs, known before it is built, and the means
/// to build it.
pub trait ModuleSpec: Debug + Send + Sync {
    fn name(&self) -> &'static str;

    fn inputs(&self) -> usize;

    fn outputs(&self) -> usize;

    /// What a module of this kind is when it is added to a patch. The patch may say otherwise
    /// afterwards.
    fn voicing(&self) -> Voicing;

    /// How many samples late the module's output is, for the life of the module.
    fn latency(&self, config: &EngineConfig) -> usize;

    /// How many bytes [`ModuleSpec::build`] allocates. Anything sized by a parameter is sized by
    /// the most that parameter can reach.
    fn memory(&self, config: &EngineConfig, voices: usize) -> usize;

    /// Builds the module with so many voices, each as it is before its first note. What the spec
    /// says of where a voice starts from, such as the phase of an oscillator, is taken up here
    /// and nowhere else.
    fn build(&self, config: &EngineConfig, voices: usize) -> Box<dyn Module>;
}
