//! The sixteen FX slots: each as the SXT effect or Airwindows module of its type, its parameters
//! mapped as each module's header says, in Surge's places (docs/surge.md, section 6).

use super::Builder;
use crate::patch::FX_TYPES;

/// The effect in a slot (0 to 15, fx1 to fx16), fed from `input`: gives its sound's last module
/// and output, None where there is no effect (the slot empty, disabled, or bypassed).
pub(super) fn slot(b: &mut Builder, slot: usize, input: &(String, String)) -> Option<(String, String)> {
    let patch = b.patch;
    let kind = patch.fx(slot).kind();
    if kind <= 0 {
        return None;
    }
    let name = crate::patch::FX_SLOTS[slot];
    let type_name = FX_TYPES.get(kind as usize).copied().unwrap_or("?");
    if patch.param("fx_disable").is_some_and(|p| p.value.i() & (1 << slot) != 0) {
        b.say(format!("{name}: {type_name}, disabled in Surge, left out."));
        return None;
    }
    if patch.param("fx_bypass").is_some_and(|p| p.value.i() == 3) {
        return None;
    }
    let _ = input;
    b.say(format!("{name}: {type_name}, not made yet; left out."));
    None
}
