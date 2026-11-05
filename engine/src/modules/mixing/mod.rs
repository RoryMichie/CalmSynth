//! Mixing: each a module of its own, in a file of its own. Levels (the gain, the dry wet), placing
//! (the pan, the binaural pan), the stereo field (the width, the imager, the mid side split and
//! join), clean-up (the DC blocker, the phase inverter), and what the host sends in (the host input). None keeps a line or a note of its own
//! beyond what its arithmetic needs, and every one but the host input follows its inputs' voicing.

mod binaural_pan;
mod dc_blocker;
mod dry_wet;
mod gain;
mod host_input;
mod imager;
mod mid_side;
mod pan;
mod phase_inverter;
mod width;

pub use binaural_pan::BinauralPan;
pub use dc_blocker::DcBlocker;
pub use dry_wet::DryWet;
pub use gain::Gain;
pub(crate) use gain::GainVoice;
pub use host_input::{HOST_INPUT_CHANNELS_TAKEN, HOST_INPUT_PORTS, HostInputSignals};
pub use imager::Imager;
pub use mid_side::{MidSideJoin, MidSideSplit};
pub use pan::Pan;
pub use phase_inverter::PhaseInverter;
pub use width::Width;

/// The dry sound and the wet mixed by `mix`, held from 0 to 1: dry * (1 - mix) + wet * mix.
#[inline(always)]
pub(crate) fn mixed(dry: f32, wet: f32, mix: f32) -> f32 {
    let m = mix.clamp(0.0, 1.0);
    dry * (1.0 - m) + wet * m
}
