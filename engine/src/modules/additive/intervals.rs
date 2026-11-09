//! The intervals: partials copied at intervals, as chords or as particles.
//!
//! The intervals are a list of semitones, "0, 7, 12, 19", decimals for what lies between, up to 8
//! of them from -48 to 48. A copy at an interval of s semitones is at 2^(s / 12) times the
//! partial's frequency, its number, pan, and phase the partial's.
//!
//! * **chord:** every chosen partial is copied at every interval, all the time: so a voice plays
//!   an octave and a fifth, or a whole chord, through whatever comes after as one spectrum. A copy
//!   at 0 semitones is the partial at the dry level; every other copy is at the copies' level. With
//!   no 0 in the list, a chosen partial is only its copies: "-1" alone moves it down a semitone. Each
//!   partial's copies take slots of their own, so a list keeps 1024 / n partials for n intervals.
//!   A partial not chosen is kept whole in its first slot, its other copies silent.
//! * **particles:** copies come and go: each a single chosen partial, drawn at random, moved to an
//!   interval drawn from the list, placed at random within the spread, and sounding for about the
//!   duration (drawn between 0.75 and 1.25 times it) under a window, sin^2 of pi times how far
//!   through it is, so it swells and fades with no edge. The density is how many begin a second,
//!   up to 64 sounding at once; the list's own partials sound as they came, at their own level.
//!   A particle follows its partial as it lives, its frequency, level, and pan moving with it, so a
//!   partial dying under an envelope takes its particles with it. Each note draws afresh, from its
//!   own random value, so a rendering is the same every time. The chosen partials as they came are at
//!   the dry level, so at 0 only their particles sound.
//!
//! Particles sit in the list's last 64 slots, and a list given to it is kept to the slots below.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::partials::{Context, List, Partial, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::choose::Choose;

/// The most intervals.
pub const MOST_INTERVALS: usize = 8;
/// The most particles sounding at once.
pub const MOST_PARTICLES: usize = 64;

/// Chords or particles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntervalMode {
    Chord,
    Particles,
}

const MODES: [IntervalMode; 2] = [IntervalMode::Chord, IntervalMode::Particles];
const MODE_NAMES: &[&str] = &["chord", "particles"];

/// A list of intervals, as typed and as semitones.
#[derive(Clone, Debug, PartialEq)]
pub struct IntervalList {
    pub text: String,
    pub semitones: Vec<f32>,
}

impl IntervalList {
    /// The intervals a list names, or nothing where it cannot be read or holds none or too many.
    pub fn parse(text: &str) -> Option<Self> {
        let semitones: Vec<f32> = text
            .split(',')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(|part| part.parse::<f32>().ok().filter(|s| s.is_finite() && (-48.0..=48.0).contains(s)))
            .collect::<Option<_>>()?;
        (!semitones.is_empty() && semitones.len() <= MOST_INTERVALS)
            .then(|| Self { text: text.trim().to_string(), semitones })
    }
}

/// Partials copied at intervals.
#[derive(Clone, Debug, PartialEq)]
pub struct Intervals {
    pub mode: IntervalMode,
    pub intervals: IntervalList,
    pub choose: Choose,
    /// In chord mode, a partial none of whose copies can sound, at or above half the rate, takes no slots.
    pub skip_unheard: bool,
}

impl Default for Intervals {
    fn default() -> Self {
        Self {
            mode: IntervalMode::Chord,
            intervals: IntervalList::parse("0, 7, 12").expect("a list"),
            choose: Choose::default(),
            skip_unheard: true,
        }
    }
}

impl Intervals {
    pub const PARTIALS: usize = 0;
    pub const LEVEL: usize = 1;
    pub const DENSITY: usize = 2;
    pub const DURATION: usize = 3;
    pub const SPREAD: usize = 4;
    /// The chosen partials as they came, as a share of their level (Rory, 8 November 2026: "make
    /// it remove the dry partials rather than keep them there alongside the ones it added").
    pub const DRY: usize = 5;
}

/// A particle: which slot it copies, its ratio, where it is placed, its phase, and how far it is
/// through how long it lasts.
#[derive(Clone, Copy, Debug, Default)]
struct Particle {
    from: usize,
    ratio: f32,
    pan: f32,
    phase: f32,
    age: f32,
    lasts: f32,
}

struct IntervalsUnit {
    mode: IntervalMode,
    ratios: [f32; MOST_INTERVALS],
    unison: [bool; MOST_INTERVALS],
    count: usize,
    choose: Choose,
    unheard: f32,
    particles: [Option<Particle>; MOST_PARTICLES],
    owed: f32,
    seed: u64,
    draws: u64,
    fresh: bool,
}

impl IntervalsUnit {
    /// A number from 0 to 1, the next of this note's.
    fn draw(&mut self) -> f32 {
        self.draws += 1;
        let mut z = (self.seed ^ self.draws.wrapping_mul(0xD1B5_4A32_D192_ED03)).wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 40) as f32 / (1u64 << 24) as f32
    }
}

impl ModuleSpec for Intervals {
    fn name(&self) -> &'static str {
        "additive/intervals"
    }

    fn short_name(&self) -> &'static str {
        "intervals"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice {
                    chosen: MODES.iter().position(|&m| m == self.mode).unwrap_or(0),
                    options: MODE_NAMES,
                },
            },
            Setting {
                category: "",
                name: "intervals",
                value: SettingValue::Text { text: self.intervals.text.clone() },
            },
            Setting { category: "", name: "skip unheard", value: SettingValue::Switch(self.skip_unheard) },
        ];
        settings.extend(self.choose.settings());
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        self.choose.unused()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        if let Some(choose) = self.choose.with(name, change) {
            return Ok(Arc::new(Self { choose: choose?, ..self.clone() }));
        }
        let mut changed = self.clone();
        match name {
            "mode" => changed.mode = MODES[change.choice(MODE_NAMES)?],
            "intervals" => changed.intervals = IntervalList::parse(change.text()?).ok_or(EditError::OutOfRange)?,
            "skip unheard" => changed.skip_unheard = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let particles = self.mode == IntervalMode::Particles;
        let mut inputs = vec![
            Input::partials("partials"),
            Input::parameter("level", 0.5, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("density", 20.0, Combines::Adds)
                .unit("Hz")
                .range(0.0, 400.0)
                .depth(-5.0, 5.0)
                .used(particles),
            Input::parameter("duration", 0.08, Combines::Adds)
                .unit("seconds")
                .range(0.005, 2.0)
                .depth(-0.02, 0.02)
                .used(particles),
            Input::parameter("spread", 0.5, Combines::Adds).range(0.0, 1.0).used(particles),
            Input::parameter("dry", 1.0, Combines::Multiplies).range(0.0, 2.0),
        ];
        inputs.extend(self.choose.inputs());
        inputs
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

    fn partial_unit(&self, config: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        let mut ratios = [1.0; MOST_INTERVALS];
        let mut unison = [false; MOST_INTERVALS];
        for (at, &semitones) in self.intervals.semitones.iter().enumerate() {
            ratios[at] = libm::exp2f(semitones / 12.0);
            unison[at] = semitones == 0.0;
        }
        Some(Box::new(IntervalsUnit {
            mode: self.mode,
            ratios,
            unison,
            count: self.intervals.semitones.len(),
            choose: self.choose.clone(),
            unheard: crate::partials::unheard(config, self.skip_unheard),
            particles: [None; MOST_PARTICLES],
            owed: 0.0,
            seed: 0,
            draws: 0,
            fresh: true,
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<IntervalsUnit>() + self.choose.memory()
    }
}

impl IntervalsUnit {
    fn chord(&mut self, context: &Context<'_>, out: &mut List) {
        let heard = context.list();
        let [level, dry, from, to, edge] = [0, 4, 5, 6, 7].map(|at| context.values[at]);
        let n = self.count;
        let room = out.capacity() / n;
        // The lowest copy's share of its partial's frequency, the partial itself where it is lower.
        let lowest = self.ratios[..n].iter().fold(1.0f32, |a, &b| a.min(b));
        let mut kept = 0;
        for at in 0..heard.len {
            if kept == room {
                break;
            }
            let p = heard.get(at);
            if p.frequency.abs() * lowest >= self.unheard {
                continue;
            }
            let first = kept * n;
            kept += 1;
            if p.empty() {
                for copy in 0..n {
                    out.set(first + copy, Partial::default());
                }
                continue;
            }
            let chosen = self.choose.weight(&p, from, to, edge);
            for copy in 0..n {
                let copied = Partial {
                    frequency: p.frequency * self.ratios[copy],
                    amplitude: if self.unison[copy] { p.amplitude * dry } else { p.amplitude * level },
                    ..p
                };
                let alone = if copy == 0 { p } else { Partial { amplitude: 0.0, ..p } };
                out.set(first + copy, alone.towards(copied, chosen));
            }
        }
        out.len = kept * n;
    }

    fn particles(&mut self, context: &Context<'_>, out: &mut List) {
        let heard = context.list();
        let [level, density, duration, spread, dry, from, to, edge] =
            [0, 1, 2, 3, 4, 5, 6, 7].map(|at| context.values[at]);
        if self.fresh {
            self.fresh = false;
            self.seed = u64::from(context.note.random.to_bits()) << 32 | u64::from(context.note.random_2.to_bits());
            self.draws = 0;
            self.owed = 0.0;
            self.particles = [None; MOST_PARTICLES];
        }
        // The list's own partials as they came, the chosen at the dry level, below the particles'
        // slots.
        let base = out.capacity() - MOST_PARTICLES;
        let kept = heard.len.min(base);
        for at in 0..kept {
            let mut p = heard.get(at);
            let chosen = self.choose.weight(&p, from, to, edge);
            p.amplitude *= 1.0 - chosen + chosen * dry;
            out.set(at, p);
        }
        for at in kept..base {
            out.set(at, Partial::default());
        }
        // New particles, each from a chosen partial that sounds, drawn at most four times.
        self.owed += density.max(0.0) * context.seconds;
        while self.owed >= 1.0 {
            self.owed -= 1.0;
            let Some(free) = self.particles.iter().position(Option::is_none) else { break };
            let mut found = None;
            for _ in 0..4 {
                if kept == 0 {
                    break;
                }
                let at = ((self.draw() * kept as f32) as usize).min(kept - 1);
                let p = heard.get(at);
                if !p.empty() && p.amplitude != 0.0 && self.draw() < self.choose.weight(&p, from, to, edge) {
                    found = Some(at);
                    break;
                }
            }
            let Some(at) = found else { continue };
            let interval = ((self.draw() * self.count as f32) as usize).min(self.count - 1);
            let particle = Particle {
                from: at,
                ratio: self.ratios[interval],
                pan: spread * (2.0 * self.draw() - 1.0),
                phase: self.draw(),
                age: 0.0,
                lasts: duration.max(0.001) * (0.75 + 0.5 * self.draw()),
            };
            self.particles[free] = Some(particle);
        }
        for (place, slot) in self.particles.iter_mut().enumerate() {
            let at = base + place;
            let Some(particle) = slot else {
                out.set(at, Partial::default());
                continue;
            };
            let p = heard.get(particle.from);
            let through = (particle.age / particle.lasts).min(1.0);
            let window = libm::sinf(std::f32::consts::PI * through);
            out.set(
                at,
                Partial {
                    frequency: p.frequency * particle.ratio,
                    amplitude: p.amplitude * level * window * window,
                    pan: (p.pan + particle.pan).clamp(-1.0, 1.0),
                    phase: p.phase + particle.phase,
                    number: p.number,
                },
            );
            particle.age += context.seconds;
            if particle.age >= particle.lasts {
                *slot = None;
            }
        }
        out.len = out.capacity();
    }
}

impl Unit for IntervalsUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        match self.mode {
            IntervalMode::Chord => self.chord(context, out),
            IntervalMode::Particles => self.particles(context, out),
        }
    }

    fn note_on(&mut self, _: bool) {
        self.fresh = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_reads_semitones_and_refuses_the_rest() {
        assert_eq!(IntervalList::parse("0, 7, 12").unwrap().semitones, [0.0, 7.0, 12.0]);
        assert_eq!(IntervalList::parse("-12, 3.5").unwrap().semitones, [-12.0, 3.5]);
        assert!(IntervalList::parse("").is_none());
        assert!(IntervalList::parse("0, fifth").is_none());
        assert!(IntervalList::parse("60").is_none());
        assert!(IntervalList::parse("0,1,2,3,4,5,6,7,8").is_none());
    }
}
