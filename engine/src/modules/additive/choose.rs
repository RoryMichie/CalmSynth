//! Choosing partials: which partials a module works on, built into every module that works on
//! some of them, the same way in each. Each partial is given a weight from 0 to 1, and the module
//! moves it that share of the way to what it would make of it: 1 is changed wholly, 0 left as it
//! came.
//!
//! * **all:** every partial, wholly.
//! * **by number:** the partials whose numbers are listed, wholly, and none else. A list is
//!   numbers and runs, "1, 3, 5-9", and words: "odd", "even", "primes", "every 3" (1, 4, 7, ...)
//!   and "every 3 from 2" (2, 5, 8, ...), "all", joined by commas. A partial is chosen by the
//!   number it carries, so the same ones are chosen whatever moved its frequency.
//! * **by frequency:** the partials between from and to, with a soft edge at each, `edge` octaves
//!   wide and centred on it, so that a partial gliding across one fades in or out over the edge
//!   rather than switching:
//!
//! ```text
//! weight = rise(log2(f / from) / edge + 1/2) * rise(log2(to / f) / edge + 1/2)
//! rise(x) = 3 x^2 - 2 x^3, x held from 0 to 1
//! ```
//!
//!   An edge of 0 is a hard one.
//!
//! Invert takes the rest instead: 1 - weight.

use crate::document::EditError;
use crate::module::{Combines, Input, Signal};
use crate::partials::{MOST, Partial};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The category the choosing inputs and settings are shown under.
pub const CATEGORY: &str = "choose";

/// How a module chooses its partials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    All,
    ByNumber,
    ByFrequency,
}

const MODES: [Mode; 3] = [Mode::All, Mode::ByNumber, Mode::ByFrequency];
const MODE_NAMES: &[&str] = &["all", "by number", "by frequency"];

/// Which partials, by number: a bit for each from 1 to [`MOST`], and the list as it was typed.
#[derive(Clone, Debug, PartialEq)]
pub struct Numbers {
    pub text: String,
    bits: [u64; MOST / 64],
}

impl Numbers {
    /// The partials a list names, or nothing where it cannot be read.
    pub fn parse(text: &str) -> Option<Self> {
        let mut bits = [0u64; MOST / 64];
        let mut set = |n: usize| {
            if (1..=MOST).contains(&n) {
                bits[(n - 1) / 64] |= 1 << ((n - 1) % 64);
            }
        };
        for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
            let words: Vec<&str> = part.split_whitespace().collect();
            match words.as_slice() {
                ["all"] => (1..=MOST).for_each(&mut set),
                ["odd"] => (1..=MOST).step_by(2).for_each(&mut set),
                ["even"] => (2..=MOST).step_by(2).for_each(&mut set),
                ["primes"] => (2..=MOST).filter(|&n| is_prime(n)).for_each(&mut set),
                ["every", step] => (1..=MOST).step_by(step.parse::<usize>().ok().filter(|&s| s > 0)?).for_each(&mut set),
                ["every", step, "from", first] => {
                    let step = step.parse::<usize>().ok().filter(|&s| s > 0)?;
                    (first.parse::<usize>().ok()?.max(1)..=MOST).step_by(step).for_each(&mut set)
                }
                [one] => match one.split_once('-') {
                    Some((low, high)) => {
                        let (low, high) = (low.trim().parse::<usize>().ok()?, high.trim().parse::<usize>().ok()?);
                        (low.min(high)..=high.max(low)).for_each(&mut set)
                    }
                    None => set(one.parse().ok()?),
                },
                _ => return None,
            }
        }
        Some(Self { text: text.trim().to_string(), bits })
    }

    /// Whether partial number `n` is chosen.
    #[inline(always)]
    pub fn has(&self, n: f32) -> bool {
        let n = n.round();
        if !(1.0..=MOST as f32).contains(&n) {
            return false;
        }
        let n = n as usize - 1;
        self.bits[n / 64] & (1 << (n % 64)) != 0
    }
}

fn is_prime(n: usize) -> bool {
    n >= 2 && (2..).take_while(|d| d * d <= n).all(|d| n % d != 0)
}

/// How a module chooses its partials, as its settings say.
#[derive(Clone, Debug, PartialEq)]
pub struct Choose {
    pub mode: Mode,
    pub numbers: Numbers,
    pub invert: bool,
}

impl Default for Choose {
    fn default() -> Self {
        Self { mode: Mode::All, numbers: Numbers::parse("odd").expect("a list"), invert: false }
    }
}

/// The choosing inputs, after a module's own: from, to, and edge.
pub struct Ports {
    pub from: usize,
    pub to: usize,
    pub edge: usize,
}

impl Ports {
    /// The ports of a module with `own` inputs of its own before them.
    pub const fn after(own: usize) -> Self {
        Self { from: own, to: own + 1, edge: own + 2 }
    }
}

impl Choose {
    /// The inputs that choose by frequency, used only then.
    pub fn inputs(&self) -> Vec<Input> {
        let used = self.mode == Mode::ByFrequency;
        let hertz = |name, rest| {
            Input { signal: Signal::Mono, ..Input::frequency(name, rest) }
                .range(0.0, 20_000.0)
                .pitched()
                .used(used)
                .in_category(CATEGORY)
        };
        vec![
            hertz("from", 1000.0),
            hertz("to", 20_000.0),
            Input::parameter("edge", 0.25, Combines::Adds).unit("octaves").range(0.0, 4.0).used(used).in_category(CATEGORY),
        ]
    }

    pub fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: CATEGORY,
                name: "choose",
                value: SettingValue::Choice {
                    chosen: MODES.iter().position(|&mode| mode == self.mode).unwrap_or(0),
                    options: MODE_NAMES,
                },
            },
            Setting { category: CATEGORY, name: "numbers", value: SettingValue::Text { text: self.numbers.text.clone() } },
            Setting { category: CATEGORY, name: "invert", value: SettingValue::Switch(self.invert) },
        ]
    }

    /// The settings not in use as these stand.
    pub fn unused(&self) -> Vec<&'static str> {
        if self.mode == Mode::ByNumber { Vec::new() } else { vec!["numbers"] }
    }

    /// This choosing with a setting changed, nothing where the setting is not one of its own, or
    /// why it cannot be.
    pub fn with(&self, name: &str, change: &SettingChange) -> Option<Result<Self, EditError>> {
        let mut changed = self.clone();
        let made = match name {
            "choose" => change.choice(MODE_NAMES).map(|chosen| changed.mode = MODES[chosen]),
            "numbers" => change
                .text()
                .and_then(|text| Numbers::parse(text).ok_or(EditError::OutOfRange))
                .map(|numbers| changed.numbers = numbers),
            "invert" => change.switch().map(|invert| changed.invert = invert),
            _ => return None,
        };
        Some(made.map(|()| changed))
    }

    /// How far partial `p` is chosen, from 0 to 1, given where from, to, and edge stand.
    #[inline]
    pub fn weight(&self, p: &Partial, from: f32, to: f32, edge: f32) -> f32 {
        let chosen = match self.mode {
            Mode::All => 1.0,
            Mode::ByNumber => f32::from(u8::from(self.numbers.has(p.number))),
            Mode::ByFrequency => {
                let f = p.frequency.abs();
                let rise = |octaves: f32| {
                    if edge <= 0.0 {
                        f32::from(u8::from(octaves >= 0.0))
                    } else {
                        let x = (octaves / edge + 0.5).clamp(0.0, 1.0);
                        x * x * (3.0 - 2.0 * x)
                    }
                };
                let above = if from <= 0.0 { f32::INFINITY } else { libm::log2f(f / from) };
                let below = if f <= 0.0 { f32::INFINITY } else { libm::log2f(to / f) };
                rise(above) * rise(below)
            }
        };
        if self.invert { 1.0 - chosen } else { chosen }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(text: &str) -> Vec<usize> {
        let numbers = Numbers::parse(text).unwrap();
        (1..=20).filter(|&n| numbers.has(n as f32)).collect()
    }

    #[test]
    fn a_list_reads_numbers_runs_and_words() {
        assert_eq!(chosen("1, 3, 5-7"), [1, 3, 5, 6, 7]);
        assert_eq!(chosen("odd"), [1, 3, 5, 7, 9, 11, 13, 15, 17, 19]);
        assert_eq!(chosen("primes"), [2, 3, 5, 7, 11, 13, 17, 19]);
        assert_eq!(chosen("every 4 from 2, 1"), [1, 2, 6, 10, 14, 18]);
        assert_eq!(chosen("every 5"), [1, 6, 11, 16]);
        assert!(Numbers::parse("loud ones").is_none());
        assert!(!Numbers::parse("all").unwrap().has(0.0));
    }

    #[test]
    fn by_frequency_the_edges_are_soft_and_centred() {
        let choose = Choose { mode: Mode::ByFrequency, ..Choose::default() };
        let at = |f: f32| choose.weight(&Partial { frequency: f, ..Partial::default() }, 1000.0, 2000.0, 0.5);
        assert_eq!(at(1500.0), 1.0);
        assert_eq!(at(1000.0), 0.5);
        assert_eq!(at(2000.0), 0.5);
        assert_eq!(at(500.0), 0.0);
        assert_eq!(at(5000.0), 0.0);
        assert!(at(900.0) > 0.0 && at(900.0) < 0.5);
    }
}
