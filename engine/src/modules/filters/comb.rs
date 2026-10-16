//! The comb: the sound fed back through a delay of one period of its pitch, so that it rings at
//! the pitch and every harmonic; negative, the feedback turned over, at the odd harmonics of half
//! the pitch, an octave down and hollow. It follows the note, or plays a frequency in hertz with
//! key tracking off. Its voicing follows its inputs.
//!
//! Its feedback is a decay time, the T60, and not a gain, as for everything that resonates here.
//! Its form rings, the line alone heard, or is a flange, the sound and the line together. The
//! flange is Serum's comb and flange, which are one filter, measured from Serum's renders in
//! reference/serum-static-filters.md, section 2: a feed-forward and a feedback comb at one period
//! of the cutoff, with a dry level of 0.5 / (1 + g); Serum's resonance knob at 80 percent is a g
//! of about 0.80, its law below that not measured. With the shortest decay the flange is the
//! plain feed-forward comb of half the sound and half its echo, so no third form is needed.
//!
//! Tested in testing/tests/effects.rs: an impulse rings a period apart, each repeat g times the
//! last and turned over when negative; the flange's half the sound then half its echo; and
//! without key tracking, the first echo where its frequency puts it.

use std::sync::Arc;

use calmsynth_dsp::line::Line;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};
use crate::modules::effects::lines::{lines_memory, samples};

/// A comb filter. Its lowest note is a setting, from 5 to 1000 Hz, as it sets how long a line
/// each voice keeps: a lower lowest costs memory.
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
                // D, the period in samples, and g, the gain a trip that falls 60 dB in the decay.
                let period = (self.rate / pitch[channel][at].max(1.0)).clamp(2.0, line.longest());
                let seconds = decay[at].clamp(0.001, 1000.0);
                let gain = libm::powf(10.0, -3.0 * period / (self.rate * seconds));
                // Read between samples by the Catmull-Rom cubic.
                let wet = line.read(period - 1.0);
                let x = sound[channel][at];
                let fed = x + sign * gain * wet;
                line.push(fed);
                // Rings, z^-D / (1 - s g z^-D); or a flange, 0.5 / (1 + g) * (1 + s z^-D) / (1 - s g z^-D),
                // its zeros on the unit circle under its poles, so that between its peaks it cuts to
                // nothing. The dry scale keeps those notches infinitely deep; its peaks are then at
                // 1 / (1 - g^2), about 9 dB at g = 0.8.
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
