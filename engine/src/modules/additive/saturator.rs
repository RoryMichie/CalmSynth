//! The saturator: harmonic partials distorted exactly. The partials that are harmonics of the
//! fundamental are made one period of their wave by an inverse transform, put through one of the
//! distortion module's shapes, and read back by a transform: distortion with no aliasing, as no
//! sample is ever taken at the rate of sound (docs/engine/partials.md, section 10.8).
//!
//! The fundamental is partial 1's frequency where the list has it, and the note's where it has
//! not. A partial within 0.02 of a whole multiple of it is that harmonic; any other passes through
//! untouched, or with round on is taken as the nearest harmonic. Harmonic h of amplitude a and
//! phase p, in cycles, is placed in the transform as
//!
//! ```text
//! X(h) = a/2 e^(2 pi i (p - 1/4)),   X(N - h) its conjugate
//! ```
//!
//! so the inverse transform is the wave, sum of a sin(2 pi h t + 2 pi p); partials on one harmonic
//! add with their phases. The wave times the drive goes through the shape, and harmonic h of what
//! comes out is 2 |Y(h)| / N at a phase of arg Y(h) / 2 pi + 1/4. The mix is taken harmonic by
//! harmonic, (1 - mix) X + mix Y, exact as both are in phase.
//!
//! The transform's length N is the least power of two at least four times the highest harmonic
//! heard, from 64 to 16,384: what the shape makes above N / 2 folds back, but a shape's harmonics
//! fall fast enough that at four times over what folds is far below what sounds (hard clipping's
//! as 1 / h^2). Harmonics are given up to N / 2 or half the rate, whichever is lower. It costs two
//! transforms of N and the shape at N places each frame: at 40 Hz and 600 harmonics, N = 4096,
//! about 6 percent of a core a voice.
//!
//! Every harmonic it gives is in the middle: the wave is one, so the pans it came with are lost.
//! A spread after it places them again.
//!
//! It works on the partials chosen (super::choose), and passes the rest through untouched: a
//! partial chosen by w goes into the wave at w times its amplitude, and the rest of it passes. With
//! a choosing, the fundamental is the lowest partial chosen at least half way and within 40 dB of
//! the loudest so chosen, as partial 1 is seldom among them, and of the chosen within 2 percent
//! of it, their mean by power, as a resynthesis's bins of one sine are a little apart: chosen by frequency about a
//! resynthesized song's bass, the bass alone is distorted, on its own harmonics, its quietest
//! neighbours not taken for it (Rory, 8 November 2026: "only the lowest one, since that's always
//! the bass note in this particular song").
//!
//! Choosing, what passes keeps its slot, and the harmonics follow after the highest slot the list
//! has reached since the note began, each always in the same one: a resynthesis's bins are one
//! sine by their phases, which the render carries on in a slot whatever comes to it, so a list
//! closed up as partials come and go would turn every one after them into another's. Choosing all,
//! harmonic h is in slot h - 1 and what passes follows, as a harmonic source's list is.

use std::sync::Arc;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use calmsynth_dsp::shaper::Shape;

use super::choose::{Choose, Mode};
use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::modules::distortion::{SHAPES, takes_amount};
use crate::partials::{Context, List, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The shortest and longest transforms, as powers of two.
const LEAST_BITS: u32 = 6;
const MOST_BITS: u32 = 14;
/// How near a whole multiple of the fundamental a partial is to be that harmonic.
const NEAR: f32 = 0.02;
/// How far below the loudest chosen a chosen partial may be and still be the fundamental: 40 dB.
const FUNDAMENTAL_FLOOR: f32 = 0.01;

/// Harmonic partials distorted exactly.
#[derive(Clone, Debug, PartialEq)]
pub struct Saturator {
    pub shape: Shape,
    /// Partials that are not harmonics taken as the nearest, rather than passed through.
    pub round: bool,
    pub choose: Choose,
}

impl Default for Saturator {
    fn default() -> Self {
        Self { shape: Shape::Soft, round: false, choose: Choose::default() }
    }
}

impl Saturator {
    pub const PARTIALS: usize = 0;
    pub const DRIVE: usize = 1;
    pub const BIAS: usize = 2;
    pub const AMOUNT: usize = 3;
    pub const MIX: usize = 4;
}

struct SaturatorUnit {
    shape: Shape,
    round: bool,
    choose: Choose,
    /// The highest slot the list has reached since the note began, where choosing.
    base: usize,
    nyquist: f32,
    /// A transform each way for each length, the shortest first.
    forward: Vec<ComplexFft>,
    inverse: Vec<ComplexFft>,
    data: Box<[Complex]>,
    /// The harmonics as they came, X(h), kept for the mix.
    dry: Box<[Complex]>,
}

impl ModuleSpec for Saturator {
    fn name(&self) -> &'static str {
        "additive/saturator"
    }

    fn short_name(&self) -> &'static str {
        "saturator"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice {
                    chosen: SHAPES.iter().position(|&s| s == self.shape).unwrap_or(0),
                    options: options::DISTORTIONS,
                },
            },
            Setting { category: "", name: "round", value: SettingValue::Switch(self.round) },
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
        match name {
            "shape" => Ok(Arc::new(Self { shape: SHAPES[change.choice(options::DISTORTIONS)?], ..self.clone() })),
            "round" => Ok(Arc::new(Self { round: change.switch()?, ..self.clone() })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::partials("partials"),
            Input::decibels("drive", 6.0).range(-24.0, 36.0),
            Input::parameter("bias", 0.0, Combines::Adds).range(-1.0, 1.0).used(self.shape == Shape::Lopsided),
            Input::parameter("amount", 0.5, Combines::Adds).used(takes_amount(self.shape)),
            Input::parameter("mix", 1.0, Combines::Adds),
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
        let longest = 1usize << MOST_BITS;
        Some(Box::new(SaturatorUnit {
            shape: self.shape,
            round: self.round,
            choose: self.choose.clone(),
            base: 0,
            nyquist: (0.5 * config.sample_rate) as f32,
            forward: (LEAST_BITS..=MOST_BITS).map(|bits| ComplexFft::new(bits, Direction::Forward)).collect(),
            inverse: (LEAST_BITS..=MOST_BITS).map(|bits| ComplexFft::new(bits, Direction::Inverse)).collect(),
            data: vec![Complex::ZERO; longest].into_boxed_slice(),
            dry: vec![Complex::ZERO; longest / 2].into_boxed_slice(),
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        let tables: usize = (LEAST_BITS..=MOST_BITS).map(|bits| 2 * ComplexFft::memory(bits)).sum();
        let longest = 1usize << MOST_BITS;
        std::mem::size_of::<SaturatorUnit>()
            + 2 * (MOST_BITS - LEAST_BITS + 1) as usize * std::mem::size_of::<ComplexFft>()
            + tables
            + (longest + longest / 2) * std::mem::size_of::<Complex>()
            + self.choose.memory()
    }
}

/// Which harmonic a partial at `frequency` is of `fundamental`, if it is one, or the nearest
/// with `round`.
fn harmonic(frequency: f32, fundamental: f32, round: bool) -> Option<usize> {
    let ratio = frequency / fundamental;
    let h = ratio.round();
    (h >= 1.0 && (round || (ratio - h).abs() <= NEAR)).then_some(h as usize)
}

impl Unit for SaturatorUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let heard = context.list();
        let [drive, bias, amount, mix, from, to, edge] = [0, 1, 2, 3, 4, 5, 6].map(|at| context.values[at]);
        let weight = |at: usize| self.choose.weight(&heard.get(at), from, to, edge);
        let sounding = |at: usize| heard.amplitude[at] != 0.0 && heard.frequency[at] > 0.0;
        let fundamental = if self.choose.mode == Mode::All && !self.choose.invert {
            (0..heard.len)
                .find(|&at| heard.number[at] == 1.0 && sounding(at))
                .map_or(context.note.frequency as f32, |at| heard.frequency[at])
        } else {
            // The lowest chosen within 40 dB of the loudest chosen; with none, nothing to do.
            let chosen = |at: usize| sounding(at) && weight(at) >= 0.5;
            let loudest =
                (0..heard.len).filter(|&at| chosen(at)).map(|at| heard.amplitude[at].abs()).fold(0.0, f32::max);
            let lowest = (0..heard.len)
                .filter(|&at| chosen(at) && heard.amplitude[at].abs() >= FUNDAMENTAL_FLOOR * loudest)
                .map(|at| heard.frequency[at])
                .fold(f32::INFINITY, f32::min);
            // Where it is several partials, as a resynthesis's bins of one sine, a little apart:
            // their mean by power, so that each of them is its harmonic 1.
            let (mut sum, mut weight_sum) = (0.0f32, 0.0f32);
            for at in (0..heard.len).filter(|&at| chosen(at) && (heard.frequency[at] / lowest - 1.0).abs() <= NEAR) {
                let power = heard.amplitude[at] * heard.amplitude[at];
                sum += power * heard.frequency[at];
                weight_sum += power;
            }
            if weight_sum > 0.0 { sum / weight_sum } else { lowest }
        };
        if !(fundamental > 0.0 && fundamental.is_finite()) {
            out.copy_from(heard);
            return;
        }
        // The highest harmonic heard, and the transform four times it.
        let mut highest = 1;
        for at in 0..heard.len {
            if sounding(at) && weight(at) > 0.0 {
                if let Some(h) = harmonic(heard.frequency[at], fundamental, self.round) {
                    highest = highest.max(h);
                }
            }
        }
        let bits = (4 * highest).next_power_of_two().trailing_zeros().clamp(LEAST_BITS, MOST_BITS);
        let length = 1usize << bits;
        let half = length / 2;
        let data = &mut self.data[..length];
        data.fill(Complex::ZERO);
        let dry = &mut self.dry[..half];
        dry.fill(Complex::ZERO);

        // The harmonics chosen placed; the rest passed through, after them.
        let round = self.round;
        let mut passed = 0;
        let capacity = out.capacity();
        let in_place = !(self.choose.mode == Mode::All && !self.choose.invert);
        for at in 0..heard.len {
            let mut p = heard.get(at);
            if in_place {
                out.set(at, crate::partials::Partial::default());
            }
            if p.empty() {
                continue;
            }
            let w = weight(at).clamp(0.0, 1.0);
            let placed = if w > 0.0 {
                (p.frequency > 0.0).then(|| harmonic(p.frequency, fundamental, round)).flatten()
            } else {
                None
            };
            match placed {
                Some(h) if h < half => {
                    let turn = std::f32::consts::TAU * (p.phase - 0.25);
                    dry[h] = dry[h] + Complex::new(turn.cos(), turn.sin()).scale(0.5 * w * p.amplitude);
                    // What is not chosen of it passes.
                    p.amplitude *= 1.0 - w;
                    if p.amplitude == 0.0 {
                        continue;
                    }
                }
                _ => {}
            }
            if in_place {
                out.set(at, p);
                continue;
            }
            // Kept at the end of the list for now, moved after the harmonics below.
            if passed < capacity {
                let slot = capacity - 1 - passed;
                out.set(slot, p);
                passed += 1;
            }
        }
        for h in 1..half {
            data[h] = dry[h];
            data[length - h] = dry[h].conj();
        }
        let index = (bits - LEAST_BITS) as usize;
        self.inverse[index].run(data);
        // The drive comes as a gain, as every input in decibels does.
        let gain = drive;
        let shaping = if takes_amount(self.shape) { f64::from(amount) } else { f64::from(bias) };
        for value in data.iter_mut() {
            let shaped = self.shape.curve(f64::from(value.re * gain), shaping) as f32;
            *value = Complex::new(shaped, 0.0);
        }
        self.forward[index].run(data);

        // Harmonic h in slot h - 1, or choosing, after the highest slot yet; up to half the
        // transform or half the rate.
        let first = if in_place {
            for at in heard.len..self.base {
                out.set(at, crate::partials::Partial::default());
            }
            self.base = self.base.max(heard.len);
            self.base
        } else {
            0
        };
        let top = (half - 1).min((self.nyquist / fundamental) as usize).min(capacity - passed - first);
        let scale = 2.0 / length as f32;
        for h in 1..=top {
            let wet = data[h].scale(scale);
            // dry[h] is half the harmonic, as wet now is the whole.
            let made = dry[h].scale(2.0 * (1.0 - mix)) + wet.scale(mix);
            let at = first + h - 1;
            out.frequency[at] = h as f32 * fundamental;
            out.amplitude[at] = made.abs();
            out.pan[at] = 0.0;
            out.phase[at] = (libm::atan2f(made.im, made.re) / std::f32::consts::TAU + 0.25).rem_euclid(1.0);
            out.number[at] = h as f32;
        }
        if in_place {
            out.len = first + top;
            return;
        }
        // Those passed through, from the end of the list to just after the harmonics.
        for k in 0..passed {
            let p = out.get(capacity - 1 - k);
            out.set(top + k, p);
        }
        out.len = top + passed;
    }

    fn note_on(&mut self, first: bool) {
        if first {
            self.base = 0;
        }
    }
}
