//! The disperser.

use std::sync::Arc;

use calmsynth_dsp::crossover::warped;
use calmsynth_dsp::svf::{Coefficients, Svf};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// A disperser (docs/modules/filters/disperser.md): the sound through so many second-order allpasses, a
/// setting, all at the one frequency and Q, an allpass of twice that order. Its level is the
/// sound's at every frequency; what it changes is when each frequency arrives. Each stage turns
/// the phase by a whole cycle from the bass to the top, half of it at the frequency, and delays
/// the frequency most, by 4 Q / (2 pi f) seconds, over a band about f / Q wide: so many stages
/// draw a transient out into a chirp that falls toward the frequency from either side. Its mix,
/// from 0 to 1, mixes the sound back in; at a half, each frequency the stages turn by an odd
/// number of half cycles is cancelled.
///
/// The stages are refused past 1024 as a guard (docs/modules/filters/disperser.md, section 3): each is 16 bytes a voice, but
/// each costs its time on every sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disperser {
    pub stages: usize,
    pub frequency: f32,
    pub q: f32,
    pub mix: f32,
}

impl Disperser {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const Q: usize = 2;
    pub const MIX: usize = 3;
    pub const MOST_STAGES: usize = 1024;
}

impl Default for Disperser {
    fn default() -> Self {
        Self {
            stages: 8,
            frequency: 500.0,
            q: 1.0,
            mix: 1.0,
        }
    }
}

struct DisperserVoice {
    /// Each stage's state, the two channels side by side.
    stages: Box<[[Svf; 2]]>,
    period: f32,
}

impl ModuleSpec for Disperser {
    fn name(&self) -> &'static str {
        "disperser"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "stages",
            value: SettingValue::Whole {
                value: self.stages as i64,
                least: 1,
                most: Self::MOST_STAGES as i64,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "stages" => Ok(Arc::new(Self {
                stages: change.whole(1, Self::MOST_STAGES as i64)? as usize,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Multiplies)
                .unit("Hz")
                .nudged_by(50.0),
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0),
            Input::parameter("mix", self.mix, Combines::Adds),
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
        Each::<DisperserVoice>::memory(voices) + voices * self.stages * size_of::<[Svf; 2]>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DisperserVoice {
            stages: vec![[Svf::new(); 2]; self.stages].into_boxed_slice(),
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

impl Voice for DisperserVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.stages.fill([Svf::new(); 2]);
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Disperser::AUDIO);
        let [frequency, q, mix] =
            [Disperser::FREQUENCY, Disperser::Q, Disperser::MIX].map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let c = Coefficients::new(warped(frequency[at], self.period), q[at]);
            let dry = [sound[0][at], sound[1][at]];
            // Both channels through each stage together: two chains, neither waiting on the other.
            let mut s = dry;
            for [l, r] in self.stages.iter_mut() {
                s = [l.allpass(s[0], &c), r.allpass(s[1], &c)];
            }
            let m = mix[at].clamp(0.0, 1.0);
            left[at] = dry[0] * (1.0 - m) + s[0] * m;
            right[at] = dry[1] * (1.0 - m) + s[1] * m;
        }
    }
}
