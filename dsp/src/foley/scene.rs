//! A scene: parts, each with a row of points that say what it does and when, played from the
//! start (Rory, 7 December 2026: set up like an MSEG, but where an MSEG's points each have a
//! length, a point here has a time, from the beginning, in seconds; and a row to each part).
//!
//! A part is one kind of happening ([`Kind`]) in a body of its own where it has one, at a place
//! said from the listener. It has values, each a number with a name ([`Kind::values`]): its
//! level, its direction, elevation, and distance, and its kind's own, a ball's speed, a
//! ratchet's pace, a wind's speed. A point of its row does one of two things at its time:
//!
//! * **Sets** one of its values, with a curve: how the value goes from there to the next point
//!   that sets the same value. Before its first point a value is what the part was made with,
//!   and after its last, where that left it. So a ball rolled and let run down is three points
//!   on its speed, 0 at 0 s, 1.2 at 0.2 s, 0 at 4.5 s, and moving one of them moves nothing
//!   else.
//! * **Fires** it: whatever of it happens at a moment, a hit, a drop, a shot, by its values as
//!   they stand then.
//!
//! The curves: held, there until the next; straight; even in ratio, which is how a pitch or a
//! pace is heard to go evenly, and straight where either end is not above nothing; and eased,
//! slow away and slow to arrive.
//!
//! Values are read every [`EVERY`] samples, counted from the scene's start, and a firing falls
//! on its own sample, so a scene is the same samples whatever the host's blocks. Every part's
//! chances are its own, from its seed, so a scene is also the same every time: which is what
//! lets it be measured once, before it is played, and given the one gain that keeps it in
//! bounds ([`Scene::loudest`]) with nothing limiting it as it goes.
//!
//! What the parts give goes to a housing, where the scene has one and the part is in it, and
//! then to the place: a room, each part a body of the object-based kit's air
//! (calmsynth_dsp::air), or the open, with what stands about answering.
//!
//! A scene is made off the audio thread and allocates nothing after, played or begun again.
//! Played by a voice, it is that voice's own.

use super::blast::{Blast, Wave};
use super::blow::Striker;
use super::body::{BEGINNING, Body, Build, Made, Tuning};
use super::combustion::{Engine, Running};
use super::events::{Bounce, Crackle, Hit, Ticks};
use super::housing::{Housed, Housing};
use super::liquid::{Flowing, Liquid};
use super::motor::{Loudness, Motor, Turning};
use super::outdoors::{Outdoors, Standing};
use super::roll::{Going, Rolling};
use super::rub::{Rubbed, Rubbing};
use super::wind::{Blowing, Wind};
use super::{Bearings, EVEN, REFERENCE_SPEED, Struck, towards};
use crate::air::{Air, Listener, Room};
use crate::material::Material;
use std::sync::Arc;

/// How many samples a part's values are read every.
pub const EVERY: u64 = 16;

/// How many values a part has at the most.
pub const VALUES: usize = 12;

/// The values every part has: its level, in dB, and where it is from the listener.
pub const LEVEL: usize = 0;
pub const AZIMUTH: usize = 1;
pub const ELEVATION: usize = 2;
pub const DISTANCE: usize = 3;
/// The first of a kind's own values.
pub const OWN: usize = 4;

/// One of a part's values: what it is called, its unit, what it is where nothing says, and the
/// least and most it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    pub name: &'static str,
    pub unit: &'static str,
    pub rest: f64,
    pub least: f64,
    pub most: f64,
}

/// What kind of happening a part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A body struck: fired, it is hit once.
    Struck,
    /// A body let fall: fired, it is dropped, and bounces to rest.
    Dropped,
    /// A body struck at a pace: a ratchet, a gear, a clock. Fired, it begins its count again.
    Ticking,
    /// A body struck at random: what is crushed, torn, or burning.
    Crackling,
    /// Something rolling or sliding along a body.
    Rolling,
    /// Something rubbing a body: a creak on a spring, singing held rigidly. Fired, it lets go.
    Rubbing,
    /// A motor in a body.
    Motor,
    /// Liquid. Fired, one bubble.
    Liquid,
    /// A blast or a shock: fired, it goes off.
    Blast,
    /// Air moving.
    Wind,
    /// An engine that burns, heard by its exhaust.
    Engine,
}

impl Kind {
    pub const ALL: [Kind; 11] = [
        Kind::Struck,
        Kind::Dropped,
        Kind::Ticking,
        Kind::Crackling,
        Kind::Rolling,
        Kind::Rubbing,
        Kind::Motor,
        Kind::Liquid,
        Kind::Blast,
        Kind::Wind,
        Kind::Engine,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Kind::Struck => "struck",
            Kind::Dropped => "dropped",
            Kind::Ticking => "ticking",
            Kind::Crackling => "crackling",
            Kind::Rolling => "rolling",
            Kind::Rubbing => "rubbing",
            Kind::Motor => "motor",
            Kind::Liquid => "liquid",
            Kind::Blast => "blast",
            Kind::Wind => "wind",
            Kind::Engine => "engine",
        }
    }

    /// Whether it happens in a body.
    pub fn has_body(self) -> bool {
        !matches!(self, Kind::Liquid | Kind::Blast | Kind::Wind | Kind::Engine)
    }

    /// Whether firing it does anything.
    pub fn fires(self) -> bool {
        !matches!(self, Kind::Crackling | Kind::Rolling | Kind::Motor | Kind::Wind | Kind::Engine)
    }

    /// Whether it goes on by its values with nothing fired: its first value of its own is then
    /// what drives it, a rate or a speed, and at nothing it is still.
    pub fn goes_on(self) -> bool {
        !matches!(self, Kind::Struck | Kind::Dropped | Kind::Blast)
    }

    /// Its own values, from [`OWN`] on.
    pub fn values(self) -> &'static [Value] {
        match self {
            Kind::Struck => &[
                Value { name: "speed", unit: "metres a second", rest: 1.0, least: 0.0, most: 100.0 },
                Value { name: "strike point", unit: "", rest: 0.37, least: 0.0, most: 1.0 },
            ],
            Kind::Dropped => &[
                Value { name: "height", unit: "metres", rest: 1.0, least: 0.0, most: 100.0 },
                Value { name: "bounce", unit: "", rest: 0.6, least: 0.0, most: 0.99 },
                Value { name: "tumble", unit: "", rest: 0.0, least: 0.0, most: 1.0 },
                Value { name: "length", unit: "centimetres", rest: 5.0, least: 0.1, most: 500.0 },
            ],
            Kind::Ticking => &[
                Value { name: "rate", unit: "Hz", rest: 8.0, least: 0.0, most: 2000.0 },
                Value { name: "speed", unit: "metres a second", rest: 1.0, least: 0.0, most: 100.0 },
                Value { name: "variation", unit: "", rest: 0.1, least: 0.0, most: 1.0 },
                Value { name: "off centre", unit: "", rest: 0.0, least: 0.0, most: 1.0 },
                Value { name: "tick-tock", unit: "", rest: 0.0, least: 0.0, most: 1.0 },
            ],
            Kind::Crackling => &[
                Value { name: "rate", unit: "a second", rest: 30.0, least: 0.0, most: 5000.0 },
                Value { name: "minimum speed", unit: "metres a second", rest: 0.05, least: 0.001, most: 100.0 },
                Value { name: "maximum speed", unit: "metres a second", rest: 2.0, least: 0.001, most: 100.0 },
                Value { name: "size spread", unit: "", rest: 1.0, least: 0.0, most: 4.0 },
            ],
            Kind::Rolling => &[
                Value { name: "speed", unit: "metres a second", rest: 0.5, least: 0.0, most: 100.0 },
                Value { name: "slip", unit: "", rest: 0.0, least: 0.0, most: 1.0 },
                Value { name: "lumps", unit: "", rest: 0.15, least: 0.0, most: 1.0 },
                Value { name: "patchy", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
                Value { name: "flat spots", unit: "", rest: 0.0, least: 0.0, most: 1.0 },
                Value { name: "press", unit: "times", rest: 1.0, least: 0.0, most: 1000.0 },
                Value { name: "contact point", unit: "", rest: 0.37, least: 0.0, most: 1.0 },
            ],
            Kind::Rubbing => &[
                // As it rests it creaks, which any body does; held rigidly, at no stiffness,
                // only what rings for long sings, and on a board it was silent.
                Value { name: "speed", unit: "metres a second", rest: 0.02, least: 0.0, most: 100.0 },
                Value { name: "press", unit: "newtons", rest: 40.0, least: 0.0, most: 10_000.0 },
                Value { name: "stiffness", unit: "newtons a metre", rest: 60_000.0, least: 0.0, most: 10_000_000.0 },
                Value { name: "mass", unit: "grams", rest: 20.0, least: 0.01, most: 100_000.0 },
                Value { name: "grip", unit: "", rest: 0.6, least: 0.0, most: 10.0 },
                Value { name: "slip range", unit: "metres a second", rest: 0.002, least: 0.0001, most: 100.0 },
                Value { name: "variation", unit: "", rest: 0.6, least: 0.0, most: 1.0 },
                Value { name: "contact point", unit: "", rest: 0.11, least: 0.0, most: 1.0 },
            ],
            Kind::Motor => &[
                Value { name: "rotation speed", unit: "a second", rest: 60.0, least: 0.0, most: 1000.0 },
                Value { name: "width", unit: "", rest: 0.35, least: 0.05, most: 1.0 },
                Value { name: "variation", unit: "", rest: 0.2, least: 0.0, most: 1.0 },
                Value { name: "off centre", unit: "", rest: 0.2, least: 0.0, most: 1.0 },
                Value { name: "wobble speed", unit: "a second", rest: 50.0, least: 0.1, most: 10_000.0 },
                Value { name: "rub", unit: "", rest: 0.2, least: 0.0, most: 1.0 },
                Value { name: "flutter", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
                Value { name: "loudness growth", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
            ],
            Kind::Liquid => &[
                Value { name: "rate", unit: "a second", rest: 50.0, least: 0.0, most: 5000.0 },
                Value { name: "smallest bubble", unit: "millimetres", rest: 0.5, least: 0.05, most: 100.0 },
                Value { name: "largest bubble", unit: "millimetres", rest: 5.0, least: 0.05, most: 100.0 },
                Value { name: "size spread", unit: "", rest: 1.5, least: 0.0, most: 6.0 },
                Value { name: "rise", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
                Value { name: "depth", unit: "", rest: 0.5, least: 0.0, most: 1.0 },
                Value { name: "bubble", unit: "millimetres", rest: 3.0, least: 0.05, most: 100.0 },
            ],
            Kind::Blast => &[
                Value { name: "duration", unit: "milliseconds", rest: 1.0, least: 0.001, most: 10_000.0 },
                Value { name: "falls", unit: "", rest: 1.0, least: 0.05, most: 20.0 },
                Value { name: "shock", unit: "", rest: 0.0, least: 0.0, most: 1.0 },
            ],
            Kind::Wind => &[
                Value { name: "speed", unit: "metres a second", rest: 12.0, least: 0.0, most: 1000.0 },
                Value { name: "opening size", unit: "millimetres", rest: 10.0, least: 0.01, most: 10_000.0 },
                Value { name: "tone", unit: "", rest: 0.0, least: 0.0, most: 1.0 },
                Value { name: "gusts", unit: "", rest: 0.2, least: 0.0, most: 1.0 },
                Value { name: "gust rate", unit: "Hz", rest: 3.0, least: 0.05, most: 50.0 },
                Value { name: "loudness growth", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
                Value { name: "reference speed", unit: "metres a second", rest: 10.0, least: 0.01, most: 1000.0 },
            ],
            Kind::Engine => &[
                Value { name: "rotation speed", unit: "a second", rest: 15.0, least: 0.0, most: 400.0 },
                Value { name: "throttle", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
                Value { name: "pipe length", unit: "centimetres", rest: 150.0, least: 5.0, most: 2000.0 },
                Value { name: "muffling", unit: "", rest: 0.5, least: 0.0, most: 1.0 },
                Value { name: "variation", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
                Value { name: "uneven firing", unit: "", rest: 0.2, least: 0.0, most: 1.0 },
                Value { name: "mechanical noise", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
                Value { name: "loudness growth", unit: "", rest: 0.3, least: 0.0, most: 1.0 },
            ],
        }
    }

    /// Value `value` of it, the four every part has among them; nothing for one it has not.
    pub fn value(self, value: usize) -> Option<Value> {
        match value {
            LEVEL => Some(Value { name: "level", unit: "dB", rest: 0.0, least: -120.0, most: 60.0 }),
            AZIMUTH => Some(Value { name: "direction", unit: "degrees", rest: 0.0, least: -360.0, most: 360.0 }),
            ELEVATION => Some(Value { name: "elevation", unit: "degrees", rest: 0.0, least: -90.0, most: 90.0 }),
            DISTANCE => Some(Value { name: "distance", unit: "metres", rest: 2.0, least: 0.0, most: 100.0 }),
            own => self.values().get(own - OWN).copied(),
        }
    }

    /// Every value of it where nothing says: no louder or quieter, ahead, level, 2 m off, and
    /// its own.
    pub fn rests(self) -> [f64; VALUES] {
        let mut values = [0.0; VALUES];
        values[DISTANCE] = 2.0;
        for (k, value) in self.values().iter().enumerate() {
            values[OWN + k] = value.rest;
        }
        values
    }
}

/// How a value goes from one point to the next that sets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Curve {
    /// There until the next.
    Held,
    Straight,
    /// Even in ratio, as a pitch or a pace is heard to go evenly; straight where either end is
    /// not above nothing.
    Ratio,
    /// Slow away and slow to arrive.
    Eased,
}

impl Curve {
    /// The value `share` of the way from `from` to `to`.
    pub fn at(self, from: f64, to: f64, share: f64) -> f64 {
        let t = share.clamp(0.0, 1.0);
        match self {
            Curve::Held => from,
            Curve::Straight => from + (to - from) * t,
            Curve::Ratio if from > 0.0 && to > 0.0 => from * libm::pow(to / from, t),
            Curve::Ratio => from + (to - from) * t,
            Curve::Eased => from + (to - from) * t * t * (3.0 - 2.0 * t),
        }
    }
}

/// How a script goes round once it has a length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Loop {
    /// Once, from its start to its length.
    #[default]
    Off,
    /// From its start to its length, over and over.
    Forward,
    /// From its length to its start, over and over.
    Backward,
    /// From its start to its length and back again.
    BackAndForth,
}

/// When a script that goes round ends.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Ends {
    /// At the end of the pass its key is released in.
    #[default]
    PassReleased,
    /// As its key is released.
    Released,
    /// After so many passes, a way back counted as one.
    Passes(u32),
    /// After so many seconds.
    Time(f64),
}

/// How a script goes round, when that ends, and whether every pass has the same chances as the
/// first or goes on with new ones.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Looping {
    pub mode: Loop,
    pub ends: Ends,
    pub same: bool,
}

/// How long what goes on by its values takes to stop once a script has ended, in seconds.
const STOPS_OVER: f64 = 0.05;

/// A stretch of one pass of a script that falls within one reading of its values: the samples
/// it is, the sample its pass began at and how many samples the pass is, which way the pass
/// goes, and whether the pass begins with it.
#[derive(Clone, Copy)]
struct Pass {
    from: u64,
    until: u64,
    begin: u64,
    span: u64,
    backward: bool,
    fresh: bool,
}

/// What a point does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// Sets value `value` to `to`, going on from there by `curve`.
    Sets {
        value: usize,
        to: f64,
        curve: Curve,
    },
    Fires,
}

/// A point of a part's row: at so many seconds from the start, it does something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub time: f64,
    pub does: Does,
}

impl Point {
    pub fn sets(time: f64, value: usize, to: f64, curve: Curve) -> Self {
        Self { time, does: Does::Sets { value, to, curve } }
    }

    pub fn fires(time: f64) -> Self {
        Self { time, does: Does::Fires }
    }
}

/// What a part is made as.
#[derive(Clone, Debug, PartialEq)]
pub struct PartSpec {
    pub kind: Kind,
    /// Its body, for a kind that has one, and how it is tuned.
    pub build: Build,
    pub tuning: Tuning,
    /// What meets the body: what strikes it, rolls on it, or rubs it. Its material, its mass in
    /// kilograms, and its radius where it touches, in metres.
    pub meets: Material,
    pub mass: f64,
    pub radius: f64,
    /// Whether it is made as loud as any other part, and how much louder a faster blow is.
    pub even: bool,
    pub follows: f64,
    /// Whether it is in the scene's housing.
    pub housed: bool,
    /// For a motor, how many pushes a turn; and for an engine, how many cylinders.
    pub poles: u32,
    pub cylinders: u32,
    pub seed: u64,
    /// Its values where no point has set them.
    pub values: [f64; VALUES],
    /// Its row, in any order.
    pub row: Vec<Point>,
}

impl PartSpec {
    /// A part of `kind` as it is where nothing says, with no points.
    pub fn new(kind: Kind) -> Self {
        Self {
            kind,
            build: Build::default(),
            tuning: Tuning::default(),
            meets: Material::Steel,
            mass: 0.02,
            radius: 0.005,
            even: true,
            follows: 1.0,
            housed: false,
            poles: 12,
            cylinders: 4,
            seed: 1,
            values: kind.rests(),
            row: Vec::new(),
        }
    }
}

/// Where a scene is heard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// A room, the listener in it.
    Room { room: Room, listener: Listener },
    /// The open: ground of something, or none, and what stands about, or nothing.
    Open { ground: Option<Material>, standing: Option<Standing> },
}

impl Default for Place {
    /// The object-based kit's studio, a pair of cardioids a little back from its middle.
    fn default() -> Self {
        Place::Room {
            room: Room::default(),
            listener: Listener {
                place: [2.5, 1.2, 1.3],
                technique: crate::air::Technique::Ortf,
                ..Listener::default()
            },
        }
    }
}

/// What a scene is made as.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneSpec {
    pub parts: Vec<PartSpec>,
    /// The housing, if it has one: its build, its panels' tuning, and how it is set.
    pub housing: Option<(Build, Tuning, Housed)>,
    pub place: Place,
    /// How directions are said.
    pub bearings: Bearings,
    /// How long the script is, in seconds: it ends there, or goes round. A firing at or after
    /// it does not happen, and what goes on by its values stops. With none, the script is as
    /// long as its last point and nothing ends it.
    pub length: Option<f64>,
    /// How it goes round, where it has a length.
    pub looping: Looping,
}

impl Default for SceneSpec {
    fn default() -> Self {
        Self {
            parts: Vec::new(),
            housing: None,
            place: Place::default(),
            bearings: Bearings::Compass,
            length: None,
            looping: Looping::default(),
        }
    }
}

/// What makes a part's sound. Each is plain numbers, so a part keeps the one it was made with
/// and is begun again by taking it back.
#[derive(Clone, Copy)]
enum Maker {
    Struck,
    Dropped(Bounce),
    Ticking(Ticks),
    Crackling(Crackle),
    Rolling(Rolling),
    Rubbing(Rubbing),
    Motor(Motor),
    Liquid(Liquid),
    Blast(Blast),
    Wind(Wind),
    Engine(Engine),
}

/// A part as it is got ready: what its body is made of, what meets it, and what makes it even.
struct Ready {
    made: Option<Arc<Made>>,
    striker: Striker,
    evens: f32,
    /// For a motor made even, how loud it is through its body at every speed.
    loud: Option<Loudness>,
    /// The fastest its script has it go: the speed a motor or an engine is as loud as its
    /// level at.
    pivot: f64,
    /// What its push on its body is multiplied by for the housing's panels, where it is in
    /// one: so much that the panels give as much as its own body does.
    panel: f32,
}

/// The most a part's script has value `value` of it be: where it rests or where a point sets
/// it, whichever is most; and where that is nothing, as its kind rests.
fn most(spec: &PartSpec, value: usize) -> f64 {
    let most = most_said(spec, value);
    if most > 0.0 { most } else { spec.kind.rests()[value] }
}

/// As [`most`], and nothing where its script has it nothing throughout.
fn most_said(spec: &PartSpec, value: usize) -> f64 {
    let set = spec.row.iter().filter_map(|point| match point.does {
        Does::Sets { value: sets, to, .. } if sets == value && to.is_finite() => Some(to),
        _ => None,
    });
    set.fold(if spec.values[value].is_finite() { spec.values[value] } else { 0.0 }, f64::max)
}

/// The slowest a motor is made even at, as a share of the fastest its script has it go:
/// slower than that it is no louder made, and dies away as it runs down, as a motor does.
const EVEN_FROM: f64 = 0.25;

/// A scene got ready to be played: everything about it that is found once and is the same for
/// every voice that plays it, its bodies' modes and what makes each part even. Made off the
/// audio thread, where it allocates and measures; a [`Scene`] of it then takes only the memory
/// [`Scene::memory`] says.
pub struct Prepared {
    rate: f64,
    spec: SceneSpec,
    parts: Vec<Ready>,
    housing: Option<Arc<Made>>,
    length: f64,
}

impl Prepared {
    pub fn new(rate: f64, spec: &SceneSpec) -> Arc<Self> {
        // The housing's panels, for making what is in it as loud through them as it is itself.
        let panels = spec.housing.map(|(build, tuning, _)| Body::of(rate, Housing::made(&build), &tuning));
        let parts =
            spec.parts.iter().map(|part| Self::ready(rate, part, panels.as_ref().filter(|_| part.housed))).collect();
        let last = spec
            .parts
            .iter()
            .flat_map(|part| part.row.iter().map(|point| point.time))
            .filter(|time| time.is_finite())
            .fold(0.0, f64::max);
        let length = spec.length.filter(|length| length.is_finite()).unwrap_or(last);
        let housing = spec.housing.map(|(build, ..)| Housing::made(&build));
        Arc::new(Self { rate, spec: spec.clone(), parts, housing, length })
    }

    pub fn spec(&self) -> &SceneSpec {
        &self.spec
    }

    fn ready(rate: f64, spec: &PartSpec, panels: Option<&Body>) -> Ready {
        let meets = spec.meets.properties();
        let striker = Striker { mass: spec.mass, radius: spec.radius, material: meets };
        let made = spec.kind.has_body().then(|| Made::new(&spec.build));
        let body = made.as_ref().map(|made| {
            let mut struck = Struck::of(rate, Arc::clone(made), &spec.tuning, striker);
            struck.set(&spec.tuning, striker, spec.even);
            struck
        });
        let v = &spec.values;
        let pivot = most(spec, OWN);
        let mut loud = None;
        // How much of what its own body gives the panels would give for the same push; 1 where
        // either gives nothing.
        let beside = |own: f64, panels: f64| if own > 0.0 && panels > 0.0 { (own / panels) as f32 } else { 1.0 };
        let mut panel = 1.0;
        let evens = match (spec.kind, &body) {
            (Kind::Rolling, Some(body)) => {
                let mut rolling = Rolling::new(rate, spec.seed, &meets, &spec.build.material.properties());
                // Measured at a metre a second, with no flaw: half a second of it.
                rolling.set(&Going { speed: REFERENCE_SPEED, flaw: 0.0, ..going(v, spec) });
                rolling.forget();
                let force: Vec<f32> = (0..(0.5 * rate) as usize).map(|_| rolling.next()).collect();
                let gives = body.body.would_give(&force);
                if let Some(panels) = panels {
                    panel = beside(gives, panels.would_give(&force));
                }
                if gives > 0.0 && gives.is_finite() { (EVEN / gives) as f32 } else { 0.0 }
            }
            (Kind::Rubbing, Some(body)) => {
                let rubbed = rubbed(v);
                // About how loud: each letting go is a blow of what its spring pulled with,
                // some 2 ms long; held rigidly, the body sings as fast as it is rubbed.
                let about = if rubbed.stiffness > 0.0 {
                    body.body.loudness(0.002) * rubbed.grip * rubbed.press * 0.002
                } else {
                    body.body.sings_at(0.15)
                };
                // And how loud it is: three seconds of it on a body of its own, as it is made
                // or at a tenth of a metre a second where it is made still, and the loudest
                // half second of that, as a creak's jolts or a bowl coming up to its note are
                // not to be summed up otherwise. What gives a hundredth of what was looked for
                // neither creaks nor sings, and is left as quiet as it is.
                let mut own = Struck::of(rate, Arc::clone(made.as_ref().expect("it has a body")), &spec.tuning, striker);
                own.body.push_at(v[OWN + 7] as f32);
                let mut rubbing = Rubbing::new(rate, spec.seed);
                rubbing.set(&Rubbed { speed: if rubbed.speed != 0.0 { rubbed.speed } else { 0.1 }, ..rubbed });
                let half = (0.5 * rate) as usize;
                let played = (0..6)
                    .map(|_| (0..half).map(|_| f64::from(rubbing.next(&mut own.body, 0.0)).powi(2)).sum::<f64>())
                    .fold(0.0, f64::max);
                let played = (played / half as f64).sqrt();
                let loud = if played.is_finite() && played > 0.01 * about { played } else { about };
                if loud > 0.0 { (EVEN / loud) as f32 } else { 0.0 }
            }
            (Kind::Motor, Some(body)) => {
                // How loud it is through its body at every speed, for it to be made even by as
                // it goes ([`Part::read`]); here, at the fastest its script has it.
                let through = Loudness::of(rate, &turning(v, spec), &body.body.answers());
                if let Some(panels) = panels {
                    let panels = Loudness::of(rate, &turning(v, spec), &panels.answers());
                    panel = beside(through.at(pivot), panels.at(pivot));
                }
                let evens = through.evens(EVEN, pivot, pivot, 0.0);
                loud = Some(through);
                evens
            }
            (Kind::Liquid, _) => {
                let mut liquid = Liquid::new(rate, spec.seed);
                // Measured at the most its script has of it, bubbles a second and their size:
                // a boil that comes up by its points is as loud as its level at its height,
                // where measured as it began it was 20 dB over it. A trickle, where its script
                // has it still throughout.
                let flowing = flowing(v);
                let said = most_said(spec, OWN);
                let density = if said > 0.0 { said } else { 100.0 };
                liquid.set(&Flowing { density, most: most_said(spec, OWN + 2).max(flowing.most), ..flowing });
                liquid.evens(EVEN, BEGINNING)
            }
            (Kind::Wind, _) => EVEN as f32,
            (Kind::Engine, _) => {
                let mut engine = Engine::new(rate, spec.seed);
                engine.set(&running(v, spec, pivot));
                engine.evens(EVEN)
            }
            (_, Some(body)) => {
                // A blow: the panels are struck by it as its own body is.
                if let Some(panels) = panels {
                    let blow = striker.blow(&spec.build.material.properties(), REFERENCE_SPEED);
                    panel = beside(body.body.loudness(blow.contact), panels.loudness(blow.contact));
                }
                1.0
            }
            _ => 1.0,
        };
        if !spec.even {
            return Ready { made, striker, evens: 1.0, loud: None, pivot, panel: 1.0 };
        }
        Ready { made, striker, evens, loud, pivot, panel }
    }
}

/// A point as it plays: when, what it does, and whether it has fired.
#[derive(Clone, Copy, Debug)]
struct Live {
    time: f64,
    to: f64,
    /// The value it sets, or [`VALUES`] where it fires.
    value: usize,
    curve: Curve,
    fired: bool,
}

/// How many firings of one part may fall within one reading of its values; more wait for the
/// next.
const DUE: usize = 8;

/// A part as it plays.
struct Part {
    index: usize,
    maker: Maker,
    /// As it was made.
    made: Maker,
    body: Option<Struck>,
    evens: f32,
    panel: f32,
    /// How hard each of its blows is beside one alone, for blows that come so thick that they
    /// run together.
    thick: f64,
    /// Its row.
    points: Vec<Live>,
    /// Its values where no point has set them, and as they stand.
    base: [f64; VALUES],
    values: [f64; VALUES],
    /// The samples at which it is to fire, before the next reading.
    due: [u64; DUE],
    dues: usize,
    gain: f32,
    placed: f32,
    pitch: f64,
}

impl Part {
    /// It allocates its row, and nothing else.
    fn new(prepared: &Prepared, index: usize) -> Self {
        let rate = prepared.rate;
        let spec = &prepared.spec.parts[index];
        let ready = &prepared.parts[index];
        let meets = spec.meets.properties();
        let body = ready.made.as_ref().map(|made| {
            let mut struck = Struck::of(rate, Arc::clone(made), &spec.tuning, ready.striker);
            struck.set(&spec.tuning, ready.striker, spec.even);
            struck.follows = spec.follows;
            struck
        });
        let maker = match spec.kind {
            Kind::Struck => Maker::Struck,
            Kind::Dropped => Maker::Dropped(Bounce::new(rate, spec.seed)),
            Kind::Ticking => Maker::Ticking(Ticks::new(rate, spec.seed)),
            Kind::Crackling => Maker::Crackling(Crackle::new(rate, spec.seed)),
            Kind::Rolling => Maker::Rolling(Rolling::new(rate, spec.seed, &meets, &spec.build.material.properties())),
            Kind::Rubbing => Maker::Rubbing(Rubbing::new(rate, spec.seed)),
            Kind::Motor => Maker::Motor(Motor::new(rate, spec.seed)),
            Kind::Liquid => Maker::Liquid(Liquid::new(rate, spec.seed)),
            Kind::Blast => Maker::Blast(Blast::new(rate)),
            Kind::Wind => Maker::Wind(Wind::new(rate, spec.seed)),
            Kind::Engine => Maker::Engine(Engine::new(rate, spec.seed)),
        };
        let mut points = Vec::with_capacity(spec.row.len());
        for point in &spec.row {
            let (value, to, curve) = match point.does {
                Does::Sets { value, to, curve } => (value.min(VALUES - 1), to, curve),
                Does::Fires => (VALUES, 0.0, Curve::Held),
            };
            points.push(Live { time: point.time, to, value, curve, fired: false });
        }
        let mut part = Self {
            index,
            maker,
            made: maker,
            body,
            evens: ready.evens,
            panel: ready.panel,
            thick: 1.0,
            points,
            base: spec.values,
            values: spec.values,
            due: [0; DUE],
            dues: 0,
            gain: 1.0,
            placed: f32::NAN,
            pitch: 0.0,
        };
        part.restart(prepared);
        part
    }

    /// Puts it as it was made, at the start of its row. It allocates nothing.
    fn restart(&mut self, prepared: &Prepared) {
        let spec = &prepared.spec.parts[self.index];
        self.maker = self.made;
        if let Some(body) = &mut self.body {
            body.reset();
            if let Maker::Rubbing(..) = self.maker {
                body.body.push_at(self.base[OWN + 7] as f32);
            }
        }
        for point in &mut self.points {
            point.fired = false;
        }
        self.values = self.base;
        (self.dues, self.gain, self.placed) = (0, 1.0, f32::NAN);
        if self.pitch != 0.0 {
            if let Some(body) = &mut self.body {
                body.body.tune(&Tuning { pitch: spec.tuning.pitch + self.pitch, ..spec.tuning });
                body.body.forget();
            }
        }
    }

    /// Every body's pitch, in semitones beside its tuning's, from now.
    fn set_pitch(&mut self, prepared: &Prepared, semitones: f64) {
        if semitones == self.pitch || !semitones.is_finite() {
            return;
        }
        self.pitch = semitones;
        let spec = &prepared.spec.parts[self.index];
        if let Some(body) = &mut self.body {
            let place = if self.placed.is_nan() { spec.tuning.place } else { self.placed };
            body.body.tune(&Tuning { pitch: spec.tuning.pitch + semitones, place, ..spec.tuning });
        }
    }

    /// The same chances again as it was made with, and nothing else of it changed: for a pass
    /// that is to be as the first was.
    fn same_again(&mut self) {
        match (&mut self.maker, &self.made) {
            (Maker::Dropped(now), Maker::Dropped(made)) => now.chance = made.chance,
            (Maker::Ticking(now), Maker::Ticking(made)) => now.chance = made.chance,
            (Maker::Crackling(now), Maker::Crackling(made)) => now.chance = made.chance,
            (Maker::Rolling(now), Maker::Rolling(made)) => now.chance = made.chance,
            (Maker::Rubbing(now), Maker::Rubbing(made)) => now.chance = made.chance,
            (Maker::Motor(now), Maker::Motor(made)) => now.chance = made.chance,
            (Maker::Liquid(now), Maker::Liquid(made)) => now.chance = made.chance,
            (Maker::Wind(now), Maker::Wind(made)) => now.chance = made.chance,
            (Maker::Engine(now), Maker::Engine(made)) => now.chance = made.chance,
            _ => {}
        }
    }

    /// Reads its values as they are `seconds` into the script, sets what makes its sound by
    /// them, and finds what fires in `passes`, the stretches of the script this reading covers:
    /// one, or two where a pass ends within it, or none once the script has ended. `stops` is
    /// 1 until then, and after falls to 0, and what goes on by its values with it.
    fn read(&mut self, prepared: &Prepared, seconds: f64, passes: &[Pass], stops: f64) {
        let rate = prepared.rate;
        self.dues = 0;
        for pass in passes {
            if pass.fresh {
                for point in &mut self.points {
                    point.fired = false;
                }
                if prepared.spec.looping.same {
                    self.same_again();
                }
            }
            for point in &mut self.points {
                if point.value < VALUES || point.fired || self.dues >= DUE {
                    continue;
                }
                let time = if point.time.is_finite() { point.time.max(0.0) } else { 0.0 };
                let at = (time * rate).round() as u64;
                // At or after the script's length, it does not happen.
                if at >= pass.span {
                    continue;
                }
                let due = if pass.backward {
                    // Going back, the script's start is not come to twice.
                    if at == 0 || pass.span - at >= pass.until - pass.begin {
                        continue;
                    }
                    pass.begin + (pass.span - at)
                } else {
                    // By its sample, as it is due by its sample. By its time, one a hair
                    // under a reading's end, 0.01 s as a single-precision number is, was
                    // taken up a reading early, due at the first sample of the next, and
                    // forgotten as that reading began: it never fired.
                    if at >= pass.until - pass.begin {
                        continue;
                    }
                    pass.begin + at
                };
                point.fired = true;
                self.due[self.dues] = due.max(pass.from);
                self.dues += 1;
            }
        }
        // For each value, the latest point at or before now that sets it and the earliest after.
        let mut before: [Option<(f64, f64, Curve)>; VALUES] = [None; VALUES];
        let mut after: [Option<(f64, f64)>; VALUES] = [None; VALUES];
        for point in &self.points {
            let time = if point.time.is_finite() { point.time.max(0.0) } else { 0.0 };
            if point.value >= VALUES {
            } else if time <= seconds {
                if before[point.value].is_none_or(|(at, ..)| time >= at) {
                    before[point.value] = Some((time, point.to, point.curve));
                }
            } else if after[point.value].is_none_or(|(at, _)| time < at) {
                after[point.value] = Some((time, point.to));
            }
        }
        for value in 0..VALUES {
            self.values[value] = match (before[value], after[value]) {
                (None, _) => self.base[value],
                (Some((_, to, _)), None) => to,
                (Some((from_time, from, curve)), Some((to_time, to))) => {
                    let span = to_time - from_time;
                    curve.at(from, to, if span > 0.0 { (seconds - from_time) / span } else { 1.0 })
                }
            };
        }
        let mut v = self.values;
        self.gain = 10f64.powf(v[LEVEL].clamp(-120.0, 60.0) / 20.0) as f32;
        let spec = &prepared.spec.parts[self.index];
        // The script over, what drives a part that goes on comes down to nothing, and its body
        // rings on; moving air has no body, and is turned down.
        if stops < 1.0 && spec.kind.goes_on() {
            v[OWN] *= stops;
            if spec.kind == Kind::Wind {
                self.gain *= stops as f32;
            }
        }
        // Where a thing going along its body is, the body is pushed.
        let place = match self.maker {
            Maker::Rolling(..) => Some(v[OWN + 6] as f32),
            Maker::Rubbing(..) => Some(v[OWN + 7] as f32),
            _ => None,
        };
        if let (Some(place), Some(body)) = (place, &mut self.body) {
            if place != self.placed {
                self.placed = place;
                body.body.push_at(place);
            }
        }
        match &mut self.maker {
            Maker::Struck | Maker::Blast(_) => {}
            Maker::Dropped(bounce) => {
                (bounce.restitution, bounce.tumble, bounce.length) = (v[OWN + 1], v[OWN + 2], v[OWN + 3] * 0.01);
            }
            Maker::Ticking(ticks) => {
                (ticks.pace, ticks.speed, ticks.uneven) = (v[OWN], v[OWN + 1], v[OWN + 2]);
                (ticks.eccentric, ticks.alternate) = (v[OWN + 3], v[OWN + 4]);
            }
            Maker::Crackling(crackle) => {
                (crackle.density, crackle.least, crackle.most, crackle.exponent) =
                    (v[OWN], v[OWN + 1], v[OWN + 2], v[OWN + 3]);
                // A blow is even by its first five milliseconds. So many a second that they
                // run together within that are as loud together as the root of how many, and
                // each is made that much less: a hiss of five thousand a second was 14 dB over
                // a crackle of thirty.
                self.thick = if spec.even { 1.0 / (1.0 + v[OWN].clamp(0.0, 5000.0) * BEGINNING).sqrt() } else { 1.0 };
            }
            Maker::Rolling(rolling) => rolling.set(&going(&v, spec)),
            Maker::Rubbing(rubbing) => rubbing.set(&rubbed(&v)),
            Maker::Motor(motor) => {
                motor.set(&turning(&v, spec));
                // Even at whatever speed it goes, and louder as it goes faster as it is told.
                let ready = &prepared.parts[self.index];
                if let Some(loud) = &ready.loud {
                    // By its speed as its script has it, and not as it is brought to nothing
                    // when the script is over.
                    let turns = self.values[OWN].max(EVEN_FROM * ready.pivot);
                    self.evens = loud.evens(EVEN, turns, ready.pivot, v[OWN + 7]);
                }
            }
            Maker::Engine(engine) => engine.set(&running(&v, spec, prepared.parts[self.index].pivot)),
            Maker::Liquid(liquid) => liquid.set(&flowing(&v)),
            Maker::Wind(wind) => wind.set(&Blowing {
                speed: v[OWN],
                across: v[OWN + 1],
                tone: v[OWN + 2],
                gusts: v[OWN + 3],
                gust_pace: v[OWN + 4],
                steepness: v[OWN + 5],
                reference: v[OWN + 6],
            }),
        }
    }

    fn fire(&mut self, prepared: &Prepared) {
        let v = self.values;
        let spec = &prepared.spec.parts[self.index];
        match &mut self.maker {
            Maker::Struck => {
                if let Some(body) = &mut self.body {
                    let place = v[OWN + 1] as f32 - spec.tuning.place;
                    let wander = body.wander.max(1e-6);
                    body.hit(&Hit { speed: v[OWN], late: 0.0, place: place / wander, other: false }, 1.0);
                }
            }
            Maker::Dropped(bounce) => bounce.drop(v[OWN]),
            Maker::Ticking(ticks) => ticks.restart(),
            Maker::Rubbing(rubbing) => rubbing.forget(),
            Maker::Liquid(liquid) => liquid.bubble(v[OWN + 6] * 1e-3, 1.0),
            Maker::Blast(blast) => {
                let wave = if v[OWN + 2] >= 0.5 { Wave::Shock } else { Wave::Blast { falls: v[OWN + 1] } };
                let seconds = v[OWN] * 1e-3;
                let peak = if spec.even {
                    let begins = Blast::loudness(prepared.rate, wave, seconds, BEGINNING);
                    if begins > 0.0 { EVEN / begins } else { 0.0 }
                } else {
                    1.0
                };
                blast.fire(wave, peak, seconds, 0.0);
            }
            Maker::Crackling(_) | Maker::Rolling(..) | Maker::Motor(..) | Maker::Wind(_) | Maker::Engine(_) => {}
        }
    }

    /// Whether anything of it is still to come that silence does not show: a point not yet
    /// reached, a firing due, a thing in the air between bounces, a blow or a blast going on.
    fn pending(&self, seconds: f64) -> bool {
        self.points.iter().any(|point| if point.value >= VALUES { !point.fired } else { point.time > seconds })
            || self.live()
    }

    /// Whether anything of it that has begun is still going on that silence does not show: a
    /// firing due, a thing in the air between bounces, a blow or a blast.
    fn live(&self) -> bool {
        self.dues > 0
            || self.body.as_ref().is_some_and(|body| body.pulses.live())
            || match &self.maker {
                Maker::Dropped(bounce) => bounce.live(),
                Maker::Blast(blast) => blast.live(),
                _ => false,
            }
    }

    /// What it gives this sample, and what pushed its body, as the housing's panels are to be
    /// pushed by it.
    #[inline]
    fn next(&mut self, prepared: &Prepared, sample: u64) -> (f32, f32) {
        if self.dues > 0 {
            let mut k = 0;
            while k < self.dues {
                if self.due[k] <= sample {
                    self.dues -= 1;
                    self.due[k] = self.due[self.dues];
                    self.fire(prepared);
                } else {
                    k += 1;
                }
            }
        }
        let evens = self.evens;
        let (given, push) = match (&mut self.maker, &mut self.body) {
            (Maker::Struck, Some(body)) => body.hear_with(0.0),
            (Maker::Dropped(bounce), Some(body)) => {
                if let Some(hit) = bounce.next() {
                    body.hit(&hit, 1.0);
                }
                body.hear_with(0.0)
            }
            (Maker::Ticking(ticks), Some(body)) => {
                if let Some(hit) = ticks.next() {
                    body.hit(&hit, 1.0);
                }
                body.hear_with(0.0)
            }
            (Maker::Crackling(crackle), Some(body)) => {
                if let Some(hit) = crackle.next() {
                    body.hit(&hit, self.thick);
                }
                body.hear_with(0.0)
            }
            (Maker::Rolling(rolling), Some(body)) => {
                let push = rolling.next() * evens;
                if let Some(speed) = rolling.tapped() {
                    body.hit(&Hit { speed, late: 0.0, place: 0.0, other: false }, 1.0);
                }
                body.hear_with(push)
            }
            (Maker::Rubbing(rubbing), Some(body)) => {
                let blow = body.pulses.next();
                (rubbing.next(&mut body.body, blow) * evens, 0.0)
            }
            (Maker::Motor(motor), Some(body)) => body.hear_with(motor.next() * evens),
            (Maker::Liquid(liquid), _) => (liquid.next() * evens, 0.0),
            (Maker::Blast(blast), _) => (blast.next(), 0.0),
            (Maker::Wind(wind), _) => (wind.next() * evens, 0.0),
            (Maker::Engine(engine), _) => (engine.next() * evens, 0.0),
            _ => (0.0, 0.0),
        };
        (given * self.gain, push * self.gain * self.panel)
    }
}

fn going(v: &[f64; VALUES], spec: &PartSpec) -> Going {
    Going {
        speed: v[OWN],
        mass: spec.mass,
        radius: spec.radius,
        slip: v[OWN + 1],
        lumps: v[OWN + 2],
        patchy: v[OWN + 3],
        flaw: v[OWN + 4],
        press: v[OWN + 5],
    }
}

fn rubbed(v: &[f64; VALUES]) -> Rubbed {
    Rubbed {
        speed: v[OWN],
        press: v[OWN + 1],
        stiffness: v[OWN + 2],
        mass: v[OWN + 3] * 1e-3,
        grip: v[OWN + 4],
        sliding: 0.4,
        falls_over: v[OWN + 5],
        uneven: v[OWN + 6],
    }
}

fn turning(v: &[f64; VALUES], spec: &PartSpec) -> Turning {
    Turning {
        turns: v[OWN],
        poles: spec.poles,
        width: v[OWN + 1],
        uneven: v[OWN + 2],
        off_centre: v[OWN + 3],
        shudders_at: v[OWN + 4],
        rub: v[OWN + 5],
        flutter: v[OWN + 6],
    }
}

fn running(v: &[f64; VALUES], spec: &PartSpec, reference: f64) -> Running {
    Running {
        turns: v[OWN],
        cylinders: spec.cylinders,
        throttle: v[OWN + 1],
        pipe: v[OWN + 2] * 0.01,
        muffling: v[OWN + 3],
        uneven: v[OWN + 4],
        offbeat: v[OWN + 5],
        mechanical: v[OWN + 6],
        growth: v[OWN + 7],
        reference,
    }
}

fn flowing(v: &[f64; VALUES]) -> Flowing {
    Flowing {
        density: v[OWN],
        least: v[OWN + 1],
        most: v[OWN + 2],
        exponent: v[OWN + 3],
        rise: v[OWN + 4],
        depth: v[OWN + 5],
    }
}

/// The room, the listener, and what stands about outside, for a place.
fn placed(rate: f64, place: &Place) -> (Room, Listener, Option<Standing>) {
    let _ = rate;
    match *place {
        Place::Room { room, listener } => (room, listener, None),
        Place::Open { ground, standing } => {
            let mut surfaces = [None; 6];
            surfaces[0] = ground;
            let listener =
                Listener { place: [15.0, 15.0, 1.6], technique: crate::air::Technique::Ortf, ..Listener::default() };
            (Room { size: [30.0; 3], surfaces }, listener, standing)
        }
    }
}

/// A scene as it plays.
pub struct Scene {
    prepared: Arc<Prepared>,
    parts: Vec<Part>,
    housing: Option<Housing>,
    air: Air,
    room: Room,
    listener: Listener,
    outdoors: Option<Outdoors>,
    /// Which of the air's bodies each part is; one in the housing is the housing's.
    bodies: Vec<usize>,
    housed: usize,
    sample: u64,
    /// Its length, in seconds, as it stands; none where it was made with none.
    length: Option<f64>,
    /// The pass it is in: the sample it began at, how many samples it is, and which way it
    /// goes; and how many passes are done.
    begin: u64,
    span: u64,
    backward: bool,
    passes: u32,
    /// Whether its key has been released; the sample it ended at, where it has; and where in
    /// the script it stopped, in seconds.
    released: bool,
    ended: Option<u64>,
    stopped: f64,
    /// For a script that goes round for a time, the seconds, as they stand.
    loop_time: f64,
}

impl Scene {
    /// A scene of `spec`, got ready and made: it allocates and measures, not for the audio
    /// thread.
    pub fn new(rate: f64, spec: &SceneSpec) -> Self {
        Self::of(&Prepared::new(rate, spec))
    }

    /// How many of the air's bodies a scene has, the housing's among them.
    fn count(spec: &SceneSpec) -> usize {
        let apart = spec.parts.iter().filter(|part| !(part.housed && spec.housing.is_some())).count();
        apart + 1
    }

    /// The bytes [`Scene::of`] allocates.
    pub fn memory(prepared: &Prepared) -> usize {
        Self::memory_of(prepared.rate, &prepared.spec)
    }

    /// As [`Scene::memory`], of a scene not yet got ready.
    pub fn memory_of(rate: f64, spec: &SceneSpec) -> usize {
        let (_, _, standing) = placed(rate, &spec.place);
        spec.parts.len() * (size_of::<Part>() + size_of::<usize>())
            + spec.parts.iter().map(|part| part.row.len() * size_of::<Live>()).sum::<usize>()
            + Air::memory(rate, Self::count(spec))
            + if standing.is_some() { Outdoors::memory(rate) } else { 0 }
    }

    /// A scene of what is got ready already: it takes the memory [`Scene::memory`] says and
    /// frees nothing.
    pub fn of(prepared: &Arc<Prepared>) -> Self {
        let rate = prepared.rate;
        let spec = &prepared.spec;
        let (room, listener, standing) = placed(rate, &spec.place);
        let outdoors = standing.map(|standing| {
            let mut outdoors = Outdoors::new(rate);
            outdoors.set(&standing, listener.facing, 11);
            outdoors
        });
        let has_housing = spec.housing.is_some();
        let housed = Self::count(spec) - 1;
        // A body of the air's for each part not in the housing, and one after them for the
        // housing.
        let mut bodies = Vec::with_capacity(spec.parts.len());
        let mut parts = Vec::with_capacity(spec.parts.len());
        let mut count = 0;
        for (index, part) in spec.parts.iter().enumerate() {
            if part.housed && has_housing {
                bodies.push(housed);
            } else {
                bodies.push(count);
                count += 1;
            }
            parts.push(Part::new(prepared, index));
        }
        let mut air = Air::new(rate, housed + 1);
        air.set_room(&room);
        air.set_listener(listener);
        let housing = match (&spec.housing, &prepared.housing) {
            (Some((_, tuning, housed)), Some(made)) => {
                let mut housing = Housing::of(rate, Arc::clone(made), tuning);
                housing.set(housed);
                Some(housing)
            }
            _ => None,
        };
        Self {
            prepared: Arc::clone(prepared),
            parts,
            housing,
            air,
            room,
            listener,
            outdoors,
            bodies,
            housed,
            sample: 0,
            length: spec.length.filter(|length| length.is_finite()),
            begin: 0,
            span: u64::MAX,
            backward: false,
            passes: 0,
            released: false,
            ended: None,
            stopped: 0.0,
            loop_time: match spec.looping.ends {
                Ends::Time(seconds) => seconds,
                _ => 0.0,
            },
        }
        .rewound()
    }

    fn rewound(mut self) -> Self {
        self.rewind();
        self
    }

    /// How it goes round: not at all with no length.
    fn mode(&self) -> Loop {
        if self.length.is_some() { self.prepared.spec.looping.mode } else { Loop::Off }
    }

    /// How many samples a pass is, by its length as it stands: two readings at the least.
    fn span_now(&self) -> u64 {
        match self.length {
            Some(length) => ((length.max(0.0) * self.prepared.rate).round() as u64).max(2 * EVERY),
            None => u64::MAX,
        }
    }

    /// Where in the script it is, in seconds, `along` samples into its pass.
    fn at(&self, along: u64) -> f64 {
        let along = if self.backward { self.span.saturating_sub(along) } else { along };
        along as f64 / self.prepared.rate
    }

    /// Puts its clock at the start of its first pass.
    fn rewind(&mut self) {
        (self.begin, self.passes, self.released, self.ended, self.stopped) = (0, 0, false, None, 0.0);
        self.backward = self.mode() == Loop::Backward;
        self.span = self.span_now();
    }

    /// The script is over, at sample `at`: it stops where it is.
    fn end(&mut self, at: u64) {
        self.stopped = self.at(at.saturating_sub(self.begin).min(self.span));
        self.ended = Some(at);
    }

    /// A pass is done, at sample `at`: the next begins there, or the script is over. Whether
    /// it goes on.
    fn turn(&mut self, at: u64) -> bool {
        let looping = self.prepared.spec.looping;
        let mode = self.mode();
        self.passes = self.passes.saturating_add(1);
        let over = match (mode, looping.ends) {
            (Loop::Off, _) => true,
            (_, Ends::Passes(passes)) => self.passes >= passes.max(1),
            (_, Ends::PassReleased) => self.released,
            _ => false,
        };
        if over {
            self.end(at);
            return false;
        }
        self.begin = at;
        self.backward = match mode {
            Loop::Backward => true,
            Loop::BackAndForth => !self.backward,
            _ => false,
        };
        self.span = self.span_now();
        true
    }

    /// Where the script is at this reading, in seconds; the stretches of it the reading
    /// covers, and how many; and how far what goes on has stopped, 1 while the script plays.
    fn clock(&mut self) -> (f64, [Pass; 2], usize, f64) {
        let rate = self.prepared.rate;
        let sample = self.sample;
        let none = Pass { from: 0, until: 0, begin: 0, span: 0, backward: false, fresh: false };
        if sample == 0 {
            // Its length as the first reading has it.
            self.span = self.span_now();
        }
        if self.ended.is_none() && self.mode() != Loop::Off {
            let over = match self.prepared.spec.looping.ends {
                Ends::Released => self.released,
                Ends::Time(_) => sample as f64 >= self.loop_time * rate,
                _ => false,
            };
            if over {
                self.end(sample);
            }
        }
        let mut fresh = false;
        if self.ended.is_none() && sample >= self.begin.saturating_add(self.span) {
            fresh = self.turn(sample);
        }
        if let Some(at) = self.ended {
            let stops = (1.0 - (sample - at) as f64 / (STOPS_OVER * rate).max(1.0)).max(0.0);
            return (self.stopped, [none; 2], 0, stops);
        }
        let seconds = self.at(sample - self.begin);
        let first =
            Pass { from: sample, until: sample + EVERY, begin: self.begin, span: self.span, backward: self.backward, fresh };
        let end = self.begin.saturating_add(self.span);
        if end >= sample + EVERY {
            return (seconds, [first, none], 1, 1.0);
        }
        // The pass ends within this reading, and the next begins there.
        let first = Pass { until: end, ..first };
        if !self.turn(end) {
            return (seconds, [first, none], 1, 1.0);
        }
        let second =
            Pass { from: end, until: sample + EVERY, begin: end, span: self.span, backward: self.backward, fresh: true };
        (seconds, [first, second], 2, 1.0)
    }

    /// Its length, in seconds, from its next pass; nothing to a scene made with none.
    #[inline]
    pub fn set_length(&mut self, seconds: f64) {
        if self.length.is_some() && seconds.is_finite() {
            self.length = Some(seconds);
        }
    }

    /// How long a script that goes round for a time does, in seconds, from now.
    #[inline]
    pub fn set_loop_time(&mut self, seconds: f64) {
        if seconds.is_finite() {
            self.loop_time = seconds;
        }
    }

    /// Its key has been released, which ends a script that goes round until then.
    pub fn release(&mut self) {
        self.released = true;
    }

    /// Whether the script is over: its one pass done, or its going round ended.
    pub fn ended(&self) -> bool {
        self.ended.is_some()
    }

    /// How many samples ago the script ended; 0 where it has not.
    pub fn since_end(&self) -> u64 {
        self.ended.map_or(0, |at| self.sample.saturating_sub(at))
    }

    /// How long it is as it was made, in seconds: its length, or with none, when its last point
    /// is.
    pub fn length(&self) -> f64 {
        self.prepared.length
    }

    /// Part `part`'s value `value` where no point has set it, from the next reading.
    #[inline]
    pub fn set_value(&mut self, part: usize, value: usize, to: f64) {
        if let Some(part) = self.parts.get_mut(part) {
            if value < VALUES && to.is_finite() {
                part.base[value] = to;
            }
        }
    }

    /// Moves point `point` of part `part`'s row: when it is, in seconds, and what it sets its
    /// value to, from the next reading. A point that has fired does not fire again for being
    /// moved.
    #[inline]
    pub fn set_point(&mut self, part: usize, point: usize, time: f64, to: f64) {
        if let Some(point) = self.parts.get_mut(part).and_then(|part| part.points.get_mut(point)) {
            if time.is_finite() {
                point.time = time;
            }
            if to.is_finite() {
                point.to = to;
            }
        }
    }

    /// Every body's pitch, in semitones beside its own tuning, from now.
    pub fn set_pitch(&mut self, semitones: f64) {
        for part in &mut self.parts {
            part.set_pitch(&self.prepared, semitones);
        }
    }

    /// Whether anything of it is still to come that silence does not show: a point not yet
    /// reached, a thing in the air between bounces, a blow or a blast going on. What goes on by
    /// its values alone, a wind, a motor, is not waited for: it is heard or it is not.
    pub fn pending(&self) -> bool {
        // With a length, all of the script is still to come until it is over.
        if self.length.is_some() {
            return self.ended.is_none() || self.parts.iter().any(Part::live);
        }
        let seconds = self.sample as f64 / self.prepared.rate;
        self.parts.iter().any(|part| part.pending(seconds))
    }

    /// Whether this sample is one its values are read at: what moves them is heard from here.
    #[inline]
    pub fn reads(&self) -> bool {
        self.sample % EVERY == 0
    }

    /// Begins it again from its start, everything in it as it was made but what has been set
    /// since: the same sound again. It allocates nothing, so a note may begin it on the audio
    /// thread.
    pub fn restart(&mut self) {
        for part in &mut self.parts {
            part.restart(&self.prepared);
        }
        if let Some(housing) = &mut self.housing {
            housing.forget();
        }
        self.air.forget();
        if let Some(outdoors) = &mut self.outdoors {
            outdoors.forget();
        }
        self.sample = 0;
        self.rewind();
    }

    /// What the microphones hear this sample, left and right.
    #[inline]
    pub fn next(&mut self) -> [f32; 2] {
        let reading = if self.sample % EVERY == 0 { Some(self.clock()) } else { None };
        let prepared = &*self.prepared;
        let has_housing = self.housing.is_some();
        if let Some((seconds, passes, count, stops)) = reading {
            let mut housing_at = None;
            for (part, body) in self.parts.iter_mut().zip(&self.bodies) {
                part.read(prepared, seconds, &passes[..count], stops);
                let v = &part.values;
                let place = towards(
                    self.listener.place,
                    self.listener.facing,
                    prepared.spec.bearings,
                    v[AZIMUTH],
                    v[ELEVATION],
                    v[DISTANCE],
                );
                if has_housing && *body == self.housed {
                    // The housing is where the first part in it is.
                    housing_at.get_or_insert(place);
                } else {
                    self.air.place(*body, place, true, &self.room);
                }
            }
            if let Some(place) = housing_at {
                self.air.place(self.housed, place, true, &self.room);
            }
        }
        let (mut pushed, mut inside, mut all) = (0.0f32, 0.0f32, 0.0f32);
        for (part, body) in self.parts.iter_mut().zip(&self.bodies) {
            let (given, push) = part.next(prepared, self.sample);
            if has_housing && *body == self.housed {
                pushed += push;
                inside += given;
            } else {
                self.air.give(*body, given);
                all += given;
            }
        }
        if let Some(housing) = &mut self.housing {
            let given = housing.hear(pushed, inside);
            self.air.give(self.housed, given);
            all += given;
        }
        let mut heard = self.air.hear();
        if let Some(outdoors) = &mut self.outdoors {
            let back = outdoors.hear(all);
            heard = [heard[0] + back[0], heard[1] + back[1]];
        }
        self.sample += 1;
        heard
    }

    /// The highest it goes on either side, played from its start for its length and `after`
    /// seconds more, and then begun again: for the one gain that keeps it under a ceiling,
    /// the ceiling over this. Not for the audio thread.
    pub fn loudest(&mut self, after: f64) -> f32 {
        self.restart();
        let after = if after.is_finite() { after.clamp(0.0, 60.0) } else { 0.0 };
        let samples = ((self.prepared.length + after) * self.prepared.rate) as u64;
        let mut loudest = 0.0f32;
        for _ in 0..samples {
            let heard = self.next();
            loudest = loudest.max(heard[0].abs()).max(heard[1].abs());
        }
        self.restart();
        loudest
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Shape;

    const RATE: f64 = 48_000.0;

    fn play(scene: &mut Scene, seconds: f64) -> Vec<[f32; 2]> {
        (0..(seconds * RATE) as usize).map(|_| scene.next()).collect()
    }

    fn rms(piece: &[[f32; 2]]) -> f64 {
        let power: f64 = piece.iter().map(|x| f64::from(x[0]).powi(2) + f64::from(x[1]).powi(2)).sum();
        (power / (2 * piece.len()) as f64).sqrt()
    }

    /// A board struck at half a second and again, harder, at one.
    fn knocks() -> SceneSpec {
        let mut board = PartSpec::new(Kind::Struck);
        board.build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.4, thickness: 0.018, modes: 16 };
        board.row = vec![Point::fires(1.0), Point::fires(0.5), Point::sets(0.75, OWN, 3.0, Curve::Held)];
        SceneSpec { parts: vec![board], ..SceneSpec::default() }
    }

    #[test]
    fn every_kind_s_values_are_named_and_fit() {
        for kind in Kind::ALL {
            assert!(OWN + kind.values().len() <= VALUES, "{}", kind.name());
            assert!(Kind::ALL.iter().filter(|other| other.name() == kind.name()).count() == 1);
            let names: Vec<&str> = kind.values().iter().map(|value| value.name).collect();
            assert!(kind.values().iter().all(|value| (value.least..=value.most).contains(&value.rest)));
            assert!((0..names.len()).all(|k| !names[..k].contains(&names[k])), "{}", kind.name());
        }
    }

    #[test]
    fn a_curve_goes_from_one_point_to_the_next_as_it_says() {
        assert_eq!(Curve::Held.at(2.0, 8.0, 0.9), 2.0);
        assert_eq!(Curve::Straight.at(2.0, 8.0, 0.5), 5.0);
        assert!((Curve::Ratio.at(2.0, 8.0, 0.5) - 4.0).abs() < 1e-12);
        assert_eq!(Curve::Ratio.at(0.0, 8.0, 0.5), 4.0);
        assert_eq!(Curve::Eased.at(2.0, 8.0, 0.5), 5.0);
        assert!(Curve::Eased.at(2.0, 8.0, 0.1) < Curve::Straight.at(2.0, 8.0, 0.1));
        for curve in [Curve::Straight, Curve::Ratio, Curve::Eased] {
            assert!((curve.at(2.0, 8.0, 0.0) - 2.0).abs() < 1e-12 && (curve.at(2.0, 8.0, 1.0) - 8.0).abs() < 1e-12);
        }
    }

    #[test]
    fn points_fire_at_their_times_in_whatever_order_they_are_given() {
        let mut scene = Scene::new(RATE, &knocks());
        let out = play(&mut scene, 2.0);
        assert_eq!(rms(&out[..23_000]), 0.0, "nothing before the first knock");
        // Each knock is heard a little after it is given, by the 2 m between.
        let (first, second) = (rms(&out[24_000..36_000]), rms(&out[48_000..60_000]));
        assert!(first > 1e-4 && second > 1e-4);
        // The second is struck at 3 m/s where the first was at 1: louder.
        assert!(second > 1.5 * first, "{first} then {second}");
        assert_eq!(scene.length(), 1.0);
    }

    #[test]
    fn a_point_a_hair_under_a_reading_s_end_still_fires() {
        // 0.01 s is 480 samples, the first of a reading; as a single-precision number, which is
        // how the kit has it, it is a little under that.
        for time in [f64::from(0.01f32), 0.01, f64::from(0.76f32), 479.6 / RATE, 480.4 / RATE] {
            let mut spec = knocks();
            spec.parts[0].row = vec![Point::fires(time)];
            let out = play(&mut Scene::new(RATE, &spec), 1.0);
            assert!(rms(&out) > 1e-4, "a knock at {time} s is not heard");
        }
    }

    #[test]
    fn a_scene_is_the_same_every_time_and_begun_again() {
        let mut spec = knocks();
        let mut ball = PartSpec::new(Kind::Rolling);
        ball.build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
        (ball.mass, ball.radius, ball.seed) = (0.263, 0.02, 7);
        ball.values[OWN + 4] = 0.5;
        ball.row = vec![
            Point::sets(0.0, OWN, 0.0, Curve::Straight),
            Point::sets(0.2, OWN, 1.2, Curve::Eased),
            Point::sets(1.5, OWN, 0.0, Curve::Held),
            Point::sets(0.0, AZIMUTH, -40.0, Curve::Straight),
            Point::sets(1.5, AZIMUTH, 40.0, Curve::Held),
            Point::sets(0.0, OWN + 6, 0.1, Curve::Straight),
            Point::sets(1.5, OWN + 6, 0.9, Curve::Held),
        ];
        spec.parts.push(ball);
        let mut scene = Scene::new(RATE, &spec);
        let once = play(&mut scene, 2.0);
        scene.restart();
        assert_eq!(once, play(&mut scene, 2.0));
        assert_eq!(once, play(&mut Scene::new(RATE, &spec), 2.0));
        assert!(once.iter().all(|x| x[0].is_finite() && x[1].is_finite()));
        // The ball goes from the left to the right.
        let side = |piece: &[[f32; 2]], side: usize| piece.iter().map(|x| f64::from(x[side]).powi(2)).sum::<f64>();
        assert!(side(&once[12_000..22_000], 0) > side(&once[12_000..22_000], 1));
        assert!(side(&once[60_000..70_000], 1) > side(&once[60_000..70_000], 0));
    }

    /// The samples at which a knock begins: where it comes within a third of the loudest
    /// there is, having been under that for 50 ms, so that what comes back off a wall is
    /// not counted.
    fn onsets(out: &[[f32; 2]]) -> Vec<usize> {
        let peak = out.iter().fold(0.0f32, |m, x| m.max(x[0].abs()));
        let mut onsets = Vec::new();
        let mut quiet = usize::MAX;
        for (n, x) in out.iter().enumerate() {
            if x[0].abs() > peak / 3.0 {
                if quiet >= 2400 {
                    onsets.push(n);
                }
                quiet = 0;
            } else {
                quiet = quiet.saturating_add(1);
            }
        }
        onsets
    }

    /// A felt-quiet board, so each knock dies well within a quarter of a second, in the open
    /// with no ground, so nothing comes back; knocked 0.1 s into the script.
    fn knock(length: f64, looping: Looping) -> SceneSpec {
        let mut board = PartSpec::new(Kind::Struck);
        board.build = Build { shape: Shape::Bar, material: Material::Oak, size: 0.1, thickness: 0.01, modes: 4 };
        board.tuning.held = 200.0;
        board.values[DISTANCE] = 0.0;
        board.row = vec![Point::fires(0.1), Point::fires(5.0)];
        SceneSpec {
            parts: vec![board],
            place: Place::Open { ground: None, standing: None },
            length: Some(length),
            looping,
            ..SceneSpec::default()
        }
    }

    #[test]
    fn a_script_with_a_length_ends_there_and_what_is_after_does_not_happen() {
        let mut scene = Scene::new(RATE, &knock(0.5, Looping::default()));
        let out = play(&mut scene, 6.0);
        assert_eq!(onsets(&out).len(), 1, "the knock at 5 s is after the end");
        assert!(scene.ended() && !scene.pending());
        assert_eq!(scene.since_end(), (5.5 * RATE) as u64);
        // And one with no length is as it ever was: both knocks.
        let mut spec = knock(0.5, Looping::default());
        spec.length = None;
        let mut scene = Scene::new(RATE, &spec);
        assert_eq!(onsets(&play(&mut scene, 6.0)).len(), 2);
        assert!(!scene.ended());
    }

    #[test]
    fn a_script_goes_round_forward_backward_and_back_and_forth() {
        let at = |mode: Loop| {
            let looping = Looping { mode, ends: Ends::Passes(4), same: false };
            let mut scene = Scene::new(RATE, &knock(0.5, looping));
            let out = play(&mut scene, 3.0);
            assert!(scene.ended(), "{mode:?}");
            onsets(&out).iter().map(|n| (*n as f64 / RATE * 100.0).round() / 100.0).collect::<Vec<f64>>()
        };
        // The knock is 0.1 s into each pass of 0.5 s; backward, 0.4 s into it.
        assert_eq!(at(Loop::Forward), [0.1, 0.6, 1.1, 1.6]);
        assert_eq!(at(Loop::Backward), [0.4, 0.9, 1.4, 1.9]);
        assert_eq!(at(Loop::BackAndForth), [0.1, 0.9, 1.1, 1.9]);
    }

    #[test]
    fn a_pass_is_as_long_as_the_length_to_the_sample_whatever_the_readings() {
        // 0.25 s and 5 samples: no whole number of readings.
        let length = 0.25 + 5.0 / RATE;
        let looping = Looping { mode: Loop::Forward, ends: Ends::Passes(5), same: false };
        let mut scene = Scene::new(RATE, &knock(length, looping));
        let onsets = onsets(&play(&mut scene, 2.0));
        assert_eq!(onsets.len(), 5);
        assert!(onsets.windows(2).all(|pair| pair[1] - pair[0] == 12_005), "{onsets:?}");
    }

    #[test]
    fn going_round_ends_by_the_key_by_the_pass_or_by_the_clock() {
        let played = |ends: Ends, release: Option<f64>| {
            let looping = Looping { mode: Loop::Forward, ends, same: false };
            let mut scene = Scene::new(RATE, &knock(0.5, looping));
            let mut out = Vec::new();
            for n in 0..(4.0 * RATE) as usize {
                if release.is_some_and(|at| n == (at * RATE) as usize) {
                    scene.release();
                }
                out.push(scene.next());
            }
            (onsets(&out).len(), scene.ended())
        };
        // Held, it goes round for good.
        assert_eq!(played(Ends::PassReleased, None), (8, false));
        // Released at 1.05 s: the pass it is in is played out, with its knock at 1.1 s.
        assert_eq!(played(Ends::PassReleased, Some(1.05)), (3, true));
        // Or it ends there, and that knock does not come.
        assert_eq!(played(Ends::Released, Some(1.05)), (2, true));
        assert_eq!(played(Ends::Time(1.7), None), (4, true));
        // The key does nothing to a script that ends by its count.
        assert_eq!(played(Ends::Passes(2), Some(0.2)), (2, true));
    }

    #[test]
    fn every_pass_has_the_first_one_s_chances_or_new_ones_as_it_is_told() {
        let passes = |same: bool| {
            let mut fire = PartSpec::new(Kind::Crackling);
            fire.build = Build { shape: Shape::Bar, material: Material::Oak, size: 0.1, thickness: 0.01, modes: 4 };
            fire.tuning.held = 400.0;
            fire.values[DISTANCE] = 0.0;
            fire.values[OWN] = 40.0;
            let looping = Looping { mode: Loop::Forward, ends: Ends::Passes(3), same };
            let spec = SceneSpec {
                parts: vec![fire],
                place: Place::Open { ground: None, standing: None },
                length: Some(0.5),
                looping,
                ..SceneSpec::default()
            };
            let out = play(&mut Scene::new(RATE, &spec), 1.5);
            // How unlike the third pass is to the second, beside how loud they are.
            let unlike: f64 =
                (24_000..48_000).map(|n| f64::from(out[n][0] - out[n + 24_000][0]).powi(2)).sum::<f64>().sqrt();
            let loud: f64 = (24_000..48_000).map(|n| f64::from(out[n][0]).powi(2)).sum::<f64>().sqrt();
            assert!(loud > 0.0);
            unlike / loud
        };
        assert!(passes(true) < 0.05, "{}", passes(true));
        assert!(passes(false) > 0.5, "{}", passes(false));
    }

    #[test]
    fn what_goes_on_stops_when_the_script_is_over_and_its_body_rings_out() {
        for kind in Kind::ALL.iter().filter(|kind| kind.goes_on()) {
            let mut part = PartSpec::new(*kind);
            part.build = Build { shape: Shape::Bar, material: Material::Oak, size: 0.2, thickness: 0.01, modes: 8 };
            part.values[DISTANCE] = 0.0;
            let spec = SceneSpec {
                parts: vec![part],
                place: Place::Open { ground: None, standing: None },
                length: Some(0.5),
                ..SceneSpec::default()
            };
            let out = play(&mut Scene::new(RATE, &spec), 4.0);
            assert!(rms(&out[..24_000]) > 1e-5, "{} sounds as it is made", kind.name());
            assert!(rms(&out[144_000..]) < 1e-6, "{} has stopped: {}", kind.name(), rms(&out[144_000..]));
        }
    }

    #[test]
    fn its_loudest_is_found_before_it_is_played_and_one_gain_holds_it() {
        let mut scene = Scene::new(RATE, &knocks());
        let loudest = scene.loudest(1.0);
        let out = play(&mut scene, 2.0);
        let heard = out.iter().fold(0.0f32, |m, x| m.max(x[0].abs()).max(x[1].abs()));
        assert_eq!(loudest, heard);
        assert!(loudest > 0.0);
    }

    #[test]
    fn every_kind_plays_and_gives_only_numbers_housed_or_not_indoors_or_out() {
        for housed in [false, true] {
            for open in [false, true] {
                let parts: Vec<PartSpec> = Kind::ALL
                    .iter()
                    .map(|kind| {
                        let mut part = PartSpec::new(*kind);
                        part.housed = housed;
                        // Something of each going on, and fired twice.
                        part.values[OWN] = match kind {
                            Kind::Ticking => 20.0,
                            Kind::Crackling | Kind::Liquid => 50.0,
                            Kind::Rolling => 0.5,
                            Kind::Rubbing => 0.1,
                            Kind::Motor => 60.0,
                            Kind::Wind => 12.0,
                            _ => part.values[OWN],
                        };
                        part.row =
                            vec![Point::fires(0.1), Point::fires(0.3), Point::sets(0.2, LEVEL, -6.0, Curve::Eased)];
                        part
                    })
                    .collect();
                let place = if open {
                    Place::Open { ground: Some(Material::Carpet), standing: Some(Standing::default()) }
                } else {
                    Place::default()
                };
                let housing = housed.then(|| (Build::default(), Tuning::default(), Housed::default()));
                let mut scene =
                    Scene::new(RATE, &SceneSpec { parts, housing, place, bearings: Bearings::Circle, ..SceneSpec::default() });
                let out = play(&mut scene, 1.0);
                assert!(out.iter().all(|x| x[0].is_finite() && x[1].is_finite()), "housed {housed}, open {open}");
                assert!(rms(&out) > 1e-5 && rms(&out) < 1.0, "housed {housed}, open {open}: {}", rms(&out));
            }
        }
    }
}
