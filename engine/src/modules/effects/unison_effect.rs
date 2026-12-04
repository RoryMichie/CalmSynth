//! The unison effect: copies of the sound laid over it, each held a steady way sharp and then flat
//! in turn, and a stereo spread after them: Serum's Hyper and Dimension, as its code builds them
//! (serum-notes/serum-hyper.md), the arithmetic in calmsynth_dsp::hyper. A copy's pitch does not
//! wobble as a chorus's does; it is steady while sharp or flat and turns over at once, so the
//! copies beat against the sound as detuned unison voices do. Its voicing follows its inputs.
//!
//! The Serum import makes Serum's Hyper and Dimension with it. A new one is Serum's as it starts.
//! Its shortname is "hyper (Serum)", "effects/serum/hyper" before tags (9 November 2026) and
//! "effects/unison" before that (Rory, 6 November 2026), and a new
//! one is named "hyper". The copies are not divided among themselves: each plays at the wet
//! gain, so seven are louder than one, as in Serum.
//!
//! Tested in dsp/src/hyper.rs: one copy's sharpness, D times its rate within 0.2 percent; no
//! copies leave the dry sound exactly; the Dimension adds to the left what it takes from the
//! right; finite at every input's most. testing/tests/kinds.rs and allocation.rs hold it to the
//! same bits in any blocks and to allocating nothing.
//!
//! Open: Serum smooths the Dimension's delay times as they change; here they move at once.
//! Serum's line is read at the sample rate it runs at; at other rates the copies' rates are
//! taken in hertz.

use std::sync::Arc;

use calmsynth_dsp::hyper::{self, Hyper, HyperSettings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Serum's Hyper and Dimension, as its code builds them (dsp/src/hyper.rs): up to seven copies of
/// the sound, high-passed at 240 Hz, each held a steady way sharp and then flat as its delay rises
/// and falls in straight lines, summed at full level each and mixed by a dry and a wet gain; then
/// four delays of the two channels' sum, turned by a sine and a cosine, added to the left and
/// taken from the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnisonEffect {
    pub copies: usize,
    pub retrigger: bool,
    pub rate: f32,
    pub depth: f32,
    pub dry: f32,
    pub wet: f32,
    pub dimension: f32,
    pub dimension_mix: f32,
}

impl Default for UnisonEffect {
    /// Serum's Hyper as it starts: four copies, its rate at 0.4 and detune at 0.25, half wet,
    /// and the Dimension at half size and not mixed in.
    fn default() -> Self {
        Self {
            copies: 4,
            retrigger: false,
            rate: 0.16,
            depth: 10.4,
            dry: 0.7222,
            wet: 0.5,
            dimension: 65.0,
            dimension_mix: 0.0,
        }
    }
}

impl UnisonEffect {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const DRY: usize = 3;
    pub const WET: usize = 4;
    pub const DIMENSION: usize = 5;
    pub const DIMENSION_MIX: usize = 6;
}

impl ModuleSpec for UnisonEffect {
    fn name(&self) -> &'static str {
        "hyper (Serum)"
    }

    fn short_name(&self) -> &'static str {
        "hyper"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "copies",
                value: SettingValue::Whole { value: self.copies as i64, least: 0, most: hyper::MOST_COPIES as i64 },
            },
            Setting { category: "", name: "retrigger", value: SettingValue::Switch(self.retrigger) },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.copies == 0 { vec!["retrigger"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "copies" => changed.copies = change.whole(0, hyper::MOST_COPIES as i64)? as usize,
            "retrigger" => changed.retrigger = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    /// Serum's knobs, each from 0 to 1, in these units: the rate is the rate knob squared, the
    /// depth 0.4 + 40 times the detune knob, and the dimension 15 + 100 times the size knob.
    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 2.0).used(self.copies > 0),
            Input::parameter("depth", self.depth, Combines::Adds)
                .unit("milliseconds")
                .range(0.0, hyper::LONGEST_DEPTH_MS as f32)
                .nudged_by(0.5)
                .used(self.copies > 0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds).used(self.copies > 0),
            Input::parameter("dimension", self.dimension, Combines::Adds)
                .unit("milliseconds")
                .range(0.0, hyper::LONGEST_DIMENSION_MS as f32)
                .nudged_by(1.0),
            Input::parameter("dimension mix", self.dimension_mix, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<UnisonVoice>::memory(voices) + voices * Hyper::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || UnisonVoice {
            hyper: Hyper::new(config.sample_rate),
            copies: self.copies,
            retrigger: self.retrigger,
            gate: false,
        })
    }
}

struct UnisonVoice {
    hyper: Hyper,
    copies: usize,
    retrigger: bool,
    gate: bool,
}

impl Voice for UnisonVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        // A note beginning puts every copy's phase back, where retrigger is on.
        if self.retrigger && note.gate && !self.gate {
            self.hyper.retrigger();
        }
        self.gate = note.gate;
        let sound = inputs.stereo(UnisonEffect::AUDIO);
        let rate = inputs.mono(UnisonEffect::RATE);
        let depth = inputs.mono(UnisonEffect::DEPTH);
        let dry = inputs.mono(UnisonEffect::DRY);
        let wet = inputs.mono(UnisonEffect::WET);
        let dimension = inputs.mono(UnisonEffect::DIMENSION);
        let mix = inputs.mono(UnisonEffect::DIMENSION_MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let s = HyperSettings {
                copies: self.copies,
                rate: f64::from(rate[at].max(0.0)),
                depth: f64::from(depth[at]),
                dry: dry[at],
                wet: wet[at],
                dimension: f64::from(dimension[at]),
                dimension_mix: mix[at],
            };
            let [l, r] = self.hyper.next([sound[0][at], sound[1][at]], &s);
            left[at] = l;
            right[at] = r;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its copies hold.
    fn ended(&mut self) {
        self.hyper.clear();
        self.gate = false;
    }
}
