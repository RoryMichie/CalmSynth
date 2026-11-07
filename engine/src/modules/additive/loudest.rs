//! The loudest: the loudest partials kept and the rest silenced, by a count, and by how far
//! below the loudest a partial may be. Each frame the partials heard are ranked by level; those
//! chosen that fall outside are silenced, the render fading them over a frame. A sparse, glassy
//! sound of its own, the spectrum thinned to its peaks, and a way to bound what a large list costs.
//!
//! Every partial heard is ranked, chosen or not; the choosing says which may be silenced.

use crate::module::{Combines, EngineConfig, Input, Note};
use crate::partials::{List, Partial};

use super::shaper::{Shape, Shaper};

/// The loudest partials kept.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoudestShape;

/// The loudest module.
pub type Loudest = Shaper<LoudestShape>;

const COUNT: usize = 0;
const WITHIN: usize = 1;

pub struct LoudestState {
    /// Every partial's size, set aside to be ranked.
    sizes: Box<[f32]>,
    count: usize,
    within: f32,
    /// The least size kept this frame.
    least: f32,
}

impl Shape for LoudestShape {
    const NAME: &'static str = "additive/loudest";
    const SHORT: &'static str = "loudest";
    type State = LoudestState;

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("count", 32.0, Combines::Adds).range(1.0, 1024.0).depth(-8.0, 8.0),
            Input::parameter("within", 60.0, Combines::Adds).unit("dB").range(0.0, 120.0).depth(-6.0, 6.0),
        ]
    }

    fn state(&self, _: &EngineConfig, capacity: usize) -> Self::State {
        LoudestState { sizes: vec![0.0; capacity].into_boxed_slice(), count: 1, within: 0.0, least: 0.0 }
    }

    fn state_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        capacity * std::mem::size_of::<f32>()
    }

    fn begin(&self, state: &mut LoudestState, _: &Note, own: &[f32], _: f32) {
        state.count = own[COUNT].round().max(1.0) as usize;
        state.within = libm::powf(10.0, -own[WITHIN].max(0.0) / 20.0);
    }

    fn survey(&self, state: &mut LoudestState, heard: &List) {
        let mut m = 0;
        for at in 0..heard.len {
            let size = heard.amplitude[at].abs();
            if size > 0.0 {
                state.sizes[m] = size;
                m += 1;
            }
        }
        let sizes = &mut state.sizes[..m];
        let loudest = sizes.iter().fold(0.0f32, |a, &b| a.max(b));
        let mut least = loudest * state.within;
        if m > state.count {
            let (_, nth, _) = sizes.select_nth_unstable_by(state.count - 1, |a, b| b.total_cmp(a));
            least = least.max(*nth);
        }
        state.least = least;
    }

    #[inline]
    fn change(&self, state: &mut LoudestState, _: &[f32], _: usize, p: &mut Partial) {
        if p.amplitude.abs() < state.least {
            p.amplitude = 0.0;
        }
    }
}
