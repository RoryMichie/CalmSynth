//! The saturating ladder: a four-pole low pass in the Moog manner, Serum's German LP as its code
//! builds it (reference/serum-filter.md, section 4; the arithmetic in
//! dsp/src/saturating_ladder.rs). Teemu Voipio's cheap nonlinear zero-delay ladder, each stage's
//! gain bent by tanh of its own state, the loop solved at once, so it stays in tune with its
//! resonance. The sound comes through Serum's drive and soft clip first. The Serum import makes
//! German LP with it. Its voicing follows its inputs.
//!
//! Serum runs it once a voice sample at twice the rate; here it takes two steps a sample on the
//! same input, brought back to the rate as the Chamberlin filter brings its pairs.
//!
//! Tested in dsp/src/saturating_ladder.rs (the approximant, the passband and slope, a ring at full
//! feedback held finite, finite under fast sweeps), testing/tests/kinds.rs (the same bits in any
//! blocks), and testing/tests/allocation.rs.
//!
//! Open: Serum's way from its doubled rate back to the host's is not read; the averaging is the
//! Chamberlin filter's stand-in.

use std::sync::Arc;

use calmsynth_dsp::saturating_ladder::SaturatingLadder;

use super::{tracked, tracking_setting};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange};

/// The saturating ladder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaturatingLadderFilter {
    /// Held to a quarter of the rate, where its coefficient is 1, as Serum holds it at half its
    /// doubled rate.
    pub cutoff: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for SaturatingLadderFilter {
    fn default() -> Self {
        Self { cutoff: 1_000.0, feedback: 0.0, tracking: 0.0 }
    }
}

impl SaturatingLadderFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DRIVE: usize = 3;
    pub const DRY: usize = 4;
    pub const WET: usize = 5;
}

struct SaturatingLadderVoice {
    tracking: f64,
    period: f32,
    channels: [SaturatingLadder; 2],
}

impl ModuleSpec for SaturatingLadderFilter {
    fn name(&self) -> &'static str {
        "filters/serum/german lp"
    }

    fn short_name(&self) -> &'static str {
        "German LP"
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
            // Serum's resonance is 4.4444 times its knob.
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 5.0).nudged_by(0.25),
            // Into the soft clip; Serum's knob d is (1 + d)^4.
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            // The sound as it came, before the clip.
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
        Each::<SaturatingLadderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SaturatingLadderVoice {
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [SaturatingLadder::new(); 2],
        })
    }
}

impl Voice for SaturatingLadderVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [SaturatingLadder::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(SaturatingLadderFilter::AUDIO);
        let cutoff = inputs.stereo(SaturatingLadderFilter::CUTOFF);
        let [feedback, drive, dry, wet] = [
            SaturatingLadderFilter::FEEDBACK,
            SaturatingLadderFilter::DRIVE,
            SaturatingLadderFilter::DRY,
            SaturatingLadderFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let scale = tracked(note, self.tracking);
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(
                audio[channel],
                cutoff[channel],
                scale,
                feedback,
                drive,
                dry,
                wet,
                self.period,
                made,
            );
        }
    }
}
