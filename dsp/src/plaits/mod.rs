//! Mutable Instruments' Plaits, as Surge XT builds it for its Twist oscillator: ported from Surge's
//! fork of Emilie Gillet's eurorack code (github.com/surge-synthesizer/eurorack, plaits/ and stmlib/,
//! MIT licence; CREDITS.md, section 4). Plaits runs at 48 kHz in blocks of up to 24 samples; Surge
//! calls it a sample or four at a time and resamples what it makes to its own rate
//! (surge/twist.rs).
//!
//! The voice (voice.rs) holds one of the sixteen engines Surge's Twist offers, its decay envelope
//! and low pass gate, and turns what the engine makes into 16-bit samples as Plaits' DAC would have
//! them. The engines are in engines/; what they share is here and in oscillators.rs, stmlib.rs,
//! and the generated tables of resources.rs.
//!
//! Where it differs from Plaits:
//!
//! * Each voice has its own random stream (stmlib.rs says why).
//! * Plaits lets all its engines share one 16 KiB buffer, so that an engine chosen after another
//!   finds the other's leavings in its delay lines; here each engine has buffers of its own and a
//!   voice makes only the engine it is set to.
//! * Where Plaits reads a table or an array past its end (it does at the very top of some
//!   controls), these read its last entry.

pub mod engines;
pub mod fx;
pub mod oscillators;
pub mod physical;
pub mod resources;
pub mod stmlib;
pub mod voice;

/// Plaits' sample rate.
pub const SAMPLE_RATE: f32 = 48_000.0;
/// a0: A0's frequency as a share of the rate, (440 / 8) / 48000.
pub const A0: f32 = (440.0 / 8.0) / SAMPLE_RATE;
/// The most samples a block, and the block size Plaits' envelopes are counted in.
pub const MAX_BLOCK_SIZE: usize = 24;
pub const BLOCK_SIZE: usize = 12;

/// Plaits' NoteToFrequency: a MIDI note as a share of the rate.
#[inline]
pub fn note_to_frequency(midi_note: f32) -> f32 {
    let note = stmlib::constrain(midi_note - 9.0, -128.0, 127.0);
    A0 * 0.25 * stmlib::semitones_to_ratio(note)
}

/// C's conversion of a float to an unsigned 32-bit integer as x86-64 compilers make it: by way of
/// a 64-bit integer, keeping the low 32 bits, so that a negative or too large value wraps.
#[inline(always)]
pub fn to_u32(x: f32) -> u32 {
    (x as i64) as u32
}

/// The state of an engine's trigger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Low,
    RisingEdge,
    Unpatched,
    UnpatchedAutotrigged,
}

impl Trigger {
    /// `trigger & TRIGGER_UNPATCHED`.
    #[inline]
    pub fn unpatched(self) -> bool {
        matches!(self, Self::Unpatched | Self::UnpatchedAutotrigged)
    }

    /// `trigger & TRIGGER_RISING_EDGE`.
    #[inline]
    pub fn rising(self) -> bool {
        matches!(self, Self::RisingEdge | Self::UnpatchedAutotrigged)
    }
}

/// EngineParameters.
#[derive(Clone, Copy, Debug)]
pub struct EngineParameters {
    pub trigger: Trigger,
    pub note: f32,
    pub timbre: f32,
    pub morph: f32,
    pub harmonics: f32,
    pub accent: f32,
}

/// PostProcessingSettings: the gains of the two outputs, negative where a limiter is wanted, and
/// whether the engine envelopes its own sound.
#[derive(Clone, Copy, Debug)]
pub struct PostProcessing {
    pub out_gain: f32,
    pub aux_gain: f32,
    pub already_enveloped: bool,
}

/// A Plaits engine.
pub trait Engine: Send {
    /// Init: back to the state Plaits starts an engine in, without allocating.
    fn init(&mut self);
    fn reset(&mut self);
    /// The speech engine's prosody and speed; nothing for the others.
    fn set_prosody_amount(&mut self, _amount: f32) {}
    fn set_speed(&mut self, _speed: f32) {}
    /// Renders `out.len()` samples (as many as `aux.len()`, at most [`MAX_BLOCK_SIZE`]).
    fn render(&mut self, parameters: &EngineParameters, out: &mut [f32], aux: &mut [f32], already_enveloped: &mut bool);
}
