//! The gain: the sound times an amplitude and a level in dB, out = sound * amplitude * 10^(dB / 20).
//!
//! The amplitude is a plain multiplier that can rest at 0, silence, which no number of dB can, so
//! it is where an envelope goes: what is connected to it multiplies, so an envelope there shapes
//! the sound. The dB are where a player says how loud: what is connected adds, in dB, so a
//! modulation from -6 to 6 dB does what a player expects. The dB input is mapped (`Input::decibels`,
//! docs/engine/modulation.md): as a pitch's sum is in semitones and its module is given hertz, the
//! module is given the gain the dB are, by calmsynth_dsp::decibels::gain; so what multiplies the dB
//! scales that gain, down to silence, as it would the amplitude. A new gain, amplitude 1 and 0 dB,
//! leaves the sound as it is, to the bit. Its voicing follows its inputs.
//!
//! The summed voices, where every patch's voices end, have the same ports and the same arithmetic
//! (`SummedVoices` in engine/src/modules/core/voice_sum.rs, through `ports` and `GainVoice`). Doing next to nothing,
//! it costs about 1 ns a sample a voice (the sprawl stress patch, docs/engine/performance.md).
//!
//! Tested in testing/tests/signals.rs (envelopes multiplying the amplitude and the dB, a sine
//! adding dB, to the bit) and testing/tests/rests.rs (dB heard on top of the amplitude; dB set
//! while playing move evenly in dB, in any blocks and as the reference).

use crate::module::{
    Combines, Each, EngineConfig, Input, LANES, Module, ModuleSpec, Note, Numbering, Output as OutputPort, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// Multiplies sound by its amplitude and its dB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gain {
    /// What the amplitude rests at: 1 leaves the sound as it is, and 0 is silence.
    pub amplitude: f32,
}

impl Gain {
    /// The sound.
    pub const AUDIO: usize = 0;
    /// The amplitude.
    pub const AMPLITUDE: usize = 1;
    /// The dB, which rests at 0.
    pub const DB: usize = 2;

    pub(crate) fn ports(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("amplitude", self.amplitude, Combines::Multiplies).range(0.0, 2.0),
            // Named for its unit, so it has none to be said after it.
            Input::decibels("dB", 0.0).unit("").range(-60.0, 24.0).depth(-6.0, 6.0),
        ]
    }
}

pub(crate) struct GainVoice;

impl ModuleSpec for Gain {
    fn name(&self) -> &'static str {
        "mixing/gain"
    }

    fn short_name(&self) -> &'static str {
        "gain"
    }

    fn own_inputs(&self) -> Vec<Input> {
        self.ports()
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    /// The sound times an amplitude of exactly 0 is 0, whatever the sound.
    fn silences(&self) -> Vec<(usize, usize)> {
        vec![(Gain::AMPLITUDE, Gain::AUDIO)]
    }

    fn pure(&self) -> bool {
        true
    }

    fn ticks(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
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

impl Voice for GainVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let amplitude = inputs.mono(Gain::AMPLITUDE);
        // The dB as the gain they are, by the input's map: at 0 dB exactly 1, which leaves every
        // bit of the sound as it is.
        let trim = inputs.mono(Gain::DB);
        let heard = inputs.stereo(Gain::AUDIO);
        for (made, heard) in outputs.stereo(0).into_iter().zip(heard) {
            let gained = made.iter_mut().zip(heard).zip(amplitude).zip(trim);
            for (((sample, &heard), &amplitude), &trim) in gained {
                *sample = heard * amplitude * trim;
            }
        }
    }

    /// Sound left and right, amplitude, dB as the gain they are.
    fn tick(&mut self, _: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        let (amplitude, trim) = (inputs[2][lane], inputs[3][lane]);
        outputs[0][lane] = inputs[0][lane] * amplitude * trim;
        outputs[1][lane] = inputs[1][lane] * amplitude * trim;
    }
}
