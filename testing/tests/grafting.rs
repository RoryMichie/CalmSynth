//! Inserting from another patch (docs/controller/dialogs.md, section 4): the chosen modules come with the connections among
//! them and to the core modules; every end is joined where the insert is, and every start takes
//! what came into the place; a modulation comes with what it joins; and what is lost or renamed
//! is said.

use std::sync::Arc;

use calmsynth_editing::{Graft, graft};
use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::modules::{Filter, NoteSignals, Oscillator, Shape, Splitter, SummedVoices};
use calmsynth_engine::{Document, ModuleId};

/// The saw patch: a saw, waves1, into the voice sum.
fn starting() -> Document {
    calmsynth_editing::saw_patch()
}

fn named(document: &Document, name: &str) -> ModuleId {
    document
        .modules()
        .find(|&(id, _)| document.name(id) == Some(name))
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no module called {name}"))
}

fn voice_sum(document: &Document) -> ModuleId {
    named(document, "voice sum")
}

/// Every connection, as "from to", by names and ports, sorted; a modulation's two halves are
/// each a connection.
fn wiring(document: &Document) -> Vec<String> {
    let name = |id: ModuleId| document.name(id).unwrap_or_default().to_string();
    let mut all: Vec<String> = document
        .connections()
        .map(|(_, c)| {
            let delayed = if c.delayed { " delayed" } else { "" };
            format!("{}:{} {}:{}{delayed}", name(c.from.module), c.from.port, name(c.to.module), c.to.port)
        })
        .collect();
    all.sort();
    all
}

/// A saw into two filters side by side, both into the voice sum, and a slow sine moving the
/// first's cutoff; and a second saw, its own, into the voice sum.
fn parallel() -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    patch.add(NoteSignals::default());
    let sum = patch.add(SummedVoices { amplitude: 0.25 });
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let low = patch.add(Filter::low_pass(800.0));
    let high = patch.add(Filter::low_pass(3000.0));
    let lfo = patch.add(Oscillator::hertz(2.0));
    let other = patch.add(Oscillator::ratio(2.0));
    patch.connect(saw.port(0), low.port(Filter::AUDIO)).unwrap();
    patch.connect(saw.port(0), high.port(Filter::AUDIO)).unwrap();
    patch.connect(low.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(high.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(other.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    patch.modulate(lfo.port(0), low.port(Filter::CUTOFF), 0.0, 500.0).unwrap();
    patch
}

fn by_names(document: &Document, names: &[&str]) -> Vec<ModuleId> {
    names.iter().map(|name| named(document, name)).collect()
}

#[test]
fn an_oscillator_and_two_filters_before_the_voice_sum_are_the_filters_in_parallel_into_it() {
    let from = parallel();
    let mut here = starting();
    let sum = voice_sum(&here);
    let chosen = by_names(&from, &["waves1", "filter1", "filter2", "waves2"]);
    let done = graft(&mut here, &from, &chosen, Graft::Insert(Insert::Before(sum.port(0)))).unwrap();
    assert_eq!(
        wiring(&here),
        [
            "filter1:0 voice sum:0",
            "filter2:0 voice sum:0",
            "mod1:0 filter1:1",
            "voice sum:0 master:0",
            "waves1:0 voice sum:0",
            "waves2:0 filter1:0",
            "waves2:0 filter2:0",
            "waves3:0 mod1:0",
        ]
    );
    assert_eq!(done.made.len(), 4);
    assert_eq!(done.said, ["waves1 is waves2 here.", "waves2 is waves3 here."]);
}

#[test]
fn one_filter_and_two_oscillators_are_the_oscillators_side_by_side_into_the_filter() {
    let mut from = starting();
    let filter = from.add(Filter::low_pass(800.0));
    let second = from.add(Oscillator::ratio(1.5));
    let (saw, sum) = (named(&from, "waves1"), voice_sum(&from));
    let into_sum = from.connections().find(|(_, c)| c.from.module == saw).unwrap().0;
    from.disconnect(into_sum).unwrap();
    from.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
    from.connect(second.port(0), filter.port(Filter::AUDIO)).unwrap();
    from.connect(filter.port(0), sum.port(0)).unwrap();
    let mut here = starting();
    let sum = voice_sum(&here);
    let chosen = by_names(&from, &["waves1", "waves2", "filter1"]);
    graft(&mut here, &from, &chosen, Graft::Insert(Insert::Before(sum.port(0)))).unwrap();
    assert_eq!(
        wiring(&here),
        [
            "filter1:0 voice sum:0",
            "voice sum:0 master:0",
            "waves1:0 voice sum:0",
            "waves2:0 filter1:0",
            "waves3:0 filter1:0",
        ]
    );
}

#[test]
fn a_splitter_from_a_patch_gives_every_part_on() {
    let mut from = Document::new();
    let split = from.add(Splitter::new(3));
    let chosen = [split];
    let expected = ["band splitter1:0 voice sum:0", "band splitter1:1 voice sum:0", "band splitter1:2 voice sum:0"];
    for place in 0..3 {
        let mut here = starting();
        let sum = voice_sum(&here);
        let into_sum = here.connections().find(|(_, c)| c.to.module == sum).unwrap().0;
        let how = match place {
            0 => Graft::Insert(Insert::Between(into_sum)),
            1 => Graft::Insert(Insert::Before(sum.port(0))),
            _ => {
                let filter = Arc::new(Filter::low_pass(800.0));
                Graft::Replace(gestures::insert(&mut here, Insert::Between(into_sum), filter).unwrap())
            }
        };
        let made = graft(&mut here, &from, &chosen, how).unwrap().made[0];
        let name = here.name(made).unwrap().to_string();
        let wires = wiring(&here);
        for line in expected {
            let line = line.replace("band splitter1", &name);
            assert!(wires.contains(&line), "{place}: {line} in {wires:?}");
        }
    }
}

#[test]
fn two_filters_between_both_take_the_sound_and_both_give_it_on() {
    let from = parallel();
    let mut here = starting();
    let into_sum = here.connections().find(|(_, c)| c.to.module == voice_sum(&here)).unwrap().0;
    let chosen = by_names(&from, &["filter1", "filter2"]);
    let done = graft(&mut here, &from, &chosen, Graft::Insert(Insert::Between(into_sum))).unwrap();
    assert_eq!(
        wiring(&here),
        [
            "filter1:0 voice sum:0",
            "filter2:0 voice sum:0",
            "voice sum:0 master:0",
            "waves1:0 filter1:0",
            "waves1:0 filter2:0",
        ]
    );
    // The first filter's cutoff was moved by a sine not chosen; the saw that fed both is
    // stood for by the place, and not said.
    assert_eq!(done.said, ["filter1's cutoff loses its modulation from waves2, which was not chosen."]);
    // Oscillators alone take no sound, and so go nowhere between.
    let mut here = starting();
    let into_sum = here.connections().find(|(_, c)| c.to.module == voice_sum(&here)).unwrap().0;
    let chosen = by_names(&from, &["waves2"]);
    assert!(graft(&mut here, &from, &chosen, Graft::Insert(Insert::Between(into_sum))).is_err());
}

#[test]
fn two_modulators_before_a_parameter_each_modulate_it() {
    let mut from = starting();
    from.add(Oscillator::hertz(2.0));
    from.add(Oscillator::hertz(5.0));
    let mut here = starting();
    let filter = here.add(Filter::low_pass(800.0));
    let chosen = by_names(&from, &["waves2", "waves3"]);
    graft(&mut here, &from, &chosen, Graft::Insert(Insert::Before(filter.port(Filter::CUTOFF)))).unwrap();
    let moving: Vec<String> = wiring(&here).into_iter().filter(|w| w.ends_with("filter1:1")).collect();
    assert_eq!(moving, ["mod1:0 filter1:1", "mod2:0 filter1:1"]);
}

#[test]
fn free_it_keeps_its_own_connections_to_the_note_and_the_voice_sum() {
    let mut from = starting();
    let note = named(&from, "note");
    let saw = named(&from, "waves1");
    from.connect(note.port(NoteSignals::GATE), saw.port(Oscillator::PHASE)).unwrap();
    let mut here = starting();
    let chosen = by_names(&from, &["waves1"]);
    graft(&mut here, &from, &chosen, Graft::Insert(Insert::Free)).unwrap();
    let wiring = wiring(&here);
    assert!(wiring.contains(&"waves2:0 voice sum:0".to_string()), "{wiring:?}");
    assert!(wiring.contains(&format!("note:1 waves2:{}", Oscillator::PHASE)), "{wiring:?}");
}

#[test]
fn a_cycle_chosen_whole_keeps_its_delay() {
    let mut from = starting();
    let saw = named(&from, "waves1");
    let filter = from.add(Filter::low_pass(800.0));
    let sum = voice_sum(&from);
    let into_sum = from.connections().find(|(_, c)| c.from.module == saw).unwrap().0;
    from.disconnect(into_sum).unwrap();
    from.connect(saw.port(0), filter.port(Filter::AUDIO)).unwrap();
    from.connect(filter.port(0), sum.port(0)).unwrap();
    let back = from.connect(filter.port(0), saw.port(Oscillator::PHASE)).unwrap();
    assert!(back.delayed || from.connections().any(|(_, c)| c.delayed));
    let mut here = Document::new();
    here.add(NoteSignals::default());
    let sum = here.add(SummedVoices { amplitude: 0.25 });
    let output = here.output();
    here.connect(sum.port(0), output.port(0)).unwrap();
    let chosen = by_names(&from, &["waves1", "filter1"]);
    graft(&mut here, &from, &chosen, Graft::Insert(Insert::Free)).unwrap();
    assert!(here.connections().any(|(_, c)| c.delayed), "{:?}", wiring(&here));
    assert!(wiring(&here).contains(&"filter1:0 voice sum:0".to_string()));
}

#[test]
fn replacing_a_module_its_sound_goes_through_the_chosen_and_what_else_reached_it_is_said() {
    let from = parallel();
    let mut here = parallel();
    let low = named(&here, "filter1");
    let chosen = by_names(&from, &["filter2"]);
    let done = graft(&mut here, &from, &chosen, Graft::Replace(low)).unwrap();
    let wiring = wiring(&here);
    assert!(!wiring.iter().any(|w| w.contains("filter1")), "{wiring:?}");
    assert!(wiring.contains(&"waves1:0 filter3:0".to_string()), "{wiring:?}");
    assert!(wiring.contains(&"filter3:0 voice sum:0".to_string()), "{wiring:?}");
    assert_eq!(done.said, ["filter2 is filter3 here.", "waves2 no longer reaches filter1's cutoff, which goes."]);
}

#[test]
fn the_core_modules_and_modulations_are_not_chosen_and_nothing_is_added_when_refused() {
    let from = parallel();
    let mut here = starting();
    let before = wiring(&here);
    for name in ["voice sum", "note", "master", "mod1"] {
        let chosen = by_names(&from, &[name]);
        assert!(graft(&mut here, &from, &chosen, Graft::Insert(Insert::Free)).is_err(), "{name}");
        assert_eq!(wiring(&here), before);
    }
}
