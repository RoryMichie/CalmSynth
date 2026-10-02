//! A patch saved in format 1 is brought to format 2 when it is loaded: a gain's "gain" its
//! "amplitude", the drives in dB, an envelope's halfways shares and its stages exponential
//! unless they say.

use calmsynth_engine::Combines;
use calmsynth_patchfile::{FORMAT, from_text, input_now, load, migrated, save};
use serde_json::Value;

/// A patch as format 1 wrote it, with everything format 2 changed.
const FORMAT_1: &str = r#"{
  "calmsynth": 1,
  "name": "Old",
  "voices": 8,
  "modules": [
    { "kind": "output", "name": "output", "voicing": "global", "settings": {}, "rests": {} },
    { "kind": "summed voices", "name": "voice sum", "voicing": "per_voice", "settings": {},
      "rests": { "gain": 0.0 } },
    { "kind": "gain", "name": "level", "voicing": "follow", "settings": {},
      "rests": { "gain": 0.25 } },
    { "kind": "EQ band", "name": "tilt", "voicing": "follow", "settings": {},
      "rests": { "gain": -9.0 } },
    { "kind": "ladder filter", "name": "ladder", "voicing": "follow", "settings": {},
      "rests": { "Q": 2.0, "cutoff": 800.0, "drive": 4.0 } },
    { "kind": "distortion", "name": "clip", "voicing": "follow", "settings": {},
      "rests": { "bias": 0.2, "mix": 1.0 } },
    { "kind": "distortion", "name": "off", "voicing": "follow", "settings": {},
      "rests": { "bias": 0.2, "drive": 0.0, "mix": 1.0 } },
    { "kind": "envelope", "name": "amp", "voicing": "per_voice",
      "settings": { "mode": "gated", "retrigger": "every note" },
      "rests": { "gate": 1.0, "attack": 0.01, "decay": 0.5, "sustain": 0.5, "release": 2.0 } },
    { "kind": "envelope", "name": "bend", "voicing": "per_voice",
      "settings": { "decay shape": "exponential", "mode": "gated", "release shape": "timed",
                    "retrigger": "every note" },
      "rests": { "gate": 1.0, "attack": 0.01, "attack halfway": -20.0, "decay": 0.5,
                 "decay halfway": -6.020599842071533, "sustain": 0.5, "release": 2.0,
                 "release halfway": 3.0 } },
    { "kind": "VA oscillator", "name": "lfo", "voicing": "per_voice",
      "settings": { "key tracking": 0.0 }, "rests": { "frequency": 3.0 } }
  ],
  "connections": [
    { "from": ["level", "audio"], "to": ["ladder", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["ladder", "audio"], "to": ["voice sum", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["voice sum", "audio"], "to": ["output", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["amp", "level"], "to": ["voice sum", "gain"], "delayed": false, "combines": "adds" },
    { "from": ["lfo", "audio"], "to": ["level", "gain"], "delayed": false, "combines": "multiplies" },
    { "from": ["lfo", "audio"], "to": ["tilt", "gain"], "delayed": false, "combines": "adds" },
    { "from": ["lfo", "audio"], "to": ["ladder", "drive"], "delayed": false, "combines": "multiplies" }
  ],
  "tables": []
}"#;

fn rest(patch: &calmsynth_patchfile::SavedPatch, module: &str, name: &str) -> Option<f64> {
    let module = patch.modules.iter().find(|m| m.name == module).unwrap();
    module.rests.get(name).and_then(Value::as_f64)
}

#[test]
fn a_gains_gain_is_its_amplitude_and_no_other_modules() {
    let then = from_text(FORMAT_1).unwrap();
    let now = migrated(&then);
    assert_eq!(now.calmsynth, FORMAT);
    assert_eq!(rest(&now, "voice sum", "amplitude"), Some(0.0));
    assert_eq!(rest(&now, "level", "amplitude"), Some(0.25));
    assert_eq!(rest(&now, "voice sum", "gain"), None);
    assert_eq!(rest(&now, "level", "gain"), None);
    // A band's gain was in dB already, and is its gain still.
    assert_eq!(rest(&now, "tilt", "gain"), Some(-9.0));
    let to: Vec<(&str, &str)> = now
        .connections
        .iter()
        .map(|c| (c.to.0.as_str(), c.to.1.as_str()))
        .collect();
    assert!(to.contains(&("voice sum", "amplitude")));
    assert!(to.contains(&("level", "amplitude")));
    assert!(to.contains(&("tilt", "gain")));
    assert!(!to.contains(&("voice sum", "gain")) && !to.contains(&("level", "gain")));
    // What the host keeps by an input's name finds it by the name it has now.
    assert_eq!(input_now(&then, "level", "gain"), "amplitude");
    assert_eq!(input_now(&then, "tilt", "gain"), "gain");
    assert_eq!(input_now(&then, "ladder", "drive"), "drive");
    assert_eq!(input_now(&now, "level", "gain"), "gain");
}

#[test]
fn a_drive_is_the_db_its_multiplier_was() {
    let now = migrated(&from_text(FORMAT_1).unwrap()).into_owned();
    // Four times is 12.04 dB; a distortion that did not say was made with 2, 6.02 dB; and a
    // drive of nothing is as far down as dB go.
    assert!((rest(&now, "ladder", "drive").unwrap() - 12.0412).abs() < 1e-4);
    assert!((rest(&now, "clip", "drive").unwrap() - 6.0206).abs() < 1e-4);
    assert_eq!(rest(&now, "off", "drive"), Some(-200.0));
    // What multiplied the drive multiplies it still.
    let patch = load(&now).unwrap();
    let ladder = patch
        .modules()
        .find(|(id, _)| patch.name(*id) == Some("ladder"))
        .unwrap()
        .0;
    let into_drive = patch.connections().find(|(_, c)| c.to == ladder.port(3)).unwrap().1;
    assert_eq!(into_drive.combines, Combines::Multiplies);
}

#[test]
fn an_envelopes_halfways_are_shares_and_its_stages_exponential_unless_they_say() {
    let now = migrated(&from_text(FORMAT_1).unwrap()).into_owned();
    let settings = |module: &str| {
        let module = now.modules.iter().find(|m| m.name == module).unwrap();
        ["decay shape", "release shape"].map(|shape| module.settings[shape].as_str().unwrap().to_string())
    };
    // One saved before it could say was exponential, and one that says is as it says.
    assert_eq!(settings("amp"), ["exponential", "exponential"]);
    assert_eq!(settings("bend"), ["exponential", "timed"]);
    // No halfway is made for an envelope that had none: it has a new one's, straight.
    assert_eq!(rest(&now, "amp", "attack halfway"), None);
    // -20 dB is a tenth, the straight line's -6.0206 exactly a half, and above 0 dB was 0 dB.
    assert!((rest(&now, "bend", "attack halfway").unwrap() - 0.1).abs() < 1e-7);
    assert_eq!(rest(&now, "bend", "decay halfway"), Some(0.5));
    assert_eq!(rest(&now, "bend", "release halfway"), Some(1.0));
}

#[test]
fn a_patch_in_format_1_loads_and_is_saved_in_this_format() {
    let then = from_text(FORMAT_1.replace(
        r#"{ "kind": "EQ band", "name": "tilt", "voicing": "follow", "settings": {},
      "rests": { "gain": -9.0 } },"#,
        "",
    )
    .replace(
        r#"{ "from": ["lfo", "audio"], "to": ["tilt", "gain"], "delayed": false, "combines": "adds" },"#,
        "",
    )
    .as_str())
    .unwrap();
    let patch = load(&then).unwrap();
    let saved = save(&patch, then.name.as_deref());
    assert_eq!(saved.calmsynth, FORMAT);
    assert_eq!(rest(&saved, "level", "amplitude"), Some(0.25));
    assert_eq!(rest(&saved, "level", "dB"), Some(0.0));
    // Saved in this format, it is what it says, and no step is taken again.
    let again = migrated(&saved);
    assert_eq!(*again, saved);
    assert_eq!(save(&load(&saved).unwrap(), saved.name.as_deref()), saved);
}
