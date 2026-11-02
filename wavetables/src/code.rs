//! Code: the code module's language, statements of the formula language (formula.rs) run in
//! order once a sample, compiled to code the audio thread runs (`calmsynth_dsp::code`).
//!
//! What a piece of code names is declared beside it ([`Declared`]): its inputs, read only; its
//! states, kept from sample to sample; and its outputs, states that are given out. Each keeps a
//! history of so many samples. A name assigned and not declared is the code's own, worked out
//! afresh each sample.
//!
//! * A statement is a name, `=`, and a value, as `y = y + 0.5 * (x - y)`; or `+=`, `-=`, `*=`, or
//!   `/=`, as `y += x / 4`. Statements are one to a line, or several separated by `;`, and
//!   anything from a `#` to the end of its line is a comment.
//! * A state or output read before anything assigns it at a sample is what it was at the end of
//!   the sample before, so `phase = frac(phase + 440 / sr)` turns. One of the code's own must be
//!   assigned before it is read.
//! * `v[n-k]` is v so many samples back, within its history, for an input, a state, or an
//!   output; `v[n]` is v now. k may be any constant whole number: `y[n-2]`, `x[n-k-1]` in a
//!   loop.
//! * `for k in 0..8`, its statements, and `end` repeat the statements once for each whole
//!   number from the first up to but not including the second, with k as that number. The
//!   loop is unrolled as it is compiled, so the code has no jumps.
//! * `sr` is the sample rate, in hertz, and `pi`, `tau`, and `e` the numbers, as in formulas;
//!   the functions are a formula's, without `rand` or those that read a table.
//!
//! Names are of letters, digits, and `_`, beginning with a letter, and of either case.

use std::collections::{HashMap, HashSet};
use std::fmt;

use calmsynth_dsp::code::{Code, Op as CodeOp, State};
use calmsynth_dsp::program::Op;

use crate::formula::{Emitter, FormulaError, Node, Sign, code_expression, constant, emit};

/// What a declared name is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Read only: what comes into the module.
    Input,
    /// Kept from sample to sample.
    State,
    /// A state given out by the module.
    Output,
}

/// A name the code may use, and how many samples back it may be read: 0 for none, which a
/// state or an output takes as 1, since it is always what it was at the sample before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declared {
    pub name: String,
    pub kind: Kind,
    pub history: u16,
}

impl Declared {
    pub fn new(name: &str, kind: Kind, history: u16) -> Self {
        Self { name: name.into(), kind, history }
    }
}

/// Why code could not be compiled, in words to be spoken, and the line it is about, from 1,
/// where it is about one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodeError {
    pub line: Option<usize>,
    pub words: String,
}

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "line {line}: {}", self.words),
            None => f.write_str(&self.words),
        }
    }
}

impl std::error::Error for CodeError {}

/// Names that cannot be declared or assigned, being the language's own.
const RESERVED: &[&str] = &["pi", "tau", "e", "sr", "n", "rand", "for", "in", "end", "and", "or", "not"];

/// The most times all of a piece of code's loops may repeat, together.
const MOST_REPEATS: usize = 65_536;

enum Statement {
    Assign { line: usize, name: String, how: Option<Sign>, value: Node },
    For { line: usize, name: String, from: Node, to: Node, body: Vec<Statement> },
}

/// Compiles `text` with the names `declared`, or says in words why it cannot be.
pub fn compile(text: &str, declared: &[Declared]) -> Result<Code, CodeError> {
    let declared = check_declared(declared)?;
    let statements = read(&text.to_lowercase())?;
    let mut assigned = HashSet::new();
    gather_assigned(&statements, &mut assigned);
    let mut lowering = Lowering {
        ops: Vec::new(),
        declared: &declared,
        inputs: HashMap::new(),
        states: HashMap::new(),
        now: HashMap::new(),
        counts: Vec::new(),
        assigned,
        line: 0,
        leaves: HashMap::new(),
        repeats: 0,
    };
    let (mut input_histories, mut states, mut outputs) = (Vec::new(), Vec::new(), Vec::new());
    for d in &declared {
        match d.kind {
            Kind::Input => {
                lowering.inputs.insert(d.name.clone(), input_histories.len() as u16);
                input_histories.push(d.history);
            }
            Kind::State | Kind::Output => {
                if d.kind == Kind::Output {
                    outputs.push(states.len() as u16);
                }
                lowering.states.insert(d.name.clone(), states.len() as u16);
                states.push(State { history: d.history.max(1), from: 0 });
            }
        }
    }
    lowering.statements(&statements)?;
    // Each state is written from what it was last assigned, or from itself where it was not.
    lowering.line = 0;
    for d in declared.iter().filter(|d| d.kind != Kind::Input) {
        let register = lowering.read_now(&d.name).map_err(|e| lowering.at_line(e))?;
        states[usize::from(lowering.states[&d.name])].from = register;
    }
    let (ops, moved) = in_order(lowering.ops);
    for state in &mut states {
        state.from = moved[usize::from(state.from)];
    }
    Code::new(ops, input_histories, states, outputs).ok_or_else(|| CodeError {
        line: None,
        words: "the code is too long to play once its loops are unrolled".into(),
    })
}

/// The declarations, their names in lower case, or why they cannot be.
fn check_declared(declared: &[Declared]) -> Result<Vec<Declared>, CodeError> {
    let refuse = |words: String| Err(CodeError { line: None, words });
    let mut seen = HashSet::new();
    let mut checked = Vec::with_capacity(declared.len());
    for d in declared {
        let name = d.name.trim().to_lowercase();
        let mut letters = name.chars();
        if !letters.next().is_some_and(char::is_alphabetic) || !letters.all(|c| c.is_alphanumeric() || c == '_') {
            return refuse(format!(
                "\"{}\" cannot be a name: a name is letters, digits, and _, beginning with a letter",
                d.name
            ));
        }
        if RESERVED.contains(&name.as_str()) || crate::formula::is_code_function(&name) {
            return refuse(format!("{name} cannot be a name: it is the language's own"));
        }
        if !seen.insert(name.clone()) {
            return refuse(format!("{name} is declared twice"));
        }
        checked.push(Declared { name, kind: d.kind, history: d.history });
    }
    Ok(checked)
}

/// Reads the text into statements, loops holding theirs.
fn read(text: &str) -> Result<Vec<Statement>, CodeError> {
    // The statements being gathered: the code's, and each open loop's with its beginning.
    let mut open: Vec<(Vec<Statement>, Option<(usize, String, Node, Node)>)> = vec![(Vec::new(), None)];
    for (number, line) in text.lines().enumerate() {
        let number = number + 1;
        let err = |words: String| CodeError { line: Some(number), words };
        let formula = |e: FormulaError| err(e.0);
        let line = line.split('#').next().unwrap_or("");
        for statement in line.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            if statement == "end" {
                if open.len() == 1 {
                    return Err(err("end has no loop to close".into()));
                }
                let (body, begun) = open.pop().unwrap();
                let (line, name, from, to) = begun.unwrap();
                open.last_mut().unwrap().0.push(Statement::For { line, name, from, to, body });
                continue;
            }
            if let Some(rest) = word_after(statement, "for") {
                let how = "a loop is written for k in 0..8";
                let (name, rest) = name_at(rest).ok_or_else(|| err(how.into()))?;
                let range = word_after(rest.trim_start(), "in").ok_or_else(|| err(how.into()))?;
                let (from, to) = range.split_once("..").ok_or_else(|| err(how.into()))?;
                let from = code_expression(from).map_err(formula)?;
                let to = code_expression(to).map_err(formula)?;
                open.push((Vec::new(), Some((number, name.into(), from, to))));
                continue;
            }
            let (name, rest) = name_at(statement)
                .ok_or_else(|| err(format!("a statement is a name, =, and a value, and \"{statement}\" is not")))?;
            let rest = rest.trim_start();
            let (how, value) = [
                ("+=", Some(Sign::Add)),
                ("-=", Some(Sign::Subtract)),
                ("*=", Some(Sign::Multiply)),
                ("/=", Some(Sign::Divide)),
            ]
            .into_iter()
            .find_map(|(sign, how)| rest.strip_prefix(sign).map(|value| (how, value)))
            .or_else(|| rest.strip_prefix('=').filter(|value| !value.starts_with('=')).map(|value| (None, value)))
            .ok_or_else(|| err(format!("a statement is a name, =, and a value, and \"{statement}\" is not")))?;
            let value = code_expression(value).map_err(formula)?;
            open.last_mut().unwrap().0.push(Statement::Assign { line: number, name: name.into(), how, value });
        }
    }
    if open.len() > 1 {
        let (_, begun) = open.pop().unwrap();
        let (line, name, ..) = begun.unwrap();
        return Err(CodeError { line: Some(line), words: format!("the loop of {name} is not closed by end") });
    }
    Ok(open.pop().unwrap().0)
}

/// What follows `word` at the start of `text`, where it is a whole word there.
fn word_after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then_some(rest)
}

/// The name at the start of `text`, and what follows it.
fn name_at(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    if !text.starts_with(char::is_alphabetic) {
        return None;
    }
    let end = text.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(text.len());
    Some((&text[..end], &text[end..]))
}

fn gather_assigned(statements: &[Statement], into: &mut HashSet<String>) {
    for statement in statements {
        match statement {
            Statement::Assign { name, .. } => {
                into.insert(name.clone());
            }
            Statement::For { body, .. } => gather_assigned(body, into),
        }
    }
}

/// A node with every loop's count put in as its number.
fn with_counts(node: &Node, counts: &[(String, f64)]) -> Node {
    let again = |node: &Node| Box::new(with_counts(node, counts));
    match node {
        Node::Named(name, None) => match counts.iter().rev().find(|(count, _)| count == name) {
            Some(&(_, value)) => Node::Number(value),
            None => node.clone(),
        },
        Node::Named(name, Some(back)) => Node::Named(name.clone(), Some(again(back))),
        Node::Number(_) | Node::Variable(_) => node.clone(),
        Node::Negated(inner) => Node::Negated(again(inner)),
        Node::Not(inner) => Node::Not(again(inner)),
        Node::Joined(sign, left, right) => Node::Joined(*sign, again(left), again(right)),
        Node::Call(function, values) => Node::Call(*function, values.iter().map(|v| with_counts(v, counts)).collect()),
    }
}

/// A leaf's operation, by which it is made once only.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Leaf {
    Rate,
    Input(u16),
    InputPast(u16, u16),
    Past(u16, u16),
}

struct Lowering<'a> {
    ops: Vec<CodeOp>,
    declared: &'a [Declared],
    inputs: HashMap<String, u16>,
    states: HashMap<String, u16>,
    /// The register of each name's value now, where it has been assigned at this sample.
    now: HashMap<String, u16>,
    /// The loops' counts, innermost last.
    counts: Vec<(String, f64)>,
    /// Every name assigned anywhere in the code.
    assigned: HashSet<String>,
    /// The line being compiled, or 0 for none.
    line: usize,
    leaves: HashMap<Leaf, u16>,
    repeats: usize,
}

impl Lowering<'_> {
    fn err(&self, words: String) -> FormulaError {
        FormulaError(words)
    }

    fn at_line(&self, e: FormulaError) -> CodeError {
        CodeError { line: (self.line > 0).then_some(self.line), words: e.0 }
    }

    fn history(&self, name: &str) -> u16 {
        let d = self.declared.iter().find(|d| d.name == name).unwrap();
        if d.kind == Kind::Input { d.history } else { d.history.max(1) }
    }

    fn statements(&mut self, statements: &[Statement]) -> Result<(), CodeError> {
        for statement in statements {
            match statement {
                Statement::Assign { line, name, how, value } => {
                    self.line = *line;
                    self.assign(name, *how, value).map_err(|e| self.at_line(e))?;
                }
                Statement::For { line, name, from, to, body } => {
                    self.line = *line;
                    let (from, to) = self.range(name, from, to).map_err(|e| self.at_line(e))?;
                    for count in from..to {
                        self.repeats += 1;
                        if self.repeats > MOST_REPEATS {
                            return Err(CodeError {
                                line: Some(*line),
                                words: format!("the loops repeat more than {MOST_REPEATS} times in all"),
                            });
                        }
                        self.counts.push((name.clone(), count as f64));
                        self.statements(body)?;
                        self.counts.pop();
                    }
                }
            }
        }
        Ok(())
    }

    fn range(&self, name: &str, from: &Node, to: &Node) -> Result<(i64, i64), FormulaError> {
        if self.inputs.contains_key(name) || self.states.contains_key(name) || self.assigned.contains(name) {
            return Err(self.err(format!("{name} is already a name in this code, and cannot also be a loop's count")));
        }
        if RESERVED.contains(&name) || self.counts.iter().any(|(count, _)| count == name) {
            return Err(self.err(format!("{name} cannot be a loop's count here")));
        }
        let whole = |node: &Node, which: &str| {
            constant(&with_counts(node, &self.counts))
                .filter(|v| v.fract() == 0.0 && v.abs() < 1e9)
                .map(|v| v as i64)
                .ok_or_else(|| self.err(format!("the loop's {which} is not a constant whole number")))
        };
        Ok((whole(from, "first number")?, whole(to, "last number")?))
    }

    fn assign(&mut self, name: &str, how: Option<Sign>, value: &Node) -> Result<(), FormulaError> {
        if self.inputs.contains_key(name) {
            return Err(self.err(format!("{name} is an input, and is read only")));
        }
        if self.counts.iter().any(|(count, _)| count == name) {
            return Err(self.err(format!("{name} is a loop's count, and cannot be assigned")));
        }
        if RESERVED.contains(&name) || crate::formula::is_code_function(name) {
            return Err(self.err(format!("{name} is the language's own, and cannot be assigned")));
        }
        let value = with_counts(value, &self.counts);
        let mut register = emit(&value, self)?;
        if let Some(sign) = how {
            let before = self.read_now(name)?;
            let kind = match sign {
                Sign::Add => calmsynth_dsp::program::Two::Add,
                Sign::Subtract => calmsynth_dsp::program::Two::Subtract,
                Sign::Multiply => calmsynth_dsp::program::Two::Multiply,
                _ => calmsynth_dsp::program::Two::Divide,
            };
            register = self.put(Op::Two(kind, before, register))?;
        }
        self.now.insert(name.into(), register);
        Ok(())
    }

    /// The register of a name's value now.
    fn read_now(&mut self, name: &str) -> Result<u16, FormulaError> {
        if let Some(&register) = self.now.get(name) {
            return Ok(register);
        }
        if let Some(&input) = self.inputs.get(name) {
            return self.leaf_op(Leaf::Input(input));
        }
        if let Some(&state) = self.states.get(name) {
            return self.leaf_op(Leaf::Past(state, 1));
        }
        if name == "sr" {
            return self.leaf_op(Leaf::Rate);
        }
        if name == "n" {
            return Err(self.err("n is the sample now, and is only written in square brackets, as in x[n-1]".into()));
        }
        if self.assigned.contains(name) {
            return Err(self.err(format!("{name} is read before anything assigns it")));
        }
        Err(self.err(format!("there is no {name}: nothing is declared or assigned by that name")))
    }

    fn leaf_op(&mut self, leaf: Leaf) -> Result<u16, FormulaError> {
        if let Some(&register) = self.leaves.get(&leaf) {
            return Ok(register);
        }
        let op = match leaf {
            Leaf::Rate => CodeOp::Rate,
            Leaf::Input(input) => CodeOp::Input(input),
            Leaf::InputPast(input, back) => CodeOp::InputPast(input, back),
            Leaf::Past(state, back) => CodeOp::Past(state, back),
        };
        let register = self.push(op)?;
        self.leaves.insert(leaf, register);
        Ok(register)
    }

    fn push(&mut self, op: CodeOp) -> Result<u16, FormulaError> {
        if self.ops.len() >= usize::from(u16::MAX) {
            return Err(self.err("the code is too long to play once its loops are unrolled".into()));
        }
        self.ops.push(op);
        Ok((self.ops.len() - 1) as u16)
    }
}

impl Emitter for Lowering<'_> {
    fn put(&mut self, op: Op) -> Result<u16, FormulaError> {
        let op = match op {
            Op::Number(number) => CodeOp::Number(number),
            Op::One(kind, a) => CodeOp::One(kind, a),
            Op::Two(kind, a, b) => CodeOp::Two(kind, a, b),
            Op::Choose(a, b, c) => CodeOp::Choose(a, b, c),
            Op::X | Op::M => unreachable!("code has names of its own, not x and m"),
        };
        self.push(op)
    }

    fn leaf(&mut self, node: &Node) -> Result<u16, FormulaError> {
        let Node::Named(name, back) = node else {
            unreachable!("code has names of its own, not a formula's variables");
        };
        let back = match back {
            None => 0,
            Some(index) => {
                // The index at n = 0 and n = 1: n less a constant whole number, or not.
                let at = |n: f64| constant(&with_counts(index, &[("n".into(), n)]));
                let how = || {
                    self.err(format!(
                        "the sample {name} is read at is n less a constant whole number, as in {name}[n-1]"
                    ))
                };
                let (Some(at0), Some(at1)) = (at(0.0), at(1.0)) else {
                    return Err(how());
                };
                if at1 - at0 != 1.0 || at0.fract() != 0.0 || at0 < -f64::from(u16::MAX) {
                    return Err(how());
                }
                if at0 > 0.0 {
                    return Err(self.err(format!("{name}[n+{at0}] is in the future, which cannot be read")));
                }
                (-at0) as u16
            }
        };
        if back == 0 {
            return self.read_now(name);
        }
        let reach = |history: u16| {
            if back > history {
                Err(self.err(format!(
                    "{name} keeps {history} sample{} of history, and {name}[n-{back}] reaches further back",
                    if history == 1 { "" } else { "s" }
                )))
            } else {
                Ok(())
            }
        };
        if let Some(&input) = self.inputs.get(name) {
            reach(self.history(name))?;
            return self.leaf_op(Leaf::InputPast(input, back));
        }
        if let Some(&state) = self.states.get(name) {
            reach(self.history(name))?;
            return self.leaf_op(Leaf::Past(state, back));
        }
        if name == "sr" {
            return Err(self.err("sr is the sample rate, and has no history".into()));
        }
        if self.assigned.contains(name) {
            return Err(self.err(format!(
                "{name} is not declared, so it keeps no history; declare it as a state to read {name}[n-{back}]"
            )));
        }
        Err(self.err(format!("there is no {name}: nothing is declared or assigned by that name")))
    }

    fn no_rand(&self) -> FormulaError {
        self.err("code has no rand: it would be drawn afresh at every sample, and differently every time".into())
    }

    fn no_table(&self) -> FormulaError {
        self.err("code reads no table yet".into())
    }
}

/// The operations with those that hear no state first, each kind in the order made, and where
/// each register went.
fn in_order(ops: Vec<CodeOp>) -> (Vec<CodeOp>, Vec<u16>) {
    let mut hears = vec![false; ops.len()];
    for at in 0..ops.len() {
        hears[at] = match ops[at] {
            CodeOp::Past(..) => true,
            CodeOp::Number(_) | CodeOp::Rate | CodeOp::Input(_) | CodeOp::InputPast(..) => false,
            CodeOp::One(_, a) => hears[usize::from(a)],
            CodeOp::Two(_, a, b) => hears[usize::from(a)] || hears[usize::from(b)],
            CodeOp::Choose(a, b, c) => hears[usize::from(a)] || hears[usize::from(b)] || hears[usize::from(c)],
        };
    }
    let order: Vec<usize> =
        (0..ops.len()).filter(|&at| !hears[at]).chain((0..ops.len()).filter(|&at| hears[at])).collect();
    let mut moved = vec![0u16; ops.len()];
    for (now, &was) in order.iter().enumerate() {
        moved[was] = now as u16;
    }
    let m = |register: u16| moved[usize::from(register)];
    let ops = order
        .iter()
        .map(|&was| match ops[was] {
            CodeOp::One(kind, a) => CodeOp::One(kind, m(a)),
            CodeOp::Two(kind, a, b) => CodeOp::Two(kind, m(a), m(b)),
            CodeOp::Choose(a, b, c) => CodeOp::Choose(m(a), m(b), m(c)),
            plain => plain,
        })
        .collect();
    (ops, moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use calmsynth_dsp::code::Memory;
    use calmsynth_dsp::program::SPAN;

    const RATE: f32 = 48_000.0;

    /// Runs code of one input and one output over `x` in pieces of `cut`.
    fn run(code: &Code, x: &[f32], cut: usize) -> Vec<f32> {
        let mut memory = Memory::new(code);
        let mut registers = vec![0.0; code.registers() * SPAN];
        let mut out = vec![0.0; x.len()];
        for (x, out) in x.chunks(cut).zip(out.chunks_mut(cut)) {
            if code.inputs() == 1 {
                code.run(&[x], &mut [out], x.len(), RATE, &mut memory, &mut registers);
            } else {
                code.run(&[], &mut [out], x.len(), RATE, &mut memory, &mut registers);
            }
        }
        out
    }

    fn signal() -> Vec<f32> {
        (0..100).map(|k| libm::sinf(k as f32 * 0.37) + if k % 23 < 4 { 0.5 } else { 0.0 }).collect()
    }

    fn refused(text: &str, declared: &[Declared]) -> String {
        compile(text, declared).unwrap_err().to_string()
    }

    fn x_and_y(x_history: u16, y_history: u16) -> Vec<Declared> {
        vec![Declared::new("x", Kind::Input, x_history), Declared::new("y", Kind::Output, y_history)]
    }

    #[test]
    fn a_one_pole_is_its_difference_equation_in_any_spans() {
        let code = compile("y = y + 0.5 * (x - y)", &x_and_y(0, 1)).unwrap();
        let x = signal();
        let mut y = 0.0f32;
        let expected: Vec<f32> = x
            .iter()
            .map(|&x| {
                y = y + 0.5 * (x - y);
                y
            })
            .collect();
        for cut in [1, 5, 32] {
            assert_eq!(run(&code, &x, cut), expected, "in pieces of {cut}");
        }
    }

    #[test]
    fn a_biquad_is_written_as_a_textbook_writes_it() {
        let text = "# a low pass, its coefficients worked out beforehand\n\
                    y = 0.2*x + 0.4*x[n-1] + 0.2*x[n-2] - -0.3*y[n-1] - 0.1*y[n-2]";
        let code = compile(text, &x_and_y(2, 2)).unwrap();
        let x = signal();
        let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let expected: Vec<f32> = x
            .iter()
            .map(|&x0| {
                let y0 = 0.2 * x0 + 0.4 * x1 + 0.2 * x2 - -0.3 * y1 - 0.1 * y2;
                (x2, x1, y2, y1) = (x1, x0, y1, y0);
                y0
            })
            .collect();
        for cut in [1, 5, 32] {
            assert_eq!(run(&code, &x, cut), expected, "in pieces of {cut}");
        }
    }

    #[test]
    fn a_state_turns_by_the_sample_rate_and_the_code_names_its_own() {
        let text = "phase = frac(phase + 440 / sr)\nhalf = sin(tau * phase) * 0.5; out = half + half";
        let declared = [Declared::new("phase", Kind::State, 0), Declared::new("out", Kind::Output, 0)];
        let code = compile(text, &declared).unwrap();
        let mut phase = 0.0f32;
        let expected: Vec<f32> = (0..100)
            .map(|_| {
                let turned = phase + 440.0 / RATE;
                phase = turned - libm::floorf(turned);
                let half = libm::sinf(std::f32::consts::TAU * phase) * 0.5;
                half + half
            })
            .collect();
        assert_eq!(run(&code, &[0.0; 100], 32), expected);
    }

    #[test]
    fn a_loop_is_unrolled_with_its_count_as_a_number() {
        let text = "y = 0\nfor k in 0..4\n  y += x[n-k] / 4\nend";
        let code = compile(text, &x_and_y(3, 1)).unwrap();
        // Nothing here hears a state: it is all run a span at a time.
        assert_eq!(code.hears_state_from(), code.registers());
        let x = signal();
        let at = |k: usize, back: usize| if k >= back { x[k - back] } else { 0.0 };
        let expected: Vec<f32> =
            (0..x.len()).map(|k| 0.0 + at(k, 0) / 4.0 + at(k, 1) / 4.0 + at(k, 2) / 4.0 + at(k, 3) / 4.0).collect();
        for cut in [1, 5, 32] {
            assert_eq!(run(&code, &x, cut), expected, "in pieces of {cut}");
        }
        // Loops within loops, a count reaching back.
        let text = "y = 0\nfor a in 0..2\nfor b in 0..2\ny += x[n-a-b]\nend\nend";
        let code = compile(text, &x_and_y(2, 1)).unwrap();
        let expected: Vec<f32> = (0..x.len()).map(|k| 0.0 + at(k, 0) + at(k, 1) + at(k, 1) + at(k, 2)).collect();
        assert_eq!(run(&code, &x, 32), expected);
    }

    #[test]
    fn what_cannot_be_compiled_says_why_and_where() {
        let d = x_and_y(2, 2);
        assert_eq!(refused("x = 1", &d), "line 1: x is an input, and is read only");
        assert_eq!(refused("y = z", &d), "line 1: there is no z: nothing is declared or assigned by that name");
        assert_eq!(refused("y = 1\ny = t\nt = 2", &d), "line 2: t is read before anything assigns it");
        assert_eq!(refused("y = y[n-3]", &d), "line 1: y keeps 2 samples of history, and y[n-3] reaches further back");
        assert_eq!(
            refused("t = 1\ny = t[n-1]", &d),
            "line 2: t is not declared, so it keeps no history; declare it as a state to read t[n-1]"
        );
        assert_eq!(refused("y = x[n+1]", &d), "line 1: x[n+1] is in the future, which cannot be read");
        assert_eq!(
            refused("y = x[2*n]", &d),
            "line 1: the sample x is read at is n less a constant whole number, as in x[n-1]"
        );
        assert_eq!(
            refused("y = n", &d),
            "line 1: n is the sample now, and is only written in square brackets, as in x[n-1]"
        );
        assert_eq!(refused("for k in 0..4\ny = k", &d), "line 1: the loop of k is not closed by end");
        assert_eq!(refused("y = 1\nend", &d), "line 2: end has no loop to close");
        assert_eq!(refused("y = 1\n\ny = 1 +", &d), "line 3: the formula ends where a value is wanted");
        assert_eq!(
            refused("y = rand", &d),
            "line 1: code has no rand: it would be drawn afresh at every sample, and differently every time"
        );
        assert_eq!(
            refused("for k in 0..x\ny = k\nend", &d),
            "line 1: the loop's last number is not a constant whole number"
        );
        assert_eq!(refused("y == 1", &d), "line 1: a statement is a name, =, and a value, and \"y == 1\" is not");
        assert_eq!(
            refused("y = 1", &[Declared::new("sin", Kind::State, 1)]),
            "sin cannot be a name: it is the language's own"
        );
        assert_eq!(
            refused("y = 1", &[Declared::new("y", Kind::State, 1), Declared::new("Y", Kind::Output, 1)]),
            "y is declared twice"
        );
    }

    /// A survey: what a sample costs through compiled code.
    /// `cargo test -p calmsynth-wavetables --release survey_code -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn survey_code_cost() {
        use std::time::Instant;
        let time = |name: &str, text: &str, declared: &[Declared]| {
            let code = compile(text, declared).unwrap();
            let x: Vec<f32> = (0..SPAN).map(|k| k as f32 / SPAN as f32).collect();
            let mut memory = Memory::new(&code);
            let mut registers = vec![0.0; code.registers() * SPAN];
            let (mut out, mut sum, spans) = (vec![0.0; SPAN], 0.0f32, 200_000);
            let started = Instant::now();
            for _ in 0..spans {
                code.run(&[std::hint::black_box(&x)], &mut [&mut out], SPAN, RATE, &mut memory, &mut registers);
                sum += out[SPAN - 1];
            }
            let each = started.elapsed().as_nanos() as f64 / (spans * SPAN) as f64;
            println!(
                "{name}: {each:.2} ns a sample, {} operations, {} a sample at a time ({sum})",
                code.registers(),
                code.registers() - code.hears_state_from()
            );
        };
        time("one pole", "y = y + 0.5 * (x - y)", &x_and_y(0, 1));
        time("biquad", "y = 0.2*x + 0.4*x[n-1] + 0.2*x[n-2] + 0.3*y[n-1] - 0.1*y[n-2]", &x_and_y(2, 2));
        time("moving average of 16", "y = 0\nfor k in 0..16\ny += x[n-k] / 16\nend", &x_and_y(15, 1));
        let declared = [
            Declared::new("x", Kind::Input, 0),
            Declared::new("phase", Kind::State, 0),
            Declared::new("y", Kind::Output, 0),
        ];
        time("sine oscillator", "phase = frac(phase + 440 / sr)\ny = sin(tau * phase)", &declared);
    }
}
