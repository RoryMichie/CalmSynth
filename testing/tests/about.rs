//! Every kind is described whole: every input, output, and setting of it has words of its own,
//! as its list makes it, as each of its shortcuts makes it, and with any two of its choices made,
//! and nothing is described that the kind does not have.

use calmsynth_engine::about::{self, Part};
use calmsynth_engine::kinds::{kinds, shortcuts};
use calmsynth_engine::settings::{SettingChange, SettingValue};

#[test]
#[ignore = "prints every kind's parts, for writing their descriptions"]
fn print_parts() {
    for kind in kinds() {
        let spec = (kind.make)();
        println!("{}", kind.key);
        for input in spec.inputs() {
            println!("  in {} rest {} {} nudge {}", input.name, input.rest, input.unit, input.nudge());
        }
        for output in spec.outputs() {
            println!("  out {} from {} to {}", output.name, output.lowest, output.highest);
        }
        for setting in spec.settings() {
            println!("  setting {} {:?}", setting.name, setting.value);
        }
    }
}

#[test]
fn every_part_of_a_described_kind_is_described() {
    let mut missing = Vec::new();
    for kind in kinds() {
        let Some(described) = about::of(kind.key) else {
            missing.push(format!("{}, the kind itself", kind.key));
            continue;
        };
        assert!(!described.text.is_empty(), "{} has no description", kind.key);
        // The kind as the list makes it, as each shortcut to it does, and with each of its
        // choices made: a setting one choice offers and another does not is described all the
        // same.
        let made: Vec<_> = std::iter::once((kind.make)())
            .chain(shortcuts().iter().filter(|s| s.of == kind.key).map(|s| s.make()))
            .collect();
        // Every choice of every setting and every switch turned over, and every one of those of a
        // choice that offers something the kind as made does not: a remap point's treads are
        // offered only once a remap is the warp and a staircase its curve, and an MSEG's
        // transition point once its release section is on.
        let choices = |spec: &std::sync::Arc<dyn calmsynth_engine::ModuleSpec>| -> Vec<std::sync::Arc<dyn calmsynth_engine::ModuleSpec>> {
            spec.settings()
                .into_iter()
                .flat_map(|setting| {
                    let changes: Vec<SettingChange> = match setting.value {
                        SettingValue::Choice { options, .. } => (0..options.len()).map(SettingChange::Choice).collect(),
                        SettingValue::Switch(on) => vec![SettingChange::Switch(!on)],
                        // A count that starts at none, with one: an autostack's functions, whose formulas
                        // and outputs are there only then.
                        SettingValue::Whole { value: 0, least: 0, most } if most > 0 => vec![SettingChange::Whole(1)],
                        _ => Vec::new(),
                    };
                    changes.into_iter().filter_map(move |change| spec.with_setting(setting.name, &change).ok())
                })
                .collect()
        };
        // Each name once. Every pair of choices made, and every name of each looked up, the
        // object-based kit's hundred thousand variants took the test four minutes, nearly all of
        // them choices that offer nothing new (Rory: something wrong with the test suite).
        let names = |spec: &std::sync::Arc<dyn calmsynth_engine::ModuleSpec>| {
            let mut names = std::collections::HashSet::new();
            names.extend(spec.inputs().iter().map(|input| (Part::Input, input.name)));
            names.extend(spec.outputs().iter().map(|output| (Part::Output, output.name)));
            names.extend(spec.settings().iter().map(|setting| (Part::Setting, setting.name)));
            names
        };
        let mut parts = std::collections::HashSet::new();
        for spec in &made {
            parts.extend(names(spec));
        }
        let first = parts.clone();
        for spec in made.iter().flat_map(choices) {
            let own = names(&spec);
            if own.is_subset(&first) {
                continue;
            }
            parts.extend(own);
            for twice in choices(&spec) {
                parts.extend(names(&twice));
            }
        }
        for (which, name) in &parts {
            if about::part(kind.key, *which, name).is_none() {
                missing.push(format!("{} {which:?} {name}", kind.key));
            }
        }
        // Nothing described that the kind does not have, which a renamed port would leave.
        for (which, list) in
            [(Part::Input, described.inputs), (Part::Output, described.outputs), (Part::Setting, described.settings)]
        {
            for (pattern, _) in list {
                let there = parts.iter().any(|(each, name)| *each == which && about::matches(pattern, name));
                assert!(there, "{} describes {which:?} {pattern}, which it does not have", kind.key);
            }
        }
    }
    assert!(missing.is_empty(), "not described:\n{}", missing.join("\n"));
}
