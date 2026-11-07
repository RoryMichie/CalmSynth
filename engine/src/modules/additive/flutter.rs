//! The flutter: every chosen partial wandering a little in level and in pitch, each on a random
//! path of its own, as a bowed string's, a breath's, or a voice's partials do: what a still
//! spectrum lacks to sound like something played. A chorus or an LFO moves a whole sound together;
//! here no two partials move alike.
//!
//! Each partial's path is a run of random values from -1 to 1, one every so often, eased from
//! each to the next by 3 x^2 - 2 x^3, so it never jumps:
//!
//! ```text
//! amplitude' = amplitude * 10^(depth * scale * a(t) / 20)        depth in dB
//! frequency' = frequency * 2^(pitch * scale * p(t) / 1200)        pitch in cents
//! scale      = ratio ^ log2(f / pivot)
//! ```
//!
//! a and p two paths of the partial's own. A partial's new value comes the rate's times a second,
//! each partial's rate drawn between 0.6 and 1.4 times it, so they never fall into step. A ratio
//! above 1 makes the partials above the pivot wander more and those below less, as a real
//! source's high partials do. The paths are drawn afresh for every note, from the note's own
//! random value, so two notes never flutter alike and a rendering is the same every time.

use crate::module::{Combines, EngineConfig, Input, Note, Signal};
use crate::partials::Partial;

use super::shaper::{Shape, Shaper};

/// Every chosen partial wandering in level and pitch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FlutterShape;

/// The flutter module.
pub type Flutter = Shaper<FlutterShape>;

const DEPTH: usize = 0;
const PITCH: usize = 1;
const RATE: usize = 2;
const PIVOT: usize = 3;
const RATIO: usize = 4;

/// Each partial's two paths: where each comes from and goes to, how far along, and how many
/// steps it has taken.
pub struct FlutterState {
    seed: u64,
    fresh: bool,
    seconds: f32,
    from: Box<[[f32; 2]]>,
    to: Box<[[f32; 2]]>,
    along: Box<[f32]>,
    steps: Box<[u32]>,
}

/// A number from -1 to 1 drawn from a seed, by splitmix's finalizer.
fn drawn(seed: u64) -> f32 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
}

impl FlutterState {
    /// Path `path` of slot `at`'s value at step `step`.
    fn value(&self, at: usize, step: u32, path: u64) -> f32 {
        drawn(self.seed ^ ((at as u64) << 34) ^ (u64::from(step) << 2) ^ path)
    }
}

impl Shape for FlutterShape {
    const NAME: &'static str = "additive/flutter";
    const SHORT: &'static str = "flutter";
    type State = FlutterState;

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("depth", 3.0, Combines::Adds).unit("dB").range(0.0, 24.0).depth(-1.0, 1.0),
            Input::parameter("pitch", 0.0, Combines::Adds).unit("cents").range(0.0, 100.0).depth(-2.0, 2.0),
            Input::parameter("rate", 4.0, Combines::Adds).unit("Hz").range(0.0, 40.0).depth(-1.0, 1.0),
            Input { signal: Signal::Mono, ..Input::frequency("pivot", 440.0) }.range(20.0, 20_000.0).pitched(),
            Input::parameter("ratio", 1.0, Combines::Adds).range(0.25, 4.0).depth(-0.1, 0.1),
        ]
    }

    fn state(&self, _: &EngineConfig, capacity: usize) -> Self::State {
        FlutterState {
            seed: 0,
            fresh: true,
            seconds: 0.0,
            from: vec![[0.0; 2]; capacity].into_boxed_slice(),
            to: vec![[0.0; 2]; capacity].into_boxed_slice(),
            along: vec![0.0; capacity].into_boxed_slice(),
            steps: vec![0; capacity].into_boxed_slice(),
        }
    }

    fn state_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        capacity * (4 * std::mem::size_of::<f32>() + std::mem::size_of::<f32>() + std::mem::size_of::<u32>())
    }

    fn begin(&self, state: &mut FlutterState, note: &Note, _: &[f32], seconds: f32) {
        state.seconds = seconds;
        if state.fresh {
            state.fresh = false;
            state.seed = u64::from(note.random.to_bits()) << 32 | u64::from(note.random_2.to_bits());
            state.steps.fill(0);
            state.along.fill(0.0);
            for at in 0..state.from.len() {
                state.from[at] = [state.value(at, 0, 0), state.value(at, 0, 1)];
                state.to[at] = [state.value(at, 1, 0), state.value(at, 1, 1)];
            }
            state.steps.fill(1);
        }
    }

    fn note_on(&self, state: &mut FlutterState, _: bool) {
        state.fresh = true;
    }

    #[inline]
    fn change(&self, state: &mut FlutterState, own: &[f32], at: usize, p: &mut Partial) {
        // Its own rate, between 0.6 and 1.4 times the rate.
        let rate = own[RATE].max(0.0) * (1.0 + 0.4 * drawn(at as u64 ^ 0x5157_4E44));
        state.along[at] += rate * state.seconds;
        while state.along[at] >= 1.0 {
            state.along[at] -= 1.0;
            state.from[at] = state.to[at];
            state.steps[at] += 1;
            let step = state.steps[at];
            state.to[at] = [state.value(at, step, 0), state.value(at, step, 1)];
        }
        let x = state.along[at];
        let eased = x * x * (3.0 - 2.0 * x);
        let [from, to] = [state.from[at], state.to[at]];
        let level = from[0] + (to[0] - from[0]) * eased;
        let pitch = from[1] + (to[1] - from[1]) * eased;
        let f = p.frequency.abs().max(1e-3);
        let scale = libm::powf(own[RATIO].max(1e-3), libm::log2f(f / own[PIVOT].max(1e-3)));
        p.amplitude *= libm::exp2f(own[DEPTH] * scale * level * (std::f32::consts::LOG2_10 / 20.0));
        p.frequency *= libm::exp2f(own[PITCH] * scale * pitch / 1200.0);
    }
}
