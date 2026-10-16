//! The voice sum: where each voice ends and all the voices are added together. Everything before
//! it runs once for each note, everything after once for the whole instrument, so shared effects
//! such as a reverb go after it. Every patch has one, and it cannot be inserted, deleted, or
//! replaced; its kind is "summed voices", as a patch file has it. Its voicing is per voice and
//! fixed, and its output counts as one signal: a follow module after it is global, and a per-voice
//! module fed from it hears the sum in every voice.
//!
//! It is a gain for every voice, with the gain's ports and voice (engine/src/modules/mixing/gain.rs):
//! out = audio * amplitude * 10^(dB / 20). A new one rests at an amplitude of 1; the starting
//! patch rests it at 0.25, so that four notes together cannot pass full scale.
//!
//! Sound that is already one signal (from a global module, a follower settled global, another
//! sum, or a kit's whole half) connected to its audio is added once, as it is, whatever voices
//! sound: handed to every voice to be summed again it would be as many times louder as there are
//! voices, and step down as they end. `Document::connections_played` plays each such connection as
//! one from the same output to everything the sum feeds, in the way of the sum's own connection;
//! the patch keeps the connection as made. So the sum's amplitude and dB do not touch such sound
//! (a gain of its own before the sum shapes it), it sounds with no key held, and a gain set global
//! between per-voice modules gives the sum one signal, a chord its notes added together.
//!
//! Tested in testing/tests/voices.rs (`a_chord_is_the_sum_of_its_notes`,
//! `sound_for_all_voices_into_the_sum_is_added_once_whatever_is_played`,
//! `a_gain_told_to_be_global_before_the_sum_gives_one_signal_which_the_sum_adds_once`),
//! testing/tests/gestures.rs (`a_whole_half_goes_into_the_voice_sum_and_is_added_once`), and
//! testing/tests/document.rs (`the_output_and_the_summed_voices_are_what_they_are`,
//! `what_comes_after_the_summed_voices_is_global`); its dB, shared with the gain, in signals.rs
//! and rests.rs.

use crate::module::{
    Each, EngineConfig, Input, Module, ModuleSpec, Numbering,
    Output as OutputPort, Voicing,
};
use crate::modules::mixing::{Gain, GainVoice};

/// Where the voices are summed: a gain for every voice, whose output is all the sounding voices
/// added together. It is the end of the voice, and what comes after it is global.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SummedVoices {
    /// What the amplitude of each voice rests at.
    pub amplitude: f32,
}

impl SummedVoices {
    /// The sound.
    pub const AUDIO: usize = Gain::AUDIO;
    /// The amplitude.
    pub const AMPLITUDE: usize = Gain::AMPLITUDE;
    /// The dB.
    pub const DB: usize = Gain::DB;
}

impl ModuleSpec for SummedVoices {
    fn name(&self) -> &'static str {
        "summed voices"
    }

    fn short_name(&self) -> &'static str {
        "voice sum"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn inputs(&self) -> Vec<Input> {
        Gain { amplitude: self.amplitude }.ports()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn sums_voices(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<GainVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || GainVoice)
    }
}
