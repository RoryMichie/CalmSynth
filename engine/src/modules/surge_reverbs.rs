//! Surge XT's three reverbs (Rory, 5 October 2026): Reverb 1, here the classic reverb, Reverb 2,
//! here the lush reverb, as a kind's name may not end in a digit, and the spring, over
//! dsp's ports of them, their controls in natural units and their rests where Surge's defaults
//! sound. Each is for all voices, as the reverb is.

use std::sync::Arc;

use calmsynth_dsp::{reverb1, reverb2, spring};

use super::random::seed;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The sound mixed with the wet sound by `mix`, held from 0 to 1.
#[inline(always)]
fn mixed(dry: f32, wet: f32, mix: f32) -> f32 {
    let m = if mix.is_finite() { mix.clamp(0.0, 1.0) } else { 0.0 };
    dry * (1.0 - m) + wet * m
}

fn seconds(name: &'static str, rest: f32, nudge: f32) -> Input {
    Input::parameter(name, rest, Combines::Adds)
        .unit("seconds")
        .depth(0.0, 1.0)
        .nudged_by(nudge)
}

fn hertz(name: &'static str, rest: f32, lowest: f32, highest: f32) -> Input {
    Input::parameter(name, rest, Combines::Multiplies)
        .unit("Hz")
        .range(lowest, highest)
}

// ── Reverb 1 ──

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

// ── Reverb 2 ──

/// Surge XT's Reverb 2: a loop of four blocks of allpasses, damping, and a swinging delay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverb2 {
    pub pre_delay: f32,
    pub size: f32,
    pub decay: f32,
    pub diffusion: f32,
    pub buildup: f32,
    pub modulation: f32,
    pub damping: f32,
    pub low_damping: f32,
    pub width: f32,
    pub mix: f32,
}

impl Reverb2 {
    pub const AUDIO: usize = 0;
    pub const PRE_DELAY: usize = 1;
    pub const SIZE: usize = 2;
    pub const DECAY: usize = 3;
    pub const DIFFUSION: usize = 4;
    pub const BUILDUP: usize = 5;
    pub const MODULATION: usize = 6;
    pub const DAMPING: usize = 7;
    pub const LOW_DAMPING: usize = 8;
    pub const WIDTH: usize = 9;
    pub const MIX: usize = 10;
}

impl Default for Reverb2 {
    /// Surge's defaults: a pre-delay of 2^-4 seconds; its decay of 2^0.75 seconds, which rings
    /// for 2.8 counted truly; full diffusion and buildup; half modulation, 2.5 ms; damping of
    /// 20 percent each, 14 kHz and 300 Hz; and a third mixed.
    fn default() -> Self {
        Self {
            pre_delay: 0.0625,
            size: 1.0,
            decay: 2.8,
            diffusion: 1.0,
            buildup: 1.0,
            modulation: 0.0025,
            damping: 14_000.0,
            low_damping: 300.0,
            width: 1.0,
            mix: 0.33,
        }
    }
}

struct Reverb2Voice(Box<reverb2::Reverb2>);

impl ModuleSpec for Reverb2 {
    fn name(&self) -> &'static str {
        "lush reverb"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            seconds("pre-delay", self.pre_delay, 0.005).depth(0.0, 0.05),
            Input::parameter("size", self.size, Combines::Multiplies)
                .range(reverb2::LEAST_SIZE, reverb2::MOST_SIZE),
            seconds("decay", self.decay, 0.1),
            Input::parameter("diffusion", self.diffusion, Combines::Adds),
            Input::parameter("buildup", self.buildup, Combines::Adds),
            Input::parameter("modulation", self.modulation, Combines::Adds)
                .unit("seconds")
                .range(0.0, reverb2::MOST_SWING as f32)
                .depth(0.0, 0.0025)
                .nudged_by(0.0005),
            hertz("damping", self.damping, 100.0, 30_000.0),
            hertz("low damping", self.low_damping, 10.0, 2_000.0),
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
        Each::<Reverb2Voice>::memory(voices)
            + voices
                * (size_of::<reverb2::Reverb2>()
                    + reverb2::Reverb2::storage(config.sample_rate) * size_of::<f32>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || {
            Reverb2Voice(Box::new(reverb2::Reverb2::new(config.sample_rate)))
        })
    }
}

impl Voice for Reverb2Voice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type R = Reverb2;
        let sound = inputs.stereo(R::AUDIO);
        let [pre, size, decay, diffusion, buildup, modulation, damping, low, width, mix] = [
            R::PRE_DELAY,
            R::SIZE,
            R::DECAY,
            R::DIFFUSION,
            R::BUILDUP,
            R::MODULATION,
            R::DAMPING,
            R::LOW_DAMPING,
            R::WIDTH,
            R::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = reverb2::Settings {
                pre_delay: pre[at],
                size: size[at],
                decay: decay[at],
                diffusion: diffusion[at],
                buildup: buildup[at],
                modulation: modulation[at],
                damping: damping[at],
                low_damping: low[at],
                width: width[at],
            };
            let wet = self.0.next(x, &settings);
            left[at] = mixed(x[0], wet[0], mix[at]);
            right[at] = mixed(x[1], wet[1], mix[at]);
        }
    }
}

// ── The spring ──

/// Surge XT's spring reverb, ChowDSP's: a loop of chirping allpasses, early reflections, chaos,
/// and a knock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringReverb {
    pub size: f32,
    pub decay: f32,
    pub reflections: f32,
    pub spin: f32,
    pub damping: f32,
    pub chaos: f32,
    pub knock: f32,
    pub mix: f32,
}

impl SpringReverb {
    pub const AUDIO: usize = 0;
    pub const SIZE: usize = 1;
    pub const DECAY: usize = 2;
    pub const REFLECTIONS: usize = 3;
    pub const SPIN: usize = 4;
    pub const DAMPING: usize = 5;
    pub const CHAOS: usize = 6;
    pub const KNOCK: usize = 7;
    pub const MIX: usize = 8;
}

impl Default for SpringReverb {
    /// Surge's defaults: half size, half decay, which rings for 1.2 seconds counted truly, all
    /// the reflections, half spin, half damping, 8.5 kHz, no chaos, and half mixed.
    fn default() -> Self {
        Self {
            size: 0.5,
            decay: 1.2,
            reflections: 1.0,
            spin: 0.5,
            damping: 8_500.0,
            chaos: 0.0,
            knock: 0.0,
            mix: 0.5,
        }
    }
}

struct SpringVoice {
    spring: spring::Spring,
    knock: Gate,
}

impl ModuleSpec for SpringReverb {
    fn name(&self) -> &'static str {
        "spring reverb"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("size", self.size, Combines::Adds),
            seconds("decay", self.decay, 0.1),
            Input::parameter("reflections", self.reflections, Combines::Adds),
            Input::parameter("spin", self.spin, Combines::Adds),
            hertz("damping", self.damping, spring::DAMPING_LOW, spring::DAMPING_HIGH),
            Input::parameter("chaos", self.chaos, Combines::Adds),
            Input::gate("knock", self.knock, Combines::Adds),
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
        Each::<SpringVoice>::memory(voices)
            + voices * spring::Spring::storage(config.sample_rate) * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            voice += 1;
            SpringVoice {
                spring: spring::Spring::new(config.sample_rate, seed(numbering.number(voice - 1))),
                knock: Gate::default(),
            }
        })
    }
}

impl Voice for SpringVoice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.spring.clear();
        self.knock = Gate::default();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type S = SpringReverb;
        let sound = inputs.stereo(S::AUDIO);
        let [size, decay, reflections, spin, damping, chaos, knock, mix] = [
            S::SIZE,
            S::DECAY,
            S::REFLECTIONS,
            S::SPIN,
            S::DAMPING,
            S::CHAOS,
            S::KNOCK,
            S::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            self.knock.hear(knock[at]);
            let settings = spring::Settings {
                size: size[at],
                decay: decay[at],
                reflections: reflections[at],
                spin: spin[at],
                damping: damping[at],
                chaos: chaos[at],
                knock: self.knock.open,
            };
            let wet = self.spring.next(x, &settings);
            left[at] = mixed(x[0], wet[0], mix[at]);
            right[at] = mixed(x[1], wet[1], mix[at]);
        }
    }
}
