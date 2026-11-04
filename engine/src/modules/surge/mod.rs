//! Surge XT's modules: its oscillators, effects, envelope, and LFO, each its own module in Surge's
//! names, so that a player who knows Surge finds it as it was, and so that `calmsynth import` can
//! make a Surge preset of them (docs/surge.md). Its filters are in the filter category and its
//! waveshapers in distortion, beside what was ported from Surge before. The arithmetic is
//! calmsynth_dsp::surge.

mod classic;
mod envelope;
mod waveshaper;
mod wavetable;
mod fm2;
mod fm3;
mod ports;
mod sample_hold;
mod sine;
// Surge XT's EQ and tone effects.
mod eq;
mod treemonster;
mod neuron;
mod exciter;
mod waveshaper_effect;
mod distortion;
mod conditioner;

pub use classic::SurgeClassic;
pub use envelope::SurgeEnvelopeModule;
pub use waveshaper::SurgeWaveshaper;
pub use wavetable::SurgeWavetable;
pub use fm2::SurgeFm2;
pub use fm3::SurgeFm3;
pub use sample_hold::SurgeSampleHold;
pub use sine::SurgeSine;
pub use eq::{SurgeEq, SurgeGraphicEq};
pub use treemonster::SurgeTreemonster;
pub use neuron::SurgeNeuron;
pub use exciter::SurgeExciter;
pub use waveshaper_effect::SurgeWaveshaperEffect;
pub use distortion::SurgeDistortion;
pub use conditioner::SurgeConditioner;

use calmsynth_dsp::surge::common::Character;

/// Surge's character, the patch's filter over every oscillator, in the order its menu has them.
pub(crate) const CHARACTERS: &[&str] = &["warm", "neutral", "bright"];

pub(crate) fn character_of(chosen: usize) -> Character {
    [Character::Warm, Character::Neutral, Character::Bright][chosen.min(2)]
}

pub(crate) fn character_choice(character: Character) -> usize {
    match character {
        Character::Warm => 0,
        Character::Neutral => 1,
        Character::Bright => 2,
    }
}
