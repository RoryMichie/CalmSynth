//! The stage phaser: Serum's filter phasers, Phs 12 to Phs 48HL6-, as its code builds them
//! (reference/serum-filter.md, section 4; the arithmetic in dsp/src/stage_phaser.rs). The sound
//! goes through Serum's soft clip and an input filter, plus the last stage fed back a step late and
//! held to five sixths either way, through 2 to 8 first-order allpasses on one coefficient; mixed
//! with the sound, each pair of stages carves a notch. It runs at twice the rate, as Serum's voices
//! do. The input filters are the feedback comb's one-poles (feedback_comb.rs), none being a 1 Hz
//! blocker. The Serum import makes Serum's Phs types with it. Its voicing follows its inputs.
//!
//! Each stage's coefficient is Serum's tan(w) - 1, not the bilinear (tan(w/2) - 1) / (tan(w/2) + 1),
//! kept as Serum has it.
//!
//! Tested in dsp/src/stage_phaser.rs (with no feedback the stages pass at their level, dry and wet
//! cut a notch, finite at every input's most), testing/tests/kinds.rs (the same bits in any blocks),
//! and testing/tests/allocation.rs. Measured against Serum on one saw voice: Phs 12+, 24+, 48+,
//! 48L6+, 48H6+, and 48HL6+ within 0.1 to 1.0 dB heard and 0.6 LU; Phs 12- 0.6 to 3.9.
//!
//! Open: Phs 12- is further from Serum than the rest, 2.4 dB at a resonance of 0.9 and 3.9 driven,
//! and why is not understood.

use std::sync::Arc;

use calmsynth_dsp::feedback_comb::CombLoop;
use calmsynth_dsp::stage_phaser::{StagePhaser, StagePhaserSettings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const PHASER_FILTERS: [CombLoop; 4] = [CombLoop::Plain, CombLoop::LowPass, CombLoop::HighPass, CombLoop::Both];

/// The stage phaser.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StagePhaserFilter {
    pub frequency: f32,
    pub feedback: f32,
    pub filter: f32,
    pub dry: f32,
    pub wet: f32,
    pub stages: usize,
    pub kind: CombLoop,
}

impl Default for StagePhaserFilter {
    fn default() -> Self {
        Self { frequency: 1_000.0, feedback: 0.5, filter: 0.0, dry: 0.5, wet: 0.5, stages: 4, kind: CombLoop::Plain }
    }
}

impl StagePhaserFilter {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const FILTER: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct StagePhaserVoice {
    stages: usize,
    kind: CombLoop,
    rate: f32,
    channels: [StagePhaser; 2],
}

impl ModuleSpec for StagePhaserFilter {
    fn name(&self) -> &'static str {
        "stage phaser"
    }

    fn short_name(&self) -> &'static str {
        "stages"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "stages",
                value: SettingValue::Choice {
                    chosen: (self.stages / 2).clamp(1, 4) - 1,
                    options: options::PHASER_STAGES,
                },
            },
            Setting {
                category: "",
                name: "input filter",
                value: SettingValue::Choice {
                    chosen: PHASER_FILTERS.iter().position(|&k| k == self.kind).unwrap_or(0),
                    options: options::COMB_LOOP_FILTERS,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "stages" => changed.stages = 2 * (change.choice(options::PHASER_STAGES)? + 1),
            "input filter" => changed.kind = PHASER_FILTERS[change.choice(options::COMB_LOOP_FILTERS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            // The input filter's place, as the feedback comb's loop filter's.
            Input::parameter("filter", self.filter, Combines::Adds)
                .unit("octaves")
                .range(-12.0, 12.0)
                .nudged_by(0.5)
                .used(self.kind != CombLoop::Plain),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<StagePhaserVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || StagePhaserVoice {
            stages: self.stages,
            kind: self.kind,
            rate: config.sample_rate as f32,
            channels: [StagePhaser::new(); 2],
        })
    }
}

impl Voice for StagePhaserVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [StagePhaser::new(); 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(StagePhaserFilter::AUDIO);
        let [frequency, feedback, filter, drive, dry, wet] = [
            StagePhaserFilter::FREQUENCY,
            StagePhaserFilter::FEEDBACK,
            StagePhaserFilter::FILTER,
            StagePhaserFilter::DRIVE,
            StagePhaserFilter::DRY,
            StagePhaserFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = StagePhaserSettings {
                    frequency: frequency[at],
                    feedback: feedback[at],
                    filter: filter[at],
                    drive: drive[at],
                    dry: dry[at],
                    wet: wet[at],
                };
                out[at] = self.channels[c].next(sound[c][at], &s, self.kind, self.stages, self.rate);
            }
        }
    }
}
