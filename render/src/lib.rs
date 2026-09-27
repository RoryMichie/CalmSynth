//! The offline renderer: a patch in, samples out, with no host and no plugin.

#![forbid(unsafe_code)]

pub mod wav;

use calmsynth_engine::{Document, Engine, EngineConfig, Planner};

pub struct Rendered {
    pub samples: Vec<f32>,
    /// How many samples late `samples` is.
    pub latency: usize,
}

/// Renders a patch as a host would ask for it, in blocks of the given sizes one after another.
pub fn render(document: &Document, config: EngineConfig, blocks: &[usize]) -> Rendered {
    let mut engine = Engine::new();
    engine.install(Planner::new(config).plan(document));
    let mut samples = vec![0.0; blocks.iter().sum()];
    let mut done = 0;
    for &block in blocks {
        engine.process(&mut samples[done..done + block]);
        done += block;
    }
    Rendered {
        samples,
        latency: engine.latency(),
    }
}
