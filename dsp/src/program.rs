//! A formula as a program the audio thread can run: a flat list of operations, each on whole
//! spans of samples, where a formula worked out by walking its tree a sample at a time would
//! spend its time finding out what to do next and not doing it (Rory, 4 October 2026: opcodes
//! on the floating point at near native speed, and no little machine of function pointers).
//!
//! An operation gives one number for each sample, kept in a register of its own, the operation's
//! place in the list; it reads the registers of operations before it. So there are no jumps and
//! no stack: the list is run from its first to its last, and the last is the formula. Whoever
//! makes a program (the formula language, in the wavetables crate) folds what is constant and
//! puts the operations that do not hear the memory first.
//!
//! The memory, `m`, is what the formula gave at the sample before, or what whoever runs it has
//! kept of that. A sample's `m` is not known until the sample before is done, so what hears it
//! cannot be run a span at a time: the operations from [`Program::hears_memory_from`] on are
//! run a sample at a time, each sample through all of them, reading what the earlier operations
//! made for the whole span. A formula with no `m` has none such and pays nothing for it.
//!
//! Numbers are single precision and the functions are libm's, as everywhere in this crate, so
//! a formula gives the same samples on every machine. Nothing here allocates: the registers
//! are the caller's.

/// The most samples a span run through a program may have.
pub const SPAN: usize = 32;

/// An operation on one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum One {
    Negate,
    /// 1 where the value is 0, and 0 otherwise.
    Not,
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Ln,
    Log2,
    Log10,
    Sqrt,
    Abs,
    /// 1, -1, or the value itself where it is 0 or not a number.
    Sign,
    Floor,
    Ceil,
    Round,
    /// The value less its floor.
    Frac,
    /// 10 to the power of a twentieth of the value: decibels as a gain.
    Db,
}

/// An operation on two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Two {
    Add,
    Subtract,
    Multiply,
    Divide,
    /// The remainder of the floor: a - b * floor(a / b).
    Modulo,
    Power,
    Atan2,
    Min,
    Max,
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
    Equal,
    NotEqual,
    And,
    Or,
}

/// One operation of a program. The numbers are registers: the places of earlier operations.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op {
    Number(f32),
    /// The formula's input.
    X,
    /// The memory.
    M,
    One(One, u16),
    Two(Two, u16, u16),
    /// The second where the first is not 0, and the third where it is.
    Choose(u16, u16, u16),
}

/// A formula as a program.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    ops: Box<[Op]>,
    /// The first operation that hears the memory, or the count where none does.
    hears_from: usize,
}

#[inline(always)]
fn truth(holds: bool) -> f32 {
    if holds { 1.0 } else { 0.0 }
}

#[inline(always)]
pub(crate) fn one(kind: One, a: f32) -> f32 {
    match kind {
        One::Negate => -a,
        One::Not => truth(a == 0.0),
        One::Sin => libm::sinf(a),
        One::Cos => libm::cosf(a),
        One::Tan => libm::tanf(a),
        One::Asin => libm::asinf(a),
        One::Acos => libm::acosf(a),
        One::Atan => libm::atanf(a),
        One::Sinh => libm::sinhf(a),
        One::Cosh => libm::coshf(a),
        One::Tanh => libm::tanhf(a),
        One::Exp => libm::expf(a),
        One::Ln => libm::logf(a),
        One::Log2 => libm::log2f(a),
        One::Log10 => libm::log10f(a),
        One::Sqrt => libm::sqrtf(a),
        One::Abs => a.abs(),
        One::Sign => {
            if a > 0.0 {
                1.0
            } else if a < 0.0 {
                -1.0
            } else {
                a
            }
        }
        One::Floor => libm::floorf(a),
        One::Ceil => libm::ceilf(a),
        One::Round => libm::roundf(a),
        One::Frac => a - libm::floorf(a),
        One::Db => libm::powf(10.0, a / 20.0),
    }
}

#[inline(always)]
pub(crate) fn two(kind: Two, a: f32, b: f32) -> f32 {
    match kind {
        Two::Add => a + b,
        Two::Subtract => a - b,
        Two::Multiply => a * b,
        Two::Divide => a / b,
        Two::Modulo => a - b * libm::floorf(a / b),
        // Two to a power, a pitch in octaves, is a twelfth of the cost by exp2f: 2.3 ns a
        // sample against 28, and within an ulp of it.
        Two::Power if a == 2.0 => libm::exp2f(b),
        Two::Power => libm::powf(a, b),
        Two::Atan2 => libm::atan2f(a, b),
        Two::Min => a.min(b),
        Two::Max => a.max(b),
        Two::Less => truth(a < b),
        Two::Greater => truth(a > b),
        Two::LessOrEqual => truth(a <= b),
        Two::GreaterOrEqual => truth(a >= b),
        Two::Equal => truth(a == b),
        Two::NotEqual => truth(a != b),
        Two::And => truth(a != 0.0 && b != 0.0),
        Two::Or => truth(a != 0.0 || b != 0.0),
    }
}

/// What is kept of what a formula gives, to be its `m` at the next sample and what is heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeps {
    /// What the formula gave: `m` is the formula's own last value.
    Last,
    /// The highest the formula has given.
    Highest,
    /// The lowest.
    Lowest,
}

impl Program {
    /// A program of `ops`, each reading only operations before it, those that hear the memory
    /// after all those that do not, or none where that is not so or there are none or too many.
    pub fn new(ops: Vec<Op>) -> Option<Self> {
        if ops.is_empty() || ops.len() > usize::from(u16::MAX) {
            return None;
        }
        let mut hears = vec![false; ops.len()];
        for (at, op) in ops.iter().enumerate() {
            let reads: &[u16] = match op {
                Op::Number(_) | Op::X => &[],
                Op::M => {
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
        Some(Self { ops: ops.into_boxed_slice(), hears_from })
    }

    /// How many registers it wants: [`Program::registers`] of them, each [`SPAN`] long, for
    /// [`Program::run`].
    pub fn registers(&self) -> usize {
        self.ops.len()
    }

    /// The first operation that hears the memory, or the count of them where none does.
    pub fn hears_memory_from(&self) -> usize {
        self.hears_from
    }

    /// Whether the formula hears the memory at all.
    pub fn hears_memory(&self) -> bool {
        self.hears_from < self.ops.len()
    }

    /// The formula of one `x` with a memory of `m`: for a table of it, or its reach.
    pub fn at(&self, x: f32, m: f32, registers: &mut [f32]) -> f32 {
        let registers = &mut registers[..self.ops.len()];
        for (at, op) in self.ops.iter().enumerate() {
            registers[at] = match *op {
                Op::Number(number) => number,
                Op::X => x,
                Op::M => m,
                Op::One(kind, a) => one(kind, registers[usize::from(a)]),
                Op::Two(kind, a, b) => two(kind, registers[usize::from(a)], registers[usize::from(b)]),
                Op::Choose(a, b, c) => {
                    if registers[usize::from(a)] != 0.0 {
                        registers[usize::from(b)]
                    } else {
                        registers[usize::from(c)]
                    }
                }
            };
        }
        registers[self.ops.len() - 1]
    }

    /// Runs the formula over a span: `x` in, at most [`SPAN`] samples, and as many out. `memory`
    /// is `m` before the span's first sample and is left as it is after its last; `keeps` says
    /// what is kept of each sample's result, which is also what is given out. `registers` is
    /// [`Program::registers`] times [`SPAN`] numbers of the caller's, whose contents do not
    /// matter. A result that is not a finite number is kept and given as 0, as the function's
    /// table has it, so that one bad sample does not stay in the memory for good.
    pub fn run(&self, x: &[f32], out: &mut [f32], memory: &mut f32, keeps: Keeps, registers: &mut [f32]) {
        let n = x.len().min(out.len()).min(SPAN);
        let count = self.ops.len();
        debug_assert!(registers.len() >= count * SPAN);
        // What does not hear the memory, an operation at a time over the whole span.
        for (at, op) in self.ops[..self.hears_from].iter().enumerate() {
            let (before, rest) = registers.split_at_mut(at * SPAN);
            let made = &mut rest[..n];
            let read = |register: u16| &before[usize::from(register) * SPAN..usize::from(register) * SPAN + n];
            match *op {
                Op::Number(number) => made.fill(number),
                Op::X => made.copy_from_slice(&x[..n]),
                Op::M => unreachable!("an operation that hears the memory is after those that do not"),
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
        let last = count - 1;
        let mut m = *memory;
        if self.hears_from == count {
            // Nothing hears the memory: the last register is the formula, and only what is
            // kept of it goes a sample at a time.
            let result = &registers[last * SPAN..last * SPAN + n];
            for k in 0..n {
                let given = if result[k].is_finite() { result[k] } else { 0.0 };
                m = match keeps {
                    Keeps::Last => given,
                    Keeps::Highest => m.max(given),
                    Keeps::Lowest => m.min(given),
                };
                out[k] = m;
            }
        } else {
            // What hears the memory, a sample at a time: each sample through every such
            // operation, in the registers' places for that sample.
            for k in 0..n {
                for at in self.hears_from..count {
                    let read = |register: u16| registers[usize::from(register) * SPAN + k];
                    let value = match self.ops[at] {
                        Op::Number(number) => number,
                        Op::X => x[k],
                        Op::M => m,
                        Op::One(kind, a) => one(kind, read(a)),
                        Op::Two(kind, a, b) => two(kind, read(a), read(b)),
                        Op::Choose(a, b, c) => {
                            if read(a) != 0.0 {
                                read(b)
                            } else {
                                read(c)
                            }
                        }
                    };
                    registers[at * SPAN + k] = value;
                }
                let result = registers[last * SPAN + k];
                let given = if result.is_finite() { result } else { 0.0 };
                m = match keeps {
                    Keeps::Last => given,
                    Keeps::Highest => m.max(given),
                    Keeps::Lowest => m.min(given),
                };
                out[k] = m;
            }
        }
        *memory = m;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0.5 * x * x + 1, with nothing that hears the memory.
    fn square() -> Program {
        Program::new(vec![
            Op::X,
            Op::Two(Two::Multiply, 0, 0),
            Op::Number(0.5),
            Op::Two(Two::Multiply, 2, 1),
            Op::Number(1.0),
            Op::Two(Two::Add, 3, 4),
        ])
        .unwrap()
    }

    /// max(abs(x), m * 0.5): a peak that halves each sample.
    fn falling_peak() -> Program {
        Program::new(vec![
            Op::X,
            Op::One(One::Abs, 0),
            Op::Number(0.5),
            Op::M,
            Op::Two(Two::Multiply, 3, 2),
            Op::Two(Two::Max, 1, 4),
        ])
        .unwrap()
    }

    #[test]
    fn a_span_is_the_formula_of_each_sample_however_the_spans_are_cut() {
        let program = square();
        assert!(!program.hears_memory());
        let x: Vec<f32> = (0..SPAN).map(|k| k as f32 * 0.25 - 3.0).collect();
        let mut registers = vec![0.0; program.registers() * SPAN];
        let (mut whole, mut memory) = (vec![0.0; SPAN], 0.0);
        program.run(&x, &mut whole, &mut memory, Keeps::Last, &mut registers);
        for (k, &x) in x.iter().enumerate() {
            assert_eq!(whole[k], 0.5 * x * x + 1.0);
            assert_eq!(whole[k], program.at(x, 0.0, &mut registers));
        }
        // The same a sample at a time, and in spans of 5.
        for cut in [1, 5] {
            let (mut pieces, mut memory) = (vec![0.0; SPAN], 0.0);
            for (x, out) in x.chunks(cut).zip(pieces.chunks_mut(cut)) {
                program.run(x, out, &mut memory, Keeps::Last, &mut registers);
            }
            assert_eq!(pieces, whole);
        }
    }

    #[test]
    fn what_hears_the_memory_is_run_a_sample_at_a_time_and_is_the_same_in_any_spans() {
        let program = falling_peak();
        assert!(program.hears_memory());
        assert_eq!(program.hears_memory_from(), 3);
        let x = [0.0, 1.0, 0.0, 0.0, 0.3, 0.0, 0.0, -2.0, 0.0];
        let mut registers = vec![0.0; program.registers() * SPAN];
        let (mut whole, mut memory) = (vec![0.0; x.len()], 0.0);
        program.run(&x, &mut whole, &mut memory, Keeps::Last, &mut registers);
        assert_eq!(whole, [0.0, 1.0, 0.5, 0.25, 0.3, 0.15, 0.075, 2.0, 1.0]);
        assert_eq!(memory, 1.0);
        let (mut pieces, mut memory) = (vec![0.0; x.len()], 0.0);
        for (x, out) in x.chunks(2).zip(pieces.chunks_mut(2)) {
            program.run(x, out, &mut memory, Keeps::Last, &mut registers);
        }
        assert_eq!(pieces, whole);
    }

    #[test]
    fn the_highest_and_the_lowest_are_kept_and_what_is_not_a_number_is_nothing() {
        let program = Program::new(vec![Op::X]).unwrap();
        let mut registers = vec![0.0; program.registers() * SPAN];
        let x = [0.2, 0.9, f32::NAN, 0.4, -3.0];
        let (mut out, mut memory) = ([0.0; 5], 0.0);
        program.run(&x, &mut out, &mut memory, Keeps::Highest, &mut registers);
        assert_eq!(out, [0.2, 0.9, 0.9, 0.9, 0.9]);
        let mut memory = 0.0;
        program.run(&x, &mut out, &mut memory, Keeps::Lowest, &mut registers);
        assert_eq!(out, [0.0, 0.0, 0.0, 0.0, -3.0]);
        let mut memory = 0.0;
        program.run(&x, &mut out, &mut memory, Keeps::Last, &mut registers);
        assert_eq!(out, [0.2, 0.9, 0.0, 0.4, -3.0]);
    }

    /// A survey: what a sample costs through a program, against a read between two places of
    /// a table, which is what a function has been.
    /// `cargo test -p calmsynth-dsp --release survey_program -- --ignored --nocapture`
    ///
    /// Measured, 32-sample spans on one thread: a table read 3.0 ns a sample; `0.5 * x * x + 1`
    /// 4.0; `sin(tau * x) * 0.5 + 0.5` 6.0; `max(abs(x), m * 0.5)`, half of it run a sample at a
    /// time, 8.3; `0.0001 * 100 ^ x` 33.8, which is libm's power. Two to a power, a pitch in
    /// octaves, is libm's exp2f, 2.3 ns against the power's 28 and within an ulp of it. So a
    /// program costs about what a table does unless it raises another number to a power, and a
    /// memory about twice that.
    #[test]
    #[ignore]
    fn survey_program_cost() {
        use std::time::Instant;
        let x: Vec<f32> = (0..SPAN).map(|k| k as f32 / SPAN as f32).collect();
        let spans = 200_000;
        let time = |name: &str, program: &Program| {
            let mut registers = vec![0.0; program.registers() * SPAN];
            let (mut out, mut memory, mut sum) = (vec![0.0; SPAN], 0.0, 0.0f32);
            let started = Instant::now();
            for _ in 0..spans {
                program.run(std::hint::black_box(&x), &mut out, &mut memory, Keeps::Last, &mut registers);
                sum += out[SPAN - 1];
            }
            let each = started.elapsed().as_nanos() as f64 / (spans * SPAN) as f64;
            println!("{name}: {each:.2} ns a sample, {} operations ({sum})", program.registers());
        };
        time("0.5 * x * x + 1", &square());
        time("max(abs(x), m * 0.5)", &falling_peak());
        // 0.0001 * 100 ^ x, the piano's inharmonicity over the keyboard.
        let power = Program::new(vec![
            Op::Number(100.0),
            Op::X,
            Op::Two(Two::Power, 0, 1),
            Op::Number(0.0001),
            Op::Two(Two::Multiply, 3, 2),
        ])
        .unwrap();
        time("0.0001 * 100 ^ x", &power);
        // sin(tau * x) * 0.5 + 0.5
        let sine = Program::new(vec![
            Op::Number(std::f32::consts::TAU),
            Op::X,
            Op::Two(Two::Multiply, 0, 1),
            Op::One(One::Sin, 2),
            Op::Number(0.5),
            Op::Two(Two::Multiply, 3, 4),
            Op::Two(Two::Add, 5, 4),
        ])
        .unwrap();
        time("sin(tau * x) * 0.5 + 0.5", &sine);
        // The table, as the function module reads it.
        let table: Vec<f32> = (0..2049).map(|place| (place as f32 / 1024.0 - 1.0).powi(2)).collect();
        let (mut out, mut sum) = (vec![0.0f32; SPAN], 0.0f32);
        let started = Instant::now();
        for _ in 0..spans {
            for (o, &x) in out.iter_mut().zip(std::hint::black_box(&x)) {
                let place = (x.clamp(-1.0, 1.0) + 1.0) * 1024.0;
                let whole = (place as usize).min(2047);
                let t = place - whole as f32;
                *o = table[whole] + (table[whole + 1] - table[whole]) * t;
            }
            sum += out[SPAN - 1];
        }
        println!(
            "a table read: {:.2} ns a sample ({sum})",
            started.elapsed().as_nanos() as f64 / (spans * SPAN) as f64
        );
    }

    #[test]
    fn a_program_out_of_order_is_refused() {
        assert!(Program::new(vec![]).is_none());
        assert!(Program::new(vec![Op::One(One::Abs, 0)]).is_none());
        // One that does not hear the memory after one that does.
        assert!(Program::new(vec![Op::M, Op::X, Op::Two(Two::Add, 0, 1)]).is_none());
        assert!(Program::new(vec![Op::X, Op::M, Op::Two(Two::Add, 0, 1)]).is_some());
    }
}
