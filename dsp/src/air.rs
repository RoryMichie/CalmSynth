//! What carries the object-based kit's bodies to the listener (docs/object-based-kit.md,
//! sections 5 to 7): the room, a pair of microphones, and the air between.
//!
//! Each body's pressure, at a metre, goes into a delay line of its own, and is read from it once
//! for each path to each microphone: straight, and off each closed surface by Allen and Berkley's
//! image sources of the first order, the body mirrored in the surface. A path is a delay of
//! distance / 343 seconds and a gain of 1 / distance, times the microphone's pattern toward where
//! the path arrives from and, off a surface, what the surface keeps of the sound: sqrt(1 - alpha)
//! of it, alpha its absorption, below about 800 Hz and above, by a one-pole between. A body
//! moving moves where its paths are read, so it is heard to go by, Doppler and all; the delays are
//! found every [`RETUNED_EVERY`](crate::world::RETUNED_EVERY) samples and slide there, and the
//! gains glide to theirs with a time of 10 ms, so that a path that comes or goes, as the
//! reflections do when a body leaves through an open wall, is never a step. A body taken away is
//! faded out by its paths before they are let go, and a new body's line is cleared, so that it
//! never sounds what the last body in its place gave.
//!
//! A body outside the room is heard through whatever face of the room is between: an open one
//! as nothing, a closed one by the mass law, the loss rising 6 dB an octave from 224 / (density
//! * thickness) hertz, which a one-pole is. It has no reflections, and fills the room's tail
//! only by what comes in through that face: S / (4 pi r^2 + 2 S) of its power, S the face's
//! area and r how far it is from it, through the same one-pole.
//!
//! Two things bend the air from what it is. The distance falloff, 1 as in air, scales all a
//! body gives by its distance from the listener to the power 1 - falloff, so that at 0 every body
//! is as loud as at a metre, near or far, its reflections and reverb beside it as they would be.
//! And the Doppler amount multiplies how a body's paths change, not how long they are: each tap's
//! delay is followed slowly, over about 0.3 s, and the delay heard is
//!
//! ```text
//! heard = delay + (amount - 1) * (delay - followed)
//! ```
//!
//! so a ball going by swoops as far again at 2, and not at all at 0, while the room keeps its
//! size.
//!
//! The room's tail is a network of eight delays (a Householder feedback, Jot's) fed by every
//! body, each delay falling as Sabine's formula has the room fall,
//!
//! ```text
//! decay = 0.161 * volume / (sum of area * absorption),   an open face absorbing all
//! ```
//!
//! below about a kilohertz and above, and as loud beside the direct sound as the diffuse field
//! is: 16 pi (1 - mean absorption) / (area * mean absorption) of it, in energy, at a metre. What
//! goes in is first spread by four allpasses in a row, Schroeder's diffusers, 1.3 to 7.1 ms,
//! so that a click goes in as a short dense burst and not as eight clicks coming back apart.

use crate::material::Material;
use crate::world::{RETUNED_EVERY, SURFACES, dot, length, sub, unit};

/// The longest path heard, in metres.
pub const LONGEST: f64 = 100.0;

const SOUND: f64 = 343.0;

/// Paths for each body: straight, and off each surface.
const PATHS: usize = 1 + SURFACES;

/// Taps for each body: a path to each microphone.
const TAPS: usize = 2 * PATHS;

/// The tail's delays.
const TAIL: usize = 8;

/// The longest delay of the tail, in seconds.
const TAIL_LONGEST: f64 = 0.25;

/// The diffusers before the tail: each allpass's delay, in seconds, and how much it feeds back.
const DIFFUSERS: [f64; 4] = [0.0013, 0.0029, 0.0047, 0.0071];
const DIFFUSION: f32 = 0.65;

/// A room: its width (east to west), depth (south to north), and height, in metres, and what each
/// surface is, or nothing where it is open: the floor, the ceiling, and the north, east, south,
/// and west walls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub size: [f64; 3],
    pub surfaces: [Option<Material>; SURFACES],
}

impl Default for Room {
    fn default() -> Self {
        Self {
            size: [5.0, 4.0, 3.0],
            // A studio: an oak floor, and walls and a ceiling of acoustic panels (Rory).
            surfaces: [
                Some(Material::Oak),
                Some(Material::AcousticPanel),
                Some(Material::AcousticPanel),
                Some(Material::AcousticPanel),
                Some(Material::AcousticPanel),
                Some(Material::AcousticPanel),
            ],
        }
    }
}

impl Room {
    /// The room with every number a number and within reason.
    pub fn sound(self) -> Self {
        Self { size: self.size.map(|x| if x.is_finite() { x.clamp(1.0, 30.0) } else { 4.0 }), ..self }
    }

    /// The axis a face is across, whether it is at the far end of it, and its inward normal.
    fn face(face: usize) -> (usize, bool, [f64; 3]) {
        match face {
            0 => (2, false, [0.0, 0.0, 1.0]),
            1 => (2, true, [0.0, 0.0, -1.0]),
            2 => (1, true, [0.0, -1.0, 0.0]),
            3 => (0, true, [-1.0, 0.0, 0.0]),
            4 => (1, false, [0.0, 1.0, 0.0]),
            _ => (0, false, [1.0, 0.0, 0.0]),
        }
    }

    /// How far `place` is inside the room from `face`, in metres; below 0 outside it.
    fn inside_by(&self, face: usize, place: [f64; 3]) -> f64 {
        let (axis, far, _) = Self::face(face);
        if far { self.size[axis] - place[axis] } else { place[axis] }
    }

    /// A closed face's way into the room, a unit vector, and how far `place` is inside the room
    /// from it; nothing for an open face.
    pub fn plane(&self, face: usize, place: [f64; 3]) -> Option<([f64; 3], f64)> {
        self.surfaces[face]?;
        let (_, _, inward) = Self::face(face);
        Some((inward, self.inside_by(face, place)))
    }

    /// The faces `place` is beyond, by their numbers: none where it is within the room.
    pub fn beyond(&self, place: [f64; 3]) -> impl Iterator<Item = usize> + '_ {
        (0..SURFACES).filter(move |&face| self.inside_by(face, place) < 0.0)
    }

    /// Whether `place` is within the room.
    pub fn holds(&self, place: [f64; 3]) -> bool {
        (0..SURFACES).all(|face| self.inside_by(face, place) >= 0.0)
    }

    /// The middle of a face.
    pub fn centre_of(&self, face: usize) -> [f64; 3] {
        let (axis, far, _) = Self::face(face);
        let mut centre = self.size.map(|x| x / 2.0);
        centre[axis] = if far { self.size[axis] } else { 0.0 };
        centre
    }

    /// For a sphere of `radius` at `place`, against closed face `face`: the normal from it toward
    /// the face and the gap between, from whichever side it is on; nothing where the face is open
    /// or the sphere is not near it.
    ///
    /// A body known to be `inside` the room is always on the inside of a closed face: one sunk
    /// past it is deep in it, and pushed back, and never on its far side to be pushed on through.
    pub fn against(&self, face: usize, place: [f64; 3], radius: f64, inside: bool) -> Option<([f64; 3], f64)> {
        self.surfaces[face]?;
        let (axis, _, inward) = Self::face(face);
        let by = self.inside_by(face, place);
        if by.abs() > radius + 1.0 && !(inside && by < 0.0) {
            return None;
        }
        if inside {
            for other in 0..3 {
                if other != axis && !(-radius..=self.size[other] + radius).contains(&place[other]) {
                    return None;
                }
            }
            return Some((inward.map(|x| -x), by - radius));
        }
        // Within the face's rectangle, the other two ways.
        for other in 0..3 {
            if other != axis && !(-radius..=self.size[other] + radius).contains(&place[other]) {
                return None;
            }
        }
        if by >= 0.0 { Some((inward.map(|x| -x), by - radius)) } else { Some((inward, -by - radius)) }
    }

    /// How far a sphere of `radius` at `place`, inside the room, goes along the unit `direction`
    /// before it meets a closed surface, in metres; nothing where it meets none.
    pub fn ahead(&self, place: [f64; 3], direction: [f64; 3], radius: f64) -> Option<f64> {
        let mut nearest: Option<f64> = None;
        for face in 0..SURFACES {
            if self.surfaces[face].is_none() {
                continue;
            }
            let (_, _, inward) = Self::face(face);
            // Moving toward the face is moving against its inward normal.
            let toward = -dot(direction, inward);
            if toward <= 1e-9 {
                continue;
            }
            let by = self.inside_by(face, place);
            if by < 0.0 {
                continue;
            }
            let t = ((by - radius) / toward).max(0.0);
            nearest = Some(nearest.map_or(t, |n| n.min(t)));
        }
        nearest
    }

    /// The share of sound each face takes, low and high: all of it where it is open.
    fn absorption(&self, face: usize) -> (f64, f64) {
        self.surfaces[face].map_or((1.0, 1.0), |m| m.properties().absorption)
    }

    /// The area of a face.
    fn area(&self, face: usize) -> f64 {
        let (axis, ..) = Self::face(face);
        let [w, d, h] = self.size;
        match axis {
            0 => d * h,
            1 => w * h,
            _ => w * d,
        }
    }
}

/// How the pair of microphones is set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Technique {
    /// Two omnis apart: width from time.
    Spaced,
    /// Two cardioids at one point, 90 degrees apart: width from level alone.
    Coincident,
    /// Two cardioids 17 cm apart, 110 degrees apart.
    Ortf,
}

/// The listener: where the pair is, which way it faces, in radians from north toward east, how
/// far apart a spaced pair is, in metres, and how it is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listener {
    pub place: [f64; 3],
    pub facing: f64,
    pub spacing: f64,
    pub technique: Technique,
}

impl Default for Listener {
    fn default() -> Self {
        Self { place: [2.5, 1.0, 1.2], facing: 0.0, spacing: 0.5, technique: Technique::Spaced }
    }
}

/// One body's paths: for each tap, its delay in samples and its gain, each sliding by a step a
/// sample toward where it was last found; and what it is filtered by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Paths {
    live: bool,
    fresh: bool,
    /// Being faded out, its body gone.
    dying: bool,
    delay: [f32; TAPS],
    delay_step: [f32; TAPS],
    gain: [f32; TAPS],
    target: [f32; TAPS],
    /// y = high * x + (low - high) * one-pole(x), the one-pole's coefficient `pole`.
    low: [f32; TAPS],
    high: [f32; TAPS],
    pole: [f32; TAPS],
    held: [f32; TAPS],
    /// How many samples its body has given nothing: once more than its line is long, its line
    /// is silence and its paths are not read.
    quiet: usize,
    /// Each tap's delay followed slowly, which the Doppler amount scales how far it is from.
    followed: [f32; TAPS],
    /// Whether each tap's followed delay has caught up with it.
    settled: bool,
    /// What its distance makes of all it gives, by the distance falloff.
    near: f32,
    /// How much of what it gives reaches the room's tail, gliding to its target as the gains
    /// do, through a one-pole as the direct path's: all of it inside, and from outside what
    /// comes in through the face between.
    feed: f32,
    feed_target: f32,
    feed_pole: f32,
    feed_held: f32,
    /// The air's version and the place its paths were last found for: found again only where
    /// either has changed, as a body at rest was found the same every retuning.
    found: Option<(u64, [f64; 3])>,
}

/// The air.
pub struct Air {
    rate: f64,
    now: usize,
    line_length: usize,
    lines: Box<[f32]>,
    paths: Box<[Paths]>,
    listener: Listener,
    /// Each microphone's place and the way it points; a zero aim for an omni.
    mics: [([f64; 3], [f64; 3]); 2],
    room: Room,
    reflections: f32,
    tail_level: f32,
    /// The tail: its lines, each so long, falling so much a pass low and high, and the one-pole
    /// between.
    tail: Box<[f32]>,
    tail_length: usize,
    lengths: [usize; TAIL],
    keeps: [(f32, f32); TAIL],
    tail_held: [f32; TAIL],
    tail_pole: f32,
    /// The diffusers' lines, one after another, and where each begins and how long it is.
    diffused: Box<[f32]>,
    diffusers: [(usize, usize); 4],
    send: f32,
    given: f32,
    /// What a gain moves of the way to its target each sample.
    glide: f32,
    /// 1 as in air, 0 for every body as loud as at a metre.
    falloff: f64,
    /// How far a moving body's pitch is bent, 1 as in air.
    doppler: f64,
    /// What a followed delay moves of the way to its delay at each retuning.
    follow: f32,
    /// Counted up whenever the room, the listener, the levels, or the falloff and Doppler change, which every path
    /// depends on.
    version: u64,
}

impl Air {
    fn line_length(rate: f64) -> usize {
        (LONGEST / SOUND * rate).ceil() as usize + 4
    }

    fn tail_length(rate: f64) -> usize {
        (TAIL_LONGEST * rate).ceil() as usize + 1
    }

    /// The bytes the air of `bodies` bodies takes at `rate`.
    pub fn memory(rate: f64, bodies: usize) -> usize {
        bodies * Self::line_length(rate) * size_of::<f32>()
            + bodies * size_of::<Paths>()
            + TAIL * Self::tail_length(rate) * size_of::<f32>()
            + Self::diffusers(rate).iter().map(|(_, n)| n).sum::<usize>() * size_of::<f32>()
    }

    /// Where each diffuser's line begins among them all, and how long it is, at `rate`.
    fn diffusers(rate: f64) -> [(usize, usize); 4] {
        let mut at = 0;
        DIFFUSERS.map(|seconds| {
            let n = ((seconds * rate).round() as usize).max(1);
            at += n;
            (at - n, n)
        })
    }

    pub fn new(rate: f64, bodies: usize) -> Self {
        let line_length = Self::line_length(rate);
        let tail_length = Self::tail_length(rate);
        let mut air = Self {
            rate,
            now: 0,
            line_length,
            lines: vec![0.0; bodies * line_length].into_boxed_slice(),
            paths: vec![Paths::default(); bodies].into_boxed_slice(),
            listener: Listener::default(),
            mics: [([0.0; 3], [0.0; 3]); 2],
            room: Room::default(),
            reflections: 1.0,
            tail_level: 1.0,
            tail: vec![0.0; TAIL * tail_length].into_boxed_slice(),
            tail_length,
            lengths: [1; TAIL],
            keeps: [(0.0, 0.0); TAIL],
            tail_held: [0.0; TAIL],
            tail_pole: (-std::f64::consts::TAU * 1000.0 / rate).exp() as f32,
            diffused: vec![0.0; Self::diffusers(rate).iter().map(|(_, n)| n).sum()].into_boxed_slice(),
            diffusers: Self::diffusers(rate),
            send: 0.0,
            given: 0.0,
            glide: (1.0 - (-1.0 / (0.01 * rate)).exp()) as f32,
            falloff: 1.0,
            doppler: 1.0,
            follow: (1.0 - (-f64::from(RETUNED_EVERY) / (0.3 * rate)).exp()) as f32,
            version: 0,
        };
        air.set_listener(Listener::default());
        air.set_room(&Room::default());
        air
    }

    pub fn listener_place(&self) -> [f64; 3] {
        self.listener.place
    }

    pub fn set_levels(&mut self, reflections: f32, tail: f32) {
        let g = |x: f32| if x.is_finite() { x.clamp(0.0, 16.0) } else { 1.0 };
        let (reflections, tail) = (g(reflections), g(tail));
        if (reflections, tail) != (self.reflections, self.tail_level) {
            self.reflections = reflections;
            self.tail_level = tail;
            self.version += 1;
        }
    }

    /// The distance falloff, 0 to 1, and the Doppler amount, 0 to 10.
    pub fn set_motion(&mut self, falloff: f64, doppler: f64) {
        let falloff = if falloff.is_finite() { falloff.clamp(0.0, 1.0) } else { 1.0 };
        let doppler = if doppler.is_finite() { doppler.clamp(0.0, 10.0) } else { 1.0 };
        if (falloff, doppler) != (self.falloff, self.doppler) {
            self.falloff = falloff;
            self.doppler = doppler;
            self.version += 1;
        }
    }

    pub fn set_listener(&mut self, listener: Listener) {
        let place = listener.place.map(|x| if x.is_finite() { x.clamp(-100.0, 100.0) } else { 1.0 });
        let facing = if listener.facing.is_finite() { listener.facing } else { 0.0 };
        let spacing = if listener.spacing.is_finite() { listener.spacing.clamp(0.0, 10.0) } else { 0.5 };
        let listener = Listener { place, facing, spacing, ..listener };
        if listener == self.listener && self.version > 0 {
            return;
        }
        self.listener = listener;
        self.version += 1;
        let forward = [facing.sin(), facing.cos(), 0.0];
        let right = [facing.cos(), -facing.sin(), 0.0];
        let aimed = |degrees: f64| {
            let turn = facing + degrees.to_radians();
            [turn.sin(), turn.cos(), 0.0]
        };
        let apart = |by: f64| {
            let half = by / 2.0;
            [
                [place[0] - right[0] * half, place[1] - right[1] * half, place[2]],
                [place[0] + right[0] * half, place[1] + right[1] * half, place[2]],
            ]
        };
        let _ = forward;
        self.mics = match listener.technique {
            Technique::Spaced => {
                let [l, r] = apart(spacing);
                [(l, [0.0; 3]), (r, [0.0; 3])]
            }
            Technique::Coincident => [(place, aimed(-45.0)), (place, aimed(45.0))],
            Technique::Ortf => {
                let [l, r] = apart(0.17);
                [(l, aimed(-55.0)), (r, aimed(55.0))]
            }
        };
    }

    /// Sets the room, and the tail as it falls.
    pub fn set_room(&mut self, room: &Room) {
        let room = room.sound();
        if room == self.room && self.version > 1 {
            return;
        }
        self.room = room;
        self.version += 1;
        let room = &self.room;
        let [w, d, h] = room.size;
        let volume = w * d * h;
        let mut area = 0.0;
        let (mut low, mut high) = (0.0, 0.0);
        for face in 0..SURFACES {
            let a = room.area(face);
            let (lo, hi) = room.absorption(face);
            area += a;
            low += a * lo;
            high += a * hi;
        }
        let decay = |absorbed: f64| (0.161 * volume / absorbed.max(1e-3)).clamp(0.05, 12.0);
        let (decay_low, decay_high) = (decay(low), decay(high));
        let mean_path = 4.0 * volume / area;
        let base = (mean_path / SOUND * self.rate).max(37.0);
        const SPREAD: [f64; TAIL] = [1.0, 1.19, 1.37, 1.56, 1.73, 1.91, 2.11, 2.29];
        for (k, spread) in SPREAD.iter().enumerate() {
            let length = ((base * spread).round() as usize).clamp(37, self.tail_length - 1);
            self.lengths[k] = length;
            let keep = |decay: f64| 10f64.powf(-3.0 * length as f64 / (decay * self.rate)) as f32;
            self.keeps[k] = (keep(decay_low), keep(decay_high));
        }
        let mean_absorption = (low / area).clamp(0.01, 0.99);
        let field = 16.0 * std::f64::consts::PI * (1.0 - mean_absorption) / (area * mean_absorption);
        let mean_length = self.lengths.iter().sum::<usize>() as f64 / TAIL as f64;
        self.send = (field * 13.8 * mean_length / (decay_low * self.rate)).sqrt().min(4.0) as f32;
    }

    pub fn forget(&mut self) {
        self.lines.fill(0.0);
        self.tail.fill(0.0);
        self.diffused.fill(0.0);
        self.tail_held = [0.0; TAIL];
        for paths in self.paths.iter_mut() {
            paths.held = [0.0; TAPS];
            paths.fresh = true;
            paths.found = None;
        }
    }

    /// Body `index` gives out `pressure`, at a metre, this sample.
    pub fn give(&mut self, index: usize, pressure: f32) {
        let pressure = if pressure.is_finite() { pressure.clamp(-1e5, 1e5) } else { 0.0 };
        let at = index * self.line_length + self.now % self.line_length;
        self.lines[at] = pressure;
        let paths = &mut self.paths[index];
        paths.quiet = if pressure == 0.0 { paths.quiet.saturating_add(1) } else { 0 };
        if paths.live {
            paths.feed += (paths.feed_target - paths.feed) * self.glide;
            let fed = if paths.feed_pole > 0.0 {
                paths.feed_held = (1.0 - paths.feed_pole) * pressure + paths.feed_pole * paths.feed_held;
                paths.feed_held
            } else {
                pressure
            };
            self.given += fed * paths.feed * paths.near;
        }
    }

    /// Finds body `index`'s paths again from where it is, to be slid to over the next retuning.
    pub fn place(&mut self, index: usize, place: [f64; 3], live: bool, room: &Room) {
        let paths = &mut self.paths[index];
        if !live || !place.iter().all(|x| x.is_finite()) {
            // Faded out, and let go once it is silent (`hear`).
            if paths.live {
                paths.dying = true;
                paths.target = [0.0; TAPS];
                paths.delay_step = [0.0; TAPS];
            }
            paths.found = None;
            return;
        }
        let found = Some((self.version, place));
        if paths.live && !paths.fresh && !paths.dying && paths.settled && paths.found == found {
            // Where it was found last time, and slid there since.
            paths.delay_step = [0.0; TAPS];
            return;
        }
        let mut delays = [0.0f32; TAPS];
        let mut gains = [0.0f32; TAPS];
        let mut lows = [1.0f32; TAPS];
        let mut highs = [1.0f32; TAPS];
        let mut poles = [0.0f32; TAPS];
        let longest = (self.line_length - 3) as f64;
        let inside = room.holds(place);
        let reflected_pole = (-std::f64::consts::TAU * 800.0 / self.rate).exp() as f32;
        for path in 0..PATHS {
            let (source, keeps, pole) = if path == 0 {
                if inside {
                    (place, (1.0, 1.0), 0.0)
                } else {
                    // Out through the face it is furthest beyond.
                    let face = (0..SURFACES)
                        .min_by(|&a, &b| room.inside_by(a, place).total_cmp(&room.inside_by(b, place)))
                        .unwrap_or(0);
                    match room.surfaces[face] {
                        None => (place, (1.0, 1.0), 0.0),
                        Some(material) => {
                            let p = material.properties();
                            let corner = 224.0 / (p.density * p.thickness).max(1e-3);
                            (place, (1.0, 0.0), (-std::f64::consts::TAU * corner / self.rate).exp() as f32)
                        }
                    }
                }
            } else {
                let face = path - 1;
                if !inside || room.surfaces[face].is_none() {
                    for mic in 0..2 {
                        gains[2 * path + mic] = 0.0;
                    }
                    continue;
                }
                let (axis, far, _) = Room::face(face);
                let mut image = place;
                image[axis] = if far { 2.0 * room.size[axis] - place[axis] } else { -place[axis] };
                let (lo, hi) = room.absorption(face);
                ((image), ((1.0 - lo).sqrt() as f32, (1.0 - hi).sqrt() as f32), reflected_pole)
            };
            let level = if path == 0 { 1.0 } else { self.reflections };
            for (mic, (at, aim)) in self.mics.iter().enumerate() {
                let between = sub(source, *at);
                let distance = length(between).max(0.25);
                let tap = 2 * path + mic;
                let pattern = if aim == &[0.0; 3] {
                    1.0
                } else {
                    0.5 * (1.0 + dot(unit(between, [0.0, 1.0, 0.0]), *aim))
                };
                let samples = distance / SOUND * self.rate;
                if samples >= longest {
                    gains[tap] = 0.0;
                    delays[tap] = longest as f32;
                    continue;
                }
                delays[tap] = samples as f32;
                gains[tap] = (pattern / distance) as f32 * level;
                lows[tap] = keeps.0;
                highs[tap] = keeps.1;
                poles[tap] = pole;
            }
        }
        // What it gives the tail. Inside, all of it. Outside, what crosses the face it is furthest
        // beyond: the face takes S / (4 pi r^2 + 2 S) of its power, r how far it is from the
        // face, half where it is against it and S / (4 pi r^2), its share of the sphere, far
        // off; and a closed face lets that through as it does the direct sound. Fed whole from
        // wherever it was, a bar 4 m outside a closed wall was heard as loud as one 1 m outside,
        // by the tail alone (Andrew Gillespie).
        let (feed, feed_pole) = if inside {
            (1.0, 0.0)
        } else {
            let face = (0..SURFACES)
                .min_by(|&a, &b| room.inside_by(a, place).total_cmp(&room.inside_by(b, place)))
                .unwrap_or(0);
            let (axis, far, _) = Room::face(face);
            let nearest: [f64; 3] = std::array::from_fn(|other| {
                if other == axis {
                    if far { room.size[axis] } else { 0.0 }
                } else {
                    place[other].clamp(0.0, room.size[other])
                }
            });
            let area: f64 = (0..3).filter(|&other| other != axis).map(|other| room.size[other]).product();
            let r = length(sub(place, nearest));
            let share = area / (4.0 * std::f64::consts::PI * r * r + 2.0 * area);
            let pole = room.surfaces[face].map_or(0.0, |material| {
                let p = material.properties();
                let corner = 224.0 / (p.density * p.thickness).max(1e-3);
                (-std::f64::consts::TAU * corner / self.rate).exp() as f32
            });
            (share.sqrt() as f32, pole)
        };
        let fresh = paths.fresh || !paths.live || paths.dying;
        let every = RETUNED_EVERY as f32;
        // Near and far alike by the falloff, the most a hundred metres makes of it.
        let away = length(sub(place, self.listener.place)).max(0.25);
        let near = away.powf(1.0 - self.falloff).min(100.0) as f32;
        let paths = &mut self.paths[index];
        paths.near = near;
        let mut settled = true;
        for tap in 0..TAPS {
            gains[tap] *= near;
            let delay = delays[tap];
            let followed = if fresh { delay } else { paths.followed[tap] + (delay - paths.followed[tap]) * self.follow };
            paths.followed[tap] = followed;
            settled &= (delay - followed).abs() < 0.01;
            delays[tap] = (delay + (self.doppler as f32 - 1.0) * (delay - followed)).clamp(0.0, longest as f32);
        }
        paths.settled = settled;
        if fresh {
            // A new body: nothing of the last one's sound is left in its line.
            let length = self.line_length;
            self.lines[index * length..(index + 1) * length].fill(0.0);
        }
        let paths = &mut self.paths[index];
        paths.dying = false;
        if fresh {
            paths.feed = feed;
            paths.feed_held = 0.0;
        }
        paths.feed_target = feed;
        paths.feed_pole = feed_pole;
        for tap in 0..TAPS {
            if fresh {
                paths.delay[tap] = delays[tap];
                paths.gain[tap] = gains[tap];
                paths.held[tap] = 0.0;
            }
            paths.delay_step[tap] = (delays[tap] - paths.delay[tap]) / every;
            paths.target[tap] = gains[tap];
            paths.low[tap] = lows[tap];
            paths.high[tap] = highs[tap];
            paths.pole[tap] = poles[tap];
        }
        paths.live = true;
        paths.fresh = false;
        paths.found = found;
    }

    /// Nothing more to find: the paths are found by [`Air::place`] and the tail by
    /// [`Air::set_room`].
    pub fn retune(&mut self) {}

    /// What the microphones hear this sample, in pascals, left and right.
    pub fn hear(&mut self) -> [f32; 2] {
        let mut heard = [0.0f32; 2];
        let length = self.line_length;
        let now = self.now;
        for (index, paths) in self.paths.iter_mut().enumerate() {
            if !paths.live {
                continue;
            }
            let line = &mut self.lines[index * length..(index + 1) * length];
            if paths.dying {
                // Its body gives nothing now.
                line[now % length] = 0.0;
                if paths.gain.iter().all(|g| g.abs() < 1e-6) {
                    paths.live = false;
                    paths.dying = false;
                    paths.fresh = true;
                    continue;
                }
            }
            if paths.quiet > length && !paths.dying {
                // Nothing in its line but silence: nothing to read, its filters at rest, and its
                // gains where they were going.
                paths.held = [0.0; TAPS];
                paths.gain = paths.target;
                paths.delay = std::array::from_fn(|tap| paths.delay[tap] + paths.delay_step[tap]);
                continue;
            }
            for tap in 0..TAPS {
                let gain = paths.gain[tap];
                paths.gain[tap] += (paths.target[tap] - gain) * self.glide;
                let delay = paths.delay[tap];
                paths.delay[tap] += paths.delay_step[tap];
                if gain == 0.0 && paths.target[tap] == 0.0 {
                    continue;
                }
                let delay = delay.clamp(0.0, (length - 3) as f32);
                let whole = delay as usize;
                let part = delay - whole as f32;
                let first = line[(now + length - whole) % length];
                let second = line[(now + 2 * length - whole - 1) % length];
                let x = first + part * (second - first);
                let (low, high, pole) = (paths.low[tap], paths.high[tap], paths.pole[tap]);
                let y = if low == high {
                    low * x
                } else {
                    let held = (1.0 - pole) * x + pole * paths.held[tap];
                    paths.held[tap] = held;
                    high * x + (low - high) * held
                };
                heard[tap % 2] += gain * y;
            }
        }
        // The tail.
        let mut given = std::mem::take(&mut self.given) * self.send;
        for &(start, n) in &self.diffusers {
            let at = start + now % n;
            let delayed = self.diffused[at];
            let into = given + DIFFUSION * delayed;
            given = delayed - DIFFUSION * into;
            self.diffused[at] = if into.is_finite() { into } else { 0.0 };
        }
        let length = self.tail_length;
        let mut outs = [0.0f32; TAIL];
        for (k, out) in outs.iter_mut().enumerate() {
            let at = (now + length - self.lengths[k]) % length;
            *out = self.tail[k * length + at];
        }
        let mean = outs.iter().sum::<f32>() * (2.0 / TAIL as f32);
        let mut tail = [0.0f32; 2];
        for k in 0..TAIL {
            let mixed = outs[k] - mean;
            let held = (1.0 - self.tail_pole) * mixed + self.tail_pole * self.tail_held[k];
            self.tail_held[k] = held;
            let (keep_low, keep_high) = self.keeps[k];
            let fed = keep_high * mixed + (keep_low - keep_high) * held;
            let sign = if k % 4 < 2 { 1.0 } else { -1.0 };
            let into = fed + sign * given * 0.354;
            self.tail[k * length + now % length] = if into.is_finite() { into } else { 0.0 };
            tail[k % 2] += 0.5 * sign * outs[k];
        }
        if !self.tail_held.iter().all(|x| x.is_finite()) {
            self.tail_held = [0.0; TAIL];
        }
        heard[0] += tail[0] * self.tail_level;
        heard[1] += tail[1] * self.tail_level;
        self.now += 1;
        heard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_three_metres_away_is_heard_nine_milliseconds_later_a_third_as_loud() {
        let rate = 48_000.0;
        let room = Room { surfaces: [None; SURFACES], ..Room::default() };
        let mut air = Air::new(rate, 1);
        air.set_room(&room);
        air.set_levels(1.0, 0.0);
        air.set_listener(Listener { place: [2.5, 1.0, 1.2], spacing: 0.0, ..Listener::default() });
        air.place(0, [2.5, 4.0, 1.2], true, &room);
        let mut heard = Vec::new();
        for n in 0..1000 {
            air.give(0, if n == 0 { 1.0 } else { 0.0 });
            heard.push(air.hear()[0]);
        }
        let (at, _) = heard.iter().enumerate().fold((0, 0.0f32), |m, (k, &x)| if x > m.1 { (k, x) } else { m });
        let expected = 3.0 / 343.0 * rate;
        assert!((at as f64 - expected).abs() <= 1.0, "{at} {expected}");
        // The click falls between two samples, which share it.
        let whole: f32 = heard[at - 1..=at + 1].iter().sum();
        assert!((whole - 1.0 / 3.0).abs() < 0.01, "{whole}");
    }

    #[test]
    fn a_sound_outside_a_brick_wall_is_hardly_heard_and_outside_an_open_one_is() {
        let rate = 48_000.0;
        let heard_through = |wall: Option<Material>| {
            let mut room = Room { surfaces: [None; SURFACES], ..Room::default() };
            room.surfaces[2] = wall;
            let mut air = Air::new(rate, 1);
            air.set_room(&room);
            air.set_levels(0.0, 0.0);
            air.place(0, [2.5, 6.0, 1.2], true, &room);
            let mut energy = 0.0;
            for n in 0..4000 {
                let click = if n % 48 == 0 { 1.0 } else { 0.0 };
                air.give(0, click);
                let [l, r] = air.hear();
                energy += l * l + r * r;
            }
            energy
        };
        let open = heard_through(None);
        let brick = heard_through(Some(Material::Brick));
        assert!(brick < open * 1e-3, "{brick} {open}");
    }

    #[test]
    fn a_sound_outside_fills_the_room_by_what_comes_in_through_the_wall() {
        // Andrew Gillespie: a bar 1 m and 4 m outside a closed wall sounded the same, as the tail
        // was fed all of each. Its share of the wall's power falls as it goes further.
        let rate = 48_000.0;
        let tail_of = |place: [f64; 3]| {
            let room = Room { surfaces: [Some(Material::Plaster); SURFACES], ..Room::default() };
            let mut air = Air::new(rate, 1);
            air.set_room(&room);
            air.set_levels(0.0, 1.0);
            air.place(0, place, true, &room);
            let mut energy = 0.0;
            for n in 0..24_000 {
                air.give(0, if n < 48 { 1.0 } else { 0.0 });
                let [l, r] = air.hear();
                // After the direct sound has gone by.
                if n > 4800 {
                    energy += l * l + r * r;
                }
            }
            energy
        };
        let size = Room::default().size;
        let inside = tail_of([2.5, 2.0, 1.2]);
        let near = tail_of([2.5, size[1] + 1.0, 1.2]);
        let far = tail_of([2.5, size[1] + 4.0, 1.2]);
        assert!(near < inside && far < near * 0.4 && far > 0.0, "{inside} {near} {far}");
    }

    #[test]
    fn with_no_distance_falloff_a_sound_three_metres_away_is_as_loud_as_at_a_metre() {
        let rate = 48_000.0;
        let room = Room { surfaces: [None; SURFACES], ..Room::default() };
        let mut air = Air::new(rate, 1);
        air.set_room(&room);
        air.set_levels(1.0, 0.0);
        air.set_motion(0.0, 1.0);
        air.set_listener(Listener { place: [2.5, 1.0, 1.2], spacing: 0.0, ..Listener::default() });
        air.place(0, [2.5, 4.0, 1.2], true, &room);
        let mut heard = Vec::new();
        for n in 0..1000 {
            air.give(0, if n == 0 { 1.0 } else { 0.0 });
            heard.push(air.hear()[0]);
        }
        let whole: f32 = heard.iter().sum();
        assert!((whole - 1.0).abs() < 0.01, "{whole}");
    }

    /// How far body 0's direct tap moves in 0.05 s, coming toward the listener at 5 m/s, beside
    /// how far it would in air.
    fn swoop(doppler: f64) -> f32 {
        let rate = 48_000.0;
        let room = Room { surfaces: [None; SURFACES], ..Room::default() };
        let mut air = Air::new(rate, 1);
        air.set_room(&room);
        air.set_motion(1.0, doppler);
        air.set_listener(Listener { place: [2.5, 1.0, 1.2], spacing: 0.0, ..Listener::default() });
        let at = |n: usize| [2.5, 10.0 - 5.0 * n as f64 / rate, 1.2];
        air.place(0, at(0), true, &room);
        let before = air.paths[0].delay[0];
        let steps = (0.05 * rate) as usize / RETUNED_EVERY as usize;
        for step in 1..=steps {
            air.place(0, at(step * RETUNED_EVERY as usize), true, &room);
            for _ in 0..RETUNED_EVERY {
                air.give(0, 0.0);
                air.hear();
            }
        }
        let moved = before - air.paths[0].delay[0];
        let in_air = (5.0 * steps as f64 * f64::from(RETUNED_EVERY) / rate / SOUND * rate) as f32;
        moved / in_air
    }

    #[test]
    fn the_doppler_amount_scales_how_far_a_body_coming_closer_swoops() {
        assert!((swoop(1.0) - 1.0).abs() < 0.02, "{}", swoop(1.0));
        // A follower 0.3 s slow has come a twelfth of the way in 0.05 s, and takes that off.
        assert!((2.6..3.0).contains(&swoop(3.0)), "{}", swoop(3.0));
        assert!(swoop(0.0) < 0.15, "{}", swoop(0.0));
    }
}
