//! The FM synth (the operators until 9 November 2026): an FM synthesizer of four sine operators, as a DX7's, given as partials. Its
//! operators' ratios are whole numbers, so the wave they make repeats exactly once a period of the
//! note; one period of it is worked out from the operators themselves, sample by sample, and its
//! harmonics read off it by a Fourier transform. So the harmonics are exact, however the operators
//! modulate one another, feedback and all, which has no tidy formula; and as partials the FM never
//! aliases and may be filtered, stretched, spread, or fluttered after. For FM of an inharmonic
//! ratio, whose wave never repeats, the FM module works on partials one carrier at a time.
//!
//! Over one period, t from 0 to 1, operator k is
//!
//! ```text
//! out_k(t) = sin(2 pi r_k t + sum over its modulators m of L_m out_m(t))
//! ```
//!
//! r_k its ratio and L_m a modulator's level, its index in radians; operator 4 hears itself too, a
//! sample back, at the feedback, worked out over two periods so it has settled. The wave is the
//! carriers' sum, each times its level. The algorithms:
//!
//! * **stack:** 4 into 3 into 2 into 1; 1 the carrier.
//! * **pairs:** 2 into 1, 4 into 3; 1 and 3 the carriers.
//! * **three into one:** 2, 3, and 4 into 1; 1 the carrier.
//! * **all carriers:** every operator a carrier, an organ of four sines.
//!
//! Harmonic n of a period of N samples is a sine of amplitude 2 |X_n| / N and phase arg(X_n) / 2 pi
//! + 1/4 cycles. N is twice the harmonics setting. The period is worked out again only when an
//! input or the pitch has moved, so a held note costs nothing after its first frame; one whose
//! levels move every frame, under an envelope, costs four sines a sample of the period and a
//! transform of it, about a percent of a core a voice at 128 harmonics.

use std::sync::Arc;

use calmsynth_dsp::fft::{Complex, ComplexFft, Direction};
use calmsynth_dsp::oscillator::{phase_of_cycles, sin_of_phase};

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, List, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange, SettingValue};

/// How the four operators are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Stack,
    Pairs,
    ThreeIntoOne,
    AllCarriers,
}

const ALGORITHMS: [Algorithm; 4] =
    [Algorithm::Stack, Algorithm::Pairs, Algorithm::ThreeIntoOne, Algorithm::AllCarriers];
const ALGORITHM_NAMES: &[&str] = &["stack", "pairs", "three into one", "all carriers"];
const HARMONICS: [usize; 5] = [64, 128, 256, 512, 1024];
const HARMONIC_NAMES: &[&str] = &["64", "128", "256", "512", "1024"];

impl Algorithm {
    /// For each operator, the operators that modulate it, as a mask of bits, operator 1 the
    /// lowest; and which operators are carriers.
    fn wiring(self) -> ([u8; 4], u8) {
        match self {
            Self::Stack => ([0b0010, 0b0100, 0b1000, 0], 0b0001),
            Self::Pairs => ([0b0010, 0, 0b1000, 0], 0b0101),
            Self::ThreeIntoOne => ([0b1110, 0, 0, 0], 0b0001),
            Self::AllCarriers => ([0, 0, 0, 0], 0b1111),
        }
    }
}

/// Four FM operators, as partials.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Operators {
    pub algorithm: Algorithm,
    pub ratios: [u32; 4],
    pub harmonics: usize,
}

impl Default for Operators {
    fn default() -> Self {
        Self { algorithm: Algorithm::Stack, ratios: [1, 1, 1, 1], harmonics: 128 }
    }
}

impl Operators {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 3;
    /// Operator k's level is input `OPERATOR + k`, k from 0.
    pub const OPERATOR: usize = 4;
    pub const FEEDBACK: usize = 8;
}

const RATIO_NAMES: [&str; 4] = ["operator 1 ratio", "operator 2 ratio", "operator 3 ratio", "operator 4 ratio"];

struct OperatorsUnit {
    spec: Operators,
    fft: ComplexFft,
    data: Box<[Complex]>,
    /// Each operator's output over two periods, the second kept.
    outs: Box<[[f32; 4]]>,
    /// The harmonics as last worked out, and the inputs they were worked out from.
    amplitude: Box<[f32]>,
    phase: Box<[f32]>,
    last: [f32; 5],
}

impl ModuleSpec for Operators {
    fn name(&self) -> &'static str {
        "FM synth"
    }

    fn short_name(&self) -> &'static str {
        "fm synth"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![Setting {
            category: "",
            name: "algorithm",
            value: SettingValue::Choice {
                chosen: ALGORITHMS.iter().position(|&a| a == self.algorithm).unwrap_or(0),
                options: ALGORITHM_NAMES,
            },
        }];
        for (k, name) in RATIO_NAMES.iter().enumerate() {
            settings.push(Setting {
                category: "",
                name,
                value: SettingValue::Whole { value: i64::from(self.ratios[k]), least: 1, most: 32 },
            });
        }
        settings.push(Setting {
            category: "",
            name: "harmonics",
            value: SettingValue::Choice {
                chosen: HARMONICS.iter().position(|&h| h == self.harmonics).unwrap_or(1),
                options: HARMONIC_NAMES,
            },
        });
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "algorithm" => changed.algorithm = ALGORITHMS[change.choice(ALGORITHM_NAMES)?],
            "harmonics" => changed.harmonics = HARMONICS[change.choice(HARMONIC_NAMES)?],
            _ => match RATIO_NAMES.iter().position(|&n| n == name) {
                Some(k) => changed.ratios[k] = change.whole(1, 32)? as u32,
                None => return Err(EditError::NoSuchSetting),
            },
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let level = |name, rest| Input::parameter(name, rest, Combines::Adds).range(0.0, 10.0).depth(0.0, 1.0);
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, 1.0) },
            crate::tuned::ratio(crate::Signal::Mono),
            crate::tuned::linear(crate::Signal::Mono, true),
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            level("operator 1 level", 1.0),
            level("operator 2 level", 1.0),
            level("operator 3 level", 0.0),
            level("operator 4 level", 0.0),
            Input::parameter("feedback", 0.0, Combines::Adds).range(0.0, 3.0).depth(0.0, 0.5),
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

    fn partial_unit(&self, _: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        let length = 2 * self.harmonics;
        Some(Box::new(OperatorsUnit {
            spec: *self,
            fft: ComplexFft::new(length.trailing_zeros(), Direction::Forward),
            data: vec![Complex::ZERO; length].into_boxed_slice(),
            outs: vec![[0.0; 4]; length].into_boxed_slice(),
            amplitude: vec![0.0; self.harmonics].into_boxed_slice(),
            phase: vec![0.0; self.harmonics].into_boxed_slice(),
            last: [f32::NAN; 5],
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        let length = 2 * self.harmonics;
        std::mem::size_of::<OperatorsUnit>()
            + ComplexFft::memory(length.trailing_zeros())
            + length * (std::mem::size_of::<Complex>() + std::mem::size_of::<[f32; 4]>())
            + 2 * self.harmonics * std::mem::size_of::<f32>()
    }
}

impl OperatorsUnit {
    /// One period of the wave, and its harmonics.
    fn work_out(&mut self, levels: [f32; 4], feedback: f32) {
        let length = self.data.len();
        let (modulated_by, carriers) = self.spec.algorithm.wiring();
        let ratios = self.spec.ratios.map(|r| r as f32);
        let sine = |cycles: f32| sin_of_phase(phase_of_cycles(f64::from(cycles)));
        let mut fed_back = 0.0f32;
        // Two periods, operator 4 first, as every operator is modulated only by higher ones.
        for pass in 0..2 {
            for j in 0..length {
                let t = j as f32 / length as f32;
                let mut out = [0.0f32; 4];
                for k in (0..4).rev() {
                    let mut radians = 0.0;
                    for m in 0..4 {
                        if modulated_by[k] & (1 << m) != 0 {
                            radians += levels[m] * out[m];
                        }
                    }
                    if k == 3 {
                        radians += feedback * fed_back;
                    }
                    out[k] = sine(ratios[k] * t + radians / std::f32::consts::TAU);
                }
                fed_back = out[3];
                if pass == 1 {
                    self.outs[j] = out;
                }
            }
        }
        for (j, data) in self.data.iter_mut().enumerate() {
            let out = self.outs[j];
            let wave: f32 = (0..4).filter(|&k| carriers & (1 << k) != 0).map(|k| levels[k] * out[k]).sum();
            *data = Complex::new(wave, 0.0);
        }
        self.fft.run(&mut self.data);
        let scale = 2.0 / length as f32;
        for n in 1..=self.amplitude.len() {
            let bin = self.data[n];
            self.amplitude[n - 1] = bin.abs() * scale;
            self.phase[n - 1] = (libm::atan2f(bin.im, bin.re) / std::f32::consts::TAU + 0.25).rem_euclid(1.0);
        }
    }
}

impl Unit for OperatorsUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        // The four levels and the feedback, from which the period is worked out.
        let values: [f32; 5] = std::array::from_fn(|at| context.values[Operators::OPERATOR + at]);
        let [hertz, level] = [context.values[Operators::PITCH], context.values[Operators::LEVEL]];
        if values.iter().zip(&self.last).any(|(a, b)| a.to_bits() != b.to_bits()) {
            self.work_out([values[0], values[1], values[2], values[3]], values[4]);
            self.last = values;
        }
        let harmonics = self.amplitude.len().min(out.capacity());
        for at in 0..harmonics {
            out.frequency[at] = (at + 1) as f32 * hertz;
            out.amplitude[at] = self.amplitude[at] * level;
            out.pan[at] = 0.0;
            out.phase[at] = self.phase[at];
            out.number[at] = (at + 1) as f32;
        }
        out.len = harmonics;
    }
}
