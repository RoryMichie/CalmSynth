//! Making and changing wavetables, for the wavetable editor and the command line: a table whose
//! frames can be written by formula, harmonic by harmonic or sample by sample, sorted, copied,
//! moved, and measured; sound cut into frames, a period to each; and a table written as a file
//! other synthesizers read. And, formulas being here, the curve of an MSEG's segment and a
//! function module's function made from one.
//!
//! Nothing here knows of patches, modules, or the engine: a [`Table`] is made from a
//! [`calmsynth_dsp::wavetable::Wavetable`], changed, and made back into one.

#![forbid(unsafe_code)]

pub mod code;
pub mod curve;
pub mod formula;
pub mod history;
pub mod sound;
mod table;
pub mod units;
pub mod wav;

pub use curve::{COPIES, FUNCTION_TABLE, MEMBERS, copies, curve, function, modes};
pub use formula::{About, Formula, FormulaError};
pub use table::{Measure, SILENT, Table, TableError};
