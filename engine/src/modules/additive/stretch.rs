//! The inharmonicity (the stretch until 9 November 2026): partials moved off the harmonics, by number.
//!
//! ```text
//! f' = f * sqrt(1 + stiffness * n^2) * n^(power - 1) + shift
//! ```
//!
//! * **stiffness** is a piano string's: its partials sharpen as they rise, the more so the
//!   stiffer, B in the textbooks. A grand's middle strings are about 0.0004, a small upright's
//!   bass several times that; 0.01 is a bell-ish clang.
//! * **power** spreads the partials as n to that power: 1 harmonic, above it stretched wide and
//!   metallic, below it squeezed together, gong-like. Moving it sweeps between the two.
//! * **shift** adds hertz to every partial, as a frequency shifter does, which no harmonic series
//!   survives: the partials stay the same distance apart and stop being multiples of anything.
//!
//! The fundamental moves under shift alone. A partial numbered 0 is an empty slot and left.

use crate::module::{Combines, EngineConfig, Input, Signal};
use crate::partials::Partial;

use super::shaper::{Shape, Shaper};

/// Partials moved off the harmonics.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StretchShape;

/// The stretch module.
pub type Stretch = Shaper<StretchShape>;

impl Shape for StretchShape {
    const NAME: &'static str = "additive/inharmonicity";
    const SHORT: &'static str = "stretch";
    type State = ();

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("stiffness", 0.0, Combines::Adds).range(0.0, 0.01).depth(0.0, 0.001),
            Input::parameter("power", 1.0, Combines::Adds).range(0.5, 2.0).depth(-0.05, 0.05),
            Input { signal: Signal::Mono, ..Input::frequency("shift", 0.0) }.range(-1000.0, 1000.0).depth(-10.0, 10.0),
        ]
    }

    fn state(&self, _: &EngineConfig, _capacity: usize) -> Self::State {}

    #[inline]
    fn change(&self, _: &mut (), own: &[f32], _: usize, p: &mut Partial) {
        let n = p.number;
        if n < 1.0 {
            return;
        }
        let (stiffness, power, shift) = (own[0], own[1], own[2]);
        let mut f = p.frequency;
        if stiffness != 0.0 {
            f *= (1.0 + stiffness * n * n).max(0.0).sqrt();
        }
        if power != 1.0 {
            f *= libm::powf(n, power - 1.0);
        }
        p.frequency = f + shift;
    }
}
