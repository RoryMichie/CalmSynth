//! The sync: hard sync as partials. A slave wave at the ratio times the note's pitch begins again
//! at every period of the note, the master; the wave so made repeats once a period of the note,
//! and its harmonics are worked out exactly, so a ratio swept, the sound of sync, never aliases
//! (docs/engine/partials.md, section 10.7).
//!
//! Over a period of the master, t from 0 to 1, the slave is at phase r t - k in its k-th cycle,
//! r the ratio. Its shapes, of that phase:
//!
//! * **sine:** sin(2 pi phase);
//! * **triangle:** from -1 up to 1 at half a cycle and down again;
//! * **saw:** 2 phase - 1, rising;
//! * **square:** 1 for the first half, -1 for the second.
//!
//! Each is made of pieces in a line, f(t) = a + b (t - t0) from t0 to t1, and harmonic n of the
//! wave, c(n) = the integral of f(t) e^(-i 2 pi n t) over the period, is a sum over them, w = 2 pi n:
//!
//! ```text
//! c(n) = sum over pieces of F(t1) - F(t0),   F(t) = e^(-i w t) (i (a + b (t - t0)) / w + b / w^2)
//! ```
//!
//! For the sine, c(n) = (I(r - n) - I(-r - n)) / 2i, I(x) = (e^(2 pi i x) - 1) / (2 pi i x), 1 at
//! x = 0. Each piece's e^(-i w t) is turned from harmonic to harmonic by one multiplication, in
//! double precision. Harmonic n sounds at 2 |c(n)| and a phase of arg c(n) / 2 pi + 1/4 cycles.
//!
//! The harmonics are worked out again only when the ratio moves: a sweep costs a multiplication
//! and an addition for each piece and harmonic each frame, some 35,000 at a ratio of 16 and 1024
//! harmonics.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, List, MOST, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The slave's shapes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncShape {
    Sine,
    Triangle,
    Saw,
    Square,
}

const SHAPES: [SyncShape; 4] = [SyncShape::Sine, SyncShape::Triangle, SyncShape::Saw, SyncShape::Square];
const SHAPE_NAMES: &[&str] = &["sine", "triangle", "saw", "square"];

/// The most the ratio may be.
pub const MOST_RATIO: f32 = 16.0;

/// Hard sync, as partials.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sync {
    pub shape: SyncShape,
    pub harmonics: usize,
}

impl Default for Sync {
    fn default() -> Self {
        Self { shape: SyncShape::Saw, harmonics: 256 }
    }
}

impl Sync {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 3;
    pub const RATIO: usize = 4;
}

struct SyncUnit {
    shape: SyncShape,
    /// c(n) as summed, in double precision, and each harmonic's amplitude and phase from it.
    sums: Box<[[f64; 2]]>,
    amplitude: Box<[f32]>,
    phase: Box<[f32]>,
    /// The ratio the harmonics were last worked out at.
    ratio: f32,
}

/// A piece of the wave in a line: from `t0` to `t1`, `a` at `t0`, rising `b` a period.
struct Piece {
    t0: f64,
    t1: f64,
    a: f64,
    b: f64,
}

/// The pieces of `shape`'s wave at ratio `r`; none for the sine.
fn pieces(shape: SyncShape, r: f64, mut each: impl FnMut(Piece)) {
    // Each shape over a cycle of the slave, in pieces of its phase: from, to, the value at the
    // start, and its slope in the phase.
    let cycle: &[(f64, f64, f64, f64)] = match shape {
        SyncShape::Saw => &[(0.0, 1.0, -1.0, 2.0)],
        SyncShape::Square => &[(0.0, 0.5, 1.0, 0.0), (0.5, 1.0, -1.0, 0.0)],
        SyncShape::Triangle => &[(0.0, 0.5, -1.0, 4.0), (0.5, 1.0, 1.0, -4.0)],
        SyncShape::Sine => &[],
    };
    let mut k = 0.0;
    while k / r < 1.0 {
        for &(from, to, at, slope) in cycle {
            let (t0, t1) = ((k + from) / r, ((k + to) / r).min(1.0));
            if t0 >= 1.0 {
                break;
            }
            each(Piece { t0, t1, a: at, b: slope * r });
        }
        k += 1.0;
    }
}

impl SyncUnit {
    /// The harmonics at ratio `r`.
    fn work_out(&mut self, r: f32) {
        let r = f64::from(r.clamp(1.0, MOST_RATIO));
        let tau = std::f64::consts::TAU;
        let sums = &mut self.sums;
        sums.fill([0.0; 2]);
        if self.shape == SyncShape::Sine {
            // (e^(2 pi i x) - 1) / (2 pi i x), 1 at 0.
            let integral = |x: f64| -> [f64; 2] {
                if x.abs() < 1e-12 {
                    return [1.0, 0.0];
                }
                let (re, im) = ((tau * x).cos() - 1.0, (tau * x).sin());
                [im / (tau * x), -re / (tau * x)]
            };
            for (at, sum) in sums.iter_mut().enumerate() {
                let n = (at + 1) as f64;
                let (p, q) = (integral(r - n), integral(-r - n));
                // (P - Q) / 2i
                let (re, im) = (p[0] - q[0], p[1] - q[1]);
                *sum = [0.5 * im, -0.5 * re];
            }
        } else {
            pieces(self.shape, r, |piece| {
                // e^(-i 2 pi t) at both ends, by which each is turned from one harmonic to the next.
                let turn = |t: f64| {
                    let (sin, cos) = (-(tau * t)).sin_cos();
                    [cos, sin]
                };
                let (step0, step1) = (turn(piece.t0), turn(piece.t1));
                let (mut z0, mut z1) = (step0, step1);
                let end = piece.a + piece.b * (piece.t1 - piece.t0);
                let times = |z: [f64; 2], s: [f64; 2]| [z[0] * s[0] - z[1] * s[1], z[0] * s[1] + z[1] * s[0]];
                for (at, sum) in sums.iter_mut().enumerate() {
                    let w = tau * (at + 1) as f64;
                    // F(t) = z (i v / w + b / w^2), v the value at t.
                    let f = |z: [f64; 2], v: f64| {
                        let (x, y) = (piece.b / (w * w), v / w);
                        [z[0] * x - z[1] * y, z[0] * y + z[1] * x]
                    };
                    let (high, low) = (f(z1, end), f(z0, piece.a));
                    sum[0] += high[0] - low[0];
                    sum[1] += high[1] - low[1];
                    z0 = times(z0, step0);
                    z1 = times(z1, step1);
                }
            });
        }
        for (at, &[re, im]) in sums.iter().enumerate() {
            self.amplitude[at] = (2.0 * re.hypot(im)) as f32;
            self.phase[at] = (im.atan2(re) / tau + 0.25).rem_euclid(1.0) as f32;
        }
        self.ratio = r as f32;
    }
}

impl ModuleSpec for Sync {
    fn name(&self) -> &'static str {
        "sync"
    }

    fn short_name(&self) -> &'static str {
        "sync"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "shape",
                value: SettingValue::Choice {
                    chosen: SHAPES.iter().position(|&s| s == self.shape).unwrap_or(0),
                    options: SHAPE_NAMES,
                },
            },
            Setting {
                category: "",
                name: "harmonics",
                value: SettingValue::Whole { value: self.harmonics as i64, least: 1, most: MOST as i64 },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "shape" => Ok(Arc::new(Self { shape: SHAPES[change.choice(SHAPE_NAMES)?], ..*self })),
            "harmonics" => Ok(Arc::new(Self { harmonics: change.whole(1, MOST as i64)? as usize, ..*self })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, 1.0) },
            crate::tuned::ratio_named(crate::tuned::PITCH_RATIO, crate::Signal::Mono),
            crate::tuned::linear(crate::Signal::Mono, true),
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("ratio", 2.0, Combines::Adds).range(1.0, MOST_RATIO).depth(-0.5, 0.5),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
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
        let count = self.harmonics.min(capacity);
        Some(Box::new(SyncUnit {
            shape: self.shape,
            sums: vec![[0.0; 2]; count].into_boxed_slice(),
            amplitude: vec![0.0; count].into_boxed_slice(),
            phase: vec![0.0; count].into_boxed_slice(),
            ratio: f32::NAN,
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        let count = self.harmonics.min(capacity);
        std::mem::size_of::<SyncUnit>() + count * (std::mem::size_of::<[f64; 2]>() + 2 * std::mem::size_of::<f32>())
    }
}

impl Unit for SyncUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let [hertz, level, ratio] = [Sync::PITCH, Sync::LEVEL, Sync::RATIO].map(|at| context.values[at]);
        let ratio = ratio.clamp(1.0, MOST_RATIO);
        if ratio.to_bits() != self.ratio.to_bits() {
            self.work_out(ratio);
        }
        let count = self.amplitude.len();
        for at in 0..count {
            out.frequency[at] = (at + 1) as f32 * hertz;
            out.amplitude[at] = self.amplitude[at] * level;
            out.pan[at] = 0.0;
            out.phase[at] = self.phase[at];
            out.number[at] = (at + 1) as f32;
        }
        out.len = count;
    }
}
