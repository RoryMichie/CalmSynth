//! The wavetable oscillator XT: Surge XT's Wavetable, its table read a sample at a time as steps
//! at the frame's own length, between frames by the morph, with Surge's skews, saturation,
//! formant, and up to 16 unison copies. The arithmetic is calmsynth_dsp::surge::wavetable, and the
//! table as Surge keeps it, its frames at their own length with Surge's mipmaps, is
//! calmsynth_dsp::surge::table; here are the module's ports.
//!
//! Its table is a CalmSynth wavetable, loaded as any is, read back at the frame length Surge plays
//! it at: the frame size setting, or where that is "detected", the shortest that holds the table's
//! harmonics (at least 256). A table from a Surge .wt of 1024-sample frames is had back exactly at
//! 1024. It runs at twice the host's rate and is brought down as Surge's scene is, its controls
//! taken every 32 samples from the note, as the classic oscillator's are (classic.rs, which
//! says more).
//!
//! Tested in dsp/src/surge/wavetable.rs and table.rs (a table of short frames had back exactly,
//! mipmaps that keep what is low, the morph from a saw to a square, a formant that keeps the pitch,
//! extremes bounded) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::table::{SIZES, SurgeTable};
use calmsynth_dsp::surge::wavetable::{Controls, Setup, SurgeWavetable as Oscillator};
use calmsynth_dsp::surge::{MOST_UNISON, note_of};
use calmsynth_dsp::wavetable::Wavetable;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The frame sizes the setting offers: detected, then each power of two.
const FRAME_SIZES: &[&str] = &["detected", "16", "32", "64", "128", "256", "512", "1024", "2048"];

/// Surge XT's Wavetable oscillator.
#[derive(Clone, Debug)]
pub struct SurgeWavetable {
    pub table: Arc<Wavetable>,
    pub table_name: String,
    /// The frame length to read the table at, or none to detect it.
    pub frame_size: Option<usize>,
    /// The table as Surge reads it, made when the table or frame size is set.
    surge_table: Arc<SurgeTable>,
    pub pitch: f32,
    pub tracking: f64,
    pub morph: f32,
    pub skew_vertical: f32,
    pub saturate: f32,
    /// Semitones.
    pub formant: f32,
    pub skew_horizontal: f32,
    /// Cents, or hertz where `absolute`.
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub voices: usize,
    pub absolute: bool,
    pub wide: bool,
    pub retrigger: bool,
    pub continuous: bool,
    pub legacy: bool,
}

impl SurgeWavetable {
    pub const PITCH: usize = 0;
    pub const MORPH: usize = 3;
    pub const SKEW_VERTICAL: usize = 4;
    pub const SATURATE: usize = 5;
    pub const FORMANT: usize = 6;
    pub const SKEW_HORIZONTAL: usize = 7;
    pub const DETUNE: usize = 8;
    pub const DRIFT: usize = 9;
    pub const FM: usize = 10;
    pub const FM_DEPTH: usize = 11;

    /// Surge's defaults, reading `table`.
    pub fn new(table: Arc<Wavetable>, name: impl Into<String>) -> Self {
        let surge_table = Arc::new(SurgeTable::from_wavetable(&table, None));
        Self {
            table,
            table_name: name.into(),
            frame_size: None,
            surge_table,
            pitch: 0.0,
            tracking: 1.0,
            morph: 0.0,
            skew_vertical: 0.0,
            saturate: 0.0,
            formant: 0.0,
            skew_horizontal: 0.0,
            detune: 10.0,
            drift: 0.0,
            fm_depth: 0.0,
            voices: 1,
            absolute: false,
            wide: false,
            retrigger: false,
            continuous: true,
            legacy: false,
        }
    }

    /// The same with the table read again, as its table or frame size now say.
    fn reread(mut self) -> Self {
        self.surge_table = Arc::new(SurgeTable::from_wavetable(&self.table, self.frame_size));
        self
    }

    /// The frame length the table is read at.
    pub fn frame_length(&self) -> usize {
        self.surge_table.size
    }
}

struct WavetableVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Oscillator,
    table: Arc<SurgeTable>,
    raiser: Raiser,
    lowerers: [Lowerer; 2],
    wide: bool,
    absolute: bool,
    begin: bool,
}

impl ModuleSpec for SurgeWavetable {
    fn name(&self) -> &'static str {
        "wavetable (Surge XT)"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn tables(&self) -> Vec<(&'static str, Arc<Wavetable>)> {
        vec![("table", Arc::clone(&self.table))]
    }

    fn settings(&self) -> Vec<Setting> {
        let frame_choice = self.frame_size.and_then(|size| SIZES.iter().position(|&s| s == size)).map_or(0, |p| p + 1);
        vec![
            Setting { category: "", name: "table", value: SettingValue::Table { name: self.table_name.clone() } },
            Setting {
                category: "",
                name: "frame size",
                value: SettingValue::Choice { chosen: frame_choice, options: FRAME_SIZES },
            },
            Setting { category: "", name: "continuous morph", value: SettingValue::Switch(self.continuous) },
            Setting { category: "", name: "legacy morph", value: SettingValue::Switch(self.legacy) },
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
        let mut unused = Vec::new();
        // A table of one frame has nothing to morph between: its one frame is read throughout.
        if self.surge_table.frames == 1 {
            unused.extend(["continuous morph", "legacy morph"]);
        }
        // One copy is panned to the middle, both sides alike. Detune in hertz stays: it scales
        // the drift too.
        if self.voices == 1 {
            unused.push("wide");
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "table" => match change {
                SettingChange::Table(table, name) => {
                    changed.table = Arc::clone(table);
                    changed.table_name = name.clone();
                    changed = changed.reread();
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "frame size" => {
                let chosen = change.choice(FRAME_SIZES)?;
                changed.frame_size = if chosen == 0 { None } else { Some(SIZES[chosen - 1]) };
                changed = changed.reread();
            }
            "continuous morph" => changed.continuous = change.switch()?,
            "legacy morph" => changed.legacy = change.switch()?,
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
            Input::parameter("morph", self.morph, Combines::Adds).used(self.surge_table.frames > 1),
            Input::parameter("skew vertical", self.skew_vertical, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("saturate", self.saturate, Combines::Adds),
            Input::parameter("formant", self.formant, Combines::Adds)
                .unit("semitones")
                .range(0.0, 60.0)
                .depth(0.0, 12.0)
                .nudged_by(1.0),
            Input::parameter("skew horizontal", self.skew_horizontal, Combines::Adds).range(-1.0, 1.0),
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
        Each::<WavetableVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = Setup {
            voices: self.voices,
            absolute: self.absolute,
            stereo: self.wide,
            retrigger: self.retrigger,
            continuous: self.continuous,
            legacy: self.legacy,
        };
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            WavetableVoice {
                osc: Oscillator::new(setup, rate, voice),
                factor,
                table: Arc::clone(&self.surge_table),
                raiser: Raiser::default(),
                lowerers: [Lowerer::default(); 2],
                wide: self.wide,
                absolute: self.absolute,
                begin: true,
            }
        })
    }
}

impl WavetableVoice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type W = SurgeWavetable;
        let detune = inputs.mono(W::DETUNE)[at];
        Controls {
            morph: inputs.mono(W::MORPH)[at],
            skew_vertical: inputs.mono(W::SKEW_VERTICAL)[at],
            saturate: inputs.mono(W::SATURATE)[at],
            formant: inputs.mono(W::FORMANT)[at],
            skew_horizontal: inputs.mono(W::SKEW_HORIZONTAL)[at],
            detune: if self.absolute { detune / 16.0 } else { detune / 100.0 },
            drift: inputs.mono(W::DRIFT)[at],
            fm_depth: inputs.mono(W::FM_DEPTH)[at],
        }
    }
}

impl Voice for WavetableVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeWavetable::PITCH)[0];
        let fm = inputs.mono(SurgeWavetable::FM);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                let controls = self.controls(&inputs, at);
                self.osc.init(&self.table, note_of(pitch[at]), controls);
                self.begin = false;
            }
            let mut raised = [0.0f32; 2];
            self.raiser.raise(self.factor, fm[at], &mut raised);
            let mut high = [[0.0f32; 2]; 2];
            for (k, &fm) in raised[..self.factor.times()].iter().enumerate() {
                if self.osc.at_block_start() {
                    let controls = self.controls(&inputs, at);
                    self.osc.begin_block(&self.table, note_of(pitch[at]), controls);
                }
                let [l, r] = self.osc.next(&self.table, fm);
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
