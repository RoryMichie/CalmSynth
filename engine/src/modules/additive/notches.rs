//! The notches: a phaser's or a flanger's comb of notches, as a curve over the partials, moving.
//!
//! A phaser or flanger adds a sound to a copy of itself shifted in phase by an amount that grows
//! with frequency, phi(f), and so cancels it wherever the shift is half a cycle: |1 + e^(i phi)| / 2
//! = |cos(phi / 2)|. Here phi is chosen outright, so the notches are wherever one likes:
//!
//! ```text
//! octaves apart: phi(f) = 2 pi (log2(f / lowest) / spacing - position)   a notch every so many octaves, as a phaser
//! hertz apart:   phi(f) = 2 pi (f / spacing - position)                  a notch every so many hertz, as a flanger
//! gain = 1 - depth * window(f) * (1 - |cos(phi / 2)| ^ (1 / sharpness))
//! window = sin^2 tapers over the first and last fade / 2 of the octaves from lowest to highest,
//!          1 between
//! ```
//!
//! The position, in cycles, moves every notch along by that share of the spacing; the rate adds
//! that many cycles a second to it, running on from the note's start, so the notches rise for ever
//! (or fall, below 0) without an LFO. The window fades the notches in above the lowest and out
//! below the highest, over a share of the octaves between them, the fade: at 0 every notch is
//! whole from the lowest to the highest, and at 1 the fade takes the whole way, sin^2 across it,
//! so notches rising for ever fade out at the top as new ones fade in at the bottom, the barber
//! pole phaser, which on sound takes a bank of phasers crossfaded in turn. A sharpness above 1
//! makes the notches narrow, below 1 wide.

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Note, Signal};
use crate::partials::Partial;
use crate::settings::{Setting, SettingChange, SettingValue};

use super::shaper::{Shape, Shaper};

/// How the notches are spaced.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spacing {
    Octaves,
    Hertz,
}

const SPACINGS: [Spacing; 2] = [Spacing::Octaves, Spacing::Hertz];
const SPACING_NAMES: &[&str] = &["octaves apart", "hertz apart"];

/// A comb of moving notches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotchesShape {
    pub spacing: Spacing,
}

impl Default for NotchesShape {
    fn default() -> Self {
        Self { spacing: Spacing::Octaves }
    }
}

/// The notches module.
pub type Notches = Shaper<NotchesShape>;

/// The position at each sample of a span, the rate run on.
pub struct NotchesState {
    run: f64,
    period: f64,
    position: [f32; crate::module::CHUNK],
}

const SPACING: usize = 0;
const POSITION: usize = 1;
const RATE: usize = 2;
const DEPTH: usize = 3;
const SHARPNESS: usize = 4;
const LOWEST: usize = 5;
const HIGHEST: usize = 6;
const FADE: usize = 7;

impl Shape for NotchesShape {
    const NAME: &'static str = "additive/notches";
    const SHORT: &'static str = "notches";
    type State = NotchesState;

    fn inputs(&self) -> Vec<Input> {
        let hertz = |name, rest| Input { signal: Signal::Mono, ..Input::frequency(name, rest) }.range(20.0, 20_000.0).pitched();
        vec![
            match self.spacing {
                Spacing::Octaves => {
                    Input::parameter("spacing", 1.0, Combines::Adds).unit("octaves").range(0.05, 4.0).depth(-0.1, 0.1)
                }
                Spacing::Hertz => {
                    Input { signal: Signal::Mono, ..Input::frequency("spacing", 200.0) }.range(1.0, 5000.0).pitched()
                }
            },
            Input::parameter("position", 0.0, Combines::Adds).unit("cycles").range(0.0, 1.0),
            Input::parameter("rate", 0.0, Combines::Adds).unit("Hz").range(-10.0, 10.0).depth(-0.1, 0.1),
            Input::parameter("depth", 1.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("sharpness", 1.0, Combines::Adds).range(0.1, 8.0),
            hertz("lowest", 40.0),
            hertz("highest", 16_000.0),
            Input::parameter("fade", 0.3, Combines::Adds).range(0.0, 1.0),
        ]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "spacing",
            value: SettingValue::Choice {
                chosen: SPACINGS.iter().position(|&s| s == self.spacing).unwrap_or(0),
                options: SPACING_NAMES,
            },
        }]
    }

    fn with(&self, name: &str, change: &SettingChange) -> Option<Result<Self, EditError>> {
        match name {
            "spacing" => Some(change.choice(SPACING_NAMES).map(|chosen| Self { spacing: SPACINGS[chosen] })),
            _ => None,
        }
    }

    fn state(&self, config: &EngineConfig) -> Self::State {
        NotchesState { run: 0.0, period: 1.0 / config.sample_rate, position: [0.0; crate::module::CHUNK] }
    }

    fn begin(&self, state: &mut NotchesState, _: &Note, own: &[&[f32]], span: usize) {
        for k in 0..span {
            let moved = state.run + f64::from(own[POSITION][k]);
            state.position[k] = moved.rem_euclid(1.0) as f32;
            state.run += f64::from(own[RATE][k]) * state.period;
            if !(0.0..1.0).contains(&state.run) {
                state.run = state.run.rem_euclid(1.0);
            }
        }
    }

    fn note_on(&self, state: &mut NotchesState, first: bool) {
        if first {
            state.run = 0.0;
        }
    }

    #[inline]
    fn change(&self, state: &NotchesState, own: &[&[f32]], k: usize, _: usize, p: &mut Partial) {
        let f = p.frequency.abs();
        let (lowest, highest) = (own[LOWEST][k].max(1e-3), own[HIGHEST][k]);
        if f <= lowest || f >= highest || f <= 0.0 {
            return;
        }
        let spacing = own[SPACING][k].max(1e-6);
        let across = libm::log2f(f / lowest);
        let cycles = match self.spacing {
            Spacing::Octaves => across / spacing,
            Spacing::Hertz => f / spacing,
        } - state.position[k];
        // |cos(phi / 2)| with phi = 2 pi cycles: the cosine of half a turn of the cycles.
        let open = libm::cosf(std::f32::consts::PI * cycles).abs();
        let sharpness = own[SHARPNESS][k].max(1e-3);
        let open = if sharpness == 1.0 { open } else { libm::powf(open, 1.0 / sharpness) };
        let window = {
            // Where the partial is from the lowest (0) to the highest (1), and how near an end.
            let u = across / libm::log2f(highest / lowest);
            let end = u.min(1.0 - u);
            let fade = own[FADE][k].clamp(0.0, 1.0);
            if end * 2.0 >= fade {
                1.0
            } else {
                let s = libm::sinf(std::f32::consts::PI * end / fade);
                s * s
            }
        };
        p.amplitude *= 1.0 - own[DEPTH][k].clamp(0.0, 1.0) * window * (1.0 - open);
    }
}
