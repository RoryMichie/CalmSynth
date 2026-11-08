//! The pitch detector: a source of notes played by a sound, one channel, so that a voice or an
//! instrument plays a synth (Rory, 9 November 2026: "a pitch detector (outputs midi notes, so you can
//! feed it into a note input to get a synth that tracks your voice)", with a gate, a continuous mode
//! and a discrete one, and transients).
//!
//! The sound is tracked by YIN (calmsynth_dsp::pitch_tracker), an estimate every 4 ms or so, late by
//! about 1 / lowest seconds. A note sounds while the sound is both loud enough and pitched:
//!
//! * **The gate:** a peak follower on the sound, instant up and 50 ms down, opens above the
//!   threshold and closes 6 dB below it, so it does not chatter at the edge.
//! * **Pitched:** the estimate's clarity at least the clarity input, and its frequency within the
//!   range. Noise, breath, and most consonants are unclear, so the noise floor never plays.
//!
//! What is neither for longer than the hold ends the note. The pitch is the median of the last three
//! pitched estimates, against single estimates an octave off. In continuous mode one note lasts the
//! whole phrase and its pitch follows the sound exactly, glides and vibrato and all. In notes mode the
//! pitch is the nearest semitone, and a new note begins once the sound has been more than 0.6 of a
//! semitone from the note for the settle time, so vibrato about a note keeps it.
//!
//! With transients on, a rise in level begins a new note on the same pitch, so syllables sung on one
//! pitch are notes of their own: a fast follower (instant up, 10 ms down) against a slow one (30 ms
//! both ways), a new note where the fast is more than 12 - 9 * sensitivity dB above the slow, and
//! again only once it has fallen back to half that and 60 ms have passed. A transient is heard
//! before the tracker hears the new pitch, so in notes mode a note begun by one and moved within
//! the tracker's lateness, 1 / lowest + 10 ms, is put right rather than followed by another.
//!
//! The velocity is the level when the note begins, from the threshold at 0 to 0 dB at 1. Each new
//! note's gate carries its number, as every source's does.
//!
//! Tested in testing/tests/pitch_detector.rs.

use std::sync::Arc;

use calmsynth_dsp::pitch_tracker::PitchTracker;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::following;

const MODES: &[&str] = &["continuous", "notes"];
const SWITCH: &[&str] = &["off", "on"];

/// The lowest and highest frequencies a pitch detector may search, in hertz.
pub const LOWEST: i64 = 30;
pub const HIGHEST: i64 = 3000;

/// A source of notes played by a sound's pitch.
#[derive(Clone, Debug, PartialEq)]
pub struct PitchDetector {
    /// Whether a note's pitch is quantized to semitones, each semitone a note of its own.
    pub notes: bool,
    pub transients: bool,
    pub lowest: u32,
    pub highest: u32,
}

impl Default for PitchDetector {
    fn default() -> Self {
        Self { notes: false, transients: true, lowest: 60, highest: 1000 }
    }
}

impl PitchDetector {
    pub const AUDIO: usize = 0;
    pub const THRESHOLD: usize = 1;
    pub const CLARITY_IN: usize = 2;
    pub const HOLD: usize = 3;
    pub const SETTLE: usize = 4;
    pub const SENSITIVITY: usize = 5;

    /// The pitch, in semitones from the A at 440 Hz.
    pub const PITCH: usize = 0;
    /// The note's number while it sounds, and 0 between.
    pub const GATE: usize = 1;
    pub const VELOCITY: usize = 2;
    /// How periodic the sound is, from 0 to 1.
    pub const CLARITY: usize = 3;
}

impl ModuleSpec for PitchDetector {
    fn name(&self) -> &'static str {
        "notes/pitch detector"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice { chosen: usize::from(self.notes), options: MODES },
            },
            Setting {
                category: "",
                name: "transients",
                value: SettingValue::Choice { chosen: usize::from(self.transients), options: SWITCH },
            },
            Setting {
                category: "",
                name: "lowest",
                value: SettingValue::Whole { value: i64::from(self.lowest), least: LOWEST, most: HIGHEST },
            },
            Setting {
                category: "",
                name: "highest",
                value: SettingValue::Whole { value: i64::from(self.highest), least: LOWEST, most: HIGHEST },
            },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "mode" => changed.notes = change.choice(MODES)? == 1,
            "transients" => changed.transients = change.choice(SWITCH)? == 1,
            "lowest" => changed.lowest = change.whole(LOWEST, HIGHEST)? as u32,
            "highest" => changed.highest = change.whole(LOWEST, HIGHEST)? as u32,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::mono_audio("audio"),
            Input::decibels("threshold", -45.0).range(-90.0, 0.0),
            Input::parameter("clarity", 0.7, Combines::Adds).range(0.0, 1.0),
            Input::parameter("hold", 0.05, Combines::Adds).unit("seconds").range(0.0, 1.0),
            Input::parameter("settle", 0.04, Combines::Adds).unit("seconds").range(0.0, 0.5).used(self.notes),
            Input::parameter("sensitivity", 0.5, Combines::Adds).range(0.0, 1.0).used(self.transients),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::mono("pitch", -69.0, 58.0).sound(),
            Output::mono("gate", 0.0, 1.0).sound().giving_numbers(),
            Output::mono("velocity", 0.0, 1.0).sound(),
            Output::mono("clarity", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerInputNote
    }

    fn note_channels(&self) -> Option<usize> {
        Some(1)
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        // Each channel boxed, as its buffers are a few kilobytes.
        size_of::<DetectorModule>() + voices * (size_of::<Box<Channel>>() + size_of::<Channel>())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate;
        let (lowest, highest) = (f64::from(self.lowest.min(self.highest)), f64::from(self.highest.max(self.lowest)));
        let per = |seconds: f64| libm::exp(-1.0 / (seconds * rate)) as f32;
        let channels = (0..numbering.count)
            .map(|_| {
                Box::new(Channel {
                    tracker: PitchTracker::new(rate, lowest, highest),
                    lowest,
                    highest,
                    notes: self.notes,
                    transients: self.transients,
                    rate: rate as f32,
                    level_fall: per(0.05),
                    fast_fall: per(0.01),
                    slow: per(0.03),
                    level: 0.0,
                    fast: 0.0,
                    slow_level: 0.0,
                    loud: false,
                    armed: true,
                    since_onset: u32::MAX,
                    pitched: false,
                    recent: [None; 3],
                    semitones: 0.0,
                    clarity: 0.0,
                    number: 0,
                    open: false,
                    unpitched: 0,
                    note_pitch: 0.0,
                    away: 0,
                    age: 0,
                    young: ((1.0 / lowest + 0.01) * rate) as u32,
                    pitch: 0.0,
                    velocity: 0.0,
                })
            })
            .collect();
        Box::new(DetectorModule { channels })
    }
}

struct DetectorModule {
    channels: Vec<Box<Channel>>,
}

impl Module for DetectorModule {
    fn process(
        &mut self,
        voices: &crate::module::Voices<'_>,
        inputs: crate::module::Inputs<'_>,
        mut outputs: crate::module::Outputs<'_>,
    ) {
        for &voice in voices.sounding() {
            let audio = inputs.mono(PitchDetector::AUDIO, voice);
            let threshold = inputs.mono(PitchDetector::THRESHOLD, voice);
            let clarity = inputs.mono(PitchDetector::CLARITY_IN, voice);
            let hold = inputs.mono(PitchDetector::HOLD, voice);
            let settle = inputs.mono(PitchDetector::SETTLE, voice);
            let sensitivity = inputs.mono(PitchDetector::SENSITIVITY, voice);
            let span = audio.len();
            let mut out = [[0.0f32; crate::module::CHUNK]; 4];
            let channel = &mut self.channels[voice];
            for at in 0..span {
                let given = Given {
                    threshold: decibels(threshold[at]),
                    clarity: clarity[at],
                    hold: hold[at],
                    settle: settle[at],
                    sensitivity: sensitivity[at],
                };
                let (p, g, v, c) = channel.sample(audio[at], &given);
                (out[0][at], out[1][at], out[2][at], out[3][at]) = (p, g, v, c);
            }
            for (port, values) in out.iter().enumerate() {
                outputs.mono(port, voice).copy_from_slice(&values[..span]);
            }
        }
    }
}

/// The inputs at one sample.
struct Given {
    /// In dB: the engine gives the gain, which this is made from.
    threshold: f32,
    clarity: f32,
    hold: f32,
    settle: f32,
    sensitivity: f32,
}

fn decibels(level: f32) -> f32 {
    20.0 * libm::log10f(level.max(1e-9))
}

/// The middle of three.
fn median(a: f32, b: f32, c: f32) -> f32 {
    a.max(b).min(a.min(b).max(c))
}

struct Channel {
    tracker: PitchTracker,
    lowest: f64,
    highest: f64,
    notes: bool,
    transients: bool,
    rate: f32,
    level_fall: f32,
    fast_fall: f32,
    slow: f32,
    /// The peak follower the gate hears.
    level: f32,
    /// The transients' fast and slow followers.
    fast: f32,
    slow_level: f32,
    /// Whether the gate is open.
    loud: bool,
    armed: bool,
    since_onset: u32,
    /// The latest estimate, pitched or not, its pitch the median of the last three pitched.
    pitched: bool,
    recent: [Option<f32>; 3],
    semitones: f32,
    clarity: f32,
    /// The last note's number, and whether it still sounds.
    number: u32,
    open: bool,
    /// Samples since the sound was last loud and pitched.
    unpitched: u32,
    /// In notes mode, the note's semitone, and how many samples the sound has been away from it.
    note_pitch: f32,
    away: u32,
    /// Samples since the note began, and how long the tracker takes to hear a new pitch.
    age: u32,
    young: u32,
    pitch: f32,
    velocity: f32,
}

impl Channel {
    fn sample(&mut self, x: f32, given: &Given) -> (f32, f32, f32, f32) {
        let magnitude = x.abs();
        // The gate's follower and its edges.
        self.level = magnitude.max(self.level * self.level_fall);
        let level = decibels(self.level);
        if level > given.threshold {
            self.loud = true;
        } else if level < given.threshold - 6.0 {
            self.loud = false;
        }
        // The transients' followers.
        self.fast = magnitude.max(self.fast * self.fast_fall);
        self.slow_level = self.slow * self.slow_level + (1.0 - self.slow) * self.fast;
        self.since_onset = self.since_onset.saturating_add(1);
        let mut onset = false;
        if self.transients {
            let rise = decibels(self.fast) - decibels(self.slow_level);
            let needed = 12.0 - 9.0 * given.sensitivity.clamp(0.0, 1.0);
            if self.armed && rise > needed && self.loud && self.since_onset > (0.06 * self.rate) as u32 {
                onset = true;
                self.armed = false;
                self.since_onset = 0;
            } else if rise < needed / 2.0 {
                self.armed = true;
            }
        }
        // The tracker.
        if self.tracker.push(x) {
            let estimate = self.tracker.estimate();
            self.clarity = estimate.clarity;
            self.pitched = estimate.clarity >= given.clarity
                && estimate.frequency >= self.lowest * 0.97
                && estimate.frequency <= self.highest * 1.03;
            if self.pitched {
                let semitones = (12.0 * libm::log2(estimate.frequency / 440.0)) as f32;
                self.recent = [self.recent[1], self.recent[2], Some(semitones)];
                self.semitones = match self.recent {
                    [Some(a), Some(b), Some(c)] => median(a, b, c),
                    _ => semitones,
                };
            } else {
                self.recent = [None; 3];
            }
        }
        let sounding = self.loud && self.pitched;
        let velocity = ((level - given.threshold) / -given.threshold.min(-1.0)).clamp(0.0, 1.0);
        self.age = self.age.saturating_add(1);
        if sounding {
            self.unpitched = 0;
            if !self.open || onset {
                // From silence, or a syllable of its own.
                self.begin(velocity);
            } else if self.notes {
                if (self.semitones - self.note_pitch).abs() > 0.6 {
                    self.away += 1;
                    if self.away as f32 >= given.settle.max(0.0) * self.rate {
                        if self.age < self.young {
                            // Begun by a transient before the tracker heard the new pitch: the
                            // same note, put right.
                            self.retune();
                        } else {
                            self.begin(velocity);
                        }
                    }
                } else {
                    self.away = 0;
                }
            } else {
                self.pitch = self.semitones;
            }
        } else if self.open {
            self.unpitched = self.unpitched.saturating_add(1);
            if self.unpitched as f32 > given.hold.max(0.0) * self.rate {
                self.open = false;
            }
        }
        let gate = if self.open { self.number as f32 } else { 0.0 };
        (self.pitch, gate, self.velocity, self.clarity)
    }

    /// A new note, at the pitch heard now.
    fn begin(&mut self, velocity: f32) {
        self.number = following(self.number);
        self.open = true;
        self.age = 0;
        self.velocity = velocity;
        self.retune();
    }

    /// The note's pitch, as heard now.
    fn retune(&mut self) {
        self.away = 0;
        self.note_pitch = self.semitones.round();
        self.pitch = if self.notes { self.note_pitch } else { self.semitones };
    }
}
