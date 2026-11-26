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
//! What cannot be worked out was set against one real piano: close recordings of a Yamaha C5,
//! the Salamander grand (Alexander Holm, CC BY 3.0), its A0, C2, C4, C6, and C7 at four
//! loudnesses. From them come how readily the bridge moves and how that changes along it
//! (`board::Design::mobility`), how much of a treble string's force reaches the board
//! (`board::Design::reach`), the strings' own losses, how far a note's strings are out of tune
//! with one another, how much of the bridge's motion is across the board, and how loud the
//! direct sound and the knocks are. Beside those recordings, close microphones and a moderate
//! blow:
//!
//! * the level of C4 over its first six seconds is within 5 dB at every second, and within 3
//!   but at the second; C2 within 6 over its first four; C6 within 5 over its first two; C7 within
//!   2 at a third of a second, 12 too loud at one, and gone sooner after; A0 falls as fast from a
//!   third of a second on, having fallen 6 dB more before it;
//! * C4's first ten partials are each within 4 dB, but the third and the fifth, 10 and 8 over;
//!   C2's fundamental is 15 dB over;
//! * beside C4, C2 is as loud, C6 3 dB louder than the Yamaha's and C7 as loud, and A0 4 quieter;
//! * the two sides are about as alike at C2, C4, and C6, their correlation 0.2 to 0.8 where the
//!   Yamaha's is 0.1 to 0.5, and less alike at A0 and C7, -0.4 where the Yamaha's are 0.75 and
//!   0.36.
//!
//! * [`scale`]: each key's strings and hammer, and the tuning.
//! * [`board`]: the soundboard's modes, the bridge's admittance, and what a microphone hears.
//! * [`eigen`]: the eigenvectors of a small complex symmetric matrix.
//! * [`strings`]: a note's strings as modes, and the voice a hammer plays.
//! * [`bank`]: the soundboard ringing, driven at the bridge and heard.
//! * [`sympathetic`]: the strings nobody struck, ringing with the bridge where no damper holds them.
//!
//! Tested in each file, and together in [`tests`]: a note's partials where the scale has them,
//! its two decays, a blow longer and duller for a soft note, the hammer's own momentum, and the
//! board heard where the key is.
//!
//! Open: the felt has no hysteresis (Stulov's), which a real one has; the board is a rectangle
//! resting on its edges, its ribs only a stiffness one way, with no rim or lid, and is heard
//! from above only; the bridge is driven at eight places, not at every key's own; a string's
//! motion along itself is given to the bridge by one number for every frequency; there are no
//! duplex strings; A0 falls 10 dB in its first second where the Yamaha's falls 4; and it is set
//! against one piano, heard by measurements and not yet by ear.

pub mod bank;
pub mod board;
pub mod eigen;
pub mod scale;
pub mod strings;
pub mod sympathetic;

#[cfg(test)]
mod tests;
