//! The superfilter: a chain at 0 dB is the sound, the morph at a snapshot is that snapshot's
//! chain, splitting and removing filters and snapshots carries what is set, and a looped morph
//! comes back round.

use calmsynth_engine::gestures;
use calmsynth_engine::modules::{
    Oscillator, Shape, Superfilter, SuperfilterBand, SuperfilterPoint, SuperfilterResponse,
};
use calmsynth_engine::settings::{Reshape, SettingChange};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize) -> Event {
    Event { at, played: Played::Pressed { key: 60, velocity: 1.0 } }
}

/// A saw into `chain`, into the output: the patch and the chain.
fn patched(chain: Superfilter) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let filter = patch.add(chain);
    let output = patch.output();
    patch.connect(saw.port(0), filter.port(Superfilter::AUDIO)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    (patch, filter)
}

fn heard(patch: &Document) -> (Vec<f32>, Vec<f32>) {
    let rendered = render(patch, CONFIG, &[9600], &[pressed(0)]);
    (rendered.left, rendered.right)
}

fn point(frequency: f32, gain: f32, q: f32) -> SuperfilterPoint {
    SuperfilterPoint { frequency, gain, q }
}

/// Two filters, a bell and a comb, at three snapshots.
fn chain() -> Superfilter {
    Superfilter {
        filters: vec![
            SuperfilterBand {
                response: SuperfilterResponse::Bell,
                snapshots: vec![point(300.0, 9.0, 2.0), point(2000.0, -6.0, 1.0), point(800.0, 12.0, 4.0)],
            },
            SuperfilterBand {
                response: SuperfilterResponse::Comb,
                snapshots: vec![point(400.0, 6.0, 10.0), point(150.0, -9.0, 5.0), point(1000.0, 3.0, 20.0)],
            },
        ],
        ..Superfilter::default()
    }
}

fn close(a: &[f32], b: &[f32], within: f32) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= within)
}

#[test]
fn every_type_at_no_gain_is_the_sound() {
    let mut plain = Document::new();
    let saw = plain.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = plain.output();
    plain.connect(saw.port(0), output.port(0)).unwrap();
    let (saw, _) = heard(&plain);
    for response in [
        SuperfilterResponse::Bell,
        SuperfilterResponse::LowShelf,
        SuperfilterResponse::HighShelf,
        SuperfilterResponse::Comb,
        SuperfilterResponse::Vowel,
    ] {
        let mut chain = Superfilter::flat(3, 2);
        for band in &mut chain.filters {
            band.response = response;
        }
        let (patch, _) = patched(chain);
        assert!(close(&heard(&patch).0, &saw, 1e-5), "{response:?}");
    }
}

#[test]
fn the_morph_at_a_snapshot_is_that_snapshots_chain() {
    let whole = chain();
    for s in 0..3 {
        let (mut patch, filter) = patched(whole.clone());
        patch.set_rest(filter.port(Superfilter::MORPH), s as f32 / 2.0).unwrap();
        let alone = Superfilter {
            filters: whole
                .filters
                .iter()
                .map(|band| SuperfilterBand { response: band.response, snapshots: vec![band.snapshots[s]] })
                .collect(),
            ..whole.clone()
        };
        let (single, _) = patched(alone);
        assert!(close(&heard(&patch).0, &heard(&single).0, 1e-4), "snapshot {}", s + 1);
    }
}

#[test]
fn the_morph_between_snapshots_is_neither() {
    let (mut patch, filter) = patched(chain());
    let at = |patch: &mut Document, morph: f32| {
        patch.set_rest(filter.port(Superfilter::MORPH), morph).unwrap();
        heard(patch).0
    };
    let (first, between, second) = (at(&mut patch, 0.0), at(&mut patch, 0.25), at(&mut patch, 0.5));
    assert!(!close(&between, &first, 0.01) && !close(&between, &second, 0.01));
}

#[test]
fn a_morph_set_apart_on_each_side_is_heard_apart() {
    let (patch, _) = patched(chain());
    let (left, right) = heard(&patch);
    assert!(close(&left, &right, 0.0));
    let (mut patch, filter) = patched(chain());
    let side = patch.add(calmsynth_engine::modules::Pan { pan: 1.0 });
    let note = patch.add(calmsynth_engine::modules::NoteSignals::default());
    patch.connect(note.port(calmsynth_engine::modules::NoteSignals::GATE), side.port(0)).unwrap();
    patch.connect(side.port(0), filter.port(Superfilter::MORPH)).unwrap();
    let (left, right) = heard(&patch);
    assert!(!close(&left, &right, 0.01));
}

#[test]
fn looped_one_is_the_first_snapshot_again() {
    let (mut patch, filter) = patched(Superfilter { looped: true, ..chain() });
    let (at_start, _) = heard(&patch);
    patch.set_rest(filter.port(Superfilter::MORPH), 1.0).unwrap();
    let (round, _) = heard(&patch);
    assert!(close(&at_start, &round, 0.0));
}

#[test]
fn a_filter_split_is_heard_as_nothing_and_moves_the_filters_after() {
    let (mut patch, filter) = patched(chain());
    patch.set_rest(filter.port(Superfilter::MORPH), 0.3).unwrap();
    let spec = chain();
    let comb_gain = spec.input(1, 2, Superfilter::GAIN);
    patch.set_rest(filter.port(comb_gain), -2.0).unwrap();
    let before = heard(&patch).0;
    gestures::reshape(&mut patch, filter, Reshape::Split(0)).unwrap();
    assert!(close(&heard(&patch).0, &before, 0.0));
    let moved = Superfilter::flat(3, 3).input(2, 2, Superfilter::GAIN);
    assert_eq!(patch.rest(filter.port(moved)), Some(-2.0));
    assert_eq!(patch.rest(filter.port(Superfilter::MORPH)), Some(0.3));
}

#[test]
fn a_filter_removed_takes_its_ports_with_it() {
    let (mut patch, filter) = patched(chain());
    let spec = chain();
    patch.set_rest(filter.port(spec.input(1, 0, Superfilter::FREQUENCY)), 555.0).unwrap();
    gestures::reshape(&mut patch, filter, Reshape::Remove(0)).unwrap();
    let left = patch.module(filter).unwrap();
    assert_eq!(left.own_inputs().len(), 3 + 3 * 3);
    assert_eq!(patch.rest(filter.port(Superfilter::flat(1, 3).input(0, 0, Superfilter::FREQUENCY))), Some(555.0));
}

#[test]
fn a_snapshot_split_keeps_every_snapshot_and_puts_one_halfway() {
    let (mut patch, filter) = patched(Superfilter { smooth: false, ..chain() });
    gestures::reshape(&mut patch, filter, Reshape::SplitAcross(0)).unwrap();
    let grid = Superfilter::flat(2, 4);
    let rest = |patch: &Document, k, s, part| patch.rest(filter.port(grid.input(k, s, part))).unwrap();
    // The bell's first snapshot, the new one between 300 and 2000 Hz, then the two after.
    assert_eq!(rest(&patch, 0, 0, Superfilter::FREQUENCY), 300.0);
    assert_eq!(rest(&patch, 0, 1, Superfilter::FREQUENCY), 775.0);
    assert_eq!(rest(&patch, 0, 1, Superfilter::GAIN), 1.5);
    assert_eq!(rest(&patch, 0, 2, Superfilter::FREQUENCY), 2000.0);
    assert_eq!(rest(&patch, 1, 3, Superfilter::Q), 20.0);
    gestures::reshape(&mut patch, filter, Reshape::RemoveAcross(1)).unwrap();
    let grid = Superfilter::flat(2, 3);
    assert_eq!(patch.rest(filter.port(grid.input(0, 1, Superfilter::FREQUENCY))), Some(2000.0));
}

#[test]
fn fewer_snapshots_by_the_setting_carry_what_is_set() {
    let (mut patch, filter) = patched(chain());
    let spec = chain();
    patch.set_rest(filter.port(spec.input(1, 1, Superfilter::GAIN)), 7.0).unwrap();
    assert!(gestures::change_setting_moving(&mut patch, filter, "snapshots", &SettingChange::Whole(2)).unwrap());
    let grid = Superfilter::flat(2, 2);
    assert_eq!(patch.module(filter).unwrap().own_inputs().len(), 3 + 2 * 2 * 3);
    assert_eq!(patch.rest(filter.port(grid.input(1, 1, Superfilter::GAIN))), Some(7.0));
    assert_eq!(patch.rest(filter.port(grid.input(1, 0, Superfilter::FREQUENCY))), Some(400.0));
    // More again: the new third is a copy of the second.
    assert!(gestures::change_setting_moving(&mut patch, filter, "snapshots", &SettingChange::Whole(3)).unwrap());
    let grid = Superfilter::flat(2, 3);
    assert_eq!(patch.rest(filter.port(grid.input(1, 2, Superfilter::GAIN))), Some(7.0));
}

#[test]
fn every_port_is_in_its_filter_and_across_in_its_snapshot() {
    let spec = chain();
    let inputs = spec.inputs();
    let port = &inputs[spec.input(1, 2, Superfilter::Q)];
    assert_eq!((port.name, port.category, port.across), ("filter 2 snapshot 3 Q", "filter 2", "snapshot 3"));
    assert_eq!(inputs[Superfilter::MORPH].across, "");
}

#[test]
fn auto_gain_keeps_a_chain_of_boosts_as_loud_as_the_sound() {
    let rms = |samples: &[f32]| {
        let tail = &samples[4800..];
        (tail.iter().map(|s| s * s).sum::<f32>() / tail.len() as f32).sqrt()
    };
    let mut plain = Document::new();
    let saw = plain.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let output = plain.output();
    plain.connect(saw.port(0), output.port(0)).unwrap();
    let dry = rms(&heard(&plain).0);
    // Four bells 12 dB up across the saw's harmonics.
    let boosts = |auto_gain| Superfilter {
        filters: [200.0, 500.0, 1200.0, 3000.0]
            .map(|frequency| SuperfilterBand {
                response: SuperfilterResponse::Bell,
                snapshots: vec![point(frequency, 12.0, 1.0)],
            })
            .to_vec(),
        auto_gain,
        ..Superfilter::default()
    };
    let db = |wet: f32| 20.0 * (wet / dry).log10();
    let on = db(rms(&heard(&patched(boosts(true)).0).0));
    let off = db(rms(&heard(&patched(boosts(false)).0).0));
    assert!(on.abs() < 2.0, "{on} dB with auto gain");
    assert!(off > 10.0, "{off} dB without");
}
