//! The object-based kit's world (docs/object-based-kit.md): bodies in a room, each a shape of a
//! material sounding by its modes, struck and thrown, meeting one another and the room's surfaces
//! by Hertz's law, falling, bouncing, coming to rest, breaking, and heard by a pair of microphones
//! through the air (crate::air).
//!
//! # Bodies
//!
//! A body is a rigid mass with a place and a speed, and modes on top: mode k is a complex number
//! z = q - i q'/w, its displacement and its speed, turned and shrunk each sample as the modal bank
//! turns its modes (crate::modal). A force F at a place where the mode moves phi gives it, in a
//! step dt, an impulse that changes q' by -phi F dt / m_k, so
//!
//! ```text
//! z += i * phi * F * dt / (m_k * w_k)
//! ```
//!
//! with m_k a quarter of the body's mass (crate::shape). What the surface does where it is struck
//! is the sum of phi_k q_k, and how fast it goes the sum of -phi_k w_k Im z_k.
//!
//! # Contacts
//!
//! Two bodies, or a body and a surface, meet when the spheres or boxes they collide as overlap.
//! The overlap is the rigid one plus what each surface has moved toward the other, and the force
//! between them Hunt and Crossley's form of Hertz's,
//!
//! ```text
//! F = K * overlap^1.5 * (1 + lambda * overlap'),   K = (4/3) E* sqrt(R*),   lambda = 8 (1 - e) / (5 e v0)
//! ```
//!
//! E* and R* the two materials' and curvatures' combined, e their restitution and v0 the speed
//! they met at. The damping is Flores and others' (2011), which keeps a low restitution where
//! Hunt and Crossley's own, 1.5 (1 - e) / v0, gives back far more than e of the speed. A contact shorter than eight samples is worked [`SUBSTEPS`] times a sample, its
//! bodies' modes turned a sixteenth at a time; one shorter than eight of those is softened until
//! it is not, which keeps the push it gives and loses only what is above half the rate anyway.
//! Friction takes from the speed along the surfaces, by a share of the push that is the two
//! materials' coefficients' geometric mean: steel on steel 0.15, rubber on concrete 0.63.
//!
//! # What is heard of a body
//!
//! Each body gives out a pressure, at a metre: its modes' accelerations by its surface, and its
//! sudden stops by its volume, which is the knock a hard blow is mostly made of. A small body
//! moved as a whole is a dipole, heard far off by how fast its acceleration changes, its jerk
//! (Morse and Ingard's small sphere, ka << 1):
//!
//! ```text
//! p = rho_air / (4 pi) * A/4 * d/dt (sum of level_k * q_k')  +  rho_air * 3 V / (8 pi c) * jerk toward the listener
//! ```
//!
//! The modes' acceleration is the change in their speed sample to sample, not -w^2 q, so that the
//! jump in speed a blow gives is in it: without it what is heard would not come back to nothing,
//! and every blow would leave a thump of offset behind it.
//!
//! # Hard hits
//!
//! Past its strength, a speed in metres a second, a body does as its material fails
//! (crate::material::Failure): dents (each mode out of tune by a random step, for good), cracks
//! (deader, and a piece off now and then), or shatters (pieces off, and past twice its strength
//! all of it). A piece off is a small free bar whose lowest mode is the lost mode's, a little
//! higher, thrown off the blow. What a placed body or a key's body has lost or been bent by is
//! kept by its object and key until [`World::repair`]. Any blow sets the body's wobble going, and
//! one past its strength may catch its modes, each at a random time, as a rattling part does.
//! A body whose glide is not 0 goes sharp (or flat) as the square of how far it moves over its
//! shape's reach, its thickness or its length ([`Shape::glide_reach`]), each mode by a share of
//! its own, no further than an octave; its wobble may quicken as it settles; and a body left spinning on the floor spins down as
//! Euler's disk, ticking faster as it settles ([`spin_rate`]), each tick weaker as the tilt,
//! (time left / T)^(1/3), and striking the floor under it too.
//!
//! # Time
//!
//! Everything is worked a sample at a time, and the modes are retuned every [`RETUNED_EVERY`]
//! samples, counted from the world's making, so that the samples are the same however the stream
//! is cut. The world allocates when it is made and never after.

use std::sync::Arc;

use crate::air::{Air, Listener, Room};
use crate::material::{Failure, Material, Properties};
use crate::shape::{MOST_MODES, Shape, Shaped};

/// How many times a sample a short contact is worked, at most.
pub const SUBSTEPS: usize = 64;

/// The fastest a contact may ring, in radians a sample: a half cycle of it, the contact's
/// time, is then about a sample and a half. A contact shorter than a sample gives out what is
/// above half the rate, and comes out as a single sample's spike, a digital tick and not a knock;
/// one softened to this keeps its push.
const FASTEST: f64 = 2.0;

/// How fast a body spinning down for `total` seconds goes round with `left` of them left, in
/// hertz. Euler's disk goes as (time left)^(-1/6) (Moffatt, 2000), which over seconds hardly
/// moves and rises only in its last microseconds; this goes as its square root, from 6 Hz to at
/// most 150, which the ear hears speed up as a spun coin or lid is heard to.
fn spin_rate(total: f64, left: f64) -> f64 {
    (6.0 * (total / left.max(1e-6)).sqrt()).min(150.0)
}

/// How often the modes are retuned and the air's paths found again, in samples.
pub const RETUNED_EVERY: u32 = 16;

/// How far out of level, as the sine of the angle, a bowl's rim meets along so much of its length
/// that where it meets is drawn in toward its middle: 3 degrees.
const LEVEL_RIM: f64 = 0.05;

/// How long a pressing hand takes to let go, in seconds.
const EASING: f64 = 0.02;

/// How long a contact lasts, in seconds, and how slowly its bodies come together or apart, in
/// metres a second, for it to be settled and worked once a sample.
const SETTLED: f64 = 0.02;
const SETTLED_SPEED: f64 = 0.02;

/// How long, in seconds, the overlap a body's contact with the wall of what it is inside began
/// with takes to fade to a third.
const UNSINKING: f64 = 0.005;

/// How far into the wall of what it is inside a body may go, as a share of its radius, before it
/// is put back.
const THROUGH: f64 = 0.1;


/// How fast a contact's bodies must meet, in metres a second, for it to wake one asleep to settle
/// again from the start.
const BUMP: f64 = 0.05;

/// How slowly two surfaces meet, in metres a second, for their contact to be gentle and worked
/// once a sample.
const GENTLE: f64 = 0.5;

/// How squarely a bowl's mouth must face something for the air in it to be closed in by it: the
/// cosine of 45 degrees.
const FACING: f64 = 0.7;

/// A bowl's moment of inertia about its axis over that about a diameter through its centre of
/// mass: 2/3 over 5/12.
const BOWL_AXIAL: f64 = 1.6;

/// The fastest a bowl's rim closes on or opens from what its mouth faces, in metres a second.
const RIM_FASTEST: f64 = 10.0;

/// How level a bowl lies to settle, as its axis's height: within 2 degrees.
const LEVEL_BOWL: f64 = 0.9994;

/// The most a glide takes a mode, in semitones, reached smoothly.
const GLIDE_MOST: f32 = 12.0;

/// How far, in its reach squared, a drive's spring stiffens before it holds: at most about 4.5
/// times the drive times its lowest mode's own spring, so that a blow ever harder fills in no
/// further, as a body bent so far breaks first.
const DRIVE_MOST: f64 = 4.0;

/// How a surface of the room rings: its pitch in semitones, on its own or, tuned, on A 440;
/// its lowest mode's decay in seconds, or 0 for its material's, damped by the building; and its
/// level, a plain multiplier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub tuned: bool,
    pub pitch: f64,
    pub decay: f64,
    pub level: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { tuned: false, pitch: 0.0, decay: 0.0, level: 1.0 }
    }
}

/// What [`World::events`] says happened to an object: it hit or was hit, it failed (dented,
/// cracked, or shattered), and pieces came off it.
pub const EVENT_HIT: u8 = 1;
pub const EVENT_BROKE: u8 = 2;
pub const EVENT_SHARDS: u8 = 4;

/// The heaviest a free body may be, in kilograms, to begin with: a few bowling balls, more than a
/// hand throws, and as much as a floor of the room's surfaces holds up as it should.
pub const HEAVIEST: f64 = 40.0;

/// How many objects the kit holds, each a template a body is made from.
pub const OBJECTS: usize = 6;

/// The modes of each object that have a level and a pitch of their own.
pub const OWN_MODES: usize = 8;

/// The room's surfaces: the floor, the ceiling, and the north, east, south, and west walls.
pub const SURFACES: usize = 6;

/// How many modes a surface rings by.
const SURFACE_MODES: usize = 16;

const AIR_DENSITY: f64 = 1.2;

/// An even object's reference blow: at this speed, in metres a second, by its own mass where it
/// is free, or by the kit's own striker, a 3 cm rubber ball of EVEN_STRIKER kilograms, it peaks at EVEN_PEAK pascals at a metre,
/// -12 dBFS before the kit's and the object's levels.
const EVEN_SPEED: f64 = 3.0;
const EVEN_STRIKER: f64 = 0.0155;
const EVEN_PEAK: f64 = 5.0;

/// How far from the listener a body may go before it is taken away, in metres.
pub const FARTHEST: f64 = 40.0;

/// Below this, as the square of a pressure at a metre, a body is silent.
const SILENT: f32 = 1e-12;

/// How long a body resting on something must stay slow before it is put to sleep, in seconds,
/// and how slow, in metres a second: slow enough that what it does is rattle where it lies, as a
/// ringing piece on a floor does, which is heard for this long and then ends.
const SETTLING: f64 = 0.15;
const STILL: f64 = 0.5;

/// A rigid gap past which two bodies have parted, in metres.
const PARTED: f64 = 0.01;


/// How many contacts may be held at once.
const MOST_CONTACTS: usize = 64;

/// The extra shapes the world makes bodies of besides the objects: a stick striker, a ball
/// striker, a broken piece, and a surface of the room. They are made once and kept for good
/// ([`extras`]), so that making a world frees nothing.
const STICK: usize = OBJECTS;
const BALL: usize = OBJECTS + 1;
const PIECE: usize = OBJECTS + 2;
const SURFACE: usize = OBJECTS + 3;

fn extras() -> &'static [Shaped; 4] {
    static EXTRAS: std::sync::OnceLock<[Shaped; 4]> = std::sync::OnceLock::new();
    EXTRAS.get_or_init(|| {
        [
            Shaped::new(Shape::Rod, 6, None),
            Shaped::new(Shape::Ball, 3, None),
            Shaped::new(Shape::Bar, 4, None),
            Shaped::new(Shape::Plate, SURFACE_MODES, None),
        ]
    })
}

/// The shape a body's `shape` names: an object's, or one of the [`extras`].
fn pick<'a>(objects: &'a [Arc<Shaped>], index: usize) -> &'a Shaped {
    if index < OBJECTS { &objects[index.min(objects.len() - 1)] } else { &extras()[(index - OBJECTS).min(3)] }
}

/// Something that happened in the room, for the player to be told: a hit, or a body failing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Happening {
    pub kind: HappeningKind,
    /// Who: [`World::code`]s. For a hit, the two that met; for a failure, the body and how many
    /// pieces came off it.
    pub one: u32,
    pub other: u32,
    /// The speed of the blow, in metres a second.
    pub speed: f32,
    /// The key of a key's object among them, if any.
    pub key: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HappeningKind {
    Hit,
    Dented,
    Cracked,
    Shattered,
}

/// How many happenings are kept until they are taken.
const HAPPENINGS: usize = 64;

/// The most pieces one blow breaks off.
const MOST_PIECES: usize = 32;

/// The slowest hit that is told of, in metres a second: below it a body is rattling or resting.
const TOLD_HIT: f64 = 0.3;

/// What one of the kit's objects is, as its inputs and settings stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Template {
    pub role: Role,
    pub shape: Shape,
    pub material: Material,
    pub modes: usize,
    /// In metres.
    pub size: f64,
    pub thickness: f64,
    /// Whether its lowest mode is at a key's pitch (or A 440 for a placed one), its size found
    /// from it, rather than its size's.
    pub tuned: bool,
    /// Semitones on the lowest mode, whether tuned or not.
    pub pitch: f64,
    /// A plain multiplier on what is heard of it.
    pub level: f32,
    /// A plain multiplier on its knock, what its sudden stops give out as a whole, beside its
    /// level.
    pub knock: f32,
    /// In seconds, 0 for the material's own.
    pub decay: f64,
    pub top_decay: f64,
    /// In metres a second, 0 for the material's own.
    pub strength: f64,
    /// How it fails past its strength, or nothing for as its material does.
    pub breaks: Option<Failure>,
    /// How many pieces each mode it loses becomes, from 1 to 8.
    pub shards: f32,
    /// What it sounds by.
    pub sound: Sound,
    /// As loud whatever its size, material, and pitch (`EVEN_SPEED`).
    pub even: bool,
    /// What its material's density, stiffness, and friction are multiplied by, and the
    /// restitution of every blow it is in, held to 1.
    pub density: f64,
    pub stiffness: f64,
    pub bounce: f64,
    pub friction: f64,
    /// In semitones, at a movement as large as its shape's reach ([`Shape::glide_reach`]).
    pub glide: f32,
    /// In semitones, for a blow at 3 m/s.
    pub wobble: f32,
    pub wobble_rate: f32,
    /// In semitones: the wobble's depth at which it goes at half its rate, so that it quickens
    /// as it settles; 0 for a steady rate.
    pub wobble_quickening: f32,
    /// For a bowl, which way its mouth faces as it is made, in degrees: up from level, and from
    /// north toward east. A bowl struck with leads with its mouth, as a coconut's half held by
    /// its back does.
    pub mouth_elevation: f32,
    pub mouth_direction: f32,
    /// For a ball, how solid: 0 a skin as thin as can be, 1 solid through.
    pub solidity: f32,
    /// Shattered whole, whether it goes on holding what is inside it, a shell no one can hear
    /// with its beads still rattling in it (Rory: it was so much fun), or lets it fall.
    pub holds_on: bool,
    /// For an object inside another, which object it is inside, and how many of it there are.
    pub within: usize,
    pub count: f32,
    /// For a bowl, how far its rim stays open on average however it is pressed, in metres: a rough
    /// rim, a coconut's, never mates with what it meets, and the air leaks out under it.
    pub rim_gap: f64,
    /// How much it stiffens as it moves far, a cubic spring where it is struck: at a movement
    /// as large as its reach ([`Shape::glide_reach`]), so many times its lowest mode's own
    /// spring. 0 for none.
    pub drive: f32,
    /// In semitones.
    pub bend: f32,
    /// From 0 to 1.
    pub rattle: f32,
    /// In hertz.
    pub coupling: f32,
    /// In seconds.
    pub spin: f32,
    pub mode_levels: [f32; OWN_MODES],
    pub mode_pitches: [f32; OWN_MODES],
    /// In metres, from the room's south-west corner at the floor.
    pub place: [f64; 3],
    /// For one for each key, how far apart the keys' are along the room's width, in metres.
    pub spacing: f64,
}

/// What an object sounds by: its modes, or the sound put into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// Its modes, rung by what strikes it.
    Modes,
    /// The sound put in, given out from where it is, in place of its modes.
    FromWhere,
    /// The sound put in, heard as loud as its modes ring: each blow opens it and it dies as they
    /// do.
    ByHits,
    /// The sound put in, as a force on its modes where it is struck, which are heard.
    Through,
}

/// The pressure, at a metre, of sound put in at full scale and given out from where it is.
const IN_PASCALS: f32 = 20.0;

/// What sound put in at full scale pushes on its modes with, as an acceleration of the body, in
/// metres a second squared.
const IN_PUSH: f64 = 100.0;

/// Whether an object is in the room, once or for each key, or only made when launched.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Off,
    Placed,
    Keys,
    Launched,
    /// So many free bodies of it inside another object's placed body: beads in an egg shaker.
    Inside,
}

impl Default for Template {
    fn default() -> Self {
        Self {
            role: Role::Off,
            shape: Shape::Bar,
            material: Material::Oak,
            modes: 8,
            size: 0.4,
            thickness: 0.02,
            tuned: false,
            pitch: 0.0,
            level: 1.0,
            knock: 1.0,
            decay: 0.0,
            top_decay: 0.0,
            strength: 0.0,
            breaks: None,
            shards: 1.0,
            sound: Sound::Modes,
            even: false,
            density: 1.0,
            stiffness: 1.0,
            bounce: 1.0,
            friction: 1.0,
            glide: 0.0,
            wobble: 0.0,
            wobble_rate: 6.0,
            wobble_quickening: 0.0,
            mouth_elevation: 90.0,
            mouth_direction: 0.0,
            within: 0,
            count: 5.0,
            solidity: 1.0,
            holds_on: false,
            rim_gap: 0.0,
            drive: 0.0,
            bend: 0.0,
            rattle: 0.0,
            coupling: 0.0,
            spin: 0.0,
            mode_levels: [1.0; OWN_MODES],
            mode_pitches: [0.0; OWN_MODES],
            place: [2.5, 2.5, 0.8],
            spacing: 0.03,
        }
    }
}

impl Template {
    /// Its material's properties, as its multipliers make them, no less than a millionth as dense
    /// or as stiff; its bounce is the blow's (`Template::bounce`).
    pub fn properties(&self) -> Properties {
        let own = self.material.properties();
        let times = |x: f64| if x.is_finite() { x.clamp(1e-6, 1e6) } else { 1.0 };
        Properties {
            density: own.density * times(self.density),
            stiffness: own.stiffness * times(self.stiffness),
            friction: own.friction * times(self.friction),
            ..own
        }
    }
}

/// What strikes, for a launcher that strikes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Striker {
    /// A ball of a material, `size` across.
    Ball,
    /// A stick of a material, `size` long and a thirtieth as thick, struck by its tip, which
    /// sings at its own pitch.
    Stick,
    /// One of the objects, as its template has it.
    Object(usize),
}

/// What the hand does after a held striker meets what it strikes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// Takes it away: it is not heard to strike again, though it rings on.
    Lifts,
    /// Keeps it pressed on until the key is let go: a dead stroke.
    Presses,
    /// Lets it go, to fall and bounce.
    LetsFall,
}

/// A launch, as a note gives it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Launch {
    pub what: Launched,
    /// For a strike, from the struck object toward where the striker comes from; for a throw,
    /// the way it flies. A unit vector.
    pub direction: [f64; 3],
    /// In metres a second.
    pub speed: f64,
    /// For a strike, how far from what it strikes the striker begins, in metres.
    pub distance: f64,
    /// The note's key, its pitch in hertz, the voice playing it and the note's own number, by
    /// which the bodies it makes follow its pitch while it sounds.
    pub key: u8,
    pub frequency: f64,
    pub voice: usize,
    pub note: u64,
    /// How the thrown body, or the striker, turns as it goes, in radians a second about each
    /// axis.
    pub spin: [f64; 3],
    /// For a strike, how fast the hand lifts the striker away once it has struck, in metres a
    /// second, as the air under a bowl knows it: two coconut halves pulled apart fast pop.
    pub lifting: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Launched {
    Strike {
        /// The object struck.
        object: usize,
        /// Where a launched-only object struck is made, at rest, in metres.
        from: [f64; 3],
        /// Where along it, from 0 to 1.
        point: f32,
        striker: Striker,
        material: Material,
        /// In metres; 0 for a striker's mass from its size.
        size: f64,
        /// In kilograms; 0 for one from its size and material.
        mass: f64,
        hand: Hand,
    },
    Throw {
        object: usize,
        /// In metres.
        from: [f64; 3],
        /// Where it is put to begin: at `from`, or, with a distance, that far short of the first
        /// thing it would meet going straight from `from`, 0 touching it, so that it meets it at
        /// once.
        short_of: Option<f64>,
    },
}

/// What a body is to the world.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// One of the room's surfaces, which does not move.
    Surface,
    /// A placed object, which does not move.
    Placed,
    /// A key's object, which does not move.
    Key,
    /// What is free to move: thrown, a striker, a piece.
    Free,
}

/// How a held striker is held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// Not held: free, under gravity.
    No,
    /// Held on its way to its target, without gravity; then as its hand says.
    Toward(Hand),
    /// Pressed on, until its key is let go.
    Pressing,
    /// Its key let go, the hand easing off over so many samples more before it lifts it away.
    Easing(u32),
    /// Taken away: it collides with nothing and moves no more, and rings on.
    Away,
}

/// What a placed object or a key's object has suffered, kept until repaired.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Damage {
    detune: [f32; MOST_MODES],
    /// One bit for each mode gone.
    broken: u32,
    /// What its losses have been multiplied by.
    deadness: f32,
}

impl Damage {
    const NONE: Self = Self { detune: [0.0; MOST_MODES], broken: 0, deadness: 1.0 };
}

/// A body.
#[derive(Clone)]
struct Body {
    live: bool,
    kind: Kind,
    /// Which shape it is made of: an object's, or one of the world's own.
    shape: usize,
    /// The object it is of and its key, for a body kept by them; the object it was made from
    /// otherwise.
    object: usize,
    key: u8,
    held: Held,
    material: Properties,
    form: Shape,
    modes: usize,
    size: f64,
    thickness: f64,
    /// The lowest mode before what follows the note, in hertz.
    lowest: f64,
    /// What following the note multiplies it by.
    follow: f64,
    /// The frequency of the note it was struck by, which following divides by.
    struck: f64,
    /// The voice and note it follows, if any.
    voice: Option<(usize, u64)>,
    mass: f64,
    radius: f64,
    half: Option<[f64; 3]>,
    area: f64,
    volume: f64,
    place: [f64; 3],
    speed: [f64; 3],
    asleep: bool,
    settling: f64,
    /// What it was, for a body taken from an object: the object's template when it was made.
    template: Template,
    damage: Damage,
    re: [f32; MOST_MODES],
    im: [f32; MOST_MODES],
    c: [f32; MOST_MODES],
    s: [f32; MOST_MODES],
    sub_c: [f32; MOST_MODES],
    sub_s: [f32; MOST_MODES],
    /// How many of its modes are worked, up to the last that rings: above the rate, or broken,
    /// one is held still, and a steel marble's are all far above hearing.
    ringing: usize,
    /// Whether it is in a contact worked in SUBSTEPS this sample, and so worked in them itself.
    fine: bool,
    w: [f32; MOST_MODES],
    /// What a newton second at a place moving 1 does to Im z.
    push: [f32; MOST_MODES],
    /// Pressure at a metre for each metre a second squared of the mode.
    radiate: [f32; MOST_MODES],
    /// The modes' speeds, each by its share of what is heard, and its acceleration toward the
    /// listener, each through a one-pole at ka = 1, as last taken; and that one-pole's
    /// coefficient.
    heard_speed: f32,
    heard_knock: f64,
    compact: f64,
    /// A share of the glide of each mode's own, from -1 to 1.
    spread: [f32; MOST_MODES],
    /// Each mode's glide as it was last tuned, in semitones, and how far it swings, held.
    glided: [f32; MOST_MODES],
    swing: f32,
    /// The sample a caught mode is caught at; u64::MAX for none.
    caught_at: [u64; MOST_MODES],
    caught: u32,
    wobble: f32,
    wobble_phase: f32,
    /// Euler's disk: how long it spins down in all, and how long is left, in seconds, and how
    /// many times it has ticked.
    ticks: u32,
    spin_total: f64,
    spin_left: f64,
    spin_phase: f64,
    /// Whether it has spun down already, so that it does so once.
    spun: bool,
    /// Its loudness as last looked at, as the square of a pressure.
    loudness: f32,
    /// What an even object's sound is multiplied by, 1 for one as it is.
    loud: f32,
    /// The most it has given out, in pascals at a metre.
    peak: f32,
    /// For a striker, the body it was launched at.
    aimed: Option<usize>,
    /// How it turns, in radians a second about each axis, and what resists its turning, its
    /// moment of inertia, the same about every axis.
    turning: [f64; 3],
    turn_inertia: f64,
    /// For a bowl, the way its mouth faces, a unit vector, turned as it turns; and the air in it.
    axis: [f64; 3],
    /// For a striker, how fast its hand lifts it away, in metres a second, and the mass of the
    /// hand behind it while it is held, in kilograms.
    lifting: f64,
    hand: f64,
    /// For a body inside another, the body it is in.
    within: Option<usize>,
    /// The most it may be across, where it must fit inside another; and why it was made smaller
    /// than its object says, if it was (`Held`), and how big.
    most_size: f64,
    held_to: Option<(Smaller, f64)>,
    /// For a body inside another, the room within that other when it was made, in metres.
    made_in: f64,
    /// Shattered whole: nothing meets it, until it is repaired.
    gone: bool,
    /// For a placed or keyed body, how far it moves each sample toward where its inputs put it.
    stepping: [f64; 3],
    cavity: Cavity,
    /// The sample it was made at.
    made: u64,
    /// Its acceleration toward the listener this sample and the last, from its blows.
    knock: f64,
    knocked: f64,
    /// What its foretold contacts' pushes did to its speed this sample, which its knock leaves
    /// out: a gentle contact is softened to be worked once, lasting some 160 microseconds where a
    /// steel marble's lasts 35, and heard as it went, its jerk and so its knock were a twentieth
    /// (Rory: marbles are louder than that, I can hear them in my hand). Its whole change of speed
    /// is known as it begins, (1 + e) times the speed it met at shared by the masses, and a blow
    /// shorter than a sample is heard as one sample's: it is knocked then, all at once.
    unheard: [f64; 3],
    /// Toward the listener, a unit vector, for the knock.
    toward: [f64; 3],
    /// Whether it is in a contact this sample, so its modes are turned there, and whether one of
    /// them is with something below it that does not fall, which it may come to rest on.
    touching: bool,
    resting: bool,
    /// How long, in seconds, it is still taken to rest on what it last touched below it, for one
    /// that bounces too little to stay in touch.
    support: f64,
    /// Samples since it was made, for a striker that never arrives.
    age: u64,
    /// Each mode's frequency over the lowest's.
    ratios: [f64; MOST_MODES],
    /// Where the next contact strikes it, and whether a launcher has just said so.
    strike_at: f32,
    strike_fresh: bool,
    /// Its speed as the sample began, for the knock.
    was: [f64; 3],
    /// How far each mode moves where it is struck, which sound put through it pushes at; and
    /// how loud its modes ring, which sound put in by its hits follows.
    struck_shape: [f32; MOST_MODES],
    /// Its drive's cubic spring where it is struck (Template::drive): the push, in newtons, of
    /// a movement as large as its reach; one over the reach squared; and how far, in reaches
    /// squared, the spring stiffens before it holds, so that it is never stiffer than a sample
    /// can work.
    drive_push: f64,
    drive_over: f64,
    drive_most: f64,
    envelope: f32,
    /// Silent, untouched, and not moving: neither turned, heard, nor tuned until something
    /// strikes it, which is most of a room's bodies most of the time.
    still: bool,
    /// Whether it has left the room through an open face: until it has, the room's closed faces
    /// hold it in, however deep it sinks into one.
    outside: bool,
    /// For a pressed striker, the way the hand leans.
    press: [f64; 3],
    /// The blow a piece broke off in, which its fellows do not collide with it while they part;
    /// 0 for none.
    family: u64,
}

/// The air in a bowl, a Helmholtz resonator whose neck is the slit between its rim and what its
/// mouth faces: how much air has gone out through the slit and how fast, in cubic metres and
/// cubic metres a second; the slit's mean width, in metres, and whether what the mouth faces is
/// another bowl's mouth, the two holding their air together; and whether it has begun.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cavity {
    out: f64,
    flow: f64,
    gap: f64,
    /// How much of another bowl's air is its own, from 0, apart, to 1, rim on rim.
    joined: f64,
    begun: bool,
    /// How far a lifted striker's rim has drawn away: it moves no more, but its hand takes it
    /// away, and what its mouth was on lets the air back in as fast as a hand lifts.
    lifted: f64,
    /// How much air is squeezed in beyond what has gone out, in cubic metres, and how fast.
    squeezed: f64,
    squeezing: f64,
    /// How long, in seconds, a lifted striker's hand has been lifting it.
    lifting_for: f64,
    /// Samples yet to go quiet as it begins, while how fast it is squeezed is found.
    starting: u8,
    /// The gap as the air follows it.
    smooth: [f64; 2],
    #[cfg(test)]
    heard: f64,
}

impl Cavity {
    const OPEN: Self =
        Self { out: 0.0, flow: 0.0, gap: f64::INFINITY, joined: 0.0, begun: false, lifted: 0.0, squeezed: 0.0, squeezing: 0.0, lifting_for: 0.0, starting: 0, smooth: [0.0; 2], #[cfg(test)] heard: 0.0 };
}

/// How fast the air in a bowl follows its gap, in hertz.
const GAP_HEARD: f64 = 500.0;

/// Why a body was made smaller than its object says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smaller {
    /// To fit, as many of it as there are, inside what it is in.
    ToFit,
    /// To half the room's least measure.
    ToRoom,
    /// To weigh no more than the kit's heaviest.
    ToHeaviest,
}

/// The fastest a placed or keyed body moves where its inputs move it, in metres a second.
const HAND_FASTEST: f64 = 4.0;

/// The most bodies one object may have inside another.
pub const MOST_INSIDE: usize = 16;

/// How long a hand takes to come up to its lifting speed, in seconds.
const LIFTING_UP: f64 = 0.03;

/// How fast a hand lifts a striker away, in metres a second, as the air under a bowl knows it,
/// where the launch does not say.
const LIFTING: f64 = 1.0;

/// Air's kinematic viscosity, in square metres a second, by which a closing slit's boundary layer
/// damps the air through it.
const AIR_VISCOSITY: f64 = 1.5e-5;

/// Which body or surface a contact is with.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Contact {
    live: bool,
    a: usize,
    b: usize,
    /// From a to b.
    normal: [f64; 3],
    /// The rigid gap, negative where they overlap.
    gap: f64,
    stiffness: f64,
    lambda: f64,
    met_at: f64,
    phi_a: [f32; MOST_MODES],
    phi_b: [f32; MOST_MODES],
    substeps: usize,
    /// The mass it meets, for timing it again as it deepens.
    mass: f64,
    /// The share of the push friction takes from the speed along the surfaces.
    friction: f64,
    /// The overlap there already was where it began, beyond what a sample of coming together
    /// makes, which it pushes from rather than against: the surfaces meet where they are.
    offset: f64,
    /// The hardest push it gave, in newtons.
    peak: f64,
    /// The sample it began at.
    begun: u64,
    /// Whether it pushed at its last step.
    pushing: bool,
    /// Whether it was softened from a blow shorter than a sample, its knock foretold where it
    /// began (Body::unheard).
    foretold: bool,
    /// Whether it is worked in SUBSTEPS this sample.
    fine: bool,
}

impl Contact {
    const NONE: Self = Self {
        live: false,
        a: 0,
        b: 0,
        normal: [0.0; 3],
        gap: 0.0,
        stiffness: 0.0,
        lambda: 0.0,
        met_at: 0.0,
        phi_a: [0.0; MOST_MODES],
        phi_b: [0.0; MOST_MODES],
        substeps: 1,
        mass: 1.0,
        friction: 0.3,
        offset: 0.0,
        peak: 0.0,
        begun: 0,
        pushing: false,
        foretold: false,
        fine: false,
    };
}

/// The world.
pub struct World {
    rate: f64,
    now: u64,
    shapes: Box<[Arc<Shaped>]>,
    /// Each object's level formula, a level for each mode from the first.
    levels: Box<[Option<Arc<[f32]>>]>,
    templates: [Template; OBJECTS],
    bodies: Box<[Body]>,
    contacts: Box<[Contact]>,
    /// Each object's damage, for each key; a placed object's at key 0.
    damage: Box<[Damage]>,
    air: Air,
    room: Room,
    gravity: f64,
    random: u64,
    happenings: [Option<Happening>; HAPPENINGS],
    told: usize,
    /// What happened to each object this sample, by the `EVENT_` bits, and the speed of each
    /// one's last hit.
    events: [u8; OBJECTS],
    hit_speeds: [f32; OBJECTS],
    /// For each object, why and to what size its latest body was made smaller than it says, and
    /// for one made to fit, the object it fits in.
    held: [Option<(Smaller, f64, usize)>; OBJECTS],
    /// Whether each surface was hit this sample, and the speed of its last hit.
    surface_hits: [bool; SURFACES],
    surface_speeds: [f32; SURFACES],
    /// The sound put into each object this sample.
    inputs: [f32; OBJECTS],
    /// How many contacts are live, so that a world with none passes over them.
    live_contacts: usize,
    /// How many steps the contacts have been worked in, for tests.
    #[cfg(test)]
    worked: u64,
    /// The heaviest a free body may be made, in kilograms.
    heaviest: f64,
    /// How each surface rings.
    tunings: [Tuning; SURFACES],
}

/// What the world is made with.
pub struct Making {
    pub rate: f64,
    /// How many bodies may be at once, the surfaces and placed objects among them.
    pub most_bodies: usize,
    /// Each object's modes, made off the audio thread and shared, and its level formula.
    pub objects: [(Arc<Shaped>, Option<Arc<[f32]>>); OBJECTS],
}

impl World {
    /// The bytes a world of `most_bodies` bodies takes beyond its shapes' tables, at `rate`.
    pub fn memory(rate: f64, most_bodies: usize) -> usize {
        let bodies = most_bodies.max(SURFACES + OBJECTS + 2);
        bodies * size_of::<Body>()
            + MOST_CONTACTS * size_of::<Contact>()
            + OBJECTS * 128 * size_of::<Damage>()
            + OBJECTS * size_of::<Arc<Shaped>>()
            + OBJECTS * size_of::<Option<Arc<[f32]>>>()
            + Air::memory(rate, bodies)
    }

    /// A world, its objects not yet placed: [`World::set`] places them. It allocates.
    pub fn new(making: Making) -> Self {
        let bodies = making.most_bodies.max(SURFACES + OBJECTS + 2);
        // Made now if they are not yet, so that nothing is made while the world plays.
        extras();
        let mut shapes = Vec::with_capacity(OBJECTS);
        let mut levels = Vec::with_capacity(OBJECTS);
        for (shape, level) in making.objects.iter() {
            shapes.push(Arc::clone(shape));
            levels.push(level.clone());
        }
        let empty = Body::empty();
        let mut world = Self {
            rate: making.rate,
            now: 0,
            shapes: shapes.into_boxed_slice(),
            levels: levels.into_boxed_slice(),
            templates: [Template::default(); OBJECTS],
            bodies: vec![empty; bodies].into_boxed_slice(),
            contacts: vec![Contact::NONE; MOST_CONTACTS].into_boxed_slice(),
            damage: vec![Damage::NONE; OBJECTS * 128].into_boxed_slice(),
            air: Air::new(making.rate, bodies),
            room: Room::default(),
            gravity: 9.81,
            random: 0x2545_F491_4F6C_DD1D,
            happenings: [None; HAPPENINGS],
            told: 0,
            events: [0; OBJECTS],
            hit_speeds: [0.0; OBJECTS],
            held: [None; OBJECTS],
            #[cfg(test)]
            worked: 0,
            surface_hits: [false; SURFACES],
            surface_speeds: [0.0; SURFACES],
            inputs: [0.0; OBJECTS],
            live_contacts: 0,
            heaviest: HEAVIEST,
            tunings: [Tuning::default(); SURFACES],
        };
        world.set_room(Room::default());
        world
    }

    /// Sets the room, its surfaces made bodies again where their materials changed.
    pub fn set_room(&mut self, room: Room) {
        let changed = room.surfaces != self.room.surfaces || !self.bodies[0].live;
        self.room = room;
        if changed {
            for face in 0..SURFACES {
                self.make_surface(face);
            }
        }
        self.air.set_room(&self.room);
    }

    pub fn set_listener(&mut self, listener: Listener) {
        self.air.set_listener(listener);
    }

    /// How surface `face` rings, from the next retuning.
    pub fn set_tuning(&mut self, face: usize, tuning: Tuning) {
        let tuning = Tuning {
            pitch: if tuning.pitch.is_finite() { tuning.pitch.clamp(-96.0, 96.0) } else { 0.0 },
            decay: if tuning.decay.is_finite() { tuning.decay.clamp(0.0, 1000.0) } else { 0.0 },
            level: if tuning.level.is_finite() { tuning.level.clamp(0.0, 1e3) } else { 1.0 },
            ..tuning
        };
        if face >= SURFACES || self.tunings[face] == tuning {
            return;
        }
        self.tunings[face] = tuning;
        let body = &mut self.bodies[face];
        if body.live && body.kind == Kind::Surface {
            body.tuned_as(tuning);
        }
    }

    /// The heaviest a free body may be made, in kilograms, from what is made next.
    pub fn set_heaviest(&mut self, heaviest: f64) {
        self.heaviest = if heaviest.is_finite() { heaviest.clamp(0.001, 1e6) } else { HEAVIEST };
    }

    pub fn set_gravity(&mut self, gravity: f64) {
        self.gravity = if gravity.is_finite() { gravity.clamp(-100.0, 100.0) } else { 9.81 };
    }

    /// How the air carries what moves: the distance falloff, 1 as in air and 0 for every body as
    /// loud as at a metre, and the Doppler amount, 1 as in air.
    pub fn set_motion(&mut self, falloff: f64, doppler: f64) {
        self.air.set_motion(falloff, doppler);
    }

    /// The air's levels: of the reflections and of the room's tail, as plain multipliers.
    pub fn set_air_levels(&mut self, reflections: f32, tail: f32) {
        self.air.set_levels(reflections, tail);
    }

    /// Sets object `k` as its inputs and settings stand: a placed one is put in the room, or
    /// moved, and one that is no longer placed taken away.
    pub fn set(&mut self, k: usize, template: Template) {
        let template = template.sound();
        self.templates[k] = template;
        let placed = self.bodies.iter().position(|b| b.live && b.kind == Kind::Placed && b.object == k);
        match (template.role, placed) {
            (Role::Placed, None) => {
                if let Some(slot) = self.free_slot(false) {
                    self.make_object(slot, k, 0, Kind::Placed, 440.0);
                }
            }
            (Role::Placed, Some(_)) => {}
            (_, Some(slot)) => self.bodies[slot].live = false,
            _ => {}
        }
        if template.role != Role::Keys {
            for body in self.bodies.iter_mut().filter(|b| b.live && b.kind == Kind::Key && b.object == k) {
                body.live = false;
            }
        }
        self.fill_inside(k);
        // What placed and keyed bodies are follows the template from here, at the next retuning.
    }

    /// Object `k`'s bodies inside the placed body of the object it is inside, as many as its count:
    /// made where they fit, scattered, at rest, and taken away where there are too many or the
    /// object they are in is gone. Those inside a free body, thrown or struck with, are made with
    /// it ([`World::fill_free`]) and go with it.
    fn fill_inside(&mut self, k: usize) {
        let template = self.templates[k];
        let inside = template.role == Role::Inside && template.within != k;
        let container = inside
            .then(|| self.bodies.iter().position(|b| b.live && !b.gone && b.kind == Kind::Placed && b.object == template.within))
            .flatten();
        let wanted = if container.is_some() { template.count.round() as usize } else { 0 };
        let fits = container.map_or(f64::INFINITY, |c| self.fits(c, wanted));
        let mut have = 0;
        for j in 0..self.bodies.len() {
            let body = &self.bodies[j];
            let Some(within) = body.within else { continue };
            if !body.live || body.object != k {
                continue;
            }
            // Those in a free body are its own, unless this object is no longer inside anything.
            if self.bodies[within].kind == Kind::Free && self.bodies[within].live && inside {
                continue;
            }
            have += 1;
            // Too big for what it is in now, or made small to fit what has since grown: made anew.
            let made_small = matches!(body.held_to, Some((Smaller::ToFit, _)));
            let resize = body.radius > fits * 1.01 || made_small && body.radius < fits * 0.99;
            if have > wanted || body.within != container || resize {
                self.bodies[j].live = false;
                have -= 1;
            }
        }
        if let Some(container) = container {
            self.make_inside(k, container, wanted.saturating_sub(have), fits);
        }
    }

    /// Object `k`'s bodies inside body `c`, made anew as the object now is.
    fn remake_inside(&mut self, k: usize, c: usize) {
        let mut count = 0;
        for body in self.bodies.iter_mut().filter(|b| b.live && b.object == k && b.within == Some(c)) {
            body.live = false;
            count += 1;
        }
        let template = self.templates[k];
        if template.role != Role::Inside || !self.bodies[c].live {
            return;
        }
        let count = if self.bodies[c].kind == Kind::Placed { template.count.round() as usize } else { count.max(1) };
        let fits = self.fits(c, count);
        self.make_inside(k, c, count, fits);
    }

    /// The bodies of every object inside the object free body `c` is made of, made with it.
    fn fill_free(&mut self, c: usize) {
        let object = self.bodies[c].object;
        for k in 0..OBJECTS {
            let template = self.templates[k];
            if template.role == Role::Inside && template.within == object && k != object {
                let wanted = template.count.round() as usize;
                let fits = self.fits(c, wanted);
                self.make_inside(k, c, wanted, fits);
            }
        }
    }

    /// How big, in radius, `count` bodies may be to fit inside body `c`: no more than half what
    /// is within, n r^3 <= R^3 / 2, as spheres poured in fill at most 0.64 of it. Any bigger are
    /// held so, and the player told (Rory: beads that cannot fit, and cannot break, overloaded
    /// the processor).
    fn fits(&self, c: usize, count: usize) -> f64 {
        let room = (self.bodies[c].radius - self.bodies[c].thickness).max(1e-4);
        (room * (0.5 / count.max(1) as f64).cbrt()).min(0.9 * room)
    }

    /// Makes `count` bodies of object `k` inside body `c`, each no bigger in radius than `fits`,
    /// scattered evenly through it and moving with it.
    fn make_inside(&mut self, k: usize, c: usize, count: usize, fits: f64) {
        let within = self.bodies[c].object;
        let inner = self.bodies[c].radius - self.bodies[c].thickness;
        for _ in 0..count {
            let Some(slot) = self.free_slot(false) else { return };
            self.make_object(slot, k, 0, Kind::Free, 440.0);
            if self.bodies[slot].radius > fits {
                let largest = self.largest();
                let heaviest = self.heaviest;
                let body = &mut self.bodies[slot];
                body.most_size = body.size * fits / body.radius;
                body.shape_up(&self.shapes[k], largest, heaviest);
                self.held[k] = body.held_to.map(|(why, size)| (why, size, within));
            }
            let mut random = self.next_random();
            let radius = self.bodies[slot].radius;
            let (centre, room, moving) = {
                let outer = &self.bodies[c];
                (outer.place, (outer.radius - outer.thickness - radius).max(0.0), outer.speed)
            };
            // Somewhere within, evenly through its volume and clear of its wall, and clear of what
            // is in there already where one of 16 tries is, or else where it is clearest: made in
            // one another they would be thrown apart.
            let mut place = centre;
            let mut clearest = f64::MIN;
            for _ in 0..16 {
                let way = unit([draw(&mut random), draw(&mut random), draw(&mut random)], [0.0, 0.0, -1.0]);
                let tried = add(centre, scale(way, room * 0.9 * ((draw(&mut random) + 1.0) / 2.0).cbrt()));
                let clearance = self.bodies.iter().enumerate()
                    .filter(|&(j, other)| j != slot && other.live && other.within == Some(c))
                    .map(|(_, other)| length(sub(other.place, tried)) - other.radius - radius)
                    .fold(f64::MAX, f64::min);
                if clearance > clearest {
                    clearest = clearance;
                    place = tried;
                }
                if clearance >= 0.0 {
                    break;
                }
            }
            let body = &mut self.bodies[slot];
            body.place = place;
            body.speed = moving;
            body.within = Some(c);
            body.made_in = inner;
        }
    }

    /// Forgets every dent and break, and puts every placed and keyed body back as it was made.
    pub fn repair(&mut self) {
        self.damage.fill(Damage::NONE);
        for body in self.bodies.iter_mut().filter(|b| b.live && matches!(b.kind, Kind::Placed | Kind::Key)) {
            body.damage = Damage::NONE;
            body.still = false;
            body.gone = false;
        }
    }

    /// Forgets everything that moves and rings, as a world just made; the damage is kept.
    pub fn forget(&mut self) {
        for body in self.bodies.iter_mut() {
            if body.kind == Kind::Free {
                body.live = false;
            }
            body.re = [0.0; MOST_MODES];
            body.im = [0.0; MOST_MODES];
            body.wobble = 0.0;
            body.spin_left = 0.0;
            body.loudness = 0.0;
        }
        self.contacts.fill(Contact::NONE);
        self.live_contacts = 0;
        self.air.forget();
    }

    /// Follows the notes as they stand: each body struck or thrown by a voice's note goes on
    /// following its pitch while that voice plays it, and a striker pressed on is lifted once its
    /// key is let go. `notes` gives each sounding voice, its note's number, its pitch in hertz,
    /// and whether its key is held.
    pub fn follow(&mut self, notes: &[(usize, u64, f64, bool)]) {
        // A hand lets go over EASING, not at once: what it pressed on is bent by its pressing, and
        // let go in a sample springs back and knocks (Rory: lifting makes almost no sound).
        let easing = (EASING * self.rate).round().max(1.0) as u32;
        for body in self.bodies.iter_mut().filter(|b| b.live) {
            let Some((voice, note)) = body.voice else { continue };
            match notes.iter().find(|(v, ..)| *v == voice) {
                Some(&(_, n, hertz, gate)) if n == note => {
                    if hertz.is_finite() && hertz > 0.0 && body.struck > 0.0 {
                        body.follow = hertz / body.struck;
                    }
                    if !gate && body.held == Held::Pressing {
                        body.held = Held::Easing(easing);
                    }
                }
                // The voice is playing another note, or none: the body keeps where it was.
                _ => {
                    body.voice = None;
                    if body.held == Held::Pressing {
                        body.held = Held::Easing(easing);
                    }
                }
            }
        }
    }

    /// Launches what a note launches.
    pub fn launch(&mut self, launch: Launch) {
        let direction = unit(launch.direction, [0.0, 0.0, 1.0]);
        let speed = if launch.speed.is_finite() { launch.speed.clamp(0.0, 1000.0) } else { 0.0 };
        let hertz = if launch.frequency.is_finite() && launch.frequency > 0.0 { launch.frequency } else { 440.0 };
        match launch.what {
            Launched::Throw { object, from, short_of } => {
                let object = object.min(OBJECTS - 1);
                let Some(slot) = self.free_slot(true) else { return };
                self.make_object(slot, object, launch.key, Kind::Free, hertz);
                let from = finite3(from, [2.5, 1.0, 1.0]);
                let start = match short_of {
                    Some(distance) => {
                        let distance = if distance.is_finite() { distance.max(0.0) } else { 0.0 };
                        let radius = self.bodies[slot].extent(direction);
                        match self.ahead(from, direction, radius, slot) {
                            Some(t) => add(from, scale(direction, (t - distance - 1e-6).max(0.0))),
                            None => from,
                        }
                    }
                    None => from,
                };
                let body = &mut self.bodies[slot];
                body.place = start;
                body.speed = scale(direction, speed);
                body.turning = launch.spin.map(|w| if w.is_finite() { w.clamp(-2000.0, 2000.0) } else { 0.0 });
                body.voice = Some((launch.voice, launch.note));
                self.fill_free(slot);
            }
            Launched::Strike { object, from, point, striker, material, size, mass, hand } => {
                let object = object.min(OBJECTS - 1);
                let Some(target) = self.target(object, launch.key, hertz, from) else { return };
                let Some(slot) = self.free_slot_besides(true, Some(target)) else { return };
                match striker {
                    Striker::Object(k) => {
                        self.make_object(slot, k.min(OBJECTS - 1), launch.key, Kind::Free, hertz);
                        // An object struck with is held by a hand, whose mass is behind it while
                        // it is held: a coconut's half is a hand's few hundred grams, not its own
                        // sixty.
                        self.bodies[slot].hand = if mass.is_finite() { mass.clamp(0.0, 1000.0) } else { 0.0 };
                    }
                    Striker::Ball | Striker::Stick => self.make_striker(slot, striker, material, size, mass),
                }
                let (centre, reach) = {
                    let t = &self.bodies[target];
                    (t.place, t.reach(direction))
                };
                let body = &mut self.bodies[slot];
                if body.form == Shape::Bowl {
                    body.axis = scale(direction, -1.0);
                }
                let distance = if launch.distance.is_finite() { launch.distance.clamp(0.0, 20.0) } else { 0.0 };
                // Just touching at a distance of 0: it begins on the surface, already moving.
                let away = reach + body.extent(scale(direction, -1.0)) + distance - 1e-7;
                body.place = add(centre, scale(direction, away));
                body.speed = scale(direction, -speed);
                body.held = Held::Toward(hand);
                body.lifting = if launch.lifting.is_finite() && launch.lifting > 0.0 { launch.lifting.min(100.0) } else { LIFTING };
                body.voice = Some((launch.voice, launch.note));
                body.struck = hertz;
                body.aimed = Some(target);
                body.turning = launch.spin.map(|w| if w.is_finite() { w.clamp(-2000.0, 2000.0) } else { 0.0 });
                if matches!(striker, Striker::Object(_)) {
                    self.fill_free(slot);
                }
                // Where the target is struck: remembered on the target for the contact to come.
                let target = &mut self.bodies[target];
                target.strike_point_set(point);
                if matches!(target.kind, Kind::Key | Kind::Free) {
                    target.voice = Some((launch.voice, launch.note));
                }
            }
        }
    }

    /// The next sample, left and right, in pascals at the microphones.
    pub fn step(&mut self) -> [f32; 2] {
        self.events = [0; OBJECTS];
        self.surface_hits = [false; SURFACES];
        if self.now.is_multiple_of(u64::from(RETUNED_EVERY)) {
            self.retune();
        }
        let dt = 1.0 / self.rate;
        for body in self.bodies.iter_mut() {
            body.knock = 0.0;
            body.unheard = [0.0; 3];
        }
        // What is inside something that moves is woken by it, and goes with it.
        for k in SURFACES..self.bodies.len() {
            let Some(outer) = self.bodies[k].within else { continue };
            if !self.bodies[k].live {
                continue;
            }
            // Its slot taken by another since, the body it was in is gone.
            if !self.bodies[outer].live || self.bodies[outer].made > self.bodies[k].made {
                self.bodies[k].live = false;
                continue;
            }
            let container = &self.bodies[outer];
            let moving = container.stepping != [0.0; 3] || container.kind == Kind::Free && !container.asleep && length(container.speed) > 0.01;
            if self.bodies[k].asleep && moving {
                let body = &mut self.bodies[k];
                body.asleep = false;
                body.settling = 0.0;
                body.still = false;
            }
        }
        // Gravity, the hands, and the air on what spins: Magnus's force, rho pi r^3 / 2 (w x v),
        // curving a spinning ball's flight, a ping-pong ball's far, a steel ball's hardly.
        for body in self.bodies.iter_mut().filter(|b| b.live && b.kind == Kind::Free && !b.asleep) {
            body.age += 1;
            if body.turning != [0.0; 3] && body.held == Held::No {
                let lift = 0.5 * AIR_DENSITY * std::f64::consts::PI * body.radius.powi(3) / body.mass.max(1e-9);
                let curve = cross(body.turning, body.speed);
                for axis in 0..3 {
                    body.speed[axis] += (lift * curve[axis] * dt).clamp(-1.0, 1.0);
                }
            }
            match body.held {
                Held::No => body.speed[2] -= self.gravity * dt,
                Held::Pressing => {
                    // The hand leans on it at five times gravity, the way it came.
                    for (s, t) in body.speed.iter_mut().zip(body.press) {
                        *s += t * 50.0 * dt;
                    }
                }
                Held::Easing(left) => {
                    // Less and less, and then it lifts it away.
                    let share = f64::from(left) / (EASING * self.rate).max(1.0);
                    for (s, t) in body.speed.iter_mut().zip(body.press) {
                        *s += t * 50.0 * share * dt;
                    }
                    body.held = if left > 1 { Held::Easing(left - 1) } else { Held::Away };
                }
                _ => {}
            }
            body.was = body.speed;
        }
        self.find_contacts();
        // Each contact is timed again as it stands, as one that has gone deep is stiffer than
        // it began: a sample is worked once, or SUBSTEPS times where any contact would turn more
        // than 0.4 radians in a sample or began short, and a contact is softened where even
        // that is not enough.
        let mut substeps = 0;
        let unsinking = (-1.0 / (UNSINKING * self.rate)).exp();
        for k in 0..self.scanned() {
            if !self.contacts[k].live {
                continue;
            }
            // Against the wall of what it is inside, the overlap it began with fades, and it is
            // pushed out to where the wall is over a few milliseconds: kept, a marble sunk half a
            // millimetre into its box's wall as it was shaken was pushed by nothing there, and so
            // rubbed by nothing, and ran round inside the wall at 0.6 m/s long after the rest had
            // settled, until it struck them and they all clicked (Rory).
            let (a, b) = (self.contacts[k].a, self.contacts[k].b);
            if self.bodies[a].within == Some(b) || self.bodies[b].within == Some(a) {
                self.contacts[k].offset *= unsinking;
            }
            let contact = self.contacts[k];
            let moved = self.moved(&contact);
            let deep = (-contact.gap + moved - contact.offset).max(1e-12);
            let ringing = |stiffness: f64| (1.5 * stiffness * deep.sqrt() / contact.mass).sqrt();
            // Softened as it goes only where even its steps could not hold it: a spring softened
            // while it is pressed gives back less than it took, which took a tenth of a hard
            // ball's speed for every softening, steel on steel keeping 0.56 of it and not 0.9.
            // Its time is held to FASTEST where it begins.
            let most = 0.4 * SUBSTEPS as f64 * self.rate;
            let mut w = ringing(contact.stiffness);
            if w > most {
                self.contacts[k].stiffness *= (most / w).powi(2);
                w = most;
            }
            // A contact settled, its bodies resting or pressed together and no longer coming
            // together or apart, rings only far above anything heard: softened until a sample
            // holds it, it is worked once, where a coconut's halves pressed rim on rim were worked
            // 64 times a sample for as long as the key was held (Rory: the instance fell 13 ms
            // behind).
            // So is a gentle one, its surfaces met slower than GENTLE: a rim rattling and rolling
            // on what it lies on began a contact every few samples, each worked 64 times a sample
            // (Rory: a coconut's half let fall made the processor spike).
            let settled = contact.met_at < GENTLE
                || (self.now - contact.begun) as f64 > SETTLED * self.rate
                    && closing(&self.bodies[contact.a], &self.bodies[contact.b], contact.normal).abs() < SETTLED_SPEED;
            if settled {
                let held = 0.4 * self.rate;
                if w > held {
                    self.contacts[k].stiffness *= (held / w).powi(2);
                    w = held;
                }
                self.contacts[k].substeps = 1;
            }
            let needed = if w > 0.4 * self.rate || self.contacts[k].substeps > 1 { SUBSTEPS } else { 1 };
            self.contacts[k].fine = needed > 1;
            substeps = substeps.max(needed);
        }
        for body in self.bodies.iter_mut() {
            body.touching = false;
            body.resting = false;
        }
        if substeps > 0 {
            for contact in self.contacts.iter().filter(|c| c.live) {
                self.bodies[contact.a].touching = true;
                self.bodies[contact.b].touching = true;
                let below = &self.bodies[contact.b];
                if contact.normal[2] < -0.5 && (below.kind != Kind::Free || below.asleep) {
                    self.bodies[contact.a].support = 0.02;
                }
            }
            #[cfg(test)]
            {
                self.worked += substeps as u64;
            }
            // Each contact is worked in as many steps as it needs, and each body in as many as its
            // finest contact: all worked in the finest, every body touching anything was turned
            // 64 times a sample for one hard blow anywhere, and 16 marbles shaken in a box fell
            // behind (Rory). A contact or body worked once is worked at the first step.
            for body in self.bodies.iter_mut() {
                body.fine = false;
            }
            for k in 0..self.contacts.len() {
                let contact = self.contacts[k];
                if contact.live && contact.fine {
                    self.bodies[contact.a].fine = true;
                    self.bodies[contact.b].fine = true;
                }
            }
            let dt_sub = dt / substeps as f64;
            for step in 0..substeps {
                for k in 0..self.contacts.len() {
                    let fine = self.contacts[k].fine;
                    if self.contacts[k].live && (fine || step == 0) {
                        self.push(k, if fine { dt_sub } else { dt });
                    }
                }
                for body in self.bodies.iter_mut().filter(|b| b.live && b.touching && (b.fine || step == 0)) {
                    let dt_body = if body.fine {
                        body.turn_sub();
                        dt_sub
                    } else {
                        body.turn();
                        dt
                    };
                    // A body in a contact moves a step at a time with the speed the step gave it,
                    // so that where it is next sample is where its contact took it: moved by its
                    // speed at the sample's end, a body turned about in a contact jumped, and a
                    // hard ball lost half its speed off a wall.
                    if body.kind == Kind::Free && !body.asleep && body.held != Held::Away {
                        for axis in 0..3 {
                            body.place[axis] += body.speed[axis] * dt_body;
                        }
                    }
                }
            }
            // What the blows stopped or started of each free body, toward the listener.
            for body in self.bodies.iter_mut().filter(|b| b.live && b.touching && b.kind == Kind::Free) {
                for axis in 0..3 {
                    body.speed[axis] = if body.speed[axis].is_finite() { body.speed[axis].clamp(-1000.0, 1000.0) } else { 0.0 };
                }
                body.knock += dot(sub(sub(body.speed, body.was), body.unheard), body.toward) / dt;
            }
        }
        // Where each bowl's mouth faces something, how far its rim is from it. One still is not
        // worked, its air with it, and its air begins again as it stands when it is woken: carried
        // on from where it was, a half gone still while its fellow was lifted away jumped.
        for k in SURFACES..self.bodies.len() {
            if self.bodies[k].still {
                self.bodies[k].cavity.begun = false;
            }
            if self.bodies[k].live && self.bodies[k].form == Shape::Bowl && !self.bodies[k].still {
                if self.bodies[k].held == Held::Away {
                    // A hand comes up to its speed over LIFTING_UP, as hands do: at once, the air
                    // was yanked, and heard by how it is squeezed it knocked.
                    let lifting = self.bodies[k].lifting;
                    let cavity = &mut self.bodies[k].cavity;
                    cavity.lifting_for += dt;
                    let up = (cavity.lifting_for / LIFTING_UP).min(1.0);
                    cavity.lifted += lifting * up * up * (3.0 - 2.0 * up) * dt;
                }
                let (gap, joined, fresh) = self.bowl_gap(k);
                // No faster than a rim moves, whatever the geometry says: a step in it would push
                // all the air between at once. But a bowl made this sample, or what its mouth
                // closes on, its striker beginning already touching, begins with its air at rest
                // as the gap stands: slid there, the gap pushed out air no blow had, a whump on
                // every clap of the coconuts but the first.
                let cavity = &mut self.bodies[k].cavity;
                let was = cavity.gap;
                let most = RIM_FASTEST * dt;
                if fresh || !was.is_finite() {
                    cavity.gap = gap;
                    cavity.begun = false;
                } else {
                    cavity.gap = was + (gap - was).clamp(-most, most);
                }
                cavity.joined = joined;
            }
        }
        // Free bodies move; every body not touching rings on.
        let mut out = [0.0f32; 2];
        for body in self.bodies.iter_mut().filter(|b| b.live && matches!(b.kind, Kind::Placed | Kind::Key)) {
            if body.stepping != [0.0; 3] {
                body.place = add(body.place, body.stepping);
            }
        }
        // Nothing gets out of what it is inside: a bead shaken through the wall in a sample is put
        // back, and its way out stopped. Only one through it, deeper than any contact presses: put
        // back at the first touch and its way out turned back in, every bead bounced off the wall
        // as hard as it came, never rolled, and a marble in a still box ran round it for good.
        for k in SURFACES..self.bodies.len() {
            let Some(outer) = self.bodies[k].within else { continue };
            if !self.bodies[k].live || !self.bodies[outer].live {
                continue;
            }
            let (centre, room, moving) = {
                let o = &self.bodies[outer];
                ((o.place), (o.radius - o.thickness).max(1e-4), o.speed)
            };
            let body = &mut self.bodies[k];
            let out = sub(body.place, centre);
            let distance = length(out);
            let most = (room - body.radius).max(0.0) + THROUGH * body.radius;
            if distance > most && distance > 1e-12 {
                let way = scale(out, 1.0 / distance);
                body.place = add(centre, scale(way, most));
                let relative = sub(body.speed, moving);
                let outward = dot(relative, way);
                if outward > 0.0 {
                    body.speed = sub(body.speed, scale(way, outward));
                }
            }
        }
        let now = self.now;
        for (index, body) in self.bodies.iter_mut().enumerate() {
            if !body.live {
                continue;
            }
            if body.kind == Kind::Free && !body.asleep && body.held != Held::Away {
                if !body.touching {
                    for axis in 0..3 {
                        body.place[axis] += body.speed[axis] * dt;
                    }
                }
                if body.form == Shape::Bowl {
                    // Its turning goes where its angular momentum says as its axis turns: a bowl
                    // turns more easily about a diameter than about its axis, and so precesses as
                    // a top, and rolls round on its rim as Euler's disk does.
                    let momentum = body.momentum();
                    body.axis = unit(add(body.axis, scale(cross(body.turning, body.axis), dt)), body.axis);
                    body.turning = body.turned_by(momentum);
                }
                // Out of the room only through an open face.
                if !body.outside && self.room.beyond(body.place).any(|face| self.room.surfaces[face].is_none()) {
                    body.outside = true;
                }
            }
            if body.still && !body.touching && body.knock == 0.0 {
                self.air.give(index, 0.0);
                continue;
            }
            let input = if body.shape < OBJECTS { self.inputs[body.shape] } else { 0.0 };
            if body.template.sound == Sound::Through && input != 0.0 {
                let push = (f64::from(input) * body.mass * IN_PUSH * dt) as f32;
                let shape = body.struck_shape;
                body.struck_by(&shape, push);
            }
            body.driven(dt);
            if !body.touching {
                body.turn();
            }
            body.catch_due(now);
            let mut pressure = body.pressure(self.rate, input);
            if body.form == Shape::Bowl {
                let air = body.cavity_sound(dt);
                #[cfg(test)]
                {
                    body.cavity.heard = air;
                }
                pressure += air;
            }
            body.peak = body.peak.max(pressure.abs() as f32);
            self.air.give(index, pressure as f32);
        }
        self.spin_down(dt);
        let heard = self.air.hear();
        out[0] += heard[0];
        out[1] += heard[1];
        self.now += 1;
        out
    }

    // --- Making bodies ---

    /// A slot for a new body: one not live; for something free, failing that, the quietest free
    /// body's.
    fn free_slot(&mut self, may_take: bool) -> Option<usize> {
        self.free_slot_besides(may_take, None)
    }

    /// A free slot, or with `may_take` the quietest free or keyed body's, other than `besides`,
    /// one made this sample, or a striker on its way: each is silent, and so the quietest, and a
    /// strike's striker took its own target's place, and a chord's notes one another's.
    fn free_slot_besides(&mut self, may_take: bool, besides: Option<usize>) -> Option<usize> {
        let first = SURFACES;
        if let Some(slot) = (first..self.bodies.len()).find(|&k| !self.bodies[k].live) {
            return Some(slot);
        }
        if !may_take {
            return None;
        }
        let slot = (first..self.bodies.len())
            .filter(|&k| {
                let body = &self.bodies[k];
                Some(k) != besides
                    && matches!(body.kind, Kind::Free | Kind::Key)
                    && body.made != self.now
                    && !matches!(body.held, Held::Toward(_))
            })
            .min_by(|&a, &b| self.bodies[a].loudness.total_cmp(&self.bodies[b].loudness))?;
        self.end_contacts_of(slot);
        Some(slot)
    }

    fn end_contacts_of(&mut self, body: usize) {
        for contact in self.contacts.iter_mut().filter(|c| c.live && (c.a == body || c.b == body)) {
            contact.live = false;
            self.live_contacts -= 1;
        }
    }

    /// How far a sphere of `radius` at `from` goes along the unit `direction` before it meets a
    /// closed surface or a placed or keyed body, other than body `besides`; nothing where it meets
    /// none.
    fn ahead(&self, from: [f64; 3], direction: [f64; 3], radius: f64, besides: usize) -> Option<f64> {
        let mut nearest = if self.room.holds(from) { self.room.ahead(from, direction, radius) } else { None };
        for (k, body) in self.bodies.iter().enumerate() {
            if k == besides || !body.live || !matches!(body.kind, Kind::Placed | Kind::Key) {
                continue;
            }
            // A sphere of the two radii about the body, met along the ray.
            let reach = body.reach(scale(direction, -1.0)) + radius;
            let towards = sub(body.place, from);
            let along = dot(towards, direction);
            let across = dot(towards, towards) - along * along;
            if along <= 0.0 || across > reach * reach {
                continue;
            }
            let t = (along - (reach * reach - across).sqrt()).max(0.0);
            nearest = Some(nearest.map_or(t, |n: f64| n.min(t)));
        }
        nearest
    }

    /// The body struck for object `k` at `key`: the placed one; the key's, made if it is not
    /// there; or, for one launched only, a new one made at rest at `from`, to be struck away.
    fn target(&mut self, k: usize, key: u8, hertz: f64, from: [f64; 3]) -> Option<usize> {
        let template = self.templates[k];
        match template.role {
            Role::Launched => {
                let slot = self.free_slot(true)?;
                self.make_object(slot, k, key, Kind::Free, hertz);
                self.bodies[slot].place = finite3(from, [2.5, 1.5, 1.0]);
                self.fill_free(slot);
                Some(slot)
            }
            Role::Placed => self.bodies.iter().position(|b| b.live && b.kind == Kind::Placed && b.object == k),
            Role::Keys => {
                if let Some(found) =
                    self.bodies.iter().position(|b| b.live && b.kind == Kind::Key && b.object == k && b.key == key)
                {
                    self.bodies[found].struck = hertz;
                    self.bodies[found].follow = 1.0;
                    return Some(found);
                }
                let slot = self.free_slot(true)?;
                self.make_object(slot, k, key, Kind::Key, hertz);
                Some(slot)
            }
            _ => None,
        }
    }

    fn make_surface(&mut self, face: usize) {
        let room = self.room;
        let body = &mut self.bodies[face];
        *body = Body::empty();
        let Some(material) = room.surfaces[face] else {
            return;
        };
        let props = material.properties();
        let [w, d, h] = room.size;
        let (along, across) = match face {
            0 | 1 => (w, d),
            2 | 4 => (w, h),
            _ => (d, h),
        };
        let side = along.min(across).max(0.5);
        body.live = true;
        body.kind = Kind::Surface;
        body.shape = SURFACE;
        body.material = props;
        body.form = Shape::Plate;
        body.modes = SURFACE_MODES;
        body.size = side;
        body.thickness = props.thickness;
        body.follow = 1.0;
        body.mass = props.density * props.thickness * along * across;
        body.radius = 0.0;
        body.area = along * across;
        body.volume = 0.0;
        body.place = room.centre_of(face);
        body.template = Template { level: 1.0, material, ..Template::default() };
        body.tuned_as(self.tunings[face]);
        for m in 0..MOST_MODES {
            body.ratios[m] = extras()[SURFACE - OBJECTS].ratio(m);
        }
        let mut random = self.random ^ (face as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for spread in body.spread.iter_mut() {
            *spread = draw(&mut random) as f32;
        }
    }

    /// Makes body `slot` of object `k`, at `key`, struck by a note at `hertz`.
    fn make_object(&mut self, slot: usize, k: usize, key: u8, kind: Kind, hertz: f64) {
        let now = self.now;
        self.end_contacts_of(slot);
        let template = self.templates[k];
        let damage = match kind {
            Kind::Placed => self.damage[k * 128],
            Kind::Key => self.damage[k * 128 + usize::from(key & 0x7F)],
            _ => Damage::NONE,
        };
        let seed = self.next_random();
        let body = &mut self.bodies[slot];
        *body = Body::empty();
        body.made = now;
        body.live = true;
        body.kind = kind;
        body.shape = k;
        body.object = k;
        body.key = key;
        body.template = template;
        body.damage = damage;
        body.struck = hertz;
        body.follow = 1.0;
        body.form = template.shape;
        body.modes = self.shapes[k].count();
        body.place = template.place;
        if kind == Kind::Key {
            body.place[0] += (f64::from(key) - 60.0) * template.spacing;
        }
        let mut random = seed;
        for spread in body.spread.iter_mut() {
            *spread = draw(&mut random) as f32;
        }
        let largest = 0.5 * self.room.size.iter().copied().fold(f64::INFINITY, f64::min);
        body.shape_up(&self.shapes[k], largest, self.heaviest);
        if kind == Kind::Free {
            self.held[k] = body.held_to.map(|(why, size)| (why, size, 0));
        }
        let body = &mut self.bodies[slot];
        let (up, round) = (f64::from(template.mouth_elevation).to_radians(), f64::from(template.mouth_direction).to_radians());
        body.axis = unit([up.cos() * round.sin(), up.cos() * round.cos(), up.sin()], [0.0, 0.0, 1.0]);
    }

    fn make_striker(&mut self, slot: usize, striker: Striker, material: Material, size: f64, mass: f64) {
        let now = self.now;
        self.end_contacts_of(slot);
        let props = material.properties();
        let body = &mut self.bodies[slot];
        *body = Body::empty();
        body.made = now;
        let (shape, form, size, thickness) = match striker {
            Striker::Stick => {
                let size = if size > 0.0 { size } else { 0.35 };
                (STICK, Shape::Rod, size, size / 30.0)
            }
            _ => {
                let size = if size > 0.0 { size } else { 0.03 };
                (BALL, Shape::Ball, size, size)
            }
        };
        body.live = true;
        body.kind = Kind::Free;
        body.shape = shape;
        body.object = OBJECTS;
        body.form = form;
        body.material = props;
        body.template = Template {
            shape: form,
            material,
            size,
            thickness,
            level: 1.0,
            ..Template::default()
        };
        body.modes = if form == Shape::Rod { 6 } else { 3 };
        body.size = size;
        body.thickness = thickness;
        body.lowest = form.lowest(size, thickness, &props);
        body.follow = 1.0;
        body.mass = if mass > 0.0 && mass.is_finite() { mass } else { form.mass(size, thickness, &props) };
        body.radius = form.radius(size, thickness);
        body.turn_inertia = turn_inertia(form, body.mass, size);
        body.area = form.area(size, thickness);
        body.volume = form.volume(size, thickness);
        body.strike_at = if form == Shape::Rod { 1.0 } else { 0.5 };
        for m in 0..MOST_MODES {
            body.ratios[m] = pick(&self.shapes, shape).ratio(m);
        }
    }

    // --- Contacts ---

    /// Finds the contacts this sample: those that go on, with their gaps and normals found again,
    /// and those that begin.
    /// How far bowl `k`'s rim is from what its mouth faces, the mean around the rim, which is
    /// how far the rim's centre is from it: a closed surface, or another bowl's mouth facing it,
    /// as two halves of a coconut are clapped; its radius, as good as open, where it faces
    /// nothing nearer. And whether it is another bowl's.
    fn bowl_gap(&self, k: usize) -> (f64, f64, bool) {
        let body = &self.bodies[k];
        let (rim, a) = body.rim();
        let centre = add(body.place, rim);
        // Closed in by so much as its mouth faces it, from not at all at 45 degrees to wholly at
        // 30: a step would push all the air between at once.
        let closed = |facing: f64| {
            let x = ((facing - FACING) / (1.0 - FACING) * 2.0).clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        // Every distance smooth to the last: one stopped at the radius in a sample, a rim opening at
        // 3 m/s stopped dead there, and the air, heard by how fast its squeezing changes, knocked.
        let far = 4.0 * a;
        let (mut gap, mut joined, mut fresh) = (far, 0.0f64, body.made == self.now);
        for face in 0..SURFACES {
            if let Some((inward, by)) = self.room.plane(face, centre)
                && by > -a
            {
                let by = far + (by.clamp(0.0, far) - far) * closed(-dot(body.axis, inward));
                gap = gap.min(by);
            }
        }
        // A slab's faces close it in as the room's do, where the rim is over one: a board a coconut
        // is clopped on, a table a bowl is turned over on.
        for (j, other) in self.bodies.iter().enumerate() {
            let Some(half) = other.half else { continue };
            if j == k || !other.live || other.kind == Kind::Free {
                continue;
            }
            for axis in 0..3 {
                for side in [-1.0, 1.0] {
                    let mut outward = [0.0; 3];
                    outward[axis] = side;
                    let by = (centre[axis] - other.place[axis]) * side - half[axis];
                    let over = (0..3).filter(|&o| o != axis).all(|o| (centre[o] - other.place[o]).abs() < half[o] + 0.5 * a);
                    if over && by > -0.2 * a {
                        let by = far + (by.clamp(0.0, far) - far) * closed(-dot(body.axis, outward));
                        gap = gap.min(by);
                    }
                }
            }
        }
        for (j, other) in self.bodies.iter().enumerate() {
            if j == k || !other.live || other.form != Shape::Bowl {
                continue;
            }
            let (their_rim, _) = other.rim();
            let between = sub(add(other.place, their_rim), centre);
            // Square to the axis as they stand, and along it as far apart as the hand has taken
            // the other: taken across from the lifted distance, a half drawn away seemed to slide
            // off the other, and its air kinked as it did.
            let along = dot(between, body.axis);
            let across = length(sub(between, scale(body.axis, along)));
            let along = along + other.cavity.lifted;
            // Wholly within half its radius of true and fading out by a whole one, as rims overlap
            // all round until one is off the other; and pressed a little into it is still on it.
            let lined_up = (2.0 - 2.0 * across / a).clamp(0.0, 1.0) * ((along + 0.25 * a) / (0.2 * a)).clamp(0.0, 1.0);
            let by = far + (along.clamp(0.0, far) - far) * closed(-dot(body.axis, other.axis)) * lined_up;
            if by < gap {
                gap = by;
                fresh |= other.made == self.now;
            }
            // Their air is one as they close, and two as they part, by degrees: switched, the
            // volume halved in a sample as two halves drew apart, and their air jumped.
            joined = joined.max((1.0 - by / a).max(0.0).powi(2));
        }
        (a * ((gap + body.cavity.lifted) / a).tanh(), joined, fresh)
    }

    /// The most a free body may be across: half the room's least measure.
    fn largest(&self) -> f64 {
        0.5 * self.room.size.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// How many of the contacts' slots to look through: none where none is live, as a quiet
    /// world's samples went on looking through all of them twice.
    fn scanned(&self) -> usize {
        if self.live_contacts == 0 { 0 } else { self.contacts.len() }
    }

    fn find_contacts(&mut self) {
        // Those held: their geometry again, and those that have parted ended.
        for k in 0..self.scanned() {
            if !self.contacts[k].live {
                continue;
            }
            let (a, b) = (self.contacts[k].a, self.contacts[k].b);
            // A striker taken away meets nothing more: it moves no more and rings on, and its
            // surface's swing could keep a contact from ever parting, pushing forever.
            if self.bodies[a].held == Held::Away || self.bodies[b].held == Held::Away {
                self.contacts[k].live = false;
                self.live_contacts -= 1;
                continue;
            }
            // A striker on its way to be lifted that has pushed and pushes no more has struck: its
            // hand lifts it, as a thumb goes past a tine it has plucked. Against what is free, a blow
            // that chatters goes on while they come together, as a block drives a ball. Waiting for the bodies to part,
            // a ringing tine swinging back into the thumb kept it there, buzzing.
            let held = |j: usize| self.bodies[j].held == Held::Toward(Hand::Lifts);
            let fixed = |j: usize| matches!(self.bodies[j].kind, Kind::Placed | Kind::Key);
            let leaving = fixed(a) || fixed(b) || closing(&self.bodies[a], &self.bodies[b], self.contacts[k].normal) <= 0.0;
            if (held(a) || held(b)) && self.contacts[k].peak > 0.0 && !self.contacts[k].pushing && leaving {
                self.part(k);
                continue;
            }
            match self.geometry(a, b) {
                // Apart by more than a centimetre is apart, whatever the modes say they reach.
                Some((_, gap)) if gap > PARTED => self.part(k),
                Some((normal, gap)) if self.bodies[a].live && self.bodies[b].live => {
                    self.contacts[k].normal = normal;
                    self.contacts[k].gap = gap;
                    let contact = self.contacts[k];
                    let reach = self.moved(&contact);
                    if gap - reach + contact.offset > 0.0 && closing(&self.bodies[a], &self.bodies[b], normal) <= 0.0 {
                        self.part(k);
                    }
                }
                _ => self.part(k),
            }
        }
        // New ones: every moving body against every other and the surfaces.
        for a in SURFACES..self.bodies.len() {
            let body = &self.bodies[a];
            if !body.live || body.kind != Kind::Free || body.asleep || body.held == Held::Away || body.gone {
                continue;
            }
            for b in 0..self.bodies.len() {
                if b == a || !self.bodies[b].live || self.bodies[b].held == Held::Away || self.bodies[b].gone {
                    continue;
                }
                // What is inside something meets only it and what else is inside it.
                let (inside_a, inside_b) = (self.bodies[a].within, self.bodies[b].within);
                if (inside_a.is_some() || inside_b.is_some()) && inside_a != Some(b) && inside_b != Some(a) && inside_a != inside_b {
                    continue;
                }
                // A pair of free bodies is found once, from the lower; pieces of one blow do not meet
                // for their first tenth of a second.
                if self.bodies[b].kind == Kind::Free && !self.bodies[b].asleep && b < a {
                    continue;
                }
                let family = self.bodies[a].family;
                if family != 0
                    && self.bodies[b].family == family
                    && (self.bodies[a].age.min(self.bodies[b].age) as f64) < 0.1 * self.rate
                {
                    continue;
                }
                // A striker aimed at a key meets no other key of its object: bars laid closer than
                // they are wide overlap, and a key's striker rang its neighbours (Rory).
                if let Some(target) = self.bodies[a].aimed
                    && b != target
                    && self.bodies[b].kind == Kind::Key
                    && self.bodies[b].object == self.bodies[target].object
                {
                    continue;
                }
                // Near enough to meet first, which is cheap and rarely so; only then whether they
                // are met already, which goes through every contact.
                let Some((normal, gap)) = self.geometry(a, b) else { continue };
                if gap >= 0.0 {
                    continue;
                }
                if self.contacts.iter().any(|c| c.live && ((c.a == a && c.b == b) || (c.a == b && c.b == a))) {
                    continue;
                }
                // A contact begins from what a sample or two of coming together makes: an overlap
                // deeper than that was there already, and is passed through rather than thrown
                // apart.
                let coming = closing(&self.bodies[a], &self.bodies[b], normal);
                let both_free = self.bodies[b].kind == Kind::Free;
                let fresh = !both_free || -gap <= 3.0 * coming.max(0.0) / self.rate + 1e-4;
                if gap < 0.0 && coming > -1e-3 && fresh {
                    self.begin(a, b, normal, gap);
                }
            }
        }
    }

    /// The normal from body `a` toward `b` and the gap between them, for a free body `a`; nothing
    /// where they are too far apart to be worth looking at.
    fn geometry(&self, a: usize, b: usize) -> Option<([f64; 3], f64)> {
        let (one, two) = (&self.bodies[a], &self.bodies[b]);
        // A body inside another meets its inner wall: the way out from the middle through it, and
        // what is left of the room inside.
        for (inner, outer, sign) in [(one, two, 1.0), (two, one, -1.0)] {
            if inner.within == Some(if sign > 0.0 { b } else { a }) {
                let out = sub(inner.place, outer.place);
                let distance = length(out);
                let way = if distance > 1e-12 { scale(out, 1.0 / distance) } else { [0.0, 0.0, -1.0] };
                let room = (outer.radius - outer.thickness).max(1e-4);
                return Some((scale(way, sign), room - inner.radius - distance));
            }
        }
        if two.kind == Kind::Surface {
            let met = self.room.against(b, one.place, one.radius, !one.outside);
            if one.form == Shape::Bowl {
                return met.map(|(normal, gap)| (normal, gap + one.radius - one.extent(normal)));
            }
            return met;
        }
        if let Some(half) = two.half {
            let low = sub(two.place, half);
            let high = add(two.place, half);
            let nearest = std::array::from_fn(|axis| one.place[axis].clamp(low[axis], high[axis]));
            let between = sub(nearest, one.place);
            let distance = length(between);
            let normal = if distance > 1e-9 { scale(between, 1.0 / distance) } else { [0.0, 0.0, -1.0] };
            return Some((normal, distance - one.extent(normal)));
        }
        if let Some(half) = one.half {
            // A box moving into a body: seen from the body, the other way round.
            let low = sub(one.place, half);
            let high = add(one.place, half);
            let nearest = std::array::from_fn(|axis| two.place[axis].clamp(low[axis], high[axis]));
            let between = sub(two.place, nearest);
            let distance = length(between);
            let normal = if distance > 1e-9 { scale(between, 1.0 / distance) } else { [0.0, 0.0, 1.0] };
            return Some((normal, distance - two.extent(scale(normal, -1.0))));
        }
        let between = sub(two.place, one.place);
        let near = one.radius + two.radius + 0.05;
        if dot(between, between) > near * near {
            return None;
        }
        // Two bowls mouth to mouth meet rim on rim: the other's rim is a plane, and this one's
        // meets it where it reaches furthest toward it, off its centre where they are not true,
        // so that pressed together they rock shut. Taken centre to centre, the push went through
        // the middle of a half that came down along its own axis, and it stayed tilted for good.
        if one.form == Shape::Bowl && two.form == Shape::Bowl && dot(one.axis, two.axis) < -FACING {
            let (their_rim, theirs) = two.rim();
            let (own_rim, own) = one.rim();
            let face = add(two.place, their_rim);
            let off = sub(add(one.place, own_rim), face);
            let across = length(sub(off, scale(two.axis, dot(off, two.axis))));
            if across < theirs.max(own) {
                let normal = scale(two.axis, -1.0);
                let nearest = add(one.place, one.arm(normal));
                return Some((normal, dot(sub(nearest, face), two.axis)));
            }
        }
        let distance = length(between);
        let normal = if distance > 1e-12 { scale(between, 1.0 / distance) } else { [0.0, 0.0, -1.0] };
        Some((normal, distance - one.extent(normal) - two.extent(scale(normal, -1.0))))
    }

    fn begin(&mut self, a: usize, b: usize, normal: [f64; 3], gap: f64) {
        let Some(k) = self.contacts.iter().position(|c| !c.live) else { return };
        let point_a = self.bodies[a].strike_point();
        // Where a slab is met along its length, from its south end, which for a tine is the held
        // end: a ball on a bar's middle loses the modes still there, as a strike would; anything
        // else anywhere.
        let anywhere = (draw(&mut self.random) as f32 + 1.0) / 2.0;
        let along = match (self.bodies[b].half, self.bodies[b].form.has_places()) {
            (Some(half), true) if half[1] > 1e-6 => {
                let from_south = self.bodies[a].place[1] - (self.bodies[b].place[1] - half[1]);
                ((from_south / (2.0 * half[1])).clamp(0.0, 1.0)) as f32
            }
            _ => anywhere,
        };
        let point_b = self.bodies[b].strike_fresh_take().unwrap_or(along);
        let (one, two) = (&self.bodies[a], &self.bodies[b]);
        let met_at = closing(one, two, normal).max(0.0);
        let combined = one.material.against(&two.material);
        let back = scale(normal, -1.0);
        let (curve_a, curve_b) = (one.curve(normal), two.curve(back));
        let curvature = match (curve_a > 0.0, curve_b > 0.0 && two.half.is_none() && two.kind != Kind::Surface) {
            (true, true) => 1.0 / (1.0 / curve_a + 1.0 / curve_b),
            (true, false) => curve_a,
            (false, true) => curve_b,
            (false, false) => 0.01,
        };
        let mut stiffness = 4.0 / 3.0 * combined * curvature.max(1e-5).sqrt();
        // The mass the contact meets, all that moves where it touches: each body's rigid mass and
        // each of its modes that pushes back, a quarter of the body's over its shape there
        // squared, all of them moving at once, so 1 / m = the sum of 1 / M and phi^2 / (M / 4)
        // over both bodies. It is often far lighter than either body, and the contact is timed
        // by it, or it would ring faster than it is worked.
        let give = |body: &Body, point: f32, shaped: &Shaped, toward: [f64; 3]| -> f64 {
            let mut rigid = 1.0 / body.inertia();
            // A bowl met off its centre also turns: lighter, by the arm's square over its inertia.
            if body.form == Shape::Bowl && body.kind == Kind::Free && body.turn_inertia > 0.0 {
                let twist = cross(body.arm(toward), toward);
                rigid += dot(twist, twist) / body.turn_inertia;
            }
            if body.hollow() <= 0.0 || !body.mass.is_finite() || body.kind == Kind::Surface && body.mass > 1e3 {
                return rigid;
            }
            let modal = body.mass / 4.0 / body.hollow();
            // A bowl met near its pole hardly moves there in its modes, and meets the contact by
            // little more than its rigid mass.
            let shapes: f64 = (0..body.modes).map(|m| f64::from(shaped.at(m, point) * body.rung_toward(toward, m)).powi(2)).sum();
            rigid + shapes / modal
        };
        let yielding = give(one, point_a, pick(&self.shapes, one.shape), normal) + give(two, point_b, pick(&self.shapes, two.shape), back);
        let mass = if yielding > 0.0 && yielding.is_finite() { 1.0 / yielding } else { one.mass };
        // The contact is a spring, stiffest at its deepest, on the lightest mass it meets: it
        // rings at w = sqrt(1.5 K sqrt(deepest) / m), the deepest being what the blow presses in
        // or what the body's own weight does, whichever is more. It is worked often enough that
        // w is under 0.4 radians a step, and softened until it is no faster than FASTEST radians
        // a sample, which keeps its push and loses only what is above half the rate.
        let v = met_at.max(0.05);
        let weight = if one.kind == Kind::Free { one.mass * self.gravity.abs() } else { 0.0 };
        let deepest = |stiffness: f64| {
            let blow = (5.0 * mass * v * v / (4.0 * stiffness)).powf(0.4);
            let rest = (weight / stiffness).powf(2.0 / 3.0);
            blow.max(rest).max(1e-12)
        };
        let ringing = |stiffness: f64| (1.5 * stiffness * deepest(stiffness).sqrt() / mass).sqrt();
        let most = 0.4 * self.rate;
        let w = ringing(stiffness);
        // A gentle one is worked once a sample, and so softened by the depth its blow will reach
        // until a sample holds it: softened by the depth it begins at, nothing, two steel marbles
        // meeting at 0.36 m/s stopped dead in a sample, and their knock cracked (Rory).
        let gentle = met_at < GENTLE;
        let substeps = if w <= most || gentle { 1 } else { SUBSTEPS };
        // Softened, it is heard as it would be unsoftened: see Body::unheard.
        let foretold = gentle && w > most;
        let most = if gentle { most } else { FASTEST * self.rate };
        if w > most {
            // w goes as K^0.4 at the blow's depth and K^(1/6) at rest's; the blow's law is the
            // faster to come down, and the loop makes sure of the other.
            stiffness *= (most / w).powf(2.5);
            for _ in 0..8 {
                let w = ringing(stiffness);
                if w <= most {
                    break;
                }
                stiffness *= (most / w).powi(6);
            }
        }
        // The lesser of the two materials', times what each object's bounce makes of it.
        let bounce = |t: &Template| if t.bounce.is_finite() { t.bounce.clamp(0.0, 100.0) } else { 1.0 };
        let restitution = (one.material.bounce_with(&two.material) * bounce(&one.template) * bounce(&two.template)).min(1.0);
        let mut contact = Contact {
            live: true,
            a,
            b,
            normal,
            gap,
            stiffness,
            lambda: 8.0 * (1.0 - restitution) / (5.0 * restitution.max(0.05) * met_at.max(0.2)),
            met_at,
            phi_a: [0.0; MOST_MODES],
            phi_b: [0.0; MOST_MODES],
            substeps,
            mass,
            friction: one.material.rubs_with(&two.material),
            offset: 0.0,
            peak: 0.0,
            begun: self.now,
            pushing: false,
            foretold,
            fine: false,
        };
        let (shape_a, shape_b) = (pick(&self.shapes, one.shape), pick(&self.shapes, two.shape));
        for m in 0..MOST_MODES {
            contact.phi_a[m] = if m < one.modes { shape_a.at(m, point_a) * one.rung_toward(normal, m) } else { 0.0 };
            contact.phi_b[m] = if m < two.modes { shape_b.at(m, point_b) * two.rung_toward(back, m) } else { 0.0 };
        }
        let overlap = -gap + self.moved(&contact);
        let fair = 3.0 * met_at / self.rate + 1e-6;
        contact.offset = (overlap - fair).max(0.0);
        if met_at >= TOLD_HIT {
            let key = [a, b].iter().find(|&&j| self.bodies[j].kind == Kind::Key).map(|&j| self.bodies[j].key);
            self.happened(Happening { kind: HappeningKind::Hit, one: self.code(a), other: self.code(b), speed: met_at as f32, key });
        }
        if foretold {
            let (ia, ib) = (self.bodies[a].inertia(), self.bodies[b].inertia());
            let blow = (1.0 + restitution) * met_at / (1.0 / ia + 1.0 / ib);
            for (j, inertia, sign) in [(a, ia, -1.0), (b, ib, 1.0)] {
                let body = &mut self.bodies[j];
                if inertia.is_finite() && body.kind == Kind::Free {
                    body.knock += sign * blow / inertia * dot(normal, body.toward) / (1.0 / self.rate);
                }
            }
        }
        self.contacts[k] = contact;
        self.live_contacts += 1;
        // Only a bump wakes what sleeps; what comes to rest on it leaves it be.
        if self.bodies[b].asleep && met_at > BUMP {
            self.bodies[b].settling = 0.0;
            self.bodies[b].asleep = false;
        }
    }

    /// How far the two surfaces of `contact` have moved toward each other by their modes, held
    /// to half a radius: against a surface, the body's own, as a thin soft shell's lowest
    /// mode, linear, would bend it further than it is wide and let it sink through the floor;
    /// between two bodies, the larger's, as a kalimba's tine, a millimetre thick, swings its tip
    /// further than that toward the thumb that plucks it again, and smoothly, as a ringing body
    /// swings through it fast. Held to the smaller's and clipped, a ringing tine's surface flipped from one end of a millimetre to the other as it
    /// swung, and every pluck of a ringing tine clicked (Rory).
    fn moved(&self, contact: &Contact) -> f64 {
        let (one, two) = (&self.bodies[contact.a], &self.bodies[contact.b]);
        let moved = one.surface_moved(&contact.phi_a) + two.surface_moved(&contact.phi_b);
        let smaller = match (one.kind == Kind::Surface, two.kind == Kind::Surface) {
            (true, _) => two.radius,
            (_, true) => one.radius,
            _ => one.radius.max(two.radius),
        };
        let most = 0.5 * smaller.max(1e-4);
        if one.kind == Kind::Surface || two.kind == Kind::Surface {
            moved.clamp(-most, most)
        } else {
            most * (moved / most).tanh()
        }
    }


    /// Works contact `k` over a step of `dt` seconds.
    fn push(&mut self, k: usize, dt: f64) {
        let contact = self.contacts[k];
        let (a, b) = (contact.a, contact.b);
        let normal = contact.normal;
        let moved = self.moved(&contact);
        let rigid = closing(&self.bodies[a], &self.bodies[b], normal);
        let overlap = -contact.gap + moved - contact.offset;
        let mut force = 0.0;
        if overlap > 0.0 {
            // The damping follows the bodies coming together, not their surfaces ringing: a
            // ringing surface's speed, clamped where the force would pull, would be rectified
            // into a push, and a piece on a piece would bounce higher each time. Nor does it
            // take the push away altogether, as it would for a body drifting off faster than it
            // came, which a resting or buzzing contact does: a surface then sinks into what it
            // touches unresisted, and meets the whole of Hertz's force at once when it turns.
            let rate = rigid;
            force = contact.stiffness * overlap * overlap.sqrt() * (1.0 + contact.lambda * rate).max(0.2);
            // A gentle or settled contact, softened to be worked once a sample, rings at a few
            // kilohertz where a real one rings far above hearing and dies at once: it is damped
            // critically, c = 2 sqrt(k m), k its stiffness at its depth, so that what rests on it
            // does not bounce on it. Undamped, steel marbles lying on one another chattered at
            // some 2 kHz in bursts, a pulse wave as they settled (Rory).
            let settled = (self.now - contact.begun) as f64 > SETTLED * self.rate && contact.substeps == 1;
            if settled {
                let k = 1.5 * contact.stiffness * overlap.sqrt();
                force = (force + 2.0 * (k * contact.mass).sqrt() * rate).max(0.0);
            }
            if !force.is_finite() {
                force = 0.0;
            }
            force = force.min(1e9);
        }
        let impulse = force * dt;
        // What sleeps is held still by what only rests on it, met at no speed, as a pile settles
        // from the bottom up; only a bump wakes it. Pushed awake by it, a marble lying under
        // another fell back asleep at the sample's end, its speed stopped, and so every sample,
        // the contact catching and letting go of it a pulse at some 215 Hz (Rory: the last of
        // the beads settling buzzed as a pulse wave).
        let resting = contact.met_at <= BUMP;
        let held = |body: &Body| if body.asleep && resting { f64::INFINITY } else { body.inertia() };
        let (ia, ib) = (held(&self.bodies[a]), held(&self.bodies[b]));
        if impulse > 0.0 {
            // Along the normal, and friction along the surfaces where they touch, each surface
            // moving there by its body's speed and its turning: w x r, r from its centre to the
            // touch. Friction takes the sliding away, but no more than stops it, by the mass the
            // touch has along the surfaces, 1 / (1/ma + ra^2/Ia + 1/mb + rb^2/Ib): a ball thrown
            // spinning skids, grips, and rolls.
            let (one, two) = (&self.bodies[a], &self.bodies[b]);
            let free = |inertia: f64, body: &Body| inertia.is_finite() && body.turn_inertia > 0.0;
            let (turns_a, turns_b) = (free(ia, one), free(ib, two));
            let arm_a = if turns_a { one.arm(normal) } else { [0.0; 3] };
            let arm_b = if turns_b { two.arm(scale(normal, -1.0)) } else { [0.0; 3] };
            let surface_a = add(one.speed, cross(one.turning, arm_a));
            let surface_b = add(two.speed, cross(two.turning, arm_b));
            let relative = sub(surface_a, surface_b);
            let along = scale(normal, dot(relative, normal));
            let sliding = sub(relative, along);
            let slide = length(sliding);
            let rub = if slide > 1e-9 { scale(sliding, 1.0 / slide) } else { [0.0; 3] };
            let give = |inertia: f64, turns: bool, arm: [f64; 3], body: &Body| {
                let moves = if inertia.is_finite() { 1.0 / inertia } else { 0.0 };
                let spins = if turns { dot(arm, arm) / body.turn_inertia } else { 0.0 };
                moves + spins
            };
            let gives = give(ia, turns_a, arm_a, one) + give(ib, turns_b, arm_b, two);
            let rubbed = if gives > 0.0 { (contact.friction * impulse).min(slide / gives) } else { 0.0 };
            // Rolling, a soft body gives way ahead of where it touches and is slowed: a share of
            // the push, 0.02 (1 - restitution), against its turning across the normal; and
            // turning about the normal, as a top on the floor, is rubbed down by its friction.
            let roll = (0.02 * (1.0 - one.material.restitution.min(two.material.restitution))).max(0.002);
            for (k, inertia, turns, arm, sign) in [(a, ia, turns_a, arm_a, -1.0), (b, ib, turns_b, arm_b, 1.0)] {
                if !inertia.is_finite() {
                    continue;
                }
                let body = &mut self.bodies[k];
                let rub_force = scale(rub, sign * rubbed);
                for axis in 0..3 {
                    body.speed[axis] += rub_force[axis] / inertia;
                }
                if turns {
                    let twist = cross(arm, rub_force);
                    let reach = length(arm);
                    let about = scale(normal, dot(body.turning, normal));
                    let across = sub(body.turning, about);
                    let slowed = |w: [f64; 3], by: f64| {
                        let size = length(w);
                        if size > 1e-12 { scale(w, 1.0 - (by / size).min(1.0)) } else { w }
                    };
                    let across = slowed(across, roll * impulse * reach / body.turn_inertia);
                    let about = slowed(about, contact.friction * impulse * 0.1 * reach / body.turn_inertia);
                    body.turning = add(add(across, about), body.turned_by(twist));
                }
                // Woken by a bump, it settles again from the start: still counted settled, it fell
                // back asleep, its speed stopped dead, at once, and so at every bump of a bead
                // running round its egg, each stop a knock, a burst of them (Rory). What only lies
                // on it, met at no speed, does not: a pile would never settle.
                if body.asleep && contact.met_at > BUMP {
                    body.settling = 0.0;
                }
                body.asleep = false;
            }
            for (k, inertia, turns, arm, sign) in [(a, ia, turns_a, arm_a, -1.0), (b, ib, turns_b, arm_b, 1.0)] {
                if inertia.is_finite() {
                    let body = &mut self.bodies[k];
                    for axis in 0..3 {
                        body.speed[axis] += sign * normal[axis] * impulse / inertia;
                    }
                    if contact.foretold {
                        for axis in 0..3 {
                            body.unheard[axis] += sign * normal[axis] * impulse / inertia;
                        }
                    }
                    // A bowl is pushed where it touches, off its centre: the push turns it, which
                    // rocks it on its dome and tips it onto its rim.
                    if turns && body.form == Shape::Bowl {
                        let twist = cross(arm, scale(normal, sign * impulse));
                        body.turning = add(body.turning, body.turned_by(twist));
                    }
                }
            }
            self.bodies[a].struck_by(&contact.phi_a, impulse as f32);
            self.bodies[b].struck_by(&contact.phi_b, impulse as f32);
        }
        let contact = &mut self.contacts[k];
        contact.peak = contact.peak.max(force);
        contact.pushing = force > 0.0;
        // The gap closes by how fast they come together.
        contact.gap -= closing(&self.bodies[a], &self.bodies[b], normal) * dt;
    }

    /// Contact `k` parts: what the blow did is done to both, and a held striker's hand does as it
    /// says.
    fn part(&mut self, k: usize) {
        let contact = self.contacts[k];
        self.contacts[k].live = false;
        self.live_contacts -= 1;
        let (a, b) = (contact.a, contact.b);
        // The hand does as it says with its striker, whichever of the two it is: a pair of free
        // bodies is held in the order they were found, a ball struck as often first as last.
        for (held, toward) in [(a, contact.normal), (b, scale(contact.normal, -1.0))] {
            if let Held::Toward(hand) = self.bodies[held].held {
                let body = &mut self.bodies[held];
                body.held = match hand {
                    Hand::Lifts => Held::Away,
                    Hand::Presses => Held::Pressing,
                    Hand::LetsFall => Held::No,
                };
                if body.held == Held::Pressing {
                    body.press = toward;
                    body.speed = scale(toward, 0.05);
                }
            }
        }
        // They part no faster than they met: a contact gives back no more than it took, whatever
        // its arithmetic did with a body that bent a long way.
        let parting = -closing(&self.bodies[a], &self.bodies[b], contact.normal);
        let most = contact.met_at.max(0.05);
        if parting > most {
            let excess = parting - most;
            let (ia, ib) = (self.bodies[a].inertia(), self.bodies[b].inertia());
            let share_a = if ia.is_finite() && ib.is_finite() { ib / (ia + ib) } else if ia.is_finite() { 1.0 } else { 0.0 };
            let normal = contact.normal;
            for axis in 0..3 {
                self.bodies[a].speed[axis] += normal[axis] * excess * share_a;
                self.bodies[b].speed[axis] -= normal[axis] * excess * (1.0 - share_a);
            }
        }
        if contact.met_at > 0.0 {
            self.blown(a, contact.met_at, contact.normal);
            self.blown(b, contact.met_at, scale(contact.normal, -1.0));
        }
    }

    /// Body `k` has been struck at `speed` metres a second, from `toward`: its wobble, and what
    /// fails of it past its strength.
    fn blown(&mut self, k: usize, speed: f64, toward: [f64; 3]) {
        if !self.bodies[k].live || self.bodies[k].kind == Kind::Surface {
            return;
        }
        let now = self.now;
        let rate = self.rate;
        let body = &mut self.bodies[k];
        let template = body.template;
        body.wobble += template.wobble * (speed / 3.0) as f32;
        let strength = if template.strength > 0.0 { template.strength } else { body.material.strength };
        let past = speed / strength.max(0.01) - 1.0;
        if past <= 0.0 {
            return;
        }
        let mut random = self.random ^ now.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (k as u64) << 40;
        if template.rattle > 0.0 {
            let chance = (f64::from(template.rattle) * past.min(1.0)) as f32;
            for m in 0..body.modes {
                if (draw(&mut random) as f32 + 1.0) / 2.0 < chance {
                    let after = ((draw(&mut random) + 1.0) / 2.0 * 0.3 * rate) as u64;
                    body.caught_at[m] = now + after;
                }
            }
        }
        let mut pieces: [Option<(f64, [f64; 3])>; MOST_PIECES] = [None; MOST_PIECES];
        let mut count = 0;
        let shards = template.shards.round().clamp(1.0, 8.0) as usize;
        let mut lose = |body: &mut Body, m: usize, random: &mut u64| {
            if body.damage.broken & (1 << m) == 0 {
                body.damage.broken |= 1 << m;
                // Each mode lost is so many shards, each a little apart in pitch and way.
                for _ in 0..shards {
                    if count >= pieces.len() {
                        break;
                    }
                    let hertz = body.mode_hertz(m) * (1.75 + 0.45 * draw(random));
                    let away = unit(
                        [
                            -toward[0] + draw(random) * 0.8,
                            -toward[1] + draw(random) * 0.8,
                            -toward[2].abs() + 0.6 + draw(random) * 0.3,
                        ],
                        [0.0, 0.0, 1.0],
                    );
                    pieces[count] = Some((hertz, scale(away, 0.35 * speed + 1.0)));
                    count += 1;
                }
            }
        };
        match template.breaks.unwrap_or(body.material.failure) {
            Failure::Dents => {
                for m in 0..body.modes {
                    let step = (draw(&mut random) + draw(&mut random) + draw(&mut random)) / 1.7;
                    body.damage.detune[m] += (0.3 * past * step) as f32;
                }
            }
            Failure::Cracks => {
                body.damage.deadness *= 1.0 + (0.4 * past) as f32;
                if (draw(&mut random) + 1.0) / 2.0 < (0.35 * past).min(1.0) {
                    let m = ((draw(&mut random) + 1.0) / 2.0 * body.modes as f64) as usize % body.modes.max(1);
                    lose(body, m, &mut random);
                }
            }
            Failure::Shatters => {
                let whole = past > 1.0 || body.damage.broken.count_ones() as usize * 2 >= body.modes;
                let many = if whole { body.modes } else { (past * 1.5).ceil() as usize };
                for _ in 0..many.min(body.modes) {
                    let m = (0..body.modes).find(|&m| body.damage.broken & (1 << m) == 0);
                    let Some(m) = m else { break };
                    // From a mode at random among those still whole.
                    let skip = ((draw(&mut random) + 1.0) / 2.0 * body.modes as f64) as usize;
                    let m = (0..body.modes)
                        .map(|j| (m + skip + j) % body.modes)
                        .find(|&j| body.damage.broken & (1 << j) == 0)
                        .unwrap_or(m);
                    lose(body, m, &mut random);
                }
            }
            Failure::Never => {}
        }
        let kind_of_body = body.kind;
        let (object, key, kind, damage, place, (material, props), thickness, level, spin, reach) = (
            body.object,
            body.key,
            body.kind,
            body.damage,
            body.place,
            (body.template.material, body.material),
            body.thickness,
            body.template.level,
            body.template.spin,
            body.radius,
        );
        let breaks_spinning = matches!(template.breaks.unwrap_or(body.material.failure), Failure::Shatters | Failure::Dents);
        self.random = random;
        match kind {
            Kind::Placed => self.damage[object * 128] = damage,
            Kind::Key => self.damage[object * 128 + usize::from(key & 0x7F)] = damage,
            _ => {}
        }
        let failed = match template.breaks.unwrap_or(self.bodies[k].material.failure) {
            Failure::Dents => Some(HappeningKind::Dented),
            Failure::Cracks => Some(HappeningKind::Cracked),
            Failure::Shatters => Some(HappeningKind::Shattered),
            Failure::Never => None,
        };
        if let Some(kind) = failed {
            let key = (kind_of_body == Kind::Key).then_some(key);
            let pieces = pieces.iter().flatten().count() as u32;
            self.happened(Happening { kind, one: self.code(k), other: pieces, speed: speed as f32, key });
        }
        let family = now.wrapping_mul(64).wrapping_add(k as u64) | 1;
        for (n, (hertz, speed)) in pieces.into_iter().flatten().enumerate() {
            let Some(slot) = self.free_slot(true) else { break };
            // Each just clear of what it broke from, along the way it flies.
            let away = unit(speed, [0.0, 0.0, 1.0]);
            let from = add(place, scale(away, reach + 0.012 + 0.004 * n as f64));
            self.make_piece(slot, hertz, speed, from, (material, props), thickness * 0.7, level, spin, breaks_spinning);
            self.bodies[slot].family = family;
            // A piece is known by what it broke from.
            self.bodies[slot].object = object;
        }
        // Shattered whole, it is gone, and lets out what was inside it to fall where it will: an
        // egg shaker shattered went on holding its beads, shaken as an egg no one could hear,
        // and what was in it met it no more as an egg but as a sphere they lay inside (Rory).
        let modes = self.bodies[k].modes.min(32);
        let whole = self.bodies[k].damage.broken.count_ones() as usize >= modes;
        if whole && failed == Some(HappeningKind::Shattered) && !self.bodies[k].template.holds_on {
            self.bodies[k].gone = true;
            self.end_contacts_of(k);
            if self.bodies[k].kind == Kind::Free {
                self.bodies[k].live = false;
            }
            for body in self.bodies.iter_mut().filter(|b| b.live && b.within == Some(k)) {
                body.within = None;
                body.asleep = false;
                body.settling = 0.0;
                body.still = false;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn make_piece(
        &mut self,
        slot: usize,
        hertz: f64,
        speed: [f64; 3],
        place: [f64; 3],
        (material, props): (Material, Properties),
        thickness: f64,
        level: f32,
        spin: f32,
        spins: bool,
    ) {
        let now = self.now;
        self.end_contacts_of(slot);
        let spin_for = if spin > 0.0 {
            f64::from(spin)
        } else if spins {
            0.6 + 0.4 * (draw(&mut self.random) + 1.0)
        } else {
            0.0
        };
        let body = &mut self.bodies[slot];
        *body = Body::empty();
        body.made = now;
        let thickness = thickness.max(5e-4);
        let size = Shape::Bar.size_for(hertz, thickness, &props).min(0.3);
        body.live = true;
        body.kind = Kind::Free;
        body.shape = PIECE;
        body.object = OBJECTS;
        body.form = Shape::Bar;
        body.material = props;
        // A piece is far stronger for its size than what it broke from, and does not break again.
        body.template = Template {
            shape: Shape::Bar,
            material,
            size,
            thickness,
            level,
            spin: spin_for as f32,
            strength: 1e6,
            ..Template::default()
        };
        body.modes = 4;
        body.size = size;
        body.thickness = thickness;
        body.lowest = Shape::Bar.lowest(size, thickness, &props);
        body.follow = 1.0;
        body.mass = Shape::Bar.mass(size, thickness, &props);
        body.radius = Shape::Bar.radius(size, thickness).max(0.004);
        body.turn_inertia = turn_inertia(Shape::Bar, body.mass, size);
        body.area = Shape::Bar.area(size, thickness);
        body.volume = Shape::Bar.volume(size, thickness);
        body.place = place;
        body.place[2] = body.place[2].max(body.radius + 0.02);
        body.speed = speed;
        for (m, spread) in body.spread.iter_mut().enumerate() {
            *spread = ((m as f32) * 0.37).sin();
        }
        for m in 0..MOST_MODES {
            body.ratios[m] = extras()[PIECE - OBJECTS].ratio(m);
        }
    }

    /// Bodies asleep with a spin to give tick as Euler's disk does, and those that have stopped
    /// and gone quiet are taken away.
    fn spin_down(&mut self, dt: f64) {
        let rate = self.rate;
        let mut floor_blows = 0.0f32;
        let farthest = FARTHEST;
        let listener = self.air.listener_place();
        // Slow enough to settle goes with gravity: weightless, a ball drifting off a floor it
        // touched is still flying, and settles only once it has all but stopped.
        let still = STILL * (self.gravity.abs() / 9.81).clamp(0.05, 1.0);
        for k in SURFACES..self.bodies.len() {
            let body = &mut self.bodies[k];
            if !body.live {
                continue;
            }
            if body.kind == Kind::Free {
                let far = length(sub(body.place, listener)) > farthest || !body.place.iter().all(|x| x.is_finite());
                let lost = body.held == Held::Toward(Hand::Lifts) && body.age as f64 > 2.0 * rate;
                let lost = lost || matches!(body.held, Held::Toward(_)) && body.age as f64 > 4.0 * rate;
                // What is inside something stays, asleep, until it is shaken.
                let done = (body.asleep || body.held == Held::Away) && body.spin_left <= 0.0 && body.loudness < SILENT && body.within.is_none();
                if far || lost || (done && body.age as f64 > 0.05 * rate) {
                    body.live = false;
                    continue;
                }
                // Coming to rest on something.
                body.resting = body.support > 0.0;
                body.support -= dt;
                // What still rolls or spins is moving, by how fast its surface goes.
                let speed = length(body.speed).max(length(body.turning) * body.radius);
                // A bowl leaning on its rim is slow only for a moment before it tips, and one
                // put to sleep there would lie leaning for good: it settles only lying level,
                // mouth up or down.
                let level = body.form != Shape::Bowl || body.axis[2].abs() > LEVEL_BOWL;
                if !body.asleep && body.held == Held::No && speed < still && body.resting && level {
                    body.settling += dt;
                    if body.settling > SETTLING {
                        body.asleep = true;
                        body.speed = [0.0; 3];
                        body.turning = [0.0; 3];
                        if !body.spun && body.template.spin > 0.0 {
                            body.spun = true;
                            body.spin_total = f64::from(body.template.spin);
                            body.spin_left = body.spin_total;
                            body.spin_phase = 0.0;
                        }
                    }
                } else if speed >= still {
                    body.settling = 0.0;
                }
            }
            if body.kind == Kind::Key && body.loudness < SILENT && body.voice.is_none() && body.age as f64 > rate {
                body.live = false;
                continue;
            }
            body.age += u64::from(body.kind != Kind::Free);
            if body.spin_left > 0.0 {
                let left = body.spin_left;
                let total = body.spin_total.max(1e-3);
                let hertz = spin_rate(total, left);
                body.spin_phase += hertz * dt;
                if body.spin_phase >= 1.0 {
                    body.spin_phase -= 1.0;
                    // Each tick a blow on the rim where it touches, which goes round, weaker as
                    // it settles; and on the floor under it.
                    let tilt = (left / total).powf(1.0 / 3.0);
                    let blow = (body.mass * 0.2 * tilt) as f32;
                    body.ticks = body.ticks.wrapping_add(1);
                    let place = (body.ticks as f32 * 0.381_966).fract();
                    let phi: [f32; MOST_MODES] = std::array::from_fn(|m| {
                        if m < body.modes { libm::cosf((m as f32 + 2.0) * place * std::f32::consts::PI) } else { 0.0 }
                    });
                    body.struck_by(&phi, blow);
                    body.knock += f64::from(blow) / body.mass / dt * 0.05;
                    floor_blows += blow;
                }
                body.spin_left -= dt;
            }
        }
        if floor_blows > 0.0 && self.bodies[0].live {
            let floor = &mut self.bodies[0];
            let place = (self.now as f32 * 0.618_034).fract();
            let phi: [f32; MOST_MODES] = std::array::from_fn(|m| {
                if m < floor.modes { libm::sinf((m as f32 + 1.0) * place * std::f32::consts::PI) } else { 0.0 }
            });
            floor.struck_by(&phi, floor_blows);
        }
    }

    /// Retunes every body's modes and finds the air's paths again.
    fn retune(&mut self) {
        let listener = self.air.listener_place();
        let largest = self.largest();
        let heaviest = self.heaviest;
        for k in 0..self.bodies.len() {
            if !self.bodies[k].live {
                continue;
            }
            // A placed or keyed body is as its object is now; one free, as it was made.
            if matches!(self.bodies[k].kind, Kind::Placed | Kind::Key) {
                let template = self.templates[self.bodies[k].object];
                let body = &mut self.bodies[k];
                // Changed, it is tuned again before it is struck: what a blow puts into each
                // mode is found at the retuning.
                if body.template != template {
                    body.still = false;
                }
                body.template = template;
                let mut place = template.place;
                if body.kind == Kind::Key {
                    place[0] += (f64::from(body.key) - 60.0) * template.spacing;
                }
                // Moved by its inputs, it goes there over the next retuning at the speed that takes,
                // so that what it meets feels it move, as an egg shaker's beads feel its shell;
                // made, or moved half a metre at once, it is put there.
                let way = sub(place, body.place);
                // Within a micrometre it is there: stepped toward by what rounding leaves, it never
                // stopped, and woke what was inside it every retuning.
                if body.made == self.now || length(way) > 0.5 || length(way) < 1e-6 || !way.iter().all(|x| x.is_finite()) {
                    body.place = place;
                    body.stepping = [0.0; 3];
                    body.speed = [0.0; 3];
                } else {
                    // No faster than a hand moves it: a modulation that steps, as a new note's
                    // envelope begins again from nothing, threw an egg shaker 3 cm in a third of a
                    // millisecond and its beads at each other at 8 m/s.
                    let most = HAND_FASTEST / self.rate * f64::from(RETUNED_EVERY);
                    let way = if length(way) > most { scale(way, most / length(way)) } else { way };
                    body.stepping = scale(way, 1.0 / f64::from(RETUNED_EVERY));
                    body.speed = scale(body.stepping, self.rate);
                }
                body.shape_up(pick(&self.shapes, body.shape), largest, heaviest);
            }
            // What is inside something is as its object is now too, where it is and as it moves:
            // made once and kept, its size and material and all did not follow (Rory). But what
            // changes its size, or the room within what it is in, makes them all anew, scattered
            // and at rest: grown where they lay they would lie in one another and in the wall,
            // and be thrown apart at once (Rory). Their modes' pitches move them without.
            if let Some(c) = self.bodies[k].within
                && self.bodies[k].kind == Kind::Free
                && self.bodies[k].live
            {
                let object = self.bodies[k].object;
                let template = self.templates[object];
                let was = self.bodies[k].template;
                let inner = self.bodies[c].radius - self.bodies[c].thickness;
                let shaped = |t: &Template| (t.shape, t.size, t.thickness, t.tuned, if t.tuned { t.pitch } else { 0.0 }, t.modes);
                if shaped(&was) != shaped(&template) || (inner - self.bodies[k].made_in).abs() > 1e-6 {
                    self.remake_inside(object, c);
                } else if was != template {
                    let body = &mut self.bodies[k];
                    body.template = template;
                    body.still = false;
                    body.shape_up(pick(&self.shapes, body.shape), largest, heaviest);
                }
            }
            if self.bodies[k].still {
                let body = &self.bodies[k];
                self.air.place(k, body.place, body.live, &self.room);
                continue;
            }
            let level_table = self.levels.get(self.bodies[k].shape).and_then(|t| t.clone());
            let shaped = pick(&self.shapes, self.bodies[k].shape);
            let body = &mut self.bodies[k];
            for m in 0..MOST_MODES {
                body.struck_shape[m] = if m < body.modes { shaped.at(m, body.strike_at) } else { 0.0 };
            }
            body.toward = unit(sub(listener, body.place), [0.0, 1.0, 0.0]);
            body.tune(self.rate, level_table.as_deref());
            body.loudness = body.measure();
            if body.loudness < SILENT * 1e-3 && !body.touching && body.spin_left <= 0.0 {
                body.re = [0.0; MOST_MODES];
                body.im = [0.0; MOST_MODES];
                // Still from here, where nothing moves it or is put into it: its last tuning is
                // kept for when it is struck, and what it gave out has died away.
                let resting = body.kind != Kind::Free || body.asleep || body.held == Held::Away;
                let fed = matches!(body.template.sound, Sound::FromWhere | Sound::Through);
                if resting && !fed && body.knock == 0.0 && body.heard_speed.abs() < 1e-12 && body.heard_knock.abs() < 1e-12 {
                    body.still = true;
                    body.heard_speed = 0.0;
                    body.heard_knock = 0.0;
                    body.envelope = 0.0;
                }
            }
            self.air.place(k, body.place, body.live, &self.room);
        }
        for k in 0..self.bodies.len() {
            if !self.bodies[k].live {
                self.air.place(k, [0.0; 3], false, &self.room);
            }
        }
        self.air.retune();
    }

    fn next_random(&mut self) -> u64 {
        draw(&mut self.random);
        self.random
    }

    /// What a body is called by, for telling of it: 1 to [`OBJECTS`] an object, 101 to 106 a piece
    /// of one, 201 a ball striker and 202 a stick, 301 to 306 a surface of the room, the floor,
    /// the ceiling, and the north, east, south, and west walls.
    pub fn code(&self, k: usize) -> u32 {
        let body = &self.bodies[k];
        match (body.kind, body.shape) {
            (Kind::Surface, _) => 301 + k as u32,
            (_, PIECE) => 101 + body.object as u32,
            (_, BALL) => 201,
            (_, STICK) => 202,
            (_, shape) => 1 + shape.min(OBJECTS - 1) as u32,
        }
    }

    fn happened(&mut self, happening: Happening) {
        // An object's own body, struck or struck with, or failing; the pieces it broke into.
        let object = |code: u32| (1..=OBJECTS as u32).contains(&code).then(|| code as usize - 1);
        match happening.kind {
            HappeningKind::Hit => {
                for code in [happening.one, happening.other] {
                    if let Some(k) = object(code) {
                        self.events[k] |= EVENT_HIT;
                        self.hit_speeds[k] = happening.speed;
                    }
                    if (301..301 + SURFACES as u32).contains(&code) {
                        let face = code as usize - 301;
                        self.surface_hits[face] = true;
                        self.surface_speeds[face] = happening.speed;
                    }
                }
            }
            _ => {
                if let Some(k) = object(happening.one) {
                    self.events[k] |= EVENT_BROKE | if happening.other > 0 { EVENT_SHARDS } else { 0 };
                }
            }
        }
        let at = self.told % HAPPENINGS;
        self.happenings[at] = Some(happening);
        self.told += 1;
    }

    /// The happenings since they were last taken, oldest first, at most the last
    /// [`HAPPENINGS`] of them.
    pub fn take(&mut self, mut each: impl FnMut(Happening)) {
        let first = self.told.saturating_sub(HAPPENINGS);
        for n in first..self.told {
            if let Some(happening) = self.happenings[n % HAPPENINGS].take() {
                each(happening);
            }
        }
    }

    /// What happened to each object in the last sample, by the `EVENT_` bits.
    pub fn events(&self) -> [u8; OBJECTS] {
        self.events
    }

    /// Whether surface `face` was hit in the last sample, and the speed of its last hit.
    pub fn surface_hit(&self, face: usize) -> (bool, f32) {
        (self.surface_hits[face], self.surface_speeds[face])
    }

    /// The speed of object `k`'s last hit, in metres a second.
    /// Why, and to what size in metres, object `k`'s latest body was made smaller than it says,
    /// and for one made to fit, the object it fits in.
    pub fn held(&self, k: usize) -> Option<(Smaller, f64, usize)> {
        self.held[k.min(OBJECTS - 1)]
    }

    pub fn hit_speed(&self, k: usize) -> f32 {
        self.hit_speeds[k]
    }

    /// How far object `k` is broken, 0 whole to 1 all gone, at its worst: its placed body's, a
    /// key's, or a free body's of it about the room; with how many of its keys are damaged and
    /// the worst of them. Each is 1 - (1 - the modes gone) (1 - 1 / its deadness)
    /// (1 - its mean detuning / 2 semitones), any of them alone breaking it as much.
    pub fn damage_of(&self, k: usize) -> (f32, u32, Option<u8>) {
        let modes = self.templates[k].modes.clamp(1, MOST_MODES);
        let extent = |damage: &Damage| {
            let gone = (damage.broken & ((1u64 << modes) - 1) as u32).count_ones() as f32 / modes as f32;
            let dead = 1.0 - 1.0 / damage.deadness.max(1.0);
            let detuned = damage.detune[..modes].iter().map(|d| d.abs()).sum::<f32>() / modes as f32;
            let extent = 1.0 - (1.0 - gone) * (1.0 - dead) * (1.0 - (detuned / 2.0).min(1.0));
            if extent.is_finite() { extent.clamp(0.0, 1.0) } else { 0.0 }
        };
        let (mut worst, mut keys, mut worst_key) = (0.0f32, 0, None);
        match self.templates[k].role {
            Role::Placed => worst = extent(&self.damage[k * 128]),
            Role::Keys => {
                for key in 0..128u8 {
                    let at = extent(&self.damage[k * 128 + usize::from(key)]);
                    if at > 1e-3 {
                        keys += 1;
                        if at > worst {
                            worst = at;
                            worst_key = Some(key);
                        }
                    }
                }
            }
            _ => {}
        }
        for body in self.bodies.iter().filter(|b| b.live && b.kind == Kind::Free && b.shape == k && b.object == k) {
            worst = worst.max(extent(&body.damage));
        }
        (worst, keys, worst_key)
    }

    /// How many pieces are about the room, and how many free bodies are moving.
    pub fn tally(&self) -> (u32, u32) {
        let mut pieces = 0;
        let mut moving = 0;
        for body in self.bodies.iter().filter(|b| b.live && b.kind == Kind::Free) {
            pieces += u32::from(body.shape == PIECE);
            moving += u32::from(!body.asleep && body.held != Held::Away);
        }
        (pieces, moving)
    }

    /// The sound put into each object for the next sample, at full scale 1.
    pub fn set_inputs(&mut self, inputs: [f32; OBJECTS]) {
        self.inputs = inputs.map(|x| if x.is_finite() { x.clamp(-16.0, 16.0) } else { 0.0 });
    }

    /// Whether the next sample retunes, which is where the kit hands it its inputs.
    pub fn due(&self) -> bool {
        self.now.is_multiple_of(u64::from(RETUNED_EVERY))
    }

    /// How many bodies are live, for tests.
    pub fn live(&self) -> usize {
        self.bodies.iter().filter(|b| b.live).count()
    }

    /// The live free bodies' places, for tests.
    pub fn free_places(&self) -> impl Iterator<Item = [f64; 3]> + '_ {
        self.bodies.iter().filter(|b| b.live && b.kind == Kind::Free).map(|b| b.place)
    }

    /// The lowest mode, in hertz, of the placed body of object `k`, or of its key's body, as it
    /// is tuned now, with its damage, for tests.
    pub fn sounding_lowest(&self, k: usize, key: Option<u8>) -> Option<f64> {
        let body = self.bodies.iter().find(|b| {
            b.live
                && b.object == k
                && match key {
                    None => b.kind == Kind::Placed,
                    Some(key) => b.kind == Kind::Key && b.key == key,
                }
        })?;
        Some(body.mode_hertz(0))
    }

    /// How many modes the placed body of object `k` has lost, for tests.
    pub fn broken(&self, k: usize) -> u32 {
        self.damage[k * 128].broken.count_ones()
    }

    /// What the placed body of object `k` has been put out of tune by in its lowest mode, in
    /// semitones, for tests.
    pub fn detuned(&self, k: usize) -> f32 {
        self.damage[k * 128].detune[0]
    }
}

impl Template {
    /// The template with every number a number and within reason.
    fn sound(self) -> Self {
        let f = |x: f64, otherwise: f64, low: f64, high: f64| if x.is_finite() { x.clamp(low, high) } else { otherwise };
        let g = |x: f32, otherwise: f32, low: f32, high: f32| if x.is_finite() { x.clamp(low, high) } else { otherwise };
        Self {
            modes: self.modes.clamp(1, MOST_MODES),
            size: f(self.size, 0.4, 1e-3, 20.0),
            thickness: f(self.thickness, 0.02, 1e-4, 2.0),
            pitch: f(self.pitch, 0.0, -96.0, 96.0),
            level: g(self.level, 1.0, 0.0, 1e4),
            knock: g(self.knock, 1.0, 0.0, 1e4),
            decay: f(self.decay, 0.0, 0.0, 1000.0),
            top_decay: f(self.top_decay, 0.0, 0.0, 1000.0),
            strength: f(self.strength, 0.0, 0.0, 1e6),
            glide: g(self.glide, 0.0, -48.0, 48.0),
            wobble: g(self.wobble, 0.0, -48.0, 48.0),
            wobble_rate: g(self.wobble_rate, 6.0, 0.0, 200.0),
            wobble_quickening: g(self.wobble_quickening, 0.0, 0.0, 48.0),
            drive: g(self.drive, 0.0, 0.0, 1e4),
            mouth_elevation: g(self.mouth_elevation, 90.0, -90.0, 90.0),
            mouth_direction: g(self.mouth_direction, 0.0, -360.0, 360.0),
            rim_gap: f(self.rim_gap, 0.0, 0.0, 0.5),
            within: self.within.min(OBJECTS - 1),
            count: g(self.count, 5.0, 1.0, MOST_INSIDE as f32),
            solidity: g(self.solidity, 1.0, 0.0, 1.0),
            bend: g(self.bend, 0.0, -48.0, 48.0),
            rattle: g(self.rattle, 0.0, 0.0, 1.0),
            coupling: g(self.coupling, 0.0, 0.0, 100.0),
            spin: g(self.spin, 0.0, 0.0, 30.0),
            mode_levels: self.mode_levels.map(|x| g(x, 1.0, -100.0, 100.0)),
            mode_pitches: self.mode_pitches.map(|x| g(x, 0.0, -96.0, 96.0)),
            place: self.place.map(|x| f(x, 1.0, -100.0, 100.0)),
            spacing: f(self.spacing, 0.0, -1.0, 1.0),
            ..self
        }
    }

}

impl Body {
    fn empty() -> Self {
        Self {
            live: false,
            kind: Kind::Free,
            shape: 0,
            object: 0,
            key: 0,
            held: Held::No,
            material: Material::Oak.properties(),
            form: Shape::Bar,
            modes: 1,
            size: 0.1,
            thickness: 0.01,
            lowest: 440.0,
            follow: 1.0,
            struck: 440.0,
            voice: None,
            mass: 1.0,
            radius: 0.01,
            half: None,
            area: 0.01,
            volume: 0.0,
            place: [0.0; 3],
            speed: [0.0; 3],
            asleep: false,
            settling: 0.0,
            template: Template::default(),
            damage: Damage::NONE,
            re: [0.0; MOST_MODES],
            im: [0.0; MOST_MODES],
            c: [0.0; MOST_MODES],
            s: [0.0; MOST_MODES],
            sub_c: [0.0; MOST_MODES],
            sub_s: [0.0; MOST_MODES],
            ringing: MOST_MODES,
            fine: false,
            w: [0.0; MOST_MODES],
            push: [0.0; MOST_MODES],
            radiate: [0.0; MOST_MODES],
            heard_speed: 0.0,
            heard_knock: 0.0,
            compact: 0.5,
            spread: [0.0; MOST_MODES],
            glided: [0.0; MOST_MODES],
            swing: 0.0,
            caught_at: [u64::MAX; MOST_MODES],
            caught: 0,
            wobble: 0.0,
            wobble_phase: 0.0,
            ticks: 0,
            spin_total: 0.0,
            spin_left: 0.0,
            spin_phase: 0.0,
            spun: false,
            loudness: 0.0,
            loud: 1.0,
            peak: 0.0,
            aimed: None,
            made: 0,
            turning: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            cavity: Cavity::OPEN,
            lifting: LIFTING,
            hand: 0.0,
            within: None,
            stepping: [0.0; 3],
            most_size: f64::INFINITY,
            held_to: None,
            made_in: 0.0,
            gone: false,
            turn_inertia: 0.0,
            knock: 0.0,
            knocked: 0.0,
            unheard: [0.0; 3],
            toward: [0.0, 1.0, 0.0],
            touching: false,
            resting: false,
            support: 0.0,
            age: 0,
            ratios: [1.0; MOST_MODES],
            strike_at: 0.5,
            strike_fresh: false,
            was: [0.0; 3],
            struck_shape: [0.0; MOST_MODES],
            drive_push: 0.0,
            drive_over: 0.0,
            drive_most: 0.0,
            envelope: 0.0,
            still: false,
            outside: false,
            press: [0.0, 0.0, -1.0],
            family: 0,
        }
    }

    /// Its size, mass, and lowest mode from its template, a key's struck note, and its shape;
    /// free, it is at most `largest` across and `heaviest` kilograms.
    fn shape_up(&mut self, shaped: &Shaped, largest: f64, heaviest: f64) {
        let t = self.template;
        let props = t.properties();
        self.material = props;
        self.form = t.shape;
        self.modes = shaped.count().min(t.modes.max(1));
        // A ball's wall is its solidity's share of its radius, so that it is as hollow at any size.
        let fill = f64::from(t.solidity).clamp(crate::shape::THINNEST_SKIN, 1.0);
        let wall = |size: f64| if t.shape == Shape::Ball { fill * size / 2.0 } else { t.thickness };
        let tuned_to = match self.kind {
            Kind::Placed => 440.0,
            _ => self.struck,
        };
        let pitch = crate::pitch::exp2(t.pitch / 12.0);
        if t.tuned {
            self.lowest = tuned_to * pitch;
            self.size = if t.shape == Shape::Ball {
                // Its lowest mode goes as one over its size, its wall going with it.
                t.shape.lowest(1.0, wall(1.0), &props) / (self.lowest / shaped.ratio(0).max(1e-9))
            } else {
                t.shape.size_for(self.lowest / shaped.ratio(0).max(1e-9), t.thickness, &props)
            };
        } else {
            self.size = t.size;
            self.lowest = t.shape.lowest(t.size, wall(t.size), &props) * pitch;
        }
        // A free body is held to fit its room and to `heaviest`, HEAVIEST to begin with: a steel ball tuned to middle C is
        // ten metres across and 4000 tonnes, pressed on by every wall at once, and even one held
        // to the room bent the floor a metre down and lay humming in it. Held, it keeps the pitch
        // it was tuned to, and one sized by hand rings as the size it is held to.
        self.held_to = None;
        if self.kind == Kind::Free {
            let mass = |size: f64| t.shape.mass(size, wall(size), &props);
            let mut held = self.size;
            if held > largest {
                held = largest;
                self.held_to = Some((Smaller::ToRoom, held));
            }
            if mass(held) > heaviest {
                // The mass goes as a power of the size: the cube for a ball, the square for a
                // shell or a plate, the size itself for a bar.
                let power = (mass(2.0 * held) / mass(held)).log2().max(1.0);
                held *= (heaviest / mass(held)).powf(1.0 / power);
                self.held_to = Some((Smaller::ToHeaviest, held));
            }
            if held > self.most_size {
                held = self.most_size;
                self.held_to = Some((Smaller::ToFit, held));
            }
            if held < self.size {
                self.size = held;
                if !t.tuned {
                    self.lowest = t.shape.lowest(held, wall(held), &props) * pitch;
                }
            }
        }
        self.thickness = wall(self.size);
        self.mass = t.shape.mass(self.size, self.thickness, &props);
        self.radius = t.shape.radius(self.size, self.thickness);
        self.turn_inertia = turn_inertia(t.shape, self.mass, self.size);
        // What does not move lies in the room as a slab; what is free is a sphere, or a box.
        self.half = if matches!(self.kind, Kind::Placed | Kind::Key) {
            t.shape.half_slab(self.size, self.thickness)
        } else {
            t.shape.half_box(self.size)
        };
        self.area = t.shape.area(self.size, self.thickness);
        self.volume = t.shape.volume(self.size, self.thickness);
        // A hollow ball's modes go from a shell's, thin, to a solid ball's, filled in, as its pitch does.
        let solid = if t.shape == Shape::Ball { fill * fill } else { 1.0 };
        let ring = |n: f64| n * (n * n - 1.0) / (n * n + 1.0).sqrt();
        for m in 0..MOST_MODES {
            let shell = ring((m + 2) as f64) / ring(2.0);
            self.ratios[m] = if t.shape == Shape::Ball { shell + (shaped.ratio(m) - shell) * solid } else { shaped.ratio(m) };
        }
    }

    /// For a ball, how far its modes push back on what meets it: not at all solid, its squash
    /// Hertz's law's already, and as a shell's as its wall thins.
    fn hollow(&self) -> f64 {
        if self.form != Shape::Ball {
            return 1.0;
        }
        1.0 - (self.thickness / (self.size / 2.0).max(1e-9)).clamp(0.0, 1.0)
    }

    /// A surface rung as `tuning` says: its lowest mode at A 440 or its own plate's, moved by
    /// the pitch; its decay; and its level.
    fn tuned_as(&mut self, tuning: Tuning) {
        let own = if tuning.tuned { 440.0 } else { Shape::Plate.lowest(self.size, self.thickness, &self.material) };
        self.lowest = own * crate::pitch::exp2(tuning.pitch / 12.0);
        self.template.decay = tuning.decay;
        self.template.level = tuning.level;
        self.still = false;
    }

    /// The mass a blow on it meets: its own, or none to be moved for what does not move.
    fn inertia(&self) -> f64 {
        match (self.kind, self.held) {
            (Kind::Free, Held::Toward(_) | Held::Pressing | Held::Easing(_)) => self.mass + self.hand,
            (Kind::Free, _) => self.mass,
            _ => f64::INFINITY,
        }
    }

    /// Where it reaches furthest toward the unit `direction`, from its centre of mass: a
    /// sphere's or a box's surface straight along it; a bowl's dome, or where its mouth faces
    /// that way, the nearest point of its rim. The rim's centre is half its radius ahead of
    /// the centre of mass, along its axis.
    fn arm(&self, direction: [f64; 3]) -> [f64; 3] {
        if self.form != Shape::Bowl {
            return scale(direction, self.reach(direction));
        }
        let (rim, a) = self.rim();
        let along = dot(direction, self.axis);
        if along <= 0.0 {
            return add(rim, scale(direction, a));
        }
        let across = sub(direction, scale(self.axis, along));
        let out = length(across);
        // Nearly level, a rim meets along much of its length, and where it meets is nearer its
        // middle: there the push turns it the less, so a bowl landing flat lands flat.
        let lever = (out / LEVEL_RIM).min(1.0);
        let lever = lever * lever * (3.0 - 2.0 * lever);
        let way = unit(across, perpendicular(self.axis));
        add(add(rim, scale(way, a * lever)), scale(direction, a * out * (1.0 - lever)))
    }

    /// The pressure at a metre of the air in a bowl this sample: a Helmholtz resonator, its neck
    /// the slit between its rim and what its mouth faces, the slit's area 2 pi a times its mean
    /// width, no more than the mouth's, and its length the rim's thickness and both ends'
    /// corrections, 1.7 times the radius of a hole as large:
    ///     w = c sqrt(A / (V L)),  V = 2/3 pi a^3, twice that for two bowls mouth to mouth
    ///     1 / Q = 1 / (2 pi sqrt(V (L / A)^3)) + 2 delta / gap,  delta = sqrt(2 nu / w)
    /// what it gives out through its mouth and what rubs in the slit's boundary layers. As the
    /// slit closes it sounds lower and dies sooner, and sealed it is dead (Rory: a bowl spinning
    /// down upside down sounds lower as it settles). It is driven by the air the bowl sweeps out
    /// coming down, pi a^2 times the gap's closing, and gives out as a monopole by the flow's
    /// change, rho / (4 pi) times it: a mouth slapped down on a floor whumps and rings, a coconut's
    /// clop.
    fn cavity_sound(&mut self, dt: f64) -> f64 {
        let a = (self.size / 2.0).max(1e-3);
        let gap = if self.cavity.gap.is_finite() { self.cavity.gap.clamp(0.0, a) } else { a };
        // The gap as the air follows it, through two one-poles at GAP_HEARD: the rims' places
        // tremble at their contact's kilohertz, which their modes and knock give out already,
        // and heard by the air's squeezing, its second change, each tremble was a click, as
        // shells a few millimetres thick (Rory).
        let pole = (-std::f64::consts::TAU * GAP_HEARD * dt).exp();
        if !self.cavity.begun {
            self.cavity.smooth = [gap; 2];
        }
        self.cavity.smooth[0] = gap + pole * (self.cavity.smooth[0] - gap);
        self.cavity.smooth[1] = self.cavity.smooth[0] + pole * (self.cavity.smooth[1] - self.cavity.smooth[0]);
        let gap = self.cavity.smooth[1];
        let volume = 2.0 / 3.0 * std::f64::consts::PI * a * a * a * (1.0 + self.cavity.joined.clamp(0.0, 1.0));
        let mouth = std::f64::consts::PI * a * a;
        // The air leaks out through the slit and through the rim's roughness both: pressed shut,
        // a rough rim still lets it out, so it closes, and its air sounds no lower than so open.
        let leak = gap + self.template.rim_gap;
        let opening = (2.0 * std::f64::consts::PI * a * leak.max(1e-6)).min(mouth);
        let neck = self.thickness + 1.7 * (opening / std::f64::consts::PI).sqrt();
        let w = (343.0 * (opening / (volume * neck)).sqrt()).min(0.5 / dt);
        let radiating = 1.0 / (std::f64::consts::TAU * (volume * (neck / opening).powi(3)).sqrt());
        let layer = (2.0 * AIR_VISCOSITY / w.max(1.0)).sqrt();
        let damp = w * (radiating + 2.0 * layer / leak.max(1e-7));
        let swept = -mouth * gap;
        if !self.cavity.begun {
            self.cavity = Cavity { out: swept, flow: 0.0, begun: true, squeezed: 0.0, squeezing: 0.0, starting: 2, ..self.cavity };
        }
        let was = self.cavity.flow;
        // Damped as it is worked, so that a slit closing to nothing slows the flow to a crawl and
        // never stops it within a sample.
        let flow = (was + w * w * (swept - self.cavity.out) * dt) / (1.0 + damp * dt);
        let flow = if flow.is_finite() { flow.clamp(-10.0, 10.0) } else { 0.0 };
        self.cavity.flow = flow;
        self.cavity.out += flow * dt;
        // What is squeezed in pushes back: the air's pressure over the mouth, rho c^2 times the
        // share of its volume pressed in, pushes the bowl off what its mouth faces, an air cushion
        // that a bowl slapped down mouth first lands on, as the air hisses out under its rim.
        if self.kind == Kind::Free && !self.asleep && gap < a {
            let pressed = AIR_DENSITY * 343.0 * 343.0 * (swept - self.cavity.out) / volume;
            // On all that moves with it, a striker's hand too.
            let push = pressed * mouth * dt / self.inertia().max(1e-9);
            if push.is_finite() {
                self.speed = sub(self.speed, scale(self.axis, push.clamp(-10.0, 10.0)));
            }
        }
        // What the air outside hears is the air within squeezed or stretched: the bowl's coming
        // down sweeps air out at its rim as the flow out through the slit takes it in, the two
        // all but one where it is slow, so that halves drawn apart are near silent, a whoosh,
        // and only what the slit cannot keep up with, ringing, is heard. Heard by the flow alone,
        // a coconut's halves pulled apart knocked louder than they met (Rory).
        let squeezed = swept - self.cavity.out;
        let rate = (squeezed - self.cavity.squeezed) / dt;
        let pressure = AIR_DENSITY / (4.0 * std::f64::consts::PI) * (rate - self.cavity.squeezing) / dt;
        self.cavity.squeezed = squeezed;
        self.cavity.squeezing = rate;
        let _ = was;
        // Beginning, its first two samples find how fast it is squeezed, which a bowl struck
        // already moving is, and give nothing: taken for still, the first gave 61 Pa.
        if self.cavity.starting > 0 {
            self.cavity.starting -= 1;
            return 0.0;
        }
        pressure * f64::from(self.template.level * self.loud)
    }

    /// What a twist, in newton metre seconds, does to its turning: divided by its moment of
    /// inertia, which for a bowl is 5/12 m a^2 about a diameter through its centre of mass and
    /// 2/3 m a^2 about its axis.
    fn turned_by(&self, twist: [f64; 3]) -> [f64; 3] {
        let across = self.turn_inertia.max(1e-12);
        if self.form != Shape::Bowl {
            return scale(twist, 1.0 / across);
        }
        let along = across * BOWL_AXIAL;
        let on_axis = dot(twist, self.axis);
        add(scale(twist, 1.0 / across), scale(self.axis, on_axis * (1.0 / along - 1.0 / across)))
    }

    /// Its angular momentum, its turning times its moment of inertia about each way.
    fn momentum(&self) -> [f64; 3] {
        let across = self.turn_inertia;
        if self.form != Shape::Bowl {
            return scale(self.turning, across);
        }
        let on_axis = dot(self.turning, self.axis);
        add(scale(self.turning, across), scale(self.axis, on_axis * across * (BOWL_AXIAL - 1.0)))
    }

    /// A bowl's rim's centre from its centre of mass, and its radius.
    fn rim(&self) -> ([f64; 3], f64) {
        let a = self.size / 2.0;
        (scale(self.axis, a / 2.0), a)
    }

    /// How far it reaches toward the unit `direction`: for a bowl its rim's or dome's furthest,
    /// for anything else the sphere it collides as.
    fn extent(&self, direction: [f64; 3]) -> f64 {
        if self.form == Shape::Bowl { dot(self.arm(direction), direction) } else { self.radius }
    }

    /// The radius of its surface where it reaches toward `direction`, for Hertz's law: a bowl's
    /// rim is as sharp as it is thick, its dome as round as itself.
    fn curve(&self, direction: [f64; 3]) -> f64 {
        if self.form != Shape::Bowl {
            return self.radius;
        }
        if dot(direction, self.axis) > 0.0 { self.thickness.max(1e-4) } else { self.size / 2.0 }
    }

    /// How much a bowl's modes are rung where it is met toward `direction`: a shell's mode of
    /// n waves round the rim goes as sin(theta)^n from the dome's pole, so a bowl set down on its
    /// bottom hardly rings and one met on its rim rings fully.
    fn rung_toward(&self, direction: [f64; 3], m: usize) -> f32 {
        if self.form != Shape::Bowl {
            return 1.0;
        }
        let (rim, _) = self.rim();
        let out = unit(sub(self.arm(direction), rim), direction);
        let pole = (-dot(out, self.axis)).clamp(0.0, 1.0);
        let sine = (1.0 - pole * pole).sqrt();
        sine.powi(m as i32 + 2) as f32
    }

    /// How far it reaches from its centre toward `direction`: a sphere's radius, or a box's.
    fn reach(&self, direction: [f64; 3]) -> f64 {
        if self.form == Shape::Bowl {
            return self.extent(direction);
        }
        match self.half {
            Some(half) => {
                // Out along the direction to the box's surface.
                let mut t = f64::INFINITY;
                for axis in 0..3 {
                    if direction[axis].abs() > 1e-9 {
                        t = t.min(half[axis] / direction[axis].abs());
                    }
                }
                if t.is_finite() { t } else { half[2] }
            }
            None => self.radius,
        }
    }

    fn mode_hertz(&self, m: usize) -> f64 {
        f64::from(self.w[m.min(MOST_MODES - 1)]) / std::f64::consts::TAU
    }

    /// What its surface has moved, where the contact's shapes are `phi`. A solid ball's modes are
    /// rung and heard, but do not push back: its squash is Hertz's law's already.
    fn surface_moved(&self, phi: &[f32; MOST_MODES]) -> f64 {
        let hollow = self.hollow();
        if hollow <= 0.0 {
            return 0.0;
        }
        let mut sum = 0.0f32;
        for m in 0..self.ringing {
            sum += phi[m] * self.re[m];
        }
        f64::from(sum) * hollow
    }

    /// An impulse of `impulse` newton seconds, given out where the modes move `phi`.
    fn struck_by(&mut self, phi: &[f32; MOST_MODES], impulse: f32) {
        self.still = false;
        for m in 0..self.ringing {
            self.im[m] += phi[m] * impulse * self.push[m];
        }
    }

    /// One sample's push of its drive: a hardening spring where it is struck,
    ///     x = sum over modes of phi_k q_k,  u = (x / reach)^2
    ///     F = -push * (x / reach) * u / (1 + u / most)
    /// given back to every mode by its phi_k, as a contact's push is. The cube mixes the modes,
    /// sums and differences of all they hold, so a hard blow fills in upward and rounds toward a
    /// square, as a thin shell's stretching does (brassiness), and it fades with the movement.
    /// It is a spring, giving back what it takes.
    fn driven(&mut self, dt: f64) {
        if self.drive_push <= 0.0 || self.still {
            return;
        }
        let mut x = 0.0f64;
        for m in 0..self.modes {
            x += f64::from(self.struck_shape[m] * self.re[m]);
        }
        let reaches = x * self.drive_over;
        let u = reaches * reaches;
        let force = -self.drive_push * reaches * u / (1.0 + u / self.drive_most);
        if force.is_finite() && force != 0.0 {
            // A mode holds -q' / w as its imaginary part, so an impulse given it is pushed toward
            // -q: the spring's restoring force is given as its opposite.
            let shape = self.struck_shape;
            self.struck_by(&shape, (-force * dt) as f32);
        }
    }

    /// One sample's turn of every mode.
    fn turn(&mut self) {
        for m in 0..self.ringing {
            let (re, im) = (self.re[m], self.im[m]);
            self.re[m] = self.c[m] * re - self.s[m] * im;
            self.im[m] = self.s[m] * re + self.c[m] * im;
        }
    }

    /// A [`SUBSTEPS`]th of one.
    fn turn_sub(&mut self) {
        for m in 0..self.ringing {
            let (re, im) = (self.re[m], self.im[m]);
            self.re[m] = self.sub_c[m] * re - self.sub_s[m] * im;
            self.im[m] = self.sub_s[m] * re + self.sub_c[m] * im;
        }
    }

    /// Catches the modes whose time has come.
    fn catch_due(&mut self, now: u64) {
        for m in 0..self.modes {
            if self.caught_at[m] <= now {
                self.caught_at[m] = u64::MAX;
                self.caught |= 1 << m;
            }
        }
    }

    /// The pressure it gives out this sample, at a metre.
    fn pressure(&mut self, rate: f64, input: f32) -> f64 {
        if self.template.sound == Sound::FromWhere {
            return f64::from(input * IN_PASCALS * self.template.level);
        }
        let own = self.own_pressure(rate);
        if self.template.sound != Sound::ByHits {
            return own;
        }
        // As loud as its modes ring, opening in a millisecond and closing in fifty.
        let size = own.abs() as f32;
        let speed = if size > self.envelope { 1.0 - (-1.0 / (0.001 * rate)).exp() } else { 1.0 - (-1.0 / (0.05 * rate)).exp() };
        self.envelope += (size - self.envelope) * speed as f32;
        f64::from(input * self.envelope)
    }

    /// The pressure its modes and its knock give out this sample, at a metre.
    fn own_pressure(&mut self, rate: f64) -> f64 {
        let mut speed = 0.0f32;
        for m in 0..self.modes {
            speed -= self.radiate[m] * self.w[m] * self.im[m];
        }
        // Small beside its wavelength, a body is heard by its acceleration; large, by its speed,
        // as a piston is: the speed through a one-pole at the frequency where ka = 1, and then
        // its change, which is the one and then the other.
        let compact = self.compact as f32;
        let held = self.heard_speed + compact * (speed - self.heard_speed);
        let sum = (held - self.heard_speed) * rate as f32;
        self.heard_speed = held;
        let knock = self.heard_knock + self.compact * (self.knock - self.heard_knock);
        let jerk = (knock - self.heard_knock) * rate;
        self.heard_knock = knock;
        self.knocked = self.knock;
        let knock = AIR_DENSITY * 3.0 * self.volume / (8.0 * std::f64::consts::PI * 343.0) * jerk;
        let knock = if knock.is_finite() { knock.clamp(-1e5, 1e5) } else { 0.0 };
        (f64::from(sum) + knock * f64::from(self.template.level * self.template.knock)) * f64::from(self.loud)
    }

    /// The square of what it gives out, roughly, from its modes' sizes.
    fn measure(&self) -> f32 {
        let mut sum = 0.0f32;
        for m in 0..self.modes {
            let size = self.re[m] * self.re[m] + self.im[m] * self.im[m];
            let loud = self.radiate[m] * self.w[m] * self.w[m];
            sum += loud * loud * size;
        }
        let sum = sum * self.loud * self.loud;
        if sum.is_finite() { sum } else { 0.0 }
    }

    /// Where the next contact with it strikes it, for a launcher's target.
    fn strike_point_set(&mut self, point: f32) {
        self.strike_at = if point.is_finite() { point.clamp(0.0, 1.0) } else { 0.5 };
        self.strike_fresh = true;
    }

    fn strike_fresh_take(&mut self) -> Option<f32> {
        let fresh = std::mem::take(&mut self.strike_fresh);
        fresh.then_some(self.strike_at)
    }

    /// Where it is struck when it strikes: a striker by its own point, anything else anywhere.
    fn strike_point(&self) -> f32 {
        self.strike_at
    }

    /// Its modes tuned as it stands: frequencies, decays, pushes, and what each gives out.
    fn tune(&mut self, rate: f64, levels: Option<&[f32]>) {
        let t = self.template;
        let props = self.material;
        // How far it moves, by its energy: what a mode holds glided is as far as it would move
        // at its own pitch, so that gliding it never feeds its glide.
        let mut size = 0.0f32;
        for m in 0..self.modes {
            let own = crate::pitch::exp2(f64::from(self.glided[m]) / 12.0) as f32;
            size += (self.re[m] * self.re[m] + self.im[m] * self.im[m]) * own * own;
        }
        // How far it moves beside how far its shape must move to stiffen: a plate or a shell
        // stretches as it bends, beside its thickness, and a bar or a tine bends, beside its length.
        let reach = self.form.glide_reach(self.size, self.thickness).max(1e-5) as f32;
        // The glide follows the swing's envelope, not where it is in a cycle: rising at once and
        // falling over four of its lowest periods. Within a cycle a drive's spring holds some of
        // what the modes hold, twice a period, and a glide following that would stiffen the body
        // at twice its pitch, which pumps a swing as a child on one does: a drive and a glide
        // together grew a plucked tine 23 dB in half a second.
        // And it is found by all it holds, its drive's spring too, so that it does not ripple
        // as the spring takes and gives within a cycle: the spring's energy as so much more swing
        // of the lowest mode, 2 V / (modal mass w0^2).
        if self.drive_push > 0.0 {
            let mut x = 0.0f64;
            for m in 0..self.modes {
                x += f64::from(self.struck_shape[m] * self.re[m]);
            }
            let u = (x * self.drive_over).powi(2);
            let most = self.drive_most;
            let held = self.drive_push / self.drive_over * most / 2.0 * (u - most * (1.0 + u / most).ln());
            let w0 = std::f64::consts::TAU * self.lowest * self.follow;
            let modal_mass = (self.mass / 4.0).max(1e-9);
            let more = 2.0 * held / (modal_mass * w0 * w0);
            if more.is_finite() && more > 0.0 {
                size += more as f32;
            }
        }
        let falls = (4.0 / (self.lowest * self.follow).max(1.0)).max(0.005);
        let held = (-f64::from(RETUNED_EVERY) / (rate * falls)).exp() as f32;
        self.swing = if size >= self.swing { size } else { size + held * (self.swing - size) };
        let over = self.swing / (reach * reach);
        let bend = t.bend;
        let trap = (bend.abs() / 24.0).min(0.9);
        // The wobble: it settles as the body's lowest mode does, and spins up as it spins down.
        let lowest_decay = props.decay_at(self.lowest * self.follow).max(0.05);
        let settle = (-6.91 * f64::from(RETUNED_EVERY) / (rate * (0.5 * lowest_decay).max(0.2))).exp() as f32;
        self.wobble *= settle;
        // A wobble quickening is a softening spring: slower the further it swings, it speeds up to
        // its rate as it settles.
        let wobble_rate = if self.spin_left > 0.0 {
            spin_rate(self.spin_total, self.spin_left) as f32
        } else if t.wobble_quickening > 0.0 {
            t.wobble_rate / (1.0 + self.wobble.abs() / t.wobble_quickening)
        } else {
            t.wobble_rate
        };
        self.wobble_phase = (self.wobble_phase + wobble_rate * RETUNED_EVERY as f32 / rate as f32).fract();
        let wobbling = self.wobble * libm::sinf(std::f32::consts::TAU * self.wobble_phase);
        let decay_at = |hertz: f64, deadness: f32| -> f64 {
            let own = props.decay_at(hertz);
            let decay = match (t.decay > 0.0, t.top_decay > 0.0) {
                (false, false) => own,
                (true, false) => {
                    // The lowest mode's decay set, the rest falling as the material's do.
                    own * t.decay / props.decay_at(self.lowest * self.follow)
                }
                _ => {
                    let lowest = self.lowest * self.follow;
                    let low = if t.decay > 0.0 { t.decay } else { props.decay_at(lowest) };
                    let top = if t.top_decay > 0.0 { t.top_decay } else { props.decay_at(4000.0) };
                    1.0 / crate::modal::Loss::new(low, top, lowest, 4000.0_f64.max(2.0 * lowest)).at(hertz)
                }
            };
            // What lies at rest on something is damped by what it lies on, and a surface of the
            // room by the building that holds it, or a wall would boom for seconds.
            let resting = if self.kind == Kind::Surface && t.decay <= 0.0 {
                10.0
            } else if self.asleep && self.spin_left <= 0.0 {
                8.0
            } else {
                1.0
            };
            decay / f64::from(deadness.max(1.0)) / resting
        };
        let modal_mass = (self.mass / 4.0).max(1e-9);
        // ka = 1 where the wavelength is 2 pi times the size it gives out across.
        let half = self.form.compact(self.size, self.thickness).max(1e-3);
        self.compact = 1.0 - (-343.0 / half / rate).exp();
        let area = (self.area / 4.0) as f32;
        let level = t.level;
        // An even object's reference blow, worked out as it would sound: an impulse J where it is
        // struck starts each mode at phi * J * push, and each is heard at first by its speed's
        // change through the one-pole of ka = 1, w / sqrt(1 + (w / corner)^2) of it; the modes
        // start together, so they peak as their sum. A free body's blow lasts Hertz's time,
        //     tau = 2.87 (mu^2 / (R E*^2 v))^(1/5),
        // against its own material by its own mass, and a mode at w is pushed by
        // 1 / sqrt(1 + (w tau / pi)^4) of it, as a half sine's spectrum falls: tuned, its blow is
        // as much longer as its periods are, so that this is alike at every key and sets only how
        // loud, a soft ball's long blow ringing it far less. Anything else is struck by the
        // kit's own striker, a 3 cm rubber ball of EVEN_STRIKER, whose blow is as long at every
        // key, and so rings a high key's modes less.
        let corner = 343.0 / half;
        let free = self.kind == Kind::Free;
        let (mu, curve, met) = if free {
            (self.mass, self.radius.max(1e-4), props.against(&props))
        } else {
            (EVEN_STRIKER, 0.015, props.against(&Material::Rubber.properties()))
        };
        let tau = 2.87 * (mu * mu / (curve * met * met * EVEN_SPEED)).powf(0.2);
        let mut peak = 0.0f64;
        for m in 0..MOST_MODES {
            if m >= self.modes {
                self.c[m] = 0.0;
                self.s[m] = 0.0;
                self.sub_c[m] = 0.0;
                self.sub_s[m] = 0.0;
                self.push[m] = 0.0;
                self.radiate[m] = 0.0;
                self.re[m] = 0.0;
                self.im[m] = 0.0;
                continue;
            }
            let own = if m < OWN_MODES { (t.mode_pitches[m], t.mode_levels[m]) } else { (0.0, 1.0) };
            // Every mode goes the same way, each a little apart, and no further than an octave,
            // reached smoothly: a body bent so far breaks before it rises further.
            let glide = t.glide * over * (1.0 + 0.2 * self.spread[m]);
            let glide = GLIDE_MOST * (glide / GLIDE_MOST).tanh();
            // A mode glided keeps what it holds, its movement smaller as its pitch is higher, as
            // a stiffening spring's does: so a glide gives nothing, nor a drive's trading feed it.
            if glide != self.glided[m] {
                let kept = crate::pitch::exp2(f64::from(self.glided[m] - glide) / 12.0) as f32;
                self.re[m] *= kept;
                self.im[m] *= kept;
                self.glided[m] = glide;
            }
            let semitones = own.0 + self.damage.detune[m] + glide + wobbling + bend;
            let ratio = self.ratio_of(m);
            let hertz = self.lowest * self.follow * ratio * crate::pitch::exp2(f64::from(semitones) / 12.0);
            let cycles = hertz / rate;
            let broken = self.damage.broken & (1 << m) != 0;
            if !(cycles.is_finite() && cycles > 0.0 && cycles < crate::modal::MOST_CYCLES) || broken {
                self.c[m] = 0.0;
                self.s[m] = 0.0;
                self.sub_c[m] = 0.0;
                self.sub_s[m] = 0.0;
                self.push[m] = 0.0;
                self.radiate[m] = 0.0;
                self.w[m] = (std::f64::consts::TAU * hertz.min(rate)) as f32;
                self.re[m] = 0.0;
                self.im[m] = 0.0;
                continue;
            }
            let decay = if self.caught & (1 << m) != 0 { 0.03 } else { decay_at(hertz, self.damage.deadness) };
            let decay = decay.clamp(0.002, 1000.0);
            let kept = (-6.907_755_278_982_137 / (decay * rate)).exp();
            let turn = std::f64::consts::TAU * cycles;
            self.c[m] = (kept * turn.cos()) as f32;
            self.s[m] = (kept * turn.sin()) as f32;
            let sub_kept = kept.powf(1.0 / SUBSTEPS as f64);
            let sub_turn = turn / SUBSTEPS as f64;
            self.sub_c[m] = (sub_kept * sub_turn.cos()) as f32;
            self.sub_s[m] = (sub_kept * sub_turn.sin()) as f32;
            let w = std::f64::consts::TAU * hertz;
            self.w[m] = w as f32;
            self.push[m] = (1.0 / (modal_mass * w)) as f32;
            let formula = levels.and_then(|table| table.get(m)).copied().unwrap_or(1.0);
            let formula = if formula.is_finite() { formula } else { 0.0 };
            let trapped = if m > 0 { (1.0 - trap).powi(m as i32) } else { 1.0 };
            let heard = crate::modal::below_half_the_rate(cycles);
            let shaped = (AIR_DENSITY / (4.0 * std::f64::consts::PI)) as f32 * area * formula * own.1 * trapped * heard;
            self.radiate[m] = shaped * level;
            let heard_by = w / (1.0 + (w / corner).powi(2)).sqrt();
            let blown = 1.0 / (1.0 + (w * tau / std::f64::consts::PI).powi(4)).sqrt();
            peak += f64::from(shaped * self.struck_shape[m].abs()) * w * f64::from(self.push[m]) * heard_by * blown;
        }
        self.ringing = (0..self.modes.min(MOST_MODES)).rposition(|m| self.c[m] != 0.0 || self.s[m] != 0.0).map_or(0, |m| m + 1);
        // The drive's spring: so many times the lowest mode's own at a movement of its reach,
        // stiffening no further than DRIVE_MOST reaches squared, nor past where a sample could
        // follow it, (most / reach) * push * sum of phi^2 / modal mass < 0.2 / dt^2.
        if t.drive > 0.0 {
            let w0 = std::f64::consts::TAU * self.lowest * self.follow;
            let push = f64::from(t.drive) * modal_mass * w0 * w0 * f64::from(reach);
            let shaped: f64 = (0..self.modes).map(|m| f64::from(self.struck_shape[m]).powi(2)).sum();
            let dt = 1.0 / rate;
            self.drive_push = if push.is_finite() { push } else { 0.0 };
            self.drive_over = 1.0 / f64::from(reach);
            let steady = 0.2 * modal_mass * f64::from(reach) / (shaped.max(1e-6) * dt * dt * push.max(1e-30));
            self.drive_most = steady.min(DRIVE_MOST).max(1e-6);
        } else {
            self.drive_push = 0.0;
        }
        self.loud = if t.even {
            let bounce = 1.0 + (props.restitution * t.bounce).clamp(0.0, 1.0);
            let impulse = bounce * if free { self.mass } else { EVEN_STRIKER } * EVEN_SPEED;
            // A free body stopping as a whole knocks too: its speed's step through the one-pole.
            let knock = if free {
                AIR_DENSITY * 3.0 * self.volume / (8.0 * std::f64::consts::PI * 343.0)
                    * bounce
                    * EVEN_SPEED
                    * self.compact
                    * rate
                    * f64::from(t.knock)
            } else {
                0.0
            };
            let peak = peak * impulse + knock;
            if peak > 0.0 && peak.is_finite() { (EVEN_PEAK / peak).clamp(1e-4, 1e4) as f32 } else { 1.0 }
        } else {
            1.0
        };
        // Modes coupled in pairs trade what they hold, a little each retuning.
        if t.coupling > 0.0 {
            let angle = std::f32::consts::TAU * t.coupling * RETUNED_EVERY as f32 / rate as f32;
            let (cos, sin) = (libm::cosf(angle), libm::sinf(angle));
            let mut m = 0;
            while m + 1 < self.modes {
                let (a, b) = ((self.re[m], self.im[m]), (self.re[m + 1], self.im[m + 1]));
                self.re[m] = cos * a.0 + sin * b.0;
                self.im[m] = cos * a.1 + sin * b.1;
                self.re[m + 1] = cos * b.0 - sin * a.0;
                self.im[m + 1] = cos * b.1 - sin * a.1;
                m += 2;
            }
        }
        for m in 0..self.modes {
            if !(self.re[m].is_finite() && self.im[m].is_finite()) {
                self.re[m] = 0.0;
                self.im[m] = 0.0;
            }
        }
        if !self.wobble.is_finite() {
            self.wobble = 0.0;
        }
    }

    /// Mode `m`'s frequency over the lowest's, as the body's shape has it.
    fn ratio_of(&self, m: usize) -> f64 {
        self.ratios[m.min(MOST_MODES - 1)]
    }
}

/// How fast `a` and `b` come together along `normal`, from `a` to `b`.
fn closing(a: &Body, b: &Body, normal: [f64; 3]) -> f64 {
    // A bowl's surface where it meets moves by its turning too: a rocking bowl's rim comes down
    // on the floor as it rocks, though its centre hardly moves.
    let surface = |body: &Body, toward: [f64; 3]| {
        if body.form == Shape::Bowl { add(body.speed, cross(body.turning, body.arm(toward))) } else { body.speed }
    };
    dot(sub(surface(a, normal), surface(b, scale(normal, -1.0))), normal)
}

/// The next draw, from -1 up to 1, by xorshift.
pub(crate) fn draw(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

pub(crate) fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn scale(a: [f64; 3], by: f64) -> [f64; 3] {
    [a[0] * by, a[1] * by, a[2] * by]
}

pub(crate) fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

/// The moment of inertia of `shape` of `mass` kilograms and `size` metres, about its centre, the
/// same taken about every axis: a solid ball's 2/5 m r^2, a shell's 2/3, a bar's or a rod's
/// m L^2 / 12 across it, a plate's of its two sides, and a box's of a cube.
fn turn_inertia(shape: Shape, mass: f64, size: f64) -> f64 {
    let (m, l) = (mass.max(1e-9), size.max(1e-4));
    let share = match shape {
        Shape::Ball => 0.4 * 0.25,
        Shape::Shell => 2.0 / 3.0 * 0.25,
        // A hemispherical shell about a diameter through its centre of mass, 2/3 m a^2 less
        // m (a / 2)^2: what rocks it and tips it over.
        Shape::Bowl => 5.0 / 12.0 * 0.25,
        Shape::Bar | Shape::Tine | Shape::Rod | Shape::Formula => 1.0 / 12.0,
        Shape::Plate => (2.25 + 1.0) / 12.0,
        Shape::Box => 1.0 / 6.0,
    };
    share * m * l * l
}

pub(crate) fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A unit vector square to the unit `a`.
fn perpendicular(a: [f64; 3]) -> [f64; 3] {
    let other = if a[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    unit(cross(a, other), [0.0, 1.0, 0.0])
}

/// `a` made a unit vector, or `otherwise` where it has no length or is not a number.
pub(crate) fn unit(a: [f64; 3], otherwise: [f64; 3]) -> [f64; 3] {
    let l = length(a);
    if l > 1e-12 && l.is_finite() { scale(a, 1.0 / l) } else { otherwise }
}

fn finite3(a: [f64; 3], otherwise: [f64; 3]) -> [f64; 3] {
    if a.iter().all(|x| x.is_finite()) { a.map(|x| x.clamp(-100.0, 100.0)) } else { otherwise }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::air::Technique;

    const RATE: f64 = 48_000.0;

    fn world_of(templates: &[(usize, Template)]) -> World {
        let objects = std::array::from_fn(|k| {
            let t = templates.iter().find(|(j, _)| *j == k).map_or(Template::default(), |(_, t)| *t);
            (Arc::new(Shaped::new(t.shape, t.modes, None)), None)
        });
        let mut world = World::new(Making { rate: RATE, most_bodies: 24, objects });
        for &(k, t) in templates {
            world.set(k, t);
        }
        world
    }

    fn strike(object: usize, speed: f64, striker: Material) -> Launch {
        Launch {
            what: Launched::Strike {
                object,
                from: [2.5, 1.5, 1.0],
                point: 0.3,
                striker: Striker::Ball,
                material: striker,
                size: 0.03,
                mass: 0.0,
                hand: Hand::Lifts,
            },
            direction: [0.0, 0.0, 1.0],
            speed,
            distance: 0.0,
            key: 60,
            frequency: 261.63,
            voice: 0,
            note: 1,
            spin: [0.0; 3],
            lifting: 0.0,
        }
    }

    fn run(world: &mut World, samples: usize) -> Vec<[f32; 2]> {
        (0..samples).map(|_| world.step()).collect()
    }

    fn energy(heard: &[[f32; 2]]) -> f64 {
        heard.iter().map(|[l, r]| f64::from(l * l + r * r)).sum()
    }

    #[test]
    fn a_ball_dropped_on_the_floor_bounces_lower_each_time_and_comes_to_rest() {
        let ball = Template {
            role: Role::Launched,
            shape: Shape::Ball,
            material: Material::Rubber,
            size: 0.05,
            ..Template::default()
        };
        let mut world = world_of(&[(0, ball)]);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [2.5, 2.0, 1.0], short_of: None },
            direction: [0.0, 0.0, -1.0],
            speed: 0.0,
            ..strike(0, 0.0, Material::Rubber)
        });
        // Its heights at each top of a bounce.
        let mut tops = Vec::new();
        let mut last = (1.0f64, -1.0f64);
        for _ in 0..(4.0 * RATE) as usize {
            world.step();
            let Some(place) = world.free_places().next() else { break };
            let rising = place[2] > last.0;
            if !rising && last.1 > 0.0 {
                tops.push(last.0);
            }
            last = (place[2], if rising { 1.0 } else { -1.0 });
        }
        assert!(tops.len() >= 3, "{tops:?}");
        let bounces: Vec<f64> = tops.iter().copied().filter(|&top| top > 0.026).collect();
        for pair in bounces.windows(2) {
            assert!(pair[1] < pair[0], "{tops:?}");
        }
        // Rubber on oak keeps about 0.55 of its speed, so about 0.3 of its height.
        let first_rise = (tops[0] - 0.025) / 0.975;
        assert!((0.2..0.5).contains(&first_rise), "{tops:?}");
    }

    #[test]
    fn a_tuned_steel_ball_thrown_low_is_held_to_the_heaviest_keeps_its_pitch_and_falls_silent() {
        // Tuned to middle C, a steel ball would be ten metres across.
        let ball = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Steel, tuned: true, ..Template::default() };
        let mut world = world_of(&[(0, ball)]);
        // The room it was written for, of plaster: in the kit's own, of panels, the ball sinks
        // into the north wall and lies leaning on it.
        let mut room = Room::default();
        room.surfaces[1..].fill(Some(Material::Plaster));
        world.set_room(room);
        let down = 60f64.to_radians();
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [2.5, 1.5, 1.2], short_of: Some(0.0) },
            direction: [0.0, down.cos(), -down.sin()],
            speed: 3.5,
            ..strike(0, 3.5, Material::Steel)
        });
        world.step();
        let thrown = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free).unwrap();
        assert!(thrown.mass <= HEAVIEST * 1.001 && thrown.mass > 0.9 * HEAVIEST, "{}", thrown.mass);
        assert!((thrown.lowest / 261.63 - 1.0).abs() < 1e-6, "{}", thrown.lowest);
        // Held to 21 cm, it lies on the floor, not a metre into it, and dies away to nothing:
        // held only to the room it lay humming in it.
        let heard = run(&mut world, (12.0 * RATE) as usize);
        assert!(energy(&heard[(11.0 * RATE) as usize..]) < 1e-8 * energy(&heard[..RATE as usize]));
        assert_eq!(world.live_contacts, 0);
        assert!(world.bodies.iter().filter(|b| b.live && b.kind == Kind::Free).all(|b| b.place[2] > 0.0));
    }

    /// The loudest of the first 0.2 s of `template` launched by `launch` at each key, with no
    /// falloff and no room, in decibels.
    /// The loudest `template` gives out, at a metre, in its first 0.2 s, launched by `launch` at
    /// each key, in decibels.
    fn peaks_by_key(template: Template, keys: &[u8], launch: impl Fn(u8) -> Launch) -> Vec<f64> {
        keys.iter()
            .map(|&key| {
                let mut world = world_of(&[(0, template)]);
                world.launch(launch(key));
                run(&mut world, (0.2 * RATE) as usize);
                let peak = world
                    .bodies
                    .iter()
                    .filter(|b| b.object == 0 && matches!(b.kind, Kind::Free | Kind::Key))
                    .map(|b| b.peak)
                    .fold(0.0f32, f32::max);
                20.0 * f64::from(peak).log10()
            })
            .collect()
    }

    #[test]
    fn an_even_object_peaks_alike_at_every_key_and_one_as_it_is_does_not() {
        let key_of = |key: u8| 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
        let bar = Template {
            role: Role::Keys,
            shape: Shape::Bar,
            material: Material::Oak,
            tuned: true,
            place: [2.5, 2.5, 0.8],
            spacing: 0.0,
            ..Template::default()
        };
        let struck = |key: u8| Launch { key, frequency: key_of(key), ..strike(0, 3.0, Material::Rubber) };
        let ball = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Rubber, tuned: true, ..Template::default() };
        let down = 60f64.to_radians();
        let thrown = |key: u8| Launch {
            what: Launched::Throw { object: 0, from: [2.5, 1.5, 1.2], short_of: Some(0.0) },
            direction: [0.0, down.cos(), -down.sin()],
            key,
            frequency: key_of(key),
            ..strike(0, 3.0, Material::Steel)
        };
        let tests: [(&str, Template, &[u8], &dyn Fn(u8) -> Launch); 2] =
            [("bar", bar, &[36, 60, 84], &struck), ("ball", ball, &[60, 72, 84, 96], &thrown)];
        for (name, template, keys, launch) in tests {
            let as_it_is = peaks_by_key(template, keys, launch);
            let even = peaks_by_key(Template { even: true, ..template }, keys, launch);
            let spread = |peaks: &[f64]| peaks.iter().copied().fold(f64::MIN, f64::max) - peaks.iter().copied().fold(f64::MAX, f64::min);
            // As it is, 14 dB between C 2 and C 6 for the bar, 17 between C 4 and C 7 for the ball.
            assert!(spread(&as_it_is) > 10.0, "{name}: {as_it_is:?}");
            assert!(spread(&even) < 4.0, "{name}: {even:?}");
            // EVEN_PEAK is 14 dB over a pascal; the ball lands faster than 3 m/s, having fallen.
            let target = 20.0 * EVEN_PEAK.log10();
            assert!(even.iter().all(|&peak| (peak - target).abs() < 6.0), "{name}: {even:?}");
        }
    }

    /// The height of a rubber ball's first bounce, dropped from a metre, and its mass.
    fn first_bounce(template: Template, heaviest: f64) -> (f64, f64) {
        let mut world = world_of(&[(0, template)]);
        world.set_heaviest(heaviest);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [2.5, 2.0, 1.0], short_of: None },
            direction: [0.0, 0.0, -1.0],
            speed: 0.0,
            ..strike(0, 0.0, Material::Rubber)
        });
        let mass = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free).unwrap().mass;
        let (mut top, mut landed) = (0.0f64, false);
        for _ in 0..(2.0 * RATE) as usize {
            world.step();
            let Some(place) = world.free_places().next() else { break };
            if place[2] < 0.1 {
                landed = true;
            } else if landed {
                top = top.max(place[2]);
            }
        }
        (top, mass)
    }

    #[test]
    fn the_bounce_and_density_multipliers_and_the_heaviest_reach_the_body() {
        let ball = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Rubber, size: 0.05, ..Template::default() };
        let (own, mass) = first_bounce(ball, HEAVIEST);
        let (livelier, _) = first_bounce(Template { bounce: 1.2, ..ball }, HEAVIEST);
        let (lighter, light) = first_bounce(Template { density: 0.5, ..ball }, HEAVIEST);
        // Rubber on oak keeps the lesser of their 0.8 and 0.55, which the bounce multiplies.
        assert!(livelier > own * 1.2, "{livelier} {own}");
        assert!((light / mass - 0.5).abs() < 1e-9, "{light} {mass}");
        assert!(lighter > 0.0, "{lighter}");
        // A big one held to a tenth of a kilogram, its size made smaller by the cube root.
        let big = Template { size: 0.3, ..ball };
        let (_, held) = first_bounce(big, 0.1);
        assert!((held - 0.1).abs() < 1e-6, "{held}");
    }

    #[test]
    fn a_tuned_floor_rings_at_a_440_and_given_a_decay_rings_on_after_a_ball_lands() {
        let ball = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Felt, size: 0.05, ..Template::default() };
        let landed = |tuning: Tuning| {
            let mut world = world_of(&[(0, ball)]);
            world.set_tuning(0, tuning);
            world.launch(Launch {
                what: Launched::Throw { object: 0, from: [2.5, 2.0, 0.3], short_of: None },
                direction: [0.0, 0.0, -1.0],
                speed: 2.0,
                ..strike(0, 2.0, Material::Felt)
            });
            // Felt, so that it lands once and lies there.
            run(&mut world, (0.6 * RATE) as usize);
            (world.bodies[0].lowest, world.bodies[0].measure())
        };
        let (own, _) = landed(Tuning::default());
        // Oak at 440 Hz falls 60 dB in 0.6 s, and damped by the building in 0.06.
        let (tuned, damped) = landed(Tuning { tuned: true, ..Tuning::default() });
        let (_, ringing) = landed(Tuning { tuned: true, decay: 3.0, ..Tuning::default() });
        assert!((tuned - 440.0).abs() < 1e-9, "{tuned}");
        assert!((own - 440.0).abs() > 1.0, "{own}");
        // How much the floor holds 0.6 s on: the damped one only what the felt lying on it gives.
        assert!(ringing > 1e3 * damped, "{ringing} {damped}");
    }

    /// Glass bars 2 cm thick, so 6 cm wide, one for each key 2 cm apart: each overlaps two
    /// neighbours a side, as Rory's bells did.
    fn bells() -> Template {
        Template {
            role: Role::Keys,
            shape: Shape::Bar,
            material: Material::Glass,
            tuned: true,
            thickness: 0.02,
            spacing: 0.02,
            place: [2.5, 2.5, 0.8],
            ..Template::default()
        }
    }

    /// A stick struck up at `key`'s bell at `speed`.
    fn rung(key: u8) -> Launch {
        Launch {
            what: Launched::Strike {
                object: 0,
                from: [2.5, 1.5, 1.0],
                point: 0.5,
                striker: Striker::Stick,
                material: Material::Rubber,
                size: 0.2,
                mass: 0.001,
                hand: Hand::Lifts,
            },
            direction: [0.0, 0.0, -1.0],
            key,
            frequency: 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0),
            ..strike(0, 2.0, Material::Rubber)
        }
    }

    /// The keys the stick hit, in order.
    fn sticks_hit(world: &mut World) -> Vec<u8> {
        let mut keys = Vec::new();
        world.take(|happening| {
            if happening.kind == HappeningKind::Hit && (happening.one == 202 || happening.other == 202) {
                keys.extend(happening.key);
            }
        });
        keys
    }

    #[test]
    fn a_keys_stick_rings_its_own_bar_alone_though_its_neighbours_overlap_it() {
        let mut world = world_of(&[(0, bells())]);
        for key in 60..68 {
            world.launch(rung(key));
        }
        run(&mut world, (0.2 * RATE) as usize);
        let mut hit = sticks_hit(&mut world);
        hit.sort_unstable();
        assert_eq!(hit, (60..68).collect::<Vec<u8>>());
    }

    #[test]
    fn with_the_room_full_of_bars_every_note_of_a_chord_is_struck() {
        // 24 bodies, 6 the surfaces: 30 keys played one by one fill it with bars, which stay.
        let mut world = world_of(&[(0, bells())]);
        for key in 30..60 {
            world.launch(rung(key));
            run(&mut world, (0.05 * RATE) as usize);
        }
        sticks_hit(&mut world);
        // A chord at one sample: each note's bar and stick are silent as they are made, and were
        // the quietest, the next note's to take.
        for key in [72, 76, 79, 84, 88, 91] {
            world.launch(rung(key));
        }
        run(&mut world, (0.2 * RATE) as usize);
        let mut hit = sticks_hit(&mut world);
        hit.sort_unstable();
        assert_eq!(hit, vec![72, 76, 79, 84, 88, 91]);
    }

    /// A 5 cm `material` ball thrown from `from` along `direction` at `speed`, turning by `spin`,
    /// and the world it is in.
    fn spun(material: Material, from: [f64; 3], direction: [f64; 3], speed: f64, spin: [f64; 3]) -> World {
        let ball = Template { role: Role::Launched, shape: Shape::Ball, material, size: 0.05, ..Template::default() };
        let mut world = world_of(&[(0, ball)]);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from, short_of: None },
            direction,
            speed,
            spin,
            ..strike(0, speed, material)
        });
        world
    }

    fn the_ball(world: &World) -> &Body {
        world.bodies.iter().find(|b| b.live && b.kind == Kind::Free).unwrap()
    }

    #[test]
    fn a_ball_slid_along_the_floor_without_spin_grips_and_rolls_at_five_sevenths_of_its_speed() {
        let mut world = spun(Material::Steel, [2.5, 1.0, 0.0251], [0.0, 1.0, 0.0], 2.0, [0.0; 3]);
        run(&mut world, (0.5 * RATE) as usize);
        let ball = the_ball(&world);
        // Rolling: its surface still where it touches, w r = v.
        let rolling = -ball.turning[0] * ball.radius;
        assert!((rolling / ball.speed[1] - 1.0).abs() < 0.02, "{rolling} {:?}", ball.speed);
        // Friction has turned 2/7 of its speed into turning; rolling slows it a little more.
        assert!((1.36..1.44).contains(&ball.speed[1]), "{:?}", ball.speed);
    }

    #[test]
    fn backspin_bounces_a_ball_back_and_topspin_bounces_it_on() {
        // Dropped moving north at 1 m/s, turning 200 radians a second about the east-west axis.
        // Gripping, it leaves at (5 v - 2 r w) / 7, a solid ball's: -0.71 m/s, back.
        let bounced = |spin: f64| {
            let down = [0.0, 1.0, -3.0];
            let mut world = spun(Material::Rubber, [2.5, 1.0, 0.3], unit(down, [0.0; 3]), length(down), [spin, 0.0, 0.0]);
            for _ in 0..(0.5 * RATE) as usize {
                world.step();
                let ball = the_ball(&world);
                if ball.speed[2] > 0.5 {
                    return ball.speed[1];
                }
            }
            panic!("it never bounced");
        };
        // Turning about east: its bottom moves north, so the floor pushes it south.
        let back = bounced(200.0);
        let on = bounced(-200.0);
        let none = bounced(0.0);
        assert!((-0.8..-0.5).contains(&back), "{back}");
        assert!(on > none + 0.5, "{on} {none}");
    }

    #[test]
    fn a_ball_thrown_with_sidespin_curves() {
        // Weightless, thrown north at 10 m/s, a ping-pong-light ball: plastic, a tenth as dense.
        let ball = Template {
            role: Role::Launched,
            shape: Shape::Shell,
            material: Material::Plastic,
            size: 0.04,
            thickness: 0.0004,
            ..Template::default()
        };
        let curve = |spin: f64| {
            let mut world = world_of(&[(0, ball)]);
            world.set_gravity(0.0);
            world.set_room(Room { size: [20.0, 20.0, 20.0], ..Room::default() });
            world.launch(Launch {
                what: Launched::Throw { object: 0, from: [10.0, 1.0, 10.0], short_of: None },
                direction: [0.0, 1.0, 0.0],
                speed: 10.0,
                spin: [0.0, 0.0, spin],
                ..strike(0, 10.0, Material::Plastic)
            });
            run(&mut world, (0.5 * RATE) as usize);
            the_ball(&world).place[0] - 10.0
        };
        // 50 turns a second about the vertical, anticlockwise from above: w x v points west.
        assert!(curve(0.0).abs() < 1e-9);
        assert!(curve(std::f64::consts::TAU * 50.0) < -0.3, "{}", curve(std::f64::consts::TAU * 50.0));
        assert!(curve(-std::f64::consts::TAU * 50.0) > 0.3);
    }

    #[test]
    fn a_tuned_bar_struck_rings_at_its_key_and_a_harder_strike_is_louder_and_brighter() {
        let bar = Template {
            role: Role::Keys,
            shape: Shape::Bar,
            material: Material::Oak,
            tuned: true,
            place: [2.5, 2.5, 0.8],
            ..Template::default()
        };
        let mut soft = world_of(&[(0, bar)]);
        soft.set_listener(Listener { technique: Technique::Coincident, ..Listener::default() });
        soft.launch(strike(0, 1.0, Material::Rubber));
        let quiet = run(&mut soft, 8000);
        let lowest = soft.sounding_lowest(0, Some(60)).unwrap();
        assert!((lowest / 261.63 - 1.0).abs() < 1e-6, "{lowest}");
        let mut hard = world_of(&[(0, bar)]);
        hard.set_listener(Listener { technique: Technique::Coincident, ..Listener::default() });
        hard.launch(strike(0, 8.0, Material::Rubber));
        let loud = run(&mut hard, 8000);
        assert!(energy(&quiet) > 0.0);
        assert!(energy(&loud) > 20.0 * energy(&quiet), "{} {}", energy(&loud), energy(&quiet));
    }

    #[test]
    fn a_strike_at_any_speed_gives_only_numbers() {
        for material in [Material::Steel, Material::Glass, Material::Felt] {
            for speed in [0.0, 0.01, 3.0, 300.0, 1e6, f64::NAN] {
                let plate = Template {
                    role: Role::Placed,
                    shape: Shape::Plate,
                    material,
                    size: 0.3,
                    thickness: 0.003,
                    ..Template::default()
                };
                let mut world = world_of(&[(0, plate)]);
                world.launch(strike(0, speed, Material::Rubber));
                for [l, r] in run(&mut world, 4800) {
                    assert!(l.is_finite() && r.is_finite(), "{material:?} at {speed}");
                }
            }
        }
    }

    #[test]
    fn glass_struck_too_hard_breaks_and_its_pieces_fly_and_fall() {
        let glass = Template {
            role: Role::Placed,
            shape: Shape::Bar,
            material: Material::Glass,
            size: 0.25,
            thickness: 0.006,
            modes: 8,
            ..Template::default()
        };
        let mut world = world_of(&[(0, glass)]);
        world.launch(strike(0, 1.0, Material::Steel));
        run(&mut world, 2400);
        assert_eq!(world.broken(0), 0);
        world.launch(strike(0, 9.0, Material::Steel));
        run(&mut world, 240);
        assert!(world.broken(0) > 0);
        assert!(world.free_places().count() > 1);
        // Three seconds on, every piece is on the floor or gone.
        run(&mut world, 144_000);
        let after: Vec<f64> = world.free_places().map(|p| p[2]).collect();
        assert!(after.iter().all(|&z| z < 0.05), "{after:?}");
        // Repaired, it is whole again.
        world.repair();
        assert_eq!(world.broken(0), 0);
    }

    #[test]
    fn four_shards_a_mode_shatter_glass_into_four_times_the_pieces() {
        let pieces = |shards: f32| {
            let glass = Template {
                role: Role::Placed,
                shape: Shape::Bar,
                material: Material::Glass,
                size: 0.25,
                thickness: 0.006,
                modes: 8,
                shards,
                ..Template::default()
            };
            let objects = std::array::from_fn(|k| (Arc::new(Shaped::new(Shape::Bar, if k == 0 { 8 } else { 1 }, None)), None));
            let mut world = World::new(Making { rate: RATE, most_bodies: 64, objects });
            world.set(0, glass);
            // Past twice its strength: all eight modes go.
            world.launch(strike(0, 9.0, Material::Steel));
            run(&mut world, 480);
            world.free_places().count() - 1
        };
        assert_eq!(pieces(1.0), 8);
        assert_eq!(pieces(4.0), 32);
    }

    #[test]
    fn steel_struck_too_hard_dents_out_of_tune_and_stays_so_until_repaired() {
        let steel = Template {
            role: Role::Placed,
            shape: Shape::Plate,
            material: Material::Steel,
            size: 0.3,
            thickness: 0.002,
            ..Template::default()
        };
        let mut world = world_of(&[(0, steel)]);
        let before = {
            run(&mut world, 32);
            world.sounding_lowest(0, None).unwrap()
        };
        for _ in 0..4 {
            world.launch(strike(0, 40.0, Material::Steel));
            run(&mut world, 480);
        }
        assert!(world.detuned(0) != 0.0);
        let after = world.sounding_lowest(0, None).unwrap();
        assert!((after / before - 1.0).abs() > 1e-4, "{before} {after}");
        world.repair();
        run(&mut world, 32);
        assert!((world.sounding_lowest(0, None).unwrap() / before - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_same_world_gives_the_same_samples() {
        let make = || {
            let bowl = Template {
                role: Role::Placed,
                shape: Shape::Shell,
                material: Material::Brass,
                size: 0.2,
                thickness: 0.003,
                glide: 2.0,
                wobble: 1.0,
                ..Template::default()
            };
            let mut world = world_of(&[(0, bowl)]);
            world.launch(strike(0, 20.0, Material::Steel));
            run(&mut world, 9600)
        };
        assert_eq!(make(), make());
    }

    fn steel_tine(glide: f32, wobble: f32, wobble_rate: f32, wobble_quickening: f32) -> Template {
        Template {
            role: Role::Placed,
            shape: Shape::Tine,
            material: Material::Steel,
            size: 0.06,
            thickness: 0.0012,
            modes: 4,
            strength: 1e5,
            glide,
            wobble,
            wobble_rate,
            wobble_quickening,
            ..Template::default()
        }
    }

    #[test]
    fn a_tine_glides_by_its_length_and_no_further_than_an_octave() {
        // Measured over its thickness, a tine plucked hard swings dozens of times as far, and
        // glided three octaves, each mode its own way; struck by a rubber ball, it hardly moves at 3 m/s and is 4.6 semitones sharp at 30 (Rory: the kalimba's pitch spanned octaves).
        for (speed, least, most) in [(3.0, 0.0, 0.2), (30.0, 1.0, 12.0)] {
            let mut world = world_of(&[(0, steel_tine(1.0, 0.0, 6.0, 0.0))]);
            world.launch(strike(0, 0.0, Material::Steel));
            run(&mut world, 32);
            let rest = world.sounding_lowest(0, None).unwrap();
            world.launch(strike(0, speed, Material::Rubber));
            let mut highest = rest;
            for _ in 0..(0.3 * RATE) as usize / 16 {
                run(&mut world, 16);
                highest = highest.max(world.sounding_lowest(0, None).unwrap());
            }
            let semitones = 12.0 * (highest / rest).log2();
            assert!(semitones > least && semitones < most, "at {speed} m/s: {semitones} semitones");
        }
    }

    /// What a body holds, its modes and its drive's spring, in joules.
    fn held(body: &Body) -> f64 {
        let modal_mass = body.mass / 4.0;
        let mut joules = 0.0;
        let mut x = 0.0f64;
        for m in 0..body.modes {
            let w = f64::from(body.w[m]);
            joules += 0.5 * modal_mass * w * w * f64::from(body.re[m] * body.re[m] + body.im[m] * body.im[m]);
            x += f64::from(body.struck_shape[m] * body.re[m]);
        }
        if body.drive_push > 0.0 {
            let u = (x * body.drive_over).powi(2);
            let most = body.drive_most;
            joules += body.drive_push / body.drive_over * most / 2.0 * (u - most * (1.0 + u / most).ln());
        }
        joules
    }

    #[test]
    fn a_driven_tine_trades_among_its_modes_and_gains_nothing() {
        // A tine plucked at its tip by a thumb's 8 g, ringing for good, its drive and its glide
        // together: the glide once followed the swing within each cycle, which the drive's spring
        // ripples at twice the pitch, and pumped it 23 dB in half a second.
        let pluck = |drive: f32, speed: f64| {
            let mut tine = steel_tine(0.3, 0.0, 6.0, 0.0);
            tine.drive = drive;
            tine.decay = 1000.0;
            tine.top_decay = 1000.0;
            let mut world = world_of(&[(0, tine)]);
            let mut launch = strike(0, speed, Material::Rubber);
            if let Launched::Strike { point, size, mass, .. } = &mut launch.what {
                *point = 0.95;
                *size = 0.018;
                *mass = 0.008;
            }
            world.launch(launch);
            run(&mut world, 480);
            let body = |world: &World| world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap().clone();
            let start = held(&body(&world));
            let mut most = start;
            let mut upper = 0.0;
            for _ in 0..50 {
                run(&mut world, 480);
                let tine = body(&world);
                most = most.max(held(&tine));
                upper += (2..tine.modes).map(|m| f64::from(tine.re[m].powi(2) + tine.im[m].powi(2)) * f64::from(tine.w[m]).powi(2)).sum::<f64>();
            }
            (start, most, upper)
        };
        for speed in [2.4, 15.0, 30.0] {
            let (start, most, _) = pluck(1.0, speed);
            assert!(most < start * 1.05, "at {speed} m/s: {start} J rose to {most}");
        }
        let (_, _, plain) = pluck(0.0, 15.0);
        let (_, _, driven) = pluck(1.0, 15.0);
        assert!(driven > 3.0 * plain, "the upper modes: {plain} plain, {driven} driven");
    }

    #[test]
    fn a_quickening_wobble_speeds_up_as_it_settles() {
        let crossings = |quickening: f32| {
            let mut world = world_of(&[(0, steel_tine(0.0, 0.3, 20.0, quickening))]);
            world.launch(strike(0, 0.0, Material::Steel));
            run(&mut world, 32);
            let rest = world.sounding_lowest(0, None).unwrap();
            world.launch(strike(0, 20.0, Material::Steel));
            let mut sides = Vec::new();
            for _ in 0..(5.0 * RATE) as usize / 16 {
                run(&mut world, 16);
                sides.push(world.sounding_lowest(0, None).unwrap() > rest);
            }
            let per_second = (RATE / 16.0) as usize;
            let count = |from: usize| sides[from..from + per_second].windows(2).filter(|w| w[0] != w[1]).count();
            (count(per_second / 10), count(4 * per_second))
        };
        let (early, late) = crossings(0.0);
        assert!(early.abs_diff(late) <= 2, "steady: {early} then {late}");
        let (early, late) = crossings(3.0);
        assert!(late >= early + 6 && late <= 41, "quickening: {early} then {late}");
    }

    fn bowl(elevation: f32) -> Template {
        Template {
            role: Role::Launched,
            shape: Shape::Bowl,
            material: Material::Aluminium,
            size: 0.16,
            thickness: 0.0015,
            modes: 6,
            mouth_elevation: elevation,
            ..Template::default()
        }
    }

    fn on_oak(templates: &[(usize, Template)]) -> World {
        let mut world = world_of(templates);
        let mut room = Room::default();
        room.surfaces[0] = Some(Material::Oak);
        world.set_room(room);
        world
    }

    fn dropped(object: usize, from: [f64; 3], speed: f64, spin: [f64; 3]) -> Launch {
        Launch {
            what: Launched::Throw { object, from, short_of: None },
            direction: [0.0, 0.0, -1.0],
            speed,
            spin,
            ..strike(0, 0.0, Material::Steel)
        }
    }

    fn the_bowl(world: &World) -> Option<&Body> {
        world.bodies.iter().find(|b| b.live && b.kind == Kind::Free && b.form == Shape::Bowl)
    }

    #[test]
    fn a_bowl_dropped_mouth_up_settles_on_its_dome_and_mouth_down_falls_flat_on_its_rim() {
        // Its centre of mass is half its radius from its rim, so lying either way it is 4 cm up.
        for (elevation, ends) in [(90.0, 1.0), (85.0, 1.0), (-75.0, -1.0)] {
            let mut world = on_oak(&[(0, bowl(elevation))]);
            world.launch(dropped(0, [2.5, 2.0, 0.4], 0.5, [0.0; 3]));
            let mut seen = None;
            // Rocking on its dome, tipped 5 degrees, it settles in some 4 seconds.
            for _ in 0..200 {
                run(&mut world, 2400);
                if let Some(b) = the_bowl(&world) {
                    seen = Some((b.axis[2], b.place[2]));
                }
            }
            let (axis, height) = seen.unwrap();
            assert!((axis - ends).abs() < 0.01, "from {elevation} degrees: its axis ends {axis}");
            assert!((height - 0.04).abs() < 0.005, "from {elevation} degrees: {height} m up");
        }
    }

    #[test]
    fn a_bowl_spun_mouth_down_rolls_on_its_rim_and_its_air_falls_as_it_settles() {
        // Euler's disk, by a bowl's two moments of inertia: it rolls round on its rim for
        // seconds, and lowering itself flat closes the slit under its rim, so the air in it sounds
        // lower (Rory). With one moment of inertia it leaned further over and turned mouth up.
        let mut world = on_oak(&[(0, bowl(-45.0))]);
        world.launch(dropped(0, [2.5, 2.0, 0.12], 0.1, [0.0, 0.0, 38.0]));
        let mut gaps = Vec::new();
        let mut leaning = 0;
        for _ in 0..120 {
            run(&mut world, 2400);
            let b = the_bowl(&world).unwrap();
            gaps.push(b.cavity.gap);
            leaning += usize::from(b.axis[2] > -0.9 && b.axis[2] < -0.3);
        }
        let b = the_bowl(&world).unwrap();
        assert!(b.axis[2] < -0.999, "it ends flat: {:?}", b.axis);
        assert!(leaning > 40, "it rolls on its rim for {} of 120 twentieths", leaning);
        let open = gaps.iter().copied().fold(0.0, f64::max);
        assert!(open > 0.07 && *gaps.last().unwrap() < 0.005, "the slit from {open} to {:?}", gaps.last());
    }

    #[test]
    fn a_bowl_rocking_on_its_dome_is_worked_once_a_sample() {
        // Its modes hardly move at its pole, and a contact that took them all for moving there met
        // a mass far lighter than the bowl's and was worked 64 times a sample for as long as it
        // rocked, which a few notes of a patch made more than a core.
        let mut world = on_oak(&[(0, bowl(85.0))]);
        world.launch(dropped(0, [2.5, 2.0, 0.3], 0.5, [0.0; 3]));
        run(&mut world, 48000);
        let before = world.worked;
        run(&mut world, 48000);
        let steps = (world.worked - before) as f64 / 48000.0;
        assert!(steps < 2.0, "{steps} steps a sample");
    }

    #[test]
    fn a_coconut_clapped_again_and_again_sounds_alike_each_time() {
        // A striker from a distance of 0 begins touching, and the gap between the halves' rims
        // stepped shut: slid shut at 10 m/s it pushed out air no blow had, on every clap but the
        // first, whose held half's air had not begun.
        let coconut = |role: Role, elevation: f32, size: f64| Template {
            role,
            shape: Shape::Bowl,
            material: Material::Oak,
            size,
            thickness: 0.0045,
            modes: 8,
            mouth_elevation: elevation,
            place: [2.5, 2.5, 0.9],
            ..Template::default()
        };
        let mut world = on_oak(&[(0, coconut(Role::Placed, 90.0, 0.11)), (1, coconut(Role::Launched, -90.0, 0.115))]);
        world.set_air_levels(0.0, 0.0);
        let mut peaks = Vec::new();
        for _ in 0..3 {
            world.launch(Launch {
                what: Launched::Strike { object: 0, from: [2.5, 2.5, 1.5], point: 0.5, striker: Striker::Object(1), material: Material::Oak, size: 0.0, mass: 0.0, hand: Hand::Lifts },
                direction: [0.0, 0.0, 1.0],
                speed: 1.7,
                ..strike(0, 0.0, Material::Steel)
            });
            peaks.push(run(&mut world, 12000).iter().fold(0.0f32, |most, [l, _]| most.max(l.abs())));
        }
        let (least, most) = (peaks.iter().copied().fold(f32::MAX, f32::min), peaks.iter().copied().fold(0.0, f32::max));
        assert!(most / least < 1.05, "{peaks:?}");
    }

    #[test]
    fn coconut_halves_pressed_together_off_true_rock_shut_and_are_worked_once_a_sample() {
        // Met centre to centre, a half coming down along its own axis was pushed through its
        // middle and stayed tilted on one side of its rim for good, its air never shut in; and the
        // stiff contact of rim on rim was worked 64 times a sample while the key was held.
        let coconut = |role: Role, elevation: f32, size: f64| Template {
            role,
            shape: Shape::Bowl,
            material: Material::Oak,
            size,
            thickness: 0.006,
            modes: 16,
            mouth_elevation: elevation,
            place: [2.5, 2.5, 0.9],
            ..Template::default()
        };
        let mut world = on_oak(&[(0, coconut(Role::Placed, 90.0, 0.11)), (1, coconut(Role::Launched, -90.0, 0.115))]);
        world.launch(Launch {
            what: Launched::Strike { object: 0, from: [2.5, 2.5, 1.5], point: 0.5, striker: Striker::Object(1), material: Material::Oak, size: 0.0, mass: 0.3, hand: Hand::Presses },
            direction: unit([0.05, 0.03, 1.0], [0.0, 0.0, 1.0]),
            speed: 1.5,
            distance: 0.04,
            ..strike(0, 0.0, Material::Steel)
        });
        run(&mut world, 24000);
        let before = world.worked;
        run(&mut world, 24000);
        let half = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free && b.form == Shape::Bowl).unwrap();
        assert!(half.axis[2] < -0.9999, "it rocks shut: {:?}", half.axis);
        assert!(half.cavity.gap < 0.001, "its air shut in: {}", half.cavity.gap);
        let steps = (world.worked - before) as f64 / 24000.0;
        assert!(steps < 1.5, "{steps} steps a sample");
    }

    fn coconut_halves(hand: Hand, lifting: f64) -> World {
        let coconut = |role: Role, elevation: f32, size: f64| Template {
            role,
            shape: Shape::Bowl,
            material: Material::Oak,
            size,
            thickness: 0.006,
            modes: 16,
            decay: 0.4,
            mouth_elevation: elevation,
            rim_gap: 0.02,
            place: [2.5, 2.5, 0.9],
            ..Template::default()
        };
        let mut world = on_oak(&[(0, coconut(Role::Placed, 90.0, 0.11)), (1, coconut(Role::Launched, -90.0, 0.115))]);
        world.set_air_levels(0.0, 0.0);
        world.launch(Launch {
            what: Launched::Strike { object: 0, from: [2.5, 2.5, 1.5], point: 0.5, striker: Striker::Object(1), material: Material::Oak, size: 0.0, mass: 0.3, hand },
            direction: unit([0.05, 0.03, 1.0], [0.0, 0.0, 1.0]),
            speed: 1.5,
            distance: 0.04,
            lifting,
            ..strike(0, 0.0, Material::Steel)
        });
        world
    }

    #[test]
    fn coconut_halves_pressed_and_drawn_apart_slowly_or_fast_are_all_but_silent() {
        // Rory: lifting makes almost no sound. The hand let go at once and the halves sprang back;
        // the air was heard by its flow through the slit alone, where outside its coming in and
        // the halves' drawing apart all but cancel; the hand came up to speed in a sample, the
        // gap stopped dead at the radius, and a half drawn away seemed to slide off the other:
        // each knocked, as loud as the clop at 3 m/s.
        for lifting in [0.5, 3.0] {
            let mut world = coconut_halves(Hand::Presses, lifting);
            let clop = run(&mut world, 48000).iter().take(4800).fold(0.0f32, |m, [l, _]| m.max(l.abs()));
            world.follow(&[(0, 1, 261.63, false)]);
            let lift = run(&mut world, 9600).iter().fold(0.0f32, |m, [l, _]| m.max(l.abs()));
            assert!(lift < clop / 30.0, "lifting at {lifting} m/s: {lift} Pa, the clop {clop}");
        }
    }

    #[test]
    fn a_coconut_half_let_fall_rattling_on_the_other_is_worked_once_a_sample_mostly() {
        // A rim rattling and rolling on what it lay on began a contact every few samples, each
        // worked 64 times a sample (Rory: the processor spiked).
        let mut world = coconut_halves(Hand::LetsFall, 1.0);
        let mut worst = 0.0f64;
        for _ in 0..300 {
            let before = world.worked;
            run(&mut world, 480);
            worst = worst.max((world.worked - before) as f64 / 480.0);
        }
        assert!(worst < 16.0, "{worst} steps a sample at worst over 10 ms");
    }

    #[test]
    fn the_air_between_coconut_halves_pressed_together_never_clicks() {
        // The rims' places tremble at their contact's kilohertz, and the air, heard by its
        // squeezing's second change, made every tremble a click, its sharpest step 500 times what
        // it gave out on the whole (Rory: lots of tiny little clicks).
        let mut world = coconut_halves(Hand::Presses, 3.0);
        let mut air = Vec::new();
        for _ in 0..24000 {
            world.step();
            air.push(world.bodies.iter().filter(|b| b.live && b.form == Shape::Bowl).map(|b| b.cavity.heard).sum::<f64>());
        }
        let rms = (air.iter().map(|v| v * v).sum::<f64>() / air.len() as f64).sqrt();
        let sharpest = (1..air.len() - 1).map(|j| (air[j + 1] - 2.0 * air[j] + air[j - 1]).abs()).fold(0.0, f64::max);
        assert!(sharpest < 3.0 * rms, "sharpest {sharpest}, rms {rms}");
    }

    #[test]
    fn a_ringing_tine_plucked_again_is_no_sharper_than_a_first_pluck() {
        // A tine's tip swings further than its thickness, and its surface's reach held to half
        // the thinner body's radius and clipped flipped from one end of a millimetre to the other
        // as it swung: a ringing tine plucked again clicked (Rory).
        let tine = Template {
            role: Role::Keys,
            shape: Shape::Tine,
            material: Material::Steel,
            thickness: 0.0012,
            modes: 4,
            tuned: true,
            place: [2.5, 1.8, 1.0],
            ..Template::default()
        };
        let mut world = world_of(&[(0, tine)]);
        let mut sharpest = Vec::new();
        for _ in 0..4 {
            let mut launch = strike(0, 1.4, Material::Rubber);
            if let Launched::Strike { point, size, mass, .. } = &mut launch.what {
                *point = 0.95;
                *size = 0.018;
                *mass = 0.008;
            }
            launch.key = 67;
            launch.frequency = 392.0;
            world.launch(launch);
            let heard = run(&mut world, 19200);
            let left: Vec<f32> = heard.iter().map(|[l, _]| *l).collect();
            sharpest.push((1..2000).map(|j| (left[j + 1] - 2.0 * left[j] + left[j - 1]).abs()).fold(0.0f32, f32::max));
        }
        // Clipped, the plucks again were 2 to 4.4 Pa a sample squared; held smoothly to the
        // larger's half radius, and the thumb taken away once it has pushed, they are as a first.
        assert!(sharpest.iter().all(|&s| s < 1.0), "{sharpest:?}");
    }

    #[test]
    fn marbles_shaken_in_a_box_roll_to_rest_when_it_is_still() {
        // Put back at their first touch of the wall and their way out turned back in, marbles
        // bounced off it as hard as they came and never rolled, running round a still box for
        // as long as it was heard (Rory: it might be gravity).
        let boxy = Template { role: Role::Placed, shape: Shape::Shell, material: Material::Plastic, size: 0.1, thickness: 0.0015, modes: 8, decay: 0.04, place: [2.2, 2.0, 1.2], ..Template::default() };
        let marble = Template { role: Role::Inside, shape: Shape::Ball, material: Material::Steel, size: 0.01, modes: 4, within: 0, count: 4.0, ..Template::default() };
        let mut world = world_of(&[(0, boxy), (1, marble)]);
        world.set(1, marble);
        run(&mut world, 24000);
        // Shaken 6 cm east and back in 40 ms strokes.
        for stroke in 0..8 {
            for i in 0..1920 {
                let t = i as f64 / 1920.0;
                let swing = 0.5 - 0.5 * (std::f64::consts::PI * t).cos();
                let swing = if stroke % 2 == 0 { swing } else { 1.0 - swing };
                if i % 16 == 0 {
                    world.set(0, Template { place: [2.2 + 0.06 * swing, 2.0, 1.2], ..boxy });
                    world.set(1, marble);
                }
                world.step();
            }
        }
        run(&mut world, 4 * 48000);
        let marbles: Vec<&Body> = world.bodies.iter().filter(|b| b.live && b.within.is_some()).collect();
        assert_eq!(marbles.len(), 4);
        assert!(marbles.iter().all(|b| b.asleep), "{:?}", marbles.iter().map(|b| length(b.speed)).collect::<Vec<_>>());
    }

    #[test]
    fn beads_in_a_shaken_egg_stay_in_it_rattle_and_settle() {
        // Rory: an egg shaker, beads bouncing about inside a hollow ball.
        let egg = Template {
            role: Role::Placed,
            shape: Shape::Shell,
            material: Material::Plastic,
            size: 0.05,
            thickness: 0.0015,
            modes: 8,
            place: [2.5, 2.5, 1.0],
            ..Template::default()
        };
        let bead = Template {
            role: Role::Inside,
            shape: Shape::Ball,
            material: Material::Plastic,
            size: 0.004,
            modes: 3,
            within: 0,
            count: 5.0,
            ..Template::default()
        };
        let mut world = world_of(&[(0, egg), (1, bead)]);
        world.set(1, bead);
        let inside = |w: &World| {
            let egg = w.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
            let beads: Vec<&Body> = w.bodies.iter().filter(|b| b.live && b.within.is_some()).collect();
            let out = beads.iter().map(|b| length(sub(b.place, egg.place)) + b.radius - (egg.radius - egg.thickness)).fold(f64::MIN, f64::max);
            (beads.len(), out, beads.iter().filter(|b| b.asleep).count())
        };
        // Poured in, bumping one another awake, they settle within a few seconds.
        run(&mut world, 3 * 48000);
        let (count, out, asleep) = inside(&world);
        assert_eq!((count, asleep), (5, 5), "five beads, settled");
        assert!(out < 1e-4, "{out}");
        // Shaken 3 cm east and back in 50 ms strokes, by its place, at a hand's speed at most.
        let mut hits = 0;
        let mut fastest = 0.0f64;
        for stroke in 0..6 {
            for i in 0..2400 {
                let t = i as f64 / 2400.0;
                let swing = if stroke % 2 == 0 { 0.5 - 0.5 * (std::f64::consts::PI * t).cos() } else { 0.5 + 0.5 * (std::f64::consts::PI * t).cos() };
                if i % 16 == 0 {
                    world.set(0, Template { place: [2.5 + 0.03 * swing, 2.5, 1.0], ..egg });
                    world.set(1, bead);
                }
                world.step();
                let egg = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
                fastest = fastest.max(length(egg.speed));
                let (_, out, _) = inside(&world);
                assert!(out < 1e-4, "a bead out by {out} m");
            }
            world.take(|h| hits += usize::from(h.kind == HappeningKind::Hit));
        }
        assert!(hits > 20, "{hits} hits");
        // Leapt, it moves no faster than a hand.
        world.set(0, Template { place: [2.4, 2.5, 1.0], ..egg });
        run(&mut world, 16);
        let egg_now = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
        assert!(length(egg_now.speed) <= HAND_FASTEST + 1e-9 && fastest < HAND_FASTEST, "{fastest} {:?}", egg_now.speed);
        // Jolted so, beads run round inside the egg as a roulette ball does, pressed to its wall,
        // losing little, for some seconds.
        run(&mut world, 15 * 48000);
        assert_eq!(inside(&world).2, 5, "settled again");
    }

    #[test]
    fn beads_too_big_to_fit_are_held_so_they_do_and_said_to_be() {
        // Rory: beads too big for their egg, and that cannot break, overloaded the processor.
        let egg = Template {
            role: Role::Placed,
            shape: Shape::Shell,
            material: Material::Plastic,
            size: 0.05,
            thickness: 0.0015,
            place: [2.5, 2.5, 1.0],
            ..Template::default()
        };
        let bead = Template {
            role: Role::Inside,
            shape: Shape::Ball,
            material: Material::Plastic,
            size: 0.02,
            within: 0,
            count: 16.0,
            ..Template::default()
        };
        let mut world = world_of(&[(0, egg), (1, bead)]);
        world.set(1, bead);
        let room = 0.025 - 0.0015;
        let most = room * (0.5f64 / 16.0).cbrt();
        let beads: Vec<f64> = world.bodies.iter().filter(|b| b.live && b.within.is_some()).map(|b| b.radius).collect();
        assert_eq!(beads.len(), 16);
        assert!(beads.iter().all(|&r| r <= most * 1.001), "{beads:?}, at most {most}");
        let Some((Smaller::ToFit, size, 0)) = world.held(1) else { panic!("{:?}", world.held(1)) };
        assert!((size / 2.0 - most).abs() < 1e-6, "held to {size} m across");
        // Room enough again, they are made again as they say, and nothing is held.
        world.set(1, Template { size: 0.004, count: 5.0, ..bead });
        assert!(world.bodies.iter().filter(|b| b.live && b.within.is_some()).all(|b| (b.radius - 0.002).abs() < 1e-9));
        assert_eq!(world.bodies.iter().filter(|b| b.live && b.within.is_some()).count(), 5);
        run(&mut world, 48000);
    }

    #[test]
    fn beads_follow_their_object_where_they_lie_and_are_made_anew_as_it_is_resized() {
        // Made once and kept, as what is thrown is, beads did not follow a change to their size
        // or material (Rory); grown where they lay, they would lie in one another.
        let egg = Template {
            role: Role::Placed,
            shape: Shape::Shell,
            material: Material::Plastic,
            size: 0.05,
            thickness: 0.0015,
            place: [2.5, 2.5, 1.0],
            ..Template::default()
        };
        let bead = Template {
            role: Role::Inside,
            shape: Shape::Ball,
            material: Material::Plastic,
            size: 0.004,
            within: 0,
            count: 5.0,
            ..Template::default()
        };
        let mut world = world_of(&[(0, egg), (1, bead)]);
        world.set(1, bead);
        run(&mut world, 3 * 48000);
        let lying = |w: &World| w.bodies.iter().filter(|b| b.live && b.within.is_some()).map(|b| (b.made, b.place, b.radius, b.mass)).collect::<Vec<_>>();
        let before = lying(&world);
        // Of steel, they are steel where they lie.
        let steel = Template { material: Material::Steel, ..bead };
        world.set(1, steel);
        run(&mut world, 32);
        let after = lying(&world);
        assert_eq!(after.len(), 5);
        let heavier = Shape::Ball.mass(0.004, 0.004, &Material::Steel.properties());
        for ((made, place, _, _), (made_now, place_now, _, mass)) in before.iter().zip(&after) {
            assert_eq!(made, made_now, "the same beads");
            assert!(length(sub(*place, *place_now)) < 1e-6 && (mass / heavier - 1.0).abs() < 1e-9);
        }
        // Bigger, they are made anew, as many, as big as they now say.
        world.set(1, Template { size: 0.006, ..steel });
        run(&mut world, 32);
        let resized = lying(&world);
        assert_eq!(resized.len(), 5);
        assert!(resized.iter().all(|(made, _, radius, _)| *made > before[0].0 && (radius - 0.003).abs() < 1e-9), "{resized:?}");
        // And so as the egg is.
        world.set(0, Template { size: 0.06, ..egg });
        run(&mut world, 32);
        let egg_grown = lying(&world);
        assert_eq!(egg_grown.len(), 5);
        assert!(egg_grown.iter().all(|(made, ..)| *made > resized[0].0));
    }

    #[test]
    fn a_rattle_ball_thrown_about_the_room_keeps_its_beads_and_takes_them_with_it() {
        // Rory: a rattling ball that bounces around a room, beads inside a launched object.
        let ball = Template {
            role: Role::Launched,
            shape: Shape::Shell,
            material: Material::Plastic,
            size: 0.07,
            thickness: 0.002,
            modes: 6,
            ..Template::default()
        };
        let bead = Template {
            role: Role::Inside,
            shape: Shape::Ball,
            material: Material::Steel,
            size: 0.005,
            modes: 3,
            within: 0,
            count: 5.0,
            ..Template::default()
        };
        let mut world = on_oak(&[(0, ball), (1, bead)]);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [1.0, 2.0, 1.2], short_of: None },
            direction: unit([1.0, 0.3, 0.4], [1.0, 0.0, 0.0]),
            speed: 4.0,
            ..strike(0, 0.0, Material::Steel)
        });
        let beads = |w: &World| w.bodies.iter().filter(|b| b.live && b.within.is_some()).count();
        assert_eq!(beads(&world), 5);
        let mut rattles = 0;
        let mut travelled = 0.0f64;
        for _ in 0..(3.0 * RATE) as usize {
            world.step();
            let Some(ball) = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free && b.form == Shape::Shell) else { break };
            travelled = travelled.max(length(sub(ball.place, [1.0, 2.0, 1.2])));
            for bead in world.bodies.iter().filter(|b| b.live && b.within.is_some()) {
                // Pressed into the wall no further than a contact squashes, a millimetre at most.
                let out = length(sub(bead.place, ball.place)) + bead.radius - (ball.radius - ball.thickness);
                assert!(out < 1e-3, "a bead out by {out} m");
            }
            // Object 2, a bead, hitting anything.
            world.take(|h| rattles += usize::from(h.kind == HappeningKind::Hit && (h.one == 2 || h.other == 2)));
        }
        assert!(travelled > 1.0, "it flew {travelled} m");
        assert!(rattles > 5, "{rattles} rattles");
        // Taken away, it takes its beads.
        for body in world.bodies.iter_mut().filter(|b| b.live && b.kind == Kind::Free && b.form == Shape::Shell) {
            body.live = false;
        }
        world.step();
        assert_eq!(beads(&world), 0);
    }

    #[test]
    fn marbles_knock_as_loud_met_just_under_gentle_as_just_over() {
        // Softened and heard as it went, a gentle blow's knock was a twentieth of a hard one's
        // (Rory: marbles are louder than that, I can hear them in my hand): foretold, it goes
        // smoothly across GENTLE, louder as they meet faster.
        let marble = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Steel, size: 0.01, ..Template::default() };
        let loudest = |speed: f64| {
            let mut world = world_of(&[(0, marble), (1, marble)]);
            world.set_gravity(0.0);
            world.set_air_levels(0.0, 0.0);
            for (object, from, way) in [(0, [2.48, 2.0, 1.5], [1.0, 0.0, 0.0]), (1, [2.52, 2.0, 1.5], [-1.0, 0.0, 0.0])] {
                world.launch(Launch {
                    what: Launched::Throw { object, from, short_of: None },
                    direction: way,
                    speed: speed / 2.0,
                    ..strike(0, 0.0, Material::Steel)
                });
            }
            run(&mut world, 9600).iter().fold(0.0f32, |m, [l, r]| m.max(l.abs()).max(r.abs()))
        };
        let (under, over) = (loudest(0.9 * GENTLE), loudest(1.1 * GENTLE));
        assert!(under > 0.5 * over && under < over, "{under} Pa under, {over} over");
    }

    #[test]
    fn a_gentle_contact_is_softened_by_the_depth_its_blow_will_reach() {
        // A gentle contact is worked once a sample, and must be soft enough to be: softened by
        // the depth it began at, nothing, steel marbles settling in a box met at 0.36 m/s with
        // their whole stiffness and stopped dead in a sample, their knock a crack (Rory).
        let marble = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Steel, size: 0.01, ..Template::default() };
        let mut world = world_of(&[(0, marble), (1, marble)]);
        world.set_gravity(0.0);
        for (object, from, way) in [(0, [2.4, 2.0, 1.5], [1.0, 0.0, 0.0]), (1, [2.6, 2.0, 1.5], [-1.0, 0.0, 0.0])] {
            world.launch(Launch {
                what: Launched::Throw { object, from, short_of: None },
                direction: way,
                speed: 0.18,
                ..strike(0, 0.0, Material::Steel)
            });
        }
        for _ in 0..48000 {
            world.step();
            if let Some(contact) = world.contacts.iter().find(|c| c.live) {
                let (k, m, v) = (contact.stiffness, contact.mass, contact.met_at.max(0.05));
                let deepest = (5.0 * m * v * v / (4.0 * k)).powf(0.4);
                let w = (1.5 * k * deepest.sqrt() / m).sqrt();
                assert!(contact.met_at < GENTLE && w <= 0.4 * RATE * 1.001, "{w} radians a second, {} a sample", w / RATE);
                assert!(contact.foretold);
                return;
            }
        }
        panic!("they never met");
    }

    #[test]
    fn a_ball_hollowed_rings_lower_weighs_less_and_gives_and_solid_is_as_it_was() {
        // Rory: a ball's solidity, 0 a skin as thin as can be, 1 solid through.
        let ball = |solidity: f32| Template { role: Role::Placed, shape: Shape::Ball, material: Material::Steel, size: 0.01, solidity, ..Template::default() };
        let made = |solidity: f32| {
            let world = world_of(&[(0, ball(solidity))]);
            let b = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap().clone();
            (b.lowest, b.mass, b.hollow(), b.thickness)
        };
        let props = Material::Steel.properties();
        let (solid, solid_mass, solid_gives, _) = made(1.0);
        assert!((solid - 0.42 * props.shear_speed() / 0.005).abs() < 1e-6 * solid, "solid as it was: {solid}");
        assert!((solid_mass - Shape::Ball.mass(0.01, 0.01, &props)).abs() < 1e-12 && solid_gives == 0.0);
        let mut last = solid;
        for solidity in [0.5f32, 0.2, 0.05, 0.0] {
            let (lowest, mass, gives, wall) = made(solidity);
            assert!(lowest < last && mass < solid_mass && gives > 0.0, "at {solidity}: {lowest} Hz, {mass} kg");
            last = lowest;
            if solidity == 0.05 {
                // A thin shell's ring, 0.1233 c h / a^2, about 6 kHz: within hearing, where solid it was 270 kHz.
                let thin = 0.1233 * props.speed() * wall / (0.005 * 0.005);
                assert!((lowest / thin - 1.0).abs() < 0.1 && lowest < 20000.0, "{lowest} against {thin}");
            }
        }
    }

    #[test]
    fn a_body_asleep_woken_by_a_blow_settles_again_from_the_start() {
        // Still counted settled, a woken body fell back asleep at once, its speed stopped dead,
        // at every bump of a bead running round its egg: a burst of knocks (Rory).
        let egg = Template { role: Role::Placed, shape: Shape::Shell, material: Material::Plastic, size: 0.1, thickness: 0.002, place: [2.5, 2.0, 1.0], ..Template::default() };
        let bead = Template { role: Role::Inside, shape: Shape::Ball, material: Material::Steel, size: 0.01, within: 0, count: 2.0, ..Template::default() };
        let mut world = world_of(&[(0, egg), (1, bead)]);
        world.set(1, bead);
        run(&mut world, 5 * 48000);
        let beads: Vec<usize> = (0..world.bodies.len()).filter(|&j| world.bodies[j].live && world.bodies[j].within.is_some()).collect();
        assert!(beads.iter().all(|&j| world.bodies[j].asleep), "both settled");
        let (mover, lying) = (beads[0], beads[1]);
        let way = unit(sub(world.bodies[lying].place, world.bodies[mover].place), [1.0, 0.0, 0.0]);
        world.bodies[mover].asleep = false;
        world.bodies[mover].settling = 0.0;
        world.bodies[mover].speed = scale(way, 0.3);
        let mut woken = None;
        for i in 0..24000 {
            world.step();
            let body = &world.bodies[lying];
            if woken.is_none() && !body.asleep {
                woken = Some(i);
            }
            if let Some(at) = woken
                && body.asleep
            {
                assert!(i - at > (0.9 * SETTLING * RATE) as usize, "asleep again {} samples after it was woken", i - at);
                return;
            }
        }
        assert!(woken.is_some(), "it was never woken");
    }

    #[test]
    fn an_egg_shattered_whole_lets_its_beads_fall_and_is_gone_until_mended() {
        // Rory: a shaker shattered went on holding its beads in an egg no one could hear.
        let egg = Template {
            role: Role::Placed,
            shape: Shape::Shell,
            material: Material::Glass,
            size: 0.06,
            thickness: 0.0015,
            modes: 8,
            breaks: Some(crate::material::Failure::Shatters),
            place: [2.5, 2.0, 0.5],
            ..Template::default()
        };
        let bead = Template { role: Role::Inside, shape: Shape::Ball, material: Material::Steel, size: 0.006, within: 0, count: 5.0, ..Template::default() };
        let mut world = on_oak(&[(0, egg), (1, bead)]);
        world.set(1, bead);
        run(&mut world, 4800);
        let mut blow = strike(0, 30.0, Material::Steel);
        if let Launched::Strike { from, .. } = &mut blow.what {
            *from = [2.5, 2.0, 0.5];
        }
        world.launch(blow);
        let mut loudest = 0.0f32;
        for _ in 0..(1.5 * RATE) as usize {
            let [l, r] = world.step();
            loudest = loudest.max(l.abs()).max(r.abs());
            world.set(1, bead);
        }
        let shell = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
        assert!(shell.gone, "shattered whole");
        // Let out, they fall to the floor, and lie there or are taken away once still.
        let beads: Vec<&Body> = world.bodies.iter().filter(|b| b.live && b.object == 1 && b.shape == 1).collect();
        assert!(beads.iter().all(|b| b.within.is_none() && b.place[2] < 0.05), "on the floor: {:?}", beads.iter().map(|b| (b.place, b.speed, b.asleep, b.touching)).collect::<Vec<_>>());
        assert!(loudest < 1000.0, "{loudest} Pa");
        // Mended, it is an egg again, with beads of its own inside.
        world.repair();
        world.set(1, bead);
        assert!(world.bodies.iter().filter(|b| b.live && b.within.is_some()).count() == 5);

        // Holding on, it goes on holding them, unheard.
        let holding = Template { holds_on: true, ..egg };
        let mut world = on_oak(&[(0, holding), (1, bead)]);
        world.set(1, bead);
        run(&mut world, 4800);
        let mut blow = strike(0, 30.0, Material::Steel);
        if let Launched::Strike { from, .. } = &mut blow.what {
            *from = [2.5, 2.0, 0.5];
        }
        world.launch(blow);
        run(&mut world, 24000);
        let shell = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
        assert!(!shell.gone && shell.damage.broken.count_ones() >= 8);
        assert_eq!(world.bodies.iter().filter(|b| b.live && b.within.is_some()).count(), 5);
    }

    #[test]
    fn a_bowl_dropped_on_a_bowl_clangs_and_never_blasts() {
        // Where one bowl takes another's mouth for what its own faces, the slit between them came
        // and went at once, and pushed all the air between in a sample: 1900 Pa at a metre.
        let mut world = on_oak(&[(0, bowl(85.0)), (1, bowl(-80.0))]);
        world.launch(dropped(0, [2.5, 2.0, 0.6], 1.0, [0.0; 3]));
        run(&mut world, 48000);
        world.launch(dropped(1, [2.5, 2.0, 0.6], 1.0, [0.0; 3]));
        let loudest = run(&mut world, 48000).iter().fold(0.0f32, |most, [l, r]| most.max(l.abs()).max(r.abs()));
        assert!(loudest > 5.0 && loudest < 100.0, "{loudest} Pa");
    }

    #[test]
    fn a_thin_lid_dropped_on_concrete_bounces_no_higher_than_it_fell_and_settles() {
        // A shell this thin bends a long way when it lands and buzzes on its rim as it settles,
        // which a contact timed by the body's mass alone, begun from the rigid gap alone, or
        // whose damping could take the push away, would blow up on.
        for thrown in [1.2, 3.0, 10.0] {
            let lid = Template {
                role: Role::Launched,
                shape: Shape::Shell,
                material: Material::Aluminium,
                size: 0.22,
                thickness: 0.001,
                modes: 6,
                spin: 3.0,
                ..Template::default()
            };
            let mut world = world_of(&[(0, lid)]);
            let mut room = Room::default();
            room.surfaces[0] = Some(Material::Concrete);
            world.set_room(room);
            world.launch(Launch {
                what: Launched::Throw { object: 0, from: [2.5, 2.0, 0.6], short_of: None },
                direction: [0.0, 0.17, -0.98],
                speed: thrown,
                ..strike(0, 0.0, Material::Steel)
            });
            let falls_at = (thrown * thrown + 2.0 * 9.81 * 0.6).sqrt();
            let mut loudest = 0.0f32;
            for _ in 0..(4.0 * RATE) as usize {
                let [l, r] = world.step();
                loudest = loudest.max(l.abs()).max(r.abs());
                for body in world.bodies.iter().filter(|b| b.live && b.kind == Kind::Free) {
                    assert!(length(body.speed) < falls_at * 1.05, "at {thrown}: {:?}", body.speed);
                    assert!(body.place[2] < 0.7 + thrown * thrown / 19.6 && body.place[2] > 0.05, "{:?}", body.place);
                }
            }
            assert!(loudest < 100.0 * thrown as f32, "at {thrown}: {loudest} Pa");
        }
    }

    #[test]
    fn a_ball_launched_only_and_struck_from_the_east_flies_west() {
        let ball = Template {
            role: Role::Launched,
            shape: Shape::Shell,
            material: Material::Steel,
            size: 0.06,
            thickness: 0.001,
            ..Template::default()
        };
        let block = Template {
            role: Role::Launched,
            shape: Shape::Bar,
            material: Material::Oak,
            size: 0.4,
            thickness: 0.04,
            ..Template::default()
        };
        let mut world = world_of(&[(0, ball), (1, block)]);
        world.launch(Launch {
            what: Launched::Strike {
                object: 0,
                from: [2.5, 2.0, 1.5],
                point: 0.5,
                striker: Striker::Object(1),
                material: Material::Oak,
                size: 0.0,
                mass: 0.0,
                hand: Hand::Lifts,
            },
            direction: [1.0, 0.0, 0.0],
            speed: 5.0,
            ..strike(0, 5.0, Material::Oak)
        });
        run(&mut world, 2400);
        // The ball has gone west, at most as fast as the block met it, as they part no faster.
        let ball = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free && b.form == Shape::Shell).unwrap();
        assert!(ball.speed[0] < -3.0 && ball.place[0] < 2.4, "{:?} {:?}", ball.speed, ball.place);
    }

    #[test]
    fn sticks_hammering_bells_leave_no_contact_behind_once_they_are_lifted() {
        // A lifted stick rings on where it stopped, its surface swinging further than the gap
        // it left: its contacts once never parted, pushing forever and worked 64 times a sample.
        let bell = Template {
            role: Role::Keys,
            shape: Shape::Shell,
            material: Material::Brass,
            thickness: 0.003,
            tuned: true,
            strength: 5.0,
            spacing: 0.02,
            ..Template::default()
        };
        let mut world = world_of(&[(0, bell)]);
        for n in 0..24u64 {
            let key = [60, 64, 67, 62][n as usize % 4];
            world.launch(Launch {
                what: Launched::Strike {
                    object: 0,
                    from: [2.5, 1.5, 1.0],
                    point: 0.3,
                    striker: Striker::Stick,
                    material: Material::Oak,
                    size: 0.3,
                    mass: 0.0,
                    hand: Hand::Lifts,
                },
                direction: [0.0, -0.87, 0.5],
                speed: 25.0,
                key,
                note: n + 1,
                ..strike(0, 25.0, Material::Oak)
            });
            run(&mut world, 3000);
        }
        run(&mut world, 48_000);
        // Pieces chipped off the sticks may still be sliding on the floor; nothing touches a bell.
        let on_bells = world.contacts.iter().filter(|c| c.live && world.bodies[c.b].kind == Kind::Key).count();
        assert_eq!(on_bells, 0);
    }

    #[test]
    fn a_soft_shell_driven_into_the_floor_bounces_and_never_goes_through_it() {
        // A thin rubber shell's lowest mode is so soft that, linear, it bends further than the
        // shell is wide: its centre once sank past the floor, which then pushed it on down.
        let shell = Template {
            role: Role::Launched,
            shape: Shape::Shell,
            material: Material::Rubber,
            size: 0.067,
            thickness: 0.003,
            modes: 4,
            ..Template::default()
        };
        for speed in [3.0, 9.0, 30.0] {
            let mut world = world_of(&[(0, shell)]);
            world.launch(Launch {
                what: Launched::Throw { object: 0, from: [2.5, 2.0, 1.0], short_of: None },
                direction: [0.0, 0.0, -1.0],
                speed,
                ..strike(0, 0.0, Material::Rubber)
            });
            let mut highest_after = 0.0f64;
            let mut landed = false;
            for _ in 0..(2.0 * RATE) as usize {
                world.step();
                let Some(place) = world.free_places().next() else { break };
                assert!(place[2] > 0.0, "at {speed}: {place:?}");
                landed |= place[2] < 0.05;
                if landed {
                    highest_after = highest_after.max(place[2]);
                }
            }
            assert!(landed && highest_after > 0.1, "at {speed}: {highest_after}");
        }
    }

    #[test]
    fn a_racket_that_strikes_a_ball_is_lifted_whichever_was_found_first() {
        // Struck from above, the ball is made before the racket and so is found first of the
        // pair: the hand once lifted the ball and left the racket to fly on into the floor.
        let ball = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Rubber, size: 0.067, ..Template::default() };
        let racket = Template {
            role: Role::Launched,
            shape: Shape::Formula,
            material: Material::Aluminium,
            size: 0.27,
            thickness: 0.012,
            breaks: Some(Failure::Never),
            ..Template::default()
        };
        let mut world = world_of(&[(0, ball), (1, racket)]);
        world.launch(Launch {
            what: Launched::Strike {
                object: 0,
                from: [2.5, 2.0, 2.0],
                point: 0.5,
                striker: Striker::Object(1),
                material: Material::Oak,
                size: 0.0,
                mass: 0.0,
                hand: Hand::Lifts,
            },
            direction: [0.0, -0.3, 0.95],
            speed: 20.0,
            ..strike(0, 20.0, Material::Oak)
        });
        let mut hits = Vec::new();
        for _ in 0..(1.5 * RATE) as usize {
            world.step();
            world.take(|h| hits.push(h));
        }
        assert!(hits.iter().any(|h| h.one == 1 && h.other == 301), "{hits:?}");
        assert!(!hits.iter().any(|h| h.one == 2 && h.other == 301), "{hits:?}");
    }

    #[test]
    fn a_pane_lies_as_a_slab_a_ball_dropped_anywhere_on_it_shatters_it() {
        let pane = Template {
            role: Role::Placed,
            shape: Shape::Plate,
            material: Material::Glass,
            size: 1.0,
            thickness: 0.006,
            modes: 8,
            strength: 0.5,
            place: [2.5, 2.0, 0.6],
            ..Template::default()
        };
        let ball = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Steel, size: 0.04, ..Template::default() };
        // A metre wide by 0.75 either side of the middle east to west, half a metre north and south.
        for (x, y, on) in [(2.5, 2.0, true), (2.8, 2.3, true), (3.1, 1.7, true), (3.4, 2.0, false), (2.5, 2.6, false)] {
            let mut world = world_of(&[(0, ball), (1, pane)]);
            world.launch(Launch {
                what: Launched::Throw { object: 0, from: [x, y, 2.0], short_of: None },
                direction: [0.0, 0.0, -1.0],
                speed: 2.0,
                ..strike(0, 0.0, Material::Steel)
            });
            let mut shattered = false;
            for _ in 0..(1.5 * RATE) as usize {
                world.step();
                world.take(|h| shattered |= h.kind == HappeningKind::Shattered);
            }
            assert_eq!(shattered, on, "dropped at {x}, {y}");
        }
    }

    #[test]
    fn a_hard_ball_keeps_its_restitution_off_a_hard_wall_however_fast() {
        // Worked in steps, a contact once moved its bodies by their speed at the sample's end,
        // and a steel ball kept 0.56 of its speed off a steel wall at 6 m/s, though 0.91 at 1.8.
        let ball = Template { role: Role::Launched, shape: Shape::Ball, material: Material::Steel, size: 0.06, modes: 3, ..Template::default() };
        for speed in [2.0, 6.0, 20.0] {
            let mut world = world_of(&[(0, ball)]);
            world.set_room(Room { size: [4.0, 4.0, 3.0], surfaces: [Some(Material::Steel); 6] });
            world.set_gravity(0.0);
            world.launch(Launch {
                what: Launched::Throw { object: 0, from: [2.0, 2.0, 1.5], short_of: None },
                direction: [1.0, 0.0, 0.0],
                speed,
                ..strike(0, 0.0, Material::Steel)
            });
            // Off the east wall and back toward the west.
            for _ in 0..(2.5 / speed * RATE) as usize {
                world.step();
            }
            let after = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free).unwrap().speed[0];
            assert!(after < -0.78 * speed && after > -0.95 * speed, "at {speed}: {after}");
        }
    }

    #[test]
    fn a_world_takes_the_memory_it_says() {
        let size = World::memory(RATE, 24);
        assert!(size > 0);
    }
}
