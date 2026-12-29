//! Oversampled flows (docs/engine/flows.md, section 9): a flow whose "oversampling" says so has
//! everything within it built and run at so many times the host's rate, as one stretch, crossing
//! back to the host's rate only where a connection leaves it.
//!
//! The planner does not run a module at another rate. It lays out a body within such a flow, a
//! zone, with each port's channels so many times over (`Signal::Phased`): each of the host's
//! samples carries the zone's samples within it, the earliest first. So every connection, sum,
//! ring, latency, and rule of the plan is as it was, sample for sample of the host's; and a
//! module is built at the zone's rate and run through [`Zoned`], which gives it its ports' samples
//! one after another, as a module at that rate hears them, and puts what it gives back in place.
//!
//! Where a connection joins modules at two rates, [`Document::with_zones`] puts a
//! [`Crossing`] between them, a hidden module of the plan that the document never shows: sound
//! raised or lowered by the halfbands of `calmsynth_dsp::oversample`, or, for anything else, each
//! value held for the faster samples, or the last of each run of them taken.
//!
//! [`Document::with_zones`]: crate::Document::with_zones

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};

use crate::module::{
    Buffer, CHUNK, Combines, EngineConfig, Half, HalfPorts, Input, Inputs, Layout, Module, ModuleSpec, Note, Numbering,
    Output, Outputs, Report, Signal, Voices, Voicing,
};

/// The kind of a [`Crossing`]: never in a document the player has, nor in the list of kinds.
pub const CROSSING: &str = "crossing";

/// What a [`Crossing`] does to what crosses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    /// Sound into a faster zone: raised by the halfbands.
    Raise,
    /// Sound out to a slower one: lowered by the halfbands.
    Lower,
    /// Anything else into a faster zone: each value held for the faster samples it spans.
    Hold,
    /// Anything else out to a slower one: the last of each run of the faster samples.
    Pick,
}

/// Where a connection joins modules at two rates, what stands between them: one input at the
/// rate of the module the connection comes from, one output at the rate of the one it goes to,
/// each of `channels` channels a phase, the input's of the connection's end.
#[derive(Clone, Debug)]
pub struct Crossing {
    pub way: Way,
    pub channels: usize,
    /// How many samples each of the host's carries, coming in and going out.
    pub from: usize,
    pub to: usize,
    /// The output the connection comes from, whose words it gives on as its own.
    pub output: Output,
    /// Whether the input the connection goes to is for sound.
    pub input_audio: bool,
}

impl Crossing {
    /// How many samples of the faster side are to one of the slower.
    pub fn ratio(&self) -> Factor {
        let ratio = if self.to > self.from { self.to / self.from } else { self.from / self.to };
        Factor::of_times(ratio).expect("zones are 1, 2, 4, or 8 times the host's rate")
    }

    /// A number that differs where the state a crossing keeps is shaped otherwise, for the
    /// planner to know a crossing to build anew.
    pub fn generation(&self) -> u32 {
        let way = match self.way {
            Way::Raise => 0,
            Way::Lower => 1,
            Way::Hold => 2,
            Way::Pick => 3,
        };
        way | (self.channels as u32) << 2 | (self.from.trailing_zeros() << 20) | (self.to.trailing_zeros() << 24)
    }
}

impl ModuleSpec for Crossing {
    fn name(&self) -> &'static str {
        CROSSING
    }

    fn own_inputs(&self) -> Vec<Input> {
        // Multiplying a rest of 1, so that what comes is taken to the bit, the sign of a zero
        // and all, as the connection it stands in would bring it.
        vec![Input {
            signal: Signal::of(self.channels, self.from),
            audio: self.input_audio,
            ..Input::parameter("in", 1.0, Combines::Multiplies)
        }]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output { signal: Signal::of(self.channels, self.to), ..self.output }]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn pure(&self) -> bool {
        matches!(self.way, Way::Hold | Way::Pick)
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let count = voices * self.channels;
        size_of::<CrossingState>()
            + match self.way {
                Way::Raise => count * size_of::<Raiser>(),
                Way::Lower => count * size_of::<Lowerer>(),
                Way::Hold | Way::Pick => 0,
            }
    }

    fn build(&self, _: &EngineConfig, voices: Numbering) -> Box<dyn Module> {
        let count = voices.count * self.channels;
        Box::new(CrossingState {
            way: self.way,
            channels: self.channels,
            from: self.from,
            to: self.to,
            ratio: self.ratio(),
            raisers: vec![Raiser::default(); if self.way == Way::Raise { count } else { 0 }].into_boxed_slice(),
            lowerers: vec![Lowerer::default(); if self.way == Way::Lower { count } else { 0 }].into_boxed_slice(),
        })
    }
}

struct CrossingState {
    way: Way,
    channels: usize,
    from: usize,
    to: usize,
    ratio: Factor,
    /// For each voice, for each channel, one halfband chain, the slower side's samples taken in
    /// the order they came.
    raisers: Box<[Raiser]>,
    lowerers: Box<[Lowerer]>,
}

impl Module for CrossingState {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let (channels, span, ratio) = (self.channels, inputs.span(), self.ratio.times());
        let mut high = [0.0f32; 8];
        for &voice in voices.sounding() {
            let mut out = outputs.voice(voice);
            for channel in 0..channels {
                let state = voice * channels + channel;
                for sample in 0..span {
                    match self.way {
                        Way::Raise | Way::Hold => {
                            for phase in 0..self.from {
                                let x = inputs.channel(0, phase * channels + channel, voice)[sample];
                                if self.way == Way::Raise {
                                    self.raisers[state].raise(self.ratio, x, &mut high);
                                } else {
                                    high[..ratio].fill(x);
                                }
                                for (k, &y) in high[..ratio].iter().enumerate() {
                                    out.channel(0, (phase * ratio + k) * channels + channel)[sample] = y;
                                }
                            }
                        }
                        Way::Lower | Way::Pick => {
                            for phase in 0..self.to {
                                for (k, x) in high[..ratio].iter_mut().enumerate() {
                                    *x = inputs.channel(0, (phase * ratio + k) * channels + channel, voice)[sample];
                                }
                                let y = if self.way == Way::Lower {
                                    self.lowerers[state].lower(self.ratio, &mut high)
                                } else {
                                    high[ratio - 1]
                                };
                                out.channel(0, phase * channels + channel)[sample] = y;
                            }
                        }
                    }
                }
            }
        }
    }

    fn voice_ended(&mut self, voice: usize) {
        let channels = self.channels;
        if let Some(raisers) = self.raisers.get_mut(voice * channels..(voice + 1) * channels) {
            raisers.fill(Raiser::default());
        }
        if let Some(lowerers) = self.lowerers.get_mut(voice * channels..(voice + 1) * channels) {
            lowerers.fill(Lowerer::default());
        }
    }

    fn forget(&mut self) {
        self.raisers.fill(Raiser::default());
        self.lowerers.fill(Lowerer::default());
    }
}

/// The ports of a body within a zone of `factor` times the host's rate, as the planner lays them
/// out: each port's channels so many times over (`Signal::Phased`). Nothing at 1.
pub fn widen(ports: &mut HalfPorts, factor: usize) {
    if factor <= 1 {
        return;
    }
    for input in &mut ports.inputs {
        input.signal = Signal::of(input.signal.channels(), factor);
    }
    for output in &mut ports.outputs {
        output.signal = Signal::of(output.signal.channels(), factor);
    }
}

/// The config a module within a zone of `factor` is built with.
pub fn config_within(config: &EngineConfig, factor: usize) -> EngineConfig {
    config.within(Factor::of_times(factor).expect("zones are 1, 2, 4, or 8 times the host's rate"))
}

/// How late a body is, in the host's samples, and how many of the zone's its outputs are held
/// back besides so that it is late by whole samples of the host's: a module within a zone says
/// its latency in the zone's samples.
pub fn latency(spec: &dyn ModuleSpec, half: Half, config: &EngineConfig, factor: usize) -> (usize, usize) {
    let built = if factor > 1 { config_within(config, factor) } else { *config };
    let own = match half {
        Half::Voice => spec.latency(&built),
        Half::Whole => spec.whole_latency(&built),
        Half::MixerIn | Half::MixerOut => 0,
    };
    let host = own.div_ceil(factor.max(1));
    (host, host * factor.max(1) - own)
}

/// How many bytes building a body allocates: as `spec` says at the zone's rate, and the
/// [`Zoned`] around it.
pub fn memory(
    spec: &dyn ModuleSpec,
    half: Half,
    config: &EngineConfig,
    factor: usize,
    voices: usize,
    ports: &HalfPorts,
) -> usize {
    let built = if factor > 1 { config_within(config, factor) } else { *config };
    let own = if half == Half::Whole { spec.whole_memory(&built) } else { spec.memory(&built, voices) };
    if factor <= 1 {
        return own;
    }
    let (_, pad) = latency(spec, half, config, factor);
    let ins: usize = ports.inputs.iter().map(|input| input.signal.base()).sum();
    let outs: usize = ports.outputs.iter().map(|output| output.signal.base()).sum();
    own + size_of::<Zoned>()
        + (ins + outs) * voices * size_of::<Buffer>()
        + outs * voices * pad * size_of::<f32>()
        + (ports.inputs.len() * 2 + ports.outputs.len() * 3 + voices) * size_of::<usize>()
}

/// Builds a body of `spec`: its whole half where `half` says, otherwise the module, at `config`,
/// or within a zone of `factor`, at the zone's rate, run through a [`Zoned`]. `ports` is the
/// body's layout, widened ([`widen`]); `voices` how many voices the module has.
pub fn build(
    spec: &dyn ModuleSpec,
    half: Half,
    config: &EngineConfig,
    factor: usize,
    numbering: Numbering,
    ports: &HalfPorts,
) -> Box<dyn Module> {
    let built = if factor > 1 { config_within(config, factor) } else { *config };
    let inner = if half == Half::Whole { spec.build_whole(&built) } else { spec.build(&built, numbering) };
    if factor <= 1 {
        return inner;
    }
    let (_, pad) = latency(spec, half, config, factor);
    Zoned::wrap(inner, factor, ports, numbering.count, pad)
}

/// A module within a zone, run at the zone's rate: for each span, each input's samples are taken
/// out of their phases into one run, as long as the span times the factor, the module is run
/// over it in pieces of a chunk at most, and what it gives is put back into its phases. It is
/// told the sample of the stream it begins at, and the host's song, in the zone's samples. A
/// module late by a number of the zone's samples that is not a whole number of the host's has its
/// outputs held back by the rest.
pub struct Zoned {
    inner: Box<dyn Module>,
    factor: usize,
    /// For each input and each output, the channels of one phase.
    ins: Box<[usize]>,
    outs: Box<[usize]>,
    /// Where the module finds its ports' buffers among its own.
    in_firsts: Box<[usize]>,
    out_firsts: Box<[usize]>,
    voices: usize,
    inner_in: Box<[Buffer]>,
    inner_out: Box<[Buffer]>,
    heard: Box<[bool]>,
    /// The zone's samples each output is held back by, and for each buffer of the module's
    /// outputs a line of so many, each voice's place in its lines.
    pad: usize,
    lines: Box<[f32]>,
    places: Box<[usize]>,
}

impl Zoned {
    /// `inner`, built at the zone's rate, with `voices` voices, laid out as `ports` (widened) are.
    pub fn wrap(
        inner: Box<dyn Module>,
        factor: usize,
        ports: &HalfPorts,
        voices: usize,
        pad: usize,
    ) -> Box<dyn Module> {
        let ins: Box<[usize]> = ports.inputs.iter().map(|input| input.signal.base()).collect();
        let outs: Box<[usize]> = ports.outputs.iter().map(|output| output.signal.base()).collect();
        let in_count: usize = ins.iter().sum::<usize>() * voices;
        let out_count: usize = outs.iter().sum::<usize>() * voices;
        Box::new(Self {
            inner,
            factor,
            in_firsts: Layout::firsts(ins.iter().copied(), voices).into_boxed_slice(),
            out_firsts: Layout::firsts(outs.iter().copied(), voices).into_boxed_slice(),
            ins,
            heard: vec![true; outs.len()].into_boxed_slice(),
            outs,
            voices,
            inner_in: vec![[0.0; CHUNK]; in_count].into_boxed_slice(),
            inner_out: vec![[0.0; CHUNK]; out_count].into_boxed_slice(),
            pad,
            lines: vec![0.0; out_count * pad].into_boxed_slice(),
            places: vec![0; voices].into_boxed_slice(),
        })
    }

    fn forget_voice(&mut self, voice: usize) {
        if self.pad == 0 {
            return;
        }
        for (port, &channels) in self.outs.iter().enumerate() {
            for channel in 0..channels {
                let buffer = self.out_firsts[port] + channel * self.voices + voice;
                self.lines[buffer * self.pad..(buffer + 1) * self.pad].fill(0.0);
            }
        }
        self.places[voice] = 0;
    }
}

impl Module for Zoned {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let (factor, span) = (self.factor, inputs.span());
        let piece = CHUNK / factor;
        let (transport, now) = voices.transport();
        let mut transport = *transport;
        transport.at *= factor as u64;
        for (port, heard) in self.heard.iter_mut().enumerate() {
            *heard = outputs.heard(port);
        }
        let mut start = 0;
        while start < span {
            let taken = piece.min(span - start);
            let length = taken * factor;
            for &voice in voices.sounding() {
                for (port, &channels) in self.ins.iter().enumerate() {
                    for channel in 0..channels {
                        let into = &mut self.inner_in[self.in_firsts[port] + channel * self.voices + voice];
                        for phase in 0..factor {
                            let from = &inputs.channel(port, phase * channels + channel, voice)[start..start + taken];
                            for (k, &sample) in from.iter().enumerate() {
                                into[k * factor + phase] = sample;
                            }
                        }
                    }
                }
            }
            // The host's input is at the host's rate, and is not heard within (docs/engine/host-input.md).
            let within = voices
                .with_transport(transport, (now + start as u64) * factor as u64)
                .with_host_input(crate::module::HostInput::NONE);
            self.inner.process(
                &within,
                Inputs::new(&self.inner_in, Layout::new(&self.in_firsts, self.voices), 0, length),
                Outputs::new(&mut self.inner_out, Layout::new(&self.out_firsts, self.voices), 0, length)
                    .hearing(&self.heard),
            );
            for &voice in voices.sounding() {
                let mut out = outputs.voice(voice);
                for (port, &channels) in self.outs.iter().enumerate() {
                    for channel in 0..channels {
                        let buffer = self.out_firsts[port] + channel * self.voices + voice;
                        let made = &mut self.inner_out[buffer][..length];
                        if self.pad > 0 {
                            let line = &mut self.lines[buffer * self.pad..(buffer + 1) * self.pad];
                            let mut place = self.places[voice];
                            for sample in made.iter_mut() {
                                std::mem::swap(sample, &mut line[place]);
                                place = (place + 1) % self.pad;
                            }
                        }
                        if !self.heard[port] {
                            continue;
                        }
                        for phase in 0..factor {
                            let into = &mut out.channel(port, phase * channels + channel)[start..start + taken];
                            for (k, sample) in into.iter_mut().enumerate() {
                                *sample = made[k * factor + phase];
                            }
                        }
                    }
                }
                if self.pad > 0 {
                    self.places[voice] = (self.places[voice] + length) % self.pad;
                }
            }
            start += taken;
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.inner.note_on(voice, first);
    }

    fn note_on_at(&mut self, voice: usize, first: bool, now: u64, time_seed: u64) {
        self.inner.note_on_at(voice, first, now * self.factor as u64, time_seed);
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
        self.forget_voice(voice);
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
        for voice in 0..self.voices {
            self.forget_voice(voice);
        }
        self.inner.forget();
    }

    fn tick_lanes(
        &mut self,
        _: &[usize],
        _: &[Note],
        _: &[[f32; crate::module::LANES]],
        outputs: &mut [[f32; crate::module::LANES]],
    ) {
        // A module within a zone is never on a cycle's program (docs/engine/flows.md, section 9).
        outputs.iter_mut().for_each(|output| output.fill(0.0));
    }
}

/// A crossing's spec shared, for the document to hold.
pub(crate) fn crossing(crossing: Crossing) -> Arc<dyn ModuleSpec> {
    Arc::new(crossing)
}
