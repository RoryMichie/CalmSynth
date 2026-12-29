//! The Ultracomb (Rory, 11 December 2026: "32 short delay lines whose length is modulated on
//! curves and patterns"): up to 32 combs a channel, side by side, each a short line whose delay a
//! pattern puts and a motion moves, added up with signs. The arithmetic is
//! calmsynth_dsp::ultracomb, which has each pattern's and each motion's law.
//!
//! It came of what a stack of choruses does. Five choruses in a row are 32 echoes of the sound at
//! a 32nd each, all of one sign: lush moving combs, and quiet with loud patches, as echoes at
//! random phases add to sqrt(32) of one and not 32, 24 dB under the sound at the middle harmonic
//! and 20 dB over that at the loudest. Here each comb is at 1 / sqrt(N), so that the whole is as
//! loud as the sound, and with alternating signs the combs cancel where they fall together, at
//! the bottom, where the sound going by untouched below `from` takes their place.
//!
//! The patterns: scattered, each comb's delay drawn once between the shortest and the longest;
//! even, the delays evenly between them, which of one sign is a single comb of sharp teeth and of
//! alternating signs one of teeth halfway between; geometric, in equal ratios, close together at
//! the short end; and harmonic, the longest over 1, 2, 3, and on, which with feedback rings at a
//! pitch and each of its harmonics. The motions: drift, each comb wandering on its own; sines,
//! each on a sine of its own pace; wave, one sine passed down the combs; sweep, every delay
//! stretched together, the pattern whole; and still. With feedback each comb rings, through a
//! low pass at the damping. With key tracking the shortest and the longest are in cycles of the
//! note and not in milliseconds, so that the pattern is the same at every key: harmonic combs a
//! cycle long ring on the note's own harmonics.
//!
//! What was heard of it (Rory, of renders by this arithmetic): 32 scattered combs within 30 ms,
//! "reminds me of a reverb"; within 8 ms, "reminds me of unison, but it somehow keeps the cycle
//! intact which gives it a very clean and snappy feeling"; 8 within 30 ms, "the reverb again but
//! drier".
//!
//! What was measured of it, a saw at C1 after the voice sum, against the saw alone:
//!
//! * Its level. Scattered or geometric, 32 combs, 8, or 2.5, of either sign, moving or still, it
//!   is within 1 dB of the saw in each of four bands from 20 Hz to 9.6 kHz, but for a pattern
//!   within 8 ms, 2.5 dB down from 150 to 600 Hz, where combs so close together still cancel:
//!   the `from` wants raising with a short pattern. The two channels' mono sum is 3 dB under
//!   them above the split, as two sounds with nothing in common are.
//! * Its motion bends each comb's pitch, by at most 3.6 times the rate times the depth in
//!   seconds as a ratio: 15 cents at the defaults of 0.5 Hz and 5 ms, a semitone at 2 Hz and
//!   8 ms.
//! * A click comes out as 32 clicks over the pattern's length, none before it.
//! * Its cost: 32 drifting combs take 2.6 percent of the time they play for, 3.9 with feedback,
//!   and 8 take 0.9.
//!
//! What key tracking turned up, at C2: even combs of one sign from 1 / N of a cycle to a whole
//! one, N of them, pass harmonic N and its multiples, sqrt(N) up, and of the rest 45 dB less
//! and more, a single harmonic picked out of the sound; of alternating signs, harmonic N / 2 and
//! its odd multiples. Moving the longest glides the teeth through the harmonics. Scattered combs
//! within a cycle are a level for each harmonic, 9 dB either way, the same at every key and
//! another for each seed; drifting, each harmonic comes and goes on its own. Harmonic combs a
//! cycle long with a feedback of 0.9 raise a harmonic by how many whole numbers divide it: the
//! 12th and the 24th 11 and 13 dB, and the 11th, 13th, 17th, and 19th 9 dB down.
//!
//! It is global when made, as the reverbs are, so that a patch does not quietly keep 66 lines
//! for every voice: a megabyte at 48 kHz, 60 ms each. For all voices the note its key tracking
//! goes by is the newest key's; per voice each voice has its own, and draws its own combs, from
//! the seed and the voice's number. It has no latency. A delay with its motion is held within
//! what a line keeps, so with key tracking a pattern longer than 60 ms, as four cycles of a note
//! below 67 Hz, is cut short.
//!
//! Tested in dsp/src/ultracomb.rs (noise as loud out as in whatever the count, the signs, and
//! the feedback; the lows going by; even combs' teeth; harmonic combs ringing; the width; every
//! pattern and motion finite at its ends; feedback coming and going; the seed) and
//! testing/tests/specials.rs (a saw as loud combed as not; the width; even combs by cycles
//! picking the 8th harmonic at two keys; which inputs it uses).
//!
//! Open: a depth in cycles under key tracking, so that the motion too is the same at every key;
//! patterns drawn by hand, as a curve; a comb's own pan.

use std::sync::Arc;

use calmsynth_dsp::ultracomb::{MOST, Params, Ultracomb as Core};
pub use calmsynth_dsp::ultracomb::{Motion, Pattern, Signs};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The patterns, motions, and signs, in the order of their options.
const PATTERNS: [Pattern; 4] = [Pattern::Scattered, Pattern::Even, Pattern::Geometric, Pattern::Harmonic];
const MOTIONS: [Motion; 5] = [Motion::Drift, Motion::Sines, Motion::Wave, Motion::Sweep, Motion::Still];
const SIGNS: [Signs; 2] = [Signs::Alternating, Signs::Same];

/// The Ultracomb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ultracomb {
    pub pattern: Pattern,
    pub motion: Motion,
    pub signs: Signs,
    /// Whether the shortest and the longest are in cycles of the note; if not, in milliseconds.
    pub tracking: bool,
    /// What the combs are drawn from.
    pub seed: u64,
    /// How many combs a channel, 1 to 32.
    pub taps: f32,
    /// The shortest and the longest delay at rest, in milliseconds.
    pub shortest: f32,
    pub longest: f32,
    /// The same with key tracking, in cycles of the note.
    pub shortest_cycles: f32,
    pub longest_cycles: f32,
    /// How far the motion takes a delay, in milliseconds, and how fast, in hertz.
    pub depth: f32,
    pub rate: f32,
    pub feedback: f32,
    /// The low pass in each comb's loop, in hertz.
    pub damping: f32,
    /// Below this, in hertz, the sound goes by untouched.
    pub from: f32,
    pub width: f32,
    pub mix: f32,
}

impl Default for Ultracomb {
    fn default() -> Self {
        Self {
            pattern: Pattern::Scattered,
            motion: Motion::Drift,
            signs: Signs::Alternating,
            tracking: false,
            seed: 0,
            taps: 32.0,
            shortest: 0.5,
            longest: 30.0,
            shortest_cycles: 0.03125,
            longest_cycles: 1.0,
            depth: 5.0,
            rate: 0.5,
            feedback: 0.0,
            damping: 20_000.0,
            from: 90.0,
            width: 1.0,
            mix: 1.0,
        }
    }
}

impl Ultracomb {
    pub const AUDIO: usize = 0;
    pub const TAPS: usize = 1;
    pub const SHORTEST: usize = 2;
    pub const LONGEST: usize = 3;
    pub const SHORTEST_CYCLES: usize = 4;
    pub const LONGEST_CYCLES: usize = 5;
    pub const DEPTH: usize = 6;
    pub const RATE: usize = 7;
    pub const FEEDBACK: usize = 8;
    pub const DAMPING: usize = 9;
    pub const FROM: usize = 10;
    pub const WIDTH: usize = 11;
    pub const MIX: usize = 12;
    /// The most a seed is.
    pub const SEEDS: i64 = 999_999;
}

struct CombVoice {
    tracking: bool,
    core: Core,
}

impl ModuleSpec for Ultracomb {
    fn name(&self) -> &'static str {
        "ultracomb"
    }

    fn settings(&self) -> Vec<Setting> {
        let choice =
            |name, chosen, options| Setting { category: "", name, value: SettingValue::Choice { chosen, options } };
        vec![
            choice(
                "pattern",
                PATTERNS.iter().position(|&pattern| pattern == self.pattern).unwrap_or(0),
                options::ULTRACOMB_PATTERNS,
            ),
            choice(
                "motion",
                MOTIONS.iter().position(|&motion| motion == self.motion).unwrap_or(0),
                options::ULTRACOMB_MOTIONS,
            ),
            choice("signs", SIGNS.iter().position(|&signs| signs == self.signs).unwrap_or(0), options::ULTRACOMB_SIGNS),
            Setting { category: "", name: "key tracking", value: SettingValue::Switch(self.tracking) },
            Setting {
                category: "",
                name: "seed",
                value: SettingValue::Whole { value: self.seed as i64, least: 0, most: Self::SEEDS },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "pattern" => changed.pattern = PATTERNS[change.choice(options::ULTRACOMB_PATTERNS)?],
            "motion" => changed.motion = MOTIONS[change.choice(options::ULTRACOMB_MOTIONS)?],
            "signs" => changed.signs = SIGNS[change.choice(options::ULTRACOMB_SIGNS)?],
            "key tracking" => changed.tracking = change.switch()?,
            "seed" => changed.seed = change.whole(0, Self::SEEDS)? as u64,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let milliseconds = |name, rest, step| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("milliseconds")
                .range(0.0, 60.0)
                .depth(0.0, 1.0)
                .nudged_by(step)
        };
        let cycles = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("cycles")
                .range(0.0, 4.0)
                .depth(0.0, 0.25)
                .nudged_by(0.125)
        };
        let moves = self.motion != Motion::Still;
        // The harmonic pattern is the longest over whole numbers, and has no shortest.
        let shortest = self.pattern != Pattern::Harmonic;
        vec![
            Input::audio("audio"),
            Input::parameter("taps", self.taps, Combines::Adds)
                .range(1.0, MOST as f32)
                .depth(0.0, 8.0)
                .nudged_by(1.0)
                .random(2.0, MOST as f32),
            milliseconds("shortest", self.shortest, 0.5).used(!self.tracking && shortest),
            milliseconds("longest", self.longest, 1.0).used(!self.tracking),
            cycles("shortest cycles", self.shortest_cycles).used(self.tracking && shortest),
            cycles("longest cycles", self.longest_cycles).used(self.tracking),
            milliseconds("depth", self.depth, 0.5).used(moves),
            Input::parameter("rate", self.rate, Combines::Multiplies).unit("Hz").range(0.0, 20.0).used(moves),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0).random(-0.7, 0.7),
            // Frequencies, and not rates for tempo sync to move.
            Input::parameter("damping", self.damping, Combines::Adds)
                .unit("Hz")
                .pitched()
                .depth(-1000.0, 0.0)
                .nudged_by(500.0)
                .random(1000.0, 20_000.0),
            Input::parameter("from", self.from, Combines::Adds)
                .unit("Hz")
                .pitched()
                .range(0.0, 1000.0)
                .depth(0.0, 100.0)
                .nudged_by(10.0),
            Input::parameter("width", self.width, Combines::Adds),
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
        Each::<CombVoice>::memory(voices) + voices * Core::memory(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            // Each voice its own combs, the same however the voices are split among tasks.
            let seed = self.seed + ((numbering.seed(voice) as u64) << 20);
            voice += 1;
            CombVoice {
                tracking: self.tracking,
                core: Core::new(self.pattern, self.motion, self.signs, seed, config.sample_rate),
            }
        })
    }
}

impl Voice for CombVoice {
    /// A voice let go, or heard again after standing still, forgets what its lines hold; its
    /// motion carries on.
    fn ended(&mut self) {
        self.core.clear();
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type U = Ultracomb;
        let sound = inputs.stereo(U::AUDIO);
        let at_each = |port| inputs.mono(port);
        let [taps, depth, rate, feedback, damping, from, width, mix] =
            [U::TAPS, U::DEPTH, U::RATE, U::FEEDBACK, U::DAMPING, U::FROM, U::WIDTH, U::MIX].map(at_each);
        // In milliseconds, or in cycles of the note.
        let (shortest, longest, unit) = if self.tracking {
            (at_each(U::SHORTEST_CYCLES), at_each(U::LONGEST_CYCLES), (1.0 / note.frequency.max(1.0)) as f32)
        } else {
            (at_each(U::SHORTEST), at_each(U::LONGEST), 0.001)
        };
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let params = Params {
                taps: taps[at],
                shortest: shortest[at] * unit,
                longest: longest[at] * unit,
                depth: depth[at] * 0.001,
                rate: rate[at],
                feedback: feedback[at],
                damping: damping[at],
                from: from[at],
                width: width[at],
                mix: mix[at],
            };
            let out = self.core.tick([sound[0][at], sound[1][at]], &params);
            left[at] = out[0];
            right[at] = out[1];
        }
    }
}
