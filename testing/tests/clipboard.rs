//! A module copied to a file and pasted from one (docs/controller/dialogs.md, section 4.1): the
//! file holds it with what moves it; pasted where it came from, the copy is moved by the same
//! modules, and pasted into another patch, they come with it.

use std::sync::Arc;

use calmsynth_editing::{copied, paste};
use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::modules::{Filter, NoteSignals, Oscillator, Splitter};
use calmsynth_engine::{Document, ModuleId};

/// waves1 into filter1 into the output, a slow sine moving the cutoff.
fn moved() -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(110.0));
    let filter = patch.add(Filter::low_pass(800.0));
    let lfo = patch.add(Oscillator::hertz(2.0));
    let output = patch.output();
    patch.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    patch.modulate(lfo.port(0), filter.port(Filter::CUTOFF), 0.0, 500.0).unwrap();
    (patch, filter)
}

/// Every connection, as "from to", by names and ports, sorted.
fn wiring(document: &Document) -> Vec<String> {
    let name = |id: ModuleId| document.name(id).unwrap_or_default().to_string();
    let mut all: Vec<String> = document
        .connections()
        .map(|(_, c)| format!("{}:{} {}:{}", name(c.from.module), c.from.port, name(c.to.module), c.to.port))
        .collect();
    all.sort();
    all
}

#[test]
fn a_copy_holds_the_module_and_what_moves_it_but_not_its_sound() {
    let (patch, filter) = moved();
    let saved = copied(&patch, filter, None).unwrap();
    assert_eq!(saved.copied.as_deref(), Some("filter1"));
    let alone = calmsynth_patchfile::load(&saved).unwrap();
    assert_eq!(wiring(&alone), ["mod1:0 filter1:1", "waves2:0 mod1:0"]);
}

#[test]
fn pasted_before_itself_the_copy_is_moved_by_the_same_modulator() {
    let (mut patch, filter) = moved();
    let saved = copied(&patch, filter, None).unwrap();
    let new = paste(&mut patch, &saved, Insert::Before(filter.port(Filter::AUDIO))).unwrap().made[0];
    assert_eq!(patch.name(new), Some("filter2"));
    assert_eq!(
        wiring(&patch),
        [
            "filter1:0 master:0",
            "filter2:0 filter1:0",
            "mod1:0 filter1:1",
            "mod2:0 filter2:1",
            "waves1:0 filter2:0",
            "waves2:0 mod1:0",
            "waves2:0 mod2:0",
        ]
    );
}

#[test]
fn a_modulation_from_the_note_comes_once() {
    let (mut patch, filter) = moved();
    let note = patch.add(NoteSignals::default());
    patch.modulate(note.port(1), filter.port(Filter::CUTOFF), 0.0, 100.0).unwrap();
    let saved = copied(&patch, filter, None).unwrap();
    let new = paste(&mut patch, &saved, Insert::Before(filter.port(Filter::AUDIO))).unwrap().made[0];
    assert_eq!(patch.connections().filter(|(_, c)| c.to == new.port(Filter::CUTOFF)).count(), 2);
    assert_eq!(patch.modules().filter(|(_, spec)| spec.is_modulation()).count(), 4);
}

#[test]
fn pasted_into_another_patch_what_moves_it_comes_too() {
    let (patch, filter) = moved();
    let saved = copied(&patch, filter, None).unwrap();
    let mut other = Document::new();
    let output = other.output();
    let new = paste(&mut other, &saved, Insert::Before(output.port(0))).unwrap().made[0];
    assert_eq!(other.name(new), Some("filter1"));
    assert_eq!(wiring(&other), ["filter1:0 master:0", "mod1:0 filter1:1", "waves2:0 mod1:0"]);
}

#[test]
fn a_splitter_pasted_gives_every_band_on_and_a_core_module_is_not_copied() {
    let mut patch = Document::new();
    let split = patch.add(Splitter::new(2));
    let saved = copied(&patch, split, None).unwrap();
    let saw = patch.add(Oscillator::hertz(110.0));
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    let new = paste(&mut patch, &saved, Insert::Before(output.port(0))).unwrap().made[0];
    assert_eq!(patch.connections().filter(|(_, c)| c.from.module == new).count(), 2);
    assert!(copied(&patch, output, None).is_err());
    let free = gestures::insert(&mut patch, Insert::Free, Arc::new(Oscillator::hertz(2.0))).unwrap();
    assert!(copied(&patch, free, None).is_ok());
}

#[test]
fn pasted_on_an_output_every_connection_leaving_it_goes_by_way_of_the_copy() {
    let (mut patch, filter) = moved();
    let saved = copied(&patch, filter, None).unwrap();
    let saw = patch.modules().find(|&(id, _)| patch.name(id) == Some("waves1")).unwrap().0;
    let output = patch.output();
    patch.connect(saw.port(0), output.port(0)).unwrap();
    paste(&mut patch, &saved, Insert::Leaving(saw.port(0))).unwrap();
    assert_eq!(
        wiring(&patch),
        [
            "filter1:0 master:0",
            "filter2:0 filter1:0",
            "filter2:0 master:0",
            "mod1:0 filter1:1",
            "mod2:0 filter2:1",
            "waves1:0 filter2:0",
            "waves2:0 mod1:0",
            "waves2:0 mod2:0",
        ]
    );
}
