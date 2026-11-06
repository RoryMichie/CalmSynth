//! The envelopes: an envelope for every partial, its times scaled by the partial's frequency, so
//! that high partials die before low ones as they do in anything struck or plucked. Each partial's
//! level is multiplied by
//!
//! ```text
//! held:     e(t) = min(t / attack, 1) * (sustain + (1 - sustain) * 10^(-3 t / T))
//! released: e(t) = e(r) * 10^(-3 (t - r) / R)
//! T = decay * ratio ^ log2(f / pivot),   R = release * ratio ^ log2(f / pivot)
//! ```
//!
//! t is the time since the key went down and r when it came up. The decay and release are times
//! to fall 60 dB (docs/principles.md, section 1), at the pivot; a ratio of 0.5 halves them every
//! octave up and doubles them every octave down, 1 leaves every partial alike. A real string's
//! partials die roughly as a ratio of 0.6 to 0.8 has them; a bell's spread wider.
//!
//! Every partial is worked out afresh from the times, so the module keeps no level for any of
//! them: it costs a power of ten a partial a frame, and a partial that glides changes its decay as
//! it goes. A key pressed starts every envelope again from nothing. It holds its voice after the
//! key until the longest release of any partial heard since the key went down has fallen 100 dB,
//! five thirds of that release: the lowest partial's, where the ratio is below 1.

use crate::module::{Combines, EngineConfig, Input, Note, Signal};
use crate::partials::Partial;

use super::shaper::{Shape, Shaper};

/// An envelope for every partial.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnvelopesShape;

/// The envelopes module.
pub type Envelopes = Shaper<EnvelopesShape>;

pub struct EnvelopesState {
    period: f32,
    /// Samples since the key went down, and when it came up, if it has.
    since: u64,
    released: Option<u64>,
    /// The seconds since the key, and since it came up (below 0 while held), at each sample of a span.
    held: [f32; crate::module::CHUNK],
    after: [f32; crate::module::CHUNK],
    /// The longest release of any partial sounding since the key, in seconds.
    longest: std::cell::Cell<f32>,
}

const ATTACK: usize = 0;
const DECAY: usize = 1;
const SUSTAIN: usize = 2;
const RELEASE: usize = 3;
const PIVOT: usize = 4;
const RATIO: usize = 5;

/// 10^(-3 t / time): what is left of 1 after falling 60 dB over `time` seconds for t of them.
#[inline]
fn fallen(t: f32, time: f32) -> f32 {
    if time <= 0.0 {
        return if t > 0.0 { 0.0 } else { 1.0 };
    }
    libm::exp2f(-3.0 * std::f32::consts::LOG2_10 * t / time)
}

impl Shape for EnvelopesShape {
    const NAME: &'static str = "additive/envelopes";
    const SHORT: &'static str = "envelopes";
    type State = EnvelopesState;

    fn inputs(&self) -> Vec<Input> {
        let seconds = |name, rest, most| Input::parameter(name, rest, Combines::Adds).unit("seconds").range(0.0, most);
        vec![
            seconds("attack", 0.002, 2.0).depth(-0.001, 0.001),
            seconds("decay", 2.0, 30.0).depth(-0.5, 0.5),
            Input::parameter("sustain", 0.0, Combines::Adds).range(0.0, 1.0),
            seconds("release", 0.3, 10.0).depth(-0.1, 0.1),
            Input { signal: Signal::Mono, ..Input::frequency("pivot", 440.0) }.range(20.0, 20_000.0).pitched(),
            Input::parameter("ratio", 0.7, Combines::Adds).range(0.1, 2.0).depth(-0.1, 0.1),
        ]
    }

    fn state(&self, config: &EngineConfig) -> Self::State {
        let chunk = [0.0; crate::module::CHUNK];
        EnvelopesState {
            period: (1.0 / config.sample_rate) as f32,
            since: 0,
            released: None,
            held: chunk,
            after: chunk,
            longest: std::cell::Cell::new(0.0),
        }
    }

    fn begin(&self, state: &mut EnvelopesState, note: &Note, _: &[&[f32]], span: usize) {
        if !note.gate && state.released.is_none() {
            state.released = Some(state.since);
        }
        for k in 0..span {
            let now = state.since + k as u64;
            state.held[k] = now as f32 * state.period;
            state.after[k] = state.released.map_or(-1.0, |released| (now - released.min(now)) as f32 * state.period);
        }
        state.since += span as u64;
    }

    fn note_on(&self, state: &mut EnvelopesState, _: bool) {
        state.since = 0;
        state.released = None;
        state.longest.set(0.0);
    }

    fn holds(&self, state: &EnvelopesState) -> bool {
        match state.released {
            None => true,
            Some(released) => {
                let after = (state.since - released.min(state.since)) as f32 * state.period;
                after < state.longest.get() * (100.0 / 60.0)
            }
        }
    }

    #[inline]
    fn change(&self, state: &EnvelopesState, own: &[&[f32]], k: usize, _: usize, p: &mut Partial) {
        let f = p.frequency.abs().max(1e-3);
        let pivot = own[PIVOT][k].max(1e-3);
        let scale = libm::powf(own[RATIO][k].max(1e-6), libm::log2f(f / pivot));
        let (decay, release) = (own[DECAY][k] * scale, own[RELEASE][k] * scale);
        let (attack, sustain) = (own[ATTACK][k], own[SUSTAIN][k].clamp(0.0, 1.0));
        if p.amplitude != 0.0 && release > state.longest.get() {
            state.longest.set(release);
        }
        let at = |t: f32| {
            let rise = if attack <= 0.0 { 1.0 } else { (t / attack).min(1.0) };
            rise * (sustain + (1.0 - sustain) * fallen(t, decay))
        };
        let after = state.after[k];
        let level = if after < 0.0 {
            at(state.held[k])
        } else {
            at(state.held[k] - after) * fallen(after, release)
        };
        p.amplitude *= level;
    }
}
