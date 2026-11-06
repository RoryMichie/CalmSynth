//! The spread: each partial placed across the stereo field, added to the pan it came with and
//! held from -1 to 1, so a sound gets wide with no copy of it and no delay: summed to mono the
//! partials are all there at their levels, as a balance leaves the side a partial is on as it was.
//!
//! * **alternate:** odd partials left, even right, by number.
//! * **random:** each partial at a place drawn from its number, the same every time.
//! * **rotate:** each partial swinging from side to side at the rate, a sine, each at its own phase
//!   by its number (golden-ratio steps, so no two near ones swing together), the sound turning
//!   inside itself.
//!
//! Each is times the width. Partials below the "mono below" frequency stay where they came, with
//! an octave's fade above it, so a bass keeps its centre.

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Note, Signal};
use crate::partials::Partial;
use crate::settings::{Setting, SettingChange, SettingValue};

use super::shaper::{Shape, Shaper};

/// How the partials are placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placing {
    Alternate,
    Random,
    Rotate,
}

const PLACINGS: [Placing; 3] = [Placing::Alternate, Placing::Random, Placing::Rotate];
const PLACING_NAMES: &[&str] = &["alternate", "random", "rotate"];

/// Partials placed across the stereo field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpreadShape {
    pub placing: Placing,
}

impl Default for SpreadShape {
    fn default() -> Self {
        Self { placing: Placing::Alternate }
    }
}

/// The spread module.
pub type Spread = Shaper<SpreadShape>;

pub struct SpreadState {
    run: f64,
    period: f64,
    turn: [f32; crate::module::CHUNK],
}

const WIDTH: usize = 0;
const RATE: usize = 1;
const MONO_BELOW: usize = 2;

/// The golden ratio's fraction, the step between partials' phases.
const GOLDEN: f32 = 0.618_034;

/// A place from -1 to 1 drawn from a number, by splitmix's finalizer.
fn drawn(n: f32) -> f32 {
    let mut z = (n.round() as i64 as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
}

impl Shape for SpreadShape {
    const NAME: &'static str = "additive/spread";
    const SHORT: &'static str = "spread";
    type State = SpreadState;

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("width", 1.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("rate", 0.5, Combines::Adds).unit("Hz").range(0.0, 20.0).used(self.placing == Placing::Rotate),
            Input { signal: Signal::Mono, ..Input::frequency("mono below", 0.0) }.range(0.0, 1000.0).pitched(),
        ]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "placing",
            value: SettingValue::Choice {
                chosen: PLACINGS.iter().position(|&p| p == self.placing).unwrap_or(0),
                options: PLACING_NAMES,
            },
        }]
    }

    fn with(&self, name: &str, change: &SettingChange) -> Option<Result<Self, EditError>> {
        match name {
            "placing" => Some(change.choice(PLACING_NAMES).map(|chosen| Self { placing: PLACINGS[chosen] })),
            _ => None,
        }
    }

    fn state(&self, config: &EngineConfig) -> Self::State {
        SpreadState { run: 0.0, period: 1.0 / config.sample_rate, turn: [0.0; crate::module::CHUNK] }
    }

    fn begin(&self, state: &mut SpreadState, _: &Note, own: &[&[f32]], span: usize) {
        for k in 0..span {
            state.turn[k] = state.run as f32;
            state.run += f64::from(own[RATE][k]) * state.period;
            if !(0.0..1.0).contains(&state.run) {
                state.run = state.run.rem_euclid(1.0);
            }
        }
    }

    #[inline]
    fn change(&self, state: &SpreadState, own: &[&[f32]], k: usize, _: usize, p: &mut Partial) {
        let place = match self.placing {
            Placing::Alternate => {
                if (p.number.round() as i64).rem_euclid(2) == 1 { -1.0 } else { 1.0 }
            }
            Placing::Random => drawn(p.number),
            Placing::Rotate => {
                let phase = (state.turn[k] + p.number * GOLDEN).rem_euclid(1.0);
                libm::sinf(std::f32::consts::TAU * phase)
            }
        };
        let below = own[MONO_BELOW][k];
        let f = p.frequency.abs();
        let away = if below <= 0.0 {
            1.0
        } else if f <= below {
            0.0
        } else {
            libm::log2f(f / below).min(1.0)
        };
        p.pan = (p.pan + own[WIDTH][k] * away * place).clamp(-1.0, 1.0);
    }
}
