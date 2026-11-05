//! The digital ladder: Serum's MG filters as its code builds them (reference/serum-filter.md,
//! section 4; the arithmetic in dsp/src/digital_ladder.rs). The early digital copy of the Moog
//! ladder: four one-poles in a loop fed back from the last to the first a step late, with a
//! ceiling on the loop's input where the analogue ladder has its saturation. The sound meets
//! Serum's soft clip first, as the Chamberlin filter's does, and the ladder runs at four steps a
//! sample. The Serum import makes MG Low 6, 12, 18, and 24 with it. Its voicing follows its inputs.
//!
//! As the feedback rises the passband falls by one more than the feedback and a peak grows a
//! little below the cutoff; at 4 it rings on by itself and the ceiling holds it. The step of delay
//! in the feedback is what makes it a digital ladder; the ladder filter (ladder.rs) solves its loop.
//!
//! Tested in dsp/src/digital_ladder.rs (a low sine passes whole, each stage's slope, the passband
//! at a feedback of 3, a held ring at 4.5), testing/tests/kinds.rs (the same bits in any blocks),
//! and testing/tests/allocation.rs. Measured against Serum on one saw voice, MG Low 6, 12, and 24:
//! within 0.1 to 0.6 dB heard at cutoffs, resonances to full, Var, and drives to 0.6; 1.0 to 1.6
//! at full drive and a resonance of 0.9.
//!
//! Open: Serum's way from its doubled rate back to the host's is not read; the averaging is the
//! Chamberlin filter's stand-in.

use std::sync::Arc;

use calmsynth_dsp::digital_ladder::{DigitalLadder, DigitalLadderResponse};

use super::{tracked, tracking_setting};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const DIGITAL_LADDER_RESPONSES: [DigitalLadderResponse; 4] = [
    DigitalLadderResponse::LowPass6,
    DigitalLadderResponse::LowPass12,
    DigitalLadderResponse::LowPass18,
    DigitalLadderResponse::LowPass24,
];

/// The digital ladder.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DigitalLadderFilter {
    /// Which stage is heard, the first to the fourth, 6 to 24 dB an octave; the feedback goes round
    /// all four.
    pub response: DigitalLadderResponse,
    pub cutoff: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for DigitalLadderFilter {
    fn default() -> Self {
        Self { response: DigitalLadderResponse::LowPass24, cutoff: 1_000.0, feedback: 0.0, tracking: 0.0 }
    }
}

impl DigitalLadderFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DRIVE: usize = 3;
    pub const LEVEL: usize = 4;
}

struct DigitalLadderVoice {
    response: DigitalLadderResponse,
    tracking: f64,
    period: f32,
    channels: [DigitalLadder; 2],
}

impl ModuleSpec for DigitalLadderFilter {
    fn name(&self) -> &'static str {
        "filters/serum/mg ladder"
    }

    fn short_name(&self) -> &'static str {
        "MG ladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: DIGITAL_LADDER_RESPONSES.iter().position(|&r| r == self.response).unwrap_or(3),
                    options: options::DIGITAL_LADDER_RESPONSES,
                },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => {
                changed.response = DIGITAL_LADDER_RESPONSES[change.choice(options::DIGITAL_LADDER_RESPONSES)?]
            }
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
            // A plain multiplier, 4 where it rings on: Serum's resonance knob is a quarter of it.
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 5.0).nudged_by(0.25),
            // The gain into the soft clip, Serum's drive knob d being (1 + d)^4; and after it, into
            // the ladder.
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::decibels("level", 0.0).range(-24.0, 24.0),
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
        Each::<DigitalLadderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DigitalLadderVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [DigitalLadder::new(); 2],
        })
    }
}

impl Voice for DigitalLadderVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [DigitalLadder::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(DigitalLadderFilter::AUDIO);
        let cutoff = inputs.stereo(DigitalLadderFilter::CUTOFF);
        let feedback = inputs.mono(DigitalLadderFilter::FEEDBACK);
        let drive = inputs.mono(DigitalLadderFilter::DRIVE);
        let level = inputs.mono(DigitalLadderFilter::LEVEL);
        let scale = tracked(note, self.tracking);
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(
                self.response,
                audio[channel],
                cutoff[channel],
                scale,
                feedback,
                drive,
                level,
                self.period,
                made,
            );
        }
    }
}
