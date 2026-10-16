//! The delay: the sound heard again, so many seconds later, and nothing more: no feedback, no
//! mix. For echoes with feedback and a mix, the echo; for loops of one's own, a delay inside a
//! cycle of the patch, its feedback and filters built from other modules. Its voicing follows its
//! inputs, and it has no latency.
//!
//! Each channel is a calmsynth_dsp::line::Line, read between samples by the Catmull-Rom cubic,
//! which passes through every sample, so a whole delay reads the sample exactly and moving the
//! time bends the pitch as tape does. How long it keeps is a setting rather than an input because
//! it sizes the lines, which are allocated when the module is built.
//!
//! Tested in testing/tests/effects.rs: `the_impulse_is_one_sample` and
//! `a_delay_is_its_time_late`, half a second late to the sample; the line itself in
//! dsp/src/line.rs.

use std::sync::Arc;

use calmsynth_dsp::line::Line;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, LANES, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange};
use super::lines::{kept, lines_memory, samples, seconds_setting};

/// A delay. Its time, in seconds, may differ between the channels, and is held from one sample to
/// the longest; a NaN time reads as one sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delay {
    pub time: f32,
    /// Seconds the delay keeps, and so the longest its time may be.
    pub longest: f64,
}

impl Delay {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
}

struct DelayVoice {
    lines: [Line; 2],
    rate: f32,
}

impl ModuleSpec for Delay {
    fn name(&self) -> &'static str {
        "delay"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![seconds_setting("longest", self.longest)]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "longest" => Ok(Arc::new(Self {
                longest: kept(change)?,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("time", self.time, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.01)
                .nudged_by(0.01),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<DelayVoice>::memory(voices) + voices * lines_memory(self.longest, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = samples(self.longest, config);
        Each::build(numbering.count, || DelayVoice {
            lines: [Line::new(longest), Line::new(longest)],
            rate: config.sample_rate as f32,
        })
    }
}

impl Voice for DelayVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Delay::AUDIO);
        let time = inputs.stereo(Delay::TIME);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let line = &mut self.lines[channel];
            for ((out, &x), &seconds) in heard.iter_mut().zip(sound[channel]).zip(time[channel]) {
                line.push(x);
                // Pushed first, a delay of one reads the sample before: so a time of nothing is
                // one sample.
                *out = line.read(seconds * self.rate);
            }
        }
    }

    /// Sound left and right, time left and right.
    fn tick(&mut self, _: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        for (channel, out) in outputs.iter_mut().enumerate().take(2) {
            let line = &mut self.lines[channel];
            line.push(inputs[channel][lane]);
            out[lane] = line.read(inputs[2 + channel][lane] * self.rate);
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
    }
}
