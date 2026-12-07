//! What Randomize may roll of a module outside a flow (docs/engine/randomize.md): which modules,
//! which of their settings, and what a module has pinned before the player pins anything. The
//! drawing itself is the editing crate's; this is only what the patch and the controller both
//! need to know.

use crate::document::PinPart;
use crate::module::ModuleSpec;
use crate::settings::{Setting, SettingValue};

/// Settings never rolled, whatever module offers them: what costs the processor rather than
/// changes the sound (oversampling, a granulator's grain limit, a vocoder's window), what says
/// where a module listens or what it reports (a MIDI channel, a compressor's sidechain, a
/// probe's reading), what draws its random afresh, and the patch's tempo sync, which turns a
/// time into beats.
const NEVER: &[&str] = &[
    "oversampling",
    "quality",
    "grain limit",
    "overlap",
    "window",
    "tuning",
    "sum",
    "random seed",
    "loop",
    "auto gain",
    "phase mode",
    "DC filter",
    "voices",
    "channel",
    "controller",
    "reads",
    "when",
    "lookup",
    "embedded",
    "sidechain",
    "memory",
    "spread law",
    crate::document::TEMPO_SYNC,
    crate::document::AUTOSTACK,
];

/// The options of a choice never drawn: a formula, which wants one typed.
const NEVER_DRAWN: &[&str] = &["formula"];

/// Whether Randomize rolls a module of this kind outside a flow: not a core module, a flow or
/// one of its controls, a modulation (rolled with the input it modulates), a probe, or code,
/// whose variables are the player's program.
pub fn module_rolls(spec: &dyn ModuleSpec) -> bool {
    let category = crate::kinds::by_name(spec.name()).map_or("", |kind| kind.function());
    !spec.is_core()
        && !spec.is_modulation()
        && spec.code_source().is_none()
        // Nor a metamodule, whose one number moves everything it governs.
        && !matches!(category, "core" | "flows" | "debugging" | "metamodules")
}

/// Whether Randomize rolls one of a module's settings: a choice or a switch, but none of
/// [`NEVER`], and a key tracking that is a number, from 0 to 1. Whole numbers are counts that
/// reshape a module or multiply its cost (bands, operators, points), and other numbers are its
/// plumbing (a delay's longest time), so neither is rolled.
pub fn setting_rolls(setting: &Setting) -> bool {
    // Nor a preset, the object-based kit's "object # preset", which sets at once what the
    // settings and inputs a roll rolls one by one, and is no choice of its own.
    // Nor the sound script kit's blueprint, which writes its whole script.
    if NEVER.contains(&setting.name) || setting.name.ends_with("preset") || setting.name == "blueprint" {
        return false;
    }
    // Nor a granular module's custom semitones, a scale of the player's that a hundred coins
    // tossed would make a chromatic mess of; the choice of scale is rolled.
    if setting.category.starts_with("octave ") {
        return false;
    }
    match &setting.value {
        SettingValue::Choice { options, .. } => drawn_options(options).len() > 1,
        SettingValue::Switch(_) => true,
        SettingValue::Number { .. } => setting.name == "key tracking",
        _ => false,
    }
}

/// The options of a choice Randomize may draw, by their number from 0.
pub fn drawn_options(options: &[&str]) -> Vec<usize> {
    (0..options.len()).filter(|&k| !NEVER_DRAWN.contains(&options[k])).collect()
}

/// Whether a part of a module is pinned until the player says otherwise: the pitch and the key
/// tracking of a module that has both, so that a roll keeps an oscillator, a kit, or a tuned
/// resonator in the key it is played in.
pub fn pinned_by_default(spec: &dyn ModuleSpec, part: &PinPart) -> bool {
    let tuned = || {
        spec.inputs().iter().any(|input| input.name == "pitch")
            && spec.settings().iter().any(|setting| setting.name == "key tracking")
    };
    match part {
        PinPart::Input(name) => name == "pitch" && tuned(),
        PinPart::Setting(name) => name == "key tracking" && tuned(),
        PinPart::Module => false,
    }
}
