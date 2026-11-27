//! The lag: each partial's level and pitch following what it is given, slowly: the spectrum
//! smeared in time. A level rising moves at the attack and falling at the release, each a time
//! constant, the time to go 63 percent of the way (docs/principles.md, section 1); a frequency
//! moves in pitch at the glide, the time to arrive, 99.9 percent of the way, as a note's glide
//! is the time to arrive. A partial that stops coming fades at the release rather than at once, and one that
//! starts from silence starts at its own frequency. Hold freezes every partial where it is, the
//! sound held on a moment however what comes in moves: a spectral freeze.
//!
//! Each slot is followed as one partial, so the lag follows a source's partials as they are
//! numbered; a partial moved to another slot, as a merge or skip unheard may, is heard to glide
//! from where that slot's partial was.
//!
//! A partial not chosen passes as it came.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, GATE_OPENS, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::modules::dynamics::left_after;
use crate::partials::{Context, List, Partial, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange};

use super::choose::Choose;

/// The quietest a partial followed is before it is let go.
const SILENT: f32 = 1e-6;

/// Each partial's level and pitch following slowly.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lag {
    pub choose: Choose,
}

impl Lag {
    pub const PARTIALS: usize = 0;
    pub const ATTACK: usize = 1;
    pub const RELEASE: usize = 2;
    pub const GLIDE: usize = 3;
    pub const HOLD: usize = 4;
}

/// What a pitch keeps of the way still to go after a frame of `seconds`, for a time to go 99.9
/// percent of the way.
fn kept_gliding(seconds: f32, time: f32) -> f32 {
    if time <= 0.0 { 0.0 } else { libm::exp2f(-3.0 * std::f32::consts::LOG2_10 * seconds / time) }
}

struct LagUnit {
    choose: Choose,
    /// Each slot's partial as followed, its frequency as log2 of its size in hertz, and the
    /// frequency's sign, which FM's sidebands folded below 0 Hz have turned.
    followed: Box<[Partial]>,
    signs: Box<[f32]>,
    /// Slots up to the highest followed that sounds.
    top: usize,
    /// Whether a partial no longer given is fading.
    releasing: bool,
}

impl ModuleSpec for Lag {
    fn name(&self) -> &'static str {
        "lag"
    }

    fn short_name(&self) -> &'static str {
        "lag"
    }

    fn settings(&self) -> Vec<Setting> {
        self.choose.settings()
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        self.choose.unused()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match self.choose.with(name, change) {
            Some(choose) => Ok(Arc::new(Self { choose: choose? })),
            None => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        let seconds = |name, rest, most| Input::parameter(name, rest, Combines::Adds).unit("seconds").range(0.0, most);
        let mut inputs = vec![
            Input::partials("partials"),
            seconds("attack", 0.007, 10.0).depth(-0.002, 0.002),
            seconds("release", 0.07, 30.0).depth(-0.02, 0.02),
            seconds("glide", 0.1, 10.0).depth(-0.02, 0.02),
            Input::parameter("hold", 0.0, Combines::Adds).range(0.0, 1.0),
        ];
        inputs.extend(self.choose.inputs());
        inputs
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, _: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(LagUnit {
            choose: self.choose.clone(),
            followed: vec![Partial::default(); capacity].into_boxed_slice(),
            signs: vec![1.0; capacity].into_boxed_slice(),
            top: 0,
            releasing: false,
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        std::mem::size_of::<LagUnit>()
            + capacity * (std::mem::size_of::<Partial>() + std::mem::size_of::<f32>())
            + self.choose.memory()
    }
}

impl Unit for LagUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let heard = context.list();
        let [attack, release, glide, hold, from, to, edge] = [0, 1, 2, 3, 4, 5, 6].map(|at| context.values[at]);
        let held = hold >= GATE_OPENS;
        let (rising, falling) = (left_after(context.seconds, attack), left_after(context.seconds, release));
        // Glide's time is to 99.9 percent of the way, 60 dB of it.
        let gliding = kept_gliding(context.seconds, glide);
        let reach = heard.len.max(self.top);
        let (mut top, mut releasing) = (0, false);
        for at in 0..reach {
            let given = heard.get(at);
            let f = &mut self.followed[at];
            if !held {
                if given.empty() {
                    f.amplitude *= falling;
                } else {
                    let log = libm::log2f(given.frequency.abs().max(1e-3));
                    self.signs[at] = if given.frequency < 0.0 { -1.0 } else { 1.0 };
                    if f.amplitude == 0.0 {
                        f.frequency = log;
                    } else {
                        f.frequency = log + (f.frequency - log) * gliding;
                    }
                    let keep = if given.amplitude.abs() > f.amplitude.abs() { rising } else { falling };
                    f.amplitude = given.amplitude + (f.amplitude - given.amplitude) * keep;
                    f.pan = given.pan;
                    f.phase = given.phase;
                    f.number = given.number;
                }
                if f.amplitude.abs() < SILENT && given.empty() {
                    *f = Partial::default();
                }
            }
            let lagged = if f.amplitude == 0.0 && f.number == 0.0 {
                Partial::default()
            } else {
                Partial { frequency: libm::exp2f(f.frequency) * self.signs[at], ..*f }
            };
            if !lagged.empty() {
                top = at + 1;
                releasing |= given.empty();
            }
            let chosen = if given.empty() {
                self.choose.weight(&lagged, from, to, edge)
            } else {
                self.choose.weight(&given, from, to, edge)
            };
            let base = if given.empty() { Partial { amplitude: 0.0, ..lagged } } else { given };
            out.set(at, base.towards(lagged, chosen));
        }
        self.top = top;
        self.releasing = releasing;
        out.len = heard.len.max(top);
    }

    fn note_on(&mut self, first: bool) {
        if first {
            self.followed.fill(Partial::default());
            self.top = 0;
            self.releasing = false;
        }
    }

    fn holds(&self) -> bool {
        self.releasing
    }
}
