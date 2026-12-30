//! The trance gate (Electra X): Electra X's Trance Gate as its insert and master effects have it.
//! The arithmetic is calmsynth_dsp::electra::gate, which says what was measured; here are the
//! module's ports.
//!
//! Its steps follow the host's song while it plays, as Electra's do. While the song is stopped
//! they run on from where they were, at the host's tempo.
//!
//! Tested in dsp/src/electra/gate.rs and testing/tests/electra.rs.

use std::sync::Arc;

use calmsynth_dsp::electra::gate::Gate;

use crate::document::EditError;
use crate::module::{
    Combines, EngineConfig, Input, Inputs, Module, ModuleSpec, Numbering, Output, Outputs, Voices, Voicing,
};
use crate::settings::{Setting, SettingChange};

/// Electra X's trance gate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElectraGateModule {
    pub pattern: f32,
    pub rate: f32,
    pub smoothing: f32,
    pub shift: f32,
    pub mix: f32,
}

impl ElectraGateModule {
    pub const AUDIO: usize = 0;
    pub const PATTERN: usize = 1;
    pub const RATE: usize = 2;
    pub const SMOOTHING: usize = 3;
    pub const SHIFT: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for ElectraGateModule {
    fn default() -> Self {
        Self { pattern: 0.5, rate: 0.5, smoothing: 0.5, shift: 0.0, mix: 1.0 }
    }
}

impl ModuleSpec for ElectraGateModule {
    fn name(&self) -> &'static str {
        "trance gate (Electra X)"
    }

    fn settings(&self) -> Vec<Setting> {
        Vec::new()
    }

    fn with_setting(&self, _: &str, _: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("pattern", self.pattern, Combines::Adds).range(0.0, 1.0),
            Input::parameter("rate", self.rate, Combines::Adds).range(0.0, 1.0),
            Input::parameter("smoothing", self.smoothing, Combines::Adds).range(0.0, 1.0),
            Input::parameter("shift", self.shift, Combines::Adds).range(0.0, 1.0),
            Input::parameter("mix", self.mix, Combines::Adds).range(0.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, _: usize) -> usize {
        size_of::<GateModule>()
    }

    fn build(&self, config: &EngineConfig, _: Numbering) -> Box<dyn Module> {
        Box::new(GateModule {
            sample_rate: config.sample_rate,
            gate: Gate::new(config.sample_rate as f32),
            stopped: 0.0,
        })
    }
}

struct GateModule {
    sample_rate: f64,
    gate: Gate,
    /// Where its steps are while the song is stopped, in beats.
    stopped: f64,
}

impl Module for GateModule {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        type G = ElectraGateModule;
        let (transport, now) = voices.transport();
        let transport = *transport;
        let beats_a_second = 2.0 * f64::from(voices.pace());
        for &voice in voices.sounding() {
            let [in_left, in_right] = inputs.stereo(G::AUDIO, voice);
            let (pattern, rate, smoothing, shift, mix) = (
                inputs.mono(G::PATTERN, voice),
                inputs.mono(G::RATE, voice),
                inputs.mono(G::SMOOTHING, voice),
                inputs.mono(G::SHIFT, voice),
                inputs.mono(G::MIX, voice),
            );
            let [left, right] = outputs.stereo(0, voice);
            for at in 0..left.len() {
                let beats = if transport.playing {
                    transport.beats_at(now + at as u64, self.sample_rate)
                } else {
                    self.stopped + at as f64 * beats_a_second / self.sample_rate
                };
                let gain = self.gate.next(beats, beats_a_second, [pattern[at], rate[at], smoothing[at], shift[at]], mix[at]);
                left[at] = in_left[at] * gain;
                right[at] = in_right[at] * gain;
            }
            if !transport.playing {
                self.stopped += left.len() as f64 * beats_a_second / self.sample_rate;
            }
        }
    }
}
