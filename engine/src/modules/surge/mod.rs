//! Surge XT's modules: its oscillators, effects, envelope, and LFO, each its own module in Surge's
//! names, so that a player who knows Surge finds it as it was, and so that `calmsynth import` can
//! make a Surge preset of them (docs/surge.md). Its filters are in the filter category and its
//! waveshapers in distortion, beside what was ported from Surge before. The arithmetic is
//! calmsynth_dsp::surge.

mod classic;
mod delay;
mod ensemble;
mod floaty_delay;
mod rotary;
mod phaser;
mod flanger;
mod chorus;
mod envelope;
mod waveshaper;
mod wavetable;

pub use classic::SurgeClassic;
pub use delay::SurgeDelay;
pub use ensemble::SurgeEnsemble;
pub use floaty_delay::SurgeFloatyDelay;
pub use rotary::SurgeRotary;
pub use phaser::SurgePhaser;
pub use flanger::SurgeFlanger;
pub use chorus::SurgeChorus;
pub use envelope::SurgeEnvelopeModule;
pub use waveshaper::SurgeWaveshaper;
pub use wavetable::SurgeWavetable;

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
