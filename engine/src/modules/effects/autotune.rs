//! The autotune: a voice's pitch moved towards the nearest note of a scale, or a target given, by
//! pitch-synchronous overlap-add, so that the voice keeps its formants (calmsynth_dsp::autotune;
//! Rory, 9 November 2026). The retune speed is how long the correction takes to arrive: 0 is the
//! hard, stepped sound; tens of milliseconds keep slides and vibrato. Where the sound is not pitched
//! enough, breath and consonants, it passes as it came.
//!
//! It is late by 2 / lowest seconds and two samples, told the host: 29 ms at the default of 70 Hz.
//! It gives out the pitch it heard and the shift it laid on, in semitones, for a probe or anything
//! else. Global when made.
//!
//! Tested in testing/tests/autotune.rs.

use std::sync::Arc;

use calmsynth_dsp::autotune::{Autotune as Core, SCALES, TuneParams};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::dynamics::seconds_input;
use crate::settings::{Setting, SettingChange, SettingValue};

const TARGETS: &[&str] = &["scale", "input"];
const KEYS: &[&str] = &["C", "C sharp", "D", "D sharp", "E", "F", "F sharp", "G", "G sharp", "A", "A sharp", "B"];
const SCALE_NAMES: &[&str] =
    &["chromatic", "major", "natural minor", "harmonic minor", "major pentatonic", "minor pentatonic"];
// The scales' names here are the core's, in its order.
const _: () = assert!(SCALE_NAMES.len() == SCALES.len());

/// The lowest and highest frequencies it may hear, in hertz.
pub const LOWEST: i64 = 30;
pub const HIGHEST: i64 = 3000;

/// An autotune.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Autotune {
    /// Whether the target is the target input's, and not the scale's.
    pub from_input: bool,
    /// The key's pitch class, C at 0.
    pub key: u8,
    /// An index into the scales.
    pub scale: usize,
    pub lowest: u32,
    pub highest: u32,
}

impl Default for Autotune {
    fn default() -> Self {
        Self { from_input: false, key: 0, scale: 0, lowest: 70, highest: 1000 }
    }
}

impl Autotune {
    pub const AUDIO: usize = 0;
    pub const TARGET: usize = 1;
    pub const AMOUNT: usize = 2;
    pub const SPEED: usize = 3;
    pub const TRANSPOSE: usize = 4;
    pub const CLARITY: usize = 5;
    pub const MIX: usize = 6;

    /// The pitch heard and the shift laid on, in semitones.
    pub const PITCH: usize = 1;
    pub const SHIFT: usize = 2;

    fn range(&self) -> (f64, f64) {
        (f64::from(self.lowest.min(self.highest)), f64::from(self.highest.max(self.lowest)))
    }
}

impl ModuleSpec for Autotune {
    fn name(&self) -> &'static str {
        "effects/autotune"
    }

    fn settings(&self) -> Vec<Setting> {
        let choice =
            |name, chosen, options| Setting { category: "", name, value: SettingValue::Choice { chosen, options } };
        let whole = |name, value: u32| Setting {
            category: "",
            name,
            value: SettingValue::Whole { value: i64::from(value), least: LOWEST, most: HIGHEST },
        };
        vec![
            choice("target", usize::from(self.from_input), TARGETS),
            choice("key", usize::from(self.key), KEYS),
            choice("scale", self.scale, SCALE_NAMES),
            whole("lowest", self.lowest),
            whole("highest", self.highest),
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.from_input { vec!["key", "scale"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "target" => changed.from_input = change.choice(TARGETS)? == 1,
            "key" => changed.key = change.choice(KEYS)? as u8,
            "scale" => changed.scale = change.choice(SCALE_NAMES)?,
            "lowest" => changed.lowest = change.whole(LOWEST, HIGHEST)? as u32,
            "highest" => changed.highest = change.whole(LOWEST, HIGHEST)? as u32,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("target", 0.0, Combines::Adds)
                .unit("semitones")
                .range(-69.0, 58.0)
                .depth(-1.0, 1.0)
                .used(self.from_input),
            Input::parameter("amount", 1.0, Combines::Adds).range(0.0, 1.0),
            seconds_input("retune speed", 0.02, 0.0),
            Input::parameter("transpose", 0.0, Combines::Adds).unit("semitones").range(-24.0, 24.0).depth(-1.0, 1.0),
            Input::parameter("clarity", 0.7, Combines::Adds).range(0.0, 1.0),
            Input::parameter("mix", 1.0, Combines::Adds).range(0.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::audio("audio"),
            Output::mono("pitch", -69.0, 58.0).sound(),
            Output::mono("shift", -24.0, 24.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        Core::latency(config.sample_rate, self.range().0)
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<TuneVoice>::memory(voices)
            + voices * (size_of::<Core>() + Core::memory(config.sample_rate, self.range().0))
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (lowest, highest) = self.range();
        let (key, scale, from_input) = (self.key, self.scale, self.from_input);
        Each::build(numbering.count, || TuneVoice {
            core: Box::new(Core::new(config.sample_rate, lowest, highest, key, scale)),
            from_input,
        })
    }
}

struct TuneVoice {
    core: Box<Core>,
    from_input: bool,
}

impl Voice for TuneVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type S = Autotune;
        let [in_left, in_right] = inputs.stereo(S::AUDIO);
        let [target, amount, speed, transpose, clarity, mix] =
            [S::TARGET, S::AMOUNT, S::SPEED, S::TRANSPOSE, S::CLARITY, S::MIX].map(|port| inputs.mono(port));
        let span = in_left.len();
        let (mut pitch, mut shift) = ([0.0f32; crate::module::CHUNK], [0.0f32; crate::module::CHUNK]);
        {
            let [left, right] = outputs.stereo(0);
            for at in 0..span {
                let params = TuneParams {
                    amount: amount[at],
                    speed: speed[at],
                    transpose: transpose[at],
                    target: self.from_input.then_some(target[at]),
                    clarity: clarity[at],
                };
                let (wet, dry) = self.core.next([in_left[at], in_right[at]], &params);
                let m = mix[at].clamp(0.0, 1.0);
                left[at] = dry[0] * (1.0 - m) + wet[0] * m;
                right[at] = dry[1] * (1.0 - m) + wet[1] * m;
                (pitch[at], shift[at]) = self.core.heard();
            }
        }
        outputs.mono(S::PITCH).copy_from_slice(&pitch[..span]);
        outputs.mono(S::SHIFT).copy_from_slice(&shift[..span]);
    }

    fn ended(&mut self) {
        self.core.clear();
    }
}
