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
use super::body::{BEGINNING, Build, Tuning};
use super::events::{Bounce, Crackle, Hit, Ticks};
use super::housing::{Housed, Housing};
use super::liquid::{Flowing, Liquid};
use super::motor::{Motor, Turning};
use super::outdoors::{Outdoors, Standing};
use super::roll::{Going, Rolling};
use super::rub::{Rubbed, Rubbing};
use super::wind::{Blowing, Wind};
use super::{Bearings, EVEN, Struck, towards};
use crate::air::{Air, Listener, Room};
use crate::material::Material;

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
}

impl Kind {
    pub const ALL: [Kind; 10] = [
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
        }
    }

    /// Whether it happens in a body.
    pub fn has_body(self) -> bool {
        !matches!(self, Kind::Liquid | Kind::Blast | Kind::Wind)
    }

    /// Whether firing it does anything.
    pub fn fires(self) -> bool {
        !matches!(self, Kind::Crackling | Kind::Rolling | Kind::Motor | Kind::Wind)
    }

    /// Its own values, from [`OWN`] on: each one's name, with its unit, and what it is where
    /// nothing says.
    pub fn values(self) -> &'static [(&'static str, f64)] {
        match self {
            Kind::Struck => &[("speed, metres a second", 1.0), ("place, 0 to 1", 0.37)],
            Kind::Dropped => {
                &[("height, metres", 1.0), ("bounce, 0 to 1", 0.6), ("tumble, 0 to 1", 0.0), ("length, centimetres", 5.0)]
            }
            Kind::Ticking => &[
                ("pace, hertz", 0.0),
                ("speed, metres a second", 1.0),
                ("uneven, 0 to 1", 0.1),
                ("eccentric, 0 to 1", 0.0),
                ("alternate, 0 to 1", 0.0),
            ],
            Kind::Crackling => &[
                ("density, a second", 0.0),
                ("least speed, metres a second", 0.05),
                ("most speed, metres a second", 2.0),
                ("exponent", 1.0),
            ],
            Kind::Rolling => &[
                ("speed, metres a second", 0.0),
                ("slip, 0 to 1", 0.0),
                ("lumps, 0 to 1", 0.15),
                ("patchy, 0 to 1", 0.3),
                ("flaw, 0 to 1", 0.0),
                ("press, times its weight", 1.0),
                ("place, 0 to 1", 0.37),
            ],
            Kind::Rubbing => &[
                ("speed, metres a second", 0.0),
                ("press, newtons", 10.0),
                ("stiffness, newtons a metre", 0.0),
                ("mass, grams", 50.0),
                ("grip", 0.5),
                ("friction falls over, metres a second", 0.25),
                ("uneven, 0 to 1", 0.3),
                ("place, 0 to 1", 0.11),
            ],
            Kind::Motor => &[
                ("turns, a second", 0.0),
                ("width, 0 to 1", 0.35),
                ("uneven, 0 to 1", 0.2),
                ("off centre, 0 to 1", 0.2),
                ("shudders at, turns a second", 50.0),
                ("rub, 0 to 1", 0.2),
            ],
            Kind::Liquid => &[
                ("density, a second", 0.0),
                ("least, millimetres", 0.5),
                ("most, millimetres", 5.0),
                ("exponent", 1.5),
                ("rise, 0 to 1", 0.3),
                ("depth, 0 to 1", 0.5),
                ("bubble, millimetres", 3.0),
            ],
            Kind::Blast => &[("length, milliseconds", 1.0), ("falls", 1.0), ("shock, 0 or 1", 0.0)],
            Kind::Wind => &[
                ("speed, metres a second", 0.0),
                ("across, millimetres", 10.0),
                ("tone, 0 to 1", 0.0),
                ("gusts, 0 to 1", 0.2),
                ("gust pace, hertz", 3.0),
                ("steepness, 0 to 1", 0.3),
                ("reference speed, metres a second", 10.0),
            ],
        }
    }

    /// Every value of it where nothing says: no louder or quieter, ahead, level, 2 m off, and
    /// its own.
    pub fn rests(self) -> [f64; VALUES] {
        let mut values = [0.0; VALUES];
        values[DISTANCE] = 2.0;
        for (k, (_, rest)) in self.values().iter().enumerate() {
            values[OWN + k] = *rest;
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

/// What a point does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// Sets value `value` to `to`, going on from there by `curve`.
    Sets { value: usize, to: f64, curve: Curve },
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
    /// For a motor, how many pushes a turn.
    pub poles: u32,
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
}

impl Default for SceneSpec {
    fn default() -> Self {
        Self { parts: Vec::new(), housing: None, place: Place::default(), bearings: Bearings::Compass }
    }
}

/// What makes a part's sound, with what makes it even where that is measured. Each is plain
/// numbers, so a part keeps the one it was made with and is begun again by taking it back.
#[derive(Clone, Copy)]
enum Maker {
    Struck,
    Dropped(Bounce),
    Ticking(Ticks),
    Crackling(Crackle),
    Rolling(Rolling, f32),
    Rubbing(Rubbing, f32),
    Motor(Motor, f32),
    Liquid(Liquid, f32),
    Blast(Blast),
    Wind(Wind),
}

/// One point's place among those that set a value: when, to what, and how it goes on.
#[derive(Clone, Copy, Debug)]
struct Set {
    time: f64,
    to: f64,
    curve: Curve,
}

/// A part as it plays.
struct Part {
    spec: PartSpec,
    maker: Maker,
    /// As it was made.
    made: Maker,
    body: Option<Struck>,
    /// The points that set each value, in time's order; where each value's row has got to;
    /// and the firings, in time's order, in samples, and where they have got to.
    sets: [Vec<Set>; VALUES],
    at: [usize; VALUES],
    fires: Vec<u64>,
    fired: usize,
    values: [f64; VALUES],
    gain: f32,
    placed: f32,
}

impl Part {
    fn new(rate: f64, spec: &PartSpec) -> Self {
        let meets = spec.meets.properties();
        let striker = Striker { mass: spec.mass, radius: spec.radius, material: meets };
        let mut body = spec.kind.has_body().then(|| {
            let mut struck = Struck::new(rate, &spec.build, &spec.tuning, striker);
            struck.set(&spec.tuning, striker, spec.even);
            struck.follows = spec.follows;
            struck
        });
        let v = &spec.values;
        let even = |measured: f32| if spec.even { measured } else { 1.0 };
        let maker = match spec.kind {
            Kind::Struck => Maker::Struck,
            Kind::Dropped => Maker::Dropped(Bounce::new(rate, spec.seed)),
            Kind::Ticking => Maker::Ticking(Ticks::new(rate, spec.seed)),
            Kind::Crackling => Maker::Crackling(Crackle::new(rate, spec.seed)),
            Kind::Rolling => {
                let rolling = Rolling::new(rate, spec.seed, &meets, &spec.build.material.properties());
                // Measured at a metre a second, with no flaw.
                let reference = Going { speed: 0.0, flaw: 0.0, ..going(v, spec) };
                let evens = body.as_ref().map_or(1.0, |b| b.evens_rolling(&rolling, &reference));
                Maker::Rolling(rolling, even(evens))
            }
            Kind::Rubbing => {
                let evens = body.as_ref().map_or(1.0, |b| {
                    let rubbed = rubbed(v);
                    let loud = if rubbed.stiffness > 0.0 {
                        // Each letting go is a blow of what its spring pulled with, some 2 ms long.
                        b.body.loudness(0.002) * rubbed.grip * rubbed.press * 0.002
                    } else {
                        b.body.sings_at(0.15)
                    };
                    if loud > 0.0 { (EVEN / loud) as f32 } else { 0.0 }
                });
                Maker::Rubbing(Rubbing::new(rate, spec.seed), even(evens))
            }
            Kind::Motor => {
                let motor = Motor::new(rate, spec.seed);
                let mut measured = motor;
                // Measured at a hundred turns a second, or faster where it is made faster.
                measured.set(&Turning { turns: v[OWN].max(100.0), ..turning(v, spec) });
                let evens = body.as_ref().map_or(1.0, |b| b.evens_push(|| measured.next()));
                Maker::Motor(motor, even(evens))
            }
            Kind::Liquid => {
                let mut liquid = Liquid::new(rate, spec.seed);
                // Measured as it is made, or as a trickle where it is made still.
                let flowing = flowing(v);
                liquid.set(&Flowing { density: if flowing.density > 0.0 { flowing.density } else { 100.0 }, ..flowing });
                let evens = liquid.evens(EVEN, BEGINNING);
                liquid.set(&flowing);
                Maker::Liquid(liquid, even(evens))
            }
            Kind::Blast => Maker::Blast(Blast::new(rate)),
            Kind::Wind => Maker::Wind(Wind::new(rate, spec.seed)),
        };
        if let (Some(body), Maker::Rubbing(..)) = (&mut body, &maker) {
            body.body.push_at(v[OWN + 7] as f32);
        }
        let mut sets: [Vec<Set>; VALUES] = std::array::from_fn(|_| Vec::new());
        let mut fires = Vec::new();
        for point in &spec.row {
            let time = if point.time.is_finite() { point.time.max(0.0) } else { 0.0 };
            match point.does {
                Does::Sets { value, to, curve } if value < VALUES && to.is_finite() => {
                    sets[value].push(Set { time, to, curve });
                }
                Does::Fires => fires.push((time * rate).round() as u64),
                _ => {}
            }
        }
        for row in &mut sets {
            row.sort_by(|a, b| a.time.total_cmp(&b.time));
        }
        fires.sort_unstable();
        Self {
            spec: spec.clone(),
            maker,
            made: maker,
            body,
            sets,
            at: [0; VALUES],
            fires,
            fired: 0,
            values: spec.values,
            gain: 1.0,
            placed: f32::NAN,
        }
    }

    /// Puts it as it was made, at the start of its row. It allocates nothing.
    fn restart(&mut self) {
        self.maker = self.made;
        if let Some(body) = &mut self.body {
            body.reset();
            if let Maker::Rubbing(..) = self.maker {
                body.body.push_at(self.spec.values[OWN + 7] as f32);
            }
        }
        (self.at, self.fired, self.values) = ([0; VALUES], 0, self.spec.values);
        (self.gain, self.placed) = (1.0, f32::NAN);
    }

    /// Reads its values as they are at `seconds`, and sets what makes its sound by them.
    fn read(&mut self, seconds: f64) {
        for value in 0..VALUES {
            let row = &self.sets[value];
            if row.is_empty() {
                continue;
            }
            while self.at[value] < row.len() && row[self.at[value]].time <= seconds {
                self.at[value] += 1;
            }
            let next = self.at[value];
            self.values[value] = if next == 0 {
                self.spec.values[value]
            } else if next == row.len() {
                row[next - 1].to
            } else {
                let (from, to) = (row[next - 1], row[next]);
                let span = to.time - from.time;
                from.curve.at(from.to, to.to, if span > 0.0 { (seconds - from.time) / span } else { 1.0 })
            };
        }
        let v = self.values;
        self.gain = 10f64.powf(v[LEVEL].clamp(-120.0, 40.0) / 20.0) as f32;
        let spec = &self.spec;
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
            }
            Maker::Rolling(rolling, _) => rolling.set(&going(&v, spec)),
            Maker::Rubbing(rubbing, _) => rubbing.set(&rubbed(&v)),
            Maker::Motor(motor, _) => motor.set(&turning(&v, spec)),
            Maker::Liquid(liquid, _) => liquid.set(&flowing(&v)),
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

    fn fire(&mut self, rate: f64) {
        let v = self.values;
        match &mut self.maker {
            Maker::Struck => {
                if let Some(body) = &mut self.body {
                    let place = v[OWN + 1] as f32 - self.spec.tuning.place;
                    let wander = body.wander.max(1e-6);
                    body.hit(&Hit { speed: v[OWN], late: 0.0, place: place / wander, other: false }, 1.0);
                }
            }
            Maker::Dropped(bounce) => bounce.drop(v[OWN]),
            Maker::Ticking(ticks) => ticks.restart(),
            Maker::Rubbing(rubbing, _) => rubbing.forget(),
            Maker::Liquid(liquid, _) => liquid.bubble(v[OWN + 6] * 1e-3, 1.0),
            Maker::Blast(blast) => {
                let wave = if v[OWN + 2] >= 0.5 { Wave::Shock } else { Wave::Blast { falls: v[OWN + 1] } };
                let seconds = v[OWN] * 1e-3;
                let peak = if self.spec.even {
                    let begins = Blast::loudness(rate, wave, seconds, BEGINNING);
                    if begins > 0.0 { EVEN / begins } else { 0.0 }
                } else {
                    1.0
                };
                blast.fire(wave, peak, seconds, 0.0);
            }
            Maker::Crackling(_) | Maker::Rolling(..) | Maker::Motor(..) | Maker::Wind(_) => {}
        }
    }

    /// What it gives this sample, and what pushed its body.
    #[inline]
    fn next(&mut self, sample: u64, rate: f64) -> (f32, f32) {
        while self.fired < self.fires.len() && self.fires[self.fired] <= sample {
            self.fired += 1;
            self.fire(rate);
        }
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
                    body.hit(&hit, 1.0);
                }
                body.hear_with(0.0)
            }
            (Maker::Rolling(rolling, even), Some(body)) => {
                let push = rolling.next() * *even;
                if let Some(speed) = rolling.tapped() {
                    body.hit(&Hit { speed, late: 0.0, place: 0.0, other: false }, 1.0);
                }
                body.hear_with(push)
            }
            (Maker::Rubbing(rubbing, even), Some(body)) => {
                let blow = body.pulses.next();
                (rubbing.next(&mut body.body, blow) * *even, 0.0)
            }
            (Maker::Motor(motor, even), Some(body)) => body.hear_with(motor.next() * *even),
            (Maker::Liquid(liquid, even), _) => (liquid.next() * *even, 0.0),
            (Maker::Blast(blast), _) => (blast.next(), 0.0),
            (Maker::Wind(wind), _) => (wind.next() * EVEN as f32, 0.0),
            _ => (0.0, 0.0),
        };
        (given * self.gain, push * self.gain)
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

/// A scene as it plays.
pub struct Scene {
    rate: f64,
    spec: SceneSpec,
    parts: Vec<Part>,
    housing: Option<Housing>,
    air: Air,
    room: Room,
    listener: Listener,
    outdoors: Option<Outdoors>,
    /// Which of the air's bodies each part is; the housing's is the last.
    bodies: Vec<usize>,
    housed: usize,
    sample: u64,
    /// The longest any of its rows goes on, in seconds.
    length: f64,
}

impl Scene {
    /// It allocates, and measures what is to be made even: not for the audio thread.
    pub fn new(rate: f64, spec: &SceneSpec) -> Self {
        let (room, listener, outdoors) = match spec.place {
            Place::Room { room, listener } => (room, listener, None),
            Place::Open { ground, standing } => {
                let mut surfaces = [None; 6];
                surfaces[0] = ground;
                let listener = Listener {
                    place: [15.0, 15.0, 1.6],
                    technique: crate::air::Technique::Ortf,
                    ..Listener::default()
                };
                let outdoors = standing.map(|standing| {
                    let mut outdoors = Outdoors::new(rate);
                    outdoors.set(&standing, listener.facing, 11);
                    outdoors
                });
                (Room { size: [30.0; 3], surfaces }, listener, outdoors)
            }
        };
        let has_housing = spec.housing.is_some();
        // A body of the air's for each part not in the housing, and one after them for the
        // housing.
        let mut bodies = Vec::with_capacity(spec.parts.len());
        let mut count = 0;
        for part in &spec.parts {
            if !(part.housed && has_housing) {
                bodies.push(count);
                count += 1;
            } else {
                bodies.push(usize::MAX);
            }
        }
        let housed = count;
        let mut air = Air::new(rate, count + 1);
        air.set_room(&room);
        air.set_listener(listener);
        let length = spec
            .parts
            .iter()
            .flat_map(|part| part.row.iter().map(|point| point.time))
            .filter(|time| time.is_finite())
            .fold(0.0, f64::max);
        Self {
            rate,
            spec: spec.clone(),
            parts: spec.parts.iter().map(|part| Part::new(rate, part)).collect(),
            housing: spec.housing.map(|(build, tuning, housed)| {
                let mut housing = Housing::new(rate, &build, &tuning);
                housing.set(&housed);
                housing
            }),
            air,
            room,
            listener,
            outdoors,
            bodies,
            housed,
            sample: 0,
            length,
        }
    }

    /// How long its rows go on, in seconds: when its last point is.
    pub fn length(&self) -> f64 {
        self.length
    }

    /// Begins it again from its start, everything in it as it was made: the same sound again.
    /// It allocates nothing, so a note may begin it on the audio thread.
    pub fn restart(&mut self) {
        for part in &mut self.parts {
            part.restart();
        }
        if let Some(housing) = &mut self.housing {
            housing.forget();
        }
        self.air.forget();
        if let Some(outdoors) = &mut self.outdoors {
            outdoors.forget();
        }
        self.sample = 0;
    }

    /// What the microphones hear this sample, left and right.
    #[inline]
    pub fn next(&mut self) -> [f32; 2] {
        let in_housing = |part: &Part, housing: &Option<Housing>| part.spec.housed && housing.is_some();
        if self.sample % EVERY == 0 {
            let seconds = self.sample as f64 / self.rate;
            let mut housing_at = None;
            for (part, body) in self.parts.iter_mut().zip(&self.bodies) {
                part.read(seconds);
                let v = &part.values;
                let place = towards(
                    self.listener.place,
                    self.listener.facing,
                    self.spec.bearings,
                    v[AZIMUTH],
                    v[ELEVATION],
                    v[DISTANCE],
                );
                if in_housing(part, &self.housing) {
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
            let (given, push) = part.next(self.sample, self.rate);
            if in_housing(part, &self.housing) {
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
        let samples = ((self.length + after) * self.rate) as u64;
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
            let names: Vec<&str> = kind.values().iter().map(|(name, _)| *name).collect();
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
                let mut scene = Scene::new(RATE, &SceneSpec { parts, housing, place, bearings: Bearings::Circle });
                let out = play(&mut scene, 1.0);
                assert!(out.iter().all(|x| x[0].is_finite() && x[1].is_finite()), "housed {housed}, open {open}");
                assert!(rms(&out) > 1e-5 && rms(&out) < 1.0, "housed {housed}, open {open}: {}", rms(&out));
            }
        }
    }
}
