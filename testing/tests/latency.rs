//! Latency: what is reported, and what is compensated inside the patch.

use calmsynth_engine::modules::{Gain, Oscillator};
use calmsynth_engine::{Document, Engine, EngineConfig, Planner};
use calmsynth_render::render;
use calmsynth_testing::{TestOnlyDelay, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

const UPSIDE_DOWN: Gain = Gain { amplitude: -1.0 };

fn is_silent(samples: &[f32]) -> bool {
    samples.iter().all(|&sample| sample == 0.0)
}

/// The null test. A signal is split; one side goes through a late module and is turned upside
/// down, the other goes straight to the output. If the straight side is held back by exactly the
/// lateness of the other, the two cancel and the output is silence, every sample.
fn null_test(late_by: usize) {
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(440.0));
    let late = patch.add(TestOnlyDelay { samples: late_by });
    let upside_down = patch.add(UPSIDE_DOWN);
    let output = patch.output();
    patch.connect(oscillator.port(0), late.port(0)).unwrap();
    patch.connect(late.port(0), upside_down.port(0)).unwrap();
    patch.connect(upside_down.port(0), output.port(0)).unwrap();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();

    let rendered = render(&patch, CONFIG, &[1000, 24, 1, 975], &[]);
    assert_eq!(rendered.latency, late_by);
    assert!(is_silent(&rendered.both()), "late by {late_by}");
}

#[test]
fn a_late_path_and_a_straight_one_cancel() {
    for late_by in [0, 1, 2, 31, 32, 33, 64, 100, 1000] {
        null_test(late_by);
    }
}

#[test]
fn a_parameter_is_held_back_as_sound_is() {
    // The oscillator reaches the gain's sound late and the gain's parameter straight. Squared
    // and late, it is what a second gain makes of it that hears it only late.
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(440.0));
    let late = patch.add(TestOnlyDelay { samples: 20 });
    let squared = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(oscillator.port(0), late.port(0)).unwrap();
    patch
        .connect(late.port(0), squared.port(Gain::AUDIO))
        .unwrap();
    patch
        .connect(oscillator.port(0), squared.port(Gain::AMPLITUDE))
        .unwrap();
    patch.connect(squared.port(0), output.port(0)).unwrap();

    let mut straight = Document::new();
    let oscillator = straight.add(Oscillator::hertz(440.0));
    let output = straight.output();
    straight
        .connect(oscillator.port(0), output.port(0))
        .unwrap();

    let rendered = render(&patch, CONFIG, &[1000], &[]);
    let plain = render(&straight, CONFIG, &[1000], &[]).left;
    let expected: Vec<f32> = plain[..980].iter().map(|&sample| sample * sample).collect();
    assert_eq!(rendered.latency, 20);
    assert_same_bits(&rendered.left[20..], &expected);
    assert_same_bits(&rendered.right[20..], &expected);
}

#[test]
fn an_edit_that_changes_latency_is_compensated_afresh() {
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(440.0));
    let late = patch.add(TestOnlyDelay { samples: 10 });
    let upside_down = patch.add(UPSIDE_DOWN);
    let output = patch.output();
    patch.connect(oscillator.port(0), late.port(0)).unwrap();
    let replaced = patch.connect(late.port(0), upside_down.port(0)).unwrap();
    patch.connect(upside_down.port(0), output.port(0)).unwrap();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();

    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let (mut left, mut right) = ([0.0; 500], [0.0; 500]);
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left, &mut right);
    assert_eq!(engine.latency(), 10);
    assert!(is_silent(&left) && is_silent(&right));

    // A second late module goes into the late side. The straight side's padding was 10 and must
    // become 17; the ring that held 10 cannot be the ring that holds 17.
    let later = patch.add(TestOnlyDelay { samples: 7 });
    patch.disconnect(replaced.id).unwrap();
    patch.connect(late.port(0), later.port(0)).unwrap();
    patch.connect(later.port(0), upside_down.port(0)).unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut left, &mut right);
    assert_eq!(engine.latency(), 17);

    // The edit itself is heard, for as long as the new module and the new padding take to fill.
    assert!(!is_silent(&left[..17]) && !is_silent(&right[..17]));
    assert!(is_silent(&left[17..]) && is_silent(&right[17..]));
}

#[test]
fn the_null_test_can_fail() {
    // The same patch with a module that is late and does not say so must not cancel, or the null
    // test shows nothing. A delayed connection is one sample late and declares none.
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(440.0));
    let upside_down = patch.add(UPSIDE_DOWN);
    let output = patch.output();
    let late = patch
        .connect(oscillator.port(0), upside_down.port(0))
        .unwrap();
    patch.connect(upside_down.port(0), output.port(0)).unwrap();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    patch.set_delayed(late.id, true).unwrap();

    let rendered = render(&patch, CONFIG, &[2000], &[]);
    assert_eq!(rendered.latency, 0);
    assert!(!is_silent(&rendered.left) && !is_silent(&rendered.right));
}

#[test]
fn the_output_is_as_late_as_the_engine_says() {
    let mut straight = Document::new();
    let oscillator = straight.add(Oscillator::hertz(440.0));
    let output = straight.output();
    straight
        .connect(oscillator.port(0), output.port(0))
        .unwrap();

    let mut late = Document::new();
    let oscillator = late.add(Oscillator::hertz(440.0));
    let first = late.add(TestOnlyDelay { samples: 40 });
    let second = late.add(TestOnlyDelay { samples: 17 });
    let output = late.output();
    late.connect(oscillator.port(0), first.port(0)).unwrap();
    late.connect(first.port(0), second.port(0)).unwrap();
    late.connect(second.port(0), output.port(0)).unwrap();

    let straight = render(&straight, CONFIG, &[2000], &[]);
    let late = render(&late, CONFIG, &[2000], &[]);
    assert_eq!(straight.latency, 0);
    assert_eq!(late.latency, 57);
    assert_same_bits(&late.left[57..], &straight.left[..2000 - 57]);
    assert_same_bits(&late.right[57..], &straight.right[..2000 - 57]);
}

#[test]
fn a_late_module_on_a_cycle_makes_the_cycle_longer_and_the_output_no_later() {
    // The cycle is not on the way to the output's lateness: what the oscillator hears from the
    // cycle is late, what the output hears from the oscillator is not.
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::hertz(440.0));
    let late = patch.add(TestOnlyDelay { samples: 10 });
    let output = patch.output();
    patch.connect(oscillator.port(0), late.port(0)).unwrap();
    let closing = patch.connect(late.port(0), oscillator.port(Oscillator::PHASE));
    assert!(closing.unwrap().delayed);
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    assert_eq!(render(&patch, CONFIG, &[100], &[]).latency, 0);
}
