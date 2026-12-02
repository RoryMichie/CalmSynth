//! The string oscillator: Surge XT's String, two Karplus-Strong strings excited by a burst
//! or all the time, the second detuned, with a tone filter in each loop. The arithmetic is
//! calmsynth_dsp::surge::string; here are the module's ports, in natural units where Surge's are
//! not.
//!
//! It runs at twice the host's rate and is brought down by Surge's halfband, its controls taken
//! every 32 samples from the note, and its FM and audio inputs raised by the halfband, as the
//! classic oscillator does (classic.rs says why). How each port maps to Surge's parameter:
//!
//! * exciter level, string balance, stiffness: as Surge's, 0 to 1 and -1 to 1 for its percent;
//! * string 1 decay, string 2 decay: -1 to 1, the span Surge's extended range reaches. Surge's
//!   stored value v (0 to 1) is v itself where not extended and 2 v - 1 where extended; with
//!   "below 0" off for a string (Surge's plain range), its decay is held to 0 to 1, as Surge holds
//!   its stored value and routings together before reading it, so that a routing below 0 stops
//!   at the shortest positive decay rather than inverting the string;
//! * string 2 detune: cents, -1200 to 1200, Surge's stored value times 100, times 1200 where
//!   extended; with detune in hertz on (Surge's Absolute), hertz, -192 to 192, its value times
//!   16, times 192 where extended;
//! * FM depth: Surge's scene FM depth as a gain, 10^(dB / 20);
//! * audio in: the sound the Audio In exciter feeds into the strings, Surge's audio input;
//! * exciter: Surge's Exciter menu, all but Scene A, which is scene B's oscillator excited by
//!   scene A's sound and has no place in a single module;
//! * oversampling and interpolation: the deform options of Surge's Exciter Level (1x or 2x;
//!   sinc, linear, or zero-order hold);
//! * stiffness filter and tuning compensation: the deform options of Surge's Stiffness (fixed
//!   or key-tracked, and compensate).
//!
//! Tested in dsp/src/surge/string.rs (the pitch, the decay, the sinc read, the halfband, every
//! exciter bounded) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::common::Character;
use calmsynth_dsp::surge::note_of;
use calmsynth_dsp::surge::string::{Controls, EXCITERS, Exciter, Interpolation, Setup, SxtString};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::{CHARACTERS, character_choice, character_of};

/// Surge's Exciter menu, in its order, without Scene A.
pub(crate) const STRING_EXCITERS: &[&str] = &[
    "burst noise",
    "burst pink noise",
    "burst sine",
    "burst triangle",
    "burst ramp",
    "burst square",
    "burst sweep",
    "constant noise",
    "constant pink noise",
    "constant sine",
    "constant triangle",
    "constant ramp",
    "constant square",
    "constant sweep",
    "audio in",
];

const OVERSAMPLING: &[&str] = &["1x", "2x"];
const INTERPOLATIONS: &[&str] = &["sinc", "linear", "zero-order hold"];
const STIFFNESS_FILTERS: &[&str] = &["fixed", "key track"];

/// Surge XT's String oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeString {
    pub pitch: f32,
    pub tracking: f64,
    pub exciter_level: f32,
    pub decay1: f32,
    pub decay2: f32,
    /// Cents, or hertz where `absolute`.
    pub detune: f32,
    pub balance: f32,
    pub stiffness: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub exciter: Exciter,
    pub two_x: bool,
    pub interpolation: Interpolation,
    pub key_track: bool,
    pub compensate: bool,
    pub absolute: bool,
    pub character: Character,
    pub retrigger: bool,
    /// Each string's decay reaches below 0, inverting it (Surge's extended range); off, it is
    /// held to 0 to 1.
    pub below_zero: [bool; 2],
}

impl SurgeString {
    pub const PITCH: usize = 0;
    pub const EXCITER_LEVEL: usize = 3;
    pub const DECAY1: usize = 4;
    pub const DECAY2: usize = 5;
    pub const DETUNE: usize = 6;
    pub const BALANCE: usize = 7;
    pub const STIFFNESS: usize = 8;
    pub const DRIFT: usize = 9;
    pub const FM: usize = 10;
    pub const FM_DEPTH: usize = 11;
    pub const AUDIO_IN: usize = 12;
}

impl Default for SurgeString {
    /// Surge's defaults: a burst of noise at full level, both decays 0.95, string 2 10 cents up,
    /// 1x with sinc reading, a fixed stiffness filter.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            exciter_level: 1.0,
            decay1: 0.95,
            decay2: 0.95,
            detune: 10.0,
            balance: 0.0,
            stiffness: 0.0,
            drift: 0.0,
            fm_depth: 0.0,
            exciter: Exciter::BurstNoise,
            two_x: false,
            interpolation: Interpolation::Sinc,
            key_track: false,
            compensate: false,
            absolute: false,
            character: Character::Neutral,
            retrigger: false,
            below_zero: [true; 2],
        }
    }
}

impl SurgeString {
    fn setup(&self) -> Setup {
        Setup {
            exciter: self.exciter,
            two_x: self.two_x,
            interpolation: self.interpolation,
            key_track: self.key_track,
            compensate: self.compensate,
            absolute: self.absolute,
            character: self.character,
            retrigger: self.retrigger,
        }
    }
}

fn interpolation_choice(interpolation: Interpolation) -> usize {
    match interpolation {
        Interpolation::Sinc => 0,
        Interpolation::Linear => 1,
        Interpolation::Zoh => 2,
    }
}

struct StringVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: SxtString,
    raisers: [Raiser; 3],
    lowerer: Lowerer,
    absolute: bool,
    below_zero: [bool; 2],
    begin: bool,
}

impl ModuleSpec for SurgeString {
    fn name(&self) -> &'static str {
        "string (Surge XT)"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "exciter",
                value: SettingValue::Choice { chosen: self.exciter as usize, options: STRING_EXCITERS },
            },
            Setting {
                category: "",
                name: "oversampling",
                value: SettingValue::Choice { chosen: usize::from(self.two_x), options: OVERSAMPLING },
            },
            Setting {
                category: "",
                name: "interpolation",
                value: SettingValue::Choice {
                    chosen: interpolation_choice(self.interpolation),
                    options: INTERPOLATIONS,
                },
            },
            Setting {
                category: "",
                name: "stiffness filter",
                value: SettingValue::Choice { chosen: usize::from(self.key_track), options: STIFFNESS_FILTERS },
            },
            Setting { category: "", name: "tuning compensation", value: SettingValue::Switch(self.compensate) },
            Setting { category: "", name: "detune in hertz", value: SettingValue::Switch(self.absolute) },
            Setting {
                category: "",
                name: "character",
                value: SettingValue::Choice { chosen: character_choice(self.character), options: CHARACTERS },
            },
            Setting { category: "", name: "retrigger", value: SettingValue::Switch(self.retrigger) },
            Setting { category: "", name: "string 1 decay below 0", value: SettingValue::Switch(self.below_zero[0]) },
            Setting { category: "", name: "string 2 decay below 0", value: SettingValue::Switch(self.below_zero[1]) },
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
            "exciter" => changed.exciter = EXCITERS[change.choice(STRING_EXCITERS)?.min(EXCITERS.len() - 1)],
            "oversampling" => changed.two_x = change.choice(OVERSAMPLING)? == 1,
            "interpolation" => {
                changed.interpolation = [Interpolation::Sinc, Interpolation::Linear, Interpolation::Zoh]
                    [change.choice(INTERPOLATIONS)?.min(2)]
            }
            "stiffness filter" => changed.key_track = change.choice(STIFFNESS_FILTERS)? == 1,
            "tuning compensation" => changed.compensate = change.switch()?,
            "detune in hertz" => {
                changed.absolute = change.switch()?;
                if changed.absolute != self.absolute {
                    changed.detune = if changed.absolute { self.detune * 0.16 } else { self.detune / 0.16 };
                }
            }
            "character" => changed.character = character_of(change.choice(CHARACTERS)?),
            "retrigger" => changed.retrigger = change.switch()?,
            "string 1 decay below 0" => changed.below_zero[0] = change.switch()?,
            "string 2 decay below 0" => changed.below_zero[1] = change.switch()?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let detune = if self.absolute {
            Input::parameter("string 2 detune", self.detune, Combines::Adds)
                .unit("hertz")
                .range(-192.0, 192.0)
                .nudged_by(0.5)
        } else {
            Input::parameter("string 2 detune", self.detune, Combines::Adds)
                .unit("cents")
                .range(-1200.0, 1200.0)
                .nudged_by(1.0)
        };
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("exciter level", self.exciter_level, Combines::Adds),
            Input::parameter("string 1 decay", self.decay1, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("string 2 decay", self.decay2, Combines::Adds).range(-1.0, 1.0),
            detune,
            Input::parameter("string balance", self.balance, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("stiffness", self.stiffness, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("drift", self.drift, Combines::Adds),
            Input::mono_audio("FM"),
            Input::parameter("FM depth", self.fm_depth, Combines::Adds).range(0.0, 16.0).depth(0.0, 1.0),
            Input::audio("audio in").used(self.exciter == Exciter::AudioIn),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<StringVoice>::memory(voices) + voices * SxtString::MEMORY
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = self.setup();
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            StringVoice {
                osc: SxtString::new(setup, rate, voice),
                factor,
                raisers: [Raiser::default(); 3],
                lowerer: Lowerer::default(),
                absolute: self.absolute,
                below_zero: self.below_zero,
                begin: true,
            }
        })
    }
}

impl StringVoice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type C = SurgeString;
        let detune = inputs.mono(C::DETUNE)[at];
        // Surge's plain range holds the decay to 0 to 1; NaN passes to the oscillator's guard.
        let decay = |input: usize, below_zero: bool| {
            let decay = inputs.mono(input)[at];
            if below_zero { decay } else { decay.max(0.0) }
        };
        Controls {
            exciter_level: inputs.mono(C::EXCITER_LEVEL)[at],
            decay1: decay(C::DECAY1, self.below_zero[0]),
            decay2: decay(C::DECAY2, self.below_zero[1]),
            detune: if self.absolute { detune } else { detune / 100.0 },
            balance: inputs.mono(C::BALANCE)[at],
            stiffness: inputs.mono(C::STIFFNESS)[at],
            drift: inputs.mono(C::DRIFT)[at],
            fm_depth: inputs.mono(C::FM_DEPTH)[at],
        }
    }
}

impl Voice for StringVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeString::PITCH)[0];
        let fm = inputs.mono(SurgeString::FM);
        let [audio_l, audio_r] = inputs.stereo(SurgeString::AUDIO_IN);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.osc.init(note_of(pitch[at]), self.controls(&inputs, at));
                self.begin = false;
            }
            let mut raised = [[0.0f32; 2]; 3];
            self.raisers[0].raise(self.factor, fm[at], &mut raised[0]);
            self.raisers[1].raise(self.factor, audio_l[at], &mut raised[1]);
            self.raisers[2].raise(self.factor, audio_r[at], &mut raised[2]);
            let mut high = [0.0f32; 2];
            for (k, sample) in high[..self.factor.times()].iter_mut().enumerate() {
                if self.osc.at_block_start() {
                    self.osc.begin_block(note_of(pitch[at]), self.controls(&inputs, at));
                }
                *sample = self.osc.next(raised[0][k], [raised[1][k], raised[2][k]]);
            }
            left[at] = self.lowerer.lower(self.factor, &mut high);
            right[at] = left[at];
        }
    }

    fn note_on(&mut self, _: bool) {
        self.begin = true;
    }

    fn restart(&mut self) {
        self.begin = true;
    }

    fn ended(&mut self) {
        self.begin = true;
        self.raisers = [Raiser::default(); 3];
        self.lowerer = Lowerer::default();
    }
}
