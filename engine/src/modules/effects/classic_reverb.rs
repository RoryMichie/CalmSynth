//! The classic reverb.

use std::sync::Arc;

use calmsynth_dsp::reverb1;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};
use super::surge::{hertz, mixed, seconds};

/// The room shapes' names, Surge's.
const SHAPES: &[&str] = &["type 1", "type 2", "type 3", "type 4"];

/// Surge XT's Reverb 1: sixteen lines in a Householder network, four room shapes, a size, an
/// EQ on what comes out, and a width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverb1 {
    /// Which room shape, from 0, and the size, a multiplier of its lengths: settings, as they
    /// set the lines kept.
    pub shape: usize,
    pub size: f64,
    pub pre_delay: f32,
    pub decay: f32,
    pub damping: f32,
    pub low_cut: f32,
    pub peak_frequency: f32,
    pub peak_gain: f32,
    pub high_cut: f32,
    pub width: f32,
    pub mix: f32,
}

impl Reverb1 {
    pub const AUDIO: usize = 0;
    pub const PRE_DELAY: usize = 1;
    pub const DECAY: usize = 2;
    pub const DAMPING: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const PEAK_FREQUENCY: usize = 5;
    pub const PEAK_GAIN: usize = 6;
    pub const HIGH_CUT: usize = 7;
    pub const WIDTH: usize = 8;
    pub const MIX: usize = 9;
}

impl Default for Reverb1 {
    /// Surge's defaults: a pre-delay of 2^-4 seconds, a decay of 2, damping of 20 percent, the
    /// low cut at 110 Hz, the band flat at 440, the high cut at 72 semitones over 440 Hz, past
    /// what 48 kHz holds, and half mixed.
    fn default() -> Self {
        Self {
            shape: 0,
            size: 1.0,
            pre_delay: 0.0625,
            decay: 2.0,
            damping: 12_000.0,
            low_cut: 110.0,
            peak_frequency: 440.0,
            peak_gain: 0.0,
            high_cut: 28_000.0,
            width: 1.0,
            mix: 0.5,
        }
    }
}

struct Reverb1Voice(reverb1::Reverb1);

impl ModuleSpec for Reverb1 {
    fn name(&self) -> &'static str {
        "classic reverb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice {
                    chosen: self.shape.min(SHAPES.len() - 1),
                    options: SHAPES,
                },
            },
            Setting {
                category: "",
                name: "size",
                value: SettingValue::Number {
                    value: self.size,
                    unit: "",
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "shape" => changed.shape = change.choice(SHAPES)?,
            "size" => match change.number()? {
                size if (reverb1::LEAST_SIZE..=reverb1::MOST_SIZE).contains(&size) => changed.size = size,
                _ => return Err(EditError::OutOfRange),
            },
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            seconds("pre-delay", self.pre_delay, 0.005).depth(0.0, 0.05),
            seconds("decay", self.decay, 0.1),
            hertz("damping", self.damping, 100.0, 30_000.0),
            hertz("low cut", self.low_cut, 0.0, 20_000.0),
            hertz("peak frequency", self.peak_frequency, 20.0, 20_000.0),
            Input::parameter("peak gain", self.peak_gain, Combines::Adds)
                .unit("dB")
                .range(-48.0, 48.0)
                .nudged_by(1.0),
            hertz("high cut", self.high_cut, 20.0, 30_000.0),
            Input::parameter("width", self.width, Combines::Multiplies).range(0.0, 4.0),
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
        Each::<Reverb1Voice>::memory(voices)
            + voices * reverb1::Reverb1::storage(self.shape, self.size, config.sample_rate) * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || {
            Reverb1Voice(reverb1::Reverb1::new(self.shape, self.size, config.sample_rate))
        })
    }
}

impl Voice for Reverb1Voice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type R = Reverb1;
        let sound = inputs.stereo(R::AUDIO);
        let [pre, decay, damping, low, peak_frequency, peak_gain, high, width, mix] = [
            R::PRE_DELAY,
            R::DECAY,
            R::DAMPING,
            R::LOW_CUT,
            R::PEAK_FREQUENCY,
            R::PEAK_GAIN,
            R::HIGH_CUT,
            R::WIDTH,
            R::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = reverb1::Settings {
                pre_delay: pre[at],
                decay: decay[at],
                damping: damping[at],
                low_cut: low[at],
                peak_frequency: peak_frequency[at],
                peak_gain: peak_gain[at],
                high_cut: high[at],
                width: width[at],
            };
            let wet = self.0.next(x, &settings);
            left[at] = mixed(x[0], wet[0], mix[at]);
            right[at] = mixed(x[1], wet[1], mix[at]);
        }
    }
}
