//! The dry wet: a dry sound and a wet one mixed, each at its own level, out = dry * dry level +
//! wet * wet level, side by side. The sound before an effect goes into the dry, the effect's into
//! the wet; both levels rest at 1 when new, from 0 to 2, and what is connected adds. Its voicing
//! follows its inputs.
//!
//! Bypassed (docs/engine/graph.md, section 6), the dry, its first sound input, goes past it
//! unchanged, so an effect made of several modules ending in one is switched off whole by one
//! bypass. The Serum import ends every effect with one, "<effect> mix", its levels on Serum's mix
//! law, and bypasses it for an effect that is off in Serum (docs/cli/import.md).
//!
//! Tested in testing/tests/kinds.rs and allocation.rs, as every kind.

use crate::module::{
    Combines, Each, EngineConfig, Input, LANES, Module, ModuleSpec, Note, Numbering, Output as OutputPort, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};

/// A dry sound and a wet one mixed, each at its own level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DryWet {
    pub dry: f32,
    pub wet: f32,
}

impl DryWet {
    /// The sound before the effect, which a bypass passes.
    pub const DRY: usize = 0;
    /// The sound after it.
    pub const WET: usize = 1;
    pub const DRY_LEVEL: usize = 2;
    pub const WET_LEVEL: usize = 3;
}

struct DryWetVoice;

impl ModuleSpec for DryWet {
    fn name(&self) -> &'static str {
        "mixing/dry wet"
    }

    fn short_name(&self) -> &'static str {
        "dry wet"
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("dry"),
            Input::audio("wet"),
            Input::parameter("dry level", self.dry, Combines::Adds).range(0.0, 2.0),
            Input::parameter("wet level", self.wet, Combines::Adds).range(0.0, 2.0),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![OutputPort::audio("audio")]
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
        Each::<DryWetVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DryWetVoice)
    }
}

impl Voice for DryWetVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (dry_level, wet_level) = (inputs.mono(DryWet::DRY_LEVEL), inputs.mono(DryWet::WET_LEVEL));
        let (dry, wet) = (inputs.stereo(DryWet::DRY), inputs.stereo(DryWet::WET));
        for ((made, dry), wet) in outputs.stereo(0).into_iter().zip(dry).zip(wet) {
            for (at, sample) in made.iter_mut().enumerate() {
                *sample = dry[at] * dry_level[at] + wet[at] * wet_level[at];
            }
        }
    }

    /// Dry left and right, wet left and right, dry level, wet level.
    fn tick(&mut self, _: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        let (dry_level, wet_level) = (inputs[4][lane], inputs[5][lane]);
        outputs[0][lane] = inputs[0][lane] * dry_level + inputs[2][lane] * wet_level;
        outputs[1][lane] = inputs[1][lane] * dry_level + inputs[3][lane] * wet_level;
    }
}
