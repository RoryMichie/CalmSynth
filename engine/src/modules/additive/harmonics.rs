//! The harmonics: an additive source of the harmonics of the note, each at the level a classic
//! wave has it, so that rendered as they are they are that wave, without aliasing:
//!
//! ```text
//! sine:      partial 1 alone
//! saw:       amp(n) = (2 / pi) / n,        every n, the even ones turned over (phase 1/2)
//! square:    amp(n) = (4 / pi) / n,        odd n only
//! triangle:  amp(n) = (8 / pi^2) / n^2,    odd n only, every other one turned over
//! pulse:     amp(n) = (2 / pi) |sin(pi n w)| / n,   each a cosine (phase 1/4), turned over where
//!                                                   sin(pi n w) is below 0; w the width
//! formula:   amp(n) = the level formula of n, 1 / n unless it says otherwise, every one at phase 0
//! ```
//!
//! each times the level. So the saw rises from -1 to 1 and falls at once, as the VA oscillator's,
//! the square is 1 for the first half and -1 for the second, and the pulse is high for the width of
//! each cycle less its mean, as a pulse with its offset taken off.
//!
//! Where each partial sits is the ratio formula of n times the pitch, n unless it says otherwise: a
//! formula other than n moves the partials off the harmonics, as a resonator's formula moves its
//! modes, and a partial keeps its number n wherever it sits. Both formulas are worked out for every
//! n from 1 to 1024 off the audio thread, in the wavetables' formula language, as the resonator's
//! are (docs/files/wavetables.md, section 2.1). A level below 0 is a sine turned over.
//!
//! Partial n is slot n - 1 and is numbered n; slots past the partials setting are empty, so it
//! costs nothing downstream and in the renderer above them. Partials above half the sample rate are
//! given as they are, as something after may bring them down, and the renderer leaves out what is
//! still above it.
//!
//! Tested in testing/tests/additive.rs: the saw rendered is the wave its series says, and has no
//! partial above half the rate however high it is played.

use std::f32::consts::PI;
use std::sync::Arc;

use calmsynth_dsp::oscillator::{phase_of_cycles, sin_of_phase};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Signal, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::partials::{Field, GROUPS, LANES, MOST, Round, channel, slot};
use crate::settings::{FormulaAbout, Setting, SettingChange, SettingValue};

/// Which wave's harmonics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HarmonicShape {
    Sine,
    Saw,
    Square,
    Triangle,
    Pulse,
    Formula,
}

const SHAPES: [HarmonicShape; 6] = [
    HarmonicShape::Sine,
    HarmonicShape::Saw,
    HarmonicShape::Square,
    HarmonicShape::Triangle,
    HarmonicShape::Pulse,
    HarmonicShape::Formula,
];
const SHAPE_NAMES: &[&str] = &["sine", "saw", "square", "triangle", "pulse", "formula"];

/// A formula as it was typed, and its value at every n from 1 to [`MOST`].
pub type Formula = Option<(Arc<str>, Arc<[f32]>)>;

fn text(formula: &Formula, otherwise: &str) -> String {
    formula.as_ref().map_or_else(|| otherwise.to_string(), |(text, _)| text.to_string())
}

/// The harmonics of a classic wave, as partials.
#[derive(Clone, Debug, PartialEq)]
pub struct Harmonics {
    pub shape: HarmonicShape,
    /// How many partials it gives, from 1 to [`MOST`].
    pub partials: usize,
    /// Where partial n sits, as a multiple of the pitch; n where none.
    pub ratios: Formula,
    /// Partial n's level, for the formula shape; 1 / n where none.
    pub levels: Formula,
}

impl Default for Harmonics {
    fn default() -> Self {
        Self { shape: HarmonicShape::Saw, partials: 256, ratios: None, levels: None }
    }
}

impl Harmonics {
    /// So many partials of a shape, on the harmonics.
    pub fn of(shape: HarmonicShape, partials: usize) -> Self {
        Self { shape, partials, ..Self::default() }
    }
}

impl Harmonics {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 1;
    pub const WIDTH: usize = 2;
}

struct HarmonicsVoice {
    shape: HarmonicShape,
    laws: Arc<Laws>,
    round: Round,
}

/// What every slot carries but for the level and the pitch, which multiply it: worked out once
/// when the module is built, and shared by its voices. The pulse's levels and phases move with its
/// width, and are worked out as it plays.
struct Laws {
    ratio: Box<[f32; MOST]>,
    amplitude: Box<[f32; MOST]>,
    phase: Box<[f32; MOST]>,
    number: Box<[f32; MOST]>,
}

impl Laws {
    const MEMORY: usize = 4 * MOST * std::mem::size_of::<f32>();

    fn of(spec: &Harmonics) -> Self {
        let ratios = spec.ratios.as_ref().map(|(_, table)| table);
        let levels = spec.levels.as_ref().map(|(_, table)| table);
        let mut laws = Self {
            ratio: Box::new([0.0; MOST]),
            amplitude: Box::new([0.0; MOST]),
            phase: Box::new([0.0; MOST]),
            number: Box::new([0.0; MOST]),
        };
        for at in 0..MOST {
            let n = at + 1;
            laws.ratio[at] = ratios.map_or(n as f32, |ratios| ratios[at]);
            let (amplitude, phase) = match spec.shape {
                HarmonicShape::Formula => (levels.map_or(1.0 / n as f32, |levels| levels[at]), 0.0),
                shape => law(shape, n),
            };
            let given = n <= spec.partials;
            laws.amplitude[at] = if given { amplitude } else { 0.0 };
            laws.phase[at] = phase;
            laws.number[at] = if given { n as f32 } else { 0.0 };
        }
        laws
    }
}

impl ModuleSpec for Harmonics {
    fn name(&self) -> &'static str {
        "additive/harmonics"
    }

    fn short_name(&self) -> &'static str {
        "harmonics"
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
                    chosen: SHAPES.iter().position(|&shape| shape == self.shape).unwrap_or(0),
                    options: SHAPE_NAMES,
                },
            },
            Setting {
                category: "",
                name: "partials",
                value: SettingValue::Whole { value: self.partials as i64, least: 1, most: MOST as i64 },
            },
            Setting {
                category: "",
                name: "ratio formula",
                value: SettingValue::Formula { text: text(&self.ratios, "n"), about: FormulaAbout::ModeRatio },
            },
            Setting {
                category: "",
                name: "level formula",
                value: SettingValue::Formula { text: text(&self.levels, "1/n"), about: FormulaAbout::ModeLevel },
            },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.shape == HarmonicShape::Formula { Vec::new() } else { vec!["level formula"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let formula = |about: FormulaAbout| match change {
            SettingChange::Formula(table, text) if table.len() == about.places() && about.places() == MOST => {
                Ok(Some((Arc::from(text.as_str()), Arc::clone(table))))
            }
            SettingChange::Formula(..) => Err(EditError::OutOfRange),
            _ => Err(EditError::WrongKindOfValue),
        };
        let mut changed = self.clone();
        match name {
            "shape" => changed.shape = SHAPES[change.choice(SHAPE_NAMES)?],
            "partials" => changed.partials = change.whole(1, MOST as i64)? as usize,
            "ratio formula" => changed.ratios = formula(FormulaAbout::ModeRatio)?,
            "level formula" => changed.levels = formula(FormulaAbout::ModeLevel)?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, 1.0) },
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("width", 0.5, Combines::Adds).range(0.0, 1.0).used(self.shape == HarmonicShape::Pulse),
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
        Each::<HarmonicsVoice>::memory(voices) + Laws::MEMORY
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let laws = Arc::new(Laws::of(self));
        Each::build(numbering.count, || HarmonicsVoice { shape: self.shape, laws: Arc::clone(&laws), round: Round::default() })
    }
}

/// Partial n's level and phase in cycles, for a shape other than the pulse.
#[inline]
fn law(shape: HarmonicShape, n: usize) -> (f32, f32) {
    let k = n as f32;
    let odd = n % 2 == 1;
    match shape {
        HarmonicShape::Sine => (if n == 1 { 1.0 } else { 0.0 }, 0.0),
        HarmonicShape::Saw => (2.0 / PI / k, if odd { 0.0 } else { 0.5 }),
        HarmonicShape::Square => (if odd { 4.0 / PI / k } else { 0.0 }, 0.0),
        HarmonicShape::Triangle => {
            (if odd { 8.0 / (PI * PI) / (k * k) } else { 0.0 }, if n % 4 == 3 { 0.5 } else { 0.0 })
        }
        HarmonicShape::Pulse | HarmonicShape::Formula => (0.0, 0.0),
    }
}

/// Partial n of a pulse of width w: its level and phase.
#[inline]
fn pulse(n: usize, width: f32) -> (f32, f32) {
    // sin(pi n w) = sin of n w / 2 cycles.
    let s = sin_of_phase(phase_of_cycles(f64::from(width) * n as f64 * 0.5));
    (2.0 / PI * s.abs() / n as f32, if s < 0.0 { 0.75 } else { 0.25 })
}

impl Voice for HarmonicsVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (hertz, level, width) = (inputs.mono(Harmonics::PITCH), inputs.mono(Harmonics::LEVEL), inputs.mono(Harmonics::WIDTH));
        let span = hertz.len();
        let first = self.round.first();
        self.round.write(outputs.channel(0, crate::partials::GROUP));
        let laws = &*self.laws;
        let pulsing = self.shape == HarmonicShape::Pulse;
        // The slot each sample of the span carries in lane 0; lane l's is that plus l.
        let mut at = [0usize; crate::module::CHUNK];
        for (k, at) in at.iter_mut().enumerate().take(span) {
            *at = slot((first + k) % GROUPS, 0);
        }
        let at = &at[..span];
        for lane in 0..LANES {
            let out = outputs.channel(0, channel(Field::Frequency, lane));
            for ((out, &at), &hertz) in out.iter_mut().zip(at).zip(hertz) {
                *out = laws.ratio[at + lane] * hertz;
            }
            let out = outputs.channel(0, channel(Field::Amplitude, lane));
            if pulsing {
                for (k, (out, &at)) in out.iter_mut().zip(at).enumerate() {
                    let n = at + lane + 1;
                    *out = if laws.number[at + lane] == 0.0 { 0.0 } else { pulse(n, width[k]).0 * level[k] };
                }
            } else {
                for ((out, &at), &level) in out.iter_mut().zip(at).zip(level) {
                    *out = laws.amplitude[at + lane] * level;
                }
            }
            outputs.channel(0, channel(Field::Pan, lane)).fill(0.0);
            let out = outputs.channel(0, channel(Field::Phase, lane));
            if pulsing {
                for (k, (out, &at)) in out.iter_mut().zip(at).enumerate() {
                    *out = pulse(at + lane + 1, width[k]).1;
                }
            } else {
                for (out, &at) in out.iter_mut().zip(at) {
                    *out = laws.phase[at + lane];
                }
            }
            let out = outputs.channel(0, channel(Field::Number, lane));
            for (out, &at) in out.iter_mut().zip(at) {
                *out = laws.number[at + lane];
            }
        }
    }
}
