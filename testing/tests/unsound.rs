//! A module whose state has become not a number is found, told of once a second, and built anew
//! with the rings at its ports when the planner is asked to renew it.

use calmsynth_engine::modules::{Filter, Gain, Oscillator, Shape};
use calmsynth_engine::{Document, Engine, EngineConfig, Event, ModuleId, Planner, Played, UNSOUND, Voicing};

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

const BLOCK: usize = 480;

fn pressed() -> [Event; 1] {
    [Event {
        at: 0,
        played: Played::Pressed {
            key: 60,
            velocity: 1.0,
        },
    }]
}

/// A saw through a global gain into a global low pass: with the gain blown up, the filter's
/// state is not a number and stays so. The gain's amplitude and dB are set so that their
/// product overflows a float.
fn blown() -> (Document, ModuleId, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let filter = patch.add(Filter::low_pass(1000.0));
    let output = patch.output();
    patch.set_voicing(gain, Voicing::Global).unwrap();
    patch.set_voicing(filter, Voicing::Global).unwrap();
    patch.connect(saw.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), filter.port(Filter::AUDIO)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    blow(&mut patch, gain);
    (patch, gain, filter)
}

fn blow(patch: &mut Document, gain: ModuleId) {
    patch.set_rest(gain.port(Gain::AMPLITUDE), f32::MAX).unwrap();
    patch.set_rest(gain.port(Gain::DB), 400.0).unwrap();
}

/// Mends the gain as a knob turned does: in the engine at once, and in the document, so that a
/// plan built after brings the mended rest.
fn mend(patch: &mut Document, engine: &mut Engine, gain: ModuleId) {
    assert!(engine.set_rest(gain.port(Gain::AMPLITUDE), 1.0));
    assert!(engine.set_rest(gain.port(Gain::DB), 0.0));
    patch.set_rest(gain.port(Gain::AMPLITUDE), 1.0).unwrap();
    patch.set_rest(gain.port(Gain::DB), 0.0).unwrap();
}

fn block(engine: &mut Engine, events: &[Event]) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (vec![0.0; BLOCK], vec![0.0; BLOCK]);
    engine.process(events, &mut left, &mut right);
    (left, right)
}

fn finite(left: &[f32], right: &[f32]) -> bool {
    left.iter().chain(right).all(|sample| sample.is_finite())
}

#[test]
fn an_unsound_module_is_found_told_of_and_stays_so_until_renewed() {
    let (mut patch, gain, filter) = blown();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    let (left, right) = block(&mut engine, &pressed());
    assert!(!finite(&left, &right));
    let found: Vec<ModuleId> = engine.take_unsound().collect();
    assert!(found.contains(&gain) && found.contains(&filter), "{found:?}");
    assert_eq!(found.len(), 2, "{found:?}");
    let (readings, _) = engine.take_readings();
    let told: Vec<ModuleId> = readings
        .filter(|reading| reading.report.reads == UNSOUND)
        .map(|reading| reading.module)
        .collect();
    assert_eq!(told, found);

    // The gain mended, the filter still gives out what it holds.
    mend(&mut patch, &mut engine, gain);
    let (left, right) = block(&mut engine, &[]);
    assert!(!finite(&left, &right), "the filter's state is not a number for good");

    // Built anew, it plays.
    planner.renew(gain);
    planner.renew(filter);
    drop(engine.install(planner.plan(&patch)));
    let (left, right) = block(&mut engine, &[]);
    assert!(finite(&left, &right));
    assert!(left.iter().any(|sample| sample.abs() > 0.01), "the saw is heard");
    assert_eq!(engine.take_unsound().count(), 0);
}

#[test]
fn a_module_is_told_of_once_a_second() {
    let (patch, _, _) = blown();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    block(&mut engine, &pressed());
    assert_eq!(engine.take_unsound().count(), 2);
    for _ in 0..(48_000 / BLOCK - 1) {
        block(&mut engine, &[]);
        assert_eq!(engine.take_unsound().count(), 0);
    }
    block(&mut engine, &[]);
    assert_eq!(engine.take_unsound().count(), 2);
}

#[test]
fn renewed_and_blown_again_at_once_it_is_not_told_of_again() {
    let (patch, gain, filter) = blown();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    block(&mut engine, &pressed());
    assert_eq!(engine.take_unsound().count(), 2);
    planner.renew(gain);
    planner.renew(filter);
    drop(engine.install(planner.plan(&patch)));
    block(&mut engine, &[]);
    assert_eq!(engine.take_unsound().count(), 0);
}

#[test]
fn the_rings_at_a_renewed_module_are_new() {
    // The filter fed back through the blown gain by a delayed connection: the ring holds what
    // the gain gave out, and left as it was would poison the filter built anew.
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let gain = patch.add(Gain { amplitude: 1.0 });
    let filter = patch.add(Filter::low_pass(1000.0));
    let output = patch.output();
    patch.set_voicing(gain, Voicing::Global).unwrap();
    patch.set_voicing(filter, Voicing::Global).unwrap();
    patch.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
    patch.connect(filter.port(0), gain.port(Gain::AUDIO)).unwrap();
    let back = patch.connect(gain.port(0), filter.port(Filter::AUDIO)).unwrap();
    assert!(back.delayed, "closing the cycle makes the connection delayed");
    patch.connect(filter.port(0), output.port(0)).unwrap();
    blow(&mut patch, gain);
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    let (left, right) = block(&mut engine, &pressed());
    assert!(!finite(&left, &right));
    let found: Vec<ModuleId> = engine.take_unsound().collect();
    assert!(found.contains(&gain) && found.contains(&filter), "{found:?}");
    mend(&mut patch, &mut engine, gain);
    for &module in &found {
        planner.renew(module);
    }
    drop(engine.install(planner.plan(&patch)));
    for _ in 0..200 {
        let (left, right) = block(&mut engine, &[]);
        assert!(finite(&left, &right));
    }
    assert_eq!(engine.take_unsound().count(), 0);
}
