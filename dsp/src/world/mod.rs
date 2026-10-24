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

/// The speed of a blow, in metres a second, at which it keeps half its restitution: slower, a
/// blow gives back less and less, v^2 / (v^2 + LIVELY^2) of it, as real surfaces, rough and a
/// little sticky, do. At every speed alike, a bead in an egg bounced on the egg's floor smaller
/// and smaller for a second, a zip (Rory: real beads stop after one click and maybe one tiny bounce).
const LIVELY: f64 = 0.3;

/// A blow's length that holds nothing a mode could ring at, for `Body::struck_by_blow` where no
/// softened push rings the modes beside it: a thousand seconds.
const UNRUNG: f64 = 1e3;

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

/// A sphere's drag coefficient in air, as handbooks give it for the speeds things are thrown at.
const DRAG: f64 = 0.47;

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

/// How slowly a round body rolling as it goes may roll and not be put to sleep, in metres a
/// second: by STILL alone, a ball rolled across the floor at half a metre a second stopped dead
/// in a sixth of one.
const STILL_ROLLING: f64 = 0.05;

/// How a body's lately heard loudness falls each sample, a time of 2000 samples; and below
/// what, in pascals at a metre, some 150 dB under full scale, it is quiet.
const HEARD_FALLING: f32 = 0.9995;
const HEARD_QUIET: f32 = 1e-7;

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
    /// For a tube, the share of its mass in its solid end, from 0 to 0.9: a casing's base, a
    /// shotgun shell's brass head. It is heavier for it, its wall ringing as before, and a blow
    /// meets the end as often, which does not give: so it bounces, where a thin open tube dents
    /// and rings and hardly leaves the floor.
    pub end: f32,
    /// How round it is, 1 a sphere that rolls to 0 a grain that will not: it is slowed rolling
    /// by its friction times 1 - roundness, beside a sphere's own rolling resistance, so that a
    /// grain tumbles and slides to a stop where a marble rolls on for seconds.
    pub roundness: f32,
    /// Shattered whole, whether it goes on holding what is inside it, a shell no one can hear
    /// with its beads still rattling in it (Rory: it was so much fun), or lets it fall.
    pub holds_on: bool,
    /// For a loose object, where it goes once struck away.
    pub returns: Returns,
    /// Whether it is heard, and what it meets.
    pub presence: Presence,
    /// For an object inside another, which object it is inside, and how many of it there are.
    pub within: usize,
    pub count: f32,
    /// For an object inside another, how many grains of it there are besides, worked as a cloud
    /// (grains.rs): rice, seeds, sand, shot.
    pub grains: f32,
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
    /// One at its place, free: it hangs there, as on a shelf no one can see, until something
    /// strikes it, then flies, bounces, and rolls, and goes home as its returns setting says.
    Loose,
}

/// Whether an object is heard, and what it meets (Rory: an invisible object, useful in general,
/// and not only a shaker shattered holding on).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presence {
    /// Heard, and meets everything.
    #[default]
    Heard,
    /// Meets everything and gives out nothing: a wall, a shelf, or a striker no one hears. Its
    /// hits are still told.
    Silent,
    /// Gives out nothing and meets only what is inside it: a cupped hand holding beads, a box
    /// keeping a rattle by the microphones.
    Invisible,
}

/// Where a loose object goes once struck away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Returns {
    /// It stays where it ends up, but for leaving the room, which sends it home.
    Stays,
    /// Home once it comes to rest.
    #[default]
    AtRest,
    /// Home at the next note any launcher plays.
    NextNote,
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
            grains: 0.0,
            solidity: 1.0,
            end: 0.0,
            roundness: 1.0,
            holds_on: false,
            returns: Returns::AtRest,
            presence: Presence::Heard,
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
    /// Takes hold of what it strikes, and moves it as its grip says while the key is held: an
    /// egg shaker shaken. No striker is made; its material is the hand's, where what it holds
    /// knocks against it.
    Holds,
    /// Strikes again and again while the key is held, at the launch's rate, each stroke lifted:
    /// a tremolo, a roll.
    Rolls,
    /// Presses a stick on it and draws it along, round a rim or in place, at the launch's
    /// speed, while the key is held: its friction, sticking and slipping, sets it singing, as a
    /// singing bowl's stick does. No striker is made; its material is the stick's.
    Rubs,
    /// Rests on it while the key is held, making no sound, and its ringing dies twenty times
    /// as fast: a hand on a cymbal, a palm on a bar.
    Damps,
}

/// How a holding hand moves what it holds (section 4.4 of docs/object-based-kit.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    /// A stroke out as the key goes down, and back as it comes up, at the launch's speed.
    #[default]
    ThereAndBack,
    /// Back and forth for as long as the key is held, the stroke the velocity's share of its
    /// whole; let go, it finishes the way it was going and comes home.
    OnAndOn,
}

/// What a holding hand does, along the launch's direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub motion: Motion,
    /// The whole stroke, in metres.
    pub stroke: f64,
    /// For on and on, strokes a second, each way one; for a hand that rolls, strokes a second.
    pub rate: f64,
    /// How far what it holds may move in the hand along the stroke, half each way, before it
    /// knocks against it, in metres.
    pub play: f64,
    /// The note's velocity, 0 to 1.
    pub velocity: f64,
    /// For a hand that rubs, how hard it presses, in newtons.
    pub pressure: f64,
}

impl Default for Grip {
    fn default() -> Self {
        Self { motion: Motion::ThereAndBack, stroke: 0.03, rate: 8.0, play: 0.0, velocity: 1.0, pressure: 3.0 }
    }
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
    /// For a strike by a holding hand, how it moves what it holds.
    pub grip: Grip,
    /// For a strike, whether its striker, a ball or a stick, gives out nothing: only what it
    /// strikes is heard.
    pub striker_silent: bool,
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
    /// For each pair of coupled modes, whether its energy is going from the first to the second.
    trading: [bool; MOST_MODES],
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
    /// A loose object's body: free, its home its object's place, its damage its object's.
    loose: bool,
    /// The grains it holds, as a cloud (grains.rs).
    grains: Grains,
    /// Whether a hand rests on it, damping it.
    hushed: bool,
    /// How loud it has lately been heard, in pascals at a metre: its loudest, falling with a
    /// time of some 40 ms. Pressed still by its own weight, a rubber ball's modes are bent and
    /// give out nothing, but measured by how far they are moved, it was never quiet, and was
    /// never taken away or sent home.
    recent: f32,
    /// Held by a hand that moves it (`World::grips`): a placed body goes where the hand is, and
    /// not where its object's place says.
    gripped: bool,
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
    const OPEN: Self = Self {
        out: 0.0,
        flow: 0.0,
        gap: f64::INFINITY,
        joined: 0.0,
        begun: false,
        lifted: 0.0,
        squeezed: 0.0,
        squeezing: 0.0,
        lifting_for: 0.0,
        starting: 0,
        smooth: [0.0; 2],
        #[cfg(test)]
        heard: 0.0,
    };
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
    /// The share of the speed it met at that it gives back, as slowly as it met (LIVELY).
    restitution: f64,
    /// The radius it is met at, R* in Hertz's law, which its patch grows with as it presses.
    radius: f64,
    /// Hertz's K for the two as they truly are, unsoftened.
    hertz: f64,
    /// The softer's hardening, h and its depth (Properties::hardening).
    hardening: (f64, f64),
    /// The surfaces' roughness as what rolls or slides on them follows it (contacts.rs,
    /// `rough`): the profile's two stages; and how far the bodies are from where they would
    /// rest on it, and how fast that goes, through the contact's spring.
    rough: [f64; 2],
    riding: [f64; 2],
    /// Whether it is worked in SUBSTEPS this sample.
    fine: bool,
    /// Thornton's limiting pressure, the lesser of the two's, infinite where neither yields; and
    /// the deepest it has truly pressed in and its push there, for giving back what it took.
    yields: f64,
    deepest: f64,
    deepest_push: f64,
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
        restitution: 0.0,
        radius: 0.01,
        hertz: 1.0,
        hardening: (0.0, 1.0),
        rough: [0.0; 2],
        riding: [0.0; 2],
        fine: false,
        yields: f64::INFINITY,
        deepest: 0.0,
        deepest_push: 0.0,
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
    /// The hands holding what they struck (grip.rs), and those rolling on it (rolls.rs).
    grips: [Gripping; MOST_GRIPS],
    rolls: [Rolling; MOST_ROLLS],
    /// The hands rubbing what they struck (rub.rs), and those resting on it to damp it: which
    /// body, held by which voice and note.
    rubs: [Rubbing; MOST_RUBS],
    damps: [Option<(usize, u64, (usize, u64))>; MOST_RUBS],
}

/// What the world is made with.
pub struct Making {
    pub rate: f64,
    /// How many bodies may be at once, the surfaces and placed objects among them.
    pub most_bodies: usize,
    /// Each object's modes, made off the audio thread and shared, and its level formula.
    pub objects: [(Arc<Shaped>, Option<Arc<[f32]>>); OBJECTS],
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
/// m L^2 / 12 across it, a plate's of its two sides, and a box's of a cube; a tube's across it,
/// m (a^2 / 2 + L^2 / 12), what tumbles it end over end.
fn turn_inertia(shape: Shape, mass: f64, size: f64) -> f64 {
    let (m, l) = (mass.max(1e-9), size.max(1e-4));
    let share = match shape {
        Shape::Ball => 0.4 * 0.25,
        Shape::Shell => 2.0 / 3.0 * 0.25,
        Shape::Tube => 0.125 + crate::shape::TUBE_LENGTH.powi(2) / 12.0,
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

mod body;
mod grains;
mod grip;
mod loose;
mod rolls;
mod rub;
mod breaking;
mod contacts;
mod inside;
mod making;
mod queries;
mod setup;
mod step;
mod tuning;

pub use grains::MOST_GRAINS;
use grains::Grains;
pub use grip::MOST_GRIPS;
pub use rolls::MOST_ROLLS;
pub use rub::MOST_RUBS;
use rub::Rubbing;
use rolls::Rolling;
use grip::Gripping;

#[cfg(test)]
mod tests;
