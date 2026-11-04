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
mod lfo;
mod wavetable;
mod fm2;
mod fm3;
mod ports;
mod sample_hold;
mod sine;
mod window;
mod modern;
mod alias;
mod fx_ports;
mod ms_tool;
mod frequency_shifter;
mod ring_modulator;
mod chow;
mod tape;
mod resonator;
mod combulator;
mod vocoder;
mod convolution;
mod twist;
mod string;
// Surge XT's EQ and tone effects.
mod eq;
mod treemonster;
mod neuron;
mod exciter;
mod waveshaper_effect;
mod distortion;
mod conditioner;
mod bonsai;
// Surge XT's scene: its combinators, noise, low cut, and hard clip.
mod combinator;
mod scene_noise;
mod low_cut;
mod hard_clip;
mod filter_block;

pub use ms_tool::SurgeMsTool;
pub use frequency_shifter::SurgeFrequencyShifter;
pub use ring_modulator::SurgeRingModulator;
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
pub use lfo::SurgeLfo;
pub use wavetable::SurgeWavetable;
pub use fm2::SurgeFm2;
pub use fm3::SurgeFm3;
pub use sample_hold::SurgeSampleHold;
pub use sine::SurgeSine;
pub use window::SurgeWindow;
pub use modern::SurgeModern;
pub use alias::SurgeAlias;
pub use chow::SurgeChow;
pub use tape::SurgeTape;
pub use resonator::SurgeResonator;
pub use combulator::SurgeCombulator;
pub use vocoder::SurgeVocoder;
pub use convolution::SurgeConvolution;
pub use twist::SurgeTwist;
pub use string::SurgeString;
pub use eq::{SurgeEq, SurgeGraphicEq};
pub use treemonster::SurgeTreemonster;
pub use neuron::SurgeNeuron;
pub use exciter::SurgeExciter;
pub use waveshaper_effect::SurgeWaveshaperEffect;
pub use distortion::SurgeDistortion;
pub use conditioner::SurgeConditioner;
pub use bonsai::SurgeBonsai;
pub use filter_block::SurgeFilterBlock;

use calmsynth_dsp::surge::common::Character;

/// What a Surge oscillator does of its twice the host's rate, and the rate Surge's code is told is
/// the host's: Surge runs its oscillators at twice its rate, so the rate it is told is the rate
/// they then run at, halved. Twice, at the host's rate; within a flow at 2x, one, which raises and
/// lowers nothing, the oscillator running once a sample at the flow's rate with its blocks of 64
/// counted there, as at 2x on its own (docs/engine/flows.md, section 9.4).
pub(crate) fn twice(config: &crate::module::EngineConfig) -> (calmsynth_dsp::oversample::Factor, f64) {
    let factor = config.beyond(calmsynth_dsp::oversample::Factor::Two);
    (factor, config.sample_rate * factor.times() as f64 / 2.0)
}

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
pub use combinator::SurgeCombinator;
pub use scene_noise::SurgeNoise;
pub use low_cut::SurgeLowCut;
pub use hard_clip::SurgeHardClip;
