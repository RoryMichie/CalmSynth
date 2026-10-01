//! Effects with no line of their own to keep, or one per note: a plucked string, a phaser, stereo
//! width, a distortion, and a bit crusher.

use std::sync::Arc;

use calmsynth_dsp::crossover::{Section, warped};
use calmsynth_dsp::decibels;
use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::shaper::{self, Shaper};
use calmsynth_dsp::string::KarplusStrong;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::Decibels;
use crate::settings::{Setting, SettingChange, SettingValue, options};

#[inline(always)]
fn mixed(dry: f32, wet: f32, mix: f32) -> f32 {
    let m = mix.clamp(0.0, 1.0);
    dry * (1.0 - m) + wet * m
}

// ── The string ──

/// A string after Karplus and Strong, made stiff (calmsynth_dsp::string), rung by the sound put
/// into it: a burst of noise or a short pulse through an envelope plucks or strikes it; a steady
/// sound bows it. Its pitch follows the note, in semitones from it; it falls 60 dB in its decay,
/// in seconds, at its fundamental, and in its top decay at 4 kHz; and its inharmonicity, B,
/// stretches its partials sharp as a stiff string's are. Its lowest note is a setting, as it
/// sets the line it keeps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringResonator {
    pub pitch: f32,
    pub decay: f32,
    pub top_decay: f32,
    pub inharmonicity: f32,
    /// The lowest note it can play, in hertz.
    pub lowest: f32,
}

impl StringResonator {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const DECAY: usize = 2;
    pub const TOP_DECAY: usize = 3;
    pub const INHARMONICITY: usize = 4;
}

impl Default for StringResonator {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            decay: 2.0,
            top_decay: 0.5,
            inharmonicity: 0.0,
            lowest: 20.0,
        }
    }
}

struct StringVoice {
    strings: [KarplusStrong; 2],
    /// Whether the right string is the left, having heard the same in every bit since it was
    /// built; while it is, only the left is run, and its sound copied.
    alike: bool,
}

impl ModuleSpec for StringResonator {
    fn name(&self) -> &'static str {
        "string"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "lowest",
            value: SettingValue::Number {
                value: f64::from(self.lowest),
                unit: "Hz",
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "lowest" => match change.number()? {
                hertz if (5.0..=1000.0).contains(&hertz) => Ok(Arc::new(Self {
                    lowest: hertz as f32,
                    ..*self
                })),
                _ => Err(EditError::OutOfRange),
            },
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0),
            Input::parameter("decay", self.decay, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 1.0)
                .nudged_by(0.1),
            Input::parameter("top decay", self.top_decay, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.5)
                .nudged_by(0.05),
            Input::parameter("inharmonicity", self.inharmonicity, Combines::Adds)
                .range(0.0, 0.1)
                .depth(0.0, 0.001)
                .nudged_by(0.0001),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let longest = KarplusStrong::longest(self.lowest, config.sample_rate as f32);
        Each::<StringVoice>::memory(voices)
            + voices * 2 * calmsynth_dsp::line::Line::storage_len(longest) * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, || StringVoice {
            strings: [
                KarplusStrong::new(self.lowest, rate),
                KarplusStrong::new(self.lowest, rate),
            ],
            alike: true,
        })
    }
}

impl Voice for StringVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(StringResonator::AUDIO);
        // The pitch arrives in hertz, the map having taken it from semitones.
        let pitch = inputs.stereo(StringResonator::PITCH);
        let decay = inputs.mono(StringResonator::DECAY);
        let top = inputs.mono(StringResonator::TOP_DECAY);
        let inharmonicity = inputs.mono(StringResonator::INHARMONICITY);
        // The two sides alike, as a mono pluck makes them, the left is run and copied; the
        // first time they differ, the right takes up the left's state and goes its own way.
        let alike = crate::modules::same(sound[0], sound[1]) && crate::modules::same(pitch[0], pitch[1]);
        if self.alike && !alike {
            let [left, right] = &mut self.strings;
            right.copy_from(left);
            self.alike = false;
        }
        let channels = if self.alike { 1 } else { 2 };
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate().take(channels) {
            let string = &mut self.strings[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                *out = string.next(
                    sound[channel][at],
                    pitch[channel][at],
                    decay[at],
                    top[at],
                    inharmonicity[at],
                );
            }
        }
        if self.alike {
            let [left, right] = outputs.stereo(0);
            right.copy_from_slice(left);
        }
    }
}

// ── The phaser ──

/// A phaser: the sound through so many first-order allpasses, 2 to 12, a setting, whose
/// frequency sweeps from low to high and back in equal steps of octaves at the rate, fed back by
/// the feedback, from -0.95 to 0.95, and mixed with the sound; at a mix of a half, the notches
/// are deepest. The right channel's sweep is a quarter of a cycle behind the left's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phaser {
    pub rate: f32,
    pub low: f32,
    pub high: f32,
    pub feedback: f32,
    pub mix: f32,
    pub stages: usize,
}

impl Phaser {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const LOW: usize = 2;
    pub const HIGH: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const MIX: usize = 5;
    const MOST_STAGES: usize = 12;
}

impl Default for Phaser {
    fn default() -> Self {
        Self {
            rate: 0.3,
            low: 200.0,
            high: 3000.0,
            feedback: 0.4,
            mix: 0.5,
            stages: 4,
        }
    }
}

struct PhaserVoice {
    /// Each stage's integrator, a channel each; and each channel's last output, fed back.
    states: [[f32; Phaser::MOST_STAGES]; 2],
    back: [f32; 2],
    stages: usize,
    phase: f64,
    period: f64,
}

impl ModuleSpec for Phaser {
    fn name(&self) -> &'static str {
        "phaser"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "stages",
            value: SettingValue::Whole {
                value: self.stages as i64,
                least: 2,
                most: Self::MOST_STAGES as i64,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "stages" => Ok(Arc::new(Self {
                stages: change.whole(2, Self::MOST_STAGES as i64)? as usize,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let hertz = |name, rest| {
            Input::parameter(name, rest, Combines::Multiplies).unit("Hz")
        };
        vec![
            Input::audio("audio"),
            hertz("rate", self.rate),
            hertz("low", self.low).nudged_by(10.0),
            hertz("high", self.high).nudged_by(100.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PhaserVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || PhaserVoice {
            states: [[0.0; Phaser::MOST_STAGES]; 2],
            back: [0.0; 2],
            stages: self.stages,
            phase: 0.0,
            period: 1.0 / config.sample_rate,
        })
    }
}

impl Voice for PhaserVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Phaser::AUDIO);
        let [rate, low, high, feedback, mix] =
            [Phaser::RATE, Phaser::LOW, Phaser::HIGH, Phaser::FEEDBACK, Phaser::MIX]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let period = self.period as f32;
        for at in 0..sound[0].len() {
            let (lo, hi) = (low[at].max(1.0), high[at].max(1.0));
            let back = feedback[at].clamp(-0.95, 0.95);
            let mut out = [0.0; 2];
            for channel in 0..2 {
                let swing = 0.5
                    + 0.5
                        * libm::sin(std::f64::consts::TAU * (self.phase - 0.25 * channel as f64))
                            as f32;
                let hertz = lo * libm::powf(hi / lo, swing);
                let g = warped(hertz, period);
                let a = g / (1.0 + g);
                let x = sound[channel][at];
                let mut s = x + back * self.back[channel];
                for state in &mut self.states[channel][..self.stages] {
                    // A first-order allpass: twice the one-pole low pass less what went in.
                    let v = (s - *state) * a;
                    let lowpassed = v + *state;
                    *state = lowpassed + v;
                    s = 2.0 * lowpassed - s;
                }
                self.back[channel] = s;
                out[channel] = mixed(x, s, mix[at]);
            }
            left[at] = out[0];
            right[at] = out[1];
            self.phase += f64::from(rate[at]) * self.period;
            self.phase -= self.phase.floor();
        }
    }
}

// ── Width ──

/// Stereo width by mid and side: the side, half the difference of the two channels, is scaled by
/// the width, 0 for mono, 1 as it was, 2 twice as wide; and below the mono-below frequency, by a
/// Butterworth high pass of 12 dB an octave on the side, the bass is made mono. A mono-below of
/// nothing leaves the side whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Width {
    pub width: f32,
    pub mono_below: f32,
}

impl Width {
    pub const AUDIO: usize = 0;
    pub const WIDTH: usize = 1;
    pub const MONO_BELOW: usize = 2;
}

struct WidthVoice {
    section: Section,
    period: f32,
}

impl ModuleSpec for Width {
    fn name(&self) -> &'static str {
        "width"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("width", self.width, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("mono below", self.mono_below, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 100.0)
                .nudged_by(10.0),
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
        Each::<WidthVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || WidthVoice {
            section: Section::default(),
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

impl Voice for WidthVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(Width::AUDIO);
        let width = inputs.mono(Width::WIDTH);
        let below = inputs.mono(Width::MONO_BELOW);
        let [left, right] = outputs.stereo(0);
        for at in 0..l.len() {
            let (mid, mut side) = (0.5 * (l[at] + r[at]), 0.5 * (l[at] - r[at]));
            if below[at] > 0.0 {
                side = self.section.high_pass(side, warped(below[at], self.period));
            }
            side *= width[at];
            left[at] = mid + side;
            right[at] = mid - side;
        }
    }
}

// ── Distortion ──

/// A waveshaper: the sound times the gain its drive is, the drive being in dB and added to by
/// what is connected (Rory, 2 October 2026), through a shape, soft (tanh), hard (held at 1),
/// fold (sin, folding back past 1), or lopsided (tanh moved by the bias, for even harmonics),
/// antialiased by its antiderivative, and mixed with the sound. A shape makes harmonics far above
/// half the rate, which fold back as tones that are no harmonic of anything, so it is oversampled,
/// 4 times to begin with (Rory, 30 September 2026: an algorithm that leans on oversampling may
/// have its own), a setting from none to 8 times; the sound is mixed in at the higher rate too,
/// so that dry and wet pass the same filters. It is late by a few samples, not declared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Distortion {
    pub shape: shaper::Shape,
    /// Where the drive rests, in dB.
    pub drive: f32,
    pub bias: f32,
    pub mix: f32,
    pub oversampling: Factor,
}

const FACTORS: [Factor; 4] = [Factor::One, Factor::Two, Factor::Four, Factor::Eight];

impl Distortion {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const BIAS: usize = 2;
    pub const MIX: usize = 3;
}

const SHAPES: [shaper::Shape; 4] = [
    shaper::Shape::Soft,
    shaper::Shape::Hard,
    shaper::Shape::Fold,
    shaper::Shape::Lopsided,
];

struct DistortionVoice {
    shape: shaper::Shape,
    factor: Factor,
    channels: [Shaper; 2],
    oversamplers: [Oversampler; 2],
    drive: Decibels,
}

impl ModuleSpec for Distortion {
    fn name(&self) -> &'static str {
        "distortion"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice {
                    chosen: SHAPES.iter().position(|&s| s == self.shape).unwrap_or(0),
                    options: options::DISTORTIONS,
                },
            },
            Setting {
                category: "",
                name: "oversampling",
                value: SettingValue::Choice {
                    chosen: FACTORS.iter().position(|&f| f == self.oversampling).unwrap_or(0),
                    options: options::OVERSAMPLING,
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
            "shape" => changed.shape = SHAPES[change.choice(options::DISTORTIONS)?],
            "oversampling" => {
                changed.oversampling = FACTORS[change.choice(options::OVERSAMPLING)?]
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("drive", self.drive, Combines::Adds)
                .unit("dB")
                .range(-24.0, 36.0)
                .depth(0.0, 6.0)
                .nudged_by(1.0),
            Input::parameter("bias", self.bias, Combines::Adds)
                .range(-1.0, 1.0)
                .used(self.shape == shaper::Shape::Lopsided),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<DistortionVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DistortionVoice {
            shape: self.shape,
            factor: self.oversampling,
            channels: [Shaper::new(); 2],
            oversamplers: [Oversampler::new(); 2],
            drive: Decibels::new(),
        })
    }
}

impl Voice for DistortionVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Distortion::AUDIO);
        let [db, bias, mix] = [Distortion::DRIVE, Distortion::BIAS, Distortion::MIX]
            .map(|port| inputs.mono(port));
        let steady = self.drive.steady(db);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let shaper = &mut self.channels[channel];
            let oversampler = &mut self.oversamplers[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let drive = steady.unwrap_or_else(|| decibels::gain(db[at]));
                let (bias, mix, shape) = (bias[at], mix[at], self.shape);
                *out = oversampler.run(self.factor, sound[channel][at], |x| {
                    mixed(x, shaper.next(shape, x * drive, bias), mix)
                });
            }
        }
    }
}

// ── The bit crusher ──

/// Fewer bits: each sample rounded to the nearest of 2^bits steps from -1 to 1, the bits an input
/// that need not be whole, so it may sweep; mixed with the sound. For a lower rate, sample and
/// hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crusher {
    pub bits: f32,
    pub mix: f32,
}

impl Crusher {
    pub const AUDIO: usize = 0;
    pub const BITS: usize = 1;
    pub const MIX: usize = 2;
}

struct CrusherVoice;

impl ModuleSpec for Crusher {
    fn name(&self) -> &'static str {
        "bit crusher"
    }

    fn short_name(&self) -> &'static str {
        "crush"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("bits", self.bits, Combines::Adds)
                .range(1.0, 16.0)
                .depth(-2.0, 2.0)
                .nudged_by(1.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<CrusherVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || CrusherVoice)
    }
}

impl Voice for CrusherVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Crusher::AUDIO);
        let bits = inputs.mono(Crusher::BITS);
        let mix = inputs.mono(Crusher::MIX);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            for (at, out) in heard.iter_mut().enumerate() {
                let x = sound[channel][at];
                // Half the number of steps: a step is 1 over it.
                let half = libm::exp2f(bits[at].clamp(1.0, 24.0) - 1.0);
                let crushed = (x * half).round() / half;
                *out = mixed(x, crushed, mix[at]);
            }
        }
    }
}
