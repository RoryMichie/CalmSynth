//! FOR TESTS ONLY. A module that is late and says so.

use calmsynth_dsp::delay::DelayRing;
use std::sync::Arc;

use calmsynth_engine::settings::{Setting, SettingChange, SettingValue};
use calmsynth_engine::{
    CHUNK, Each, EditError, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output,
    Voice, VoiceInputs, VoiceOutputs, Voicing,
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

    /// How late, so that a saved patch keeps it.
    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "samples",
            value: SettingValue::Whole {
                value: self.samples as i64,
                least: 0,
                most: 1 << 20,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match (name, change) {
            ("samples", SettingChange::Whole(samples)) => Ok(Arc::new(Self {
                samples: *samples as usize,
            })),
            _ => Err(EditError::NoSuchSetting),
        }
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

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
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
