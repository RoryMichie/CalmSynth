//! The undersampler's work (docs/engine/metamodules.md, section 5; Rory, 29 November 2026): a
//! module an undersampler governs is built at the host's rate over a whole number and run once
//! in so many of the host's samples, each sample it gives held until the next.
//!
//! It is a builder's: the planner and the reference scheduler both build a module by
//! [`spec_to_build`](crate::spec_to_build), which gives [`Slowed`] in the module's place where
//! [`shape`] says it is undersampled, so to everything else it is one module still, with its
//! ports at the host's rate, and nothing in the plan is laid out otherwise.
//!
//! The samples it runs at are those of the stream whose number divides by the divisor, counted
//! from the stream's start, so they fall alike however the stream is cut into spans, and alike
//! for every module of one divisor: what one undersampled module gives another is taken at the
//! very sample it was made, and a stretch of them plays as one stretch at the lower rate. A note
//! begun between two such samples waits for the next, less than the divisor's samples, giving
//! nothing meanwhile.
//!
//! Antialiasing is the undersampler's to choose ([`Antialiasing`]): off, gentle, steep, or
//! brickwall. Without it a sample is taken as it stands and held as it is: what was above half
//! the lower rate folds back, and each held step rings above it, the sound of a sample-rate
//! reducer. With it, sound coming in from outside the undersampled modules is first low-passed
//! at the host's rate, and sound going out to them after, by [`Lowpass`]; sound between two
//! modules of one divisor is left as it is, so a stretch is filtered at its edges alone. What is
//! not sound, a parameter, a gate, a pitch, is never filtered: it is taken as it stands and held.
//!
//! A module's own latency is in its own samples, and the divisor times as many of the host's.
//! The filters are not counted, as an oversampled flow's halfbands are not
//! (docs/engine/flows.md, section 9.2).

use std::sync::Arc;

use crate::module::{
    Antialiasing, Buffer, CHUNK, EngineConfig, Governs, Half, Input, Inputs, Layout, Module, ModuleSpec, Numbering,
    Output, Outputs, Report, Voices, Voicing, half_ports,
};
use crate::{Document, ModuleId};

/// The least and the most an undersampler divides the host's rate by.
pub const LEAST_DIVISOR: usize = 2;
pub const MOST_DIVISOR: usize = 64;

/// How a module is undersampled: the divisor, and which of its inputs and outputs are filtered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape {
    pub divisor: usize,
    /// The low pass at the filtered ports.
    pub antialiasing: Antialiasing,
    /// For each of the module's inputs, and each of its outputs, by its number: whether it is
    /// low-passed, as sound that comes from, or goes to, what is not undersampled alike.
    pub filtered_inputs: Vec<bool>,
    pub filtered_outputs: Vec<bool>,
}

impl Shape {
    /// A number that differs where the shape does, for the planner to know a module to build
    /// anew; never 0, which is a module not undersampled.
    pub fn stamp(&self) -> u32 {
        let mut hash: u32 = 0x811C_9DC5;
        let mut mix = |value: u32| hash = (hash ^ value).wrapping_mul(0x0100_0193);
        mix(self.divisor as u32);
        mix(self.antialiasing as u32);
        for &filtered in self.filtered_inputs.iter().chain([&true]).chain(&self.filtered_outputs) {
            mix(u32::from(filtered) + 1);
        }
        hash | 1
    }
}

/// Whether a module of `spec` may be undersampled: one whose rate an oversampled flow may change
/// ([`Document::may_change_rate`]), of one half, that is not a modulation, where the voices are
/// summed, nor told where chunks begin.
pub fn may_slow(spec: &dyn ModuleSpec) -> bool {
    Document::may_change_rate(spec)
        && spec.link_channels() == 0
        && !spec.is_modulation()
        && !spec.sums_voices()
        && !spec.hears_its_voices_as_one()
        && !spec.chunked()
}

/// How module `id` of `document` is undersampled, or nothing where it is not: the greatest
/// divisor of the undersamplers that govern it, antialiased where any of that divisor is. A
/// module within an oversampled flow, or governed by an oversampler, is not undersampled.
pub fn shape(document: &Document, id: ModuleId) -> Option<Shape> {
    let (divisor, antialiasing) = slowing(document, id)?;
    let antialiased = antialiasing != Antialiasing::Off;
    let spec = document.module(id)?;
    let alike = |other: ModuleId| slowing(document, other).is_some_and(|(theirs, _)| theirs == divisor);
    let sound_out = |end: crate::End| {
        document.module(end.module).and_then(|spec| spec.outputs().get(end.port).map(|o| o.audio)).unwrap_or(false)
    };
    let sound_in = |end: crate::End| {
        document.module(end.module).and_then(|spec| spec.inputs().get(end.port).map(|i| i.audio)).unwrap_or(false)
    };
    let filtered_inputs = spec
        .inputs()
        .iter()
        .enumerate()
        .map(|(port, input)| {
            antialiased
                && input.audio
                && document
                    .connections()
                    .any(|(_, c)| c.to == id.port(port) && sound_out(c.from) && !alike(c.from.module))
        })
        .collect();
    let filtered_outputs = spec
        .outputs()
        .iter()
        .enumerate()
        .map(|(port, output)| {
            antialiased
                && output.audio
                && document.connections().any(|(_, c)| c.from == id.port(port) && sound_in(c.to) && !alike(c.to.module))
        })
        .collect();
    Some(Shape { divisor, antialiasing, filtered_inputs, filtered_outputs })
}

/// The divisor a module is undersampled by, and whether antialiased.
fn slowing(document: &Document, id: ModuleId) -> Option<(usize, Antialiasing)> {
    let spec = document.module(id)?;
    if !may_slow(spec) || document.zone_factor(id) != 1 {
        return None;
    }
    let mut found: Option<(usize, Antialiasing)> = None;
    for (_, governing) in document.governings().filter(|(_, governing)| governing.to == id) {
        let Some(Governs::Slower { divisor, antialiasing }) = document.module(governing.from).and_then(|s| s.governs())
        else {
            continue;
        };
        found = Some(match found {
            Some((most, _)) if divisor > most => (divisor, antialiasing),
            Some((most, already)) if divisor == most => (most, already.max(antialiasing)),
            Some(kept) => kept,
            None => (divisor, antialiasing),
        });
    }
    found.filter(|&(divisor, _)| divisor >= LEAST_DIVISOR)
}

/// A module undersampled: what [`spec_to_build`](crate::spec_to_build) gives the planner to
/// build in its place. It says of itself only what building a body asks.
#[derive(Debug)]
pub struct Slowed {
    inner: Arc<dyn ModuleSpec>,
    shape: Shape,
}

impl Slowed {
    pub fn new(inner: Arc<dyn ModuleSpec>, shape: Shape) -> Self {
        Self { inner, shape }
    }

    /// The config the module is built with: the host's rate over the divisor.
    fn config(&self, config: &EngineConfig) -> EngineConfig {
        EngineConfig { sample_rate: config.sample_rate / self.shape.divisor as f64, ..*config }
    }

    /// The channels of each input and output of a body of the module, and one of one channel
    /// more of each, for the hidden ports a minimixer in use may add after them.
    fn channels(&self) -> (Vec<usize>, Vec<usize>) {
        let ports = half_ports(&*self.inner, Half::Voice);
        let ins = ports.inputs.iter().map(|input| input.signal.channels()).chain([1]).collect();
        let outs = ports.outputs.iter().map(|output| output.signal.channels()).chain([1]).collect();
        (ins, outs)
    }
}

impl ModuleSpec for Slowed {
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

    // Neither pure nor ticking, whatever the module is: what it gives at a sample is what it
    // made at the last sample it ran at.

    fn latency(&self, config: &EngineConfig) -> usize {
        self.inner.latency(&self.config(config)) * self.shape.divisor
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let (ins, outs) = self.channels();
        let channels = ins.iter().sum::<usize>() + outs.iter().sum::<usize>();
        self.inner.memory(&self.config(config), voices)
            + size_of::<Run>()
            + channels * voices * (size_of::<Buffer>() + size_of::<Lowpass>() + size_of::<f32>())
            + (ins.len() + outs.len()) * (2 * size_of::<usize>() + 2)
    }

    fn build(&self, config: &EngineConfig, voices: Numbering) -> Box<dyn Module> {
        let (ins, outs) = self.channels();
        let count = voices.count;
        let flags = |own: &[bool], ports: usize| -> Box<[bool]> {
            (0..ports).map(|port| own.get(port).copied().unwrap_or(false)).collect()
        };
        let (in_buffers, out_buffers) = (ins.iter().sum::<usize>() * count, outs.iter().sum::<usize>() * count);
        Box::new(Run {
            inner: self.inner.build(&self.config(config), voices),
            divisor: self.shape.divisor as u64,
            voices: count,
            coefficients: Coefficients::below(self.shape.antialiasing, self.shape.divisor),
            filtered_in: flags(&self.shape.filtered_inputs, ins.len()),
            filtered_out: flags(&self.shape.filtered_outputs, outs.len()),
            in_firsts: Layout::firsts(ins.iter().copied(), count).into_boxed_slice(),
            out_firsts: Layout::firsts(outs.iter().copied(), count).into_boxed_slice(),
            in_buffers: vec![[0.0; CHUNK]; in_buffers].into_boxed_slice(),
            out_buffers: vec![[0.0; CHUNK]; out_buffers].into_boxed_slice(),
            in_filters: vec![Lowpass::default(); in_buffers].into_boxed_slice(),
            out_filters: vec![Lowpass::default(); out_buffers].into_boxed_slice(),
            held: vec![0.0; out_buffers].into_boxed_slice(),
            heard: vec![true; outs.len()].into_boxed_slice(),
            ins: ins.into_boxed_slice(),
            outs: outs.into_boxed_slice(),
        })
    }
}

/// The most state variable sections a low pass has: the brickwall's 8, of order 16.
const MOST_SECTIONS: usize = 8;

/// The low pass's coefficients: Zavalishin's trapezoidal state variable sections in a row, each a
/// pair of poles of the analog filter, its frequency warped as the bilinear transform warps it
/// (`g = w0 tan(pi cutoff / rate)`), and a gain. [`Antialiasing`] says which filter:
///
/// * gentle, a Butterworth of order 8 at 0.7 of half the lower rate: half the lower rate, 1.43
///   times the cutoff, is 25 dB down, and what would fold back onto the cutoff, 1.86 times it,
///   43 dB;
/// * steep, a Chebyshev (type I) of order 12 with 0.1 dB of ripple at 0.8: 50 dB and 78 dB;
/// * brickwall, a Chebyshev of order 16 with 0.5 dB of ripple at 0.9: 50 dB and 76 dB.
///
/// A Chebyshev of even order rests its ripple below 1, so its gain at nothing is
/// `1 / sqrt(1 + eps^2)`, the sections' own being 1.
#[derive(Clone, Copy, Debug)]
struct Coefficients {
    /// For each section: a1, a2, a3.
    sections: [[f32; 3]; MOST_SECTIONS],
    count: usize,
    gain: f32,
}

impl Coefficients {
    /// For a rate of the host's over `divisor`.
    fn below(antialiasing: Antialiasing, divisor: usize) -> Self {
        use std::f64::consts::PI;
        // The order, the ripple in dB (none for a Butterworth), and the cutoff over half the
        // lower rate.
        let (order, ripple, cutoff) = match antialiasing {
            Antialiasing::Off | Antialiasing::Gentle => (8usize, 0.0f64, 0.7f64),
            Antialiasing::Steep => (12, 0.1, 0.8),
            Antialiasing::Brickwall => (16, 0.5, 0.9),
        };
        let warped = (PI * cutoff * 0.5 / divisor as f64).tan();
        let eps = (10f64.powf(ripple / 10.0) - 1.0).sqrt();
        let a = if ripple > 0.0 { (1.0 / eps).asinh() / order as f64 } else { 0.0 };
        let mut sections = [[0.0f32; 3]; MOST_SECTIONS];
        for (k, section) in sections.iter_mut().enumerate().take(order / 2) {
            let theta = (2 * k + 1) as f64 * PI / (2 * order) as f64;
            // The pole pair's frequency and 1 / Q: a Butterworth's are on the circle.
            let (w0, damping) = if ripple > 0.0 {
                let (real, imaginary) = (a.sinh() * theta.sin(), a.cosh() * theta.cos());
                let w0 = real.hypot(imaginary);
                (w0, 2.0 * real / w0)
            } else {
                (1.0, 2.0 * theta.sin())
            };
            let g = w0 * warped;
            let a1 = 1.0 / (1.0 + g * (g + damping));
            let a2 = g * a1;
            *section = [a1 as f32, a2 as f32, (g * a2) as f32];
        }
        Self { sections, count: order / 2, gain: (1.0 / (1.0 + eps * eps).sqrt()) as f32 }
    }
}

/// One channel's low pass.
#[derive(Clone, Copy, Debug, Default)]
struct Lowpass {
    state: [[f32; 2]; MOST_SECTIONS],
}

impl Lowpass {
    #[inline]
    fn run(&mut self, coefficients: &Coefficients, mut x: f32) -> f32 {
        let sections = &coefficients.sections[..coefficients.count];
        for (state, &[a1, a2, a3]) in self.state.iter_mut().zip(sections) {
            let v3 = x - state[1];
            let v1 = a1 * state[0] + a2 * v3;
            let v2 = state[1] + a2 * state[0] + a3 * v3;
            state[0] = 2.0 * v1 - state[0];
            state[1] = 2.0 * v2 - state[1];
            x = v2;
        }
        x * coefficients.gain
    }
}

/// A module undersampled, as it is run.
struct Run {
    inner: Box<dyn Module>,
    divisor: u64,
    voices: usize,
    coefficients: Coefficients,
    /// For each port a body may have, whether it is low-passed.
    filtered_in: Box<[bool]>,
    filtered_out: Box<[bool]>,
    /// The channels of each port a body may have, and where its buffers are among the run's own.
    ins: Box<[usize]>,
    outs: Box<[usize]>,
    in_firsts: Box<[usize]>,
    out_firsts: Box<[usize]>,
    /// What the module hears and gives, at its own rate.
    in_buffers: Box<[Buffer]>,
    out_buffers: Box<[Buffer]>,
    in_filters: Box<[Lowpass]>,
    out_filters: Box<[Lowpass]>,
    /// For each buffer of the module's outputs, the sample it last gave.
    held: Box<[f32]>,
    heard: Box<[bool]>,
}

impl Run {
    fn forget_voice(&mut self, voice: usize) {
        let count = self.voices;
        for (port, &channels) in self.ins.iter().enumerate() {
            for channel in 0..channels {
                self.in_filters[self.in_firsts[port] + channel * count + voice] = Lowpass::default();
            }
        }
        for (port, &channels) in self.outs.iter().enumerate() {
            for channel in 0..channels {
                let buffer = self.out_firsts[port] + channel * count + voice;
                self.out_filters[buffer] = Lowpass::default();
                self.held[buffer] = 0.0;
            }
        }
    }
}

impl Module for Run {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let (in_ports, out_ports) = (inputs.ports().min(self.ins.len()), outputs.ports().min(self.outs.len()));
        let (transport, now) = voices.transport();
        let (divisor, count) = (self.divisor, self.voices);
        // The samples of the span the module runs at: those of the stream that divide.
        let runs = |k: usize| (now + k as u64).is_multiple_of(divisor);
        let first = (0..span).find(|&k| runs(k));
        let ran = (0..span).filter(|&k| runs(k)).count();
        for &voice in voices.sounding() {
            for port in 0..in_ports {
                for channel in 0..self.ins[port] {
                    let buffer = self.in_firsts[port] + channel * count + voice;
                    let heard = inputs.channel(port, channel, voice);
                    let (into, mut at) = (&mut self.in_buffers[buffer], 0);
                    if self.filtered_in[port] {
                        let filter = &mut self.in_filters[buffer];
                        for (k, &sample) in heard.iter().enumerate() {
                            let passed = filter.run(&self.coefficients, sample);
                            if runs(k) {
                                into[at] = passed;
                                at += 1;
                            }
                        }
                    } else {
                        for (k, &sample) in heard.iter().enumerate() {
                            if runs(k) {
                                into[at] = sample;
                                at += 1;
                            }
                        }
                    }
                }
            }
        }
        for (port, heard) in self.heard.iter_mut().enumerate().take(out_ports) {
            *heard = outputs.heard(port);
        }
        if let Some(first) = first {
            // Told the sample of its own stream it begins at, and the host's song in its samples.
            let mut slow = *transport;
            slow.at /= divisor;
            // The host's input is at the host's rate, and is not heard within.
            let within = voices
                .with_transport(slow, (now + first as u64) / divisor)
                .with_host_input(crate::module::HostInput::NONE);
            self.inner.process(
                &within,
                Inputs::new(&self.in_buffers, Layout::new(&self.in_firsts[..in_ports], count), 0, ran),
                Outputs::new(&mut self.out_buffers, Layout::new(&self.out_firsts[..out_ports], count), 0, ran)
                    .hearing(&self.heard[..out_ports]),
            );
        }
        for &voice in voices.sounding() {
            let mut out = outputs.voice(voice);
            for port in 0..out_ports {
                if !self.heard[port] {
                    continue;
                }
                for channel in 0..self.outs[port] {
                    let buffer = self.out_firsts[port] + channel * count + voice;
                    let made = &self.out_buffers[buffer];
                    let (held, mut at) = (&mut self.held[buffer], 0);
                    let filter = &mut self.out_filters[buffer];
                    let filtered = self.filtered_out[port];
                    for (k, sample) in out.channel(port, channel).iter_mut().enumerate() {
                        if runs(k) {
                            *held = made[at];
                            at += 1;
                        }
                        *sample = if filtered { filter.run(&self.coefficients, *held) } else { *held };
                    }
                }
            }
        }
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.inner.note_on(voice, first);
    }

    fn note_on_at(&mut self, voice: usize, first: bool, now: u64, time_seed: u64) {
        self.inner.note_on_at(voice, first, now / self.divisor, time_seed);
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
}
