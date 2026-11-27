//! A patch saved in format 1 is brought to format 2 when it is loaded: a gain's "gain" its
//! "amplitude", the drives in dB, an envelope's halfways shares and its stages exponential
//! unless they say. One saved in format 2 is brought to format 3: the names the synthesizer
//! made lose the space before their numbers, a wavetable oscillator's is "WT" and a Korg 35's
//! "korg".

use calmsynth_engine::Combines;
use calmsynth_patchfile::{FORMAT, from_text, input_now, load, migrated, module_now, save};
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
    let to: Vec<(&str, &str)> = now.connections.iter().map(|c| (c.to.0.as_str(), c.to.1.as_str())).collect();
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
    let ladder = patch.modules().find(|(id, _)| patch.name(*id) == Some("ladder")).unwrap().0;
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
    let then = from_text(
        FORMAT_1
            .replace(
                r#"{ "kind": "EQ band", "name": "tilt", "voicing": "follow", "settings": {},
      "rests": { "gain": -9.0 } },"#,
                "",
            )
            .replace(
                r#"{ "from": ["lfo", "audio"], "to": ["tilt", "gain"], "delayed": false, "combines": "adds" },"#,
                "",
            )
            .as_str(),
    )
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

/// A patch as format 2 wrote it, with names the synthesizer made and names the player gave.
const FORMAT_2: &str = r#"{
  "calmsynth": 2,
  "name": "Named",
  "voices": 8,
  "modules": [
    { "kind": "output", "name": "output", "voicing": "global", "settings": {}, "rests": {} },
    { "kind": "summed voices", "name": "voice sum", "voicing": "per_voice", "settings": {},
      "rests": {} },
    { "kind": "VA oscillator", "name": "VA 1", "voicing": "per_voice", "settings": {}, "rests": {} },
    { "kind": "VA oscillator", "name": "osc 2", "voicing": "per_voice", "settings": {}, "rests": {} },
    { "kind": "VA oscillator", "name": "free VA 1", "voicing": "per_voice",
      "settings": { "key tracking": 0.0 }, "rests": { "frequency": 3.0 } },
    { "kind": "VA oscillator", "name": "sub 2", "voicing": "per_voice", "settings": {}, "rests": {} },
    { "kind": "wavetable oscillator", "name": "wavetable 1", "voicing": "per_voice",
      "settings": {}, "rests": {} },
    { "kind": "Korg 35", "name": "K35 1", "voicing": "follow", "settings": {}, "rests": {} },
    { "kind": "ladder filter", "name": "VA 3", "voicing": "follow", "settings": {}, "rests": {} },
    { "kind": "gain", "name": "gain 12", "voicing": "follow", "settings": {}, "rests": {} },
    { "kind": "modulation", "name": "mod 1", "voicing": "follow", "settings": {},
      "rests": { "minimum": 0.0, "maximum": 2.0 } }
  ],
  "connections": [
    { "from": ["VA 1", "audio"], "to": ["K35 1", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["osc 2", "audio"], "to": ["K35 1", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["sub 2", "audio"], "to": ["K35 1", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["wavetable 1", "audio"], "to": ["VA 3", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["K35 1", "audio"], "to": ["gain 12", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["VA 3", "audio"], "to": ["gain 12", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["gain 12", "audio"], "to": ["voice sum", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["voice sum", "audio"], "to": ["output", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["free VA 1", "audio"], "to": ["mod 1", "signal"], "delayed": false, "combines": "adds" },
    { "from": ["mod 1", "modulation"], "to": ["VA 1", "pitch"], "delayed": false, "combines": "adds" }
  ],
  "tables": []
}"#;

/// The modules' names, but for the note the step to format 7 makes for a patch of 8 voices with
/// none, and the MIDI notes the step to format 8 gives every patch, which are beside the point of
/// the tests that ask.
fn names(patch: &calmsynth_patchfile::SavedPatch) -> Vec<&str> {
    patch.modules.iter().filter(|m| m.kind != "note" && m.kind != "MIDI notes").map(|m| m.name.as_str()).collect()
}

#[test]
fn a_name_the_synthesizer_made_loses_its_space_and_one_the_player_gave_is_left() {
    let then = from_text(FORMAT_2).unwrap();
    let now = migrated(&then);
    assert_eq!(now.calmsynth, FORMAT);
    // A wavetable oscillator's is "WT" and a Korg 35's "korg"; "osc" is what a VA oscillator
    // was first named by; and "sub 2" and a ladder filter called "VA 3" are the player's.
    assert_eq!(
        names(&now),
        ["master", "voice sum", "VA1", "VA2", "free VA1", "sub 2", "WT1", "korg1", "VA 3", "gain12", "mod1"]
    );
    // The connections follow their modules, and the patch loads.
    let ends: Vec<(&str, &str)> = now.connections.iter().map(|c| (c.from.0.as_str(), c.to.0.as_str())).collect();
    assert!(ends.contains(&("VA1", "korg1")) && ends.contains(&("VA2", "korg1")));
    assert!(ends.contains(&("WT1", "VA 3")) && ends.contains(&("korg1", "gain12")));
    assert!(ends.contains(&("free VA1", "mod1")) && ends.contains(&("mod1", "VA1")));
    let patch = load(&then).unwrap();
    assert_eq!(patch.connections().count(), then.connections.len());
    // What the host keeps by a module's name finds it by the name it has now.
    assert_eq!(module_now(&then, "wavetable 1"), "WT1");
    assert_eq!(module_now(&then, "osc 2"), "VA2");
    assert_eq!(module_now(&then, "sub 2"), "sub 2");
    assert_eq!(module_now(&now, "VA 3"), "VA 3");
    // Saved in this format, no step is taken again.
    let saved = save(&patch, then.name.as_deref());
    assert_eq!(names(&saved), names(&now));
    assert_eq!(*migrated(&saved), saved);
}

#[test]
fn a_name_that_is_taken_gives_way_to_the_first_number_free() {
    // The player called a module "VA1", and two were made "VA 1" and "osc 1": the first of them
    // would be "VA1" and the second too, so each takes the first number nothing has, after
    // those that take the names they would have.
    let then = from_text(
        FORMAT_2
            .replace(r#""name": "sub 2""#, r#""name": "VA1""#)
            .replace(r#""sub 2""#, r#""VA1""#)
            .replace(r#""name": "wavetable 1""#, r#""name": "osc 1""#)
            .replace(r#""kind": "wavetable oscillator""#, r#""kind": "VA oscillator""#)
            .replace(r#""wavetable 1""#, r#""osc 1""#)
            .as_str(),
    )
    .unwrap();
    let now = migrated(&then);
    assert_eq!(
        names(&now),
        ["master", "voice sum", "VA3", "VA2", "free VA1", "VA1", "VA4", "korg1", "VA 3", "gain12", "mod1"]
    );
    assert_eq!(module_now(&then, "VA 1"), "VA3");
    assert_eq!(module_now(&then, "osc 1"), "VA4");
    assert_eq!(module_now(&then, "VA1"), "VA1");
    load(&then).unwrap();
}

#[test]
fn a_patch_in_format_1_is_taken_through_every_step() {
    let then = from_text(
        FORMAT_1.replace(r#""name": "level""#, r#""name": "gain 1""#).replace(r#""level""#, r#""gain 1""#).as_str(),
    )
    .unwrap();
    let now = migrated(&then);
    assert_eq!(rest(&now, "gain1", "amplitude"), Some(0.25));
    assert!(now.connections.iter().any(|c| c.to == ("gain1".to_string(), "amplitude".to_string())));
    // A slot's input is looked for by its module's name as it was, and its module then.
    assert_eq!(input_now(&then, "gain 1", "gain"), "amplitude");
    assert_eq!(module_now(&then, "gain 1"), "gain1");
}

#[test]
fn the_output_is_called_master_unless_another_module_is() {
    // Format 4's patch, the voice sum into the output.
    let patch = |master: &str| {
        from_text(&format!(
            r#"{{
  "calmsynth": 4,
  "voices": 8,
  "modules": [
    {{ "kind": "output", "name": "output", "voicing": "global", "settings": {{}}, "rests": {{}} }},
    {{ "kind": "summed voices", "name": "voice sum", "voicing": "per_voice", "settings": {{}}, "rests": {{}} }},
    {{ "kind": "gain", "name": "{master}", "voicing": "follow", "settings": {{}}, "rests": {{}} }}
  ],
  "connections": [
    {{ "from": ["voice sum", "audio"], "to": ["output", "audio"], "delayed": false, "combines": "adds" }}
  ],
  "tables": []
}}"#
        ))
        .unwrap()
    };
    let then = patch("gain1");
    let now = migrated(&then);
    assert_eq!(names(&now), ["master", "voice sum", "gain1"]);
    assert_eq!(now.connections[0].to.0, "master");
    assert_eq!(module_now(&then, "output"), "master");
    load(&then).unwrap();
    // A gain the player called "master" keeps the name, and the output keeps its own.
    let then = patch("master");
    let now = migrated(&then);
    assert_eq!(names(&now), ["output", "voice sum", "master"]);
    assert_eq!(module_now(&then, "output"), "output");
    load(&then).unwrap();
}

#[test]
fn a_detune_or_blend_law_named_for_vital_or_serum_takes_the_name_of_what_it_does() {
    // Format 5's patch: a wavetable oscillator at each law, as the import wrote them.
    let laws = ["Vital's", "Serum's super", "Serum's exp", "Serum's inv", "Serum's random"];
    let modules: Vec<String> = laws
        .iter()
        .enumerate()
        .map(|(i, law)| {
            let blend = if i % 2 == 0 { "Vital's" } else { "Serum's" };
            format!(r#"{{ "kind": "wavetable oscillator", "name": "WT{}", "voicing": "per_voice", "settings": {{ "detune law": "{law}", "blend law": "{blend}" }}, "rests": {{}} }}"#, i + 1)
        })
        .collect();
    let then = from_text(&format!(
        r#"{{ "calmsynth": 5, "voices": 8, "modules": [
    {{ "kind": "output", "name": "master", "voicing": "global", "settings": {{}}, "rests": {{}} }},
    {}
  ], "connections": [], "tables": [] }}"#,
        modules.join(",\n    ")
    ))
    .unwrap();
    let now = migrated(&then);
    let wavetables = || now.modules.iter().filter(|m| m.kind == "wavetable");
    let named: Vec<&str> = wavetables().map(|m| m.settings["detune law"].as_str().unwrap()).collect();
    assert_eq!(named, ["by the detune curve", "super", "towards the middle", "towards the edges", "scattered"]);
    let blends: Vec<&str> = wavetables().map(|m| m.settings["blend law"].as_str().unwrap()).collect();
    assert_eq!(blends, ["even", "rising", "even", "rising", "even"]);
    let loaded = load(&then).unwrap();
    let saved = save(&loaded, None);
    let laws: Vec<&str> = saved
        .modules
        .iter()
        .filter(|m| m.kind == "wavetable")
        .map(|m| m.settings["detune law"].as_str().unwrap())
        .collect();
    assert_eq!(laws, named);
}

/// A patch as format 6 kept how its notes became voices, on the patch, with and without a note.
fn format_6(note: bool, voicing: &str) -> String {
    let note = if note {
        r#"{ "kind": "note", "name": "note", "voicing": "per_voice", "settings": { "bend range": 12.0 }, "rests": {} },"#
    } else {
        ""
    };
    format!(
        r#"{{ "calmsynth": 6, {voicing} "modules": [
    {{ "kind": "output", "name": "master", "voicing": "global", "settings": {{}}, "rests": {{}} }},
    {note}
    {{ "kind": "summed voices", "name": "voice sum", "voicing": "per_voice", "settings": {{}}, "rests": {{}} }}
  ], "connections": [], "tables": [] }}"#
    )
}

#[test]
fn how_the_notes_became_voices_moves_onto_the_note_module() {
    // Mono with glide by rate, held back 12.5 ms, fading in 4 ms, with smart glide's window and
    // two spares: every part of it onto the note, which keeps its own bend range.
    let voicing = r#""voices": 6, "mono": "glide", "glide": { "by": "rate", "time": 0.2, "rate": 30.0,
        "halfway": 0.25, "always": true }, "held": 3, "release_hold": 0.0125, "old_notes": "ring out",
        "spares": 2, "fade_time": 0.004, "poly_glide": { "mode": "nearest", "window": 0.04 },"#;
    let then = from_text(&format_6(true, voicing)).unwrap();
    let loaded = load(&then).unwrap();
    assert_eq!(loaded.polyphony(), calmsynth_engine::polyphony::Polyphony::MonoGlide);
    let glide = loaded.glide();
    assert_eq!(
        (glide.by, glide.time, glide.rate, glide.halfway, glide.always),
        (calmsynth_engine::polyphony::GlideBy::Rate, 0.2, 30.0, 0.25, true)
    );
    assert_eq!(loaded.held(), Some(3));
    assert!((loaded.release_hold() - 0.0125).abs() < 1e-15);
    assert_eq!(loaded.old_notes_chosen(), Some(calmsynth_engine::polyphony::OldNotes::RingOut));
    assert_eq!(loaded.spares(), 2);
    assert!((loaded.fade_time() - 0.004).abs() < 1e-15);
    let smart = loaded.poly_glide();
    assert_eq!(smart.mode, calmsynth_engine::polyphony::SmartGlide::Nearest);
    assert!((smart.window - 0.04).abs() < 1e-15);
    assert_eq!(loaded.bend_range(), 12.0);
    let notes: Vec<_> = loaded.modules().filter(|(_, spec)| spec.name() == "note").collect();
    assert_eq!(notes.len(), 1);
    // Saved again, it is on the note and nowhere else, and loads the same.
    let saved = save(&loaded, None);
    let text = serde_json::to_string(&saved).unwrap();
    assert!(!text.contains("\"release_hold\"") && !text.contains("\"voices\""), "{text}");
    let note = saved.modules.iter().find(|m| m.kind == "note").unwrap();
    assert_eq!(note.settings["polyphony"], Value::from("mono with glide"));
    assert_eq!(note.settings["release hold"], Value::from(12.5));
    let again = load(&from_text(&text).unwrap()).unwrap();
    assert_eq!(save(&again, None), saved);
}

#[test]
fn a_patch_with_no_note_is_given_one_only_where_it_said_anything() {
    // A patch of the usual 16 voices and nothing else said is left with no note; one of 8 is
    // given a note holding them.
    let usual = migrated(&from_text(&format_6(false, r#""voices": 16,"#)).unwrap()).into_owned();
    assert!(usual.modules.iter().all(|m| m.kind != "note"));
    let eight = from_text(&format_6(false, r#""voices": 8,"#)).unwrap();
    let now = migrated(&eight);
    let note = now.modules.iter().find(|m| m.kind == "note").unwrap();
    assert_eq!(note.settings["polyphony"], Value::from("8 voices"));
    assert_eq!(load(&eight).unwrap().voices(), 8);
}

#[test]
fn every_patch_comes_to_have_midi_notes() {
    let then = from_text(&format_6(true, r#""voices": 16,"#)).unwrap();
    let now = migrated(&then);
    assert_eq!(now.modules.iter().filter(|m| m.kind == "MIDI notes").count(), 1);
    let loaded = load(&then).unwrap();
    assert!(loaded.modules().any(|(_, spec)| spec.name() == "MIDI notes"));
}

/// A patch as format 10 wrote it: Airwindows' Distortion from the library, its parameters at the
/// plugin's knobs, a modulation adding to its input, and another to that one's maximum.
const FORMAT_10: &str = r#"{
  "calmsynth": 10,
  "name": "Knobs",
  "modules": [
    { "kind": "output", "name": "master", "voicing": "global", "settings": {}, "rests": {} },
    { "kind": "MIDI notes", "name": "MIDI notes", "voicing": "per_input_note", "settings": {}, "rests": {} },
    { "kind": "Distortion (Airwindows)", "name": "dist", "voicing": "global", "settings": {},
      "rests": { "input": 0.75, "mode": 0.3, "output": 0.5, "dry/wet": 0.8 } },
    { "kind": "basic waves", "name": "lfo", "voicing": "global", "settings": {}, "rests": {} },
    { "kind": "modulation", "name": "mod1", "voicing": "follow",
      "settings": { "lowest": 0.0, "highest": 1.0 }, "rests": { "minimum": 0.0, "maximum": 0.25 } },
    { "kind": "modulation", "name": "mod2", "voicing": "follow",
      "settings": { "lowest": 0.0, "highest": 1.0 }, "rests": { "minimum": 0.0, "maximum": 0.1 } }
  ],
  "connections": [
    { "from": ["dist", "audio"], "to": ["master", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["lfo", "audio"], "to": ["mod1", "signal"], "delayed": false, "combines": "adds" },
    { "from": ["mod1", "modulation"], "to": ["dist", "input"], "delayed": false, "combines": "adds" },
    { "from": ["lfo", "audio"], "to": ["mod2", "signal"], "delayed": false, "combines": "adds" },
    { "from": ["mod2", "modulation"], "to": ["mod1", "maximum"], "delayed": false, "combines": "adds" }
  ],
  "tables": []
}"#;

/// Rory, 10 November 2026: the library's parameters are in what the plugin shows, so a patch
/// from before has its knobs turned into it. Distortion's input at a knob of 0.75 is 6 dB, its
/// mode at 0.3 Drive, the second option; its dry/wet, shown as its knob, is left. The modulation
/// that took the input from 0.75 to 1 takes it from 6 dB to 12, 0 to 6 dB from the rest; and what
/// moved that modulation's maximum by 0.1 of the knob moves it by 2.4 dB, 24 dB to the knob's 1.
#[test]
fn a_library_effects_knobs_become_what_the_plugin_shows() {
    let saved = from_text(FORMAT_10).unwrap();
    let now = migrated(&saved);
    assert_eq!(now.calmsynth, FORMAT);
    let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-4;
    assert!(near(rest(&now, "dist", "input"), 6.0));
    assert!(near(rest(&now, "dist", "output"), 0.0));
    assert_eq!(rest(&now, "dist", "mode"), Some(1.0));
    assert!(near(rest(&now, "dist", "dry/wet"), 0.8));
    assert!(near(rest(&now, "mod1", "minimum"), 0.0));
    assert!(near(rest(&now, "mod1", "maximum"), 6.0));
    assert!(near(rest(&now, "mod2", "maximum"), 2.4));
    let document = load(&saved).unwrap();
    let dist = document.modules().find(|(id, _)| document.name(*id) == Some("dist")).unwrap().0;
    let mode = document.module(dist).unwrap().inputs().iter().position(|input| input.name == "mode").unwrap();
    assert_eq!(document.rest(dist.port(mode)), Some(1.0));
}

/// A patch saved before format 12 played sound that was already one signal past the summed
/// voices, untouched by their amplitude; loaded, it says so, a connection from that sound to what
/// the sum fed in place of the one into the sum, and it is saved in this format and not changed
/// again. Saved in this format, the connection into the sum is kept.
#[test]
fn a_patch_before_format_12_keeps_its_one_signals_past_the_sum() {
    use calmsynth_engine::modules::{Oscillator, SummedVoices};
    use calmsynth_engine::{Document, Voicing};
    let mut patch = Document::new();
    let drone = patch.add(Oscillator::hertz(220.0));
    patch.set_voicing(drone, Voicing::Global).unwrap();
    let voiced = patch.add(Oscillator::ratio(1.0));
    let sum = patch.add(SummedVoices { amplitude: 0.25 });
    let output = patch.output();
    patch.connect(drone.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(voiced.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    let name = |document: &Document, id| document.name(id).unwrap().to_string();
    let (drone, voiced, sum, output) =
        (name(&patch, drone), name(&patch, voiced), name(&patch, sum), name(&patch, output));
    let joins = |saved: &calmsynth_patchfile::SavedPatch, from: &str, to: &str| {
        saved.connections.iter().any(|c| c.from.0 == from && c.to.0 == to)
    };
    // In this format, as it was made.
    let now = save(&patch, None);
    let again = save(&load(&now).unwrap(), None);
    assert!(joins(&again, &drone, &sum) && !joins(&again, &drone, &output));
    // As a file of format 11 had it.
    let mut then = now.clone();
    then.calmsynth = 11;
    let loaded = save(&load(&then).unwrap(), None);
    assert_eq!(loaded.calmsynth, FORMAT);
    assert!(joins(&loaded, &drone, &output) && !joins(&loaded, &drone, &sum), "{:?}", loaded.connections);
    assert!(joins(&loaded, &voiced, &sum) && joins(&loaded, &sum, &output));
    let once_more = save(&load(&loaded).unwrap(), None);
    assert_eq!(once_more.connections.len(), loaded.connections.len());
}

/// A patch as format 12 wrote it: a compressor, a multiband compressor's band, a lag, and an
/// envelope, with a modulation adding to the compressor's attack, another adding to that one's
/// maximum, and one multiplying its release.
const FORMAT_12: &str = r#"{
  "calmsynth": 12,
  "name": "Times",
  "modules": [
    { "kind": "output", "name": "master", "voicing": "global", "settings": {}, "rests": {} },
    { "kind": "MIDI notes", "name": "MIDI notes", "voicing": "per_input_note", "settings": {}, "rests": {} },
    { "kind": "compressor", "name": "comp1", "voicing": "global", "settings": {},
      "rests": { "attack": 0.02, "release": 0.25, "threshold": -18.0 } },
    { "kind": "multiband compressor", "name": "multi", "voicing": "global", "settings": {},
      "rests": { "band 2 attack": 0.028, "band 2 release": 0.33, "time": 1.0 } },
    { "kind": "lag", "name": "lag1", "voicing": "follow", "settings": {},
      "rests": { "attack": 0.05, "release": 0.5, "glide": 0.1 } },
    { "kind": "envelope", "name": "env1", "voicing": "per_voice", "settings": {},
      "rests": { "attack": 0.01, "decay": 0.3, "release": 0.4 } },
    { "kind": "basic waves", "name": "lfo", "voicing": "global", "settings": {}, "rests": {} },
    { "kind": "modulation", "name": "mod1", "voicing": "follow",
      "settings": { "lowest": 0.0, "highest": 1.0 }, "rests": { "minimum": 0.0, "maximum": 0.1 } },
    { "kind": "modulation", "name": "mod2", "voicing": "follow",
      "settings": { "lowest": 0.0, "highest": 1.0 }, "rests": { "minimum": 0.0, "maximum": 0.05 } },
    { "kind": "modulation", "name": "mod3", "voicing": "follow",
      "settings": { "lowest": 0.0, "highest": 1.0 }, "rests": { "minimum": 0.5, "maximum": 2.0 } }
  ],
  "connections": [
    { "from": ["comp1", "audio"], "to": ["master", "audio"], "delayed": false, "combines": "adds" },
    { "from": ["lfo", "audio"], "to": ["mod1", "signal"], "delayed": false, "combines": "adds" },
    { "from": ["mod1", "modulation"], "to": ["comp1", "attack"], "delayed": false, "combines": "adds" },
    { "from": ["lfo", "audio"], "to": ["mod2", "signal"], "delayed": false, "combines": "adds" },
    { "from": ["mod2", "modulation"], "to": ["mod1", "maximum"], "delayed": false, "combines": "adds" },
    { "from": ["lfo", "audio"], "to": ["mod3", "signal"], "delayed": false, "combines": "adds" },
    { "from": ["mod3", "modulation"], "to": ["comp1", "release"], "delayed": false, "combines": "multiplies" }
  ],
  "tables": []
}"#;

/// Rory, 28 November 2026: an attack, a release, and a smoothing are time constants, as most
/// compressors show, where they were times to go 60 dB of the way, ln 1000 times as long. A
/// patch from before has each divided by that, so it plays the curve it did: the compressor's
/// 20 and 250 ms are 2.9 and 36.2. What added up to 100 ms to the attack adds up to 14.5, and
/// what moved that by 50 ms moves it by 7.2; what multiplied the release still multiplies it by
/// as much. The lag's glide, the time to arrive, and the envelope's stages are left. Saved, it
/// is in this format and not divided again.
#[test]
fn a_time_to_go_60_db_of_the_way_becomes_its_time_constant() {
    let saved = from_text(FORMAT_12).unwrap();
    let now = migrated(&saved);
    assert_eq!(now.calmsynth, FORMAT);
    let k = 1000f64.ln();
    let near = |a: Option<f64>, b: f64| (a.unwrap() - b).abs() < 1e-6 * b.abs().max(1.0);
    assert!(near(rest(&now, "comp1", "attack"), 0.02 / k) && near(rest(&now, "comp1", "release"), 0.25 / k));
    assert!(near(rest(&now, "comp1", "threshold"), -18.0));
    assert!(near(rest(&now, "multi", "band 2 attack"), 0.028 / k));
    assert!(near(rest(&now, "multi", "band 2 release"), 0.33 / k));
    assert!(near(rest(&now, "multi", "time"), 1.0));
    assert!(near(rest(&now, "lag1", "attack"), 0.05 / k) && near(rest(&now, "lag1", "release"), 0.5 / k));
    assert!(near(rest(&now, "lag1", "glide"), 0.1));
    for (stage, seconds) in [("attack", 0.01), ("decay", 0.3), ("release", 0.4)] {
        assert!(near(rest(&now, "env1", stage), seconds), "the envelope's {stage}");
    }
    assert!(near(rest(&now, "mod1", "minimum"), 0.0) && near(rest(&now, "mod1", "maximum"), 0.1 / k));
    assert!(near(rest(&now, "mod2", "maximum"), 0.05 / k));
    assert!(near(rest(&now, "mod3", "minimum"), 0.5) && near(rest(&now, "mod3", "maximum"), 2.0));
    let again = save(&load(&saved).unwrap(), None);
    assert_eq!(again.calmsynth, FORMAT);
    assert!(near(rest(&again, "comp1", "attack"), 0.02 / k));
    let once_more = save(&load(&again).unwrap(), None);
    assert!(near(rest(&once_more, "comp1", "attack"), 0.02 / k));
}
