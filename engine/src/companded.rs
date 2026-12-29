//! The compander's work (docs/engine/metamodules.md, section 5.3; Rory, 29 November 2026): sound
//! is compressed where it enters the modules a compander applies to and expanded where it leaves
//! them, as a tape machine's noise reduction does around the tape. What is between hears a
//! sound with its quiet parts brought up and its loud parts brought down; whatever it adds,
//! noise, the steps of a crusher, the grit of a short delay, is pushed down again with the quiet
//! parts as the sound is expanded, and what it does by level, a distortion, is done more evenly
//! to loud and quiet alike.
//!
//! Like an undersampled module ([`crate::slowed`]), a companded one is built in the module's
//! place by [`spec_to_build`](crate::spec_to_build) as [`Companded`], and which of its ports are
//! edges is worked out from the patch ([`shape`]): an input for sound that hears anything from
//! outside the compander's modules is compressed, and an output for sound that goes to anything
//! outside them is expanded; sound between two of its modules is left as it is.
//!
//! Each edge follows the level of what it hears, the greatest of its channels without its sign,
//! by a one-pole follower with an attack and a release, each a time constant
//! (docs/principles.md, section 1):
//!
//! ```text
//! level += (heard - level) * (1 - exp(-1 / (tau * rate)))      tau the attack rising, the release falling
//! compressed = heard * max(level, FLOOR) ^ (1 / ratio - 1)
//! expanded   = heard * max(level, FLOOR) ^ (ratio - 1)
//! ```
//!
//! A steady sound at level L is compressed to L^(1 / ratio) and, with nothing between, expanded
//! back to L: the expander follows what reaches it, as a tape decoder does, not the compressor's
//! own gain, so what the modules between do to the level is expanded too. That is the effect. A
//! level of 1 is left where it is by both. Below [`FLOOR`], -80 dB, the gains stop growing, so
//! silence is not raised without end.

use std::sync::Arc;

use crate::module::{
    Buffer, CHUNK, EngineConfig, Governs, Half, Input, Inputs, Layout, Module, ModuleSpec, Numbering, Output, Outputs,
    Report, Voices, Voicing, half_ports,
};
use crate::{Document, ModuleId};

/// The level below which the gains stop growing: -80 dB.
pub const FLOOR: f32 = 1.0e-4;

/// How a module is companded: by how much, how fast, and at which of its ports.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub ratio: f32,
    /// The followers' time constants, in seconds.
    pub attack: f32,
    pub release: f32,
    /// For each of the module's inputs, by its number, whether it is compressed; and for each
    /// of its outputs, whether it is expanded.
    pub compressed: Vec<bool>,
    pub expanded: Vec<bool>,
}

impl Shape {
    /// A number that differs where the shape does, for the planner to know a module to build
    /// anew; never 0, which is a module not companded.
    pub fn stamp(&self) -> u32 {
        let mut hash: u32 = 0x811C_9DC5;
        let mut mix = |value: u32| hash = (hash ^ value).wrapping_mul(0x0100_0193);
        mix(self.ratio.to_bits());
        mix(self.attack.to_bits());
        mix(self.release.to_bits());
        for &edge in self.compressed.iter().chain([&true]).chain(&self.expanded) {
            mix(u32::from(edge) + 1);
        }
        hash | 1
    }
}

/// Whether a module of `spec` may be companded: one that works on sound or gives it, of one
/// half, not one every patch has, a flow, a metamodule, a modulation, a source of notes, where
/// the voices are summed, nor one of partials.
pub fn may_compand(spec: &dyn ModuleSpec) -> bool {
    crate::slowed::may_slow(spec)
        && (spec.inputs().iter().any(|input| input.audio) || spec.outputs().iter().any(|output| output.audio))
}

/// The compander that applies to a module, the first made of those that do, with what it says.
fn compander(document: &Document, id: ModuleId) -> Option<(ModuleId, f32, f32, f32)> {
    if !may_compand(document.module(id)?) {
        return None;
    }
    document.governings().filter(|(_, governing)| governing.to == id).find_map(|(_, governing)| {
        match document.module(governing.from)?.governs()? {
            Governs::Compand { ratio, attack, release } => Some((governing.from, ratio, attack, release)),
            _ => None,
        }
    })
}

/// How module `id` of `document` is companded, or nothing where it is not.
pub fn shape(document: &Document, id: ModuleId) -> Option<Shape> {
    let (by, ratio, attack, release) = compander(document, id)?;
    let spec = document.module(id)?;
    let alike = |other: ModuleId| compander(document, other).is_some_and(|(theirs, ..)| theirs == by);
    let sound_out = |end: crate::End| {
        document.module(end.module).and_then(|spec| spec.outputs().get(end.port).map(|o| o.audio)).unwrap_or(false)
    };
    let sound_in = |end: crate::End| {
        document.module(end.module).and_then(|spec| spec.inputs().get(end.port).map(|i| i.audio)).unwrap_or(false)
    };
    let compressed = spec
        .inputs()
        .iter()
        .enumerate()
        .map(|(port, input)| {
            input.audio
                && document
                    .connections()
                    .any(|(_, c)| c.to == id.port(port) && sound_out(c.from) && !alike(c.from.module))
        })
        .collect();
    let expanded = spec
        .outputs()
        .iter()
        .enumerate()
        .map(|(port, output)| {
            output.audio
                && document.connections().any(|(_, c)| c.from == id.port(port) && sound_in(c.to) && !alike(c.to.module))
        })
        .collect();
    Some(Shape { ratio, attack, release, compressed, expanded })
}

/// A module companded: what [`spec_to_build`](crate::spec_to_build) gives the planner to build
/// in its place. It says of itself only what building a body asks.
#[derive(Debug)]
pub struct Companded {
    inner: Arc<dyn ModuleSpec>,
    shape: Shape,
}

impl Companded {
    pub fn new(inner: Arc<dyn ModuleSpec>, shape: Shape) -> Self {
        Self { inner, shape }
    }

    fn channels(&self) -> (Vec<usize>, Vec<usize>) {
        let ports = half_ports(&*self.inner, Half::Voice);
        let ins = ports.inputs.iter().map(|input| input.signal.channels()).chain([1]).collect();
        let outs = ports.outputs.iter().map(|output| output.signal.channels()).chain([1]).collect();
        (ins, outs)
    }
}

impl ModuleSpec for Companded {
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

    // Neither pure nor ticking, whatever the module is: its followers remember.

    fn latency(&self, config: &EngineConfig) -> usize {
        self.inner.latency(config)
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let (ins, outs) = self.channels();
        self.inner.memory(config, voices)
            + size_of::<Run>()
            + ins.iter().sum::<usize>() * voices * size_of::<Buffer>()
            + (ins.len() + outs.len()) * (voices * size_of::<f32>() + 2 * size_of::<usize>() + 1)
    }

    fn build(&self, config: &EngineConfig, voices: Numbering) -> Box<dyn Module> {
        let (ins, outs) = self.channels();
        let count = voices.count;
        let flags = |own: &[bool], ports: usize| -> Box<[bool]> {
            (0..ports).map(|port| own.get(port).copied().unwrap_or(false)).collect()
        };
        let toward = |tau: f32| (1.0 - (-1.0 / (f64::from(tau.max(1.0e-5)) * config.sample_rate)).exp()) as f32;
        Box::new(Run {
            inner: self.inner.build(config, voices),
            voices: count,
            compress: 1.0 / self.shape.ratio - 1.0,
            expand: self.shape.ratio - 1.0,
            rising: toward(self.shape.attack),
            falling: toward(self.shape.release),
            compressed: flags(&self.shape.compressed, ins.len()),
            expanded: flags(&self.shape.expanded, outs.len()),
            in_firsts: Layout::firsts(ins.iter().copied(), count).into_boxed_slice(),
            in_buffers: vec![[0.0; CHUNK]; ins.iter().sum::<usize>() * count].into_boxed_slice(),
            in_levels: vec![0.0; ins.len() * count].into_boxed_slice(),
            out_levels: vec![0.0; outs.len() * count].into_boxed_slice(),
            ins: ins.into_boxed_slice(),
            outs: outs.into_boxed_slice(),
        })
    }
}

/// A module companded, as it is run.
struct Run {
    inner: Box<dyn Module>,
    voices: usize,
    /// What the level is raised to for the gain, compressing and expanding.
    compress: f32,
    expand: f32,
    /// How far a follower goes towards what it hears in a sample, rising and falling.
    rising: f32,
    falling: f32,
    compressed: Box<[bool]>,
    expanded: Box<[bool]>,
    ins: Box<[usize]>,
    outs: Box<[usize]>,
    in_firsts: Box<[usize]>,
    /// What the module hears: its inputs, those compressed, compressed.
    in_buffers: Box<[Buffer]>,
    /// For each port and voice, the level its follower is at.
    in_levels: Box<[f32]>,
    out_levels: Box<[f32]>,
}

impl Run {
    #[inline]
    fn follow(level: &mut f32, heard: f32, rising: f32, falling: f32) -> f32 {
        let toward = if heard > *level { rising } else { falling };
        *level += (heard - *level) * toward;
        level.max(FLOOR)
    }
}

impl Module for Run {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let (in_ports, out_ports) = (inputs.ports().min(self.ins.len()), outputs.ports().min(self.outs.len()));
        let count = self.voices;
        let (rising, falling) = (self.rising, self.falling);
        for &voice in voices.sounding() {
            for port in 0..in_ports {
                let (first, channels) = (self.in_firsts[port], self.ins[port]);
                for channel in 0..channels {
                    self.in_buffers[first + channel * count + voice][..span]
                        .copy_from_slice(inputs.channel(port, channel, voice));
                }
                if !self.compressed[port] {
                    continue;
                }
                let level = &mut self.in_levels[port * count + voice];
                for k in 0..span {
                    let heard = (0..channels)
                        .map(|channel| self.in_buffers[first + channel * count + voice][k].abs())
                        .fold(0.0, f32::max);
                    let gain = Self::follow(level, heard, rising, falling).powf(self.compress);
                    for channel in 0..channels {
                        self.in_buffers[first + channel * count + voice][k] *= gain;
                    }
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
                if !self.expanded[port] || !out.heard(port) {
                    continue;
                }
                let channels = self.outs[port];
                let level = &mut self.out_levels[port * count + voice];
                for k in 0..span {
                    let heard = (0..channels).map(|channel| out.channel(port, channel)[k].abs()).fold(0.0, f32::max);
                    let gain = Self::follow(level, heard, rising, falling).powf(self.expand);
                    for channel in 0..channels {
                        out.channel(port, channel)[k] *= gain;
                    }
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
        let count = self.voices;
        for port in 0..self.ins.len() {
            self.in_levels[port * count + voice] = 0.0;
        }
        for port in 0..self.outs.len() {
            self.out_levels[port * count + voice] = 0.0;
        }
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
        self.in_levels.fill(0.0);
        self.out_levels.fill(0.0);
        self.inner.forget();
    }
}
