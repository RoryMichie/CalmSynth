//! The scream: an allpass fed back on itself and driven into a hard clip, Serum's Scream types as
//! its code builds them (reference/serum-filter.md, section 4). Half the sound and the scream's
//! last output go through a second-order allpass that turns the phase over around a frequency;
//! what comes back is driven hard into a clip, its offset taken away, quieted by a gate when no
//! sound comes in, and shaped by the Chamberlin filter's stage. The arithmetic is
//! dsp/src/chamberlin.rs's `Scream`. The Serum import makes Scream LP and BP with it; its inputs
//! are in Serum's terms where they map.
//!
//! Tested in dsp/src/chamberlin.rs (each response, fed a sine, sounds and stays within 1) and, as
//! every kind, in testing/tests/kinds.rs and allocation.rs. Against Serum, on the init patch's saw
//! at C3, it is within 0.0 to 0.3 dB heard with no drive and 1.6 to 3.6 dB with a drive of 0.7.
//!
//! Open: driven hard, the loop runs near chaos and the hard clip makes small differences grow;
//! where the 1.6 to 3.6 dB with drive comes from is not read.

use std::sync::Arc;

use calmsynth_dsp::chamberlin::{Scream, ScreamSettings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// A scream; a new one is a low pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreamFilter {
    /// The stage's band pass, not its low pass (Serum's BP, not LP).
    pub band: bool,
}

impl ScreamFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const FREQUENCY: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct ScreamVoice {
    band: bool,
    period: f32,
    channels: [Scream; 2],
}

impl ModuleSpec for ScreamFilter {
    fn name(&self) -> &'static str {
        "filters/serum/scream"
    }

    fn short_name(&self) -> &'static str {
        "scream"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "response",
            value: SettingValue::Choice { chosen: usize::from(self.band), options: options::DISTORTED_COMB_RESPONSES },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.band = change.choice(options::DISTORTED_COMB_RESPONSES)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            // The stage's cutoff and Q, as the Chamberlin filter's. Serum's Q is its 12 dB types'
            // at half its resonance.
            Input::parameter("cutoff", 2_000.0, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("Q", 0.7, Combines::Adds).range(0.0, 30.0),
            // Where the allpass turns the phase: Serum's Var, the effects filter's law over 2 pi.
            Input::parameter("frequency", 300.0, Combines::Adds).unit("Hz").range(0.0, 22_000.0),
            // How much comes back, held to 0 to 2; the drive into the clip is 10 times it. Serum's
            // drive, 0.7 (1 - (1 - d)^3) + 0.3.
            Input::parameter("feedback", 0.5, Combines::Adds).range(0.0, 2.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ScreamVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ScreamVoice {
            band: self.band,
            period: (1.0 / config.sample_rate) as f32,
            channels: [Scream::new(); 2],
        })
    }
}

impl Voice for ScreamVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [Scream::new(); 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(ScreamFilter::AUDIO);
        let [cutoff, q, frequency, feedback, dry, wet] = [
            ScreamFilter::CUTOFF,
            ScreamFilter::Q,
            ScreamFilter::FREQUENCY,
            ScreamFilter::FEEDBACK,
            ScreamFilter::DRY,
            ScreamFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = ScreamSettings {
                    cutoff: cutoff[at],
                    q: q[at],
                    frequency: frequency[at],
                    feedback: feedback[at],
                    dry: dry[at],
                    wet: wet[at],
                };
                out[at] = self.channels[c].next(sound[c][at], &s, self.band, self.period);
            }
        }
    }
}
