//! The envelope (Electra X): Electra X's envelope, attack, hold, decay, sustain, and release, each
//! curved by its shape as Electra's are. The arithmetic is calmsynth_dsp::electra::envelope, which
//! says what was measured; here are the module's ports.
//!
//! Its times are in seconds, where Electra's controls run 0 to 1 on an exponential law to 21
//! seconds (calmsynth_dsp::electra::envelope::seconds, which an import uses). It opens with the key
//! and its gate input together, as CalmSynth's own envelope does, and a key taken over by a new
//! note attacks again from where it is.
//!
//! Tested in dsp/src/electra/envelope.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::envelope::{Controls, ElectraEnvelope};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's envelope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraEnvelopeModule {
    pub controls: Controls,
}

impl ElectraEnvelopeModule {
    pub const GATE: usize = 0;
    pub const ATTACK: usize = 1;
    pub const HOLD: usize = 2;
    pub const DECAY: usize = 3;
    pub const SUSTAIN: usize = 4;
    pub const RELEASE: usize = 5;
    pub const SHAPE: usize = 6;
}

impl Default for ElectraEnvelopeModule {
    fn default() -> Self {
        Self { controls: Controls::default() }
    }
}

struct EnvelopeVoice {
    envelope: ElectraEnvelope,
    heard: Gate,
    gate_was: bool,
    again: bool,
}

impl ModuleSpec for ElectraEnvelopeModule {
    fn name(&self) -> &'static str {
        "envelope (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        let time = |name, rest: f32| {
            Input::parameter(name, rest, Combines::Adds).unit("seconds").range(0.0, 21.0).depth(0.0, 0.1).nudged_by(0.01)
        };
        let c = self.controls;
        vec![
            Input::gate("gate", 1.0, Combines::Multiplies),
            time("attack", c.attack),
            time("hold", c.hold),
            time("decay", c.decay),
            Input::parameter("sustain", c.sustain, Combines::Adds).depth(0.0, 0.25).nudged_by(0.05),
            time("release", c.release),
            Input::parameter("shape", c.shape, Combines::Adds).nudged_by(0.05),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::mono("level", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<EnvelopeVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || EnvelopeVoice {
            envelope: ElectraEnvelope::new(config.sample_rate),
            heard: Gate::default(),
            gate_was: false,
            again: false,
        })
    }
}

impl Voice for EnvelopeVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type E = ElectraEnvelopeModule;
        let heard = inputs.mono(E::GATE);
        let level = outputs.mono(0);
        for at in 0..level.len() {
            self.heard.hear(heard[at]);
            let gate = note.gate && self.heard.open;
            if gate && (!self.gate_was || self.again) {
                self.envelope.attack();
                self.again = false;
            } else if !gate && self.gate_was {
                self.envelope.release();
            }
            self.gate_was = gate;
            let c = Controls {
                attack: inputs.mono(E::ATTACK)[at],
                hold: inputs.mono(E::HOLD)[at],
                decay: inputs.mono(E::DECAY)[at],
                sustain: inputs.mono(E::SUSTAIN)[at],
                release: inputs.mono(E::RELEASE)[at],
                shape: inputs.mono(E::SHAPE)[at],
            };
            level[at] = self.envelope.next(&c);
        }
    }

    fn note_on(&mut self, _: bool) {
        self.again = true;
    }

    fn holds(&self) -> bool {
        !self.envelope.idle()
    }
}
