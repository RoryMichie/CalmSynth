//! The neuron: Surge XT's Neuron, Jatin Chowdhury's distortion made of a gated recurrent
//! unit whose memory is a short delay, so that it rings as a comb. The arithmetic is
//! calmsynth_dsp::surge::neuron; here are the module's ports. It is global when made, and not
//! late (its halfbands' few samples are not declared, as Surge declares none).
//!
//! For the importer, Surge's parameters map so:
//!
//! * Drive (-24 to 24 dB): the drive input, the same number (Surge holds it to 0 to 1 dB inside;
//!   so does the port).
//! * Squash, Stab, Asymmetry, Bias (0 to 100%): 0 to 1.
//! * Frequency (semitones from 440 Hz, -60 to 70): the comb input in hertz, 440 * 2^(v / 12).
//! * Separation (semitones, -96 to 96): the same number.
//! * Waveform (Surge's LFO wave index: sine, triangle, saw, ramp, square, noise, S&H): the LFO
//!   wave setting's choice of the same index.
//! * Rate (log2 Hz, -8 to 10): the LFO rate input in hertz, 2^v. Deactivated, the LFO stands:
//!   the LFO runs setting off, and the LFO phase input (v + 8) / 18, as Surge reads the rate's
//!   place in its range as a phase.
//! * Depth (0 to 100%): 0 to 1. Width and Gain (-24 to 24 dB): the same number.
//!
//! Where it differs from Surge: frequencies in hertz; the LFO's random shapes draw from a fixed
//! stream, not one seeded by the clock; its tempo sync is not ported.
//!
//! Tested in dsp/src/surge/neuron.rs (a quiet sine comes out finite and heard; every LFO shape
//! within -1 to 1; the delay line delays) and testing/tests/surge_eq_tone.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::neuron::{Controls, Neuron};

use super::eq::{hertz_of, percent, surge_db, surge_hertz};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The LFO's shapes, in Surge's order.
const LFO_WAVES: &[&str] = &["sine", "triangle", "saw", "ramp", "square", "noise", "sample and hold"];

/// Surge XT's Neuron.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeNeuron {
    pub lfo_wave: usize,
    /// Whether the LFO runs at its rate, or stands at its phase (Surge's rate deactivated).
    pub lfo_runs: bool,
    pub controls: Controls,
}

impl SurgeNeuron {
    pub const AUDIO: usize = 0;
    pub const DRIVE: usize = 1;
    pub const SQUASH: usize = 2;
    pub const STAB: usize = 3;
    pub const ASYMMETRY: usize = 4;
    pub const BIAS: usize = 5;
    pub const COMB: usize = 6;
    pub const SEPARATION: usize = 7;
    pub const LFO_RATE: usize = 8;
    pub const LFO_PHASE: usize = 9;
    pub const LFO_DEPTH: usize = 10;
    pub const WIDTH: usize = 11;
    pub const GAIN: usize = 12;
}

impl Default for SurgeNeuron {
    /// Surge's Init snapshot: squash and stab at half, asymmetry full, the comb at 70 semitones
    /// over 440 Hz and half a semitone apart, the LFO a sine at 0.25 Hz of no depth.
    fn default() -> Self {
        Self {
            lfo_wave: 0,
            lfo_runs: true,
            controls: Controls {
                drive: 0.0,
                squash: 0.5,
                stab: 0.5,
                asymmetry: 1.0,
                bias: 0.0,
                comb: hertz_of(70.0),
                separation: 0.5,
                lfo_rate: 0.25,
                lfo_phase: 1.0 / 3.0,
                lfo_depth: 0.0,
                width: 0.0,
                gain: 0.0,
            },
        }
    }
}

struct NeuronVoice(Neuron);

impl ModuleSpec for SurgeNeuron {
    fn name(&self) -> &'static str {
        "effects/surge xt/neuron"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "LFO wave",
                value: SettingValue::Choice { chosen: self.lfo_wave.min(LFO_WAVES.len() - 1), options: LFO_WAVES },
            },
            Setting { category: "", name: "LFO runs", value: SettingValue::Switch(self.lfo_runs) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "LFO wave" => changed.lfo_wave = change.choice(LFO_WAVES)?,
            "LFO runs" => changed.lfo_runs = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = self.controls;
        vec![
            Input::audio("audio"),
            surge_db("drive", c.drive, -24.0, 24.0),
            percent("squash", c.squash),
            percent("stab", c.stab),
            percent("asymmetry", c.asymmetry),
            percent("bias", c.bias),
            surge_hertz("comb", c.comb),
            Input::parameter("separation", c.separation, Combines::Adds).unit("semitones").range(-96.0, 96.0),
            Input::parameter("LFO rate", c.lfo_rate, Combines::Multiplies)
                .unit("Hz")
                .range(0.003_906_25, 1024.0)
                .used(self.lfo_runs),
            Input::parameter("LFO phase", c.lfo_phase, Combines::Adds).unit("cycles").used(!self.lfo_runs),
            Input::parameter("LFO depth", c.lfo_depth, Combines::Adds).range(0.0, 2.0),
            surge_db("width", c.width, -24.0, 24.0),
            surge_db("gain", c.gain, -24.0, 24.0),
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
        Each::<NeuronVoice>::memory(voices) + voices * Neuron::storage()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (wave, runs, rate) = (self.lfo_wave, self.lfo_runs, config.sample_rate);
        Each::build(numbering.count, move || NeuronVoice(Neuron::new(wave, runs, rate)))
    }
}

impl Voice for NeuronVoice {
    /// A voice let go, or heard again after standing still, begins afresh.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type N = SurgeNeuron;
        let sound = inputs.stereo(N::AUDIO);
        let ports: [&[f32]; 12] = std::array::from_fn(|i| inputs.mono(N::DRIVE + i));
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let v = |i: usize| ports[i][at];
            let c = Controls {
                drive: v(0),
                squash: v(1),
                stab: v(2),
                asymmetry: v(3),
                bias: v(4),
                comb: v(5),
                separation: v(6),
                lfo_rate: v(7),
                lfo_phase: v(8),
                lfo_depth: v(9),
                width: v(10),
                gain: v(11),
            };
            [left[at], right[at]] = self.0.next([sound[0][at], sound[1][at]], &c);
        }
    }
}
