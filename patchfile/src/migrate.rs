//! Bringing a patch saved in an earlier format to this one, as a database is migrated (Rory, 2
//! October 2026): a step for each format, taking the file as the format before wrote it to what
//! the next reads, run in order when a patch is loaded. A step works on the file as it was
//! saved, before anything is made of it, so that the loader reads one format only; and a change
//! to what a saved number means is a new format and a step here, not a case in the loader.
//!
//! One step is not here: to format 12, of 27 November 2026, when sound that is already one
//! signal came to go through the summed voices' amplitude and dB. A patch saved before played
//! such sound past the sum, and is made to say so: each such connection becomes one to each
//! thing the sum fed. Which connections those are comes of how the modules settle, per voice or
//! not, by what feeds them, which is the document's to say and not the file's; so the loader
//! takes that step on the document it has made (`load_finding`,
//! `calmsynth_engine::Document::keep_past_the_sums`).

use std::borrow::Cow;

use serde_json::Value;

use crate::{FORMAT, SavedCombines, SavedPatch};

/// The patch as this format has it: itself where it was saved in this format or a later one,
/// and otherwise taken through every step since its own.
pub fn migrated(saved: &SavedPatch) -> Cow<'_, SavedPatch> {
    if saved.calmsynth >= FORMAT {
        return Cow::Borrowed(saved);
    }
    let mut patch = saved.clone();
    if patch.calmsynth < 2 {
        to_format_2(&mut patch);
    }
    if patch.calmsynth < 3 {
        to_format_3(&mut patch);
    }
    if patch.calmsynth < 4 {
        to_format_4(&mut patch);
    }
    if patch.calmsynth < 5 {
        to_format_5(&mut patch);
    }
    if patch.calmsynth < 6 {
        to_format_6(&mut patch);
    }
    if patch.calmsynth < 7 {
        to_format_7(&mut patch);
    }
    if patch.calmsynth < 8 {
        to_format_8(&mut patch);
    }
    if patch.calmsynth < 9 {
        to_format_9(&mut patch);
    }
    if patch.calmsynth < 10 {
        to_format_10(&mut patch);
    }
    if patch.calmsynth < 11 {
        to_format_11(&mut patch);
    }
    if patch.calmsynth < 13 {
        to_format_13(&mut patch);
    }
    if patch.calmsynth < 14 {
        to_format_14(&mut patch);
    }
    if patch.calmsynth < 15 {
        to_format_15(&mut patch);
    }
    patch.calmsynth = FORMAT;
    Cow::Owned(patch)
}

/// What an input of a module of the patch is called in this format, for what is kept beside a
/// patch by its inputs' names, as the host's slots are: the name itself where no step has
/// renamed it.
pub fn input_now<'a>(saved: &SavedPatch, module: &str, input: &'a str) -> &'a str {
    let amplitude = saved.calmsynth < 2
        && input == "gain"
        && saved.modules.iter().any(|m| m.name == module && has_amplitude(&m.kind));
    if amplitude { "amplitude" } else { input }
}

/// What a module of the patch is called in this format, for what is kept beside a patch by its
/// modules' names, as the host's slots are: the name itself where no step has renamed it.
pub fn module_now(saved: &SavedPatch, module: &str) -> String {
    let mut name = module.to_string();
    if saved.calmsynth < 3 {
        if let Some((_, now)) = renames_to_format_3(saved).into_iter().find(|(was, _)| was == module) {
            name = now;
        }
    }
    if saved.calmsynth < 5 && master_free(saved) && name == "output" {
        name = "master".into();
    }
    name
}

/// How many time constants a time to go 60 dB of the way is: ln 1000. Before format 13 an
/// attack of t seconds left 10^(-3 / (t rate)) of the way each sample, and since, e^(-1 / (t
/// rate)); the two are one curve where the new t is the old over this.
const T60_IN_TIME_CONSTANTS: f64 = 6.907_755_278_982_137;

/// Whether an input of a kind, by the kind's shortname as format 12 had it, was a time to go
/// 60 dB of the way that format 13 makes a time constant: the attack and release of the
/// compressors, the followers, the vocoder, the buffer glitch, and the lag, and the auto
/// morph's smoothing. A multiband compressor's are each band's, "band 2 attack", and the shared
/// ones it had once, which the loader gives to every band. The lag's glide is left, the time to
/// arrive; so are an envelope's stages and every decay of what rings, which are times to fall
/// 60 dB still (docs/principles.md, section 1).
fn was_60_db_of_the_way(kind: &str, input: &str) -> bool {
    let kind = calmsynth_engine::kinds::renamed(crate::old_kind(kind)).unwrap_or(kind);
    match kind {
        "compressor"
        | "spectral compressor"
        | "envelope follower"
        | "sample interleaver"
        | "vocoder"
        | "buffer glitch"
        | "compressor (additive)"
        | "lag" => matches!(input, "attack" | "release"),
        "multiband compressor" => {
            matches!(input, "attack" | "release") || input.ends_with(" attack") || input.ends_with(" release")
        }
        "auto morph" => input == "smoothing",
        _ => false,
    }
}

/// From format 12 to format 13, the change of 28 November 2026 (Rory: "I've been bitten one too
/// many times by the weird compressor attack/release values we have, and am now going to punish
/// them by standardizing them"): an attack, a release, and a smoothing are time constants, the
/// seconds to go 63 percent of the way, as most compressors show, where they were the seconds
/// to go 60 dB of it, ln 1000 = 6.908 times as long ([`was_60_db_of_the_way`]). Each such rest is
/// divided by that, and plays the curve it did. A modulation into one that adds has its minimum
/// and maximum divided likewise, and what adds to those in turn; one that multiplies is left,
/// as it scales the new rest as it scaled the old. An input the file does not say rests where a
/// new one does, which is where it did, rounded.
fn to_format_13(patch: &mut SavedPatch) {
    let by = (1.0 / T60_IN_TIME_CONSTANTS) as f32;
    let mut kinds = Vec::new();
    for module in &mut patch.modules {
        for (input, rest) in module.rests.iter_mut() {
            if !was_60_db_of_the_way(&module.kind, input) {
                continue;
            }
            if let Some(seconds) = rest.as_f64() {
                *rest = Value::from((seconds / T60_IN_TIME_CONSTANTS) as f32);
            }
        }
        kinds.push((module.name.clone(), module.kind.clone()));
    }
    let modulations: Vec<String> = patch
        .connections
        .iter()
        .filter(|c| c.combines == SavedCombines::Adds && c.from.1 == "modulation")
        .filter(|c| kinds.iter().any(|(name, kind)| *name == c.to.0 && was_60_db_of_the_way(kind, &c.to.1)))
        .filter(|c| patch.modules.iter().any(|m| m.name == c.from.0 && m.kind == "modulation"))
        .map(|c| c.from.0.clone())
        .collect();
    let mut done: Vec<&String> = Vec::new();
    for modulation in &modulations {
        // One modulation into two such inputs is scaled once.
        if done.contains(&modulation) {
            continue;
        }
        done.push(modulation);
        let Some(ends) = ends_of(patch, modulation) else { continue };
        set_ends(patch, modulation, ends.map(|end| end * by));
        scale_what_moves(patch, modulation, by, 0);
    }
}

/// From format 10 to format 11, the change of 10 November 2026: an Airwindows effect of the
/// library hears each parameter in what the plugin shows for it, a choice by its option's number,
/// a number in its unit, where it heard the plugin's knob from 0 to 1
/// (calmsynth_engine::modules::airwindows::library::Scale). A parameter shown as its knob is
/// left. Each other's rest becomes what the plugin showed at it, the knob a new one has where the
/// file does not say; and each modulation into it, adding, has its minimum and maximum made what
/// they moved the knob to, from where it rested, so that each end sounds as it did, the way
/// between in straight lines in the new units; multiplying, the share of what the rest shows they
/// moved it to. What modulates such a modulation's minimum or maximum, adding, is scaled by the
/// new ends' reach over the old's, and so on down. A plain connection into one, from sound, is
/// left: it adds to the unit now as it added to the knob.
fn to_format_11(patch: &mut SavedPatch) {
    use calmsynth_engine::modules::airwindows::library::scale;
    let mut converted = Vec::new();
    for module in &mut patch.modules {
        for (input, rest) in module.rests.iter_mut() {
            let Some((scale, default)) = scale(&module.kind, input) else { continue };
            if *scale == calmsynth_engine::modules::airwindows::library::Scale::Plain {
                continue;
            }
            let knob = rest.as_f64().map_or(default, |value| value as f32);
            *rest = Value::from(scale.shown(knob));
            converted.push((module.name.clone(), input.clone(), scale, knob));
        }
    }
    for (module, input, scale, knob) in converted {
        let shown = |knob: f32| scale.shown(knob);
        let modulations: Vec<(String, SavedCombines)> = patch
            .connections
            .iter()
            .filter(|c| c.to.0 == module && c.to.1 == input && c.from.1 == "modulation")
            .filter(|c| patch.modules.iter().any(|m| m.name == c.from.0 && m.kind == "modulation"))
            .map(|c| (c.from.0.clone(), c.combines))
            .collect();
        for (modulation, combines) in modulations {
            let Some(ends) = ends_of(patch, &modulation) else { continue };
            let new = ends.map(|end| match combines {
                SavedCombines::Adds => shown(knob + end) - shown(knob),
                SavedCombines::Multiplies if shown(knob) != 0.0 => shown(knob * end) / shown(knob),
                SavedCombines::Multiplies => end,
            });
            let reach =
                if ends[1] != ends[0] { (new[1] - new[0]) / (ends[1] - ends[0]) } else { shown(1.0) - shown(0.0) };
            set_ends(patch, &modulation, new);
            if combines == SavedCombines::Adds {
                scale_what_moves(patch, &modulation, reach, 0);
            }
        }
    }
}

/// From format 13 to format 14, 5 December 2026: an input of the DSP code module takes sound
/// where its "takes sound" is on, where none had been an input for sound, so that the module
/// could not be inserted into a path or bypassed. Each such module is given the way in a file of
/// before could not say: its first input that comes in as a plain number or a gain. A file leaves
/// out nothing of a variable's that is not as the default module's, x an input and y an output,
/// both plain numbers.
fn to_format_14(patch: &mut SavedPatch) {
    for module in &mut patch.modules {
        let kind = calmsynth_engine::kinds::renamed(crate::old_kind(&module.kind)).unwrap_or(&module.kind);
        if kind != "DSP code" {
            continue;
        }
        let count = module.settings.get("variables").and_then(Value::as_u64).unwrap_or(2);
        let first = (1..=count).find(|k| {
            let said = |part: &str| module.settings.get(&format!("variable {k} {part}")).and_then(Value::as_str);
            let kind = said("kind").unwrap_or(match k {
                1 => "input",
                2 => "output",
                _ => "state",
            });
            let given = said("given in").or_else(|| said("unit")).unwrap_or("none");
            kind == "input" && matches!(given, "none" | "gain")
        });
        if let Some(k) = first {
            module.settings.insert(format!("variable {k} takes sound"), Value::Bool(true));
        }
    }
}

/// From format 14 to format 15, 10 December 2026: a host input gives every port of the plugin's,
/// an output to each, named for it, where it gave the one its "port" setting chose from an
/// output called "audio". Each connection from a host input's "audio" is from the output of the
/// port it had chosen, the main where it said none, and the setting is gone.
fn to_format_15(patch: &mut SavedPatch) {
    let mut ports = std::collections::HashMap::new();
    for module in &mut patch.modules {
        let kind = calmsynth_engine::kinds::renamed(crate::old_kind(&module.kind)).unwrap_or(&module.kind);
        if kind != "host input" {
            continue;
        }
        let port = module.settings.remove("port").and_then(|port| port.as_str().map(str::to_owned));
        ports.insert(module.name.clone(), port.unwrap_or_else(|| "main".to_owned()));
    }
    for connection in &mut patch.connections {
        if connection.from.1 == "audio"
            && let Some(port) = ports.get(&connection.from.0)
        {
            connection.from.1 = port.clone();
        }
    }
}

/// A modulation's minimum and maximum as the file has them, or nothing where it says neither.
fn ends_of(patch: &SavedPatch, modulation: &str) -> Option<[f32; 2]> {
    let module = patch.modules.iter().find(|m| m.name == modulation)?;
    let end = |name: &str| module.rests.get(name).and_then(Value::as_f64).map(|value| value as f32);
    Some([end("minimum")?, end("maximum")?])
}

fn set_ends(patch: &mut SavedPatch, modulation: &str, ends: [f32; 2]) {
    if let Some(module) = patch.modules.iter_mut().find(|m| m.name == modulation) {
        module.rests.insert("minimum".into(), Value::from(ends[0]));
        module.rests.insert("maximum".into(), Value::from(ends[1]));
    }
}

/// Every modulation adding to a modulation's minimum or maximum, and to theirs in turn, its ends
/// times `by`; `depth` stops a ring of them.
fn scale_what_moves(patch: &mut SavedPatch, modulation: &str, by: f32, depth: usize) {
    if depth > 16 {
        return;
    }
    let moving: Vec<String> = patch
        .connections
        .iter()
        .filter(|c| c.to.0 == modulation && (c.to.1 == "minimum" || c.to.1 == "maximum"))
        .filter(|c| c.combines == SavedCombines::Adds && c.from.1 == "modulation")
        .filter(|c| patch.modules.iter().any(|m| m.name == c.from.0 && m.kind == "modulation"))
        .map(|c| c.from.0.clone())
        .collect();
    for other in moving {
        if let Some(ends) = ends_of(patch, &other) {
            set_ends(patch, &other, ends.map(|end| end * by));
            scale_what_moves(patch, &other, by, depth + 1);
        }
    }
}

/// From format 9 to format 10, the change of 9 November 2026: a kind's shortname is what it is
/// and where it came from, "Korg 35 (Surge XT)", where it was its category and its name,
/// "filters/surge xt/korg 35", as the player's list finds kinds by their tags now. Every
/// shortname of format 9 but the core modules' had a category, and the old ones are kept
/// (calmsynth_engine::kinds::renamed); a kind this synthesizer does not have is left as it is.
fn to_format_10(patch: &mut SavedPatch) {
    for module in &mut patch.modules {
        if module.kind.contains('/')
            && let Some(now) = calmsynth_engine::kinds::renamed(&module.kind)
        {
            module.kind = now.to_string();
        }
    }
}

/// From format 8 to format 9, the change of 5 November 2026: a module's kind is its shortname,
/// its category and its name, "filters/surge xt/korg 35", where it was its name alone, "Korg 35"
/// (calmsynth_engine::kinds::Kind::key). A kind this synthesizer does not have is left as it is,
/// for the loader to say so. The sample interleaver's smoothing, a switch while it was the worst
/// interpolator, becomes the choice it is now, as its new name no longer says what it was.
fn to_format_9(patch: &mut SavedPatch) {
    use calmsynth_engine::kinds::renamed;
    for module in &mut patch.modules {
        if module.kind == "worst interpolator"
            && let Some(on) = module.settings.get("smoothing").and_then(Value::as_bool)
        {
            module.settings.insert("smoothing".into(), Value::from(if on { "polyBLEP" } else { "off" }));
        }
        // What a kind was called then, though another may be called so now: "follower" was the
        // level follower's name, and is the additive follower's shortname (9 November 2026).
        if let Some(now) = renamed(crate::old_kind(&module.kind)) {
            module.kind = now.to_string();
        }
    }
}

/// From format 7 to format 8, the change of 14 October 2026: every patch has MIDI notes, the keys
/// as they come (docs/ideas.md, section 2), given to one that has none, connected to nothing.
fn to_format_8(patch: &mut SavedPatch) {
    if patch.modules.iter().any(|module| module.kind == "MIDI notes") {
        return;
    }
    let mut name = "MIDI notes".to_string();
    let mut n = 1;
    while patch.modules.iter().any(|module| module.name == name) {
        n += 1;
        name = format!("MIDI notes{n}");
    }
    patch.modules.push(crate::SavedModule {
        kind: "MIDI notes".into(),
        name,
        voicing: crate::SavedVoicing::PerInputNote,
        settings: serde_json::Map::new(),
        rests: serde_json::Map::new(),
        muted: false,
        soloed: false,
        bypassed: false,
        pinned: false,
        pins: serde_json::Map::new(),
        tempo_sync: false,
        autostack: 1,
        flow: None,
    });
}

/// From format 6 to format 7, the change of 14 October 2026: how the notes become voices, the
/// polyphony, glide, notes held, smart glide, release hold, old notes, spares, and fade time,
/// moves from the patch's own fields onto its note module's settings (docs/ideas.md, section
/// 2.6), the release hold, fade time, and chord window in milliseconds. A patch with no note
/// module is given one, where it said anything but what a new note has.
fn to_format_7(patch: &mut SavedPatch) {
    let polyphony = match patch.mono {
        Some(crate::SavedMono::Glide) => "mono with glide".to_string(),
        Some(crate::SavedMono::Retrigger) => "mono retriggering".to_string(),
        None if patch.voices == 1 => "1 voice".to_string(),
        None => format!("{} voices", patch.voices),
    };
    let smart = match patch.poly_glide.as_ref().map(|glide| glide.mode.as_str()) {
        Some("retarget") => "retargeting",
        Some("nearest") => "nearest",
        Some("from last") => "from the last note",
        _ => "off",
    };
    let window = patch
        .poly_glide
        .as_ref()
        .map_or(calmsynth_engine::polyphony::PolyGlide::default().window, |glide| glide.window);
    let settings: [(&str, Value); 13] = [
        ("polyphony", Value::from(polyphony)),
        ("notes held", Value::from(patch.held.map_or("all".to_string(), |held| held.to_string()))),
        ("smart glide", Value::from(smart)),
        ("chord window", Value::from(window * 1000.0)),
        ("glide by", Value::from(patch.glide.by.clone())),
        ("glide time", Value::from(patch.glide.time)),
        ("glide rate", Value::from(patch.glide.rate)),
        ("glide halfway", Value::from(patch.glide.halfway)),
        ("glide always", Value::from(patch.glide.always)),
        ("release hold", Value::from(patch.release_hold * 1000.0)),
        ("old notes", Value::from(patch.old_notes.clone().unwrap_or("as the polyphony suits".to_string()))),
        ("spares", Value::from(patch.spares)),
        ("fade time", Value::from(patch.fade_time * 1000.0)),
    ];
    let note = match patch.modules.iter().position(|module| module.kind == "note") {
        Some(place) => place,
        None => {
            let said = crate::SavedPatch { calmsynth: 6, ..patch.clone() };
            let usual = |saved: &crate::SavedPatch| {
                saved.voices == calmsynth_engine::Document::USUAL_VOICES
                    && saved.mono.is_none()
                    && saved.held.is_none()
                    && saved.release_hold == 0.0
                    && saved.old_notes.is_none()
                    && saved.spares == calmsynth_engine::SPARE_VOICES
                    && saved.fade_time == calmsynth_engine::polyphony::FADE_TIME
                    && saved.poly_glide.is_none()
                    && saved.glide == crate::SavedGlide::default()
            };
            if usual(&said) {
                return;
            }
            let mut name = "note".to_string();
            let mut n = 1;
            while patch.modules.iter().any(|module| module.name == name) {
                n += 1;
                name = format!("note{n}");
            }
            patch.modules.push(crate::SavedModule {
                kind: "note".into(),
                name,
                voicing: crate::SavedVoicing::PerVoice,
                settings: serde_json::Map::new(),
                rests: serde_json::Map::new(),
                muted: false,
                soloed: false,
                bypassed: false,
                pinned: false,
                pins: serde_json::Map::new(),
                tempo_sync: false,
                autostack: 1,
                flow: None,
            });
            patch.modules.len() - 1
        }
    };
    for (name, value) in settings {
        patch.modules[note].settings.insert(name.into(), value);
    }
}

/// From format 5 to format 6, the change of 10 October 2026 (Rory): the wavetable
/// oscillator's detune and blend laws are named for what they do, where they were named for
/// Vital and Serum, whose names are in the settings' descriptions.
fn to_format_6(patch: &mut SavedPatch) {
    const RENAMED: [(&str, &str); 5] = [
        ("Vital's", "by the detune curve"),
        ("Serum's super", "super"),
        ("Serum's exp", "towards the middle"),
        ("Serum's inv", "towards the edges"),
        ("Serum's random", "scattered"),
    ];
    for module in &mut patch.modules {
        if module.kind != "wavetable oscillator" {
            continue;
        }
        if let Some(Value::String(law)) = module.settings.get_mut("detune law") {
            if let Some((_, now)) = RENAMED.iter().find(|(was, _)| was == law) {
                *law = (*now).into();
            }
        }
        if let Some(Value::String(law)) = module.settings.get_mut("blend law") {
            if let Some((_, now)) = [("Vital's", "even"), ("Serum's", "rising")].iter().find(|(was, _)| was == law) {
                *law = (*now).into();
            }
        }
    }
}

/// Whether no module but the output is called "master", so that format 5 may call it that.
fn master_free(patch: &SavedPatch) -> bool {
    !patch.modules.iter().any(|m| m.name == "master" && m.kind != "output")
}

/// From format 4 to format 5, the change of 5 October 2026 (Rory): the output is called
/// "master", so that typing m finds it where too many kinds begin "out". An output the
/// synthesizer named "output" is renamed, with the connections to it; one the player named
/// otherwise is left, as is one where another module is already called "master".
fn to_format_5(patch: &mut SavedPatch) {
    if !master_free(patch) {
        return;
    }
    for module in &mut patch.modules {
        if module.kind == "output" && module.name == "output" {
            module.name = "master".into();
        }
    }
    for connection in &mut patch.connections {
        for end in [&mut connection.from.0, &mut connection.to.0] {
            if end == "output" {
                *end = "master".into();
            }
        }
    }
}

/// From format 3 to format 4, the change of 4 October 2026: an instrument kit's sympathetic
/// level is in dB beside its strings, 0 where the bank under the pedal is as loud as they are,
/// where it was the dB of the bank's modes, of which -44.5 was that loud. A kit saved before
/// sounds as it did: its level is 44.5 dB more. One that does not say its level had the
/// preset's of the time, -50 for a kit saved since 3 October's last change to it, and is given
/// it, since the preset has moved.
fn to_format_4(patch: &mut SavedPatch) {
    for module in &mut patch.modules {
        if module.kind == "instrument kit" {
            let was = module.rests.get("sympathetic level").and_then(Value::as_f64).unwrap_or(-50.0);
            module.rests.insert("sympathetic level".into(), Value::from((was + SYMPATHETIC_WAS) as f32));
        }
    }
}

/// What format 4 adds to an instrument kit's sympathetic level: the engine's
/// `SYMPATHETIC_AT_0_DB`, turned about.
const SYMPATHETIC_WAS: f64 = 44.5;

/// The kinds whose "gain" became their "amplitude" in format 2.
fn has_amplitude(kind: &str) -> bool {
    matches!(kind, "gain" | "summed voices")
}

/// The halfway of a straight line as format 1 saved it, in dB: 20 log10(1/2) as 32 bits have it.
const STRAIGHT_DB: f32 = -6.0206;

/// From format 1 to format 2, the changes of 2 October 2026.
///
/// * A gain's and the summed voices' "gain" is their "amplitude": the rest, and the connections
///   to it.
/// * A ladder filter's and a distortion's drive is in dB where it was a multiplier: 20 log10 of
///   it, and for a drive of nothing or less, as far down as dB go. What was connected to it does
///   as it did, a connection that multiplies still scaling the multiplier, by the input's map.
///   One that adds now adds dB where it added to the multiplier, and is left, there being no dB
///   that say the same.
/// * An envelope's halfways are shares of a stage's height where they were dB of it: 10^(dB /
///   20), a halfway above 0 dB having been taken as 0, and the straight line's -6.0206 exactly a
///   half.
/// * An envelope that does not say its decay's or release's shape was exponential, as every
///   envelope was before it could say, and a new one until this format.
fn to_format_2(patch: &mut SavedPatch) {
    let mut renamed = Vec::new();
    for module in &mut patch.modules {
        match module.kind.as_str() {
            kind if has_amplitude(kind) => {
                if let Some(rest) = module.rests.remove("gain") {
                    module.rests.insert("amplitude".into(), rest);
                }
                renamed.push(module.name.clone());
            }
            "ladder filter" => drive_in_db(&mut module.rests, None),
            // A distortion was made with a drive of 2.
            "distortion" => drive_in_db(&mut module.rests, Some(2.0)),
            "envelope" => {
                for shape in ["decay shape", "release shape"] {
                    if !module.settings.contains_key(shape) {
                        module.settings.insert(shape.into(), Value::from("exponential"));
                    }
                }
                for halfway in ["attack halfway", "decay halfway", "release halfway"] {
                    if let Some(db) = module.rests.get(halfway).and_then(Value::as_f64) {
                        let share =
                            if db as f32 == STRAIGHT_DB { 0.5 } else { libm::pow(10.0, db.min(0.0) / 20.0) as f32 };
                        module.rests.insert(halfway.into(), Value::from(share));
                    }
                }
            }
            _ => {}
        }
    }
    for connection in &mut patch.connections {
        if connection.to.1 == "gain" && renamed.contains(&connection.to.0) {
            connection.to.1 = "amplitude".into();
        }
    }
}

/// A drive saved as a multiplier, as dB; `made_with` is the multiplier a module that does not
/// say its drive was made with, where that is not the 0 dB one is made with now.
fn drive_in_db(rests: &mut serde_json::Map<String, Value>, made_with: Option<f64>) {
    let Some(drive) = rests.get("drive").and_then(Value::as_f64).or(made_with) else {
        return;
    };
    let db = if drive > 0.0 { (20.0 * libm::log10(drive)) as f32 } else { -calmsynth_dsp::decibels::MOST };
    rests.insert("drive".into(), Value::from(db));
}

/// What a new module was named by, before its number, until format 3, and what it is named by
/// since: the kind as a file has it, every stem it has had, and the stem it has now. A kind not
/// here was and is named by its own name, "delay".
const STEMS: &[(&str, &[&str], &str)] = &[
    // Called "oscillator", and its modules "osc 1", until 29 September 2026.
    ("VA oscillator", &["VA", "osc"], "VA"),
    ("oscillator", &["VA", "osc"], "VA"),
    ("wavetable oscillator", &["wavetable"], "WT"),
    // Called "follower" until 30 September 2026.
    ("level follower", &["level follower", "follower"], "level follower"),
    ("follower", &["follower"], "level follower"),
    ("modulation", &["mod"], "mod"),
    ("summed voices", &["voice sum"], "voice sum"),
    ("envelope", &["env"], "env"),
    ("compressor", &["comp"], "comp"),
    ("bit crusher", &["crush"], "crush"),
    ("classic FM kit", &["FM"], "FM"),
    ("ladder filter", &["ladder"], "ladder"),
    ("Korg 35", &["K35"], "korg"),
    ("diode ladder", &["diode"], "diode"),
    ("alternator", &["alt"], "alt"),
    ("flip-flop", &["flip"], "flip"),
    ("comparator", &["compare"], "compare"),
    ("probability gate", &["chance"], "chance"),
    ("sample and hold", &["S&H"], "S&H"),
    ("band splitter", &["split"], "split"),
    ("EQ band", &["EQ"], "EQ"),
    ("formant filter", &["formant"], "formant"),
    ("frequency shifter", &["shifter"], "shifter"),
];

/// A name the synthesizer made for a module of this kind, as it is made in format 3: "VA 1" as
/// "VA1" and "free wavetable 2" as "free WT2", in two parts, the number last; or nothing for a
/// name the player gave.
fn made_name(kind: &str, name: &str) -> Option<(String, String)> {
    let own = [kind];
    let (was, is): (&[&str], &str) =
        STEMS.iter().find(|(known, _, _)| *known == kind).map_or((&own, kind), |&(_, was, is)| (was, is));
    let (free, rest) = match name.strip_prefix("free ") {
        Some(rest) => ("free ", rest),
        None => ("", name),
    };
    was.iter().find_map(|stem| {
        let number = rest.strip_prefix(stem)?.strip_prefix(' ')?;
        (!number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
            .then(|| (format!("{free}{is}"), number.to_string()))
    })
}

/// The modules format 3 renames, each as it was called and as it is. A name the synthesizer made
/// loses the space before its number, and takes its kind's stem as it is now; where that name is
/// some other module's, the player's or one renamed before it, it takes the first number free,
/// as a new module would.
fn renames_to_format_3(patch: &SavedPatch) -> Vec<(String, String)> {
    let made: Vec<(&str, (String, String))> = patch
        .modules
        .iter()
        .filter_map(|module| Some((module.name.as_str(), made_name(&module.kind, &module.name)?)))
        .collect();
    let mut taken: Vec<String> = patch
        .modules
        .iter()
        .filter(|module| !made.iter().any(|(was, _)| *was == module.name))
        .map(|module| module.name.clone())
        .collect();
    let mut renames: Vec<(String, String)> = Vec::new();
    let mut waiting = Vec::new();
    for (was, (stem, number)) in &made {
        let wanted = format!("{stem}{number}");
        if taken.contains(&wanted) {
            waiting.push((*was, stem));
        } else {
            taken.push(wanted.clone());
            renames.push((was.to_string(), wanted));
        }
    }
    for (was, stem) in waiting {
        let free = (1..)
            .map(|number| format!("{stem}{number}"))
            .find(|name| !taken.contains(name))
            .expect("some number is free");
        taken.push(free.clone());
        renames.push((was.to_string(), free));
    }
    renames
}

/// From format 2 to format 3, the names of 2 October 2026 (Rory): a module's number follows its
/// name with no space, "VA1", a wavetable oscillator is "WT" and a Korg 35 "korg". A module the
/// synthesizer named is named as it would be now, and the connections to and from it with it; a
/// name the player gave is left.
fn to_format_3(patch: &mut SavedPatch) {
    let renames = renames_to_format_3(patch);
    let now = |name: &mut String| {
        if let Some((_, is)) = renames.iter().find(|(was, _)| was == name) {
            *name = is.clone();
        }
    };
    for module in &mut patch.modules {
        now(&mut module.name);
    }
    for connection in &mut patch.connections {
        now(&mut connection.from.0);
        now(&mut connection.to.0);
    }
}
