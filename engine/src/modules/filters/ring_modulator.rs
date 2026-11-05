//! The ring modulator: the sound multiplied by a sine, Serum's Ring Mod and Ring Modx2 as its
//! code builds them (reference/serum-filter.md, section 4). The sine is the Chamberlin filter's
//! stage at a damping of -0.1 with nothing coming in, ringing up of itself until its saturation
//! holds it, so it is steady and smooth (dsp/src/chamberlin.rs, `Ringing`, which starts it struck
//! so that it is at its own level within a few cycles); with two rings the sound is multiplied by
//! a second as well, an interval away. The sound comes through Serum's drive and soft clip first:
//!
//! ```text
//! x = clip(input drive)
//! out = dry x + wet x r1 (r2)
//! ```
//!
//! The Serum import makes Ring Mod and Ring Modx2 with it. A new one rings once at 440 Hz. Its
//! voicing follows its inputs.
//!
//! Tested in dsp/src/chamberlin.rs (a ring at 440 Hz holds one level and crosses zero rising 440
//! times a second), testing/tests/kinds.rs (the same bits in any blocks), and
//! testing/tests/allocation.rs.
//!
//! Open: Serum's stage runs to half its doubled rate, the host's whole rate; here a ring is held to
//! 0.48 of the host's, so a second ring pushed past that is lower than Serum's.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::{Ringing, soft_clip};

use super::{tracked, tracking_setting};
use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The ring modulator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingModulator {
    pub frequency: f32,
    pub interval: f32,
    pub two: bool,
    pub tracking: f64,
}

impl Default for RingModulator {
    fn default() -> Self {
        Self { frequency: 440.0, interval: 0.0, two: false, tracking: 0.0 }
    }
}

impl RingModulator {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const INTERVAL: usize = 2;
    pub const DRIVE: usize = 3;
    pub const DRY: usize = 4;
    pub const WET: usize = 5;
}

struct RingVoice {
    two: bool,
    tracking: f64,
    period: f32,
    rings: [[Ringing; 2]; 2],
    first: [f32; CHUNK],
    second: [f32; CHUNK],
    above: [f32; CHUNK],
}

impl ModuleSpec for RingModulator {
    fn name(&self) -> &'static str {
        "effects/ring modulator"
    }

    fn short_name(&self) -> &'static str {
        "ring"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "rings",
                value: SettingValue::Choice { chosen: usize::from(self.two), options: options::RINGS },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "rings" => changed.two = change.choice(options::RINGS)? == 1,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("frequency", self.frequency, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            // The second ring above the first. Serum's Var is 10.666 (2 Var - 1).
            Input::parameter("interval", self.interval, Combines::Adds)
                .unit("octaves")
                .range(-12.0, 12.0)
                .used(self.two),
            // Into the soft clip; Serum's knob d is (1 + d)^4.
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            // The clipped sound, and it times the rings: Serum's wet is twice its mix.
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
        Each::<RingVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || RingVoice {
            two: self.two,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            rings: [[Ringing::new(); 2]; 2],
            first: [0.0; CHUNK],
            second: [0.0; CHUNK],
            above: [0.0; CHUNK],
        })
    }
}

impl Voice for RingVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.rings = [[Ringing::new(); 2]; 2];
        self.first.fill(0.0);
        self.second.fill(0.0);
        self.above.fill(0.0);
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(RingModulator::AUDIO);
        let frequency = inputs.stereo(RingModulator::FREQUENCY);
        let [interval, drive, dry, wet] =
            [RingModulator::INTERVAL, RingModulator::DRIVE, RingModulator::DRY, RingModulator::WET]
                .map(|port| inputs.mono(port));
        let scale = tracked(note, self.tracking);
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            // A chunk at a time, so the rings' scratch is never short.
            let mut from = 0;
            while from < made.len() {
                let n = (made.len() - from).min(CHUNK);
                let span = from..from + n;
                let [ring, other] = &mut self.rings[channel];
                ring.run(&frequency[channel][span.clone()], scale, self.period, &mut self.first[..n]);
                if self.two {
                    for at in 0..n {
                        self.above[at] = frequency[channel][from + at] * libm::exp2f(interval[from + at]);
                    }
                    other.run(&self.above[..n], scale, self.period, &mut self.second[..n]);
                }
                for at in 0..n {
                    let i = from + at;
                    let x = soft_clip(audio[channel][i] * drive[i]);
                    let times = if self.two { self.first[at] * self.second[at] } else { self.first[at] };
                    made[i] = dry[i] * x + wet[i] * x * times;
                }
                from += n;
            }
        }
    }
}
