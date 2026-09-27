//! FOR TESTS ONLY. A module that is late and says so.

use calmsynth_dsp::delay::DelayRing;
use calmsynth_engine::{CHUNK, EngineConfig, Inputs, Module, ModuleSpec, Outputs};

/// FOR TESTS ONLY. Passes its input through `samples` samples late and declares that many
/// samples of latency, so that a patch containing it shows whether the engine compensates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestOnlyDelay {
    pub samples: usize,
}

struct TestOnlyDelayModule {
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

    fn latency(&self, _: &EngineConfig) -> usize {
        self.samples
    }

    fn memory(&self, _: &EngineConfig) -> usize {
        size_of::<TestOnlyDelayModule>()
            + DelayRing::storage_len(self.samples, CHUNK) * size_of::<f32>()
    }

    fn build(&self, _: &EngineConfig) -> Box<dyn Module> {
        let storage = vec![0.0; DelayRing::storage_len(self.samples, CHUNK)];
        Box::new(TestOnlyDelayModule {
            ring: DelayRing::new(storage.into_boxed_slice(), self.samples),
        })
    }
}

impl Module for TestOnlyDelayModule {
    fn process(&mut self, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        self.ring.write(inputs.port(0));
        let output = outputs.port(0);
        output.fill(0.0);
        self.ring.read_add(output);
    }
}
