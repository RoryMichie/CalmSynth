//! Units for code (code.rs): what each value is measured in, checked as the code is compiled,
//! and the few conversions made where nothing else could be meant. Nothing here runs: a value's
//! unit is known before the code plays, and a conversion is the operations it would have been
//! written as.
//!
//! A linear unit is a power of time: a plain number (a gain, a count of samples, a phase in
//! cycles or radians) to the power 0, seconds to 1, and hertz to -1, so that hertz times
//! seconds is a plain number, cycles, and `sr`, the sample rate, is in hertz. Two logarithmic
//! units stand apart: dB, a level, and semitones, an interval of pitch. A number written in the
//! code takes whatever unit it meets.
//!
//! * Adding, subtracting, comparing, and choosing between are of values of one unit.
//! * Multiplying and dividing add and take away powers of time; a power by a whole constant
//!   multiplies it, and a square root halves it where it is even. A number written over a
//!   value, as 440 / sr, is taken to be in whatever unit it needs, and the quotient in any.
//! * A function of an angle or a growth, `sin`, `exp`, `ln`, `tanh`, and their kin, takes a plain
//!   number and gives one.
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
    /// What an input may come in as only: milliseconds, read as seconds, and octaves, read as
    /// a ratio of frequencies.
    Milliseconds,
    Octaves,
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
            Self::Milliseconds => "milliseconds",
            Self::Octaves => "octaves",
        }
    }

    pub(crate) fn measure(self) -> Measure {
        match self {
            Self::None | Self::Samples | Self::Gain | Self::Octaves => Measure::Linear(0),
            Self::Hz => Measure::Linear(-1),
            Self::Seconds | Self::Milliseconds => Measure::Linear(1),
            Self::Db => Measure::Db,
            Self::Semitones => Measure::Semitones,
        }
    }
}

/// A value's unit as the checks see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Measure {
    /// A number written in the code, which takes whatever unit it meets.
    Free,
    /// A power of time: 0 a plain number, 1 seconds, -1 hertz.
    Linear(i8),
    Db,
    Semitones,
}

impl Measure {
    fn words(self) -> String {
        match self {
            Self::Free | Self::Linear(0) => "a plain number".into(),
            Self::Linear(1) => "seconds".into(),
            Self::Linear(-1) => "hz".into(),
            Self::Linear(2) => "seconds squared".into(),
            Self::Linear(-2) => "hz squared".into(),
            Self::Linear(power) if power > 0 => format!("seconds to the power {power}"),
            Self::Linear(power) => format!("hz to the power {}", -power),
            Self::Db => "db".into(),
            Self::Semitones => "semitones".into(),
        }
    }

    /// As said after a value, between commas: "a plain number", or "in hz".
    fn as_noted(self) -> String {
        self.in_words()
    }

    /// As said after "is": "a plain number", or "in hz".
    fn in_words(self) -> String {
        if self.plain() { self.words() } else { format!("in {}", self.words()) }
    }

    fn plain(self) -> bool {
        matches!(self, Self::Free | Self::Linear(0))
    }

    fn logarithmic(self) -> bool {
        matches!(self, Self::Db | Self::Semitones)
    }

    /// The one of two that must be alike, where they are: a number written takes the other's.
    fn alike(a: Self, b: Self) -> Option<Self> {
        match (a, b) {
            (Self::Free, other) | (other, Self::Free) => Some(other),
            (a, b) if a == b => Some(a),
            _ => None,
        }
    }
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
                (as_gain(node), Measure::Linear(0))
            }
            Measure::Semitones => {
                self.converted(format!("{}, in semitones, taken as its ratio of frequencies", said(&node)));
                (as_ratio(node), Measure::Linear(0))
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
                let (index, measure) = self.check(index)?;
                if !measure.plain() {
                    return Err(self.refuse(format!(
                        "a place in {name} is counted in places, a plain number, and {} is {}",
                        said(&index),
                        measure.in_words()
                    )));
                }
                let unit = self.names.get(name).copied().unwrap_or(Measure::Free);
                (Node::Named(name.clone(), Some(Box::new(index))), unit)
            }
            Node::Named(name, index) => {
                if let Some(index) = index {
                    self.place(name, index)?;
                }
                let measure = match name.as_str() {
                    "sr" => Measure::Linear(-1),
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
                (Node::Not(Box::new(inner)), Measure::Linear(0))
            }
            Node::Joined(sign, left, right) => self.joined(*sign, left, right)?,
            Node::Call(function, values) => self.call(*function, values)?,
            Node::Calls(name, _) => return Err(self.refuse(format!("{name} is called where it cannot be"))),
        })
    }

    /// A delay line's place, `n - t`, counted in samples.
    fn place(&mut self, name: &str, index: &Node) -> Result<(), FormulaError> {
        let Node::Joined(Sign::Subtract, _, place) = index else {
            return Ok(());
        };
        let (_, measure) = self.check(place)?;
        if !measure.plain() {
            let hint = if measure == Measure::Linear(1) { "; multiply it by sr" } else { "" };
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
                    Some(_) => (join(l, r), Measure::Linear(0)),
                    None => return Err(self.mismatch(sign, &l, a, &r, b)),
                }
            }
            Sign::And | Sign::Or => (join(l, r), Measure::Linear(0)),
            Sign::Multiply | Sign::Divide => {
                // A number written scales whatever it multiplies, dB and semitones included. Over
                // a unit it is most likely of that unit itself, 440 / sr a share of a cycle, so it
                // takes whatever unit it needs there and the quotient any.
                if a == Measure::Free && sign == Sign::Multiply {
                    return Ok((join(l, r), b));
                }
                if a == Measure::Free {
                    let (r, _) = self.linear(r, b);
                    return Ok((join(l, r), Measure::Free));
                }
                if b == Measure::Free {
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
                let (Measure::Linear(x), Measure::Linear(y)) = (a, b) else {
                    unreachable!("both linear once converted")
                };
                let power = if sign == Sign::Multiply { x + y } else { x - y };
                (join(l, r), Measure::Linear(power))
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
            Measure::Free | Measure::Linear(0) => (join(l, r), a),
            Measure::Linear(power) => match crate::formula::constant(&r) {
                Some(exponent) if exponent.fract() == 0.0 && exponent.abs() <= 8.0 => {
                    (join(l, r), Measure::Linear(power * exponent as i8))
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
        let hint = match (a, b) {
            (Measure::Db, other) | (other, Measure::Db) if other.plain() => {
                "; db(level) is the gain of a level in db, and 20 * log10(gain) the db of a gain"
            }
            (Measure::Semitones, other) | (other, Measure::Semitones) if other.plain() => {
                "; 2 ^ (interval / 12) is the ratio of an interval in semitones"
            }
            (Measure::Linear(-1), Measure::Linear(1)) | (Measure::Linear(1), Measure::Linear(-1)) => {
                "; hz times seconds is a plain number, the cycles in that time"
            }
            (Measure::Linear(-1), other) | (other, Measure::Linear(-1)) if other.plain() => {
                "; a frequency over sr is a plain number, the cycles in a sample"
            }
            (Measure::Linear(1), other) | (other, Measure::Linear(1)) if other.plain() => {
                "; a time times sr is a plain number, the samples in it"
            }
            _ => "",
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
                    Measure::Linear(-1) => "; tau * f * t, or tau * f / sr a sample, is an angle",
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
            Function::Sin
            | Function::Cos
            | Function::Tan
            | Function::Asin
            | Function::Acos
            | Function::Atan
            | Function::Sinh
            | Function::Cosh
            | Function::Tanh
            | Function::Exp
            | Function::Ln
            | Function::Log2
            | Function::Log10 => {
                plain(self, &checked[0])?;
                Measure::Linear(0)
            }
            Function::Sqrt => match checked[0].1 {
                Measure::Free | Measure::Linear(0) => checked[0].1,
                Measure::Linear(power) if power % 2 == 0 => Measure::Linear(power / 2),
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
            Function::Sign => Measure::Linear(0),
            Function::Mod | Function::Min | Function::Max | Function::Clamp => alike(self, &checked)?,
            Function::Atan2 => {
                alike(self, &checked)?;
                Measure::Linear(0)
            }
            Function::Lerp => {
                plain(self, &checked[2])?;
                alike(self, &checked[..2])?
            }
            Function::If => alike(self, &checked[1..])?,
            Function::Db => {
                if !matches!(checked[0].1, Measure::Free | Measure::Linear(0) | Measure::Db) {
                    return Err(self.refuse(format!(
                        "db takes a level in db, and {} is in {}",
                        said(&checked[0].0),
                        checked[0].1.words()
                    )));
                }
                Measure::Linear(0)
            }
            // What code cannot call is refused as it is compiled, in its own words.
            _ => Measure::Free,
        };
        let measure = if all_free && measure == Measure::Linear(0) { Measure::Free } else { measure };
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
            (Unit::Db, Measure::Linear(0)) => {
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
