//! The compressor: a compressor on every chosen partial by itself, each partial's level turned
//! down above a threshold as a compressor turns down a sound, and brought back by the makeup. As
//! the spectral compressor is to a sound, this is to partials, but exact: a partial's level is
//! known, not measured, so there is no window, no latency, and nothing smeared. Heavy, with a low
//! threshold, it evens the partials out, as OTT does a mix, bringing the quiet ones up beside the
//! loud.
//!
//! For a partial at L dB, above the threshold T by o = L - T, with a ratio R and a knee K:
//!
//! ```text
//! gain = 0                                  where 2 o < -K
//! gain = (1 / R - 1) (o + K / 2)^2 / (2 K)  where |2 o| <= K
//! gain = (1 / R - 1) o                      where 2 o > K
//! ```
//!
//! in dB, and each partial's gain moves towards that by its attack where it is turning down more
//! and its release where less, 60 dB of the way in each (docs/principles.md, section 1), a frame
//! at a time. A ratio below 1 expands instead. Every partial's gain begins at 0 dB with each note.

use crate::module::{Combines, EngineConfig, Input};
use crate::partials::Partial;

use super::shaper::{Shape, Shaper};

/// A compressor on every chosen partial.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CompressorShape;

/// The compressor module.
pub type PartialCompressor = Shaper<CompressorShape>;

const THRESHOLD: usize = 0;
const RATIO: usize = 1;
const KNEE: usize = 2;
const ATTACK: usize = 3;
const RELEASE: usize = 4;
const MAKEUP: usize = 5;

/// Each partial's gain, in dB, and how long a frame is.
pub struct CompressorState {
    gains: Box<[f32]>,
    seconds: f32,
}

/// What a gain keeps of the way still to go after a frame of `seconds`, for a time to go 60 dB
/// of the way.
fn kept(seconds: f32, time: f32) -> f32 {
    if time <= 0.0 { 0.0 } else { libm::exp2f(-3.0 * std::f32::consts::LOG2_10 * seconds / time) }
}

impl Shape for CompressorShape {
    const NAME: &'static str = "compressor (additive)";
    const SHORT: &'static str = "compressor";
    type State = CompressorState;

    fn inputs(&self) -> Vec<Input> {
        let decibels = |name, rest, low, high| {
            Input::parameter(name, rest, Combines::Adds).unit("dB").range(low, high).depth(-6.0, 6.0)
        };
        let seconds = |name, rest, most| Input::parameter(name, rest, Combines::Adds).unit("seconds").range(0.0, most);
        vec![
            decibels("threshold", -24.0, -80.0, 0.0),
            Input::parameter("ratio", 4.0, Combines::Adds).range(0.1, 50.0).depth(-1.0, 1.0),
            decibels("knee", 6.0, 0.0, 24.0),
            seconds("attack", 0.01, 1.0).depth(-0.005, 0.005),
            seconds("release", 0.2, 5.0).depth(-0.05, 0.05),
            decibels("makeup", 0.0, -24.0, 48.0),
        ]
    }

    fn state(&self, _: &EngineConfig, capacity: usize) -> Self::State {
        CompressorState { gains: vec![0.0; capacity].into_boxed_slice(), seconds: 0.0 }
    }

    fn state_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        capacity * std::mem::size_of::<f32>()
    }

    fn begin(&self, state: &mut CompressorState, _: &crate::module::Note, _: &[f32], seconds: f32) {
        state.seconds = seconds;
    }

    fn note_on(&self, state: &mut CompressorState, _: bool) {
        state.gains.fill(0.0);
    }

    #[inline]
    fn change(&self, state: &mut CompressorState, own: &[f32], at: usize, p: &mut Partial) {
        let level = 20.0 * libm::log10f(p.amplitude.abs().max(1e-12));
        let over = level - own[THRESHOLD];
        let (slope, knee) = (1.0 / own[RATIO].max(1e-3) - 1.0, own[KNEE].max(0.0));
        let target = if 2.0 * over < -knee {
            0.0
        } else if knee > 0.0 && 2.0 * over.abs() <= knee {
            slope * (over + knee / 2.0) * (over + knee / 2.0) / (2.0 * knee)
        } else {
            slope * over
        };
        let gain = &mut state.gains[at];
        let time = if target < *gain { own[ATTACK] } else { own[RELEASE] };
        *gain = target + (*gain - target) * kept(state.seconds, time);
        p.amplitude *= libm::exp2f((*gain + own[MAKEUP]) * (std::f32::consts::LOG2_10 / 20.0));
    }
}
