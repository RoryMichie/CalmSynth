//! The offline renderer: a patch and what is played on it in, samples out, with no host and no
//! plugin.

#![forbid(unsafe_code)]

pub mod loudness;
pub mod notes;
pub mod wav;

use calmsynth_engine::{Document, Engine, EngineConfig, Event, Parallel, Planner, Reading, Serial};

pub struct Rendered {
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    /// How many samples late the sound is.
    pub latency: usize,
    /// What the patch's probes said, taken after every block, and how many were dropped.
    pub readings: Vec<Reading>,
    pub dropped: u64,
}

impl Rendered {
    /// The two channels one after the other, for comparing one rendering with another.
    pub fn both(&self) -> Vec<f32> {
        [&self.left[..], &self.right[..]].concat()
    }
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
    render_split(document, config, blocks, played, 1, &Serial)
}

/// Builds anew the modules the engine found unsound in the block just run, as the plugin does
/// (docs/engine/state.md, section 7): a module whose state is not a number would otherwise be
/// silent for the rest of the render. The readings say which were.
pub fn renew_unsound(engine: &mut Engine, planner: &mut Planner, document: &Document) {
    let unsound: Vec<_> = engine.take_unsound().collect();
    if unsound.is_empty() {
        return;
    }
    for module in unsound {
        planner.renew(module);
    }
    drop(engine.install(planner.plan(document)));
}

/// As [`render`], with the voices split among as many as `tasks` shards, run by `parallel`.
pub fn render_split(
    document: &Document,
    config: EngineConfig,
    blocks: &[usize],
    played: &[Event],
    tasks: usize,
    parallel: &dyn Parallel,
) -> Rendered {
    rendered(document, config, blocks, played, tasks, parallel, true)
}

/// As [`render`], with no module built anew when its state is found not a number: the plan as
/// it was made, run whatever comes of it. For tests of the scheduling alone, which compare the
/// engine with itself in other blocks or with the reference scheduler: building anew happens
/// where a block ends, so a patch that runs away sounds otherwise in other blocks, and the
/// reference builds nothing anew.
pub fn render_as_planned(
    document: &Document,
    config: EngineConfig,
    blocks: &[usize],
    played: &[Event],
) -> Rendered {
    rendered(document, config, blocks, played, 1, &Serial, false)
}

fn rendered(
    document: &Document,
    config: EngineConfig,
    blocks: &[usize],
    played: &[Event],
    tasks: usize,
    parallel: &dyn Parallel,
    renews: bool,
) -> Rendered {
    let mut engine = Engine::new();
    let mut planner = Planner::with_tasks(config, tasks);
    engine.install(planner.plan(document));
    let samples = blocks.iter().sum();
    let (mut left, mut right) = (vec![0.0; samples], vec![0.0; samples]);
    let mut played = played.iter().peekable();
    let mut in_block = Vec::new();
    let mut done = 0;
    let (mut readings, mut dropped) = (Vec::new(), 0);
    for &block in blocks {
        in_block.clear();
        while let Some(event) = played.next_if(|event| event.at < done + block) {
            in_block.push(Event {
                at: event.at - done,
                played: event.played,
            });
        }
        let span = done..done + block;
        engine.process_with(&in_block, &mut left[span.clone()], &mut right[span], parallel);
        let (taken, lost) = engine.take_readings();
        readings.extend(taken);
        dropped += lost;
        if renews {
            renew_unsound(&mut engine, &mut planner, document);
        } else {
            let _ = engine.take_unsound().count();
        }
        done += block;
    }
    Rendered {
        left,
        right,
        latency: engine.latency(),
        readings,
        dropped,
    }
}
