//! The filter clasp (Rory, 11 December 2026: "a lowpass and highpass... they join in the middle,
//! have customizable q, and have a linked midpoint. Their other ends are not linked, so you can set
//! your lowpass to 100 and your highpass to 3000 for example, midpoint to say 700. Then a morph
//! rest is available, going from 0 (separated) to 1 (clasped)"): a low pass and a high pass whose
//! cutoffs are each at an end of its own with the clasp open and both at the midpoint with it
//! closed, each moved by the one morph in equal ratios:
//!
//! ```text
//! low pass's cutoff  = low pass * (midpoint / low pass) ^ morph
//! high pass's cutoff = high pass * (midpoint / high pass) ^ morph
//! ```
//!
//! The arithmetic is calmsynth_dsp::clasp, which has what the two come to. Its wiring is side by
//! side, both hearing the sound and added, or in a row, the high pass hearing the low pass; its
//! slope is 6, 12, or 24 dB an octave, the two alike, and its Q is both filters'. What the clasp
//! closes to is the wiring's and the slope's: side by side, the band between the ends, taken out,
//! closes to the sound itself at 6 dB and at 24 dB with a Q of 0.7071, and to a notch at the
//! midpoint at 12 dB; in a row, next to nothing opens to a band pass ringing at the midpoint,
//! Q^2 there at 12 dB. Ends set the other way round, the low pass above the high pass, overlap, and
//! close from a band twice as loud, side by side, or a wide band pass, in a row. The three
//! frequencies follow the keyboard by key tracking, as the core filter's cutoff does. They are
//! read at every sample and the cutoffs worked out anew only where one has moved.
//!
//! Its downsampler (Rory: "a downsampler post-filters", "with its own start and end points") is a
//! sample and hold after the filters, so that the filters choose what folds: side by side and
//! open, what is above the high pass folds down into the band taken out. Its rate is in multiples
//! of a pitch, from its start with the clasp open to its end with it closed, by the same morph
//! and in equal ratios as the cutoffs:
//!
//! ```text
//! multiple = start * (end / start) ^ morph, rounded where whole multiples is on
//! rate = multiple * the note's frequency, or the downsampler frequency with its key tracking off
//! ```
//!
//! At a whole multiple of the pitch of the sound, everything that folds lands on a harmonic of
//! that pitch (Rory: "oh that's a good idea, we should make it like that"); between two, the
//! partials mirrored down glide up and those brought down as they are glide down as the multiple
//! rises. That needs ticks between samples, which calmsynth_dsp::clasp's hold has, two samples
//! late: the module declares them while its downsampler is on. A sound bright to the top lands
//! less exactly, what is off the harmonics 28 dB under the whole for a saw of every harmonic to
//! 20 kHz; an oversampler on the clasp takes that to 35 dB at 2x and 55 at 4x. It follows the note, which is the
//! key's pitch with its glide and bend and not an oscillator's own detune or vibrato; with its key
//! tracking off, a multiple is of the downsampler frequency, an input for whatever gives the
//! sound its pitch, and at 1 Hz there the multiples are hertz. The offset puts every tick so much
//! of a hold later: which samples of the cycle are taken, so the colour of what folds and not its
//! pitch. The clock begins with the voice, its first sample its first tick; a voice let go begins
//! again. A rate at or above the host's gives the sound itself.
//!
//! Its voicing follows its inputs. For all voices the note is the newest key's, so its
//! downsampler lands a chord's folds on the harmonics of one note of it.
//!
//! Tested in dsp/src/clasp.rs (the cutoffs' law; what the pair is, open and clasped, at each
//! slope and wiring; the hold's lateness, its ticks, its offset, and how much of a saw held at a
//! whole multiple is on harmonics), testing/tests/specials.rs, testing/tests/kinds.rs, and
//! testing/tests/allocation.rs.
//!
//! A multiple of a whole number and a half lands what folds on the harmonics of the octave below,
//! and one of thirds on those of the twelfth below: a multiple p / q, on harmonics of the pitch
//! over q.
//!
//! Open: the morph past 1, the cutoffs passing through one another; a slope for each filter;
//! whole multiples rounding to halves or thirds, for the pitches below; the
//! hold read by a longer kernel than the cubic, for a sound bright to the top, which an
//! oversampler does now.

use std::sync::Arc;

use calmsynth_dsp::clasp::{Hold, Pair, between, cutoff, damping};
pub use calmsynth_dsp::clasp::{Slope, Wiring};
use calmsynth_dsp::svf::fast_tan;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::filters::{tracked, tracking_setting};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The slopes, in the order of [`options::BAND_REJECT_SLOPES`], which the clasp's are.
const SLOPES: [Slope; 3] = [Slope::Six, Slope::Twelve, Slope::TwentyFour];

/// The wirings, in the order of [`options::CLASP_WIRINGS`].
const WIRINGS: [Wiring; 2] = [Wiring::SideBySide, Wiring::InARow];

/// The filter clasp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilterClasp {
    /// The low pass's cutoff with the clasp open, in hertz.
    pub low_pass: f32,
    /// The high pass's cutoff with the clasp open, in hertz.
    pub high_pass: f32,
    /// Both cutoffs with the clasp closed, in hertz.
    pub midpoint: f32,
    /// From 0, open, to 1, clasped.
    pub morph: f32,
    /// Both filters' Q.
    pub q: f32,
    pub slope: Slope,
    pub wiring: Wiring,
    /// How far the three frequencies follow the keyboard, as the core filter's cutoff.
    pub tracking: f64,
    /// Whether the sound is sampled and held after the filters.
    pub downsampler: bool,
    /// The downsampler's rate with the clasp open and with it closed, in multiples of its pitch.
    pub start: f32,
    pub end: f32,
    /// How much of a hold later every tick is, in turns.
    pub offset: f32,
    /// Whether the downsampler's pitch is the note's; if not, its frequency's.
    pub follows: bool,
    /// The pitch its multiples are of where it does not follow the note, in hertz.
    pub frequency: f32,
    /// Whether the multiple is rounded to a whole number.
    pub whole: bool,
}

impl Default for FilterClasp {
    fn default() -> Self {
        Self {
            low_pass: 100.0,
            high_pass: 3000.0,
            midpoint: 700.0,
            morph: 0.0,
            q: std::f32::consts::FRAC_1_SQRT_2,
            slope: Slope::Twelve,
            wiring: Wiring::SideBySide,
            tracking: 0.0,
            downsampler: false,
            start: 64.0,
            end: 8.0,
            offset: 0.0,
            follows: true,
            frequency: 100.0,
            whole: false,
        }
    }
}

impl FilterClasp {
    pub const AUDIO: usize = 0;
    pub const LOW_PASS: usize = 1;
    pub const HIGH_PASS: usize = 2;
    pub const MIDPOINT: usize = 3;
    pub const MORPH: usize = 4;
    pub const Q: usize = 5;
    pub const START: usize = 6;
    pub const END: usize = 7;
    pub const OFFSET: usize = 8;
    pub const FREQUENCY: usize = 9;
    /// The least and most multiple of its pitch the downsampler takes samples at.
    pub const LEAST_MULTIPLE: f32 = 0.01;
    pub const MOST_MULTIPLE: f32 = 4096.0;
}

struct ClaspVoice {
    slope: Slope,
    wiring: Wiring,
    tracking: f64,
    downsampler: bool,
    follows: bool,
    whole: bool,
    sample_rate: f64,
    /// What the cutoffs were last worked out for, as bits: the low pass, the high pass, the
    /// midpoint, the morph, and the keyboard's scale; and the cutoffs, warped.
    heard: [u32; 5],
    cutoffs: [f32; 2],
    /// What the multiple was last worked out for, as bits: the start, the end, and the morph;
    /// and the multiple.
    asked: [u32; 3],
    multiple: f64,
    pairs: [Pair; 2],
    hold: Hold,
}

impl ModuleSpec for FilterClasp {
    fn name(&self) -> &'static str {
        "filter clasp"
    }

    fn short_name(&self) -> &'static str {
        "clasp"
    }

    fn settings(&self) -> Vec<Setting> {
        let switch = |name, on| Setting { category: "", name, value: SettingValue::Switch(on) };
        vec![
            Setting {
                category: "",
                name: "wiring",
                value: SettingValue::Choice {
                    chosen: WIRINGS.iter().position(|&wiring| wiring == self.wiring).unwrap_or(0),
                    options: options::CLASP_WIRINGS,
                },
            },
            Setting {
                category: "",
                name: "slope",
                value: SettingValue::Choice {
                    chosen: SLOPES.iter().position(|&slope| slope == self.slope).unwrap_or(1),
                    options: options::BAND_REJECT_SLOPES,
                },
            },
            tracking_setting(self.tracking),
            switch("downsampler", self.downsampler),
            switch("downsampler key tracking", self.follows),
            switch("whole multiples", self.whole),
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.downsampler { Vec::new() } else { vec!["downsampler key tracking", "whole multiples"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "wiring" => changed.wiring = WIRINGS[change.choice(options::CLASP_WIRINGS)?],
            "slope" => changed.slope = SLOPES[change.choice(options::BAND_REJECT_SLOPES)?],
            "key tracking" => changed.tracking = change.number()?,
            "downsampler" => changed.downsampler = change.switch()?,
            "downsampler key tracking" => changed.follows = change.switch()?,
            "whole multiples" => changed.whole = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let hertz = |name, rest, step| {
            Input::parameter(name, rest, Combines::Adds).unit("Hz").depth(0.0, 1000.0).nudged_by(step)
        };
        let multiple = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("harmonics")
                .range(1.0, 128.0)
                .depth(0.0, 8.0)
                .nudged_by(1.0)
                .in_category("downsampler")
                .used(self.downsampler)
        };
        vec![
            Input::audio("audio"),
            hertz("low pass", self.low_pass, 10.0),
            hertz("high pass", self.high_pass, 100.0),
            hertz("midpoint", self.midpoint, 50.0),
            Input::parameter("morph", self.morph, Combines::Adds).range(0.0, 1.0).depth(0.0, 1.0).nudged_by(0.05),
            // As the core filter's: a host's automation reaches to 30. The one-poles have no Q.
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0).used(self.slope != Slope::Six),
            multiple("downsampler start", self.start),
            multiple("downsampler end", self.end),
            Input::parameter("downsampler offset", self.offset, Combines::Adds)
                .unit("cycles")
                .depth(0.0, 1.0)
                .nudged_by(0.05)
                .in_category("downsampler")
                .used(self.downsampler),
            // A pitch, as the note's is, and not a time for tempo sync to move.
            Input::parameter("downsampler frequency", self.frequency, Combines::Adds)
                .unit("Hz")
                .pitched()
                .depth(-1.0, 1.0)
                .nudged_by(10.0)
                .in_category("downsampler")
                .used(self.downsampler && !self.follows),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        if self.downsampler { Hold::LATE } else { 0 }
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ClaspVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ClaspVoice {
            slope: self.slope,
            wiring: self.wiring,
            tracking: self.tracking,
            downsampler: self.downsampler,
            follows: self.follows,
            whole: self.whole,
            sample_rate: config.sample_rate,
            // No frequency's bits: the first sample works the cutoffs and the multiple out.
            heard: [f32::NAN.to_bits(); 5],
            cutoffs: [0.0; 2],
            asked: [f32::NAN.to_bits(); 3],
            multiple: 1.0,
            pairs: [Pair::new(); 2],
            hold: Hold::new(),
        })
    }
}

impl Voice for ClaspVoice {
    /// A voice let go, or heard again after standing still, forgets what its filters and its
    /// hold keep, and its downsampler's clock begins again.
    fn ended(&mut self) {
        self.pairs = [Pair::new(); 2];
        self.hold = Hold::new();
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(FilterClasp::AUDIO);
        let low_pass = inputs.mono(FilterClasp::LOW_PASS);
        let high_pass = inputs.mono(FilterClasp::HIGH_PASS);
        let midpoint = inputs.mono(FilterClasp::MIDPOINT);
        let morph = inputs.mono(FilterClasp::MORPH);
        let q = inputs.mono(FilterClasp::Q);
        let start = inputs.mono(FilterClasp::START);
        let end = inputs.mono(FilterClasp::END);
        let offset = inputs.mono(FilterClasp::OFFSET);
        let frequency = inputs.mono(FilterClasp::FREQUENCY);
        let scale = tracked(note, self.tracking);
        let period = (1.0 / self.sample_rate) as f32;
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            // The cutoffs are worked out only where what sets them has moved: at every sample it
            // moves, so that the sound is the same however it is cut into blocks.
            let heard = [low_pass[at], high_pass[at], midpoint[at], morph[at], scale].map(f32::to_bits);
            if heard != self.heard {
                self.heard = heard;
                let middle = midpoint[at] * scale;
                self.cutoffs = [low_pass[at], high_pass[at]].map(|end| {
                    let along = (cutoff(end * scale, middle, morph[at]) * period).clamp(0.0, 0.499);
                    fast_tan(std::f32::consts::PI * along)
                });
            }
            let [low, high] = self.cutoffs;
            let k = damping(q[at]);
            let mut made = [0.0; 2];
            for channel in 0..2 {
                made[channel] = self.pairs[channel].tick(sound[channel][at], low, high, k, self.slope, self.wiring);
            }
            if self.downsampler {
                let asked = [start[at], end[at], morph[at]].map(f32::to_bits);
                if asked != self.asked {
                    self.asked = asked;
                    // The multiples take the cutoffs' law, held to their own range.
                    let held = |multiple: f32| {
                        if multiple >= FilterClasp::LEAST_MULTIPLE {
                            multiple.min(FilterClasp::MOST_MULTIPLE)
                        } else {
                            FilterClasp::LEAST_MULTIPLE
                        }
                    };
                    let multiple = f64::from(between(held(start[at]), held(end[at]), morph[at]));
                    self.multiple = if self.whole { multiple.round().max(1.0) } else { multiple };
                }
                let pitch = if self.follows { note.frequency } else { f64::from(frequency[at]) };
                made = self.hold.tick(made, self.multiple * pitch / self.sample_rate, f64::from(offset[at]));
            }
            left[at] = made[0];
            right[at] = made[1];
        }
    }
}
