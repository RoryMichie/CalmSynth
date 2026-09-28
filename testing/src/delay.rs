//! FOR TESTS ONLY. A module that is late and says so.

use calmsynth_dsp::delay::DelayRing;
use calmsynth_engine::{
    CHUNK, Each, EngineConfig, Input, Module, ModuleSpec, Note, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};

/// FOR TESTS ONLY. Passes sound through `samples` samples late and declares that many samples
/// of latency, so that a patch containing it shows whether the engine compensates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TestOnlyDelay {
    pub samples: usize,
}

struct TestOnlyDelayVoice {
    rings: [DelayRing; 2],
}

impl TestOnlyDelay {
    fn storage(&self) -> usize {
        DelayRing::storage_len(self.samples, CHUNK)
    }
}

impl ModuleSpec for TestOnlyDelay {
    fn name(&self) -> &'static str {
        "test-only delay"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        self.samples
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<TestOnlyDelayVoice>::memory(voices) + voices * 2 * self.storage() * size_of::<f32>()
    }

    fn build(&self, _: &EngineConfig, voices: usize) -> Box<dyn Module> {
        Each::build(voices, || TestOnlyDelayVoice {
            rings: [(); 2].map(|()| {
                DelayRing::new(vec![0.0; self.storage()].into_boxed_slice(), self.samples)
            }),
        })
    }
}

impl Voice for TestOnlyDelayVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let channels = inputs.stereo(0).into_iter().zip(outputs.stereo(0));
        for (ring, (heard, made)) in self.rings.iter_mut().zip(channels) {
            ring.write(heard);
            made.fill(0.0);
            ring.read_add(made);
        }
    }

    fn note_on(&mut self, _: bool) {
        self.rings.iter_mut().for_each(DelayRing::restart);
    }
}
