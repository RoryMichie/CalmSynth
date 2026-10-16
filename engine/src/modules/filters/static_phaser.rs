//! The static phaser.

use std::sync::Arc;

use calmsynth_dsp::crossover::warped;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The static phaser (Rory, 6 October 2026, named so that typeahead does not land on the
/// phaser): first-order allpasses, all at its pitch, which follows the note in semitones, or
/// with no key tracking at its frequency in hertz; each turns the phase a quarter of a cycle
/// there. As Serum's phaser filters and its comb, measured in reference/serum-static-filters.md,
/// with A the stages, s the sign, and g the feedback, from 0 to 0.99:
/// `0.5 / (1 + g) * (1 + s A) / (1 - s g A)`. With two stages, positive is a notch at the pitch
/// and negative a band pass that rings there; more stages make more notches and peaks around it.
/// The feedback is solved with no delay in the loop, so it sounds the same at every sample rate;
/// Serum's loop holds about a sample and a low pass, so that its positive form peaks at a few
/// kilohertz where this one rises at the lowest and highest. Serum places its stages at half
/// its cutoff, so its 330 Hz is a pitch of 165 Hz here. Mixed with the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaticPhaser {
    pub pitch: f32,
    pub frequency: f32,
    pub feedback: f32,
    pub mix: f32,
    pub stages: usize,
    pub negative: bool,
    /// Whether its pitch follows the keyboard; if not, its frequency is played.
    pub tracking: bool,
}

impl StaticPhaser {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const MIX: usize = 4;
    pub const MOST_STAGES: usize = 16;
    const MOST_FEEDBACK: f32 = 0.99;
}

impl Default for StaticPhaser {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            frequency: 220.0,
            feedback: 0.5,
            mix: 1.0,
            stages: 2,
            negative: false,
            tracking: true,
        }
    }
}

struct StaticPhaserVoice {
    /// Each stage's integrator, a channel each.
    states: [[f32; StaticPhaser::MOST_STAGES]; 2],
    stages: usize,
    sign: f32,
    tracking: bool,
    period: f32,
}

impl ModuleSpec for StaticPhaser {
    fn name(&self) -> &'static str {
        "static phaser"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "stages",
                value: SettingValue::Whole {
                    value: self.stages as i64,
                    least: 1,
                    most: Self::MOST_STAGES as i64,
                },
            },
            Setting {
                category: "",
                name: "negative",
                value: SettingValue::Switch(self.negative),
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Switch(self.tracking),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "stages" => changed.stages = change.whole(1, Self::MOST_STAGES as i64)? as usize,
            "negative" => changed.negative = change.switch()?,
            "key tracking" => changed.tracking = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0).used(self.tracking),
            Input::frequency("frequency", self.frequency).used(!self.tracking),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 1.0),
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
        Each::<StaticPhaserVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || StaticPhaserVoice {
            states: [[0.0; StaticPhaser::MOST_STAGES]; 2],
            stages: self.stages,
            sign: if self.negative { -1.0 } else { 1.0 },
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

impl Voice for StaticPhaserVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.states = [[0.0; StaticPhaser::MOST_STAGES]; 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(StaticPhaser::AUDIO);
        // In hertz, the map having taken the pitch from semitones.
        let pitch = inputs.stereo(if self.tracking {
            StaticPhaser::PITCH
        } else {
            StaticPhaser::FREQUENCY
        });
        let feedback = inputs.mono(StaticPhaser::FEEDBACK);
        let mix = inputs.mono(StaticPhaser::MIX);
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            let states = &mut self.states[channel][..self.stages];
            for (at, out) in made.iter_mut().enumerate() {
                let g = warped(pitch[channel][at].max(1.0), self.period);
                let a = g / (1.0 + g);
                // Each stage gives k times what goes in and 2 (1 - a) times its state, so the
                // chain gives k^n u + free, free what it would give of silence: the loop
                // u = x + s g y is then solved for u with no delay.
                let k = 2.0 * a - 1.0;
                let (mut through, mut free) = (1.0, 0.0);
                for state in states.iter() {
                    through *= k;
                    free = k * free + 2.0 * (1.0 - a) * *state;
                }
                let back = feedback[at].clamp(0.0, StaticPhaser::MOST_FEEDBACK);
                let x = sound[channel][at];
                let looped = self.sign * back;
                let fed = (x + looped * free) / (1.0 - looped * through);
                let mut s = fed;
                for state in states.iter_mut() {
                    // A first-order allpass: twice the one-pole low pass less what went in.
                    let v = (s - *state) * a;
                    let lowpassed = v + *state;
                    *state = lowpassed + v;
                    s = 2.0 * lowpassed - s;
                }
                let wet = 0.5 / (1.0 + back) * (fed + self.sign * s);
                let m = mix[at].clamp(0.0, 1.0);
                *out = x * (1.0 - m) + wet * m;
            }
        }
    }
}
