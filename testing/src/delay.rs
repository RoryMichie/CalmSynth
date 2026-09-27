//! FOR TESTS ONLY. A module that is late and says so.

use calmsynth_dsp::delay::DelayRing;
use calmsynth_engine::{
    CHUNK, Each, EngineConfig, Module, ModuleSpec, Note, Voice, VoiceInputs, VoiceOutputs, Voicing,
};

/// FOR TESTS ONLY. Passes its input through `samples` samples late and declares that many
/// samples of latency, so that a patch containing it shows whether the engine compensates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestOnlyDelay {
    pub samples: usize,
}

struct TestOnlyDelayVoice {
    ring: DelayRing,
}

impl ModuleSpec for TestOnlyDelay {
    fn name(&self) -> &'static str {
        "test-only delay"
    }

    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        self.samples
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let storage = DelayRing::storage_len(self.samples, CHUNK) * size_of::<f32>();
        Each::<TestOnlyDelayVoice>::memory(voices) + voices * storage
    }

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Each::build(voices, || {
            let storage = vec![0.0; DelayRing::storage_len(self.samples, CHUNK)];
            TestOnlyDelayVoice {
                ring: DelayRing::new(storage.into_boxed_slice(), self.samples),
            }
        })
    }
}

impl Voice for TestOnlyDelayVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        self.ring.write(inputs.port(0));
        let output = outputs.port(0);
        output.fill(0.0);
        self.ring.read_add(output);
    }

    fn note_on(&mut self, _: bool) {
        self.ring.restart();
    }
}
