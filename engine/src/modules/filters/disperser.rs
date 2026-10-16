//! The disperser: the sound through so many second-order allpasses, all at one frequency and Q,
//! an allpass of twice that order. Its level is the sound's at every frequency; what it changes is
//! when each frequency arrives. Many stages draw a transient out into a chirp that falls toward
//! the frequency from either side, and a higher Q narrows the chirp. Phase Plant calls the Q
//! "pinch"; here it is Q, as on the filter. Mixed back with the sound at a half, it is a still
//! phaser: each frequency the stages turn by an odd number of half cycles is cancelled.
//!
//! Each stage is the state-variable filter's allpass, (s^2 - k s + 1) / (s^2 + k s + 1), the sound
//! less twice its band pass (calmsynth_dsp::svf::Svf::allpass). It turns the phase by a whole
//! cycle from the bass to the top, half of it at the frequency, and delays the frequency most:
//!
//! ```text
//! delay at f = 4 Q / sin(2 pi f / rate) samples,  about 4 Q / (2 pi f) = 0.64 Q / f seconds
//! ```
//!
//! over a band about f / Q wide.
//!
//! Tested in testing/tests/effects.rs: the impulse response with 1, 8, and 64 stages is level to
//! 1e-3 from 40 Hz to 18 kHz and delays its frequency by so many stages' delay, to 2e-3; mixed to
//! nothing it is the sound to the bit. dsp/src/svf.rs tests one allpass's level and group delay.
//!
//! Open: the stages' frequencies spread about the frequency, in octaves, would smear more evenly.
//! Each stage waits on the one before within a sample; running a chunk through two stages at
//! once, the second a sample behind, would let them overlap.

use std::sync::Arc;

use calmsynth_dsp::crossover::warped;
use calmsynth_dsp::svf::{Coefficients, Svf};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// A disperser; a new one is 8 stages at 500 Hz, Q 1, mix 1.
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
    /// A guard against a slip of the keyboard: each stage is 16 bytes a voice, but costs its time
    /// every sample.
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
            // Held from 0 to 0.499 of the rate.
            Input::parameter("frequency", self.frequency, Combines::Multiplies)
                .unit("Hz")
                .nudged_by(50.0),
            // Held from 0.1 to 25 (calmsynth_dsp::svf::Coefficients).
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
            // Measured on the workstation, a release build, 64 stages: 3.6 ns a stage a stereo
            // sample, so 8 stages at 48 kHz take 1.4 ms of each second of a voice, and 1024 about
            // a fifth of a core.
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
