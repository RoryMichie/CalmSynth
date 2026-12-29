//! Autostack (Rory, 28 November 2026: "lets you enter a number and then that will compile into
//! so many instances of the module"): a module that works on sound, played as so many of itself
//! in a row, each hearing the one before at its first input for sound, and the last giving the
//! module's outputs. Eight all-pass filters for a disperser, or four of a filter for a steeper
//! one, are then one module in the patch, with one set of inputs.
//!
//! The count is the patch's ([`Document::stacked`](crate::Document::stacked)), offered as the
//! setting [`AUTOSTACK`](crate::AUTOSTACK) by every module [`stack_ports`] finds ports for. The
//! planner and the reference scheduler both build a module by
//! [`spec_to_build`](crate::spec_to_build), which gives [`Stacked`] in the module's place where
//! the count is above 1, so to everything else it is one module still: its minimixer is around
//! the whole row, a bypass goes past the whole row, a rest set while playing reaches every
//! instance, and its state is carried from plan to plan as any module's.
//!
//! Every instance hears the module's other inputs alike, as they arrive, and is built with the
//! same voices, so what an instance draws at random it draws as the others do. The row is as
//! late as its instances together. Only the last instance's other outputs are given, and only
//! it reports. A shaper reckoning its own static auto gain (engine/src/minimixer.rs) gives the
//! last instance's makeup, each instance hearing the input's gain.

use std::sync::Arc;

use crate::module::{
    Buffer, CHUNK, EngineConfig, Half, Input, Inputs, LANES, Layout, Module, ModuleSpec, Note, Numbering, Output,
    Outputs, Report, Signal, Voices, Voicing, half_ports,
};

/// The most instances a module may be stacked to.
pub const MOST_STACKED: usize = 64;

/// The ports a row of a module is joined by, its first input for sound and its first output for
/// sound, by its own numbers for them; nothing for a module that cannot be stacked. One that can
/// works on sound, of one channel or two, coming in and going out: not a module every patch has,
/// a modulation, a flow or a choice within one, a source of notes, a module of two halves, one
/// that hears or gives partials, nor one that makes sound rather than working on it, an
/// oscillator or a kit, whose input for sound is a way back into it.
pub fn stack_ports(spec: &dyn ModuleSpec) -> Option<(usize, usize)> {
    if spec.is_core()
        || spec.is_modulation()
        || spec.name() == "flow"
        || spec.link_channels() > 0
        || spec.note_channels().is_some()
        || spec.plays_keys()
        || spec.chunked()
        || crate::partials::carries(spec)
        || crate::minimixer::makes_sound(spec.name())
    {
        return None;
    }
    let (inputs, outputs) = (spec.own_inputs(), spec.outputs());
    let input = inputs.iter().position(|input| input.audio)?;
    let output = outputs.iter().position(|output| output.audio)?;
    let plain = |signal: Signal| matches!(signal, Signal::Mono | Signal::Stereo);
    (plain(inputs[input].signal) && plain(outputs[output].signal)).then_some((input, output))
}

/// A module stacked: what [`spec_to_build`](crate::spec_to_build) gives the planner to build in
/// its place. It says of itself only what building a body asks; the patch goes on asking the
/// module's own spec everything else.
#[derive(Debug)]
pub struct Stacked {
    inner: Arc<dyn ModuleSpec>,
    count: usize,
}

impl Stacked {
    /// `count` of `inner` in a row; `inner` is one [`stack_ports`] finds ports for.
    pub fn new(inner: Arc<dyn ModuleSpec>, count: usize) -> Self {
        Self { inner, count: count.clamp(1, MOST_STACKED) }
    }

    /// The channels of each input and output of a body of the module, and one of one channel
    /// more of each, for the hidden ports a minimixer in use may add after them
    /// (`module::body_ports`).
    fn channels(&self) -> (Vec<usize>, Vec<usize>) {
        let ports = half_ports(&*self.inner, Half::Voice);
        let ins = ports.inputs.iter().map(|input| input.signal.channels()).chain([1]).collect();
        let outs = ports.outputs.iter().map(|output| output.signal.channels()).chain([1]).collect();
        (ins, outs)
    }
}

impl ModuleSpec for Stacked {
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

    fn reports(&self) -> bool {
        self.inner.reports()
    }

    fn pure(&self) -> bool {
        self.inner.pure()
    }

    fn ticks(&self) -> bool {
        self.inner.ticks()
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        self.count * self.inner.latency(config)
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let (ins, outs) = self.channels();
        let channels = ins.iter().sum::<usize>() + outs.iter().sum::<usize>();
        self.count * self.inner.memory(config, voices)
            + size_of::<Row>()
            + self.count * size_of::<Box<dyn Module>>()
            + channels * voices * size_of::<Buffer>()
            + channels * size_of::<[f32; LANES]>()
            + (ins.len() + outs.len()) * (2 * size_of::<usize>() + 1)
    }

    fn build(&self, config: &EngineConfig, voices: Numbering) -> Box<dyn Module> {
        let (input, output) = stack_ports(&*self.inner).expect("stacked only where it has the ports");
        let (ins, outs) = self.channels();
        let count = voices.count;
        Box::new(Row {
            instances: (0..self.count).map(|_| self.inner.build(config, voices)).collect(),
            voices: count,
            input,
            output,
            in_firsts: Layout::firsts(ins.iter().copied(), count).into_boxed_slice(),
            out_firsts: Layout::firsts(outs.iter().copied(), count).into_boxed_slice(),
            in_buffers: vec![[0.0; CHUNK]; ins.iter().sum::<usize>() * count].into_boxed_slice(),
            out_buffers: vec![[0.0; CHUNK]; outs.iter().sum::<usize>() * count].into_boxed_slice(),
            heard: (0..outs.len()).map(|port| port == output).collect(),
            tick_in: vec![[0.0; LANES]; ins.iter().sum()].into_boxed_slice(),
            tick_out: vec![[0.0; LANES]; outs.iter().sum()].into_boxed_slice(),
            in_lane: ins[..input].iter().sum(),
            out_lane: outs[..output].iter().sum(),
            ins: ins.into_boxed_slice(),
            outs: outs.into_boxed_slice(),
        })
    }
}

/// The instances of a stacked module, run one after another over each span.
struct Row {
    instances: Box<[Box<dyn Module>]>,
    voices: usize,
    /// The ports the row is joined by.
    input: usize,
    output: usize,
    /// The channels of each port a body may have, and where its buffers are among the row's own.
    ins: Box<[usize]>,
    outs: Box<[usize]>,
    in_firsts: Box<[usize]>,
    out_firsts: Box<[usize]>,
    /// What the instance now running hears: the module's inputs, and at the input the row is
    /// joined by, after the first instance, the instance before.
    in_buffers: Box<[Buffer]>,
    /// What every instance but the last gives.
    out_buffers: Box<[Buffer]>,
    /// Of an instance that is not the last, only the output the row is joined by is heard.
    heard: Box<[bool]>,
    /// The same for a cycle's program, a sample at a time: a value for each lane of each channel.
    tick_in: Box<[[f32; LANES]]>,
    tick_out: Box<[[f32; LANES]]>,
    /// Where the joined ports' channels are among those.
    in_lane: usize,
    out_lane: usize,
}

impl Module for Row {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let (in_ports, out_ports) = (inputs.ports().min(self.ins.len()), outputs.ports().min(self.outs.len()));
        let count = self.voices;
        for &voice in voices.sounding() {
            for port in 0..in_ports {
                for channel in 0..self.ins[port] {
                    self.in_buffers[self.in_firsts[port] + channel * count + voice][..span]
                        .copy_from_slice(inputs.channel(port, channel, voice));
                }
            }
        }
        let last = self.instances.len() - 1;
        let (into, from) = (self.in_firsts[self.input], self.out_firsts[self.output]);
        let (in_channels, out_channels) = (self.ins[self.input], self.outs[self.output]);
        for (at, instance) in self.instances.iter_mut().enumerate() {
            let heard = Inputs::new(&self.in_buffers, Layout::new(&self.in_firsts[..in_ports], count), 0, span);
            if at == last {
                instance.process(voices, heard, outputs.within(0, span));
                break;
            }
            let given = Outputs::new(&mut self.out_buffers, Layout::new(&self.out_firsts[..out_ports], count), 0, span)
                .hearing(&self.heard[..out_ports]);
            instance.process(voices, heard, given);
            // Into the next, as a connection joins ports: one channel to both, two to one as
            // their mean.
            for &voice in voices.sounding() {
                let made = |channel: usize| &self.out_buffers[from + channel * count + voice][..span];
                match (out_channels, in_channels) {
                    (2, 1) => {
                        let (left, right) = (made(0), made(1));
                        for (k, sample) in self.in_buffers[into + voice][..span].iter_mut().enumerate() {
                            *sample = (left[k] + right[k]) * 0.5;
                        }
                    }
                    _ => {
                        for channel in 0..in_channels {
                            self.in_buffers[into + channel * count + voice][..span]
                                .copy_from_slice(made(channel.min(out_channels - 1)));
                        }
                    }
                }
            }
        }
    }

    fn tick_lanes(&mut self, voices: &[usize], notes: &[Note], inputs: &[[f32; LANES]], outputs: &mut [[f32; LANES]]) {
        let (ins, outs) = (inputs.len().min(self.tick_in.len()), outputs.len().min(self.tick_out.len()));
        self.tick_in[..ins].copy_from_slice(&inputs[..ins]);
        let last = self.instances.len() - 1;
        let (in_channels, out_channels) = (self.ins[self.input], self.outs[self.output]);
        for (at, instance) in self.instances.iter_mut().enumerate() {
            if at == last {
                instance.tick_lanes(voices, notes, &self.tick_in[..ins], outputs);
                break;
            }
            instance.tick_lanes(voices, notes, &self.tick_in[..ins], &mut self.tick_out[..outs]);
            let made = &self.tick_out[self.out_lane..self.out_lane + out_channels];
            match (out_channels, in_channels) {
                (2, 1) => {
                    for lane in 0..LANES {
                        self.tick_in[self.in_lane][lane] = (made[0][lane] + made[1][lane]) * 0.5;
                    }
                }
                _ => {
                    for channel in 0..in_channels {
                        self.tick_in[self.in_lane + channel] = made[channel.min(out_channels - 1)];
                    }
                }
            }
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.instances.iter_mut().for_each(|instance| instance.note_on(voice, first));
    }

    fn note_on_at(&mut self, voice: usize, first: bool, now: u64, time_seed: u64) {
        self.instances.iter_mut().for_each(|instance| instance.note_on_at(voice, first, now, time_seed));
    }

    fn note_moved(&mut self, voice: usize) {
        self.instances.iter_mut().for_each(|instance| instance.note_moved(voice));
    }

    fn restart(&mut self, voice: usize) {
        self.instances.iter_mut().for_each(|instance| instance.restart(voice));
    }

    fn holds(&self, voice: usize) -> bool {
        self.instances.iter().any(|instance| instance.holds(voice))
    }

    fn holds_of_itself(&self, voice: usize) -> bool {
        self.instances.iter().any(|instance| instance.holds_of_itself(voice))
    }

    fn voice_ended(&mut self, voice: usize) {
        self.instances.iter_mut().for_each(|instance| instance.voice_ended(voice));
    }

    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        // The last instance's, which is what goes on; the others' are forgotten as they are asked.
        let last = self.instances.len() - 1;
        for (at, instance) in self.instances.iter_mut().enumerate() {
            if at == last {
                instance.report(out);
            } else {
                instance.report(&mut |_| {});
            }
        }
    }

    fn rest_moved(&mut self, port: usize, value: f32) {
        self.instances.iter_mut().for_each(|instance| instance.rest_moved(port, value));
    }

    fn chunk_begins(&mut self) {
        self.instances.iter_mut().for_each(|instance| instance.chunk_begins());
    }

    fn take_sample(
        &mut self,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) {
        for instance in &mut self.instances {
            instance.take_sample(sample, was);
        }
    }

    fn forget(&mut self) {
        self.instances.iter_mut().for_each(|instance| instance.forget());
    }
}

/// How late a body of module `id` of `document` is, as [`zones::latency`](crate::zones::latency)
/// says of its spec, or of the row where it is stacked: what the planner and the reference
/// scheduler both pad by.
pub fn latency(
    document: &crate::Document,
    id: crate::ModuleId,
    spec: &dyn ModuleSpec,
    half: Half,
    config: &EngineConfig,
    factor: usize,
) -> (usize, usize) {
    let count = if half == Half::Voice { document.stacked(id) } else { 1 };
    let stacked: Option<Arc<dyn ModuleSpec>> = match document.spec(id) {
        Some(inner) if count > 1 => Some(Arc::new(Stacked::new(inner, count))),
        _ => None,
    };
    // Undersampled (engine/src/slowed.rs), it is late by its own samples, each so many of the host's.
    if half == Half::Voice
        && let Some(shape) = crate::slowed::shape(document, id)
        && let Some(inner) = stacked.clone().or_else(|| document.spec(id))
    {
        return crate::zones::latency(&crate::slowed::Slowed::new(inner, shape), half, config, factor);
    }
    match stacked {
        Some(stacked) => crate::zones::latency(&*stacked, half, config, factor),
        None => crate::zones::latency(spec, half, config, factor),
    }
}
