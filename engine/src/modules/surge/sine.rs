//! The sine oscillator: Surge XT's Sine, a sine through one of 32 shapes, with feedback, a
//! low and a high cut, and up to 16 unison copies. The arithmetic is
//! calmsynth_dsp::surge::sine; here are the module's ports, in natural units where Surge's are
//! not.
//!
//! It runs at twice the host's rate and is brought down by Surge's halfband, its controls taken
//! every 32 samples from the note, and its FM input raised by the halfband, all as the SXT
//! classic oscillator does (classic.rs says why). How each port maps to Surge's parameter:
//!
//! * feedback: Surge's Feedback as a number, -1 to 1 for -100 % to 100 %, its extended range
//!   reached by going on to -4 and 4 (Surge's value times 4 where extended);
//! * low cut, high cut: hertz, 440 * 2^(v / 12) of Surge's v; on only where their settings are,
//!   as Surge's are on only when not deactivated;
//! * unison detune: cents, 100 times Surge's value (1200 times where extended), or hertz with
//!   detune in hertz on, 16 times it;
//! * FM depth: Surge's scene FM depth as a gain, 10^(dB / 20);
//! * shape, behaviour, and feedback type: settings, Surge's Shape (0 to 31), Behavior, and the
//!   feedback's deform type.
//!
//! Tested in dsp/src/surge/sine.rs (a pure sine by default, the shapes against Surge's formulae,
//! a half sine's harmonics, feedback, the cuts, both legacy paths, every shape bounded) and
//! testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::common::Character;
use calmsynth_dsp::surge::sine::{Controls, SHAPES, Setup, Sine};
use calmsynth_dsp::surge::{MOST_UNISON, note_of};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::ports::{FEEDBACK_TYPES, cut_input, detune_input, surge_detune};
use super::{CHARACTERS, character_choice, character_of};

/// Surge's Shape menu, in its order.
pub(crate) const SINE_SHAPES: &[&str] = &[
    "wave 1 (TX 1)",
    "wave 2 (TX 2)",
    "wave 3 (TX 3)",
    "wave 4 (TX 4)",
    "wave 5 (TX 5)",
    "wave 6 (TX 6)",
    "wave 7 (TX 7)",
    "wave 8 (TX 8)",
    "wave 9",
    "wave 10",
    "wave 11",
    "wave 12",
    "wave 13",
    "wave 14",
    "wave 15",
    "wave 16",
    "wave 17",
    "wave 18",
    "wave 19",
    "wave 20",
    "wave 21",
    "wave 22",
    "wave 23",
    "wave 24",
    "wave 25",
    "wave 26",
    "wave 27",
    "wave 28",
    "wave 29 (legacy TX 2)",
    "wave 30 (legacy TX 4)",
    "wave 31 (legacy TX 6)",
    "wave 32 (legacy TX 8)",
];

/// Surge's Behavior menu.
const BEHAVIOURS: &[&str] = &["legacy", "same as FM2 and FM3"];

/// Surge XT's Sine oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeSine {
    pub pitch: f32,
    pub tracking: f64,
    pub feedback: f32,
    /// Hertz.
    pub low_cut: f32,
    pub high_cut: f32,
    /// Cents, or hertz where `absolute`.
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub shape: usize,
    pub legacy: bool,
    pub vintage: bool,
    pub low_cut_on: bool,
    pub high_cut_on: bool,
    pub voices: usize,
    pub absolute: bool,
    pub wide: bool,
    pub character: Character,
    pub retrigger: bool,
}

impl SurgeSine {
    pub const PITCH: usize = 0;
    pub const FEEDBACK: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const HIGH_CUT: usize = 5;
    pub const DETUNE: usize = 6;
    pub const DRIFT: usize = 7;
    pub const FM: usize = 8;
    pub const FM_DEPTH: usize = 9;
}

impl Default for SurgeSine {
    /// Surge's defaults: shape 1, no feedback, both cuts off at the ends of their ranges, one
    /// copy with a spread of 10 cents ready, the behaviour Surge's own since 1.6.2.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            feedback: 0.0,
            low_cut: 13.75,
            high_cut: 25_087.707,
            detune: 10.0,
            drift: 0.0,
            fm_depth: 0.0,
            shape: 0,
            legacy: false,
            vintage: false,
            low_cut_on: false,
            high_cut_on: false,
            voices: 1,
            absolute: false,
            wide: false,
            character: Character::Neutral,
            retrigger: false,
        }
    }
}

impl SurgeSine {
    fn setup(&self) -> Setup {
        Setup {
            voices: self.voices,
            absolute: self.absolute,
            stereo: self.wide,
            character: self.character,
            retrigger: self.retrigger,
            shape: self.shape,
            legacy: self.legacy,
            vintage: self.vintage,
            low_cut: self.low_cut_on,
            high_cut: self.high_cut_on,
        }
    }
}

struct SineVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Sine,
    raiser: Raiser,
    lowerers: [Lowerer; 2],
    wide: bool,
    absolute: bool,
    begin: bool,
}

impl ModuleSpec for SurgeSine {
    fn name(&self) -> &'static str {
        "sine (Surge XT)"
    }

    fn short_name(&self) -> &'static str {
        "sine"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice { chosen: self.shape, options: SINE_SHAPES },
            },
            Setting {
                category: "",
                name: "behaviour",
                value: SettingValue::Choice { chosen: usize::from(!self.legacy), options: BEHAVIOURS },
            },
            Setting {
                category: "",
                name: "feedback type",
                value: SettingValue::Choice { chosen: usize::from(self.vintage), options: FEEDBACK_TYPES },
            },
            Setting { category: "", name: "low cut on", value: SettingValue::Switch(self.low_cut_on) },
            Setting { category: "", name: "high cut on", value: SettingValue::Switch(self.high_cut_on) },
            Setting {
                category: "",
                name: "unison voices",
                value: SettingValue::Whole { value: self.voices as i64, least: 1, most: MOST_UNISON as i64 },
            },
            Setting { category: "", name: "detune in hertz", value: SettingValue::Switch(self.absolute) },
            Setting { category: "", name: "wide", value: SettingValue::Switch(self.wide) },
            Setting {
                category: "",
                name: "character",
                value: SettingValue::Choice { chosen: character_choice(self.character), options: CHARACTERS },
            },
            Setting { category: "", name: "retrigger", value: SettingValue::Switch(self.retrigger) },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        // The legacy behaviour has no feedback to be of a type.
        if self.legacy {
            unused.push("feedback type");
        }
        // One copy sits at the note, panned to the middle: no spread to measure, both sides alike.
        if self.voices == 1 {
            unused.extend(["detune in hertz", "wide"]);
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "shape" => changed.shape = change.choice(SINE_SHAPES)?.min(SHAPES - 1),
            "behaviour" => changed.legacy = change.choice(BEHAVIOURS)? == 0,
            "feedback type" => changed.vintage = change.choice(FEEDBACK_TYPES)? == 1,
            "low cut on" => changed.low_cut_on = change.switch()?,
            "high cut on" => changed.high_cut_on = change.switch()?,
            "unison voices" => changed.voices = change.whole(1, MOST_UNISON as i64)? as usize,
            "detune in hertz" => {
                changed.absolute = change.switch()?;
                if changed.absolute != self.absolute {
                    changed.detune = if changed.absolute { self.detune * 0.16 } else { self.detune / 0.16 };
                }
            }
            "wide" => changed.wide = change.switch()?,
            "character" => changed.character = character_of(change.choice(CHARACTERS)?),
            "retrigger" => changed.retrigger = change.switch()?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0).used(!self.legacy),
            cut_input("low cut", self.low_cut).used(self.low_cut_on),
            cut_input("high cut", self.high_cut).used(self.high_cut_on),
            detune_input(self.detune, self.absolute).used(self.voices > 1),
            Input::parameter("drift", self.drift, Combines::Adds),
            Input::mono_audio("FM"),
            Input::parameter("FM depth", self.fm_depth, Combines::Adds).range(0.0, 16.0).depth(0.0, 1.0),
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
        Each::<SineVoice>::memory(voices)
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
            SineVoice {
                osc: Sine::new(setup, rate, voice),
                factor,
                raiser: Raiser::default(),
                lowerers: [Lowerer::default(); 2],
                wide: self.wide,
                absolute: self.absolute,
                begin: true,
            }
        })
    }
}

impl SineVoice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type C = SurgeSine;
        Controls {
            feedback: inputs.mono(C::FEEDBACK)[at],
            low_cut: inputs.mono(C::LOW_CUT)[at],
            high_cut: inputs.mono(C::HIGH_CUT)[at],
            detune: surge_detune(inputs.mono(C::DETUNE)[at], self.absolute),
            drift: inputs.mono(C::DRIFT)[at],
            fm_depth: inputs.mono(C::FM_DEPTH)[at],
        }
    }
}

impl Voice for SineVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeSine::PITCH)[0];
        let fm = inputs.mono(SurgeSine::FM);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.osc.init(self.controls(&inputs, at));
                self.begin = false;
            }
            let mut raised = [0.0f32; 2];
            self.raiser.raise(self.factor, fm[at], &mut raised);
            let mut high = [[0.0f32; 2]; 2];
            for (k, &fm) in raised[..self.factor.times()].iter().enumerate() {
                if self.osc.at_block_start() {
                    self.osc.begin_block(note_of(pitch[at]), self.controls(&inputs, at));
                }
                let [l, r] = self.osc.next(fm);
                high[0][k] = l;
                high[1][k] = r;
            }
            left[at] = self.lowerers[0].lower(self.factor, &mut high[0]);
            right[at] = if self.wide { self.lowerers[1].lower(self.factor, &mut high[1]) } else { left[at] };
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
        self.raiser = Raiser::default();
        self.lowerers = [Lowerer::default(); 2];
    }
}
