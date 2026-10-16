//! Effects with no line of their own to keep: a phaser, stereo width, mid and side, a DC blocker,
//! and a phase inverter.

use std::sync::Arc;

use calmsynth_dsp::crossover::{Section, warped};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

#[inline(always)]
pub(super) fn mixed(dry: f32, wet: f32, mix: f32) -> f32 {
    let m = mix.clamp(0.0, 1.0);
    dry * (1.0 - m) + wet * m
}

// ── The phaser ──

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
                let swing = 0.5
                    + 0.5
                        * libm::sin(std::f64::consts::TAU * (self.phase - 0.25 * channel as f64))
                            as f32;
                let hertz = lo * libm::powf(hi / lo, swing);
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

// ── Width ──

/// Stereo width by mid and side: the side, half the difference of the two channels, is scaled by
/// the width, 0 for mono, 1 as it was, 2 twice as wide; and below the mono-below frequency, by a
/// Butterworth high pass of 12 dB an octave on the side, the bass is made mono. A mono-below of
/// nothing leaves the side whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Width {
    pub width: f32,
    pub mono_below: f32,
}

impl Width {
    pub const AUDIO: usize = 0;
    pub const WIDTH: usize = 1;
    pub const MONO_BELOW: usize = 2;
}

struct WidthVoice {
    section: Section,
    period: f32,
}

impl ModuleSpec for Width {
    fn name(&self) -> &'static str {
        "width"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("width", self.width, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("mono below", self.mono_below, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 100.0)
                .nudged_by(10.0),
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
        Each::<WidthVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || WidthVoice {
            section: Section::default(),
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

impl Voice for WidthVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(Width::AUDIO);
        let width = inputs.mono(Width::WIDTH);
        let below = inputs.mono(Width::MONO_BELOW);
        let [left, right] = outputs.stereo(0);
        for at in 0..l.len() {
            let (mid, mut side) = (0.5 * (l[at] + r[at]), 0.5 * (l[at] - r[at]));
            if below[at] > 0.0 {
                side = self.section.high_pass(side, warped(below[at], self.period));
            }
            side *= width[at];
            left[at] = mid + side;
            right[at] = mid - side;
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.section = Section::default();
    }
}

// ── Mid and side ──

/// Mid and side as routing: the split turns left and right into mid and side, each a sound of one
/// channel, so that what is put between it and the join works on the mid or the side alone; the
/// join turns them back.
///
/// ```text
/// mid = (left + right) / 2,  side = (left - right) / 2
/// left = mid + side,         right = mid - side
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidSideSplit;

impl MidSideSplit {
    pub const AUDIO: usize = 0;
    pub const MID: usize = 0;
    pub const SIDE: usize = 1;
}

struct MidSideSplitVoice;

impl ModuleSpec for MidSideSplit {
    fn name(&self) -> &'static str {
        "mid side split"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("mid", -1.0, 1.0).sound(),
            Output::mono("side", -1.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<MidSideSplitVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MidSideSplitVoice)
    }
}

impl Voice for MidSideSplitVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(MidSideSplit::AUDIO);
        let [mid, side] = outputs.mono_pair(MidSideSplit::MID, MidSideSplit::SIDE);
        for at in 0..l.len() {
            mid[at] = 0.5 * (l[at] + r[at]);
            side[at] = 0.5 * (l[at] - r[at]);
        }
    }
}

/// The other end of [`MidSideSplit`]: a mid and a side, each a sound of one channel, turned back
/// into left and right. A mid alone is heard in the middle; a side alone is a sound whose middle
/// is gone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MidSideJoin;

impl MidSideJoin {
    pub const MID: usize = 0;
    pub const SIDE: usize = 1;
}

struct MidSideJoinVoice;

impl ModuleSpec for MidSideJoin {
    fn name(&self) -> &'static str {
        "mid side join"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::mono_audio("mid"), Input::mono_audio("side")]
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
        Each::<MidSideJoinVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || MidSideJoinVoice)
    }
}

impl Voice for MidSideJoinVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let mid = inputs.mono(MidSideJoin::MID);
        let side = inputs.mono(MidSideJoin::SIDE);
        let [left, right] = outputs.stereo(0);
        for at in 0..mid.len() {
            left[at] = mid[at] + side[at];
            right[at] = mid[at] - side[at];
        }
    }
}

// ── The DC blocker ──

/// A DC blocker (Rory, 5 October 2026): a one-pole high pass, y[n] = x[n] - x[n-1] + R y[n-1],
/// R = exp(-2 pi f / rate), whose frequency is 3 dB down. It takes out a constant offset, which
/// is no sound but takes headroom, steps at a note's ends, and moves what a compressor or a
/// shaper does. First order, so a step dies away with no overshoot, in 1 / (2 pi f) seconds, 32
/// ms at 5 Hz, where 30 Hz loses 0.15 dB. Its state is kept in double precision, R being within
/// a thousandth of 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DcBlocker {
    pub frequency: f32,
}

impl DcBlocker {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
}

struct DcBlockerVoice {
    /// The last input and output of each side.
    last_in: [f64; 2],
    last_out: [f64; 2],
    period: f64,
}

impl ModuleSpec for DcBlocker {
    fn name(&self) -> &'static str {
        "DC blocker"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Multiplies)
                .unit("Hz")
                .range(0.5, 40.0)
                .nudged_by(1.0),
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
        Each::<DcBlockerVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DcBlockerVoice {
            last_in: [0.0; 2],
            last_out: [0.0; 2],
            period: 1.0 / config.sample_rate,
        })
    }
}

impl Voice for DcBlockerVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(DcBlocker::AUDIO);
        let frequency = inputs.mono(DcBlocker::FREQUENCY);
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let f = f64::from(frequency[at]);
            let f = if f.is_finite() { f.max(0.0) } else { 0.0 };
            let r = libm::exp(-std::f64::consts::TAU * f * self.period);
            for side in 0..2 {
                let x = f64::from(sound[side][at]);
                let x = if x.is_finite() { x } else { 0.0 };
                let y = x - self.last_in[side] + r * self.last_out[side];
                self.last_in[side] = x;
                self.last_out[side] = y;
                let out = if side == 0 { &mut left[at] } else { &mut right[at] };
                *out = y as f32;
            }
        }
    }

    fn ended(&mut self) {
        self.last_in = [0.0; 2];
        self.last_out = [0.0; 2];
    }
}

// ── The phase inverter ──

/// Which sides a phase inverter turns over, in the order its setting lists them.
const INVERTED_SIDES: &[&str] = &["both", "left", "right"];

/// A phase inverter (Rory, 5 October 2026): the sound times -1, on both sides, the left, or the
/// right. Added to the sound it came from it cancels; on one side alone it is a stereo sound
/// whose middle is gone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhaseInverter {
    /// Whether each side, the left and the right, is turned over.
    pub inverted: [bool; 2],
}

impl PhaseInverter {
    pub const AUDIO: usize = 0;
}

struct PhaseInverterVoice {
    signs: [f32; 2],
}

impl ModuleSpec for PhaseInverter {
    fn name(&self) -> &'static str {
        "phase inverter"
    }

    fn settings(&self) -> Vec<Setting> {
        let chosen = match self.inverted {
            [true, false] => 1,
            [false, true] => 2,
            _ => 0,
        };
        vec![Setting {
            category: "",
            name: "sides",
            value: SettingValue::Choice {
                chosen,
                options: INVERTED_SIDES,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "sides" => Ok(Arc::new(PhaseInverter {
                inverted: match change.choice(INVERTED_SIDES)? {
                    1 => [true, false],
                    2 => [false, true],
                    _ => [true, true],
                },
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![Input::audio("audio")]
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
        Each::<PhaseInverterVoice>::memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let signs = self.inverted.map(|turned| if turned { -1.0 } else { 1.0 });
        Each::build(numbering.count, || PhaseInverterVoice { signs })
    }
}

impl Voice for PhaseInverterVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [l, r] = inputs.stereo(PhaseInverter::AUDIO);
        let [left, right] = outputs.stereo(0);
        for at in 0..l.len() {
            left[at] = self.signs[0] * l[at];
            right[at] = self.signs[1] * r[at];
        }
    }
}
