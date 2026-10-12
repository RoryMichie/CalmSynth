//! The reverb module, over dsp's feedback delay network, and Serum's hall and plate.

use std::sync::Arc;

use calmsynth_dsp::hall::{Hall, HallSettings, LONGEST_PRE_DELAY};
use calmsynth_dsp::plate::{Plate, PlateSettings, DEEPEST, LONGEST_SIZE};
use calmsynth_dsp::reverb::{self, LEAST_SIZE, MOST_SIZE};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// A reverb whose decay is the seconds it takes to fall 60 dB (Rory, 29 September 2026: feedback
/// as a decay time), low down, with the top's own, never longer; a pre-delay; motion, from 0 to
/// 1, how far its lines swing; and a mix. Its size, from 0.25 to 2, is a setting, as it sets the
/// lengths of its lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverb {
    pub decay: f32,
    pub top_decay: f32,
    pub pre_delay: f32,
    pub motion: f32,
    pub mix: f32,
    pub size: f64,
}

impl Reverb {
    pub const AUDIO: usize = 0;
    pub const DECAY: usize = 1;
    pub const TOP_DECAY: usize = 2;
    pub const PRE_DELAY: usize = 3;
    pub const MOTION: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for Reverb {
    fn default() -> Self {
        Self {
            decay: 2.5,
            top_decay: 0.8,
            pre_delay: 0.02,
            motion: 0.3,
            mix: 0.3,
            size: 1.0,
        }
    }
}

struct ReverbVoice(reverb::Reverb);

impl ModuleSpec for Reverb {
    fn name(&self) -> &'static str {
        "reverb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "size",
            value: SettingValue::Number {
                value: self.size,
                unit: "",
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "size" => match change.number()? {
                size if (LEAST_SIZE..=MOST_SIZE).contains(&size) => {
                    Ok(Arc::new(Self { size, ..*self }))
                }
                _ => Err(EditError::OutOfRange),
            },
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let seconds = |name, rest, nudge| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 1.0)
                .nudged_by(nudge)
        };
        vec![
            Input::audio("audio"),
            seconds("decay", self.decay, 0.1),
            seconds("top decay", self.top_decay, 0.1),
            seconds("pre-delay", self.pre_delay, 0.005).depth(0.0, 0.05),
            Input::parameter("motion", self.motion, Combines::Adds),
            Input::parameter("mix", self.mix, Combines::Adds),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<ReverbVoice>::memory(voices)
            + voices * reverb::Reverb::storage(self.size, config.sample_rate) * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || {
            ReverbVoice(reverb::Reverb::new(self.size, config.sample_rate))
        })
    }
}

impl Voice for ReverbVoice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Reverb::AUDIO);
        let [decay, top, pre, motion, mix] = [
            Reverb::DECAY,
            Reverb::TOP_DECAY,
            Reverb::PRE_DELAY,
            Reverb::MOTION,
            Reverb::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = reverb::Settings {
                decay: decay[at],
                top_decay: top[at],
                pre_delay: pre[at],
                motion: motion[at],
            };
            let wet = self.0.next(x, &settings);
            let m = mix[at].clamp(0.0, 1.0);
            left[at] = x[0] * (1.0 - m) + wet[0] * m;
            right[at] = x[1] * (1.0 - m) + wet[1] * m;
        }
    }
}

/// Serum's reverb in its Hall mode (dsp/src/hall.rs): the two sides summed into a pre-delay,
/// filtered, through five combs a side and six allpasses, and crossed by the width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HallReverb {
    pub size: f32,
    pub pre_delay: f32,
    pub damping: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub width: f32,
    pub dry: f32,
    pub wet: f32,
}

impl HallReverb {
    pub const AUDIO: usize = 0;
    pub const SIZE: usize = 1;
    pub const PRE_DELAY: usize = 2;
    pub const DAMPING: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const HIGH_CUT: usize = 5;
    pub const WIDTH: usize = 6;
    pub const DRY: usize = 7;
    pub const WET: usize = 8;
}

impl Default for HallReverb {
    fn default() -> Self {
        Self {
            size: 0.8,
            pre_delay: 0.0,
            damping: 0.2,
            low_cut: 60.0,
            high_cut: 8_000.0,
            width: 1.0,
            dry: 1.0,
            wet: 0.25,
        }
    }
}

struct HallVoice(Hall);

impl ModuleSpec for HallReverb {
    fn name(&self) -> &'static str {
        "hall reverb"
    }

    fn short_name(&self) -> &'static str {
        "hall"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("size", self.size, Combines::Adds).range(0.0, 1.0),
            Input::parameter("pre-delay", self.pre_delay, Combines::Adds)
                .unit("seconds")
                .range(0.0, LONGEST_PRE_DELAY.into())
                .depth(0.0, 0.05),
            Input::parameter("damping", self.damping, Combines::Adds).range(0.0, 1.0),
            Input::parameter("low cut", self.low_cut, Combines::Adds).unit("Hz").range(0.0, 22_050.0),
            Input::parameter("high cut", self.high_cut, Combines::Adds).unit("Hz").range(0.0, 22_050.0),
            Input::parameter("width", self.width, Combines::Adds).range(0.0, 1.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<HallVoice>::memory(voices) + voices * Hall::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || HallVoice(Hall::new(config.sample_rate)))
    }
}

impl Voice for HallVoice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(HallReverb::AUDIO);
        let [size, pre, damping, low, high, width, dry, wet] = [
            HallReverb::SIZE,
            HallReverb::PRE_DELAY,
            HallReverb::DAMPING,
            HallReverb::LOW_CUT,
            HallReverb::HIGH_CUT,
            HallReverb::WIDTH,
            HallReverb::DRY,
            HallReverb::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = HallSettings {
                size: size[at],
                pre_delay: pre[at],
                damping: damping[at],
                low_cut: low[at],
                high_cut: high[at],
                width: width[at],
            };
            let out = self.0.next(x, &settings);
            left[at] = dry[at] * x[0] + wet[at] * out[0];
            right[at] = dry[at] * x[1] + wet[at] * out[1];
        }
    }
}

/// Serum's reverb in its Plate mode (dsp/src/plate.rs): each side through two shelves and three
/// swept allpasses, and a short line back into the other side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlateReverb {
    pub size: f32,
    pub decay: f32,
    pub low_cut: f32,
    pub low_gain: f32,
    pub high_cut: f32,
    pub high_gain: f32,
    pub rate: f32,
    pub depth: f32,
    pub dry: f32,
    pub wet: f32,
}

impl PlateReverb {
    pub const AUDIO: usize = 0;
    pub const SIZE: usize = 1;
    pub const DECAY: usize = 2;
    pub const LOW_CUT: usize = 3;
    pub const LOW_GAIN: usize = 4;
    pub const HIGH_CUT: usize = 5;
    pub const HIGH_GAIN: usize = 6;
    pub const RATE: usize = 7;
    pub const DEPTH: usize = 8;
    pub const DRY: usize = 9;
    pub const WET: usize = 10;
}

impl Default for PlateReverb {
    fn default() -> Self {
        Self {
            size: 0.06,
            decay: 2.0,
            low_cut: 90.0,
            low_gain: 0.0,
            high_cut: 3_330.0,
            high_gain: -6.0,
            rate: 0.5,
            depth: 0.0005,
            dry: 1.0,
            wet: 0.25,
        }
    }
}

struct PlateVoice(Plate);

impl ModuleSpec for PlateReverb {
    fn name(&self) -> &'static str {
        "plate reverb"
    }

    fn short_name(&self) -> &'static str {
        "plate"
    }

    fn inputs(&self) -> Vec<Input> {
        let seconds = |name, rest: f32, most: f32| {
            Input::parameter(name, rest, Combines::Adds).unit("seconds").range(0.0, most.into())
        };
        vec![
            Input::audio("audio"),
            seconds("size", self.size, LONGEST_SIZE).depth(0.0, 0.05),
            seconds("decay", self.decay, 200.0).depth(0.0, 1.0),
            Input::parameter("low cut", self.low_cut, Combines::Adds).unit("Hz").range(10.0, 20_000.0),
            Input::decibels("low cut gain", self.low_gain).range(-48.0, 24.0),
            Input::parameter("high cut", self.high_cut, Combines::Adds).unit("Hz").range(10.0, 20_000.0),
            Input::decibels("high cut gain", self.high_gain).range(-48.0, 24.0),
            Input::parameter("rate", self.rate, Combines::Adds).unit("Hz").range(0.0, 20.0),
            seconds("depth", self.depth, DEEPEST).depth(0.0, 0.001),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<PlateVoice>::memory(voices) + voices * Plate::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || PlateVoice(Plate::new(config.sample_rate)))
    }
}

impl Voice for PlateVoice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(PlateReverb::AUDIO);
        let [size, decay, low, low_gain, high, high_gain, rate, depth, dry, wet] = [
            PlateReverb::SIZE,
            PlateReverb::DECAY,
            PlateReverb::LOW_CUT,
            PlateReverb::LOW_GAIN,
            PlateReverb::HIGH_CUT,
            PlateReverb::HIGH_GAIN,
            PlateReverb::RATE,
            PlateReverb::DEPTH,
            PlateReverb::DRY,
            PlateReverb::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = PlateSettings {
                size: size[at],
                decay: decay[at],
                low_cut: low[at],
                low_gain: low_gain[at],
                high_cut: high[at],
                high_gain: high_gain[at],
                rate: rate[at],
                depth: depth[at],
            };
            let out = self.0.next(x, &settings);
            left[at] = dry[at] * x[0] + wet[at] * out[0];
            right[at] = dry[at] * x[1] + wet[at] * out[1];
        }
    }
}
