//! Modules made of delay lines: a bare delay, an echo, a chorus, and a flanger.

use std::sync::Arc;

use calmsynth_dsp::hyper::{self, Hyper, HyperSettings};
use calmsynth_dsp::line::Line;
use calmsynth_dsp::quad_chorus::{QuadChorus, QuadSettings};
use calmsynth_dsp::comb_reverb::{CombReverb, ReverbForm, ReverbSettings};
use calmsynth_dsp::feedback_comb::{CombLoop, CombSettings, FeedbackComb};
use calmsynth_dsp::spread_phaser::{PhaserSettings, SpreadPhaser};
use calmsynth_dsp::sweep_flanger::{FlangerSettings, SweepFlanger};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, LANES, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The most seconds a delay or echo may be set to keep.
pub const LONGEST_KEPT: f64 = 30.0;

pub(super) fn seconds_setting(name: &'static str, value: f64) -> Setting {
    Setting {
        category: "",
        name,
        value: SettingValue::Number {
            value,
            unit: "seconds",
        },
    }
}

/// A setting of seconds a line keeps, from a millisecond to [`LONGEST_KEPT`].
pub(super) fn kept(change: &SettingChange) -> Result<f64, EditError> {
    match change.number()? {
        seconds if (0.001..=LONGEST_KEPT).contains(&seconds) => Ok(seconds),
        _ => Err(EditError::OutOfRange),
    }
}

/// Samples of `seconds` at the engine's rate, for a line's longest.
pub(super) fn samples(seconds: f64, config: &EngineConfig) -> usize {
    (seconds * config.sample_rate).ceil().max(2.0) as usize
}

/// Bytes of two lines, one a channel, keeping `seconds`.
fn lines_memory(seconds: f64, config: &EngineConfig) -> usize {
    2 * Line::storage_len(samples(seconds, config)) * size_of::<f32>()
}

/// A sine of a phase in cycles, the same on every machine.
#[inline(always)]
pub(super) fn sine(cycles: f64) -> f32 {
    libm::sin(std::f64::consts::TAU * cycles) as f32
}

/// dB to a factor; at or below -120 dB, nothing.
#[inline(always)]
pub(super) fn from_decibels(decibels: f32) -> f32 {
    if decibels <= -120.0 || decibels.is_nan() {
        0.0
    } else {
        libm::powf(10.0, decibels / 20.0)
    }
}

// ── The delay ──

/// Sound heard again, so many seconds later, and nothing more: no feedback, no mix. The time is
/// an input, in seconds, two channels, read between samples by a cubic, so that moving it bends
/// the pitch as tape does; it is held from one sample to the longest the delay keeps, a setting.
/// For echoes, the echo; for loops of one's own, this in a cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Delay {
    pub time: f32,
    /// Seconds the delay keeps, and so the longest its time may be.
    pub longest: f64,
}

impl Delay {
    pub const AUDIO: usize = 0;
    pub const TIME: usize = 1;
}

struct DelayVoice {
    lines: [Line; 2],
    rate: f32,
}

impl ModuleSpec for Delay {
    fn name(&self) -> &'static str {
        "delay"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![seconds_setting("longest", self.longest)]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "longest" => Ok(Arc::new(Self {
                longest: kept(change)?,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("time", self.time, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.01)
                .nudged_by(0.01),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn ticks(&self) -> bool {
        true
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<DelayVoice>::memory(voices) + voices * lines_memory(self.longest, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = samples(self.longest, config);
        Each::build(numbering.count, || DelayVoice {
            lines: [Line::new(longest), Line::new(longest)],
            rate: config.sample_rate as f32,
        })
    }
}

impl Voice for DelayVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Delay::AUDIO);
        let time = inputs.stereo(Delay::TIME);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let line = &mut self.lines[channel];
            for ((out, &x), &seconds) in heard.iter_mut().zip(sound[channel]).zip(time[channel]) {
                line.push(x);
                // Pushed first, a delay of one reads the sample before: so a time of nothing is
                // one sample.
                *out = line.read(seconds * self.rate);
            }
        }
    }

    /// Sound left and right, time left and right.
    fn tick(&mut self, _: &Note, inputs: &[[f32; LANES]], lane: usize, outputs: &mut [[f32; LANES]]) {
        for (channel, out) in outputs.iter_mut().enumerate().take(2) {
            let line = &mut self.lines[channel];
            line.push(inputs[channel][lane]);
            out[lane] = line.read(inputs[2 + channel][lane] * self.rate);
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
    }
}

/// A number from -1 to 2 brought into 0 to 1 by adding or taking away a whole turn: exactly what
/// `rem_euclid(1.0)` gives there, as x - 1 is exact for x from 1 to 2 and x + 1 for x from -1 to
/// 0, without the remainder's division.
#[inline]
fn wrap_once(x: f64) -> f64 {
    if x >= 1.0 {
        x - 1.0
    } else if x < 0.0 {
        x + 1.0
    } else {
        x
    }
}

// ── The echo ──

/// Echoes: the sound, and again after the time, each repeat so many dB quieter than the one
/// before (Rory: a flat dB a repeat, where a user thinks in repeats), through a low cut and a
/// high cut in the loop, crossing from side to side by the cross (0 each side its own, 1 a ping
/// pong), mixed with the sound as it was by the mix (0 dry, 1 only the echoes). Without
/// saturation the feedback is held at 0 dB, every repeat as loud as the last at most; with it,
/// a tanh in the loop lets it go to +6 dB and holds the loud repeats down.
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

/// A one-pole filter's coefficient for a cutoff: g / (1 + g) of the trapezoidal integrator, with
/// g = tan(pi f / rate).
#[inline(always)]
pub(super) fn one_pole(hertz: f32, period: f32) -> f32 {
    let g = calmsynth_dsp::crossover::warped(hertz, period);
    g / (1.0 + g)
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
    /// makes, worked out again only when it moves: a dB and two tangents a sample were most of
    /// a still echo's cost, and Freeverb built of echoes holds two dozen.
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
                // The high cut, a one-pole low pass; then the low cut, its complement.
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

// ── The chorus and the flanger ──

/// Copies of the sound each delayed by a time swinging slowly about its delay, mixed with the
/// sound: a chorus. Each copy's swing is a sine a share of a cycle apart from the next, and the
/// right channel's a quarter of a cycle behind the left's, which is what widens it. The rate is in
/// hertz, the delay and depth in milliseconds: each copy is delayed from delay - depth to delay +
/// depth. The copies, 1 to 16, are a setting. The rate spread, from 0 to 1, gives each copy a
/// rate of its own, `rate * (1 + spread * g)`, g from -1 to 1 by the golden ratio's steps, so
/// that the copies drift through one another irregularly, as Serum's Hyper's do, where at 0 they
/// swing in step and the pattern repeats at the rate.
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
    /// The most copies: 4 until 5 October 2026, raised for Serum's Hyper, which has 7, and more
    /// besides, as each copy is only another read of the same lines.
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

/// A flanger: one copy delayed by a short time swinging about its delay, fed back into itself by
/// the feedback, a factor from -0.95 to 0.95 whose sign chooses which harmonics ring, and mixed
/// with the sound. Its right channel's swing is a quarter of a cycle behind the left's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flanger {
    pub rate: f32,
    pub delay: f32,
    pub depth: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl Flanger {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DELAY: usize = 2;
    pub const DEPTH: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const MIX: usize = 5;
    const LONGEST_MS: f32 = 25.0;
    const MOST_FEEDBACK: f32 = 0.95;
}

impl Default for Flanger {
    fn default() -> Self {
        Self {
            rate: 0.2,
            delay: 2.0,
            depth: 1.5,
            feedback: 0.5,
            mix: 0.5,
        }
    }
}

/// A chorus's or flanger's voice: a line a channel, the swing's phase, each copy's phase ahead of
/// it from its rate of its own, and what was fed back.
struct SwingVoice {
    lines: [Line; 2],
    phase: f64,
    ahead: [f64; Chorus::MOST_COPIES],
    period: f64,
    rate: f32,
    back: [f32; 2],
    copies: usize,
    flanger: bool,
}

/// How far from the rate copy `copy` goes at a rate spread of 1, from -1 to 1: twice the
/// fractional part of `(copy + 1)` golden ratios, less 1, so that however many copies there are
/// their rates are spread unevenly and none is the rate of another.
fn spread_of(copy: usize) -> f64 {
    const GOLDEN: f64 = 1.618_033_988_749_895;
    let x = (copy + 1) as f64 * GOLDEN;
    2.0 * (x - x.floor()) - 1.0
}

impl SwingVoice {
    fn new(longest_ms: f32, copies: usize, flanger: bool, config: &EngineConfig) -> Self {
        let longest = samples(f64::from(longest_ms) / 1000.0, config);
        Self {
            lines: [Line::new(longest), Line::new(longest)],
            phase: 0.0,
            ahead: [0.0; Chorus::MOST_COPIES],
            period: 1.0 / config.sample_rate,
            rate: config.sample_rate as f32,
            back: [0.0; 2],
            copies,
            flanger,
        }
    }

    fn memory(longest_ms: f32, config: &EngineConfig) -> usize {
        lines_memory(f64::from(longest_ms) / 1000.0, config)
    }

    /// Silence in its lines and nothing fed back; the swing carries on where it was.
    fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.back = [0.0; 2];
    }

    /// One sample of both channels: `rate` in hertz, `delay` and `depth` in milliseconds, and
    /// `spread` the rate spread, from 0 to 1.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn next(
        &mut self,
        x: [f32; 2],
        rate: f32,
        delay: f32,
        depth: f32,
        feedback: f32,
        spread: f32,
        longest: f32,
    ) -> [f32; 2] {
        let mut wet = [0.0; 2];
        for channel in 0..2 {
            let line = &mut self.lines[channel];
            line.push(x[channel] + feedback * self.back[channel]);
            let mut sum = 0.0;
            for copy in 0..self.copies {
                let at = self.phase + copy as f64 / self.copies as f64 + self.ahead[copy]
                    - 0.25 * channel as f64;
                let ms = (delay + depth * sine(at)).clamp(0.0, longest);
                sum += line.read(ms * 0.001 * self.rate);
            }
            wet[channel] = sum / self.copies as f32;
            self.back[channel] = if self.flanger { wet[channel] } else { 0.0 };
        }
        self.phase += f64::from(rate) * self.period;
        self.phase -= self.phase.floor();
        // Each copy's own rate, as a phase ahead of the shared one; nothing moves at no spread,
        // so that a chorus without it plays as it did before it had one.
        let spread = spread.clamp(0.0, 1.0);
        if spread > 0.0 {
            let step = f64::from(rate) * f64::from(spread) * self.period;
            for copy in 0..self.copies {
                let ahead = &mut self.ahead[copy];
                *ahead += step * spread_of(copy);
                *ahead -= ahead.floor();
            }
        }
        wet
    }
}

fn swing_inputs(rate: f32, delay: f32, depth: f32) -> Vec<Input> {
    vec![
        Input::audio("audio"),
        Input::parameter("rate", rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0),
        Input::parameter("delay", delay, Combines::Adds)
            .unit("milliseconds")
            .depth(-1.0, 1.0)
            .nudged_by(0.5),
        Input::parameter("depth", depth, Combines::Adds)
            .unit("milliseconds")
            .depth(0.0, 1.0)
            .nudged_by(0.5),
    ]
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

/// Serum's Hyper and Dimension, as its code builds them (dsp/src/hyper.rs): up to seven copies of
/// the sound, high-passed at 240 Hz, each held a steady way sharp and then flat as its delay rises
/// and falls in straight lines, summed at full level each and mixed by a dry and a wet gain; then
/// four delays of the two channels' sum, turned by a sine and a cosine, added to the left and
/// taken from the right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UnisonEffect {
    pub copies: usize,
    pub retrigger: bool,
    pub rate: f32,
    pub depth: f32,
    pub dry: f32,
    pub wet: f32,
    pub dimension: f32,
    pub dimension_mix: f32,
}

impl Default for UnisonEffect {
    /// Serum's Hyper as it starts: four copies, its rate at 0.4 and detune at 0.25, half wet,
    /// and the Dimension at half size and not mixed in.
    fn default() -> Self {
        Self { copies: 4, retrigger: false, rate: 0.16, depth: 10.4, dry: 0.7222, wet: 0.5, dimension: 65.0, dimension_mix: 0.0 }
    }
}

impl UnisonEffect {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const DRY: usize = 3;
    pub const WET: usize = 4;
    pub const DIMENSION: usize = 5;
    pub const DIMENSION_MIX: usize = 6;
}

impl ModuleSpec for UnisonEffect {
    fn name(&self) -> &'static str {
        "unison effect"
    }

    fn short_name(&self) -> &'static str {
        "unison"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "copies",
                value: SettingValue::Whole { value: self.copies as i64, least: 0, most: hyper::MOST_COPIES as i64 },
            },
            Setting { category: "", name: "retrigger", value: SettingValue::Switch(self.retrigger) },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.copies == 0 { vec!["retrigger"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "copies" => changed.copies = change.whole(0, hyper::MOST_COPIES as i64)? as usize,
            "retrigger" => changed.retrigger = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 2.0).used(self.copies > 0),
            Input::parameter("depth", self.depth, Combines::Adds).unit("milliseconds").range(0.0, hyper::LONGEST_DEPTH_MS as f32).nudged_by(0.5).used(self.copies > 0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds).used(self.copies > 0),
            Input::parameter("dimension", self.dimension, Combines::Adds).unit("milliseconds").range(0.0, hyper::LONGEST_DIMENSION_MS as f32).nudged_by(1.0),
            Input::parameter("dimension mix", self.dimension_mix, Combines::Adds),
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
        Each::<UnisonVoice>::memory(voices) + voices * Hyper::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || UnisonVoice {
            hyper: Hyper::new(config.sample_rate),
            copies: self.copies,
            retrigger: self.retrigger,
            gate: false,
        })
    }
}

struct UnisonVoice {
    hyper: Hyper,
    copies: usize,
    retrigger: bool,
    gate: bool,
}

impl Voice for UnisonVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        // A note beginning puts every copy's phase back, where retrigger is on.
        if self.retrigger && note.gate && !self.gate {
            self.hyper.retrigger();
        }
        self.gate = note.gate;
        let sound = inputs.stereo(UnisonEffect::AUDIO);
        let rate = inputs.mono(UnisonEffect::RATE);
        let depth = inputs.mono(UnisonEffect::DEPTH);
        let dry = inputs.mono(UnisonEffect::DRY);
        let wet = inputs.mono(UnisonEffect::WET);
        let dimension = inputs.mono(UnisonEffect::DIMENSION);
        let mix = inputs.mono(UnisonEffect::DIMENSION_MIX);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let s = HyperSettings {
                copies: self.copies,
                rate: f64::from(rate[at].max(0.0)),
                depth: f64::from(depth[at]),
                dry: dry[at],
                wet: wet[at],
                dimension: f64::from(dimension[at]),
                dimension_mix: mix[at],
            };
            let [l, r] = self.hyper.next([sound[0][at], sound[1][at]], &s);
            left[at] = l;
            right[at] = r;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its copies hold.
    fn ended(&mut self) {
        self.hyper.clear();
        self.gate = false;
    }
}

/// Serum's chorus, as its code builds it (dsp/src/quad_chorus.rs): each channel into two delay
/// lines read where one phase's four quarters, folded into triangles, put them, with feedback,
/// low-passed, and mixed by a dry and a wet gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuadChorusEffect {
    pub rate: f32,
    pub first: f32,
    pub second: f32,
    pub depth: f32,
    pub feedback: f32,
    pub filter: f32,
    pub dry: f32,
    pub wet: f32,
}

impl Default for QuadChorusEffect {
    /// Serum's chorus as it starts, half wet.
    fn default() -> Self {
        Self { rate: 0.078, first: 5.1, second: 0.1, depth: 31.25, feedback: 0.095, filter: 866.0, dry: 0.75, wet: 0.5 }
    }
}

impl QuadChorusEffect {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const FIRST: usize = 2;
    pub const SECOND: usize = 3;
    pub const DEPTH: usize = 4;
    pub const FEEDBACK: usize = 5;
    pub const FILTER: usize = 6;
    pub const DRY: usize = 7;
    pub const WET: usize = 8;
}

impl ModuleSpec for QuadChorusEffect {
    fn name(&self) -> &'static str {
        "quad chorus"
    }

    fn short_name(&self) -> &'static str {
        "quad"
    }

    fn inputs(&self) -> Vec<Input> {
        let ms = |name: &'static str, rest: f32, most: f32| Input::parameter(name, rest, Combines::Adds).unit("milliseconds").range(0.0, most).nudged_by(0.5);
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0),
            ms("first delay", self.first, 20.1),
            ms("second delay", self.second, 20.1),
            ms("depth", self.depth, 125.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-0.95, 0.95),
            Input::parameter("filter", self.filter, Combines::Adds).unit("Hz").range(50.0, 15_000.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<QuadVoice>::memory(voices) + voices * QuadChorus::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || QuadVoice(QuadChorus::new(config.sample_rate)))
    }
}

struct QuadVoice(QuadChorus);

impl Voice for QuadVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(QuadChorusEffect::AUDIO);
        let [rate, first, second, depth, feedback, filter, dry, wet] = [
            QuadChorusEffect::RATE,
            QuadChorusEffect::FIRST,
            QuadChorusEffect::SECOND,
            QuadChorusEffect::DEPTH,
            QuadChorusEffect::FEEDBACK,
            QuadChorusEffect::FILTER,
            QuadChorusEffect::DRY,
            QuadChorusEffect::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let s = QuadSettings {
                rate: f64::from(rate[at]),
                first: f64::from(first[at]),
                second: f64::from(second[at]),
                depth: f64::from(depth[at]),
                feedback: feedback[at],
                cutoff: filter[at],
                dry: dry[at],
                wet: wet[at],
            };
            let [l, r] = self.0.next([sound[0][at], sound[1][at]], &s);
            left[at] = l;
            right[at] = r;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.0.clear();
    }
}

/// Serum's flanger, as its code builds it (dsp/src/sweep_flanger.rs): each channel through a soft
/// clip and a low pass at 8 kHz into a delay line swept by a triangle, the right's ahead by the
/// stereo offset, with feedback, mixed by a dry and a wet gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SweepFlangerEffect {
    pub rate: f32,
    pub depth: f32,
    pub feedback: f32,
    pub stereo: f32,
    pub dry: f32,
    pub wet: f32,
}

impl Default for SweepFlangerEffect {
    /// Serum's flanger as it starts, half wet.
    fn default() -> Self {
        Self { rate: 0.078, depth: 7.0, feedback: 0.5, stereo: 0.5, dry: 0.75, wet: 0.5 }
    }
}

impl SweepFlangerEffect {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const DEPTH: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const STEREO: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

impl ModuleSpec for SweepFlangerEffect {
    fn name(&self) -> &'static str {
        "sweep flanger"
    }

    fn short_name(&self) -> &'static str {
        "sweep"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0),
            Input::parameter("depth", self.depth, Combines::Adds).unit("milliseconds").range(0.0, 7.0).nudged_by(0.5),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("stereo", self.stereo, Combines::Adds).unit("cycles").range(0.0, 1.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<SweepVoice>::memory(voices) + voices * SweepFlanger::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SweepVoice(SweepFlanger::new(config.sample_rate)))
    }
}

struct SweepVoice(SweepFlanger);

impl Voice for SweepVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SweepFlangerEffect::AUDIO);
        let [rate, depth, feedback, stereo, dry, wet] = [
            SweepFlangerEffect::RATE,
            SweepFlangerEffect::DEPTH,
            SweepFlangerEffect::FEEDBACK,
            SweepFlangerEffect::STEREO,
            SweepFlangerEffect::DRY,
            SweepFlangerEffect::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let s = FlangerSettings {
                rate: f64::from(rate[at]),
                depth: f64::from(depth[at]),
                feedback: feedback[at],
                stereo: f64::from(stereo[at]),
                dry: dry[at],
                wet: wet[at],
            };
            let [l, r] = self.0.next([sound[0][at], sound[1][at]], &s);
            left[at] = l;
            right[at] = r;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its line holds.
    fn ended(&mut self) {
        self.0.clear();
    }
}

const REVERB_FORMS: [ReverbForm; 3] = [ReverbForm::Both, ReverbForm::Combs, ReverbForm::Allpasses];

/// Serum's Reverb, Combs, and Allpasses filter types (dsp/src/comb_reverb.rs): Freeverb's combs
/// and allpasses shrunk to a frequency, a small room tuned by it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CombReverbFilter {
    pub frequency: f32,
    pub feedback: f32,
    pub damping: f32,
    pub dry: f32,
    pub wet: f32,
    pub form: ReverbForm,
}

impl Default for CombReverbFilter {
    fn default() -> Self {
        Self { frequency: 200.0, feedback: 0.7, damping: 0.5, dry: 1.0, wet: 0.25, form: ReverbForm::Both }
    }
}

impl CombReverbFilter {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DAMPING: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

impl ModuleSpec for CombReverbFilter {
    fn name(&self) -> &'static str {
        "comb reverb"
    }

    fn short_name(&self) -> &'static str {
        "creverb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "form",
            value: SettingValue::Choice {
                chosen: REVERB_FORMS.iter().position(|&f| f == self.form).unwrap_or(0),
                options: options::COMB_REVERB_FORMS,
            },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "form" => changed.form = REVERB_FORMS[change.choice(options::COMB_REVERB_FORMS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(16.0, 22_000.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 0.999),
            Input::parameter("damping", self.damping, Combines::Adds).range(0.0, 1.0),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<CombReverbVoice>::memory(voices) + voices * 2 * CombReverb::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let form = self.form;
        Each::build(numbering.count, || CombReverbVoice {
            form,
            channels: [CombReverb::new(config.sample_rate), CombReverb::new(config.sample_rate)],
        })
    }
}

struct CombReverbVoice {
    form: ReverbForm,
    channels: [CombReverb; 2],
}

impl Voice for CombReverbVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(CombReverbFilter::AUDIO);
        let [frequency, feedback, damping, drive, dry, wet] = [
            CombReverbFilter::FREQUENCY,
            CombReverbFilter::FEEDBACK,
            CombReverbFilter::DAMPING,
            CombReverbFilter::DRIVE,
            CombReverbFilter::DRY,
            CombReverbFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = ReverbSettings { frequency: frequency[at], feedback: feedback[at], damping: damping[at], drive: drive[at], dry: dry[at], wet: wet[at] };
                out[at] = self.channels[c].next(sound[c][at], &s, self.form);
            }
        }
    }
}

const COMB_LOOPS: [CombLoop; 4] = [CombLoop::Plain, CombLoop::LowPass, CombLoop::HighPass, CombLoop::Both];

/// Serum's comb filters (dsp/src/feedback_comb.rs): the sound through Serum's soft clip into a
/// line, what comes back a period later times the feedback, held, through a filter in the loop,
/// added back and heard as the wet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedbackCombFilter {
    pub frequency: f32,
    pub feedback: f32,
    pub filter: f32,
    pub dry: f32,
    pub wet: f32,
    pub kind: CombLoop,
    /// Hears the delayed sound itself, the feedback on what goes back in: Serum's Flg types.
    pub flange: bool,
    /// Two allpasses after the loop's filter: Serum's FPhs types.
    pub phased: bool,
}

impl Default for FeedbackCombFilter {
    fn default() -> Self {
        Self { frequency: 440.0, feedback: 0.5, filter: 0.0, dry: 0.5, wet: 0.5, kind: CombLoop::Plain, flange: false, phased: false }
    }
}

impl FeedbackCombFilter {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const FILTER: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

impl ModuleSpec for FeedbackCombFilter {
    fn name(&self) -> &'static str {
        "feedback comb"
    }

    fn short_name(&self) -> &'static str {
        "fcomb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "form",
                value: SettingValue::Choice { chosen: usize::from(self.flange), options: options::COMB_FORMS },
            },
            Setting {
                category: "",
                name: "loop filter",
                value: SettingValue::Choice {
                    chosen: COMB_LOOPS.iter().position(|&k| k == self.kind).unwrap_or(0),
                    options: options::COMB_LOOP_FILTERS,
                },
            },
            Setting { category: "", name: "phased", value: SettingValue::Switch(self.phased) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "form" => changed.flange = change.choice(options::COMB_FORMS)? == 1,
            "loop filter" => changed.kind = COMB_LOOPS[change.choice(options::COMB_LOOP_FILTERS)?],
            "phased" => changed.phased = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("filter", self.filter, Combines::Adds)
                .unit("octaves")
                .range(-12.0, 12.0)
                .nudged_by(0.5)
                .used(self.kind != CombLoop::Plain),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<FeedbackCombVoice>::memory(voices) + voices * 2 * FeedbackComb::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (kind, flange, phased) = (self.kind, self.flange, self.phased);
        Each::build(numbering.count, || FeedbackCombVoice {
            kind,
            flange,
            phased,
            channels: [FeedbackComb::new(config.sample_rate), FeedbackComb::new(config.sample_rate)],
        })
    }
}

struct FeedbackCombVoice {
    kind: CombLoop,
    flange: bool,
    phased: bool,
    channels: [FeedbackComb; 2],
}

impl Voice for FeedbackCombVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(FeedbackCombFilter::AUDIO);
        let [frequency, feedback, filter, drive, dry, wet] = [
            FeedbackCombFilter::FREQUENCY,
            FeedbackCombFilter::FEEDBACK,
            FeedbackCombFilter::FILTER,
            FeedbackCombFilter::DRIVE,
            FeedbackCombFilter::DRY,
            FeedbackCombFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = CombSettings { frequency: frequency[at], feedback: feedback[at], filter: filter[at], drive: drive[at], dry: dry[at], wet: wet[at], phased: self.phased };
                out[at] = self.channels[c].next(sound[c][at], &s, self.kind, self.flange);
            }
        }
    }
}

/// Serum's phaser, as its code builds it (dsp/src/spread_phaser.rs): eight allpass stages in pairs
/// at multiples of a frequency, swept up by a triangle, the right's ahead by the stereo offset, with
/// feedback, mixed by a dry and a wet gain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpreadPhaserEffect {
    pub rate: f32,
    pub frequency: f32,
    pub depth: f32,
    pub feedback: f32,
    pub stereo: f32,
    pub dry: f32,
    pub wet: f32,
}

impl Default for SpreadPhaserEffect {
    /// Serum's phaser as it starts, half wet.
    fn default() -> Self {
        Self { rate: 0.078, frequency: 565.69, depth: 2.05, feedback: 0.792, stereo: 0.5, dry: 0.75, wet: 0.5 }
    }
}

impl SpreadPhaserEffect {
    pub const AUDIO: usize = 0;
    pub const RATE: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const DEPTH: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const STEREO: usize = 5;
    pub const DRY: usize = 6;
    pub const WET: usize = 7;
}

impl ModuleSpec for SpreadPhaserEffect {
    fn name(&self) -> &'static str {
        "spread phaser"
    }

    fn short_name(&self) -> &'static str {
        "spread"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(20.0, 10_000.0),
            Input::parameter("depth", self.depth, Combines::Adds).unit("octaves").range(0.0, 5.0).nudged_by(0.25),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-0.99, 0.99),
            Input::parameter("stereo", self.stereo, Combines::Adds).unit("cycles").range(0.0, 1.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<SpreadVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SpreadVoice(SpreadPhaser::new(config.sample_rate)))
    }
}

struct SpreadVoice(SpreadPhaser);

impl Voice for SpreadVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(SpreadPhaserEffect::AUDIO);
        let [rate, frequency, depth, feedback, stereo, dry, wet] = [
            SpreadPhaserEffect::RATE,
            SpreadPhaserEffect::FREQUENCY,
            SpreadPhaserEffect::DEPTH,
            SpreadPhaserEffect::FEEDBACK,
            SpreadPhaserEffect::STEREO,
            SpreadPhaserEffect::DRY,
            SpreadPhaserEffect::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let s = PhaserSettings {
                rate: f64::from(rate[at]),
                frequency: frequency[at],
                depth: depth[at],
                feedback: feedback[at],
                stereo: f64::from(stereo[at]),
                dry: dry[at],
                wet: wet[at],
            };
            let [l, r] = self.0.next([sound[0][at], sound[1][at]], &s);
            left[at] = l;
            right[at] = r;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.0.clear();
    }
}

impl ModuleSpec for Flanger {
    fn name(&self) -> &'static str {
        "flanger"
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = swing_inputs(self.rate, self.delay, self.depth);
        inputs.push(Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0));
        inputs.push(Input::parameter("mix", self.mix, Combines::Adds));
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
        Each::<FlangerVoice>::memory(voices) + voices * SwingVoice::memory(Self::LONGEST_MS, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || {
            FlangerVoice(SwingVoice::new(Self::LONGEST_MS, 1, true, config))
        })
    }
}

struct FlangerVoice(SwingVoice);

impl Voice for FlangerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Flanger::AUDIO);
        let (rate, delay, depth, feedback, mix) = (
            inputs.mono(Flanger::RATE),
            inputs.mono(Flanger::DELAY),
            inputs.mono(Flanger::DEPTH),
            inputs.mono(Flanger::FEEDBACK),
            inputs.mono(Flanger::MIX),
        );
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let back = feedback[at].clamp(-Flanger::MOST_FEEDBACK, Flanger::MOST_FEEDBACK);
            let wet = self.0.next(x, rate[at], delay[at], depth[at], back, 0.0, Flanger::LONGEST_MS);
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

// ── The comb ──

/// A comb filter: the sound fed back through a delay of one period of its pitch, which follows
/// the note in semitones, or with no key tracking its frequency in hertz, each trip losing what
/// makes it fall 60 dB in its decay (Rory's T60 for what resonates). Positive, it rings at the
/// pitch and every harmonic; negative, the feedback turned over, at the odd harmonics of half
/// the pitch, an octave down and hollow. Its lowest note is a setting, as it sets its line.
///
/// Its form rings, the line alone heard, `z^-D / (1 - s g z^-D)`; or is a flange, Serum's comb
/// and flange, which are one filter (Rory nulled them, 6 October 2026, and
/// reference/serum-static-filters.md has it measured): the sound and the line together,
/// `0.5 / (1 + g) * (1 + s z^-D) / (1 - s g z^-D)`, zeros on the unit circle under the poles, so
/// that between the peaks it cuts to nothing, and with no decay it is a feed-forward comb of
/// half the sound and half its echo. Either is mixed with the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comb {
    pub pitch: f32,
    pub frequency: f32,
    pub decay: f32,
    pub mix: f32,
    pub negative: bool,
    pub flange: bool,
    /// Whether its pitch follows the keyboard; if not, its frequency is played.
    pub tracking: bool,
    pub lowest: f32,
}

impl Comb {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const DECAY: usize = 3;
    pub const MIX: usize = 4;
}

impl Default for Comb {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            frequency: 220.0,
            decay: 0.5,
            mix: 0.5,
            negative: false,
            flange: false,
            tracking: true,
            lowest: 20.0,
        }
    }
}

struct CombVoice {
    lines: [Line; 2],
    rate: f32,
    negative: bool,
    flange: bool,
    tracking: bool,
}

impl ModuleSpec for Comb {
    fn name(&self) -> &'static str {
        "comb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "form",
                value: SettingValue::Choice {
                    chosen: usize::from(self.flange),
                    options: options::COMB_FORMS,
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
            Setting {
                category: "",
                name: "lowest",
                value: SettingValue::Number {
                    value: f64::from(self.lowest),
                    unit: "Hz",
                },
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
            "form" => changed.flange = change.choice(options::COMB_FORMS)? == 1,
            "negative" => changed.negative = change.switch()?,
            "key tracking" => changed.tracking = change.switch()?,
            "lowest" => match change.number()? {
                hertz if (5.0..=1000.0).contains(&hertz) => changed.lowest = hertz as f32,
                _ => return Err(EditError::OutOfRange),
            },
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0).used(self.tracking),
            Input::frequency("frequency", self.frequency).used(!self.tracking),
            Input::parameter("decay", self.decay, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.5)
                .nudged_by(0.05),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<CombVoice>::memory(voices)
            + voices * lines_memory(1.0 / f64::from(self.lowest), config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = samples(1.0 / f64::from(self.lowest), config);
        Each::build(numbering.count, || CombVoice {
            lines: [Line::new(longest), Line::new(longest)],
            rate: config.sample_rate as f32,
            negative: self.negative,
            flange: self.flange,
            tracking: self.tracking,
        })
    }
}

impl Voice for CombVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Comb::AUDIO);
        // In hertz, the map having taken the pitch from semitones.
        let pitch = inputs.stereo(if self.tracking { Comb::PITCH } else { Comb::FREQUENCY });
        let decay = inputs.mono(Comb::DECAY);
        let mix = inputs.mono(Comb::MIX);
        let sign = if self.negative { -1.0 } else { 1.0 };
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let line = &mut self.lines[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let period = (self.rate / pitch[channel][at].max(1.0)).clamp(2.0, line.longest());
                let seconds = decay[at].clamp(0.001, 1000.0);
                let gain = libm::powf(10.0, -3.0 * period / (self.rate * seconds));
                let wet = line.read(period - 1.0);
                let x = sound[channel][at];
                let fed = x + sign * gain * wet;
                line.push(fed);
                let made = if self.flange { 0.5 / (1.0 + gain) * (fed + sign * wet) } else { wet };
                let m = mix[at].clamp(0.0, 1.0);
                *out = x * (1.0 - m) + made * m;
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
    }
}

// ── The pitch shifter ──

/// A pitch shifter: two taps reading the sound from a line, their delays sweeping across the
/// window so that each reads faster or slower than the sound goes in, which moves its pitch by the
/// shift, in semitones; each faded in and out by sin^2 and cos^2 of its place in the window, so
/// that the two add up to the sound's level wherever they are. A longer window, in milliseconds,
/// smears less and echoes more. Mixed with the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PitchShifter {
    pub shift: f32,
    pub window: f32,
    pub mix: f32,
}

impl PitchShifter {
    pub const AUDIO: usize = 0;
    pub const SHIFT: usize = 1;
    pub const WINDOW: usize = 2;
    pub const MIX: usize = 3;
    const LONGEST_MS: f32 = 200.0;
}

struct PitchShifterVoice {
    lines: [Line; 2],
    /// Where the first tap is in the window, from 0 to 1, a channel each.
    places: [f64; 2],
    rate: f32,
}

impl ModuleSpec for PitchShifter {
    fn name(&self) -> &'static str {
        "pitch shifter"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("shift", self.shift, Combines::Adds)
                .unit("semitones")
                .depth(-1.0, 1.0)
                .nudged_by(1.0),
            Input::parameter("window", self.window, Combines::Adds)
                .unit("milliseconds")
                .depth(0.0, 10.0)
                .nudged_by(5.0),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<PitchShifterVoice>::memory(voices)
            + voices * lines_memory(f64::from(Self::LONGEST_MS) / 1000.0, config)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = samples(f64::from(Self::LONGEST_MS) / 1000.0, config);
        Each::build(numbering.count, || PitchShifterVoice {
            lines: [Line::new(longest), Line::new(longest)],
            places: [0.0; 2],
            rate: config.sample_rate as f32,
        })
    }
}

impl Voice for PitchShifterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(PitchShifter::AUDIO);
        let shift = inputs.stereo(PitchShifter::SHIFT);
        let window = inputs.mono(PitchShifter::WINDOW);
        let mix = inputs.mono(PitchShifter::MIX);
        let heard = outputs.stereo(0);
        let width_of = |window: f32| (window.clamp(5.0, PitchShifter::LONGEST_MS - 5.0) * 0.001 * self.rate) as f64;
        let ratio_of = |shift: f32| f64::from(libm::exp2f(shift.clamp(-36.0, 36.0) / 12.0));
        // A window and a shift that stand still through the span are worked out once.
        let steady_width = crate::module::steady(window).map(width_of);
        for (channel, heard) in heard.into_iter().enumerate() {
            let line = &mut self.lines[channel];
            let place = &mut self.places[channel];
            let steady_ratio = crate::module::steady(shift[channel]).map(ratio_of);
            for (at, out) in heard.iter_mut().enumerate() {
                let x = sound[channel][at];
                line.push(x);
                let width = steady_width.unwrap_or_else(|| width_of(window[at]));
                // Reading at the ratio, the delay grows by 1 - ratio a sample.
                let ratio = steady_ratio.unwrap_or_else(|| ratio_of(shift[channel][at]));
                // Brought back into 0 to 1 by a whole turn, which is exact for a place within a
                // turn of it, as each step is far less than one: what rem_euclid gives.
                *place = wrap_once(*place + (1.0 - ratio) / width);
                let other = wrap_once(*place + 0.5);
                let tap = |p: f64| line.read((1.0 + p * width) as f32);
                let fade = |p: f64| {
                    let s = (std::f64::consts::PI * p).sin();
                    (s * s) as f32
                };
                let wet = tap(*place) * fade(*place) + tap(other) * fade(other);
                let m = mix[at].clamp(0.0, 1.0);
                *out = x * (1.0 - m) + wet * m;
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what its lines hold.
    fn ended(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.places = [0.0; 2];
    }
}
