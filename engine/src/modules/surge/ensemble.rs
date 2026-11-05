//! The ensemble: Surge XT's Ensemble, a string ensemble's three-delay chorus on chowdsp's
//! bucket-brigade model (or a clean digital delay), each delay swept by a slow and a fast sine,
//! with feedback, the BBD's saturation, and its anti-alias and reconstruction filters. The
//! arithmetic is calmsynth_dsp::surge::ensemble; here are the module's ports. It is global when
//! made, and not late.
//!
//! For the importer, Surge's parameters (BBDEnsembleEffect.cpp) map so:
//!
//! * Type (`ens_delay_type`, 0 to 6: Digital Delay, BBD 128 to 4096 Stages): the type setting of
//!   the same index.
//! * Anti-Alias Filter and Reconstruction Filter (semitones from 440 Hz): hertz as Surge shows
//!   them, 440 2^(x / 12). (Surge then takes the anti-alias filter as 2 pi 400 2^(x / 12) Hz
//!   scaled by the clock, as here.) The reconstruction filter deactivated is any frequency past half
//!   the rate.
//! * Frequency 1 and 2 (log2 of hertz, log2 0.01 to log2 20): the rate inputs in hertz, 2^x.
//! * Depth 1 and 2, Saturation, Feedback, Mix (0 to 1), Width (-1 to 1): the same numbers.
//! * Clock Rate (kHz, 1.5 to 100): the clock input, the same number.
//!
//! Where it differs from Surge: chowdsp's fast sine, cosine, and exponential are exact here; its
//! width and mix start where they are set rather than rising from 0 and falling from 1 when it is
//! loaded; tempo sync is the whole module's. Changing the type rebuilds the module, where Surge
//! keeps every type's lines running.
//!
//! Tested in dsp/src/surge/ensemble.rs (a still BBD delays by its centre; the saturation passes at
//! no drive; every type finite and heard) and testing/tests/surge_modulation.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::ensemble;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The types' names, Surge's.
const TYPES: &[&str] = &[
    "digital delay",
    "BBD 128 stages",
    "BBD 256 stages",
    "BBD 512 stages",
    "BBD 1024 stages",
    "BBD 2048 stages",
    "BBD 4096 stages",
];

/// Surge XT's Ensemble.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeEnsemble {
    /// Which delay, from 0: the digital delay, then the BBDs.
    pub kind: usize,
    pub controls: ensemble::Controls,
}

impl Default for SurgeEnsemble {
    /// Surge's default: a BBD of 256 stages.
    fn default() -> Self {
        Self { kind: 2, controls: ensemble::Controls::default() }
    }
}

impl SurgeEnsemble {
    pub const AUDIO: usize = 0;
    pub const INPUT_FILTER: usize = 1;
    pub const RATE1: usize = 2;
    pub const DEPTH1: usize = 3;
    pub const RATE2: usize = 4;
    pub const DEPTH2: usize = 5;
    pub const CLOCK: usize = 6;
    pub const SATURATION: usize = 7;
    pub const FEEDBACK: usize = 8;
    pub const WIDTH: usize = 9;
    pub const MIX: usize = 10;
    pub const OUTPUT_FILTER: usize = 11;
}

struct EnsembleVoice(Box<ensemble::Ensemble>);

impl ModuleSpec for SurgeEnsemble {
    fn name(&self) -> &'static str {
        "effects/surge xt/ensemble"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "type",
            value: SettingValue::Choice { chosen: self.kind.min(TYPES.len() - 1), options: TYPES },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "type" => changed.kind = change.choice(TYPES)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = &self.controls;
        let hertz = |name, rest| Input::parameter(name, rest, Combines::Multiplies).unit("Hz").pitched();
        vec![
            Input::audio("audio"),
            hertz("anti-alias filter", c.input_filter).range(13.75, 25_000.0),
            Input::parameter("rate 1", c.rate1, Combines::Multiplies).unit("Hz").range(0.01, 20.0),
            Input::parameter("depth 1", c.depth1, Combines::Adds),
            Input::parameter("rate 2", c.rate2, Combines::Multiplies).unit("Hz").range(0.01, 20.0),
            Input::parameter("depth 2", c.depth2, Combines::Adds),
            Input::parameter("clock", c.clock, Combines::Multiplies).unit("kHz").range(1.5, 100.0),
            Input::parameter("saturation", c.saturation, Combines::Adds),
            Input::parameter("feedback", c.feedback, Combines::Adds),
            Input::parameter("width", c.width, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("mix", c.mix, Combines::Adds),
            hertz("reconstruction filter", c.output_filter).range(13.75, 30_000.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<EnsembleVoice>::memory(voices)
            + voices * (size_of::<ensemble::Ensemble>() + ensemble::Ensemble::heap_bytes(self.kind))
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let kind = self.kind;
        Each::build(numbering.count, || EnsembleVoice(Box::new(ensemble::Ensemble::new(config.sample_rate, kind))))
    }
}

impl Voice for EnsembleVoice {
    /// A voice let go, or heard again after standing still, forgets what its lines held.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type E = SurgeEnsemble;
        let sound = inputs.stereo(E::AUDIO);
        let [input_filter, rate1, depth1, rate2, depth2, clock, saturation, feedback, width, mix, output_filter] = [
            E::INPUT_FILTER,
            E::RATE1,
            E::DEPTH1,
            E::RATE2,
            E::DEPTH2,
            E::CLOCK,
            E::SATURATION,
            E::FEEDBACK,
            E::WIDTH,
            E::MIX,
            E::OUTPUT_FILTER,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = ensemble::Controls {
                input_filter: input_filter[at],
                rate1: rate1[at],
                depth1: depth1[at],
                rate2: rate2[at],
                depth2: depth2[at],
                clock: clock[at],
                saturation: saturation[at],
                feedback: feedback[at],
                width: width[at],
                mix: mix[at],
                output_filter: output_filter[at],
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &controls);
        }
    }
}
