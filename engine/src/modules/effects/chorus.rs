//! The chorus: copies of the sound, each delayed by a time swinging slowly about the delay, mixed
//! with the sound. With many copies and a rate spread it is a micro-delay chorus in the manner of
//! Serum's Hyper: the lowest harmonics stay steady and the higher ones come and go in irregular
//! patches, finer the higher, which is what copies offset in time do (each harmonic f shifted by a
//! phase of 2 pi f times the delay), and not what detuned oscillators do. Its voicing follows its
//! inputs, and it has no latency. Its swing, which the flanger shares, is effects/swing.rs.
//!
//! Resampled at F1 through the spread chorus (7 copies, 1.8 Hz, depth 1 ms, delay 1.1 ms, mix
//! 0.5, spread 1) and the multiband compressor, three passes come near the patches of Hyper in
//! Au5's Hypergrowl 2.0 tables, but band across many harmonics at once and move the lowest
//! harmonics, which Hyper's do not.
//!
//! Tested in testing/tests/effects.rs: `a_chorus_or_flanger_mixed_to_nothing_is_the_sound`, to the
//! bit; `a_chorus_with_no_depth_is_its_delay_late`; `a_chorus_has_up_to_sixteen_copies`; and
//! `a_chorus_with_rate_spread_parts_its_copies_and_without_it_plays_as_before`.
//!
//! Open: Hyper's rate and detune in units, whether its copies' swings are sines, and whether a
//! smoothed random swing would come nearer, are not known.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};
use super::swing::{SwingVoice, swing_inputs};

/// Copies of the sound each delayed by a time swinging slowly about its delay, mixed with the
/// sound: a chorus. Each copy's swing is a sine a share of a cycle apart from the next, and the
/// right channel's a quarter of a cycle behind the left's, which is what widens it. The rate is in
/// hertz, the delay and depth in milliseconds: each copy is delayed from delay - depth to delay +
/// depth, held from 0 to 50 ms. The copies, 1 to 16, are a setting. The rate spread, from 0 to
/// 1, gives each copy a rate of its own, `rate * (1 + spread * g)`, g from -1 to 1 by the golden
/// ratio's steps, so that the copies drift through one another irregularly, as Serum's Hyper's
/// do, where at 0 they swing in step and the pattern repeats at the rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chorus {
    pub rate: f32,
    pub delay: f32,
    pub depth: f32,
    pub mix: f32,
    pub copies: usize,
    pub rate_spread: f32,
}

impl Chorus {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DELAY: usize = 2;
    pub const DEPTH: usize = 3;
    pub const MIX: usize = 4;
    pub const RATE_SPREAD: usize = 5;
    /// The longest delay a chorus keeps: its delay and depth are held within it.
    const LONGEST_MS: f32 = 50.0;
    /// The most copies: Serum's Hyper has 7, and more cost little, as each copy is only another
    /// read of the same lines.
    pub const MOST_COPIES: usize = 16;
}

impl Default for Chorus {
    fn default() -> Self {
        Self {
            rate: 0.5,
            delay: 12.0,
            depth: 3.0,
            mix: 0.5,
            copies: 2,
            rate_spread: 0.0,
        }
    }
}

impl ModuleSpec for Chorus {
    fn name(&self) -> &'static str {
        "chorus"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "copies",
            value: SettingValue::Whole {
                value: self.copies as i64,
                least: 1,
                most: Self::MOST_COPIES as i64,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "copies" => Ok(Arc::new(Self {
                copies: change.whole(1, Self::MOST_COPIES as i64)? as usize,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = swing_inputs(self.rate, self.delay, self.depth);
        inputs.push(Input::parameter("mix", self.mix, Combines::Adds));
        inputs.push(Input::parameter("rate spread", self.rate_spread, Combines::Adds));
        inputs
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
        Each::<ChorusVoice>::memory(voices) + voices * SwingVoice::memory(Self::LONGEST_MS, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || {
            ChorusVoice(SwingVoice::new(Self::LONGEST_MS, self.copies, false, config))
        })
    }
}

struct ChorusVoice(SwingVoice);

impl Voice for ChorusVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Chorus::AUDIO);
        let (rate, delay, depth, mix, spread) = (
            inputs.mono(Chorus::RATE),
            inputs.mono(Chorus::DELAY),
            inputs.mono(Chorus::DEPTH),
            inputs.mono(Chorus::MIX),
            inputs.mono(Chorus::RATE_SPREAD),
        );
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let wet = self.0.next(x, rate[at], delay[at], depth[at], 0.0, spread[at], Chorus::LONGEST_MS);
            let m = mix[at].clamp(0.0, 1.0);
            left[at] = x[0] * (1.0 - m) + wet[0] * m;
            right[at] = x[1] * (1.0 - m) + wet[1] * m;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.0.clear();
    }
}
