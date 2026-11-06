//! The tilt: a slope across the partials, so many dB an octave about a pivot, and the odd and the
//! even partials, by number, turned apart:
//!
//! ```text
//! amplitude' = amplitude * 10^((tilt * log2(f / pivot)) / 20) * (odd n ? odd gain : even gain)
//! ```
//!
//! A tilt of -6 dB an octave turns a flat spectrum into a saw's, -3 into pink noise's; positive
//! brightens. Partial 1 is odd. Taking the even partials away (-60 dB or below) leaves a square's
//! sort of hollowness in any source; taking the odd ones away puts the sound an octave up.

use crate::module::{Combines, EngineConfig, Input, Signal};
use crate::partials::Partial;

use super::shaper::{Shape, Shaper};

/// A slope across the partials, and odd against even.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TiltShape;

/// The tilt module.
pub type Tilt = Shaper<TiltShape>;

impl Shape for TiltShape {
    const NAME: &'static str = "additive/tilt";
    const SHORT: &'static str = "tilt";
    type State = ();

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("tilt", 0.0, Combines::Adds).unit("dB an octave").range(-24.0, 24.0).depth(-3.0, 3.0),
            Input { signal: Signal::Mono, ..Input::frequency("pivot", 1000.0) }.range(20.0, 20_000.0).pitched(),
            Input::decibels("odd", 0.0).range(-60.0, 24.0).depth(-6.0, 6.0),
            Input::decibels("even", 0.0).range(-60.0, 24.0).depth(-6.0, 6.0),
        ]
    }

    fn state(&self, _: &EngineConfig) -> Self::State {}

    #[inline]
    fn change(&self, _: &(), own: &[&[f32]], k: usize, _: usize, p: &mut Partial) {
        let (tilt, pivot) = (own[0][k], own[1][k]);
        let f = p.frequency.abs();
        let sloped = if tilt == 0.0 || f <= 0.0 || pivot <= 0.0 {
            1.0
        } else {
            libm::exp2f(tilt * libm::log2f(f / pivot) * (std::f32::consts::LOG2_10 / 20.0))
        };
        let odd = (p.number.round() as i64).rem_euclid(2) == 1;
        p.amplitude *= sloped * if odd { own[2][k] } else { own[3][k] };
    }
}
