//! Every kind that is described is described whole: every input, output, and setting of it has
//! words of its own, and nothing is described that the kind does not have.

use calmsynth_engine::about::{self, Part};
use calmsynth_engine::kinds::kinds;

#[test]
#[ignore = "prints every kind's parts, for writing their descriptions"]
fn print_parts() {
    for kind in kinds() {
        let spec = (kind.make)();
        println!("{}", kind.name);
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
    let mut pending = Vec::new();
    for kind in kinds() {
        let Some(described) = about::of(kind.name) else {
            pending.push(kind.name);
            continue;
        };
        assert!(!described.text.is_empty(), "{} has no description", kind.name);
        let spec = (kind.make)();
        let parts = spec
            .inputs()
            .iter()
            .map(|input| (Part::Input, input.name))
            .chain(spec.outputs().iter().map(|output| (Part::Output, output.name)))
            .chain(spec.settings().iter().map(|setting| (Part::Setting, setting.name)))
            .collect::<Vec<_>>();
        for (which, name) in &parts {
            if about::part(kind.name, *which, name).is_none() {
                missing.push(format!("{} {which:?} {name}", kind.name));
            }
        }
        // Nothing described that the kind does not have, which a renamed port would leave.
        for (which, list) in [
            (Part::Input, described.inputs),
            (Part::Output, described.outputs),
            (Part::Setting, described.settings),
        ] {
            for (pattern, _) in list {
                let there = parts
                    .iter()
                    .any(|(each, name)| *each == which && about::matches(pattern, name));
                assert!(there, "{} describes {which:?} {pattern}, which it does not have", kind.name);
            }
        }
    }
    assert!(missing.is_empty(), "not described:\n{}", missing.join("\n"));
    println!("{} kinds not yet described: {}", pending.len(), pending.join(", "));
}
