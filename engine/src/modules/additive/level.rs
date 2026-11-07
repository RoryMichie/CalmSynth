//! The level: chosen partials turned up or down, by an amplitude and by dB, as the gain module
//! does sound: amplitude' = amplitude * multiplier * 10^(dB / 20). With choosing, the way to lift
//! a band, mute the even partials, or swell partials 2 to 5 with an envelope on its amplitude.

use crate::module::{Combines, EngineConfig, Input};
use crate::partials::Partial;

use super::shaper::{Shape, Shaper};

/// Chosen partials turned up or down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LevelShape;

/// The level module.
pub type Level = Shaper<LevelShape>;

impl Shape for LevelShape {
    const NAME: &'static str = "additive/level";
    const SHORT: &'static str = "level";
    type State = ();

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("amplitude", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::decibels("dB", 0.0).unit("").range(-60.0, 24.0).depth(-6.0, 6.0),
        ]
    }

    fn state(&self, _: &EngineConfig, _capacity: usize) -> Self::State {}

    #[inline]
    fn change(&self, _: &mut (), own: &[f32], _: usize, p: &mut Partial) {
        p.amplitude *= own[0] * own[1];
    }
}
