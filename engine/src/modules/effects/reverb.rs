//! The reverb: CalmSynth's own, a feedback delay network of eight lines after Jot, whose decay is
//! the seconds it takes to fall 60 dB, low down, with the top's own decay beside it; a pre-delay;
//! motion, how far its lines swing, which keeps the tail from ringing at the lines' pitches; and a
//! mix. The network is calmsynth_dsp::reverb. Surge XT's three reverbs are beside it: the classic,
//! lush, and spring reverbs; Serum's are the hall and plate reverbs.
//!
//! It takes T60, not a feedback, as what resonates does: a decay time is the number a player
//! reasons with for a tail. It is global when made, so a patch does not quietly make a reverb for
//! every voice, and it has no latency.
//!
//! Tested in dsp/src/reverb.rs: `it_falls_60_db_in_its_decay`, within a tenth at 0.5, 1.5, and 3
//! seconds; `the_top_falls_faster_where_it_is_told_to`; `nothing_comes_out_before_the_pre_delay`.
//!
//! Open: a low decay beside the decay and top decay, a low shelf in Jot's absorption filter.
//! Freeze: the decay infinite and the input closed, as a gate. Shimmer: a pitch shifter inside the
//! loop. Early reflections from a shoebox room by Allen and Berkley's image sources, each image a
//! tap of delay distance / c and gain reflectivity^bounces / distance into the network, each with
//! its own interaural time.

use std::sync::Arc;

use calmsynth_dsp::reverb::{self, LEAST_SIZE, MOST_SIZE};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// A reverb whose decay is the seconds it takes to fall 60 dB, low down, held from 0.01 to 1000,
/// with the top's own, at half the rate, never longer; a pre-delay, held to 0.5 seconds; motion,
/// from 0 to 1, how far its lines swing; and a mix. Its size, from 0.25 to 2, a multiplier of the
/// lines' lengths, is a setting, as it sizes the lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverb {
    pub decay: f32,
    pub top_decay: f32,
    pub pre_delay: f32,
    pub motion: f32,
    pub mix: f32,
    pub size: f64,
}

impl Reverb {
    pub const AUDIO: usize = 0;
    pub const DECAY: usize = 1;
    pub const TOP_DECAY: usize = 2;
    pub const PRE_DELAY: usize = 3;
    pub const MOTION: usize = 4;
    pub const MIX: usize = 5;
}

impl Default for Reverb {
    fn default() -> Self {
        Self {
            decay: 2.5,
            top_decay: 0.8,
            pre_delay: 0.02,
            motion: 0.3,
            mix: 0.3,
            size: 1.0,
        }
    }
}

struct ReverbVoice(reverb::Reverb);

impl ModuleSpec for Reverb {
    fn name(&self) -> &'static str {
        "reverb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "size",
            value: SettingValue::Number {
                value: self.size,
                unit: "",
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "size" => match change.number()? {
                size if (LEAST_SIZE..=MOST_SIZE).contains(&size) => {
                    Ok(Arc::new(Self { size, ..*self }))
                }
                _ => Err(EditError::OutOfRange),
            },
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let seconds = |name, rest, nudge| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 1.0)
                .nudged_by(nudge)
        };
        vec![
            Input::audio("audio"),
            seconds("decay", self.decay, 0.1),
            seconds("top decay", self.top_decay, 0.1),
            seconds("pre-delay", self.pre_delay, 0.005).depth(0.0, 0.05),
            Input::parameter("motion", self.motion, Combines::Adds),
            Input::parameter("mix", self.mix, Combines::Adds),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<ReverbVoice>::memory(voices)
            + voices * reverb::Reverb::storage(self.size, config.sample_rate) * size_of::<f32>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || {
            ReverbVoice(reverb::Reverb::new(self.size, config.sample_rate))
        })
    }
}

impl Voice for ReverbVoice {
    /// A voice let go, or heard again after standing still, forgets its tail.
    fn ended(&mut self) {
        self.0.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Reverb::AUDIO);
        let [decay, top, pre, motion, mix] = [
            Reverb::DECAY,
            Reverb::TOP_DECAY,
            Reverb::PRE_DELAY,
            Reverb::MOTION,
            Reverb::MIX,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = reverb::Settings {
                decay: decay[at],
                top_decay: top[at],
                pre_delay: pre[at],
                motion: motion[at],
            };
            let wet = self.0.next(x, &settings);
            let m = mix[at].clamp(0.0, 1.0);
            left[at] = x[0] * (1.0 - m) + wet[0] * m;
            right[at] = x[1] * (1.0 - m) + wet[1] * m;
        }
    }
}
