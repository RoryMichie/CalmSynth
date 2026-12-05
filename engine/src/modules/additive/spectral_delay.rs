//! The spectral echo (the spectral delay until 9 November 2026): each partial heard again some time after it was given, the time its own,
//! set by a curve over frequency, with feedback: echoes that fall through the spectrum, the highs
//! first and the lows after, or the other way (docs/engine/partials.md, section 10.9).
//!
//! ```text
//! time(f) = time * 2^(tilt * log2(f / 1000 Hz)),   held from a frame to the longest
//! ```
//!
//! What comes in is taken into half the list's slots, from either half of it (folded.rs).
//! The partials pass as they came in the first half of the list, and their echoes follow in the
//! second, slot for slot, each echo at the frequency, level, and number its partial had when it
//! was heard, times the mix; so the list keeps half its capacity of partials, and an echo of a
//! partial that has since moved sounds where it was. What is kept for each slot every frame is the
//! partial, or with feedback its echo at the feedback where that is louder, the two at their power
//! together and the louder's frequency where both sound. Read between frames, the level in a line.
//!
//! With dry at the time on, the partials as they came sound in the first half not at once but at
//! the time, the delay at 1 kHz, whatever their frequency, once, with no feedback: the echoes
//! of those with a shorter time lead up to them. Kept again for it, as the delay keeps the louder
//! of a partial and its echo: twice the memory.
//!
//! Kept for each slot, frame by frame, for the longest delay: memory for each voice is the longest
//! in frames times half the capacity, 12 bytes a slot a frame, some 18 MB at 4 seconds and 1024.
//! The voice is held while an echo sounds or one may yet: until the longest delay has passed since
//! anything was heard, as the string holds by its sound.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::partials::{Context, FRAME, List, Partial, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::folded::{Folded, SILENT};

/// Where the time is as set, in hertz.
const PIVOT: f32 = 1000.0;

/// Partials echoed, each after a time of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectralDelay {
    /// The longest delay, in seconds: what is kept.
    pub longest: f64,
    /// The partials as they came sound at the time, the delay at 1 kHz.
    pub dry_at_time: bool,
}

impl Default for SpectralDelay {
    fn default() -> Self {
        Self { longest: 4.0, dry_at_time: false }
    }
}

impl SpectralDelay {
    pub const PARTIALS: usize = 0;
    pub const TIME: usize = 1;
    pub const TILT: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const MIX: usize = 4;

    /// Frames kept at `rate`.
    fn frames(&self, rate: f64) -> usize {
        ((self.longest * rate / FRAME as f64).ceil() as usize).max(2) + 2
    }
}

/// One slot as kept at one frame.
#[derive(Clone, Copy, Debug, Default)]
struct Kept {
    frequency: f32,
    amplitude: f32,
    number: f32,
}

struct DelayUnit {
    frames: usize,
    half: usize,
    /// What comes in, taken into half its slots.
    given: Folded,
    /// Frame after frame, each `half` slots; and the partials as they came, with dry at the
    /// time, else none.
    kept: Box<[Kept]>,
    dry: Box<[Kept]>,
    /// Each slot's frequency when it was last given a partial: its time once nothing is given.
    last: Box<[f32]>,
    /// The frame to be written next.
    at: usize,
    /// Frames since anything was given, and whether an echo sounded last frame.
    quiet: usize,
    sounding: bool,
}

impl ModuleSpec for SpectralDelay {
    fn name(&self) -> &'static str {
        "spectral echo"
    }

    fn short_name(&self) -> &'static str {
        "spectral echo"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "longest",
                value: SettingValue::Number { value: self.longest, unit: "seconds" },
            },
            Setting { category: "", name: "dry at the time", value: SettingValue::Switch(self.dry_at_time) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "longest" => changed.longest = change.number()?.clamp(0.05, 600.0),
            "dry at the time" => changed.dry_at_time = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::partials("partials"),
            Input::parameter("time", 0.3, Combines::Adds)
                .unit("seconds")
                .range(0.0, self.longest as f32)
                .depth(-0.05, 0.05),
            Input::parameter("tilt", -0.5, Combines::Adds).range(-2.0, 2.0).depth(-0.1, 0.1),
            Input::parameter("feedback", 0.5, Combines::Adds).range(0.0, 0.99),
            Input::parameter("mix", 0.7, Combines::Adds).range(0.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, config: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        let (frames, half) = (self.frames(config.sample_rate), capacity / 2);
        Some(Box::new(DelayUnit {
            frames,
            half,
            given: Folded::new(capacity),
            kept: vec![Kept::default(); frames * half].into_boxed_slice(),
            dry: vec![Kept::default(); if self.dry_at_time { frames * half } else { 0 }].into_boxed_slice(),
            last: vec![0.0; half].into_boxed_slice(),
            at: 0,
            quiet: usize::MAX,
            sounding: false,
        }))
    }

    fn partial_unit_memory(&self, config: &EngineConfig, capacity: usize) -> usize {
        std::mem::size_of::<DelayUnit>()
            + Folded::memory(capacity)
            + if self.dry_at_time { 2 } else { 1 }
                * self.frames(config.sample_rate)
                * (capacity / 2)
                * std::mem::size_of::<Kept>()
            + (capacity / 2) * std::mem::size_of::<f32>()
    }
}

impl DelayUnit {
    fn kept(&self, frame: usize, slot: usize) -> Kept {
        self.kept[frame * self.half + slot]
    }
}

impl Unit for DelayUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let [time, tilt, feedback, mix] = [0, 1, 2, 3].map(|at| context.values[at]);
        let (feedback, mix) = (feedback.clamp(0.0, 0.99), mix.clamp(0.0, 1.0));
        let frames_a_second = 1.0 / context.seconds;
        let longest = (self.frames - 2) as f32;
        // Once the voice is let go and nothing before still holds it, what comes in is not heard.
        let given = self.given.take(context.list(), context.live);
        let at_time = time.max(0.0) * frames_a_second;
        let at_time = if self.dry.is_empty() { None } else { Some(at_time.clamp(0.0, longest)) };
        let mut gave = false;
        let mut top = 0;
        let mut dry_top = 0;
        for slot in 0..self.half {
            let p = self.given.get(slot);
            // Given is heard: a partial at no level, as envelopes leave one, is nothing.
            gave |= p.amplitude.abs() >= SILENT;
            // The time by the partial's frequency, or where it has none, the last it was given:
            // a partial gone, or not heard once the key is up, echoes at the time it had.
            if !p.empty() {
                self.last[slot] = p.frequency;
            }
            let f = self.last[slot].abs().max(1.0);
            let seconds = time.max(0.0) * libm::exp2f(tilt * libm::log2f(f / PIVOT));
            let delay = (seconds * frames_a_second).clamp(1.0, longest);
            let whole = delay.floor();
            let share = delay - whole;
            let newer = self.kept((self.at + self.frames - whole as usize) % self.frames, slot);
            let older = self.kept((self.at + self.frames - whole as usize - 1) % self.frames, slot);
            let echoed = Kept {
                frequency: if share < 0.5 { newer.frequency } else { older.frequency },
                amplitude: newer.amplitude + (older.amplitude - newer.amplitude) * share,
                number: if share < 0.5 { newer.number } else { older.number },
            };
            // What is kept: the partial and its echo fed back, the louder's frequency.
            let back = feedback * echoed.amplitude;
            let keep = if p.empty() || back.abs() > p.amplitude.abs() {
                Kept { amplitude: back, ..echoed }
            } else {
                let both = (p.amplitude * p.amplitude + back * back).sqrt().copysign(p.amplitude);
                Kept {
                    frequency: p.frequency,
                    amplitude: if back == 0.0 { p.amplitude } else { both },
                    number: p.number,
                }
            };
            self.kept[self.at * self.half + slot] = if keep.amplitude.abs() < SILENT { Kept::default() } else { keep };
            if let Some(delay) = at_time {
                // As it came, at the time: kept, then read back between frames as the echoes are.
                self.dry[self.at * self.half + slot] = if p.amplitude.abs() < SILENT {
                    Kept::default()
                } else {
                    Kept { frequency: p.frequency, amplitude: p.amplitude, number: p.number }
                };
                let whole = delay.floor();
                let share = delay - whole;
                let newer = self.dry[((self.at + self.frames - whole as usize) % self.frames) * self.half + slot];
                let older = self.dry[((self.at + self.frames - whole as usize - 1) % self.frames) * self.half + slot];
                let amplitude = newer.amplitude + (older.amplitude - newer.amplitude) * share;
                let nearer = if share < 0.5 { newer } else { older };
                out.set(
                    slot,
                    if amplitude.abs() < SILENT {
                        Partial::default()
                    } else {
                        dry_top = slot + 1;
                        Partial {
                            frequency: nearer.frequency,
                            amplitude,
                            pan: p.pan,
                            phase: 0.0,
                            number: nearer.number.max(1.0),
                        }
                    },
                );
            } else if slot < given {
                dry_top = slot + 1;
                out.set(slot, p);
            } else {
                out.set(slot, Partial::default());
            }
            let wet = echoed.amplitude * mix;
            let echo = if wet.abs() < SILENT {
                Partial::default()
            } else {
                top = slot + 1;
                Partial {
                    frequency: echoed.frequency,
                    amplitude: wet,
                    pan: p.pan,
                    phase: 0.0,
                    number: echoed.number.max(1.0),
                }
            };
            out.set(self.half + slot, echo);
        }
        self.at = (self.at + 1) % self.frames;
        self.quiet = if gave { 0 } else { self.quiet.saturating_add(1) };
        self.sounding = top > 0 || dry_top > 0;
        out.len = if top > 0 { self.half + top } else { dry_top };
    }

    fn note_on(&mut self, first: bool) {
        if first {
            self.kept.fill(Kept::default());
            self.dry.fill(Kept::default());
            self.given.clear();
            self.last.fill(0.0);
            self.at = 0;
            self.sounding = false;
        }
    }

    /// Held while an echo sounds or one may yet, by a count of frames since anything was heard,
    /// as the string holds by its sound (docs/engine/voices.md, section 4): so a source that
    /// gives on after its key, with no envelope to end it, is held as long.
    fn holds(&self) -> bool {
        self.sounding || self.quiet < self.frames
    }
}
