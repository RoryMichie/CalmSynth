//! The S&H noise oscillator: Surge XT's S&H Noise, random levels held two to a cycle at the
//! pitch, with correlation, hard sync, a low and a high cut, and up to 16 unison copies. The
//! arithmetic is calmsynth_dsp::surge::sample_hold; here are the module's ports, in natural
//! units where Surge's are not.
//!
//! It runs at twice the host's rate and is brought down by Surge's halfband, its controls taken
//! every 32 samples from the note, and its FM input raised by the halfband, as the SXT classic
//! oscillator does (classic.rs says why). How each port maps to Surge's parameter:
//!
//! * correlation, width: as Surge's, -1 to 1 and 0 to 1 for -100 % to 100 % and 0 to 100 %;
//! * low cut, high cut: hertz, 440 * 2^(v / 12) of Surge's v; on only where their settings are;
//! * sync: semitones, as Surge's;
//! * unison detune: cents, 100 times Surge's value (1200 times where extended), or hertz with
//!   detune in hertz on, 16 times it;
//! * FM depth: Surge's scene FM depth as a gain, 10^(dB / 20);
//! * economy: Surge's Economy Mode, the sync's deform, on for a new oscillator as in Surge.
//!
//! Tested in dsp/src/surge/sample_hold.rs (correlation ties or opposes neighbouring holds, the
//! levels, everything at once bounded, economy) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::sample_hold::{Controls, SampleHold, Setup};
use calmsynth_dsp::surge::{MOST_UNISON, note_of};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::ports::{cut_input, detune_input, surge_detune};

/// Surge XT's S&H Noise oscillator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeSampleHold {
    pub pitch: f32,
    pub tracking: f64,
    pub correlation: f32,
    pub width: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub sync: f32,
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub low_cut_on: bool,
    pub high_cut_on: bool,
    pub economy: bool,
    pub voices: usize,
    pub absolute: bool,
    pub wide: bool,
    pub retrigger: bool,
}

impl SurgeSampleHold {
    pub const PITCH: usize = 0;
    pub const CORRELATION: usize = 3;
    pub const WIDTH: usize = 4;
    pub const LOW_CUT: usize = 5;
    pub const HIGH_CUT: usize = 6;
    pub const SYNC: usize = 7;
    pub const DETUNE: usize = 8;
    pub const DRIFT: usize = 9;
    pub const FM: usize = 10;
    pub const FM_DEPTH: usize = 11;
}

impl Default for SurgeSampleHold {
    /// Surge's defaults: no correlation, the holds even, both cuts off, no sync with economy on,
    /// one copy with a spread of 10 cents ready, begun at a random place.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            tracking: 1.0,
            correlation: 0.0,
            width: 0.5,
            low_cut: 13.75,
            high_cut: 25_087.707,
            sync: 0.0,
            detune: 10.0,
            drift: 0.0,
            fm_depth: 0.0,
            low_cut_on: false,
            high_cut_on: false,
            economy: true,
            voices: 1,
            absolute: false,
            wide: false,
            retrigger: false,
        }
    }
}

struct SampleHoldVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: SampleHold,
    raiser: Raiser,
    lowerers: [Lowerer; 2],
    wide: bool,
    absolute: bool,
    begin: bool,
}

impl ModuleSpec for SurgeSampleHold {
    fn name(&self) -> &'static str {
        "S&H noise (Surge XT)"
    }

    fn short_name(&self) -> &'static str {
        "S&H noise"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "low cut on", value: SettingValue::Switch(self.low_cut_on) },
            Setting { category: "", name: "high cut on", value: SettingValue::Switch(self.high_cut_on) },
            Setting { category: "", name: "economy", value: SettingValue::Switch(self.economy) },
            Setting {
                category: "",
                name: "unison voices",
                value: SettingValue::Whole { value: self.voices as i64, least: 1, most: MOST_UNISON as i64 },
            },
            Setting { category: "", name: "detune in hertz", value: SettingValue::Switch(self.absolute) },
            Setting { category: "", name: "wide", value: SettingValue::Switch(self.wide) },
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
            "low cut on" => changed.low_cut_on = change.switch()?,
            "high cut on" => changed.high_cut_on = change.switch()?,
            "economy" => changed.economy = change.switch()?,
            "unison voices" => changed.voices = change.whole(1, MOST_UNISON as i64)? as usize,
            "detune in hertz" => {
                changed.absolute = change.switch()?;
                if changed.absolute != self.absolute {
                    changed.detune = if changed.absolute { self.detune * 0.16 } else { self.detune / 0.16 };
                }
            }
            "wide" => changed.wide = change.switch()?,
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
            Input::parameter("correlation", self.correlation, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("width", self.width, Combines::Adds),
            cut_input("low cut", self.low_cut).used(self.low_cut_on),
            cut_input("high cut", self.high_cut).used(self.high_cut_on),
            Input::parameter("sync", self.sync, Combines::Adds)
                .unit("semitones")
                .range(0.0, 60.0)
                .depth(0.0, 12.0)
                .nudged_by(1.0),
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
        Each::<SampleHoldVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = Setup {
            voices: self.voices,
            absolute: self.absolute,
            stereo: self.wide,
            retrigger: self.retrigger,
            economy: self.economy,
            low_cut: self.low_cut_on,
            high_cut: self.high_cut_on,
        };
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            SampleHoldVoice {
                osc: SampleHold::new(setup, rate, voice),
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

impl SampleHoldVoice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type C = SurgeSampleHold;
        Controls {
            correlation: inputs.mono(C::CORRELATION)[at],
            width: inputs.mono(C::WIDTH)[at],
            low_cut: inputs.mono(C::LOW_CUT)[at],
            high_cut: inputs.mono(C::HIGH_CUT)[at],
            sync: inputs.mono(C::SYNC)[at],
            detune: surge_detune(inputs.mono(C::DETUNE)[at], self.absolute),
            drift: inputs.mono(C::DRIFT)[at],
            fm_depth: inputs.mono(C::FM_DEPTH)[at],
        }
    }
}

impl Voice for SampleHoldVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeSampleHold::PITCH)[0];
        let fm = inputs.mono(SurgeSampleHold::FM);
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
