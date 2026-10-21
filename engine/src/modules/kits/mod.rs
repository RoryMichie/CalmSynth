//! The kits: modules that hold a whole way of making sound, each in a file of its own. The
//! instrument kit, an acoustic instrument of exciter, part, and body; the classic FM kit, a
//! DX7-style FM synthesizer, free or under the DX7's own laws; and the object-based kit, objects
//! in a room, struck, thrown, and breaking.
//!
//! Shared within: dx7.rs, the DX7's laws, which the classic FM kit plays under its DX7 laws and the
//! DX7 LFO (engine/src/modules/modulators/dx7_lfo.rs) steps by.

mod classic_fm;
pub mod dx7;
mod instrument;
pub mod objects;
pub mod presets;

pub use classic_fm::{Destination, FmKit, Operator, Wave as FmWave};
pub use instrument::{Exciter, Instrument, InstrumentKit, KitBody, Part};
pub use objects::{LaunchMode, LauncherSettings, ObjectKit};
