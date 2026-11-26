//! The instrument kit: an acoustic instrument in one module. Each note has an exciter acting on a
//! part, and every note shares a body. The exciter is a felt hammer, a round hammer, a pluck, a
//! bow, a reed, or a jet of air; the part is strings, a part of modes (bar, tine, membrane,
//! plate, modal string, closed tube), or a bore; the body is a plate soundboard, a piano's board,
//! or nothing, with a bank of sympathetic strings if wanted. A preset starts the kit as a piano,
//! a marimba, a clarinet, a flute, a pan flute, or a bowed string, the six shortcuts the kinds
//! list offers (engine/src/kinds.rs); a new kit is the piano. Any exciter acts on any part, so a
//! reed on a bar or a bow on a membrane is whatever the physics gives. The arithmetic is the
//! parts modules', taken from dsp rather than run as modules: the mallet's blow
//! (calmsynth_dsp::mallet), the string's Karplus-Strong lines and places (calmsynth_dsp::string),
//! the resonator's modes (calmsynth_dsp::modal), the tube's bore, reed, and jet
//! (calmsynth_dsp::tube), and the bow module's friction (modules::oscillators::bow).
//!
//! An instrument is both per voice and global, so the kit is a module of two halves
//! (`module::Half`, docs/engine/voices.md), shown in the tree as one. The voice half,
//! `KitVoice`, runs for each sounding voice, per voice and fixed: the exciter, the part, the
//! dampers, the tube, the knock, the level and evening, and the placing; its inputs are the first
//! [`InstrumentKit::VOICE_INPUTS`], and its output is the voice output. The whole half,
//! `KitWhole`, runs once after the voices: the soundboard and the sympathetic strings, and the
//! audio, strings, and body outputs; its inputs are marked `.whole()`, and hear a per-voice
//! modulator only as its sum over the voices. A hidden link, summed over the voices, joins them:
//! the note placed left and right, and the note unplaced, which the board and the bank hear. The
//! exciter and the part are joined inside the voice half's own loop, so nothing is on a cycle. A
//! whole output connected into the voice sum is added once, and goes through the sum's gain once,
//! not once per voice (engine/src/modules/core/voice_sum.rs), and the voice output once for each
//! voice, as any per-voice sound is. But a whole output into a module that is per voice, such as an EQ whose
//! frequency follows the key, is heard whole by every voice, so a chord of n notes reaches the
//! voice sum n times over: what is to be done to each note on its own belongs on the voice output.
//!
//! Whatever changes over the keyboard is a pair of inputs, "bass X" at A0 and "treble X" at C8. A
//! key between takes the geometric line between the ends where both are above 0, and the straight
//! line otherwise (`between`); a key outside is held at the end. The level pair is a straight
//! line in dB. The kit evens its own keys by measuring itself at the patch's rests with the level
//! pair at 0 dB (`InstrumentKit::evening`), so every preset and every pairing is about as loud
//! on every key, and the level pair is the player's tilt on top.
//!
//! Tested in testing/tests/kit.rs: every preset, part, and exciter to the reference scheduler's
//! bits, in any blocks and on eight shards; the board's sides and the spacing; the evening, its
//! evenness over every preset, and the level pair's tilt; the felt hammer's evenness; the blown,
//! bowed, and plucked kits in tune, and legato leaps without a click; a jet on a closed bore and
//! on a closed tube of modes holding its note; a bow on a bar holding every key evenly; the
//! sympathetic strings; the settings offered; the outputs' sums; old names and levels loading.
//! The random patches carry kits with every exciter on every part, so the scheduler, shard,
//! saving, and allocation tests hold every pairing (docs/testing.md).
//!
//! Open: the felt's spectrum falls 30 to 40 dB an octave above its corner, where a recorded
//! hammer falls 20 and flattens to 12 by the fifth partial; a felt with hysteresis (Stulov's, the
//! force lagging the compression) would keep the upper partials. A pair is one line from A0 to
//! C8, where a piano's inharmonicity, hammer, and decays have a knee at the bass break: a third
//! point, or a curve setting. The evening is measured at the rests and does not see a
//! modulation, so a function of the key bending a pair is to rest at its middle value and add the
//! difference; an evening measured with the patch's modulators, or redone by the player, would
//! free the rests; and a key that hardly speaks is brought up with the rest, so the clarinet's
//! extremes are loud breath. The bridge takes the same share of every partial of the strings'
//! common motion unless "bridge unevenness" is above 0 (calmsynth_dsp::string::Bridge), when
//! each falls at a rate of its own and the bridge's give moves them a little in pitch, but its
//! yielding is a pattern of the key's own, not a board's measured answer, and nothing pulls a
//! unison's frequencies together at the bridge (Weinreich's reactive coupling, of which the
//! uneven bridge is a part). The after-sound is the strings' other way of moving
//! (`StringsPart::other_way`), struck and not fed from the bridge. A key
//! struck while its strings ring starts a new voice beside the old one, unless the note's "reuse
//! old voice if key is played again" is on, when the felt meets the same strings still moving,
//! as a piano's does (patches/matched grand 2.calmsynth). The board is statistics, not a measured board, and the spacing is nothing
//! through it alone; a board driven by each placed side would carry it at twice the cost. The
//! bow is slow to settle and rough in its bottom octave (Guettler's matched attack, or a friction
//! that grips), its high notes are a bare sawtooth before the body, and the bowed string and the
//! pan flute are a few cents sharp, a low pass in the loop delaying the first harmonic more than
//! those above; docs/bugs/bow-jumps-pitch.md holds the bowed string's known faults. A bow on a
//! bar does not stick to it, and in its bottom octave and a half builds over seconds, quietly
//! (`BOW_ON_MODES`). A jet on a closed bore or a closed tube of modes overblows to the twelfth
//! below C3, as the flute's open bore does. Not built: half-pedalling, a pluck as a displacement
//! with a position and width, the duplex strings beyond the bridge, gating the sympathetic bank's
//! damped strings, and the room in the whole half; the flutes' breath noise and bell are not yet
//! listened to.

use std::sync::Arc;

use calmsynth_dsp::decibels;
use calmsynth_dsp::line::Line;
use calmsynth_dsp::mallet::{self, Blow, BlowShape};
use calmsynth_dsp::modal::{self, Body, Heard as ModeHeard, LANES, Lane, Loss, MOST_MODES, Modes, Tuned};
use calmsynth_dsp::pitch::exp2;
use calmsynth_dsp::string::{BRIDGE_LONGEST, Bridge, KarplusStrong, Place, TOP_HERTZ};
use calmsynth_dsp::tube::{Bore, JetTuning, Mouth, STOPPED_BLOCK, jet_switch, jet_tuning, reed_reflection};

use crate::document::EditError;
use crate::module::{
    CHUNK, Combines, Each, EngineConfig, Input, Inputs, Module, ModuleSpec, Note, Numbering, Output, Outputs, Voice,
    VoiceInputs, VoiceOutputs, Voices, Voicing,
};
use crate::modules::random::{draw, seed};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// What acts on the part. A hammer or a pluck strikes once at the note, with bounces as the
/// mallet has them (`KitVoice::strike`); a bow, a reed, or a jet acts while the key is held,
/// landing and lifting, or starting and stopping, over `TONGUE` (`KitVoice::act`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exciter {
    /// A hammer of felt, which feels the part: the hammer and the part are two bodies with the
    /// felt between (calmsynth_dsp::mallet, `Blow::next_against`).
    FeltHammer,
    /// A hammer whose blow is the mallet's round hump, which does not feel the part.
    RoundHammer,
    /// A pluck: a blow at its peak from its first sample, falling straight to nothing over the
    /// contact (`BlowShape::Pluck`), so its spectrum falls 6 dB an octave above the hardness
    /// where the hump's falls 18. It does not feel the part.
    Pluck,
    /// A bow, the friction between its speed and the part's, while the key is held.
    Bow,
    /// A reed, blown at the pressure, reflecting what comes back as it opens and shuts.
    Reed,
    /// A jet of air across an edge, bent by what comes back, switching sides after its travel.
    Jet,
}

const EXCITERS: [Exciter; 6] =
    [Exciter::FeltHammer, Exciter::RoundHammer, Exciter::Pluck, Exciter::Bow, Exciter::Reed, Exciter::Jet];

impl Exciter {
    /// Whether it strikes once at the note, with a blow, or acts while the key is held.
    fn strikes(self) -> bool {
        matches!(self, Self::FeltHammer | Self::RoundHammer | Self::Pluck)
    }
}

/// What is struck, plucked, bowed, or blown for each note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// One to three strings as lines (calmsynth_dsp::string), with places and a damper
    /// (`StringsPart`).
    Strings,
    /// The resonator's parts, as modes (calmsynth_dsp::modal; `ModalPart`). The resonator's
    /// formula part is not offered.
    Bar,
    Tine,
    Membrane,
    Plate,
    ModalString,
    ClosedTube,
    /// A tube's bore as a waveguide (calmsynth_dsp::tube), closed or open at the mouth
    /// (`BorePart`).
    Bore,
}

const PARTS: [Part; 8] = [
    Part::Strings,
    Part::Bar,
    Part::Tine,
    Part::Membrane,
    Part::Plate,
    Part::ModalString,
    Part::ClosedTube,
    Part::Bore,
];

impl Part {
    /// The modal body, for a part of modes.
    fn body(self, aspect: f32) -> Option<Body> {
        match self {
            Self::Strings | Self::Bore => None,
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
    /// A plate of modes beside the part, alike on both sides (`KitWhole::tune`). A body for a
    /// bowed string, not for a piano: heard through a dense plate alone, a piano's keys are 5 to
    /// 8 dB apart and its top two octaves 10 to 15 dB down, a plate having few modes up there.
    Plate,
    /// Nothing: the parts as they are.
    None,
    /// A piano's board: modes as dense as a large board's, each heard at two places, so that
    /// the sides differ more the higher the mode (`KitWhole::tune_board`). Meant to be heard
    /// alone, with the strings level at -60 dB.
    Board,
}

const BODIES: [KitBody; 3] = [KitBody::Plate, KitBody::None, KitBody::Board];

/// The most a spaced pair's far side is late by, in seconds, at the ends of the keyboard.
const SPACING_MOST: f32 = 0.002;

/// Below this the board's two sides hear each mode alike, and above [`BOARD_APART_ABOVE`] as
/// apart as the soundboard width says; between, by the octaves from the one to the other.
const BOARD_ALIKE_BELOW: f64 = 150.0;
const BOARD_APART_ABOVE: f64 = 1500.0;
/// The highest mode a board has, in hertz, where the rate allows.
const BOARD_TOP: f64 = 12_000.0;

/// What the kit starts as: every setting and every rest at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Instrument {
    Piano,
    Marimba,
    Clarinet,
    Flute,
    PanFlute,
    BowedString,
}

const INSTRUMENTS: [Instrument; 6] = [
    Instrument::Piano,
    Instrument::Marimba,
    Instrument::Clarinet,
    Instrument::Flute,
    Instrument::PanFlute,
    Instrument::BowedString,
];

const MOUTHS: [Mouth; 2] = [Mouth::Closed, Mouth::Open];

/// How often a part's or the soundboard's modes are retuned where an input has moved, in samples,
/// counted from when the kit was built, as the resonator's are: the same whatever the spans.
const RETUNED_EVERY: u32 = 16;

/// The lowest and highest keys of the keyboard, A0 and C8, where the pairs' ends are.
const BASS_KEY: f32 = 21.0;
const TREBLE_KEY: f32 = 108.0;

/// The lowest note the strings', the bore's, and the jet's lines allow, in hertz, fixed: the
/// strings' lines for it are about 40 KB a voice.
const LOWEST: f32 = 20.0;

/// The seconds a bore fades what comes back from the old note's trip to the new one's, where a
/// note played legato leaps to another key (`Bore::fade_leaps_over`): read at once, the returning
/// wave steps, and the reed makes a click of it. A glide or a vibrato moves the trip by a small
/// part of a sample and is not faded. testing/tests/kit.rs,
/// `a_blown_kit_leaps_legato_without_a_click`.
const LEAP_FADE: f32 = 0.005;

/// The most strings to a note.
pub const MOST_STRINGS: usize = 3;

/// Below this amplitude a part no longer holds its voice: 90 dB under full scale; and the same
/// as the square of an amplitude, for a part of modes.
const HELD_ABOVE: f32 = 3.2e-5;
const HELD_ABOVE_SQUARED: f32 = 1e-9;

/// The most a bounce keeps of the blow before it, and the faintest bounce played, as the mallet
/// has them.
const MOST_BOUNCINESS: f32 = 0.95;
const FAINTEST_BOUNCE: f32 = 0.001;

/// What a bow's push on a part of modes is times, for each hertz of the note: 4 / DRIVE, so that
/// a bow meets each mode as it meets the harmonic of a string of the note bowed at the strike
/// point, and its velocity and force mean the same on any part. A string's loop, as a sum of
/// modes, drives harmonic n by 4 f sin^2(n pi b) / rate a sample for what the bow gives (what
/// the bow feels at once, 1, is that over the P / 2 harmonics, sin^2 a half on the mean), so its
/// admittance at the harmonic is 2 f T60 sin^2(n pi b) / ln 1000; a mode of the bank is driven by
/// its shape times `modal::DRIVE` / rate, and 4 f / DRIVE makes the two the same. On the bank's
/// own scale the admittance did not rise with the note, so a bar ringing 0.3 s in the treble gave
/// the bow too little to keep it going, and a bass bar too much. A bar yields far less at once
/// than a string, whose modes run to half the rate, so a bow does not stick to it, and it builds
/// over its own decay: slowly in the bass. Made to yield as a string does at once, it sticks, but
/// stick and slip on modes that are not harmonics pull the pitch flat: 56 cents at E1 with a
/// quarter of a string's yield, and a semitone with all of it.
const BOW_ON_MODES: f32 = (4.0 / modal::DRIVE) as f32;

/// How long a bow takes to land and lift, and a breath to start and stop, in seconds, as the
/// bow and the breath have it.
const TONGUE: f32 = 0.015;

/// Where a bow rests on the strings with no strike point given, as a share of the string from
/// the bridge, and the nearest to the bridge it may come.
const BOW_POINT: f32 = 0.127;
const BOW_NEAREST: f32 = 0.02;
/// What comes back to the bow from the bridge, of what went: the short part of the string
/// between bow and bridge has a loss of its own. Taken as lossless, it keeps whatever was caught
/// in it while the bow held the string, and a pattern seven periods long builds up, heard 24 dB
/// under the high notes (C6); at 0.9 it is 44 to 63 dB under.
const BOW_BRIDGE: f32 = 0.9;
/// How much harder a breath blows for a harder note, as a share of its pressure for each unit of
/// velocity over 0.7: 1.09 of the pressure at the hardest, which brightens it. Under 0.7 it
/// blows as it is and is only quieter, by the dynamics: blown less hard there, the clarinet's C3
/// at its pressure of 0.7 is 25 dB down at a velocity of 0.1, too near where a reed begins to
/// speak.
const BREATH_HARDER: f32 = 0.3;
/// What the sympathetic strings' level of 0 dB is, in dB of what the modes give for what goes
/// in: where the bank under the pedal is as loud as the strings that ring it, measured on the
/// piano preset, a phrase of five notes and a chord with the pedal down, the bank's RMS against
/// the strings'. The bank is 704 modes each answering whatever is near it, so its own dB says
/// nothing a player could reason with. A patch of format 3 or earlier, whose level was the
/// bank's own dB, loads with 44.5 added (testing/tests/kit.rs,
/// `a_kit_saved_with_its_old_sympathetic_level_sounds_as_it_did`).
pub const SYMPATHETIC_AT_0_DB: f32 = -44.5;
/// The most of a part's motion that a reed, a jet, or a bow is given to feel: four times full
/// scale, well over what any bore or string returns. A part of modes rings up under a steady
/// push, and a reed on a membrane, unheld, fed it without end, to 250 times full scale.
const FELT_MOST: f32 = 4.0;
/// What a jet's pressure is times the input's, as the breath has it.
const JET_PRESSURE: f32 = 1.6;
/// The jet's pressure at which its travel is the share of the period the jet input says: an
/// input of 0.7.
const JET_REST: f32 = 0.7 * JET_PRESSURE;
/// How far the breath's turbulence stirs where the jet rests, at any noise: 60 dB under the
/// edge's width, not heard, and what a jet on the edge itself begins from.
const JET_STIR: f32 = 0.001;

/// How the kit evens its keys: it measures itself ([`InstrumentKit::measure`]). The kit as set,
/// its inputs where the patch has them rest but for the level pair, which is at 0 dB, is played
/// one key at a time, every third key from A0 to C8 (30 keys), at a velocity of 0.7, with one
/// voice and no sympathetic strings, at 48 kHz; what it gives is measured as the mean, in dB, of
/// its peak and its RMS over [`EVENED_OVER`] seconds, from the strike for an exciter that strikes
/// and from [`EVENED_FROM`] seconds for one that does not, once it has settled: a bar bowed in
/// its bass is still building at 0.15 s, and measured from there was raised 12 dB too far; and
/// each key's level is what brings that to [`EVENED_TO`].
/// So every preset, and any exciter put on any part, is about as loud on every key and as loud as
/// the others, and the level pair is the player's tilt on top. The patch's rests are given by
/// the planner as the kit is built ([`ModuleSpec::at_rests`], docs/engine/graph.md, section 4),
/// so a patch whose rests move the sound, a harder hammer or a board in place of the strings, is
/// evened as it stands; a rest moved while the kit plays is taken up when the kit is next built.
/// Between the keys measured the dB are read in a straight line ([`evened`]). testing/tests/kit.rs,
/// `every_preset_is_as_loud_on_every_key_and_as_the_others` and
/// `the_level_pair_tilts_the_kit_over_the_evening`.
const EVENED_KEYS: usize = 30;
const EVENED_EVERY: f32 = 3.0;
const EVENED_OVER: f64 = 0.4;
const EVENED_FROM: f64 = 0.6;
/// What every kit is evened to: what the piano comes to by the same measure with the table of
/// levels it had by hand.
const EVENED_TO: f32 = -22.4;
/// The most the evening will raise or lower a key: a key that does not speak is not brought up
/// out of nothing.
const EVENED_WITHIN: f32 = 36.0;

/// The dB that even each of [`EVENED_KEYS`] keys.
type Evening = [f32; EVENED_KEYS];

/// The dB that even a key's level, from a kit's evening.
fn evened(evening: &Evening, key: f32) -> f32 {
    let at = ((key - BASS_KEY) / EVENED_EVERY).clamp(0.0, (EVENED_KEYS - 1) as f32);
    let below = (at.floor() as usize).min(EVENED_KEYS - 2);
    let share = at - below as f32;
    evening[below] + (evening[below + 1] - evening[below]) * share
}

/// Where a key is between the bass end of the keyboard and the treble, from 0 to 1.
fn along(key: f32) -> f32 {
    ((key - BASS_KEY) / (TREBLE_KEY - BASS_KEY)).clamp(0.0, 1.0)
}

/// A pair's value at `t` along the keyboard: the geometric line where both ends are above 0,
/// which is what every curve of the piano is, and the straight line otherwise.
fn between(bass: f32, treble: f32, t: f32) -> f32 {
    let (bass, treble) = (if bass.is_finite() { bass } else { 0.0 }, if treble.is_finite() { treble } else { 0.0 });
    if bass > 0.0 && treble > 0.0 {
        bass * exp2(f64::from(t) * f64::from((treble / bass).log2())) as f32
    } else {
        bass + (treble - bass) * t
    }
}

/// What the bridge takes each trip of what a note's strings do together (Weinreich, 1977, the
/// resistive part; `KarplusStrong::rest_coupled`), so that together they fall 60 dB in `prompt`
/// seconds where each alone falls in `decay`. What the strings do against one another is
/// untouched, and the detune turns the one into the other, so a note falls fast and then slowly,
/// as a piano's does: one string with one decay either rings like a harpsichord or is muted.
/// With P = rate / hertz, the period in samples, and g(T) = 10^(-3 P / (rate T)), the loop's
/// gain for a T60 of T:
///
/// ```text
/// takes = 1 - g(prompt) / g(decay)        0 where prompt >= decay
/// ```
///
/// It costs an add and a multiply a string. A key with one string has no prompt sound.
fn bridge_takes(hertz: f32, decay: f32, prompt: f32, rate: f32) -> f32 {
    let finite = |x: f32, otherwise: f64| if x.is_finite() { f64::from(x) } else { otherwise };
    let period = f64::from(rate) / finite(hertz, 440.0).max(1.0);
    let decay = finite(decay, 1000.0).clamp(0.001, 1000.0);
    let prompt = finite(prompt, 1000.0).clamp(0.001, 1000.0);
    if prompt >= decay {
        return 0.0;
    }
    let exponent = -3.0 * period / f64::from(rate) * (1.0 / prompt - 1.0 / decay);
    (1.0 - libm::pow(10.0, exponent)).clamp(0.0, 1.0) as f32
}

/// A setting's number as the shortest decimal that is this f32, 1.6 and not the 1.600000023841858
/// that is its nearest f64.
fn shortest(x: f32) -> f64 {
    x.to_string().parse().unwrap_or_else(|_| f64::from(x))
}

/// The friction between bow and part for a difference of `difference` in their speeds, by
/// `slope`, 5 - 4 force, as the bow module has it from the Synthesis ToolKit's BowTable:
///
/// ```text
/// friction(d) = min(1, (|d * slope| + 0.75)^-4)
/// ```
///
/// Not a friction that grips (Friedlander's, as McIntyre, Schumacher, and Woodhouse have it: the
/// string held to the bow while holding takes less than the rosin's grip): in a copy of the loop
/// it plays every key in tune within a cent, but on the kit's string it leaves the sound off the
/// harmonics at -9 to -35 dB (this gives -32 to -53), E6 never settles, and A5 and A6 are 14
/// cents flat and 17 sharp. The copy reads its line by a straight line and has no loss filter
/// with a phase of its own; which difference matters is not known.
#[inline]
fn friction(difference: f32, slope: f32) -> f32 {
    let bent = (difference * slope).abs() + 0.75;
    let bent = bent * bent;
    (1.0 / (bent * bent)).min(1.0)
}

/// The instrument kit. The fields are its settings and where its inputs rest. Cost: 24 voices of
/// the piano held, on one thread in blocks of 64 at 48 kHz, take about 14 percent of a core with
/// the sympathetic bank and 12 without, half what the same piano costs as a patch of parts; a
/// block in which 24 notes begin takes about 0.5 ms.
#[derive(Clone)]
pub struct InstrumentKit {
    /// What it started as, which the instrument setting says and sets.
    pub instrument: Instrument,
    pub exciter: Exciter,
    pub part: Part,
    /// A part of modes: how many, 1 to [`MOST_MODES`], and a plate's length over its width.
    pub part_modes: usize,
    pub part_aspect: f32,
    /// A bore's mouth, closed as by a reed or open as a flute's.
    pub mouth: Mouth,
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
    /// Whether every key's string rings in sympathy with what is played, and with how many
    /// modes each.
    pub sympathetic: bool,
    pub sympathetic_modes: usize,
    /// Whether each note has a tube under it, tuned to the note, as a marimba's bars have.
    pub tubes: bool,
    /// Whether the kit evens its own keys by measuring itself ([`EVENED_KEYS`]). Not a
    /// setting and not saved: on for every kit, and off only for the kit that is being measured.
    pub evens: bool,
    pub rests: Rests,
    /// The part's modes, for a part of modes, the soundboard's, and the sympathetic strings',
    /// each made whenever a setting that says what they are is set.
    part_shapes: Option<Arc<Modes>>,
    shapes: Arc<Modes>,
    sympathetic_shapes: Arc<Modes>,
    /// Where the patch has every input rest, one for each in order, given by the planner as
    /// the kit is built ([`ModuleSpec::at_rests`]): what the evening measures the kit at. None
    /// until the planner gives them, when the preset's rests stand in.
    evened_at: Option<Box<[f32]>>,
}

/// Where the kit's inputs rest, in the order of its inputs; a pair is the bass end and then the
/// treble. Every input adds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rests {
    pub pitch: f32,
    /// The blow's hardness in hertz, as the mallet's: contact lasts about 1 / hardness.
    pub hardness: (f32, f32),
    /// How much softer the softest note is, in dB: a hammer or a pluck strikes more gently, a
    /// bow, a reed, or a jet is quieter by this much.
    pub dynamics: f32,
    /// How much less hard a hammer or a pluck is for the softest note, in octaves.
    pub stiffening: f32,
    /// The blow's rasp, or the breath's turbulence, from 0 to 1.
    pub noise: f32,
    /// The share of the part's travel the felt feels.
    pub give: (f32, f32),
    pub bounce_time: f32,
    pub bounciness: f32,
    /// How hard a reed or a jet is blown.
    pub pressure: f32,
    /// The jet's travel as a share of the period, at a pressure of 0.7. It sets the tone, not the
    /// tuning (`KitVoice::act`).
    pub jet: f32,
    /// How far off the edge the jet rests, and its low pass in multiples of the note. On the edge
    /// a jet feeds every odd harmonic and starves the even ones, a pan flute's sound; a concert
    /// flute's rests a little off it, so it spends longer on one side and makes even harmonics,
    /// and is slow, bending less to faster motion, so the bore's own resonances ring above the
    /// note (Fletcher; Verge).
    pub jet_offset: f32,
    pub jet_cutoff: f32,
    /// The bow's speed and pressure.
    pub velocity: f32,
    pub force: f32,
    /// How far a note's outermost strings are either side of its pitch, in semitones, the rest
    /// evenly between.
    pub detune: f32,
    /// Inharmonicity B, for strings and the modal string.
    pub stiffness: (f32, f32),
    /// T60 with the key held, and of the partials at 4 kHz.
    pub decay: (f32, f32),
    pub top_decay: (f32, f32),
    /// How long a note's strings ring together before they part, for 60 dB (`bridge_takes`).
    pub prompt_decay: (f32, f32),
    /// Where the exciter acts, from 0 to 1: for strings, 0 is nowhere, the string as it is; for
    /// a bow, its point from the bridge. A part of modes is heard at the pickup point; strings
    /// are heard everywhere and a bore at its bell.
    pub strike_point: (f32, f32),
    pub pickup_point: (f32, f32),
    /// The bore's bell cutoff, in hertz.
    pub bell: (f32, f32),
    /// The player's tilt on top of the evening, in dB, a straight line between the ends.
    pub level: (f32, f32),
    /// T60 with the damper down, never longer than the decay.
    pub damped_decay: (f32, f32),
    pub board_frequency: f32,
    pub board_decay: f32,
    pub board_top_decay: f32,
    pub board_strike: f32,
    pub board_pickup: f32,
    pub board_level: f32,
    /// How loud the part itself is beside the soundboard, in dB; at -60, not heard.
    pub strings_level: f32,
    /// How far the keys are spread left and right, from 0 to 1.
    pub width: f32,
    /// How late the far side of a note at either end of the keyboard arrives, in seconds, as a
    /// spaced pair over the bridge would hear it; 0 for not at all. It is time beside the
    /// width's level, and the ear places a note by time far more readily (testing/tests/kit.rs,
    /// `the_spacing_puts_the_far_side_late`).
    pub spacing: f32,
    /// How far apart the board's two sides hear its higher modes, from 0 to 1.
    pub board_width: f32,
    /// The board's coincidence frequency, in hertz: its radiation rises to it and falls above.
    pub board_coincidence: f32,
    /// How loud the hammer's knock and the damper's fall are, in dB; at -60, not there.
    pub knock: f32,
    pub damper_noise: f32,
    /// How loud a note's tube is beside its part, in dB, and how long it rings, in seconds.
    pub tube_level: f32,
    pub tube_decay: f32,
    /// How loud the strings' other way of moving is struck, in dB under the blow; at -60, not
    /// there (`StringsPart::other_way`).
    pub after_sound: f32,
    /// How unevenly the bridge yields over frequency, from 0 to 0.95: 0 draws off every partial
    /// of what a note's strings do together alike, more each partial at a rate of its own
    /// (calmsynth_dsp::string::Bridge).
    pub bridge_unevenness: f32,
    /// Where along the strings the dampers press, from 0 to 0.5; at 0, nowhere, the damper
    /// being the strings' loss retuned to the damped decay, every partial alike.
    pub damper_point: f32,
    /// How loud the sympathetic strings are, in dB.
    pub sympathetic_level: f32,
}

impl std::fmt::Debug for InstrumentKit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("InstrumentKit")
            .field("instrument", &self.instrument)
            .field("exciter", &self.exciter)
            .field("part", &self.part)
            .field("part_modes", &self.part_modes)
            .field("part_aspect", &self.part_aspect)
            .field("mouth", &self.mouth)
            .field("strings", &self.strings)
            .field("two_from", &self.two_from)
            .field("three_from", &self.three_from)
            .field("dampers_to", &self.dampers_to)
            .field("body", &self.body)
            .field("modes", &self.modes)
            .field("aspect", &self.aspect)
            .field("sympathetic", &self.sympathetic)
            .field("sympathetic_modes", &self.sympathetic_modes)
            .field("tubes", &self.tubes)
            .field("evens", &self.evens)
            .field("rests", &self.rests)
            .field("evened_at", &self.evened_at)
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
            && self.mouth == other.mouth
            && self.strings == other.strings
            && self.two_from == other.two_from
            && self.three_from == other.three_from
            && self.dampers_to == other.dampers_to
            && self.body == other.body
            && self.modes == other.modes
            && self.aspect == other.aspect
            && self.sympathetic == other.sympathetic
            && self.sympathetic_modes == other.sympathetic_modes
            && self.tubes == other.tubes
            && self.evens == other.evens
            && self.rests == other.rests
            && self.evened_at == other.evened_at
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
    pub const PRESSURE: usize = 10;
    pub const JET: usize = 11;
    pub const JET_OFFSET: usize = 12;
    pub const JET_CUTOFF: usize = 13;
    pub const VELOCITY: usize = 14;
    pub const FORCE: usize = 15;
    pub const DETUNE: usize = 16;
    pub const BASS_STIFFNESS: usize = 17;
    pub const TREBLE_STIFFNESS: usize = 18;
    pub const BASS_DECAY: usize = 19;
    pub const TREBLE_DECAY: usize = 20;
    pub const BASS_TOP_DECAY: usize = 21;
    pub const TREBLE_TOP_DECAY: usize = 22;
    pub const BASS_PROMPT_DECAY: usize = 23;
    pub const TREBLE_PROMPT_DECAY: usize = 24;
    pub const BASS_STRIKE_POINT: usize = 25;
    pub const TREBLE_STRIKE_POINT: usize = 26;
    pub const BASS_PICKUP_POINT: usize = 27;
    pub const TREBLE_PICKUP_POINT: usize = 28;
    pub const BASS_BELL: usize = 29;
    pub const TREBLE_BELL: usize = 30;
    pub const BASS_LEVEL: usize = 31;
    pub const TREBLE_LEVEL: usize = 32;
    pub const BASS_DAMPED_DECAY: usize = 33;
    pub const TREBLE_DAMPED_DECAY: usize = 34;
    pub const WIDTH: usize = 35;
    pub const SPACING: usize = 36;
    pub const KNOCK: usize = 37;
    pub const DAMPER_NOISE: usize = 38;
    pub const TUBE_LEVEL: usize = 39;
    pub const TUBE_DECAY: usize = 40;
    pub const AFTER_SOUND: usize = 41;
    pub const BRIDGE_UNEVENNESS: usize = 42;
    pub const DAMPER_POINT: usize = 43;
    /// How many inputs the voice half has.
    pub const VOICE_INPUTS: usize = 44;
    // The whole half's inputs, numbered as the module has them; the whole body has each at its
    // number less VOICE_INPUTS, and the link after them.
    pub const BOARD_FREQUENCY: usize = 44;
    pub const BOARD_DECAY: usize = 45;
    pub const BOARD_TOP_DECAY: usize = 46;
    pub const BOARD_STRIKE_POINT: usize = 47;
    pub const BOARD_PICKUP_POINT: usize = 48;
    pub const BOARD_LEVEL: usize = 49;
    pub const STRINGS_LEVEL: usize = 50;
    pub const SYMPATHETIC_LEVEL: usize = 51;
    pub const BOARD_WIDTH: usize = 52;
    pub const BOARD_COINCIDENCE: usize = 53;
    /// The link's place among the whole body's inputs, and its channels: the note placed left
    /// and right, and the note before it was placed, for the board and the sympathetic strings.
    const LINK: usize = 10;
    const LINK_CHANNELS: usize = 3;
    /// The sympathetic strings are those of the keyboard, A0 to C8.
    const KEYS: usize = 88;
    // The outputs: audio, strings, and body of the whole half, voice of the voice half. Each
    // body has its own in the module's order, and the voice body the link after them.
    pub const AUDIO: usize = 0;
    pub const STRINGS: usize = 1;
    pub const VOICE: usize = 2;
    pub const BODY: usize = 3;
    /// Where the voice body has the voice output and the link, and the whole body the body.
    const VOICE_IN_VOICE_BODY: usize = 0;
    const LINK_OUT: usize = 1;
    const BODY_IN_WHOLE_BODY: usize = 2;

    /// The kit as `instrument` starts it.
    pub fn of(instrument: Instrument) -> Self {
        match instrument {
            Instrument::Piano => Self::piano(),
            Instrument::Marimba => Self::marimba(),
            Instrument::Clarinet => Self::clarinet(),
            Instrument::Flute => Self::flute(),
            Instrument::PanFlute => Self::pan_flute(),
            Instrument::BowedString => Self::bowed_string(),
        }
    }

    /// The piano: a felt hammer on up to three strings, two from F sharp 1 and three from G2,
    /// dampers to E6, heard through a board alone, with sympathetic strings. The hammer pair, 450
    /// Hz to 15 kHz, is harder than a first guess (150 to 9000) would give: with a softer treble
    /// hammer, whose contact outlasts the string's period at the top, the felt feeds on the
    /// returning wave at a give of 1.6 and blows the top two keys up by 20 dB
    /// (testing/tests/kit.rs, `the_felt_hammer_is_even_over_the_top_keys_and_over_velocity`).
    /// The decays are the literature's rates for a piano, not measured from one.
    pub fn piano() -> Self {
        // Heard through its board alone, as a piano is (`KitWhole::tune_board`): a board of 768
        // modes, which has the treble's modes a plate lacks and the width of a real one. The
        // plate's strike and pickup points below are not used.
        let (modes, aspect) = (768, 1.6);
        Self {
            instrument: Instrument::Piano,
            exciter: Exciter::FeltHammer,
            part: Part::Strings,
            part_modes: 24,
            part_aspect: 1.5,
            mouth: Mouth::Closed,
            strings: 3,
            two_from: 30,
            three_from: 43,
            dampers_to: 88,
            body: KitBody::Board,
            modes,
            aspect,
            sympathetic: true,
            sympathetic_modes: 8,
            tubes: false,
            evens: true,
            rests: Rests {
                pitch: 0.0,
                hardness: (450.0, 15000.0),
                dynamics: 14.0,
                stiffening: 1.5,
                noise: 0.03,
                give: (0.63, 1.62),
                bounce_time: 0.0,
                bounciness: 0.5,
                pressure: 0.7,
                jet: 0.5,
                jet_offset: 0.2,
                jet_cutoff: 1.0,
                velocity: 0.5,
                force: 0.5,
                detune: 0.025,
                stiffness: (0.000214, 0.00502),
                decay: (50.0, 3.0),
                top_decay: (6.0, 1.0),
                prompt_decay: (20.0, 1.2),
                strike_point: (0.107, 0.0666),
                pickup_point: (0.75, 0.75),
                bell: (1500.0, 1500.0),
                level: (0.0, 0.0),
                damped_decay: (0.12, 0.12),
                // The board: from 50 Hz, a grand's first mode, ringing 0.4 s and 0.15 at 4 kHz,
                // rising toward coincidence at 1.5 kHz; the strings heard through it alone.
                board_frequency: 50.0,
                board_decay: 0.4,
                board_top_decay: 0.15,
                board_strike: 0.3,
                board_pickup: 0.65,
                board_level: 0.0,
                strings_level: -60.0,
                width: 0.5,
                spacing: 0.0,
                board_width: 1.0,
                board_coincidence: 1500.0,
                knock: -18.0,
                damper_noise: -24.0,
                tube_level: 0.0,
                tube_decay: 0.25,
                after_sound: -60.0,
                bridge_unevenness: 0.0,
                damper_point: 0.0,
                // As loud as the strings under the pedal (SYMPATHETIC_AT_0_DB); 5.5 dB under them
                // is not loud enough.
                sympathetic_level: 0.0,
            },
            part_shapes: None,
            shapes: Arc::new(Modes::new(Body::Plate { aspect }, modes)),
            sympathetic_shapes: Arc::new(Modes::new(Body::String, 8)),
            evened_at: None,
        }
    }

    /// A marimba: a bar of 24 modes for each note, struck near its middle by a round mallet of
    /// yarn, softer in the bass, heard everywhere, ringing a second and a half in the bass and a
    /// third of one at the top, with no dampers and no board, and a tube under each bar. A first
    /// guess from the physics, not measured against a marimba.
    pub fn marimba() -> Self {
        let piano = Self::piano();
        Self {
            instrument: Instrument::Marimba,
            tubes: true,
            exciter: Exciter::RoundHammer,
            part: Part::Bar,
            part_modes: 24,
            part_aspect: 1.5,
            strings: 1,
            dampers_to: 0,
            body: KitBody::None,
            sympathetic: false,
            rests: Rests {
                width: 0.5,
                knock: -60.0,
                damper_noise: -60.0,
                hardness: (600.0, 3000.0),
                dynamics: 14.0,
                stiffening: 1.0,
                noise: 0.02,
                stiffness: (0.0, 0.0),
                decay: (1.5, 0.3),
                top_decay: (0.6, 0.15),
                strike_point: (0.45, 0.45),
                pickup_point: (0.3, 0.3),
                level: (0.0, 0.0),
                damped_decay: (0.1, 0.1),
                ..piano.rests
            },
            part_shapes: Some(Arc::new(Modes::new(Body::Bar, 24))),
            ..piano
        }
    }

    /// A clarinet: a reed on a bore closed at the mouth, at a pressure of 0.7 with noise 0.05; no
    /// dampers, no board. The knock and the damper noise are the piano's and unused: a reed does
    /// not strike and there are no dampers.
    pub fn clarinet() -> Self {
        let piano = Self::piano();
        Self {
            instrument: Instrument::Clarinet,
            exciter: Exciter::Reed,
            part: Part::Bore,
            mouth: Mouth::Closed,
            strings: 1,
            dampers_to: 0,
            body: KitBody::None,
            sympathetic: false,
            rests: Rests {
                width: 0.0,
                noise: 0.05,
                pressure: 0.7,
                // The bore loses as much each trip on every key, so its decay is longer the
                // longer the bore, and its bell is higher the higher the note: a decay the same
                // in seconds on every key (0.3) is too great a loss each trip below C3 for the
                // reed to keep it going, and a fixed bell (1500 Hz) sits under the note above C5.
                // Both pairs pass through those values at C4, and the clarinet speaks within 2
                // cents from A1 to C7.
                decay: (1.5, 0.041),
                top_decay: (0.3, 0.3),
                bell: (535.0, 5350.0),
                level: (0.0, 0.0),
                damped_decay: (0.1, 0.1),
                ..piano.rests
            },
            part_shapes: None,
            ..piano
        }
    }

    /// A concert flute: a jet across the mouth of a bore open there, at a pressure of 0.7, its
    /// travel half the period, resting 0.2 off the edge and following the bore up to the note
    /// itself, which between them give the second harmonic 13 to 16 dB under the first and the
    /// rest falling away above; noise 0.05, the bell at 3000 Hz.
    pub fn flute() -> Self {
        let clarinet = Self::clarinet();
        Self {
            instrument: Instrument::Flute,
            exciter: Exciter::Jet,
            mouth: Mouth::Open,
            rests: Rests {
                jet: 0.5,
                jet_offset: 0.2,
                jet_cutoff: 1.0,
                decay: (0.3, 0.3),
                bell: (3000.0, 3000.0),
                level: (0.0, 0.0),
                ..clarinet.rests
            },
            ..clarinet
        }
    }

    /// A pan flute: the flute's jet resting nearer the edge and following the bore far up, so
    /// that the odd harmonics stand alone, hollow and near a square wave.
    pub fn pan_flute() -> Self {
        let flute = Self::flute();
        Self {
            instrument: Instrument::PanFlute,
            rests: Rests { jet_offset: 0.1, jet_cutoff: 16.0, level: (0.0, 0.0), ..flute.rests },
            ..flute
        }
    }

    /// A bowed string: a bow an eighth of the way along one string, ringing 6 seconds in the bass
    /// to 0.8 at the top, damped when the key is up, as a finger lifting does, and heard through a
    /// plate body in place of the string.
    ///
    /// No stiffness, because a bow holds a string to whole multiples of its note and a stiff
    /// string's own partials, a little sharp of those, ring beside the bowed ones as a shrill
    /// metallic resonance: at B = 0.0002 the share off the harmonics is -11 to -13 dB, with none
    /// -22 to -27. A short top decay, 0.05 to 0.02 s, because a string whose top rings long
    /// squeals under a bow, the corner that should go round once a period breaking into many.
    /// Speed and force go together: 0.15 at 0.5 and 0.25 at 0.8 both play every key from E1 to
    /// C7 and 0.25 at 0.5 does not; of six pairs tried, 0.2 at 0.9 settles cleanest.
    pub fn bowed_string() -> Self {
        let piano = Self::piano();
        let aspect = piano.aspect;
        Self {
            instrument: Instrument::BowedString,
            exciter: Exciter::Bow,
            part: Part::Strings,
            strings: 1,
            dampers_to: 127,
            body: KitBody::Plate,
            sympathetic: false,
            rests: Rests {
                width: 0.0,
                velocity: 0.2,
                force: 0.9,
                stiffness: (0.0, 0.0),
                decay: (6.0, 0.8),
                top_decay: (0.05, 0.02),
                strike_point: (BOW_POINT, BOW_POINT),
                damper_noise: -60.0,
                level: (0.0, 0.0),
                // The body: a plate of many modes that ring so briefly they run together, heard
                // in place of the string, which takes the sawtooth's edge off as an instrument's
                // body does: from A5 up the sound from 4 to 8 kHz is 18 to 34 dB under the whole,
                // where the bare string's is 6 to 13. A plate ringing as long as a piano's board
                // (0.15 s) is no body: 19 to 36 dB between one key and another.
                board_frequency: 110.0,
                board_decay: 0.03,
                board_top_decay: 0.01,
                board_strike: 0.11,
                board_pickup: 0.83,
                board_level: 14.0,
                strings_level: -60.0,
                damped_decay: (0.3, 0.3),
                ..piano.rests
            },
            part_shapes: None,
            ..piano
        }
        .reshaped(256, aspect)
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

    /// The same, with its sympathetic strings' modes found again for so many.
    fn with_sympathetic(self, on: bool, modes: usize) -> Self {
        Self {
            sympathetic: on,
            sympathetic_modes: modes,
            sympathetic_shapes: Arc::new(Modes::new(Body::String, modes)),
            ..self
        }
    }

    /// The kit's evening ([`EVENED_KEYS`]): measured the first time a kit set as this one is
    /// asks, on whatever thread builds (never the audio thread), and kept for the life of the
    /// program, keyed by a hash of the kit's settings and rests as printed. It depends only on
    /// what the patch file holds, so a saved and loaded patch sounds the same. A fitter that moves
    /// the rests on every candidate pays the measuring on each.
    fn evening(&self) -> Arc<Evening> {
        use std::collections::HashMap;
        use std::sync::{Mutex, OnceLock};
        static KEPT: OnceLock<Mutex<HashMap<u64, Arc<Evening>>>> = OnceLock::new();
        // A kit set alike is found by the hash of how it prints, hashed as it is printed, so
        // that finding one allocates nothing: a build is held to the memory it declares.
        struct Hashed(std::collections::hash_map::DefaultHasher);
        impl std::fmt::Write for Hashed {
            fn write_str(&mut self, text: &str) -> std::fmt::Result {
                std::hash::Hasher::write(&mut self.0, text.as_bytes());
                Ok(())
            }
        }
        let mut hashed = Hashed(std::collections::hash_map::DefaultHasher::new());
        let _ = std::fmt::Write::write_fmt(&mut hashed, format_args!("{self:?}"));
        let key = std::hash::Hasher::finish(&hashed.0);
        let kept = KEPT.get_or_init(|| Mutex::new(HashMap::new()));
        if let Some(found) = kept.lock().expect("no measuring panics").get(&key) {
            return Arc::clone(found);
        }
        // Measured outside the lock: a second kit set alike may measure too, to the same end.
        let measured = Arc::new(self.measure());
        Arc::clone(kept.lock().expect("no measuring panics").entry(key).or_insert(measured))
    }

    /// Plays the kit a key at a time, with one voice, no evening, and no sympathetic strings,
    /// and gives what evens each key ([`EVENED_KEYS`]):
    ///
    /// ```text
    /// blend = (20 log10(peak) + 20 log10(rms)) / 2
    /// gain  = clamp(EVENED_TO - blend, -EVENED_WITHIN, EVENED_WITHIN)    0 for a key with no sound
    /// ```
    fn measure(&self) -> Evening {
        use crate::document::Document;
        use crate::engine::{Engine, Event, Played};
        use crate::plan::Planner;
        const RATE: f64 = 48_000.0;
        const BLOCK: usize = 64;
        let alone = Self { evens: false, ..self.clone() }.with_sympathetic(false, self.sympathetic_modes);
        let strikes = alone.exciter.strikes();
        let mut patch = Document::new();
        if patch.set_voices(1).is_err() {
            return [0.0; EVENED_KEYS];
        }
        let kit = patch.add(alone);
        let output = patch.output();
        if patch.connect(kit.port(Self::AUDIO), output.port(0)).is_err() {
            return [0.0; EVENED_KEYS];
        }
        // As the patch has the inputs rest, where the planner has said; else as the preset has.
        if let Some(rests) = &self.evened_at {
            for (port, &rest) in rests.iter().enumerate() {
                if patch.set_rest(kit.port(port), rest).is_err() {
                    break;
                }
            }
        }
        // The level pair is the player's tilt on top of the evening, so it is measured at 0 dB:
        // measured where it rests, the evening would take it back out.
        for port in [Self::BASS_LEVEL, Self::TREBLE_LEVEL] {
            if patch.set_rest(kit.port(port), 0.0).is_err() {
                return [0.0; EVENED_KEYS];
            }
        }
        let (from, samples) = if strikes {
            (0, (EVENED_OVER * RATE) as usize)
        } else {
            ((EVENED_FROM * RATE) as usize, ((EVENED_FROM + EVENED_OVER) * RATE) as usize)
        };
        // One key's measure, in a fresh engine of its own.
        let measure_key = |point: usize| -> f32 {
            let key = (BASS_KEY + point as f32 * EVENED_EVERY) as u8;
            let (mut left, mut right) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
            let mut engine = Engine::new();
            engine.install(Planner::new(EngineConfig::at(RATE)).plan(&patch));
            let (mut peak, mut squares, mut counted) = (0.0f32, 0.0f64, 0usize);
            let mut at = 0;
            while at < samples {
                let pressed = [Event { at: 0, played: Played::Pressed { key, velocity: 0.7 } }];
                engine.process(if at == 0 { &pressed } else { &[] }, &mut left, &mut right);
                for (k, (&l, &r)) in left.iter().zip(&right).enumerate() {
                    if at + k < from {
                        continue;
                    }
                    // The two sides' power and the louder peak, not the middle's: through a
                    // board the sides differ in phase, and the middle loses what they cancel,
                    // which a listener with two ears does not. Alike on both sides, as the
                    // plate is, this is the middle to the bit.
                    peak = peak.max(l.abs()).max(r.abs());
                    squares += 0.5 * (f64::from(l * l) + f64::from(r * r));
                    counted += 1;
                }
                at += BLOCK;
            }
            let rms = (squares / counted.max(1) as f64).sqrt() as f32;
            if peak.is_finite() && peak > 1e-5 && rms > 0.0 {
                let blend = 0.5 * (20.0 * peak.log10() + 20.0 * rms.log10());
                (EVENED_TO - blend).clamp(-EVENED_WITHIN, EVENED_WITHIN)
            } else {
                0.0
            }
        };
        // The keys are measured on every core at once, each in an engine of its own with
        // denormals flushed as the plugin flushes them, so the bits are the same as one after
        // another on any thread; a board of 768 modes, most of the cost, then takes about a tenth
        // of a second where one key after another takes four. A kit is built off the audio
        // thread.
        let mut evening = [0.0f32; EVENED_KEYS];
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(EVENED_KEYS);
        let per_thread = EVENED_KEYS.div_ceil(threads);
        std::thread::scope(|scope| {
            for (chunk_at, chunk) in evening.chunks_mut(per_thread).enumerate() {
                let measure_key = &measure_key;
                scope.spawn(move || {
                    let _flushed = calmsynth_dsp::denormals::Flushed::new();
                    for (k, gain) in chunk.iter_mut().enumerate() {
                        *gain = measure_key(chunk_at * per_thread + k);
                    }
                });
            }
        });
        evening
    }

    /// The same, with its soundboard's modes found again for these settings.
    fn reshaped(self, modes: usize, aspect: f32) -> Self {
        Self { modes, aspect, shapes: Arc::new(Modes::new(Body::Plate { aspect }, modes)), ..self }
    }

    fn key_setting(name: &'static str, value: u8, category: &'static str) -> Setting {
        Setting { category, name, value: SettingValue::Key { value } }
    }

    fn choice(name: &'static str, category: &'static str, chosen: usize, options: &'static [&'static str]) -> Setting {
        Setting { category, name, value: SettingValue::Choice { chosen, options } }
    }
}

impl ModuleSpec for InstrumentKit {
    fn name(&self) -> &'static str {
        "instrument"
    }

    /// The settings the kit offers as it is set: those of the part and the body it has, and no
    /// others, so that a mouth with no bore, or how many strings a bar has, is not in the tree.
    /// One not offered is kept, and may still be set, so that a patch file loads in any order; it
    /// is not saved, and is as the preset has it when the kit is loaded. testing/tests/kit.rs,
    /// `the_kit_offers_the_settings_of_what_it_has`.
    fn settings(&self) -> Vec<Setting> {
        let (strings, bore) = (self.part == Part::Strings, self.part == Part::Bore);
        let mut settings = vec![
            Self::choice(
                "preset",
                "",
                INSTRUMENTS.iter().position(|&i| i == self.instrument).unwrap_or(0),
                options::INSTRUMENTS,
            ),
            Self::choice(
                "exciter",
                "exciter",
                EXCITERS.iter().position(|&e| e == self.exciter).unwrap_or(0),
                options::EXCITERS,
            ),
            Self::choice("part", "part", PARTS.iter().position(|&p| p == self.part).unwrap_or(0), options::PARTS),
        ];
        // A part of modes has so many, and a plate its aspect.
        if !strings && !bore {
            settings.push(Setting {
                category: "part",
                name: "part modes",
                value: SettingValue::Whole { value: self.part_modes as i64, least: 1, most: MOST_MODES as i64 },
            });
        }
        if self.part == Part::Plate {
            settings.push(Setting {
                category: "part",
                name: "part aspect",
                value: SettingValue::Number { value: shortest(self.part_aspect), unit: "" },
            });
        }
        // A bore has a mouth.
        if bore {
            settings.push(Self::choice(
                "mouth",
                "part",
                MOUTHS.iter().position(|&m| m == self.mouth).unwrap_or(0),
                options::MOUTHS,
            ));
        }
        // Strings are so many a note, and from which keys two and three where there may be.
        if strings {
            settings.push(Setting {
                category: "part",
                name: "strings",
                value: SettingValue::Whole { value: self.strings as i64, least: 1, most: MOST_STRINGS as i64 },
            });
            if self.strings >= 2 {
                settings.push(Self::key_setting("two strings from", self.two_from, "part"));
            }
            if self.strings >= 3 {
                settings.push(Self::key_setting("three strings from", self.three_from, "part"));
            }
        }
        settings.extend([
            Self::key_setting("dampers to", self.dampers_to, "dampers"),
            Self::choice(
                "body",
                "soundboard",
                BODIES.iter().position(|&b| b == self.body).unwrap_or(0),
                options::BODIES,
            ),
        ]);
        // A soundboard has its modes and its aspect.
        if self.body != KitBody::None {
            settings.push(Setting {
                category: "soundboard",
                name: "soundboard modes",
                value: SettingValue::Whole { value: self.modes as i64, least: 1, most: MOST_MODES as i64 },
            });
        }
        if self.body == KitBody::Plate {
            settings.push(Setting {
                category: "soundboard",
                name: "soundboard aspect",
                value: SettingValue::Number { value: shortest(self.aspect), unit: "" },
            });
        }
        settings.extend([
            Setting { category: "tube", name: "tubes", value: SettingValue::Switch(self.tubes) },
            Setting { category: "sympathetic", name: "sympathetic", value: SettingValue::Switch(self.sympathetic) },
        ]);
        if self.sympathetic {
            settings.push(Setting {
                category: "sympathetic",
                name: "sympathetic modes",
                value: SettingValue::Whole { value: self.sympathetic_modes as i64, least: 1, most: 64 },
            });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let changed = self.clone();
        let key = || change.whole(0, 127).map(|key| key as u8);
        let aspect = |given: f64| -> Result<f32, EditError> {
            if (1.0..=16.0).contains(&given) { Ok(given as f32) } else { Err(EditError::OutOfRange) }
        };
        Ok(Arc::new(match name {
            "preset" => Self::of(INSTRUMENTS[change.choice(options::INSTRUMENTS)?]),
            "exciter" => Self { exciter: EXCITERS[change.choice(options::EXCITERS)?], ..changed },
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
            "mouth" => Self { mouth: MOUTHS[change.choice(options::MOUTHS)?], ..changed },
            "strings" => Self { strings: change.whole(1, MOST_STRINGS as i64)? as usize, ..changed },
            "two strings from" => Self { two_from: key()?, ..changed },
            "three strings from" => Self { three_from: key()?, ..changed },
            "dampers to" => Self { dampers_to: key()?, ..changed },
            "body" => Self { body: BODIES[change.choice(options::BODIES)?], ..changed },
            "soundboard modes" => {
                let modes = change.whole(1, MOST_MODES as i64)? as usize;
                changed.reshaped(modes, self.aspect)
            }
            "soundboard aspect" => {
                let aspect = aspect(change.number()?)?;
                changed.reshaped(self.modes, aspect)
            }
            "tubes" => Self { tubes: change.switch()?, ..changed },
            "sympathetic" => {
                let on = change.switch()?;
                changed.with_sympathetic(on, self.sympathetic_modes)
            }
            "sympathetic modes" => {
                let modes = change.whole(1, 64)? as usize;
                changed.with_sympathetic(self.sympathetic, modes)
            }
            _ => return Err(EditError::NoSuchSetting),
        }))
    }

    /// The preset setting starts the kit afresh, every setting and every rest where the preset
    /// has it; it asks no confirmation, as there is undo.
    fn forgets_rests(&self, name: &str, _: &SettingChange) -> Vec<usize> {
        if name == "preset" { (0..self.own_inputs().len()).collect() } else { Vec::new() }
    }

    /// The inputs, every one adding; "used" says when the tree shows one as in use, which is when
    /// the exciter, part, or body it belongs to is there. The tree shows a pair as one line saying
    /// what it comes to at C4, with its two ends inside it (docs/controller/tree.md).
    fn own_inputs(&self) -> Vec<Input> {
        let r = &self.rests;
        let (felt, strikes) = (self.exciter == Exciter::FeltHammer, self.exciter.strikes());
        let (bow, reed, jet) =
            (self.exciter == Exciter::Bow, self.exciter == Exciter::Reed, self.exciter == Exciter::Jet);
        let (strings, bore) = (self.part == Part::Strings, self.part == Part::Bore);
        let modes = !strings && !bore;
        let board = self.body != KitBody::None;
        let plate = self.body == KitBody::Plate;
        let number = |name: &'static str, rest: f32, depth: (f32, f32), nudge: f32| {
            Input::parameter(name, rest, Combines::Adds).depth(depth.0, depth.1).nudged_by(nudge)
        };
        let seconds = |name: &'static str, rest: f32, depth: f32, nudge: f32| {
            number(name, rest, (0.0, depth), nudge).unit("seconds")
        };
        let hertz =
            |name: &'static str, rest: f32, depth: f32, nudge: f32| number(name, rest, (0.0, depth), nudge).unit("Hz");
        let place = |name: &'static str, rest: f32| number(name, rest, (0.0, 0.1), 0.01);
        let db = |name: &'static str, rest: f32| {
            Input::parameter(name, rest, Combines::Adds).unit("dB").range(-60.0, 24.0).depth(-6.0, 6.0).nudged_by(1.0)
        };
        let stiffness = |name: &'static str, rest: f32| {
            Input::parameter(name, rest, Combines::Adds).range(0.0, 0.1).depth(0.0, 0.001).nudged_by(0.0001)
        };
        const EXCITER: &str = "exciter";
        const PART: &str = "part";
        const DAMPERS: &str = "dampers";
        const BOARD: &str = "soundboard";
        vec![
            Input::pitch("pitch", r.pitch, 1.0),
            hertz("bass hardness", r.hardness.0, 1000.0, 100.0).used(strikes).in_category(EXCITER),
            hertz("treble hardness", r.hardness.1, 1000.0, 100.0).used(strikes).in_category(EXCITER),
            db("dynamics", r.dynamics).range(0.0, 60.0).depth(0.0, 6.0).in_category(EXCITER),
            number("stiffening", r.stiffening, (0.0, 1.0), 0.1)
                .unit("octaves")
                .range(0.0, 4.0)
                .used(strikes)
                .in_category(EXCITER),
            number("noise", r.noise, (0.0, 0.25), 0.05).used(!bow).in_category(EXCITER),
            number("bass give", r.give.0, (0.0, 1.0), 0.1).range(0.0, 4.0).used(felt).in_category(EXCITER),
            number("treble give", r.give.1, (0.0, 1.0), 0.1).range(0.0, 4.0).used(felt).in_category(EXCITER),
            seconds("bounce time", r.bounce_time, 0.1, 0.01).range(0.0, 1.0).used(strikes).in_category(EXCITER),
            number("bounciness", r.bounciness, (0.0, 0.1), 0.05).used(strikes).in_category(EXCITER),
            number("pressure", r.pressure, (0.0, 0.3), 0.05).range(0.0, 2.0).used(reed || jet).in_category(EXCITER),
            number("jet", r.jet, (0.0, 0.1), 0.01).range(0.05, 1.0).used(jet).in_category(EXCITER),
            number("jet offset", r.jet_offset, (0.0, 0.1), 0.01).range(0.0, 1.0).used(jet).in_category(EXCITER),
            number("jet cutoff", r.jet_cutoff, (0.0, 1.0), 0.25)
                .unit("times the note")
                .range(0.25, 64.0)
                .used(jet)
                .in_category(EXCITER),
            number("velocity", r.velocity, (0.0, 0.1), 0.05).range(0.0, 1.0).used(bow).in_category(EXCITER),
            number("force", r.force, (0.0, 0.2), 0.05).used(bow).in_category(EXCITER),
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
            seconds("bass decay", r.decay.0, 1.0, 0.1).range(0.0, 60.0).in_category(PART),
            seconds("treble decay", r.decay.1, 1.0, 0.1).range(0.0, 60.0).in_category(PART),
            seconds("bass top decay", r.top_decay.0, 0.5, 0.05).used(!bore).in_category(PART),
            seconds("treble top decay", r.top_decay.1, 0.5, 0.05).used(!bore).in_category(PART),
            seconds("bass prompt decay", r.prompt_decay.0, 1.0, 0.1)
                .range(0.0, 60.0)
                .used(strings && self.strings > 1)
                .in_category(PART),
            seconds("treble prompt decay", r.prompt_decay.1, 1.0, 0.1)
                .range(0.0, 60.0)
                .used(strings && self.strings > 1)
                .in_category(PART),
            place("bass strike point", r.strike_point.0).used(!bore).in_category(PART),
            place("treble strike point", r.strike_point.1).used(!bore).in_category(PART),
            place("bass pickup point", r.pickup_point.0).used(modes).in_category(PART),
            place("treble pickup point", r.pickup_point.1).used(modes).in_category(PART),
            hertz("bass bell", r.bell.0, 500.0, 100.0).used(bore).in_category(PART),
            hertz("treble bell", r.bell.1, 500.0, 100.0).used(bore).in_category(PART),
            db("bass level", r.level.0).in_category(PART),
            db("treble level", r.level.1).in_category(PART),
            seconds("bass damped decay", r.damped_decay.0, 0.1, 0.01).used(self.dampers_to > 0).in_category(DAMPERS),
            seconds("treble damped decay", r.damped_decay.1, 0.1, 0.01).used(self.dampers_to > 0).in_category(DAMPERS),
            number("width", r.width, (0.0, 0.5), 0.1).range(0.0, 1.0),
            seconds("spacing", r.spacing, 0.001, 0.0001).range(0.0, SPACING_MOST),
            db("knock", r.knock).used(strikes).in_category(EXCITER),
            db("damper noise", r.damper_noise).used(self.dampers_to > 0).in_category(DAMPERS),
            db("tube level", r.tube_level).used(self.tubes).in_category("tube"),
            seconds("tube decay", r.tube_decay, 0.1, 0.05).range(0.01, 10.0).used(self.tubes).in_category("tube"),
            db("after-sound", r.after_sound).used(strings && strikes).in_category(PART),
            number("bridge unevenness", r.bridge_unevenness, (0.0, 0.5), 0.05)
                .range(0.0, 0.95)
                .used(strings && self.strings > 1)
                .in_category(PART),
            place("damper point", r.damper_point)
                .range(0.0, 0.5)
                .used(strings && self.dampers_to > 0)
                .in_category(DAMPERS),
            Input::frequency("soundboard frequency", r.board_frequency).used(board).in_category(BOARD).whole(),
            seconds("soundboard decay", r.board_decay, 1.0, 0.1).used(board).in_category(BOARD).whole(),
            seconds("soundboard top decay", r.board_top_decay, 0.5, 0.05).used(board).in_category(BOARD).whole(),
            place("soundboard strike point", r.board_strike).used(plate).in_category(BOARD).whole(),
            place("soundboard pickup point", r.board_pickup).used(plate).in_category(BOARD).whole(),
            db("soundboard level", r.board_level).used(board).in_category(BOARD).whole(),
            db("soundboard strings level", r.strings_level).used(board).in_category(BOARD).whole(),
            db("sympathetic level", r.sympathetic_level).used(self.sympathetic).in_category("sympathetic").whole(),
            number("soundboard width", r.board_width, (0.0, 1.0), 0.1)
                .range(0.0, 1.0)
                .used(self.body == KitBody::Board)
                .in_category(BOARD)
                .whole(),
            hertz("soundboard coincidence", r.board_coincidence, 1000.0, 100.0)
                .range(200.0, 8000.0)
                .used(self.body == KitBody::Board)
                .in_category(BOARD)
                .whole(),
        ]
    }

    /// Audio is the part at the strings level, placed, plus the body; strings is the part alone,
    /// placed, whatever the strings level says; body is the board and the bank alone, unplaced,
    /// alike on both sides but for the board's own sides. testing/tests/kit.rs,
    /// `the_audio_output_is_the_strings_and_the_body`, `the_voice_output_summed_is_the_strings_output`,
    /// and `a_per_voice_module_after_the_voice_output_hears_its_own_note`.
    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::audio("audio").whole(),
            Output::audio("strings").whole(),
            // The note alone, for each voice, for what is to be done to each note on its own
            // before the voices are summed: one voice's share of the strings output.
            Output::audio("voice"),
            Output::audio("body").whole(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn link_channels(&self) -> usize {
        Self::LINK_CHANNELS
    }

    /// The kit with the patch's rests to even itself at, where they differ from the preset's;
    /// a kit at the preset's rests is as it is, and shares its evening with every such kit.
    fn at_rests(&self, rests: &[f32]) -> Option<Arc<dyn ModuleSpec>> {
        if !self.evens || rests.len() != self.inputs().len() {
            return None;
        }
        let preset: Vec<f32> = self.inputs().iter().map(|input| input.rest).collect();
        // The level pair is not evened (`measure`), so a kit off the preset's rests in it alone
        // is evened as the preset is.
        let mut rests = rests.to_vec();
        for port in [Self::BASS_LEVEL, Self::TREBLE_LEVEL] {
            rests[port] = preset[port];
        }
        if rests.iter().zip(&preset).all(|(a, b)| a.to_bits() == b.to_bits()) {
            return None;
        }
        Some(Arc::new(Self { evened_at: Some(rests.into_boxed_slice()), ..self.clone() }))
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let rate = config.sample_rate as f32;
        // A string's line is half as long again, for the damper's taps.
        let damped_line = Line::storage_len(KarplusStrong::longest_damped(LOWEST, rate)) * size_of::<f32>();
        let part = match self.part {
            Part::Strings => {
                // The strings, the line of their other way of moving, held in the voice, and
                // the uneven bridge's echoes.
                MOST_STRINGS * (size_of::<KarplusStrong>() + damped_line)
                    + damped_line
                    + 2 * Bridge::storage_len(rate) * size_of::<f32>()
                    + 2 * Place::storage_len(LOWEST, rate) * size_of::<f32>()
            }
            Part::Bore => Line::storage_len(Bore::longest(LOWEST, rate)) * size_of::<f32>(),
            _ => {
                let lanes = self.part_modes.div_ceil(LANES);
                lanes * (size_of::<Lane>() + size_of::<Tuned>() + 3 * size_of::<[f32; LANES]>())
            }
        };
        let exciter = if self.exciter == Exciter::Jet {
            Line::storage_len(Bore::longest(LOWEST, rate)) * size_of::<f32>()
        } else {
            0
        };
        let spaced = Line::storage_len(spacing_longest(rate)) * size_of::<f32>();
        Each::<KitVoice>::memory(voices) + voices * (part + exciter + spaced)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let evening = self.evens.then(|| self.evening());
        let mut voice = 0;
        Each::build(numbering.count, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            let part = match (&self.part_shapes, self.part) {
                (_, Part::Bore) => KitPart::Bore(BorePart {
                    bore: {
                        let mut bore = Bore::new(LOWEST, rate, self.mouth);
                        bore.fade_leaps_over((LEAP_FADE * rate).round() as u32);
                        bore
                    },
                    quiet_for: u32::MAX,
                    rings_within: (2.0 * rate / LOWEST).ceil() as u32,
                }),
                (None, _) => KitPart::Strings(StringsPart {
                    strings: (0..MOST_STRINGS)
                        .map(|_| KarplusStrong::with_line(LOWEST, rate, KarplusStrong::longest_damped(LOWEST, rate)))
                        .collect::<Vec<_>>()
                        .into_boxed_slice(),
                    copies: 1,
                    struck: Place::new(LOWEST, rate),
                    felt_place: Place::new(LOWEST, rate),
                    ratios: [1.0; MOST_STRINGS],
                    detune_was: u32::MAX,
                    bridge: 0.0,
                    bridge_heard: [u32::MAX; 4],
                    yielding: Bridge::new(rate),
                    stretch: 1.0,
                    damper: None,
                    other: KarplusStrong::with_line(LOWEST, rate, KarplusStrong::longest_damped(LOWEST, rate)),
                    other_ratio: 1.0,
                    other_heard: u32::MAX,
                    across: Across::new(rate),
                    read: [0.0; MOST_STRINGS],
                    gave: 0.0,
                    quiet_for: u32::MAX,
                    rings_within: (2.0 * rate / LOWEST).ceil() as u32,
                }),
                (Some(shapes), _) => {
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
                        yields: 0.0,
                    })
                }
            };
            KitVoice {
                exciter: self.exciter,
                blow: Blow::shaped(match self.exciter {
                    Exciter::FeltHammer => BlowShape::Felt,
                    Exciter::Pluck => BlowShape::Pluck,
                    _ => BlowShape::Round,
                }),
                bounces: None,
                pending: false,
                on: 0.0,
                step: 1.0 / (TONGUE * rate).max(1.0),
                jet_line: (self.exciter == Exciter::Jet).then(|| Line::new(Bore::longest(LOWEST, rate))),
                block: (0.0, 0.0),
                // At 2 Hz: at 10, its lead at a low note's first harmonic, more than at those above
                // it, set the harmonics against the bore and flattened a pan flute's C3 by 12 cents.
                block_pole: 1.0 - std::f32::consts::TAU * 2.0 / rate,
                jet_filtered: 0.0,
                jet_tuning: JetTuning { stretch: 1.0, pole: 0.0, lag: 0.0, lead: 0.0 },
                jet_heard: [u32::MAX; 5],
                jet_due: 0,
                mouth: if self.part == Part::Bore { self.mouth } else { Mouth::Open },
                random: seed(number),
                evening: evening.clone(),
                part,
                last_felt: 0.0,
                damped: false,
                thump: Thump::default(),
                was_down: false,
                tube: self.tubes.then(Tube::default),
                released: 0,
                rings: 0.0,
                settings: VoiceSettings {
                    strings: self.strings,
                    two_from: self.two_from,
                    three_from: self.three_from,
                    dampers_to: self.dampers_to,
                },
                spaced: Line::new(spacing_longest(rate)),
                rate,
            }
        })
    }

    fn whole_memory(&self, _: &EngineConfig) -> usize {
        let lanes = self.modes.div_ceil(LANES);
        let bank = if self.sympathetic {
            let lanes = Self::KEYS * self.sympathetic_modes.div_ceil(LANES);
            size_of::<Bank>() + lanes * (size_of::<Lane>() + size_of::<Tuned>() + size_of::<[f32; LANES]>())
        } else {
            0
        };
        size_of::<KitWhole>()
            + lanes
                * (size_of::<Lane>() + size_of::<Tuned>() + 2 * size_of::<[f32; LANES]>() + 2 * size_of::<ModeHeard>())
            + bank
    }

    fn build_whole(&self, config: &EngineConfig) -> Box<dyn Module> {
        let lanes = self.modes.div_ceil(LANES);
        let bank = self.sympathetic.then(|| {
            let per_key = self.sympathetic_modes.div_ceil(LANES);
            let mut bank = Bank {
                shapes: Arc::clone(&self.sympathetic_shapes),
                modes: self.sympathetic_modes,
                per_key,
                state: vec![Lane::default(); Self::KEYS * per_key].into_boxed_slice(),
                tuned: vec![Tuned::default(); Self::KEYS * per_key].into_boxed_slice(),
                heard: vec![[0.0; LANES]; Self::KEYS * per_key].into_boxed_slice(),
                undamped: [false; Self::KEYS],
                played: [false; Self::KEYS],
                dampers_to: self.dampers_to,
                rests: self.rests,
                rate: config.sample_rate,
                still: true,
                due: RETUNED_EVERY,
                stale: false,
            };
            for key in 0..Self::KEYS {
                let free = BASS_KEY as usize + key > usize::from(self.dampers_to);
                bank.undamped[key] = free;
                bank.tune(key, free, false);
            }
            bank
        });
        Box::new(KitWhole {
            shapes: Arc::clone(&self.shapes),
            modes: self.modes,
            body: self.body,
            rate: config.sample_rate,
            state: vec![Lane::default(); lanes].into_boxed_slice(),
            tuned: vec![Tuned::default(); lanes].into_boxed_slice(),
            heard: vec![[0.0; LANES]; lanes].into_boxed_slice(),
            left: vec![ModeHeard::default(); lanes].into_boxed_slice(),
            right: vec![ModeHeard::default(); lanes].into_boxed_slice(),
            drive: vec![[0.0; LANES]; lanes].into_boxed_slice(),
            last: [u32::MAX; 8],
            due: 0,
            still: true,
            gain: 0.0,
            dry: 1.0,
            bank,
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
}

/// What a thump is made of: a low tone and a breath of low-passed noise, each dying away. The
/// tone's pitch at the bass and the treble end of the keyboard, in hertz, the seconds each takes
/// to fall 60 dB, the noise's low pass, in hertz, and the noise's share.
#[derive(Clone, Copy)]
struct ThumpKind {
    hertz: (f32, f32),
    tone: f32,
    noise: f32,
    low_pass: f32,
    share: f32,
}

/// A hammer's knock: the key reaching its bed and the hammer its string, heard through the case.
const KNOCK: ThumpKind = ThumpKind { hertz: (80.0, 160.0), tone: 0.06, noise: 0.02, low_pass: 1500.0, share: 0.5 };
/// A damper's fall: the felt coming back onto the strings as the key is let go.
const DAMPER_FALL: ThumpKind = ThumpKind { hertz: (50.0, 100.0), tone: 0.08, noise: 0.03, low_pass: 800.0, share: 0.7 };
/// A thump's peak at 0 dB: about a note's own.
const THUMP_AT_0_DB: f32 = 0.2;

/// A thump as it sounds: a knock or a damper's fall. It comes after the level and the evening,
/// so it is the same on every key, and goes to the soundboard with the note.
#[derive(Clone, Copy, Default)]
struct Thump {
    level: f32,
    phase: f32,
    step: f32,
    tone: f32,
    tone_keeps: f32,
    noise: f32,
    noise_keeps: f32,
    pole: f32,
    filtered: f32,
    share: f32,
}

impl Thump {
    /// Begins one of `kind`, `level` loud, for a key `along` the keyboard from 0 to 1.
    fn begin(&mut self, level: f32, kind: ThumpKind, along: f32, rate: f32) {
        let hertz = between(kind.hertz.0, kind.hertz.1, along);
        let keeps = |seconds: f32| 0.001f32.powf(1.0 / (seconds * rate).max(1.0));
        *self = Self {
            level: level * THUMP_AT_0_DB,
            phase: 0.0,
            step: hertz / rate,
            tone: 1.0,
            tone_keeps: keeps(kind.tone),
            noise: 1.0,
            noise_keeps: keeps(kind.noise),
            pole: (-std::f32::consts::TAU * kind.low_pass / rate).exp(),
            filtered: 0.0,
            share: kind.share,
        };
    }

    fn sounding(&self) -> bool {
        self.tone > 1e-4 && self.level > 0.0
    }

    /// Its next sample, with a draw from -1 to 1 for its noise.
    fn next(&mut self, draw: f32) -> f32 {
        let tone = (std::f32::consts::TAU * self.phase).sin() * self.tone;
        self.phase = (self.phase + self.step).fract();
        self.tone *= self.tone_keeps;
        self.filtered = (1.0 - self.pole) * draw + self.pole * self.filtered;
        let noise = self.filtered * self.noise;
        self.noise *= self.noise_keeps;
        self.level * (tone + self.share * noise)
    }
}

/// A tube under a bar, as a marimba's: one mode at the note's own pitch, rung by the part, as
/// loud at its pitch as what rings it once it has rung up, and ringing on for its decay. A real
/// tube is a quarter of the note's wave long and closed at the bottom, and also answers at three
/// and five times the note, where a bar tuned as a marimba's has nothing, so one mode is the
/// tube. It is each note's, so it is in the voice half.
#[derive(Clone, Copy, Default)]
struct Tube {
    state: [Lane; 1],
    tuned: [Tuned; 1],
    heard: [u32; 2],
}

impl Tube {
    fn next(&mut self, x: f32, hertz: f32, decay: f32, rate: f32) -> f32 {
        let now = [hertz.to_bits(), decay.to_bits()];
        if now != self.heard {
            self.heard = now;
            let decay = if decay.is_finite() { decay.clamp(0.01, 10.0) } else { 0.25 };
            let falls = 1.0 / f64::from(decay * rate);
            let cycles = if hertz.is_finite() { f64::from(hertz / rate) } else { 0.0 };
            // Driven by what it loses each sample, so that at its pitch it comes to what rings it.
            let drive = (1.0 - 0.001f64.powf(falls)) as f32;
            self.tuned[0].set(&[cycles, 1.0, 1.0, 1.0], &[falls, 0.0, 0.0, 0.0], &[drive, 0.0, 0.0, 0.0]);
        }
        let mut out = [0.0f32; 1];
        modal::run(&mut self.state, &self.tuned, &[[1.0, 0.0, 0.0, 0.0]], &[x], &mut out);
        out[0]
    }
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
    pressure: f32,
    jet: f32,
    jet_offset: f32,
    jet_cutoff: f32,
    velocity: f32,
    force: f32,
    detune: f32,
    stiffness: f32,
    decay: f32,
    top_decay: f32,
    prompt_decay: f32,
    strike_point: f32,
    pickup_point: f32,
    bell: f32,
    level: f32,
    damped_decay: f32,
    width: f32,
    spacing: f32,
    knock: f32,
    damper_noise: f32,
    tube_level: f32,
    tube_decay: f32,
    after_sound: f32,
    bridge_unevenness: f32,
    damper_point: f32,
}

/// What a part gives for one sample: what is heard of it, and what the exciter feels of it
/// where it acts, for the next sample.
struct Given {
    heard: f32,
    felt: f32,
}

/// The strings of a note: one to three Karplus-Strong lines (calmsynth_dsp::string), read in turn
/// and run together as the string module's unison is, the first string's fit adopted by the
/// others, and joined at the bridge (`bridge_takes`). The strike point's comb (`Place`) is on what
/// goes in, and a second comb at the strike point on what comes round, for what the exciter
/// feels. The damper is the loss retuned to the damped decay (`KitVoice::damping`).
struct StringsPart {
    strings: Box<[KarplusStrong]>,
    /// How many of them sound for this note, from its key.
    copies: usize,
    struck: Place,
    felt_place: Place,
    ratios: [f32; MOST_STRINGS],
    detune_was: u32,
    /// How much of what the strings do together the bridge takes each trip, and the pitch, the
    /// decay, and the prompt decay it was found from, to the bit.
    bridge: f32,
    bridge_heard: [u32; 4],
    /// The bridge yielding unevenly over frequency, where the bridge unevenness is above 0, and
    /// what the strings are tuned by for it (`Bridge::stretch`), 1 where it is even.
    yielding: Bridge,
    stretch: f32,
    /// The damper, as `read_tuned` has it, while it presses at a point (`KitVoice::damper`).
    damper: Option<(f32, f32)>,
    /// The strings' other way of moving (`StringsPart::other_way`), its pitch over the note's,
    /// and the key that was found for, to the bit.
    other: KarplusStrong,
    other_ratio: f32,
    other_heard: u32,
    /// How the bridge yields across, shaping what that way is given (`StringsPart::other_way`).
    across: Across,
    /// Between [`StringsPart::feel`] and [`StringsPart::finish`]: what the strings read, and
    /// what was put in a trip to the near end ago.
    read: [f32; MOST_STRINGS],
    gave: f32,
    /// Samples since the strings were last loud enough to hear, and within how many they are
    /// taken to ring still.
    quiet_for: u32,
    rings_within: u32,
}

/// How a piano's bridge yields across its soundboard, as the strings' other way of moving is
/// given its blow (`StringsPart::other_way`): two echoes, as the bridge's yielding toward the
/// board has (calmsynth_dsp::string::Bridge), placed by the key with a turn of their own, so
/// that the after-sound's partials are each louder or quieter than the prompt sound's,
/// differently on every key, where the blow given as it is would ring every partial in the
/// prompt sound's proportions. With s the bridge unevenness and d1, d2 from half a millisecond
/// to [`BRIDGE_LONGEST`]:
///
/// ```text
/// given(n) = (x(n) + s x(n - d1) - s x(n - d2)) / sqrt(1 + 2 s^2)
/// ```
///
/// as loud on average as x, a partial anywhere from nothing, at s of 0.5 and above, to 1 + 2s
/// times as loud. Half as deep, at 0.8 a C4's partials, a second and a half on, were 3.9 dB
/// apart as a rule where Pianoteq's are 11.5. Outside the loop, so it cannot make anything
/// grow. At 0 it gives x as it is.
struct Across {
    echoes: [(usize, f32); 2],
    history: Box<[f32]>,
    at: usize,
    heard: [u32; 2],
    even: f32,
}

impl Across {
    fn new(rate: f32) -> Self {
        Self {
            echoes: [(1, 0.0); 2],
            history: vec![0.0; Bridge::storage_len(rate)].into(),
            at: 0,
            heard: [u32::MAX; 2],
            even: 1.0,
        }
    }

    fn clear(&mut self) {
        self.history.fill(0.0);
        self.at = 0;
    }

    fn next(&mut self, x: f32, unevenness: f32, key: f32, rate: f32) -> f32 {
        let s = if unevenness.is_finite() { unevenness.clamp(0.0, 0.95) } else { 0.0 };
        if s == 0.0 {
            return x;
        }
        let mask = self.history.len() - 1;
        let now = [s.to_bits(), key.to_bits()];
        if now != self.heard {
            self.heard = now;
            let turn = (f64::from(key) * 0.569_840_290_998_053).rem_euclid(1.0);
            let shortest = 0.0005 * f64::from(rate);
            let longest = f64::from(BRIDGE_LONGEST * rate).min(mask as f64 - 1.0);
            for (j, echo) in self.echoes.iter_mut().enumerate() {
                let along = (turn + 0.618_033_988_749_895 * (j as f64 + 1.0) * (1.0 + turn)).rem_euclid(1.0);
                let delay = (shortest + along * (longest - shortest)).round().max(1.0);
                let sign = if j == 0 { 1.0 } else { -1.0 };
                *echo = (delay as usize, sign * s);
            }
            self.even = 1.0 / (1.0 + 2.0 * s * s).sqrt();
        }
        let mut given = x;
        for &(delay, c) in &self.echoes {
            given += c * self.history[self.at.wrapping_sub(delay) & mask];
        }
        self.history[self.at & mask] = x;
        self.at = self.at.wrapping_add(1);
        given * self.even
    }
}

/// A part of modes, as the resonator has them, driven at the strike point by how far each mode
/// moves there, heard at the pickup point, and tuned to the pitch with the stiffness, decay, and
/// top decay; the exciter feels the sum of the modes by their shapes at the strike point. It is
/// retuned every [`RETUNED_EVERY`] samples from the voice's building, and put at rest where a span
/// ends on that grid, so the samples are the same however the spans are cut. The damper is the
/// whole part's: its loss retuned to the damped decay, with no damper point.
struct ModalPart {
    shapes: Arc<Modes>,
    modes: usize,
    state: Box<[Lane]>,
    tuned: Box<[Tuned]>,
    /// For each mode, how far it moves at the pickup point, how hard the blow drives it at the
    /// strike point, and how far it moves at the strike point, for the exciter.
    heard: Box<[[f32; LANES]]>,
    drive: Box<[[f32; LANES]]>,
    felt: Box<[[f32; LANES]]>,
    /// What the inputs were heard as when the modes were last tuned, to the bit.
    last: [u32; 6],
    /// Samples until the inputs are next looked at.
    due: u32,
    /// Whether every mode is at rest, exactly.
    still: bool,
    /// How much of what goes in moves the part at the strike point at once, as tuned.
    yields: f32,
}

/// A bore (`tube::Bore`): what goes in at the mouth comes back after the trip, turned over, for
/// the exciter, and what the bell's low pass lets out is heard. It is felt a sample late, and its
/// length allows for that sample, so the pitch is exact. The top decay and the strike and pickup
/// points are not used; the damper is the loss retuned to the damped decay.
struct BorePart {
    bore: Bore,
    quiet_for: u32,
    rings_within: u32,
}

enum KitPart {
    Strings(StringsPart),
    Modes(ModalPart),
    Bore(BorePart),
}

/// The voice half, one note. Each sample, with the inputs taken at the note's key:
///
/// ```text
/// (decay, top) = the damped decays with the damper down, else as heard      (damping)
/// x     = the exciter's push, from the part as felt                         (strike, act)
/// given = the part's sample with x: what is heard, and what the exciter feels next
/// out   = (given.heard + tube) * gain(evening(key) + level(key) + softer) + thump
/// link  = the note placed by the width and the spacing, and out unplaced
/// ```
///
/// `softer` is -dynamics * (1 - velocity) dB for a bow, a reed, or a jet, and 0 for a hammer or
/// a pluck, whose blow is already softer. Where every input is steady over a span, the inputs
/// are taken once for it. A voice is held while the exciter is pending, sounding, bouncing, or
/// acting, and after the key while the part rings ([`Voice::holds`]).
struct KitVoice {
    exciter: Exciter,
    /// A hammer's or a pluck's blow.
    blow: Blow,
    bounces: Option<Bounces>,
    /// Whether a note has begun and its blow is still to be struck, at the next sample.
    pending: bool,
    /// How far a bow is down or a breath is on, from 0 to 1, and how far it moves a sample.
    on: f32,
    step: f32,
    /// The jet's travel, where the exciter is a jet, and the high pass that takes the offset out
    /// of what returns to it: its last input and output, and the pole.
    jet_line: Option<Line>,
    block: (f32, f32),
    block_pole: f32,
    /// The jet's low pass's state; how the jet and the bore are tuned together, what that was
    /// heard from, to the bit, and the samples until it is next looked at.
    jet_filtered: f32,
    jet_tuning: JetTuning,
    jet_heard: [u32; 5],
    jet_due: u32,
    /// The bore's mouth, for the jet; open for any other part.
    mouth: Mouth,
    random: u64,
    /// The dB that even the kit's keys, where it evens them.
    evening: Option<Arc<Evening>>,
    part: KitPart,
    /// The part where the exciter acts, a sample ago.
    last_felt: f32,
    /// Whether this note's key has a damper.
    damped: bool,
    /// The hammer's knock or the damper's fall as it sounds, whether the key was down at the
    /// last sample, and the note's tube where the kit has tubes.
    thump: Thump,
    was_down: bool,
    tube: Option<Tube>,
    /// Samples since the key was let go, and the decay last heard, in seconds.
    released: u32,
    rings: f32,
    settings: VoiceSettings,
    /// The note as placed, kept for the far side to be read late by the spacing.
    spaced: Line,
    rate: f32,
}

/// The most samples the spacing keeps a far side late by, at `rate`.
fn spacing_longest(rate: f32) -> usize {
    (SPACING_MOST * rate).ceil() as usize + 1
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
            pressure: mono(InstrumentKit::PRESSURE),
            jet: mono(InstrumentKit::JET),
            jet_offset: mono(InstrumentKit::JET_OFFSET),
            jet_cutoff: mono(InstrumentKit::JET_CUTOFF),
            velocity: mono(InstrumentKit::VELOCITY),
            force: mono(InstrumentKit::FORCE),
            detune: mono(InstrumentKit::DETUNE),
            stiffness: pair(InstrumentKit::BASS_STIFFNESS, InstrumentKit::TREBLE_STIFFNESS),
            decay: pair(InstrumentKit::BASS_DECAY, InstrumentKit::TREBLE_DECAY),
            top_decay: pair(InstrumentKit::BASS_TOP_DECAY, InstrumentKit::TREBLE_TOP_DECAY),
            prompt_decay: pair(InstrumentKit::BASS_PROMPT_DECAY, InstrumentKit::TREBLE_PROMPT_DECAY),
            strike_point: pair(InstrumentKit::BASS_STRIKE_POINT, InstrumentKit::TREBLE_STRIKE_POINT),
            pickup_point: pair(InstrumentKit::BASS_PICKUP_POINT, InstrumentKit::TREBLE_PICKUP_POINT),
            bell: pair(InstrumentKit::BASS_BELL, InstrumentKit::TREBLE_BELL),
            level: mono(InstrumentKit::BASS_LEVEL)
                + (mono(InstrumentKit::TREBLE_LEVEL) - mono(InstrumentKit::BASS_LEVEL)) * t,
            damped_decay: pair(InstrumentKit::BASS_DAMPED_DECAY, InstrumentKit::TREBLE_DAMPED_DECAY),
            width: mono(InstrumentKit::WIDTH),
            spacing: mono(InstrumentKit::SPACING),
            knock: mono(InstrumentKit::KNOCK),
            damper_noise: mono(InstrumentKit::DAMPER_NOISE),
            tube_level: mono(InstrumentKit::TUBE_LEVEL),
            tube_decay: mono(InstrumentKit::TUBE_DECAY),
            after_sound: mono(InstrumentKit::AFTER_SOUND),
            bridge_unevenness: mono(InstrumentKit::BRIDGE_UNEVENNESS),
            damper_point: mono(InstrumentKit::DAMPER_POINT),
        }
    }

    /// Strikes: a blow of `share` of what the note's velocity makes, as the mallet strikes,
    /// `share` being 1 for the note's blow and the bounce's share for a bounce. A softer note is
    /// softer by the dynamics and duller by the stiffening:
    ///
    /// ```text
    /// softer   = dB(-dynamics * (1 - velocity))
    /// hardness = hardness(key) * 2^(-stiffening * (1 - velocity * share))
    /// blow: length mallet::contact(hardness), peak softer * share * mallet::height(hardness)
    /// ```
    fn strike(&mut self, heard: &Heard, velocity: f32, share: f32) {
        let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
        let velocity = if velocity.is_finite() { velocity.clamp(0.0, 1.0) } else { 0.0 };
        let softer = decibels::gain(-finite(heard.dynamics).max(0.0) * (1.0 - velocity));
        let duller = finite(heard.stiffening).max(0.0) * (1.0 - velocity * share);
        let hardness = finite(heard.hardness).max(0.0) * exp2(f64::from(-duller)) as f32;
        let length = mallet::contact(hardness, self.rate);
        let peak = softer * share * mallet::height(hardness, self.rate);
        self.blow.begin(length, peak, finite(heard.noise));
        // The knock of the hammer and the key, with the note's own blow and not its bounces.
        if share >= 1.0 && heard.knock > -60.0 {
            let key = 69.0 + 12.0 * (finite(heard.hertz).max(1.0) / 440.0).log2();
            self.thump.begin(decibels::gain(heard.knock) * softer, KNOCK, along(key), self.rate);
        }
    }

    /// Sets the bounces that follow a note's blow.
    fn let_fall(&mut self, heard: &Heard, velocity: f32) {
        let (time, keeps) = (heard.bounce_time, heard.bounciness);
        self.bounces = None;
        if !(time > 0.0 && keeps > 0.0 && time.is_finite()) {
            return;
        }
        let keeps = keeps.min(MOST_BOUNCINESS);
        let gap = f64::from(time.min(10.0)) * f64::from(velocity.clamp(0.0, 1.0)) * f64::from(self.rate);
        if gap > f64::from(self.blow.length()) {
            self.bounces = Some(Bounces { countdown: gap.round() as u32, gap, share: keeps, keeps });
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

    /// The decay and top decay as the part hears them: the damped decay with the damper down. A
    /// damper is down on a key at or below "dampers to" while the key and the sustain pedal are
    /// both up, which is when the note's gate is shut, the engine holding a release back while the
    /// pedal is down; down, the top decay is held no longer than the damped decay.
    fn damping(&self, heard: &Heard, gate: bool) -> (f32, f32) {
        if self.damped && !gate {
            let damped = match self.damper_presses(heard) {
                true => self.damper_widths(heard).0,
                false => heard.damped_decay.min(heard.decay),
            };
            (damped, heard.top_decay.min(damped))
        } else {
            (heard.decay, heard.top_decay)
        }
    }

    /// Whether the damper presses at a point on strings (`StringsPart::damper`), where the
    /// strings keep their own decay and the damper's comb damps each partial by how far it
    /// moves there (calmsynth_dsp::string, `read_tuned`): a partial with a still point under the
    /// felt rings on after the key, as Pianoteq's damper position has it.
    fn damper_presses(&self, heard: &Heard) -> bool {
        matches!(self.part, KitPart::Strings(_)) && heard.damper_point > 0.0
    }

    /// The damper as the strings read it while it is down and presses at a point: the damper
    /// point, and the damped decay its comb is given (`damper_widths`).
    fn damper(&self, heard: &Heard, gate: bool) -> Option<(f32, f32)> {
        (self.damped && !gate && self.damper_presses(heard))
            .then(|| (self.damper_widths(heard).1, heard.damper_point.min(0.5)))
    }

    /// A damper pressing at a point, as two decays: the strings' own while it is down, for what
    /// its felt takes of every partial alike, and its comb's, so that the fundamental falls in
    /// the damped decay asked for. The comb damps partial n by k sin^2(n pi p) of the loop's
    /// gain, for p the point, so a point near the end, where a damper sits, would hardly touch
    /// the fundamental, which moves little there: at 0.12, C4 rang on 25 dB under its strike
    /// half a second after the key, where Pianoteq's is 37 under; and a partial with a still
    /// point under it would not be damped at all, where a felt has a width: at 0.2, C4's fifth
    /// rang for its whole decay. A felt of width w on a string of length L damps partial n by
    /// sin^2 averaged over its width, (1 - cos(2 pi n p) sinc(n w / L)) / 2, so a partial with a
    /// still point under it is damped by (1 - sinc(w / (p L))) / 2 where the fundamental is by
    /// about sin^2(pi p): nearly nothing on a long string, and as much as any other on a short
    /// one, which the felt covers a good part of. That share, `evenly`, is the strings' loss,
    /// every partial alike, and the rest is the comb's, each partial by how far it moves there
    /// beside the fundamental, up to the whole loop. A felt 1.5 cm wide, on strings 62 cm long at
    /// C4 and shorter by the 0.9th power of the pitch (a grand's scale, its bass held at 2 m):
    /// evenly is 0.11 at C4 and the whole at C6, where a tenth throughout left C6's seventh
    /// partial ringing at 7.5 kHz 23 dB under the note after the key, Pianoteq's being 66 under.
    ///
    /// ```text
    /// evenly = clamp((1 - sinc(w / (p L))) / (2 sin^2(pi p)), 0.03, 1)
    /// k1 = 1 - g(damped) / g(decay)              what the fundamental must lose a trip
    /// g(T) = 10^(-3 / (hertz T))                 the loop's gain a trip for a T60 of T
    /// own:  g(own) = g(decay) (1 - evenly k1)
    /// comb: k = min(1, (1 - evenly) k1 / sin^2(pi p)),  g(comb) = g(own) (1 - k)
    /// ```
    fn damper_widths(&self, heard: &Heard) -> (f32, f32) {
        const FELT: f64 = 0.015;
        let point = f64::from(heard.damper_point.min(0.5));
        let hertz = if heard.hertz.is_finite() && heard.hertz > 0.0 { f64::from(heard.hertz) } else { 440.0 };
        let length = (0.62 * libm::pow(261.63 / hertz, 0.9)).min(2.0);
        let decay = if heard.decay.is_finite() { f64::from(heard.decay).clamp(0.001, 1000.0) } else { 1000.0 };
        let damped =
            if heard.damped_decay.is_finite() { f64::from(heard.damped_decay).clamp(0.001, decay) } else { decay };
        let g = |t: f64| libm::pow(10.0, -3.0 / (hertz * t));
        let t = |gain: f64| if gain > 0.0 { (-3.0 / (hertz * libm::log10(gain))).clamp(0.001, decay) } else { 0.001 };
        let k1 = 1.0 - g(damped) / g(decay);
        let moves = libm::pow(libm::sin(std::f64::consts::PI * point), 2.0).max(1e-6);
        let across = std::f64::consts::PI * FELT / (point.max(1e-3) * length);
        let sinc = if across > 1e-9 { libm::sin(across) / across } else { 1.0 };
        let evenly = ((1.0 - sinc) / (2.0 * moves)).clamp(0.03, 1.0);
        let own = g(decay) * (1.0 - evenly * k1);
        let k = ((1.0 - evenly) * k1 / moves).min(1.0);
        (t(own) as f32, t(own * (1.0 - k)) as f32)
    }

    /// What a hammer or a pluck gives at this sample: its blow, struck at the note and at its
    /// bounces, feeling the part where the felt does. Here it is a felt hammer on a bore, which
    /// it feels a sample late (`Blow::next_felt`); on strings and modes the felt hammer feels the
    /// part at this sample, in `process`.
    fn blow(&mut self, heard: &Heard, note: &Note) -> f32 {
        let noise = self.blow_due(heard, note);
        match self.exciter {
            Exciter::FeltHammer => self.blow.next_felt(noise, self.last_felt, heard.give),
            _ => self.blow.next(noise),
        }
    }

    /// Begins the blow that is due at this sample, the note's or a bounce's, and gives the
    /// sample's draw for the blow's noise.
    fn blow_due(&mut self, heard: &Heard, note: &Note) -> f32 {
        if self.pending {
            self.pending = false;
            self.strike(heard, note.velocity, 1.0);
            self.let_fall(heard, note.velocity);
        } else if let Some(mut bounces) = self.bounces {
            bounces.countdown = bounces.countdown.saturating_sub(1);
            if bounces.countdown == 0 {
                self.strike(heard, note.velocity, bounces.share);
                bounces.gap *= f64::from(bounces.keeps);
                bounces.share *= bounces.keeps;
                bounces.countdown = bounces.gap.round() as u32;
                let over = bounces.share < FAINTEST_BOUNCE || bounces.gap <= f64::from(self.blow.length());
                self.bounces = (!over).then_some(bounces);
            } else {
                self.bounces = Some(bounces);
            }
        }
        // A draw for each sample of a blow, whether or not it has noise in it.
        if self.blow.going() { draw(&mut self.random) as f32 } else { 0.0 }
    }

    /// What a bow, a reed, or a jet gives at this sample, while the key is held and for the 15
    /// ms it takes to lift or stop, from what it feels of the part: the bow's and the breath's
    /// arithmetic, one voice of it.
    fn act(&mut self, heard: &Heard, gate: bool, velocity: f32) -> f32 {
        let target = if gate { 1.0 } else { 0.0 };
        self.on += (target - self.on).clamp(-self.step, self.step);
        let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
        let returned = finite(self.last_felt).clamp(-FELT_MOST, FELT_MOST);
        match self.exciter {
            // The bow on a part of modes, which it feels as read before it acts and pushes as it
            // would a string (`BOW_ON_MODES`), or on a bore, which it feels a sample late; on
            // strings it is `StringsPart::bowed`.
            Exciter::Bow => {
                let speed = finite(heard.velocity) * self.on;
                let slope = 5.0 - 4.0 * finite(heard.force).clamp(0.0, 1.0);
                let difference = speed - returned;
                difference * friction(difference, slope) * self.on
            }
            Exciter::Reed | Exciter::Jet => {
                // One draw a sample, turbulence in the breath.
                let turbulence = draw(&mut self.random) as f32;
                // A note harder than 0.7 is blown a little harder, which brightens it; a softer
                // one is blown as it is and is only quieter, so that it still speaks.
                let harder = 1.0 + BREATH_HARDER * (finite(velocity).clamp(0.0, 1.0) - 0.7).max(0.0);
                let blown = (finite(heard.pressure) * harder * self.on).clamp(0.0, 4.0);
                let blown = blown * (1.0 + finite(heard.noise).clamp(0.0, 1.0) * turbulence);
                // The reed: McIntyre, Schumacher, and Woodhouse's, as the Synthesis ToolKit's
                // ReedTable has it (`tube::reed_reflection`).
                if self.exciter == Exciter::Reed {
                    let difference = returned - blown;
                    return blown + difference * reed_reflection(difference);
                }
                // The jet: half of what returns reflected at the mouth, and half bending the jet,
                // which after its travel, low passed, is on one side of the edge or the other by
                // where it rests and how far it is bent, as hard as it is blown. The travel is a
                // share of the period at a pressure of 0.7, shorter as the breath is harder; the
                // bore is as long as tunes the two together (tube::jet_tuning), looked at every
                // 16 samples. So the jet input sets the tone, not the tuning: at 0.5 the bore is
                // the note's own length; shorter, the bore is longer and its harmonics sit off
                // the note's, which softens them; much below 0.35 the octave takes over, as on a
                // flute. The travel still shortens with the square root of a harder breath, so
                // the pitch rises a little with pressure, exact at 0.7. The low pass's lag comes
                // off the travel.
                //
                // What returns is heard as an open mouth hears it, turned over at the bell. On a
                // bore closed at the mouth the jet is at the open end of a stopped pipe: what
                // returns is turned over here, as the closed far end gives it back, and it speaks
                // with the trip half the period, the odd harmonics alone (tube::jet_tuning). A
                // stopped pipe takes no steady flow, where in the loop the flow a jet off the edge
                // gives came back to bend it further, and the top keys cut in and out five times
                // a second; the high pass on what returns is at a quarter of the note there
                // (`tube::STOPPED_BLOCK`), and its lead is in the tuning. A part of modes gives
                // back how it moves, which at a mode is in step with what drives it; turned over,
                // a travel of half the period is in step with every mode at an odd multiple of the
                // note, as an open bore's is, and the jet speaks on the first. Modes keep their own
                // loss, which is the mouth's too, so nothing is reflected into them: the jet alone
                // drives them, as a flow of air drives a pipe; and with no trip to take it, the
                // high pass's lead goes on the travel.
                //
                //   back   = -returned where the mouth is closed or the part is modes
                //   temp   = high pass (block_pole) of -back
                //   travel = jet * period * sqrt(JET_REST / breath) - lag (+ lead on modes)
                //   gives  = blown * JET_PRESSURE * jet_switch(lowpass(jet line at travel)
                //            + offset + JET_STIR * turbulence) + temp / 2 (but on modes)
                //   the jet line takes -temp / 2
                let on_modes = matches!(self.part, KitPart::Modes(_));
                let stopped = !on_modes && self.mouth == Mouth::Closed;
                let hertz = if heard.hertz.is_finite() { heard.hertz.max(1.0) } else { 440.0 };
                let share = finite(heard.jet).clamp(0.05, 1.0);
                if self.jet_due == 0 {
                    let now = [hertz, share, heard.jet_cutoff, heard.decay, heard.bell].map(f32::to_bits);
                    if now != self.jet_heard {
                        self.jet_heard = now;
                        if stopped {
                            let corner = f64::from(STOPPED_BLOCK * hertz).min(0.45 * f64::from(self.rate));
                            self.block_pole = libm::exp(-std::f64::consts::TAU * corner / f64::from(self.rate)) as f32;
                        }
                        self.jet_tuning = jet_tuning(
                            hertz,
                            self.rate,
                            share,
                            heard.jet_cutoff,
                            heard.decay,
                            heard.bell,
                            self.block_pole,
                            self.mouth,
                        );
                    }
                    self.jet_due = RETUNED_EVERY;
                }
                self.jet_due -= 1;
                let back = if on_modes || stopped { -returned } else { returned };
                let (last_in, last_out) = self.block;
                let temp = -back - last_in + self.block_pole * last_out;
                self.block = (-back, temp);
                let breath = (finite(heard.pressure) * JET_PRESSURE).clamp(0.1, 4.0 * JET_PRESSURE);
                let mut travel = share * (self.rate / hertz) * (JET_REST / breath).sqrt() - self.jet_tuning.lag;
                if on_modes {
                    travel += self.jet_tuning.lead;
                }
                let line = self.jet_line.as_mut().expect("a jet has its line");
                let arrived = line.read((travel - 1.0).max(1.0));
                line.push(-0.5 * temp);
                let pole = self.jet_tuning.pole;
                self.jet_filtered = (1.0 - pole) * arrived + pole * self.jet_filtered;
                // A breath of turbulence on where the jet rests, so that one resting on the
                // edge itself still has something to begin from.
                let rests = finite(heard.jet_offset).clamp(0.0, 1.0) + JET_STIR * turbulence;
                let reflected = if on_modes { 0.0 } else { 0.5 * temp };
                blown * JET_PRESSURE * jet_switch(self.jet_filtered + rests) + reflected
            }
            _ => 0.0,
        }
    }
}

impl StringsPart {
    /// Finds what the bridge takes, where the pitch, the decay, the prompt decay, or the bridge
    /// unevenness has moved: the share of the fundamental (`bridge_takes`), and the uneven
    /// bridge set to take that much of the fundamental, its echoes the key's own.
    fn join(&mut self, heard: &Heard, decay: f32, rate: f32) {
        let hertz = heard.hertz;
        let now = [hertz.to_bits(), decay.to_bits(), heard.prompt_decay.to_bits(), heard.bridge_unevenness.to_bits()];
        if now == self.bridge_heard {
            return;
        }
        self.bridge_heard = now;
        self.bridge = bridge_takes(hertz, decay, heard.prompt_decay, rate);
        if heard.bridge_unevenness > 0.0 {
            let finite = if hertz.is_finite() && hertz > 0.0 { hertz } else { 440.0 };
            let key = (69.0 + 12.0 * (finite / 440.0).log2()).round();
            let turn = (f64::from(key) * 0.754_877_666_246_693).rem_euclid(1.0);
            let w1 = std::f64::consts::TAU * f64::from(finite) / f64::from(rate);
            self.yielding.set(self.bridge, w1, heard.bridge_unevenness, turn, rate);
            self.stretch = self.yielding.stretch();
        } else {
            self.stretch = 1.0;
        }
    }

    /// One sample of the strings' other way of moving. A string swings across the soundboard as
    /// well as toward it; the bridge yields far less across, so that way loses next to nothing
    /// to it and rings for the string's own decay, where the strings moving together toward the
    /// board are drawn off in the prompt decay (`bridge_takes`). A hammer strikes a little
    /// across, so some of every blow goes that way, and it is heard through the bridge's
    /// rocking: the after-sound, which carries a note on once the prompt sound has gone, and
    /// which the strings alone cannot give, what they do against one another not moving the
    /// bridge (tried: a hammer meeting the strings unevenly gave nothing over the detune's own
    /// leak). One line for a note's strings, given the blow `after_sound` dB under, its fit the
    /// first string's and its pitch a little off the note's, as the bridge's give across is not
    /// its give toward the board:
    ///
    /// ```text
    /// cents = +-(0.4 + 0.8 turn), turn and sign from the key by the golden ratio
    /// ```
    ///
    /// so that it swells against the prompt sound as that dies, slowly, and differently on each
    /// key. Its blow comes through how the bridge yields across ([`Across`]), so that where the
    /// bridge is uneven the after-sound's partials are not the prompt sound's in proportion. At
    /// -60 dB it is not run.
    fn other_way(&mut self, x: f32, heard: &Heard, decay: f32, top: f32, rate: f32) -> f32 {
        let level = heard.after_sound;
        if !(level > -60.0) {
            return 0.0;
        }
        let hertz = heard.hertz;
        let key = if hertz.is_finite() && hertz > 0.0 { (69.0 + 12.0 * (hertz / 440.0).log2()).round() } else { 69.0 };
        if (key as i32) as u32 != self.other_heard {
            self.other_heard = (key as i32) as u32;
            let turn = (f64::from(key) * 0.618_033_988_749_895).rem_euclid(1.0);
            let sign = if (turn * 7.0).fract() < 0.5 { 1.0 } else { -1.0 };
            let cents = sign * (0.4 + 0.8 * turn);
            self.other_ratio = exp2(cents / 1200.0) as f32;
        }
        let given = self.across.next(x, heard.bridge_unevenness, key, rate);
        let damper = self.damper;
        self.other.adopt_fit(&self.strings[0]);
        let out = self.other.read_tuned(hertz * self.other_ratio, decay, top, heard.stiffness, damper);
        self.other.rest(given * decibels::gain(level.min(24.0)), out)
    }

    /// The strings' pitches over the note's, from the detune: the outermost the detune either
    /// side, the rest evenly between, as the string module has them.
    fn retune(&mut self, detune: f32) {
        self.detune_was = detune.to_bits();
        let detune = if detune.is_finite() { f64::from(detune) } else { 0.0 };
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

    /// One sample: the exciter's sound in through the strike point's comb, the strings read in
    /// turn and run together, what they give, and what the strings do where the exciter acts.
    fn sample(&mut self, x: f32, heard: &Heard, decay: f32, top: f32, rate: f32) -> Given {
        if heard.detune.to_bits() != self.detune_was {
            self.retune(heard.detune);
        }
        let hertz = heard.hertz;
        let tuned = hertz * self.stretch;
        let damper = self.damper;
        let x = self.struck.next(x, heard.strike_point, hertz, rate);
        let copies = self.copies;
        let mut read = [0.0f32; MOST_STRINGS];
        let strings = &mut self.strings[..copies];
        let (first, others) = strings.split_first_mut().expect("a note has a string");
        read[0] = first.read_tuned(tuned * self.ratios[0], decay, top, heard.stiffness, damper);
        let ratios = &self.ratios[1..copies];
        for (read, (string, &ratio)) in read[1..copies].iter_mut().zip(others.iter_mut().zip(ratios)) {
            string.adopt_fit(first);
            *read = string.read_tuned(tuned * ratio, decay, top, heard.stiffness, damper);
        }
        let rung = if copies == 1 {
            first.rest(x, read[0])
        } else {
            // The bridge: what the strings of a note do together moves it, and it takes that
            // from each, so they ring together for the prompt decay and apart for the decay.
            self.join(heard, decay, rate);
            if heard.bridge_unevenness > 0.0 {
                KarplusStrong::rest_bridged(&mut self.strings[..copies], x, &mut read[..copies], &mut self.yielding);
            } else {
                KarplusStrong::rest_coupled(&mut self.strings[..copies], x, &mut read[..copies], self.bridge);
            }
            let mut sum = 0.0;
            for &heard in &read[..copies] {
                sum += heard;
            }
            sum / copies as f32
        };
        let felt = x + self.felt_place.next(rung, heard.strike_point, hertz, rate);
        Given { heard: rung + self.other_way(x, heard, decay, top, rate), felt }
    }

    /// The first half of a sample for a hammer that must feel the strings before it acts: the
    /// strings read, and how fast they move at the strike point before anything goes in, with
    /// how much of what goes in moves them there at once. At a strike point the speed is what
    /// comes round the loop, as the point's comb has it, less what was put in a trip to the near
    /// end ago, which comes back turned over; what goes in moves the point by half of itself,
    /// the other half going the other way. With no strike point it is the loop itself and the
    /// whole of what goes in.
    fn feel(&mut self, heard: &Heard, decay: f32, top: f32, rate: f32) -> (f32, f32) {
        if heard.detune.to_bits() != self.detune_was {
            self.retune(heard.detune);
        }
        let hertz = heard.hertz;
        let tuned = hertz * self.stretch;
        let damper = self.damper;
        let copies = self.copies;
        let (first, others) = self.strings[..copies].split_first_mut().expect("a note has a string");
        self.read[0] = first.read_tuned(tuned * self.ratios[0], decay, top, heard.stiffness, damper);
        let mut round = first.heard(self.read[0]);
        for (k, (string, &ratio)) in others.iter_mut().zip(&self.ratios[1..copies]).enumerate() {
            string.adopt_fit(first);
            self.read[k + 1] = string.read_tuned(tuned * ratio, decay, top, heard.stiffness, damper);
            round += string.heard(self.read[k + 1]);
        }
        let round = round / copies as f32;
        if Place::is_one(heard.strike_point) {
            self.gave = self.struck.ago(heard.strike_point, hertz, rate);
            let comes = self.felt_place.next(round, heard.strike_point, hertz, rate);
            (comes - 0.5 * self.gave, 0.5)
        } else {
            self.struck.none();
            self.felt_place.none();
            (round, 1.0)
        }
    }

    /// The second half, after [`StringsPart::feel`]: `x` goes in through the strike point and
    /// the strings run.
    fn finish(&mut self, x: f32, heard: &Heard, decay: f32, top: f32, rate: f32) -> Given {
        let x = if Place::is_one(heard.strike_point) {
            self.struck.keep(x);
            0.5 * (x - self.gave)
        } else {
            x
        };
        let copies = self.copies;
        let strings = &mut self.strings[..copies];
        let rung = if copies == 1 {
            strings[0].rest(x, self.read[0])
        } else {
            self.join(heard, decay, rate);
            let read = &mut self.read[..copies];
            if heard.bridge_unevenness > 0.0 {
                KarplusStrong::rest_bridged(&mut self.strings[..copies], x, read, &mut self.yielding);
            } else {
                KarplusStrong::rest_coupled(&mut self.strings[..copies], x, read, self.bridge);
            }
            read.iter().sum::<f32>() / copies as f32
        };
        Given { heard: rung + self.other_way(x, heard, decay, top, rate), felt: 0.0 }
    }

    /// One sample of the strings under a bow at the strike point, the bow moving at `speed`
    /// and pressing by `slope`: the string in two parts at the bow, as a bowed string is (Smith;
    /// the Synthesis ToolKit's Bowed), in the one loop the strings have. With nv what the bow
    /// gives, F the loop's loss and stiffness, P the period, and b the bow's share of the string
    /// from the bridge, what goes round is
    ///
    /// ```text
    /// L(t) = F[L(t - P)] + nv(t) - nv(t - (1 - b) P)
    /// ```
    ///
    /// and the string's speed under the bow, before the bow acts, is what comes back from the
    /// nut, F[L(t - P)] - nv(t - (1 - b) P), less what comes back from the bridge, L(t - b P),
    /// that short part taken with a loss of its own, [`BOW_BRIDGE`]. The bow gives the difference
    /// between its speed and the string's times the friction at that difference (`friction`),
    /// which sticks the string to the bow until the corner comes round and slips it: all at this
    /// sample, nothing a sample late. The bow point is held from [`BOW_NEAREST`] to 0.5, and is
    /// [`BOW_POINT`] where the strike point is 0. A unison's other strings are given what the
    /// first is.
    ///
    /// The bow takes about 30 periods to settle on every key from C2 to A3 whatever its speed,
    /// force, or point, each trip of the corner one chance for the bow to catch it; the bow
    /// gathering speed over 6 or 16 periods, or a shorter decay, does not shorten it, and a
    /// faster bow at a lighter force settles in 5 to 8 periods but onto two or three slips a
    /// period.
    fn bowed(&mut self, speed: f32, slope: f32, heard: &Heard, decay: f32, top: f32, rate: f32) -> Given {
        if heard.detune.to_bits() != self.detune_was {
            self.retune(heard.detune);
        }
        let hertz = heard.hertz;
        let point = if heard.strike_point > 0.0 { heard.strike_point.clamp(BOW_NEAREST, 0.5) } else { BOW_POINT };
        let copies = self.copies;
        let (first, others) = self.strings[..copies].split_first_mut().expect("a note has a string");
        let out = first.read_tuned(hertz * self.ratios[0], decay, top, heard.stiffness, None);
        let back = first.returned(out);
        let gave = self.struck.ago(1.0 - point, hertz, rate);
        let string = back - gave - BOW_BRIDGE * first.tap(point * first.trip());
        let difference = speed - string;
        let gives = difference * friction(difference, slope);
        self.struck.keep(gives);
        let x = gives - gave;
        let mut rung = first.keep(x, back, out);
        for (string, &ratio) in others.iter_mut().zip(&self.ratios[1..copies]) {
            string.adopt_fit(first);
            let out = string.read_tuned(hertz * ratio, decay, top, heard.stiffness, None);
            rung += string.rest(x, out);
        }
        Given { heard: rung / copies as f32, felt: string }
    }

    fn clear(&mut self) {
        for string in self.strings.iter_mut() {
            string.clear();
        }
        self.other.clear();
        self.across.clear();
        self.yielding.clear();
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
        self.yields = modal::yields(&self.tuned, &self.felt);
    }

    /// One sample: the modes driven by the exciter and heard at the pickup point, and how far
    /// the part moves at the strike point, for the exciter.
    fn sample(&mut self, x: f32) -> Given {
        if x == 0.0 && self.still {
            return Given { heard: 0.0, felt: 0.0 };
        }
        self.still = false;
        let mut out = [0.0f32; 1];
        if x == 0.0 {
            modal::ring(&mut self.state, &self.tuned, &self.heard, &mut out);
        } else {
            modal::run(&mut self.state, &self.tuned, &self.heard, &[x], &mut out);
        }
        Given { heard: out[0], felt: modal::read(&self.state, &self.felt) }
    }

    /// How the part moves at the strike point at this sample before anything goes in, and how
    /// much of what goes in moves it there at once: for an exciter that feels the part.
    fn feel(&self) -> (f32, f32) {
        let moves = if self.still { 0.0 } else { modal::ahead(&self.state, &self.tuned, &self.felt) };
        (moves, self.yields)
    }

    fn rest(&mut self) {
        self.state.fill(Lane::default());
        self.still = true;
    }
}

impl BorePart {
    /// One sample: the exciter's wave in at the mouth, what comes back there for the exciter,
    /// and what the bell lets out.
    fn sample(&mut self, x: f32, hertz: f32, heard: &Heard, decay: f32) -> Given {
        let (back, sound) = self.bore.next(x, hertz, decay, heard.bell);
        Given { heard: sound, felt: back }
    }
}

impl Voice for KitVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let span = inputs.span();
        let key = f32::from(note.key);
        // Where every input stands for the span, which a parameter nobody is moving does, the
        // pairs are taken once; else at every sample.
        let standing =
            (0..InstrumentKit::VOICE_INPUTS).all(|port| port == InstrumentKit::PITCH || inputs.steady(port).is_some());
        let mut heard = Self::hear(&inputs, 0, key);
        let pitch = inputs.stereo(InstrumentKit::PITCH)[0];
        self.released = if note.gate { 0 } else { self.released.saturating_add(span as u32) };
        let evened_by = self.evening.as_deref().map_or(0.0, |evening| evened(evening, key));
        // A hammer's or a pluck's blow is softer for a softer note; a breath or a bow, which has
        // no blow, is quieter by the same dynamics here.
        let (strikes, velocity) = (self.exciter.strikes(), note.velocity);
        let softer = move |heard: &Heard| {
            if strikes || !heard.dynamics.is_finite() || !velocity.is_finite() {
                0.0
            } else {
                -heard.dynamics.max(0.0) * (1.0 - velocity.clamp(0.0, 1.0))
            }
        };
        let gain_standing = standing.then(|| decibels::gain(evened_by + heard.level + softer(&heard)));
        // The note placed left or right by its key, by the width, as the pan module places: the
        // bass end to the left and the treble to the right, the middle of the keyboard in the
        // middle; the far side comes down and the near side stays. The third channel is the
        // note before it was placed, for the board and the sympathetic strings.
        let placed = |width: f32| {
            let pan = ((along(key) - 0.5) * 2.0 * width.clamp(0.0, 1.0)).clamp(-1.0, 1.0);
            (1.0 - pan.max(0.0), 1.0 + pan.min(0.0))
        };
        let mut sides = placed(heard.width);
        // The spacing: a pair of microphones over the bridge hears a note's far side late, by
        // how far the key is from the middle, up to the spacing at either end. The bass is late
        // on the right and the treble on the left; a key in the middle is not late at all.
        let rate = self.rate;
        let late_by = |spacing: f32| {
            let spacing = if spacing.is_finite() { spacing.clamp(0.0, SPACING_MOST) } else { 0.0 };
            spacing * rate * ((along(key) - 0.5) * 2.0).abs()
        };
        let far_is_right = along(key) < 0.5;
        let mut late = late_by(heard.spacing);
        let (voice, link) = (InstrumentKit::VOICE_IN_VOICE_BODY, InstrumentKit::LINK_OUT);
        let [voice_left, voice_right, link_left, link_right, link_mono] =
            outputs.channels([(voice, 0), (voice, 1), (link, 0), (link, 1), (link, 2)]);
        for at in 0..span {
            if standing {
                heard.hertz = pitch[at];
            } else {
                heard = Self::hear(&inputs, at, key);
            }
            if self.pending {
                self.for_key(note.key);
                if let KitPart::Modes(part) = &mut self.part {
                    part.due = 0;
                }
                self.spaced.clear();
            }
            // A felt hammer on strings feels them at this sample: its blow is found once the
            // strings are read, below, and here only whether one begins, and its draw. The hammer
            // and the part are two bodies with the felt between (`Blow::next_against`): the part
            // is read first, so the hammer knows how fast it moves under it and how much of the
            // hammer's force moves it at once (`StringsPart::feel`), and the force is always
            // taken back from the hammer, which can only lose what the part takes.
            let felt_on_strings = self.exciter == Exciter::FeltHammer && matches!(self.part, KitPart::Strings(_));
            let (decay, top) = self.damping(&heard, note.gate);
            let damper = self.damper(&heard, note.gate);
            if let KitPart::Strings(strings) = &mut self.part {
                strings.damper = damper;
            }
            // A part of modes is felt at this sample too: tuned where it is due, and how it
            // moves where the exciter acts, before the exciter acts, is what a reed or a bow
            // hears and a felt hammer meets.
            let mut on_modes = None;
            if let KitPart::Modes(part) = &mut self.part {
                if part.due == 0 {
                    part.tune(&heard, decay, top, self.rate);
                    part.due = RETUNED_EVERY;
                }
                part.due -= 1;
                // A round hammer and a pluck feel nothing, and are spared the reading.
                if !matches!(self.exciter, Exciter::RoundHammer | Exciter::Pluck) {
                    let (moves, yields) = part.feel();
                    self.last_felt = moves;
                    on_modes = Some((moves, yields));
                }
            }
            let x = if felt_on_strings {
                self.blow_due(&heard, note)
            } else if let (Exciter::FeltHammer, Some((moves, yields))) = (self.exciter, on_modes) {
                let draw = self.blow_due(&heard, note);
                self.blow.next_against(draw, moves, yields, heard.give)
            } else if self.exciter.strikes() {
                self.blow(&heard, note)
            } else {
                self.pending = false;
                self.act(&heard, note.gate, note.velocity)
            };
            self.rings = if heard.decay.is_finite() { heard.decay.clamp(0.001, 1000.0) } else { 1000.0 };
            // A jet's bore is as long as tunes the jet and the bore together.
            let bore_hertz =
                if self.exciter == Exciter::Jet { heard.hertz / self.jet_tuning.stretch } else { heard.hertz };
            let given = match &mut self.part {
                KitPart::Strings(strings) if felt_on_strings => {
                    let (speed, yields) = strings.feel(&heard, decay, top, self.rate);
                    let blow = self.blow.next_against(x, speed, yields, heard.give);
                    strings.finish(blow, &heard, decay, top, self.rate)
                }
                KitPart::Strings(strings) if self.exciter == Exciter::Bow => {
                    let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
                    let speed = finite(heard.velocity) * self.on;
                    let slope = 5.0 - 4.0 * finite(heard.force).clamp(0.0, 1.0);
                    strings.bowed(speed, slope, &heard, decay, top, self.rate)
                }
                KitPart::Strings(strings) => strings.sample(x, &heard, decay, top, self.rate),
                // A bow meets a part of modes as it meets a string (`BOW_ON_MODES`).
                KitPart::Modes(part) if self.exciter == Exciter::Bow => {
                    let hertz = if heard.hertz.is_finite() { heard.hertz.clamp(1.0, self.rate) } else { 440.0 };
                    part.sample(x * BOW_ON_MODES * hertz)
                }
                KitPart::Modes(part) => part.sample(x),
                KitPart::Bore(bore) => bore.sample(x, bore_hertz, &heard, decay),
            };
            self.last_felt = given.felt;
            // The damper falling back on the strings as the key comes up.
            if self.was_down && !note.gate && self.damped && heard.damper_noise > -60.0 {
                self.thump.begin(decibels::gain(heard.damper_noise), DAMPER_FALL, along(key), self.rate);
            }
            self.was_down = note.gate;
            // The note's tube, tuned to the note, rung by the part and heard beside it.
            let mut sounded = given.heard;
            if let Some(tube) = &mut self.tube {
                sounded +=
                    tube.next(given.heard, heard.hertz, heard.tube_decay, self.rate) * decibels::gain(heard.tube_level);
            }
            let gain = gain_standing.unwrap_or_else(|| decibels::gain(evened_by + heard.level + softer(&heard)));
            if !standing {
                sides = placed(heard.width);
                late = late_by(heard.spacing);
            }
            let thump = if self.thump.sounding() { self.thump.next(draw(&mut self.random) as f32) } else { 0.0 };
            let out = sounded * gain + thump;
            self.spaced.push(out);
            // The far side late by `late` samples: within a sample, a straight line between this
            // sample and the last; beyond, the line's cubic. At no spacing it is the note itself.
            let far = if late <= 0.0 {
                out
            } else if late < 1.0 {
                out + (self.spaced.at(1) - out) * late
            } else {
                self.spaced.read(late)
            };
            let (left, right) = if far_is_right { (out, far) } else { (far, out) };
            link_left[at] = left * sides.0;
            link_right[at] = right * sides.1;
            link_mono[at] = out;
            voice_left[at] = link_left[at];
            voice_right[at] = link_right[at];
        }
        let quiet_after = |quiet: &mut u32| {
            *quiet = match link_mono.iter().rposition(|out| out.abs() >= HELD_ABOVE) {
                Some(last) => (span - 1 - last) as u32,
                None => quiet.saturating_add(span as u32),
            };
        };
        match &mut self.part {
            KitPart::Strings(strings) => quiet_after(&mut strings.quiet_for),
            KitPart::Bore(bore) => quiet_after(&mut bore.quiet_for),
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

    /// While the exciter is still to strike, in touch, lifting, or stopping, and while the part
    /// rings on after the key: until it is 90 dB under full scale, and for no longer than one
    /// and a half of its decay.
    fn holds(&self) -> bool {
        if self.pending || self.blow.going() || self.bounces.is_some() || self.on > 0.0 {
            return true;
        }
        let longest = 1.5 * f64::from(self.rings) * f64::from(self.rate);
        if f64::from(self.released) >= longest {
            return false;
        }
        match &self.part {
            KitPart::Strings(strings) => strings.quiet_for < strings.rings_within,
            KitPart::Bore(bore) => bore.quiet_for < bore.rings_within,
            KitPart::Modes(part) => !part.still && modal::loudness(&part.state, &part.heard) > HELD_ABOVE_SQUARED,
        }
    }

    fn ended(&mut self) {
        match &mut self.part {
            KitPart::Strings(strings) => strings.clear(),
            KitPart::Modes(part) => {
                part.rest();
                part.due = 0;
            }
            KitPart::Bore(bore) => {
                bore.bore.clear();
                bore.quiet_for = u32::MAX;
            }
        }
        self.last_felt = 0.0;
        self.blow.reset();
        self.bounces = None;
        self.pending = false;
        self.on = 0.0;
        if let Some(line) = &mut self.jet_line {
            line.clear();
        }
        self.block = (0.0, 0.0);
        self.thump = Thump::default();
        self.was_down = false;
        if let Some(tube) = &mut self.tube {
            *tube = Tube::default();
        }
        self.jet_filtered = 0.0;
        self.jet_due = 0;
    }
}

/// The sympathetic strings: every key's string as modes, A0 to C8, driven by the bridge, each
/// damped or free as its key and the pedal have it. A key is free while any voice holds it, while
/// the pedal is down, or above the dampers' reach; a key going free is tuned to its decay and
/// one damped to its damped decay, as the voices' own strings are, from where the kit's pairs
/// rest (told by `rest_moved` as they move). The halo under a piano's pedal. Each key's string
/// is "sympathetic modes" modes of a string (decay or damped decay, top decay, stiffness, strike
/// point from the kit's pairs), driven by the unplaced link at the key's strike point and heard
/// everywhere. The duplex scale is the bank's strings above the dampers' reach, always free; the
/// short strings beyond the bridge are not built. Every damped string is still run. With the
/// pedal down, the bank makes a phrase about 4 dB louder by RMS, and 1.4 with it up
/// (testing/tests/kit.rs, `the_sympathetic_strings_ring_under_the_pedal`).
struct Bank {
    shapes: Arc<Modes>,
    modes: usize,
    /// Lanes to a key.
    per_key: usize,
    state: Box<[Lane]>,
    tuned: Box<[Tuned]>,
    heard: Box<[[f32; LANES]]>,
    undamped: [bool; InstrumentKit::KEYS],
    /// Which keys a sounding voice holds: their strings are the voices' own, and the bank's
    /// string for such a key is not driven, though it rings on with what it has.
    played: [bool; InstrumentKit::KEYS],
    dampers_to: u8,
    rests: Rests,
    rate: f64,
    still: bool,
    /// Samples until the bank is next looked at for having come to rest, on the grid.
    due: u32,
    /// Whether a pair the strings are tuned by has been moved since they were tuned.
    stale: bool,
}

impl Bank {
    /// Tunes key `key`'s string, A0 being 0, damped or free, and driven by the bridge or, where
    /// a voice is playing the key, not: the voice's strings are that string, and a second one
    /// driven at its own pitch for as long as the note lasts builds far over the rest.
    fn tune(&mut self, key: usize, free: bool, played: bool) {
        let midi = BASS_KEY + key as f32;
        let t = along(midi);
        let r = &self.rests;
        let pair = |(bass, treble): (f32, f32)| between(bass, treble, t);
        let decay = f64::from(pair(r.decay).clamp(0.001, 1000.0));
        let damped = f64::from(pair(r.damped_decay)).clamp(0.001, decay);
        let top = f64::from(pair(r.top_decay).clamp(0.001, 1000.0));
        let stiffness = f64::from(pair(r.stiffness).clamp(0.0, 0.1));
        let strike = pair(r.strike_point);
        let lowest = 440.0 * exp2((f64::from(midi) - 69.0) / 12.0);
        let top_hertz = TOP_HERTZ.max(2.0 * lowest).min(0.45 * self.rate);
        let loss = Loss::new(if free { decay } else { damped }, top, lowest, top_hertz);
        let per_sample = (modal::DRIVE / self.rate) as f32;
        let per_rate = 1.0 / self.rate;
        for lane in 0..self.per_key {
            let mut cycles = [1.0f64; LANES];
            let mut falls = [0.0f64; LANES];
            let mut heard = [0.0f32; LANES];
            let mut drive = [0.0f32; LANES];
            for l in 0..LANES {
                let k = lane * LANES + l;
                if k >= self.modes {
                    continue;
                }
                let at_hertz = lowest * self.shapes.ratio(k, stiffness);
                cycles[l] = at_hertz * per_rate;
                falls[l] = loss.at(at_hertz) * per_rate;
                let below = modal::below_half_the_rate(cycles[l]);
                heard[l] = below;
                // Driven where the key's own string is struck, a string being heard everywhere.
                let struck = if strike > 0.0 && strike < 1.0 { self.shapes.shape(k, strike) } else { 1.0 };
                drive[l] = if played { 0.0 } else { struck * self.shapes.weight(k) * per_sample * below };
            }
            let at = key * self.per_key + lane;
            self.tuned[at].set(&cycles, &falls, &drive);
            self.heard[at] = heard;
        }
    }

    /// Which keys are free this span: those a sounding voice holds, every key while the pedal is
    /// down, and those above the dampers' reach; a key whose state has changed is tuned again.
    /// The keys and the pedal are read from the patch's notes (`Voices::patch_notes`), not from a
    /// link channel a key, which would be 88 channels of zeros written by every voice each span.
    fn follow(&mut self, voices: &Voices<'_>) {
        // A pair moved since the strings were tuned: every string is tuned again, as it is.
        if std::mem::take(&mut self.stale) {
            for key in 0..InstrumentKit::KEYS {
                self.tune(key, self.undamped[key], self.played[key]);
            }
        }
        let mut free = [false; InstrumentKit::KEYS];
        let mut pedal = false;
        for note in voices.patch_notes() {
            pedal |= note.pedal;
            if note.gate {
                let key = usize::from(note.key);
                if (BASS_KEY as usize..BASS_KEY as usize + InstrumentKit::KEYS).contains(&key) {
                    free[key - BASS_KEY as usize] = true;
                }
            }
        }
        for key in 0..InstrumentKit::KEYS {
            let now = pedal || free[key] || BASS_KEY as usize + key > usize::from(self.dampers_to);
            if now != self.undamped[key] || free[key] != self.played[key] {
                self.undamped[key] = now;
                self.played[key] = free[key];
                self.tune(key, now, free[key]);
            }
        }
    }

    /// Rings the bank with `input`, the bridge, adding what is heard, at `level` dB sample by
    /// sample, to `out`; in runs on the grid, where it is looked at for having come to rest, so
    /// that the samples are the same however the spans are cut.
    fn run(&mut self, input: &[f32], out: &mut [f32], level: &[f32]) {
        let gain_of =
            |level: f32| decibels::gain(if level.is_finite() { level + SYMPATHETIC_AT_0_DB } else { -1000.0 });
        let steady_gain = crate::module::steady(level).map(gain_of);
        let mut at = 0;
        while at < input.len() {
            let run = (self.due as usize).min(input.len() - at);
            let heard = &input[at..at + run];
            let silence = heard.iter().all(|&x| x == 0.0);
            if !(self.still && silence) {
                self.still = false;
                let mut rung = [0.0f32; CHUNK];
                let rung = &mut rung[..run];
                if silence {
                    modal::ring(&mut self.state, &self.tuned, &self.heard, rung);
                } else {
                    modal::run(&mut self.state, &self.tuned, &self.heard, heard, rung);
                }
                for (k, &rung) in rung.iter().enumerate() {
                    let gain = steady_gain.unwrap_or_else(|| gain_of(level[at + k]));
                    out[at + k] += rung * gain;
                }
            }
            self.due -= run as u32;
            at += run;
            if self.due == 0 {
                self.due = RETUNED_EVERY;
                if !self.still && modal::size(&self.state) < 1e-30 {
                    self.state.fill(Lane::default());
                    self.still = true;
                }
            }
        }
    }
}

/// The whole half: the bridge, the soundboard, and the sympathetic strings. The board hears the
/// note before it was placed, so the spacing is nothing through the board alone. It is retuned
/// every [`RETUNED_EVERY`] samples where an input has moved, on a grid counted from when the kit
/// was built, and its level and the strings level are applied run by run on the same grid, so
/// the samples are the same however the spans are cut; a board left alone comes to rest and
/// costs nothing.
struct KitWhole {
    shapes: Arc<Modes>,
    modes: usize,
    body: KitBody,
    rate: f64,
    state: Box<[Lane]>,
    tuned: Box<[Tuned]>,
    /// How much of each mode is heard: by the plate, at its pickup point, alike on both sides;
    /// by the board, on the left and on the right, each at a phase of its own.
    heard: Box<[[f32; LANES]]>,
    left: Box<[ModeHeard]>,
    right: Box<[ModeHeard]>,
    drive: Box<[[f32; LANES]]>,
    /// What the board's inputs were heard as when it was last tuned, to the bit.
    last: [u32; 8],
    /// Samples until the inputs are next looked at.
    due: u32,
    /// Whether every mode is at rest, exactly.
    still: bool,
    /// The board's gain, from its level.
    gain: f32,
    /// The part's own gain beside the board's.
    dry: f32,
    /// The sympathetic strings, where the kit has them.
    bank: Option<Bank>,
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
        let strings = mono(InstrumentKit::STRINGS_LEVEL);
        let width = mono(InstrumentKit::BOARD_WIDTH);
        let coincidence = mono(InstrumentKit::BOARD_COINCIDENCE);
        // The part itself beside the board: at -60 dB and below, not heard at all.
        self.dry = if strings > -60.0 { decibels::gain(strings) } else { 0.0 };
        let now = [frequency, decay, top, strike, pickup, level, width, coincidence].map(f32::to_bits);
        if now == self.last {
            return;
        }
        if now[5] != self.last[5] {
            self.gain = decibels::gain(if level.is_finite() { level } else { -1000.0 });
        }
        // The plate hears no width or coincidence and the board no places.
        let shaped_by = |now: &[u32; 8]| match self.body {
            KitBody::Board => [now[0], now[1], now[2], now[6], now[7], 0, 0, 0],
            _ => [now[0], now[1], now[2], now[3], now[4], 0, 0, 0],
        };
        if shaped_by(&now) == shaped_by(&self.last) {
            self.last = now;
            return;
        }
        self.last = now;
        if self.body == KitBody::Board {
            self.tune_board(frequency, decay, top, width, coincidence);
            return;
        }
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
                // Mode k, from 0, is driven at 1 / sqrt(k + 1).
                let level = 1.0 / ((k + 1) as f32).sqrt();
                drive[l] = self.shapes.shape(k, strike) * self.shapes.weight(k) * level * per_sample;
            }
            self.drive[lane] = drive;
            self.tuned[lane].set(&cycles, &falls, &self.drive[lane]);
            self.heard[lane] = heard;
        }
    }
}

impl KitWhole {
    /// Tunes the board: a piano's board as statistics rather than as a plate, one modal bank
    /// heard on two sides (`modal::run_stereo`). A grand's board has hundreds of modes below 1
    /// kHz, about evenly spaced in hertz and overlapping into a continuum above, and radiates from
    /// a surface two metres long, so two ears or two microphones hear each mode with a magnitude
    /// and a phase of their own, alike where the wavelength spans the board and apart above. So:
    /// `modes` modes from `lowest` to [`BOARD_TOP`] (or 0.45 of the rate), the lowest one to a
    /// key and the rest spread evenly with a jitter, so no two are alike; each falling by the loss
    /// the decay and top decay set, as the plate's; each driven alike; and each heard on a side by
    /// a complex gain:
    ///
    /// ```text
    /// apart = width * clamp(log2(f / 150) / log2(10), 0, 1)    alike below 150 Hz, apart above 1.5 kHz
    /// left  = (1 - apart) shared + apart * own_left             shared: a magnitude, positive
    /// right = (1 - apart) shared + apart * own_right            own: a magnitude at a random phase
    /// each over sqrt((1 - apart)^2 + apart^2), times sqrt(48 / modes) and radiates(f)
    /// ```
    ///
    /// What a side hears of a mode is `re * gain.re + im * gain.im`, the mode and the mode a
    /// quarter of a cycle on. The sides' correlation at a frequency is (1 - apart)^2 / ((1 -
    /// apart)^2 + apart^2): 1 in the bass, 0 above 1.5 kHz at a width of 1; over a note it is
    /// what its few partials draw, so an octave of keys averages 0.48 in the second octave and
    /// 0.01 in the sixth (testing/tests/kit.rs, `the_board_hears_the_treble_apart_and_the_bass_alike`;
    /// `the_keys_are_even_through_the_board_alone`). The response is rough, 9 dB in standard
    /// deviation over 60 Hz to 2 kHz, which is what a sum of resonators at random places gives and
    /// what a measured bridge-to-sound response looks like; it is what each partial of a note
    /// draws. The draws come from one fixed seed, so a board of so many modes is the same board on
    /// every machine and in every build. Cost: a thousand modes with two outputs, about four
    /// thousand multiply-adds a sample, once for the instrument.
    fn tune_board(&mut self, lowest: f32, decay: f32, top: f32, width: f32, coincidence: f32) {
        let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
        let decay = finite(decay, 1000.0).clamp(0.001, 1000.0);
        let lowest = f64::from(finite(lowest, 50.0)).clamp(1.0, 0.45 * self.rate);
        // The radiation: a board's bridge-to-sound response is about level up to the
        // coincidence frequency, where its bending waves reach the speed of sound, and falls
        // beyond it as the modes damp: level up to it, 6 dB an octave down beyond, a plain
        // reading of the literature, about 1.5 kHz for a spruce board. A rise of 3 dB an octave
        // below it puts the bass fundamentals 20 dB under their partials.
        let coincidence = f64::from(finite(coincidence, 1500.0)).clamp(200.0, 8000.0);
        let radiates = |hertz: f64| if hertz < coincidence { 1.0 } else { coincidence / hertz };
        let highest = BOARD_TOP.min(0.45 * self.rate).max(lowest + 1.0);
        let top_hertz = TOP_HERTZ.max(2.0 * lowest).min(0.45 * self.rate);
        let loss = Loss::new(f64::from(decay), f64::from(top), lowest, top_hertz);
        let width = f64::from(finite(width, 1.0).clamp(0.0, 1.0));
        let per_sample = (modal::DRIVE / self.rate) as f32;
        let per_rate = 1.0 / self.rate;
        let modes = self.modes;
        // About as loud as a plate of 48 modes, whatever the count.
        let scale = (48.0 / modes as f64).sqrt();
        let step = (highest - lowest) / modes as f64;
        let octaves = (BOARD_APART_ABOVE / BOARD_ALIKE_BELOW).log2();
        // SplitMix64 from a fixed seed, a uniform draw from 0 to 1.
        let mut state: u64 = 0x5EED_B0A2_D000_0001;
        let mut uniform = move || {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            (z >> 11) as f64 / (1u64 << 53) as f64
        };
        // A mode's gain is a magnitude from a half to one (its power uniform over a quarter to
        // one), positive for what both sides share and at a random phase for a side's own part.
        // A normal draw would be a point on the board, whose mobility varies 10 dB and more from
        // mode to mode; what is radiated is the board as a whole, which is smoother, and a
        // normal draw puts a note's fundamental 16 dB under its second partial. What both sides
        // share is positive because with a random sign the tails of two neighbouring modes of
        // opposite sign cancel between them, a true zero, as a point on a board has between its
        // poles, and a bass fundamental falls into one 12 dB deep whatever the decay; the board
        // as a whole radiates no such zeros.
        let mut magnitude = move || (0.25 + 0.75 * uniform()).sqrt();
        let mut phased = move || {
            let (m, theta) = (magnitude(), std::f64::consts::TAU * uniform());
            (m * theta.cos(), m * theta.sin())
        };
        // The lowest modes sit one to a key, from the first key at or above the lowest up to
        // where the even spacing is finer than a semitone, each within 2 percent of its key:
        // spaced evenly, a mode every 15 Hz sits a bass note's fundamental between two modes
        // as often as not, 10 to 20 dB down, a dead note, which a maker voices out of a
        // board; the rest are spread evenly from there to the top.
        let semitone = 2f64.powf(1.0 / 12.0);
        let first_key = (lowest / 27.5).log2().mul_add(12.0, 0.0).ceil().max(0.0);
        let keyed_to = (step / (semitone - 1.0)).max(lowest);
        let keyed = ((keyed_to / 27.5).log2() * 12.0 - first_key).ceil().max(0.0) as usize;
        let keyed = keyed.min(modes.saturating_sub(1));
        let from = 27.5 * semitone.powf(first_key + keyed as f64);
        let step = (highest - from).max(1.0) / (modes - keyed) as f64;
        let lanes = modes.div_ceil(LANES);
        for lane in 0..lanes {
            let mut cycles = [1.0f64; LANES];
            let mut falls = [0.0f64; LANES];
            let mut left = ModeHeard::default();
            let mut right = ModeHeard::default();
            let mut drive = [0.0f32; LANES];
            for l in 0..LANES {
                let k = lane * LANES + l;
                if k >= modes {
                    continue;
                }
                let hertz = if k < keyed {
                    27.5 * semitone.powf(first_key + k as f64) * (1.0 + 0.02 * (uniform() - 0.5))
                } else {
                    from + ((k - keyed) as f64 + uniform()) * step
                };
                cycles[l] = hertz * per_rate;
                falls[l] = loss.at(hertz) * per_rate;
                // What both sides share is in phase; what each side has of its own is a
                // complex draw, at a phase of its own, as a second microphone's would be.
                let shared = magnitude();
                let (own_left, own_right) = (phased(), phased());
                let apart = width * ((hertz / BOARD_ALIKE_BELOW).log2() / octaves).clamp(0.0, 1.0);
                let alike = 1.0 - apart;
                // Held to one power whatever the share, so the width moves nothing but the
                // sides.
                let own = apart;
                let norm = scale * radiates(hertz) / (alike * alike + apart * apart).sqrt();
                let heard = modal::below_half_the_rate(cycles[l]);
                left.re[l] = ((alike * shared + own * own_left.0) * norm) as f32 * heard;
                left.im[l] = (own * own_left.1 * norm) as f32 * heard;
                right.re[l] = ((alike * shared + own * own_right.0) * norm) as f32 * heard;
                right.im[l] = (own * own_right.1 * norm) as f32 * heard;
                drive[l] = per_sample;
            }
            self.drive[lane] = drive;
            self.tuned[lane].set(&cycles, &falls, &self.drive[lane]);
            self.left[lane] = left;
            self.right[lane] = right;
        }
    }
}

impl Module for KitWhole {
    /// The sympathetic strings are every key's string as the kit's pairs have it, and the pairs
    /// are the voice half's inputs, which this half does not hear: where one of them rests is
    /// told here, and the strings are tuned again at the next span, so they follow a change
    /// without the patch being built again (testing/tests/kit.rs,
    /// `the_sympathetic_strings_follow_a_decay_moved_while_playing`).
    fn rest_moved(&mut self, port: usize, value: f32) {
        let Some(bank) = &mut self.bank else { return };
        let rests = &mut bank.rests;
        let pair = match port {
            InstrumentKit::BASS_DECAY => &mut rests.decay.0,
            InstrumentKit::TREBLE_DECAY => &mut rests.decay.1,
            InstrumentKit::BASS_TOP_DECAY => &mut rests.top_decay.0,
            InstrumentKit::TREBLE_TOP_DECAY => &mut rests.top_decay.1,
            InstrumentKit::BASS_DAMPED_DECAY => &mut rests.damped_decay.0,
            InstrumentKit::TREBLE_DAMPED_DECAY => &mut rests.damped_decay.1,
            InstrumentKit::BASS_STIFFNESS => &mut rests.stiffness.0,
            InstrumentKit::TREBLE_STIFFNESS => &mut rests.stiffness.1,
            InstrumentKit::BASS_STRIKE_POINT => &mut rests.strike_point.0,
            InstrumentKit::TREBLE_STRIKE_POINT => &mut rests.strike_point.1,
            _ => return,
        };
        if pair.to_bits() != value.to_bits() {
            *pair = value;
            bank.stale = true;
        }
    }

    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let link = inputs.voice(0);
        let placed = [link.channel(InstrumentKit::LINK, 0), link.channel(InstrumentKit::LINK, 1)];
        let whole = link.channel(InstrumentKit::LINK, 2);
        let mut voice = outputs.voice(0);
        let (audio, strings, body) = (InstrumentKit::AUDIO, InstrumentKit::STRINGS, InstrumentKit::BODY_IN_WHOLE_BODY);
        let [left, right, strings_left, strings_right, body_left, body_right] =
            voice.channels([(audio, 0), (audio, 1), (strings, 0), (strings, 1), (body, 0), (body, 1)]);
        strings_left.copy_from_slice(placed[0]);
        strings_right.copy_from_slice(placed[1]);
        // What the board and the sympathetic strings add: the plate and the bank alike on both
        // sides, the board on each side as it hears it.
        let mut added = [[0.0f32; CHUNK]; 2];
        let [added_left, added_right] = &mut added;
        // The part's own gain, run by run as the board's is; all of it where there is no board.
        let mut dry = [1.0f32; CHUNK];
        if self.body != KitBody::None {
            // The board hears the note before it was placed. It is tuned every RETUNED_EVERY
            // samples where an input has moved, in runs, and its level is applied run by run too,
            // so that the samples are the same however the stream is cut into spans.
            let mut board = [[0.0f32; CHUNK]; 2];
            let mut at = 0;
            while at < span {
                if self.due == 0 {
                    self.tune(&inputs, at);
                    self.due = RETUNED_EVERY;
                }
                let run = (self.due as usize).min(span - at);
                let heard = &whole[at..at + run];
                let [out_left, out_right] = &mut board;
                let (out_left, out_right) = (&mut out_left[..run], &mut out_right[..run]);
                let silence = heard.iter().all(|&x| x == 0.0);
                if self.still && silence {
                    out_left.fill(0.0);
                    out_right.fill(0.0);
                } else {
                    self.still = false;
                    match (self.body, silence) {
                        (KitBody::Board, true) => modal::ring_stereo(
                            &mut self.state,
                            &self.tuned,
                            &self.left,
                            &self.right,
                            [out_left, out_right],
                        ),
                        (KitBody::Board, false) => modal::run_stereo(
                            &mut self.state,
                            &self.tuned,
                            &self.left,
                            &self.right,
                            heard,
                            [out_left, out_right],
                        ),
                        (_, true) => {
                            modal::ring(&mut self.state, &self.tuned, &self.heard, out_left);
                            out_right.copy_from_slice(out_left);
                        }
                        (_, false) => {
                            modal::run(&mut self.state, &self.tuned, &self.heard, heard, out_left);
                            out_right.copy_from_slice(out_left);
                        }
                    }
                }
                for k in 0..run {
                    added_left[at + k] += board[0][k] * self.gain;
                    added_right[at + k] += board[1][k] * self.gain;
                    dry[at + k] = self.dry;
                }
                self.due -= run as u32;
                at += run;
                // Modes far below anything heard are put at rest, so that a board left alone
                // costs nothing: looked at on the grid, which is the same however the spans are
                // cut.
                if self.due == 0 && !self.still && modal::size(&self.state) < 1e-30 {
                    self.state.fill(Lane::default());
                    self.still = true;
                }
            }
        }
        if let Some(bank) = &mut self.bank {
            // Which keys are free is a matter of what is played, which changes only where a span
            // begins, so the bank is tuned at the span's start and run over it whole.
            bank.follow(voices);
            let level = inputs.mono(InstrumentKit::SYMPATHETIC_LEVEL - InstrumentKit::VOICE_INPUTS, 0);
            let mut rung = [0.0f32; CHUNK];
            bank.run(whole, &mut rung[..span], level);
            for at in 0..span {
                added_left[at] += rung[at];
                added_right[at] += rung[at];
            }
        }
        for at in 0..span {
            left[at] = dry[at] * placed[0][at] + added_left[at];
            right[at] = dry[at] * placed[1][at] + added_right[at];
        }
        body_left.copy_from_slice(&added_left[..span]);
        body_right.copy_from_slice(&added_right[..span]);
    }
}
