//! The curve of an MSEG's segment, made from a formula, and a function module's function: the
//! formula worked out at every place of a table, once, when it is typed, so that playing it is a
//! read and the audio thread never meets a formula.

use std::cell::Cell;

use calmsynth_dsp::mseg::TABLE;

use crate::formula::{About, Formula, FormulaError, Scope, Variable};

/// Where along the segment the formula is being worked out, at which mode, or at what input,
/// and its draws.
struct Along {
    t: f64,
    random: Cell<u64>,
}

impl Scope for Along {
    fn variable(&self, variable: Variable) -> f64 {
        match variable {
            Variable::T | Variable::N | Variable::X => self.t,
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

    /// From -1 to 1, the same draws for the same formula every time, so that a patch sounds the
    /// same on every machine and every load.
    fn random(&self) -> f64 {
        let mut x = self.random.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.random.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// A curve formula as a table: the formula of `t` at [`TABLE`] + 1 places, evenly from 0 to 1.
/// Its values are shares of the way from a segment's level to the next point's, 0 the one and 1
/// the other, and may lie outside them. Where it cannot be read, or is not a number somewhere
/// along the segment, why, in words to be spoken.
pub fn curve(text: &str) -> Result<Vec<f32>, FormulaError> {
    let formula = Formula::parse(text, About::Curve)?;
    let mut along = Along { t: 0.0, random: Cell::new(0x4D53_4547_9E37_79B9) };
    let mut table = Vec::with_capacity(TABLE + 1);
    for place in 0..=TABLE {
        along.t = place as f64 / TABLE as f64;
        let value = formula.value(&along) as f32;
        if !value.is_finite() {
            return Err(FormulaError(format!("the formula is not a number at t = {}", along.t)));
        }
        table.push(value);
    }
    Ok(table)
}

/// A formula about a resonator's modes as a table: the formula of `n` for each mode's number
/// from 1 to `count`, which is where each mode is, as a multiple of the pitch, or how strongly
/// it sounds. Where it cannot be read, or is not a number for some mode, why, in words to be
/// spoken. A value too large to hold is kept as it is, without end: the table is made for
/// every mode there could be, and `2 ^ n` is past any number by the hundredth, where no part
/// has a mode to play; the resonator plays no mode that is without end, nor one at 0 or below.
pub fn modes(text: &str, count: usize) -> Result<Vec<f32>, FormulaError> {
    let formula = Formula::parse(text, About::Modes)?;
    let mut along = Along { t: 0.0, random: Cell::new(0x4D4F_4445_9E37_79B9) };
    let mut table = Vec::with_capacity(count);
    for n in 1..=count {
        along.t = n as f64;
        let value = formula.value(&along) as f32;
        if value.is_nan() {
            return Err(FormulaError(format!("the formula is not a number at n = {n}")));
        }
        table.push(value);
    }
    Ok(table)
}

/// How many copies and how many members an autostack's function is worked out for.
pub const COPIES: usize = 64;
pub const MEMBERS: usize = 16;

/// At which copy and member, of how many copies, a formula about copies is being worked out, and
/// its draws.
struct Copy {
    k: f64,
    m: f64,
    n: f64,
    random: Cell<u64>,
}

impl Scope for Copy {
    fn variable(&self, variable: Variable) -> f64 {
        match variable {
            Variable::K => self.k,
            Variable::M => self.m,
            Variable::N => self.n,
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
        let mut x = self.random.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.random.set(x);
        (x >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// An autostack's function as a table: the formula of `k`, the copy, `m`, the member, each from
/// 1, and `n`, how many copies there are, for every count up to [`COPIES`], within each every
/// member up to [`MEMBERS`], and within each every copy up to [`COPIES`], the member's copies
/// together: the count is the autostack's to change, and the engine, which knows no formulas,
/// reads the table at whatever it is. Where it cannot be read, or is not a number for some copy
/// there is at some count, why, in words to be spoken.
///
/// A copy past the count is never played, and neither is a count of 1, which stacks nothing: 1
/// is kept where the formula is not a number at either, so that `(k - 1) / (n - 1)`, a spread
/// from 0 to 1 whatever the count, is a formula. The draws of `rand` begin again at each count
/// and are made for every copy, so that a copy's draw is the same at every count.
pub fn copies(text: &str) -> Result<Vec<f32>, FormulaError> {
    let formula = Formula::parse(text, About::Copies)?;
    let mut table = Vec::with_capacity(COPIES * MEMBERS * COPIES);
    for n in 1..=COPIES {
        let mut scope = Copy { k: 1.0, m: 1.0, n: n as f64, random: Cell::new(0x434F_5059_9E37_79B9) };
        for m in 1..=MEMBERS {
            for k in 1..=COPIES {
                (scope.k, scope.m) = (k as f64, m as f64);
                let value = formula.value(&scope) as f32;
                if value.is_finite() {
                    table.push(value);
                } else if n == 1 || k > n {
                    table.push(1.0);
                } else {
                    return Err(FormulaError(format!("the formula is not a number at k = {k}, m = {m}, n = {n}")));
                }
            }
        }
    }
    Ok(table)
}

/// How many places a function's table has: the formula of `x` at [`FUNCTION_TABLE`] + 1
/// places, evenly from -1 to 1, so that from 0 to 1 it has as many as a curve.
pub const FUNCTION_TABLE: usize = 2 * TABLE;

/// A function formula as a table: the formula of `x` at [`FUNCTION_TABLE`] + 1 places, evenly
/// from -1 to 1. A place where the formula is not a number, as the square root of a negative is
/// not, is kept so, and the function module gives 0 there: the table is worked out over -1 to 1
/// whatever the module's range, which the engine applies, and `sqrt(x)` is a function over 0 to
/// 1. Where the formula cannot be read, or is not a number anywhere from -1 to 1, why, in words
/// to be spoken.
pub fn function(text: &str) -> Result<Vec<f32>, FormulaError> {
    let formula = Formula::parse(text, About::Function)?;
    let mut along = Along { t: 0.0, random: Cell::new(0x4655_4E43_9E37_79B9) };
    let mut table = Vec::with_capacity(FUNCTION_TABLE + 1);
    for place in 0..=FUNCTION_TABLE {
        along.t = place as f64 / TABLE as f64 - 1.0;
        table.push(formula.value(&along) as f32);
    }
    if !table.iter().any(|value| value.is_finite()) {
        return Err(FormulaError("the formula is not a number anywhere from -1 to 1".into()));
    }
    Ok(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_is_its_formula_of_x_from_minus_one_to_one() {
        let table = function("x ^ 2").unwrap();
        assert_eq!(table.len(), FUNCTION_TABLE + 1);
        assert_eq!((table[0], table[TABLE / 2], table[TABLE], table[FUNCTION_TABLE]), (1.0, 0.25, 0.0, 1.0));
        // Not a number below 0, kept so; a number above.
        let root = function("sqrt(x)").unwrap();
        assert!(root[0].is_nan() && root[TABLE] == 0.0 && root[FUNCTION_TABLE] == 1.0);
        assert_eq!(function("1 + 0.1 * rand").unwrap(), function("1 + 0.1 * rand").unwrap());
        let refused = |text: &str| function(text).unwrap_err().0;
        assert_eq!(refused("t"), "there is no t in a function formula; it has x, m, and the numbers pi, tau, and e");
        assert_eq!(refused("wave(1)"), "there is no wave in a function formula; it has x, the input");
        assert_eq!(refused("sqrt(-1 - x ^ 2)"), "the formula is not a number anywhere from -1 to 1");
        assert_eq!(refused(""), "the formula is empty");
    }

    #[test]
    fn a_formula_about_modes_is_worked_out_for_each_modes_number() {
        assert_eq!(modes("2 * n - 1", 4).unwrap(), [1.0, 3.0, 5.0, 7.0]);
        assert_eq!(modes("N % 2", 3).unwrap(), [1.0, 0.0, 1.0]);
        assert_eq!(modes("1 + 0.1 * rand", 8).unwrap(), modes("1 + 0.1 * rand", 8).unwrap());
        let refused = |text: &str| modes(text, 4).unwrap_err().0;
        assert_eq!(refused("t"), "there is no t in a formula about modes; it has n, and the numbers pi, tau, and e");
        assert_eq!(refused("amp(1)"), "there is no amp in a formula about modes; it has n, the mode's number, from 1");
        assert_eq!(refused("sqrt(2 - n)"), "the formula is not a number at n = 3");
        // Past any number is kept, for the resonator to leave out.
        assert_eq!(modes("1 / (n - 3)", 4).unwrap()[2], f32::INFINITY);
        assert_eq!(modes("2 ^ (n - 1)", 200).unwrap()[199], f32::INFINITY);
    }

    #[test]
    fn a_curve_is_its_formula_at_every_place() {
        let table = curve("t^2").unwrap();
        assert_eq!(table.len(), TABLE + 1);
        assert_eq!((table[0], table[TABLE / 2], table[TABLE]), (0.0, 0.25, 1.0));
        // Letters of either case, and it may go outside 0 and 1.
        let over = curve("2 * T - 0.5").unwrap();
        assert_eq!((over[0], over[TABLE]), (-0.5, 1.5));
    }

    #[test]
    fn a_curve_with_draws_is_the_same_every_time() {
        assert_eq!(curve("t + 0.1 * rand").unwrap(), curve("t + 0.1 * rand").unwrap());
    }

    #[test]
    fn a_curve_names_only_t_and_says_so() {
        let refused = |text: &str| curve(text).unwrap_err().0;
        assert_eq!(refused("x"), "there is no x in a curve formula; it has t, and the numbers pi, tau, and e");
        assert_eq!(refused("amp(1)"), "there is no amp in a curve formula; it has t, from 0 to 1 along the segment");
        assert_eq!(refused("1 / t"), "the formula is not a number at t = 0");
        assert_eq!(refused(""), "the formula is empty");
    }
}
