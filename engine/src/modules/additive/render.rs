//! The renderer: partials made sound, by a bank of sines (calmsynth_dsp::additive), the end of
//! every chain of additive modules.
//!
//! Each partial heard is told to its sine once a frame (docs/engine/partials.md): its frequency,
//! its gain on each side by its pan as the pan module has it (a balance: 0 is the amplitude on
//! both sides), and its phase. A slot told last frame and empty now is told silence. Its gains
//! move in a straight line to what they were told over the frame, [`FRAME`] samples, so a level that
//! changes from frame to frame is heard as a line through its frames, never a step; a frequency
//! moves at once, which carries the phase on unbroken. A partial at or above the ceiling, or half
//! the sample rate, is told silence and fades out over the frame: so nothing aliases, and a
//! partial gliding past the ceiling fades rather than clicks.
//!
//! The bank begins again, every partial silent, when a key is pressed with none held and when
//! the voice ends: so a note's partials line up as the wave their phases say, and a voice taken
//! for a new note while it sounds moves its partials to the new ones without a break.
//!
//! The phase input, in cycles, turns partial n on by n times its move since the last sample, as
//! an oscillator's phase input moves its wave: a sound or an LFO there is phase modulation of the
//! whole spectrum, the wave moved in time, every partial in step. It is worked out on the sines as
//! they sound, so unlike everything else about partials its sidebands are made in the render and
//! may alias, as phase modulation on sound does; it costs a complex multiply a partial a sample
//! while it moves, and nothing while it is still. Partials are turned by their numbers, so on a
//! list off the harmonics it moves each by its number, not its frequency.
//!
//! Its partials setting, from 64 to 8192 and 1024 unless set, is how many slots every list of its
//! chain holds, the most of any render in it (docs/engine/partials.md, section 10.1). A source
//! alone seldom needs more than 1024, as 1024 harmonics reach half of 48 kHz from 23.4 Hz up;
//! what needs more is what multiplies partials, the stack and the intervals keeping the slots
//! over the copies and the sidebands only the carriers that fit. The wavetable and a formula of
//! the harmonics give at most 1024, as their tables have.
//!
//! It costs a sine a sample for each block of eight partials up to the highest that sounds: a
//! source of 32 partials costs a sixteenth of one of 512, and 4096 sounding at 48 kHz some 12
//! percent of a core.
//!
//! Tested in testing/tests/additive.rs.

use calmsynth_dsp::additive::Bank;

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, DEFAULT, FRAME, List, MOST, Unit, alone};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The fewest slots a render may ask for: the intervals keep their particles in the last 64.
pub const FEWEST: usize = 64;

/// Partials made sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Render {
    /// Where the ceiling rests, in hertz.
    pub ceiling: f32,
    /// How many slots its chain's lists hold, from [`FEWEST`] to [`MOST`] (docs/engine/partials.md,
    /// section 10.1).
    pub partials: usize,
}

impl Default for Render {
    fn default() -> Self {
        Self { ceiling: 20_000.0, partials: DEFAULT }
    }
}

impl Render {
    pub const PARTIALS: usize = 0;
    pub const CEILING: usize = 1;
}

struct RenderUnit {
    bank: Bank,
    rate: f32,
    /// How many slots the last frame told: those it told and this one does not are told silence.
    told: usize,
    /// Each slot's number as last told, and where the phase input was a sample ago.
    numbers: Box<[f32]>,
    phase: f32,
}

impl ModuleSpec for Render {
    fn name(&self) -> &'static str {
        "additive/render"
    }

    fn short_name(&self) -> &'static str {
        "render"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "partials",
            value: SettingValue::Whole { value: self.partials as i64, least: FEWEST as i64, most: MOST as i64 },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "partials" => Ok(Arc::new(Self { partials: change.whole(FEWEST as i64, MOST as i64)? as usize, ..*self })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::partials("partials"),
            Input { signal: Signal::Mono, ..Input::frequency("ceiling", self.ceiling) }.range(20.0, 20_000.0).pitched(),
            Input::parameter("phase", 0.0, Combines::Adds).unit("cycles").range(-1.0, 1.0).depth(-0.1, 0.1),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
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

    fn partial_unit(&self, config: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        Some(Box::new(RenderUnit {
            bank: Bank::new(capacity),
            rate: config.sample_rate as f32,
            told: 0,
            numbers: vec![0.0; capacity].into_boxed_slice(),
            phase: 0.0,
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        std::mem::size_of::<RenderUnit>() + Bank::memory(capacity) + capacity * std::mem::size_of::<f32>()
    }

    fn partials_capacity(&self) -> Option<usize> {
        Some(self.partials)
    }
}

impl Unit for RenderUnit {
    fn frame(&mut self, context: &Context<'_>, _: &mut List) {
        let heard = context.list();
        let top = context.values[0].min(0.5 * self.rate);
        let period = 1.0 / f64::from(self.rate);
        let ramp = FRAME as f32;
        let telling = heard.len.max(self.told);
        for at in 0..telling {
            let mut amplitude = if at < heard.len { heard.amplitude[at] } else { 0.0 };
            if amplitude == 0.0 && self.bank.quiet(at) {
                continue;
            }
            let p = heard.get(at);
            let (mut frequency, mut pan, mut phase) = (p.frequency, p.pan, p.phase);
            // A partial that is not all numbers is silence, as the plugin makes such a sample.
            if !(frequency.is_finite() && amplitude.is_finite() && pan.is_finite() && phase.is_finite()) {
                (frequency, amplitude, pan, phase) = (0.0, 0.0, 0.0, 0.0);
            }
            if frequency.abs() >= top {
                amplitude = 0.0;
            }
            let (left, right) = (amplitude * (1.0 - pan.clamp(0.0, 1.0)), amplitude * (1.0 + pan.clamp(-1.0, 0.0)));
            self.bank.tell(at, f64::from(frequency) * period, left, right, phase, ramp);
            self.numbers[at] = p.number;
        }
        self.told = heard.len;
        self.bank.tidy();
    }

    fn sample(&mut self, values: &[f32], out: &mut [f32]) {
        // The phase input moved since the last sample turns every partial by its number times
        // the move: phase modulation, worked out on the sines as they sound.
        let phase = values[1];
        if phase.to_bits() != self.phase.to_bits() && phase.is_finite() {
            self.bank.turn(phase - self.phase, &self.numbers[..]);
            self.phase = phase;
        }
        let [left, right] = self.bank.next();
        out[0] = left;
        out[1] = right;
    }

    fn note_on(&mut self, first: bool) {
        if first {
            self.bank.restart();
            self.told = 0;
        }
    }

    fn holds(&self) -> bool {
        false
    }

    fn ended(&mut self) {
        self.bank.restart();
        self.told = 0;
    }
}
