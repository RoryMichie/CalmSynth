//! The magnet: every chosen partial drawn towards the nearest of a list of targets, by the
//! strength, from where it was at 0 to on its target at 1 (docs/engine/partials.md, section 10.5).
//! Useful for fixed frequencies whatever the note, for a spectrum quantized to a chord or a scale,
//! and for parts of a spectrum squeezed through the eye of a needle.
//!
//! * **Targets:** a list, comma-separated: semitones above the fundamental, "7s" or "-12s"; hertz,
//!   "440h"; and "every 12s", repeating every target in semitones above and below at that
//!   interval, so "0s, 4s, 7s, every 12s" is a major chord in every octave.
//! * **The fundamental:** the note's pitch, or the frequency of partial 1 as it comes, the note's
//!   where there is none: seen whether or not partial 1 is chosen.
//! * **In pitch:** the nearest target is nearest in pitch, so the boundary between targets at 100
//!   and 200 Hz is at sqrt(100 * 200) = 141.4 Hz, not 150; and a partial moves evenly in pitch,
//!
//!   ```text
//!   pull      = strength * chosen * (1 inside the reach, falling to 0 a semitone beyond it)
//!   frequency = f * (target / f)^pull
//!   ```
//!
//! * **Fusing,** with normalize on, as unless set: partials drawn to one target sum, once there,
//!   to whatever their phases on arriving make of them, anywhere from silence to all their levels
//!   added, and so from note to note. Their power on average is the sum of theirs, so over the
//!   last tenth of the pull each hands its power to the loudest drawn to the same target, and at
//!   a full pull they are one partial at sqrt(sum of a^2), that power exactly:
//!
//!   ```text
//!   u          = (pull - 0.9) / 0.1, held from 0 to 1
//!   each other = a * sqrt(1 - u)
//!   the loudest = sqrt(a^2 + sum over the others of u a^2)
//!   ```
//!
//!   With it off they are left to their phases.
//!
//! Its cost is a binary search among the targets and the render's sine and cosine for each
//! partial it moves; with fusing, a sort of the partials drawn far enough.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::partials::{Context, List, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::choose::Choose;

/// The most targets heard at once, repeats and all.
pub const MOST_TARGETS: usize = 1024;

/// From where the fundamental is taken.
pub const FUNDAMENTALS: &[&str] = &["note", "partial 1"];

/// A reach this many semitones or more draws from anywhere.
const UNBOUNDED: f32 = 96.0;
/// Where fusing begins, as a share of the pull.
const FUSING: f32 = 0.9;

/// A list of targets, as typed and as read.
#[derive(Clone, Debug, PartialEq)]
pub struct Targets {
    pub text: String,
    /// In semitones above the fundamental.
    pub semitones: Vec<f32>,
    /// In hertz.
    pub hertz: Vec<f32>,
    /// The interval the targets in semitones repeat at, where they do.
    pub every: Option<f32>,
}

impl Targets {
    /// The targets a list names, or nothing where a part of it cannot be read or it has none.
    pub fn parse(text: &str) -> Option<Self> {
        let mut targets = Self { text: text.trim().to_string(), semitones: Vec::new(), hertz: Vec::new(), every: None };
        for part in text.split(',').map(str::trim).filter(|part| !part.is_empty()) {
            let part = part.to_ascii_lowercase();
            if let Some(rest) = part.strip_prefix("every") {
                let rest = rest.trim();
                let interval: f32 = rest.strip_suffix('s').unwrap_or(rest).trim().parse().ok()?;
                (interval > 0.0).then_some(())?;
                targets.every = Some(interval);
            } else if let Some(number) = part.strip_suffix("hz").or_else(|| part.strip_suffix('h')) {
                let hertz: f32 = number.trim().parse().ok()?;
                (hertz > 0.0).then_some(())?;
                targets.hertz.push(hertz);
            } else if let Some(number) = part.strip_suffix('s') {
                targets.semitones.push(number.trim().parse().ok()?);
            } else {
                return None;
            }
        }
        (!targets.semitones.is_empty() || !targets.hertz.is_empty()).then_some(targets)
    }
}

/// Partials drawn to targets.
#[derive(Clone, Debug, PartialEq)]
pub struct Magnet {
    pub targets: Targets,
    /// The fundamental from partial 1, not the note.
    pub from_partial: bool,
    pub normalize: bool,
    pub choose: Choose,
}

impl Default for Magnet {
    fn default() -> Self {
        Self {
            targets: Targets::parse("0s, 7s, every 12s").expect("a list"),
            from_partial: false,
            normalize: true,
            choose: Choose::default(),
        }
    }
}

impl Magnet {
    pub const PARTIALS: usize = 0;
    pub const STRENGTH: usize = 1;
    pub const REACH: usize = 2;
}

struct MagnetUnit {
    spec: Magnet,
    /// Half the rate: no target is placed above twice it.
    nyquist: f32,
    /// The targets heard this frame, as log2 hertz, rising.
    targets: Vec<f32>,
    /// Each slot's share of fusing, and the partials fusing, each its target and slot.
    fusing: Box<[f32]>,
    drawn: Vec<(u32, u32)>,
}

impl ModuleSpec for Magnet {
    fn name(&self) -> &'static str {
        "additive/magnet"
    }

    fn short_name(&self) -> &'static str {
        "magnet"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting { category: "", name: "targets", value: SettingValue::Text { text: self.targets.text.clone() } },
            Setting {
                category: "",
                name: "fundamental",
                value: SettingValue::Choice { chosen: usize::from(self.from_partial), options: FUNDAMENTALS },
            },
            Setting { category: "", name: "normalize", value: SettingValue::Switch(self.normalize) },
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
            "targets" => changed.targets = Targets::parse(change.text()?).ok_or(EditError::OutOfRange)?,
            "fundamental" => changed.from_partial = change.choice(FUNDAMENTALS)? == 1,
            "normalize" => changed.normalize = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::partials("partials"),
            Input::parameter("strength", 1.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("reach", UNBOUNDED, Combines::Adds)
                .unit("semitones")
                .range(0.0, UNBOUNDED)
                .depth(-1.0, 1.0),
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

    fn partial_unit(&self, config: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(MagnetUnit {
            spec: self.clone(),
            nyquist: (0.5 * config.sample_rate) as f32,
            targets: Vec::with_capacity(MOST_TARGETS),
            fusing: vec![0.0; capacity].into_boxed_slice(),
            drawn: Vec::with_capacity(capacity),
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        std::mem::size_of::<MagnetUnit>()
            + MOST_TARGETS * std::mem::size_of::<f32>()
            + capacity * (std::mem::size_of::<f32>() + std::mem::size_of::<(u32, u32)>())
            + self.choose.memory()
    }
}

impl MagnetUnit {
    /// The targets about `fundamental`, as log2 hertz, rising, from 10 Hz to twice half the rate.
    fn place(&mut self, fundamental: f32) {
        self.targets.clear();
        let targets = &self.spec.targets;
        let (low, high) = (libm::log2f(10.0), libm::log2f(2.0 * self.nyquist));
        let root = libm::log2f(fundamental.max(1e-3));
        let mut push = |log: f32| {
            if (low..=high).contains(&log) && self.targets.len() < MOST_TARGETS {
                self.targets.push(log);
            }
        };
        for &semitones in &targets.semitones {
            let at = root + semitones / 12.0;
            match targets.every {
                Some(every) => {
                    let step = every / 12.0;
                    let first = ((low - at) / step).ceil() as i32;
                    let last = ((high - at) / step).floor() as i32;
                    for k in first..=last {
                        push(at + k as f32 * step);
                    }
                }
                None => push(at),
            }
        }
        for &hertz in &targets.hertz {
            push(libm::log2f(hertz));
        }
        self.targets.sort_unstable_by(f32::total_cmp);
    }

    /// The target nearest `log`, in pitch, by its place.
    fn nearest(&self, log: f32) -> Option<usize> {
        let above = self.targets.partition_point(|&t| t < log);
        match (above.checked_sub(1), (above < self.targets.len()).then_some(above)) {
            (Some(below), Some(above)) => {
                Some(if log - self.targets[below] <= self.targets[above] - log { below } else { above })
            }
            (Some(below), None) => Some(below),
            (None, above) => above,
        }
    }
}

impl Unit for MagnetUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let heard = context.list();
        let [strength, reach, from, to, edge] = [0, 1, 2, 3, 4].map(|at| context.values[at]);
        let strength = strength.clamp(0.0, 1.0);
        let note = context.note.frequency as f32;
        let fundamental = if self.spec.from_partial {
            (0..heard.len)
                .find(|&at| heard.number[at] == 1.0 && heard.amplitude[at] != 0.0)
                .map_or(note, |at| heard.frequency[at].abs())
        } else {
            note
        };
        self.place(fundamental);
        self.drawn.clear();
        for at in 0..heard.len {
            let p = heard.get(at);
            out.set(at, p);
            self.fusing[at] = 0.0;
            if p.empty() || p.frequency == 0.0 || strength <= 0.0 {
                continue;
            }
            let log = libm::log2f(p.frequency.abs());
            let Some(target) = self.nearest(log) else { continue };
            let semitones = 12.0 * (self.targets[target] - log).abs();
            let within = if reach >= UNBOUNDED { 1.0 } else { (1.0 - (semitones - reach.max(0.0))).clamp(0.0, 1.0) };
            let pull = strength * within * self.spec.choose.weight(&p, from, to, edge);
            if pull <= 0.0 {
                continue;
            }
            let moved = libm::exp2f(log + (self.targets[target] - log) * pull);
            out.frequency[at] = moved.copysign(p.frequency);
            if self.spec.normalize && pull > FUSING {
                self.fusing[at] = ((pull - FUSING) / (1.0 - FUSING)).min(1.0);
                self.drawn.push((target as u32, at as u32));
            }
        }
        // Each target's partials drawn far enough, the loudest taking the others' power.
        self.drawn.sort_unstable();
        let mut start = 0;
        while start < self.drawn.len() {
            let target = self.drawn[start].0;
            let end = start + self.drawn[start..].iter().take_while(|(t, _)| *t == target).count();
            let group = &self.drawn[start..end];
            let loudest = group
                .iter()
                .map(|&(_, at)| at as usize)
                .max_by(|&a, &b| out.amplitude[a].abs().total_cmp(&out.amplitude[b].abs()).then(b.cmp(&a)))
                .expect("a group has a partial");
            let mut taken = 0.0;
            for &(_, at) in group {
                let at = at as usize;
                if at != loudest {
                    let (a, u) = (out.amplitude[at], self.fusing[at]);
                    taken += u * a * a;
                    out.amplitude[at] = a * (1.0 - u).sqrt();
                }
            }
            let a = out.amplitude[loudest];
            out.amplitude[loudest] = (a * a + taken).sqrt().copysign(a);
            start = end;
        }
        out.len = heard.len;
    }
}
