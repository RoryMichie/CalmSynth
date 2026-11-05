//! Randomize outside a flow (docs/engine/randomize.md): what a roll moves and what it leaves,
//! pins and their defaults, a roll heard before it is kept, undoing, and pins saved.

use calmsynth_editing::randomize::{Hearing, LOUDEST, QUIETER, Scope, apply, heard, roll_unheard, rolled, undo};
use calmsynth_editing::{Surroundings, saw_patch};
use calmsynth_engine::kinds::entry;
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{Document, ModuleId, PinPart};

fn named(document: &Document, name: &str) -> ModuleId {
    document.modules().find(|&(id, _)| document.name(id) == Some(name)).map(|(id, _)| id).unwrap()
}

/// A saw through a ladder, its cutoff modulated by an envelope, into the voice sum.
fn patch() -> (Document, ModuleId, ModuleId, ModuleId) {
    let mut document = saw_patch();
    let saw = named(&document, "waves1");
    let (from, to) = document.connections().map(|(_, c)| (c.from, c.to)).find(|(from, _)| from.module == saw).unwrap();
    let id = document.connections().find(|(_, c)| c.from == from && c.to == to).unwrap().0;
    document.disconnect(id).unwrap();
    let ladder = document.add_named(entry("ladder").unwrap().make(), "filter1".into());
    document.connect(saw.port(0), ladder.port(0)).unwrap();
    document.connect(ladder.port(0), to).unwrap();
    let envelope = document.add_named(entry("envelope").unwrap().make(), "env1".into());
    let modulated = document.modulate(envelope.port(0), ladder.port(1), 0.0, 2000.0).unwrap();
    (document, saw, ladder, modulated.modulation)
}

fn text(document: &Document) -> String {
    calmsynth_patchfile::to_text(&calmsynth_patchfile::save(document, None))
}

fn setting(document: &Document, module: ModuleId, name: &str) -> SettingValue {
    document.settings(module).into_iter().find(|s| s.name == name).unwrap().value
}

#[test]
fn a_module_rolls_its_inputs_settings_and_modulations_within_their_ranges() {
    let (document, _, ladder, modulation) = patch();
    let mut moved_response = false;
    for seed in 0..200 {
        let mut rolled = document.clone();
        roll_unheard(&mut rolled, &Scope::Module { module: ladder, category: Vec::new() }, 1.0, seed).unwrap();
        let cutoff = rolled.rest(ladder.port(1)).unwrap();
        assert!((20.0..=20_000.0).contains(&cutoff), "{cutoff}");
        let q = rolled.rest(ladder.port(2)).unwrap();
        assert!((0.5..=12.0).contains(&q), "{q}");
        moved_response |= setting(&rolled, ladder, "response") != setting(&document, ladder, "response");
        // The modulation into the cutoff swings it between two values within its range.
        let (low, high) = (rolled.rest(modulation.port(1)).unwrap(), rolled.rest(modulation.port(2)).unwrap());
        for value in [cutoff + low, cutoff + high] {
            assert!((19.9..=20_000.1).contains(&value), "{value}");
        }
    }
    assert!(moved_response);
}

#[test]
fn a_roll_leaves_the_pinned_the_core_and_by_default_an_oscillators_pitch_and_key_tracking() {
    let (mut document, saw, ladder, _) = patch();
    document.set_pinned(ladder, PinPart::Input("cutoff".into()), true).unwrap();
    let before = document.clone();
    let mut rolled = document.clone();
    let changes = roll_unheard(&mut rolled, &Scope::Patch, 1.0, 3).unwrap();
    assert!(!changes.is_empty());
    assert_eq!(rolled.rest(ladder.port(1)), before.rest(ladder.port(1)));
    assert!(rolled.pinned(saw, &PinPart::Input("pitch".into())));
    assert!(rolled.pinned(saw, &PinPart::Setting("key tracking".into())));
    assert_eq!(rolled.rest(saw.port(0)), before.rest(saw.port(0)));
    assert_eq!(setting(&rolled, saw, "key tracking"), setting(&before, saw, "key tracking"));
    // The note, the voice sum, and the output have nothing rolled.
    for (id, spec) in before.modules().filter(|(_, spec)| spec.is_core()) {
        assert_eq!(rolled.rests_of(id), before.rests_of(id), "{}", spec.name());
    }
    // Unpinned, the pitch rolls; a module pinned whole, nothing of it.
    document.set_pinned(saw, PinPart::Input("pitch".into()), false).unwrap();
    document.set_pinned(ladder, PinPart::Module, true).unwrap();
    let mut rolled = document.clone();
    roll_unheard(&mut rolled, &Scope::Patch, 1.0, 3).unwrap();
    assert_ne!(rolled.rest(saw.port(0)), before.rest(saw.port(0)));
    assert_eq!(rolled.rests_of(ladder), before.rests_of(ladder));
    assert_eq!(setting(&rolled, ladder, "response"), setting(&before, ladder, "response"));
}

#[test]
fn a_roll_moves_by_its_amount_and_draws_the_same_from_the_same_seed() {
    let (document, _, ladder, _) = patch();
    let scope = Scope::Module { module: ladder, category: Vec::new() };
    let mut none = document.clone();
    roll_unheard(&mut none, &scope, 0.0, 5).unwrap();
    assert_eq!(text(&none), text(&document));
    let (mut a, mut b) = (document.clone(), document.clone());
    roll_unheard(&mut a, &scope, 0.4, 5).unwrap();
    roll_unheard(&mut b, &scope, 0.4, 5).unwrap();
    assert_eq!(text(&a), text(&b));
    // Halfway in equal ratios for a cutoff.
    let mut full = document.clone();
    roll_unheard(&mut full, &scope, 1.0, 8).unwrap();
    let mut half = document.clone();
    roll_unheard(&mut half, &scope, 0.5, 8).unwrap();
    let (was, drawn) =
        (f64::from(document.rest(ladder.port(1)).unwrap()), f64::from(full.rest(ladder.port(1)).unwrap()));
    assert!((f64::from(half.rest(ladder.port(1)).unwrap()) - (was * drawn).sqrt()).abs() < 0.01);
}

#[test]
fn a_roll_put_on_another_copy_is_the_same_and_undone_is_the_patch_as_it_was() {
    let (document, _, _, _) = patch();
    for seed in 0..20 {
        let mut rolled = document.clone();
        let changes = roll_unheard(&mut rolled, &Scope::Patch, 1.0, seed).unwrap();
        let mut copy = document.clone();
        apply(&mut copy, &changes).unwrap();
        assert_eq!(text(&copy), text(&rolled));
        undo(&mut rolled, &changes).unwrap();
        assert_eq!(text(&rolled), text(&document));
    }
}

#[test]
fn every_kind_rolled_fully_and_undone_is_as_it_was() {
    for kind in calmsynth_engine::kinds::catalogue() {
        let mut document = saw_patch();
        let module = document.add_named(kind.make(), "rolled".into());
        let was = text(&document);
        for seed in 0..3 {
            let mut rolled = document.clone();
            let scope = Scope::Module { module, category: Vec::new() };
            let changes =
                roll_unheard(&mut rolled, &scope, 1.0, seed).unwrap_or_else(|e| panic!("{}: {e}", kind.key()));
            // A roll never changes a module's ports.
            let names = |d: &Document| d.module(module).unwrap().inputs().iter().map(|i| i.name).collect::<Vec<_>>();
            assert_eq!(names(&rolled), names(&document), "{}", kind.key());
            undo(&mut rolled, &changes).unwrap();
            assert_eq!(text(&rolled), was, "{}", kind.key());
        }
    }
}

#[test]
fn what_costs_or_reshapes_is_never_rolled() {
    let mut document = saw_patch();
    let compressor = document.add_named(entry("compressor").unwrap().make(), "comp1".into());
    let distortion = document.add_named(entry("distortion").unwrap().make(), "dist1".into());
    for seed in 0..50 {
        let mut rolled = document.clone();
        roll_unheard(&mut rolled, &Scope::Patch, 1.0, seed).unwrap();
        assert_eq!(setting(&rolled, compressor, "sidechain"), SettingValue::Switch(false));
        assert_eq!(setting(&rolled, distortion, "oversampling"), setting(&document, distortion, "oversampling"));
    }
}

/// A saw into a gain whose dB alone may roll.
fn gain_patch() -> (Document, ModuleId) {
    let mut document = saw_patch();
    let saw = named(&document, "waves1");
    let to = document.connections().map(|(_, c)| c).find(|c| c.from.module == saw).unwrap();
    let id = document.connections().find(|(_, c)| *c == to).unwrap().0;
    document.disconnect(id).unwrap();
    let gain = document.add_named(entry("gain").unwrap().make(), "gain1".into());
    document.connect(saw.port(0), gain.port(0)).unwrap();
    document.connect(gain.port(0), to.to).unwrap();
    document.set_pinned(gain, PinPart::Input("amplitude".into()), true).unwrap();
    for (id, spec) in document.clone().modules() {
        if id != gain && !spec.is_core() {
            document.set_pinned(id, PinPart::Module, true).unwrap();
        }
    }
    (document, gain)
}

#[test]
fn a_roll_heard_is_kept_only_where_it_is_neither_far_louder_nor_newly_silent() {
    let (document, gain) = gain_patch();
    let surroundings = Surroundings::default();
    let Hearing::Loudness(before) = heard(&document, &surroundings).unwrap() else { panic!() };
    let scope = Scope::Module { module: gain, category: Vec::new() };
    let mut quietest = f64::INFINITY;
    for seed in 0..12 {
        let changes = rolled(&document, &scope, 1.0, seed, false, &surroundings).unwrap();
        let mut kept = document.clone();
        apply(&mut kept, &changes).unwrap();
        let Hearing::Loudness(after) = heard(&kept, &surroundings).unwrap() else { panic!() };
        assert!(after <= LOUDEST.max(before + 1.0), "{after}");
        assert!(after >= before - QUIETER, "{after} from {before}");
        quietest = quietest.min(after);
    }
    // Where silence is allowed, the quieter rolls are kept too.
    let allowed = (0..12)
        .map(|seed| {
            let mut kept = document.clone();
            apply(&mut kept, &rolled(&document, &scope, 1.0, seed, true, &surroundings).unwrap()).unwrap();
            let Hearing::Loudness(after) = heard(&kept, &surroundings).unwrap() else { panic!() };
            after
        })
        .fold(f64::INFINITY, f64::min);
    assert!(allowed < before - QUIETER, "{allowed} from {before}, {quietest}");
}

#[test]
fn pins_are_saved_unlike_their_defaults_and_loaded() {
    let (mut document, saw, ladder, _) = patch();
    document.set_pinned(ladder, PinPart::Setting("response".into()), true).unwrap();
    document.set_pinned(saw, PinPart::Input("pitch".into()), false).unwrap();
    document.set_pinned(saw, PinPart::Module, true).unwrap();
    // As the default, nothing is kept.
    document.set_pinned(ladder, PinPart::Input("Q".into()), false).unwrap();
    let saved = text(&document);
    assert!(!saved.contains("\"Q\": false"));
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&saved).unwrap()).unwrap();
    let (saw, ladder) = (named(&loaded, "waves1"), named(&loaded, "filter1"));
    assert!(loaded.pinned(ladder, &PinPart::Setting("response".into())));
    assert!(!loaded.pinned(saw, &PinPart::Input("pitch".into())));
    assert!(loaded.pinned(saw, &PinPart::Module));
    assert!(loaded.pinned(saw, &PinPart::Setting("key tracking".into())));
    assert!(!loaded.pinned(ladder, &PinPart::Input("Q".into())));
    assert!(document.set_pinned(ladder, PinPart::Input("no such".into()), true).is_err());
}
