//! The patch module's reading of a few of Surge's factory presets (GPL-3.0, as Surge XT; copied
//! into tests/data), one of each of several revisions, against what Surge XT itself holds after
//! loading them (its state saved after, by `surge-host resave`, the 1.4.0 nightly of 2 November
//! 2026). `surge-host check` does this for every preset Surge carries; these keep the upgrades
//! seen there from coming undone. With SURGE_PATCHES set to a folder, every preset under it must
//! read.

use calmsynth_surge::patch::{LT_FORMULA, LT_STEPSEQ, Patch, RoutingList, Value};

fn read(name: &str) -> Patch {
    let path = format!("{}/tests/data/{name}.fxp", env!("CARGO_MANIFEST_DIR"));
    Patch::read(&std::fs::read(&path).unwrap(), false).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn float(p: &Patch, name: &str) -> f32 {
    match p.param(name).unwrap().value {
        Value::Float(f) => f,
        v => panic!("{name} is {v:?}, not a float"),
    }
}

fn int(p: &Patch, name: &str) -> i32 {
    match p.param(name).unwrap().value {
        Value::Int(i) => i,
        v => panic!("{name} is {v:?}, not an integer"),
    }
}

#[test]
fn revision_4_drum_one() {
    let p = read("Drum One");
    assert_eq!(p.revision, 4);
    // 15 and before: a polyphony limit of 8 is 16; before 10: Character Warm.
    assert_eq!(int(&p, "polylimit"), 16);
    assert_eq!(int(&p, "character"), 0);
    // Before 6: a 12 dB filter's resonance through convert_v11_reso_to_v12_2P.
    assert_eq!(float(&p, "a_filter2_resonance"), 0.178_125_32);
    // A Sine oscillator of 12 and before: the cuts at their ends and off, retriggered; its
    // unison detune, written as an integer of a float's bits, read as the float it is.
    let osc = p.scene(0).osc(0);
    assert_eq!(osc.param("type").value.i(), 1);
    assert_eq!(float(&p, "a_osc1_param3"), -60.0);
    assert_eq!(float(&p, "a_osc1_param4"), 70.0);
    assert!(osc.param("param3").deactivated && osc.param("param4").deactivated);
    assert_eq!(osc.param("retrigger").value.i(), 1);
    assert_eq!(float(&p, "a_osc1_param5"), 0.2);
    // A Conditioner of 16 and before: its side low cut at -60 and off.
    assert_eq!(p.fx(0).kind(), 8);
    assert_eq!(p.fx(0).param(8).value, Value::Float(-60.0));
    assert!(p.fx(0).param(8).deactivated);
    // A Delay of 17 and before: feedback deform 1.
    assert_eq!(p.fx(4).kind(), 1);
    assert_eq!(p.fx(4).param(2).deform_type, 1);
}

#[test]
fn revision_6_messy() {
    let p = read("Messy");
    assert_eq!(p.revision, 6);
    assert_eq!(int(&p, "polylimit"), 16);
    assert!(!p.fx(4).param(1).deactivated, "a Delay of 15 and before has its right time on");
}

#[test]
fn revision_9_busy() {
    let p = read("Busy");
    assert_eq!(p.revision, 9);
    // Before 15, the Great Filter Remap; then BP 12 Driven became its legacy subtype at 26.
    assert_eq!(int(&p, "a_filter2_subtype"), 3);
    // A Sine of 10 and before: feedback and FM mode 0.
    assert_eq!(float(&p, "a_osc1_param1"), 0.0);
    assert_eq!(int(&p, "a_osc1_param2"), 0);
    assert_eq!(p.scenes[0].mono_priority, 0, "the legacy mono priority before 15");
}

#[test]
fn revision_13_snare_tight_carries_a_control_character() {
    // A macro label ends in &#x10;, which XML 1.0 forbids and TinyXML takes.
    let p = read("Snare Tight");
    assert_eq!(p.revision, 13);
    assert_eq!(p.macros[5].label, "Reverb Decay\u{10}");
}

#[test]
fn revision_15_flute() {
    let p = read("Flute 1");
    assert_eq!(p.revision, 15);
    assert_eq!(p.fx(0).param(8).value, Value::Float(-60.0));
    assert!(!p.param("a_volume").unwrap().deactivated);
    assert_eq!(p.tuning_application_mode, 0, "15 and before retune everything");
}

#[test]
fn revision_28_step_sequence() {
    let p = read("Ripping Sequence");
    assert_eq!(p.revision, 28);
    assert_eq!(p.scene(0).lfo(0).param("shape").value.i(), LT_STEPSEQ);
    let s = &p.scenes[0].lfos[0].steps;
    assert_eq!(s.steps[0], 0.666_667);
    assert_eq!(s.steps[6], 0.0);
    assert_eq!(s.steps[13], -0.583_333);
    assert_eq!((s.loop_start, s.loop_end, s.trigmask), (0, 15, 0));
}

#[test]
fn revision_30_formula_and_macros() {
    let p = read("12 A Slew Limiter");
    assert_eq!(p.revision, 30);
    assert_eq!(p.scene(0).lfo(0).param("shape").value.i(), LT_FORMULA);
    let f = &p.scenes[0].lfos[0].formula;
    assert!(f.text.starts_with("-- 12 Example - A Slew Limiter"), "{}", &f.text[..60]);
    assert!(f.text.contains("function process"));
    assert_eq!((p.macros[0].label.as_str(), p.macros[0].value), ("Up Rate", 0.101_831_14));
    assert_eq!(p.macros[1].label, "Down Rate");
    let r: Vec<_> = p.routings.iter().filter(|r| r.source == 17).collect();
    assert!(r.iter().any(|r| r.depth == 3.875_636 && matches!(r.list, RoutingList::Voice(0))));
}

#[test]
fn a_preset_opened_from_a_file() {
    // As a preset, Surge drops the volume before 17 and reads no modwheel.
    let path = format!("{}/tests/data/Drum One.fxp", env!("CARGO_MANIFEST_DIR"));
    let bytes = std::fs::read(path).unwrap();
    let state = Patch::read(&bytes, false).unwrap();
    let preset = Patch::read(&bytes, true).unwrap();
    assert!(state.param("volume").unwrap().streamed);
    assert!(!preset.param("volume").unwrap().streamed);
    assert_eq!(preset.scenes[0].modwheel, 0.0);
}

#[test]
fn every_preset_in_surges_patches_reads() {
    let Ok(dir) = std::env::var("SURGE_PATCHES") else { return };
    let mut stack = vec![std::path::PathBuf::from(dir)];
    let mut n = 0;
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("fxp")) {
                Patch::read(&std::fs::read(&path).unwrap(), true).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                n += 1;
            }
        }
    }
    assert!(n > 0);
}
