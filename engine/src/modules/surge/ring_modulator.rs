//! The ring modulator XT: Surge XT's Ring Modulator, the sound multiplied by a carrier through a
//! model of a diode ring, the carrier one of the sine oscillator's shapes in up to 16 unison
//! copies, or a sound put in. Global when made, and not late. The arithmetic is
//! calmsynth_dsp::surge::effects::ring_modulator.
//!
//! How each control maps to Surge's stored value, for the importer:
//!
//! * shape (setting): Surge's Shape, 0 to 31 the sine oscillator's waves, 32 Audio In, here
//!   "audio in", the carrier input.
//! * frequency: hertz, 8.1758 * 2^(v / 12) of Surge's note v (0 to 127).
//! * unison detune: cents, 100 v of Surge's v, or 1200 v where its range is extended.
//! * unison voices (setting): Surge's 1 to 16. absolute (setting): Surge's absolute switch on the
//!   detune, which in its ring modulator drops the carrier's 8.18 Hz factor (calmsynth_dsp says
//!   how); kept so its patches sound as they do.
//! * forward bias, linear region, mix: Surge's percent as 0 to 1.
//! * low cut, high cut: hertz, 440 * 2^(v / 12) of Surge's semitones v; the switch settings "low
//!   cut" and "high cut" are on where Surge's are not deactivated.
//!
//! Tested in calmsynth_dsp and testing/tests/surge_effects.rs.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::surge::effects::ring_modulator::{Controls, MOST_UNISON, RingModulator, SHAPES, Setup};

use super::fx_ports::{audible, mix};
use super::sine::SINE_SHAPES;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The sine oscillator's shapes and "audio in".
fn shapes() -> &'static [&'static str] {
    static SHAPE_NAMES: OnceLock<Vec<&'static str>> = OnceLock::new();
    SHAPE_NAMES.get_or_init(|| SINE_SHAPES.iter().copied().chain(["audio in"]).collect()).as_slice()
}

/// The ring modulator XT.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SurgeRingModulator {
    pub setup: Setup,
    pub controls: Controls,
}

impl SurgeRingModulator {
    pub const AUDIO: usize = 0;
    pub const CARRIER: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const DETUNE: usize = 3;
    pub const BIAS: usize = 4;
    pub const LINEAR: usize = 5;
    pub const LOW_CUT: usize = 6;
    pub const HIGH_CUT: usize = 7;
    pub const MIX: usize = 8;

    /// Whether the carrier is the sound put in, the shape past the sine oscillator's.
    fn audio_in(&self) -> bool {
        self.setup.shape >= SHAPES - 1
    }
}

struct RingVoice {
    ring: RingModulator,
    rests: Controls,
}

impl ModuleSpec for SurgeRingModulator {
    fn name(&self) -> &'static str {
        "effects/surge xt/ring modulator"
    }

    fn settings(&self) -> Vec<Setting> {
        let s = &self.setup;
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice { chosen: s.shape.min(SHAPES - 1), options: shapes() },
            },
            Setting {
                category: "",
                name: "unison voices",
                value: SettingValue::Whole { value: s.voices as i64, least: 1, most: MOST_UNISON as i64 },
            },
            Setting { category: "", name: "absolute", value: SettingValue::Switch(s.absolute) },
            Setting { category: "", name: "low cut", value: SettingValue::Switch(s.low_cut) },
            Setting { category: "", name: "high cut", value: SettingValue::Switch(s.high_cut) },
        ]
    }

    /// A carrier put in is one copy at its own pitch: no unison, nothing absolute.
    fn unused_settings(&self) -> Vec<&'static str> {
        if self.audio_in() { vec!["unison voices", "absolute"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        let s = &mut changed.setup;
        match name {
            "shape" => s.shape = change.choice(shapes())?,
            "unison voices" => s.voices = change.whole(1, MOST_UNISON as i64)? as usize,
            "absolute" => s.absolute = change.switch()?,
            "low cut" => s.low_cut = change.switch()?,
            "high cut" => s.high_cut = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let (c, s) = (&self.controls, &self.setup);
        let audio_in = self.audio_in();
        vec![
            Input::audio("audio"),
            Input::audio("carrier").used(audio_in),
            Input::parameter("frequency", c.frequency, Combines::Multiplies)
                .unit("Hz")
                .range(1.0, 20_000.0)
                .used(!audio_in),
            Input::parameter("unison detune", c.detune, Combines::Adds)
                .unit("cents")
                .range(0.0, 1_200.0)
                .nudged_by(1.0)
                .used(!audio_in && s.voices > 1),
            Input::parameter("forward bias", c.bias, Combines::Adds).range(0.0, 1.0),
            Input::parameter("linear region", c.linear, Combines::Adds).range(0.0, 1.0),
            audible("low cut", c.low_cut).used(s.low_cut),
            audible("high cut", c.high_cut).used(s.high_cut),
            mix(c.mix),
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
        Each::<RingVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || RingVoice {
            ring: RingModulator::new(self.setup, config.sample_rate, &self.controls),
            rests: self.controls,
        })
    }
}

impl Voice for RingVoice {
    fn ended(&mut self) {
        self.ring.reset(&self.rests);
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type R = SurgeRingModulator;
        let sound = inputs.stereo(R::AUDIO);
        let carrier = inputs.stereo(R::CARRIER);
        let [frequency, detune, bias, linear, low, high, mix] =
            [R::FREQUENCY, R::DETUNE, R::BIAS, R::LINEAR, R::LOW_CUT, R::HIGH_CUT, R::MIX]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let c = Controls {
                frequency: frequency[at],
                detune: detune[at],
                bias: bias[at],
                linear: linear[at],
                low_cut: low[at],
                high_cut: high[at],
                mix: mix[at],
            };
            let [l, r] = self.ring.next([sound[0][at], sound[1][at]], [carrier[0][at], carrier[1][at]], &c);
            left[at] = l;
            right[at] = r;
        }
    }
}
