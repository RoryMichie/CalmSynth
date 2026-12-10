//! The sound script kit: sounds of things happening, each said as what happens and when (Rory,
//! 7 December 2026: a kit more like a director; docs/foley.md). Where the object-based kit is a
//! room of things that move and meet, and its sound whatever follows, here nothing happens but
//! what the script says: a part is struck, dropped, rolled, rubbed, fired, and each part has a
//! row of points, each at a time from the start of the note, in seconds, that sets one of the
//! part's values or fires it. The sound itself is calmsynth_dsp::foley, a scene of it for each
//! voice.
//!
//! It is set up as the MSEG is (Rory): how many parts is a setting, and each part's row appears
//! with it; how many points a part has is a setting of the part, and each point appears with
//! it. A point's time and the value it sets are inputs, so a modulator may move a single point;
//! what it sets, and the curve it goes on by to the next point that sets the same, are
//! settings. Every value of a part is an input too, which is what the value is before any point
//! has set it: a ball's speed may be driven by an envelope with no points at all.
//!
//! A script has a length, an input, in seconds: it ends there, or loops, forward, backward, or
//! back and forth, until the key is released, for a count of loops, or for a time (docs/foley.md,
//! section 8.1).
//!
//! Per voice, as the patch's voicing has it: a note begins the script again for its voice, and
//! holds the voice until the script is over, and then until it is quiet. Its level is a value of each part,
//! so a velocity reaches it as it reaches anything; and its pitch, in semitones, is every
//! body's, so a key may play a struck thing in tune.
//!
//! What is found once for a script, its bodies' modes and what makes each part as loud as any
//! other, is found the first time a module of the spec is built, at that rate, and kept by the
//! spec for every voice and every build after: so a build takes the memory it declares and
//! frees nothing, and what a change to the script costs is paid as the patch is planned.
//!
//! A blueprint is a script written already: a campfire, a valve, a car's engine (Rory, 8
//! December 2026; blueprints.rs). Choosing one writes the whole script, its parts, their
//! points, and its surroundings, and anything of it may be changed after, as the instrument
//! kit's preset has it.
//!
//! The ports. The pitch, the length, and how long it loops; then twelve values for each of the most parts there may be, whether
//! there are so many or not, so that a part's values keep their numbers whatever the others
//! are; then two for each point, its time and its value, part by part. A part given more or
//! fewer points moves the points of the parts after it, and says where to
//! ([`ModuleSpec::with_setting_moving`]).

use std::sync::{Arc, Mutex};

use calmsynth_dsp::foley::Bearings;
use calmsynth_dsp::foley::body::{Build, Tuning};
use calmsynth_dsp::foley::housing::Housed;
use calmsynth_dsp::foley::outdoors::Standing;
use calmsynth_dsp::foley::scene::{
    Curve, Does, Ends, Kind, LEVEL, Loop, Looping, OWN, PartSpec, Place, Point, Prepared, Scene, SceneSpec, VALUES,
};
use calmsynth_dsp::material::Material;
use calmsynth_dsp::shape::Shape;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing, lasting, lasting_options,
};
use crate::settings::{Reshape, Setting, SettingChange, SettingValue};

use super::blueprints;

/// The most parts a script has, and the most points a part has.
pub const MOST_PARTS: usize = 16;
pub const MOST_POINTS: usize = 256;

/// The shapes a part's body may be, in the order its setting lists them: the object-based
/// kit's, all but the formula.
const SHAPES: [Shape; 9] = [
    Shape::Ball,
    Shape::Shell,
    Shape::Tube,
    Shape::Bowl,
    Shape::Bar,
    Shape::Tine,
    Shape::Rod,
    Shape::Plate,
    Shape::Box,
];
const SHAPE_NAMES: &[&str] = &["ball", "shell", "tube", "bowl", "bar", "tine", "rod", "plate", "box"];
const CURVES: [Curve; 4] = [Curve::Held, Curve::Straight, Curve::Ratio, Curve::Eased];
const CURVE_NAMES: &[&str] = &["hold", "linear", "exponential", "smooth"];
const LOOPS: [Loop; 4] = [Loop::Off, Loop::Forward, Loop::Backward, Loop::BackAndForth];
const LOOP_NAMES: &[&str] = &["off", "forward", "backward", "back and forth"];
const ENDS_NAMES: &[&str] = &[
    "at the loop's end after the key is released",
    "when the key is released",
    "after a number of loops",
    "after a time",
];
const RANDOMNESS: &[&str] = &["new each loop", "same each loop"];
const PLACES: &[&str] = &["studio", "open", "wood"];

/// What the setting that chooses where a script is heard is called; and what it was called
/// first, which a patch saved then still says.
const SURROUNDINGS: &str = "surroundings";
const SURROUNDINGS_BEFORE: &str = "place";
const DIRECTIONS: &[&str] = &["compass", "unit circle"];

/// The longest a script is, in seconds, and the shortest.
const LONGEST: f32 = 3600.0;
const SHORTEST: f32 = 0.01;

fn kind_names() -> &'static [&'static str] {
    lasting_options(Kind::ALL.iter().map(|kind| kind.name().to_string()))
}

fn material_names() -> &'static [&'static str] {
    lasting_options(Material::ALL.iter().map(|material| material.name().to_string()))
}

/// One point of a part's row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptPoint {
    /// When, in seconds from the start of the note.
    pub time: f32,
    /// What it sets its value to.
    pub to: f32,
    /// The value it sets, or nothing where it fires the part.
    pub sets: Option<usize>,
    pub curve: Curve,
}

/// One part of a script.
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptPart {
    /// What the player calls it, or nothing: the controller says the part's category by it
    /// (Rory, 8 December 2026). Its inputs and settings are named by its number all the same,
    /// which is how a patch and the command line know them.
    pub name: String,
    pub kind: Kind,
    pub shape: Shape,
    pub material: Material,
    /// Its body's size, in centimetres, and thickness, in millimetres.
    pub size: f64,
    pub thickness: f64,
    pub modes: usize,
    pub ring: f64,
    pub decay: f64,
    pub held: f64,
    pub knock: f64,
    pub flaw: f64,
    /// What meets the body: its material, its mass in grams, and its radius in millimetres.
    pub meets: Material,
    pub mass: f64,
    pub radius: f64,
    pub even: bool,
    pub follows: f64,
    pub housed: bool,
    pub poles: u32,
    /// For an engine, how many cylinders.
    pub cylinders: u32,
    pub seed: u64,
    /// Where each of its values rests.
    pub values: [f32; VALUES],
    pub points: Vec<ScriptPoint>,
}

impl ScriptPart {
    /// A board struck: oak, 40 cm by 18 mm, by 20 g of steel, with no points.
    pub fn new(kind: Kind) -> Self {
        Self {
            name: String::new(),
            kind,
            shape: Shape::Plate,
            material: Material::Oak,
            size: 40.0,
            thickness: 18.0,
            modes: 24,
            ring: 1.0,
            decay: 0.0,
            held: 6.0,
            knock: 0.0,
            flaw: 0.3,
            meets: Material::Steel,
            mass: 20.0,
            radius: 5.0,
            even: true,
            follows: 1.0,
            housed: false,
            poles: 12,
            cylinders: 4,
            seed: 1,
            values: kind.rests().map(|value| value as f32),
            points: Vec::new(),
        }
    }

    /// What its point's setting offers to set: firing, where firing does anything, and each of
    /// its values.
    fn sets_options(&self) -> &'static [&'static str] {
        let fires = self.kind.fires().then(|| "trigger".to_string());
        let values = (0..VALUES).map_while(|value| self.kind.value(value)).map(|value| value.name.to_string());
        lasting_options(fires.into_iter().chain(values))
    }

    /// How many values it has.
    fn values_used(&self) -> usize {
        OWN + self.kind.values().len()
    }

    fn spec(&self, has_housing: bool) -> PartSpec {
        let place = match self.kind {
            Kind::Struck => self.values[OWN + 1],
            _ => 0.37,
        };
        PartSpec {
            kind: self.kind,
            build: Build {
                shape: self.shape,
                material: self.material,
                size: self.size * 0.01,
                thickness: self.thickness * 0.001,
                modes: self.modes,
            },
            tuning: Tuning {
                ring: self.ring,
                decay: self.decay,
                held: self.held,
                knock: self.knock as f32,
                flaw: self.flaw,
                place,
                ..Tuning::default()
            },
            meets: self.meets,
            mass: self.mass * 0.001,
            radius: self.radius * 0.001,
            even: self.even,
            follows: self.follows,
            housed: self.housed && has_housing,
            poles: self.poles,
            cylinders: self.cylinders,
            seed: self.seed,
            values: self.values.map(f64::from),
            row: self
                .points
                .iter()
                .map(|point| Point {
                    time: f64::from(point.time),
                    does: match point.sets {
                        Some(value) => Does::Sets { value, to: f64::from(point.to), curve: point.curve },
                        None => Does::Fires,
                    },
                })
                .collect(),
        }
    }
}

/// What a spec has found once for its script, and the rate it was found at.
#[derive(Default)]
struct Found(Mutex<Option<(u64, Arc<Prepared>)>>);

impl Clone for Found {
    /// A changed spec finds its own.
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl std::fmt::Debug for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Found")
    }
}

impl PartialEq for Found {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// The sound script kit.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundScript {
    /// The blueprint it was last written from, of [`blueprints::NAMES`]; 0 for none.
    pub blueprint: usize,
    pub parts: Vec<ScriptPart>,
    /// How long the script is, in seconds, where it rests: it ends there, or loops.
    pub length: f32,
    /// How it loops, of [`LOOPS`]; when a loop ends, of [`ENDS_NAMES`], with the count of loops
    /// and the seconds for the two that have them; and whether every loop has the first one's
    /// random choices.
    pub looping: usize,
    pub ends: usize,
    pub loop_count: u32,
    pub loop_time: f32,
    pub same: bool,
    /// Where it is heard: the studio, the open, or a wood.
    pub place: usize,
    pub ground: Material,
    /// A wood's trees: the nearest and furthest, in metres, and how many to the hectare.
    pub nearest: f64,
    pub furthest: f64,
    pub density: f64,
    /// How loud a wood's echoes are, in dB beside what trunks so thick would send back: 30 to
    /// begin with, as what they send back of a knock is 40 dB under anything else heard, and a
    /// wood was not to be told from open ground (Rory could not tell what the setting did).
    pub echoes: f64,
    pub bearings: Bearings,
    /// The housing, where there is one: its material, its size in centimetres, its wall in
    /// millimetres, and how it is set.
    pub housing: bool,
    pub housing_material: Material,
    pub housing_size: f64,
    pub housing_wall: f64,
    pub open: f64,
    pub mount: f64,
    pub boxy: f64,
    found: Found,
}

impl Default for SoundScript {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundScript {
    /// Every body's pitch, and the script's length.
    pub const PITCH: usize = 0;
    pub const LENGTH: usize = 1;
    /// How long it loops, where its loop ends after a time.
    pub const LOOP_TIME: usize = 2;
    pub const AUDIO: usize = 0;

    /// The input of part `part`'s value `value`.
    pub const fn value(part: usize, value: usize) -> usize {
        3 + part * VALUES + value
    }

    /// The input of the time of point `point`, counted through every part's row in turn.
    pub const fn time(point: usize) -> usize {
        3 + MOST_PARTS * VALUES + 2 * point
    }

    /// The input of what point `point` sets its value to.
    pub const fn to(point: usize) -> usize {
        Self::time(point) + 1
    }

    /// A board struck as the key goes down: one part, with one point, which fires it at once.
    pub fn new() -> Self {
        let mut board = ScriptPart::new(Kind::Struck);
        board.points.push(ScriptPoint { time: 0.0, to: 0.0, sets: None, curve: Curve::Held });
        Self {
            blueprint: 0,
            parts: vec![board],
            length: 2.0,
            looping: 0,
            ends: 0,
            loop_count: 4,
            loop_time: 10.0,
            same: false,
            place: 0,
            ground: Material::Carpet,
            nearest: 12.0,
            furthest: 165.0,
            density: 600.0,
            echoes: 30.0,
            bearings: Bearings::Compass,
            housing: false,
            housing_material: Material::Plastic,
            housing_size: 22.0,
            housing_wall: 3.0,
            open: 0.3,
            mount: 0.5,
            boxy: 0.5,
            found: Found::default(),
        }
    }

    /// The same, of these parts.
    pub fn with_parts(self, parts: Vec<ScriptPart>) -> Self {
        Self { parts, found: Found::default(), ..self }
    }

    /// The scene it plays.
    pub fn scene(&self) -> SceneSpec {
        let place = match self.place {
            0 => Place::default(),
            1 => Place::Open { ground: Some(self.ground), standing: None },
            _ => Place::Open {
                ground: Some(self.ground),
                standing: Some(Standing {
                    near: self.nearest,
                    far: self.furthest,
                    density: self.density,
                    level: 10f64.powf(self.echoes / 20.0),
                    ..Standing::default()
                }),
            },
        };
        let housing = self.housing.then(|| {
            let build = Build {
                shape: Shape::Box,
                material: self.housing_material,
                size: self.housing_size * 0.01,
                thickness: self.housing_wall * 0.001,
                modes: 24,
            };
            (build, Tuning { held: 30.0, ..Tuning::default() }, Housed { open: self.open, mount: self.mount, boxy: self.boxy })
        });
        SceneSpec {
            parts: self.parts.iter().map(|part| part.spec(self.housing)).collect(),
            housing,
            place,
            bearings: self.bearings,
            length: Some(f64::from(self.length)),
            looping: Looping {
                mode: LOOPS[self.looping.min(LOOPS.len() - 1)],
                ends: match self.ends {
                    0 => Ends::PassReleased,
                    1 => Ends::Released,
                    2 => Ends::Passes(self.loop_count),
                    _ => Ends::Time(f64::from(self.loop_time)),
                },
                same: self.same,
            },
        }
    }

    /// What it has found for its script at `rate`, found now where it has not.
    fn prepared(&self, rate: f64) -> Arc<Prepared> {
        let mut found = self.found.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        match &*found {
            Some((at, prepared)) if *at == rate.to_bits() => Arc::clone(prepared),
            _ => {
                let prepared = Prepared::new(rate, &self.scene());
                *found = Some((rate.to_bits(), Arc::clone(&prepared)));
                prepared
            }
        }
    }

    /// The first of each part's points, counted through every part's row in turn, and how many
    /// there are in all.
    fn firsts(&self) -> (Vec<usize>, usize) {
        let mut firsts = Vec::with_capacity(self.parts.len());
        let mut count = 0;
        for part in &self.parts {
            firsts.push(count);
            count += part.points.len();
        }
        (firsts, count)
    }

    /// The part and the point of it that point `point` is, counted through every row.
    fn point_of(&self, point: usize) -> Option<(usize, usize)> {
        let mut before = 0;
        for (p, part) in self.parts.iter().enumerate() {
            if point < before + part.points.len() {
                return Some((p, point - before));
            }
            before += part.points.len();
        }
        None
    }

    /// The same script with its values and points where they rest in the patch.
    fn resting(&self, rests: &[f32]) -> Self {
        let mut rested = self.clone();
        let rest = |port: usize, otherwise: f32| rests.get(port).copied().unwrap_or(otherwise);
        rested.length = rest(Self::LENGTH, rested.length);
        rested.loop_time = rest(Self::LOOP_TIME, rested.loop_time);
        let mut point = 0;
        for (p, part) in rested.parts.iter_mut().enumerate() {
            for value in 0..part.values_used() {
                part.values[value] = rest(Self::value(p, value), part.values[value]);
            }
            for row in &mut part.points {
                row.time = rest(Self::time(point), row.time);
                row.to = rest(Self::to(point), row.to);
                point += 1;
            }
        }
        rested
    }

    /// Where each input of this script is among `after`'s, a part's points having come or gone.
    fn moved_to(&self, after: &Self) -> Vec<Option<usize>> {
        let mut moved: Vec<Option<usize>> = (0..Self::time(0)).map(Some).collect();
        let (firsts, _) = after.firsts();
        for (p, part) in self.parts.iter().enumerate() {
            for k in 0..part.points.len() {
                let to = after.parts.get(p).filter(|part| k < part.points.len()).map(|_| firsts[p] + k);
                moved.extend([to.map(Self::time), to.map(Self::to)]);
            }
        }
        moved
    }

    /// The part a setting names, from 0, and what of it: "part 2 shape" is 1 and "shape".
    fn parse(name: &str) -> Option<(usize, &str)> {
        let rest = name.strip_prefix("part ")?;
        let (number, what) = rest.split_once(' ')?;
        Some((number.parse::<usize>().ok()?.checked_sub(1)?, what))
    }

    /// The point a part's setting names, from 0, and what of it: "point 3 curve" is 2 and
    /// "curve".
    fn parse_point(what: &str) -> Option<(usize, &str)> {
        let rest = what.strip_prefix("point ")?;
        let (number, what) = rest.split_once(' ')?;
        Some((number.parse::<usize>().ok()?.checked_sub(1)?, what))
    }

    fn set(&mut self, name: &str, change: &SettingChange) -> Result<(), EditError> {
        let materials = material_names();
        let within = |low: f64, high: f64| Ok::<f64, EditError>(change.number()?.clamp(low, high));
        match name {
            // A blueprint writes the whole script; none leaves it as it is.
            "blueprint" => match change.choice(blueprints::NAMES)? {
                0 => self.blueprint = 0,
                chosen => *self = blueprints::make(chosen),
            },
            "parts" => {
                let count = change.whole(1, MOST_PARTS as i64)? as usize;
                self.parts.truncate(count);
                while self.parts.len() < count {
                    self.parts.push(ScriptPart::new(Kind::Struck));
                }
            }
            "loop" => self.looping = change.choice(LOOP_NAMES)?,
            "loop ends" => self.ends = change.choice(ENDS_NAMES)?,
            "loop count" => self.loop_count = change.whole(1, 100_000)? as u32,
            "loop randomness" => self.same = change.choice(RANDOMNESS)? == 1,
            SURROUNDINGS | SURROUNDINGS_BEFORE => self.place = change.choice(PLACES)?,
            "echoes" => self.echoes = within(-40.0, 60.0)?,
            "ground" => self.ground = Material::ALL[change.choice(materials)?],
            "trees nearest" => self.nearest = within(2.0, 160.0)?,
            "trees furthest" => self.furthest = within(3.0, 170.0)?,
            "tree density" => self.density = within(0.0, 100_000.0)?,
            "angle convention" => self.bearings = [Bearings::Compass, Bearings::Circle][change.choice(DIRECTIONS)?],
            "housing" => self.housing = change.switch()?,
            "housing material" => self.housing_material = Material::ALL[change.choice(materials)?],
            "housing size" => self.housing_size = within(1.0, 3000.0)?,
            "housing wall" => self.housing_wall = within(0.01, 1000.0)?,
            "housing openness" => self.open = within(0.0, 1.0)?,
            "housing coupling" => self.mount = within(0.0, 1.0)?,
            "housing resonance" => self.boxy = within(0.0, 1.0)?,
            _ => {
                let (p, what) = Self::parse(name).ok_or(EditError::NoSuchSetting)?;
                let part = self.parts.get_mut(p).ok_or(EditError::NoSuchSetting)?;
                if let Some((k, what)) = Self::parse_point(what) {
                    let options = part.sets_options();
                    let fires = part.kind.fires();
                    let point = part.points.get_mut(k).ok_or(EditError::NoSuchSetting)?;
                    match what {
                        "action" => {
                            let chosen = change.choice(options)?;
                            point.sets = if fires { chosen.checked_sub(1) } else { Some(chosen) };
                        }
                        "curve" => point.curve = CURVES[change.choice(CURVE_NAMES)?],
                        _ => return Err(EditError::NoSuchSetting),
                    }
                    return Ok(());
                }
                match what {
                    "name" => part.name = named(change.text()?),
                    "kind" => {
                        let kind = Kind::ALL[change.choice(kind_names())?];
                        if kind != part.kind {
                            // Its own values are the new kind's, as they rest; and a point that
                            // set one the new kind has not, or fired what does not fire, sets
                            // its level.
                            let rests = kind.rests();
                            for value in OWN..VALUES {
                                part.values[value] = rests[value] as f32;
                            }
                            part.kind = kind;
                            let used = part.values_used();
                            for point in &mut part.points {
                                match point.sets {
                                    Some(value) if value >= used => point.sets = Some(LEVEL),
                                    None if !kind.fires() => point.sets = Some(LEVEL),
                                    _ => {}
                                }
                            }
                        }
                    }
                    "shape" => part.shape = SHAPES[change.choice(SHAPE_NAMES)?],
                    "material" => part.material = Material::ALL[change.choice(materials)?],
                    "size" => part.size = within(0.1, 3000.0)?,
                    "thickness" => part.thickness = within(0.01, 10_000.0)?,
                    "modes" => part.modes = change.whole(1, 32)? as usize,
                    "ring" => part.ring = within(0.001, 1000.0)?,
                    "decay" => part.decay = within(0.0, 1000.0)?,
                    "damping" => part.held = within(0.0, 10_000.0)?,
                    "knock" => part.knock = within(0.0, 1.0)?,
                    "beating" => part.flaw = within(0.0, 1.0)?,
                    "striker material" => part.meets = Material::ALL[change.choice(materials)?],
                    "striker mass" => part.mass = within(0.001, 1_000_000.0)?,
                    "striker radius" => part.radius = within(0.01, 100_000.0)?,
                    "normalize" => part.even = change.switch()?,
                    "speed to loudness" => part.follows = within(0.0, 1.0)?,
                    "in housing" => part.housed = change.switch()?,
                    "poles" => part.poles = change.whole(1, 1000)? as u32,
                    "cylinders" => part.cylinders = change.whole(1, 16)? as u32,
                    "seed" => part.seed = change.whole(0, 999_999)? as u64,
                    "points" => {
                        let count = change.whole(0, MOST_POINTS as i64)? as usize;
                        part.points.truncate(count);
                        // A new point is half a second after the last, and does what it does.
                        while part.points.len() < count {
                            let new = match part.points.last() {
                                Some(last) => ScriptPoint { time: last.time + 0.5, ..*last },
                                None => ScriptPoint {
                                    time: 0.0,
                                    to: 0.0,
                                    sets: if part.kind.fires() { None } else { Some(OWN) },
                                    curve: Curve::Straight,
                                },
                            };
                            part.points.push(new);
                        }
                    }
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        Ok(())
    }
}

/// How far the arrows move an input of `unit`, and how far a modulation of it reaches at first.
fn nudge(unit: &str, rest: f32) -> f32 {
    match unit {
        "dB" => 1.0,
        "degrees" => 5.0,
        "metres" | "metres a second" => 0.1,
        "seconds" => 0.05,
        "Hz" | "a second" | "millimetres" | "centimetres" | "newtons" | "grams" => (rest.abs() * 0.1).max(1.0),
        "" => 0.05,
        _ => (rest.abs() * 0.1).max(0.1),
    }
}

/// A name as it is kept: without the space around it, and 64 characters at the most.
pub(crate) fn named(text: &str) -> String {
    text.trim().chars().take(64).collect()
}

/// Whether a value of this unit is a size and not a time, and so stays where it is set when
/// the kit follows the host's tempo: a blast's duration, in milliseconds, is how large the
/// thing that went off is. (`Input::pitched` is the engine's word for an input tempo sync
/// leaves alone.)
fn sized(unit: &str) -> bool {
    unit == "milliseconds"
}

impl ModuleSpec for SoundScript {
    fn name(&self) -> &'static str {
        "sound script"
    }

    fn settings(&self) -> Vec<Setting> {
        let materials = material_names();
        let top = |name: &'static str, value: SettingValue| Setting { category: "", name, value };
        let number = |value: f64, unit: &'static str| SettingValue::Number { value, unit };
        let choice = |chosen: usize, options: &'static [&'static str]| SettingValue::Choice { chosen, options };
        let material = |m: Material| choice(Material::ALL.iter().position(|a| *a == m).unwrap_or(0), materials);
        let mut settings = vec![
            // First, as a patch's settings are set in this order, and a blueprint writes the
            // rest.
            top("blueprint", choice(self.blueprint.min(blueprints::NAMES.len() - 1), blueprints::NAMES)),
            top("parts", SettingValue::Whole { value: self.parts.len() as i64, least: 1, most: MOST_PARTS as i64 }),
            top("loop", choice(self.looping.min(LOOP_NAMES.len() - 1), LOOP_NAMES)),
            top("loop ends", choice(self.ends.min(ENDS_NAMES.len() - 1), ENDS_NAMES)),
            top("loop count", SettingValue::Whole { value: i64::from(self.loop_count), least: 1, most: 100_000 }),
            top("loop randomness", choice(usize::from(self.same), RANDOMNESS)),
            top(SURROUNDINGS, choice(self.place, PLACES)),
            top("ground", material(self.ground)),
            top("trees nearest", number(self.nearest, "metres")),
            top("trees furthest", number(self.furthest, "metres")),
            top("tree density", number(self.density, "a hectare")),
            top("echoes", number(self.echoes, "dB")),
            top("angle convention", choice(usize::from(self.bearings == Bearings::Circle), DIRECTIONS)),
            top("housing", SettingValue::Switch(self.housing)),
        ];
        let housing = |name: &'static str, value: SettingValue| Setting { category: "housing", name, value };
        settings.extend([
            housing("housing material", material(self.housing_material)),
            housing("housing size", number(self.housing_size, "centimetres")),
            housing("housing wall", number(self.housing_wall, "millimetres")),
            housing("housing openness", number(self.open, "")),
            housing("housing coupling", number(self.mount, "")),
            housing("housing resonance", number(self.boxy, "")),
        ]);
        for (p, part) in self.parts.iter().enumerate() {
            let category = lasting(&format!("part {}", p + 1));
            let of = |what: &str, value: SettingValue| Setting {
                category,
                name: lasting(&format!("part {} {what}", p + 1)),
                value,
            };
            settings.extend([
                of("name", SettingValue::Text { text: part.name.clone() }),
                of("kind", choice(Kind::ALL.iter().position(|k| *k == part.kind).unwrap_or(0), kind_names())),
                of("shape", choice(SHAPES.iter().position(|s| *s == part.shape).unwrap_or(7), SHAPE_NAMES)),
                of("material", material(part.material)),
                of("size", number(part.size, "centimetres")),
                of("thickness", number(part.thickness, "millimetres")),
                of("modes", SettingValue::Whole { value: part.modes as i64, least: 1, most: 32 }),
                of("ring", number(part.ring, "times")),
                of("decay", number(part.decay, "seconds")),
                of("damping", number(part.held, "")),
                of("knock", number(part.knock, "")),
                of("beating", number(part.flaw, "")),
                of("striker material", material(part.meets)),
                of("striker mass", number(part.mass, "grams")),
                of("striker radius", number(part.radius, "millimetres")),
                of("normalize", SettingValue::Switch(part.even)),
                of("speed to loudness", number(part.follows, "")),
                of("in housing", SettingValue::Switch(part.housed)),
                of("poles", SettingValue::Whole { value: i64::from(part.poles), least: 1, most: 1000 }),
                of("cylinders", SettingValue::Whole { value: i64::from(part.cylinders), least: 1, most: 16 }),
                of("seed", SettingValue::Whole { value: part.seed as i64, least: 0, most: 999_999 }),
                of("points", SettingValue::Whole { value: part.points.len() as i64, least: 0, most: MOST_POINTS as i64 }),
            ]);
            let options = part.sets_options();
            for (k, point) in part.points.iter().enumerate() {
                let category = lasting(&format!("part {} point {}", p + 1, k + 1));
                let of = |what: &str, value: SettingValue| Setting {
                    category,
                    name: lasting(&format!("part {} point {} {what}", p + 1, k + 1)),
                    value,
                };
                let chosen = match point.sets {
                    None => 0,
                    Some(value) => value + usize::from(part.kind.fires()),
                };
                settings.extend([
                    of("action", choice(chosen.min(options.len() - 1), options)),
                    of("curve", choice(CURVES.iter().position(|c| *c == point.curve).unwrap_or(1), CURVE_NAMES)),
                ]);
            }
        }
        settings
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        if self.looping == 0 {
            unused.extend(["loop ends", "loop randomness"]);
        }
        if self.looping == 0 || self.ends != 2 {
            unused.push("loop count");
        }
        if self.place == 0 {
            unused.push("ground");
        }
        if self.place != 2 {
            unused.extend(["trees nearest", "trees furthest", "tree density", "echoes"]);
        }
        if !self.housing {
            unused.extend([
                "housing material",
                "housing size",
                "housing wall",
                "housing openness",
                "housing coupling",
                "housing resonance",
            ]);
        }
        for (p, part) in self.parts.iter().enumerate() {
            let mut hide = |what: &str| unused.push(lasting(&format!("part {} {what}", p + 1)));
            if !part.kind.has_body() {
                for what in [
                    "shape",
                    "material",
                    "size",
                    "thickness",
                    "modes",
                    "ring",
                    "decay",
                    "damping",
                    "knock",
                    "beating",
                    "striker material",
                    "striker mass",
                    "striker radius",
                ] {
                    hide(what);
                }
            }
            let blows = matches!(part.kind, Kind::Struck | Kind::Dropped | Kind::Ticking | Kind::Crackling | Kind::Rolling);
            if !blows {
                hide("speed to loudness");
            }
            if part.kind != Kind::Motor {
                hide("poles");
            }
            if part.kind != Kind::Engine {
                hide("cylinders");
            }
            if !self.housing {
                hide("in housing");
            }
            if matches!(part.kind, Kind::Struck | Kind::Blast) {
                hide("seed");
            }
            for (k, point) in part.points.iter().enumerate() {
                if point.sets.is_none() {
                    unused.push(lasting(&format!("part {} point {} curve", p + 1, k + 1)));
                }
            }
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        changed.set(name, change)?;
        Ok(Arc::new(changed))
    }

    #[allow(clippy::type_complexity)]
    fn with_setting_moving(
        &self,
        name: &str,
        change: &SettingChange,
        rests: &[f32],
    ) -> Option<Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError>> {
        // A blueprint writes every part and point anew: only the pitch is what it was, and
        // whatever moved anything else is let go.
        if name == "blueprint" {
            let mut changed = self.resting(rests);
            return Some(changed.set(name, change).map(|()| {
                let kept = changed.blueprint == 0;
                let moved = (0..self.own_inputs().len()).map(|port| (kept || port == Self::PITCH).then_some(port)).collect();
                (Arc::new(changed) as Arc<dyn ModuleSpec>, moved)
            }));
        }
        // Only a part's count of points, or the count of parts, moves any other input.
        let moves = name == "parts" || Self::parse(name).is_some_and(|(_, what)| what == "points");
        if !moves {
            return None;
        }
        let mut changed = self.resting(rests);
        Some(changed.set(name, change).map(|()| {
            let moved = self.moved_to(&changed);
            (Arc::new(changed) as Arc<dyn ModuleSpec>, moved)
        }))
    }

    fn reshaped(&self, change: Reshape, rests: &[f32]) -> Result<(Arc<dyn ModuleSpec>, Vec<Option<usize>>), EditError> {
        let mut changed = self.resting(rests);
        let (firsts, _) = self.firsts();
        let mut moved: Vec<Option<usize>> = (0..Self::time(0)).map(Some).collect();
        // Where each point of this script is among the changed one's, counted through every row.
        let mut point_moved = |to: Option<usize>| moved.extend([to.map(Self::time), to.map(Self::to)]);
        match change {
            Reshape::Split(point) => {
                let (p, k) = self.point_of(point).ok_or(EditError::NoSuchPoint)?;
                let row = &mut changed.parts[p].points;
                if row.len() >= MOST_POINTS {
                    return Err(EditError::MostPoints);
                }
                // The new point does what this one does, halfway to the next after it in time
                // that does the same, or half a second on where there is none.
                let was = row[k];
                let next = row
                    .iter()
                    .filter(|other| other.sets == was.sets && other.time > was.time)
                    .map(|other| other.time)
                    .fold(f32::INFINITY, f32::min);
                let time = if next.is_finite() { 0.5 * (was.time + next) } else { was.time + 0.5 };
                row.insert(k + 1, ScriptPoint { time, ..was });
                for (q, part) in self.parts.iter().enumerate() {
                    for j in 0..part.points.len() {
                        let after = firsts[q] + j;
                        point_moved(Some(if after > point { after + 1 } else { after }));
                    }
                }
            }
            Reshape::Remove(point) => {
                let (p, k) = self.point_of(point).ok_or(EditError::NoSuchPoint)?;
                changed.parts[p].points.remove(k);
                for (q, part) in self.parts.iter().enumerate() {
                    for j in 0..part.points.len() {
                        let after = firsts[q] + j;
                        point_moved(match after.cmp(&point) {
                            std::cmp::Ordering::Less => Some(after),
                            std::cmp::Ordering::Equal => None,
                            std::cmp::Ordering::Greater => Some(after - 1),
                        });
                    }
                }
            }
            Reshape::SplitAcross(_) | Reshape::RemoveAcross(_) => return Err(EditError::NoPoints),
        }
        Ok((Arc::new(changed), moved))
    }

    /// A part made another kind forgets where its own values rested: they are the new kind's.
    fn forgets_rests(&self, name: &str, _: &SettingChange) -> Vec<usize> {
        match Self::parse(name) {
            Some((p, "kind")) if p < self.parts.len() => (OWN..VALUES).map(|value| Self::value(p, value)).collect(),
            _ => Vec::new(),
        }
    }

    fn own_inputs(&self) -> Vec<Input> {
        // Kept once made (`module::kept`): there are many, each named at run time, and they
        // are asked for at every turn of a patch's loading and planning.
        crate::module::kept(self, Self::make_inputs)
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<ScriptVoice>::memory(voices) + voices * Scene::memory_of(config.sample_rate, &self.scene())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let prepared = self.prepared(config.sample_rate);
        Each::build(numbering.count, || ScriptVoice {
            scene: Scene::of(&prepared),
            prepared: Arc::clone(&prepared),
            rate: config.sample_rate,
            quiet: u64::MAX / 2,
            released: false,
        })
    }
}

struct ScriptVoice {
    scene: Scene,
    prepared: Arc<Prepared>,
    rate: f64,
    /// How many samples it has given nothing to speak of, and whether it has told its scene
    /// that the key is up.
    quiet: u64,
    released: bool,
}

/// What is nothing to speak of: 120 dB under full scale.
const SILENCE: f32 = 1e-6;

impl Voice for ScriptVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [left, right] = outputs.stereo(SoundScript::AUDIO);
        let pitch = inputs.mono(SoundScript::PITCH);
        let length = inputs.mono(SoundScript::LENGTH);
        let loop_time = inputs.mono(SoundScript::LOOP_TIME);
        // The key up ends a script that loops until then, from the start of this span.
        if !note.gate && !self.released {
            self.released = true;
            self.scene.release();
        }
        let parts = &self.prepared.spec().parts;
        for n in 0..left.len() {
            // What moves a value or a point is heard where the scene reads them, which is by
            // its own count of samples and so the same whatever the span.
            if self.scene.reads() {
                self.scene.set_pitch(f64::from(pitch[n]));
                self.scene.set_length(f64::from(length[n].clamp(SHORTEST, LONGEST)));
                self.scene.set_loop_time(f64::from(loop_time[n]));
                let mut point = 0;
                for (p, part) in parts.iter().enumerate() {
                    for value in 0..OWN + part.kind.values().len() {
                        self.scene.set_value(p, value, f64::from(inputs.mono(SoundScript::value(p, value))[n]));
                    }
                    for k in 0..part.row.len() {
                        let time = inputs.mono(SoundScript::time(point))[n];
                        let to = inputs.mono(SoundScript::to(point))[n];
                        self.scene.set_point(p, k, f64::from(time), f64::from(to));
                        point += 1;
                    }
                }
            }
            let heard = self.scene.next();
            (left[n], right[n]) = (heard[0], heard[1]);
            self.quiet = if heard[0].abs() < SILENCE && heard[1].abs() < SILENCE { self.quiet.saturating_add(1) } else { 0 };
        }
    }

    fn note_on(&mut self, _: bool) {
        self.scene.restart();
        (self.quiet, self.released) = (0, false);
    }

    /// Until its script is over, and while anything begun in it is still going on, a bounce,
    /// a blow; and after, until it has been quiet a quarter of a second, though no longer than
    /// ten seconds past the script's end. (Held by its quiet alone, a casing thrown out was let
    /// go while it was in the air, and never landed.)
    fn holds(&self) -> bool {
        if self.scene.pending() {
            return true;
        }
        let quarter = (0.25 * self.rate) as u64;
        self.quiet < quarter && self.scene.since_end() < (10.0 * self.rate) as u64
    }

    fn forget(&mut self) {
        self.scene.restart();
        self.quiet = u64::MAX / 2;
    }
}

impl SoundScript {
    /// The inputs, made: [`ModuleSpec::own_inputs`] keeps them.
    fn make_inputs(&self) -> Vec<Input> {
        let mut inputs = Vec::with_capacity(Self::time(0) + 2 * self.firsts().1);
        inputs.push(
            Input::parameter("pitch", 0.0, Combines::Adds).unit("semitones").range(-48.0, 48.0).depth(0.0, 12.0).nudged_by(1.0),
        );
        inputs.push(
            Input::parameter("length", self.length.clamp(SHORTEST, LONGEST), Combines::Adds)
                .unit("seconds")
                .range(SHORTEST, LONGEST)
                .depth(0.0, 0.5)
                .nudged_by(0.1),
        );
        // Both are seconds, so both follow the host's tempo where tempo sync is on, as every
        // point's time does.
        inputs.push(
            Input::parameter("loop time", self.loop_time.clamp(0.0, 86_400.0), Combines::Adds)
                .unit("seconds")
                .range(0.0, 86_400.0)
                .depth(0.0, 1.0)
                .nudged_by(0.5)
                .used(self.looping != 0 && self.ends == 3),
        );
        for p in 0..MOST_PARTS {
            let part = self.parts.get(p);
            let category = lasting(&format!("part {}", p + 1));
            for value in 0..VALUES {
                let known = part.and_then(|part| part.kind.value(value).map(|known| (known, part.values[value])));
                let input = match known {
                    Some((known, rest)) => {
                        let rest = rest.clamp(known.least as f32, known.most as f32);
                        let step = nudge(known.unit, rest);
                        let input = Input::parameter(lasting(&format!("part {} {}", p + 1, known.name)), rest, Combines::Adds)
                            .unit(known.unit)
                            .range(known.least as f32, known.most as f32)
                            .depth(0.0, step * 5.0)
                            .nudged_by(step);
                        if sized(known.unit) { input.pitched() } else { input }
                    }
                    // A place kept for a value this part's kind has not, or for a part there is
                    // not.
                    None => Input::parameter(lasting(&format!("part {} value {}", p + 1, value + 1)), 0.0, Combines::Adds)
                        .used(false),
                };
                inputs.push(input.in_category(category));
            }
        }
        for (p, part) in self.parts.iter().enumerate() {
            for (k, point) in part.points.iter().enumerate() {
                let category = lasting(&format!("part {} point {}", p + 1, k + 1));
                let name = |what: &str| lasting(&format!("part {} point {} {what}", p + 1, k + 1));
                inputs.push(
                    Input::parameter(name("time"), point.time.clamp(0.0, 3600.0), Combines::Adds)
                        .unit("seconds")
                        .range(0.0, 3600.0)
                        .depth(0.0, 0.25)
                        .nudged_by(0.05)
                        .in_category(category),
                );
                let known = point.sets.and_then(|value| part.kind.value(value));
                inputs.push(match known {
                    Some(known) => {
                        let rest = point.to.clamp(known.least as f32, known.most as f32);
                        let step = nudge(known.unit, rest);
                        let input = Input::parameter(name("value"), rest, Combines::Adds)
                            .unit(known.unit)
                            .range(known.least as f32, known.most as f32)
                            .depth(0.0, step * 5.0)
                            .nudged_by(step)
                            .in_category(category);
                        if sized(known.unit) { input.pitched() } else { input }
                    }
                    None => Input::parameter(name("value"), 0.0, Combines::Adds).in_category(category).used(false),
                });
            }
        }
        inputs
    }
}
