//! Tone2 Electra X's modules, measured from Electra itself with Tone2's leave, each its own module
//! in Electra's names, so that a player who knows Electra finds it as it was, and so that
//! `calmsynth import` can make an Electra preset of them (docs/electra.md). The arithmetic is
//! calmsynth_dsp::electra.

mod delay;
mod distortion;
mod envelope;
mod eq;
mod filter;
mod lfo;
mod compressor;
mod gate;
mod multitap;
mod tube;
mod vocoder;
mod noise;
mod chorus;
mod flanger;
mod laser;
mod rotary;
mod unison;
mod haas;
mod stereo_flanger;
mod tape;
mod chorus_s;
mod reflections;
mod saturate;
mod tremolo;
mod pan;
mod vibrato;
mod phaser;
mod reverb;
mod steps;
mod tone;
mod wavetable;

pub use delay::ElectraDelayModule;
pub use distortion::ElectraDistortion;
pub use envelope::ElectraEnvelopeModule;
pub use filter::ElectraFilter;
pub use lfo::ElectraLfoModule;
pub use noise::ElectraNoiseModule;
pub use chorus::ElectraChorusModule;
pub use flanger::ElectraFlangerModule;
pub use laser::ElectraLaserModule;
pub use rotary::ElectraRotaryModule;
pub use unison::ElectraUnisonModule;
pub use haas::ElectraHaasModule;
pub use stereo_flanger::ElectraStereoFlangerModule;
pub use tape::ElectraTapeModule;
pub use chorus_s::ElectraChorusSModule;
pub use reflections::ElectraReflectionsModule;
pub use saturate::ElectraSaturateModule;
pub use tremolo::ElectraTremoloModule;
pub use pan::ElectraPanModule;
pub use vibrato::ElectraVibratoModule;
pub use eq::ElectraEqModule;
pub use multitap::ElectraMultitapModule;
pub use tube::ElectraTubeModule;
pub use vocoder::ElectraVocoderModule;
pub use compressor::ElectraCompressorModule;
pub use gate::ElectraGateModule;
pub use phaser::ElectraPhaserModule;
pub use reverb::ElectraReverbModule;
pub use steps::ElectraStepLfo;
pub use tone::ElectraTone;
pub use wavetable::ElectraWavetable;
