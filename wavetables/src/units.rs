//! Units for code (code.rs): what each value is measured in, checked as the code is compiled,
//! and the few conversions made where nothing else could be meant. Nothing here runs: a value's
//! unit is known before the code plays, and a conversion is the operations it would have been
//! written as.
//!
//! A linear unit is a power of time, a power of length, and what it turns through: a plain
//! number (a gain, a count of samples) is time and length to the power 0; seconds are time to
//! 1, and hertz to -1, turning through cycles, so that hertz times seconds is cycles and a
//! frequency over `sr`, the sample rate, in hertz alone, is the cycles of a sample; metres are
//! length to 1, and metres per second, a speed, length to 1 and time to -1, so that a length
//! over a speed is a time. An angle is in cycles, as a phase turns from 0 to 1, or in
//! radians, tau to a cycle, as sin and cos take; a plain number joins either, and they meet
//! only by tau: a number written that is a whole share of pi, as tau, 2 * pi, or pi / 2,
//! multiplying cycles makes radians, and dividing radians makes cycles. Two logarithmic units
//! stand apart: dB, a level, and semitones, an interval of pitch. A number written in the
//! code takes whatever unit it meets.
//!
//! * Adding, subtracting, comparing, and choosing between are of values of one unit.
//! * Multiplying and dividing add and take away powers of time; a power by a whole constant
//!   multiplies it, and a square root halves it where it is even. A number written over a
//!   value, as 440 / sr, is taken to be in whatever unit it needs, and the quotient in any.
//! * A function of an angle or a growth, `sin`, `exp`, `ln`, `tanh`, and their kin, takes a plain
//!   number and gives one; `sin`, `cos`, and `tan` refuse cycles, and `asin`, `acos`, `atan`,
//!   and `atan2` give radians.
//! * dB add to dB, and are scaled by a number written in the code. Multiplied by any other value,
//!   or assigned to a gain, they are taken as the gain they are, 10 ^ (dB / 20); a plain number
//!   assigned to dB is taken as the dB it is, 20 log10. Semitones likewise, as the ratio of
//!   frequencies they are, 2 ^ (semitones / 12). Each such conversion is listed, by its line.
//! * A place a delay line is read at, `d[n - t]`, is counted in samples, a plain number.

use std::collections::{BTreeSet, HashMap};

use crate::formula::{FormulaError, Function, Node, Sign, function_name};

/// What a value is measured in, as the code reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Hz,
    Seconds,
    /// A count of samples: a plain number to the checks, said as samples.
    Samples,
    Db,
    /// A plain number that dB are converted to.
    Gain,
    Semitones,
    /// Turns, as a phase goes from 0 to 1, and the same turns as an angle, tau of them to a
    /// cycle, as sin and cos take.
    Cycles,
    Radians,
    /// A length, and a speed, as of sound through the air, some 343 metres per second.
    Metres,
    MetresPerSecond,
    /// What an input may come in as only: milliseconds, read as seconds; octaves and cents,
    /// read as a ratio of frequencies, or cents as semitones; degrees, read as cycles or
    /// radians; and centimetres and millimetres, read as metres.
    Milliseconds,
    Octaves,
    Cents,
    Degrees,
    Centimetres,
    Millimetres,
}

impl Unit {
    pub fn words(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Hz => "hz",
            Self::Seconds => "seconds",
            Self::Samples => "samples",
            Self::Db => "db",
            Self::Gain => "gain",
            Self::Semitones => "semitones",
            Self::Cycles => "cycles",
            Self::Radians => "radians",
            Self::Metres => "metres",
            Self::MetresPerSecond => "metres per second",
            Self::Milliseconds => "milliseconds",
            Self::Octaves => "octaves",
            Self::Cents => "cents",
            Self::Degrees => "degrees",
            Self::Centimetres => "centimetres",
            Self::Millimetres => "millimetres",
        }
    }

    /// Whether only an input may come in it, read as another.
    pub fn given_only(self) -> bool {
        matches!(
            self,
            Self::Milliseconds | Self::Octaves | Self::Cents | Self::Degrees | Self::Centimetres | Self::Millimetres
        )
    }

    pub(crate) fn measure(self) -> Measure {
        let dims = |time, metres, angle| Measure::Linear(Dims { time, metres, angle });
        match self {
            Self::None | Self::Samples | Self::Gain | Self::Octaves | Self::Cents => Measure::PLAIN,
            Self::Hz => dims(-1, 0, Angle::Cycles),
            Self::Seconds | Self::Milliseconds => dims(1, 0, Angle::None),
            Self::Cycles | Self::Degrees => dims(0, 0, Angle::Cycles),
            Self::Radians => dims(0, 0, Angle::Radians),
            Self::Metres | Self::Centimetres | Self::Millimetres => dims(0, 1, Angle::None),
            Self::MetresPerSecond => dims(-1, 1, Angle::None),
            Self::Db => Measure::Db,
            Self::Semitones => Measure::Semitones,
        }
    }
}

/// What a linear value turns through: nothing, which joins either quietly, or cycles or
/// radians, which never meet but by tau.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Angle {
    None,
    Cycles,
    Radians,
}

impl Angle {
    /// The angle of two values multiplied: one's where the other has none, and none where
    /// both have one.
    fn times(self, other: Self) -> Self {
        match (self, other) {
            (Self::None, other) | (other, Self::None) => other,
            _ => Self::None,
        }
    }

    fn alike(self, other: Self) -> Option<Self> {
        match (self, other) {
            (Self::None, other) | (other, Self::None) => Some(other),
            (a, b) if a == b => Some(a),
            _ => None,
        }
    }
}

/// A linear value's powers of time and of length, and what it turns through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dims {
    pub time: i8,
    pub metres: i8,
    pub angle: Angle,
}

/// A value's unit as the checks see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Measure {
    /// A number written in the code, which takes whatever unit it meets.
    Free,
    /// Powers of time and length: 0 and 0 a plain number, time 1 seconds, -1 hertz.
    Linear(Dims),
    Db,
    Semitones,
}

/// A thing's name to a power: "metres", "metres squared", "metres to the power 3".
fn to_power(word: &str, power: i8) -> String {
    match power {
        1 => word.into(),
        2 => format!("{word} squared"),
        _ => format!("{word} to the power {power}"),
    }
}

impl Measure {
    pub(crate) const PLAIN: Self = Self::Linear(Dims { time: 0, metres: 0, angle: Angle::None });

    fn dims(self) -> Option<Dims> {
        match self {
            Self::Linear(dims) => Some(dims),
            _ => None,
        }
    }

    fn time(time: i8) -> Self {
        Self::Linear(Dims { time, metres: 0, angle: Angle::None })
    }

    fn words(self) -> String {
        let Self::Linear(Dims { time, metres, angle }) = self else {
            return match self {
                Self::Db => "db".into(),
                Self::Semitones => "semitones".into(),
                _ => "a plain number".into(),
            };
        };
        let turns = match angle {
            Angle::None => None,
            Angle::Cycles => Some("cycles"),
            Angle::Radians => Some("radians"),
        };
        match (time, metres, turns) {
            (0, 0, None) => return "a plain number".into(),
            (0, 0, Some(turns)) => return turns.into(),
            (-1, 0, None | Some("cycles")) => return "hz".into(),
            (time, 0, None) if time > 0 => return to_power("seconds", time),
            (-2, 0, None | Some("cycles")) => return "hz squared".into(),
            (time, 0, None) if time < 0 => return format!("hz to the power {}", -time),
            _ => {}
        }
        let mut above = Vec::new();
        if let Some(turns) = turns {
            above.push(turns.to_string());
        }
        if metres > 0 {
            above.push(to_power("metres", metres));
        }
        if time > 0 {
            above.push(to_power("seconds", time));
        }
        let mut below = Vec::new();
        if metres < 0 {
            below.push(to_power("metre", -metres));
        }
        if time < 0 {
            below.push(to_power("second", -time));
        }
        let above = if above.is_empty() { "1".to_string() } else { above.join(" ") };
        if below.is_empty() { above } else { format!("{above} per {}", below.join(" per ")) }
    }

    /// As said after a value, between commas: "a plain number", or "in hz".
    fn as_noted(self) -> String {
        self.in_words()
    }

    /// As said after "is": "a plain number", or "in hz".
    fn in_words(self) -> String {
        if self.unturned() { self.words() } else { format!("in {}", self.words()) }
    }

    /// Whether it is a number of no unit, turning through nothing.
    fn unturned(self) -> bool {
        self == Self::Free || self == Self::PLAIN
    }

    /// Whether it is a number of no power of time or length: a plain number, or an angle.
    fn plain(self) -> bool {
        match self {
            Self::Free => true,
            Self::Linear(dims) => dims.time == 0 && dims.metres == 0,
            _ => false,
        }
    }

    fn logarithmic(self) -> bool {
        matches!(self, Self::Db | Self::Semitones)
    }

    /// The one of two that must be alike, where they are: a number written takes the other's,
    /// and a value turning through nothing the other's angle.
    fn alike(a: Self, b: Self) -> Option<Self> {
        match (a, b) {
            (Self::Free, other) | (other, Self::Free) => Some(other),
            (Self::Linear(a), Self::Linear(b)) if a.time == b.time && a.metres == b.metres => {
                Some(Self::Linear(Dims { angle: a.angle.alike(b.angle)?, ..a }))
            }
            (a, b) if a == b => Some(a),
            _ => None,
        }
    }

    /// The same, turning through `angle` instead.
    fn turned(self, angle: Angle) -> Self {
        match self {
            Self::Linear(dims) => Self::Linear(Dims { angle, ..dims }),
            other => other,
        }
    }

    fn angle(self) -> Angle {
        self.dims().map_or(Angle::None, |dims| dims.angle)
    }
}

/// Whether a number written is a whole share of pi, as tau or pi / 2 are, which turns cycles to
/// radians as it multiplies them, and radians to cycles as it divides them.
fn of_pi(node: &Node) -> bool {
    crate::formula::constant(node).is_some_and(|value| {
        let twelfths = value / std::f64::consts::PI * 12.0;
        value != 0.0 && (twelfths - twelfths.round()).abs() < 1e-9
    })
}

/// How tightly a sign binds, for brackets only where they are wanted.
fn binds(sign: Sign) -> u8 {
    match sign {
        Sign::Or => 1,
        Sign::And => 2,
        Sign::Less | Sign::Greater | Sign::LessOrEqual | Sign::GreaterOrEqual | Sign::Equal | Sign::NotEqual => 3,
        Sign::Add | Sign::Subtract => 4,
        Sign::Multiply | Sign::Divide | Sign::Modulo => 5,
        Sign::Power => 6,
    }
}

/// A node said as code, for the words of a check or a conversion, with the numbers the
/// language names by their names.
pub(crate) fn said(node: &Node) -> String {
    match node {
        Node::Number(number) => {
            use std::f64::consts::{E, PI, TAU};
            for (value, name) in [(TAU, "tau"), (PI, "pi"), (E, "e")] {
                if *number == value {
                    return name.into();
                }
            }
            let rounded = (*number * 1e6).round() / 1e6;
            format!("{rounded}")
        }
        Node::Variable(_) => "?".into(),
        Node::Named(name, None) => name.clone(),
        Node::Named(name, Some(index)) => format!("{name}[{}]", said(index)),
        Node::Negated(value) => match value.as_ref() {
            Node::Joined(..) => format!("-({})", said(value)),
            _ => format!("-{}", said(value)),
        },
        Node::Not(value) => format!("not {}", said(value)),
        Node::Joined(sign, left, right) => {
            let words = match sign {
                Sign::Add => "+",
                Sign::Subtract => "-",
                Sign::Multiply => "*",
                Sign::Divide => "/",
                Sign::Modulo => "%",
                Sign::Power => "^",
                Sign::Less => "<",
                Sign::Greater => ">",
                Sign::LessOrEqual => "<=",
                Sign::GreaterOrEqual => ">=",
                Sign::Equal => "==",
                Sign::NotEqual => "!=",
                Sign::And => "and",
                Sign::Or => "or",
            };
            let tight = binds(*sign);
            // The left in brackets where it binds less; the right where it binds less, or as
            // much, the signs going from the left (a power from the right).
            let side = |node: &Node, right: bool| match node {
                Node::Joined(inner, ..) => {
                    let inner = binds(*inner);
                    let bracketed = if *sign == Sign::Power {
                        inner <= tight && !right || inner < tight
                    } else {
                        inner < tight || (right && inner == tight)
                    };
                    if bracketed { format!("({})", said(node)) } else { said(node) }
                }
                _ => said(node),
            };
            format!("{} {words} {}", side(left, false), side(right, true))
        }
        Node::Call(function, values) => {
            let values: Vec<String> = values.iter().map(said).collect();
            format!("{}({})", function_name(*function), values.join(", "))
        }
        Node::Calls(name, values) => {
            let values: Vec<String> = values.iter().map(said).collect();
            format!("{name}({})", values.join(", "))
        }
        Node::Places(row, column) => format!("{}, {}", said(row), said(column)),
    }
}

/// The gain a level in dB is: db(level).
fn as_gain(node: Node) -> Node {
    Node::Call(Function::Db, vec![node])
}

/// The ratio of frequencies an interval in semitones is: 2 ^ (semitones / 12).
fn as_ratio(node: Node) -> Node {
    let twelfths = Node::Joined(Sign::Divide, Box::new(node), Box::new(Node::Number(12.0)));
    Node::Joined(Sign::Power, Box::new(Node::Number(2.0)), Box::new(twelfths))
}

/// The dB a gain is: 20 * log10(gain).
fn as_db(node: Node) -> Node {
    Node::Joined(Sign::Multiply, Box::new(Node::Number(20.0)), Box::new(Node::Call(Function::Log10, vec![node])))
}

/// The checks of one piece of code: every name's unit, and every conversion made, by line.
pub(crate) struct Checks {
    /// Each declared name's unit, and each name of the code's own once it is assigned.
    pub names: HashMap<String, Measure>,
    /// The arrays, whose square brackets are a place among them.
    pub arrays: std::collections::HashSet<String>,
    pub conversions: BTreeSet<(usize, String)>,
    pub line: usize,
}

impl Checks {
    fn refuse(&self, words: String) -> FormulaError {
        FormulaError(words)
    }

    fn converted(&mut self, words: String) {
        self.conversions.insert((self.line, words));
    }

    /// A logarithmic value taken as the linear one it is, where it meets a value it cannot be
    /// worked out with as it is.
    fn linear(&mut self, node: Node, measure: Measure) -> (Node, Measure) {
        match measure {
            Measure::Db => {
                self.converted(format!("{}, in db, taken as its gain", said(&node)));
                (as_gain(node), Measure::PLAIN)
            }
            Measure::Semitones => {
                self.converted(format!("{}, in semitones, taken as its ratio of frequencies", said(&node)));
                (as_ratio(node), Measure::PLAIN)
            }
            other => (node, other),
        }
    }

    /// `node` checked: as it is to be compiled, with any conversion, and its unit.
    pub fn check(&mut self, node: &Node) -> Result<(Node, Measure), FormulaError> {
        Ok(match node {
            Node::Number(_) => (node.clone(), Measure::Free),
            Node::Variable(_) => (node.clone(), Measure::Free),
            Node::Named(name, Some(index)) if self.arrays.contains(name) => {
                let place = |checks: &mut Self, index: &Node| -> Result<Node, FormulaError> {
                    let (index, measure) = checks.check(index)?;
                    if !measure.plain() {
                        return Err(checks.refuse(format!(
                            "a place in {name} is counted in places, a plain number, and {} is {}",
                            said(&index),
                            measure.in_words()
                        )));
                    }
                    Ok(index)
                };
                let index = match index.as_ref() {
                    Node::Places(row, column) => {
                        let row = place(self, row)?;
                        Node::Places(Box::new(row), Box::new(place(self, column)?))
                    }
                    index => place(self, index)?,
                };
                let unit = self.names.get(name).copied().unwrap_or(Measure::Free);
                (Node::Named(name.clone(), Some(Box::new(index))), unit)
            }
            Node::Named(name, index) => {
                if let Some(index) = index {
                    self.place(name, index)?;
                }
                let measure = match name.as_str() {
                    "sr" => Measure::time(-1),
                    _ => self.names.get(name).copied().unwrap_or(Measure::Free),
                };
                (node.clone(), measure)
            }
            Node::Negated(inner) => {
                let (inner, measure) = self.check(inner)?;
                (Node::Negated(Box::new(inner)), measure)
            }
            Node::Not(inner) => {
                let (inner, _) = self.check(inner)?;
                (Node::Not(Box::new(inner)), Measure::PLAIN)
            }
            Node::Joined(sign, left, right) => self.joined(*sign, left, right)?,
            Node::Call(function, values) => self.call(*function, values)?,
            Node::Calls(name, _) => return Err(self.refuse(format!("{name} is called where it cannot be"))),
            Node::Places(..) => return Err(self.refuse("a row and a column are only an array's place".into())),
        })
    }

    /// A delay line's place, `n - t`, counted in samples.
    fn place(&mut self, name: &str, index: &Node) -> Result<(), FormulaError> {
        let Node::Joined(Sign::Subtract, _, place) = index else {
            return Ok(());
        };
        let (_, measure) = self.check(place)?;
        if !measure.plain() {
            let hint = if measure == Measure::time(1) { "; multiply it by sr" } else { "" };
            return Err(self.refuse(format!(
                "the place {name} is read at is counted in samples, and {} is in {}{hint}",
                said(place),
                measure.words()
            )));
        }
        Ok(())
    }

    fn joined(&mut self, sign: Sign, left: &Node, right: &Node) -> Result<(Node, Measure), FormulaError> {
        let (l, a) = self.check(left)?;
        let (r, b) = self.check(right)?;
        let join = |l: Node, r: Node| Node::Joined(sign, Box::new(l), Box::new(r));
        Ok(match sign {
            Sign::Add | Sign::Subtract | Sign::Modulo => match Measure::alike(a, b) {
                Some(measure) => (join(l, r), measure),
                None => return Err(self.mismatch(sign, &l, a, &r, b)),
            },
            Sign::Less | Sign::Greater | Sign::LessOrEqual | Sign::GreaterOrEqual | Sign::Equal | Sign::NotEqual => {
                match Measure::alike(a, b) {
                    Some(_) => (join(l, r), Measure::PLAIN),
                    None => return Err(self.mismatch(sign, &l, a, &r, b)),
                }
            }
            Sign::And | Sign::Or => (join(l, r), Measure::PLAIN),
            Sign::Multiply | Sign::Divide => {
                // A number written scales whatever it multiplies, dB and semitones included. Over
                // a unit it is most likely of that unit itself, 440 / sr a share of a cycle, so it
                // takes whatever unit it needs there and the quotient any. A share of pi turns
                // cycles it multiplies to radians, and radians it divides to cycles.
                if a == Measure::Free && sign == Sign::Multiply {
                    let b = if b.angle() == Angle::Cycles && of_pi(&l) { b.turned(Angle::Radians) } else { b };
                    return Ok((join(l, r), b));
                }
                if a == Measure::Free {
                    let (r, _) = self.linear(r, b);
                    return Ok((join(l, r), Measure::Free));
                }
                if b == Measure::Free {
                    let a = match (sign, a.angle()) {
                        (Sign::Multiply, Angle::Cycles) if of_pi(&r) => a.turned(Angle::Radians),
                        (Sign::Divide, Angle::Radians) if of_pi(&r) => a.turned(Angle::Cycles),
                        _ => a,
                    };
                    return Ok((join(l, r), a));
                }
                if a.logarithmic() && b.logarithmic() {
                    return Err(self.refuse(format!(
                        "{} and {}, in {} and {}, cannot be multiplied or divided: levels in db are added to make one louder, and intervals in semitones to make one wider",
                        said(&l),
                        said(&r),
                        a.words(),
                        b.words()
                    )));
                }
                let (l, a) = self.linear(l, a);
                let (r, b) = self.linear(r, b);
                let (Some(x), Some(y)) = (a.dims(), b.dims()) else { unreachable!("both linear once converted") };
                let dims = if sign == Sign::Multiply {
                    Dims { time: x.time + y.time, metres: x.metres + y.metres, angle: x.angle.times(y.angle) }
                } else {
                    Dims {
                        time: x.time - y.time,
                        metres: x.metres - y.metres,
                        angle: if y.angle == Angle::None { x.angle } else { Angle::None },
                    }
                };
                (join(l, r), Measure::Linear(dims))
            }
            Sign::Power => self.power(l, a, r, b)?,
        })
    }

    fn power(&mut self, l: Node, a: Measure, r: Node, b: Measure) -> Result<(Node, Measure), FormulaError> {
        let join = |l: Node, r: Node| Node::Joined(Sign::Power, Box::new(l), Box::new(r));
        if !b.plain() {
            return Err(self.refuse(format!("a power is a plain number, and {} is in {}", said(&r), b.words())));
        }
        if a.logarithmic() {
            return Err(self.refuse(format!("{} is in {}, which has no power", said(&l), a.words())));
        }
        Ok(match a {
            Measure::Free => (join(l, r), a),
            Measure::Linear(dims) if dims.time == 0 && dims.metres == 0 => (join(l, r), Measure::PLAIN),
            Measure::Linear(dims) => match crate::formula::constant(&r) {
                Some(exponent) if exponent.fract() == 0.0 && exponent.abs() <= 8.0 => {
                    let by = exponent as i8;
                    let angle = if by == 1 { dims.angle } else { Angle::None };
                    (join(l, r), Measure::Linear(Dims { time: dims.time * by, metres: dims.metres * by, angle }))
                }
                _ => {
                    return Err(self.refuse(format!(
                        "{} is in {}, which has a unit only to a whole power written in the code",
                        said(&l),
                        a.words()
                    )));
                }
            },
            Measure::Db | Measure::Semitones => unreachable!("refused above"),
        })
    }

    fn mismatch(&self, sign: Sign, l: &Node, a: Measure, r: &Node, b: Measure) -> FormulaError {
        let what = match sign {
            Sign::Add => "added to",
            Sign::Subtract => "taken from",
            Sign::Modulo => "divided for the remainder by",
            _ => "compared with",
        };
        let is = |m: Measure, time: i8, metres: i8| m.dims().is_some_and(|d| d.time == time && d.metres == metres);
        let either = |f: &dyn Fn(Measure) -> bool, g: &dyn Fn(Measure) -> bool| (f(a) && g(b)) || (f(b) && g(a));
        let plain = |m: Measure| m.plain();
        let hz = |m: Measure| is(m, -1, 0);
        let seconds = |m: Measure| is(m, 1, 0);
        let metres = |m: Measure| is(m, 0, 1);
        let hint = if either(&|m| m == Measure::Db, &plain) {
            "; db(level) is the gain of a level in db, and 20 * log10(gain) the db of a gain"
        } else if either(&|m| m == Measure::Semitones, &plain) {
            "; 2 ^ (interval / 12) is the ratio of an interval in semitones"
        } else if either(&|m| m.angle() == Angle::Cycles, &|m| m.angle() == Angle::Radians) {
            "; tau times cycles is radians, and radians over tau are cycles"
        } else if either(&hz, &seconds) {
            "; hz times seconds is cycles, the turns in that time"
        } else if either(&hz, &plain) {
            "; a frequency over sr is cycles, the turns in a sample"
        } else if either(&seconds, &plain) {
            "; a time times sr is a plain number, the samples in it"
        } else if either(&metres, &seconds) {
            "; a length over a speed is a time: 343 metres per second is the speed of sound in air"
        } else {
            ""
        };
        let (a, b) = (a.as_noted(), b.as_noted());
        if sign == Sign::Add || sign == Sign::Subtract {
            return self.refuse(format!("{}, {b}, cannot be {what} {}, {a}{hint}", said(r), said(l)));
        }
        self.refuse(format!("{}, {a}, cannot be {what} {}, {b}{hint}", said(l), said(r)))
    }

    fn call(&mut self, function: Function, values: &[Node]) -> Result<(Node, Measure), FormulaError> {
        let mut checked = Vec::with_capacity(values.len());
        for value in values {
            checked.push(self.check(value)?);
        }
        let name = function_name(function);
        let plain = |checks: &Self, (node, measure): &(Node, Measure)| {
            if measure.plain() {
                Ok(())
            } else {
                let hint = match measure {
                    Measure::Linear(Dims { time: -1, metres: 0, .. }) => {
                        "; tau * f * t, or tau * f / sr a sample, is an angle"
                    }
                    Measure::Db => "; db(level) is its gain",
                    _ => "",
                };
                Err(checks.refuse(format!(
                    "{name} takes a plain number, and {} is in {}{hint}",
                    said(node),
                    measure.words()
                )))
            }
        };
        let alike = |checks: &Self, values: &[(Node, Measure)]| {
            let mut measure = Measure::Free;
            for (node, each) in values {
                measure = Measure::alike(measure, *each).ok_or_else(|| {
                    checks.refuse(format!(
                        "the values of {name} are of one unit, and {} is in {}, where the others are in {}",
                        said(node),
                        each.words(),
                        measure.words()
                    ))
                })?;
            }
            Ok(measure)
        };
        let all_free = checked.iter().all(|(_, m)| *m == Measure::Free);
        let measure = match function {
            Function::Sin | Function::Cos | Function::Tan => {
                plain(self, &checked[0])?;
                if checked[0].1.angle() == Angle::Cycles {
                    return Err(self.refuse(format!(
                        "{name} takes an angle in radians, and {} is in cycles; tau * ({}) is in radians",
                        said(&checked[0].0),
                        said(&checked[0].0)
                    )));
                }
                Measure::PLAIN
            }
            Function::Asin | Function::Acos | Function::Atan => {
                plain(self, &checked[0])?;
                Measure::PLAIN.turned(Angle::Radians)
            }
            Function::Sinh
            | Function::Cosh
            | Function::Tanh
            | Function::Exp
            | Function::Ln
            | Function::Log2
            | Function::Log10 => {
                plain(self, &checked[0])?;
                Measure::PLAIN
            }
            Function::Sqrt => match checked[0].1 {
                Measure::Free => Measure::Free,
                Measure::Linear(dims) if dims.time % 2 == 0 && dims.metres % 2 == 0 => {
                    Measure::Linear(Dims { time: dims.time / 2, metres: dims.metres / 2, angle: Angle::None })
                }
                other => {
                    return Err(self.refuse(format!(
                        "sqrt of {}, in {}, has no unit",
                        said(&checked[0].0),
                        other.words()
                    )));
                }
            },
            Function::Pow => {
                let (base, exponent) = (checked[0].clone(), checked[1].clone());
                return self.power(base.0, base.1, exponent.0, exponent.1).map(|(node, measure)| {
                    // Kept as written, a call, the power checked as `^` is.
                    let Node::Joined(_, base, exponent) = node else { unreachable!("a power") };
                    (Node::Call(Function::Pow, vec![*base, *exponent]), measure)
                });
            }
            Function::Abs | Function::Floor | Function::Ceil | Function::Round | Function::Frac => checked[0].1,
            Function::Sign => Measure::PLAIN,
            Function::Mod | Function::Min | Function::Max | Function::Clamp => alike(self, &checked)?,
            Function::Atan2 => {
                alike(self, &checked)?;
                Measure::PLAIN.turned(Angle::Radians)
            }
            Function::Lerp => {
                plain(self, &checked[2])?;
                alike(self, &checked[..2])?
            }
            Function::If => alike(self, &checked[1..])?,
            Function::Db => {
                if !(checked[0].1.unturned() || checked[0].1 == Measure::Db) {
                    return Err(self.refuse(format!(
                        "db takes a level in db, and {} is in {}",
                        said(&checked[0].0),
                        checked[0].1.words()
                    )));
                }
                Measure::PLAIN
            }
            // What code cannot call is refused as it is compiled, in its own words.
            _ => Measure::Free,
        };
        let measure = if all_free && measure.plain() { Measure::Free } else { measure };
        Ok((Node::Call(function, checked.into_iter().map(|(node, _)| node).collect()), measure))
    }

    /// A value assigned to `name`, as it is to be kept there: converted where its unit is one
    /// the name's may be taken from, refused where not. A name of the code's own takes the unit
    /// of what it is first given.
    pub fn assigned(
        &mut self,
        name: &str,
        declared: Option<Unit>,
        node: Node,
        measure: Measure,
    ) -> Result<Node, FormulaError> {
        self.assigned_per(name, declared, node, measure, 0)
    }

    /// As [`Checks::assigned`], the value wanted in the name's unit times seconds to the power
    /// `per_second`: -1 for the rate an integrated value adds up, 1 for what a differentiated
    /// value is the rate of.
    pub fn assigned_per(
        &mut self,
        name: &str,
        declared: Option<Unit>,
        node: Node,
        measure: Measure,
        per_second: i8,
    ) -> Result<Node, FormulaError> {
        // Of no unit, it is not checked: a sound added up is still a sound to most code.
        if per_second != 0 && declared == Some(Unit::None) {
            return Ok(node);
        }
        if per_second != 0
            && let Some(unit) = declared
            && let Measure::Linear(dims) = unit.measure()
        {
            let wanted = Measure::Linear(Dims { time: dims.time + per_second, ..dims });
            if Measure::alike(wanted, measure).is_some() {
                return Ok(node);
            }
            return Err(self.refuse(format!(
                "{name} is {} in {}, so it is given a value {}, and {} is {}",
                if per_second < 0 { "integrated" } else { "differentiated" },
                unit.measure().words(),
                wanted.in_words(),
                said(&node),
                measure.in_words()
            )));
        }
        let Some(unit) = declared else {
            let had = self.names.get(name).copied().unwrap_or(Measure::Free);
            let now = Measure::alike(had, measure).ok_or_else(|| {
                self.refuse(format!(
                    "{name} was given {} before, and {} is {}",
                    had.words(),
                    said(&node),
                    measure.in_words()
                ))
            })?;
            self.names.insert(name.into(), now);
            return Ok(node);
        };
        let wanted = unit.measure();
        if Measure::alike(wanted, measure).is_some() {
            return Ok(node);
        }
        match (unit, measure) {
            (Unit::Gain, Measure::Db) => {
                self.converted(format!("{}, in db, taken as its gain for {name}", said(&node)));
                Ok(as_gain(node))
            }
            (Unit::Db, measure) if measure.unturned() => {
                self.converted(format!("{}, a gain, taken as its db for {name}", said(&node)));
                Ok(as_db(node))
            }
            _ => Err(self.refuse(format!(
                "{name} is {}, and {} is {}",
                wanted.in_words(),
                said(&node),
                measure.in_words()
            ))),
        }
    }
}
