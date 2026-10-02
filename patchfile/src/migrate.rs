//! Bringing a patch saved in an earlier format to this one, as a database is migrated (Rory, 2
//! October 2026): a step for each format, taking the file as the format before wrote it to what
//! the next reads, run in order when a patch is loaded. A step works on the file as it was
//! saved, before anything is made of it, so that the loader reads one format only; and a change
//! to what a saved number means is a new format and a step here, not a case in the loader.

use std::borrow::Cow;

use serde_json::Value;

use crate::{FORMAT, SavedPatch};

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
    patch.calmsynth = FORMAT;
    Cow::Owned(patch)
}

/// What an input of a module of the patch is called in this format, for what is kept beside a
/// patch by its inputs' names, as the host's slots are: the name itself where no step has
/// renamed it.
pub fn input_now<'a>(saved: &SavedPatch, module: &str, input: &'a str) -> &'a str {
    let amplitude = saved.calmsynth < 2
        && input == "gain"
        && saved
            .modules
            .iter()
            .any(|m| m.name == module && has_amplitude(&m.kind));
    if amplitude { "amplitude" } else { input }
}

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
                        let share = if db as f32 == STRAIGHT_DB {
                            0.5
                        } else {
                            libm::pow(10.0, db.min(0.0) / 20.0) as f32
                        };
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
    let db = if drive > 0.0 {
        (20.0 * libm::log10(drive)) as f32
    } else {
        -calmsynth_dsp::decibels::MOST
    };
    rests.insert("drive".into(), Value::from(db));
}
