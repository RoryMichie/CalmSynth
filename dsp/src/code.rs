//! Code as a program the audio thread can run: the code module's, of several inputs, several
//! outputs, and state kept from sample to sample, where the function's program
//! ([`crate::program`]) has one input and one memory. It is the same flat list of operations,
//! with no jumps and no stack, each giving one number for each sample in a register of its own
//! and reading only those before it; the language that makes one is calmsynth-wavetables'
//! code.rs.
//!
//! What it reads besides numbers:
//!
//! * an input at this sample, and an input so many samples back, from a history of its own;
//! * a state so many samples back, 1 being what it was at the end of the sample before;
//! * either at a place that moves, so many samples back as a register says, between whole
//!   samples by an [`Interpolation`]: a delay line;
//! * the sample rate;
//! * a window of the last so many values given it, a register's each sample, and what it
//!   measures of them: their mean or RMS, by sums kept in 64 bits, or their least or greatest,
//!   by a queue of the samples that may yet be, so that each costs a step or so a sample
//!   however long the window;
//! * an array's place, whole and wrapping round its length, as a register says; and an
//!   operation writes one, its register the value written. Arrays are read and written a sample
//!   at a time, in the order the operations come, so a write is heard by every read after it.
//!
//! A state is written at the end of each sample from one register, and keeps as many samples
//! of what it was as its history says, at least 1. An output is a state given out: what it was
//! written at each sample. A value written that is not a finite number is kept and given as 0,
//! as the function's is, so that one bad sample does not stay in a feedback for good.
//!
//! An input's past is known for a whole span before it is run, so what reads it is run a span
//! at a time with everything else that hears no state; what hears a state, by itself or by
//! what it reads, is run a sample at a time, each sample through all of it, after the rest
//! (`Code::hears_state_from`). Numbers are single precision and the functions libm's, as in
//! the function's program. Nothing here allocates once a [`Memory`] is made: the registers are
//! the caller's, and the memory is made with the module.

use crate::program::{One, SPAN, Two, one, two};

/// How a delay line is read between whole samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpolation {
    /// The whole sample at or before the place: steps, and the zipper of a moving delay.
    None,
    /// A straight line between the two samples either side.
    Linear,
    /// A cubic through the four samples about the place, Catmull-Rom's: smoother, and less
    /// dull than a straight line at high frequencies.
    Cubic,
}

impl Interpolation {
    /// The value `t` of the way from the sample `back` whole samples ago towards the one after
    /// it, `at(k)` giving the sample k back.
    #[inline(always)]
    fn read(self, back: usize, t: f32, at: impl Fn(usize) -> f32) -> f32 {
        match self {
            Self::None => at(back),
            // Towards the newer sample: back - 1.
            Self::Linear => {
                let (a, b) = (at(back), at(back.saturating_sub(1)));
                a + (b - a) * t
            }
            Self::Cubic => {
                let (p0, p1, p2, p3) = (at(back + 1), at(back), at(back.saturating_sub(1)), at(back.saturating_sub(2)));
                let c1 = 0.5 * (p2 - p0);
                let c2 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
                let c3 = 0.5 * (p3 - p0) + 1.5 * (p1 - p2);
                ((c3 * t + c2) * t + c1) * t + p1
            }
        }
    }

    /// The whole samples back and the share of the way to the newer one, of a place `back`
    /// samples back held within `least` to `most`.
    #[inline(always)]
    fn place(back: f32, least: usize, most: usize) -> (usize, f32) {
        let back = if back.is_finite() { back.clamp(least as f32, most as f32) } else { least as f32 };
        let whole = libm::ceilf(back);
        // `whole` samples back, and towards the newer by what it is over the place.
        (whole as usize, whole - back)
    }
}

/// One operation of code. The numbers are registers, the places of earlier operations, or
/// inputs and states by their numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Number(f32),
    /// An input at this sample.
    Input(u16),
    /// An input so many samples back, 1 or more, within its history.
    InputPast(u16, u32),
    /// A state so many samples back, 1 or more, within its history.
    Past(u16, u32),
    /// An input as many samples back as the register says, held within its history: 0 is now.
    InputPastAt(u16, u16, Interpolation),
    /// A state as many samples back as the register says, held within 1 and its history.
    PastAt(u16, u16, Interpolation),
    /// An array's place as the register says, wrapping round its length.
    ArrayRead(u16, u16),
    /// An array read between its places, as the register says, wrapping round its length.
    ArrayReadAt(u16, u16, Interpolation),
    /// A number drawn afresh from -1 to 1, the next of the memory's sequence.
    Rand,
    /// The register's value added to a window of the last so many samples, and what the window
    /// measures of them given.
    Window(u16, u16),
    /// The second register's value written to an array's place as the first says.
    ArrayWrite(u16, u16, u16),
    /// The sample rate, in hertz.
    Rate,
    One(One, u16),
    Two(Two, u16, u16),
    /// The second where the first is not 0, and the third where it is.
    Choose(u16, u16, u16),
}

/// What a window measures of the last so many values given it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Statistic {
    Mean,
    Rms,
    Minimum,
    Maximum,
}

/// A window: how many values it measures, and what of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub length: u32,
    pub statistic: Statistic,
}

/// Where one window is: its values a ring from `start`, and for its least or greatest, a queue
/// of the samples that may yet be, each less (or greater) than the one before, kept in a ring
/// of their own from the same `start`, from `head` to `tail` (counted, and wrapped as read).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Kept {
    start: usize,
    len: usize,
    /// How many values it has been given.
    given: u64,
    /// The values' sum and the sum of their squares, of those in the window.
    sum: f64,
    squares: f64,
    head: u64,
    tail: u64,
}

/// A state: how many samples of itself it keeps, and the register it is written from at the
/// end of every sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub history: u32,
    pub from: u16,
}

/// Code, checked and in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    ops: Box<[Op]>,
    /// The first operation that hears a state, or the count where none does.
    hears_from: usize,
    /// Each input's history, 0 for none.
    inputs: Box<[u32]>,
    states: Box<[State]>,
    /// The state each output gives.
    outputs: Box<[u16]>,
    /// The register of each value watched, read after a span is run ([`Code::watched`]).
    watches: Box<[u16]>,
    /// Each array's values as it begins, and when it is forgotten.
    arrays: Box<[Box<[f32]>]>,
    windows: Box<[Window]>,
}

/// Where an array of `len` is read or written at `place`: its whole part, wrapping round, and
/// the first where it is not a number.
#[inline(always)]
fn array_place(place: f32, len: usize) -> usize {
    if !place.is_finite() || len == 0 {
        return 0;
    }
    (libm::floorf(place) as i64).rem_euclid(len as i64) as usize
}

/// An array read between its places, wrapping round: `place`'s whole part and the share of
/// the way to the next, by `interpolation`; the first place where it is not a number.
#[inline(always)]
fn array_between(values: &[f32], place: f32, interpolation: Interpolation) -> f32 {
    let len = values.len() as i64;
    if !place.is_finite() {
        return values[0];
    }
    let whole = libm::floorf(place);
    let t = place - whole;
    let whole = whole as i64;
    let at = |k: i64| values[(whole + k).rem_euclid(len) as usize];
    match interpolation {
        Interpolation::None => at(0),
        Interpolation::Linear => {
            let (a, b) = (at(0), at(1));
            a + (b - a) * t
        }
        Interpolation::Cubic => {
            let (p0, p1, p2, p3) = (at(-1), at(0), at(1), at(2));
            let c1 = 0.5 * (p2 - p0);
            let c2 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
            let c3 = 0.5 * (p3 - p0) + 1.5 * (p1 - p2);
            ((c3 * t + c2) * t + c1) * t + p1
        }
    }
}

/// Each of several values' last so many samples, newest last, in one piece of room.
#[derive(Clone, Debug, PartialEq)]
struct Rings {
    values: Box<[f32]>,
    start: Box<[usize]>,
    len: Box<[usize]>,
    /// Where each one's newest is.
    at: Box<[usize]>,
}

impl Rings {
    fn new(lens: impl Iterator<Item = usize>) -> Self {
        let len: Box<[usize]> = lens.collect();
        let mut start = Vec::with_capacity(len.len());
        let mut total = 0;
        for &l in len.iter() {
            start.push(total);
            total += l;
        }
        Self { values: vec![0.0; total].into(), start: start.into(), at: vec![0; len.len()].into(), len }
    }

    /// The value `back` samples ago, 1 being the newest, within its length.
    #[inline(always)]
    fn back(&self, which: usize, back: usize) -> f32 {
        let len = self.len[which];
        let at = self.at[which] + len - (back - 1);
        self.values[self.start[which] + if at >= len { at - len } else { at }]
    }

    #[inline(always)]
    fn push(&mut self, which: usize, value: f32) {
        let len = self.len[which];
        if len > 0 {
            self.at[which] = (self.at[which] + 1) % len;
            self.values[self.start[which] + self.at[which]] = value;
        }
    }

    fn forget(&mut self) {
        self.values.fill(0.0);
        self.at.fill(0);
    }
}

/// What code remembers between spans: its inputs' histories and its states'. Made with the
/// module, for the code it is made for; all of it 0 at first and when forgotten.
#[derive(Clone, Debug, PartialEq)]
pub struct Memory {
    inputs: Rings,
    states: Rings,
    /// Every array's values, one after another, and where each begins.
    arrays: Box<[f32]>,
    starts: Box<[usize]>,
    /// Where the sequence `rand` draws from is, and where it begins again when forgotten.
    drawn: u64,
    seed: u64,
    /// Every window's values, and its queue's samples, one window after another.
    window_values: Box<[f32]>,
    queues: Box<[u64]>,
    kept: Box<[Kept]>,
}

impl Kept {
    /// `value` given to a window of `statistic`, and what the window then measures.
    #[inline(always)]
    fn give(&mut self, statistic: Statistic, value: f32, values: &mut [f32], queue: &mut [u64]) -> f32 {
        let value = if value.is_finite() { value } else { 0.0 };
        let (len, at) = (self.len as u64, self.given);
        let place = |sample: u64| (sample % len) as usize;
        let old = if at >= len { values[place(at)] } else { 0.0 };
        values[place(at)] = value;
        self.given += 1;
        match statistic {
            Statistic::Mean | Statistic::Rms => {
                let (value, old) = (f64::from(value), f64::from(old));
                self.sum += value - old;
                self.squares += value * value - old * old;
                let count = self.given.min(len) as f64;
                if statistic == Statistic::Mean {
                    (self.sum / count) as f32
                } else {
                    (self.squares.max(0.0) / count).sqrt() as f32
                }
            }
            Statistic::Minimum | Statistic::Maximum => {
                // Samples gone from the window leave the queue's front, first, as the newest has
                // taken the oldest's place; then those that can no longer be the least (greatest)
                // its back.
                while self.tail > self.head && queue[place(self.head)] + len <= at {
                    self.head += 1;
                }
                let beaten = |held: f32| if statistic == Statistic::Minimum { held >= value } else { held <= value };
                while self.tail > self.head && beaten(values[place(queue[place(self.tail - 1)])]) {
                    self.tail -= 1;
                }
                queue[place(self.tail)] = at;
                self.tail += 1;
                values[place(queue[place(self.head)])]
            }
        }
    }

    fn forget(&mut self) {
        *self = Self { start: self.start, len: self.len, given: 0, sum: 0.0, squares: 0.0, head: 0, tail: 0 };
    }
}

/// The next of a sequence of numbers, SplitMix64's.
#[inline(always)]
fn split_mix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Memory {
    pub fn new(code: &Code) -> Self {
        let mut starts = Vec::with_capacity(code.arrays.len());
        let mut total = 0;
        for array in code.arrays.iter() {
            starts.push(total);
            total += array.len();
        }
        let mut kept = Vec::with_capacity(code.windows.len());
        let mut windows = 0;
        for window in code.windows.iter() {
            let len = window.length as usize;
            kept.push(Kept { start: windows, len, given: 0, sum: 0.0, squares: 0.0, head: 0, tail: 0 });
            windows += len;
        }
        let mut memory = Self {
            inputs: Rings::new(code.inputs.iter().map(|&h| h as usize)),
            states: Rings::new(code.states.iter().map(|s| s.history as usize)),
            arrays: vec![0.0; total].into(),
            starts: starts.into(),
            drawn: 0,
            seed: 0,
            window_values: vec![0.0; windows].into(),
            queues: vec![0; windows].into(),
            kept: kept.into(),
        };
        memory.begin_arrays(code);
        memory
    }

    /// The same, `rand`'s sequence begun from `seed`: each stream of its own a seed of its own.
    pub fn seeded(mut self, seed: u64) -> Self {
        self.seed = seed;
        self.drawn = seed;
        self
    }

    fn begin_arrays(&mut self, code: &Code) {
        for (array, &start) in code.arrays.iter().zip(self.starts.iter()) {
            self.arrays[start..start + array.len()].copy_from_slice(array);
        }
    }

    /// Forgets everything: every history and every state back to 0, and every array to its
    /// values as it began.
    pub fn forget(&mut self, code: &Code) {
        self.inputs.forget();
        self.states.forget();
        self.begin_arrays(code);
        self.drawn = self.seed;
        self.window_values.fill(0.0);
        self.queues.fill(0);
        self.kept.iter_mut().for_each(Kept::forget);
    }

    /// Makes this the same as `other`, made for the same code, without allocating.
    pub fn copy_from(&mut self, other: &Memory) {
        self.inputs.values.copy_from_slice(&other.inputs.values);
        self.inputs.at.copy_from_slice(&other.inputs.at);
        self.states.values.copy_from_slice(&other.states.values);
        self.states.at.copy_from_slice(&other.states.at);
        self.arrays.copy_from_slice(&other.arrays);
        self.drawn = other.drawn;
        self.window_values.copy_from_slice(&other.window_values);
        self.queues.copy_from_slice(&other.queues);
        self.kept.copy_from_slice(&other.kept);
    }

    /// An array's values as they stand.
    pub fn array(&self, code: &Code, array: usize) -> &[f32] {
        let start = self.starts[array];
        &self.arrays[start..start + code.arrays[array].len()]
    }

    /// An array's values, to be changed from outside the code, as a spectrum hands its code the
    /// window's bins.
    pub fn array_mut(&mut self, code: &Code, array: usize) -> &mut [f32] {
        let start = self.starts[array];
        &mut self.arrays[start..start + code.arrays[array].len()]
    }

    /// How many bytes it allocates when it is made for `code`.
    pub fn bytes(code: &Code) -> usize {
        let rings = |lens: &mut dyn Iterator<Item = usize>| {
            let lens: Vec<usize> = lens.collect();
            let values: usize = lens.iter().sum();
            // Its values, and where each begins, how long it is, and where its newest is.
            let index = if lens.is_empty() { 0 } else { 3 * lens.len() * size_of::<usize>() };
            values * size_of::<f32>() + index
        };
        let arrays: usize = code.arrays.iter().map(|array| array.len()).sum();
        let arrays = arrays * size_of::<f32>() + code.arrays.len() * size_of::<usize>();
        let windows: usize = code.windows.iter().map(|w| w.length as usize).sum();
        let windows = windows * (size_of::<f32>() + size_of::<u64>()) + code.windows.len() * size_of::<Kept>();
        rings(&mut code.inputs.iter().map(|&h| h as usize))
            + rings(&mut code.states.iter().map(|s| s.history as usize))
            + arrays
            + windows
    }

    /// What a state was at the end of the last sample run.
    pub fn state(&self, state: usize) -> f32 {
        self.states.back(state, 1)
    }
}

impl Code {
    /// Code of `ops`, with `inputs` giving each input's history, `states` each state, and
    /// `outputs` the state each output gives; or none where an operation reads one not before
    /// it, an input or a state there is not, or further back than its history, where one that
    /// hears no state comes after one that does, or where there are no operations or too many.
    pub fn new(ops: Vec<Op>, inputs: Vec<u32>, states: Vec<State>, outputs: Vec<u16>) -> Option<Self> {
        Self::with_arrays(ops, inputs, states, outputs, Vec::new())
    }

    /// As [`Code::new`], with arrays, each by its values as it begins, at least one long; none
    /// where an operation names one there is not.
    pub fn with_arrays(
        ops: Vec<Op>,
        inputs: Vec<u32>,
        states: Vec<State>,
        outputs: Vec<u16>,
        arrays: Vec<Vec<f32>>,
    ) -> Option<Self> {
        Self::with_windows(ops, inputs, states, outputs, arrays, Vec::new())
    }

    /// As [`Code::with_arrays`], with windows, each at least one long; none where an operation
    /// names one there is not.
    pub fn with_windows(
        ops: Vec<Op>,
        inputs: Vec<u32>,
        states: Vec<State>,
        outputs: Vec<u16>,
        arrays: Vec<Vec<f32>>,
        windows: Vec<Window>,
    ) -> Option<Self> {
        if ops.is_empty()
            || ops.len() > usize::from(u16::MAX)
            || arrays.iter().any(Vec::is_empty)
            || windows.iter().any(|w| w.length == 0)
        {
            return None;
        }
        let mut hears = vec![false; ops.len()];
        for (at, op) in ops.iter().enumerate() {
            let reads: &[u16] = match op {
                Op::Number(_) | Op::Rate => &[],
                Op::Input(input) => {
                    if usize::from(*input) >= inputs.len() {
                        return None;
                    }
                    &[]
                }
                Op::InputPast(input, back) => {
                    if *back == 0 || inputs.get(usize::from(*input)).is_none_or(|&h| *back > h) {
                        return None;
                    }
                    &[]
                }
                Op::Past(state, back) => {
                    if *back == 0 || states.get(usize::from(*state)).is_none_or(|s| *back > s.history) {
                        return None;
                    }
                    hears[at] = true;
                    &[]
                }
                Op::InputPastAt(input, back, _) => {
                    if usize::from(*input) >= inputs.len() {
                        return None;
                    }
                    std::slice::from_ref(back)
                }
                Op::PastAt(state, back, _) => {
                    if usize::from(*state) >= states.len() {
                        return None;
                    }
                    hears[at] = true;
                    std::slice::from_ref(back)
                }
                Op::ArrayRead(array, place) | Op::ArrayReadAt(array, place, _) => {
                    if usize::from(*array) >= arrays.len() {
                        return None;
                    }
                    hears[at] = true;
                    std::slice::from_ref(place)
                }
                Op::Rand => {
                    hears[at] = true;
                    &[]
                }
                Op::Window(window, value) => {
                    if usize::from(*window) >= windows.len() {
                        return None;
                    }
                    hears[at] = true;
                    std::slice::from_ref(value)
                }
                Op::ArrayWrite(array, place, value) => {
                    if usize::from(*array) >= arrays.len() {
                        return None;
                    }
                    hears[at] = true;
                    if usize::from(*place) >= at || usize::from(*value) >= at {
                        return None;
                    }
                    &[]
                }
                Op::One(_, a) => &[*a],
                Op::Two(_, a, b) => &[*a, *b],
                Op::Choose(a, b, c) => &[*a, *b, *c],
            };
            for &read in reads {
                if usize::from(read) >= at {
                    return None;
                }
                hears[at] |= hears[usize::from(read)];
            }
        }
        let hears_from = hears.iter().position(|&h| h).unwrap_or(ops.len());
        if hears[hears_from..].iter().any(|&h| !h) {
            return None;
        }
        if states.iter().any(|s| s.history == 0 || usize::from(s.from) >= ops.len())
            || outputs.iter().any(|&o| usize::from(o) >= states.len())
        {
            return None;
        }
        Some(Self {
            ops: ops.into(),
            hears_from,
            inputs: inputs.into(),
            states: states.into(),
            outputs: outputs.into(),
            watches: Box::new([]),
            arrays: arrays.into_iter().map(Vec::into_boxed_slice).collect(),
            windows: windows.into(),
        })
    }

    /// The same, with the registers whose values are watched, an inspector's; none where one
    /// is not a register of it.
    pub fn watching(self, watches: Vec<u16>) -> Option<Self> {
        watches.iter().all(|&w| usize::from(w) < self.ops.len()).then(|| Self { watches: watches.into(), ..self })
    }

    /// How many values are watched.
    pub fn watches(&self) -> usize {
        self.watches.len()
    }

    /// What watched value `watch` was at each of the `n` samples last run, from `registers`:
    /// every register holds its value for the whole span once it is run.
    pub fn watched<'a>(&self, registers: &'a [f32], watch: usize, n: usize) -> &'a [f32] {
        let at = usize::from(self.watches[watch]) * SPAN;
        &registers[at..at + n.min(SPAN)]
    }

    /// How many registers it wants: [`Code::registers`] of them, each [`SPAN`] long.
    pub fn registers(&self) -> usize {
        self.ops.len()
    }

    pub fn inputs(&self) -> usize {
        self.inputs.len()
    }

    pub fn outputs(&self) -> usize {
        self.outputs.len()
    }

    pub fn ops(&self) -> &[Op] {
        &self.ops
    }

    /// The first operation that hears a state, or the count of them where none does.
    pub fn hears_state_from(&self) -> usize {
        self.hears_from
    }

    /// Runs the code over `n` samples, at most [`SPAN`]: each of `inputs` and `outputs` at
    /// least `n` long, as many of them as the code has. `registers` is [`Code::registers`]
    /// times [`SPAN`] numbers of the caller's, whose contents do not matter; `memory` was made
    /// for this code.
    pub fn run(
        &self,
        inputs: &[&[f32]],
        outputs: &mut [&mut [f32]],
        n: usize,
        rate: f32,
        memory: &mut Memory,
        registers: &mut [f32],
    ) {
        let n = n.min(SPAN);
        let count = self.ops.len();
        debug_assert!(registers.len() >= count * SPAN);
        debug_assert!(inputs.len() >= self.inputs.len() && outputs.len() >= self.outputs.len());
        // What hears no state, an operation at a time over the whole span.
        for (at, op) in self.ops[..self.hears_from].iter().enumerate() {
            let (before, rest) = registers.split_at_mut(at * SPAN);
            let made = &mut rest[..n];
            let read = |register: u16| &before[usize::from(register) * SPAN..usize::from(register) * SPAN + n];
            // An input's sample `back` before the span's sample `k`: within the span where it can
            // be, and from before it where not.
            let input_at = |input: usize, k: usize, back: usize| {
                if k >= back { inputs[input][k - back] } else { memory.inputs.back(input, back - k) }
            };
            match *op {
                Op::Number(number) => made.fill(number),
                Op::Rate => made.fill(rate),
                Op::Input(input) => made.copy_from_slice(&inputs[usize::from(input)][..n]),
                Op::InputPast(input, back) => {
                    let (input, back) = (usize::from(input), back as usize);
                    for (k, value) in made.iter_mut().enumerate() {
                        *value = input_at(input, k, back);
                    }
                }
                Op::InputPastAt(input, back, interpolation) => {
                    let input = usize::from(input);
                    let most = self.inputs[input] as usize;
                    let backs = read(back);
                    for (k, value) in made.iter_mut().enumerate() {
                        let (whole, t) = Interpolation::place(backs[k], 0, most);
                        *value = interpolation.read(whole, t, |b| input_at(input, k, b.min(most)));
                    }
                }
                Op::Past(..)
                | Op::PastAt(..)
                | Op::ArrayRead(..)
                | Op::ArrayReadAt(..)
                | Op::ArrayWrite(..)
                | Op::Rand
                | Op::Window(..) => {
                    unreachable!("an operation that hears a state is after those that do not")
                }
                Op::One(kind, a) => {
                    let a = read(a);
                    for k in 0..n {
                        made[k] = one(kind, a[k]);
                    }
                }
                Op::Two(kind, a, b) => {
                    let (a, b) = (read(a), read(b));
                    for k in 0..n {
                        made[k] = two(kind, a[k], b[k]);
                    }
                }
                Op::Choose(a, b, c) => {
                    let (a, b, c) = (read(a), read(b), read(c));
                    for k in 0..n {
                        made[k] = if a[k] != 0.0 { b[k] } else { c[k] };
                    }
                }
            }
        }
        // Then a sample at a time: what hears a state, and every state written.
        for k in 0..n {
            for at in self.hears_from..count {
                let read = |register: u16| registers[usize::from(register) * SPAN + k];
                let value = match self.ops[at] {
                    Op::Past(state, back) => memory.states.back(usize::from(state), back as usize),
                    Op::PastAt(state, back, interpolation) => {
                        let state = usize::from(state);
                        let most = self.states[state].history as usize;
                        let (whole, t) = Interpolation::place(read(back), 1, most);
                        interpolation.read(whole, t, |b| memory.states.back(state, b.clamp(1, most)))
                    }
                    Op::One(kind, a) => one(kind, read(a)),
                    Op::Two(kind, a, b) => two(kind, read(a), read(b)),
                    Op::Choose(a, b, c) => {
                        if read(a) != 0.0 {
                            read(b)
                        } else {
                            read(c)
                        }
                    }
                    Op::ArrayRead(array, place) => {
                        let (array, start) = (usize::from(array), memory.starts[usize::from(array)]);
                        memory.arrays[start + array_place(read(place), self.arrays[array].len())]
                    }
                    Op::Rand => {
                        let drawn = split_mix(&mut memory.drawn);
                        // The top 24 bits, as many as a float holds exactly, from -1 up to 1.
                        (drawn >> 40) as f32 / (1u32 << 23) as f32 - 1.0
                    }
                    Op::ArrayReadAt(array, place, interpolation) => {
                        let start = memory.starts[usize::from(array)];
                        let values = &memory.arrays[start..start + self.arrays[usize::from(array)].len()];
                        array_between(values, read(place), interpolation)
                    }
                    Op::Window(window, value) => {
                        let window = usize::from(window);
                        let kept = &mut memory.kept[window];
                        let (start, len) = (kept.start, kept.len);
                        kept.give(
                            self.windows[window].statistic,
                            read(value),
                            &mut memory.window_values[start..start + len],
                            &mut memory.queues[start..start + len],
                        )
                    }
                    Op::ArrayWrite(array, place, value) => {
                        let (array, start) = (usize::from(array), memory.starts[usize::from(array)]);
                        let value = read(value);
                        let value = if value.is_finite() { value } else { 0.0 };
                        memory.arrays[start + array_place(read(place), self.arrays[array].len())] = value;
                        value
                    }
                    Op::Number(_) | Op::Rate | Op::Input(_) | Op::InputPast(..) | Op::InputPastAt(..) => {
                        unreachable!("an operation that hears no state is before those that do")
                    }
                };
                registers[at * SPAN + k] = value;
            }
            for (which, state) in self.states.iter().enumerate() {
                let value = registers[usize::from(state.from) * SPAN + k];
                memory.states.push(which, if value.is_finite() { value } else { 0.0 });
            }
            for (output, &state) in outputs.iter_mut().zip(self.outputs.iter()) {
                output[k] = memory.states.back(usize::from(state), 1);
            }
        }
        for (input, values) in inputs.iter().enumerate().take(self.inputs.len()) {
            for &value in &values[..n] {
                memory.inputs.push(input, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// y = y + 0.5 * (x - y): a one-pole low pass, y its one state and output.
    fn one_pole() -> Code {
        Code::new(
            vec![
                Op::Input(0),
                Op::Number(0.5),
                Op::Past(0, 1),
                Op::Two(Two::Subtract, 0, 2),
                Op::Two(Two::Multiply, 1, 3),
                Op::Two(Two::Add, 2, 4),
            ],
            vec![0],
            vec![State { history: 1, from: 5 }],
            vec![0],
        )
        .unwrap()
    }

    /// x[n] - x[n-3]: an input's past, a span at a time, given out by a state that nothing
    /// reads.
    fn difference() -> Code {
        Code::new(
            vec![Op::Input(0), Op::InputPast(0, 3), Op::Two(Two::Subtract, 0, 1)],
            vec![3],
            vec![State { history: 1, from: 2 }],
            vec![0],
        )
        .unwrap()
    }

    /// Runs `code` over `x` in pieces of `cut`, from a fresh memory.
    fn run_in(code: &Code, x: &[f32], cut: usize) -> Vec<f32> {
        let mut memory = Memory::new(code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = vec![0.0; x.len()];
        for (x, out) in x.chunks(cut).zip(out.chunks_mut(cut)) {
            code.run(&[x], &mut [out], x.len(), 48_000.0, &mut memory, &mut registers);
        }
        out
    }

    #[test]
    fn a_state_is_what_it_was_at_the_sample_before_and_the_same_in_any_spans() {
        let code = one_pole();
        assert_eq!(code.hears_state_from(), 2);
        let x: Vec<f32> = (0..100).map(|k| if k % 17 < 8 { 1.0 } else { -0.5 }).collect();
        let mut y = 0.0f32;
        let expected: Vec<f32> = x
            .iter()
            .map(|&x| {
                y = y + 0.5 * (x - y);
                y
            })
            .collect();
        for cut in [1, 5, 32] {
            assert_eq!(run_in(&code, &x, cut), expected, "in pieces of {cut}");
        }
    }

    #[test]
    fn an_input_past_reaches_back_across_spans_and_is_0_before_the_first() {
        let code = difference();
        assert_eq!(code.hears_state_from(), code.registers());
        let x: Vec<f32> = (0..70).map(|k| (k * k % 11) as f32).collect();
        let expected: Vec<f32> = (0..x.len()).map(|k| x[k] - if k >= 3 { x[k - 3] } else { 0.0 }).collect();
        for cut in [1, 2, 5, 32] {
            assert_eq!(run_in(&code, &x, cut), expected, "in pieces of {cut}");
        }
    }

    #[test]
    fn what_is_not_a_number_is_kept_as_0_and_forgetting_begins_again() {
        let code = one_pole();
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let x = [1.0, f32::NAN, 1.0];
        let mut out = [0.0; 3];
        code.run(&[&x], &mut [&mut out], 3, 48_000.0, &mut memory, &mut registers);
        assert_eq!(out, [0.5, 0.0, 0.5]);
        memory.forget(&code);
        assert_eq!(memory.state(0), 0.0);
    }

    #[test]
    fn a_delay_line_is_read_between_its_samples() {
        // x read 2.25 samples back, and a state read 1.5 back.
        for interpolation in [Interpolation::None, Interpolation::Linear, Interpolation::Cubic] {
            let code = Code::new(
                vec![Op::Input(0), Op::Number(2.25), Op::InputPastAt(0, 1, interpolation)],
                vec![4],
                vec![State { history: 1, from: 2 }],
                vec![0],
            )
            .unwrap();
            let x: Vec<f32> = (0..40).map(|k| k as f32).collect();
            let out = run_in(&code, &x, 7);
            // A ramp is a ramp between its samples, read by a line or a cubic; by none, the
            // whole sample 3 back.
            let expected: Vec<f32> = (0..40)
                .map(|k| match interpolation {
                    Interpolation::None => (k as f32 - 3.0).max(0.0),
                    _ => k as f32 - 2.25,
                })
                .collect();
            assert_eq!(&out[6..], &expected[6..], "{interpolation:?}");
        }
        // A place outside the line is held to its ends.
        let code = Code::new(
            vec![Op::Number(100.0), Op::InputPastAt(0, 0, Interpolation::Linear)],
            vec![2],
            vec![State { history: 1, from: 1 }],
            vec![0],
        )
        .unwrap();
        let x: Vec<f32> = (0..10).map(|k| k as f32).collect();
        assert_eq!(run_in(&code, &x, 3)[9], 7.0);
    }

    #[test]
    fn an_array_is_written_and_read_in_order_wrapping_round() {
        // a[x] = a[x] + 1 counted at each place x names, of an array of 3 that begins 10, 20, 30;
        // given out is what was read before the write.
        let code = Code::with_arrays(
            vec![Op::Input(0), Op::Number(1.0), Op::ArrayRead(0, 0), Op::Two(Two::Add, 2, 1), Op::ArrayWrite(0, 0, 3)],
            vec![0],
            vec![State { history: 1, from: 2 }],
            vec![0],
            vec![vec![10.0, 20.0, 30.0]],
        )
        .unwrap();
        let x = [0.0, 4.0, -1.0, 0.5, f32::NAN];
        let mut memory = Memory::new(&code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = [0.0f32; 5];
        code.run(&[&x], &mut [&mut out], 5, 48_000.0, &mut memory, &mut registers);
        // 0; 4 wraps to 1; -1 wraps to 2; 0.5 is 0, counted once already; not a number is 0.
        assert_eq!(out, [10.0, 20.0, 30.0, 11.0, 12.0]);
        assert_eq!(memory.array(&code, 0), [13.0, 21.0, 31.0]);
        memory.forget(&code);
        assert_eq!(memory.array(&code, 0), [10.0, 20.0, 30.0]);
        assert!(
            Code::with_arrays(vec![Op::Number(0.0), Op::ArrayRead(1, 0)], vec![], vec![], vec![], vec![vec![0.0]])
                .is_none()
        );
    }

    #[test]
    fn a_window_measures_the_last_so_many_values_as_they_come() {
        let x: Vec<f32> = (0..500).map(|k| libm::sinf(k as f32 * 0.37) * (1.0 + (k % 13) as f32)).collect();
        for statistic in [Statistic::Mean, Statistic::Rms, Statistic::Minimum, Statistic::Maximum] {
            for length in [1, 2, 7, 64] {
                let code = Code::with_windows(
                    vec![Op::Input(0), Op::Window(0, 0)],
                    vec![0],
                    vec![State { history: 1, from: 1 }],
                    vec![0],
                    vec![],
                    vec![Window { length, statistic }],
                )
                .unwrap();
                let expected: Vec<f32> = (0..x.len())
                    .map(|k| {
                        let within = &x[k.saturating_sub(length as usize - 1)..=k];
                        let count = within.len() as f64;
                        match statistic {
                            Statistic::Mean => (within.iter().map(|&v| f64::from(v)).sum::<f64>() / count) as f32,
                            Statistic::Rms => {
                                (within.iter().map(|&v| f64::from(v).powi(2)).sum::<f64>() / count).sqrt() as f32
                            }
                            Statistic::Minimum => within.iter().copied().fold(f32::INFINITY, f32::min),
                            Statistic::Maximum => within.iter().copied().fold(f32::NEG_INFINITY, f32::max),
                        }
                    })
                    .collect();
                for cut in [1, 5, 32] {
                    let got = run_in(&code, &x, cut);
                    for (k, (g, e)) in got.iter().zip(&expected).enumerate() {
                        assert!(
                            (g - e).abs() <= 1e-5 * e.abs().max(1.0),
                            "{statistic:?} of {length}, sample {k}: {g} for {e}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn an_array_is_read_between_its_places_wrapping_round() {
        let values = [0.0, 1.0, 4.0, 9.0];
        assert_eq!(array_between(&values, 1.5, Interpolation::None), 1.0);
        assert_eq!(array_between(&values, 1.5, Interpolation::Linear), 2.5);
        assert_eq!(array_between(&values, 3.5, Interpolation::Linear), 4.5);
        assert_eq!(array_between(&values, -0.5, Interpolation::Linear), 4.5);
        // A cubic passes through every place, and between them follows Catmull-Rom's curve.
        for k in 0..4 {
            assert_eq!(array_between(&values, k as f32, Interpolation::Cubic), values[k]);
        }
        assert_eq!(array_between(&values, 1.5, Interpolation::Cubic), 2.25);
        assert_eq!(array_between(&values, f32::NAN, Interpolation::Cubic), 0.0);
    }

    #[test]
    fn code_out_of_order_or_reaching_too_far_is_refused() {
        let one_state = || vec![State { history: 2, from: 0 }];
        assert!(Code::new(vec![], vec![], vec![], vec![]).is_none());
        assert!(Code::new(vec![Op::Past(0, 3)], vec![], one_state(), vec![]).is_none());
        assert!(Code::new(vec![Op::Past(0, 0)], vec![], one_state(), vec![]).is_none());
        assert!(Code::new(vec![Op::Past(0, 2)], vec![], one_state(), vec![0]).is_some());
        assert!(Code::new(vec![Op::InputPast(0, 2)], vec![1], vec![], vec![]).is_none());
        assert!(Code::new(vec![Op::Input(1)], vec![0], vec![], vec![]).is_none());
        assert!(Code::new(vec![Op::Number(1.0)], vec![], vec![], vec![0]).is_none());
        // One that hears no state after one that does.
        assert!(
            Code::new(vec![Op::Past(0, 1), Op::Number(1.0)], vec![], vec![State { history: 1, from: 1 }], vec![])
                .is_none()
        );
    }
}
