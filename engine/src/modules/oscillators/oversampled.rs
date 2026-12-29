//! An oscillator run at 2, 4, or 8 times the rate it is built under, for one whose own setting
//! asks (the wavetable oscillator's "oversampling"): the module within is built at the higher
//! rate, given its inputs at that rate, and its sound brought back down by the halfbands of
//! calmsynth_dsp::oversample. It is to one module what a zone is to a flow (engine/src/zones.rs,
//! docs/engine/flows.md, section 9), but for how its inputs are raised, each as its port says
//! ([`Raised`]):
//!
//! * **Held,** each value for the faster samples it spans, as a zone holds anything but sound: a
//!   pitch, a frame, an amount.
//! * **By the halfbands,** for an input that is heard as sound and whose sidebands the
//!   oversampling is for: a phase, a copy FM. A modulator held would be a staircase, whose images
//!   about the host's rate make sidebands of their own; raised, it has none above the host's half
//!   rate, and the sidebands it makes have the whole of the higher rate to fall in before they
//!   fold. It arrives late by the halfbands' few samples, as sound into a zone does. A phase that
//!   wraps, another oscillator's phase output, is raised across its wrap as any step is, so for a
//!   few of the faster samples it passes back through the cycle: a phase is given to an
//!   oversampled oscillator as what moves it, not as the whole of where it is.
//! * **Along a line** from the last of the host's samples to this one, for a sync: the wrapped
//!   module finds where it rises through 0 between two samples by a line, so along a line the
//!   rise falls at the same moment at any factor, and the reset a sample of the higher rate
//!   after it.
//!
//! An input at rest costs nothing more than holding it: a raiser that rests at a value gives it
//! to the bit (`Raiser::resting_at`), so it is not run while it hears that value, with the same
//! bits whatever the spans. A voice's raisers begin resting at the first values it hears, so a
//! phase offset of a quarter does not ring its way there from nothing at a note's start.
//!
//! Its outputs come back each as its port says ([`Lowered`]): sound by the halfbands, late by
//! their few samples, which, as for every module that oversamples itself, is not declared; and
//! anything else as the first of the faster samples of each of the host's, which is the sample
//! the module would have given there at the host's rate, so a phase output is where it was.
//!
//! Tested in testing/tests/wavetable.rs, by the wavetable oscillator's oversampling.

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};

use crate::module::{Buffer, CHUNK, Inputs, Layout, Module, Note, Outputs, Report, Voices};

/// How an input reaches the higher rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Raised {
    /// Each value for the faster samples it spans.
    Held,
    /// By the halfbands, as sound.
    Halfbands,
    /// Along a line from the last of the host's samples to this one, reaching it at the last of
    /// the faster.
    Line,
}

/// How an output comes back to the lower rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Lowered {
    /// The first of the faster samples of each.
    First,
    /// By the halfbands, as sound.
    Halfbands,
}

/// One port of the module within: how many channels it has, how many of them are worked, and how.
/// Of an input, the channels past those worked hear nothing; of an output, channel c past them
/// repeats channel c mod those worked, as a wavetable oscillator's copies repeat past its count.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Port<How> {
    pub channels: usize,
    pub worked: usize,
    pub how: How,
}

impl<How> Port<How> {
    pub(crate) fn all(channels: usize, how: How) -> Self {
        Self { channels, worked: channels, how }
    }
}

/// How many halfband chains, or lines, a set of ports keeps a voice: one for each worked channel
/// of each port that goes `how`.
fn kept<How: PartialEq + Copy>(ports: &[Port<How>], how: How) -> usize {
    ports.iter().filter(|port| port.how == how).map(|port| port.worked).sum()
}

/// For each port, where its first state of the kind `how` is among a voice's, in channels.
fn places<How: PartialEq + Copy>(ports: &[Port<How>], how: How) -> Box<[usize]> {
    let mut next = 0;
    let places = ports.iter().map(|port| {
        let place = next;
        if port.how == how {
            next += port.worked;
        }
        place
    });
    places.collect()
}

/// Whether a raiser can rest at `value` and give it to the bit: finite, and not -0.
fn restful(value: f32) -> bool {
    value.is_finite() && value.to_bits() != (-0.0f32).to_bits()
}

pub(crate) struct Oversampled {
    inner: Box<dyn Module>,
    factor: Factor,
    ins: Box<[Port<Raised>]>,
    outs: Box<[Port<Lowered>]>,
    /// Where the module within finds its ports' buffers among its own.
    in_firsts: Box<[usize]>,
    out_firsts: Box<[usize]>,
    voices: usize,
    inner_in: Box<[Buffer]>,
    inner_out: Box<[Buffer]>,
    heard: Box<[bool]>,
    /// For each input, where its raisers, and its lines, begin among a voice's; for each output,
    /// its lowerers.
    raiser_places: Box<[usize]>,
    line_places: Box<[usize]>,
    lowerer_places: Box<[usize]>,
    /// A voice's halfbands and lines, voice by voice: a raiser and the value it rests at, if it
    /// rests; the last of the host's samples a line heard; a lowerer.
    raisers: Box<[Raiser]>,
    resting: Box<[Option<f32>]>,
    lines: Box<[f32]>,
    lowerers: Box<[Lowerer]>,
    /// Whether each voice has played since it began or was let go.
    begun: Box<[bool]>,
}

impl Oversampled {
    /// How many bytes [`Oversampled::wrap`] allocates, beyond what the module it wraps does.
    pub(crate) fn memory(ins: &[Port<Raised>], outs: &[Port<Lowered>], voices: usize) -> usize {
        let channels_in: usize = ins.iter().map(|port| port.channels).sum();
        let channels_out: usize = outs.iter().map(|port| port.channels).sum();
        size_of::<Self>()
            + ins.len() * size_of::<Port<Raised>>()
            + outs.len() * size_of::<Port<Lowered>>()
            + (ins.len() * 3 + outs.len() * 2) * size_of::<usize>()
            + (channels_in + channels_out) * voices * size_of::<Buffer>()
            + outs.len() * size_of::<bool>()
            + kept(ins, Raised::Halfbands) * voices * (size_of::<Raiser>() + size_of::<Option<f32>>())
            + kept(ins, Raised::Line) * voices * size_of::<f32>()
            + kept(outs, Lowered::Halfbands) * voices * size_of::<Lowerer>()
            + voices * size_of::<bool>()
    }

    /// `inner`, built at `factor` times the rate, with `voices` voices, its ports as given: in
    /// boxes, which it keeps, as a module's build may make nothing it then lets go.
    pub(crate) fn wrap(
        inner: Box<dyn Module>,
        factor: Factor,
        ins: Box<[Port<Raised>]>,
        outs: Box<[Port<Lowered>]>,
        voices: usize,
    ) -> Box<dyn Module> {
        let channels_in: usize = ins.iter().map(|port| port.channels).sum();
        let channels_out: usize = outs.iter().map(|port| port.channels).sum();
        let (ins_kept, outs_kept) = (&ins[..], &outs[..]);
        Box::new(Self {
            inner,
            factor,
            in_firsts: Layout::firsts(ins.iter().map(|port| port.channels), voices).into_boxed_slice(),
            out_firsts: Layout::firsts(outs.iter().map(|port| port.channels), voices).into_boxed_slice(),
            voices,
            inner_in: vec![[0.0; CHUNK]; channels_in * voices].into_boxed_slice(),
            inner_out: vec![[0.0; CHUNK]; channels_out * voices].into_boxed_slice(),
            heard: vec![true; outs.len()].into_boxed_slice(),
            raiser_places: places(ins_kept, Raised::Halfbands),
            line_places: places(ins_kept, Raised::Line),
            lowerer_places: places(outs_kept, Lowered::Halfbands),
            raisers: vec![Raiser::default(); kept(ins_kept, Raised::Halfbands) * voices].into_boxed_slice(),
            resting: vec![Some(0.0); kept(ins_kept, Raised::Halfbands) * voices].into_boxed_slice(),
            lines: vec![0.0; kept(ins_kept, Raised::Line) * voices].into_boxed_slice(),
            lowerers: vec![Lowerer::default(); kept(outs_kept, Lowered::Halfbands) * voices].into_boxed_slice(),
            begun: vec![false; voices].into_boxed_slice(),
            ins,
            outs,
        })
    }

    /// A voice's halfbands and lines forgotten, to begin again at what it next hears.
    fn forget_voice(&mut self, voice: usize) {
        let voices = self.voices;
        fn own<T>(all: &mut [T], voice: usize, voices: usize) -> &mut [T] {
            let each = all.len() / voices.max(1);
            &mut all[voice * each..(voice + 1) * each]
        }
        own(&mut self.lines, voice, voices).fill(0.0);
        own(&mut self.lowerers, voice, voices).fill(Lowerer::default());
        own(&mut self.raisers, voice, voices).fill(Raiser::default());
        own(&mut self.resting, voice, voices).fill(Some(0.0));
        self.begun[voice] = false;
    }
}

impl Module for Oversampled {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let (factor, times, span) = (self.factor, self.factor.times(), inputs.span());
        let piece = CHUNK / times;
        // A voice's states of a kind are side by side: so many raisers, lines, and lowerers each.
        let all = self.voices.max(1);
        let per = |count: usize| count / all;
        let (raisers_each, lines_each, lowerers_each) =
            (per(self.raisers.len()), per(self.lines.len()), per(self.lowerers.len()));
        for (port, heard) in self.heard.iter_mut().enumerate() {
            *heard = outputs.heard(port);
        }
        let mut high = [0.0f32; 8];
        let mut start = 0;
        while start < span {
            let taken = piece.min(span - start);
            let length = taken * times;
            for &voice in voices.sounding() {
                let begins = !std::mem::replace(&mut self.begun[voice], true);
                for (port, shape) in self.ins.iter().enumerate() {
                    for channel in 0..shape.worked {
                        let from = &inputs.channel(port, channel, voice)[start..start + taken];
                        let into = &mut self.inner_in[self.in_firsts[port] + channel * self.voices + voice];
                        match shape.how {
                            Raised::Held => {
                                for (k, &x) in from.iter().enumerate() {
                                    into[k * times..(k + 1) * times].fill(x);
                                }
                            }
                            Raised::Line => {
                                let was = &mut self.lines[voice * lines_each + self.line_places[port] + channel];
                                if begins {
                                    *was = from[0];
                                }
                                for (k, &x) in from.iter().enumerate() {
                                    let faster = &mut into[k * times..(k + 1) * times];
                                    if was.to_bits() == x.to_bits() {
                                        faster.fill(x);
                                    } else {
                                        for (j, sample) in faster.iter_mut().enumerate() {
                                            *sample = *was + (x - *was) * ((j + 1) as f32 / times as f32);
                                        }
                                        faster[times - 1] = x;
                                    }
                                    *was = x;
                                }
                            }
                            Raised::Halfbands => {
                                let state = voice * raisers_each + self.raiser_places[port] + channel;
                                let (raiser, resting) = (&mut self.raisers[state], &mut self.resting[state]);
                                if begins && restful(from[0]) {
                                    *raiser = Raiser::resting_at(from[0]);
                                    *resting = Some(from[0]);
                                }
                                for (k, &x) in from.iter().enumerate() {
                                    let faster = &mut into[k * times..(k + 1) * times];
                                    if resting.is_some_and(|rest| rest.to_bits() == x.to_bits()) {
                                        faster.fill(x);
                                    } else {
                                        raiser.raise(factor, x, &mut high);
                                        faster.copy_from_slice(&high[..times]);
                                        *resting = None;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            self.inner.process(
                voices,
                Inputs::new(&self.inner_in, Layout::new(&self.in_firsts, self.voices), 0, length),
                Outputs::new(&mut self.inner_out, Layout::new(&self.out_firsts, self.voices), 0, length)
                    .hearing(&self.heard),
            );
            for &voice in voices.sounding() {
                let mut out = outputs.voice(voice);
                for (port, shape) in self.outs.iter().enumerate() {
                    if !self.heard[port] {
                        continue;
                    }
                    for channel in 0..shape.worked {
                        let made = &self.inner_out[self.out_firsts[port] + channel * self.voices + voice][..length];
                        let into = &mut out.channel(port, channel)[start..start + taken];
                        match shape.how {
                            Lowered::First => {
                                for (k, sample) in into.iter_mut().enumerate() {
                                    *sample = made[k * times];
                                }
                            }
                            Lowered::Halfbands => {
                                let lowerer =
                                    &mut self.lowerers[voice * lowerers_each + self.lowerer_places[port] + channel];
                                for (k, sample) in into.iter_mut().enumerate() {
                                    high[..times].copy_from_slice(&made[k * times..(k + 1) * times]);
                                    *sample = lowerer.lower(factor, &mut high);
                                }
                            }
                        }
                    }
                    for channel in shape.worked..shape.channels {
                        let [from, into] = out.channels([(port, channel % shape.worked), (port, channel)]);
                        into[start..start + taken].copy_from_slice(&from[start..start + taken]);
                    }
                }
            }
            start += taken;
        }
    }

    fn tick_lanes(
        &mut self,
        _: &[usize],
        _: &[Note],
        _: &[[f32; crate::module::LANES]],
        outputs: &mut [[f32; crate::module::LANES]],
    ) {
        // An oversampled module does not tick: a cycle holding one takes the general step.
        outputs.iter_mut().for_each(|output| output.fill(0.0));
    }

    fn note_on(&mut self, voice: usize, first: bool) {
        self.inner.note_on(voice, first);
    }

    /// The note's sample is told as the host counts it, so that what is drawn from it, a
    /// wavetable oscillator's random phases by time, is the same at any factor.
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
}
