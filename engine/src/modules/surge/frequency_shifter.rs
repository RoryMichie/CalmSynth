//! The frequency shifter XT: Surge XT's Frequency Shifter, every frequency of the sound moved by
//! the same number of hertz, so that harmonics stop being harmonic, through a delay with
//! feedback that shifts each echo further. Global when made, and not late (its delay is the
//! effect's own, mixed against the dry sound as Surge's is). The arithmetic is
//! calmsynth_dsp::surge::effects::frequency_shifter.
//!
//! How each control maps to Surge's stored value, for the importer:
//!
//! * shift: hertz, Surge's Left value v times 10, or times 1000 where its range is extended
//!   (Surge shows v times 10 and 1000 then too); -10,000 to 10,000 here, the extended range.
//! * right: Surge's Right, -100 to 100 percent as -1 to 1; at exactly 1 the sides are locked.
//! * delay: seconds, 2^v of Surge's Time v (-8 to 5). Surge's tempo sync of it is
//!   CalmSynth's own tempo sync setting, which every module with a time in seconds offers.
//! * feedback, mix: Surge's percent as 0 to 1.
//!
//! Tested in calmsynth_dsp and testing/tests/surge_effects.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::effects::frequency_shifter::{Controls, FrequencyShifter, LONGEST, MOST_SHIFT, SHORTEST};

use super::fx_ports::mix;
use crate::document::EditError;
use crate::module::{
    Combines, EngineConfig, Each, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange};

/// The frequency shifter XT.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SurgeFrequencyShifter {
    pub controls: Controls,
}

impl SurgeFrequencyShifter {
    pub const AUDIO: usize = 0;
    pub const SHIFT: usize = 1;
    pub const RIGHT: usize = 2;
    pub const DELAY: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const MIX: usize = 5;
}

struct ShifterVoice {
    shifter: FrequencyShifter,
    rests: Controls,
}

impl ModuleSpec for SurgeFrequencyShifter {
    fn name(&self) -> &'static str {
        "effects/surge xt/frequency shifter"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = &self.controls;
        vec![
            Input::audio("audio"),
            Input::parameter("shift", c.shift, Combines::Adds)
                .unit("Hz")
                .range(-MOST_SHIFT, MOST_SHIFT)
                .depth(-100.0, 100.0)
                .nudged_by(1.0),
            Input::parameter("right", c.right, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("delay", c.delay, Combines::Adds)
                .unit("seconds")
                .range(SHORTEST, LONGEST)
                .depth(0.0, 1.0)
                .nudged_by(0.01),
            Input::parameter("feedback", c.feedback, Combines::Adds).range(0.0, 1.0),
            mix(c.mix),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ShifterVoice>::memory(voices) + voices * FrequencyShifter::storage()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ShifterVoice {
            shifter: FrequencyShifter::new(config.sample_rate, &self.controls),
            rests: self.controls,
        })
    }
}

impl Voice for ShifterVoice {
    fn ended(&mut self) {
        self.shifter.reset(&self.rests);
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type S = SurgeFrequencyShifter;
        let sound = inputs.stereo(S::AUDIO);
        let [shift, right, delay, feedback, mix] =
            [S::SHIFT, S::RIGHT, S::DELAY, S::FEEDBACK, S::MIX].map(|port| inputs.mono(port));
        let [left, right_out] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let c = Controls {
                shift: shift[at],
                right: right[at],
                delay: delay[at],
                feedback: feedback[at],
                mix: mix[at],
            };
            let [l, r] = self.shifter.next([sound[0][at], sound[1][at]], &c);
            left[at] = l;
            right_out[at] = r;
        }
    }
}
