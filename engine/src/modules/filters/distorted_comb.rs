//! The distorted comb: a comb fed back on itself and driven into a hard clip, Serum's Dist.Comb
//! types as its code builds them (reference/serum-filter.md, section 4). The sound and the comb's
//! last output go round two lines a period of the frequency long; what comes back is driven hard
//! into a clip, its offset taken away, quieted by a gate when no sound comes in, and shaped by the
//! Chamberlin filter's stage. The arithmetic is dsp/src/chamberlin.rs's `DistortedComb`. The Serum
//! import makes Dist.Comb 1 LP to 2 BP with it; its inputs are in Serum's terms where they map.
//!
//! Tested in dsp/src/chamberlin.rs (each form, fed a sine, sounds and stays within 1) and, as
//! every kind, in testing/tests/kinds.rs and allocation.rs. Against Serum, on the init patch's saw
//! at C3, it is within 1.3 to 10 dB heard, the high resonances furthest.
//!
//! Open: at high resonance the loop runs near chaos and the hard clip makes small differences
//! grow, so only the sound's character matches there; where it parts from Serum's is not read.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::{DistortedComb, DistortedCombForm, DistortedCombSettings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// A distorted comb; a new one has nested lines and a low pass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistortedCombFilter {
    /// The lines, nested (Serum's Dist.Comb 1) or filtered (Dist.Comb 2), and the stage's low or
    /// band pass (LP or BP).
    pub form: DistortedCombForm,
}

impl Default for DistortedCombFilter {
    fn default() -> Self {
        Self { form: DistortedCombForm { filtered: false, band: false } }
    }
}

impl DistortedCombFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const FREQUENCY: usize = 3;
    pub const GAIN: usize = 4;
    pub const FEEDBACK: usize = 5;
    pub const DAMPING: usize = 6;
    pub const DRY: usize = 7;
    pub const WET: usize = 8;
}

struct DistortedCombVoice {
    form: DistortedCombForm,
    period: f32,
    channels: [DistortedComb; 2],
}

impl ModuleSpec for DistortedCombFilter {
    fn name(&self) -> &'static str {
        "distorted comb"
    }

    fn short_name(&self) -> &'static str {
        "dcomb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "lines",
                value: SettingValue::Choice {
                    chosen: usize::from(self.form.filtered),
                    options: options::DISTORTED_COMB_LINES,
                },
            },
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: usize::from(self.form.band),
                    options: options::DISTORTED_COMB_RESPONSES,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "lines" => changed.form.filtered = change.choice(options::DISTORTED_COMB_LINES)? == 1,
            "response" => changed.form.band = change.choice(options::DISTORTED_COMB_RESPONSES)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            // The stage's cutoff and Q, as the Chamberlin filter's. Serum's Q is its 12 dB types'
            // at 0.15 of its resonance.
            Input::parameter("cutoff", 2_000.0, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("Q", 0.7, Combines::Adds).range(0.0, 30.0),
            // The comb's, its lines 2 rate / frequency + 1 samples at the doubled rate long; Serum's
            // Var on its cutoff's scale.
            Input::parameter("frequency", 110.0, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            // The lines' allpass gain, held to -1 to 1: Serum's 0.99 r, or 1 less it for the 2s.
            Input::parameter("gain", 0.5, Combines::Adds).range(-1.0, 1.0),
            // How much of the comb's output comes back, held to 0 to 2; the drive into the clip is
            // 32 times it. Serum's 4/3 (0.3 d^2 + 0.0625), or 4/3 (0.75 d^2 + 0.25) for the 2s.
            Input::parameter("feedback", 0.25, Combines::Adds).range(0.0, 2.0),
            // The filtered lines' one-pole coefficient, held to 0 to 1: Serum's cutoff knob as it is.
            Input::parameter("damping", 0.5, Combines::Adds).range(0.0, 1.0).used(self.form.filtered),
            Input::parameter("dry", 0.0, Combines::Adds),
            Input::parameter("wet", 1.0, Combines::Adds),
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
        Each::<DistortedCombVoice>::memory(voices) + voices * 2 * DistortedComb::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DistortedCombVoice {
            form: self.form,
            period: (1.0 / config.sample_rate) as f32,
            channels: [DistortedComb::new(config.sample_rate), DistortedComb::new(config.sample_rate)],
        })
    }
}

impl Voice for DistortedCombVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(DistortedCombFilter::AUDIO);
        let [cutoff, q, frequency, gain, feedback, damping, dry, wet] = [
            DistortedCombFilter::CUTOFF,
            DistortedCombFilter::Q,
            DistortedCombFilter::FREQUENCY,
            DistortedCombFilter::GAIN,
            DistortedCombFilter::FEEDBACK,
            DistortedCombFilter::DAMPING,
            DistortedCombFilter::DRY,
            DistortedCombFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = DistortedCombSettings {
                    cutoff: cutoff[at],
                    q: q[at],
                    frequency: frequency[at],
                    gain: gain[at],
                    feedback: feedback[at],
                    damping: damping[at],
                    dry: dry[at],
                    wet: wet[at],
                };
                out[at] = self.channels[c].next(sound[c][at], &s, self.form, self.period);
            }
        }
    }
}
