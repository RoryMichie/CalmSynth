//! The modern oscillator: Surge XT's Modern, a saw, a pulse, and a third wave (triangle,
//! square, or sine) mixed, each drawn by differentiated polynomials, with hard sync, a sub, and up
//! to 16 unison copies. The arithmetic is calmsynth_dsp::surge::modern; here are the module's
//! ports.
//!
//! It runs at twice the host's rate and is brought down as Surge's scene is, its controls taken
//! every 32 samples from the note, as the classic oscillator's are (classic.rs, which says
//! more). Its FM input moves the phase rather than the frequency, as Surge's Modern does.
//!
//! How the importer turns Surge's stored values into these ports:
//!
//! * sawtooth, pulse, and the third wave: the same, -1 to 1; a deactivated one is its "on" switch
//!   off.
//! * width: the same, 0 to 1. sync: semitones, the same.
//! * the third wave's deform: its low four bits are the third wave (0 triangle, 1 square, 2 sine),
//!   bit 10 the sub, bit 11 sub skips sync, bit 12 sub two octaves down.
//! * unison detune: cents, 100 times Surge's value as `get_extended` gives it (0 to 1 semitone, or
//!   12 extended); in hertz with Surge's absolute, 16 times it.
//!
//! Tested in dsp/src/surge/modern.rs (the saw, the pulse as a square, the triangle, the sub, sync
//! and extremes bounded) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::common::Character;
use calmsynth_dsp::surge::modern::{Controls, Modern, Multitype, Setup};
use calmsynth_dsp::surge::{MOST_UNISON, note_of};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::{CHARACTERS, character_choice, character_of};

const THIRD_WAVES: &[&str] = &["triangle", "square", "sine"];

/// Surge XT's Modern oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeModern {
    pub pitch: f32,
    pub tracking: f64,
    pub saw: f32,
    pub pulse: f32,
    pub third: f32,
    pub width: f32,
    /// Semitones.
    pub sync: f32,
    /// Cents, or hertz where `absolute`.
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub multitype: Multitype,
    pub sub: bool,
    pub sub_two_down: bool,
    pub sub_skips_sync: bool,
    pub saw_on: bool,
    pub pulse_on: bool,
    pub third_on: bool,
    pub voices: usize,
    pub absolute: bool,
    pub wide: bool,
    pub character: Character,
    pub retrigger: bool,
}

impl SurgeModern {
    pub const PITCH: usize = 0;
    pub const SAW: usize = 3;
    pub const PULSE: usize = 4;
    pub const THIRD: usize = 5;
    pub const WIDTH: usize = 6;
    pub const SYNC: usize = 7;
    pub const DETUNE: usize = 8;
    pub const DRIFT: usize = 9;
    pub const FM: usize = 10;
    pub const FM_DEPTH: usize = 11;

    /// Whether the sub is all that sounds: the saw and pulse off, the third wave on as a sub.
    fn sub_only(&self) -> bool {
        self.third_on && self.sub && !self.saw_on && !self.pulse_on
    }
}

impl Default for SurgeModern {
    /// Surge's defaults: the saw at half, the pulse and triangle silent, a spread of 20 cents ready.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            saw: 0.5,
            pulse: 0.0,
            third: 0.0,
            width: 0.5,
            sync: 0.0,
            detune: 20.0,
            drift: 0.0,
            fm_depth: 0.0,
            multitype: Multitype::Triangle,
            sub: false,
            sub_two_down: false,
            sub_skips_sync: false,
            saw_on: true,
            pulse_on: true,
            third_on: true,
            voices: 1,
            absolute: false,
            wide: false,
            character: Character::Neutral,
            retrigger: false,
        }
    }
}

struct ModernVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Modern,
    raiser: Raiser,
    lowerers: [Lowerer; 2],
    wide: bool,
    absolute: bool,
    begin: bool,
}

fn multitype_choice(m: Multitype) -> usize {
    match m {
        Multitype::Triangle => 0,
        Multitype::Square => 1,
        Multitype::Sine => 2,
    }
}

impl ModuleSpec for SurgeModern {
    fn name(&self) -> &'static str {
        "modern (Surge XT)"
    }

    fn short_name(&self) -> &'static str {
        "modern"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        let switch = |name, on| Setting { category: "", name, value: SettingValue::Switch(on) };
        vec![
            Setting {
                category: "",
                name: "third wave",
                value: SettingValue::Choice { chosen: multitype_choice(self.multitype), options: THIRD_WAVES },
            },
            switch("sub", self.sub),
            switch("sub two octaves down", self.sub_two_down),
            switch("sub skips sync", self.sub_skips_sync),
            switch("sawtooth on", self.saw_on),
            switch("pulse on", self.pulse_on),
            switch("third on", self.third_on),
            Setting {
                category: "",
                name: "unison voices",
                value: SettingValue::Whole { value: self.voices as i64, least: 1, most: MOST_UNISON as i64 },
            },
            switch("detune in hertz", self.absolute),
            switch("wide", self.wide),
            Setting {
                category: "",
                name: "character",
                value: SettingValue::Choice { chosen: character_choice(self.character), options: CHARACTERS },
            },
            switch("retrigger", self.retrigger),
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        // The third wave's shape and its sub are read only with it on; the sub's octave and
        // sync only as a sub.
        if !self.third_on {
            unused.extend(["third wave", "sub"]);
        }
        if !self.third_on || !self.sub {
            unused.extend(["sub two octaves down", "sub skips sync"]);
        }
        // One copy sits at the note, panned to the middle; and the sub alone is one copy, the
        // same on both sides, however many the saw and pulse would have. (The count of copies
        // stays shown even so: each draws from the random stream the sub's drift draws from.)
        if self.voices == 1 || self.sub_only() {
            unused.extend(["detune in hertz", "wide"]);
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "third wave" => {
                changed.multitype =
                    [Multitype::Triangle, Multitype::Square, Multitype::Sine][change.choice(THIRD_WAVES)?]
            }
            "sub" => changed.sub = change.switch()?,
            "sub two octaves down" => changed.sub_two_down = change.switch()?,
            "sub skips sync" => changed.sub_skips_sync = change.switch()?,
            "sawtooth on" => changed.saw_on = change.switch()?,
            "pulse on" => changed.pulse_on = change.switch()?,
            "third on" => changed.third_on = change.switch()?,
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
            Input::parameter("sawtooth", self.saw, Combines::Adds).range(-1.0, 1.0).used(self.saw_on),
            Input::parameter("pulse", self.pulse, Combines::Adds).range(-1.0, 1.0).used(self.pulse_on),
            Input::parameter("third", self.third, Combines::Adds).range(-1.0, 1.0).used(self.third_on),
            Input::parameter("width", self.width, Combines::Adds).used(self.pulse_on),
            Input::parameter("sync", self.sync, Combines::Adds)
                .unit("semitones")
                .range(0.0, 60.0)
                .depth(0.0, 12.0)
                .nudged_by(1.0),
            detune.used(self.voices > 1 && !self.sub_only()),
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
        Each::<ModernVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = Setup {
            voices: self.voices,
            absolute: self.absolute,
            stereo: self.wide,
            retrigger: self.retrigger,
            character: self.character,
            multitype: self.multitype,
            sub: self.sub,
            sub_two_down: self.sub_two_down,
            sub_skips_sync: self.sub_skips_sync,
            saw_on: self.saw_on,
            pulse_on: self.pulse_on,
            third_on: self.third_on,
        };
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            ModernVoice {
                osc: Modern::new(setup, rate, voice),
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

impl ModernVoice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type M = SurgeModern;
        let detune = inputs.mono(M::DETUNE)[at];
        Controls {
            saw: inputs.mono(M::SAW)[at],
            pulse: inputs.mono(M::PULSE)[at],
            third: inputs.mono(M::THIRD)[at],
            width: inputs.mono(M::WIDTH)[at],
            sync: inputs.mono(M::SYNC)[at],
            detune: if self.absolute { detune / 16.0 } else { detune / 100.0 },
            drift: inputs.mono(M::DRIFT)[at],
            fm_depth: inputs.mono(M::FM_DEPTH)[at],
        }
    }
}

impl Voice for ModernVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeModern::PITCH)[0];
        let fm = inputs.mono(SurgeModern::FM);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                self.osc.init(note_of(pitch[at]));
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
