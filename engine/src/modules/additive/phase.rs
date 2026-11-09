//! The phase: every chosen partial's phase set, the spectrum kept and the wave changed. What a
//! wave's partials' phases are says how peaky it is, which matters to whatever follows the
//! render, a distortion above all, and to the saturator.
//!
//! * **zero:** every partial at 0, sines starting together.
//! * **alternate:** odd partials at 0, even at half a cycle, by number.
//! * **random:** each at a phase drawn from its number and the note, afresh for each note.
//! * **Schroeder's:** each partial's phase from the power of those below it, in cycles,
//!
//!   ```text
//!   phase(n) = sum over k < n of (n - k) p(k),   p(k) = a(k)^2 / sum of a^2
//!   ```
//!
//!   which for N partials of one level is n (n - 1) / (2 N): the energy spread evenly across the
//!   period, so the peak is about as low as a wave of those levels can have, a chirp in place of
//!   a pulse. Partials are taken in the list's order, by their numbers, as a source gives them.
//!
//! A partial already sounding told a new phase is turned at once, so set it before a note
//! rather than move it during one.

use crate::document::EditError;
use crate::module::{EngineConfig, Input, Note};
use crate::partials::{List, Partial};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::shaper::{Shape, Shaper};

/// How the phases are set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phasing {
    Zero,
    Alternate,
    Random,
    Schroeder,
}

const PHASINGS: [Phasing; 4] = [Phasing::Zero, Phasing::Alternate, Phasing::Random, Phasing::Schroeder];
const PHASING_NAMES: &[&str] = &["zero", "alternate", "random", "Schroeder's"];

/// Partials' phases set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseShape {
    pub phasing: Phasing,
}

impl Default for PhaseShape {
    fn default() -> Self {
        Self { phasing: Phasing::Schroeder }
    }
}

/// The phase module.
pub type Phase = Shaper<PhaseShape>;

pub struct PhaseState {
    seed: u64,
    fresh: bool,
    /// Each slot's phase by Schroeder's, worked out from the list each frame.
    phases: Box<[f32]>,
}

/// A phase from 0 to 1 drawn from a seed, by splitmix's finalizer.
fn drawn(seed: u64) -> f32 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

impl Shape for PhaseShape {
    const NAME: &'static str = "additive/phase";
    const SHORT: &'static str = "phase";
    type State = PhaseState;

    fn inputs(&self) -> Vec<Input> {
        Vec::new()
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "phasing",
            value: SettingValue::Choice {
                chosen: PHASINGS.iter().position(|&p| p == self.phasing).unwrap_or(0),
                options: PHASING_NAMES,
            },
        }]
    }

    fn with(&self, name: &str, change: &SettingChange) -> Option<Result<Self, EditError>> {
        match name {
            "phasing" => Some(change.choice(PHASING_NAMES).map(|chosen| Self { phasing: PHASINGS[chosen] })),
            _ => None,
        }
    }

    fn state(&self, _: &EngineConfig, capacity: usize) -> Self::State {
        let slots = if self.phasing == Phasing::Schroeder { capacity } else { 0 };
        PhaseState { seed: 0, fresh: true, phases: vec![0.0; slots].into_boxed_slice() }
    }

    fn state_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        if self.phasing == Phasing::Schroeder { capacity * std::mem::size_of::<f32>() } else { 0 }
    }

    fn begin(&self, state: &mut PhaseState, note: &Note, _: &[f32], _: f32) {
        if state.fresh {
            state.fresh = false;
            state.seed = u64::from(note.random.to_bits()) << 32 | u64::from(note.random_2.to_bits());
        }
    }

    fn survey(&self, state: &mut PhaseState, heard: &List) {
        if self.phasing != Phasing::Schroeder {
            return;
        }
        // sum over k < n of (n - k) p(k) = n S0 - S1, S0 the power below and S1 that power times
        // its numbers, in double precision as n S0 runs large.
        let total: f64 = heard.amplitude[..heard.len].iter().map(|&a| f64::from(a) * f64::from(a)).sum();
        let (mut s0, mut s1) = (0.0f64, 0.0f64);
        for at in 0..heard.len {
            let n = f64::from(heard.number[at]);
            state.phases[at] = if total > 0.0 { (n * s0 - s1).rem_euclid(1.0) as f32 } else { 0.0 };
            let p = if total > 0.0 { f64::from(heard.amplitude[at]).powi(2) / total } else { 0.0 };
            s0 += p;
            s1 += n * p;
        }
    }

    #[inline]
    fn change(&self, state: &mut PhaseState, _: &[f32], at: usize, p: &mut Partial) {
        let n = p.number.round().max(1.0);
        p.phase = match self.phasing {
            Phasing::Zero => 0.0,
            Phasing::Alternate => {
                if (n as i64) % 2 == 0 {
                    0.5
                } else {
                    0.0
                }
            }
            Phasing::Random => drawn(state.seed ^ (n as u64).wrapping_mul(0xA24B_AED4_963E_E407)),
            Phasing::Schroeder => state.phases[at],
        };
    }

    fn note_on(&self, state: &mut PhaseState, _: bool) {
        state.fresh = true;
    }
}
