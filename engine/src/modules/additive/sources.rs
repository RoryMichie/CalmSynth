//! Two more additive sources: a wavetable's harmonics, and a body's modes.
//!
//! **The wavetable** gives the harmonics of a wavetable's frame, the frame chosen by the frame
//! input, from 0 at the first to 1 at the last, as the wavetable oscillator's. A frame is kept as
//! the spectrum of its cycle, an unscaled transform of its 2048 samples (calmsynth_dsp::wavetable),
//! bin n being harmonic n, so harmonic n of a frame is a sine of
//!
//! ```text
//! amplitude 2 |X_n| / 2048,   phase arg(X_n) / 2 pi + 1/4 cycles
//! ```
//!
//! (the cosine X_n says turned into a sine). Each frame's amplitudes and phases are worked out
//! once, when the module is built, and shared by its voices. Between two frames each harmonic's
//! amplitude moves in a straight line and its phase turns from one to the other the shorter way
//! round, the oscillator's "spectral" interpolation: so no harmonic dips between two frames that
//! both have it. A harmonic one frame has not fades in or out at the other frame's phase. A table's frames have 1024 harmonics, all a list holds; the partials setting
//! keeps fewer.
//!
//! **The modes** give a body's modes, the resonator's (calmsynth_dsp::modal): a bar, a tine, a
//! membrane, a plate, a string, or a tube closed at one end, mode n at its ratio times the pitch.
//! Each sounds as hard as the body is moved there by a strike at one place and heard at another:
//!
//! ```text
//! amplitude(n) = level * weight(n) * shape(n, strike) * shape(n, pickup)
//! ```
//!
//! weight(n) how readily mode n moves beside the lowest, shape(n, x) how far it moves at x along
//! the body. Where the strike or the pickup is on a mode's still line, the mode is silent; where a
//! shape is below 0 the amplitude is too, a sine turned over, as the mode is there. Nothing
//! decays: the envelopes module after it, its ratio about 0.5 to 0.8, gives a struck body its
//! life, the high modes dying first as they do.
//!
//! Both number partial n as n and give their own round of groups, every slot every frame.

use std::sync::Arc;

use calmsynth_dsp::modal::{Body, Modes};
use calmsynth_dsp::wavetable::Wavetable;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Signal, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::partials::{Field, GROUP, GROUPS, LANES, MOST, Round, channel, slot};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Writes a source's span: the group channel and, for each lane and field, what `partial` gives
/// for the slot sample `k` carries in that lane, as frequency (before the pitch), amplitude (before
/// the level), and phase. Pan is 0; the number is the slot's plus one, or 0 past `partials`.
fn write_source(
    round: &mut Round,
    outputs: &mut VoiceOutputs<'_>,
    (hertz, level): (&[f32], &[f32]),
    partials: usize,
    mut partial: impl FnMut(usize, usize) -> (f32, f32, f32),
) {
    let span = hertz.len();
    let first = round.first();
    round.write(outputs.channel(0, GROUP));
    let mut made = [[(0.0f32, 0.0f32, 0.0f32); crate::module::CHUNK]; LANES];
    for k in 0..span {
        let base = slot((first + k) % GROUPS, 0);
        for (lane, made) in made.iter_mut().enumerate() {
            let at = base + lane;
            made[k] = if at < partials { partial(k, at) } else { (0.0, 0.0, 0.0) };
        }
    }
    for (lane, made) in made.iter().enumerate() {
        let made = &made[..span];
        let out = outputs.channel(0, channel(Field::Frequency, lane));
        for ((out, made), &hertz) in out.iter_mut().zip(made).zip(hertz) {
            *out = made.0 * hertz;
        }
        let out = outputs.channel(0, channel(Field::Amplitude, lane));
        for ((out, made), &level) in out.iter_mut().zip(made).zip(level) {
            *out = made.1 * level;
        }
        outputs.channel(0, channel(Field::Pan, lane)).fill(0.0);
        let out = outputs.channel(0, channel(Field::Phase, lane));
        for (out, made) in out.iter_mut().zip(made) {
            *out = made.2;
        }
        let out = outputs.channel(0, channel(Field::Number, lane));
        for (k, out) in out.iter_mut().enumerate().take(span) {
            let at = slot((first + k) % GROUPS, lane);
            *out = if at < partials { (at + 1) as f32 } else { 0.0 };
        }
    }
}

/// A wavetable's harmonics, as partials.
#[derive(Clone, Debug)]
pub struct WavetablePartials {
    pub table: Arc<Wavetable>,
    pub table_name: String,
    pub partials: usize,
}

impl PartialEq for WavetablePartials {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.table, &other.table) && self.table_name == other.table_name && self.partials == other.partials
    }
}

impl WavetablePartials {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 1;
    pub const FRAME: usize = 2;

    pub fn new(table: Arc<Wavetable>, name: &str) -> Self {
        Self { table, table_name: name.to_string(), partials: 256 }
    }
}

/// Every frame's harmonics as amplitudes and phases, frame after frame.
struct Frames {
    count: usize,
    amplitude: Box<[f32]>,
    phase: Box<[f32]>,
}

impl Frames {
    fn of(table: &Wavetable) -> Self {
        let count = table.frames();
        let mut amplitude = vec![0.0; count * MOST].into_boxed_slice();
        let mut phase = vec![0.0; count * MOST].into_boxed_slice();
        for frame in 0..count {
            let spectrum = table.spectrum(frame);
            for at in 0..MOST {
                let bin = spectrum[at + 1];
                amplitude[frame * MOST + at] = 2.0 * bin.abs() / calmsynth_dsp::wavetable::FRAME as f32;
                phase[frame * MOST + at] =
                    (libm::atan2(f64::from(bin.im), f64::from(bin.re)) / std::f64::consts::TAU + 0.25).rem_euclid(1.0) as f32;
            }
        }
        Self { count, amplitude, phase }
    }

    fn memory(frames: usize) -> usize {
        2 * frames * MOST * std::mem::size_of::<f32>()
    }

    /// Harmonic `at` + 1 at `position`, from 0 to 1 across the frames: its amplitude and phase.
    #[inline]
    fn at(&self, position: f32, at: usize) -> (f32, f32) {
        let along = position.clamp(0.0, 1.0) * (self.count - 1) as f32;
        let below = (along as usize).min(self.count - 1);
        let above = (below + 1).min(self.count - 1);
        let share = along - below as f32;
        let (a, b) = (self.amplitude[below * MOST + at], self.amplitude[above * MOST + at]);
        let (p, q) = (self.phase[below * MOST + at], self.phase[above * MOST + at]);
        // A harmonic a frame has not has no phase there: it takes the other frame's.
        let phase = if a < 1e-9 {
            q
        } else if b < 1e-9 {
            p
        } else {
            p + ((q - p + 0.5).rem_euclid(1.0) - 0.5) * share
        };
        (a + (b - a) * share, phase)
    }
}

struct WavetableVoice {
    frames: Arc<Frames>,
    partials: usize,
    round: Round,
}

impl ModuleSpec for WavetablePartials {
    fn name(&self) -> &'static str {
        "additive/wavetable"
    }

    fn short_name(&self) -> &'static str {
        "wavetable"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn tables(&self) -> Vec<(&'static str, Arc<Wavetable>)> {
        vec![("table", Arc::clone(&self.table))]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "table", value: SettingValue::Table { name: self.table_name.clone() } },
            Setting {
                category: "",
                name: "partials",
                value: SettingValue::Whole { value: self.partials as i64, least: 1, most: MOST as i64 },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match (name, change) {
            ("table", SettingChange::Table(table, name)) => {
                changed.table = Arc::clone(table);
                changed.table_name = name.clone();
            }
            ("table", _) => return Err(EditError::WrongKindOfValue),
            ("partials", change) => changed.partials = change.whole(1, MOST as i64)? as usize,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, 1.0) },
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("frame", 0.0, Combines::Adds).range(0.0, 1.0),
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
        Each::<WavetableVoice>::memory(voices) + Frames::memory(self.table.frames())
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let frames = Arc::new(Frames::of(&self.table));
        Each::build(numbering.count, || WavetableVoice {
            frames: Arc::clone(&frames),
            partials: self.partials,
            round: Round::default(),
        })
    }
}

impl Voice for WavetableVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (hertz, level, frame) = (
            inputs.mono(WavetablePartials::PITCH),
            inputs.mono(WavetablePartials::LEVEL),
            inputs.mono(WavetablePartials::FRAME),
        );
        let frames = &*self.frames;
        write_source(&mut self.round, &mut outputs, (hertz, level), self.partials, |k, at| {
            let (amplitude, phase) = frames.at(frame[k], at);
            ((at + 1) as f32, amplitude, phase)
        });
    }
}

/// Which body's modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeBody {
    Bar,
    Tine,
    Membrane,
    Plate,
    String,
    ClosedTube,
}

const BODIES: [ModeBody; 6] =
    [ModeBody::Bar, ModeBody::Tine, ModeBody::Membrane, ModeBody::Plate, ModeBody::String, ModeBody::ClosedTube];
const BODY_NAMES: &[&str] = &["bar", "tine", "membrane", "plate", "string", "closed tube"];

/// A body's modes, as partials.
#[derive(Clone, Debug, PartialEq)]
pub struct ModePartials {
    pub body: ModeBody,
    pub modes: usize,
    /// A plate's length over its width, from 1 to 16.
    pub aspect: f32,
    shapes: Arc<Modes>,
}

impl Default for ModePartials {
    fn default() -> Self {
        Self::new(ModeBody::Bar, 32, 1.5)
    }
}

impl ModePartials {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 1;
    pub const STRIKE: usize = 2;
    pub const PICKUP: usize = 3;

    pub fn new(body: ModeBody, modes: usize, aspect: f32) -> Self {
        let made = match body {
            ModeBody::Bar => Body::Bar,
            ModeBody::Tine => Body::Tine,
            ModeBody::Membrane => Body::Membrane,
            ModeBody::Plate => Body::Plate { aspect },
            ModeBody::String => Body::String,
            ModeBody::ClosedTube => Body::ClosedTube,
        };
        let modes = modes.clamp(1, MOST);
        Self { body, modes, aspect, shapes: Arc::new(Modes::new(made, modes)) }
    }
}

struct ModesVoice {
    shapes: Arc<Modes>,
    ratios: Arc<[f32]>,
    modes: usize,
    round: Round,
}

impl ModuleSpec for ModePartials {
    fn name(&self) -> &'static str {
        "additive/modes"
    }

    fn short_name(&self) -> &'static str {
        "modes"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "body",
                value: SettingValue::Choice {
                    chosen: BODIES.iter().position(|&b| b == self.body).unwrap_or(0),
                    options: BODY_NAMES,
                },
            },
            Setting {
                category: "",
                name: "modes",
                value: SettingValue::Whole { value: self.modes as i64, least: 1, most: MOST as i64 },
            },
            Setting { category: "", name: "aspect", value: SettingValue::Number { value: f64::from(self.aspect), unit: "" } },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.body == ModeBody::Plate { Vec::new() } else { vec!["aspect"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let (mut body, mut modes, mut aspect) = (self.body, self.modes, self.aspect);
        match name {
            "body" => body = BODIES[change.choice(BODY_NAMES)?],
            "modes" => modes = change.whole(1, MOST as i64)? as usize,
            "aspect" => match change.number()? {
                value if (1.0..=16.0).contains(&value) => aspect = value as f32,
                _ => return Err(EditError::OutOfRange),
            },
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(Self::new(body, modes, aspect)))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, 1.0) },
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("strike", 0.2, Combines::Adds).range(0.0, 1.0),
            Input::parameter("pickup", 0.7, Combines::Adds).range(0.0, 1.0),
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
        Each::<ModesVoice>::memory(voices) + self.modes * std::mem::size_of::<f32>()
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let ratios: Arc<[f32]> = (0..self.modes).map(|k| self.shapes.ratio(k, 0.0) as f32).collect();
        Each::build(numbering.count, || ModesVoice {
            shapes: Arc::clone(&self.shapes),
            ratios: Arc::clone(&ratios),
            modes: self.modes,
            round: Round::default(),
        })
    }
}

impl Voice for ModesVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let (hertz, level, strike, pickup) = (
            inputs.mono(ModePartials::PITCH),
            inputs.mono(ModePartials::LEVEL),
            inputs.mono(ModePartials::STRIKE),
            inputs.mono(ModePartials::PICKUP),
        );
        let (shapes, ratios) = (&*self.shapes, &*self.ratios);
        write_source(&mut self.round, &mut outputs, (hertz, level), self.modes, |k, at| {
            let moved = shapes.weight(at) * shapes.shape(at, strike[k]) * shapes.shape(at, pickup[k]);
            (ratios[at], moved, 0.0)
        });
    }
}
