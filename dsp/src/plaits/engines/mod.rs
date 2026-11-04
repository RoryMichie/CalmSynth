//! Plaits' sixteen engines, in the order Plaits registers them and Surge's Twist names them.

pub mod additive;
pub mod chords;
pub mod drums;
pub mod fm;
pub mod grain;
pub mod noise;
pub mod particle;
pub mod physical;
pub mod speech;
pub mod swarm;
pub mod va;
pub mod waveshaping;
pub mod wavetable;

use super::Engine;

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

/// Engine `index` (15 and above the hi-hat), made and initialised; `seed` begins its random
/// stream where it has one.
pub fn make_engine(index: usize, seed: u32) -> Box<dyn Engine> {
    match index {
        0 => Box::new(va::VirtualAnalogEngine::new()),
        1 => Box::new(waveshaping::WaveshapingEngine::new()),
        2 => Box::new(fm::FmEngine::new()),
        3 => Box::new(grain::GrainEngine::new()),
        4 => Box::new(additive::AdditiveEngine::new()),
        5 => Box::new(wavetable::WavetableEngine::new()),
        6 => Box::new(chords::ChordEngine::new()),
        7 => Box::new(speech::SpeechEngine::new(seed)),
        8 => Box::new(swarm::SwarmEngine::new(seed)),
        9 => Box::new(noise::NoiseEngine::new(seed)),
        10 => Box::new(particle::ParticleEngine::new(seed)),
        11 => Box::new(physical::StringEngine::new(seed)),
        12 => Box::new(physical::ModalEngine::new(seed)),
        13 => Box::new(drums::BassDrumEngine::new(seed)),
        14 => Box::new(drums::SnareDrumEngine::new(seed)),
        _ => Box::new(drums::HiHatEngine::new(seed)),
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
        7 => size_of::<speech::SpeechEngine>() + speech::SpeechEngine::MEMORY,
        8 => size_of::<swarm::SwarmEngine>(),
        9 => size_of::<noise::NoiseEngine>(),
        10 => size_of::<particle::ParticleEngine>() + crate::plaits::fx::Diffuser::MEMORY,
        11 => size_of::<physical::StringEngine>() + physical::StringEngine::MEMORY,
        12 => size_of::<physical::ModalEngine>(),
        13 => size_of::<drums::BassDrumEngine>(),
        14 => size_of::<drums::SnareDrumEngine>(),
        _ => size_of::<drums::HiHatEngine>(),
    }
}
