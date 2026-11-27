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
//! What a player sets is in two kinds. What the piano is made from is settings ([`KNOBS`]): the
//! strings' stiffness and losses and how far out of tune they are, how readily the bridge moves
//! and what it is to the strings, the board's size, stiffness, ribs, mass, and losses, how alike
//! its modes are to the air, and how they are spread between the microphones. A change to one works the piano out again, which
//! takes a moment and cuts what is sounding. What is done to a note as it is played is inputs:
//! the hammers, the sustain, the dampers, and the levels, several of them in pairs, one for the
//! bass end of the keyboard and one for the treble, as the instrument kit's are.
//!
//! What a note takes from the inputs it takes when it is struck: the hammer's speed, mass,
//! hardness, and exponent, where it strikes, how long the strings ring, the level between the
//! bass's and the treble's, and the knock's tone. The pitch is followed while the
//! note rings, every [`RETUNED_EVERY`] samples from its blow; the levels are heard sample by
//! sample; the damped decay is taken when the key comes up.
//!
//! With its auto gain on, as it is at first, the piano is as loud whatever it is made from: each
//! piano made is played for half a second where no one hears it and brought to one level
//! ([`PianoKit::loudness`], [`PianoKit::auto_gain`]), and a note's level is made up for a hammer
//! thrown faster or heavier than the scale's ([`hammer_gain`]).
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

use std::sync::{Arc, Mutex};

use calmsynth_dsp::decibels;
use calmsynth_dsp::oscillator::{offset_of, sin_of_phase};
use calmsynth_dsp::piano::bank::{self, BUSES, Bank, Hearing, MICROPHONES, Microphones};
use calmsynth_dsp::piano::board::{Board, Design, SCATTERED};
use calmsynth_dsp::piano::scale::{Scale, Wire};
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
/// Those are the piano's levels with its auto gain off; on, it is 6 dB under them
/// ([`AUTO_TARGET`]).
const PASCAL: f32 = 0.32;

/// What the piano is brought to where its auto gain is on, in pascals as [`PianoKit::loudness`]
/// measures them: the piano as it is first made measures [`AS_MADE`], and is played 6 dB under
/// that, so that twelve keys from C2 to C6 struck together as hard as they can be, which came
/// to full scale through the starting patch, come to 6 dB under it: room for a player to bring
/// up the knocks, the keys, or the level (Rory, 28 November 2026: "headroom of 6 db or so").
const AS_MADE: f32 = 0.5534;
const AUTO_TARGET: f32 = AS_MADE * 0.5;

/// How a note's level falls for a hammer thrown faster or heavier than the scale's, where the
/// auto gain is on: by each to this power ([`hammer_gain`]). Found by measuring fifteen notes
/// across the keyboard, in LUFS: a hammer twice as fast is 6.4 dB louder, from 1.25 to 10 metres
/// a second; one twice as heavy 2.1 dB louder and one half as heavy 2.3 quieter, and beyond
/// twice no louder, so the mass counts from [`MASS_COUNTS`] only. A hammer four times as hard
/// or a quarter as hard is within 0.5 dB, and is left alone.
const SPEED_POWER: f32 = 1.05;
const MASS_POWER: f32 = 0.36;
const MASS_COUNTS: (f32, f32) = (0.25, 2.0);

/// The hammer speed the inputs rest at, in metres a second, which a hammer's level is beside.
const SPEED_AT_REST: f32 = 5.0;

/// What a note's level is multiplied by for its hammer, where the auto gain is on: a hammer
/// thrown twice as fast, or twice as heavy, is a brighter note and a different one, and no
/// louder. `speed` is the hammer speed input, a key struck as hard as can be, and not the speed
/// of this note, so that a soft note is still soft.
fn hammer_gain(speed: f32, mass: f32) -> f32 {
    let part = |times: f32, power: f32| libm::powf(times.clamp(0.02, 50.0), -power);
    (part(speed / SPEED_AT_REST, SPEED_POWER) * part(mass.clamp(MASS_COUNTS.0, MASS_COUNTS.1), MASS_POWER))
        .clamp(0.01, 100.0)
}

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
/// low pass of two poles, here in hertz where the knock tone rests. A piano's knock is a thump,
/// not a click.
const CASE: f32 = 350.0;

/// A voice is held while the bridge's force was above this, in newtons, within the last
/// [`RINGS_WITHIN`] seconds: 90 dB under a blow's.
const HELD_ABOVE: f32 = 1e-3;
const RINGS_WITHIN: f32 = 0.05;

/// A number the piano is made from: a setting of the kit, by its name, the category the tree
/// shows it under, its unit, what it is at first, the least and most it may be, and how far a
/// nudge moves it. Each is a setting and not an input because the piano is worked out from it,
/// off the audio thread, when it changes: every key's modes, or the board's.
struct Knob {
    name: &'static str,
    category: &'static str,
    unit: &'static str,
    rest: f32,
    least: f32,
    most: f32,
    nudge: f32,
}

const fn knob(
    name: &'static str,
    category: &'static str,
    unit: &'static str,
    rest: f32,
    (least, most): (f32, f32),
    nudge: f32,
) -> Knob {
    Knob { name, category, unit, rest, least, most, nudge }
}

/// The kit's numbers, in the order [`PianoKit::knobs`] has them.
const KNOBS: [Knob; 18] = [
    knob("unison detune", "strings", "cents", 1.0, (0.0, 50.0), 0.1),
    knob("string stiffness", "strings", "", 1.0, (0.0, 8.0), 0.05),
    knob("string loss", "strings", "", 1.0, (0.05, 20.0), 0.1),
    knob("string top loss", "strings", "", 1.0, (0.05, 20.0), 0.1),
    knob("unison unevenness", "strings", "", 1.0, (0.0, 10.0), 0.1),
    knob("bridge mobility", "bridge", "", 1.0, (0.05, 20.0), 0.05),
    knob("bridge across", "bridge", "", 0.15, (0.05, 1.0), 0.01),
    knob("bridge stiffens from", "bridge", "Hz", 800.0, (50.0, 20_000.0), 50.0),
    knob("bridge evenness", "bridge", "", 0.5, (0.0, 1.0), 0.05),
    knob("soundboard size", "soundboard", "", 1.0, (0.5, 2.0), 0.05),
    knob("soundboard stiffness", "soundboard", "", 1.0, (0.1, 10.0), 0.05),
    knob("soundboard ribs", "soundboard", "", 1.0, (0.1, 4.0), 0.05),
    knob("soundboard mass", "soundboard", "", 1.0, (0.25, 4.0), 0.05),
    knob("soundboard loss", "soundboard", "", 1.0, (0.1, 10.0), 0.1),
    knob("soundboard low cut", "soundboard", "Hz", 100.0, (10.0, 500.0), 5.0),
    knob("soundboard air loss", "soundboard", "", 1.0, (0.0, 4.0), 0.05),
    knob("soundboard evenness", "soundboard", "", SCATTERED as f32, (0.0, 1.0), 0.05),
    knob("microphone spread", "microphones", "", 0.5, (0.0, 1.0), 0.05),
];

/// The grand piano kit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PianoKit {
    /// How many modes the soundboard has.
    pub modes: usize,
    pub microphones: Microphones,
    /// The numbers the piano is made from, each as [`KNOBS`] has it.
    pub knobs: [f32; KNOBS.len()],
    /// Which piano: what the draws begin from, the strings' tunings among them.
    pub piano: u32,
    /// Whether the piano is tuned as a tuner tunes it, or to equal temperament.
    pub stretched: bool,
    /// The highest key with a damper.
    pub dampers_to: u8,
    /// Whether the strings nobody struck ring with the bridge: the halo under the pedal.
    pub sympathetic: bool,
    /// Whether the piano is brought to one loudness whatever it is made from
    /// ([`PianoKit::auto_gain`]).
    pub auto_gain: bool,
}

impl Default for PianoKit {
    fn default() -> Self {
        let mut knobs = [0.0; KNOBS.len()];
        for (knob, of) in knobs.iter_mut().zip(&KNOBS) {
            *knob = of.rest;
        }
        Self {
            modes: 512,
            microphones: Microphones::Player,
            knobs,
            piano: 1,
            stretched: true,
            dampers_to: 88,
            sympathetic: true,
            auto_gain: true,
        }
    }
}

/// Something made once for a setting of the kit and kept, the last few of them: a player
/// turning a setting makes one for every value on the way, and they are megabytes each.
struct Kept<T> {
    made: Mutex<Vec<(KeptFor, Arc<T>)>>,
}

/// What something kept was made for: the settings it comes of, as their bits, and nothing in
/// the rest. An array and not a list, so that asking for what is already made allocates nothing:
/// a build is held to the memory it declares.
type KeptFor = [u32; 24];

impl<T> Kept<T> {
    const MOST: usize = 4;

    const fn new() -> Self {
        Self { made: Mutex::new(Vec::new()) }
    }

    /// What was made for `key`, or what `make` makes for it now, made outside the lock: a
    /// second kit set alike may make one too, to the same end.
    fn get(&self, key: KeptFor, make: impl FnOnce() -> T) -> Arc<T> {
        let found = |made: &mut Vec<(KeptFor, Arc<T>)>| {
            let at = made.iter().position(|(of, _)| *of == key)?;
            // The latest asked for is kept longest.
            let entry = made.remove(at);
            made.insert(0, entry);
            Some(Arc::clone(&made[0].1))
        };
        if let Some(found) = found(&mut self.made.lock().expect("no making panics")) {
            return found;
        }
        let new = Arc::new(make());
        let mut made = self.made.lock().expect("no making panics");
        if let Some(found) = found(&mut made) {
            return found;
        }
        made.insert(0, (key, Arc::clone(&new)));
        made.truncate(Self::MOST);
        new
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
    // The numbers the piano is made from, by their places in `knobs`.
    pub const DETUNE: usize = 0;
    pub const STRING_STIFFNESS: usize = 1;
    pub const STRING_LOSS: usize = 2;
    pub const STRING_TOP_LOSS: usize = 3;
    pub const UNEVENNESS: usize = 4;
    pub const BRIDGE_MOBILITY: usize = 5;
    pub const BRIDGE_ACROSS: usize = 6;
    pub const BRIDGE_STIFFENS_FROM: usize = 7;
    pub const BRIDGE_EVENNESS: usize = 8;
    pub const BOARD_SIZE: usize = 9;
    pub const BOARD_STIFFNESS: usize = 10;
    pub const BOARD_RIBS: usize = 11;
    pub const BOARD_MASS: usize = 12;
    pub const BOARD_LOSS: usize = 13;
    pub const BOARD_LOW_CUT: usize = 14;
    pub const BOARD_AIR_LOSS: usize = 15;
    pub const BOARD_EVENNESS: usize = 16;
    pub const SPREAD: usize = 17;

    // The voice half's inputs, numbered as the module has them and as the voice body has them.
    // Those in pairs are for the bass end of the keyboard, A0, and the treble end, C8, a key
    // between taking the line between them ([`between`]).
    pub const PITCH: usize = 0;
    pub const HAMMER_SPEED: usize = 1;
    pub const VELOCITY_CURVE: usize = 2;
    pub const BASS_HARDNESS: usize = 3;
    pub const TREBLE_HARDNESS: usize = 4;
    pub const BASS_HAMMER_MASS: usize = 5;
    pub const TREBLE_HAMMER_MASS: usize = 6;
    pub const FELT_EXPONENT: usize = 7;
    pub const BASS_STRIKE_POINT: usize = 8;
    pub const TREBLE_STRIKE_POINT: usize = 9;
    pub const BASS_SUSTAIN: usize = 10;
    pub const TREBLE_SUSTAIN: usize = 11;
    pub const BASS_DAMPED_DECAY: usize = 12;
    pub const TREBLE_DAMPED_DECAY: usize = 13;
    pub const LEVEL: usize = 14;
    pub const BASS_LEVEL: usize = 15;
    pub const TREBLE_LEVEL: usize = 16;
    pub const KNOCK: usize = 17;
    pub const KNOCK_TONE: usize = 18;
    pub const LONGITUDINAL: usize = 19;
    pub const KEY_NOISE: usize = 20;
    /// How many inputs the voice half has.
    pub const VOICE_INPUTS: usize = 21;
    // The whole half's, numbered as the module has it; the whole body has it at its number less
    // VOICE_INPUTS, and the link after it.
    pub const WIDTH: usize = 21;
    pub const DIRECT: usize = 22;
    pub const SYMPATHETIC_LEVEL: usize = 23;
    /// The link's place among the whole body's inputs.
    const LINK: usize = 3;
    // The outputs: audio of the whole half, strings of the voice half. Each body has its own at
    // 0, and the voice body the link after it.
    pub const AUDIO: usize = 0;
    pub const STRINGS: usize = 1;
    const STRINGS_IN_VOICE_BODY: usize = 0;
    const LINK_OUT: usize = 1;

    /// The board the settings ask for: a grand's, each of its numbers by the setting that
    /// multiplies it. The ribs make it stiffer across and as much less stiff back, so that how
    /// readily a point moves, and how many modes it has, stay as they were.
    fn design(&self) -> Design {
        let k = |at: usize| f64::from(self.knobs[at].clamp(KNOBS[at].least, KNOBS[at].most));
        let mut design = Design::grand(self.modes);
        design.width *= k(Self::BOARD_SIZE);
        design.depth *= k(Self::BOARD_SIZE);
        design.stiff_across *= k(Self::BOARD_STIFFNESS) * k(Self::BOARD_RIBS);
        design.stiff_back *= k(Self::BOARD_STIFFNESS) / k(Self::BOARD_RIBS);
        design.mass *= k(Self::BOARD_MASS);
        design.loss *= k(Self::BOARD_LOSS);
        design.low_loss *= k(Self::BOARD_LOSS);
        design.bridge_from = k(Self::BRIDGE_STIFFENS_FROM);
        design.even = k(Self::BRIDGE_EVENNESS);
        design.mobile = k(Self::BRIDGE_MOBILITY);
        design.open = k(Self::BOARD_LOW_CUT);
        design.air = k(Self::BOARD_AIR_LOSS);
        design.scattered = k(Self::BOARD_EVENNESS);
        design
    }

    /// How the board's modes are spread between the microphones: as the setting says, or for
    /// the wide pair not at all.
    fn spread(&self) -> Option<f64> {
        self.microphones.spread().map(|_| f64::from(self.knobs[Self::SPREAD].clamp(0.0, 1.0)))
    }

    /// The piano made for these settings, made the first time one set so is asked for and kept
    /// while it is among the last few made. Every key's modes are worked on every core at once.
    fn made(&self) -> Arc<Made> {
        static KEPT: Kept<Made> = Kept::new();
        // Everything but where the microphones are and how the modes are spread between them.
        let mut key: KeptFor = [0; 24];
        (key[0], key[1], key[2]) = (self.modes as u32, u32::from(self.stretched), self.piano);
        for (place, knob) in key[3..].iter_mut().zip(&self.knobs[..Self::SPREAD]) {
            *place = knob.to_bits();
        }
        KEPT.get(key, || {
            let k = |at: usize| f64::from(self.knobs[at].clamp(KNOBS[at].least, KNOBS[at].most));
            let wire = Wire {
                stiffness: k(Self::STRING_STIFFNESS),
                loss: k(Self::STRING_LOSS),
                top_loss: k(Self::STRING_TOP_LOSS),
            };
            let scale = Scale::new(self.stretched, &wire);
            let board = Board::new(self.design());
            let making = Making {
                detune: k(Self::DETUNE),
                seed: u64::from(self.piano),
                across: k(Self::BRIDGE_ACROSS),
                uneven: k(Self::UNEVENNESS),
                ..Making::default()
            };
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
            Made { scale, board, notes }
        })
    }

    /// What the kit's microphones hear of each of its board's modes, worked the first time and
    /// kept while it is among the last few, a part of the modes on each core.
    fn heard(&self, board: &Board) -> Arc<Hearing> {
        static KEPT: Kept<Hearing> = Kept::new();
        let place = MICROPHONES.iter().position(|&m| m == self.microphones).unwrap_or(0);
        // What the modes are and where the microphones stand: the board's size, stiffness, and
        // mass, and the placement.
        let mut key: KeptFor = [0; 24];
        (key[0], key[1]) = (self.modes as u32, place as u32);
        let of = [Self::BOARD_SIZE, Self::BOARD_STIFFNESS, Self::BOARD_RIBS, Self::BOARD_MASS];
        for (place, at) in key[2..].iter_mut().zip(of) {
            *place = self.knobs[at].to_bits();
        }
        KEPT.get(key, || {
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
            Hearing { heard: heard.into_boxed_slice() }
        })
    }
}

impl PianoKit {
    /// How loud the piano made from these settings is, in pascals: six keys, an A in each
    /// octave from A1 to A6, struck together at a moderate 2.5 metres a second with the scale's
    /// own hammers, and what the microphones hear of the board over the first half second, as
    /// the ear weighs it (the K weighting of loudness meters, BS.1770), its root mean square
    /// over both sides. The piano is played as it is, at 48 kHz whatever the rate, so the
    /// number is one piano's at any rate; it takes some hundredths of a second, is worked the
    /// first time a piano set so is asked for, and is kept while it is among the last few.
    ///
    /// It is measured, and not reckoned from the settings, because nothing short of the piano
    /// says how loud it is: the microphones' places, the board's size and loss, and how readily
    /// the bridge moves each change the level by many dB, and each by the others.
    pub fn loudness(&self) -> f32 {
        static KEPT: Kept<f32> = Kept::new();
        let mut key: KeptFor = [0; 24];
        (key[0], key[1], key[2]) = (self.modes as u32, u32::from(self.stretched), self.piano);
        for (place, knob) in key[3..].iter_mut().zip(&self.knobs) {
            *place = knob.to_bits();
        }
        key[23] = MICROPHONES.iter().position(|&m| m == self.microphones).unwrap_or(0) as u32;
        *KEPT.get(key, || {
            const RATE: f64 = 48_000.0;
            const KEYS: [u8; 6] = [33, 45, 57, 69, 81, 93];
            const SAMPLES: usize = 24_000;
            let made = self.made();
            let hearing = self.heard(&made.board);
            let pair = self.microphones.pair(&made.board.design);
            let mut bank = Bank::new(&made.board, &hearing, &pair, self.spread(), RATE);
            let blow = Blow { speed: 2.5, hardness: 1.0, mass: 1.0, exponent: 1.0, strike: 1.0, sustain: 1.0, ratio: 1.0 };
            let mut voices: Vec<strings::Voice> = KEYS
                .iter()
                .map(|&key| {
                    let mut voice = strings::Voice::new(RATE);
                    voice.strike(key, &made.notes[usize::from(key)], &blow);
                    voice
                })
                .collect();
            // The K weighting at 48 kHz: a shelf and a high pass, each (b0, b1, b2, a1, a2).
            const WEIGHTING: [[f64; 5]; 2] = [
                [1.53512485958697, -2.69169618940638, 1.19839281085285, -1.69065929318241, 0.73248077421585],
                [1.0, -2.0, 1.0, -1.99004745483398, 0.99007225036621],
            ];
            let mut kept = [[[0.0f64; 2]; 2]; 2];
            let mut sum = 0.0f64;
            let direct = [1.0f32; CHUNK];
            let mut done = 0;
            while done < SAMPLES {
                let run = CHUNK.min(SAMPLES - done);
                let mut forces = [[0.0f32; CHUNK]; BUSES];
                for (voice, &key) in voices.iter_mut().zip(&KEYS) {
                    let note = &made.notes[usize::from(key)];
                    let (first, second, share) = bank::bus_of(f64::from(key));
                    for at in 0..run {
                        let given = voice.next(note).bridge;
                        forces[first][at] += given * (1.0 - share);
                        forces[second][at] += given * share;
                    }
                }
                let (mut left, mut right) = ([0.0f32; CHUNK], [0.0f32; CHUNK]);
                let driven: [&[f32]; BUSES] = std::array::from_fn(|bus| &forces[bus][..run]);
                bank.run(driven, &direct[..run], &mut left[..run], &mut right[..run]);
                for (side, heard) in [&left, &right].into_iter().enumerate() {
                    for &sample in &heard[..run] {
                        let mut x = f64::from(sample);
                        for (stage, kept) in WEIGHTING.iter().zip(kept[side].iter_mut()) {
                            // Transposed direct form II.
                            let y = stage[0] * x + kept[0];
                            kept[0] = stage[1] * x - stage[3] * y + kept[1];
                            kept[1] = stage[2] * x - stage[4] * y;
                            x = y;
                        }
                        sum += x * x;
                    }
                }
                done += run;
            }
            (sum / (2 * SAMPLES) as f64).sqrt() as f32
        })
    }

    /// What the microphones' sound is multiplied by so that the piano is as loud whatever it is
    /// made from: [`AUTO_TARGET`] over how loud it is ([`PianoKit::loudness`]), within 40 dB
    /// either way, and 1 where the auto gain is off. A piano with a board half the size, three
    /// times the loss, or its microphones at the audience's seats is then about as loud as the
    /// one it was (Rory, 28 November 2026: "if you change settings, the unit plays at
    /// approximately the same volume it did before--whereas right now, it can be very loud").
    /// What a player does to a note's level is left to the player: the levels, the knock, the
    /// key noise, the direct sound.
    pub fn auto_gain(&self) -> f32 {
        if !self.auto_gain {
            return 1.0;
        }
        let loudness = self.loudness();
        if loudness.is_finite() && loudness > 0.0 { (AUTO_TARGET / loudness).clamp(0.01, 100.0) } else { 1.0 }
    }
}

/// How far along the keyboard a key is, 0 at A0 and 1 at C8, and held there beyond.
fn along(key: u8) -> f32 {
    ((f32::from(key) - 21.0) / 87.0).clamp(0.0, 1.0)
}

/// What a pair of inputs comes to `t` of the way from its bass end to its treble: the geometric
/// line between them where both are above 0, as the instrument kit's pairs are, so that a pair of
/// 0.5 and 2 is 1 in the middle, and the straight line otherwise.
fn between(bass: f32, treble: f32, t: f32) -> f32 {
    if bass > 0.0 && treble > 0.0 { bass * libm::powf(treble / bass, t) } else { bass + (treble - bass) * t }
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
        let mut settings = vec![
            Setting {
                category: "",
                name: "microphones",
                value: SettingValue::Choice {
                    chosen: MICROPHONES.iter().position(|&m| m == self.microphones).unwrap_or(0),
                    options: options::PIANO_MICROPHONES,
                },
            },
            Setting {
                category: "",
                name: "piano",
                value: SettingValue::Whole { value: i64::from(self.piano), least: 1, most: 9999 },
            },
            Setting { category: "", name: "auto gain", value: SettingValue::Switch(self.auto_gain) },
            Setting { category: "strings", name: "stretch tuning", value: SettingValue::Switch(self.stretched) },
            Setting { category: "strings", name: "sympathetic", value: SettingValue::Switch(self.sympathetic) },
            Setting { category: "dampers", name: "dampers to", value: SettingValue::Key { value: self.dampers_to } },
            Setting {
                category: "soundboard",
                name: "soundboard modes",
                value: SettingValue::Whole { value: self.modes as i64, least: 64, most: 1024 },
            },
        ];
        settings.extend(KNOBS.iter().zip(&self.knobs).map(|(knob, &value)| Setting {
            category: knob.category,
            name: knob.name,
            value: SettingValue::Number { value: shortest(value), unit: knob.unit },
        }));
        settings
    }

    fn setting_nudge(&self, name: &str) -> Option<f64> {
        KNOBS.iter().find(|knob| knob.name == name).map(|knob| shortest(knob.nudge))
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let changed = *self;
        if let Some(at) = KNOBS.iter().position(|knob| knob.name == name) {
            let value = change.number()? as f32;
            if !(KNOBS[at].least..=KNOBS[at].most).contains(&value) {
                return Err(EditError::OutOfRange);
            }
            let mut knobs = self.knobs;
            knobs[at] = value;
            return Ok(Arc::new(Self { knobs, ..changed }));
        }
        Ok(Arc::new(match name {
            "microphones" => Self { microphones: MICROPHONES[change.choice(options::PIANO_MICROPHONES)?], ..changed },
            "piano" => Self { piano: change.whole(1, 9999)? as u32, ..changed },
            "stretch tuning" => Self { stretched: change.switch()?, ..changed },
            "auto gain" => Self { auto_gain: change.switch()?, ..changed },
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
        const DAMPERS: &str = "dampers";
        // A multiplier of what the key has, 1 as it has it.
        let times = |name: &'static str| number(name, 1.0, (0.1, 8.0), 0.5, 0.05);
        vec![
            Input::pitch("pitch", 0.0, 1.0),
            number("hammer speed", 5.0, (0.5, 10.0), 1.0, 0.25).unit("metres a second").in_category(HAMMER),
            number("velocity curve", 2.0, (0.5, 4.0), 0.5, 0.1).in_category(HAMMER),
            times("bass hammer hardness").in_category(HAMMER),
            times("treble hammer hardness").in_category(HAMMER),
            times("bass hammer mass").in_category(HAMMER),
            times("treble hammer mass").in_category(HAMMER),
            number("felt exponent", 1.0, (0.5, 2.0), 0.2, 0.02).in_category(HAMMER),
            times("bass strike point").range(0.25, 3.0).in_category(HAMMER),
            times("treble strike point").range(0.25, 3.0).in_category(HAMMER),
            times("bass sustain").in_category(STRINGS),
            times("treble sustain").in_category(STRINGS),
            number("bass damped decay", 0.3, (0.01, 2.0), 0.1, 0.01).unit("seconds").in_category(DAMPERS),
            number("treble damped decay", 0.08, (0.01, 2.0), 0.1, 0.01).unit("seconds").in_category(DAMPERS),
            db("level", 0.0),
            db("bass level", 0.0),
            db("treble level", 0.0),
            db("knock", 0.0).in_category(HAMMER),
            number("knock tone", CASE, (50.0, 5000.0), 200.0, 25.0).unit("Hz").pitched().in_category(HAMMER),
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
            tilt: 1.0,
            auto_gain: self.auto_gain,
            dampers_to: self.dampers_to,
            rate: rate as f32,
        })
    }

    fn whole_memory(&self, config: &EngineConfig) -> usize {
        let design = self.design();
        let line = bank::line_length(&design, &self.microphones.pair(&design), config.sample_rate);
        let strings = if self.sympathetic { Sympathetic::memory() } else { 0 };
        size_of::<PianoWhole>() + Bank::memory(self.modes, line) + strings
    }

    fn build_whole(&self, config: &EngineConfig) -> Box<dyn Module> {
        let made = self.made();
        let hearing = self.heard(&made.board);
        let pair = self.microphones.pair(&made.board.design);
        Box::new(PianoWhole {
            bank: Bank::new(&made.board, &hearing, &pair, self.spread(), config.sample_rate),
            strings: self.sympathetic.then(|| Sympathetic::new(&made.scale, &made.board, config.sample_rate)),
            dampers_to: self.dampers_to,
            due: RESTED_EVERY,
            gain: PASCAL * self.auto_gain(),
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
    /// The note's level by where its key is between the bass level and the treble level.
    tilt: f32,
    /// Whether a note's level is made up for its hammer ([`hammer_gain`]).
    auto_gain: bool,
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
            // The pairs, at the key.
            let t = along(self.key);
            let pair = |bass: usize, treble: usize| between(finite(mono(bass), 1.0), finite(mono(treble), 1.0), t);
            let (bass_level, treble_level) = (mono(PianoKit::BASS_LEVEL), mono(PianoKit::TREBLE_LEVEL));
            self.tilt = gain_of(finite(bass_level + (treble_level - bass_level) * t, 0.0).max(-59.0));
            if self.auto_gain {
                self.tilt *= hammer_gain(
                    finite(mono(PianoKit::HAMMER_SPEED), SPEED_AT_REST),
                    pair(PianoKit::BASS_HAMMER_MASS, PianoKit::TREBLE_HAMMER_MASS),
                );
            }
            let tone = finite(mono(PianoKit::KNOCK_TONE), CASE).clamp(20.0, 0.45 * self.rate);
            self.case_pole = 1.0 - libm::expf(-std::f32::consts::TAU * tone / self.rate);
            let blow = Blow {
                speed,
                hardness: pair(PianoKit::BASS_HARDNESS, PianoKit::TREBLE_HARDNESS),
                mass: pair(PianoKit::BASS_HAMMER_MASS, PianoKit::TREBLE_HAMMER_MASS),
                exponent: mono(PianoKit::FELT_EXPONENT),
                strike: pair(PianoKit::BASS_STRIKE_POINT, PianoKit::TREBLE_STRIKE_POINT),
                sustain: pair(PianoKit::BASS_SUSTAIN, PianoKit::TREBLE_SUSTAIN),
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
                let seconds = between(
                    inputs.mono(PianoKit::BASS_DAMPED_DECAY)[0],
                    inputs.mono(PianoKit::TREBLE_DAMPED_DECAY)[0],
                    along(self.key),
                );
                self.strings.damp(note_modes, seconds, 0.3, 0.05);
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
            let level = level_steady.unwrap_or_else(|| gain_of(level[at])) * self.tilt;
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
    /// What a pascal at a microphone is as sound: [`PASCAL`], by the auto gain.
    gain: f32,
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
            let (l, r) = (left[at] * self.gain, right[at] * self.gain);
            let (middle, side) = (0.5 * (l + r), 0.5 * (l - r) * width);
            left[at] = middle + side;
            right[at] = middle - side;
        }
    }
}
