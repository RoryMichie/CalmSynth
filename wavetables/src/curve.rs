//! The curve of an MSEG's segment, made from a formula: the formula worked out at every place of
//! a table, once, when it is typed, so that playing it is a read and the audio thread never
//! meets a formula.

use std::cell::Cell;

use calmsynth_dsp::mseg::TABLE;

use crate::formula::{About, Formula, FormulaError, Scope, Variable};

/// Where along the segment the formula is being worked out, or at which mode, and its draws.
struct Along {
    t: f64,
    random: Cell<u64>,
}

impl Scope for Along {
    fn variable(&self, variable: Variable) -> f64 {
        match variable {
            Variable::T | Variable::N => self.t,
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
    let mut along = Along {
        t: 0.0,
        random: Cell::new(0x4D53_4547_9E37_79B9),
    };
    let mut table = Vec::with_capacity(TABLE + 1);
    for place in 0..=TABLE {
        along.t = place as f64 / TABLE as f64;
        let value = formula.value(&along) as f32;
        if !value.is_finite() {
            return Err(FormulaError(format!(
                "the formula is not a number at t = {}",
                along.t
            )));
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
    let mut along = Along {
        t: 0.0,
        random: Cell::new(0x4D4F_4445_9E37_79B9),
    };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_about_modes_is_worked_out_for_each_modes_number() {
        assert_eq!(modes("2 * n - 1", 4).unwrap(), [1.0, 3.0, 5.0, 7.0]);
        assert_eq!(modes("N % 2", 3).unwrap(), [1.0, 0.0, 1.0]);
        assert_eq!(modes("1 + 0.1 * rand", 8).unwrap(), modes("1 + 0.1 * rand", 8).unwrap());
        let refused = |text: &str| modes(text, 4).unwrap_err().0;
        assert_eq!(
            refused("t"),
            "there is no t in a formula about modes; it has n, and the numbers pi, tau, and e"
        );
        assert_eq!(
            refused("amp(1)"),
            "there is no amp in a formula about modes; it has n, the mode's number, from 1"
        );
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
        assert_eq!(
            refused("x"),
            "there is no x in a curve formula; it has t, and the numbers pi, tau, and e"
        );
        assert_eq!(
            refused("amp(1)"),
            "there is no amp in a curve formula; it has t, from 0 to 1 along the segment"
        );
        assert_eq!(refused("1 / t"), "the formula is not a number at t = 0");
        assert_eq!(refused(""), "the formula is empty");
    }
}
