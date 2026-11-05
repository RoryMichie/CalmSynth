//! The delay XT: Surge XT's Dual Delay, two delay lines fed back into themselves and across into
//! each other, each read in a tape or a clean mode, with clipping in the feedback, a low and high
//! cut, a slow modulation of the time, an input channel, a mix, and a width. The arithmetic is
//! calmsynth_dsp::surge::delay; here are the module's ports. It is global when made, and not late.
//!
//! For the importer, Surge's parameters (sst-effects' Delay.h, DelayEffect.cpp) map so:
//!
//! * Left and Right (`dly_time_left`, `dly_time_right`, log2 of seconds, -8 to 5): the left and
//!   right time inputs in seconds, 2^x. Tempo-synced, Surge's 2^x is at 120 beats a minute, as is
//!   ours with the module's tempo sync on (both scale by tempo / 120). Right deactivated is the
//!   "linked" setting on. Each time's deform (0 tape, 1 clean) is the left and right mode
//!   settings.
//! * Feedback (`dly_feedback`, 0 to 1): the feedback input, the same number, and "feedback
//!   inverts" off, as Surge takes the magnitude of a feedback modulated below 0; extended to
//!   bipolar, 2v - 1, and "feedback inverts" on. Its deform (0 disabled, 1 cubic soft clip, 2 tanh, 3 hard at 0 dBFS, 4 hard at +18)
//!   is the clipping setting of the same index.
//! * Crossfeed (`dly_crossfeed`, 0 to 1): the crossfeed input, the same number; extended,
//!   max(0, 2v - 1), as Surge's extension reaches below 0 only to be silent there.
//! * Low Cut and High Cut (`dly_lowcut`, `dly_highcut`, semitones from 440 Hz): the low and high
//!   cut inputs in hertz, 440 2^(x / 12). A low cut deactivated is 0; a high cut deactivated is
//!   any frequency past half the rate (30 kHz will do), where Surge's filter passes everything.
//! * Rate (`dly_mod_rate`, log2 of hertz, -7 to 9): the rate input in hertz, 2^x. Depth
//!   (`dly_mod_depth`, semitones, 0 to 2, extended 0 to 12): the depth input in cents, 100 times.
//! * Channel (`dly_input_channel`, -1 to 1), Mix (0 to 1): the same numbers. Width (dB, -24 to
//!   24): the width input in dB, the same number.
//!
//! Where it differs from Surge:
//!
//! * Tempo sync is the whole module's here, Surge's each parameter's; Surge's synced values are
//!   snapped to note lengths, which the importer carries as the seconds and hertz they are.
//! * A high cut deactivated is a high cut past half the rate, the same sound once its
//!   coefficients have glided there.
//! * SurgeStorage's table of note_to_pitch and db_to_linear are exact powers here.
//!
//! Tested in dsp/src/surge/delay.rs (an impulse returns after the time, in both modes; each echo is
//! the feedback cubed of the last; negative feedback inverts and crossfeed crosses; the modulation
//! moves the tap) and testing/tests/surge_modulation.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::delay::{self, Clipping, LineMode, Modes};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The line modes' names, Surge's.
const LINE_MODES: &[&str] = &["tape", "clean"];
/// The clipping modes' names, Surge's.
const CLIPPINGS: &[&str] = &["off", "soft", "tanh", "hard", "hard 18 dB"];

/// Surge XT's Dual Delay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeDelay {
    pub left_mode: LineMode,
    pub right_mode: LineMode,
    pub linked: bool,
    pub clipping: Clipping,
    /// The feedback below 0 inverts the echoes (Surge's extended range); off, it is its
    /// magnitude.
    pub inverts: bool,
    pub controls: delay::Controls,
}

impl SurgeDelay {
    pub const AUDIO: usize = 0;
    pub const LEFT: usize = 1;
    pub const RIGHT: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const CROSSFEED: usize = 4;
    pub const LOW_CUT: usize = 5;
    pub const HIGH_CUT: usize = 6;
    pub const RATE: usize = 7;
    pub const DEPTH: usize = 8;
    pub const CHANNEL: usize = 9;
    pub const MIX: usize = 10;
    pub const WIDTH: usize = 11;
}

impl Default for SurgeDelay {
    /// Surge's defaults: tape both sides, unlinked, soft clipping.
    fn default() -> Self {
        Self {
            left_mode: LineMode::Tape,
            right_mode: LineMode::Tape,
            linked: false,
            clipping: Clipping::Soft,
            inverts: true,
            controls: delay::Controls::default(),
        }
    }
}

fn line_mode(chosen: usize) -> LineMode {
    if chosen == 1 { LineMode::Clean } else { LineMode::Tape }
}

fn line_index(mode: LineMode) -> usize {
    match mode {
        LineMode::Tape => 0,
        LineMode::Clean => 1,
    }
}

const CLIPPING_MODES: [Clipping; 5] = [Clipping::Off, Clipping::Soft, Clipping::Tanh, Clipping::Hard, Clipping::Hard18];

struct DelayVoice {
    delay: Box<delay::Delay>,
    modes: Modes,
}

impl ModuleSpec for SurgeDelay {
    fn name(&self) -> &'static str {
        "effects/surge xt/delay"
    }

    fn settings(&self) -> Vec<Setting> {
        let clipping = CLIPPING_MODES.iter().position(|&c| c == self.clipping).unwrap_or(1);
        vec![
            Setting {
                category: "",
                name: "left mode",
                value: SettingValue::Choice { chosen: line_index(self.left_mode), options: LINE_MODES },
            },
            Setting {
                category: "",
                name: "right mode",
                value: SettingValue::Choice { chosen: line_index(self.right_mode), options: LINE_MODES },
            },
            Setting { category: "", name: "linked", value: SettingValue::Switch(self.linked) },
            Setting {
                category: "",
                name: "clipping",
                value: SettingValue::Choice { chosen: clipping, options: CLIPPINGS },
            },
            Setting { category: "", name: "feedback inverts", value: SettingValue::Switch(self.inverts) },
        ]
    }

    /// Linked, the right side reads its line in the left's mode.
    fn unused_settings(&self) -> Vec<&'static str> {
        if self.linked { vec!["right mode"] } else { Vec::new() }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "left mode" => changed.left_mode = line_mode(change.choice(LINE_MODES)?),
            "right mode" => changed.right_mode = line_mode(change.choice(LINE_MODES)?),
            "linked" => changed.linked = change.switch()?,
            "clipping" => changed.clipping = CLIPPING_MODES[change.choice(CLIPPINGS)?],
            "feedback inverts" => changed.inverts = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let c = &self.controls;
        let seconds = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("seconds")
                .range(0.004, 5.0)
                .depth(0.0, 0.05)
                .nudged_by(0.01)
        };
        vec![
            Input::audio("audio"),
            seconds("left time", c.left),
            seconds("right time", c.right).used(!self.linked),
            Input::parameter("feedback", c.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("crossfeed", c.crossfeed, Combines::Adds),
            Input::parameter("low cut", c.low_cut, Combines::Multiplies).unit("Hz").range(0.0, 20_000.0).pitched(),
            Input::parameter("high cut", c.high_cut, Combines::Multiplies).unit("Hz").range(20.0, 30_000.0).pitched(),
            Input::parameter("rate", c.rate, Combines::Multiplies).unit("Hz").range(0.0078, 512.0),
            Input::parameter("depth", c.depth, Combines::Adds)
                .unit("cents")
                .range(0.0, 1200.0)
                .depth(0.0, 20.0)
                .nudged_by(5.0),
            Input::parameter("channel", c.channel, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("mix", c.mix, Combines::Adds),
            Input::parameter("width", c.width, Combines::Adds).unit("dB").range(-24.0, 24.0).nudged_by(1.0),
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

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<DelayVoice>::memory(voices)
            + voices * (size_of::<delay::Delay>() + delay::Delay::storage() * size_of::<f32>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let modes = Modes {
            left: self.left_mode,
            right: self.right_mode,
            linked: self.linked,
            clipping: self.clipping,
            feedback_magnitude: !self.inverts,
        };
        Each::build(numbering.count, || DelayVoice { delay: Box::new(delay::Delay::new(config.sample_rate)), modes })
    }
}

impl Voice for DelayVoice {
    /// A voice let go, or heard again after standing still, forgets its echoes.
    fn ended(&mut self) {
        self.delay.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type D = SurgeDelay;
        let sound = inputs.stereo(D::AUDIO);
        let [left_time, right_time, feedback, crossfeed, low, high, rate, depth, channel, mix, width] = [
            D::LEFT,
            D::RIGHT,
            D::FEEDBACK,
            D::CROSSFEED,
            D::LOW_CUT,
            D::HIGH_CUT,
            D::RATE,
            D::DEPTH,
            D::CHANNEL,
            D::MIX,
            D::WIDTH,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let controls = delay::Controls {
                left: left_time[at],
                right: right_time[at],
                feedback: feedback[at],
                crossfeed: crossfeed[at],
                low_cut: low[at],
                high_cut: high[at],
                rate: rate[at],
                depth: depth[at],
                channel: channel[at],
                mix: mix[at],
                width: width[at],
            };
            let [l, r] = self.delay.next([sound[0][at], sound[1][at]], &controls, self.modes);
            left[at] = l;
            right[at] = r;
        }
    }
}
