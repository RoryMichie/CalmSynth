//! The grand piano kit: a piano by its physics, in one module (calmsynth_dsp::piano). Each note
//! is a hammer thrown at its strings; the strings are modes, up to three strings a note, each
//! moving two ways, ringing as they do when joined at the bridge; and every note's bridge is a
//! place on one soundboard, a plate of some hundreds of modes heard by a pair of microphones.
//!
//! It is beside the instrument kit, not in place of it. The instrument kit is any exciter on any
//! part through a body, each a few numbers a player sets, and its piano is those numbers set for
//! one. Here the numbers are a piano's own, a scale's lengths and tensions, hammers' masses and
//! felts, a board's stiffness and mass, in SI units, and what a player sets is what a player of a
//! piano could: how hard the hammers are, how they are thrown, where the microphones stand.
//!
//! A module of two halves (`module::Half`, docs/engine/voices.md). The voice half, `PianoVoice`,
//! is one note: the hammer, the strings' modes, their pull along themselves, the dampers, and the
//! knocks of the key. It gives no sound of its own to the patch but the strings output, the
//! bridge's force as sound; what it gives the whole half, down the link, is force in newtons at
//! each of the board's ten places (calmsynth_dsp::piano::bank): the strings' force on the bridge
//! at the two places either side of the key; and at the board's front edge, where the key is
//! along the keyboard, a share of the hammer's own force, which is the knock of a piano's attack
//! (Bank, 2000: the hammer's force reaches the board through the action and the case), with the
//! key's knocks on its bed. So a bass note's knock is on the left for a player, whose bass
//! strings cross the bridge far back and near the middle. The whole half,
//! `PianoWhole`, is the board, ringing with what the link brings, and the microphones.
//!
//! A piano is made once and kept: the scale, the board's modes, and every key's modes for a
//! board, a detune, and a tuning ([`Made`]); and what a pair of microphones hears of a board
//! ([`heard`]). Making takes a few tenths of a second on every core, on whatever thread builds,
//! never the audio thread; a second kit set alike shares the first's.
//!
//! What a note takes from the inputs it takes when it is struck: the hammer's speed and
//! hardness, where it strikes, and how long the strings ring. The pitch is followed while the
//! note rings, every [`RETUNED_EVERY`] samples from its blow; the levels are heard sample by
//! sample; the damped decay is taken when the key comes up.
//!
//! Tested in testing/tests/piano.rs.
//!
//! The whole half also holds the strings nobody struck (calmsynth_dsp::piano::sympathetic):
//! every key's, ringing with the bridge while its key is held, while the pedal is down, or above
//! the dampers' reach, and giving back to the bridge. A key a voice is playing is the voice's.
//!
//! Open: half-pedalling; the una corda; the hammer's flight after the key, which makes a soft
//! note late; each microphone its own level and delay; a key held after its voice has ended
//! rings with the bridge no more.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use calmsynth_dsp::decibels;
use calmsynth_dsp::oscillator::{offset_of, sin_of_phase};
use calmsynth_dsp::piano::bank::{self, BUSES, Bank, Hearing, MICROPHONES, Microphones};
use calmsynth_dsp::piano::board::{Board, Design};
use calmsynth_dsp::piano::scale::Scale;
use calmsynth_dsp::piano::strings::{self, Blow, Making, NoteModes};
use calmsynth_dsp::piano::sympathetic::{self, Sympathetic};

use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Inputs, Module, ModuleSpec, Note, Numbering, Output, Outputs, Voice,
    VoiceInputs, VoiceOutputs, Voices, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// How often a ringing note's pitch is looked at, in samples from its blow.
const RETUNED_EVERY: u32 = 16;

/// How often the board is looked at for having come to rest, in samples from its building.
const RESTED_EVERY: u32 = 4096;

/// What a pascal at a microphone is as sound: a note struck at 2 m/s is about a pascal at its
/// loudest, close to, and a full chord struck hard several times that. Through the summed voices
/// at the starting patch's amplitude of 0.25, which the kit's sound goes through since 27
/// November 2026, a moderate C4 is some 20 dB under full scale at its loudest and a hard chord of
/// twelve notes 2 under.
const PASCAL: f32 = 0.32;

/// What a newton on the bridge is in the strings output.
const NEWTON: f32 = 0.01;

/// The share of the hammer's force that reaches the board through the action and the case, at a
/// knock of 0 dB: Bank's (2000), found by ear.
const KNOCK_SHARE: f32 = 0.4;

/// The share of the strings' pull along themselves that moves the board, at a longitudinal of 0
/// dB: the bridge is rocked by it, and the board bent by the rocking.
const ALONG_SHARE: f32 = 0.2;

/// The key's knock on its bed: its momentum is that of [`KEY_MASS`] kilograms at a fifth of the
/// hammer's speed, of which [`BED_SHARE`] reaches the board, over [`KEY_DOWN`] seconds; and the
/// key's and the damper's return is a fixed [`KEY_UP_PUSH`] newton seconds over [`KEY_UP`].
const KEY_MASS: f32 = 0.08;
const BED_SHARE: f32 = 0.5;
const KEY_DOWN: f32 = 0.0015;
const KEY_UP_PUSH: f32 = 0.0008;
const KEY_UP: f32 = 0.003;

/// What reaches the board through the action and the case is what the case lets through: a
/// low pass of two poles here, in hertz. A piano's knock is a thump, not a click.
const CASE: f32 = 350.0;

/// A voice is held while the bridge's force was above this, in newtons, within the last
/// [`RINGS_WITHIN`] seconds: 90 dB under a blow's.
const HELD_ABOVE: f32 = 1e-3;
const RINGS_WITHIN: f32 = 0.05;

/// The grand piano kit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PianoKit {
    /// How many modes the soundboard has.
    pub modes: usize,
    pub microphones: Microphones,
    /// The most a string of a note is out of tune with the note, in cents.
    pub detune: f32,
    /// Whether the piano is tuned as a tuner tunes it, or to equal temperament.
    pub stretched: bool,
    /// The highest key with a damper.
    pub dampers_to: u8,
    /// Whether the strings nobody struck ring with the bridge: the halo under the pedal.
    pub sympathetic: bool,
}

impl Default for PianoKit {
    fn default() -> Self {
        Self {
            modes: 512,
            microphones: Microphones::Player,
            detune: 1.0,
            stretched: true,
            dampers_to: 88,
            sympathetic: true,
        }
    }
}

/// A piano as made: its scale, its board, and every key's modes.
struct Made {
    scale: Scale,
    board: Board,
    notes: Box<[NoteModes]>,
}

/// As many threads as there are cores, or `most`.
fn threads(most: usize) -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, most.max(1))
}

impl PianoKit {
    // The voice half's inputs, numbered as the module has them and as the voice body has them.
    pub const PITCH: usize = 0;
    pub const HAMMER_SPEED: usize = 1;
    pub const VELOCITY_CURVE: usize = 2;
    pub const HARDNESS: usize = 3;
    pub const STRIKE_POINT: usize = 4;
    pub const SUSTAIN: usize = 5;
    pub const DAMPED_DECAY: usize = 6;
    pub const LEVEL: usize = 7;
    pub const KNOCK: usize = 8;
    pub const LONGITUDINAL: usize = 9;
    pub const KEY_NOISE: usize = 10;
    /// How many inputs the voice half has.
    pub const VOICE_INPUTS: usize = 11;
    // The whole half's, numbered as the module has it; the whole body has it at its number less
    // VOICE_INPUTS, and the link after it.
    pub const WIDTH: usize = 11;
    pub const DIRECT: usize = 12;
    pub const SYMPATHETIC_LEVEL: usize = 13;
    /// The link's place among the whole body's inputs.
    const LINK: usize = 3;
    // The outputs: audio of the whole half, strings of the voice half. Each body has its own at
    // 0, and the voice body the link after it.
    pub const AUDIO: usize = 0;
    pub const STRINGS: usize = 1;
    const STRINGS_IN_VOICE_BODY: usize = 0;
    const LINK_OUT: usize = 1;

    /// The piano made for these settings, made the first time one set so is asked for and kept
    /// for the life of the program. Every key's modes are worked on every core at once.
    fn made(&self) -> Arc<Made> {
        type Key = (usize, u32, bool);
        static KEPT: OnceLock<Mutex<HashMap<Key, Arc<Made>>>> = OnceLock::new();
        let key = (self.modes, self.detune.to_bits(), self.stretched);
        let kept = KEPT.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some(found) = kept.lock().expect("no making panics").get(&key) {
            return Arc::clone(found);
        }
        // Made outside the lock: a second kit set alike may make one too, to the same end.
        let scale = Scale::new(self.stretched);
        let board = Board::new(Design::grand(self.modes));
        let making = Making { detune: f64::from(self.detune), ..Making::default() };
        let mut notes: Vec<Option<NoteModes>> = (0..128).map(|_| None).collect();
        let per_thread = 128usize.div_ceil(threads(16));
        std::thread::scope(|scope| {
            for (chunk_at, chunk) in notes.chunks_mut(per_thread).enumerate() {
                let (scale, board, making) = (&scale, &board, &making);
                scope.spawn(move || {
                    for (k, note) in chunk.iter_mut().enumerate() {
                        let key = (chunk_at * per_thread + k) as u8;
                        *note = Some(NoteModes::new(key, scale.key(key), board, making));
                    }
                });
            }
        });
        let notes = notes.into_iter().map(|note| note.expect("every key was made")).collect();
        let made = Arc::new(Made { scale, board, notes });
        Arc::clone(kept.lock().expect("no making panics").entry(key).or_insert(made))
    }

    /// What the kit's microphones hear of each of its board's modes, worked the first time and
    /// kept, a part of the modes on each core.
    fn heard(&self, board: &Board) -> Arc<Hearing> {
        type Key = (usize, Microphones);
        static KEPT: OnceLock<Mutex<HashMap<Key, Arc<Hearing>>>> = OnceLock::new();
        let key = (self.modes, self.microphones);
        let kept = KEPT.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some(found) = kept.lock().expect("no hearing panics").get(&key) {
            return Arc::clone(found);
        }
        let pair = self.microphones.pair(&board.design);
        let count = board.count();
        let mut heard = vec![[calmsynth_dsp::piano::eigen::Complex::ZERO; 2]; count];
        // The high modes cost the most, so the parts are dealt out a few modes at a time.
        let workers = threads(16);
        let next = std::sync::atomic::AtomicUsize::new(0);
        const AT_A_TIME: usize = 8;
        let parts: Mutex<Vec<(usize, Vec<[calmsynth_dsp::piano::eigen::Complex; 2]>)>> = Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                let (next, parts, pair) = (&next, &parts, &pair);
                scope.spawn(move || {
                    loop {
                        let from = next.fetch_add(AT_A_TIME, std::sync::atomic::Ordering::Relaxed);
                        if from >= count {
                            break;
                        }
                        let part = Hearing::part(board, pair, from, from + AT_A_TIME);
                        parts.lock().expect("no hearing panics").push((from, part));
                    }
                });
            }
        });
        for (from, part) in parts.into_inner().expect("no hearing panics") {
            heard[from..from + part.len()].copy_from_slice(&part);
        }
        let hearing = Arc::new(Hearing { heard: heard.into_boxed_slice() });
        Arc::clone(kept.lock().expect("no hearing panics").entry(key).or_insert(hearing))
    }
}

/// A setting's number as the shortest decimal that is this f32.
fn shortest(x: f32) -> f64 {
    format!("{x}").parse().unwrap_or(f64::from(x))
}

impl ModuleSpec for PianoKit {
    fn name(&self) -> &'static str {
        "grand piano"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "microphones",
                value: SettingValue::Choice {
                    chosen: MICROPHONES.iter().position(|&m| m == self.microphones).unwrap_or(0),
                    options: options::PIANO_MICROPHONES,
                },
            },
            Setting {
                category: "strings",
                name: "unison detune",
                value: SettingValue::Number { value: shortest(self.detune), unit: "cents" },
            },
            Setting { category: "strings", name: "stretch tuning", value: SettingValue::Switch(self.stretched) },
            Setting { category: "dampers", name: "dampers to", value: SettingValue::Key { value: self.dampers_to } },
            Setting { category: "strings", name: "sympathetic", value: SettingValue::Switch(self.sympathetic) },
            Setting {
                category: "soundboard",
                name: "soundboard modes",
                value: SettingValue::Whole { value: self.modes as i64, least: 64, most: 1024 },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let changed = *self;
        Ok(Arc::new(match name {
            "microphones" => Self { microphones: MICROPHONES[change.choice(options::PIANO_MICROPHONES)?], ..changed },
            "unison detune" => {
                let cents = change.number()?;
                if !(0.0..=50.0).contains(&cents) {
                    return Err(EditError::OutOfRange);
                }
                Self { detune: cents as f32, ..changed }
            }
            "stretch tuning" => Self { stretched: change.switch()?, ..changed },
            "dampers to" => Self { dampers_to: change.whole(0, 127)? as u8, ..changed },
            "sympathetic" => Self { sympathetic: change.switch()?, ..changed },
            "soundboard modes" => Self { modes: change.whole(64, 1024)? as usize, ..changed },
            _ => return Err(EditError::NoSuchSetting),
        }))
    }

    /// The inputs, every one adding.
    fn own_inputs(&self) -> Vec<Input> {
        let number = |name: &'static str, rest: f32, range: (f32, f32), depth: f32, nudge: f32| {
            Input::parameter(name, rest, Combines::Adds).range(range.0, range.1).depth(0.0, depth).nudged_by(nudge)
        };
        let db = |name: &'static str, rest: f32| {
            Input::parameter(name, rest, Combines::Adds).unit("dB").range(-60.0, 24.0).depth(-6.0, 6.0).nudged_by(1.0)
        };
        const HAMMER: &str = "hammer";
        const STRINGS: &str = "strings";
        vec![
            Input::pitch("pitch", 0.0, 1.0),
            number("hammer speed", 5.0, (0.5, 10.0), 1.0, 0.25).unit("metres a second").in_category(HAMMER),
            number("velocity curve", 2.0, (0.5, 4.0), 0.5, 0.1).in_category(HAMMER),
            number("hammer hardness", 1.0, (0.05, 8.0), 1.0, 0.1).in_category(HAMMER),
            number("strike point", 1.0, (0.25, 3.0), 0.25, 0.05).in_category(HAMMER),
            number("sustain", 1.0, (0.1, 4.0), 0.5, 0.1).in_category(STRINGS),
            number("damped decay", 0.12, (0.01, 2.0), 0.1, 0.01).unit("seconds").in_category("dampers"),
            db("level", 0.0),
            db("knock", 0.0).in_category(HAMMER),
            db("longitudinal", 0.0).in_category(STRINGS),
            db("key noise", 0.0).in_category(HAMMER),
            number("width", 1.0, (0.0, 2.0), 0.5, 0.1).in_category("soundboard").whole(),
            db("direct", 0.0).in_category("soundboard").whole(),
            db("sympathetic level", 0.0).used(self.sympathetic).in_category(STRINGS).whole(),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio").whole(), Output::audio("strings")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn link_channels(&self) -> usize {
        BUSES
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<PianoVoice>::memory(voices) + voices * strings::Voice::memory()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let made = self.made();
        let rate = config.sample_rate;
        Each::build(numbering.count, || PianoVoice {
            made: Arc::clone(&made),
            strings: strings::Voice::new(rate),
            key: 69,
            pending: false,
            was_down: false,
            due: 0,
            quiet_for: u32::MAX,
            rings_within: (f64::from(RINGS_WITHIN) * rate).ceil() as u32,
            knock: Push::default(),
            hammer_speed: 0.0,
            case: [0.0; 2],
            case_pole: 1.0 - libm::expf(-std::f32::consts::TAU * CASE / rate as f32),
            knocks: 1.0,
            dampers_to: self.dampers_to,
            rate: rate as f32,
        })
    }

    fn whole_memory(&self, config: &EngineConfig) -> usize {
        let design = Design::grand(self.modes);
        let line = bank::line_length(&design, &self.microphones.pair(&design), config.sample_rate);
        let strings = if self.sympathetic { Sympathetic::memory() } else { 0 };
        size_of::<PianoWhole>() + Bank::memory(self.modes, line) + strings
    }

    fn build_whole(&self, config: &EngineConfig) -> Box<dyn Module> {
        let made = self.made();
        let hearing = self.heard(&made.board);
        let pair = self.microphones.pair(&made.board.design);
        Box::new(PianoWhole {
            bank: Bank::new(&made.board, &hearing, &pair, self.microphones.spread(), config.sample_rate),
            strings: self.sympathetic.then(|| Sympathetic::new(&made.scale, &made.board, config.sample_rate)),
            dampers_to: self.dampers_to,
            due: RESTED_EVERY,
        })
    }
}

/// A push on the board's front edge: a hump of force, half a cycle of a raised cosine, so many
/// samples long, whose area is the momentum given.
#[derive(Clone, Copy, Debug, Default)]
struct Push {
    /// The hump's height, in newtons; its length, in samples; and how far along it is.
    height: f32,
    length: u32,
    at: u32,
}

impl Push {
    /// Begins a push of `momentum` newton seconds over `seconds`, in place of any still going.
    fn begin(&mut self, momentum: f32, seconds: f32, rate: f32) {
        let length = (seconds * rate).round().max(2.0);
        // The hump's mean is half its height.
        *self = Self { height: 2.0 * momentum * rate / length, length: length as u32, at: 0 };
    }

    fn going(&self) -> bool {
        self.at < self.length
    }

    /// Its next sample, in newtons.
    fn next(&mut self) -> f32 {
        if !self.going() {
            return 0.0;
        }
        let along = (self.at as f32 + 0.5) / self.length as f32;
        self.at += 1;
        // 0.5 - 0.5 cos(2 pi along), the cosine a quarter of a cycle on from the sine.
        self.height * (0.5 - 0.5 * sin_of_phase(offset_of(along).wrapping_add(1 << 62)))
    }
}

/// The voice half, one note.
struct PianoVoice {
    made: Arc<Made>,
    strings: strings::Voice,
    /// The key last struck.
    key: u8,
    /// Whether a note has begun and its hammer is still to be thrown.
    pending: bool,
    was_down: bool,
    /// Samples until the pitch is next looked at.
    due: u32,
    /// Samples since the bridge's force was last above [`HELD_ABOVE`].
    quiet_for: u32,
    rings_within: u32,
    /// The key's knock on its bed, or its return.
    knock: Push,
    /// How fast the hammer was thrown, for the key's knock.
    hammer_speed: f32,
    /// The case's low pass on what goes to the board's front: its two stages, and its pole.
    case: [f32; 2],
    case_pole: f32,
    /// How much of the knocks this key's place lets through ([`knocks_at`]).
    knocks: f32,
    dampers_to: u8,
    rate: f32,
}

/// How much of a key's knocks reaches the board: all of it up to C4, and less above by 2.25 dB
/// for each octave. A treble hammer is small and hard and its blow short, but its force is
/// large, and by its force alone C7's knock was 10 dB over its note where a grand's is 15 under.
fn knocks_at(key: u8) -> f32 {
    libm::powf(10.0, -2.25 / 20.0 * ((f32::from(key) - 60.0) / 12.0).max(0.0))
}

/// A level in dB as a gain, with -60 and below as nothing.
fn gain_of(db: f32) -> f32 {
    if db.is_finite() && db > -60.0 { decibels::gain(db.min(24.0)) } else { 0.0 }
}

impl PianoVoice {
    /// The note's pitch over the key's own tuning, from the pitch input in hertz: a key played
    /// with nothing moving its pitch is at its tuning, stretched or not.
    fn ratio(&self, hertz: f32) -> f32 {
        let equal = self.made.scale.key(self.key).equal as f32;
        if hertz.is_finite() && hertz > 0.0 { hertz / equal } else { 1.0 }
    }
}

impl Voice for PianoVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let span = inputs.span();
        let pitch = inputs.stereo(PianoKit::PITCH)[0];
        let level = inputs.mono(PianoKit::LEVEL);
        let knock = inputs.mono(PianoKit::KNOCK);
        let longitudinal = inputs.mono(PianoKit::LONGITUDINAL);
        let key_noise = inputs.mono(PianoKit::KEY_NOISE);
        // Where a level stands for the span, its gain is found once.
        let steady = |port: usize| inputs.steady(port).map(gain_of);
        let (level_steady, knock_steady, longitudinal_steady, key_noise_steady) = (
            steady(PianoKit::LEVEL),
            steady(PianoKit::KNOCK),
            steady(PianoKit::LONGITUDINAL),
            steady(PianoKit::KEY_NOISE),
        );
        let (strings, link) = (PianoKit::STRINGS_IN_VOICE_BODY, PianoKit::LINK_OUT);
        let [strings_left, strings_right, b0, b1, b2, b3, b4, b5, b6, b7, b8, b9] = outputs.channels([
            (strings, 0),
            (strings, 1),
            (link, 0),
            (link, 1),
            (link, 2),
            (link, 3),
            (link, 4),
            (link, 5),
            (link, 6),
            (link, 7),
            (link, 8),
            (link, 9),
        ]);
        let mut buses: [&mut [f32]; BUSES] = [b0, b1, b2, b3, b4, b5, b6, b7, b8, b9];
        for bus in buses.iter_mut() {
            bus.fill(0.0);
        }
        if self.pending {
            self.pending = false;
            self.key = note.key;
            let mono = |port: usize| inputs.mono(port)[0];
            let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
            let velocity = finite(note.velocity, 0.0).clamp(0.0, 1.0);
            let curve = finite(mono(PianoKit::VELOCITY_CURVE), 2.0).clamp(0.1, 8.0);
            let speed = finite(mono(PianoKit::HAMMER_SPEED), 5.0).clamp(0.0, 20.0) * libm::powf(velocity, curve);
            self.hammer_speed = speed;
            self.knocks = knocks_at(self.key);
            let blow = Blow {
                speed,
                hardness: mono(PianoKit::HARDNESS),
                strike: mono(PianoKit::STRIKE_POINT),
                sustain: mono(PianoKit::SUSTAIN),
                ratio: self.ratio(pitch[0]),
            };
            let made = Arc::clone(&self.made);
            self.strings.strike(self.key, &made.notes[usize::from(self.key.min(127))], &blow);
            self.due = RETUNED_EVERY;
            self.quiet_for = 0;
            // The key reaches its bed as the hammer reaches the strings.
            self.knock.begin(KEY_MASS * 0.2 * speed * BED_SHARE, KEY_DOWN, self.rate);
            self.was_down = true;
        }
        // The key coming up: the dampers fall, where the key has one, and the key and the damper
        // knock as they come to rest.
        if self.was_down && !note.gate {
            if self.key <= self.dampers_to {
                let made = Arc::clone(&self.made);
                let note_modes = &made.notes[usize::from(self.key.min(127))];
                // A bass string's damper is longer, and takes longer.
                let seconds = inputs.mono(PianoKit::DAMPED_DECAY)[0];
                let slower = 1.0 + (60.0 - f32::from(self.key)).max(0.0) / 20.0;
                self.strings.damp(note_modes, seconds * slower, 0.3, 0.05);
            }
            self.knock.begin(KEY_UP_PUSH, KEY_UP, self.rate);
        }
        self.was_down = note.gate;
        let made = Arc::clone(&self.made);
        let note_modes = &made.notes[usize::from(self.key.min(127))];
        let (first, second, share) = bank::bus_of(f64::from(self.key));
        let (front, front_second, front_share) = bank::front_of(f64::from(self.key));
        for at in 0..span {
            if self.due == 0 {
                self.strings.bend(note_modes, self.ratio(pitch[at]));
                self.due = RETUNED_EVERY;
            }
            self.due -= 1;
            let forces = self.strings.next(note_modes);
            let level = level_steady.unwrap_or_else(|| gain_of(level[at]));
            let knock = knock_steady.unwrap_or_else(|| gain_of(knock[at]));
            let longitudinal = longitudinal_steady.unwrap_or_else(|| gain_of(longitudinal[at]));
            let key_noise = key_noise_steady.unwrap_or_else(|| gain_of(key_noise[at]));
            let bridge = forces.bridge + ALONG_SHARE * longitudinal * forces.along;
            let given = bridge * level;
            buses[first][at] += given * (1.0 - share);
            buses[second][at] += given * share;
            // The hammer's own force and the key's knocks reach the board at its front edge,
            // through the action and the case, where the key is along the keyboard.
            let mut pushed = KNOCK_SHARE * knock * forces.hammer;
            if self.knock.going() {
                pushed += self.knock.next() * key_noise;
            }
            pushed *= self.knocks;
            if pushed != 0.0 || self.case[1] != 0.0 {
                self.case[0] += self.case_pole * (pushed - self.case[0]);
                self.case[1] += self.case_pole * (self.case[0] - self.case[1]);
                // Far below anything: put at nothing, so that the voice can be let go.
                if pushed == 0.0 && self.case[1].abs() < 1e-9 {
                    self.case = [0.0; 2];
                }
                let pushed = self.case[1] * level;
                buses[front][at] += pushed * (1.0 - front_share);
                buses[front_second][at] += pushed * front_share;
            }
            let heard = bridge * level * NEWTON;
            strings_left[at] = heard;
            strings_right[at] = heard;
            self.quiet_for = if bridge.abs() >= HELD_ABOVE { 0 } else { self.quiet_for.saturating_add(1) };
        }
    }

    fn note_on(&mut self, _: bool) {
        self.pending = true;
    }

    fn holds(&self) -> bool {
        self.pending
            || self.strings.striking()
            || self.knock.going()
            || self.case[1] != 0.0
            || self.quiet_for < self.rings_within
    }

    fn ended(&mut self) {
        self.strings.clear();
        self.pending = false;
        self.was_down = false;
        self.knock = Push::default();
        self.case = [0.0; 2];
        self.quiet_for = u32::MAX;
        self.due = 0;
    }
}

/// The whole half: the strings nobody struck, the soundboard, and the microphones.
struct PianoWhole {
    bank: Bank,
    /// Every key's strings, ringing with the bridge where they are free, where the kit has them.
    strings: Option<Sympathetic>,
    dampers_to: u8,
    /// Samples until the board is next looked at for having come to rest.
    due: u32,
}

impl Module for PianoWhole {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let link = inputs.voice(0);
        let width = inputs.mono(PianoKit::WIDTH - PianoKit::VOICE_INPUTS, 0);
        // A level in dB as a gain for each sample, found once where it stands for the span.
        let gains = |port: usize| {
            let level = inputs.mono(port - PianoKit::VOICE_INPUTS, 0);
            let mut gain = [0.0f32; CHUNK];
            match crate::module::steady(level) {
                Some(db) => gain[..span].fill(gain_of(db)),
                None => {
                    for (gain, &db) in gain.iter_mut().zip(level) {
                        *gain = gain_of(db);
                    }
                }
            }
            gain
        };
        let direct_gain = gains(PianoKit::DIRECT);
        let sympathetic_gain = gains(PianoKit::SYMPATHETIC_LEVEL);
        let buses: [&[f32]; BUSES] = std::array::from_fn(|bus| link.channel(PianoKit::LINK, bus));
        // The strings nobody struck: which are free is a matter of what is played, which changes
        // only where a span begins. A key is free while it is held, while the pedal is down, or
        // above the dampers' reach, and is driven unless a voice is playing it.
        if let Some(strings) = &mut self.strings {
            let mut held = [false; sympathetic::KEYS];
            let mut pedal = false;
            let first = usize::from(sympathetic::FIRST);
            for note in voices.patch_notes() {
                pedal |= note.pedal;
                let key = usize::from(note.key);
                if note.gate && (first..first + sympathetic::KEYS).contains(&key) {
                    held[key - first] = true;
                }
            }
            for (index, &held) in held.iter().enumerate() {
                let free = pedal || held || index + first > usize::from(self.dampers_to);
                strings.set(index, free, !held);
            }
        }
        let [left, right] = outputs.stereo(PianoKit::AUDIO, 0);
        // In runs that end where the board and the strings are looked at for having come to
        // rest, so that the samples are the same however the spans are cut.
        let mut at = 0;
        while at < span {
            let run = (self.due as usize).min(span - at).min(CHUNK);
            let part: [&[f32]; BUSES] = std::array::from_fn(|bus| &buses[bus][at..at + run]);
            // What the strings nobody struck give back is added to the forces at the bridge,
            // which they themselves do not hear.
            let mut given = [[0.0f32; CHUNK]; BUSES];
            for (given, part) in given.iter_mut().zip(&part) {
                given[..run].copy_from_slice(part);
            }
            if let Some(strings) = &mut self.strings {
                let (bridge, _) = given.split_at_mut(bank::BRIDGE_BUSES);
                let mut each = bridge.iter_mut();
                let mut back: [&mut [f32]; bank::BRIDGE_BUSES] =
                    std::array::from_fn(|_| &mut each.next().expect("so many places on the bridge")[..run]);
                strings.run(&part, &sympathetic_gain[at..at + run], &mut back);
            }
            let driven: [&[f32]; BUSES] = std::array::from_fn(|bus| &given[bus][..run]);
            self.bank.run(driven, &direct_gain[at..at + run], &mut left[at..at + run], &mut right[at..at + run]);
            self.due -= run as u32;
            at += run;
            if self.due == 0 {
                self.due = RESTED_EVERY;
                if !self.bank.still() && self.bank.size() < 1e-30 {
                    self.bank.clear();
                }
                if let Some(strings) = &mut self.strings {
                    strings.settle();
                }
            }
        }
        // The width: the sides' difference by so much, 1 as the microphones hear it.
        for at in 0..span {
            let width = if width[at].is_finite() { width[at].clamp(0.0, 4.0) } else { 1.0 };
            let (l, r) = (left[at] * PASCAL, right[at] * PASCAL);
            let (middle, side) = (0.5 * (l + r), 0.5 * (l - r) * width);
            left[at] = middle + side;
            right[at] = middle - side;
        }
    }
}
