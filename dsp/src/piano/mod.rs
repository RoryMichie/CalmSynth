//! A grand piano by its physics, for the piano kit (engine/src/modules/kits/piano.rs): strings
//! that are a scale's, struck by hammers that are masses and felts, ending on a bridge that is a
//! point of a soundboard, which is a plate heard by a pair of microphones. Everything is in SI
//! units, so that how loud a key is, how long it rings, and where it is heard all come of the
//! same few numbers, and none of them is set key by key.
//!
//! It follows Bank, Zambon, and Fontana's modal piano (IEEE Transactions on Audio, Speech, and
//! Language Processing, 2010) in its plan: every string a bank of modes, a hammer that feels the
//! strings, the strings' motion along themselves, and a soundboard that only radiates, what it
//! does to the strings being in the strings' own modes. Where theirs is fitted to a measured
//! piano, this one is worked out: the scale by a maker's rules ([`scale`]), the soundboard as a
//! plate ([`board`]), and the strings' decays, their two rates and their beats, from the plate's
//! admittance at the bridge by way of the modes of a note's strings joined there ([`strings`],
//! [`eigen`]).
//!
//! * [`scale`]: each key's strings and hammer, and the tuning.
//! * [`board`]: the soundboard's modes, the bridge's admittance, and what a microphone hears.
//! * [`eigen`]: the eigenvectors of a small complex symmetric matrix.
//! * [`strings`]: a note's strings as modes, and the voice a hammer plays.
//! * [`bank`]: the soundboard ringing, driven at the bridge and heard.
//!
//! Tested in each file, and together in [`tests`]: a note's partials where the scale has them,
//! its two decays, a blow longer and duller for a soft note, the hammer's own momentum, and the
//! board heard where the key is.
//!
//! Open: the felt has no hysteresis (Stulov's), which a real one has; the board is a rectangle
//! resting on its edges, with no ribs, rim, or lid, and is heard from above only; the bridge is
//! driven at eight places, not at every key's own; a string's motion along itself is given to the
//! bridge by one number for every frequency; there are no duplex strings.

pub mod bank;
pub mod board;
pub mod eigen;
pub mod scale;
pub mod strings;

#[cfg(test)]
mod tests;
