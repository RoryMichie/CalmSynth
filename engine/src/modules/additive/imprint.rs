//! The vocoder (the imprint until 9 November 2026): one list's partials given another's spectral envelope, a vocoder with no filter
//! bank. The first list says where the partials are; the second says how loud each place is. A
//! saw imprinted with a vowel's partials sings the vowel; a pad imprinted with a drum loop's
//! partials, through a source that follows it, pulses with it.
//!
//! A list's envelope is its partials' power on a grid of 24 steps an octave from 20 Hz to
//! 20.48 kHz, smoothed across so many octaves, the width, by a triangle, and filled in between
//! where no partial is near, in a straight line in dB across octaves:
//!
//! ```text
//! band(b)  = sum of a^2 of the partials in band b
//! env(b)   = sqrt(sum over c of band(c) tri(c - b) / sum over c of tri(c - b)), the sums over
//!            the bands within the width that hold a partial: the partials' mean power near b
//! gain(f)  = (env_b(f) / env_a(f)^flatten)^amount
//! ```
//!
//! so at an amount of 1 and a flatten of 0 each partial of the first is multiplied by the second's
//! envelope where it is; at a flatten of 1 the first's own envelope is taken off first, so its
//! partials take on the second's levels whatever they were, as a vocoder's carrier should be
//! flat. The envelopes are worked out once a frame, each a few thousand operations whatever the
//! partials, so it costs about what a shaper does.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Voicing};
use crate::partials::{Context, List, Unit, alone, alone_memory};
use crate::settings::{Setting, SettingChange};

use super::choose::Choose;

/// Bands an octave.
const STEPS: usize = 24;
/// Bands in all: ten octaves from 20 Hz.
const BANDS: usize = 10 * STEPS;
const LOWEST: f32 = 20.0;
/// The floor an envelope is held above, -120 dB.
const FLOOR: f32 = 1e-6;

/// One list's partials given another's envelope.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Imprint {
    pub choose: Choose,
}

impl Imprint {
    pub const A: usize = 0;
    pub const B: usize = 1;
    pub const AMOUNT: usize = 2;
    pub const FLATTEN: usize = 3;
    pub const WIDTH: usize = 4;
}

struct ImprintUnit {
    choose: Choose,
    bands: Box<[f32; BANDS]>,
    envelopes: Box<[[f32; BANDS]; 2]>,
}

/// The band a frequency falls in, and how far along it towards the next, or none outside.
#[inline]
fn band_of(f: f32) -> Option<f32> {
    if f <= LOWEST {
        return None;
    }
    let at = libm::log2f(f / LOWEST) * STEPS as f32;
    (at < (BANDS - 1) as f32).then_some(at)
}

impl ImprintUnit {
    /// A list's envelope, its RMS level at each band, into `envelope`.
    fn envelope(bands: &mut [f32; BANDS], envelope: &mut [f32; BANDS], list: &List, width: f32) {
        bands.fill(0.0);
        for at in 0..list.len {
            if let Some(band) = band_of(list.frequency[at].abs()) {
                let a = list.amplitude[at];
                bands[band.round() as usize] += a * a;
            }
        }
        let reach = ((width.max(0.0) * STEPS as f32).round() as usize).max(1);
        // Smoothed by a triangle `reach` bands either side, where any power is within reach.
        let mut known = [false; BANDS];
        for b in 0..BANDS {
            let (mut sum, mut weights, mut any) = (0.0f32, 0.0f32, false);
            let (low, high) = (b.saturating_sub(reach), (b + reach).min(BANDS - 1));
            for (c, &power) in bands.iter().enumerate().take(high + 1).skip(low) {
                if power > 0.0 {
                    let tri = 1.0 - (c as f32 - b as f32).abs() / (reach + 1) as f32;
                    sum += power * tri;
                    weights += tri;
                    any = true;
                }
            }
            known[b] = any;
            envelope[b] = if any { (sum / weights).sqrt().max(FLOOR) } else { FLOOR };
        }
        // Filled between known bands in a line in dB; held flat beyond the first and last.
        let mut last: Option<usize> = None;
        for b in 0..BANDS {
            if !known[b] {
                continue;
            }
            match last {
                None => {
                    let first = envelope[b];
                    envelope[..b].fill(first);
                }
                Some(from) if b > from + 1 => {
                    let (low, high) = (libm::log2f(envelope[from]), libm::log2f(envelope[b]));
                    for c in from + 1..b {
                        let t = (c - from) as f32 / (b - from) as f32;
                        envelope[c] = libm::exp2f(low + (high - low) * t);
                    }
                }
                _ => {}
            }
            last = Some(b);
        }
        if let Some(from) = last {
            let held = envelope[from];
            envelope[from + 1..].fill(held);
        }
    }

    /// An envelope at a frequency, between its bands.
    #[inline]
    fn at(envelope: &[f32; BANDS], f: f32) -> f32 {
        match band_of(f) {
            None if f <= LOWEST => envelope[0],
            None => envelope[BANDS - 1],
            Some(at) => {
                let below = at as usize;
                let t = at - below as f32;
                envelope[below] + (envelope[below + 1] - envelope[below]) * t
            }
        }
    }
}

impl ModuleSpec for Imprint {
    fn name(&self) -> &'static str {
        "vocoder (additive)"
    }

    fn short_name(&self) -> &'static str {
        "vocoder"
    }

    fn settings(&self) -> Vec<Setting> {
        self.choose.settings()
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        self.choose.unused()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match self.choose.with(name, change) {
            Some(choose) => Ok(Arc::new(Self { choose: choose? })),
            None => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::partials("a"),
            Input::partials("b"),
            Input::parameter("amount", 1.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("flatten", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("width", 0.33, Combines::Adds).unit("octaves").range(0.04, 2.0).depth(-0.1, 0.1),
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

    fn partial_unit(&self, _: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(ImprintUnit {
            choose: self.choose.clone(),
            bands: Box::new([0.0; BANDS]),
            envelopes: Box::new([[0.0; BANDS]; 2]),
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<ImprintUnit>() + 3 * BANDS * std::mem::size_of::<f32>() + self.choose.memory()
    }
}

impl Unit for ImprintUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let (a, b) = (context.lists[0], context.lists[1]);
        let [amount, flatten, width, from, to, edge] = [0, 1, 2, 3, 4, 5].map(|at| context.values[at]);
        let [own, theirs] = &mut *self.envelopes;
        if flatten > 0.0 {
            Self::envelope(&mut self.bands, own, a, width);
        }
        Self::envelope(&mut self.bands, theirs, b, width);
        let (amount, flatten) = (amount.clamp(0.0, 1.0), flatten.clamp(0.0, 1.0));
        for at in 0..a.len {
            let mut p = a.get(at);
            if !p.empty() {
                let f = p.frequency.abs();
                let mut gain = Self::at(theirs, f);
                if flatten > 0.0 {
                    gain /= libm::powf(Self::at(own, f), flatten);
                }
                let weight = self.choose.weight(&p, from, to, edge);
                p.amplitude *= libm::powf(gain, amount * weight);
            }
            out.set(at, p);
        }
        out.len = a.len;
    }
}
