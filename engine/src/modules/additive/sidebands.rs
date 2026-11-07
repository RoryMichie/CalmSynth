//! FM, AM, and ring modulation of partials by a sine, worked out exactly: each partial, a carrier,
//! becomes its sidebands, as the mathematics of each says, and nothing is rendered until the render.
//! So nothing aliases however bright, and how deep the modulation goes may differ partial by
//! partial, by the choosing, which modulating sound cannot do.
//!
//! The modulator is a sine at the ratio times the pitch, fm. A carrier at fc, of amplitude a and
//! phase q, becomes partials at fc + k fm, each at the carrier's pan, phase, and number:
//!
//! ```text
//! frequency: sin(c + I sin m) = sum over k of J_k(I) sin(c + k m)   so a J_k(I), k from -K to K
//!            (J_k the Bessel function of the first kind; J_-k = (-1)^k J_k)
//! amplitude: sin c (1 + d cos m) = sin c + (d / 2) sin(c + m) + (d / 2) sin(c - m)
//! ring:      sin c cos m = (1 / 2) sin(c + m) + (1 / 2) sin(c - m)
//! ```
//!
//! I is the index, the depth of FM, d the depth of AM; both are times how far the carrier is
//! chosen, and ring modulation crossfades from the carrier alone to its two sidebands by it, the
//! index unused. About
//! I + 1 sidebands each side carry nearly all of an FM sound (Carson's rule), so the sidebands
//! setting, K, wants to be the most the index reaches plus one or two; past it the sound thins
//! rather than aliases.
//!
//! An amplitude is J_k(I) itself, below 0 where J_k is: a sine turned over, which the render plays
//! as it is. So an index swept through a sign change of J_k moves its sideband through silence
//! smoothly, as it does in FM on sound. A sideband below 0 Hz is a sine turned backwards, which is
//! the sideband folded up, turned over, as it is on sound too.
//!
//! Sidebands are never merged: each carrier's go into slots of their own, carrier c's 2K + 1 from
//! slot c (2K + 1), and sidebands that fall at one frequency add in the render with the phases they
//! have, since every sine starts where it would have been since the note began. So a carrier list
//! is cut to the carriers whose sidebands fit in 1024 slots: 113 at K = 4, 60 at K = 8, and a
//! source's first 341 for AM and ring modulation, each a carrier and two sidebands.

use std::sync::Arc;

use calmsynth_dsp::modal::bessel;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, List, Partial, Unit, alone};
use crate::settings::{Setting, SettingChange, SettingValue};

use super::choose::Choose;

/// The most sidebands either side of a carrier.
pub const MOST_SIDEBANDS: usize = 16;

/// Which modulation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Modulation {
    Frequency,
    Amplitude,
    Ring,
}

const MODULATIONS: [Modulation; 3] = [Modulation::Frequency, Modulation::Amplitude, Modulation::Ring];
const MODULATION_NAMES: &[&str] = &["frequency", "amplitude", "ring"];

/// Partials modulated by a sine, as their sidebands.
#[derive(Clone, Debug, PartialEq)]
pub struct Sidebands {
    pub modulation: Modulation,
    /// For FM, how many sidebands each side, K.
    pub sidebands: usize,
    pub choose: Choose,
    /// A carrier none of whose sidebands can sound, at or above half the rate, takes no slots.
    pub skip_unheard: bool,
}

impl Default for Sidebands {
    fn default() -> Self {
        Self { modulation: Modulation::Frequency, sidebands: 4, choose: Choose::default(), skip_unheard: true }
    }
}

impl Sidebands {
    pub const PARTIALS: usize = 0;
    pub const PITCH: usize = 1;
    pub const RATIO: usize = 2;
    pub const INDEX: usize = 3;

    /// The slots each carrier takes.
    fn width(&self) -> usize {
        match self.modulation {
            Modulation::Frequency => 2 * self.sidebands + 1,
            Modulation::Amplitude | Modulation::Ring => 3,
        }
    }
}

struct SidebandsUnit {
    spec: Sidebands,
    width: usize,
    /// J_0 to J_K at the index last worked out.
    bessel: [f64; MOST_SIDEBANDS + 1],
    index: f32,
    unheard: f32,
}

impl ModuleSpec for Sidebands {
    fn name(&self) -> &'static str {
        "additive/fm"
    }

    fn short_name(&self) -> &'static str {
        "fm"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Setting {
                category: "",
                name: "modulation",
                value: SettingValue::Choice {
                    chosen: MODULATIONS.iter().position(|&m| m == self.modulation).unwrap_or(0),
                    options: MODULATION_NAMES,
                },
            },
            Setting {
                category: "",
                name: "sidebands",
                value: SettingValue::Whole { value: self.sidebands as i64, least: 1, most: MOST_SIDEBANDS as i64 },
            },
            Setting { category: "", name: "skip unheard", value: SettingValue::Switch(self.skip_unheard) },
        ];
        settings.extend(self.choose.settings());
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = self.choose.unused();
        if self.modulation != Modulation::Frequency {
            unused.push("sidebands");
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        if let Some(choose) = self.choose.with(name, change) {
            return Ok(Arc::new(Self { choose: choose?, ..self.clone() }));
        }
        let mut changed = self.clone();
        match name {
            "modulation" => changed.modulation = MODULATIONS[change.choice(MODULATION_NAMES)?],
            "sidebands" => changed.sidebands = change.whole(1, MOST_SIDEBANDS as i64)? as usize,
            "skip unheard" => changed.skip_unheard = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let mut inputs = vec![
            Input::partials("partials"),
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, 1.0) },
            Input::parameter("ratio", 1.0, Combines::Adds).range(0.0, 16.0).depth(-0.01, 0.01),
            Input::parameter("index", 1.0, Combines::Adds)
                .range(0.0, MOST_SIDEBANDS as f32)
                .depth(0.0, 2.0)
                .used(self.modulation != Modulation::Ring),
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
        crate::partials::alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, config: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        let mut bessel = [0.0; MOST_SIDEBANDS + 1];
        bessel[0] = 1.0;
        let unheard = crate::partials::unheard(config, self.skip_unheard);
        Some(Box::new(SidebandsUnit { spec: self.clone(), width: self.width(), bessel, index: 0.0, unheard }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<SidebandsUnit>() + self.choose.memory()
    }
}

impl SidebandsUnit {
    /// J_k at index `index`, for k from -K to K, J_-k being (-1)^k J_k.
    fn j(&mut self, index: f32, k: isize) -> f32 {
        if index.to_bits() != self.index.to_bits() {
            bessel(f64::from(index), &mut self.bessel[..=self.spec.sidebands]);
            self.index = index;
        }
        let value = self.bessel[k.unsigned_abs()] as f32;
        if k < 0 && k % 2 != 0 { -value } else { value }
    }
}

/// The least distance from 0 Hz of the frequencies `carrier` + k `modulator`, k from -`reach` to
/// `reach`: how low the lowest sideband sounds, folded below 0 Hz as the render hears it.
fn nearest_sideband(carrier: f32, modulator: f32, reach: f32) -> f32 {
    if modulator == 0.0 {
        return carrier.abs();
    }
    let k = (-carrier / modulator).round().clamp(-reach, reach);
    let mut least = (carrier + k * modulator).abs();
    for k in [-reach, reach] {
        least = least.min((carrier + k * modulator).abs());
    }
    least
}

impl Unit for SidebandsUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let carriers = context.list();
        let [hertz, ratio, depth, from, to, edge] = [0, 1, 2, 3, 4, 5].map(|at| context.values[at]);
        let modulator = ratio * hertz;
        let (width, sidebands) = (self.width, self.spec.sidebands as isize);
        let room = out.capacity() / width;
        // The sidebands reach from the carrier less so many modulators to it plus so many.
        let reach = ((width - 1) / 2) as f32;
        let mut kept = 0;
        for carrier in 0..carriers.len {
            if kept == room {
                break;
            }
            let c = carriers.get(carrier);
            if nearest_sideband(c.frequency, modulator, reach) >= self.unheard {
                continue;
            }
            let first = kept * width;
            kept += 1;
            if c.empty() {
                for place in 0..width {
                    out.set(first + place, Partial::default());
                }
                continue;
            }
            let chosen = self.spec.choose.weight(&c, from, to, edge);
            for place in 0..width {
                let (offset, amplitude) = match self.spec.modulation {
                    Modulation::Frequency => {
                        let offset = place as isize - sidebands;
                        (offset, c.amplitude * self.j(depth * chosen, offset))
                    }
                    Modulation::Amplitude => {
                        let offset = place as isize - 1;
                        (offset, c.amplitude * if offset == 0 { 1.0 } else { 0.5 * depth * chosen })
                    }
                    Modulation::Ring => {
                        // The carrier as far as it is not chosen, its sidebands as far as it is.
                        let offset = place as isize - 1;
                        (offset, c.amplitude * if offset == 0 { 1.0 - chosen } else { 0.5 * chosen })
                    }
                };
                out.set(first + place, Partial { frequency: c.frequency + offset as f32 * modulator, amplitude, ..c });
            }
        }
        out.len = kept * width;
    }
}
