//! The autostack metamodule's work (docs/engine/metamodules.md, section 5.4; Rory, 29 November
//! 2026): the modules an autostack applies to, played as so many copies of themselves, in a row,
//! in turn, or side by side.
//!
//! The patch as played ([`Document::with_stacks`](crate::Document::with_stacks)) has one hidden
//! module, a [`Group`], in place of each module stacked, or of each run of them joined first
//! sound output to first sound input where they are stacked together. The group's inputs are its
//! members' inputs one member after another, and its outputs their outputs, so every connection
//! and rest of the patch has a port to go to, and a rest set while playing reaches every copy.
//!
//! With members A and B and a count of 3, where `in` is what A's first input for sound hears:
//!
//! ```text
//! in turn (alternating serial):  in -> A1 -> B1 -> A2 -> B2 -> A3 -> B3
//! side by side (parallel):       in -> A1 -> B1 \
//!                                in -> A2 -> B2  + added, or their mean
//!                                in -> A3 -> B3 /
//! ```
//!
//! In a row (serial) every module is a group of its own, so A and B stacked are
//! `in -> A1 -> A2 -> A3 -> B1 -> B2 -> B3`. What else a member hears, its parameters and any
//! sound from outside into its other inputs, every copy hears alike; what comes into a later
//! member's first input for sound from outside the run is heard by its first copy in turn, and
//! by every copy side by side. The outputs a group gives are its last copies' in a row or in
//! turn, and every copy's added, or their mean, side by side.
//!
//! A function of the autostack connected to a member's input multiplies what that input hears,
//! for each copy by the function's value at that copy and member ([`Scale`]).
//!
//! Every copy is built with the same voices and numbering, so what one draws at random the
//! others draw too, unless a function tells them apart. A group is as late as its copies in a
//! row together, or one copy's members side by side.

use std::sync::Arc;

use crate::ModuleId;
use crate::module::{
    Buffer, CHUNK, EngineConfig, Half, Input, Inputs, Layout, Module, ModuleSpec, Numbering, Output, Outputs, Report,
    Signal, Voices, Voicing, half_ports,
};

/// The kind of a [`Group`]: never in a document the player has, nor in the list of kinds.
pub const GROUP: &str = "stack";

/// The most copies an autostack makes, and the most members whose number a function may ask.
pub const MOST_COPIES: usize = 64;
pub const MOST_MEMBERS: usize = 16;

/// How an autostack plays the copies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Each module's copies in a row, one module after another.
    #[default]
    Serial,
    /// The modules in turn, so many times over.
    Alternating,
    /// Every copy hearing what the first would, their outputs added.
    Parallel,
    /// The same, their outputs' mean.
    ParallelMean,
}

impl Mode {
    /// Whether modules joined to one another are stacked together, as one run.
    pub fn together(self) -> bool {
        self != Self::Serial
    }

    fn side_by_side(self) -> bool {
        matches!(self, Self::Parallel | Self::ParallelMean)
    }
}

/// One input of a member multiplied for each copy: the member's input, by its own number, and
/// the factor for each copy from the first.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    pub port: usize,
    pub factors: Vec<f32>,
}

/// A member of a group.
#[derive(Clone, Debug)]
pub struct Member {
    pub id: ModuleId,
    /// What it is built as: itself, or what [`spec_to_build`](crate::spec_to_build) makes of it.
    pub spec: Arc<dyn ModuleSpec>,
    /// Its first input for sound and its first output for sound, by its own numbers.
    pub main_in: Option<usize>,
    pub main_out: Option<usize>,
    pub scales: Vec<Scale>,
}

/// The first input for sound and the first output for sound a module is stacked by, of one
/// channel or two.
pub fn main_ports(spec: &dyn ModuleSpec) -> (Option<usize>, Option<usize>) {
    let plain = |signal: Signal| matches!(signal, Signal::Mono | Signal::Stereo);
    (
        spec.inputs().iter().position(|input| input.audio && input.used && plain(input.signal)),
        spec.outputs().iter().position(|output| output.audio && plain(output.signal)),
    )
}

/// Whether an autostack may apply to a module of `spec`: one with sound out of one channel or
/// two, of one half, not one every patch has, a flow, a metamodule, a modulation, a source of
/// notes, where the voices are summed, nor one of partials. Its other ports may be of any
/// number of channels, as a wavetable oscillator's copies are: every copy hears and gives them
/// channel for channel.
pub fn may_stack(spec: &dyn ModuleSpec) -> bool {
    crate::slowed::may_slow(spec) && main_ports(spec).1.is_some()
}

/// Modules stacked, played as one hidden module.
#[derive(Clone, Debug)]
pub struct Group {
    pub members: Vec<Member>,
    pub count: usize,
    pub mode: Mode,
    pub voicing: Voicing,
}

impl Group {
    /// The group's port of member `member`'s input `port`.
    pub fn input_of(&self, member: usize, port: usize) -> usize {
        self.members[..member].iter().map(|m| m.spec.inputs().len()).sum::<usize>() + port
    }

    /// The group's port of member `member`'s output `port`.
    pub fn output_of(&self, member: usize, port: usize) -> usize {
        self.members[..member].iter().map(|m| m.spec.outputs().len()).sum::<usize>() + port
    }

    /// A number that differs where what the group is built as does, but for its members'
    /// own generations, which whoever makes it mixes in.
    pub fn stamp(&self) -> u32 {
        let mut hash: u32 = 0x811C_9DC5;
        let mut mix = |value: u32| hash = (hash ^ value).wrapping_mul(0x0100_0193);
        mix(self.count as u32);
        mix(self.mode as u32);
        mix(u32::from(self.voicing == Voicing::PerVoice));
        for member in &self.members {
            mix(member.id.number());
            for scale in &member.scales {
                mix(scale.port as u32);
                scale.factors.iter().for_each(|factor| mix(factor.to_bits()));
            }
            mix(u32::MAX);
        }
        hash
    }

    /// For each member: the channels of each port of its body, and which of its own ports
    /// each is.
    fn bodies(&self) -> Vec<Body> {
        self.members
            .iter()
            .map(|member| {
                let ports = half_ports(&*member.spec, Half::Voice);
                Body {
                    ins: ports.inputs.iter().map(|input| input.signal.channels()).collect(),
                    outs: ports.outputs.iter().map(|output| output.signal.channels()).collect(),
                    in_index: ports.input_index.iter().map(|index| index.unwrap_or(usize::MAX)).collect(),
                    out_index: ports.output_index.iter().map(|index| index.unwrap_or(usize::MAX)).collect(),
                }
            })
            .collect()
    }
}

struct Body {
    ins: Vec<usize>,
    outs: Vec<usize>,
    in_index: Vec<usize>,
    out_index: Vec<usize>,
}

impl ModuleSpec for Group {
    fn name(&self) -> &'static str {
        GROUP
    }

    fn own_inputs(&self) -> Vec<Input> {
        // Every input of every member, a minimixer's too, so that a port's number is its member's
        // own after those of the members before; all in the one body.
        self.members
            .iter()
            .flat_map(|member| member.spec.inputs())
            .map(|input| Input { half: Half::Voice, ..input })
            .collect()
    }

    fn outputs(&self) -> Vec<Output> {
        self.members
            .iter()
            .flat_map(|member| member.spec.outputs())
            .map(|output| Output { half: Half::Voice, ..output })
            .collect()
    }

    fn voicing(&self) -> Voicing {
        self.voicing
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn reports(&self) -> bool {
        self.members.iter().any(|member| member.spec.reports())
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        let once: usize = self.members.iter().map(|member| member.spec.latency(config)).sum();
        if self.mode.side_by_side() { once } else { once * self.count }
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let bodies = self.bodies();
        let channels: usize = bodies.iter().map(|body| body.ins.iter().chain(&body.outs).sum::<usize>()).sum();
        self.count * self.members.iter().map(|member| member.spec.memory(config, voices)).sum::<usize>()
            + size_of::<Row>()
            + self.count * self.members.len() * size_of::<Box<dyn Module>>()
            + (channels + 4) * voices * size_of::<Buffer>()
            + bodies.iter().map(|body| body.ins.len() + body.outs.len()).sum::<usize>() * 6 * size_of::<usize>()
    }

    fn build(&self, config: &EngineConfig, voices: Numbering) -> Box<dyn Module> {
        let count = voices.count;
        let (mut in_base, mut out_base) = (0, 0);
        let members = self
            .members
            .iter()
            .zip(self.bodies())
            .map(|(member, body)| {
                let place =
                    |index: &[usize], own: Option<usize>| own.and_then(|own| index.iter().position(|&i| i == own));
                let built = Built {
                    copies: (0..self.count).map(|_| member.spec.build(config, voices)).collect(),
                    in_firsts: Layout::firsts(body.ins.iter().copied(), count).into_boxed_slice(),
                    out_firsts: Layout::firsts(body.outs.iter().copied(), count).into_boxed_slice(),
                    in_buffers: vec![[0.0; CHUNK]; body.ins.iter().sum::<usize>() * count].into_boxed_slice(),
                    out_buffers: vec![[0.0; CHUNK]; body.outs.iter().sum::<usize>() * count].into_boxed_slice(),
                    sums: vec![[0.0; CHUNK]; body.outs.iter().sum::<usize>() * count].into_boxed_slice(),
                    main_in: place(&body.in_index, member.main_in),
                    main_out: place(&body.out_index, member.main_out),
                    in_ports: body.in_index.iter().map(|&own| in_base + own).collect(),
                    out_ports: body.out_index.iter().map(|&own| out_base + own).collect(),
                    scales: member
                        .scales
                        .iter()
                        .filter_map(|scale| {
                            Some((place(&body.in_index, Some(scale.port))?, scale.factors.clone().into()))
                        })
                        .collect(),
                    ins: body.ins.into_boxed_slice(),
                    outs: body.outs.into_boxed_slice(),
                };
                in_base += member.spec.inputs().len();
                out_base += member.spec.outputs().len();
                built
            })
            .collect();
        Box::new(Row {
            members,
            count: self.count,
            mode: self.mode,
            voices: count,
            carried: vec![[0.0; CHUNK]; 2 * count].into_boxed_slice(),
            carries: 0,
        })
    }
}

/// A member as it is run: its copies, and its own buffers.
struct Built {
    copies: Box<[Box<dyn Module>]>,
    /// The channels of each port of its body, and where its buffers are among its own.
    ins: Box<[usize]>,
    outs: Box<[usize]>,
    in_firsts: Box<[usize]>,
    out_firsts: Box<[usize]>,
    /// What the copy now running hears, and gives.
    in_buffers: Box<[Buffer]>,
    out_buffers: Box<[Buffer]>,
    /// Side by side, the copies' outputs added.
    sums: Box<[Buffer]>,
    /// The ports of its body it is joined by.
    main_in: Option<usize>,
    main_out: Option<usize>,
    /// For each port of its body, the group's port it is.
    in_ports: Box<[usize]>,
    out_ports: Box<[usize]>,
    /// For each input multiplied, the port of its body and the factor for each copy.
    scales: Box<[(usize, Box<[f32]>)]>,
}

/// A group as it is run.
struct Row {
    members: Box<[Built]>,
    count: usize,
    mode: Mode,
    voices: usize,
    /// What the member before gave at the output it is joined by, for each voice, left and right.
    carried: Box<[Buffer]>,
    /// How many channels of it there are: none before anything has run.
    carries: usize,
}

impl Row {
    /// Runs copy `copy` of member `at` over the span: its inputs as the group hears them, each
    /// multiplied where a function says, and at the input it is joined by what is carried,
    /// added to what it hears there itself where `with_own`.
    fn run(&mut self, at: usize, copy: usize, voices: &Voices<'_>, inputs: &Inputs<'_>, joined: bool, with_own: bool) {
        let (span, count) = (inputs.span(), self.voices);
        let member = &mut self.members[at];
        for &voice in voices.sounding() {
            for (port, &channels) in member.ins.iter().enumerate() {
                let from = member.in_ports[port];
                // Every function connected to it multiplies it.
                let factor = member
                    .scales
                    .iter()
                    .filter(|(scaled, _)| *scaled == port)
                    .map(|(_, factors)| factors[copy])
                    .reduce(|product, factor| product * factor);
                let carried = joined && member.main_in == Some(port) && self.carries > 0;
                for channel in 0..channels {
                    let into = &mut member.in_buffers[member.in_firsts[port] + channel * count + voice][..span];
                    if carried && !with_own {
                        into.fill(0.0);
                    } else {
                        into.copy_from_slice(inputs.channel(from, channel, voice));
                    }
                    if carried {
                        // As a connection joins ports: one channel to both, two to one as their mean.
                        let (left, right) = (&self.carried[voice][..span], &self.carried[count + voice][..span]);
                        for (k, sample) in into.iter_mut().enumerate() {
                            *sample += match (self.carries, channels) {
                                (2, 1) => (left[k] + right[k]) * 0.5,
                                (2, _) if channel == 1 => right[k],
                                _ => left[k],
                            };
                        }
                    }
                    if let Some(factor) = factor {
                        into.iter_mut().for_each(|sample| *sample *= factor);
                    }
                }
            }
        }
        let heard = Inputs::new(&member.in_buffers, Layout::new(&member.in_firsts, count), 0, span);
        let given = Outputs::new(&mut member.out_buffers, Layout::new(&member.out_firsts, count), 0, span);
        member.copies[copy].process(voices, heard, given);
        // What it gives at the output it is joined by is carried to the next.
        if let Some(port) = member.main_out {
            let channels = member.outs[port].min(2);
            for &voice in voices.sounding() {
                for channel in 0..channels {
                    let made = member.out_buffers[member.out_firsts[port] + channel * count + voice];
                    self.carried[channel * count + voice][..span].copy_from_slice(&made[..span]);
                }
            }
            self.carries = channels;
        }
    }
}

impl Module for Row {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let (count, voice_count) = (self.count, self.voices);
        let side_by_side = self.mode.side_by_side();
        if side_by_side {
            for member in self.members.iter_mut() {
                for &voice in voices.sounding() {
                    for (port, &channels) in member.outs.iter().enumerate() {
                        for channel in 0..channels {
                            member.sums[member.out_firsts[port] + channel * voice_count + voice][..span].fill(0.0);
                        }
                    }
                }
            }
        }
        for copy in 0..count {
            if side_by_side {
                self.carries = 0;
            }
            for at in 0..self.members.len() {
                // The first member's first copy hears what the group hears; in a row or in turn,
                // every other copy what the one before gave, a later member's first copy with
                // what it hears itself besides; side by side, every member what it hears itself
                // with what the member before gave.
                let first = at == 0 && (copy == 0 || side_by_side);
                let with_own = side_by_side || copy == 0;
                self.run(at, copy, voices, &inputs, !first, with_own);
                if side_by_side {
                    let member = &mut self.members[at];
                    for &voice in voices.sounding() {
                        for (port, &channels) in member.outs.iter().enumerate() {
                            for channel in 0..channels {
                                let buffer = member.out_firsts[port] + channel * voice_count + voice;
                                let made = member.out_buffers[buffer];
                                for (sum, made) in member.sums[buffer][..span].iter_mut().zip(&made[..span]) {
                                    *sum += made;
                                }
                            }
                        }
                    }
                }
            }
        }
        let mean = if self.mode == Mode::ParallelMean { 1.0 / count as f32 } else { 1.0 };
        for member in self.members.iter() {
            let made = if side_by_side { &member.sums } else { &member.out_buffers };
            for &voice in voices.sounding() {
                let mut out = outputs.voice(voice);
                for (port, &channels) in member.outs.iter().enumerate() {
                    let to = member.out_ports[port];
                    if to >= out.ports() || !out.heard(to) {
                        continue;
                    }
                    for channel in 0..channels {
                        let from = &made[member.out_firsts[port] + channel * voice_count + voice][..span];
                        let into = out.channel(to, channel);
                        if side_by_side {
                            for (sample, &made) in into.iter_mut().zip(from) {
                                *sample = made * mean;
                            }
                        } else {
                            into.copy_from_slice(from);
                        }
                    }
                }
            }
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.each(|copy| copy.note_on(voice, first));
    }

    fn note_on_at(&mut self, voice: usize, first: bool, now: u64, time_seed: u64) {
        self.each(|copy| copy.note_on_at(voice, first, now, time_seed));
    }

    fn note_moved(&mut self, voice: usize) {
        self.each(|copy| copy.note_moved(voice));
    }

    fn restart(&mut self, voice: usize) {
        self.each(|copy| copy.restart(voice));
    }

    fn holds(&self, voice: usize) -> bool {
        self.members.iter().any(|member| member.copies.iter().any(|copy| copy.holds(voice)))
    }

    fn holds_of_itself(&self, voice: usize) -> bool {
        self.members.iter().any(|member| member.copies.iter().any(|copy| copy.holds_of_itself(voice)))
    }

    fn voice_ended(&mut self, voice: usize) {
        self.each(|copy| copy.voice_ended(voice));
    }

    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        // Each member's last copy's, which is what goes on.
        for member in self.members.iter_mut() {
            let last = member.copies.len() - 1;
            for (at, copy) in member.copies.iter_mut().enumerate() {
                if at == last {
                    copy.report(out);
                } else {
                    copy.report(&mut |_| {});
                }
            }
        }
    }

    fn rest_moved(&mut self, port: usize, value: f32) {
        // The group's port is one member's.
        for member in self.members.iter_mut() {
            if let Some(own) = member.in_ports.iter().position(|&group| group == port) {
                member.copies.iter_mut().for_each(|copy| copy.rest_moved(own, value));
            }
        }
    }

    fn forget(&mut self) {
        self.each(|copy| copy.forget());
    }
}

impl Row {
    fn each(&mut self, mut tell: impl FnMut(&mut Box<dyn Module>)) {
        for member in self.members.iter_mut() {
            member.copies.iter_mut().for_each(&mut tell);
        }
    }
}
