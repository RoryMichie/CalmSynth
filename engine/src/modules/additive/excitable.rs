//! The auto morph (the excitable morph until 9 November 2026): a morph from a to b moved by how excited it is, and what excites it is
//! itself partials (docs/engine/partials.md, section 10.6). Least excited and most excited say what
//! excitement means; the probe is measured against them, a where nothing comes to it. So "least
//! excited by a sine and most by a square", or one branch of a parallel chain into a and another
//! into least excited.
//!
//! Excitement, d the distance from the probe to each:
//!
//! ```text
//! excitement = d_least / (d_least + d_most),   0 where both are 0
//! ```
//!
//! which is exactly x where the probe is x of the way from least to most, and between 0 and 1
//! wherever it is. Each list is heard as its levels in dB below its own loudest, floored at
//! -60 dB, so its shape counts and its loudness does not; lined up by number, partial n against
//! partial n, or by frequency on a grid of 24 steps an octave from 20 Hz, for lists that are not
//! harmonic. The distance is Euclidean. Excitement is smoothed over a time, 60 dB of the way, and
//! given out as a signal, moved to in a line over each frame.
//!
//! The morph is a slerp. The levels of a and b, slot by slot, are each a vector, turned from one
//! to the other along the great circle between them, their sizes moved in dB:
//!
//! ```text
//! cos(omega) = (A . B) / (|A| |B|)
//! levels     = |A|^(1-t) |B|^t (sin((1-t) omega) A / |A| + sin(t omega) B / |B|) / sin(omega)
//! ```
//!
//! So two spectra with nothing in common keep their power midway, where a line between them
//! would lose 3 dB. Each partial's frequency moves evenly in pitch, its pan in a line, and its
//! phase the shorter way round, as the morph's; a partial in one list alone keeps its frequency.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::partials::{Context, FRAME, List, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::combine::morphed;

/// How the lists are lined up to be measured.
pub const LINE_UPS: &[&str] = &["by number", "by frequency"];

/// The floor of a level heard, in dB below the loudest.
const FLOOR: f32 = -60.0;
/// The grid of frequencies, steps an octave, and how many from 20 Hz.
const STEPS: f32 = 24.0;
const GRID: usize = 240;

/// A morph moved by how like two lists a third is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExcitableMorph {
    /// Lined up by frequency, rather than by number.
    pub by_frequency: bool,
}

impl ExcitableMorph {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const LEAST: usize = 2;
    pub const MOST: usize = 3;
    pub const PROBE: usize = 4;
    pub const SMOOTHING: usize = 5;
    /// The outputs: the partials, and the excitement.
    pub const EXCITEMENT: usize = 1;
}

struct ExcitableUnit {
    by_frequency: bool,
    /// The probe's, the least's, and the most's levels in dB, lined up.
    levels: [Box<[f32]>; 3],
    excitement: f32,
    fresh: bool,
    /// The excitement given out, and its step a sample.
    now: f32,
    step: f32,
}

/// What a value keeps of the way still to go after a frame of `seconds`, for a time to go 60 dB
/// of the way.
fn kept(seconds: f32, time: f32) -> f32 {
    if time <= 0.0 { 0.0 } else { libm::exp2f(-3.0 * std::f32::consts::LOG2_10 * seconds / time) }
}

impl ExcitableUnit {
    /// `list`'s levels lined up into `levels`, in dB below its loudest.
    fn hear(by_frequency: bool, list: &List, levels: &mut [f32]) {
        levels.fill(0.0);
        for at in 0..list.len {
            let a = list.amplitude[at];
            if a == 0.0 {
                continue;
            }
            let place = if by_frequency {
                let f = list.frequency[at].abs();
                if f < 20.0 {
                    continue;
                }
                ((STEPS * libm::log2f(f / 20.0)) as usize).min(GRID - 1)
            } else {
                let n = list.number[at].round();
                if n < 1.0 || n as usize > levels.len() {
                    continue;
                }
                n as usize - 1
            };
            levels[place] += a * a;
        }
        let loudest = levels.iter().fold(0.0f32, |a, &b| a.max(b));
        for level in levels.iter_mut() {
            *level =
                if *level > 0.0 && loudest > 0.0 { (10.0 * libm::log10f(*level / loudest)).max(FLOOR) } else { FLOOR };
        }
    }

    /// Euclidean distance between two lists' levels.
    fn distance(p: &[f32], q: &[f32]) -> f32 {
        p.iter().zip(q).map(|(a, b)| (a - b) * (a - b)).sum::<f32>().sqrt()
    }
}

impl ModuleSpec for ExcitableMorph {
    fn name(&self) -> &'static str {
        "additive/auto morph"
    }

    fn short_name(&self) -> &'static str {
        "auto morph"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "line up",
            value: SettingValue::Choice { chosen: usize::from(self.by_frequency), options: LINE_UPS },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "line up" => Ok(Arc::new(Self { by_frequency: change.choice(LINE_UPS)? == 1 })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::partials("a"),
            Input::partials("b"),
            Input::partials("least excited"),
            Input::partials("most excited"),
            Input::partials("probe"),
            Input::parameter("smoothing", 0.02, crate::module::Combines::Adds)
                .unit("seconds")
                .range(0.0, 2.0)
                .depth(-0.01, 0.01),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials"), Output::mono("excitement", 0.0, 1.0).sound()]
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

    fn partial_unit(&self, _: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        let size = if self.by_frequency { GRID } else { capacity };
        Some(Box::new(ExcitableUnit {
            by_frequency: self.by_frequency,
            levels: std::array::from_fn(|_| vec![0.0; size].into_boxed_slice()),
            excitement: 0.0,
            fresh: true,
            now: 0.0,
            step: 0.0,
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        let size = if self.by_frequency { GRID } else { capacity };
        std::mem::size_of::<ExcitableUnit>() + 3 * size * std::mem::size_of::<f32>()
    }
}

impl Unit for ExcitableUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let list = |at: usize| context.lists.get(at).copied();
        let (Some(a), Some(b), Some(least), Some(most)) = (list(0), list(1), list(2), list(3)) else {
            out.len = 0;
            return;
        };
        let probe = list(4).filter(|probe| probe.len > 0).unwrap_or(a);
        let [heard, low, high] = &mut self.levels;
        Self::hear(self.by_frequency, probe, heard);
        Self::hear(self.by_frequency, least, low);
        Self::hear(self.by_frequency, most, high);
        let (to_least, to_most) = (Self::distance(heard, low), Self::distance(heard, high));
        let raw = if to_least + to_most > 0.0 { to_least / (to_least + to_most) } else { 0.0 };
        if self.fresh {
            self.fresh = false;
            self.excitement = raw;
        } else {
            self.excitement = raw + (self.excitement - raw) * kept(context.seconds, context.values[0]);
        }
        let t = self.excitement;
        self.step = (t - self.now) / FRAME as f32;

        // The slerp of the levels, the rest as the morph moves them.
        let len = a.len.max(b.len);
        let size = |list: &List| list.amplitude[..list.len].iter().map(|&x| x * x).sum::<f32>().sqrt();
        let (size_a, size_b) = (size(a), size(b));
        let dot: f32 = (0..a.len.min(b.len)).map(|at| a.amplitude[at] * b.amplitude[at]).sum();
        let (wa, wb) = if size_a == 0.0 {
            (0.0, t)
        } else if size_b == 0.0 {
            (1.0 - t, 0.0)
        } else {
            let omega = (dot / (size_a * size_b)).clamp(-1.0, 1.0).acos();
            let sine = omega.sin();
            let (along_a, along_b) =
                if sine < 1e-4 { (1.0 - t, t) } else { (((1.0 - t) * omega).sin() / sine, (t * omega).sin() / sine) };
            let size = size_a.powf(1.0 - t) * size_b.powf(t);
            (size * along_a / size_a, size * along_b / size_b)
        };
        for at in 0..len {
            let (here, there) = (a.get(at), b.get(at));
            let mut made = morphed(here, there, t);
            made.amplitude = wa * here.amplitude + wb * there.amplitude;
            if here.empty() && there.empty() {
                made = here;
            }
            out.set(at, made);
        }
        out.len = len;
    }

    fn sample(&mut self, _: &[f32], out: &mut [f32]) {
        self.now += self.step;
        out[0] = self.now;
    }

    fn note_on(&mut self, first: bool) {
        if first {
            self.fresh = true;
        }
    }
}
