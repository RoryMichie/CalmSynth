//! The mid side processor's work (docs/engine/metamodules.md, section 5.5; Rory, 2 December
//! 2026: "a mid-side precision metamodule. It would just do the thing, and it would let you
//! select which you wanted to process"): a module it applies to works on the mid of the sound
//! alone, or on the side alone, and the other goes by it untouched.
//!
//! ```text
//! mid = (left + right) / 2        side = (left - right) / 2
//! left = mid + side               right = mid - side
//! ```
//!
//! Like a companded module ([`crate::companded`]), one so processed is built in the module's
//! place by [`spec_to_build`](crate::spec_to_build) as [`MidSided`]. Unlike it, there are no
//! edges to work out: every module is wrapped whole, and as taking the mid and side of a sound
//! put together from them gives them back, modules in a row each so wrapped are the row wrapped
//! once.
//!
//! * Each of the module's inputs for sound of two channels hears the part chosen on both.
//! * Each of its outputs of sound of two channels gives the mean of what the module gave on
//!   its two as the part chosen, anew: a module that makes the sound wider within, a chorus,
//!   is narrowed to one channel, as the part it works on is one.
//! * The other part is that of the module's first input for sound it listens to, and is put
//!   back at its first output of sound alone, so that a band splitter's bands still add up; as
//!   many samples late as the module says it is, so the two parts stay together. A module with
//!   no input for sound, an oscillator, has none: its sound is all mid, or all side.
//!
//! Both parts at once (Rory, 8 December 2026: "double mid side mode. It makes two instances,
//! split, mid to one and side to the other, join"): the processor is then a stack of two side by
//! side ([`crate::grouped`]), the modules themselves working on the mid and a copy of each on
//! the side, their sound added. Each copy is wrapped as above, but alone: the other part is not
//! put back, the other copy giving it. The processor's output, "side", is 0 for what moves the
//! mid's copy and 1 for what moves the side's.

use std::sync::Arc;

use crate::module::{
    Buffer, CHUNK, EngineConfig, Governs, Half, Input, Inputs, Layout, Module, ModuleSpec, Numbering, Output, Outputs,
    Report, Voices, Voicing, half_ports,
};
use crate::{Document, ModuleId};

/// How a module is processed: its mid, or its side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub side: bool,
    /// Whether the other part is left out, another copy of the module giving it.
    pub alone: bool,
}

impl Shape {
    /// A number that differs where the shape does, for the planner to know a module to build
    /// anew; never 0, which is a module not so processed.
    pub fn stamp(&self) -> u32 {
        0x4D53_0001 + 2 * u32::from(self.side) + 4 * u32::from(self.alone)
    }
}

/// Whether a module of `spec` may be so processed: as one may be companded.
pub fn may_process(spec: &dyn ModuleSpec) -> bool {
    crate::companded::may_compand(spec)
}

/// How module `id` of `document` is processed, by the first mid side processor made of those
/// that apply to it, or nothing where none does. One working on both parts has the module
/// itself work on the mid and its copy on the side, in the patch as played, where it is stacked.
pub fn shape(document: &Document, id: ModuleId) -> Option<Shape> {
    if !may_process(document.module(id)?) {
        return None;
    }
    document.governings().filter(|(_, governing)| governing.to == id).find_map(|(_, governing)| {
        match document.module(governing.from)?.governs()? {
            Governs::Part { side } => Some(Shape { side, alone: false }),
            Governs::Parts if document.in_stack(id) => Some(Shape { side: id.copy() == 1, alone: true }),
            _ => None,
        }
    })
}

/// A module working on the mid or the side alone: what [`spec_to_build`](crate::spec_to_build)
/// gives the planner to build in its place. It says of itself only what building a body asks.
#[derive(Debug)]
pub struct MidSided {
    inner: Arc<dyn ModuleSpec>,
    shape: Shape,
}

/// Its ports as it is run: the channels of each input and output, which inputs hear the part
/// and which outputs give it, and the input the other part is taken from and the output it is
/// put back at.
struct Ports {
    ins: Vec<usize>,
    outs: Vec<usize>,
    hears: Vec<bool>,
    gives: Vec<bool>,
    from: Option<usize>,
    back: Option<usize>,
}

impl MidSided {
    pub fn new(inner: Arc<dyn ModuleSpec>, shape: Shape) -> Self {
        Self { inner, shape }
    }

    fn ports(&self) -> Ports {
        let ports = half_ports(&*self.inner, Half::Voice);
        let ins: Vec<usize> = ports.inputs.iter().map(|input| input.signal.channels()).chain([1]).collect();
        let outs: Vec<usize> = ports.outputs.iter().map(|output| output.signal.channels()).chain([1]).collect();
        let mut hears: Vec<bool> =
            ports.inputs.iter().map(|input| input.audio && input.signal.channels() == 2).collect();
        let mut gives: Vec<bool> =
            ports.outputs.iter().map(|output| output.audio && output.signal.channels() == 2).collect();
        let from = ports.inputs.iter().zip(&hears).position(|(input, &hears)| hears && input.used);
        let from = from.filter(|_| !self.shape.alone);
        let back = gives.iter().position(|&gives| gives).filter(|_| !self.shape.alone);
        hears.push(false);
        gives.push(false);
        Ports { ins, outs, hears, gives, from, back }
    }
}

impl ModuleSpec for MidSided {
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

    // Neither pure nor ticking, whatever the module is: the other part may be kept in a line.

    fn latency(&self, config: &EngineConfig) -> usize {
        self.inner.latency(config)
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let ports = self.ports();
        self.inner.memory(config, voices)
            + size_of::<Run>()
            + (ports.ins.iter().sum::<usize>() + 1) * voices * size_of::<Buffer>()
            + ports.ins.len() * (2 * size_of::<usize>() + 1)
            + ports.outs.len() * (size_of::<usize>() + 1)
            + voices * (self.inner.latency(config) * size_of::<f32>() + size_of::<usize>())
    }

    fn build(&self, config: &EngineConfig, voices: Numbering) -> Box<dyn Module> {
        let ports = self.ports();
        let count = voices.count;
        let late = self.inner.latency(config);
        Box::new(Run {
            inner: self.inner.build(config, voices),
            voices: count,
            side: self.shape.side,
            in_firsts: Layout::firsts(ports.ins.iter().copied(), count).into_boxed_slice(),
            in_buffers: vec![[0.0; CHUNK]; ports.ins.iter().sum::<usize>() * count].into_boxed_slice(),
            other: vec![[0.0; CHUNK]; count].into_boxed_slice(),
            late,
            line: vec![0.0; late * count].into_boxed_slice(),
            at: vec![0; count].into_boxed_slice(),
            ins: ports.ins.into_boxed_slice(),
            outs: ports.outs.into_boxed_slice(),
            hears: ports.hears.into_boxed_slice(),
            gives: ports.gives.into_boxed_slice(),
            from: ports.from,
            back: ports.back,
        })
    }
}

/// A module working on the mid or the side alone, as it is run.
struct Run {
    inner: Box<dyn Module>,
    voices: usize,
    /// Whether the part worked on is the side.
    side: bool,
    ins: Box<[usize]>,
    outs: Box<[usize]>,
    hears: Box<[bool]>,
    gives: Box<[bool]>,
    from: Option<usize>,
    back: Option<usize>,
    in_firsts: Box<[usize]>,
    /// What the module hears: its inputs, those for sound with the part on both channels.
    in_buffers: Box<[Buffer]>,
    /// For each voice, the other part, as late as the module is.
    other: Box<[Buffer]>,
    /// How many samples late the module is, and for each voice so many of the other part kept,
    /// with where the oldest is.
    late: usize,
    line: Box<[f32]>,
    at: Box<[usize]>,
}

impl Module for Run {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let (in_ports, out_ports) = (inputs.ports().min(self.ins.len()), outputs.ports().min(self.outs.len()));
        let count = self.voices;
        let side = self.side;
        for &voice in voices.sounding() {
            for port in 0..in_ports {
                let (first, channels) = (self.in_firsts[port], self.ins[port]);
                for channel in 0..channels {
                    self.in_buffers[first + channel * count + voice][..span]
                        .copy_from_slice(inputs.channel(port, channel, voice));
                }
            }
            let other = &mut self.other[voice];
            other[..span].fill(0.0);
            if let Some(port) = self.from.filter(|&port| port < in_ports) {
                let (left, right) = (self.in_firsts[port] + voice, self.in_firsts[port] + count + voice);
                for k in 0..span {
                    let (l, r) = (self.in_buffers[left][k], self.in_buffers[right][k]);
                    other[k] = if side { (l + r) * 0.5 } else { (l - r) * 0.5 };
                }
            }
            if self.late > 0 {
                let line = &mut self.line[voice * self.late..(voice + 1) * self.late];
                let at = &mut self.at[voice];
                for now in &mut other[..span] {
                    std::mem::swap(now, &mut line[*at]);
                    *at = (*at + 1) % self.late;
                }
            }
            for port in 0..in_ports {
                if !self.hears[port] {
                    continue;
                }
                let (left, right) = (self.in_firsts[port] + voice, self.in_firsts[port] + count + voice);
                for k in 0..span {
                    let (l, r) = (self.in_buffers[left][k], self.in_buffers[right][k]);
                    let part = if side { (l - r) * 0.5 } else { (l + r) * 0.5 };
                    self.in_buffers[left][k] = part;
                    self.in_buffers[right][k] = part;
                }
            }
        }
        self.inner.process(
            voices,
            Inputs::new(&self.in_buffers, Layout::new(&self.in_firsts[..in_ports], count), 0, span),
            outputs.within(0, span),
        );
        for &voice in voices.sounding() {
            let mut out = outputs.voice(voice);
            for port in 0..out_ports {
                if !self.gives[port] || !out.heard(port) {
                    continue;
                }
                let back = self.back == Some(port);
                for k in 0..span {
                    let part = (out.channel(port, 0)[k] + out.channel(port, 1)[k]) * 0.5;
                    let other = if back { self.other[voice][k] } else { 0.0 };
                    let (mid, side_part) = if side { (other, part) } else { (part, other) };
                    out.channel(port, 0)[k] = mid + side_part;
                    out.channel(port, 1)[k] = mid - side_part;
                }
            }
        }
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
        self.line[voice * self.late..(voice + 1) * self.late].fill(0.0);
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

    fn take_sample(
        &mut self,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) {
        self.inner.take_sample(sample, was);
    }

    fn forget(&mut self) {
        self.line.fill(0.0);
        self.inner.forget();
    }
}
