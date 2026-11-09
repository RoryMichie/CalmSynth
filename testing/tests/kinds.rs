//! What every kind in calmsynth_engine::kinds is held to, so that a kind added to the list is
//! tested from the moment it is there: its name is the list's, it plays with every input moved
//! and gives nothing that is not a number, it keeps to the rules of voices and blocks that every
//! module keeps to, and it is saved and loaded to the same file and the same sound. How much
//! memory it takes is held to what it declares in allocation.rs.

use std::sync::Arc;

use calmsynth_engine::kinds::{Entry, FUNCTIONS, ORIGINS, by_key, by_name, catalogue, entry, kinds, shortcuts};
use calmsynth_engine::modules::{Gain, Oscillator};
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played, Signal};
use calmsynth_patchfile::{from_text, load, save, to_text};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

const SAMPLES: usize = 4800;

/// Two notes, one over the other, and a macro moved.
fn played() -> Vec<Event> {
    let pressed = |at, key| Event { at, played: Played::Pressed { key, velocity: 0.7 } };
    vec![
        pressed(0, 48),
        Event { at: 100, played: Played::Macro { index: 0, value: 0.6 } },
        pressed(1000, 67),
        Event { at: 3000, played: Played::Released { key: 48 } },
    ]
}

/// Whether a port carries so many channels, an oscillator's copies, which join only another
/// such port (wavetable.rs tests them).
fn many(signal: Signal) -> bool {
    matches!(signal, Signal::Many(_) | Signal::Partials)
}

/// The kind in a patch, every input moved by a slow oscillator, every output heard.
fn patched(make: fn() -> Arc<dyn ModuleSpec>) -> (Document, ModuleId) {
    let mut patch = Document::new();
    // As the editing side adds it: a code module compiled.
    let spec = calmsynth_patchfile::compiled(make());
    let (inputs, outputs) = (spec.inputs(), spec.outputs());
    let module = patch.add_named(spec, "under test".into());
    let mover = patch.add(Oscillator::hertz(3.0));
    for (port, input) in inputs.iter().enumerate().filter(|(_, input)| !many(input.signal)) {
        let _ = input;
        patch.connect(mover.port(0), module.port(port)).unwrap();
    }
    let output = patch.output();
    for (port, _) in outputs.iter().enumerate().filter(|(_, output)| !many(output.signal)) {
        patch.connect(module.port(port), output.port(0)).unwrap();
    }
    (patch, module)
}

#[test]
fn every_kind_is_named_as_the_list_says_and_is_found_by_key_and_name() {
    for kind in kinds() {
        assert_eq!((kind.make)().name(), kind.key, "{}", kind.key);
        assert!(std::ptr::eq(by_key(kind.key).unwrap(), kind), "{}", kind.key);
        assert!(std::ptr::eq(by_name(kind.key).unwrap(), kind), "{}", kind.key);
        assert_eq!((kind.make)().is_core(), !kind.insertable && kind.key != "modulation", "{}", kind.key);
    }
}

/// A new module's number follows its kind's short name with no space, "waves1": one that ended in
/// a digit would be heard as part of the number, as "K351" was.
#[test]
fn no_kind_is_named_by_something_that_ends_in_a_digit() {
    for kind in kinds() {
        let made = (kind.make)();
        let stem = made.short_name();
        assert!(!stem.ends_with(|c: char| c.is_ascii_digit() || c == ' '), "{stem}");
    }
}

#[test]
fn a_shortcut_makes_its_kind_with_its_choice_made() {
    for shortcut in shortcuts() {
        let made = shortcut.make();
        assert_eq!(made.name(), shortcut.kind().key, "{}", shortcut.key);
        for &(name, option) in shortcut.choices {
            let setting = made.settings().into_iter().find(|s| s.name == name).unwrap();
            match setting.value {
                SettingValue::Choice { chosen, options } => {
                    assert_eq!(options[chosen], option, "{}", shortcut.key)
                }
                SettingValue::Switch(on) => assert_eq!(on, option == "on", "{}", shortcut.key),
                _ => panic!("{name} is neither a choice nor a switch"),
            }
        }
        assert!(shortcut.description().starts_with("A shortcut to the "), "{}", shortcut.key);
    }
}

#[test]
fn the_catalogue_lists_each_shortcut_and_each_kind_without_any_once_alphabetically() {
    let listed = catalogue();
    let has_shortcuts = |key| shortcuts().iter().any(|s| s.of == key);
    let bare = kinds().iter().filter(|kind| kind.insertable && !has_shortcuts(kind.key)).count();
    assert_eq!(listed.len(), bare + shortcuts().len());
    assert!(listed.iter().all(|entry| match entry {
        Entry::Kind(kind) => !has_shortcuts(kind.key),
        Entry::Shortcut(_) => true,
    }));
    // A request names any of them by its key, and the player's list by its title, so no two are
    // called alike either way, letter case aside.
    let named = |names: Vec<String>| {
        let mut sorted = names.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), names.len(), "two are named alike");
    };
    named(listed.iter().map(|entry| entry.key().to_lowercase()).collect());
    named(listed.iter().map(|entry| entry.title().to_lowercase()).collect());
    let titles: Vec<_> = listed.iter().map(|entry| entry.title().to_lowercase()).collect();
    assert!(titles.is_sorted(), "the list is out of order");
    // A kind not listed is still found by its key, for requests made before and for tests.
    assert!(matches!(entry("saw"), Some(Entry::Shortcut(_))));
    assert!(matches!(entry("va"), Some(Entry::Kind(_))));
    assert!(entry("output").is_none());
}

/// Every kind the player may insert says what it does first and where it came from last (but an
/// Airwindows port's "port"), and its origin is in its key unless it is CalmSynth's own.
#[test]
fn every_kind_is_tagged_by_what_it_does_and_where_it_came_from() {
    for kind in kinds().iter().filter(|kind| kind.insertable) {
        assert!(FUNCTIONS.contains(&kind.function()), "{}: {:?}", kind.key, kind.tags);
        let last = if kind.is_port() { kind.tags[kind.tags.len() - 2] } else { kind.tags[kind.tags.len() - 1] };
        assert!(ORIGINS.contains(&last), "{}: {:?}", kind.key, kind.tags);
        assert_eq!(kind.tags.iter().filter(|tag| ORIGINS.contains(tag)).count(), 1, "{}", kind.key);
        if last != "CalmSynth" {
            assert!(kind.key.ends_with(')'), "{} says not where it came from", kind.key);
        }
    }
    for kind in kinds().iter().filter(|kind| !kind.insertable) {
        assert!(kind.tags.is_empty(), "{}", kind.key);
    }
}

/// A title is said with its origin only where another is called alike (Rory, 9 November 2026),
/// CalmSynth's own kind keeping its title alone, and Chris's own Airwindows effect beside its port.
#[test]
fn a_title_says_its_origin_only_where_another_is_called_alike() {
    let title = |key: &str| entry(key).unwrap().title();
    assert_eq!(title("chorus"), "chorus");
    assert_eq!(title("chorus (Surge XT)"), "chorus (Surge XT)");
    assert_eq!(title("chorus (Serum)"), "chorus (Serum)");
    assert_eq!(title("Xpander (Surge XT)"), "Xpander");
    assert_eq!(title("Galactic (Airwindows)"), "Galactic");
    assert_eq!(title("Galactic (Airwindows port)"), "Galactic (port)");
    assert_eq!(title("sine"), "sine");
    assert_eq!(title("sine (Surge XT)"), "sine (Surge XT)");
    // Found by what the list calls it, as by its key.
    assert_eq!(by_key("xpander").unwrap().key, "Xpander (Surge XT)");
    assert_eq!(by_key("galactic (port)").unwrap().key, "Galactic (Airwindows port)");
}

/// Every kind is found by the shortname it had before tags, a path of categories, so that a
/// patch saved then loads.
#[test]
fn every_kind_is_found_by_its_shortname_from_before_tags() {
    for (was, now) in [
        ("filters/surge xt/korg 35", "Korg 35 (Surge XT)"),
        ("effects/chorus", "chorus"),
        ("logic/code", "DSP code"),
        ("logic/map", "lookup table"),
        ("modulators/alternator", "round robin"),
        ("additive/filter", "filter (additive)"),
        ("effects/serum/phaser", "spread phaser (Serum)"),
        ("airwindows/ambience/galactic", "Galactic (Airwindows)"),
        ("airwindows ports/ambience/galactic", "Galactic (Airwindows port)"),
    ] {
        assert_eq!(by_key(was).map(|kind| kind.key), Some(now), "{was}");
        assert_eq!(calmsynth_engine::kinds::renamed(was), Some(now), "{was}");
    }
}

#[test]
fn every_parameter_has_an_automation_range_that_holds_its_rest() {
    for kind in kinds() {
        for input in (kind.make)().inputs() {
            if input.audio {
                continue;
            }
            let (lowest, highest) = input.automation_range();
            assert!(lowest < highest, "{} {}: {lowest} to {highest}", kind.key, input.name);
            assert!(
                (lowest..=highest).contains(&input.rest),
                "{} {} rests at {} outside {lowest} to {highest}",
                kind.key,
                input.name,
                input.rest
            );
        }
    }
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

/// Each output of each kind alone in the patch's output, its other outputs heard by nothing, and
/// again with them heard by a gain that goes nowhere: a module may leave what nothing hears
/// unwritten, but what is heard is the same bits.
#[test]
fn every_kind_s_outputs_are_the_same_whether_its_others_are_heard_or_not() {
    for kind in kinds() {
        let spec = (kind.make)();
        let (inputs, outputs) = (spec.inputs(), spec.outputs());
        for alone in (0..outputs.len()).filter(|&port| !many(outputs[port].signal)) {
            let make = |others_heard: bool| {
                let mut patch = Document::new();
                let module = patch.add_named((kind.make)(), "under test".into());
                let mover = patch.add(Oscillator::hertz(3.0));
                for port in (0..inputs.len()).filter(|&port| !many(inputs[port].signal)) {
                    patch.connect(mover.port(0), module.port(port)).unwrap();
                }
                let output = patch.output();
                patch.connect(module.port(alone), output.port(0)).unwrap();
                if others_heard {
                    // Copies are heard by an input that takes them: the module's own, delayed.
                    let nowhere = patch.add(Gain { amplitude: 1.0 });
                    for port in (0..outputs.len()).filter(|&port| port != alone) {
                        let to = match outputs[port].signal {
                            Signal::Many(_) | Signal::Partials => {
                                let Some(at) = inputs.iter().position(|input| input.signal == outputs[port].signal)
                                else {
                                    continue;
                                };
                                let taker = patch.add_named((kind.make)(), "taker".into());
                                taker.port(at)
                            }
                            _ => nowhere.port(Gain::AUDIO),
                        };
                        patch.connect(module.port(port), to).unwrap();
                    }
                }
                render(&patch, CONFIG, &[SAMPLES], &played()).both()
            };
            let (unheard, heard) = (make(false), make(true));
            eprintln!("{} output {alone}", kind.key);
            assert_same_bits(&unheard, &heard);
        }
    }
}
