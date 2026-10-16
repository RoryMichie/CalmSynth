//! The band splitter in a patch: its bands added together are the sound, linear-phase bands the
//! sound late by the latency the splitter declares, and its number of bands may change while
//! nothing is connected to a band that would go.

use std::sync::Arc;

use calmsynth_engine::modules::{Oscillator, Shape, Split, Splitter};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Document, EditError, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_patchfile::{from_text, load, save, to_text};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 1.0 },
    }
}

/// A saw following the keyboard, heard straight, and through a splitter of `splitter`'s kind with
/// every band to the output; and how late the split one is.
fn straight_and_split(splitter: Splitter) -> (Vec<f32>, Vec<f32>, usize) {
    let played = [pressed(0, 45), pressed(3000, 69)];
    let mut straight = Document::new();
    let saw = straight.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = straight.output();
    straight.connect(saw.port(0), output.port(0)).unwrap();

    let mut split = Document::new();
    let saw = split.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let how_many = splitter.bands;
    let bands = split.add(splitter);
    let output = split.output();
    split.connect(saw.port(0), bands.port(Splitter::AUDIO)).unwrap();
    for band in 0..how_many {
        split.connect(bands.port(band), output.port(0)).unwrap();
    }
    let split = render(&split, CONFIG, &[9600], &played);
    (
        render(&straight, CONFIG, &[9600], &played).both(),
        split.both(),
        split.latency,
    )
}

/// A saw through a linear-phase splitter whose tops are each moved by a slow oscillator, every
/// band to the output.
fn moving_linear_phase(bands: usize) -> Document {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let splitter = patch.add(Splitter::new(bands).summed(Split::LinearPhase));
    let mover = patch.add(Oscillator::hertz(3.0));
    let output = patch.output();
    patch.connect(saw.port(0), splitter.port(Splitter::AUDIO)).unwrap();
    for k in 0..bands - 1 {
        patch.connect(mover.port(0), splitter.port(Splitter::top(k))).unwrap();
    }
    for band in 0..bands {
        patch.connect(splitter.port(band), output.port(0)).unwrap();
    }
    patch
}

#[test]
fn exact_bands_added_together_are_the_sound() {
    // Up to 8, and then 40, more than the fixed arrays that once bounded the bands allowed.
    for bands in (2..=8).chain([40]) {
        let (straight, split, latency) = straight_and_split(Splitter::new(bands));
        assert_eq!(latency, 0);
        let worst = straight
            .iter()
            .zip(&split)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f32::max);
        assert!(worst < 1e-5, "{bands} bands: {worst}");
    }
}

#[test]
fn linkwitz_riley_bands_added_together_are_as_loud_as_the_sound() {
    for bands in [4, 24] {
        let (straight, split, latency) = straight_and_split(Splitter::new(bands).summed(Split::LinkwitzRiley));
        assert_eq!(latency, 0);
        let power = |samples: &[f32]| samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
        // The phase is turned, so the samples differ, but the power of a steady saw is the same
        // to within a few hundredths of a decibel.
        let ratio = 10.0 * (power(&split[4800..9600]) / power(&straight[4800..9600])).log10();
        assert!(ratio.abs() < 0.05, "{bands} bands: {ratio} dB");
    }
}

#[test]
fn linear_phase_bands_added_together_are_the_sound_late_by_the_latency_declared() {
    for bands in [2, 4, 8] {
        let (straight, split, latency) = straight_and_split(Splitter::new(bands).summed(Split::LinearPhase));
        assert_eq!(latency, 960, "{bands} bands");
        // The render's channels are one after the other, so each is compared on its own.
        let half = straight.len() / 2;
        for channel in 0..2 {
            let straight = &straight[channel * half..(channel + 1) * half];
            let split = &split[channel * half..(channel + 1) * half];
            let worst = split[latency..]
                .iter()
                .zip(straight)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0, f32::max);
            assert!(worst < 1e-5, "{bands} bands: {worst}");
        }
    }
}

#[test]
fn the_latency_is_the_setting_in_samples_and_is_offered_by_linear_phase_alone() {
    let splitter = Splitter::new(3);
    let offered = |spec: &dyn ModuleSpec| spec.settings().iter().any(|s| s.name == "latency");
    assert!(!offered(&splitter));
    assert!(!offered(&splitter.clone().summed(Split::LinkwitzRiley)));
    let linear = splitter.clone().summed(Split::LinearPhase);
    assert!(offered(&linear));
    assert_eq!(linear.latency(&CONFIG), 960);
    let longer = linear.with_setting("latency", &SettingChange::Number(0.05)).unwrap();
    assert_eq!(longer.latency(&CONFIG), 2400);
    let clamped = linear.with_setting("latency", &SettingChange::Number(9.0)).unwrap();
    assert_eq!(clamped.latency(&CONFIG), 4800);
    // Set while exact, it is kept for when the sum is linear phase.
    let kept = splitter
        .with_setting("latency", &SettingChange::Number(0.01))
        .unwrap()
        .with_setting("sum", &SettingChange::Choice(2))
        .unwrap();
    assert_eq!(kept.latency(&CONFIG), 480);
    assert!(matches!(
        kept.settings().iter().find(|s| s.name == "latency").unwrap().value,
        SettingValue::Number { value, .. } if value == 0.01
    ));
}

#[test]
fn a_linear_phase_splitter_is_saved_and_loaded_with_its_latency() {
    let mut patch = moving_linear_phase(4);
    let splitter = patch.modules().find(|(_, spec)| spec.name() == "band splitter").unwrap().0;
    let spec = patch.module(splitter).unwrap();
    let longer = spec.with_setting("latency", &SettingChange::Number(0.03)).unwrap();
    patch.replace(splitter, longer).unwrap();
    let saved = save(&patch, None);
    let loaded = load(&from_text(&to_text(&saved)).unwrap()).unwrap();
    assert_eq!(save(&loaded, None), saved);
    assert_eq!(loaded.module(splitter).unwrap().latency(&CONFIG), 1440);
    let played = [pressed(0, 45)];
    assert_same_bits(
        &render(&loaded, CONFIG, &[4800], &played).both(),
        &render(&patch, CONFIG, &[4800], &played).both(),
    );
}

#[test]
fn a_linear_phase_splitter_with_moving_tops_is_the_same_in_any_blocks_and_as_the_reference_has_it() {
    let patch = moving_linear_phase(3);
    let played = [pressed(0, 45), pressed(1000, 67)];
    let whole = render(&patch, CONFIG, &[4800], &played).both();
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &played).both();
    assert_same_bits(&whole, &cut);
    let reference = render_one_sample_at_a_time(&patch, CONFIG, 4800, &played).concat();
    assert_same_bits(&whole, &reference);
}

/// The cost of a linear-phase splitter: a saw through four bands at 8 voices, ten seconds,
/// as a share of real time. Run in release: `cargo test --release -p calmsynth-testing
/// --test splitter cost -- --ignored --nocapture`.
#[test]
#[ignore = "prints the cost, for engine/src/modules/filters/splitter.rs"]
fn cost() {
    for (latency, voices) in [(0.02, 1), (0.02, 8), (0.1, 8)] {
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let splitter = patch.add(Splitter::new(4).summed(Split::LinearPhase));
        let spec = patch.module(splitter).unwrap();
        let spec = spec.with_setting("latency", &SettingChange::Number(latency)).unwrap();
        patch.replace(splitter, spec).unwrap();
        let output = patch.output();
        patch.connect(saw.port(0), splitter.port(Splitter::AUDIO)).unwrap();
        for band in 0..4 {
            patch.connect(splitter.port(band), output.port(0)).unwrap();
        }
        let played: Vec<Event> = (0..voices).map(|v| pressed(v * 10, 40 + v as u8 * 3)).collect();
        let seconds = 10;
        let blocks = vec![256; 48_000 * seconds / 256];
        let started = std::time::Instant::now();
        let rendered = render(&patch, CONFIG, &blocks, &played);
        let took = started.elapsed().as_secs_f64();
        assert!(rendered.left.iter().all(|s| s.is_finite()));
        println!(
            "linear phase, 4 bands, latency {latency} s, {voices} voices: {:.2} percent of real time",
            100.0 * took / seconds as f64
        );
    }
}

#[test]
fn the_bands_may_change_while_nothing_uses_a_band_that_would_go() {
    let mut patch = Document::new();
    let splitter = patch.add(Splitter::new(4));
    let output = patch.output();
    patch.connect(splitter.port(3), output.port(0)).unwrap();
    let spec = patch.module(splitter).unwrap();
    let fewer = spec.with_setting("bands", &SettingChange::Whole(2)).unwrap();
    let more = spec.with_setting("bands", &SettingChange::Whole(6)).unwrap();
    assert_eq!(patch.replace(splitter, fewer.clone()), Err(EditError::DifferentPorts));
    patch.replace(splitter, more).unwrap();
    assert_eq!(patch.module(splitter).unwrap().outputs().len(), 6);
    // A new top starts two octaves above the one below.
    let tops: Vec<f32> = (0..5)
        .map(|k| patch.rest(splitter.port(Splitter::top(k))).unwrap())
        .collect();
    assert_eq!(tops[3], (tops[2] * 4.0).min(20_000.0));
    let _: Arc<dyn ModuleSpec> = fewer;
    // There is no most of the splitter's own, only a guard against a slip of the keyboard.
    let spec = patch.module(splitter).unwrap();
    let many = spec.with_setting("bands", &SettingChange::Whole(100)).unwrap();
    assert_eq!(many.outputs().len(), 100);
    assert_eq!(many.inputs().len(), 100);
    assert_eq!(many.outputs()[99].name, "band 100");
    assert_eq!(many.inputs()[99].name, "band 99 up to");
    assert_eq!(
        spec.with_setting("bands", &SettingChange::Whole(1025)).err(),
        Some(EditError::OutOfRange)
    );
    patch.replace(splitter, many).unwrap();
    assert_eq!(patch.module(splitter).unwrap().outputs().len(), 100);
}
