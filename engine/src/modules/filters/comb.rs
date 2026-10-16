//! The comb.

use std::sync::Arc;

use calmsynth_dsp::line::Line;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};
use crate::modules::delays::{lines_memory, samples};

/// A comb filter: the sound fed back through a delay of one period of its pitch, which follows
/// the note in semitones, or with no key tracking its frequency in hertz, each trip losing what
/// makes it fall 60 dB in its decay (Rory's T60 for what resonates). Positive, it rings at the
/// pitch and every harmonic; negative, the feedback turned over, at the odd harmonics of half
/// the pitch, an octave down and hollow. Its lowest note is a setting, as it sets its line.
///
/// Its form rings, the line alone heard, `z^-D / (1 - s g z^-D)`; or is a flange, Serum's comb
/// and flange, which are one filter (Rory nulled them, 6 October 2026, and
/// reference/serum-static-filters.md has it measured): the sound and the line together,
/// `0.5 / (1 + g) * (1 + s z^-D) / (1 - s g z^-D)`, zeros on the unit circle under the poles, so
/// that between the peaks it cuts to nothing, and with no decay it is a feed-forward comb of
/// half the sound and half its echo. Either is mixed with the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comb {
    pub pitch: f32,
    pub frequency: f32,
    pub decay: f32,
    pub mix: f32,
    pub negative: bool,
    pub flange: bool,
    /// Whether its pitch follows the keyboard; if not, its frequency is played.
    pub tracking: bool,
    pub lowest: f32,
}

impl Comb {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const DECAY: usize = 3;
    pub const MIX: usize = 4;
}

impl Default for Comb {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            frequency: 220.0,
            decay: 0.5,
            mix: 0.5,
            negative: false,
            flange: false,
            tracking: true,
            lowest: 20.0,
        }
    }
}

struct CombVoice {
    lines: [Line; 2],
    rate: f32,
    negative: bool,
    flange: bool,
    tracking: bool,
}

impl ModuleSpec for Comb {
    fn name(&self) -> &'static str {
        "comb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "form",
                value: SettingValue::Choice {
                    chosen: usize::from(self.flange),
                    options: options::COMB_FORMS,
                },
            },
            Setting {
                category: "",
                name: "negative",
                value: SettingValue::Switch(self.negative),
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Switch(self.tracking),
            },
            Setting {
                category: "",
                name: "lowest",
                value: SettingValue::Number {
                    value: f64::from(self.lowest),
                    unit: "Hz",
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
            "form" => changed.flange = change.choice(options::COMB_FORMS)? == 1,
            "negative" => changed.negative = change.switch()?,
            "key tracking" => changed.tracking = change.switch()?,
            "lowest" => match change.number()? {
                hertz if (5.0..=1000.0).contains(&hertz) => changed.lowest = hertz as f32,
                _ => return Err(EditError::OutOfRange),
            },
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0).used(self.tracking),
            Input::frequency("frequency", self.frequency).used(!self.tracking),
            Input::parameter("decay", self.decay, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.5)
                .nudged_by(0.05),
            Input::parameter("mix", self.mix, Combines::Adds),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<CombVoice>::memory(voices)
            + voices * lines_memory(1.0 / f64::from(self.lowest), config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = samples(1.0 / f64::from(self.lowest), config);
        Each::build(numbering.count, || CombVoice {
            lines: [Line::new(longest), Line::new(longest)],
            rate: config.sample_rate as f32,
            negative: self.negative,
            flange: self.flange,
            tracking: self.tracking,
        })
    }
}

impl Voice for CombVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Comb::AUDIO);
        // In hertz, the map having taken the pitch from semitones.
        let pitch = inputs.stereo(if self.tracking { Comb::PITCH } else { Comb::FREQUENCY });
        let decay = inputs.mono(Comb::DECAY);
        let mix = inputs.mono(Comb::MIX);
        let sign = if self.negative { -1.0 } else { 1.0 };
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let line = &mut self.lines[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let period = (self.rate / pitch[channel][at].max(1.0)).clamp(2.0, line.longest());
                let seconds = decay[at].clamp(0.001, 1000.0);
                let gain = libm::powf(10.0, -3.0 * period / (self.rate * seconds));
                let wet = line.read(period - 1.0);
                let x = sound[channel][at];
                let fed = x + sign * gain * wet;
                line.push(fed);
                let made = if self.flange { 0.5 / (1.0 + gain) * (fed + sign * wet) } else { wet };
                let m = mix[at].clamp(0.0, 1.0);
                *out = x * (1.0 - m) + made * m;
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
    }
}
