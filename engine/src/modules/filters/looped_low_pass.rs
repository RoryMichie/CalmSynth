//! The looped low pass: a low pass whose output comes back round to its input through two short
//! delays, Serum's French LP as its code builds it (reference/serum-filter.md, section 4; the loop
//! in dsp/src/chamberlin.rs, `LoopedLowPass`). Serum's saturating state-variable stage, 12 dB an
//! octave, its low held by the soft clip and fed back through two lines a little under half and a
//! third of the cutoff's period long, each softened by a one-pole on the stage's frequency, times
//! the feedback. The returning sound thickens the resonance and adds a hollow colour that follows
//! the cutoff. The Serum import makes French LP with it. Its voicing follows its inputs.
//!
//! Its cutoff and Q are the Chamberlin filter's; the lines' lengths follow the cutoff.
//!
//! Tested in dsp/src/chamberlin.rs (a low sine passes ten times louder than a high one, finite and
//! held within 2 at full feedback and drive), testing/tests/kinds.rs (the same bits in any blocks),
//! and testing/tests/allocation.rs. Measured against Serum on the init patch's saw at C3, cutoffs
//! 0.3 to 0.7, resonances 0 and 0.6, and Vars 0 to 1: within 0.0 to 0.4 dB heard.
//!
//! Open: Serum's way from its doubled rate back to the host's is not read; the averaging is the
//! Chamberlin filter's stand-in.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::LoopedLowPass;

use super::{tracked, tracking_setting};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// The looped low pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopedLowPassFilter {
    pub cutoff: f32,
    pub q: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for LoopedLowPassFilter {
    fn default() -> Self {
        Self { cutoff: 1_000.0, q: std::f32::consts::FRAC_1_SQRT_2, feedback: 0.5, tracking: 0.0 }
    }
}

impl LoopedLowPassFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct LoopedLowPassVoice {
    tracking: f64,
    period: f32,
    channels: [LoopedLowPass; 2],
}

impl ModuleSpec for LoopedLowPassFilter {
    fn name(&self) -> &'static str {
        "filters/serum/french lp"
    }

    fn short_name(&self) -> &'static str {
        "French LP"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![tracking_setting(self.tracking)]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0),
            // Held to 0.2 or more, as Serum holds Var.
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 1.0),
            // Into both soft clips; Serum's knob d is (1 + d)^4.
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            // The clipped sound.
            Input::parameter("dry", 0.0, Combines::Adds),
            Input::parameter("wet", 1.0, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<LoopedLowPassVoice>::memory(voices) + voices * 2 * LoopedLowPass::bytes()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || LoopedLowPassVoice {
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [LoopedLowPass::new(), LoopedLowPass::new()],
        })
    }
}

impl Voice for LoopedLowPassVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(LoopedLowPassFilter::AUDIO);
        let cutoff = inputs.stereo(LoopedLowPassFilter::CUTOFF);
        let [q, feedback, drive, dry, wet] = [
            LoopedLowPassFilter::Q,
            LoopedLowPassFilter::FEEDBACK,
            LoopedLowPassFilter::DRIVE,
            LoopedLowPassFilter::DRY,
            LoopedLowPassFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let scale = tracked(note, self.tracking);
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(
                audio[channel],
                cutoff[channel],
                scale,
                q,
                drive,
                feedback,
                dry,
                wet,
                self.period,
                made,
            );
        }
    }
}
