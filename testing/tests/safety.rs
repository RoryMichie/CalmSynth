//! The engine's safety (docs/engine/safety.md): turned on, a patch too loud comes out no louder
//! than full scale, and says by how much it went over; off, as it is until turned on, the output
//! is the patch's own.

use calmsynth_engine::modules::{Gain, Oscillator, Shape};
use calmsynth_engine::safety::OVER;
use calmsynth_engine::{Document, Engine, EngineConfig, Event, Planner, Played};

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn too_loud() -> Document {
    let mut patch = Document::new();
    let sine = patch.add(Oscillator::hertz(100.0).shaped(Shape::Sine));
    let gain = patch.add(Gain { amplitude: 10.0 });
    let output = patch.output();
    patch.connect(sine.port(0), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    patch
}

fn played(patch: &Document, safe: bool) -> (Vec<f32>, Vec<calmsynth_engine::Reading>) {
    let mut engine = Engine::new();
    engine.set_safety(safe);
    engine.install(Planner::new(CONFIG).plan(patch));
    let (mut left, mut right) = (vec![0.0; 96_000], vec![0.0; 96_000]);
    let pressed = [Event { at: 0, played: Played::Pressed { key: 60, velocity: 1.0 } }];
    let mut readings = Vec::new();
    for (block, (left, right)) in left.chunks_mut(512).zip(right.chunks_mut(512)).enumerate() {
        engine.process(if block == 0 { &pressed } else { &[] }, left, right);
        readings.extend(engine.take_readings().0);
    }
    left.extend(right);
    (left, readings)
}

#[test]
fn a_patch_too_loud_is_held_to_full_scale_and_says_by_how_much() {
    let patch = too_loud();
    // Off, as it is until turned on, its own sound, and nothing said.
    let (own, readings) = played(&patch, false);
    let own = own.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(own > 3.0, "{own}");
    assert!(readings.iter().all(|r| r.report.reads != OVER));
    let (heard, readings) = played(&patch, true);
    let loudest = heard.iter().fold(0.0f32, |most, x| most.max(x.abs()));
    assert!(loudest <= 1.0, "{loudest}");
    assert!(loudest > 0.9, "and still heard: {loudest}");
    let over: Vec<_> = readings.iter().filter(|r| r.report.reads == OVER).collect();
    // Two seconds of it, told once a second, by how far its own sound goes over.
    assert_eq!(over.len(), 2, "{:?}", over.iter().map(|r| r.time).collect::<Vec<_>>());
    assert_eq!(over[0].module, patch.output());
    let by = 20.0 * own.log10();
    assert!((over[0].report.left[0] - by).abs() < 0.1, "{} for {by}", over[0].report.left[0]);
}
