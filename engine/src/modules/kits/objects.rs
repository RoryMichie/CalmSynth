//! The object-based kit (docs/object-based-kit.md): objects in a room, struck and thrown by the
//! notes, sounding by their modes, falling, bouncing, breaking, and heard by a pair of
//! microphones. The world is calmsynth_dsp::world, its air calmsynth_dsp::air, its materials and
//! shapes calmsynth_dsp::material and calmsynth_dsp::shape; this module is the kit's inputs and
//! settings, and the notes made launches.
//!
//! It is one module for all voices, as every object meets every other: a voice is the kit's only
//! to be read, its note beginning a launch for each launcher whose keys it is between, and what it
//! launched following its pitch while it plays (a glide, a bend) and holding where it was after.
//! A note is known by its two random draws, which no two notes share, so the kit finds each new
//! note among the patch's sounding voices where a span begins, which is where notes begin. A
//! per-voice modulator reaches the kit as the newest voice's value (docs/principles.md,
//! principle 6), so what follows each note is the note's own: its pitch, its velocity, its key.
//!
//! Six objects, each off, placed in the room, one for each key, or launched only, and four
//! launchers, each off, striking an object, or throwing one. The room is six surfaces, each a
//! material or open; the microphones a spaced pair, a coincident pair, or ORTF. A new kit is a
//! bar of oak for each key, tuned, struck from above by a rubber ball, in a room of plaster with
//! a wooden floor: a marimba of straight bars, which is brighter than a real one, whose bars are
//! cut away beneath.
//!
//! Tested in dsp/src/world.rs, dsp/src/air.rs, dsp/src/shape.rs, and dsp/src/material.rs, and in
//! testing/tests/objects.rs: a note striking its key's bar at its pitch, a harder one louder, a
//! glass struck too hard breaking and repaired, a thrown ball heard to fall and bounce, and the
//! kit the same in any blocks; and as every kind is, in testing/tests/kinds.rs and allocation.rs.

use std::sync::Arc;

use calmsynth_dsp::air::{Listener, Room, Technique};
use calmsynth_dsp::decibels;
use calmsynth_dsp::limiter::Limiter;
use calmsynth_dsp::material::{Failure, Material};
use calmsynth_dsp::shape::{MOST_MODES, Shape, Shaped};
use calmsynth_dsp::world::{
    EVENT_BROKE, EVENT_HIT, EVENT_SHARDS, Grip, HEAVIEST, Hand, HappeningKind, Launch, Launched, Making, Motion,
    OBJECTS, OWN_MODES, Presence, Returns, Role, SURFACES, Smaller, Sound, Striker, Template, Tuning, World,
};

use super::presets::{PRESET_NAMES, PRESETS};
use crate::document::EditError;
use crate::module::{
    Combines, EngineConfig, Gate, Input, Inputs, MOST_RUNNING_VOICES, Module, ModuleSpec, Numbering, Output, Outputs,
    Report, VoiceInputs, Voices, Voicing, lasting,
};
use crate::settings::{FormulaAbout, Setting, SettingChange, SettingValue};

/// How many launchers the kit has.
pub const LAUNCHERS: usize = 4;

/// A formula as typed, and its table.
pub type ModeFormula = (Arc<str>, Arc<[f32]>);

/// What is heard, in full scale, of a pascal at the microphones: 94 dB SPL is -26 dB, so a
/// mallet on a bar a metre and a half off is near -20 dB.
const OUT_PER_PASCAL: f32 = 0.05;

const ROLES: &[&str] = &["off", "placed", "loose", "one for each key", "launched only", "inside an object"];
const ROLE_KINDS: [Role; 6] = [Role::Off, Role::Placed, Role::Loose, Role::Keys, Role::Launched, Role::Inside];
const RETURNS: &[&str] = &["once at rest", "at the next note", "stays"];
const RETURN_KINDS: [Returns; 3] = [Returns::AtRest, Returns::NextNote, Returns::Stays];
const MOTIONS: &[&str] = &["there and back", "on and on"];
const PRESENCES: &[&str] = &["heard", "silent", "invisible"];
const PRESENCE_KINDS: [Presence; 3] = [Presence::Heard, Presence::Silent, Presence::Invisible];
const STRIKER_SOUNDS: &[&str] = &["heard", "silent"];
const MOTION_KINDS: [Motion; 2] = [Motion::ThereAndBack, Motion::OnAndOn];
const SHAPES: &[&str] = &["ball", "shell", "tube", "bowl", "bar", "tine", "rod", "plate", "box", "formula"];
const MATERIALS: &[&str] = &[
    "steel",
    "brass",
    "aluminium",
    "glass",
    "oak",
    "bamboo",
    "plastic",
    "rubber",
    "felt",
    "brick",
    "concrete",
    "plaster",
    "carpet",
    "foam",
    "acoustic panel",
];
const SURFACE_CHOICES: &[&str] = &[
    "open",
    "steel",
    "brass",
    "aluminium",
    "glass",
    "oak",
    "bamboo",
    "plastic",
    "rubber",
    "felt",
    "brick",
    "concrete",
    "plaster",
    "carpet",
    "foam",
    "acoustic panel",
];
const TECHNIQUES: &[&str] = &["spaced", "coincident", "ORTF"];

/// What is done to what the microphones hear, as a recording engineer does (calmsynth_dsp::limiter).
const POSTPROCESSING: &[&str] =
    &["none", "peaks limited at -1 dB", "peaks limited at -1 dB, highs softened from 16 kHz"];

/// What is done to what the microphones hear: nothing, its peaks held to -1 dB of full scale by
/// a limiter that looks a millisecond ahead, or that and the highs softened above 16 kHz as a
/// microphone's are. A new kit softens and limits (Rory); one saved before there was a choice
/// does neither, as it was made to sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Postprocessing {
    None,
    Limited,
    LimitedSoftened,
}

const POSTPROCESSING_KINDS: [Postprocessing; 3] =
    [Postprocessing::None, Postprocessing::Limited, Postprocessing::LimitedSoftened];
const LAUNCHES: &[&str] = &["off", "strike", "throw"];
const WHEN_SHATTERED: &[&str] = &["lets go", "holds on"];
const OBJECT_CHOICES: &[&str] = &["object 1", "object 2", "object 3", "object 4", "object 5", "object 6"];
const STRIKERS: &[&str] = &["ball", "stick", "object 1", "object 2", "object 3", "object 4", "object 5", "object 6"];
const HANDS: &[&str] = &["lifts", "presses", "lets fall", "holds", "rolls", "rubs", "damps"];
const HAND_KINDS: [Hand; 7] =
    [Hand::Lifts, Hand::Presses, Hand::LetsFall, Hand::Holds, Hand::Rolls, Hand::Rubs, Hand::Damps];
const SOUNDS: &[&str] =
    &["its modes", "the input from where it is", "the input by its hits", "the input through its modes"];
const SOUND_KINDS: [Sound; 4] = [Sound::Modes, Sound::FromWhere, Sound::ByHits, Sound::Through];
const STARTS: &[&str] = &["at its place", "short of what it hits"];
const LOUDNESSES: &[&str] = &["as it is", "even"];
const BREAKS: &[&str] = &["as its material", "dents", "cracks", "shatters", "never"];
const FAILURES: [Option<Failure>; 5] =
    [None, Some(Failure::Dents), Some(Failure::Cracks), Some(Failure::Shatters), Some(Failure::Never)];
const SURFACE_NAMES: [&str; SURFACES] = ["floor", "ceiling", "north wall", "east wall", "south wall", "west wall"];

/// What a launcher does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchMode {
    Off,
    Strike,
    Throw,
}

/// One object's settings.
#[derive(Clone)]
pub struct ObjectSettings {
    /// What the player calls it, or nothing: the controller says the object's category by it,
    /// as a sound script's part's (Rory, 8 December 2026).
    pub name: String,
    pub role: Role,
    pub shape: Shape,
    pub material: Material,
    pub modes: usize,
    pub tuned: bool,
    /// How it fails past its strength, or nothing for as its material does.
    pub breaks: Option<Failure>,
    /// What it sounds by: its modes, or its audio input.
    pub sound: Sound,
    /// As loud whatever its size, material, and pitch: a blow of a reference speed peaks the same.
    pub even: bool,
    /// For the formula shape, where each mode is; with none typed, the whole multiples.
    pub ratios: Option<ModeFormula>,
    /// How strongly each mode sounds; with none typed, 1.
    pub levels: Option<ModeFormula>,
    /// For an object inside another, which: its placed body holds this one's bodies.
    pub within: usize,
    /// Shattered whole, whether it goes on holding what is inside it.
    pub holds_on: bool,
    /// For a loose object, where it goes once struck away.
    pub returns: Returns,
    /// Whether it is heard, and what it meets.
    pub presence: Presence,
    /// The preset it was last set to (presets.rs), 0 for none.
    pub preset: usize,
    /// The modes, made whenever a setting that says what they are is set.
    shaped: Arc<Shaped>,
}

impl ObjectSettings {
    fn new(role: Role, shape: Shape, material: Material, modes: usize, tuned: bool) -> Self {
        let modes = modes.clamp(1, MOST_MODES);
        Self {
            name: String::new(),
            role,
            shape,
            material,
            modes,
            tuned,
            breaks: None,
            sound: Sound::Modes,
            even: false,
            ratios: None,
            levels: None,
            within: 0,
            holds_on: false,
            returns: Returns::AtRest,
            presence: Presence::Heard,
            preset: 0,
            shaped: Arc::new(Shaped::new(shape, modes, None)),
        }
    }

    /// The same, its modes made again.
    fn reshaped(self) -> Self {
        let table = self.ratios.as_ref().filter(|_| self.shape == Shape::Formula).map(|(_, table)| Arc::clone(table));
        let shaped = Arc::new(Shaped::new(self.shape, self.modes, table.as_deref()));
        Self { shaped, ..self }
    }

    fn same(&self, other: &Self) -> bool {
        let text = |formula: &Option<ModeFormula>| formula.as_ref().map(|formula| formula.0.clone());
        self.role == other.role
            && self.shape == other.shape
            && self.material == other.material
            && self.modes == other.modes
            && self.tuned == other.tuned
            && self.breaks == other.breaks
            && self.sound == other.sound
            && self.even == other.even
            && text(&self.ratios) == text(&other.ratios)
            && text(&self.levels) == text(&other.levels)
    }
}

/// One launcher's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LauncherSettings {
    pub mode: LaunchMode,
    pub lowest: u8,
    pub highest: u8,
    /// The object struck or thrown.
    pub object: usize,
    pub striker: Striker,
    pub material: Material,
    pub hand: Hand,
    /// For a holding hand, how it moves what it holds.
    pub motion: Motion,
    /// Whether its own striker, a ball or a stick, gives out nothing.
    pub striker_silent: bool,
    /// For a throw, whether it begins just short of the first thing it would hit, by the
    /// distance, so that it hits it at once, rather than at its place.
    pub short_of: bool,
}

impl LauncherSettings {
    /// A launcher that launches nothing, answering every key.
    pub const OFF: Self = Self {
        mode: LaunchMode::Off,
        lowest: 0,
        highest: 127,
        object: 0,
        striker: Striker::Ball,
        material: Material::Rubber,
        hand: Hand::Lifts,
        motion: Motion::ThereAndBack,
        striker_silent: false,
        short_of: false,
    };
}

/// The object-based kit.
#[derive(Clone)]
pub struct ObjectKit {
    pub objects: [ObjectSettings; OBJECTS],
    pub launchers: [LauncherSettings; LAUNCHERS],
    pub surfaces: [Option<Material>; SURFACES],
    /// Whether each surface's lowest mode is on A 440, its pitch input moving it from there.
    pub tuned: [bool; SURFACES],
    pub microphones: Technique,
    pub postprocessing: Postprocessing,
    /// How many bodies may be in the room at once, the surfaces among them.
    pub most_objects: usize,
    /// Where each input rests, in the order of the inputs.
    rests: Vec<f32>,
    /// The inputs, made the first time they are asked for: there are some hundreds, each named
    /// by its object or launcher, and a patch loading asks for them at every rest it sets and
    /// every setting, which was most of the time a kit took to load (Rory, 11 December 2026:
    /// 52 ms of a patch's 80, in two thirds of a million allocations). A copy starts without
    /// them, a kit being changed only as a copy of itself.
    inputs: Made<Vec<Input>>,
}

/// Something worked out from a value the first time it is asked for, which a copy of the value
/// works out again: the copy is made to be changed.
#[derive(Default)]
struct Made<T>(std::sync::OnceLock<T>);

impl<T> Clone for Made<T> {
    fn clone(&self) -> Self {
        Self(std::sync::OnceLock::new())
    }
}

impl std::fmt::Debug for ObjectKit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ObjectKit")
            .field("roles", &self.objects.each_ref().map(|o| o.role))
            .field("launchers", &self.launchers)
            .field("surfaces", &self.surfaces)
            .finish_non_exhaustive()
    }
}

impl PartialEq for ObjectKit {
    fn eq(&self, other: &Self) -> bool {
        self.objects.iter().zip(&other.objects).all(|(a, b)| a.same(b))
            && self.launchers == other.launchers
            && self.surfaces == other.surfaces
            && self.tuned == other.tuned
            && self.microphones == other.microphones
            && self.postprocessing == other.postprocessing
            && self.most_objects == other.most_objects
            && self.rests.iter().map(|x| x.to_bits()).eq(other.rests.iter().map(|x| x.to_bits()))
    }
}

/// The inputs of the room, then each object's, then each launcher's.
pub mod port {
    pub const LEVEL: usize = 0;
    pub const WIDTH: usize = 1;
    pub const DEPTH: usize = 2;
    pub const HEIGHT: usize = 3;
    pub const LISTENER_X: usize = 4;
    pub const LISTENER_Y: usize = 5;
    pub const LISTENER_Z: usize = 6;
    pub const FACING: usize = 7;
    pub const SPACING: usize = 8;
    pub const REFLECTIONS: usize = 9;
    pub const REVERB: usize = 10;
    pub const GRAVITY: usize = 11;
    pub const FALLOFF: usize = 12;
    pub const DOPPLER: usize = 13;
    pub const HEAVIEST: usize = 14;
    pub const REPAIR: usize = 15;
    /// How much each note differs from the last of its key: 0 alike, 1 as a hand varies.
    pub const VARIATION: usize = 16;
    /// Each surface's pitch, decay, and level, in the order of the surfaces.
    pub const SURFACE_TUNINGS: usize = 17;
    pub const SURFACE_PITCH: usize = 0;
    pub const SURFACE_DECAY: usize = 1;
    pub const SURFACE_LEVEL: usize = 2;
    pub const SURFACE: usize = 3;
    pub const fn of_surface(face: usize, field: usize) -> usize {
        SURFACE_TUNINGS + face * SURFACE + field
    }
    pub const ROOM: usize = SURFACE_TUNINGS + super::SURFACES * SURFACE;

    /// Within an object's block.
    pub const X: usize = 0;
    pub const Y: usize = 1;
    pub const Z: usize = 2;
    pub const SIZE: usize = 3;
    pub const THICKNESS: usize = 4;
    pub const PITCH: usize = 5;
    pub const OBJECT_LEVEL: usize = 6;
    pub const DECAY: usize = 7;
    pub const TOP_DECAY: usize = 8;
    pub const KEY_SPACING: usize = 9;
    pub const STRENGTH: usize = 10;
    pub const GLIDE: usize = 11;
    pub const WOBBLE: usize = 12;
    pub const WOBBLE_RATE: usize = 13;
    pub const BEND: usize = 14;
    pub const RATTLE: usize = 15;
    pub const COUPLING: usize = 16;
    pub const SPIN: usize = 17;
    pub const KNOCK: usize = 18;
    pub const SHARDS: usize = 19;
    pub const AUDIO: usize = 20;
    pub const MODE_LEVELS: usize = 21;
    pub const MODE_PITCHES: usize = 29;
    pub const DENSITY: usize = 37;
    pub const STIFFNESS: usize = 38;
    pub const BOUNCE: usize = 39;
    pub const FRICTION: usize = 40;
    pub const WOBBLE_QUICKENING: usize = 41;
    pub const DRIVE: usize = 42;
    pub const MOUTH_ELEVATION: usize = 43;
    pub const MOUTH_DIRECTION: usize = 44;
    pub const RIM_GAP: usize = 45;
    pub const COUNT: usize = 46;
    pub const SOLIDITY: usize = 47;
    pub const ROUNDNESS: usize = 48;
    pub const GRAINS: usize = 49;
    pub const END: usize = 50;
    pub const OBJECT: usize = 51;

    /// The outputs: the sound, then each object's damage, hit, hit speed, broke, and shards.
    pub const PARTS: usize = 5;
    pub const fn output_of(k: usize, part: usize) -> usize {
        1 + k * PARTS + part
    }

    /// Then each surface's hit and hit speed.
    pub const fn surface_output_of(face: usize, part: usize) -> usize {
        1 + super::OBJECTS * PARTS + face * 2 + part
    }

    /// Within a launcher's block.
    pub const SLOWEST: usize = 0;
    pub const FASTEST: usize = 1;
    pub const DISTANCE: usize = 2;
    pub const POINT: usize = 3;
    pub const STRIKER_SIZE: usize = 4;
    pub const STRIKER_MASS: usize = 5;
    pub const FROM_X: usize = 6;
    pub const FROM_Y: usize = 7;
    pub const FROM_Z: usize = 8;
    pub const DIRECTION: usize = 9;
    pub const ELEVATION: usize = 10;
    pub const SPREAD: usize = 11;
    pub const TOPSPIN: usize = 12;
    pub const SIDESPIN: usize = 13;
    pub const LIFTING: usize = 14;
    /// A holding hand's stroke in centimetres, its rate on and on in strokes a second, and its
    /// grip's play in millimetres.
    pub const STROKE: usize = 15;
    pub const SHAKE_RATE: usize = 16;
    pub const PLAY: usize = 17;
    /// A rubbing hand's pressing force, in newtons.
    pub const PRESSURE: usize = 18;
    pub const LAUNCHER: usize = 19;

    /// Input `field` of object `k`, from 0.
    pub const fn of_object(k: usize, field: usize) -> usize {
        ROOM + k * OBJECT + field
    }

    /// Input `field` of launcher `j`, from 0.
    pub const fn of_launcher(j: usize, field: usize) -> usize {
        ROOM + super::OBJECTS * OBJECT + j * LAUNCHER + field
    }

    pub const ALL: usize = ROOM + super::OBJECTS * OBJECT + super::LAUNCHERS * LAUNCHER;
}

impl Default for ObjectKit {
    fn default() -> Self {
        Self::new()
    }
}

impl ObjectKit {
    /// A new kit: a tuned bar of oak for each key, struck from above by a rubber ball.
    pub fn new() -> Self {
        let mut objects: [ObjectSettings; OBJECTS] =
            std::array::from_fn(|_| ObjectSettings::new(Role::Off, Shape::Ball, Material::Steel, 4, false));
        objects[0] = ObjectSettings::new(Role::Keys, Shape::Bar, Material::Oak, 8, true);
        let mut launchers = [LauncherSettings::OFF; LAUNCHERS];
        launchers[0] = LauncherSettings { mode: LaunchMode::Strike, ..LauncherSettings::OFF };
        let room = Room::default();
        Self {
            objects,
            launchers,
            surfaces: room.surfaces,
            tuned: [false; SURFACES],
            microphones: Technique::Spaced,
            postprocessing: Postprocessing::LimitedSoftened,
            most_objects: 32,
            rests: Self::defaults(),
            inputs: Made::default(),
        }
    }

    /// Where every input rests in a new kit.
    fn defaults() -> Vec<f32> {
        let mut rests = vec![0.0f32; port::ALL];
        rests[port::WIDTH] = 5.0;
        rests[port::DEPTH] = 4.0;
        rests[port::HEIGHT] = 3.0;
        rests[port::LISTENER_X] = 2.5;
        rests[port::LISTENER_Y] = 1.0;
        rests[port::LISTENER_Z] = 1.2;
        rests[port::SPACING] = 0.5;
        rests[port::GRAVITY] = 9.81;
        rests[port::FALLOFF] = 100.0;
        rests[port::DOPPLER] = 1.0;
        rests[port::HEAVIEST] = HEAVIEST as f32;
        rests[port::VARIATION] = 0.25;
        for k in 0..OBJECTS {
            let at = |field| port::of_object(k, field);
            rests[at(port::X)] = 2.5;
            rests[at(port::Y)] = 2.5;
            rests[at(port::Z)] = 0.8;
            for field in [port::DENSITY, port::STIFFNESS, port::BOUNCE, port::FRICTION] {
                rests[at(field)] = 1.0;
            }
            rests[at(port::MOUTH_ELEVATION)] = 90.0;
            rests[at(port::COUNT)] = 5.0;
            rests[at(port::SOLIDITY)] = 1.0;
            rests[at(port::ROUNDNESS)] = 1.0;
            rests[at(port::SIZE)] = 40.0;
            rests[at(port::THICKNESS)] = 2.0;
            rests[at(port::KEY_SPACING)] = 3.0;
            rests[at(port::WOBBLE_RATE)] = 6.0;
            rests[at(port::SHARDS)] = 1.0;
            for m in 0..OWN_MODES {
                rests[at(port::MODE_LEVELS + m)] = 1.0;
            }
        }
        for j in 0..LAUNCHERS {
            let at = |field| port::of_launcher(j, field);
            rests[at(port::SLOWEST)] = 0.5;
            rests[at(port::FASTEST)] = 4.0;
            rests[at(port::POINT)] = 0.3;
            rests[at(port::STRIKER_SIZE)] = 3.0;
            rests[at(port::FROM_X)] = 2.5;
            rests[at(port::FROM_Y)] = 1.5;
            rests[at(port::FROM_Z)] = 1.5;
            rests[at(port::ELEVATION)] = 90.0;
            rests[at(port::LIFTING)] = 1.0;
            rests[at(port::STROKE)] = 3.0;
            rests[at(port::SHAKE_RATE)] = 8.0;
            rests[at(port::PRESSURE)] = 10.0;
        }
        rests
    }

    /// The same kit, an input resting elsewhere, for building patches in code.
    pub fn resting(mut self, port: usize, rest: f32) -> Self {
        self.inputs = Made::default();
        if let Some(r) = self.rests.get_mut(port) {
            *r = rest;
        }
        self
    }

    /// The same kit, an object's settings changed.
    pub fn with_object(
        mut self,
        k: usize,
        role: Role,
        shape: Shape,
        material: Material,
        modes: usize,
        tuned: bool,
    ) -> Self {
        self.inputs = Made::default();
        if k < OBJECTS {
            let old = self.objects[k].clone();
            self.objects[k] =
                ObjectSettings { role, shape, material, modes: modes.clamp(1, MOST_MODES), tuned, ..old }.reshaped();
        }
        self
    }

    /// The same kit, postprocessed so.
    pub fn with_postprocessing(mut self, postprocessing: Postprocessing) -> Self {
        self.inputs = Made::default();
        self.postprocessing = postprocessing;
        self
    }

    /// The same kit, a launcher's settings changed.
    pub fn with_launcher(mut self, j: usize, launcher: LauncherSettings) -> Self {
        self.inputs = Made::default();
        if j < LAUNCHERS {
            self.launchers[j] = launcher;
        }
        self
    }

    /// The inputs, made: [`ModuleSpec::own_inputs`] keeps them.
    fn make_inputs(&self) -> Vec<Input> {
        let r = &self.rests;
        let number =
            |name: &'static str, port: usize, unit: &'static str, range: (f32, f32), depth: f32, nudge: f32| {
                Input::parameter(name, r[port], Combines::Adds)
                    .unit(unit)
                    .range(range.0, range.1)
                    .depth(0.0, depth)
                    .nudged_by(nudge)
            };
        let db = |name: &'static str, port: usize| number(name, port, "dB", (-60.0, 24.0), 6.0, 1.0);
        let metres = |name: &'static str, port: usize| number(name, port, "metres", (0.0, 30.0), 0.5, 0.1);
        let mut inputs = vec![
            db("level", port::LEVEL),
            number("width", port::WIDTH, "metres", (1.0, 30.0), 1.0, 0.5).in_category("room"),
            number("depth", port::DEPTH, "metres", (1.0, 30.0), 1.0, 0.5).in_category("room"),
            number("height", port::HEIGHT, "metres", (1.0, 30.0), 1.0, 0.5).in_category("room"),
            metres("listener x", port::LISTENER_X).in_category("listener"),
            metres("listener y", port::LISTENER_Y).in_category("listener"),
            metres("listener z", port::LISTENER_Z).in_category("listener"),
            number("listener facing", port::FACING, "degrees", (-180.0, 180.0), 30.0, 15.0).in_category("listener"),
            number("microphone spacing", port::SPACING, "metres", (0.0, 3.0), 0.2, 0.05).in_category("listener"),
            db("reflections", port::REFLECTIONS).in_category("room"),
            db("reverb", port::REVERB).in_category("room"),
            number("gravity", port::GRAVITY, "metres a second squared", (-30.0, 30.0), 5.0, 1.0).in_category("room"),
            number("distance falloff", port::FALLOFF, "percent", (0.0, 100.0), 50.0, 10.0).in_category("listener"),
            number("doppler", port::DOPPLER, "times", (0.0, 10.0), 2.0, 0.5).in_category("listener"),
            number("heaviest", port::HEAVIEST, "kilograms", (0.01, 1000.0), 10.0, 1.0).in_category("room"),
            Input::gate("repair", 0.0, Combines::Adds),
            number("variation", port::VARIATION, "", (0.0, 1.0), 0.25, 0.05),
        ];
        for (face, name) in SURFACE_NAMES.iter().enumerate() {
            let at = |field: usize| port::of_surface(face, field);
            let on = self.surfaces[face].is_some();
            let named = |part: &str| lasting(&format!("{name} {part}"));
            inputs.extend(
                [
                    number(named("pitch"), at(port::SURFACE_PITCH), "semitones", (-48.0, 48.0), 12.0, 1.0).used(on),
                    number(named("decay"), at(port::SURFACE_DECAY), "seconds", (0.0, 30.0), 1.0, 0.1).used(on),
                    db(named("level"), at(port::SURFACE_LEVEL)).used(on),
                ]
                .map(|input| input.in_category("room")),
            );
        }
        for (k, object) in self.objects.iter().enumerate() {
            let category = Self::object_category(k);
            let name = |part: &str| Self::object_name(k, part);
            let at = |field: usize| port::of_object(k, field);
            let on = object.role != Role::Off;
            let in_room = matches!(object.role, Role::Placed | Role::Loose | Role::Keys);
            let keys = object.role == Role::Keys;
            let sized = !object.tuned;
            let thin = object.shape != Shape::Ball;
            let mut block = vec![
                metres(name("x"), at(port::X)).used(in_room),
                metres(name("y"), at(port::Y)).used(in_room),
                metres(name("z"), at(port::Z)).used(in_room),
                number(name("size"), at(port::SIZE), "centimetres", (0.1, 200.0), 10.0, 1.0).used(on && sized),
                number(name("thickness"), at(port::THICKNESS), "centimetres", (0.01, 20.0), 0.5, 0.1).used(on && thin),
                number(name("pitch"), at(port::PITCH), "semitones", (-48.0, 48.0), 12.0, 1.0).used(on),
                db(name("level"), at(port::OBJECT_LEVEL)).used(on),
                number(name("decay"), at(port::DECAY), "seconds", (0.0, 30.0), 1.0, 0.1).used(on),
                number(name("top decay"), at(port::TOP_DECAY), "seconds", (0.0, 30.0), 0.5, 0.05).used(on),
                number(name("spacing"), at(port::KEY_SPACING), "centimetres", (-20.0, 20.0), 1.0, 0.5).used(keys),
                number(name("strength"), at(port::STRENGTH), "metres a second", (0.0, 100.0), 5.0, 1.0).used(on),
                number(name("glide"), at(port::GLIDE), "semitones", (-24.0, 24.0), 2.0, 0.5).used(on),
                number(name("wobble"), at(port::WOBBLE), "semitones", (0.0, 24.0), 1.0, 0.25).used(on),
                number(name("wobble rate"), at(port::WOBBLE_RATE), "Hz", (0.0, 60.0), 4.0, 0.5).used(on),
                number(name("bend"), at(port::BEND), "semitones", (-24.0, 24.0), 2.0, 0.5).used(on),
                number(name("rattle"), at(port::RATTLE), "", (0.0, 1.0), 0.25, 0.05).used(on),
                number(name("coupling"), at(port::COUPLING), "Hz", (0.0, 50.0), 2.0, 0.5).used(on),
                number(name("spin"), at(port::SPIN), "seconds", (0.0, 10.0), 1.0, 0.25).used(on),
                db(name("knock"), at(port::KNOCK)).used(on),
                number(name("shards"), at(port::SHARDS), "", (1.0, 8.0), 1.0, 1.0).used(on),
                Input::audio(name("audio")).used(on && object.sound != Sound::Modes),
            ];
            for m in 0..OWN_MODES {
                let modes = on && m < object.modes;
                block.push(
                    Input::parameter(
                        name(&format!("mode {} level", m + 1)),
                        r[at(port::MODE_LEVELS + m)],
                        Combines::Multiplies,
                    )
                    .range(0.0, 4.0)
                    .depth(0.0, 1.0)
                    .nudged_by(0.1)
                    .across(lasting(&format!("mode {} level", m + 1)))
                    .used(modes),
                );
            }
            for m in 0..OWN_MODES {
                let modes = on && m < object.modes;
                block.push(
                    number(
                        name(&format!("mode {} pitch", m + 1)),
                        at(port::MODE_PITCHES + m),
                        "semitones",
                        (-24.0, 24.0),
                        1.0,
                        0.1,
                    )
                    .across(lasting(&format!("mode {} pitch", m + 1)))
                    .used(modes),
                );
            }
            for (part, field) in [
                ("density", port::DENSITY),
                ("stiffness", port::STIFFNESS),
                ("bounce", port::BOUNCE),
                ("friction", port::FRICTION),
            ] {
                block.push(
                    Input::parameter(name(part), r[at(field)], Combines::Multiplies)
                        .unit("times")
                        .range(0.01, 100.0)
                        .depth(0.0, 1.0)
                        .nudged_by(0.1)
                        .across(lasting(part))
                        .used(on),
                );
            }
            block.push(
                number(name("wobble quickening"), at(port::WOBBLE_QUICKENING), "semitones", (0.0, 24.0), 1.0, 0.1)
                    .used(on),
            );
            block.push(number(name("drive"), at(port::DRIVE), "times", (0.0, 1000.0), 1.0, 0.1).used(on));
            let bowl = on && object.shape == Shape::Bowl;
            block.push(
                number(name("mouth elevation"), at(port::MOUTH_ELEVATION), "degrees", (-90.0, 90.0), 15.0, 5.0)
                    .used(bowl),
            );
            block.push(
                number(name("mouth direction"), at(port::MOUTH_DIRECTION), "degrees", (-180.0, 360.0), 30.0, 15.0)
                    .used(bowl),
            );
            block.push(number(name("rim gap"), at(port::RIM_GAP), "millimetres", (0.0, 50.0), 5.0, 0.5).used(bowl));
            block.push(
                number(name("count"), at(port::COUNT), "", (0.0, 16.0), 4.0, 1.0).used(object.role == Role::Inside),
            );
            block.push(
                number(name("solidity"), at(port::SOLIDITY), "", (0.0, 1.0), 0.5, 0.05)
                    .used(on && object.shape == Shape::Ball),
            );
            block.push(number(name("roundness"), at(port::ROUNDNESS), "", (0.0, 1.0), 0.5, 0.05).used(on));
            block.push(
                number(name("grains"), at(port::GRAINS), "", (0.0, 5000.0), 100.0, 10.0)
                    .used(object.role == Role::Inside),
            );
            block.push(
                number(name("end"), at(port::END), "", (0.0, 0.9), 0.5, 0.05).used(on && object.shape == Shape::Tube),
            );
            inputs.extend(block.into_iter().map(|input| input.in_category(category)));
        }
        for (j, launcher) in self.launchers.iter().enumerate() {
            let category = Self::launcher_category(j);
            let name = |part: &str| Self::launcher_name(j, part);
            let at = |field: usize| port::of_launcher(j, field);
            let on = launcher.mode != LaunchMode::Off;
            let strike = launcher.mode == LaunchMode::Strike;
            let throw = launcher.mode == LaunchMode::Throw;
            // A launched-only object struck is made at the launcher's place, to be struck away.
            let placed = throw || strike && self.objects[launcher.object.min(OBJECTS - 1)].role == Role::Launched;
            let rubs = strike && matches!(launcher.hand, Hand::Rubs | Hand::Damps);
            let holds = strike && launcher.hand == Hand::Holds;
            // Only a bar, a tine, a rod, a plate, or a box has modes still in places; a ball's,
            // a shell's, a tube's, and a bowl's are met wherever they are struck.
            let placed_along = self.objects[launcher.object.min(OBJECTS - 1)].shape.has_places();
            // Only a free body slides in the hand; a placed one goes with it wherever it is held.
            let free = matches!(self.objects[launcher.object.min(OBJECTS - 1)].role, Role::Loose | Role::Launched);
            let own = strike && !holds && !rubs && !matches!(launcher.striker, Striker::Object(_));
            let strikes = strike && !holds && !rubs;
            let block = [
                number(name("slowest"), at(port::SLOWEST), "metres a second", (0.0, 50.0), 1.0, 0.25).used(on),
                number(name("fastest"), at(port::FASTEST), "metres a second", (0.0, 50.0), 2.0, 0.5).used(on),
                number(name("distance"), at(port::DISTANCE), "metres", (0.0, 10.0), 0.2, 0.05)
                    .used(strikes || throw && launcher.short_of),
                number(name("strike point"), at(port::POINT), "", (0.0, 1.0), 0.1, 0.01).used(strike && placed_along),
                number(name("striker size"), at(port::STRIKER_SIZE), "centimetres", (0.5, 100.0), 2.0, 0.5).used(own),
                number(name("striker mass"), at(port::STRIKER_MASS), "grams", (0.0, 10_000.0), 50.0, 5.0).used(strikes),
                metres(name("x"), at(port::FROM_X)).used(placed),
                metres(name("y"), at(port::FROM_Y)).used(placed),
                metres(name("z"), at(port::FROM_Z)).used(placed),
                number(name("direction"), at(port::DIRECTION), "degrees", (-180.0, 360.0), 30.0, 15.0).used(on),
                number(name("elevation"), at(port::ELEVATION), "degrees", (-90.0, 90.0), 15.0, 5.0).used(on),
                number(name("spread"), at(port::SPREAD), "degrees", (0.0, 180.0), 10.0, 5.0).used(on),
                number(name("topspin"), at(port::TOPSPIN), "turns a second", (-200.0, 200.0), 20.0, 5.0)
                    .used(on && !holds && !rubs),
                number(name("sidespin"), at(port::SIDESPIN), "turns a second", (-200.0, 200.0), 20.0, 5.0)
                    .used(on && !holds && !rubs),
                number(name("lifting"), at(port::LIFTING), "metres a second", (0.0, 20.0), 2.0, 0.25).used(strikes),
                number(name("stroke"), at(port::STROKE), "centimetres", (0.0, 100.0), 1.0, 0.5).used(holds),
                number(name("hand rate"), at(port::SHAKE_RATE), "Hz", (0.0, 64.0), 2.0, 0.5)
                    .used(holds && launcher.motion == Motion::OnAndOn || strike && launcher.hand == Hand::Rolls),
                number(name("grip play"), at(port::PLAY), "millimetres", (0.0, 100.0), 2.0, 0.5).used(holds && free),
                number(name("pressure"), at(port::PRESSURE), "newtons", (0.0, 100.0), 1.0, 0.25)
                    .used(strike && launcher.hand == Hand::Rubs),
            ];
            inputs.extend(block.into_iter().map(|input| input.in_category(category)));
        }
        debug_assert_eq!(inputs.len(), port::ALL);
        inputs
    }

    fn object_name(k: usize, part: &str) -> &'static str {
        lasting(&format!("object {} {part}", k + 1))
    }

    /// The sound, then each object's damage, hit, hit speed, broke, and shards (`port::output_of`).
    fn all_outputs() -> Vec<Output> {
        let mut outputs = vec![Output::audio("audio")];
        for k in 0..OBJECTS {
            let category = Self::object_category(k);
            let name = |part: &str| Self::object_name(k, part);
            outputs.extend(
                [
                    Output::mono(name("damage"), 0.0, 1.0),
                    Output::mono(name("hit"), 0.0, 1.0),
                    Output::mono(name("hit speed"), 0.0, 10.0),
                    Output::mono(name("broke"), 0.0, 1.0),
                    Output::mono(name("shards"), 0.0, 1.0),
                ]
                .map(|output| output.sound().in_category(category)),
            );
        }
        for name in SURFACE_NAMES {
            outputs.extend(
                [
                    Output::mono(lasting(&format!("{name} hit")), 0.0, 1.0),
                    Output::mono(lasting(&format!("{name} hit speed")), 0.0, 10.0),
                ]
                .map(|output| output.sound().in_category("room")),
            );
        }
        outputs
    }

    fn object_category(k: usize) -> &'static str {
        lasting(&format!("object {}", k + 1))
    }

    fn launcher_name(j: usize, part: &str) -> &'static str {
        lasting(&format!("launcher {} {part}", j + 1))
    }

    fn launcher_category(j: usize) -> &'static str {
        lasting(&format!("launcher {}", j + 1))
    }

    /// Which object a setting name is of, and the part of it named, as "object 2 shape" is the
    /// second's shape.
    /// The inputs a preset sets, each to what: its size, thickness, solidity, roundness, end, and
    /// density, its stiffness back to its material's, and for what fills another object, its
    /// count and grains.
    fn preset_rests(p: &super::presets::Preset) -> Vec<(usize, f32)> {
        let mut rests = vec![
            (port::SIZE, p.size),
            (port::THICKNESS, p.thickness),
            (port::SOLIDITY, p.solidity),
            (port::ROUNDNESS, p.roundness),
            (port::END, p.end),
            (port::DENSITY, p.density),
            (port::STIFFNESS, 1.0),
        ];
        if let Some((count, grains)) = p.inside {
            rests.push((port::COUNT, count));
            rests.push((port::GRAINS, grains));
        }
        rests
    }

    fn numbered<'a>(name: &'a str, what: &str, most: usize) -> Option<(usize, &'a str)> {
        let rest = name.strip_prefix(what)?.strip_prefix(' ')?;
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let k: usize = rest[..digits].parse().ok()?;
        if !(1..=most).contains(&k) {
            return None;
        }
        Some((k - 1, rest[digits..].trim_start()))
    }
}

fn material_of(name: usize) -> Material {
    Material::ALL[name.min(Material::ALL.len() - 1)]
}

fn material_index(material: Material) -> usize {
    Material::ALL.iter().position(|&m| m == material).unwrap_or(0)
}

fn role_index(role: Role) -> usize {
    ROLE_KINDS.iter().position(|&r| r == role).unwrap_or(0)
}

fn striker_index(striker: Striker) -> usize {
    match striker {
        Striker::Ball => 0,
        Striker::Stick => 1,
        Striker::Object(k) => 2 + k.min(OBJECTS - 1),
    }
}

impl ModuleSpec for ObjectKit {
    fn name(&self) -> &'static str {
        "object-based"
    }

    fn short_name(&self) -> &'static str {
        "objects"
    }

    fn settings(&self) -> Vec<Setting> {
        let choice = |category: &'static str, name: &'static str, chosen: usize, options: &'static [&'static str]| {
            Setting { category, name, value: SettingValue::Choice { chosen, options } }
        };
        let mut settings = Vec::new();
        for (face, name) in SURFACE_NAMES.iter().enumerate() {
            let chosen = self.surfaces[face].map_or(0, |m| material_index(m) + 1);
            settings.push(choice("room", name, chosen, SURFACE_CHOICES));
            settings.push(Setting {
                category: "room",
                name: lasting(&format!("{name} tuned")),
                value: SettingValue::Switch(self.tuned[face]),
            });
        }
        let technique = match self.microphones {
            Technique::Spaced => 0,
            Technique::Coincident => 1,
            Technique::Ortf => 2,
        };
        settings.push(choice("room", "microphones", technique, TECHNIQUES));
        let postprocessing = POSTPROCESSING_KINDS.iter().position(|&p| p == self.postprocessing).unwrap_or(0);
        settings.push(choice("room", "postprocessing", postprocessing, POSTPROCESSING));
        settings.push(Setting {
            category: "room",
            name: "most objects",
            value: SettingValue::Whole { value: self.most_objects as i64, least: 12, most: 64 },
        });
        for (k, object) in self.objects.iter().enumerate() {
            let category = Self::object_category(k);
            let text = |formula: &Option<ModeFormula>, otherwise: &str| {
                formula.as_ref().map_or_else(|| otherwise.to_string(), |(text, _)| text.to_string())
            };
            settings.push(choice(category, category, role_index(object.role), ROLES));
            settings.push(Setting {
                category,
                name: Self::object_name(k, "name"),
                value: SettingValue::Text { text: object.name.clone() },
            });
            // Before all it sets, so that a patch loading, which sets them in this order, keeps
            // what was changed after it was chosen.
            settings.push(choice(category, Self::object_name(k, "preset"), object.preset, &PRESET_NAMES));
            let shape = Shape::ALL.iter().position(|&s| s == object.shape).unwrap_or(0);
            settings.push(choice(category, Self::object_name(k, "shape"), shape, SHAPES));
            settings.push(choice(
                category,
                Self::object_name(k, "material"),
                material_index(object.material),
                MATERIALS,
            ));
            settings.push(Setting {
                category,
                name: Self::object_name(k, "modes"),
                value: SettingValue::Whole { value: object.modes as i64, least: 1, most: MOST_MODES as i64 },
            });
            settings.push(Setting {
                category,
                name: Self::object_name(k, "tuned"),
                value: SettingValue::Switch(object.tuned),
            });
            let breaks = FAILURES.iter().position(|&f| f == object.breaks).unwrap_or(0);
            settings.push(choice(category, Self::object_name(k, "breaks"), breaks, BREAKS));
            let sound = SOUND_KINDS.iter().position(|&kind| kind == object.sound).unwrap_or(0);
            settings.push(choice(category, Self::object_name(k, "sound"), sound, SOUNDS));
            settings.push(choice(category, Self::object_name(k, "loudness"), usize::from(object.even), LOUDNESSES));
            settings.push(choice(category, Self::object_name(k, "in"), object.within, OBJECT_CHOICES));
            settings.push(choice(
                category,
                Self::object_name(k, "when shattered"),
                usize::from(object.holds_on),
                WHEN_SHATTERED,
            ));
            let returns = RETURN_KINDS.iter().position(|&r| r == object.returns).unwrap_or(0);
            settings.push(choice(category, Self::object_name(k, "returns"), returns, RETURNS));
            let presence = PRESENCE_KINDS.iter().position(|&p| p == object.presence).unwrap_or(0);
            settings.push(choice(category, Self::object_name(k, "presence"), presence, PRESENCES));
            settings.push(Setting {
                category,
                name: Self::object_name(k, "ratio formula"),
                value: SettingValue::Formula { text: text(&object.ratios, "n"), about: FormulaAbout::ModeRatio },
            });
            settings.push(Setting {
                category,
                name: Self::object_name(k, "level formula"),
                value: SettingValue::Formula { text: text(&object.levels, "1"), about: FormulaAbout::ModeLevel },
            });
        }
        for (j, launcher) in self.launchers.iter().enumerate() {
            let category = Self::launcher_category(j);
            let mode = match launcher.mode {
                LaunchMode::Off => 0,
                LaunchMode::Strike => 1,
                LaunchMode::Throw => 2,
            };
            settings.push(choice(category, category, mode, LAUNCHES));
            settings.push(Setting {
                category,
                name: Self::launcher_name(j, "lowest key"),
                value: SettingValue::Key { value: launcher.lowest },
            });
            settings.push(Setting {
                category,
                name: Self::launcher_name(j, "highest key"),
                value: SettingValue::Key { value: launcher.highest },
            });
            settings.push(choice(category, Self::launcher_name(j, "object"), launcher.object, OBJECT_CHOICES));
            settings.push(choice(
                category,
                Self::launcher_name(j, "striker"),
                striker_index(launcher.striker),
                STRIKERS,
            ));
            settings.push(choice(
                category,
                Self::launcher_name(j, "striker material"),
                material_index(launcher.material),
                MATERIALS,
            ));
            let hand = HAND_KINDS.iter().position(|&h| h == launcher.hand).unwrap_or(0);
            settings.push(choice(category, Self::launcher_name(j, "hand"), hand, HANDS));
            let motion = MOTION_KINDS.iter().position(|&m| m == launcher.motion).unwrap_or(0);
            settings.push(choice(category, Self::launcher_name(j, "motion"), motion, MOTIONS));
            settings.push(choice(
                category,
                Self::launcher_name(j, "striker sound"),
                usize::from(launcher.striker_silent),
                STRIKER_SOUNDS,
            ));
            settings.push(choice(
                category,
                Self::launcher_name(j, "throw starts"),
                usize::from(launcher.short_of),
                STARTS,
            ));
        }
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        for (k, object) in self.objects.iter().enumerate() {
            let parts: &[&str] = match (object.role, object.shape) {
                (Role::Off, _) => &[
                    "shape",
                    "material",
                    "modes",
                    "tuned",
                    "breaks",
                    "sound",
                    "loudness",
                    "ratio formula",
                    "level formula",
                ],
                (_, Shape::Formula) => &[],
                _ => &["ratio formula"],
            };
            unused.extend(parts.iter().map(|part| Self::object_name(k, part)));
            if object.role != Role::Inside {
                unused.push(Self::object_name(k, "in"));
            }
            if object.role == Role::Off {
                unused.push(Self::object_name(k, "when shattered"));
            }
            if object.role != Role::Loose {
                unused.push(Self::object_name(k, "returns"));
            }
            if object.role == Role::Off {
                unused.push(Self::object_name(k, "presence"));
                unused.push(Self::object_name(k, "preset"));
                unused.push(Self::object_name(k, "name"));
            }
        }
        for (j, launcher) in self.launchers.iter().enumerate() {
            let holds =
                launcher.mode == LaunchMode::Strike && matches!(launcher.hand, Hand::Holds | Hand::Rubs | Hand::Damps);
            let parts: &[&str] = match (launcher.mode, launcher.striker) {
                (LaunchMode::Off, _) => &[
                    "lowest key",
                    "highest key",
                    "object",
                    "striker",
                    "striker material",
                    "hand",
                    "throw starts",
                    "motion",
                ],
                (LaunchMode::Throw, _) => &["striker", "striker material", "hand", "motion"],
                // A holding hand makes no striker: its material is the hand's.
                _ if holds && matches!(launcher.hand, Hand::Rubs | Hand::Damps) => {
                    &["striker", "throw starts", "motion"]
                }
                _ if holds => &["striker", "throw starts"],
                (LaunchMode::Strike, Striker::Object(_)) => &["striker material", "throw starts", "motion"],
                _ => &["throw starts", "motion"],
            };
            unused.extend(parts.iter().map(|part| Self::launcher_name(j, part)));
            // Only a ball or a stick of its own is the launcher's to silence.
            if launcher.mode != LaunchMode::Strike || holds || matches!(launcher.striker, Striker::Object(_)) {
                unused.push(Self::launcher_name(j, "striker sound"));
            }
        }
        unused
    }

    /// A preset chosen sets its inputs' rests, which the patch forgets for the kit's.
    fn forgets_rests(&self, name: &str, change: &SettingChange) -> Vec<usize> {
        let Some((k, "preset")) = Self::numbered(name, "object", OBJECTS) else { return Vec::new() };
        match change.choice(&PRESET_NAMES) {
            Ok(chosen) if chosen > 0 => {
                Self::preset_rests(&PRESETS[chosen]).into_iter().map(|(field, _)| port::of_object(k, field)).collect()
            }
            _ => Vec::new(),
        }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let formula = |about: FormulaAbout| match change {
            SettingChange::Formula(table, text) if table.len() == about.places() => {
                Ok(Some((Arc::from(text.as_str()), Arc::clone(table))))
            }
            SettingChange::Formula(..) => Err(EditError::OutOfRange),
            _ => Err(EditError::WrongKindOfValue),
        };
        let mut kit = self.clone();
        if let Some(face) = SURFACE_NAMES.iter().position(|&n| n == name) {
            let chosen = change.choice(SURFACE_CHOICES)?;
            kit.surfaces[face] = (chosen > 0).then(|| material_of(chosen - 1));
            return Ok(Arc::new(kit));
        }
        if let Some(face) = SURFACE_NAMES.iter().position(|&n| name.strip_suffix(" tuned") == Some(n)) {
            kit.tuned[face] = change.switch()?;
            return Ok(Arc::new(kit));
        }
        match name {
            "microphones" => {
                kit.microphones =
                    [Technique::Spaced, Technique::Coincident, Technique::Ortf][change.choice(TECHNIQUES)?];
                return Ok(Arc::new(kit));
            }
            "postprocessing" => {
                kit.postprocessing = POSTPROCESSING_KINDS[change.choice(POSTPROCESSING)?];
                return Ok(Arc::new(kit));
            }
            "most objects" => {
                kit.most_objects = change.whole(12, 64)? as usize;
                return Ok(Arc::new(kit));
            }
            _ => {}
        }
        if let Some((k, part)) = Self::numbered(name, "object", OBJECTS) {
            let object = kit.objects[k].clone();
            kit.objects[k] = match part {
                "" => ObjectSettings { role: ROLE_KINDS[change.choice(ROLES)?], ..object },
                "name" => ObjectSettings { name: super::sound_script::named(change.text()?), ..object },
                "shape" => ObjectSettings { shape: Shape::ALL[change.choice(SHAPES)?], ..object }.reshaped(),
                "material" => ObjectSettings { material: material_of(change.choice(MATERIALS)?), ..object },
                "modes" => ObjectSettings { modes: change.whole(1, MOST_MODES as i64)? as usize, ..object }.reshaped(),
                "tuned" => ObjectSettings { tuned: change.switch()?, ..object },
                "breaks" => ObjectSettings { breaks: FAILURES[change.choice(BREAKS)?], ..object },
                "sound" => ObjectSettings { sound: SOUND_KINDS[change.choice(SOUNDS)?], ..object },
                "loudness" => ObjectSettings { even: change.choice(LOUDNESSES)? == 1, ..object },
                "in" => ObjectSettings { within: change.choice(OBJECT_CHOICES)?, ..object },
                "when shattered" => ObjectSettings { holds_on: change.choice(WHEN_SHATTERED)? == 1, ..object },
                "returns" => ObjectSettings { returns: RETURN_KINDS[change.choice(RETURNS)?], ..object },
                "presence" => ObjectSettings { presence: PRESENCE_KINDS[change.choice(PRESENCES)?], ..object },
                "preset" => {
                    let chosen = change.choice(&PRESET_NAMES)?;
                    if chosen == 0 {
                        ObjectSettings { preset: 0, ..object }
                    } else {
                        let p = PRESETS[chosen];
                        let at = |field: usize| port::of_object(k, field);
                        for (field, value) in Self::preset_rests(&p) {
                            kit.rests[at(field)] = value;
                        }
                        ObjectSettings {
                            preset: chosen,
                            shape: p.shape,
                            material: p.material,
                            modes: p.modes,
                            tuned: p.tuned,
                            ..object
                        }
                        .reshaped()
                    }
                }
                "ratio formula" => ObjectSettings { ratios: formula(FormulaAbout::ModeRatio)?, ..object }.reshaped(),
                "level formula" => ObjectSettings { levels: formula(FormulaAbout::ModeLevel)?, ..object },
                _ => return Err(EditError::NoSuchSetting),
            };
            return Ok(Arc::new(kit));
        }
        if let Some((j, part)) = Self::numbered(name, "launcher", LAUNCHERS) {
            let launcher = &mut kit.launchers[j];
            match part {
                "" => {
                    launcher.mode = [LaunchMode::Off, LaunchMode::Strike, LaunchMode::Throw][change.choice(LAUNCHES)?]
                }
                "lowest key" => launcher.lowest = change.whole(0, 127)? as u8,
                "highest key" => launcher.highest = change.whole(0, 127)? as u8,
                "object" => launcher.object = change.choice(OBJECT_CHOICES)?,
                "striker" => {
                    launcher.striker = match change.choice(STRIKERS)? {
                        0 => Striker::Ball,
                        1 => Striker::Stick,
                        k => Striker::Object(k - 2),
                    }
                }
                "striker material" => launcher.material = material_of(change.choice(MATERIALS)?),
                "hand" => launcher.hand = HAND_KINDS[change.choice(HANDS)?],
                "motion" => launcher.motion = MOTION_KINDS[change.choice(MOTIONS)?],
                "striker sound" => launcher.striker_silent = change.choice(STRIKER_SOUNDS)? == 1,
                "throw starts" => launcher.short_of = change.choice(STARTS)? == 1,
                _ => return Err(EditError::NoSuchSetting),
            }
            return Ok(Arc::new(kit));
        }
        Err(EditError::NoSuchSetting)
    }

    fn own_inputs(&self) -> Vec<Input> {
        let inputs = self.inputs.0.get_or_init(|| self.make_inputs());
        // In a build that checks itself, as every test is: what was kept is what would be made.
        debug_assert!(*inputs == self.make_inputs(), "a kit was changed after its inputs were made");
        inputs.clone()
    }

    fn outputs(&self) -> Vec<Output> {
        // The same for every kit, and asked for often, as at every setting a patch loads: made
        // once.
        static OUTPUTS: std::sync::OnceLock<Vec<Output>> = std::sync::OnceLock::new();
        OUTPUTS.get_or_init(Self::all_outputs).clone()
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    /// What happens in the room, for the controller's room editor to tell of (`Module::report`).
    fn reports(&self) -> bool {
        true
    }

    fn latency(&self, config: &EngineConfig) -> usize {
        match self.postprocessing {
            Postprocessing::None => 0,
            _ => Limiter::latency(config.sample_rate),
        }
    }

    fn memory(&self, config: &EngineConfig, _voices: usize) -> usize {
        size_of::<ObjectKitModule>()
            + World::memory(config.sample_rate, self.most_objects)
            + Limiter::memory(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, _numbering: Numbering) -> Box<dyn Module> {
        let objects = std::array::from_fn(|k| {
            let object = &self.objects[k];
            (Arc::clone(&object.shaped), object.levels.as_ref().map(|(_, table)| Arc::clone(table)))
        });
        let world = World::new(Making { rate: config.sample_rate, most_bodies: self.most_objects, objects });
        Box::new(ObjectKitModule {
            world,
            settings: self
                .objects
                .each_ref()
                .map(|o| (o.role, o.shape, o.material, o.modes, o.tuned, o.breaks, o.sound, o.even)),
            within: self.objects.each_ref().map(|o| o.within),
            holds_on: self.objects.each_ref().map(|o| o.holds_on),
            returns: self.objects.each_ref().map(|o| o.returns),
            presence: self.objects.each_ref().map(|o| o.presence),
            launchers: self.launchers,
            surfaces: self.surfaces,
            tuned: self.tuned,
            technique: self.microphones,
            limiter: match self.postprocessing {
                Postprocessing::None => None,
                Postprocessing::Limited => Some(Limiter::new(config.sample_rate, false)),
                Postprocessing::LimitedSoftened => Some(Limiter::new(config.sample_rate, true)),
            },
            known: [0; MOST_RUNNING_VOICES],
            pending: 0,
            repair: Gate::default(),
            repair_rest: 0.0,
            mend: false,
            level: 1.0,
            ready: false,
            following: [(0, 0, 0.0, false); MOST_RUNNING_VOICES],
            tallied: (u32::MAX, u32::MAX),
            tally_due: 0,
            damage: [(0.0, 0, None); OBJECTS],
            damage_told: [(0.0, 0, None); OBJECTS],
            held_told: [None; OBJECTS],
            aims_told: [None; LAUNCHERS],
            pulses: [[0; 3]; OBJECTS],
            surface_pulses: [0; SURFACES],
            pulse: (PULSE * config.sample_rate).ceil() as u32,
        })
    }
}

struct ObjectKitModule {
    /// What the player was last told of each object made smaller than it says.
    held_told: [Option<(Smaller, f64, usize)>; OBJECTS],
    /// The object each launcher was last told to aim at while it is off.
    aims_told: [Option<usize>; LAUNCHERS],
    world: World,
    settings: [(Role, Shape, Material, usize, bool, Option<Failure>, Sound, bool); OBJECTS],
    within: [usize; OBJECTS],
    holds_on: [bool; OBJECTS],
    returns: [Returns; OBJECTS],
    presence: [Presence; OBJECTS],
    launchers: [LauncherSettings; LAUNCHERS],
    surfaces: [Option<Material>; SURFACES],
    tuned: [bool; SURFACES],
    technique: Technique,
    /// What postprocesses what the microphones hear, if anything.
    limiter: Option<Limiter>,
    /// For each voice, the note it was last seen playing, by its random draws.
    known: [u64; MOST_RUNNING_VOICES],
    /// How many notes have begun that have not been found yet.
    pending: u32,
    repair: Gate,
    /// Where the repair input was last said to rest, and whether its rest has just been set past
    /// 0.5 from below, which mends at once: a rest set while playing slides there over 5 ms, and
    /// the controller's Repair objects sets it to 1 and straight back to 0.
    repair_rest: f32,
    mend: bool,
    level: f32,
    /// Whether the inputs have been read once, so that a note at the very start finds the room.
    ready: bool,
    following: [(usize, u64, f64, bool); MOST_RUNNING_VOICES],
    /// How many pieces were about and how many bodies moving when last told, and the samples until
    /// they are looked at again.
    tallied: (u32, u32),
    tally_due: u32,
    /// Each object's damage, worked out again whenever one fails or the tally is due, and as
    /// last told.
    damage: [(f32, u32, Option<u8>); OBJECTS],
    damage_told: [(f32, u32, Option<u8>); OBJECTS],
    /// The samples left of each object's hit, broke, and shards pulses, and of each surface's
    /// hit, and how long one is.
    pulses: [[u32; 3]; OBJECTS],
    surface_pulses: [u32; SURFACES],
    pulse: u32,
}

/// How long a hit, broke, or shards pulse is, in seconds: a millisecond, so that whatever
/// retriggers from it hears it.
const PULSE: f64 = 0.001;

/// The samples worked at a time, each object's outputs kept for them before they are written.
const CHUNK: usize = 64;

/// How often the room's tally is looked at, in samples.
const TALLY_EVERY: u32 = 12_000;

/// What a note is known by: its two random draws, which no two notes share.
fn note_id(note: &crate::module::Note) -> u64 {
    (u64::from(note.random.to_bits()) << 32 | u64::from(note.random_2.to_bits())) | 1
}

impl ObjectKitModule {
    /// The inputs at sample `at`, handed to the world.
    fn read(&mut self, inputs: &VoiceInputs<'_>, at: usize) {
        let heard = |port: usize| {
            let x = inputs.mono(port)[at];
            if x.is_finite() { x } else { 0.0 }
        };
        let wide = |port: usize| f64::from(heard(port));
        self.level = decibels::gain(heard(port::LEVEL).clamp(-120.0, 48.0));
        self.world.set_room(Room {
            size: [wide(port::WIDTH), wide(port::DEPTH), wide(port::HEIGHT)],
            surfaces: self.surfaces,
        });
        self.world.set_listener(Listener {
            place: [wide(port::LISTENER_X), wide(port::LISTENER_Y), wide(port::LISTENER_Z)],
            facing: wide(port::FACING).to_radians(),
            spacing: wide(port::SPACING),
            technique: self.technique,
        });
        self.world.set_air_levels(
            decibels::gain(heard(port::REFLECTIONS).clamp(-120.0, 24.0)),
            decibels::gain(heard(port::REVERB).clamp(-120.0, 24.0)),
        );
        self.world.set_gravity(wide(port::GRAVITY));
        self.world.set_motion(wide(port::FALLOFF) / 100.0, wide(port::DOPPLER));
        self.world.set_heaviest(wide(port::HEAVIEST));
        for face in 0..SURFACES {
            let at = |field: usize| port::of_surface(face, field);
            self.world.set_tuning(
                face,
                Tuning {
                    tuned: self.tuned[face],
                    pitch: wide(at(port::SURFACE_PITCH)),
                    decay: wide(at(port::SURFACE_DECAY)),
                    level: decibels::gain(heard(at(port::SURFACE_LEVEL)).clamp(-120.0, 48.0)),
                },
            );
        }
        for k in 0..OBJECTS {
            let (role, shape, material, modes, tuned, breaks, sound, even) = self.settings[k];
            let of = |field: usize| heard(port::of_object(k, field));
            let template = Template {
                role,
                shape,
                material,
                modes,
                size: f64::from(of(port::SIZE)) / 100.0,
                thickness: f64::from(of(port::THICKNESS)) / 100.0,
                tuned,
                pitch: f64::from(of(port::PITCH)),
                level: decibels::gain(of(port::OBJECT_LEVEL).clamp(-120.0, 48.0)),
                knock: decibels::gain(of(port::KNOCK).clamp(-120.0, 48.0)),
                decay: f64::from(of(port::DECAY)),
                top_decay: f64::from(of(port::TOP_DECAY)),
                strength: f64::from(of(port::STRENGTH)),
                breaks,
                sound,
                even,
                density: f64::from(of(port::DENSITY)),
                stiffness: f64::from(of(port::STIFFNESS)),
                bounce: f64::from(of(port::BOUNCE)),
                friction: f64::from(of(port::FRICTION)),
                shards: of(port::SHARDS),
                glide: of(port::GLIDE),
                wobble: of(port::WOBBLE),
                wobble_rate: of(port::WOBBLE_RATE),
                wobble_quickening: of(port::WOBBLE_QUICKENING),
                drive: of(port::DRIVE),
                mouth_elevation: of(port::MOUTH_ELEVATION),
                mouth_direction: of(port::MOUTH_DIRECTION),
                rim_gap: f64::from(of(port::RIM_GAP)) / 1000.0,
                within: self.within[k],
                holds_on: self.holds_on[k],
                returns: self.returns[k],
                presence: self.presence[k],
                count: of(port::COUNT),
                solidity: of(port::SOLIDITY),
                end: of(port::END),
                roundness: of(port::ROUNDNESS),
                grains: of(port::GRAINS),
                bend: of(port::BEND),
                rattle: of(port::RATTLE),
                coupling: of(port::COUPLING),
                spin: of(port::SPIN),
                mode_levels: std::array::from_fn(|m| of(port::MODE_LEVELS + m)),
                mode_pitches: std::array::from_fn(|m| of(port::MODE_PITCHES + m)),
                place: [f64::from(of(port::X)), f64::from(of(port::Y)), f64::from(of(port::Z))],
                spacing: f64::from(of(port::KEY_SPACING)) / 100.0,
            };
            self.world.set(k, template);
        }
    }

    /// The notes begun since the last span, each launching what its launchers launch.
    fn begin_notes(&mut self, voices: &Voices<'_>, inputs: &VoiceInputs<'_>) {
        let heard = |port: usize| {
            let x = inputs.mono(port)[0];
            if x.is_finite() { f64::from(x) } else { 0.0 }
        };
        for (voice, note) in voices.patch_voices() {
            let Some(known) = self.known.get_mut(voice) else { continue };
            let id = note_id(note);
            if *known == id {
                continue;
            }
            *known = id;
            if self.pending == 0 {
                continue;
            }
            self.pending -= 1;
            for (j, launcher) in self.launchers.iter().enumerate() {
                if launcher.mode == LaunchMode::Off || note.key < launcher.lowest || note.key > launcher.highest {
                    continue;
                }
                let of = |field: usize| heard(port::of_launcher(j, field));
                // Between the slowest and the fastest by the geometric line where both are above
                // 0, as a hand's speeds are heard, so that a range from a tap to a smash keeps
                // most of the keyboard's velocities for playing; by the straight line otherwise.
                let velocity = f64::from(note.velocity.clamp(0.0, 1.0));
                let (slowest, fastest) = (of(port::SLOWEST), of(port::FASTEST));
                let speed = if slowest > 0.0 && fastest > 0.0 {
                    slowest * (fastest / slowest).powf(velocity)
                } else {
                    slowest + (fastest - slowest) * velocity
                };
                // As a hand varies, by the variation, up to a tenth of its speed and a tenth of
                // the way along where it strikes; at none, every note of a key as the last, its
                // world's chances drawn again from the key.
                let variation = heard(port::VARIATION).clamp(0.0, 1.0);
                if variation <= 1e-3 {
                    self.world.reseed(note.key);
                }
                let speed = speed * (1.0 + 0.1 * variation * f64::from(note.random));
                let point = (of(port::POINT) + 0.1 * variation * f64::from(note.random_2)).clamp(0.0, 1.0);
                let spread = of(port::SPREAD) * 0.5;
                let azimuth = (of(port::DIRECTION) + spread * f64::from(note.random)).to_radians();
                let elevation = (of(port::ELEVATION) + spread * f64::from(note.random_2)).to_radians();
                let direction = [elevation.cos() * azimuth.sin(), elevation.cos() * azimuth.cos(), elevation.sin()];
                let what = match launcher.mode {
                    LaunchMode::Throw => Launched::Throw {
                        object: launcher.object,
                        from: [of(port::FROM_X), of(port::FROM_Y), of(port::FROM_Z)],
                        short_of: launcher.short_of.then(|| of(port::DISTANCE)),
                    },
                    _ => Launched::Strike {
                        object: launcher.object,
                        from: [of(port::FROM_X), of(port::FROM_Y), of(port::FROM_Z)],
                        point: point as f32,
                        striker: launcher.striker,
                        material: launcher.material,
                        size: of(port::STRIKER_SIZE) / 100.0,
                        mass: of(port::STRIKER_MASS) / 1000.0,
                        hand: launcher.hand,
                    },
                };
                // Topspin turns its top the way it goes, about the level axis across its way;
                // sidespin turns it clockwise seen from above, curving it right. A striker goes
                // against the direction, toward what it strikes.
                let going = if launcher.mode == LaunchMode::Throw { direction } else { direction.map(|x| -x) };
                // Up x going: going north, -x, its top moving north as it turns.
                let across = [-going[1], going[0], 0.0];
                let level = (across[0] * across[0] + across[1] * across[1]).sqrt();
                let across = if level > 1e-9 { across.map(|x| x / level) } else { [-1.0, 0.0, 0.0] };
                let (top, side) =
                    (of(port::TOPSPIN) * std::f64::consts::TAU, of(port::SIDESPIN) * std::f64::consts::TAU);
                let spin = [across[0] * top, across[1] * top, -side];
                self.world.launch(Launch {
                    what,
                    direction,
                    speed,
                    distance: of(port::DISTANCE),
                    key: note.key,
                    frequency: note.frequency,
                    voice,
                    note: id,
                    spin,
                    lifting: of(port::LIFTING),
                    grip: Grip {
                        motion: launcher.motion,
                        stroke: of(port::STROKE) / 100.0,
                        rate: of(port::SHAKE_RATE),
                        play: of(port::PLAY) / 1000.0,
                        velocity,
                        pressure: of(port::PRESSURE),
                    },
                    striker_silent: launcher.striker_silent,
                });
            }
        }
        self.pending = 0;
    }

    fn follow(&mut self, voices: &Voices<'_>) {
        let mut count = 0;
        for (voice, note) in voices.patch_voices() {
            if count < self.following.len() {
                self.following[count] = (voice, note_id(note), note.frequency, note.gate);
                count += 1;
            }
        }
        self.world.follow(&self.following[..count]);
    }
}

impl Module for ObjectKitModule {
    fn process(&mut self, voices: &Voices<'_>, inputs: Inputs<'_>, mut outputs: Outputs<'_>) {
        let span = inputs.span();
        let inputs = inputs.voice(0);
        if !self.ready {
            self.read(&inputs, 0);
            self.ready = true;
        }
        if std::mem::take(&mut self.mend) {
            self.world.repair();
            self.damage = std::array::from_fn(|k| self.world.damage_of(k));
        }
        if self.pending > 0 {
            self.begin_notes(voices, &inputs);
        }
        self.follow(voices);
        let repair = inputs.mono(port::REPAIR);
        // Each object's sound put in, its two sides as one; nothing for one that sounds by its
        // modes, which is not read.
        let heard: [Option<[&[f32]; 2]>; OBJECTS] = std::array::from_fn(|k| {
            (self.settings[k].6 != Sound::Modes).then(|| inputs.stereo(port::of_object(k, port::AUDIO)))
        });
        let mut signals = [[[0.0f32; port::PARTS]; OBJECTS]; CHUNK];
        let mut surface_signals = [[[0.0f32; 2]; SURFACES]; CHUNK];
        for from in (0..span).step_by(CHUNK) {
            let to = (from + CHUNK).min(span);
            let mut chunk = outputs.within(from, to);
            {
                let mut out = chunk.voice(0);
                let [left, right] = out.stereo(0);
                for at in from..to {
                    if self.repair.hear(repair[at]) {
                        self.world.repair();
                        self.damage = std::array::from_fn(|k| self.world.damage_of(k));
                    }
                    if self.world.due() {
                        self.read(&inputs, at);
                    }
                    self.tally_due = self.tally_due.saturating_sub(1);
                    self.world
                        .set_inputs(std::array::from_fn(|k| heard[k].map_or(0.0, |[l, r]| 0.5 * (l[at] + r[at]))));
                    let [l, r] = self.world.step();
                    let gain = OUT_PER_PASCAL * self.level;
                    let heard =
                        [if l.is_finite() { l * gain } else { 0.0 }, if r.is_finite() { r * gain } else { 0.0 }];
                    let [l, r] = match &mut self.limiter {
                        Some(limiter) => limiter.run(heard),
                        None => heard,
                    };
                    left[at - from] = l;
                    right[at - from] = r;
                    let events = self.world.events();
                    for (k, &event) in events.iter().enumerate() {
                        for (n, bit) in [EVENT_HIT, EVENT_BROKE, EVENT_SHARDS].into_iter().enumerate() {
                            self.pulses[k][n] =
                                if event & bit != 0 { self.pulse } else { self.pulses[k][n].saturating_sub(1) };
                        }
                    }
                    // Worked out again as it fails, and now and then for what was free and is gone.
                    if events.iter().any(|&event| event & EVENT_BROKE != 0) || self.tally_due == 1 {
                        self.damage = std::array::from_fn(|k| self.world.damage_of(k));
                    }
                    surface_signals[at - from] = std::array::from_fn(|face| {
                        let (hit, speed) = self.world.surface_hit(face);
                        self.surface_pulses[face] =
                            if hit { self.pulse } else { self.surface_pulses[face].saturating_sub(1) };
                        [if self.surface_pulses[face] > 0 { 1.0 } else { 0.0 }, speed]
                    });
                    signals[at - from] = std::array::from_fn(|k| {
                        let [hit, broke, shards] = self.pulses[k].map(|left| if left > 0 { 1.0 } else { 0.0 });
                        [self.damage[k].0, hit, self.world.hit_speed(k), broke, shards]
                    });
                }
            }
            for k in 0..OBJECTS {
                for part in 0..port::PARTS {
                    let at = port::output_of(k, part);
                    if chunk.heard(at) {
                        for (x, signal) in chunk.mono(at, 0).iter_mut().zip(&signals) {
                            *x = signal[k][part];
                        }
                    }
                }
            }
            for face in 0..SURFACES {
                for part in 0..2 {
                    let at = port::surface_output_of(face, part);
                    if chunk.heard(at) {
                        for (x, signal) in chunk.mono(at, 0).iter_mut().zip(&surface_signals) {
                            *x = signal[face][part];
                        }
                    }
                }
            }
        }
    }

    /// Each happening as a reading: what it is, "hit", "dented", "cracked", or "shattered", its
    /// two [`World::code`]s on the left (for a failure, the body and how many pieces came off),
    /// and on the right its speed and the key of a key's object, or -1; and, where it has
    /// changed, "room", with how many pieces are about and how many bodies are moving, and
    /// "damage", with an object's number and how far it is broken on the left, and on the right
    /// how many of its keys are damaged and the worst of them, or -1.
    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        self.world.take(|happening| {
            out(Report {
                voice: None,
                at: 0,
                latest_only: false,
                always: true,
                reads: match happening.kind {
                    HappeningKind::Hit => "hit",
                    HappeningKind::Dented => "dented",
                    HappeningKind::Cracked => "cracked",
                    HappeningKind::Shattered => "shattered",
                },
                values: 2,
                left: [happening.one as f32, happening.other as f32],
                right: [happening.speed, happening.key.map_or(-1.0, f32::from)],
            })
        });
        for k in 0..OBJECTS {
            let (extent, keys, worst) = self.damage[k];
            let told = self.damage_told[k];
            if (extent - told.0).abs() > 0.005 || keys != told.1 || worst != told.2 {
                self.damage_told[k] = self.damage[k];
                out(Report {
                    voice: None,
                    at: 0,
                    latest_only: false,
                    always: true,
                    reads: "damage",
                    values: 2,
                    left: [(k + 1) as f32, extent],
                    right: [keys as f32, worst.map_or(-1.0, f32::from)],
                });
            }
        }
        // An object made smaller than it says, to fit, to the room, or to the heaviest: said once,
        // and again as it changes, so that the player knows what the kit did with what they set.
        for k in 0..OBJECTS {
            let held = self.world.held(k);
            let changed = match (held, self.held_told[k]) {
                (Some((why, size, within)), Some((was, told, told_within))) => {
                    why != was || within != told_within || (size / told - 1.0).abs() > 0.01
                }
                (Some(_), None) => true,
                _ => false,
            };
            self.held_told[k] = held;
            if let (true, Some((why, size, within))) = (changed, held) {
                let reason = match why {
                    Smaller::ToFit => 1.0,
                    Smaller::ToRoom => 2.0,
                    Smaller::ToHeaviest => 3.0,
                };
                out(Report {
                    voice: None,
                    at: 0,
                    latest_only: false,
                    always: true,
                    reads: "held",
                    values: 2,
                    left: [(k + 1) as f32, reason],
                    right: [size as f32, (within + 1) as f32],
                });
            }
        }
        // A launcher aimed at an object that is off strikes or throws nothing, and is not
        // changed to aim elsewhere: said once, and again as what it aims at changes.
        for (j, launcher) in self.launchers.iter().enumerate() {
            let object = launcher.object.min(OBJECTS - 1);
            let off = launcher.mode != LaunchMode::Off && self.settings[object].0 == Role::Off;
            let aims = off.then_some(object);
            if aims.is_some() && aims != self.aims_told[j] {
                out(Report {
                    voice: None,
                    at: 0,
                    latest_only: false,
                    always: true,
                    reads: "aims",
                    values: 2,
                    left: [(j + 1) as f32, (object + 1) as f32],
                    right: [if launcher.mode == LaunchMode::Throw { 2.0 } else { 1.0 }, 0.0],
                });
            }
            self.aims_told[j] = aims;
        }
        if self.tally_due == 0 {
            self.tally_due = TALLY_EVERY;
            let tally = self.world.tally();
            if tally != self.tallied {
                self.tallied = tally;
                out(Report {
                    voice: None,
                    at: 0,
                    latest_only: false,
                    always: true,
                    reads: "room",
                    values: 2,
                    left: [tally.0 as f32, tally.1 as f32],
                    right: [0.0, 0.0],
                });
            }
        }
    }

    fn note_on_at(&mut self, _voice: usize, _first: bool, _now: u64, _time_seed: u64) {
        self.pending = self.pending.saturating_add(1);
    }

    fn forget(&mut self) {
        self.world.forget();
    }

    fn rest_moved(&mut self, port: usize, value: f32) {
        if port == port::REPAIR {
            if value >= 0.5 && self.repair_rest < 0.5 {
                self.mend = true;
            }
            self.repair_rest = value;
        }
    }
}
