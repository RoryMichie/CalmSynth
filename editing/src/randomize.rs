//! Randomize (docs/engine/randomize.md): a module, a flow, or the whole patch rolled, each part
//! moved part of the way towards a value drawn, and the roll heard before it is kept, so that
//! what it gives is neither far louder than the patch was nor, unless the player allows it,
//! silent where the patch was heard. A roll is a list of [`Change`]s, made on a copy and put on
//! the patch afterwards, which is also what undoes it.

use calmsynth_engine::modules::Modulation;
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{Combines, Document, End, ModuleId, PinPart, RandomRange, rolling};

use crate::Surroundings;
use crate::flows::{self, Draws};

/// What a roll covers.
#[derive(Clone, Debug, PartialEq)]
pub enum Scope {
    /// One module: a flow by its controls, or by one category of them, its path outermost
    /// first; any other module by its inputs, its settings, and the modulations into it.
    Module { module: ModuleId, category: Vec<String> },
    /// Every module of the patch itself, each flow by its controls, and every modulation of the
    /// patch itself.
    Patch,
}

/// One thing a roll moved, where it was, and where it went.
#[derive(Clone, Debug)]
pub enum Change {
    /// An input's rest: before, none where the patch left it at its module's.
    Rest { input: End, before: Option<f32>, after: f32 },
    /// A setting, with the rests the change made the module forget, each its port and value.
    Setting { module: ModuleId, name: String, before: SettingChange, after: SettingChange, forgot: Vec<(usize, f32)> },
    /// A flow's wavetable control's table chosen.
    Chosen { control: ModuleId, before: usize, after: usize },
}

/// How many rolls are heard before Randomize gives up, leaving the patch as it was.
pub const MOST_ROLLS: usize = 12;

/// The most momentary loudness, in LUFS, a roll may reach where the patch was quieter; where it
/// was louder, a roll may be a dB louder than it was. A little above the loudest patch of the
/// factory library.
pub const LOUDEST: f64 = -8.0;

/// The momentary loudness, in LUFS, below which a roll counts as silent; and how far quieter
/// than the patch was, in dB, a roll may be before it counts as silent all the same, as a roll
/// is mostly quieter than its patch, every gain, envelope, and cutoff on the way drawn afresh.
pub const SILENT: f64 = -60.0;
pub const QUIETER: f64 = 24.0;

/// The key the check plays, C4, how hard, how long it is held, and how long the patch is
/// heard after.
const KEY: u8 = 60;
const VELOCITY: f32 = 0.8;
const HELD: f64 = 1.0;
const AFTER: f64 = 1.0;

/// Rolls `scope` of a copy of the patch, from `seed`, moving each part `amount` of the way, from
/// 0 to 1, towards a value drawn, and hears each roll as [`heard`] does until one is kept, at
/// most [`MOST_ROLLS`]. The changes of the roll kept; the patch itself is not changed.
pub fn rolled(
    document: &Document,
    scope: &Scope,
    amount: f64,
    seed: u64,
    may_be_silent: bool,
    surroundings: &Surroundings,
) -> Result<Vec<Change>, String> {
    let before = heard(document, surroundings)?;
    let mut draws = Draws(seed);
    let mut silent = 0;
    for _ in 0..MOST_ROLLS {
        let mut trial = document.clone();
        let mut changes = Vec::new();
        roll(&mut trial, scope, amount, &mut draws, &mut changes)?;
        let after = heard(&trial, surroundings)?;
        match judged(before, after, may_be_silent) {
            Judged::Kept => return Ok(changes),
            Judged::Silent => silent += 1,
            Judged::Loud => {}
        }
    }
    Err(if silent == MOST_ROLLS {
        format!("every one of {MOST_ROLLS} rolls was silent; the patch is as it was")
    } else {
        format!("none of {MOST_ROLLS} rolls was safe to hear; the patch is as it was")
    })
}

/// The roll a request asks for, heard as [`rolled`] hears it, or none where it asks for none.
pub fn requested(
    document: &Document,
    command: &calmsynth_protocol::Command,
    surroundings: &Surroundings,
) -> Option<Result<Vec<Change>, String>> {
    use calmsynth_protocol::Command;
    let (scope, amount, seed, may_be_silent) = match command {
        Command::Randomize { module, category, amount, seed, may_be_silent } => (
            Scope::Module { module: ModuleId::from_number(*module), category: category.clone() },
            amount,
            seed,
            may_be_silent,
        ),
        Command::RandomizePatch { amount, seed, may_be_silent } => (Scope::Patch, amount, seed, may_be_silent),
        _ => return None,
    };
    Some(rolled(document, &scope, f64::from(*amount), *seed, *may_be_silent, surroundings))
}

/// What a roll sounded like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hearing {
    /// Its loudest 400 ms, in LUFS.
    Loudness(f64),
    /// Something that is not a number came out.
    Unsound,
}

/// What became of a roll heard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Judged {
    Kept,
    Silent,
    Loud,
}

/// Whether a roll is kept: refused where it gives what is not a number, or reaches past
/// [`LOUDEST`] and past a dB louder than the patch before; and, unless the player allows it,
/// where it is silent, or [`QUIETER`] than the patch before, and the patch before was not
/// silent.
fn judged(before: Hearing, after: Hearing, may_be_silent: bool) -> Judged {
    let Hearing::Loudness(after) = after else {
        return if before == Hearing::Unsound { Judged::Kept } else { Judged::Loud };
    };
    let was = match before {
        Hearing::Loudness(was) => was,
        Hearing::Unsound => return Judged::Kept,
    };
    if after > LOUDEST.max(was + 1.0) {
        Judged::Loud
    } else if !may_be_silent && was >= SILENT && after < SILENT.max(was - QUIETER) {
        Judged::Silent
    } else {
        Judged::Kept
    }
}

/// The patch heard as the check hears it: C4 held for a second and a second after, at the
/// instance's rate, tempo, and macros.
pub fn heard(document: &Document, surroundings: &Surroundings) -> Result<Hearing, String> {
    use calmsynth_engine::Played;
    use calmsynth_render::notes::{Tail, Timed, render};
    let rate = if surroundings.sample_rate > 0.0 { surroundings.sample_rate.round() as u32 } else { 48_000 };
    let played = [
        Timed { seconds: 0.0, played: Played::Tempo { bpm: surroundings.tempo } },
        Timed { seconds: 0.0, played: Played::Pressed { key: KEY, velocity: VELOCITY } },
        Timed { seconds: HELD, played: Played::Released { key: KEY } },
    ];
    let macros: Vec<(usize, f32)> = surroundings
        .macros
        .iter()
        .copied()
        .filter(|(number, _)| (1..=calmsynth_engine::MACROS).contains(number))
        .collect();
    let rendered = render(document, rate, &played, &macros, Tail::Seconds(AFTER), &[])?;
    if rendered.left.iter().chain(&rendered.right).any(|x| !x.is_finite()) {
        return Ok(Hearing::Unsound);
    }
    let loudness = calmsynth_render::loudness::loudness(&rendered.left, &rendered.right, rate);
    Ok(Hearing::Loudness(loudness.momentary_max.unwrap_or(f64::NEG_INFINITY)))
}

/// Rolls `scope` of the patch from `seed` without hearing it: the first roll [`rolled`] would
/// hear. What it moved.
pub fn roll_unheard(document: &mut Document, scope: &Scope, amount: f64, seed: u64) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    roll(document, scope, amount, &mut Draws(seed), &mut changes)?;
    Ok(changes)
}

/// Rolls `scope` of the patch, drawing from `draws`, and adds what it moved to `changes`.
pub(crate) fn roll(
    document: &mut Document,
    scope: &Scope,
    amount: f64,
    draws: &mut Draws,
    changes: &mut Vec<Change>,
) -> Result<(), String> {
    let amount = amount.clamp(0.0, 1.0);
    match scope {
        Scope::Module { module, category } => {
            if document.module(*module).is_none() {
                return Err("there is no such module".into());
            }
            roll_module(document, *module, category, amount, draws, changes)
        }
        Scope::Patch => {
            let modules: Vec<ModuleId> =
                document.modules().filter(|&(id, _)| document.flow(id).is_none()).map(|(id, _)| id).collect();
            for id in modules {
                if document.module(id).is_some_and(|spec| spec.is_modulation()) {
                    roll_modulation(document, id, amount, draws, changes)?;
                } else {
                    roll_module(document, id, &[], amount, draws, changes)?;
                }
            }
            Ok(())
        }
    }
}

/// Rolls a module: a flow by its controls, or one category of them; any other its settings
/// first, as a setting may change which inputs it listens to, then its inputs, then the
/// modulations into it. Nothing of a module pinned whole.
fn roll_module(
    document: &mut Document,
    id: ModuleId,
    category: &[String],
    amount: f64,
    draws: &mut Draws,
    changes: &mut Vec<Change>,
) -> Result<(), String> {
    if document.pinned(id, &PinPart::Module) {
        return Ok(());
    }
    if document.is_flow(id) {
        return flows::roll(document, id, category, amount, draws, changes).map(drop);
    }
    if document.module(id).is_some_and(|spec| spec.is_modulation()) {
        return roll_modulation(document, id, amount, draws, changes);
    }
    let Some(spec) = document.spec(id) else {
        return Err("there is no such module".into());
    };
    if !rolling::module_rolls(&*spec) {
        return Ok(());
    }
    for setting in document.settings(id) {
        if !rolling::setting_rolls(&setting) || document.pinned(id, &PinPart::Setting(setting.name.into())) {
            continue;
        }
        let (before, after) = match setting.value {
            SettingValue::Choice { chosen, options } => {
                let drawn = spec.drawn_options(setting.name).unwrap_or_else(|| rolling::drawn_options(options));
                let (take, pick) =
                    (draws.uniform(), drawn[((draws.uniform() * drawn.len() as f64) as usize).min(drawn.len() - 1)]);
                if take >= amount || pick == chosen {
                    continue;
                }
                (SettingChange::Choice(chosen), SettingChange::Choice(pick))
            }
            SettingValue::Switch(on) => {
                let (take, drawn) = (draws.uniform(), draws.uniform() < 0.5);
                if take >= amount || drawn == on {
                    continue;
                }
                (SettingChange::Switch(on), SettingChange::Switch(drawn))
            }
            SettingValue::Number { value, .. } => {
                let drawn = draws.uniform();
                (SettingChange::Number(value), SettingChange::Number(value + amount * (drawn - value)))
            }
            _ => continue,
        };
        // A setting that would give the module other ports is not rolled, as what is
        // connected to them would be lost.
        let spec = document.spec(id).expect("found above");
        let Ok(changed) = spec.with_setting(setting.name, &after) else {
            continue;
        };
        let names = |inputs: Vec<calmsynth_engine::Input>| inputs.into_iter().map(|i| i.name).collect::<Vec<_>>();
        let outputs = |outputs: Vec<calmsynth_engine::Output>| outputs.into_iter().map(|o| o.name).collect::<Vec<_>>();
        if names(changed.inputs()) != names(spec.inputs()) || outputs(changed.outputs()) != outputs(spec.outputs()) {
            continue;
        }
        let forgot = spec
            .forgets_rests(setting.name, &after)
            .into_iter()
            .filter_map(|port| document.rest_set(id.port(port)).map(|value| (port, value)))
            .collect();
        crate::change_setting(document, id, setting.name, &after)?;
        changes.push(Change::Setting { module: id, name: setting.name.to_string(), before, after, forgot });
    }
    let spec = document.spec(id).expect("found above");
    for (port, input) in spec.inputs().iter().enumerate() {
        if !input.rolls() || document.pinned(id, &PinPart::Input(input.name.to_string())) {
            continue;
        }
        let at = id.port(port);
        let rest = document.rest(at).unwrap_or(input.rest);
        let range = input.random_range();
        let mut value = towards(rest, drawn(range, draws), amount, range);
        if input.steps {
            value = value.round();
        }
        set_rest(document, at, value, changes)?;
    }
    let modulations: Vec<ModuleId> = document
        .connections()
        .filter(|(_, c)| c.to.module == id && document.module(c.from.module).is_some_and(|spec| spec.is_modulation()))
        .map(|(_, c)| c.from.module)
        .collect();
    for modulation in modulations {
        roll_modulation(document, modulation, amount, draws, changes)?;
    }
    Ok(())
}

/// Rolls a modulation's minimum and maximum. One that adds swings its input between two values
/// drawn from the input's range, as a rest of it is drawn; one that multiplies, between two
/// drawn from 0 to 1. One into another modulation is left, as what it reaches is an offset of
/// an offset.
fn roll_modulation(
    document: &mut Document,
    modulation: ModuleId,
    amount: f64,
    draws: &mut Draws,
    changes: &mut Vec<Change>,
) -> Result<(), String> {
    if document.pinned(modulation, &PinPart::Module) {
        return Ok(());
    }
    let Some(out) = document.connections().map(|(_, c)| c).find(|c| c.from == modulation.port(0)) else {
        return Ok(());
    };
    let Some(target) = document.module(out.to.module) else {
        return Ok(());
    };
    if target.is_modulation() {
        return Ok(());
    }
    let Some(input) = target.inputs().get(out.to.port).copied() else {
        return Ok(());
    };
    let (range, rest) = match out.combines {
        Combines::Multiplies => (RandomRange { lowest: 0.0, highest: 1.0, ratios: false }, 0.0),
        Combines::Adds => (input.random_range(), document.rest(out.to).unwrap_or(input.rest)),
    };
    for (port, name) in [(Modulation::MINIMUM, "minimum"), (Modulation::MAXIMUM, "maximum")] {
        let value = f64::from(drawn(range, draws)) - f64::from(rest);
        if document.pinned(modulation, &PinPart::Input(name.to_string())) {
            continue;
        }
        let at = modulation.port(port);
        let was = f64::from(document.rest(at).unwrap_or(0.0));
        set_rest(document, at, (was + amount * (value - was)) as f32, changes)?;
    }
    Ok(())
}

/// Sets a rest, noting where it was.
fn set_rest(document: &mut Document, input: End, value: f32, changes: &mut Vec<Change>) -> Result<(), String> {
    let before = document.rest_set(input);
    document.set_rest(input, value).map_err(|e| e.to_string())?;
    changes.push(Change::Rest { input, before, after: value });
    Ok(())
}

/// A value drawn evenly from a range, in its logarithms where it is in ratios.
fn drawn(range: RandomRange, draws: &mut Draws) -> f32 {
    let u = draws.uniform();
    let (a, b) = (f64::from(range.lowest), f64::from(range.highest));
    if range.ratios { (a.ln() + u * (b.ln() - a.ln())).exp() as f32 } else { (a + u * (b - a)) as f32 }
}

/// `amount` of the way from `rest` to `drawn`, in the range's space: a rest at or below 0 in a
/// range of ratios is taken as the range's lowest.
fn towards(rest: f32, drawn: f32, amount: f64, range: RandomRange) -> f32 {
    let (rest, drawn) = (f64::from(rest), f64::from(drawn));
    if range.ratios {
        let was = if rest > 0.0 { rest.ln() } else { f64::from(range.lowest).ln() };
        (was + amount * (drawn.ln() - was)).exp() as f32
    } else {
        (rest + amount * (drawn - rest)) as f32
    }
}

/// Puts a roll's changes on a patch, as they were made.
pub fn apply(document: &mut Document, changes: &[Change]) -> Result<(), String> {
    for change in changes {
        match change {
            Change::Rest { input, after, .. } => document.set_rest(*input, *after).map_err(|e| e.to_string())?,
            Change::Setting { module, name, after, .. } => {
                crate::change_setting(document, *module, name, after)?;
            }
            Change::Chosen { control, after, .. } => flows::set_chosen(document, *control, *after)?,
        }
    }
    Ok(())
}

/// Takes a roll's changes off a patch, last first, each part back where it was. A part since
/// gone is passed over.
pub fn undo(document: &mut Document, changes: &[Change]) -> Result<(), String> {
    for change in changes.iter().rev() {
        let module = match change {
            Change::Rest { input, .. } => input.module,
            Change::Setting { module, .. } => *module,
            Change::Chosen { control, .. } => *control,
        };
        if document.module(module).is_none() {
            continue;
        }
        match change {
            Change::Rest { input, before: Some(before), .. } => {
                document.set_rest(*input, *before).map_err(|e| e.to_string())?
            }
            Change::Rest { input, before: None, .. } => document.forget_rest(*input),
            Change::Setting { module, name, before, forgot, .. } => {
                crate::change_setting(document, *module, name, before)?;
                for &(port, value) in forgot {
                    document.set_rest(module.port(port), value).map_err(|e| e.to_string())?;
                }
            }
            Change::Chosen { control, before, .. } => flows::set_chosen(document, *control, *before)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_roll_is_kept_unless_far_louder_or_newly_silent() {
        let at = Hearing::Loudness;
        assert_eq!(judged(at(-20.0), at(-10.0), false), Judged::Kept);
        assert_eq!(judged(at(-20.0), at(-2.0), false), Judged::Loud);
        // A patch louder than the ceiling may be rolled a dB louder still.
        assert_eq!(judged(at(0.0), at(0.5), false), Judged::Kept);
        assert_eq!(judged(at(0.0), at(1.5), false), Judged::Loud);
        assert_eq!(judged(at(-20.0), at(-80.0), false), Judged::Silent);
        assert_eq!(judged(at(-20.0), at(-80.0), true), Judged::Kept);
        assert_eq!(judged(at(-20.0), at(-45.0), false), Judged::Silent);
        assert_eq!(judged(at(-20.0), at(-43.0), false), Judged::Kept);
        // A patch silent before is not held to being heard.
        assert_eq!(judged(at(-90.0), at(-80.0), false), Judged::Kept);
        assert_eq!(judged(at(-20.0), Hearing::Unsound, true), Judged::Loud);
    }
}
