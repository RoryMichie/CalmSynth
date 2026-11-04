//! Plaits' sixteen engines, in the order Plaits registers them and Surge's Twist names them.

pub mod additive;
pub mod chords;
pub mod fm;
pub mod grain;
pub mod va;
pub mod waveshaping;
pub mod wavetable;

use super::{Engine, EngineParameters};

/// Surge's names for the engines, in order.
pub const NAMES: [&str; 16] = [
    "Waveforms",
    "Waveshaper",
    "2-Operator FM",
    "Formant/PD",
    "Harmonic",
    "Wavetable",
    "Chords",
    "Vowels/Speech",
    "Granular Cloud",
    "Filtered Noise",
    "Particle Noise",
    "Inharmonic String",
    "Modal Resonator",
    "Analog Kick",
    "Analog Snare",
    "Analog Hi-Hat",
];

/// An engine not yet ported: silence.
struct Silent;

impl Engine for Silent {
    fn init(&mut self) {}
    fn reset(&mut self) {}
    fn render(&mut self, _: &EngineParameters, out: &mut [f32], aux: &mut [f32], _: &mut bool) {
        out.fill(0.0);
        aux.fill(0.0);
    }
}

/// Engine `index`, made and initialised; `seed` begins its random stream where it has one.
pub fn make_engine(index: usize, seed: u32) -> Box<dyn Engine> {
    let _ = seed;
    match index {
        0 => Box::new(va::VirtualAnalogEngine::new()),
        1 => Box::new(waveshaping::WaveshapingEngine::new()),
        2 => Box::new(fm::FmEngine::new()),
        3 => Box::new(grain::GrainEngine::new()),
        4 => Box::new(additive::AdditiveEngine::new()),
        5 => Box::new(wavetable::WavetableEngine::new()),
        6 => Box::new(chords::ChordEngine::new()),
        _ => Box::new(Silent),
    }
}

/// The bytes engine `index` allocates, itself included.
pub fn engine_memory(index: usize) -> usize {
    match index {
        0 => size_of::<va::VirtualAnalogEngine>(),
        1 => size_of::<waveshaping::WaveshapingEngine>(),
        2 => size_of::<fm::FmEngine>(),
        3 => size_of::<grain::GrainEngine>(),
        4 => size_of::<additive::AdditiveEngine>(),
        5 => size_of::<wavetable::WavetableEngine>(),
        6 => size_of::<chords::ChordEngine>(),
        _ => 0,
    }
}
