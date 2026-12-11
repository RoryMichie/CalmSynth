//! An oscillator's ratio and linear pitch (Rory, 3 December 2026: "a ratio setting on
//! oscillators (multiplies their pitch) and also a linear-pitch setting that changes it in hz.
//! That should round out our pitch control capabilities nicely. The linear pitch one only
//! appears when keytracking is on of course, since frequency already does that otherwise. It's
//! just called linear to make the distinction clear. They all come next to one another").
//!
//! Two inputs beside an oscillator's pitch, which every kind with them lists by [`ratio`] and [`linear`]:
//!
//! ```text
//! hertz played = hertz of the pitch, or the frequency, * ratio + linear pitch
//! ```
//!
//! * **Ratio** multiplies, resting at 1: 2 is an octave up, 3 an octave and a fifth, 0.5 an
//!   octave down, as an FM operator's ratio is. It multiplies the frequency too, where the
//!   oscillator has no key tracking.
//! * **Linear pitch** adds hertz, resting at 0, after the ratio: the same number of hertz at
//!   every key, where the pitch's semitones are more hertz the higher the key, so two
//!   oscillators beat as fast all over the keyboard. Not listened to where the oscillator plays
//!   its frequency, which is hertz already.
//!
//! No kind works them out. The hertz reach a module at its pitch input, and [`Tuned`], built in
//! the module's place by [`spec_to_build`](crate::spec_to_build), gives it those hertz changed
//! and every other input as it was ([`Inputs::replacing`]); while the ratio is 1 and the linear
//! pitch 0 for every sounding voice the module hears its own inputs untouched, the same bits as
//! before there were either. An additive oscillator is never built alone, and its chain does
//! the same to its pitch ([`chain_ports`], engine/src/partials.rs).
//!
//! Nothing is held to a range: a ratio or a linear pitch that takes the hertz below 0 gives the
//! oscillator what a frequency modulated below 0 does.
//!
//! Tested in testing/tests/tuned.rs.

use std::sync::Arc;

use crate::module::{
    Buffer, CHUNK, Combines, EngineConfig, Half, Input, Inputs, Module, ModuleSpec, Note, Numbering, Output, Outputs,
    Report, Signal, Voices, Voicing, half_ports, steady,
};

/// The ratio's name, in every kind but one that has a ratio of its own already.
pub const RATIO: &str = "ratio";
/// The ratio's name in a kind whose "ratio" is something else: the additive sync source's.
pub const PITCH_RATIO: &str = "pitch ratio";
/// The linear pitch's name.
pub const LINEAR: &str = "linear pitch";

/// The ratio, for a kind to list straight after its pitch, and its frequency where it has one,
/// with [`linear`] straight after it: of as many channels as the pitch, `signal`. Randomize
/// leaves it where it rests, in tune.
pub fn ratio(signal: Signal) -> Input {
    ratio_named(RATIO, signal)
}

/// [`ratio`], called `name`.
pub fn ratio_named(name: &'static str, signal: Signal) -> Input {
    Input { signal, ..Input::stereo_parameter(name, 1.0, Combines::Adds) }
        .range(0.0, 16.0)
        .depth(0.0, 1.0)
        .random(1.0, 1.0)
}

/// The linear pitch, for a kind to list straight after its [`ratio`]: listened to where
/// `tracked` says the pitch is, rather than a frequency in its place. Randomize leaves it at 0.
pub fn linear(signal: Signal, tracked: bool) -> Input {
    Input { signal, ..Input::frequency(LINEAR, 0.0) }
        .pitched()
        .range(-1000.0, 1000.0)
        .depth(-10.0, 10.0)
        .random(0.0, 0.0)
        .used(tracked)
}

/// Where a module's hertz, ratio, and linear pitch are among `inputs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ports {
    /// The input the module reads its hertz from: its pitch, or its frequency where that is
    /// what it listens to.
    pub hertz: usize,
    pub ratio: usize,
    /// Nothing where the linear pitch is not listened to.
    pub linear: Option<usize>,
    pub channels: usize,
}

/// [`Ports`] among `inputs`, or nothing for a module without a ratio and a linear pitch: the
/// linear pitch by its name, the ratio the input before it, as a kind lists them, and the
/// hertz the pitch or the frequency, whichever is listened to.
pub fn ports(inputs: &[Input]) -> Option<Ports> {
    let linear = inputs.iter().position(|input| input.name == LINEAR && !input.audio)?;
    let ratio = linear.checked_sub(1)?;
    let hertz = inputs.iter().position(|input| input.used && matches!(input.name, "pitch" | "frequency"))?;
    let channels = inputs[hertz].signal.channels();
    (inputs[ratio].signal.channels() == channels && inputs[linear].signal.channels() == channels).then_some(Ports {
        hertz,
        ratio,
        linear: inputs[linear].used.then_some(linear),
        channels,
    })
}

/// Whether a module of `spec` is built as [`Tuned`]: one with a ratio and a linear pitch that is
/// built alone, as one of partials never is; nor a chain of them, whose inputs are its members'
/// and which has worked them out itself.
pub fn tunes(spec: &dyn ModuleSpec) -> bool {
    spec.name() != crate::partials::CHAIN
        && !crate::partials::carries(spec)
        && ports(&half_ports(spec, Half::Voice).inputs).is_some()
}

/// [`Ports`] of a chain's member, its inputs that are not partials `own` of its inputs `theirs`
/// and the first of them at `first` among the chain's: where each is among the chain's inputs.
pub fn chain_ports(theirs: &[Input], own: &[usize], first: usize) -> Option<Ports> {
    let found = ports(theirs)?;
    let place = |port: usize| own.iter().position(|&own| own == port).map(|at| first + at);
    Some(Ports {
        hertz: place(found.hertz)?,
        ratio: place(found.ratio)?,
        linear: match found.linear {
            Some(linear) => Some(place(linear)?),
            None => None,
        },
        channels: found.channels,
    })
}

/// A module with a ratio and a linear pitch: what [`spec_to_build`](crate::spec_to_build) gives
/// the planner to build in its place. It says of itself only what building a body asks; the
/// patch goes on asking the module's own spec everything else.
#[derive(Debug)]
pub struct Tuned {
    inner: Arc<dyn ModuleSpec>,
    ports: Ports,
}

impl Tuned {
    /// `inner` so built, where [`tunes`] says it is.
    pub fn new(inner: Arc<dyn ModuleSpec>) -> Option<Self> {
        let ports = ports(&half_ports(&*inner, Half::Voice).inputs)?;
        Some(Self { inner, ports })
    }
}

impl ModuleSpec for Tuned {
    fn name(&self) -> &'static str {
        self.inner.name()
    }

    fn own_inputs(&self) -> Vec<Input> {
        self.inner.own_inputs()
    }

    fn inputs(&self) -> Vec<Input> {
        self.inner.inputs()
    }

    fn minimixer(&self) -> Option<crate::minimixer::Shape> {
        self.inner.minimixer()
    }

    fn outputs(&self) -> Vec<Output> {
        self.inner.outputs()
    }

    fn voicing(&self) -> Voicing {
        self.inner.voicing()
    }

    fn voicing_is_fixed(&self) -> bool {
        self.inner.voicing_is_fixed()
    }

    fn reports(&self) -> bool {
        self.inner.reports()
    }

    fn chunked(&self) -> bool {
        self.inner.chunked()
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        self.inner.latency(config)
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        self.inner.memory(config, voices) + size_of::<Run>() + self.ports.channels * voices * size_of::<Buffer>()
    }

    fn build(&self, config: &EngineConfig, voices: Numbering) -> Box<dyn Module> {
        Box::new(Run {
            inner: self.inner.build(config, voices),
            ports: self.ports,
            voices: voices.count,
            hertz: vec![[0.0; CHUNK]; self.ports.channels * voices.count].into_boxed_slice(),
        })
    }
}

/// A module with a ratio and a linear pitch, as it is run.
struct Run {
    inner: Box<dyn Module>,
    ports: Ports,
    voices: usize,
    /// The hertz the module hears: for each channel in turn, one for each voice.
    hertz: Box<[Buffer]>,
}

impl Run {
    /// Whether every sounding voice's ratio is 1 and its linear pitch 0 through the span, so
    /// that the hertz are as they came.
    fn at_rest(&self, voices: &Voices<'_>, inputs: &Inputs<'_>) -> bool {
        let Ports { ratio, linear, channels, .. } = self.ports;
        voices.sounding().iter().all(|&voice| {
            (0..channels).all(|channel| {
                steady(inputs.channel(ratio, channel, voice)) == Some(1.0)
                    && linear.is_none_or(|linear| steady(inputs.channel(linear, channel, voice)) == Some(0.0))
            })
        })
    }
}

impl Module for Run {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, outputs: Outputs<'_>) {
        let Ports { hertz, ratio, linear, channels } = self.ports;
        // The hertz are written where the span is in the inputs' own buffers, as they are read.
        let (begins, span) = (inputs.begins(), inputs.span());
        // A body with fewer ports than the module's, which no plan lays out, is left alone.
        let most = hertz.max(ratio).max(linear.unwrap_or(0));
        if inputs.ports() <= most || begins + span > CHUNK || self.at_rest(voices, &inputs) {
            return self.inner.process(voices, inputs, outputs);
        }
        for &voice in voices.sounding() {
            for channel in 0..channels {
                let made = &mut self.hertz[channel * self.voices + voice][begins..begins + span];
                let came = inputs.channel(hertz, channel, voice);
                let ratios = inputs.channel(ratio, channel, voice);
                // hertz played = hertz * ratio + linear pitch
                match linear {
                    Some(linear) => {
                        let added = inputs.channel(linear, channel, voice);
                        for k in 0..span {
                            made[k] = came[k] * ratios[k] + added[k];
                        }
                    }
                    None => {
                        for k in 0..span {
                            made[k] = came[k] * ratios[k];
                        }
                    }
                }
            }
        }
        self.inner.process(voices, inputs.replacing(hertz, &self.hertz, self.voices), outputs);
    }

    fn tick_lanes(
        &mut self,
        voices: &[usize],
        notes: &[Note],
        inputs: &[[f32; crate::module::LANES]],
        outputs: &mut [[f32; crate::module::LANES]],
    ) {
        self.inner.tick_lanes(voices, notes, inputs, outputs);
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.inner.note_on(voice, first);
    }

    fn note_on_at(&mut self, voice: usize, first: bool, now: u64, time_seed: u64) {
        self.inner.note_on_at(voice, first, now, time_seed);
    }

    fn note_moved(&mut self, voice: usize) {
        self.inner.note_moved(voice);
    }

    fn restart(&mut self, voice: usize) {
        self.inner.restart(voice);
    }

    fn holds(&self, voice: usize) -> bool {
        self.inner.holds(voice)
    }

    fn holds_of_itself(&self, voice: usize) -> bool {
        self.inner.holds_of_itself(voice)
    }

    fn voice_ended(&mut self, voice: usize) {
        self.inner.voice_ended(voice);
    }

    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        self.inner.report(out);
    }

    fn rest_moved(&mut self, port: usize, value: f32) {
        self.inner.rest_moved(port, value);
    }

    fn chunk_begins(&mut self) {
        self.inner.chunk_begins();
    }

    fn held(&self, port: usize) -> Option<f32> {
        self.inner.held(port)
    }

    fn take_sample(
        &mut self,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) {
        self.inner.take_sample(sample, was);
    }

    fn forget(&mut self) {
        self.inner.forget();
    }
}
