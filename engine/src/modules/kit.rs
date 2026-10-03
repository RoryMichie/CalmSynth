//! The instrument kit (docs/kits/instrument-kit.md): an exciter driving a part for each note,
//! and a body every note shares, in one module of two halves. The first step, 3 October 2026, was
//! the piano built from parts the same day, as one module: a hammer, one to three strings for
//! each note with dampers, and a plate soundboard. The second step, the same day, made the part
//! a setting: the strings, or a bar, a tine, a membrane, a plate, a string of modes, or a closed
//! tube, the resonator's parts (calmsynth_dsp::modal), under the same hammer and dampers; and an
//! instrument setting that starts the kit as a piano or a marimba, which is what the kinds list
//! offers as shortcuts.
//!
//! The voice half is run for each sounding voice: the hammer strikes at the note, feels the
//! part where it strikes a sample late, and gives its force into the part; strings through the
//! strike point's comb, read in turn and run side by side as the string module's unison is
//! (calmsynth_dsp::string), a part of modes by how far each mode moves at the strike point. What
//! the part gives, evened over the keys for the strings and tilted by the level pair, goes down
//! the link, summed over the voices, to the whole half. The whole half is the bridge: it gives
//! the parts out as they are, and through a plate of modes as the resonator has them, at the
//! soundboard's level.
//!
//! Everything the piano patch made a function of the key is a pair of inputs here, one at the
//! bass end of the keyboard and one at the treble, A0 and C8: a key between takes the geometric
//! line between the two where both are above 0, and the straight line otherwise, and a key
//! outside is held at the end. The strings' level over the keys is evened by the curve measured
//! for the kit, LEVEL_BY_KEY, which the level pair tilts; a part of modes has the level pair
//! alone.

use std::sync::Arc;

use calmsynth_dsp::decibels;
use calmsynth_dsp::line::Line;
use calmsynth_dsp::mallet::{self, Blow, BlowShape};
use calmsynth_dsp::modal::{self, Body, LANES, Lane, Loss, MOST_MODES, Modes, Tuned};
use calmsynth_dsp::pitch::exp2;
use calmsynth_dsp::string::{KarplusStrong, Place, TOP_HERTZ};

use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Inputs, Module, ModuleSpec, Note, Numbering,
    Output, Outputs, Voice, VoiceInputs, VoiceOutputs, Voices, Voicing,
};
use crate::modules::random::{draw, seed};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// What strikes or plucks the part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exciter {
    /// A hammer of felt, which feels the part (calmsynth_dsp::mallet, the felt blow).
    FeltHammer,
    /// A hammer whose blow is the round hump, which does not feel the part.
    RoundHammer,
}

const EXCITERS: [Exciter; 2] = [Exciter::FeltHammer, Exciter::RoundHammer];

/// What is struck for each note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// One to three strings as lines (calmsynth_dsp::string), with places and a damper.
    Strings,
    /// The resonator's parts, as modes (calmsynth_dsp::modal).
    Bar,
    Tine,
    Membrane,
    Plate,
    ModalString,
    ClosedTube,
}

const PARTS: [Part; 7] = [
    Part::Strings,
    Part::Bar,
    Part::Tine,
    Part::Membrane,
    Part::Plate,
    Part::ModalString,
    Part::ClosedTube,
];

impl Part {
    /// The modal body, for a part of modes.
    fn body(self, aspect: f32) -> Option<Body> {
        match self {
            Self::Strings => None,
            Self::Bar => Some(Body::Bar),
            Self::Tine => Some(Body::Tine),
            Self::Membrane => Some(Body::Membrane),
            Self::Plate => Some(Body::Plate { aspect }),
            Self::ModalString => Some(Body::String),
            Self::ClosedTube => Some(Body::ClosedTube),
        }
    }
}

/// What every note is heard through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KitBody {
    /// A plate of modes, a soundboard.
    Plate,
    /// Nothing: the parts as they are.
    None,
}

const BODIES: [KitBody; 2] = [KitBody::Plate, KitBody::None];

/// What the kit starts as: every setting and every rest at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Piano,
    Marimba,
}

const INSTRUMENTS: [Instrument; 2] = [Instrument::Piano, Instrument::Marimba];

/// How often a part's or the soundboard's modes are retuned where an input has moved, in samples,
/// counted from when the kit was built, as the resonator's are: the same whatever the spans.
const RETUNED_EVERY: u32 = 16;

/// The lowest and highest keys of the keyboard, A0 and C8, where the pairs' ends are.
const BASS_KEY: f32 = 21.0;
const TREBLE_KEY: f32 = 108.0;

/// The lowest note the strings' lines allow, in hertz.
const LOWEST: f32 = 20.0;

/// The most strings to a note.
pub const MOST_STRINGS: usize = 3;

/// Below this amplitude the strings no longer hold their voice: 90 dB under full scale; and the
/// same as the square of an amplitude, for a part of modes.
const HELD_ABOVE: f32 = 3.2e-5;
const HELD_ABOVE_SQUARED: f32 = 1e-9;

/// The most a bounce keeps of the blow before it, and the faintest bounce played, as the mallet
/// has them.
const MOST_BOUNCINESS: f32 = 0.95;
const FAINTEST_BOUNCE: f32 = 0.001;

/// The strings' level over the keys as measured for the kit itself on 3 October 2026 (tests.md,
/// the instrument kit): the key in semitones from A4, and the dB that bring every note's blend of
/// peak and RMS, half each, alike at one blow of 0.8, within what the measure resolves. Read
/// between the entries, and held at the ends. It began as the piano patch's map, measured the
/// same way for the piano built from parts, and was measured again for the kit's own hammer by
/// testing/tests/kit.rs's `survey_evening`, which prints the table to paste here.
const LEVEL_BY_KEY: [(f32, f32); 16] = [
    (-48.0, 4.6),
    (-45.0, 3.7),
    (-40.0, 2.0),
    (-33.0, 1.1),
    (-28.0, -0.3),
    (-21.0, -2.3),
    (-16.0, -3.5),
    (-9.0, -4.9),
    (-4.0, -6.3),
    (3.0, -7.5),
    (8.0, -13.9),
    (15.0, -17.1),
    (20.0, -16.5),
    (27.0, -15.9),
    (32.0, -14.6),
    (39.0, -14.6),
];

/// The dB that even a key's level, from [`LEVEL_BY_KEY`].
fn evened(key: f32) -> f32 {
    let x = key - 69.0;
    let (first, last) = (LEVEL_BY_KEY[0], LEVEL_BY_KEY[LEVEL_BY_KEY.len() - 1]);
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    for pair in LEVEL_BY_KEY.windows(2) {
        let ((from, low), (to, high)) = (pair[0], pair[1]);
        if x <= to {
            return low + (high - low) * (x - from) / (to - from);
        }
    }
    last.1
}

/// Where a key is between the bass end of the keyboard and the treble, from 0 to 1.
fn along(key: f32) -> f32 {
    ((key - BASS_KEY) / (TREBLE_KEY - BASS_KEY)).clamp(0.0, 1.0)
}

/// A pair's value at `t` along the keyboard: the geometric line where both ends are above 0,
/// which is what every curve of the piano is, and the straight line otherwise.
fn between(bass: f32, treble: f32, t: f32) -> f32 {
    let (bass, treble) = (
        if bass.is_finite() { bass } else { 0.0 },
        if treble.is_finite() { treble } else { 0.0 },
    );
    if bass > 0.0 && treble > 0.0 {
        bass * exp2(f64::from(t) * f64::from((treble / bass).log2())) as f32
    } else {
        bass + (treble - bass) * t
    }
}

/// The instrument kit. The fields are its settings and where its inputs rest.
#[derive(Clone)]
pub struct InstrumentKit {
    /// What it started as, which the instrument setting says and sets.
    pub instrument: Instrument,
    pub exciter: Exciter,
    pub part: Part,
    /// A part of modes: how many, 1 to [`MOST_MODES`], and a plate's length over its width.
    pub part_modes: usize,
    pub part_aspect: f32,
    /// The most strings to a note, 1 to [`MOST_STRINGS`], and the keys from which a note has two
    /// and three, where the most allows.
    pub strings: usize,
    pub two_from: u8,
    pub three_from: u8,
    /// The highest key with a damper; above it the part rings until it dies.
    pub dampers_to: u8,
    pub body: KitBody,
    /// The soundboard's modes, 1 to [`MOST_MODES`], and a plate's length over its width.
    pub modes: usize,
    pub aspect: f32,
    pub rests: Rests,
    /// The part's modes, for a part of modes, and the soundboard's, each made whenever a setting
    /// that says what they are is set.
    part_shapes: Option<Arc<Modes>>,
    shapes: Arc<Modes>,
}

/// Where the kit's inputs rest, in the order of its inputs; a pair is the bass end and then the
/// treble.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rests {
    pub pitch: f32,
    pub hardness: (f32, f32),
    pub dynamics: f32,
    pub stiffening: f32,
    pub noise: f32,
    pub give: (f32, f32),
    pub bounce_time: f32,
    pub bounciness: f32,
    pub detune: f32,
    pub stiffness: (f32, f32),
    pub decay: (f32, f32),
    pub top_decay: (f32, f32),
    pub strike_point: (f32, f32),
    pub pickup_point: (f32, f32),
    pub level: (f32, f32),
    pub damped_decay: (f32, f32),
    pub board_frequency: f32,
    pub board_decay: f32,
    pub board_top_decay: f32,
    pub board_strike: f32,
    pub board_pickup: f32,
    pub board_level: f32,
}

impl std::fmt::Debug for InstrumentKit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstrumentKit")
            .field("instrument", &self.instrument)
            .field("exciter", &self.exciter)
            .field("part", &self.part)
            .field("part_modes", &self.part_modes)
            .field("part_aspect", &self.part_aspect)
            .field("strings", &self.strings)
            .field("two_from", &self.two_from)
            .field("three_from", &self.three_from)
            .field("dampers_to", &self.dampers_to)
            .field("body", &self.body)
            .field("modes", &self.modes)
            .field("aspect", &self.aspect)
            .field("rests", &self.rests)
            .finish_non_exhaustive()
    }
}

impl PartialEq for InstrumentKit {
    fn eq(&self, other: &Self) -> bool {
        self.instrument == other.instrument
            && self.exciter == other.exciter
            && self.part == other.part
            && self.part_modes == other.part_modes
            && self.part_aspect == other.part_aspect
            && self.strings == other.strings
            && self.two_from == other.two_from
            && self.three_from == other.three_from
            && self.dampers_to == other.dampers_to
            && self.body == other.body
            && self.modes == other.modes
            && self.aspect == other.aspect
            && self.rests == other.rests
    }
}

impl InstrumentKit {
    // The voice half's inputs, numbered as the module has them and as the voice body has them.
    pub const PITCH: usize = 0;
    pub const BASS_HARDNESS: usize = 1;
    pub const TREBLE_HARDNESS: usize = 2;
    pub const DYNAMICS: usize = 3;
    pub const STIFFENING: usize = 4;
    pub const NOISE: usize = 5;
    pub const BASS_GIVE: usize = 6;
    pub const TREBLE_GIVE: usize = 7;
    pub const BOUNCE_TIME: usize = 8;
    pub const BOUNCINESS: usize = 9;
    pub const DETUNE: usize = 10;
    pub const BASS_STIFFNESS: usize = 11;
    pub const TREBLE_STIFFNESS: usize = 12;
    pub const BASS_DECAY: usize = 13;
    pub const TREBLE_DECAY: usize = 14;
    pub const BASS_TOP_DECAY: usize = 15;
    pub const TREBLE_TOP_DECAY: usize = 16;
    pub const BASS_STRIKE_POINT: usize = 17;
    pub const TREBLE_STRIKE_POINT: usize = 18;
    pub const BASS_PICKUP_POINT: usize = 19;
    pub const TREBLE_PICKUP_POINT: usize = 20;
    pub const BASS_LEVEL: usize = 21;
    pub const TREBLE_LEVEL: usize = 22;
    pub const BASS_DAMPED_DECAY: usize = 23;
    pub const TREBLE_DAMPED_DECAY: usize = 24;
    /// How many inputs the voice half has.
    pub const VOICE_INPUTS: usize = 25;
    // The whole half's inputs, numbered as the module has them; the whole body has each at its
    // number less VOICE_INPUTS, and the link after them.
    pub const BOARD_FREQUENCY: usize = 25;
    pub const BOARD_DECAY: usize = 26;
    pub const BOARD_TOP_DECAY: usize = 27;
    pub const BOARD_STRIKE_POINT: usize = 28;
    pub const BOARD_PICKUP_POINT: usize = 29;
    pub const BOARD_LEVEL: usize = 30;
    /// The link's place among the whole body's inputs.
    const LINK: usize = 6;
    // The outputs, both of the whole half; the voice body's one output is the link.
    pub const AUDIO: usize = 0;
    pub const STRINGS: usize = 1;

    /// The kit as `instrument` starts it.
    pub fn of(instrument: Instrument) -> Self {
        match instrument {
            Instrument::Piano => Self::piano(),
            Instrument::Marimba => Self::marimba(),
        }
    }

    /// The piano, as patches/piano.calmsynth had it from parts. The patch's functions of the
    /// key ran over the whole MIDI range, 0 to 127, so what they came to at A0 and C8 is what the
    /// pairs rest at; and the patch's hardness went through a modulation whose range was stale,
    /// 200 to 3000 Hz mapped onto 150 to 9000, so the hammer the patch was voiced and measured
    /// with ran from about 450 Hz at A0 to 15 kHz at C8, and that is the pair here: with a softer
    /// treble hammer, whose contact outlasts the string's period, the felt feeding on the
    /// returning wave at a give of 1.6 blew the top two keys up by 20 dB.
    pub fn piano() -> Self {
        let (modes, aspect) = (48, 1.6);
        Self {
            instrument: Instrument::Piano,
            exciter: Exciter::FeltHammer,
            part: Part::Strings,
            part_modes: 24,
            part_aspect: 1.5,
            strings: 3,
            two_from: 30,
            three_from: 43,
            dampers_to: 88,
            body: KitBody::Plate,
            modes,
            aspect,
            rests: Rests {
                pitch: 0.0,
                hardness: (450.0, 15000.0),
                dynamics: 14.0,
                stiffening: 1.5,
                noise: 0.03,
                give: (0.63, 1.62),
                bounce_time: 0.0,
                bounciness: 0.5,
                detune: 0.025,
                stiffness: (0.000214, 0.00502),
                decay: (8.2, 1.7),
                top_decay: (1.15, 0.38),
                strike_point: (0.107, 0.0666),
                pickup_point: (0.75, 0.75),
                level: (0.0, 0.0),
                damped_decay: (0.12, 0.12),
                board_frequency: 85.0,
                board_decay: 0.6,
                board_top_decay: 0.25,
                board_strike: 0.3,
                board_pickup: 0.65,
                board_level: -14.0,
            },
            part_shapes: None,
            shapes: Arc::new(Modes::new(Body::Plate { aspect }, modes)),
        }
    }

    /// A marimba: a bar of 24 modes for each note, struck near its middle by a round mallet of
    /// yarn, softer in the bass, heard everywhere, ringing a second and a half in the bass and a
    /// third of one at the top, with no dampers and no board; the resonator tubes under the bars
    /// are to come. Claude's first numbers, from the marimba patch of 3 October 2026 and the
    /// physics, not measured against a marimba.
    pub fn marimba() -> Self {
        let piano = Self::piano();
        Self {
            instrument: Instrument::Marimba,
            exciter: Exciter::RoundHammer,
            part: Part::Bar,
            part_modes: 24,
            part_aspect: 1.5,
            strings: 1,
            dampers_to: 0,
            body: KitBody::None,
            rests: Rests {
                hardness: (600.0, 3000.0),
                dynamics: 14.0,
                stiffening: 1.0,
                noise: 0.02,
                stiffness: (0.0, 0.0),
                decay: (1.5, 0.3),
                top_decay: (0.6, 0.15),
                strike_point: (0.45, 0.45),
                pickup_point: (0.3, 0.3),
                // A bar of modes under this mallet is about 24 dB under the piano's strings
                // before its level, measured on the phrase both are rendered with.
                level: (18.0, 18.0),
                damped_decay: (0.1, 0.1),
                ..piano.rests
            },
            part_shapes: Some(Arc::new(Modes::new(Body::Bar, 24))),
            ..piano
        }
    }

    /// The same, with its part found again for these settings.
    fn with_part(self, part: Part, modes: usize, aspect: f32) -> Self {
        Self {
            part,
            part_modes: modes,
            part_aspect: aspect,
            part_shapes: part.body(aspect).map(|body| Arc::new(Modes::new(body, modes))),
            ..self
        }
    }

    /// The same, with its soundboard's modes found again for these settings.
    fn reshaped(self, modes: usize, aspect: f32) -> Self {
        Self {
            modes,
            aspect,
            shapes: Arc::new(Modes::new(Body::Plate { aspect }, modes)),
            ..self
        }
    }

    fn key_setting(name: &'static str, value: u8, category: &'static str) -> Setting {
        Setting {
            category,
            name,
            value: SettingValue::Key { value },
        }
    }

    fn choice(
        name: &'static str,
        category: &'static str,
        chosen: usize,
        options: &'static [&'static str],
    ) -> Setting {
        Setting {
            category,
            name,
            value: SettingValue::Choice { chosen, options },
        }
    }
}

impl ModuleSpec for InstrumentKit {
    fn name(&self) -> &'static str {
        "instrument kit"
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![
            Self::choice(
                "instrument",
                "",
                INSTRUMENTS.iter().position(|&i| i == self.instrument).unwrap_or(0),
                options::INSTRUMENTS,
            ),
            Self::choice(
                "exciter",
                "hammer",
                EXCITERS.iter().position(|&e| e == self.exciter).unwrap_or(0),
                options::EXCITERS,
            ),
            Self::choice(
                "part",
                "part",
                PARTS.iter().position(|&p| p == self.part).unwrap_or(0),
                options::PARTS,
            ),
            Setting {
                category: "part",
                name: "part modes",
                value: SettingValue::Whole {
                    value: self.part_modes as i64,
                    least: 1,
                    most: MOST_MODES as i64,
                },
            },
        ];
        if self.part == Part::Plate {
            settings.push(Setting {
                category: "part",
                name: "part aspect",
                value: SettingValue::Number {
                    value: f64::from(self.part_aspect),
                    unit: "",
                },
            });
        }
        settings.extend([
            Setting {
                category: "part",
                name: "strings",
                value: SettingValue::Whole {
                    value: self.strings as i64,
                    least: 1,
                    most: MOST_STRINGS as i64,
                },
            },
            Self::key_setting("two strings from", self.two_from, "part"),
            Self::key_setting("three strings from", self.three_from, "part"),
            Self::key_setting("dampers to", self.dampers_to, "dampers"),
            Self::choice(
                "body",
                "soundboard",
                BODIES.iter().position(|&b| b == self.body).unwrap_or(0),
                options::BODIES,
            ),
            Setting {
                category: "soundboard",
                name: "modes",
                value: SettingValue::Whole {
                    value: self.modes as i64,
                    least: 1,
                    most: MOST_MODES as i64,
                },
            },
        ]);
        if self.body == KitBody::Plate {
            settings.push(Setting {
                category: "soundboard",
                name: "aspect",
                value: SettingValue::Number {
                    value: f64::from(self.aspect),
                    unit: "",
                },
            });
        }
        settings
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let changed = self.clone();
        let key = || change.whole(0, 127).map(|key| key as u8);
        let aspect = |given: f64| -> Result<f32, EditError> {
            if (1.0..=16.0).contains(&given) {
                Ok(given as f32)
            } else {
                Err(EditError::OutOfRange)
            }
        };
        Ok(Arc::new(match name {
            "instrument" => Self::of(INSTRUMENTS[change.choice(options::INSTRUMENTS)?]),
            "exciter" => Self {
                exciter: EXCITERS[change.choice(options::EXCITERS)?],
                ..changed
            },
            "part" => {
                let part = PARTS[change.choice(options::PARTS)?];
                changed.with_part(part, self.part_modes, self.part_aspect)
            }
            "part modes" => {
                let modes = change.whole(1, MOST_MODES as i64)? as usize;
                changed.with_part(self.part, modes, self.part_aspect)
            }
            "part aspect" => {
                let aspect = aspect(change.number()?)?;
                changed.with_part(self.part, self.part_modes, aspect)
            }
            "strings" => Self {
                strings: change.whole(1, MOST_STRINGS as i64)? as usize,
                ..changed
            },
            "two strings from" => Self {
                two_from: key()?,
                ..changed
            },
            "three strings from" => Self {
                three_from: key()?,
                ..changed
            },
            "dampers to" => Self {
                dampers_to: key()?,
                ..changed
            },
            "body" => Self {
                body: BODIES[change.choice(options::BODIES)?],
                ..changed
            },
            "modes" => {
                let modes = change.whole(1, MOST_MODES as i64)? as usize;
                changed.reshaped(modes, self.aspect)
            }
            "aspect" => {
                let aspect = aspect(change.number()?)?;
                changed.reshaped(self.modes, aspect)
            }
            _ => return Err(EditError::NoSuchSetting),
        }))
    }

    /// The instrument setting starts the kit afresh, every rest where the instrument has it.
    fn forgets_rests(&self, name: &str, _: &SettingChange) -> Vec<usize> {
        if name == "instrument" {
            (0..self.inputs().len()).collect()
        } else {
            Vec::new()
        }
    }

    fn inputs(&self) -> Vec<Input> {
        let r = &self.rests;
        let felt = self.exciter == Exciter::FeltHammer;
        let strings = self.part == Part::Strings;
        let board = self.body != KitBody::None;
        let number = |name: &'static str, rest: f32, depth: (f32, f32), nudge: f32| {
            Input::parameter(name, rest, Combines::Adds)
                .depth(depth.0, depth.1)
                .nudged_by(nudge)
        };
        let seconds = |name: &'static str, rest: f32, depth: f32, nudge: f32| {
            number(name, rest, (0.0, depth), nudge).unit("seconds")
        };
        let hertz = |name: &'static str, rest: f32| {
            number(name, rest, (0.0, 1000.0), 100.0).unit("Hz")
        };
        let place = |name: &'static str, rest: f32| number(name, rest, (0.0, 0.1), 0.01);
        let db = |name: &'static str, rest: f32| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("dB")
                .range(-60.0, 24.0)
                .depth(-6.0, 6.0)
                .nudged_by(1.0)
        };
        let stiffness = |name: &'static str, rest: f32| {
            Input::parameter(name, rest, Combines::Adds)
                .range(0.0, 0.1)
                .depth(0.0, 0.001)
                .nudged_by(0.0001)
        };
        const HAMMER: &str = "hammer";
        const PART: &str = "part";
        const DAMPERS: &str = "dampers";
        const BOARD: &str = "soundboard";
        vec![
            Input::pitch("pitch", r.pitch, 1.0),
            hertz("bass hardness", r.hardness.0).in_category(HAMMER),
            hertz("treble hardness", r.hardness.1).in_category(HAMMER),
            db("dynamics", r.dynamics)
                .range(0.0, 60.0)
                .depth(0.0, 6.0)
                .in_category(HAMMER),
            number("stiffening", r.stiffening, (0.0, 1.0), 0.1)
                .unit("octaves")
                .range(0.0, 4.0)
                .in_category(HAMMER),
            number("noise", r.noise, (0.0, 0.25), 0.05).in_category(HAMMER),
            number("bass give", r.give.0, (0.0, 1.0), 0.1)
                .range(0.0, 4.0)
                .used(felt)
                .in_category(HAMMER),
            number("treble give", r.give.1, (0.0, 1.0), 0.1)
                .range(0.0, 4.0)
                .used(felt)
                .in_category(HAMMER),
            seconds("bounce time", r.bounce_time, 0.1, 0.01)
                .range(0.0, 1.0)
                .in_category(HAMMER),
            number("bounciness", r.bounciness, (0.0, 0.1), 0.05).in_category(HAMMER),
            number("detune", r.detune, (0.0, 0.05), 0.01)
                .unit("semitones")
                .range(0.0, 1.0)
                .used(strings && self.strings > 1)
                .in_category(PART),
            stiffness("bass stiffness", r.stiffness.0)
                .used(strings || self.part == Part::ModalString)
                .in_category(PART),
            stiffness("treble stiffness", r.stiffness.1)
                .used(strings || self.part == Part::ModalString)
                .in_category(PART),
            seconds("bass decay", r.decay.0, 1.0, 0.1)
                .range(0.0, 60.0)
                .in_category(PART),
            seconds("treble decay", r.decay.1, 1.0, 0.1)
                .range(0.0, 60.0)
                .in_category(PART),
            seconds("bass top decay", r.top_decay.0, 0.5, 0.05).in_category(PART),
            seconds("treble top decay", r.top_decay.1, 0.5, 0.05).in_category(PART),
            place("bass strike point", r.strike_point.0).in_category(PART),
            place("treble strike point", r.strike_point.1).in_category(PART),
            place("bass pickup point", r.pickup_point.0)
                .used(!strings)
                .in_category(PART),
            place("treble pickup point", r.pickup_point.1)
                .used(!strings)
                .in_category(PART),
            db("bass level", r.level.0).in_category(PART),
            db("treble level", r.level.1).in_category(PART),
            seconds("bass damped decay", r.damped_decay.0, 0.1, 0.01).in_category(DAMPERS),
            seconds("treble damped decay", r.damped_decay.1, 0.1, 0.01).in_category(DAMPERS),
            Input::frequency("frequency", r.board_frequency)
                .used(board)
                .in_category(BOARD)
                .whole(),
            seconds("decay", r.board_decay, 1.0, 0.1)
                .used(board)
                .in_category(BOARD)
                .whole(),
            seconds("top decay", r.board_top_decay, 0.5, 0.05)
                .used(board)
                .in_category(BOARD)
                .whole(),
            place("strike point", r.board_strike)
                .used(board)
                .in_category(BOARD)
                .whole(),
            place("pickup point", r.board_pickup)
                .used(board)
                .in_category(BOARD)
                .whole(),
            db("level", r.board_level).used(board).in_category(BOARD).whole(),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::audio("audio").whole(),
            Output::audio("strings").whole(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn link_channels(&self) -> usize {
        2
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let rate = config.sample_rate as f32;
        let each = match self.part_shapes {
            None => {
                let line =
                    Line::storage_len(KarplusStrong::longest(LOWEST, rate)) * size_of::<f32>();
                MOST_STRINGS * (size_of::<KarplusStrong>() + line)
                    + 2 * Place::storage_len(LOWEST, rate) * size_of::<f32>()
            }
            Some(_) => {
                let lanes = self.part_modes.div_ceil(LANES);
                lanes * (size_of::<Lane>() + size_of::<Tuned>() + 3 * size_of::<[f32; LANES]>())
            }
        };
        Each::<KitVoice>::memory(voices) + voices * each
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let mut voice = 0;
        Each::build(numbering.count, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            let part = match &self.part_shapes {
                None => KitPart::Strings(StringsPart {
                    strings: (0..MOST_STRINGS)
                        .map(|_| KarplusStrong::new(LOWEST, rate))
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                    copies: 1,
                    struck: Place::new(LOWEST, rate),
                    felt_place: Place::new(LOWEST, rate),
                    ratios: [1.0; MOST_STRINGS],
                    detune_was: u32::MAX,
                    quiet_for: u32::MAX,
                    rings_within: (2.0 * rate / LOWEST).ceil() as u32,
                }),
                Some(shapes) => {
                    let lanes = self.part_modes.div_ceil(LANES);
                    KitPart::Modes(ModalPart {
                        shapes: Arc::clone(shapes),
                        modes: self.part_modes,
                        state: vec![Lane::default(); lanes].into_boxed_slice(),
                        tuned: vec![Tuned::default(); lanes].into_boxed_slice(),
                        heard: vec![[0.0; LANES]; lanes].into_boxed_slice(),
                        drive: vec![[0.0; LANES]; lanes].into_boxed_slice(),
                        felt: vec![[0.0; LANES]; lanes].into_boxed_slice(),
                        last: [u32::MAX; 6],
                        due: 0,
                        still: true,
                    })
                }
            };
            KitVoice {
                blow: Blow::shaped(match self.exciter {
                    Exciter::FeltHammer => BlowShape::Felt,
                    Exciter::RoundHammer => BlowShape::Round,
                }),
                felt: self.exciter == Exciter::FeltHammer,
                bounces: None,
                pending: false,
                random: seed(number),
                part,
                last_struck: 0.0,
                damped: false,
                released: 0,
                rings: 0.0,
                settings: VoiceSettings {
                    strings: self.strings,
                    two_from: self.two_from,
                    three_from: self.three_from,
                    dampers_to: self.dampers_to,
                    evened: self.part == Part::Strings,
                },
                rate,
            }
        })
    }

    fn whole_memory(&self, _: &EngineConfig) -> usize {
        let lanes = self.modes.div_ceil(LANES);
        size_of::<KitWhole>()
            + lanes * (size_of::<Lane>() + size_of::<Tuned>() + 2 * size_of::<[f32; LANES]>())
    }

    fn build_whole(&self, config: &EngineConfig) -> Box<dyn Module> {
        let lanes = self.modes.div_ceil(LANES);
        Box::new(KitWhole {
            shapes: Arc::clone(&self.shapes),
            modes: self.modes,
            body: self.body,
            rate: config.sample_rate,
            state: vec![Lane::default(); lanes].into_boxed_slice(),
            tuned: vec![Tuned::default(); lanes].into_boxed_slice(),
            heard: vec![[0.0; LANES]; lanes].into_boxed_slice(),
            drive: vec![[0.0; LANES]; lanes].into_boxed_slice(),
            last: [u32::MAX; 6],
            due: 0,
            still: true,
            gain: 0.0,
        })
    }
}

/// The settings a voice keeps.
#[derive(Clone, Copy)]
struct VoiceSettings {
    strings: usize,
    two_from: u8,
    three_from: u8,
    dampers_to: u8,
    /// Whether the keys are evened by the strings' table.
    evened: bool,
}

/// The bounces still to come, as the mallet has them.
#[derive(Clone, Copy)]
struct Bounces {
    countdown: u32,
    gap: f64,
    share: f32,
    keeps: f32,
}

/// The inputs as one voice hears them at a sample, the pairs taken at the voice's key.
#[derive(Clone, Copy)]
struct Heard {
    hertz: f32,
    hardness: f32,
    dynamics: f32,
    stiffening: f32,
    noise: f32,
    give: f32,
    bounce_time: f32,
    bounciness: f32,
    detune: f32,
    stiffness: f32,
    decay: f32,
    top_decay: f32,
    strike_point: f32,
    pickup_point: f32,
    level: f32,
    damped_decay: f32,
}

/// The strings of a note: one to three lines with the strike point's comb on what goes in and
/// the comb at the strike point on what comes round, for what the hammer feels.
struct StringsPart {
    strings: Box<[KarplusStrong]>,
    /// How many of them sound for this note, from its key.
    copies: usize,
    struck: Place,
    felt_place: Place,
    ratios: [f32; MOST_STRINGS],
    detune_was: u32,
    /// Samples since the strings were last loud enough to hear, and within how many they are
    /// taken to ring still.
    quiet_for: u32,
    rings_within: u32,
}

/// A part of modes, as the resonator has them, driven at the strike point and heard at the
/// pickup point, the felt feeling it at the strike point.
struct ModalPart {
    shapes: Arc<Modes>,
    modes: usize,
    state: Box<[Lane]>,
    tuned: Box<[Tuned]>,
    /// For each mode, how far it moves at the pickup point, how hard the blow drives it at the
    /// strike point, and how far it moves at the strike point, for the felt.
    heard: Box<[[f32; LANES]]>,
    drive: Box<[[f32; LANES]]>,
    felt: Box<[[f32; LANES]]>,
    /// What the inputs were heard as when the modes were last tuned, to the bit.
    last: [u32; 6],
    /// Samples until the inputs are next looked at.
    due: u32,
    /// Whether every mode is at rest, exactly.
    still: bool,
}

enum KitPart {
    Strings(StringsPart),
    Modes(ModalPart),
}

struct KitVoice {
    blow: Blow,
    felt: bool,
    bounces: Option<Bounces>,
    /// Whether a note has begun and its blow is still to be struck, at the next sample.
    pending: bool,
    random: u64,
    part: KitPart,
    /// The part where it is struck, a sample ago.
    last_struck: f32,
    /// Whether this note's key has a damper.
    damped: bool,
    /// Samples since the key was let go, and the decay last heard, in seconds.
    released: u32,
    rings: f32,
    settings: VoiceSettings,
    rate: f32,
}

impl KitVoice {
    /// The inputs at sample `at`, for a note at `key`.
    fn hear(inputs: &VoiceInputs<'_>, at: usize, key: f32) -> Heard {
        let t = along(key);
        let mono = |port: usize| inputs.mono(port)[at];
        let pair = |bass: usize, treble: usize| between(mono(bass), mono(treble), t);
        Heard {
            hertz: inputs.stereo(InstrumentKit::PITCH)[0][at],
            hardness: pair(InstrumentKit::BASS_HARDNESS, InstrumentKit::TREBLE_HARDNESS),
            dynamics: mono(InstrumentKit::DYNAMICS),
            stiffening: mono(InstrumentKit::STIFFENING),
            noise: mono(InstrumentKit::NOISE),
            give: pair(InstrumentKit::BASS_GIVE, InstrumentKit::TREBLE_GIVE),
            bounce_time: mono(InstrumentKit::BOUNCE_TIME),
            bounciness: mono(InstrumentKit::BOUNCINESS),
            detune: mono(InstrumentKit::DETUNE),
            stiffness: pair(InstrumentKit::BASS_STIFFNESS, InstrumentKit::TREBLE_STIFFNESS),
            decay: pair(InstrumentKit::BASS_DECAY, InstrumentKit::TREBLE_DECAY),
            top_decay: pair(InstrumentKit::BASS_TOP_DECAY, InstrumentKit::TREBLE_TOP_DECAY),
            strike_point: pair(
                InstrumentKit::BASS_STRIKE_POINT,
                InstrumentKit::TREBLE_STRIKE_POINT,
            ),
            pickup_point: pair(
                InstrumentKit::BASS_PICKUP_POINT,
                InstrumentKit::TREBLE_PICKUP_POINT,
            ),
            level: mono(InstrumentKit::BASS_LEVEL)
                + (mono(InstrumentKit::TREBLE_LEVEL) - mono(InstrumentKit::BASS_LEVEL)) * t,
            damped_decay: pair(
                InstrumentKit::BASS_DAMPED_DECAY,
                InstrumentKit::TREBLE_DAMPED_DECAY,
            ),
        }
    }

    /// Strikes: a blow of `share` of what the note's velocity makes, as the mallet strikes.
    fn strike(&mut self, heard: &Heard, velocity: f32, share: f32) {
        let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
        let velocity = if velocity.is_finite() {
            velocity.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let softer = decibels::gain(-finite(heard.dynamics).max(0.0) * (1.0 - velocity));
        let duller = finite(heard.stiffening).max(0.0) * (1.0 - velocity * share);
        let hardness = finite(heard.hardness).max(0.0) * exp2(f64::from(-duller)) as f32;
        let length = mallet::contact(hardness, self.rate);
        let peak = softer * share * mallet::height(hardness, self.rate);
        self.blow.begin(length, peak, finite(heard.noise));
    }

    /// Sets the bounces that follow a note's blow.
    fn let_fall(&mut self, heard: &Heard, velocity: f32) {
        let (time, keeps) = (heard.bounce_time, heard.bounciness);
        self.bounces = None;
        if !(time > 0.0 && keeps > 0.0 && time.is_finite()) {
            return;
        }
        let keeps = keeps.min(MOST_BOUNCINESS);
        let gap = f64::from(time.min(10.0))
            * f64::from(velocity.clamp(0.0, 1.0))
            * f64::from(self.rate);
        if gap > f64::from(self.blow.length()) {
            self.bounces = Some(Bounces {
                countdown: gap.round() as u32,
                gap,
                share: keeps,
                keeps,
            });
        }
    }

    /// What the note at `key` has: so many strings, and a damper or none.
    fn for_key(&mut self, key: u8) {
        self.damped = key <= self.settings.dampers_to;
        if let KitPart::Strings(strings) = &mut self.part {
            let by_register = if key < self.settings.two_from {
                1
            } else if key < self.settings.three_from {
                2
            } else {
                3
            };
            strings.copies = by_register.min(self.settings.strings).max(1);
            // The strings' pitches are for so many strings: found again at the next sample.
            strings.detune_was = u32::MAX;
        }
    }

    /// The decay and top decay as the part hears them: the damped decay with the damper down.
    fn damping(&self, heard: &Heard, gate: bool) -> (f32, f32) {
        if self.damped && !gate {
            let damped = heard.damped_decay.min(heard.decay);
            (damped, heard.top_decay.min(damped))
        } else {
            (heard.decay, heard.top_decay)
        }
    }
}

impl StringsPart {
    /// The strings' pitches over the note's, from the detune: the outermost the detune either
    /// side, the rest evenly between, as the string module has them.
    fn retune(&mut self, detune: f32) {
        self.detune_was = detune.to_bits();
        let detune = if detune.is_finite() {
            f64::from(detune)
        } else {
            0.0
        };
        let copies = self.copies;
        for (copy, ratio) in self.ratios.iter_mut().enumerate().take(copies) {
            *ratio = if copies == 1 {
                1.0
            } else {
                let along = 2.0 * copy as f64 / (copies - 1) as f64 - 1.0;
                exp2(along * detune / 12.0) as f32
            };
        }
    }

    /// One sample: the force in through the strike point's comb, the strings read in turn and
    /// run together, what they give, and what the strings do where they are struck.
    fn sample(&mut self, force: f32, heard: &Heard, decay: f32, top: f32, rate: f32) -> (f32, f32) {
        if heard.detune.to_bits() != self.detune_was {
            self.retune(heard.detune);
        }
        let hertz = heard.hertz;
        let x = self.struck.next(force, heard.strike_point, hertz, rate);
        let copies = self.copies;
        let mut read = [0.0f32; MOST_STRINGS];
        let strings = &mut self.strings[..copies];
        let (first, others) = strings.split_first_mut().expect("a note has a string");
        read[0] = first.read_tuned(hertz * self.ratios[0], decay, top, heard.stiffness, None);
        let ratios = &self.ratios[1..copies];
        for (read, (string, &ratio)) in read[1..copies]
            .iter_mut()
            .zip(others.iter_mut().zip(ratios))
        {
            string.adopt_fit(first);
            *read = string.read_tuned(hertz * ratio, decay, top, heard.stiffness, None);
        }
        let rung = if copies == 1 {
            first.rest(x, read[0])
        } else {
            KarplusStrong::rest_many(strings, x, &mut read[..copies]);
            let mut sum = 0.0;
            for &heard in &read[..copies] {
                sum += heard;
            }
            sum / copies as f32
        };
        let struck = x + self.felt_place.next(rung, heard.strike_point, hertz, rate);
        (rung, struck)
    }

    fn clear(&mut self) {
        for string in self.strings.iter_mut() {
            string.clear();
        }
        self.struck.clear();
        self.felt_place.clear();
        self.quiet_for = u32::MAX;
    }
}

impl ModalPart {
    /// Tunes the modes to `heard`, where anything has moved since they were last tuned.
    fn tune(&mut self, heard: &Heard, decay: f32, top: f32, rate: f32) {
        let now = [
            heard.hertz.to_bits(),
            decay.to_bits(),
            top.to_bits(),
            heard.stiffness.to_bits(),
            heard.strike_point.to_bits(),
            heard.pickup_point.to_bits(),
        ];
        if now == self.last {
            return;
        }
        let places_moved = now[4..] != self.last[4..];
        self.last = now;
        let (modes, lanes) = (self.modes, self.modes.div_ceil(LANES));
        let rate = f64::from(rate);
        if places_moved {
            let per_sample = (modal::DRIVE / rate) as f32;
            for k in 0..lanes * LANES {
                let (lane, l) = (k / LANES, k % LANES);
                if k >= modes {
                    (self.heard[lane][l], self.drive[lane][l], self.felt[lane][l]) = (0.0, 0.0, 0.0);
                    continue;
                }
                let struck = self.shapes.shape(k, heard.strike_point);
                self.heard[lane][l] = self.shapes.shape(k, heard.pickup_point);
                self.drive[lane][l] = struck * self.shapes.weight(k) * per_sample;
                self.felt[lane][l] = struck;
            }
        }
        let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
        let decay = f64::from(finite(decay, 1000.0).clamp(0.001, 1000.0));
        let top = f64::from(finite(top, 1000.0).clamp(0.001, 1000.0));
        let lowest = f64::from(finite(heard.hertz, 440.0)).clamp(0.0, rate);
        let top_hertz = TOP_HERTZ.max(2.0 * lowest).min(0.45 * rate);
        let loss = Loss::new(decay, top, lowest, top_hertz);
        let stiffness = f64::from(finite(heard.stiffness, 0.0).clamp(0.0, 0.1));
        let per_rate = 1.0 / rate;
        for lane in 0..lanes {
            let mut cycles = [1.0f64; LANES];
            let mut falls = [0.0f64; LANES];
            let mut below = [0.0f32; LANES];
            for l in 0..LANES {
                let k = lane * LANES + l;
                if k >= modes {
                    continue;
                }
                let at_hertz = lowest * self.shapes.ratio(k, stiffness);
                cycles[l] = at_hertz * per_rate;
                falls[l] = loss.at(at_hertz) * per_rate;
                below[l] = modal::below_half_the_rate(cycles[l]);
            }
            // A mode past half the rate is driven and heard as nothing.
            let drive: [f32; LANES] = std::array::from_fn(|l| self.drive[lane][l] * below[l]);
            self.tuned[lane].set(&cycles, &falls, &drive);
            for l in 0..LANES {
                if below[l] == 0.0 {
                    self.heard[lane][l] = 0.0;
                    self.felt[lane][l] = 0.0;
                }
            }
        }
    }

    /// One sample: the modes driven by the force and heard at the pickup point, and how far the
    /// part moves at the strike point, for the felt.
    fn sample(&mut self, force: f32) -> (f32, f32) {
        if force == 0.0 && self.still {
            return (0.0, 0.0);
        }
        self.still = false;
        let mut out = [0.0f32; 1];
        if force == 0.0 {
            modal::ring(&mut self.state, &self.tuned, &self.heard, &mut out);
        } else {
            modal::run(&mut self.state, &self.tuned, &self.heard, &[force], &mut out);
        }
        (out[0], modal::read(&self.state, &self.felt))
    }

    fn rest(&mut self) {
        self.state.fill(Lane::default());
        self.still = true;
    }
}

impl Voice for KitVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let span = inputs.span();
        let key = f32::from(note.key);
        // Where every input stands for the span, which a parameter nobody is moving does, the
        // pairs are taken once; else at every sample.
        let standing = (0..InstrumentKit::VOICE_INPUTS)
            .all(|port| port == InstrumentKit::PITCH || inputs.steady(port).is_some());
        let mut heard = Self::hear(&inputs, 0, key);
        let pitch = inputs.stereo(InstrumentKit::PITCH)[0];
        self.released = if note.gate {
            0
        } else {
            self.released.saturating_add(span as u32)
        };
        let evened_by = if self.settings.evened { evened(key) } else { 0.0 };
        let gain_standing = standing.then(|| decibels::gain(evened_by + heard.level));
        let [link_left, link_right] = outputs.stereo(0);
        for at in 0..span {
            if standing {
                heard.hertz = pitch[at];
            } else {
                heard = Self::hear(&inputs, at, key);
            }
            if self.pending {
                self.pending = false;
                self.for_key(note.key);
                self.strike(&heard, note.velocity, 1.0);
                self.let_fall(&heard, note.velocity);
                if let KitPart::Modes(part) = &mut self.part {
                    part.due = 0;
                }
            } else if let Some(mut bounces) = self.bounces {
                bounces.countdown = bounces.countdown.saturating_sub(1);
                if bounces.countdown == 0 {
                    self.strike(&heard, note.velocity, bounces.share);
                    bounces.gap *= f64::from(bounces.keeps);
                    bounces.share *= bounces.keeps;
                    bounces.countdown = bounces.gap.round() as u32;
                    let over = bounces.share < FAINTEST_BOUNCE
                        || bounces.gap <= f64::from(self.blow.length());
                    self.bounces = (!over).then_some(bounces);
                } else {
                    self.bounces = Some(bounces);
                }
            }
            // The hammer: a draw for each sample of a blow, whether or not it has noise in it.
            let noise = if self.blow.going() {
                draw(&mut self.random) as f32
            } else {
                0.0
            };
            let force = if self.felt {
                self.blow.next_felt(noise, self.last_struck, heard.give)
            } else {
                self.blow.next(noise)
            };
            let (decay, top) = self.damping(&heard, note.gate);
            self.rings = if heard.decay.is_finite() {
                heard.decay.clamp(0.001, 1000.0)
            } else {
                1000.0
            };
            let (given, struck) = match &mut self.part {
                KitPart::Strings(strings) => strings.sample(force, &heard, decay, top, self.rate),
                KitPart::Modes(part) => {
                    if part.due == 0 {
                        part.tune(&heard, decay, top, self.rate);
                        part.due = RETUNED_EVERY;
                    }
                    part.due -= 1;
                    part.sample(force)
                }
            };
            self.last_struck = struck;
            let gain = gain_standing.unwrap_or_else(|| decibels::gain(evened_by + heard.level));
            let out = given * gain;
            link_left[at] = out;
            link_right[at] = out;
        }
        match &mut self.part {
            KitPart::Strings(strings) => {
                strings.quiet_for = match link_left.iter().rposition(|out| out.abs() >= HELD_ABOVE) {
                    Some(last) => (span - 1 - last) as u32,
                    None => strings.quiet_for.saturating_add(span as u32),
                };
            }
            KitPart::Modes(part) => {
                // Modes far below anything heard are put at rest, so that a part left alone
                // costs nothing; looked at where a span ends on the grid, which is the same
                // however the spans are cut.
                if !part.still && part.due == 0 && modal::size(&part.state) < 1e-30 {
                    part.rest();
                }
            }
        }
    }

    fn note_on(&mut self, _: bool) {
        self.pending = true;
    }

    /// While the hammer is still to strike or in touch, and while the part rings on after the
    /// key: until it is 90 dB under full scale, and for no longer than one and a half of its
    /// decay.
    fn holds(&self) -> bool {
        if self.pending || self.blow.going() || self.bounces.is_some() {
            return true;
        }
        let longest = 1.5 * f64::from(self.rings) * f64::from(self.rate);
        if f64::from(self.released) >= longest {
            return false;
        }
        match &self.part {
            KitPart::Strings(strings) => strings.quiet_for < strings.rings_within,
            KitPart::Modes(part) => {
                !part.still && modal::loudness(&part.state, &part.heard) > HELD_ABOVE_SQUARED
            }
        }
    }

    fn ended(&mut self) {
        match &mut self.part {
            KitPart::Strings(strings) => strings.clear(),
            KitPart::Modes(part) => {
                part.rest();
                part.due = 0;
            }
        }
        self.last_struck = 0.0;
        self.blow.reset();
        self.bounces = None;
        self.pending = false;
    }
}

/// The whole half: the bridge, and the soundboard.
struct KitWhole {
    shapes: Arc<Modes>,
    modes: usize,
    body: KitBody,
    rate: f64,
    state: Box<[Lane]>,
    tuned: Box<[Tuned]>,
    heard: Box<[[f32; LANES]]>,
    drive: Box<[[f32; LANES]]>,
    /// What the board's inputs were heard as when it was last tuned, to the bit.
    last: [u32; 6],
    /// Samples until the inputs are next looked at.
    due: u32,
    /// Whether every mode is at rest, exactly.
    still: bool,
    /// The board's gain, from its level.
    gain: f32,
}

impl KitWhole {
    /// Tunes the modes to the inputs as they stand at sample `at`, where any has moved.
    fn tune(&mut self, inputs: &Inputs<'_>, at: usize) {
        let mono = |port: usize| inputs.mono(port - InstrumentKit::VOICE_INPUTS, 0)[at];
        let frequency = mono(InstrumentKit::BOARD_FREQUENCY);
        let decay = mono(InstrumentKit::BOARD_DECAY);
        let top = mono(InstrumentKit::BOARD_TOP_DECAY);
        let strike = mono(InstrumentKit::BOARD_STRIKE_POINT);
        let pickup = mono(InstrumentKit::BOARD_PICKUP_POINT);
        let level = mono(InstrumentKit::BOARD_LEVEL);
        let now = [frequency, decay, top, strike, pickup, level].map(f32::to_bits);
        if now == self.last {
            return;
        }
        if now[5] != self.last[5] {
            self.gain = decibels::gain(if level.is_finite() { level } else { -1000.0 });
        }
        if now[..5] == self.last[..5] {
            self.last = now;
            return;
        }
        self.last = now;
        let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
        let decay = finite(decay, 1000.0).clamp(0.001, 1000.0);
        let lowest = f64::from(finite(frequency, 85.0)).clamp(0.0, self.rate);
        let top_hertz = TOP_HERTZ.max(2.0 * lowest).min(0.45 * self.rate);
        let loss = Loss::new(f64::from(decay), f64::from(top), lowest, top_hertz);
        let per_sample = (modal::DRIVE / self.rate) as f32;
        let per_rate = 1.0 / self.rate;
        let lanes = self.modes.div_ceil(LANES);
        for lane in 0..lanes {
            let mut cycles = [1.0f64; LANES];
            let mut falls = [0.0f64; LANES];
            let mut heard = [0.0f32; LANES];
            let mut drive = [0.0f32; LANES];
            for l in 0..LANES {
                let k = lane * LANES + l;
                if k >= self.modes {
                    continue;
                }
                let at_hertz = lowest * self.shapes.ratio(k, 0.0);
                cycles[l] = at_hertz * per_rate;
                falls[l] = loss.at(at_hertz) * per_rate;
                heard[l] = self.shapes.shape(k, pickup) * modal::below_half_the_rate(cycles[l]);
                // The piano's board had its modes at 1 over the square root of their number.
                let level = 1.0 / ((k + 1) as f32).sqrt();
                drive[l] = self.shapes.shape(k, strike) * self.shapes.weight(k) * level * per_sample;
            }
            self.drive[lane] = drive;
            self.tuned[lane].set(&cycles, &falls, &self.drive[lane]);
            self.heard[lane] = heard;
        }
    }
}

impl Module for KitWhole {
    fn process(&mut self, _: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let link = inputs.stereo(InstrumentKit::LINK, 0);
        let mut voice = outputs.voice(0);
        let [audio, strings] = voice.stereo_pair(InstrumentKit::AUDIO, InstrumentKit::STRINGS);
        for (strings, link) in strings.into_iter().zip(link) {
            strings.copy_from_slice(link);
        }
        if self.body == KitBody::None {
            for (audio, link) in audio.into_iter().zip(link) {
                audio.copy_from_slice(link);
            }
            return;
        }
        // The board hears the left of the link, the two being alike; the right of the output is
        // the left. It is tuned every RETUNED_EVERY samples where an input has moved, in runs,
        // and its level is applied run by run too, so that the samples are the same however the
        // stream is cut into spans.
        let [left, right] = audio;
        let mut board = [0.0f32; CHUNK];
        let mut at = 0;
        while at < span {
            if self.due == 0 {
                self.tune(&inputs, at);
                self.due = RETUNED_EVERY;
            }
            let run = (self.due as usize).min(span - at);
            let (heard, out) = (&link[0][at..at + run], &mut board[..run]);
            let silence = heard.iter().all(|&x| x == 0.0);
            if self.still && silence {
                out.fill(0.0);
            } else {
                self.still = false;
                if silence {
                    modal::ring(&mut self.state, &self.tuned, &self.heard, out);
                } else {
                    modal::run(&mut self.state, &self.tuned, &self.heard, heard, out);
                }
            }
            for (k, &board) in out.iter().enumerate() {
                let mixed = heard[k] + board * self.gain;
                left[at + k] = mixed;
                right[at + k] = mixed;
            }
            self.due -= run as u32;
            at += run;
            // Modes far below anything heard are put at rest, so that a board left alone costs
            // nothing: looked at on the grid, which is the same however the spans are cut.
            if self.due == 0 && !self.still && modal::size(&self.state) < 1e-30 {
                self.state.fill(Lane::default());
                self.still = true;
            }
        }
    }
}
