//! Surge XT's modules: its oscillators, effects, envelope, and LFO, each its own module in Surge's
//! names, so that a player who knows Surge finds it as it was, and so that `calmsynth import` can
//! make a Surge preset of them (docs/surge.md). Its filters are in the filter category and its
//! waveshapers in distortion, beside what was ported from Surge before. The arithmetic is
//! calmsynth_dsp::surge.

mod alias;
mod chorus;
mod chow;
mod classic;
mod combulator;
mod convolution;
mod delay;
mod ensemble;
mod envelope;
mod flanger;
mod floaty_delay;
mod fm2;
mod fm3;
mod frequency_shifter;
mod fx_ports;
mod lfo;
mod modern;
mod ms_tool;
mod phaser;
mod ports;
mod resonator;
mod ring_modulator;
mod rotary;
mod sample_hold;
mod sine;
mod string;
mod tape;
mod twist;
mod vocoder;
mod waveshaper;
mod wavetable;
mod window;
// Surge XT's EQ and tone effects.
mod bonsai;
mod conditioner;
mod distortion;
mod eq;
mod exciter;
mod neuron;
mod treemonster;
mod waveshaper_effect;
// Surge XT's scene: its combinators, noise, low cut, and hard clip.
mod combinator;
mod filter_block;
mod hard_clip;
mod low_cut;
mod scene_noise;

pub use alias::SurgeAlias;
pub use bonsai::SurgeBonsai;
pub use chorus::SurgeChorus;
pub use chow::SurgeChow;
pub use classic::SurgeClassic;
pub use combulator::SurgeCombulator;
pub use conditioner::SurgeConditioner;
pub use convolution::SurgeConvolution;
pub use delay::SurgeDelay;
pub use distortion::SurgeDistortion;
pub use ensemble::SurgeEnsemble;
pub use envelope::SurgeEnvelopeModule;
pub use eq::{SurgeEq, SurgeGraphicEq};
pub use exciter::SurgeExciter;
pub use filter_block::SurgeFilterBlock;
pub use flanger::SurgeFlanger;
pub use floaty_delay::SurgeFloatyDelay;
pub use fm2::SurgeFm2;
pub use fm3::SurgeFm3;
pub use frequency_shifter::SurgeFrequencyShifter;
pub use lfo::SurgeLfo;
pub use modern::SurgeModern;
pub use ms_tool::SurgeMsTool;
pub use neuron::SurgeNeuron;
pub use phaser::SurgePhaser;
pub use resonator::SurgeResonator;
pub use ring_modulator::SurgeRingModulator;
pub use rotary::SurgeRotary;
pub use sample_hold::SurgeSampleHold;
pub use sine::SurgeSine;
pub use string::SurgeString;
pub use tape::SurgeTape;
pub use treemonster::SurgeTreemonster;
pub use twist::SurgeTwist;
pub use vocoder::SurgeVocoder;
pub use waveshaper::SurgeWaveshaper;
pub use waveshaper_effect::SurgeWaveshaperEffect;
pub use wavetable::SurgeWavetable;
pub use window::SurgeWindow;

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
pub use hard_clip::SurgeHardClip;
pub use low_cut::SurgeLowCut;
pub use scene_noise::SurgeNoise;
