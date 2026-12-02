//! The classic oscillator: Surge XT's Classic, its saw, pulse, and sub on one shape, with hard
//! sync and up to 16 unison copies. The arithmetic is calmsynth_dsp::surge::classic; here are the
//! module's ports, in natural units where Surge's are not.
//!
//! It runs at twice the host's rate, as Surge's oscillators do, and is brought down by the halfband
//! Surge brings its scene down by (calmsynth_dsp::oversample), so one heard alone is Surge's scene
//! with nothing after the oscillator. Surge takes its controls once every 32 samples, counted here
//! from the note, so it is the same whatever the host's blocks. Its FM input is a sound at the
//! host's rate, raised by the halfband: Surge's FM reads its modulator at twice the rate, so a
//! modulator's content above half the host's rate, and the halfbands' few samples' lateness, are
//! the difference.
//!
//! Each note begins it afresh, as each of Surge's voices begins its oscillators: at the start of
//! the wave with retrigger on, and at a random place in it, each copy its own, with it off.
//!
//! Tested in dsp/src/surge/classic.rs (a saw's harmonics fall as 1 / n, a shape of -1 is a square,
//! the sub is an octave down, wide unison differs side to side, sync and extreme pitches stay
//! bounded) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::classic::{Classic, Controls, Setup};
use calmsynth_dsp::surge::common::Character;
use calmsynth_dsp::surge::{MOST_UNISON, note_of};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::{CHARACTERS, character_choice, character_of};

/// Surge XT's Classic oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeClassic {
    /// Where the pitch rests, in semitones from the note, and how far it follows the keys.
    pub pitch: f32,
    pub tracking: f64,
    pub shape: f32,
    pub width1: f32,
    pub width2: f32,
    pub sub: f32,
    /// Semitones.
    pub sync: f32,
    /// Cents, or hertz where `absolute`.
    pub detune: f32,
    pub drift: f32,
    /// A multiplier of the FM input: Surge's FM depth as a gain, its 0 dB being 1.
    pub fm_depth: f32,
    pub voices: usize,
    pub absolute: bool,
    pub wide: bool,
    pub character: Character,
    pub retrigger: bool,
}

impl SurgeClassic {
    pub const PITCH: usize = 0;
    pub const SHAPE: usize = 3;
    pub const WIDTH1: usize = 4;
    pub const WIDTH2: usize = 5;
    pub const SUB: usize = 6;
    pub const SYNC: usize = 7;
    pub const DETUNE: usize = 8;
    pub const DRIFT: usize = 9;
    pub const FM: usize = 10;
    pub const FM_DEPTH: usize = 11;
}

impl Default for SurgeClassic {
    /// Surge's defaults: a saw, the widths at half, one copy with a spread of 10 cents ready, the
    /// character neutral, the wave begun at a random place.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            shape: 0.0,
            width1: 0.5,
            width2: 0.5,
            sub: 0.0,
            sync: 0.0,
            detune: 10.0,
            drift: 0.0,
            fm_depth: 0.0,
            voices: 1,
            absolute: false,
            wide: false,
            character: Character::Neutral,
            retrigger: false,
        }
    }
}

impl SurgeClassic {
    fn setup(&self) -> Setup {
        Setup {
            voices: self.voices,
            absolute: self.absolute,
            stereo: self.wide,
            character: self.character,
            retrigger: self.retrigger,
        }
    }
}

struct ClassicVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Classic,
    /// The FM input raised, and each side brought down.
    raiser: Raiser,
    lowerers: [Lowerer; 2],
    wide: bool,
    absolute: bool,
    /// Whether the next sample begins the note.
    begin: bool,
}

impl ModuleSpec for SurgeClassic {
    fn name(&self) -> &'static str {
        "classic (Surge XT)"
    }

    fn short_name(&self) -> &'static str {
        "classic"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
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
        // One copy is panned to the middle, both sides alike. Detune in hertz stays: it scales
        // the drift too.
        if self.voices == 1 { vec!["wide"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "unison voices" => changed.voices = change.whole(1, MOST_UNISON as i64)? as usize,
            "detune in hertz" => {
                changed.absolute = change.switch()?;
                // The spread keeps its meaning near enough: Surge shows 16 Hz at a whole
                // semitone's setting.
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
            Input::parameter("shape", self.shape, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("width 1", self.width1, Combines::Adds),
            Input::parameter("width 2", self.width2, Combines::Adds),
            Input::parameter("sub mix", self.sub, Combines::Adds),
            Input::parameter("sync", self.sync, Combines::Adds)
                .unit("semitones")
                .range(0.0, 60.0)
                .depth(0.0, 12.0)
                .nudged_by(1.0),
            detune.used(self.voices > 1),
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
        Each::<ClassicVoice>::memory(voices)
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
            ClassicVoice {
                osc: Classic::new(setup, rate, voice),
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

impl ClassicVoice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type C = SurgeClassic;
        let detune = inputs.mono(C::DETUNE)[at];
        Controls {
            shape: inputs.mono(C::SHAPE)[at],
            width1: inputs.mono(C::WIDTH1)[at],
            width2: inputs.mono(C::WIDTH2)[at],
            sub: inputs.mono(C::SUB)[at],
            sync: inputs.mono(C::SYNC)[at],
            detune: if self.absolute { detune / 16.0 } else { detune / 100.0 },
            drift: inputs.mono(C::DRIFT)[at],
            fm_depth: inputs.mono(C::FM_DEPTH)[at],
        }
    }
}

impl Voice for ClassicVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeClassic::PITCH)[0];
        let fm = inputs.mono(SurgeClassic::FM);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.osc.init(note_of(pitch[at]), self.controls(&inputs, at));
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
