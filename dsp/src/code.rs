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
//! * the sample rate.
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

/// One operation of code. The numbers are registers, the places of earlier operations, or
/// inputs and states by their numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Number(f32),
    /// An input at this sample.
    Input(u16),
    /// An input so many samples back, 1 or more, within its history.
    InputPast(u16, u16),
    /// A state so many samples back, 1 or more, within its history.
    Past(u16, u16),
    /// The sample rate, in hertz.
    Rate,
    One(One, u16),
    Two(Two, u16, u16),
    /// The second where the first is not 0, and the third where it is.
    Choose(u16, u16, u16),
}

/// A state: how many samples of itself it keeps, and the register it is written from at the
/// end of every sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub history: u16,
    pub from: u16,
}

/// Code, checked and in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    ops: Box<[Op]>,
    /// The first operation that hears a state, or the count where none does.
    hears_from: usize,
    /// Each input's history, 0 for none.
    inputs: Box<[u16]>,
    states: Box<[State]>,
    /// The state each output gives.
    outputs: Box<[u16]>,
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

    /// The value `back` samples ago, 1 being the newest.
    #[inline(always)]
    fn back(&self, which: usize, back: usize) -> f32 {
        let len = self.len[which];
        self.values[self.start[which] + (self.at[which] + len - (back - 1)) % len]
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
}

impl Memory {
    pub fn new(code: &Code) -> Self {
        Self {
            inputs: Rings::new(code.inputs.iter().map(|&h| usize::from(h))),
            states: Rings::new(code.states.iter().map(|s| usize::from(s.history))),
        }
    }

    /// Forgets everything: every history and every state back to 0.
    pub fn forget(&mut self) {
        self.inputs.forget();
        self.states.forget();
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
    pub fn new(ops: Vec<Op>, inputs: Vec<u16>, states: Vec<State>, outputs: Vec<u16>) -> Option<Self> {
        if ops.is_empty() || ops.len() > usize::from(u16::MAX) {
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
        })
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
            match *op {
                Op::Number(number) => made.fill(number),
                Op::Rate => made.fill(rate),
                Op::Input(input) => made.copy_from_slice(&inputs[usize::from(input)][..n]),
                Op::InputPast(input, back) => {
                    let (input, back) = (usize::from(input), usize::from(back));
                    for (k, value) in made.iter_mut().enumerate() {
                        // Within the span where it can be, and from before it where not.
                        *value = if k >= back { inputs[input][k - back] } else { memory.inputs.back(input, back - k) };
                    }
                }
                Op::Past(..) => unreachable!("an operation that hears a state is after those that do not"),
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
                    Op::Past(state, back) => memory.states.back(usize::from(state), usize::from(back)),
                    Op::One(kind, a) => one(kind, read(a)),
                    Op::Two(kind, a, b) => two(kind, read(a), read(b)),
                    Op::Choose(a, b, c) => {
                        if read(a) != 0.0 {
                            read(b)
                        } else {
                            read(c)
                        }
                    }
                    Op::Number(_) | Op::Rate | Op::Input(_) | Op::InputPast(..) => {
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
        memory.forget();
        assert_eq!(memory.state(0), 0.0);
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
