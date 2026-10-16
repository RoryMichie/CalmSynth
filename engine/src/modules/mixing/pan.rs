//! The pan: sound moved to the left or the right by turning the other side down, a balance and not
//! an equal-power pan. At 0 both sides are as they are, at -1 the left alone is heard, at 1 the
//! right alone; the centre is 0 dB on both sides, and a sound panned fully is as loud on its side
//! as at the centre. The parameter has two channels, the left of the sound turned down by the left
//! of the pan and the right by the right, so a stereo modulation may move the sides apart. Its
//! voicing follows its inputs. To place a sound by time and tone, as a head hears it, there is the
//! binaural pan (binaural_pan.rs).
//!
//! Tested in testing/tests/signals.rs: the other side turned down, each side following its own
//! channel of the parameter.

use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output as OutputPort,
    Voice, VoiceInputs, VoiceOutputs, Voicing,
};

/// Moves sound to the left or the right by turning the other side down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pan {
    /// What the parameter rests at: -1 is the left alone, 0 both as they are, 1 the right alone.
    pub pan: f32,
}

impl Pan {
    /// The sound.
    pub const AUDIO: usize = 0;
    /// The parameter.
    pub const PAN: usize = 1;
}

struct PanVoice;

impl ModuleSpec for Pan {
    fn name(&self) -> &'static str {
        "pan"
    }

    fn short_name(&self) -> &'static str {
        "pan"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("pan", self.pan, Combines::Adds).range(-1.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PanVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || PanVoice)
    }
}

impl Voice for PanVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [pan_left, pan_right] = inputs.stereo(Pan::PAN);
        let [heard_left, heard_right] = inputs.stereo(Pan::AUDIO);
        let [left, right] = outputs.stereo(0);
        // left = sound left * (1 - clamp(pan left, 0, 1)), right = sound right * (1 + clamp(pan
        // right, -1, 0)): moving right only turns the left down, and moving left the right.
        for (sample, (&heard, &pan)) in left.iter_mut().zip(heard_left.iter().zip(pan_left)) {
            *sample = heard * (1.0 - pan.clamp(0.0, 1.0));
        }
        for (sample, (&heard, &pan)) in right.iter_mut().zip(heard_right.iter().zip(pan_right)) {
            *sample = heard * (1.0 + pan.clamp(-1.0, 0.0));
        }
    }
}
