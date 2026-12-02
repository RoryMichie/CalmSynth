//! Formulas: arithmetic a player writes, worked out for every sample of a wave, every harmonic
//! of a frame, or every frame of a table.
//!
//! A formula is numbers, names, the signs `+ - * / % ^`, brackets, comparisons (`< > <= >= ==
//! !=`, each 1 where it holds and 0 where it does not), `and`, `or`, and `not`, and functions
//! written with their values in brackets. `^` is a power and binds tighter than a minus before
//! it, so `-x^2` is minus the square. Letters may be of either case.
//!
//! What a formula may name depends on what it is about ([`About`]):
//!
//! * a wave: `x`, how far through the cycle the sample is, from 0 up to 1; `w`, what the wave is
//!   there now; and `wave(x)`, what it is anywhere else, or `wave(x, frame)` in another frame;
//! * harmonics: `h`, the harmonic's number, from 1; `a`, its amplitude now, where 1 is a sine of
//!   full scale; `p`, its phase now, in cycles, where 0 is a sine and 0.25 a cosine;
//! * a frame, for sorting: `peak`, `rms`, `crest`, `brightness`, `harmonics`, `highest`, `dc`,
//!   and `odd`, as [`crate::Measure`] has them;
//! * a curve, of an MSEG's segment: `t`, how far through the segment's time, from 0 to 1, and
//!   nothing else, there being no table;
//! * a resonator's modes: `n`, the mode's number, from 1, and nothing else likewise;
//!
//! and everywhere but in a curve or among modes `frame`, the frame's number, from 1; `frames`, how many the table has; `z`,
//! how far through the frames being made this one is, from 0 at the first to 1 at the last;
//! `amp(h)` and `phase(h)`, any harmonic's amplitude and phase as they are now, or `amp(h,
//! frame)` in another frame; `rand`, a number drawn afresh from -1 to 1; and the numbers `pi`,
//! `tau`, and `e`.
//!
//! A wave or harmonics formula may also read a second table, where one is given beside it:
//! `wave2(x)`, `amp2(h)`, and `phase2(h)` read it as `wave`, `amp`, and `phase` read the table
//! being made, and `w2`, `a2`, and `p2` as `w`, `a`, and `p` do. Its frame is the one as far
//! through its frames as this one is through those being made, by `z`, so that a second table
//! of any number of frames spreads across these; or the one numbered, `amp2(h, frame)`.
//!
//! The functions are `sin cos tan asin acos atan atan2 sinh cosh tanh`, which take radians;
//! `exp ln log2 log10 sqrt pow`; `abs sign floor ceil round frac mod`; `min max clamp lerp`;
//! `if(test, then, otherwise)`, which works out only the one it gives; and `db(x)`, the gain of
//! so many decibels. They come from `libm`, so that a formula gives the same table on every
//! machine.

use calmsynth_dsp::program::{One, Op, Program, Two};
use std::f64::consts::{E, PI, TAU};
use std::fmt;

/// What a formula is about, which says what it may name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum About {
    /// One cycle of a wave, a sample at a time.
    Wave,
    /// A frame's harmonics, one at a time.
    Harmonics,
    /// A whole frame, by its measures.
    Frame,
    /// The curve of an MSEG's segment: a share of the way for each share of its time.
    Curve,
    /// A resonator's modes, one at a time: where each is, or how strongly it sounds.
    Modes,
    /// A function module's formula of its input, x.
    Function,
    /// An autostack's function of the copy, k, the member, m, and how many copies there are, n.
    Copies,
    /// An expression of the code module's (code.rs): its names are the code's own, and are
    /// left for the code to make sense of.
    Code,
}

impl About {
    fn words(self) -> &'static str {
        match self {
            Self::Wave => "a wave formula",
            Self::Harmonics => "a harmonics formula",
            Self::Frame => "a formula about frames",
            Self::Curve => "a curve formula",
            Self::Modes => "a formula about modes",
            Self::Function => "a function formula",
            Self::Copies => "a formula about copies",
            Self::Code => "code",
        }
    }

    /// Whether there is a table behind the formula, for `wave`, `amp`, and `phase` to read.
    fn has_table(self) -> bool {
        !matches!(self, Self::Curve | Self::Modes | Self::Function | Self::Copies | Self::Code)
    }

    fn names(self) -> &'static [(&'static str, Variable)] {
        match self {
            Self::Wave => &[
                ("x", Variable::X),
                ("u", Variable::U),
                ("w", Variable::W),
                ("frame", Variable::Frame),
                ("frames", Variable::Frames),
                ("z", Variable::Z),
                ("w2", Variable::W2),
            ],
            Self::Harmonics => &[
                ("h", Variable::H),
                ("r", Variable::R),
                ("a", Variable::A),
                ("p", Variable::P),
                ("frame", Variable::Frame),
                ("frames", Variable::Frames),
                ("z", Variable::Z),
                ("a2", Variable::A2),
                ("p2", Variable::P2),
            ],
            Self::Frame => &[
                ("frame", Variable::Frame),
                ("frames", Variable::Frames),
                ("peak", Variable::Peak),
                ("rms", Variable::Rms),
                ("crest", Variable::Crest),
                ("brightness", Variable::Brightness),
                ("harmonics", Variable::Harmonics),
                ("highest", Variable::Highest),
                ("dc", Variable::Dc),
                ("odd", Variable::Odd),
            ],
            Self::Curve => &[("t", Variable::T)],
            Self::Modes => &[("n", Variable::N)],
            Self::Function => &[("x", Variable::X), ("m", Variable::M)],
            Self::Copies => &[("k", Variable::K), ("m", Variable::M), ("n", Variable::N)],
            Self::Code => &[],
        }
    }
}

/// What a formula may name that changes from one working-out to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variable {
    X,
    /// A wave formula's place as a shaper table reads it, the input from -1 to 1: 2 x - 1.
    U,
    W,
    H,
    /// A harmonic's frequency over the cutoff as a filter table reads it at its usual cutoff
    /// harmonic: h / 24.
    R,
    A,
    P,
    Frame,
    Frames,
    Z,
    Peak,
    Rms,
    Crest,
    Brightness,
    Harmonics,
    Highest,
    Dc,
    Odd,
    T,
    N,
    /// A function's memory: what it gave at the sample before, where it has one; and, of an
    /// autostack's copies, which member, from 1.
    M,
    /// Which copy, from 1.
    K,
    /// The second table's wave here, its amplitude of this harmonic, and its phase.
    W2,
    A2,
    P2,
}

impl Variable {
    /// Whether it is of the second table.
    fn is_second(self) -> bool {
        matches!(self, Self::W2 | Self::A2 | Self::P2)
    }
}

/// What a formula is worked out against: the values of what it names, and the table as it was.
pub trait Scope {
    fn variable(&self, variable: Variable) -> f64;
    /// The wave as it was at `phase`, in cycles, in this frame or the frame numbered.
    fn wave(&self, phase: f64, frame: Option<f64>) -> f64;
    /// A harmonic's amplitude as it was, in this frame or the frame numbered.
    fn amplitude(&self, harmonic: f64, frame: Option<f64>) -> f64;
    /// A harmonic's phase as it was, in cycles.
    fn phase(&self, harmonic: f64, frame: Option<f64>) -> f64;
    /// A number drawn afresh, from -1 to 1.
    fn random(&self) -> f64;
    /// The second table's wave at `phase`, in the frame as far through it as this one is
    /// through those being made, or the frame numbered; nothing where there is no second table.
    fn second_wave(&self, _phase: f64, _frame: Option<f64>) -> f64 {
        0.0
    }
    /// A harmonic's amplitude in the second table, its frame found as [`Scope::second_wave`]'s.
    fn second_amplitude(&self, _harmonic: f64, _frame: Option<f64>) -> f64 {
        0.0
    }
    /// A harmonic's phase in the second table, in cycles.
    fn second_phase(&self, _harmonic: f64, _frame: Option<f64>) -> f64 {
        0.0
    }
}

/// Why a formula could not be read, in words to be spoken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormulaError(pub String);

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FormulaError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Function {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
    Atan2,
    Sinh,
    Cosh,
    Tanh,
    Exp,
    Ln,
    Log2,
    Log10,
    Sqrt,
    Pow,
    Abs,
    Sign,
    Floor,
    Ceil,
    Round,
    Frac,
    Mod,
    Min,
    Max,
    Clamp,
    Lerp,
    If,
    Db,
    Rand,
    Wave,
    Amp,
    Phase,
    Wave2,
    Amp2,
    Phase2,
}

impl Function {
    /// Whether it reads a table, the one being made or the second.
    fn reads_table(self) -> bool {
        matches!(self, Self::Wave | Self::Amp | Self::Phase | Self::Wave2 | Self::Amp2 | Self::Phase2)
    }

    fn is_second(self) -> bool {
        matches!(self, Self::Wave2 | Self::Amp2 | Self::Phase2)
    }
}

/// Each function's name and the fewest and most values it takes.
const FUNCTIONS: &[(&str, Function, usize, usize)] = &[
    ("sin", Function::Sin, 1, 1),
    ("cos", Function::Cos, 1, 1),
    ("tan", Function::Tan, 1, 1),
    ("asin", Function::Asin, 1, 1),
    ("acos", Function::Acos, 1, 1),
    ("atan", Function::Atan, 1, 1),
    ("atan2", Function::Atan2, 2, 2),
    ("sinh", Function::Sinh, 1, 1),
    ("cosh", Function::Cosh, 1, 1),
    ("tanh", Function::Tanh, 1, 1),
    ("exp", Function::Exp, 1, 1),
    ("ln", Function::Ln, 1, 1),
    ("log2", Function::Log2, 1, 1),
    ("log10", Function::Log10, 1, 1),
    ("sqrt", Function::Sqrt, 1, 1),
    ("pow", Function::Pow, 2, 2),
    ("abs", Function::Abs, 1, 1),
    ("sign", Function::Sign, 1, 1),
    ("floor", Function::Floor, 1, 1),
    ("ceil", Function::Ceil, 1, 1),
    ("round", Function::Round, 1, 1),
    ("frac", Function::Frac, 1, 1),
    ("mod", Function::Mod, 2, 2),
    ("min", Function::Min, 2, usize::MAX),
    ("max", Function::Max, 2, usize::MAX),
    ("clamp", Function::Clamp, 3, 3),
    ("lerp", Function::Lerp, 3, 3),
    ("if", Function::If, 3, 3),
    ("db", Function::Db, 1, 1),
    ("rand", Function::Rand, 0, 0),
    ("wave", Function::Wave, 1, 2),
    ("amp", Function::Amp, 1, 2),
    ("phase", Function::Phase, 1, 2),
    ("wave2", Function::Wave2, 1, 2),
    ("amp2", Function::Amp2, 1, 2),
    ("phase2", Function::Phase2, 1, 2),
];

/// What a function is called.
pub(crate) fn function_name(function: Function) -> &'static str {
    FUNCTIONS.iter().find(|(_, f, ..)| *f == function).map_or("?", |(name, ..)| name)
}

/// Whether `name` is a function code may call: any but those that read a table, whose names
/// code is free to use.
pub(crate) fn is_code_function(name: &str) -> bool {
    FUNCTIONS.iter().any(|(n, function, ..)| *n == name && !function.reads_table())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    Add,
    Subtract,
    Multiply,
    Divide,
    Modulo,
    Power,
    Less,
    Greater,
    LessOrEqual,
    GreaterOrEqual,
    Equal,
    NotEqual,
    And,
    Or,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Node {
    Number(f64),
    Variable(Variable),
    /// A name of code's own, and the sample it is read at where it is read as `v[n-k]`: the
    /// expression of `n` in the brackets, or none for `v` alone.
    Named(String, Option<Box<Node>>),
    Negated(Box<Node>),
    Not(Box<Node>),
    Joined(Sign, Box<Node>, Box<Node>),
    Call(Function, Vec<Node>),
    /// A call of a function the code defines itself, by its name, inlined before anything is
    /// checked or worked out (code.rs).
    Calls(String, Vec<Node>),
    /// A place of an array of rows and columns, its row and its column: what is in `m[i, j]`.
    Places(Box<Node>, Box<Node>),
}

/// A formula, read and ready to be worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    root: Node,
    reads_wave: bool,
    reads_second: bool,
}

impl Formula {
    /// Reads a formula about `about`, or says in words why it cannot be read.
    pub fn parse(text: &str, about: About) -> Result<Self, FormulaError> {
        let mut reader = Reader {
            text: text.to_lowercase().chars().collect(),
            at: 0,
            about,
            reads_wave: false,
            reads_second: false,
        };
        reader.spaces();
        if reader.at == reader.text.len() {
            return Err(FormulaError("the formula is empty".into()));
        }
        let root = reader.either()?;
        reader.spaces();
        if reader.at < reader.text.len() {
            return Err(FormulaError(format!("the formula makes sense as far as \"{}\"", reader.rest())));
        }
        Ok(Self { root, reads_wave: reader.reads_wave, reads_second: reader.reads_second })
    }

    /// Whether it reads a second table, so that whoever works it out knows to have one, or to
    /// refuse it where there is none.
    pub fn reads_second(&self) -> bool {
        self.reads_second
    }

    /// Whether it names the wave as it was, by `w` or `wave`, so that whoever works it out
    /// knows to have the wave ready.
    pub fn reads_wave(&self) -> bool {
        self.reads_wave
    }

    /// Works the formula out.
    pub fn value(&self, scope: &dyn Scope) -> f64 {
        value(&self.root, scope)
    }

    /// The formula as a program the audio thread can run (calmsynth_dsp::program): for a
    /// function formula, of `x` and `m`. What is constant is worked out here, once; a square is
    /// a multiplication; and the operations that do not hear `m` come before those that do,
    /// so that they are run a span at a time. `rand` cannot be in one: it is drawn afresh at
    /// every sample there, where a table draws it once for each place.
    pub fn program(&self) -> Result<Program, FormulaError> {
        let mut made = FunctionOps(Vec::new());
        emit(&self.root, &mut made)?;
        let ops = made.0;
        // Those that hear the memory after those that do not, each kind in the order made.
        let mut hears = vec![false; ops.len()];
        for at in 0..ops.len() {
            hears[at] = match ops[at] {
                Op::M => true,
                Op::Number(_) | Op::X => false,
                Op::One(_, a) => hears[usize::from(a)],
                Op::Two(_, a, b) => hears[usize::from(a)] || hears[usize::from(b)],
                Op::Choose(a, b, c) => hears[usize::from(a)] || hears[usize::from(b)] || hears[usize::from(c)],
            };
        }
        let order: Vec<usize> =
            (0..ops.len()).filter(|&at| !hears[at]).chain((0..ops.len()).filter(|&at| hears[at])).collect();
        let mut now_at = vec![0u16; ops.len()];
        for (now, &was) in order.iter().enumerate() {
            now_at[was] = now as u16;
        }
        let moved = |register: u16| now_at[usize::from(register)];
        let ops = order
            .iter()
            .map(|&was| match ops[was] {
                Op::One(kind, a) => Op::One(kind, moved(a)),
                Op::Two(kind, a, b) => Op::Two(kind, moved(a), moved(b)),
                Op::Choose(a, b, c) => Op::Choose(moved(a), moved(b), moved(c)),
                plain => plain,
            })
            .collect();
        Program::new(ops).ok_or_else(|| FormulaError("the formula is too long to play as it is typed".into()))
    }
}

/// Reads one expression of code (code.rs), whose names are left as names.
pub(crate) fn code_expression(text: &str) -> Result<Node, FormulaError> {
    let mut reader =
        Reader { text: text.chars().collect(), at: 0, about: About::Code, reads_wave: false, reads_second: false };
    reader.spaces();
    if reader.at == reader.text.len() {
        return Err(FormulaError("a value is wanted and there is none".into()));
    }
    let node = reader.either()?;
    reader.spaces();
    if reader.at < reader.text.len() {
        return Err(FormulaError(format!("this makes sense as far as \"{}\"", reader.rest())));
    }
    Ok(node)
}

/// What a node comes to where nothing in it varies: no variable, and nothing drawn or read.
pub(crate) fn constant(node: &Node) -> Option<f64> {
    struct Nothing;
    impl Scope for Nothing {
        fn variable(&self, _: Variable) -> f64 {
            0.0
        }
        fn wave(&self, _: f64, _: Option<f64>) -> f64 {
            0.0
        }
        fn amplitude(&self, _: f64, _: Option<f64>) -> f64 {
            0.0
        }
        fn phase(&self, _: f64, _: Option<f64>) -> f64 {
            0.0
        }
        fn random(&self) -> f64 {
            0.0
        }
    }
    fn varies(node: &Node) -> bool {
        match node {
            Node::Number(_) => false,
            Node::Variable(_) | Node::Named(..) => true,
            Node::Negated(inner) | Node::Not(inner) => varies(inner),
            Node::Joined(_, left, right) => varies(left) || varies(right),
            Node::Call(function, values) => {
                *function == Function::Rand || function.reads_table() || values.iter().any(varies)
            }
            Node::Calls(..) | Node::Places(..) => true,
        }
    }
    (!varies(node)).then(|| value(node, &Nothing))
}

/// Whoever a formula's operations are made for: the function's program, or the code module's
/// code, which has names of its own.
pub(crate) trait Emitter {
    /// Adds an operation of numbers, signs, and functions, and gives its register.
    fn put(&mut self, op: Op) -> Result<u16, FormulaError>;
    /// Adds the operations for a variable or a name, and gives the register of its value.
    fn leaf(&mut self, node: &Node) -> Result<u16, FormulaError>;
    /// Why `rand` cannot be here.
    fn no_rand(&self) -> FormulaError;
    /// A number drawn afresh, where it may be; why not, where not.
    fn rand(&mut self) -> Result<u16, FormulaError> {
        Err(self.no_rand())
    }
    /// Why a table cannot be read here.
    fn no_table(&self) -> FormulaError;
}

/// The function's program, being made.
struct FunctionOps(Vec<Op>);

impl Emitter for FunctionOps {
    fn put(&mut self, op: Op) -> Result<u16, FormulaError> {
        if self.0.len() >= usize::from(u16::MAX) {
            return Err(FormulaError("the formula is too long to play as it is typed".into()));
        }
        self.0.push(op);
        Ok((self.0.len() - 1) as u16)
    }

    fn leaf(&mut self, node: &Node) -> Result<u16, FormulaError> {
        match node {
            Node::Variable(Variable::X) => self.put(Op::X),
            Node::Variable(Variable::M) => self.put(Op::M),
            _ => Err(FormulaError("a formula that is played as it is typed has x and m alone".into())),
        }
    }

    fn no_rand(&self) -> FormulaError {
        FormulaError(
            "rand cannot be in a formula that has a memory or runs over any range: it would be drawn afresh at every sample".into(),
        )
    }

    fn no_table(&self) -> FormulaError {
        FormulaError("a function formula reads no table".into())
    }
}

/// Adds the operations that work `node` out to `ops` and gives the register its value is in.
pub(crate) fn emit<E: Emitter + ?Sized>(node: &Node, ops: &mut E) -> Result<u16, FormulaError> {
    fn put<E: Emitter + ?Sized>(ops: &mut E, op: Op) -> Result<u16, FormulaError> {
        ops.put(op)
    }
    if let Some(number) = constant(node) {
        return put(ops, Op::Number(number as f32));
    }
    match node {
        Node::Number(number) => put(ops, Op::Number(*number as f32)),
        Node::Variable(_) | Node::Named(..) => ops.leaf(node),
        Node::Calls(name, _) => Err(FormulaError(format!("{name} is called where it cannot be"))),
        Node::Places(..) => Err(FormulaError("a row and a column are only an array's place".into())),
        Node::Negated(inner) => {
            let a = emit(inner, ops)?;
            put(ops, Op::One(One::Negate, a))
        }
        Node::Not(inner) => {
            let a = emit(inner, ops)?;
            put(ops, Op::One(One::Not, a))
        }
        Node::Joined(sign, left, right) => {
            let a = emit(left, ops)?;
            // A square is the value times itself, and not a power.
            if *sign == Sign::Power && constant(right) == Some(2.0) {
                return put(ops, Op::Two(Two::Multiply, a, a));
            }
            let b = emit(right, ops)?;
            let kind = match sign {
                Sign::Add => Two::Add,
                Sign::Subtract => Two::Subtract,
                Sign::Multiply => Two::Multiply,
                Sign::Divide => Two::Divide,
                Sign::Modulo => Two::Modulo,
                Sign::Power => Two::Power,
                Sign::Less => Two::Less,
                Sign::Greater => Two::Greater,
                Sign::LessOrEqual => Two::LessOrEqual,
                Sign::GreaterOrEqual => Two::GreaterOrEqual,
                Sign::Equal => Two::Equal,
                Sign::NotEqual => Two::NotEqual,
                Sign::And => Two::And,
                Sign::Or => Two::Or,
            };
            put(ops, Op::Two(kind, a, b))
        }
        Node::Call(function, values) => {
            let mut registers = Vec::with_capacity(values.len());
            for value in values {
                registers.push(emit(value, ops)?);
            }
            let r = |n: usize| registers[n];
            let one = |ops: &mut E, kind: One| put(ops, Op::One(kind, r(0)));
            let two = |ops: &mut E, kind: Two| put(ops, Op::Two(kind, r(0), r(1)));
            match function {
                Function::Sin => one(ops, One::Sin),
                Function::Cos => one(ops, One::Cos),
                Function::Tan => one(ops, One::Tan),
                Function::Asin => one(ops, One::Asin),
                Function::Acos => one(ops, One::Acos),
                Function::Atan => one(ops, One::Atan),
                Function::Atan2 => two(ops, Two::Atan2),
                Function::Sinh => one(ops, One::Sinh),
                Function::Cosh => one(ops, One::Cosh),
                Function::Tanh => one(ops, One::Tanh),
                Function::Exp => one(ops, One::Exp),
                Function::Ln => one(ops, One::Ln),
                Function::Log2 => one(ops, One::Log2),
                Function::Log10 => one(ops, One::Log10),
                Function::Sqrt => one(ops, One::Sqrt),
                Function::Pow => two(ops, Two::Power),
                Function::Abs => one(ops, One::Abs),
                Function::Sign => one(ops, One::Sign),
                Function::Floor => one(ops, One::Floor),
                Function::Ceil => one(ops, One::Ceil),
                Function::Round => one(ops, One::Round),
                Function::Frac => one(ops, One::Frac),
                Function::Mod => two(ops, Two::Modulo),
                Function::Min | Function::Max => {
                    let kind = if *function == Function::Min { Two::Min } else { Two::Max };
                    let mut so_far = r(0);
                    for &next in &registers[1..] {
                        so_far = put(ops, Op::Two(kind, so_far, next))?;
                    }
                    Ok(so_far)
                }
                Function::Clamp => {
                    let raised = put(ops, Op::Two(Two::Max, r(0), r(1)))?;
                    put(ops, Op::Two(Two::Min, raised, r(2)))
                }
                Function::Lerp => {
                    let span = put(ops, Op::Two(Two::Subtract, r(1), r(0)))?;
                    let along = put(ops, Op::Two(Two::Multiply, span, r(2)))?;
                    put(ops, Op::Two(Two::Add, r(0), along))
                }
                Function::If => put(ops, Op::Choose(r(0), r(1), r(2))),
                Function::Db => one(ops, One::Db),
                Function::Rand => ops.rand(),
                Function::Wave
                | Function::Amp
                | Function::Phase
                | Function::Wave2
                | Function::Amp2
                | Function::Phase2 => Err(ops.no_table()),
            }
        }
    }
}

struct Reader {
    text: Vec<char>,
    at: usize,
    about: About,
    reads_wave: bool,
    reads_second: bool,
}

impl Reader {
    fn spaces(&mut self) {
        while self.text.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
    }

    fn rest(&self) -> String {
        self.text[self.at..].iter().collect()
    }

    /// Takes `sign` if it is next, after any spaces.
    fn takes(&mut self, sign: &str) -> bool {
        self.spaces();
        let sign: Vec<char> = sign.chars().collect();
        if self.text[self.at..].starts_with(&sign) {
            self.at += sign.len();
            true
        } else {
            false
        }
    }

    /// Takes the word `word` if it is next and is a whole word.
    fn takes_word(&mut self, word: &str) -> bool {
        self.spaces();
        let letters: Vec<char> = word.chars().collect();
        let after = self.at + letters.len();
        if self.text[self.at..].starts_with(&letters)
            && !self.text.get(after).is_some_and(|c| c.is_alphanumeric() || *c == '_')
        {
            self.at = after;
            true
        } else {
            false
        }
    }

    fn joined(sign: Sign, left: Node, right: Node) -> Node {
        Node::Joined(sign, Box::new(left), Box::new(right))
    }

    fn either(&mut self) -> Result<Node, FormulaError> {
        let mut left = self.both()?;
        while self.takes_word("or") {
            left = Self::joined(Sign::Or, left, self.both()?);
        }
        Ok(left)
    }

    fn both(&mut self) -> Result<Node, FormulaError> {
        let mut left = self.negation()?;
        while self.takes_word("and") {
            left = Self::joined(Sign::And, left, self.negation()?);
        }
        Ok(left)
    }

    fn negation(&mut self) -> Result<Node, FormulaError> {
        if self.takes_word("not") {
            return Ok(Node::Not(Box::new(self.negation()?)));
        }
        self.comparison()
    }

    fn comparison(&mut self) -> Result<Node, FormulaError> {
        let left = self.sum()?;
        // The longer signs first, so that <= is not taken for < and then =.
        for (text, sign) in [
            ("<=", Sign::LessOrEqual),
            (">=", Sign::GreaterOrEqual),
            ("==", Sign::Equal),
            ("!=", Sign::NotEqual),
            ("<>", Sign::NotEqual),
            ("<", Sign::Less),
            (">", Sign::Greater),
            ("=", Sign::Equal),
        ] {
            if self.takes(text) {
                return Ok(Self::joined(sign, left, self.sum()?));
            }
        }
        Ok(left)
    }

    fn sum(&mut self) -> Result<Node, FormulaError> {
        let mut left = self.product()?;
        loop {
            if self.takes("+") {
                left = Self::joined(Sign::Add, left, self.product()?);
            } else if self.takes("-") {
                left = Self::joined(Sign::Subtract, left, self.product()?);
            } else {
                return Ok(left);
            }
        }
    }

    fn product(&mut self) -> Result<Node, FormulaError> {
        let mut left = self.signed()?;
        loop {
            if self.takes("*") {
                left = Self::joined(Sign::Multiply, left, self.signed()?);
            } else if self.takes("/") {
                left = Self::joined(Sign::Divide, left, self.signed()?);
            } else if self.takes("%") {
                left = Self::joined(Sign::Modulo, left, self.signed()?);
            } else {
                return Ok(left);
            }
        }
    }

    fn signed(&mut self) -> Result<Node, FormulaError> {
        if self.takes("-") {
            return Ok(Node::Negated(Box::new(self.signed()?)));
        }
        if self.takes("+") {
            return self.signed();
        }
        self.power()
    }

    fn power(&mut self) -> Result<Node, FormulaError> {
        let base = self.single()?;
        if self.takes("^") {
            // To the right first, and a minus there belongs to the power: 2^-1, 2^3^2.
            return Ok(Self::joined(Sign::Power, base, self.signed()?));
        }
        Ok(base)
    }

    fn single(&mut self) -> Result<Node, FormulaError> {
        self.spaces();
        let Some(&next) = self.text.get(self.at) else {
            return Err(FormulaError("the formula ends where a value is wanted".into()));
        };
        if next == '(' {
            self.at += 1;
            let inside = self.either()?;
            if !self.takes(")") {
                return Err(FormulaError("a bracket is not closed".into()));
            }
            return Ok(inside);
        }
        if next.is_ascii_digit() || next == '.' {
            return self.number();
        }
        if next.is_alphabetic() {
            let start = self.at;
            while self.text.get(self.at).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
                self.at += 1;
            }
            let mut name: String = self.text[start..self.at].iter().collect();
            // A channel of code's, x.left or x.right.
            if self.about == About::Code {
                for side in [".left", ".right", ".re", ".im"] {
                    let letters: Vec<char> = side.chars().collect();
                    let after = self.at + letters.len();
                    if self.text[self.at..].starts_with(&letters)
                        && !self.text.get(after).is_some_and(|c| c.is_alphanumeric() || *c == '_')
                    {
                        self.at = after;
                        name.push_str(side);
                    }
                }
            }
            return self.named(&name);
        }
        Err(FormulaError(format!("a value is wanted at \"{}\"", self.rest())))
    }

    fn number(&mut self) -> Result<Node, FormulaError> {
        let start = self.at;
        let digits = |reader: &mut Self| {
            while reader.text.get(reader.at).is_some_and(char::is_ascii_digit) {
                reader.at += 1;
            }
        };
        digits(self);
        if self.text.get(self.at) == Some(&'.') {
            self.at += 1;
            digits(self);
        }
        // An exponent, only where digits follow: "2e" is 2 times e with a sign missing, not this.
        if self.text.get(self.at) == Some(&'e') {
            let mut after = self.at + 1;
            if matches!(self.text.get(after), Some('+' | '-')) {
                after += 1;
            }
            if self.text.get(after).is_some_and(char::is_ascii_digit) {
                self.at = after;
                digits(self);
            }
        }
        let written: String = self.text[start..self.at].iter().collect();
        written.parse().map(Node::Number).map_err(|_| FormulaError(format!("\"{written}\" is not a number")))
    }

    fn named(&mut self, name: &str) -> Result<Node, FormulaError> {
        self.spaces();
        let called = self.text.get(self.at) == Some(&'(');
        if !called {
            match name {
                "pi" => return Ok(Node::Number(PI)),
                "tau" => return Ok(Node::Number(TAU)),
                "e" => return Ok(Node::Number(E)),
                "rand" => return Ok(Node::Call(Function::Rand, Vec::new())),
                _ => {}
            }
            if let Some(&(_, variable)) = self.about.names().iter().find(|(n, _)| *n == name) {
                self.reads_wave |= variable == Variable::W;
                self.reads_second |= variable.is_second();
                return Ok(Node::Variable(variable));
            }
            if self.about == About::Code && !is_code_function(name) {
                return self.code_name(name);
            }
            if FUNCTIONS.iter().any(|(n, ..)| *n == name) {
                return Err(FormulaError(format!("{name} wants its values in brackets after it")));
            }
            let names: Vec<&str> = self.about.names().iter().map(|(n, _)| *n).collect();
            return Err(FormulaError(format!(
                "there is no {name} in {}; it has {}, and the numbers pi, tau, and e",
                self.about.words(),
                names.join(", ")
            )));
        }
        let Some(&(_, function, fewest, most)) = FUNCTIONS.iter().find(|(n, ..)| *n == name) else {
            if self.about == About::Code {
                return self.code_call(name);
            }
            return Err(FormulaError(format!("there is no function called {name}")));
        };
        if function.reads_table() && !self.about.has_table() {
            return Err(FormulaError(match self.about {
                About::Modes => {
                    format!("there is no {name} in a formula about modes; it has n, the mode's number, from 1")
                }
                About::Function => format!("there is no {name} in a function formula; it has x, the input"),
                About::Copies => {
                    format!(
                        "there is no {name} in a formula about copies; it has k, the copy, and m, the module, each from 1, and n, how many copies there are"
                    )
                }
                About::Code => format!("there is no {name} in code yet: it reads no table"),
                _ => format!("there is no {name} in a curve formula; it has t, from 0 to 1 along the segment"),
            }));
        }
        if function == Function::Wave && self.about != About::Wave {
            return Err(FormulaError(format!(
                "there is no wave in {}; amp and phase read the harmonics",
                self.about.words()
            )));
        }
        if function.is_second() && !matches!(self.about, About::Wave | About::Harmonics) {
            return Err(FormulaError(format!("there is no {name} in {}: it has no second table", self.about.words())));
        }
        if function == Function::Wave2 && self.about != About::Wave {
            return Err(FormulaError(format!(
                "there is no wave2 in {}; amp2 and phase2 read the second table's harmonics",
                self.about.words()
            )));
        }
        self.at += 1;
        let mut values = Vec::new();
        if !self.takes(")") {
            loop {
                values.push(self.either()?);
                if self.takes(")") {
                    break;
                }
                if !self.takes(",") {
                    return Err(FormulaError(format!("the bracket after {name} is not closed")));
                }
            }
        }
        if values.len() < fewest || values.len() > most {
            let wanted = if most == usize::MAX {
                format!("{fewest} values or more")
            } else if fewest == most {
                format!("{fewest} value{}", if fewest == 1 { "" } else { "s" })
            } else {
                format!("{fewest} or {most} values")
            };
            return Err(FormulaError(format!(
                "{name} takes {wanted}, and {} {} given",
                values.len(),
                if values.len() == 1 { "was" } else { "were" }
            )));
        }
        self.reads_wave |= function == Function::Wave;
        self.reads_second |= function.is_second();
        Ok(Node::Call(function, values))
    }
}

impl Reader {
    /// A call of a function the code defines, `f(a, b)`, its values read as any are.
    fn code_call(&mut self, name: &str) -> Result<Node, FormulaError> {
        self.at += 1;
        let mut values = Vec::new();
        if !self.takes(")") {
            loop {
                values.push(self.either()?);
                if self.takes(")") {
                    break;
                }
                if !self.takes(",") {
                    return Err(FormulaError(format!("the bracket after {name} is not closed")));
                }
            }
        }
        Ok(Node::Calls(name.into(), values))
    }

    /// A name of code's own, read now or at a sample in square brackets after it: `v`, or
    /// `v[n-1]`, the bracket an expression of `n` that the code makes sense of.
    fn code_name(&mut self, name: &str) -> Result<Node, FormulaError> {
        if !self.takes("[") {
            return Ok(Node::Named(name.into(), None));
        }
        let index = self.either()?;
        // An array of rows and columns, m[i, j].
        let index = if self.takes(",") { Node::Places(Box::new(index), Box::new(self.either()?)) } else { index };
        if !self.takes("]") {
            return Err(FormulaError(format!("the square bracket after {name} is not closed")));
        }
        Ok(Node::Named(name.into(), Some(Box::new(index))))
    }
}

fn truth(holds: bool) -> f64 {
    if holds { 1.0 } else { 0.0 }
}

fn value(node: &Node, scope: &dyn Scope) -> f64 {
    match node {
        Node::Number(number) => *number,
        Node::Variable(variable) => scope.variable(*variable),
        // Code's names and calls are made sense of by the code, and never worked out here.
        Node::Named(..) | Node::Calls(..) | Node::Places(..) => f64::NAN,
        Node::Negated(inner) => -value(inner, scope),
        Node::Not(inner) => truth(value(inner, scope) == 0.0),
        Node::Joined(sign, left, right) => {
            let (a, b) = (value(left, scope), value(right, scope));
            match sign {
                Sign::Add => a + b,
                Sign::Subtract => a - b,
                Sign::Multiply => a * b,
                Sign::Divide => a / b,
                Sign::Modulo => a - b * libm::floor(a / b),
                Sign::Power => libm::pow(a, b),
                Sign::Less => truth(a < b),
                Sign::Greater => truth(a > b),
                Sign::LessOrEqual => truth(a <= b),
                Sign::GreaterOrEqual => truth(a >= b),
                Sign::Equal => truth(a == b),
                Sign::NotEqual => truth(a != b),
                Sign::And => truth(a != 0.0 && b != 0.0),
                Sign::Or => truth(a != 0.0 || b != 0.0),
            }
        }
        Node::Call(function, values) => {
            let v = |n: usize| value(&values[n], scope);
            match function {
                Function::Sin => libm::sin(v(0)),
                Function::Cos => libm::cos(v(0)),
                Function::Tan => libm::tan(v(0)),
                Function::Asin => libm::asin(v(0)),
                Function::Acos => libm::acos(v(0)),
                Function::Atan => libm::atan(v(0)),
                Function::Atan2 => libm::atan2(v(0), v(1)),
                Function::Sinh => libm::sinh(v(0)),
                Function::Cosh => libm::cosh(v(0)),
                Function::Tanh => libm::tanh(v(0)),
                Function::Exp => libm::exp(v(0)),
                Function::Ln => libm::log(v(0)),
                Function::Log2 => libm::log2(v(0)),
                Function::Log10 => libm::log10(v(0)),
                Function::Sqrt => libm::sqrt(v(0)),
                Function::Pow => libm::pow(v(0), v(1)),
                Function::Abs => v(0).abs(),
                Function::Sign => {
                    let x = v(0);
                    if x > 0.0 {
                        1.0
                    } else if x < 0.0 {
                        -1.0
                    } else {
                        x
                    }
                }
                Function::Floor => libm::floor(v(0)),
                Function::Ceil => libm::ceil(v(0)),
                Function::Round => libm::round(v(0)),
                Function::Frac => {
                    let x = v(0);
                    x - libm::floor(x)
                }
                Function::Mod => {
                    let (a, b) = (v(0), v(1));
                    a - b * libm::floor(a / b)
                }
                Function::Min => (1..values.len()).fold(v(0), |least, n| least.min(v(n))),
                Function::Max => (1..values.len()).fold(v(0), |most, n| most.max(v(n))),
                Function::Clamp => v(0).max(v(1)).min(v(2)),
                Function::Lerp => {
                    let (a, b) = (v(0), v(1));
                    a + (b - a) * v(2)
                }
                Function::If => {
                    if v(0) != 0.0 {
                        v(1)
                    } else {
                        v(2)
                    }
                }
                Function::Db => libm::pow(10.0, v(0) / 20.0),
                Function::Rand => scope.random(),
                Function::Wave => scope.wave(v(0), (values.len() > 1).then(|| v(1))),
                Function::Amp => scope.amplitude(v(0), (values.len() > 1).then(|| v(1))),
                Function::Phase => scope.phase(v(0), (values.len() > 1).then(|| v(1))),
                Function::Wave2 => scope.second_wave(v(0), (values.len() > 1).then(|| v(1))),
                Function::Amp2 => scope.second_amplitude(v(0), (values.len() > 1).then(|| v(1))),
                Function::Phase2 => scope.second_phase(v(0), (values.len() > 1).then(|| v(1))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A formula as a program gives what the formula's tree gives, to single precision, for
    /// every function and sign a function formula may have, with x and m anywhere.
    #[test]
    fn a_program_is_the_formula() {
        struct At(f64, f64);
        impl Scope for At {
            fn variable(&self, variable: Variable) -> f64 {
                match variable {
                    Variable::X => self.0,
                    Variable::M => self.1,
                    _ => 0.0,
                }
            }
            fn wave(&self, _: f64, _: Option<f64>) -> f64 {
                0.0
            }
            fn amplitude(&self, _: f64, _: Option<f64>) -> f64 {
                0.0
            }
            fn phase(&self, _: f64, _: Option<f64>) -> f64 {
                0.0
            }
            fn random(&self) -> f64 {
                0.0
            }
        }
        for text in [
            "x",
            "x ^ 2",
            "0.0001 * 100 ^ x",
            "sin(tau * x) * 0.5 + 0.5",
            "max(abs(x), m * 0.9995)",
            "m + (x - m) * 0.01",
            "if(x < 0.5 and not m > 2, clamp(x * 3, -1, 1), lerp(m, x, 0.25))",
            "min(x, m, 0.3) + max(1, 2, x) % 0.7 - frac(x * 9) / (2 + sign(m))",
            "db(-6 * x) + log2(2 + x) + ln(3 + m) + log10(4) + sqrt(abs(m)) + exp(x / 4)",
            "atan2(x, m + 1) + tanh(x) + sinh(x) + cosh(m) + asin(x / 2) + acos(x / 2) + atan(m) + tan(x)",
            "floor(x * 7) + ceil(m * 7) + round(x * 7) + (x == m) + (x != m) + (x >= m) + (x <= m) + (x or m) + mod(x, 0.3)",
            "pi + e - 2 * 3",
        ] {
            let formula = Formula::parse(text, About::Function).unwrap();
            let program = formula.program().unwrap();
            let mut registers = vec![0.0f32; program.registers()];
            for (x, m) in [(0.0, 0.0), (0.25, -0.5), (-0.8, 1.75), (1.0, 0.3), (3.5, -4.0)] {
                let wanted = formula.value(&At(x, m)) as f32;
                let got = program.at(x as f32, m as f32, &mut registers);
                let near = (wanted - got).abs() <= 2e-5 * wanted.abs().max(1.0);
                assert!(
                    near || (wanted.is_nan() && got.is_nan()),
                    "{text} at x {x}, m {m}: {got}, and the formula {wanted}"
                );
            }
            // Those that hear the memory are after those that do not.
            assert_eq!(program.hears_memory(), text.contains('m') && !text.starts_with("pi"), "{text}");
        }
        assert_eq!(Formula::parse("2 * 3 + 1", About::Function).unwrap().program().unwrap().registers(), 1);
        assert!(Formula::parse("rand() * x", About::Function).unwrap().program().is_err());
    }

    /// A scope where x is 0.25, h is 3, and the table reads as its arguments.
    struct Fixed;

    impl Scope for Fixed {
        fn variable(&self, variable: Variable) -> f64 {
            match variable {
                Variable::X => 0.25,
                Variable::W => 0.5,
                Variable::H => 3.0,
                Variable::A => 0.125,
                Variable::Frame => 2.0,
                Variable::Frames => 4.0,
                _ => 0.0,
            }
        }
        fn wave(&self, phase: f64, frame: Option<f64>) -> f64 {
            phase + frame.unwrap_or(0.0)
        }
        fn amplitude(&self, harmonic: f64, frame: Option<f64>) -> f64 {
            harmonic * 10.0 + frame.unwrap_or(0.0)
        }
        fn phase(&self, harmonic: f64, _: Option<f64>) -> f64 {
            harmonic / 100.0
        }
        fn random(&self) -> f64 {
            0.75
        }
    }

    fn wave(text: &str) -> f64 {
        Formula::parse(text, About::Wave).unwrap().value(&Fixed)
    }

    fn harmonics(text: &str) -> f64 {
        Formula::parse(text, About::Harmonics).unwrap().value(&Fixed)
    }

    fn refused(text: &str, about: About) -> String {
        Formula::parse(text, about).unwrap_err().0
    }

    #[test]
    fn arithmetic_goes_in_the_order_of_mathematics() {
        assert_eq!(wave("1 + 2 * 3"), 7.0);
        assert_eq!(wave("(1 + 2) * 3"), 9.0);
        assert_eq!(wave("-2 ^ 2"), -4.0);
        assert_eq!(wave("2 ^ 3 ^ 2"), 512.0);
        assert_eq!(wave("2 ^ -1"), 0.5);
        assert_eq!(wave("10 - 4 - 3"), 3.0);
        assert_eq!(wave("7 % 4"), 3.0);
        assert_eq!(wave("-7 % 4"), 1.0);
        assert_eq!(wave("1.5e2 + .5"), 150.5);
        assert_eq!(wave("2 * e"), 2.0 * E);
    }

    #[test]
    fn names_and_functions_are_what_the_formula_is_about() {
        assert_eq!(wave("x"), 0.25);
        assert_eq!(wave("X * 4"), 1.0);
        assert!((wave("sin(tau * x)") - 1.0).abs() < 1e-12);
        assert_eq!(wave("w + wave(x) + wave(x, 3)"), 0.5 + 0.25 + 3.25);
        assert_eq!(harmonics("1 / h"), 1.0 / 3.0);
        assert_eq!(harmonics("amp(h - 1) + amp(1, 2)"), 20.0 + 12.0);
        assert_eq!(harmonics("phase(25)"), 0.25);
        assert_eq!(harmonics("frame / frames"), 0.5);
        assert_eq!(harmonics("rand + rand()"), 1.5);
        assert!(Formula::parse("w", About::Wave).unwrap().reads_wave());
        assert!(Formula::parse("wave(x * 2)", About::Wave).unwrap().reads_wave());
        assert!(!Formula::parse("x", About::Wave).unwrap().reads_wave());
    }

    #[test]
    fn comparisons_are_one_or_nothing_and_if_works_out_one_side() {
        assert_eq!(wave("x < 0.5"), 1.0);
        assert_eq!(wave("x >= 0.5"), 0.0);
        assert_eq!(wave("if(x < 0.5, 1, -1)"), 1.0);
        assert_eq!(harmonics("if(h % 2 == 1, 1 / h, 0)"), 1.0 / 3.0);
        assert_eq!(harmonics("if(mod(h, 2) = 0, 1 / h, 0)"), 0.0);
        assert_eq!(harmonics("h > 2 and h < 4"), 1.0);
        assert_eq!(harmonics("h < 2 or not h == 3"), 0.0);
        // Only the side given is worked out, so a division by nothing on the other does no harm.
        assert_eq!(wave("if(x == 0.25, 2, 1 / (x - 0.25))"), 2.0);
        assert_eq!(wave("min(3, 1, 2) + max(3, 1, 2) + clamp(5, 0, 1)"), 5.0);
        assert_eq!(wave("lerp(2, 4, 0.5) + sign(-3) + frac(1.25) + abs(-1)"), 3.25);
        assert!((wave("db(-6.0206)") - 0.5).abs() < 1e-5);
    }

    #[test]
    fn what_cannot_be_read_says_why() {
        assert_eq!(refused("", About::Wave), "the formula is empty");
        assert_eq!(refused("1 +", About::Wave), "the formula ends where a value is wanted");
        assert_eq!(refused("(1 + 2", About::Wave), "a bracket is not closed");
        assert_eq!(refused("1 + 2 )", About::Wave), "the formula makes sense as far as \")\"");
        assert_eq!(
            refused("h", About::Wave),
            "there is no h in a wave formula; it has x, u, w, frame, frames, z, w2, and the numbers pi, tau, and e"
        );
        assert_eq!(
            refused("x", About::Harmonics),
            "there is no x in a harmonics formula; it has h, r, a, p, frame, frames, z, a2, p2, and the numbers pi, tau, and e"
        );
        assert_eq!(refused("log(2)", About::Wave), "there is no function called log");
        assert_eq!(refused("sin(1, 2)", About::Wave), "sin takes 1 value, and 2 were given");
        assert_eq!(refused("atan2(1)", About::Wave), "atan2 takes 2 values, and 1 was given");
        assert_eq!(refused("sin", About::Wave), "sin wants its values in brackets after it");
        assert_eq!(
            refused("wave(0.5)", About::Harmonics),
            "there is no wave in a harmonics formula; amp and phase read the harmonics"
        );
        assert_eq!(refused("2 * * 3", About::Wave), "a value is wanted at \"* 3\"");
        assert_eq!(
            refused("brightness", About::Wave),
            "there is no brightness in a wave formula; it has x, u, w, frame, frames, z, w2, and the numbers pi, tau, and e"
        );
        assert!(Formula::parse("brightness / peak", About::Frame).is_ok());
    }
}
