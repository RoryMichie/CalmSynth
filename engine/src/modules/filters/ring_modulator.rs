//! The ring modulator.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::{Ringing, soft_clip};

use crate::document::EditError;
use crate::module::{
    CHUNK,
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// Serum's Ring Mod and Ring Modx2 (dsp/src/chamberlin.rs, `Ringing`): the sound through
/// Serum's drive and soft clip, times a sine that the filter's stage rings at the frequency, or
/// times two, the second an interval away.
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
        "ring modulator"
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
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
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

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("frequency", self.frequency, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("interval", self.interval, Combines::Adds).unit("octaves").range(-12.0, 12.0).used(self.two),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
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
            [RingModulator::INTERVAL, RingModulator::DRIVE, RingModulator::DRY, RingModulator::WET].map(|port| inputs.mono(port));
        let scale = if self.tracking == 0.0 { 1.0 } else { (note.frequency / 440.0).powf(self.tracking) as f32 };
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
