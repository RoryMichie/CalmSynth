//! The spectral dispersion (the other spectral delay until 9 November 2026): every partial delayed by a time of its own, set by a curve over
//! frequency about a pivot, and nothing of the partials as they come: a sound smeared through
//! its spectrum, the lows before the highs or after, by milliseconds to a chirp or by seconds to a
//! sound spelled out a partial at a time. With transients on, an attack cuts through: when one
//! comes the partials sound as they come and the delayed ones fall away, and as it passes the
//! delayed take over again (docs/engine/partials.md, section 10.11). Named by Rory, 8 November
//! 2026.
//!
//! ```text
//! time(f) = max(0, time + slope * bent(log2(f / pivot))),   bent(d) = sign(d) |d|^curve
//! ```
//!
//! held to the longest. What comes in is taken into half the list's slots, from either half of it
//! (folded.rs). Each slot of the first half of the list is kept frame by frame and given
//! again in the second half, slot for slot, from as many frames back as its time is: a partial's
//! frequency, level, pan, number, and phase as they were. The time is worked out from the
//! frequency of what the slot gives, smoothed over 10 ms: as a resynthesis steers each bin's
//! frequency frame by frame to meet its phase, by hundreds of hertz for a frame, the bins of one
//! sine timed by their frequencies as given came back frames apart and no longer one sine.
//!
//! # Phases
//!
//! The render begins a sine that has been silent as though it had sounded at its frequency since
//! its bank began (calmsynth_dsp::additive): its frequency times the clock, plus the phase told.
//! A partial given again L frames late begins L frames later, so it is told its phase less its
//! frequency times those L frames; then it is the partial as it was, turned for turn, its every
//! frequency since given in the same order. The time is seldom a whole number of frames: the
//! whole frames are given again, and the rest, a fraction of a frame, is made up by turning the
//! phase back by its frequency times it. Where the time moves to another whole frame, a frame
//! is given twice or passed over, which the render turns the sine by or does not; the phase is
//! turned back or on by those frames' frequencies, so the partial is still exactly as it was so
//! long ago. That matters to a resynthesis's bins, which make one sine of several only by their
//! phases: the bins of one sine share its frequency, so its time, and come back one sine, though
//! on a steep slope half a frame of time a hertz apart.
//!
//! # Transients
//!
//! An attack is heard by the list's flux: the rise of each partial's level over the last 5 ms,
//! summed, against the levels now. Above 1 - sensitivity the gate opens at once, and stays open
//! for the hold after the flux falls back, then closes over the release. Open, the partials as
//! they come sound in the first half; closed, the delayed in the second; between, each at the
//! sine and cosine of a quarter turn by the gate, at their power. With transients echoed off, the
//! delay hears nothing while the gate is open, so an attack is heard once, as it came.
//!
//! # Dry at the time
//!
//! On, the partials as they came sound in the first half at the time, the delay at the pivot,
//! given again with their phases as the delayed are: so with every partial's time below the
//! time, a pivot at the top and the slope above 0, the spectrum sweeps up into the sound itself.
//! With transients on, the gate is heard at the time too, so the attack lands whole on the end of
//! its own sweep, and the gate is given out as heard. The delay keeps an attack it did not hear,
//! transients echoed off, at a whisper, and the dry is that over the whisper.
//!
//! A partial the gate turns away is never quite silenced: it is held at a whisper, 180 dB down,
//! so its sine runs on and comes back where it should be. Silenced, the render would begin it
//! again as though it had always sounded at its frequency, which a bin steered frame by frame by
//! a resynthesis never has.
//!
//! Kept for each slot, frame by frame, for the longest delay: memory for each voice is the longest
//! in frames times half the capacity, 24 bytes a slot a frame, some 18 MB at 2 seconds and 1024.
//! The voice is held while a delayed partial sounds or one may yet.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, FRAME, List, Partial, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::folded::Folded;

/// How far below a partial's level one the gate turns away is held: 180 dB.
const WHISPER: f32 = 1e-9;
/// How far back the flux looks, in seconds.
const FLUX_SPAN: f64 = 0.005;
/// How long the frequency a time is worked out from is smoothed over, in seconds.
const SMOOTHING: f32 = 0.01;

/// Partials delayed each by a time of its own, about a pivot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OtherSpectralDelay {
    /// The longest delay, in seconds: what is kept.
    pub longest: f64,
    /// Attacks pass as they come, through a gate.
    pub transients: bool,
    /// The delay hears an attack too, so it comes again delayed.
    pub echoed: bool,
    /// The partials as they came sound at the time, the delay at the pivot.
    pub dry_at_time: bool,
}

impl Default for OtherSpectralDelay {
    fn default() -> Self {
        Self { longest: 2.0, transients: false, echoed: true, dry_at_time: false }
    }
}

impl OtherSpectralDelay {
    pub const PARTIALS: usize = 0;
    pub const TIME: usize = 1;
    pub const PIVOT: usize = 2;
    pub const SLOPE: usize = 3;
    pub const CURVE: usize = 4;
    pub const SENSITIVITY: usize = 5;
    pub const HOLD: usize = 6;
    pub const RELEASE: usize = 7;

    /// Frames kept at `rate`.
    fn frames(&self, rate: f64) -> usize {
        ((self.longest * rate / FRAME as f64).ceil() as usize).max(2) + 2
    }
}

/// The delay at a frequency, in seconds.
pub fn delay_at(frequency: f32, time: f32, pivot: f32, slope: f32, curve: f32) -> f32 {
    let d = libm::log2f(frequency.abs().max(1.0) / pivot.max(1.0));
    let bent = d.signum() * d.abs().powf(curve.max(0.01));
    (time + slope * bent).max(0.0)
}

/// One slot as kept at one frame.
#[derive(Clone, Copy, Debug, Default)]
struct Kept {
    frequency: f32,
    amplitude: f32,
    pan: f32,
    phase: f32,
    number: f32,
    /// Its frequency smoothed, from when it began, to time it by.
    smooth: f32,
}

/// One way of giving the kept partials again: each slot's delay in whole frames, what its phase is
/// moved by, from when it began, and whether it sounded last frame.
struct Line {
    lag: Box<[u32]>,
    offset: Box<[f32]>,
    was: Box<[bool]>,
}

impl Line {
    fn new(half: usize) -> Self {
        Self {
            lag: vec![0; half].into_boxed_slice(),
            offset: vec![0.0; half].into_boxed_slice(),
            was: vec![false; half].into_boxed_slice(),
        }
    }

    fn memory(half: usize) -> usize {
        half * (std::mem::size_of::<u32>() + std::mem::size_of::<f32>() + std::mem::size_of::<bool>())
    }

    fn clear(&mut self) {
        self.lag.fill(0);
        self.was.fill(false);
    }

    /// The slot given again, `wanted` its time in frames by its frequency smoothed: the partial
    /// as kept, its whole frames back, and the phase it is told; none where nothing sounds.
    fn again(
        &mut self,
        ring: &Ring<'_>,
        slot: usize,
        seconds: f32,
        wanted: impl Fn(f32) -> f32,
    ) -> Option<(Kept, usize, f32)> {
        // Its time in frames by the frequency it gives, smoothed, or begun, by what it was
        // given: given again from the whole frames, the rest made up as a turn of its phase.
        let begun = !self.was[slot];
        let old = self.lag[slot] as usize;
        // Not yet begun and given nothing now, as after its partial has gone: as it was.
        let mut frames = old as f32;
        if begun {
            let given_f = ring.get(0, slot).smooth;
            if given_f != 0.0 {
                frames = wanted(given_f);
            }
        }
        let then = ring.get(if begun { frames as usize } else { old }, slot).smooth;
        if then != 0.0 {
            frames = wanted(then);
        }
        let lag = frames.floor() as usize;
        let part = frames - lag as f32;
        self.lag[slot] = lag as u32;
        let e = ring.get(lag, slot);
        let sounds = e.amplitude != 0.0;
        if sounds && begun {
            // Begun `lag` frames after it was: its phase moved back by its frequency over them.
            self.offset[slot] = (-(f64::from(e.frequency) * lag as f64 * f64::from(seconds))).rem_euclid(1.0) as f32;
        } else if sounds && lag != old {
            // Moved to another frame: the frames given twice, or passed over, as the render
            // turned or did not turn the sine by them.
            let turned: f64 = if lag > old {
                (0..(lag - old).min(ring.frames)).map(|j| f64::from(ring.get(lag - j, slot).frequency)).sum::<f64>()
            } else {
                -(1..=(old - lag).min(ring.frames)).map(|j| f64::from(ring.get(lag + j, slot).frequency)).sum::<f64>()
            };
            self.offset[slot] = (f64::from(self.offset[slot]) - turned * f64::from(seconds)).rem_euclid(1.0) as f32;
        }
        self.was[slot] = sounds;
        sounds.then(|| (e, lag, e.phase + self.offset[slot] - e.smooth * part * seconds))
    }
}

/// The kept frames, read back.
struct Ring<'a> {
    kept: &'a [Kept],
    at: usize,
    frames: usize,
    half: usize,
}

impl Ring<'_> {
    fn get(&self, back: usize, slot: usize) -> Kept {
        self.kept[((self.at + self.frames - back) % self.frames) * self.half + slot]
    }
}

struct OtherDelayUnit {
    frames: usize,
    half: usize,
    /// What comes in, taken into half its slots.
    given: Folded,
    transients: bool,
    echoed: bool,
    dry_at_time: bool,
    /// Frame after frame, each `half` slots; and each frame's share of the levels the delay
    /// heard, to tell the levels as they came for the flux.
    kept: Box<[Kept]>,
    heard: Box<[f32]>,
    /// The frame to be written next.
    at: usize,
    /// The delayed partials, and the dry at the time.
    delayed: Line,
    dry: Line,
    /// The gate, from 0 closed to 1 open, and frame by frame, to be heard at the time; how long
    /// it is held open yet, in seconds; and as given out, moved to in a line over each frame.
    gate: f32,
    gates: Box<[f32]>,
    held: f32,
    now: f32,
    step: f32,
    /// Frames since anything was given, and whether a delayed partial sounded last frame.
    quiet: usize,
    sounding: bool,
}

impl ModuleSpec for OtherSpectralDelay {
    fn name(&self) -> &'static str {
        "spectral dispersion"
    }

    fn short_name(&self) -> &'static str {
        "spectral dispersion"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "longest",
                value: SettingValue::Number { value: self.longest, unit: "seconds" },
            },
            Setting { category: "", name: "transients", value: SettingValue::Switch(self.transients) },
            Setting { category: "", name: "transients echoed", value: SettingValue::Switch(self.echoed) },
            Setting { category: "", name: "dry at the time", value: SettingValue::Switch(self.dry_at_time) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "longest" => changed.longest = change.number()?.clamp(0.05, 600.0),
            "transients" => changed.transients = change.switch()?,
            "transients echoed" => changed.echoed = change.switch()?,
            "dry at the time" => changed.dry_at_time = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let gated = self.transients;
        vec![
            Input::partials("partials"),
            Input::parameter("time", 0.1, Combines::Adds)
                .unit("seconds")
                .range(0.0, self.longest as f32)
                .depth(-0.05, 0.05),
            Input { signal: Signal::Mono, ..Input::frequency("pivot", 1000.0) }.range(20.0, 20_000.0).pitched(),
            Input::parameter("slope", 0.02, Combines::Adds)
                .unit("seconds an octave")
                .range(-1.0, 1.0)
                .depth(-0.01, 0.01),
            Input::parameter("curve", 1.0, Combines::Adds).range(0.25, 4.0).depth(-0.1, 0.1),
            Input::parameter("sensitivity", 0.7, Combines::Adds).range(0.0, 1.0).depth(-0.1, 0.1).used(gated),
            Input::parameter("hold", 0.03, Combines::Adds)
                .unit("seconds")
                .range(0.0, 1.0)
                .depth(-0.01, 0.01)
                .used(gated),
            Input::parameter("release", 0.05, Combines::Adds)
                .unit("seconds")
                .range(0.001, 2.0)
                .depth(-0.01, 0.01)
                .used(gated),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials"), Output::mono("gate", 0.0, 1.0).sound()]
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
        Some(Box::new(OtherDelayUnit {
            frames,
            half,
            given: Folded::new(capacity),
            transients: self.transients,
            echoed: self.echoed,
            dry_at_time: self.dry_at_time,
            kept: vec![Kept::default(); frames * half].into_boxed_slice(),
            heard: vec![1.0; frames].into_boxed_slice(),
            at: 0,
            delayed: Line::new(half),
            dry: Line::new(half),
            gate: 0.0,
            gates: vec![0.0; frames].into_boxed_slice(),
            held: 0.0,
            now: 0.0,
            step: 0.0,
            quiet: usize::MAX,
            sounding: false,
        }))
    }

    fn partial_unit_memory(&self, config: &EngineConfig, capacity: usize) -> usize {
        let (frames, half) = (self.frames(config.sample_rate), capacity / 2);
        std::mem::size_of::<OtherDelayUnit>()
            + Folded::memory(capacity)
            + frames * half * std::mem::size_of::<Kept>()
            + 2 * frames * std::mem::size_of::<f32>()
            + 2 * Line::memory(half)
    }
}

impl OtherDelayUnit {
    fn kept(&self, back: usize, slot: usize) -> Kept {
        self.ring().get(back, slot)
    }

    fn ring(&self) -> Ring<'_> {
        Ring { kept: &self.kept, at: self.at, frames: self.frames, half: self.half }
    }
}

impl Unit for OtherDelayUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let [time, pivot, slope, curve, sensitivity, hold, release] =
            [0, 1, 2, 3, 4, 5, 6].map(|at| context.values[at]);
        let seconds = context.seconds;
        let frames_a_second = 1.0 / seconds;
        let longest = (self.frames - 2) as f32;
        // Once the voice is let go and nothing before still holds it, what comes in is not heard.
        let given = self.given.take(context.list(), context.live);

        // The gate, by the flux over the last 5 ms against the levels now.
        if self.transients {
            let back = ((FLUX_SPAN / f64::from(seconds)).round() as usize).clamp(1, self.frames - 1);
            let share = self.heard[(self.at + self.frames - back) % self.frames];
            let (mut risen, mut total) = (0.0f32, 0.0f32);
            for slot in 0..given {
                let now = self.given.get(slot).amplitude.abs();
                let then = self.kept(back, slot).amplitude.abs() / share.max(WHISPER);
                risen += (now - then).max(0.0);
                total += now;
            }
            let flux = if total > 0.0 { risen / total } else { 0.0 };
            if flux > 1.0 - sensitivity.clamp(0.0, 1.0) {
                self.gate = 1.0;
                self.held = hold.max(0.0);
            } else if self.held > 0.0 {
                self.held -= seconds;
            } else {
                self.gate = (self.gate - seconds / release.max(0.001)).max(0.0);
            }
        }
        self.gates[self.at] = self.gate;
        let share = if self.echoed { 1.0 } else { (1.0 - self.gate).max(WHISPER) };

        // This frame kept, as the delay hears it.
        let mut gave = false;
        let row = self.at * self.half;
        let follow = 1.0 - (-seconds / SMOOTHING).exp();
        for slot in 0..self.half {
            let p = self.given.get(slot);
            gave |= p.amplitude != 0.0;
            let last = self.kept(1, slot).smooth;
            self.kept[row + slot] = if p.amplitude == 0.0 {
                Kept::default()
            } else {
                let smooth = if last == 0.0 { p.frequency } else { last + (p.frequency - last) * follow };
                Kept {
                    frequency: p.frequency,
                    amplitude: p.amplitude * share,
                    pan: p.pan,
                    phase: p.phase,
                    number: p.number,
                    smooth,
                }
            };
        }
        self.heard[self.at] = share;

        // The dry at the time, the delay at the pivot, and the gate heard there with it.
        let at_time = (time.max(0.0) * frames_a_second).clamp(0.0, longest);
        let gate = if self.dry_at_time {
            self.gates[(self.at + self.frames - at_time as usize) % self.frames]
        } else {
            self.gate
        };
        let quarter = std::f32::consts::FRAC_PI_2 * gate;
        let (dry, wet) = if self.transients {
            (quarter.sin(), quarter.cos())
        } else {
            (if self.dry_at_time { 1.0 } else { 0.0 }, 1.0)
        };
        self.step = (gate - self.now) / FRAME as f32;

        let mut top = 0;
        let mut dry_top = 0;
        let wanted = |f: f32| (delay_at(f, time, pivot, slope, curve) * frames_a_second).clamp(0.0, longest);
        let ring = Ring { kept: &self.kept, at: self.at, frames: self.frames, half: self.half };
        for slot in 0..self.half {
            let delayed = match self.delayed.again(&ring, slot, seconds, wanted) {
                Some((e, _, phase)) => {
                    top = slot + 1;
                    Partial {
                        frequency: e.frequency,
                        amplitude: e.amplitude * wet.max(WHISPER),
                        pan: e.pan,
                        phase,
                        number: e.number.max(1.0),
                    }
                }
                None => Partial::default(),
            };
            out.set(self.half + slot, delayed);
            let p = if self.dry_at_time {
                match self.dry.again(&ring, slot, seconds, |_| at_time) {
                    Some((e, lag, phase)) => {
                        dry_top = slot + 1;
                        // As it came: kept at the share the delay heard it at.
                        let came = e.amplitude / self.heard[(self.at + self.frames - lag) % self.frames];
                        Partial {
                            frequency: e.frequency,
                            amplitude: came * dry.max(WHISPER),
                            pan: e.pan,
                            phase,
                            number: e.number.max(1.0),
                        }
                    }
                    None => Partial::default(),
                }
            } else if slot < given && self.transients {
                dry_top = slot + 1;
                let mut p = self.given.get(slot);
                p.amplitude *= dry.max(WHISPER);
                p
            } else {
                Partial::default()
            };
            out.set(slot, p);
        }
        self.at = (self.at + 1) % self.frames;
        self.quiet = if gave { 0 } else { self.quiet.saturating_add(1) };
        self.sounding = top > 0 || dry_top > 0;
        out.len = if top > 0 { self.half + top } else { dry_top };
    }

    fn sample(&mut self, _: &[f32], out: &mut [f32]) {
        self.now += self.step;
        out[0] = self.now;
    }

    fn note_on(&mut self, first: bool) {
        if first {
            self.kept.fill(Kept::default());
            self.heard.fill(1.0);
            self.given.clear();
            self.at = 0;
            self.delayed.clear();
            self.dry.clear();
            self.gate = 0.0;
            self.gates.fill(0.0);
            self.held = 0.0;
            self.sounding = false;
        }
    }

    /// Held while a delayed partial sounds or one may yet, as the spectral delay is.
    fn holds(&self) -> bool {
        self.sounding || self.quiet < self.frames
    }
}
