//! The kits: modules that hold a whole way of making sound, each in a file of its own. The
//! instrument kit, an acoustic instrument of exciter, part, and body; the grand piano kit, a
//! piano by its physics, from a scale, hammers, and a soundboard; the classic FM kit, a
//! DX7-style FM synthesizer, free or under the DX7's own laws; the object-based kit, objects
//! in a room, struck, thrown, and breaking; the hologram kit, a glitch texture read out of
//! music that is never rendered; and the sound script kit, sounds of things happening, each
//! said as what happens and when, with its blueprints, scripts written already (blueprints.rs).
//!
//! Shared within: dx7.rs, the DX7's laws, which the classic FM kit plays under its DX7 laws and the
//! DX7 LFO (engine/src/modules/modulators/dx7_lfo.rs) steps by.

pub mod blueprints;
mod classic_fm;
pub mod dx7;
mod hologram;
mod instrument;
pub mod objects;
mod piano;
pub mod presets;
mod sound_script;

pub use classic_fm::{Destination, FmKit, Operator, Wave as FmWave};
pub use hologram::HologramKit;
pub use instrument::{Exciter, Instrument, InstrumentKit, KitBody, Part};
pub use objects::{LaunchMode, LauncherSettings, ObjectKit};
pub use piano::PianoKit;
pub use sound_script::{MOST_PARTS as MOST_SCRIPT_PARTS, MOST_POINTS as MOST_SCRIPT_POINTS, ScriptPart, ScriptPoint, SoundScript};
