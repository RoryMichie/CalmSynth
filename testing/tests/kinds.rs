//! What every kind in calmsynth_engine::kinds is held to, so that a kind added to the list is
//! tested from the moment it is there: its name is the list's, it plays with every input moved
//! and gives nothing that is not a number, it keeps to the rules of voices and blocks that every
//! module keeps to, and it is saved and loaded to the same file and the same sound. How much
//! memory it takes is held to what it declares in allocation.rs.

use std::sync::Arc;

use calmsynth_engine::kinds::{CATEGORIES, Entry, by_key, by_name, catalogue, entry, kinds, shortcuts};
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::modules::Oscillator;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played};
use calmsynth_patchfile::{from_text, load, save, to_text};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

const SAMPLES: usize = 4800;

/// Two notes, one over the other, and a macro moved.
fn played() -> Vec<Event> {
    let pressed = |at, key| Event {
        at,
        played: Played::Pressed { key, velocity: 0.7 },
    };
    vec![
        pressed(0, 48),
        Event {
            at: 100,
            played: Played::Macro {
                index: 0,
                value: 0.6,
            },
        },
        pressed(1000, 67),
        Event {
            at: 3000,
            played: Played::Released { key: 48 },
        },
    ]
}

/// The kind in a patch, every input moved by a slow oscillator, every output heard.
fn patched(make: fn() -> Arc<dyn ModuleSpec>) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let spec = make();
    let (inputs, outputs) = (spec.inputs().len(), spec.outputs().len());
    let module = patch.add_named(spec, "under test".into());
    let mover = patch.add(Oscillator::hertz(3.0));
    for port in 0..inputs {
        patch.connect(mover.port(0), module.port(port)).unwrap();
    }
    let output = patch.output();
    for port in 0..outputs {
        patch.connect(module.port(port), output.port(0)).unwrap();
    }
    (patch, module)
}


#[test]
fn every_kind_is_named_as_the_list_says_and_is_found_by_key_and_name() {
    for kind in kinds() {
        assert_eq!((kind.make)().name(), kind.name, "{}", kind.key);
        assert!(std::ptr::eq(by_key(kind.key).unwrap(), kind), "{}", kind.key);
        assert!(std::ptr::eq(by_name(kind.name).unwrap(), kind), "{}", kind.key);
        assert_eq!((kind.make)().is_core(), !kind.insertable && kind.key != "modulation", "{}", kind.key);
    }
}

#[test]
fn a_shortcut_makes_its_kind_with_its_choice_made() {
    for shortcut in shortcuts() {
        let made = shortcut.make();
        assert_eq!(made.name(), shortcut.kind().name, "{}", shortcut.key);
        let chosen = made.settings().into_iter().find(|s| s.name == shortcut.setting).unwrap();
        let SettingValue::Choice { chosen, options } = chosen.value else {
            panic!("{} is not a choice", shortcut.setting)
        };
        assert_eq!(options[chosen], shortcut.option, "{}", shortcut.key);
        assert!(shortcut.description().starts_with("A shortcut to "), "{}", shortcut.key);
    }
}

#[test]
fn the_catalogue_has_every_insertable_kind_and_shortcut_once_in_category_order() {
    let listed = catalogue();
    let insertable = kinds().iter().filter(|kind| kind.insertable).count();
    assert_eq!(listed.len(), insertable + shortcuts().len());
    let mut keys: Vec<_> = listed.iter().map(Entry::key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), listed.len(), "a key is listed twice");
    let places: Vec<_> = listed
        .iter()
        .map(|entry| CATEGORIES.iter().position(|&c| c == entry.category()).expect("a category"))
        .collect();
    assert!(places.is_sorted(), "the categories are out of order");
    // A shortcut comes straight after its kind, or after another of its kind's shortcuts.
    for (at, listed) in listed.iter().enumerate() {
        if let Entry::Shortcut(shortcut) = listed {
            let before = catalogue()[..at]
                .iter()
                .rev()
                .find(|entry| matches!(entry, Entry::Kind(_)))
                .map(Entry::key);
            assert_eq!(before, Some(shortcut.of), "{}", shortcut.key);
        }
    }
    assert!(matches!(entry("saw"), Some(Entry::Shortcut(_))));
    assert!(matches!(entry("va"), Some(Entry::Kind(_))));
}

#[test]
fn every_kind_plays_with_every_input_moved_and_gives_only_numbers() {
    for kind in kinds() {
        let (patch, _) = patched(kind.make);
        let rendered = render(&patch, CONFIG, &[SAMPLES], &played());
        assert!(
            rendered.both().iter().all(|sample| sample.is_finite()),
            "{} gave something that is not a number",
            kind.key
        );
    }
}

#[test]
fn every_kind_is_the_same_in_blocks_of_any_size() {
    for kind in kinds() {
        let (patch, _) = patched(kind.make);
        let whole = render(&patch, CONFIG, &[SAMPLES], &played()).both();
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 700, 4003], &played()).both();
        assert_same_bits(&whole, &cut);
    }
}

#[test]
fn every_kind_is_saved_and_loaded_to_the_same_file_and_sound() {
    for kind in kinds() {
        let (patch, _) = patched(kind.make);
        let saved = save(&patch, None);
        let loaded = load(&from_text(&to_text(&saved)).unwrap()).unwrap();
        assert_eq!(save(&loaded, None), saved, "{}", kind.key);
        assert_same_bits(
            &render(&loaded, CONFIG, &[SAMPLES], &played()).both(),
            &render(&patch, CONFIG, &[SAMPLES], &played()).both(),
        );
    }
}

#[test]
fn every_kind_is_as_the_reference_scheduler_has_it() {
    for kind in kinds() {
        let (patch, _) = patched(kind.make);
        let engine = render(&patch, CONFIG, &[64; SAMPLES / 64], &played()).both();
        let reference = render_one_sample_at_a_time(&patch, CONFIG, SAMPLES, &played()).concat();
        assert_same_bits(&engine, &reference);
    }
}

