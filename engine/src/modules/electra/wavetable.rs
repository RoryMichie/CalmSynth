//! The wavetable oscillator (Electra X): Electra X's wavetable oscillator, a table of single cycles
//! stepped through by its position with no crossfade, as Electra steps, and its tone, a tilt that
//! follows the pitch. The arithmetic is calmsynth_dsp::electra::wavetable, which says what was
//! measured; here are the module's ports.
//!
//! Its table is a CalmSynth wavetable, loaded as any is. An Electra preset's import reads it from
//! the player's own Electra folder (docs/electra.md, section 3), as Electra's tables are Tone2's.
//! Its start is where in the cycle each note begins, or free, running on from where it was.
//! Its fm input moves the phase it reads at by the sound there times its fm amount squared, as
//! Electra's FM does from the oscillator before.
//! Its sync output is 1 on each sample its cycle comes round on, and its sync input begins its
//! cycle again wherever that is 1, for Electra's hard sync of one oscillator to the one before.
//! Its voices play the table in unison, spread evenly over its detune either side of the pitch,
//! as Electra's hypersaws do; the import gives those their waves as tables of one cycle.
//!
//! Tested in dsp/src/electra/wavetable.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::wavetable::{ElectraWavetable as Oscillator, FM_RADIANS};
use calmsynth_dsp::wavetable::Wavetable;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Electra X's wavetable oscillator.
#[derive(Clone, Debug)]
pub struct ElectraWavetable {
    pub table: Arc<Wavetable>,
    pub table_name: String,
    /// Semitones from the note, at rest.
    pub pitch: f32,
    pub tracking: f64,
    pub position: f32,
    pub tone: f32,
    /// Where in the cycle a note begins, 0 to 1.
    pub start: f32,
    /// Each note runs on from where the last left it, not from the start.
    pub free: bool,
    /// Unison voices, 1 to 9, as Electra's hypersaws play.
    pub voices: usize,
    /// Cents the outermost voices are from the pitch, at rest.
    pub detune: f32,
}

impl ElectraWavetable {
    pub const PITCH: usize = 0;
    pub const POSITION: usize = 3;
    pub const TONE: usize = 4;
    pub const DETUNE: usize = 5;
    pub const FM: usize = 6;
    pub const FM_AMOUNT: usize = 7;
    pub const SYNC: usize = 8;
    pub const START_OFFSET: usize = 9;

    pub fn new(table: Arc<Wavetable>, name: impl Into<String>) -> Self {
        Self { table, table_name: name.into(), pitch: 0.0, tracking: 1.0, position: 0.0, tone: 0.0, start: 0.0, free: false, voices: 1, detune: 0.0 }
    }
}

struct WavetableVoice {
    osc: Oscillator,
    table: Arc<Wavetable>,
    voices: usize,
    start: Option<f32>,
    begin: bool,
}

impl ModuleSpec for ElectraWavetable {
    fn name(&self) -> &'static str {
        "wavetable (Electra X)"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn tables(&self) -> Vec<(&'static str, Arc<Wavetable>)> {
        vec![("table", Arc::clone(&self.table))]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "table", value: SettingValue::Table { name: self.table_name.clone() } },
            Setting { category: "", name: "free running", value: SettingValue::Switch(self.free) },
            Setting {
                category: "",
                name: "start",
                value: SettingValue::Number { value: f64::from(self.start), unit: "" },
            },
            Setting { category: "", name: "key tracking", value: SettingValue::Number { value: self.tracking, unit: "" } },
            Setting { category: "", name: "voices", value: SettingValue::Number { value: self.voices as f64, unit: "" } },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.free { vec!["start"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "table" => match change {
                SettingChange::Table(table, name) => {
                    changed.table = Arc::clone(table);
                    changed.table_name = name.clone();
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "free running" => changed.free = change.switch()?,
            "start" => changed.start = (change.number()? as f32).rem_euclid(1.0),
            "key tracking" => changed.tracking = change.number()?,
            "voices" => changed.voices = (change.number()?.round().max(1.0) as usize).min(calmsynth_dsp::electra::wavetable::MOST_VOICES),
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::pitch("pitch", self.pitch, self.tracking),
            crate::tuned::ratio(crate::Signal::Stereo),
            crate::tuned::linear(crate::Signal::Stereo, true),
            Input::parameter("position", self.position, Combines::Adds).used(self.table.frames() > 1),
            Input::parameter("tone", self.tone, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("detune", self.detune, Combines::Adds).unit("cents").range(0.0, 200.0).used(self.voices > 1),
            Input::audio("fm"),
            Input::parameter("fm amount", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("sync", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("start offset", 0.0, Combines::Adds).range(-1.0, 1.0).used(!self.free),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio"), Output::mono("sync", 0.0, 1.0)]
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
        Each::build(numbering.count, || WavetableVoice {
            osc: Oscillator::new(config.sample_rate),
            table: Arc::clone(&self.table),
            voices: self.voices,
            start: (!self.free).then_some(self.start),
            begin: true,
        })
    }
}

impl Voice for WavetableVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type W = ElectraWavetable;
        if self.begin {
            if let Some(start) = self.start {
                // The offset as the note begins, Electra's matrix into its start.
                let offset = inputs.mono(W::START_OFFSET).first().copied().unwrap_or(0.0);
                self.osc.start(f64::from(start + offset).rem_euclid(1.0));
            }
            self.begin = false;
        }
        let pitch = inputs.stereo(W::PITCH)[0];
        let position = inputs.mono(W::POSITION);
        let tone = inputs.mono(W::TONE);
        let detune = inputs.mono(W::DETUNE);
        let fm = inputs.stereo(W::FM)[0];
        let amount = inputs.mono(W::FM_AMOUNT);
        let sync = inputs.mono(W::SYNC);
        let length = position.len();
        // In runs, so that the sync each sample comes round on is kept on the stack.
        let mut from = 0;
        while from < length {
            let to = (from + 64).min(length);
            let mut came = [0.0f32; 64];
            {
                let [left, right] = outputs.stereo(0);
                for at in from..to {
                    if sync[at] > 0.5 {
                        self.osc.sync();
                    }
                    // Electra's FM: its amount squared, in radians a unit of the modulator, as cycles.
                    let a = amount[at].max(0.0);
                    let shift = fm[at] * a * a * FM_RADIANS / std::f32::consts::TAU;
                    let x = self.osc.next_voices(
                        &self.table,
                        f64::from(pitch[at]),
                        position[at],
                        tone[at],
                        self.voices,
                        detune[at],
                        shift,
                    );
                    left[at] = x;
                    right[at] = x;
                    came[at - from] = if self.osc.wrapped() { 1.0 } else { 0.0 };
                }
            }
            outputs.mono(1)[from..to].copy_from_slice(&came[..to - from]);
            from = to;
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
    }
}
