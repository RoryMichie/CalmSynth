//! An edit builds only what it added, and what was already sounding goes on as it was.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use calmsynth_engine::modules::{Gain, Sine};
use calmsynth_engine::{
    Document, Engine, EngineConfig, Inputs, Module, ModuleSpec, Outputs, Planner, Voices, Voicing,
};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

/// A module that does nothing but keep count of how many of its kind were built and dropped.
#[derive(Clone, Debug, Default)]
struct Probe {
    built: Arc<AtomicUsize>,
    dropped: Arc<AtomicUsize>,
}

struct ProbeModule {
    dropped: Arc<AtomicUsize>,
}

impl Probe {
    fn built(&self) -> usize {
        self.built.load(Ordering::Relaxed)
    }

    fn dropped(&self) -> usize {
        self.dropped.load(Ordering::Relaxed)
    }
}

impl ModuleSpec for Probe {
    fn name(&self) -> &'static str {
        "probe"
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<ProbeModule>()
    }

    fn build(&self, _: &EngineConfig, _: usize) -> Box<dyn Module> {
        self.built.fetch_add(1, Ordering::Relaxed);
        Box::new(ProbeModule {
            dropped: self.dropped.clone(),
        })
    }
}

impl Module for ProbeModule {
    fn process(&mut self, voices: &Voices<'_>, _: Inputs<'_>, mut outputs: Outputs<'_>) {
        for &voice in voices.sounding() {
            outputs.port(0, voice).fill(0.0);
        }
    }
}

impl Drop for ProbeModule {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

fn feedback_patch() -> Document {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine::hertz(220.0));
    let feedback = patch.add(Gain { amount: 0.2 });
    let output = patch.output();
    patch.connect(oscillator.port(0), feedback.port(0)).unwrap();
    patch.connect(feedback.port(0), oscillator.port(0)).unwrap();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    patch
}

#[test]
fn an_edit_elsewhere_in_the_patch_is_not_heard() {
    let mut patch = feedback_patch();
    let unedited = render(&patch, CONFIG, &[2000], &[]).samples;

    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let mut edited = vec![0.0; 2000];
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut edited[..777]);

    // Two new modules, connected to each other and to nothing that is heard.
    let modulator = patch.add(Sine::hertz(5.0));
    let depth = patch.add(Gain { amount: 0.5 });
    patch.connect(modulator.port(0), depth.port(0)).unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut edited[777..1400]);

    patch.remove(modulator).unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut edited[1400..]);

    assert_same_bits(&unedited, &edited);
}

#[test]
fn an_edit_builds_only_what_it_added() {
    let probe = Probe::default();
    let mut patch = Document::new();
    let mut last = patch.add(probe.clone());
    for _ in 1..50 {
        let next = patch.add(probe.clone());
        patch.connect(last.port(0), next.port(0)).unwrap();
        last = next;
    }
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    assert_eq!(probe.built(), 50);

    // The new module goes at the head of the chain, so every module's place in the order moves.
    let added = patch.add(probe.clone());
    let first = patch.modules().nth(1).unwrap().0;
    patch.connect(added.port(0), first.port(0)).unwrap();
    drop(engine.install(planner.plan(&patch)));
    assert_eq!(probe.built(), 51);
    assert_eq!(probe.dropped(), 0);

    engine.process(&[], &mut [0.0; 100]);
}

#[test]
fn what_an_edit_removed_is_handed_back_to_be_dropped() {
    let probe = Probe::default();
    let mut patch = Document::new();
    let kept = patch.add(probe.clone());
    let removed = patch.add(probe.clone());
    patch.connect(kept.port(0), removed.port(0)).unwrap();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    assert!(engine.install(planner.plan(&patch)).is_none());

    patch.remove(removed).unwrap();
    let retired = engine.install(planner.plan(&patch)).unwrap();
    assert_eq!(probe.dropped(), 0);
    drop(retired);
    assert_eq!(probe.dropped(), 1);

    drop(engine);
    assert_eq!(probe.dropped(), 2);
}
