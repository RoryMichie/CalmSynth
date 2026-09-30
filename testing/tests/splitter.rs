//! The band splitter in a patch: its bands added together are the sound, and its number of bands
//! may change while nothing is connected to a band that would go.

use std::sync::Arc;

use calmsynth_engine::modules::{Oscillator, Shape, Split, Splitter};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EditError, EngineConfig, Event, ModuleSpec, Played};
use calmsynth_render::render;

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
/// every band to the output.
fn straight_and_split(splitter: Splitter) -> (Vec<f32>, Vec<f32>) {
    let played = [pressed(0, 45), pressed(3000, 69)];
    let mut straight = Document::new();
    let saw = straight.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = straight.output();
    straight.connect(saw.port(0), output.port(0)).unwrap();

    let mut split = Document::new();
    let saw = split.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let bands = split.add(splitter);
    let output = split.output();
    split.connect(saw.port(0), bands.port(Splitter::AUDIO)).unwrap();
    for band in 0..splitter.bands {
        split.connect(bands.port(band), output.port(0)).unwrap();
    }
    (
        render(&straight, CONFIG, &[9600], &played).both(),
        render(&split, CONFIG, &[9600], &played).both(),
    )
}

#[test]
fn exact_bands_added_together_are_the_sound() {
    for bands in 2..=8 {
        let (straight, split) = straight_and_split(Splitter::new(bands));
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
    let (straight, split) = straight_and_split(Splitter {
        split: Split::LinkwitzRiley,
        ..Splitter::new(4)
    });
    let power = |samples: &[f32]| samples.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>();
    // The phase is turned, so the samples differ, but the power of a steady saw is the same to
    // within a few hundredths of a decibel.
    let ratio = 10.0 * (power(&split[4800..9600]) / power(&straight[4800..9600])).log10();
    assert!(ratio.abs() < 0.05, "{ratio} dB");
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
}
