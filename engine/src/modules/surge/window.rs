//! The window oscillator: Surge XT's Window, grains of a wavetable's frame through one of
//! Surge's nine windows, a cycle of the note each, in Surge's integer arithmetic, with its formant,
//! morph, low and high cuts, and up to 15 unison copies. The arithmetic is
//! calmsynth_dsp::surge::window, and the table as Surge keeps it, in 15-bit integers with integer
//! mipmaps, calmsynth_dsp::surge::table; here are the module's ports.
//!
//! Its table is a CalmSynth wavetable read at a frame length as the wavetable oscillator XT's is
//! (its table and frame size settings work the same way). It runs at twice the host's rate and is
//! brought down as Surge's scene is, its controls taken every 32 samples from the note, as the SXT
//! classic oscillator's are (classic.rs, which says more). It has no character filter, as Surge's
//! Window has none.
//!
//! How the importer turns Surge's stored values into these ports:
//!
//! * morph: the same, 0 to 1; Surge's extended morph is the continuous morph setting (a way of
//!   moving between frames, not a wider range).
//! * formant: semitones, the same (Surge's -60 to 60).
//! * low cut and high cut: hertz, 440 * 2^(v / 12) from Surge's v of -60 to 70; a deactivated cut is
//!   its switch off.
//! * unison detune: cents, 100 times Surge's value as `get_extended` gives it (0 to 1 semitone, or
//!   12 extended, so 0 to 1200 cents); in hertz with Surge's absolute, 16 times it.
//! * window: Surge's index, 0 to 8, in its menu's order.
//!
//! Tested in dsp/src/surge/window.rs (Surge's window table, a grain the window times the frame,
//! the formant, the cuts, wide unison, extremes) and testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::note_of;
use calmsynth_dsp::surge::table::{SIZES, SurgeTable};
use calmsynth_dsp::surge::window::{Controls, LEAST_CUT, MOST_CUT, MOST_WINDOW_UNISON, Setup, Window};
use calmsynth_dsp::wavetable::Wavetable;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const FRAME_SIZES: &[&str] = &["detected", "16", "32", "64", "128", "256", "512", "1024", "2048"];
/// Surge's windows, in its menu's order.
const WINDOWS: &[&str] =
    &["triangle", "cosine", "blend 1", "blend 2", "blend 3", "sawtooth", "sine", "square", "rectangle"];

/// Surge XT's Window oscillator.
#[derive(Clone, Debug)]
pub struct SurgeWindow {
    pub table: Arc<Wavetable>,
    pub table_name: String,
    pub frame_size: Option<usize>,
    surge_table: Arc<SurgeTable>,
    pub pitch: f32,
    pub tracking: f64,
    pub morph: f32,
    /// Semitones.
    pub formant: f32,
    /// Hertz.
    pub low_cut: f32,
    pub high_cut: f32,
    /// Cents, or hertz where `absolute`.
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
    pub window: usize,
    pub voices: usize,
    pub absolute: bool,
    pub wide: bool,
    pub retrigger: bool,
    pub continuous: bool,
    pub low_cut_on: bool,
    pub high_cut_on: bool,
}

impl SurgeWindow {
    pub const PITCH: usize = 0;
    pub const MORPH: usize = 3;
    pub const FORMANT: usize = 4;
    pub const LOW_CUT: usize = 5;
    pub const HIGH_CUT: usize = 6;
    pub const DETUNE: usize = 7;
    pub const DRIFT: usize = 8;
    pub const FM: usize = 9;
    pub const FM_DEPTH: usize = 10;

    /// Surge's defaults, reading `table`: the triangle window, the cuts off at their ends, the
    /// grain begun at a random place.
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
            formant: 0.0,
            low_cut: LEAST_CUT,
            high_cut: MOST_CUT,
            detune: 10.0,
            drift: 0.0,
            fm_depth: 0.0,
            window: 0,
            voices: 1,
            absolute: false,
            wide: false,
            retrigger: false,
            continuous: false,
            low_cut_on: false,
            high_cut_on: false,
        }
    }

    fn reread(mut self) -> Self {
        self.surge_table = Arc::new(SurgeTable::from_wavetable(&self.table, self.frame_size));
        self
    }

    /// The frame length the table is read at.
    pub fn frame_length(&self) -> usize {
        self.surge_table.size
    }
}

struct WindowVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (super::twice).
    factor: Factor,
    osc: Window,
    table: Arc<SurgeTable>,
    raiser: Raiser,
    lowerers: [Lowerer; 2],
    wide: bool,
    absolute: bool,
    begin: bool,
}

impl ModuleSpec for SurgeWindow {
    fn name(&self) -> &'static str {
        "window (Surge XT)"
    }

    fn short_name(&self) -> &'static str {
        "window"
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
            Setting {
                category: "",
                name: "window",
                value: SettingValue::Choice { chosen: self.window, options: WINDOWS },
            },
            Setting { category: "", name: "continuous morph", value: SettingValue::Switch(self.continuous) },
            Setting { category: "", name: "low cut on", value: SettingValue::Switch(self.low_cut_on) },
            Setting { category: "", name: "high cut on", value: SettingValue::Switch(self.high_cut_on) },
            Setting {
                category: "",
                name: "unison voices",
                value: SettingValue::Whole { value: self.voices as i64, least: 1, most: MOST_WINDOW_UNISON as i64 },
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
            unused.push("continuous morph");
        }
        // One copy sits at the note, its gains even: no spread to measure, and the sides differ
        // only by the rounding of the stereo path's extra shift, some 144 dB down.
        if self.voices == 1 {
            unused.extend(["detune in hertz", "wide"]);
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
            "window" => changed.window = change.choice(WINDOWS)?,
            "continuous morph" => changed.continuous = change.switch()?,
            "low cut on" => changed.low_cut_on = change.switch()?,
            "high cut on" => changed.high_cut_on = change.switch()?,
            "unison voices" => changed.voices = change.whole(1, MOST_WINDOW_UNISON as i64)? as usize,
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
        let cut = |name, value| {
            Input::parameter(name, value, Combines::Adds).unit("hertz").range(LEAST_CUT, MOST_CUT).nudged_by(10.0)
        };
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("morph", self.morph, Combines::Adds).used(self.surge_table.frames > 1),
            Input::parameter("formant", self.formant, Combines::Adds)
                .unit("semitones")
                .range(-60.0, 60.0)
                .depth(-12.0, 12.0)
                .nudged_by(1.0),
            cut("low cut", self.low_cut).used(self.low_cut_on),
            cut("high cut", self.high_cut).used(self.high_cut_on),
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
        Each::<WindowVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (factor, rate) = super::twice(config);
        let setup = Setup {
            voices: self.voices,
            absolute: self.absolute,
            stereo: self.wide,
            retrigger: self.retrigger,
            window: self.window,
            continuous: self.continuous,
            low_cut: self.low_cut_on,
            high_cut: self.high_cut_on,
        };
        // Each voice seeded by the patch's number for it, so a patch split among shards seeds
        // its voices as one that is not (docs/engine/planning.md, section 7).
        let mut own = 0;
        Each::build(numbering.count, || {
            let voice = numbering.number(own) as u64 + 1;
            own += 1;
            WindowVoice {
                osc: Window::new(setup, rate, voice),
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

impl WindowVoice {
    fn controls(&self, inputs: &VoiceInputs<'_>, at: usize) -> Controls {
        type W = SurgeWindow;
        let detune = inputs.mono(W::DETUNE)[at];
        Controls {
            morph: inputs.mono(W::MORPH)[at],
            formant: inputs.mono(W::FORMANT)[at],
            low_cut: inputs.mono(W::LOW_CUT)[at],
            high_cut: inputs.mono(W::HIGH_CUT)[at],
            detune: if self.absolute { detune / 16.0 } else { detune / 100.0 },
            drift: inputs.mono(W::DRIFT)[at],
            fm_depth: inputs.mono(W::FM_DEPTH)[at],
        }
    }
}

impl Voice for WindowVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pitch = inputs.stereo(SurgeWindow::PITCH)[0];
        let fm = inputs.mono(SurgeWindow::FM);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            if self.begin {
                let controls = self.controls(&inputs, at);
                self.osc.init(note_of(pitch[at]), controls);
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
