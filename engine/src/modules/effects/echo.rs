//! The echo: the sound, and again after the time, each repeat a fixed number of dB quieter than
//! the one before, through a low cut and a high cut in the loop, crossing from side to side as
//! much as asked (0 each side its own, 1 ping pong), and mixed with the sound.
//!
//! Its feedback is in dB a repeat, not a decay time: a player counts an echo's repeats, so a flat
//! loss a repeat is the number they reason with. What resonates (the reverbs, the comb, the
//! string) takes T60 instead. It is global when made, so a patch does not quietly keep an echo
//! for every voice, and it has no latency.
//!
//! The cross, the cuts, and the saturation are in the feedback path only, so the first echo is
//! the sound itself, and each later one has passed them once more.
//!
//! Tested in testing/tests/effects.rs: `each_echo_is_the_feedback_quieter_than_the_one_before`
//! (6 dB a repeat within 0.01), `crossed_the_echoes_go_from_side_to_side`, and
//! `without_saturation_the_feedback_goes_no_higher_than_nothing`.
//!
//! Open: the controller could say the feedback's consequence in other numbers ("-6 dB a repeat:
//! 60 dB down after 10 repeats, 3.75 seconds at 375 ms"); it does not.

use std::sync::Arc;

use calmsynth_dsp::line::Line;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};
use super::lines::{from_decibels, kept, lines_memory, one_pole, samples, seconds_setting};

/// An echo. The mix is 0 dry, 1 only the echoes. Without saturation the feedback is held at 0 dB,
/// every repeat as loud as the last at most; with it, a tanh in the loop lets it go to +6 dB and
/// holds the loud repeats down. At or below -120 dB there is no feedback.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Echo {
    pub time: f32,
    /// dB each repeat is below the one before.
    pub feedback: f32,
    pub cross: f32,
    pub low_cut: f32,
    pub high_cut: f32,
    pub mix: f32,
    pub longest: f64,
    pub saturate: bool,
}

impl Echo {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const CROSS: usize = 3;
    pub const LOW_CUT: usize = 4;
    pub const HIGH_CUT: usize = 5;
    pub const MIX: usize = 6;
}

impl Default for Echo {
    fn default() -> Self {
        Self {
            time: 0.375,
            feedback: -6.0,
            cross: 0.0,
            low_cut: 20.0,
            high_cut: 12_000.0,
            mix: 0.3,
            longest: 4.0,
            saturate: false,
        }
    }
}

struct EchoVoice {
    lines: [Line; 2],
    /// The high cut's and the low cut's integrators, a channel each.
    highs: [f32; 2],
    lows: [f32; 2],
    rate: f32,
    period: f32,
    saturate: bool,
    /// The feedback, the high cut, and the low cut last heard, to the bit, and the factor each
    /// makes, worked out again only when it moves: a power and two tangents a sample are most of
    /// a still echo's cost, and a Freeverb built of echoes, as the RMPx flow's, holds two dozen.
    factors: [(u32, f32); 3],
}

impl EchoVoice {
    /// The factor of the input `which` at `value`, kept until the value moves.
    #[inline(always)]
    fn factor(&mut self, which: usize, value: f32, make: impl FnOnce(f32) -> f32) -> f32 {
        let (heard, made) = &mut self.factors[which];
        if *heard != value.to_bits() {
            *heard = value.to_bits();
            *made = make(value);
        }
        *made
    }
}

impl ModuleSpec for Echo {
    fn name(&self) -> &'static str {
        "echo"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            seconds_setting("longest", self.longest),
            Setting {
                category: "",
                name: "saturate",
                value: SettingValue::Switch(self.saturate),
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
            "longest" => changed.longest = kept(change)?,
            "saturate" => changed.saturate = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("time", self.time, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.01)
                .nudged_by(0.01),
            Input::parameter("feedback", self.feedback, Combines::Adds)
                .range(-60.0, 0.0)
                .unit("dB")
                .depth(-3.0, 3.0)
                .nudged_by(1.0),
            Input::parameter("cross", self.cross, Combines::Adds),
            Input::parameter("low cut", self.low_cut, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 200.0)
                .nudged_by(10.0),
            Input::parameter("high cut", self.high_cut, Combines::Adds)
                .unit("Hz")
                .depth(-2000.0, 0.0)
                .nudged_by(500.0),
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
        Each::<EchoVoice>::memory(voices) + voices * lines_memory(self.longest, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = samples(self.longest, config);
        let period = (1.0 / config.sample_rate) as f32;
        let nothing = f32::NAN.to_bits();
        Each::build(numbering.count, || EchoVoice {
            lines: [Line::new(longest), Line::new(longest)],
            highs: [0.0; 2],
            lows: [0.0; 2],
            rate: config.sample_rate as f32,
            period,
            saturate: self.saturate,
            factors: [
                (nothing, from_decibels(f32::NAN)),
                (nothing, one_pole(f32::NAN, period)),
                (nothing, one_pole(f32::NAN, period)),
            ],
        })
    }
}

impl Voice for EchoVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Echo::AUDIO);
        let time = inputs.stereo(Echo::TIME);
        let feedback = inputs.mono(Echo::FEEDBACK);
        let cross = inputs.mono(Echo::CROSS);
        let low_cut = inputs.mono(Echo::LOW_CUT);
        let high_cut = inputs.mono(Echo::HIGH_CUT);
        let mix = inputs.mono(Echo::MIX);
        let [left, right] = outputs.stereo(0);
        let most = if self.saturate { 6.0 } else { 0.0 };
        for at in 0..sound[0].len() {
            // Read before the sample goes in, and the line's reads are held at 1, so the shortest
            // echo is two samples: a time of one sample or less still reads the sample before last.
            let wet = [0, 1].map(|c| self.lines[c].read(time[c][at] * self.rate - 1.0));
            let gain = self.factor(0, feedback[at].min(most), from_decibels);
            let c = cross[at].clamp(0.0, 1.0);
            let crossed = [
                (1.0 - c) * wet[0] + c * wet[1],
                (1.0 - c) * wet[1] + c * wet[0],
            ];
            let period = self.period;
            let high = self.factor(1, high_cut[at], |hertz| one_pole(hertz, period));
            let low = self.factor(2, low_cut[at], |hertz| one_pole(hertz, period));
            for channel in 0..2 {
                // The high cut, a trapezoidal one-pole low pass; then the low cut, the
                // complement of another.
                let v = (crossed[channel] - self.highs[channel]) * high;
                let cut = v + self.highs[channel];
                self.highs[channel] = cut + v;
                let v = (cut - self.lows[channel]) * low;
                let lows = v + self.lows[channel];
                self.lows[channel] = lows + v;
                let mut back = gain * (cut - lows);
                if self.saturate {
                    back = back.tanh();
                }
                self.lines[channel].push(sound[channel][at] + back);
            }
            let m = mix[at].clamp(0.0, 1.0);
            left[at] = sound[0][at] * (1.0 - m) + wet[0] * m;
            right[at] = sound[1][at] * (1.0 - m) + wet[1] * m;
        }
    }

    /// A voice let go, or heard again after standing still, forgets its echoes and its cuts.
    fn ended(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.highs = [0.0; 2];
        self.lows = [0.0; 2];
    }
}
