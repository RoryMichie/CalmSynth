//! The alias oscillator: Surge XT's Alias, deliberately aliasing 8-bit waves from the top byte
//! of a phase counter, with Surge's wrap, mask, threshold, and bit crush, its TX and additive waves,
//! its memory waves, and up to 16 unison copies. The arithmetic is calmsynth_dsp::surge::alias,
//! whose header says what of the memory waves could and could not be carried over; here are the
//! module's ports.
//!
//! It runs at twice the host's rate and is brought down as Surge's scene is, its controls taken
//! every 32 samples from the note, as the classic oscillator's are (classic.rs, which says
//! more). Its FM input moves the phase, as Surge's Alias does. Its audio in input is what the Audio
//! In wave reads, where Surge reads its own input.
//!
//! How the importer turns Surge's stored values into these ports:
//!
//! * shape: Surge's saved index, 0 to 17, which is the order of the shape setting's options.
//! * wrap, mask, threshold: the same, 0 to 1; the mask's deform (1) is ramp unmasked on.
//! * bitcrush: bits, the same, 1 to 8.
//! * unison detune: cents, 100 times Surge's value as `get_extended` gives it (0 to 1 semitone, or
//!   12 extended); in hertz with Surge's absolute, 16 times it.
//! * the additive wave's harmonics: the oscillator's 16 extra values (`extraConfig`), -1 to 1.
//!
//! Tested in dsp/src/surge/alias.rs (the sine, the pulse width, the additive table, the crush,
//! Alias Mem, every wave bounded) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::alias::{Alias, Controls, HARMONICS, Setup, Wave, default_harmonics};
use calmsynth_dsp::surge::common::Character;
use calmsynth_dsp::surge::{MOST_UNISON, note_of};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::{CHARACTERS, character_choice, character_of};

/// Surge's shapes, in the order it saves them.
const SHAPES: &[&str] = &[
    "sine",
    "ramp",
    "pulse",
    "noise",
    "alias mem",
    "osc mem",
    "scene mem",
    "daw chunk mem",
    "step seq mem",
    "audio in",
    "tx 2",
    "tx 3",
    "tx 4",
    "tx 5",
    "tx 6",
    "tx 7",
    "tx 8",
    "additive",
];

const HARMONIC_NAMES: [&str; HARMONICS] = [
    "harmonic 1",
    "harmonic 2",
    "harmonic 3",
    "harmonic 4",
    "harmonic 5",
    "harmonic 6",
    "harmonic 7",
    "harmonic 8",
    "harmonic 9",
    "harmonic 10",
    "harmonic 11",
    "harmonic 12",
    "harmonic 13",
    "harmonic 14",
    "harmonic 15",
    "harmonic 16",
];

/// Surge XT's Alias oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeAlias {
    pub pitch: f32,
    pub tracking: f64,
    pub wrap: f32,
    pub mask: f32,
    pub threshold: f32,
    /// Bits, 1 to 8.
    pub bits: f32,
    /// Cents, or hertz where `absolute`.
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub wave: Wave,
    pub ramp_unmasked: bool,
    pub harmonics: [f32; HARMONICS],
    pub voices: usize,
    pub absolute: bool,
    pub wide: bool,
    pub character: Character,
    pub retrigger: bool,
}

impl SurgeAlias {
    pub const PITCH: usize = 0;
    pub const WRAP: usize = 3;
    pub const MASK: usize = 4;
    pub const THRESHOLD: usize = 5;
    pub const BITCRUSH: usize = 6;
    pub const DETUNE: usize = 7;
    pub const DRIFT: usize = 8;
    pub const FM: usize = 9;
    pub const FM_DEPTH: usize = 10;
    pub const AUDIO_IN: usize = 11;
}

impl Default for SurgeAlias {
    /// Surge's defaults: the sine, no wrap or mask, the threshold at half, no crush, the additive
    /// harmonics at 1 / n, a spread of 20 cents ready.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            wrap: 0.0,
            mask: 0.0,
            threshold: 0.5,
            bits: 8.0,
            detune: 20.0,
            drift: 0.0,
            fm_depth: 0.0,
            wave: Wave::Sine,
            ramp_unmasked: false,
            harmonics: default_harmonics(),
            voices: 1,
            absolute: false,
            wide: false,
            character: Character::Neutral,
            retrigger: false,
        }
    }
}

struct AliasVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Alias,
    raisers: [Raiser; 3],
    lowerers: [Lowerer; 2],
    wide: bool,
    absolute: bool,
    begin: bool,
}

impl ModuleSpec for SurgeAlias {
    fn name(&self) -> &'static str {
        "alias (Surge XT)"
    }

    fn short_name(&self) -> &'static str {
        "alias"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice { chosen: self.wave.index(), options: SHAPES },
            },
            Setting { category: "", name: "ramp unmasked", value: SettingValue::Switch(self.ramp_unmasked) },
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
        ];
        for (h, name) in HARMONIC_NAMES.iter().enumerate() {
            settings.push(Setting {
                category: "additive",
                name,
                value: SettingValue::Number { value: f64::from(self.harmonics[h]), unit: "" },
            });
        }
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        // Only the ramp folds unmasked, and only the additive wave's table is its harmonics.
        if self.wave != Wave::Ramp {
            unused.push("ramp unmasked");
        }
        if self.wave != Wave::Additive {
            unused.extend(HARMONIC_NAMES);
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
            "shape" => changed.wave = Wave::ALL[change.choice(SHAPES)?],
            "ramp unmasked" => changed.ramp_unmasked = change.switch()?,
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
            _ => match HARMONIC_NAMES.iter().position(|&h| h == name) {
                Some(h) => changed.harmonics[h] = (change.number()? as f32).clamp(-1.0, 1.0),
                None => return Err(EditError::NoSuchSetting),
            },
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let detune = if self.absolute {
            Input::parameter("unison detune", self.detune, Combines::Adds)
                .unit("hertz")
                .range(0.0, 192.0)
                .nudged_by(0.5)
        } else {
            Input::parameter("unison detune", self.detune, Combines::Adds)
                .unit("cents")
                .range(0.0, 1200.0)
                .nudged_by(1.0)
        };
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("wrap", self.wrap, Combines::Adds),
            Input::parameter("mask", self.mask, Combines::Adds).used(self.wave != Wave::Noise),
            Input::parameter("threshold", self.threshold, Combines::Adds),
            Input::parameter("bitcrush", self.bits, Combines::Adds).unit("bits").range(1.0, 8.0).nudged_by(0.5),
            detune.used(self.voices > 1),
            Input::parameter("drift", self.drift, Combines::Adds),
            Input::mono_audio("FM"),
            Input::parameter("FM depth", self.fm_depth, Combines::Adds).range(0.0, 16.0).depth(0.0, 1.0),
            Input::audio("audio in").used(self.wave == Wave::AudioIn),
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
        Each::<AliasVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = Setup {
            voices: self.voices,
            absolute: self.absolute,
            stereo: self.wide,
            retrigger: self.retrigger,
            character: self.character,
            wave: self.wave,
            ramp_unmasked: self.ramp_unmasked,
            harmonics: self.harmonics,
        };
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            AliasVoice {
                osc: Alias::new(setup, rate, voice),
                factor,
                raisers: [Raiser::default(); 3],
                lowerers: [Lowerer::default(); 2],
                wide: self.wide,
                absolute: self.absolute,
                begin: true,
            }
        })
    }
}

impl AliasVoice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type A = SurgeAlias;
        let detune = inputs.mono(A::DETUNE)[at];
        Controls {
            wrap: inputs.mono(A::WRAP)[at],
            mask: inputs.mono(A::MASK)[at],
            threshold: inputs.mono(A::THRESHOLD)[at],
            bits: inputs.mono(A::BITCRUSH)[at],
            detune: if self.absolute { detune / 16.0 } else { detune / 100.0 },
            drift: inputs.mono(A::DRIFT)[at],
            fm_depth: inputs.mono(A::FM_DEPTH)[at],
        }
    }
}

impl Voice for AliasVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeAlias::PITCH)[0];
        let fm = inputs.mono(SurgeAlias::FM);
        let audio = inputs.stereo(SurgeAlias::AUDIO_IN);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.osc.init();
                self.begin = false;
            }
            let mut raised = [[0.0f32; 2]; 3];
            self.raisers[0].raise(self.factor, fm[at], &mut raised[0]);
            self.raisers[1].raise(self.factor, audio[0][at], &mut raised[1]);
            self.raisers[2].raise(self.factor, audio[1][at], &mut raised[2]);
            let mut high = [[0.0f32; 2]; 2];
            for k in 0..self.factor.times() {
                if self.osc.at_block_start() {
                    self.osc.begin_block(note_of(pitch[at]), self.controls(&inputs, at));
                }
                let [l, r] = self.osc.next(raised[0][k], [raised[1][k], raised[2][k]]);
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
        self.raisers = [Raiser::default(); 3];
        self.lowerers = [Lowerer::default(); 2];
    }
}
