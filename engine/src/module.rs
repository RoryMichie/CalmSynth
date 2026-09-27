//! What a module is, to the engine.

use std::fmt::Debug;

/// The most samples a module is ever asked for at once.
pub const CHUNK: usize = 32;

/// The most voices a patch can have.
pub const MOST_VOICES: usize = 64;

/// One channel of one port, for one voice, for one chunk.
pub type Buffer = [f32; CHUNK];

/// What the engine is running at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineConfig {
    /// Samples per second, as the host gives it.
    pub sample_rate: f64,
}

/// What a port carries. Both are streams of numbers at the same rate, and any output may be
/// connected to any input; the one difference is the number of channels.
///
/// Where a connection joins the two kinds, a control signal is heard alike on both channels of
/// an audio input, and an audio signal reaches a control input as the mean of its two channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// Sound, in two channels, left and right.
    Audio,
    /// One channel: a parameter, or what a modulator gives out.
    Control,
}

impl Signal {
    pub const fn channels(self) -> usize {
        match self {
            Self::Audio => 2,
            Self::Control => 1,
        }
    }
}

/// What a connection does to the input it arrives at.
///
/// An input hears its resting value, plus every connection that adds, times every connection
/// that multiplies:
///
/// ```text
/// heard = (rest + a1 * s1 + a2 * s2 + ...) * ((1 - b1) + b1 * t1) * ((1 - b2) + b2 * t2) * ...
/// ```
///
/// where each `s` is the signal of a connection that adds and `a` its amount, and each `t` the
/// signal of a connection that multiplies and `b` its amount. A multiplying connection with an
/// amount of 1 multiplies by its signal, and with an amount of 0 does nothing. The adding is
/// done in the order the connections were made, and then the multiplying likewise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combines {
    Adds,
    Multiplies,
}

/// An input port.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    pub name: &'static str,
    pub signal: Signal,
    /// What the input hears with nothing connected to it.
    pub rest: f32,
    /// What a new connection to the input does, until the patch says otherwise.
    pub usually: Combines,
}

impl Input {
    /// An input for sound. It rests at silence, and what is connected to it is mixed.
    pub const fn audio(name: &'static str) -> Self {
        Self {
            name,
            signal: Signal::Audio,
            rest: 0.0,
            usually: Combines::Adds,
        }
    }

    /// A parameter: a setting of the module that may be connected to.
    pub const fn parameter(name: &'static str, rest: f32, usually: Combines) -> Self {
        Self {
            name,
            signal: Signal::Control,
            rest,
            usually,
        }
    }
}

/// An output port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Output {
    pub name: &'static str,
    pub signal: Signal,
}

impl Output {
    pub const fn audio(name: &'static str) -> Self {
        Self {
            name,
            signal: Signal::Audio,
        }
    }

    pub const fn control(name: &'static str) -> Self {
        Self {
            name,
            signal: Signal::Control,
        }
    }
}

/// Whether there is one of a module's state for every voice, or one for the whole patch.
///
/// A per-voice module is still one module, with one set of settings; every voice passes through
/// it separately. A global module is one the voices reach already mixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voicing {
    PerVoice,
    Global,
    /// Per voice if anything connected to the module's inputs gives it a signal for every
    /// voice, and global if not.
    Follow,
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

/// Where the buffers of a module's ports are: for each port in turn, for each of its channels
/// in turn, one for each voice.
#[derive(Clone, Copy)]
pub struct Layout<'a> {
    /// For each port, the place of its first buffer among the module's.
    firsts: &'a [usize],
    voices: usize,
}

impl<'a> Layout<'a> {
    pub fn new(firsts: &'a [usize], voices: usize) -> Self {
        Self { firsts, voices }
    }

    /// The places of the first buffer of each of so many ports, for [`Layout::new`].
    pub fn firsts(channels: impl IntoIterator<Item = usize>, voices: usize) -> Vec<usize> {
        let mut next = 0;
        let firsts = channels.into_iter().map(|channels| {
            let first = next;
            next += channels * voices;
            first
        });
        firsts.collect()
    }

    fn buffer(&self, port: usize, channel: usize, voice: usize) -> usize {
        self.firsts[port] + channel * self.voices + voice
    }
}

/// The input ports of a module for one span. Every buffer is as long as the span.
pub struct Inputs<'a> {
    buffers: &'a [Buffer],
    layout: Layout<'a>,
    from: usize,
    to: usize,
}

impl<'a> Inputs<'a> {
    /// The span `from..to` of `buffers`.
    pub fn new(buffers: &'a [Buffer], layout: Layout<'a>, from: usize, to: usize) -> Self {
        Self {
            buffers,
            layout,
            from,
            to,
        }
    }

    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    /// What a control input hears.
    pub fn control(&self, port: usize, voice: usize) -> &'a [f32] {
        &self.buffers[self.layout.buffer(port, 0, voice)][self.from..self.to]
    }

    /// What an audio input hears, left and right.
    pub fn audio(&self, port: usize, voice: usize) -> [&'a [f32]; 2] {
        [0, 1].map(|channel| {
            &self.buffers[self.layout.buffer(port, channel, voice)][self.from..self.to]
        })
    }

    /// The ports of one voice.
    pub fn voice(&self, voice: usize) -> VoiceInputs<'a> {
        VoiceInputs {
            buffers: self.buffers,
            layout: self.layout,
            voice,
            from: self.from,
            to: self.to,
        }
    }
}

/// The input ports of one voice of a module for one span.
pub struct VoiceInputs<'a> {
    buffers: &'a [Buffer],
    layout: Layout<'a>,
    voice: usize,
    from: usize,
    to: usize,
}

impl<'a> VoiceInputs<'a> {
    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    /// What a control input hears.
    pub fn control(&self, port: usize) -> &'a [f32] {
        &self.buffers[self.layout.buffer(port, 0, self.voice)][self.from..self.to]
    }

    /// What an audio input hears, left and right.
    pub fn audio(&self, port: usize) -> [&'a [f32]; 2] {
        [0, 1].map(|channel| {
            &self.buffers[self.layout.buffer(port, channel, self.voice)][self.from..self.to]
        })
    }
}

/// The output ports of a module for one span, laid out as its inputs are.
pub struct Outputs<'a> {
    buffers: &'a mut [Buffer],
    layout: Layout<'a>,
    from: usize,
    to: usize,
}

impl<'a> Outputs<'a> {
    /// The span `from..to` of `buffers`.
    pub fn new(buffers: &'a mut [Buffer], layout: Layout<'a>, from: usize, to: usize) -> Self {
        Self {
            buffers,
            layout,
            from,
            to,
        }
    }

    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    /// Where a control output is written.
    pub fn control(&mut self, port: usize, voice: usize) -> &mut [f32] {
        &mut self.buffers[self.layout.buffer(port, 0, voice)][self.from..self.to]
    }

    /// Where an audio output is written, left and right.
    pub fn audio(&mut self, port: usize, voice: usize) -> [&mut [f32]; 2] {
        let places = [0, 1].map(|channel| self.layout.buffer(port, channel, voice));
        let (from, to) = (self.from, self.to);
        self.buffers
            .get_disjoint_mut(places)
            .expect("the two channels of a port are two buffers")
            .map(|buffer| &mut buffer[from..to])
    }

    /// The ports of one voice.
    pub fn voice(&mut self, voice: usize) -> VoiceOutputs<'_> {
        VoiceOutputs {
            buffers: self.buffers,
            layout: self.layout,
            voice,
            from: self.from,
            to: self.to,
        }
    }
}

/// The output ports of one voice of a module for one span.
pub struct VoiceOutputs<'a> {
    buffers: &'a mut [Buffer],
    layout: Layout<'a>,
    voice: usize,
    from: usize,
    to: usize,
}

impl VoiceOutputs<'_> {
    /// The number of samples in the span.
    pub fn span(&self) -> usize {
        self.to - self.from
    }

    /// Where a control output is written.
    pub fn control(&mut self, port: usize) -> &mut [f32] {
        &mut self.buffers[self.layout.buffer(port, 0, self.voice)][self.from..self.to]
    }

    /// Where an audio output is written, left and right.
    pub fn audio(&mut self, port: usize) -> [&mut [f32]; 2] {
        let places = [0, 1].map(|channel| self.layout.buffer(port, channel, self.voice));
        let (from, to) = (self.from, self.to);
        self.buffers
            .get_disjoint_mut(places)
            .expect("the two channels of a port are two buffers")
            .map(|buffer| &mut buffer[from..to])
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
    /// * Every sample of every channel of every output port of every sounding voice is written.
    ///   What the ports hold beforehand is leftover from an earlier span.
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

    fn inputs(&self) -> Vec<Input>;

    fn outputs(&self) -> Vec<Output>;

    /// What a module of this kind is when it is added to a patch.
    fn voicing(&self) -> Voicing;

    /// Whether the patch may say otherwise. The output is global and that is that.
    fn voicing_is_fixed(&self) -> bool {
        false
    }

    /// Whether this is where the voices are summed: a module that is per voice within, and
    /// whose outputs give the sum of its sounding voices, added in the order of their numbers.
    fn sums_voices(&self) -> bool {
        false
    }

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
