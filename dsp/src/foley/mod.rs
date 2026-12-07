//! Sounds of things happening, each made as what happens says and none by a world working it
//! out: a thing struck, dropped, rolled, rubbed, ratcheted, crushed, poured, blown, or fired.
//!
//! The object-based kit (docs/object-based-kit.md) is a room of things that move, meet, and
//! break, and its sounds are whatever follows. That is true to life and hard to direct: the
//! sound wanted is not easily said as sizes, places, and throws. Here it is the other way
//! round (Rory, 7 December 2026: a kit more like a director). What happens is said, when, and
//! how; each kind of happening is a small model of its own, most of them a pattern of pushes
//! in time; and what the pushes sound like is the thing they happen in, a body
//! ([`body`]), which is the object-based kit's with its world taken away. Nothing collides,
//! moves, or breaks unless it is said to. So a sound is the same every time it is asked for,
//! costs what its own modes cost, and cannot run away.
//!
//! The parts, each its own file:
//!
//! * [`body`]: what rings, by its shape, size, and material; newtons in, pascals a metre off out.
//! * [`blow`]: one thing meeting another, by Hertz's law: how long, how hard.
//! * [`events`]: when blows fall: bouncing to rest, ticking at a pace, crackling at random.
//! * [`roll`]: one thing going along another, by the roughness between them.
//! * [`rub`]: one thing dragged along another that grips it: creaks, squeaks, and singing.
//! * [`motor`]: something turning: its poles, its weight off centre, and its rubbing.
//! * [`liquid`]: water, by its bubbles.
//! * [`blast`]: air driven outward at once: a muzzle, a charge, a bullet's shock.
//! * [`wind`]: air moving: hisses, roars, and whistles.
//! * [`combustion`]: an engine that burns: its cylinders firing into its pipe.
//! * [`housing`]: the case a machine's parts are in: its panels ringing and its walls in the way.
//! * [`outdoors`]: what comes back from a place with no walls: the echoes of what stands about.
//! * [`scene`]: parts, each with a row of points that say what it does and when, played from the
//!   start.
//!
//! The room is the object-based kit's own (calmsynth_dsp::air), a studio to begin with: every
//! part is a body of its, at a place said from the listener ([`towards`]).
//!
//! Everything is worked a sample at a time, every random draw is from a stream of its own in a
//! fixed order, and nothing allocates once made; so the same samples come whatever the host's
//! blocks (docs/principles.md, principles 7 and 8).

pub mod blast;
pub mod blow;
pub mod body;
pub mod combustion;
pub mod events;
pub mod housing;
pub mod liquid;
pub mod motor;
pub mod outdoors;
pub mod roll;
pub mod rub;
pub mod scene;
pub mod wind;

use blow::{Pulses, Striker};
use body::{Body, Build, Tuning};
use events::Hit;
use roll::{Going, Rolling};

/// A stream of random numbers, xorshift from a seed, spread by SplitMix64's step so that
/// neighbouring seeds are far apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        let mut z = seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Self((z ^ (z >> 31)) | 1)
    }

    /// The next draw, from 0 up to 1.
    #[inline]
    pub fn unit(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// The next draw, from -1 up to 1.
    #[inline]
    pub fn either(&mut self) -> f64 {
        2.0 * self.unit() - 1.0
    }
}

/// How a direction from the listener is said.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bearings {
    /// As a compass has it: 0 ahead, 90 to the right, 180 behind, 270 to the left.
    Compass,
    /// As the unit circle has it: 0 to the right, 90 ahead, 180 to the left, 270 behind.
    Circle,
}

/// Where in the room something `distance` metres from a listener at `listener` is, the
/// listener facing `facing` radians from north toward east: `azimuth` degrees round by
/// `bearings`, and `elevation` degrees up. At no distance it is where the listener is, whatever
/// the direction.
pub fn towards(
    listener: [f64; 3],
    facing: f64,
    bearings: Bearings,
    azimuth: f64,
    elevation: f64,
    distance: f64,
) -> [f64; 3] {
    let finite = |x: f64| if x.is_finite() { x } else { 0.0 };
    // From ahead toward the right, in radians.
    let round = match bearings {
        Bearings::Compass => finite(azimuth),
        Bearings::Circle => 90.0 - finite(azimuth),
    }
    .to_radians()
        + finite(facing);
    let up = finite(elevation).clamp(-90.0, 90.0).to_radians();
    let distance = finite(distance).max(0.0);
    let along = distance * up.cos();
    [listener[0] + along * round.sin(), listener[1] + along * round.cos(), listener[2] + distance * up.sin()]
}

/// The speed an even blow is measured at, in metres a second.
pub const REFERENCE_SPEED: f64 = 1.0;

/// How loud an even blow at [`REFERENCE_SPEED`] begins, of full scale: -24 dB as the root of
/// its mean square over its first five milliseconds, which leaves a ringing thing's peaks some
/// 12 dB under full scale and a bare click's a few.
pub const EVEN: f64 = 0.063;

/// A body and what strikes it: every hit given it becomes a blow, as long and as hard as the
/// striker, the body's material, and the hit's speed make it.
///
/// Blows are as loud as they are, a bead's far below a hammer's, or even: this striker's blow
/// on this body at [`REFERENCE_SPEED`] is made to begin at [`EVEN`], by what the body says of
/// it ([`Body::loudness`]), so that what a thing is and what strikes it say how it sounds and no
/// longer how loud it is, and a scene is balanced by its levels alone. How much louder a faster
/// blow then is, beside brighter, is by `follows`: 1 as a real blow's is, its impulse going as
/// its speed, and 0 not at all, speed then being how hard it sounds and the level how loud.
pub struct Struck {
    rate: f64,
    pub body: Body,
    pub pulses: Pulses,
    striker: Striker,
    tuning: Tuning,
    even: bool,
    /// How much louder a faster blow is, 0 to 1.
    pub follows: f64,
    /// How far along the body a hit's place moves it, as a share of its length.
    pub wander: f32,
    placed: f32,
    /// The reference blow's impulse, and what makes it even.
    reference: f64,
    evens: f64,
}

impl Struck {
    /// It allocates: not for the audio thread.
    pub fn new(rate: f64, build: &Build, tuning: &Tuning, striker: Striker) -> Self {
        Self::of(rate, body::Made::new(build), tuning, striker)
    }

    /// A body of what is made already, and what strikes it. It allocates nothing.
    pub fn of(rate: f64, made: std::sync::Arc<body::Made>, tuning: &Tuning, striker: Striker) -> Self {
        let mut struck = Self {
            rate,
            body: Body::of(rate, made, tuning),
            pulses: Pulses::new(rate),
            striker,
            tuning: *tuning,
            even: true,
            follows: 1.0,
            wander: 0.3,
            placed: tuning.place,
            reference: 1.0,
            evens: 1.0,
        };
        struck.measure();
        struck
    }

    /// Tunes the body as `tuning` says, strikes it with `striker`, and makes its blows even or
    /// not, from now.
    pub fn set(&mut self, tuning: &Tuning, striker: Striker, even: bool) {
        (self.tuning, self.striker, self.even) = (*tuning, striker, even);
        self.placed = tuning.place;
        self.body.tune(tuning);
        self.measure();
    }

    /// Finds what makes the reference blow even, the body tuned where it is usually struck.
    fn measure(&mut self) {
        let struck = self.body.build_of().material.properties();
        let blow = self.striker.blow(&struck, REFERENCE_SPEED);
        self.reference = blow.impulse;
        let begins = self.body.loudness(blow.contact) * blow.impulse;
        // Its level is the body's own, and not undone here.
        let level = 10f64.powf(f64::from(self.tuning.level) / 20.0);
        self.evens = if begins > 0.0 && begins.is_finite() { EVEN * level / begins } else { 0.0 };
    }

    /// Puts it as it was made and tuned: silent, no blow going on, and struck where its tuning
    /// says. It allocates nothing.
    pub fn reset(&mut self) {
        self.body.tune(&self.tuning);
        self.body.forget();
        self.pulses = Pulses::new(self.rate);
        self.placed = self.tuning.place;
    }

    /// Strikes the body as `hit` says, `level` times as hard.
    pub fn hit(&mut self, hit: &Hit, level: f64) {
        let struck = self.body.build_of().material.properties();
        let mut blow = self.striker.blow(&struck, hit.speed);
        if self.even {
            let follows = self.follows.clamp(0.0, 1.0);
            blow.impulse = self.reference * self.evens * libm::pow(blow.impulse / self.reference, follows);
        }
        blow.impulse *= level;
        let place = (self.tuning.place + self.wander * hit.place).clamp(0.0, 1.0);
        if place != self.placed && self.body.build_of().shape.has_places() {
            self.placed = place;
            self.body.tune(&Tuning { place, ..self.tuning });
        }
        self.pulses.strike(&blow, hit.late);
    }

    /// What makes `rolling`'s push on this body even: what its push is to be multiplied by so
    /// that going as `reference` says, at a metre a second where it says no speed, it is as loud
    /// as [`EVEN`]. Faster and slower are then as much louder and quieter as they are. Not for
    /// the audio thread.
    pub fn evens_rolling(&self, rolling: &Rolling, reference: &Going) -> f32 {
        let mut measured = *rolling;
        let speed = if reference.speed > 1e-3 { reference.speed } else { REFERENCE_SPEED };
        measured.set(&Going { speed, ..*reference });
        measured.forget();
        self.evens_push(|| measured.next())
    }

    /// What makes a push that goes on even: what `push`, newtons a sample, is to be multiplied
    /// by to be as loud as [`EVEN`] on this body. Found by taking half a second of it and
    /// hearing what the body would give ([`Body::would_give`]), as a thing that hops or buzzes
    /// is not to be summed up otherwise: not for the audio thread.
    pub fn evens_push(&self, mut push: impl FnMut() -> f32) -> f32 {
        let force: Vec<f32> = (0..(0.5 * self.rate) as usize).map(|_| push()).collect();
        let gives = self.body.would_give(&force);
        if gives > 0.0 && gives.is_finite() { (EVEN / gives) as f32 } else { 0.0 }
    }

    /// What it gives this sample, pushed besides by `force` newtons.
    #[inline]
    pub fn hear(&mut self, force: f32) -> f32 {
        let push = self.pulses.next() + force;
        self.body.hear(push)
    }

    /// As [`Struck::hear`], with all that pushed the body this sample, in newtons, beside what
    /// it gave: for a housing, whose panels are pushed as hard.
    #[inline]
    pub fn hear_with(&mut self, force: f32) -> (f32, f32) {
        let push = self.pulses.next() + force;
        (self.body.hear(push), push)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ninety_degrees_is_to_the_right_by_the_compass_and_ahead_by_the_circle() {
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        let listener = [2.0, 1.0, 1.2];
        // Facing north: east is to the right.
        assert!(near(towards(listener, 0.0, Bearings::Compass, 90.0, 0.0, 5.0), [7.0, 1.0, 1.2]));
        assert!(near(towards(listener, 0.0, Bearings::Circle, 90.0, 0.0, 5.0), [2.0, 6.0, 1.2]));
        assert!(near(towards(listener, 0.0, Bearings::Circle, 0.0, 0.0, 5.0), [7.0, 1.0, 1.2]));
        // At no distance, where the listener is, whatever the direction.
        assert!(near(towards(listener, 0.0, Bearings::Compass, 90.0, 30.0, 0.0), listener));
        // Straight up, and facing east, where ahead is east.
        assert!(near(towards(listener, 0.0, Bearings::Compass, 123.0, 90.0, 2.0), [2.0, 1.0, 3.2]));
        assert!(near(
            towards(listener, std::f64::consts::FRAC_PI_2, Bearings::Compass, 0.0, 0.0, 1.0),
            [3.0, 1.0, 1.2]
        ));
    }
}
