//! What an autostack says its stack comes to (docs/engine/metamodules.md, section 5.4).

use calmsynth_engine::modules::{Filter, Gain, Oscillator, Stacker};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, ModuleId};

/// waves1 into gain1 into filter1 into gain2 into the master, an autostack of 3 on the two
/// gains.
fn parted() -> (Document, ModuleId, [ModuleId; 3]) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(110.0));
    let a = patch.add(Gain { amplitude: 1.0 });
    let b = patch.add(Filter::low_pass(800.0));
    let c = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(saw.port(0), a.port(Gain::AUDIO)).unwrap();
    patch.connect(a.port(0), b.port(Filter::AUDIO)).unwrap();
    patch.connect(b.port(0), c.port(Gain::AUDIO)).unwrap();
    patch.connect(c.port(0), output.port(0)).unwrap();
    let stack = patch.add(Stacker::default());
    set(&mut patch, stack, "count", SettingChange::Whole(3));
    patch.govern(stack, a).unwrap();
    patch.govern(stack, c).unwrap();
    (patch, stack, [a, b, c])
}

fn set(patch: &mut Document, module: ModuleId, name: &str, change: SettingChange) {
    let changed = patch.module(module).unwrap().with_setting(name, &change).unwrap();
    patch.replace(module, changed).unwrap();
}

fn said(patch: &Document, stack: ModuleId) -> String {
    patch.stack_chain(stack).unwrap()
}

#[test]
fn rows_parted_by_a_module_not_stacked() {
    let (mut patch, stack, _) = parted();
    for mode in 0..2 {
        set(&mut patch, stack, "mode", SettingChange::Choice(mode));
        assert_eq!(said(&patch, stack), "gain1 x3 into filter1 into gain2 x3");
    }
}

#[test]
fn side_by_side_they_are_added_between() {
    let (mut patch, stack, _) = parted();
    set(&mut patch, stack, "mode", SettingChange::Choice(2));
    assert_eq!(said(&patch, stack), "gain1 x3 side by side, added into filter1 into gain2 x3 side by side, added");
}

#[test]
fn joined_they_take_turns_or_go_side_by_side_together() {
    let (mut patch, stack, [_, b, _]) = parted();
    patch.govern(stack, b).unwrap();
    assert_eq!(said(&patch, stack), "gain1 x3 into filter1 x3 into gain2 x3");
    set(&mut patch, stack, "mode", SettingChange::Choice(1));
    assert_eq!(said(&patch, stack), "(gain1, filter1, gain2) x3");
    set(&mut patch, stack, "mode", SettingChange::Choice(3));
    assert_eq!(said(&patch, stack), "(gain1, filter1, gain2) x3 side by side, averaged");
}

#[test]
fn chains_that_part_are_said_where_they_part() {
    let (mut patch, stack, [a, _, _]) = parted();
    let other = patch.add(Gain { amplitude: 1.0 });
    patch.connect(a.port(0), other.port(Gain::AUDIO)).unwrap();
    patch.govern(stack, other).unwrap();
    let said = said(&patch, stack);
    assert!(said.starts_with("gain1 x3 "), "{said}");
    assert!(said.contains("gain3 x3") && said.contains("; "), "{said}");
}

#[test]
fn what_is_not_stacked_is_said() {
    let (mut patch, stack, [a, _, c]) = parted();
    patch.set_bypassed(a, true).unwrap();
    assert_eq!(said(&patch, stack), "gain2 x3; gain1 bypassed");
    patch.set_bypassed(c, true).unwrap();
    set(&mut patch, stack, "count", SettingChange::Whole(1));
    assert_eq!(said(&patch, stack), "nothing stacked");
    assert_eq!(patch.stack_chain(a), None);
}
