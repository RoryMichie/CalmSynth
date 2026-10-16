//! The kits: modules that hold a whole way of making sound, each in a file of its own. The
//! instrument kit, an acoustic instrument of exciter, part, and body; and the classic FM kit, a
//! DX7-style FM synthesizer, free or under the DX7's own laws.
//!
//! Shared within: dx7.rs, the DX7's laws, which the classic FM kit plays under its DX7 laws and the
//! DX7 LFO (engine/src/modules/modulators/dx7_lfo.rs) steps by.

mod classic_fm;
pub mod dx7;
mod instrument;

pub use classic_fm::{Destination, FmKit, Operator, Wave as FmWave};
pub use instrument::{Exciter, Instrument, InstrumentKit, KitBody, Part};
