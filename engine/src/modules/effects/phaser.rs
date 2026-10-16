//! The phaser: the sound through a chain of first-order allpasses whose frequency sweeps from low
//! to high and back, fed back, and mixed with the sound; at a mix of a half the notches are
//! deepest. For a phaser that stands still at a pitch, keytracked, there is the static phaser among
//! the filters. It follows what feeds it, and is not late.
//!
//! The sweep is even in octaves, as pitch is heard. Each stage is an allpass in trapezoidal
//! (zero-delay feedback) form, which keeps its frequency true to half the rate and stays stable
//! with its frequency moving every sample.
//!
//! Tested in testing/tests/effects.rs: fed back at its hardest through every stage it stays finite
//! and still moves (`a_phaser_fed_back_hard_stays_finite_and_moves`).

use std::sync::Arc;

use calmsynth_dsp::crossover::warped;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};
use crate::modules::mixing::mixed;

/// A phaser: the sound through so many first-order allpasses, 2 to 12, a setting, whose
/// frequency sweeps from low to high and back in equal steps of octaves at the rate, fed back by
/// the feedback, from -0.95 to 0.95, and mixed with the sound; at a mix of a half, the notches
/// are deepest. The right channel's sweep is a quarter of a cycle behind the left's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phaser {
    pub rate: f32,
    pub low: f32,
    pub high: f32,
    pub feedback: f32,
    pub mix: f32,
    pub stages: usize,
}

impl Phaser {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const LOW: usize = 2;
    pub const HIGH: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const MIX: usize = 5;
    const MOST_STAGES: usize = 12;
}

impl Default for Phaser {
    fn default() -> Self {
        Self {
            rate: 0.3,
            low: 200.0,
            high: 3000.0,
            feedback: 0.4,
            mix: 0.5,
            stages: 4,
        }
    }
}

struct PhaserVoice {
    /// Each stage's integrator, a channel each; and each channel's last output, fed back.
    states: [[f32; Phaser::MOST_STAGES]; 2],
    back: [f32; 2],
    stages: usize,
    phase: f64,
    period: f64,
}

impl ModuleSpec for Phaser {
    fn name(&self) -> &'static str {
        "phaser"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "stages",
            value: SettingValue::Whole {
                value: self.stages as i64,
                least: 2,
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
                stages: change.whole(2, Self::MOST_STAGES as i64)? as usize,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let hertz = |name, rest| {
            Input::parameter(name, rest, Combines::Multiplies).unit("Hz")
        };
        vec![
            Input::audio("audio"),
            hertz("rate", self.rate),
            hertz("low", self.low).nudged_by(10.0),
            hertz("high", self.high).nudged_by(100.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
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
        Each::<PhaserVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || PhaserVoice {
            states: [[0.0; Phaser::MOST_STAGES]; 2],
            back: [0.0; 2],
            stages: self.stages,
            phase: 0.0,
            period: 1.0 / config.sample_rate,
        })
    }
}

impl Voice for PhaserVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Phaser::AUDIO);
        let [rate, low, high, feedback, mix] =
            [Phaser::RATE, Phaser::LOW, Phaser::HIGH, Phaser::FEEDBACK, Phaser::MIX]
                .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        let period = self.period as f32;
        for at in 0..sound[0].len() {
            let (lo, hi) = (low[at].max(1.0), high[at].max(1.0));
            let back = feedback[at].clamp(-0.95, 0.95);
            let mut out = [0.0; 2];
            for channel in 0..2 {
                // A sine from 0 to 1, the right a quarter cycle behind the left; the stages'
                // frequency is low * (high / low)^swing, even in octaves.
                let swing = 0.5
                    + 0.5
                        * libm::sin(std::f64::consts::TAU * (self.phase - 0.25 * channel as f64))
                            as f32;
                let hertz = lo * libm::powf(hi / lo, swing);
                // g = tan(pi f / rate), f held under half the rate.
                let g = warped(hertz, period);
                let a = g / (1.0 + g);
                let x = sound[channel][at];
                let mut s = x + back * self.back[channel];
                for state in &mut self.states[channel][..self.stages] {
                    // A first-order allpass: twice the one-pole low pass less what went in.
                    let v = (s - *state) * a;
                    let lowpassed = v + *state;
                    *state = lowpassed + v;
                    s = 2.0 * lowpassed - s;
                }
                self.back[channel] = s;
                out[channel] = mixed(x, s, mix[at]);
            }
            left[at] = out[0];
            right[at] = out[1];
            self.phase += f64::from(rate[at]) * self.period;
            self.phase -= self.phase.floor();
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.states = [[0.0; Phaser::MOST_STAGES]; 2];
        self.back = [0.0; 2];
    }
}
