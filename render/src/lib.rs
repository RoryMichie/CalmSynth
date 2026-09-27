//! The offline renderer: a patch and what is played on it in, samples out, with no host and no
//! plugin.

#![forbid(unsafe_code)]

pub mod wav;

use calmsynth_engine::{Document, Engine, EngineConfig, Event, Planner};

pub struct Rendered {
    pub samples: Vec<f32>,
    /// How many samples late `samples` is.
    pub latency: usize,
}

/// Renders a patch as a host would ask for it, in blocks of the given sizes one after another.
/// `played` is in order of time, and each event's time is counted from the start of the
/// rendering.
pub fn render(
    document: &Document,
    config: EngineConfig,
    blocks: &[usize],
    played: &[Event],
) -> Rendered {
    let mut engine = Engine::new();
    engine.install(Planner::new(config).plan(document));
    let mut samples = vec![0.0; blocks.iter().sum()];
    let mut played = played.iter().peekable();
    let mut in_block = Vec::new();
    let mut done = 0;
    for &block in blocks {
        in_block.clear();
        while let Some(event) = played.next_if(|event| event.at < done + block) {
            in_block.push(Event {
                at: event.at - done,
                played: event.played,
            });
        }
        engine.process(&in_block, &mut samples[done..done + block]);
        done += block;
    }
    Rendered {
        samples,
        latency: engine.latency(),
    }
}
