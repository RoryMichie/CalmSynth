//! When blows fall: the patterns in time that say what is happening, more than any one blow's
//! sound does. A thing dropped is heard by its bounces coming closer together; a ratchet by its
//! clicks at a pace; something crushed or burning by clicks at random, a few large among many
//! small. Each of these gives, sample by sample, the hits that fall in that sample, and whoever
//! holds the body turns each into a blow ([`Struck`](super::Struck)).
//!
//! # Bouncing
//!
//! A thing let fall lands at v, leaves at e v, and is in the air for 2 e v / g until it lands
//! again; e is what the pair give back, less as it slows (calmsynth_dsp::foley::blow), so the
//! bounces come closer and softer, each blow longer and duller than the last, and end. Nothing
//! more is needed for a ball. What is not round tumbles: it lands on one end and then the
//! other, gives some of each bounce to its turning and gets some back, and is struck somewhere
//! else along itself each time. Its tumble, 0 to 1, is how much: each landing may be followed
//! by its other end's, the time its length takes to come down after; what it leaves with is
//! less by up to that share, by chance; and where it is struck moves by up to that share of its
//! length. A casing, a coin, a pencil, a dropped spoon are told from a ball by this alone.
//!
//! # Ticking
//!
//! Hits at a pace, in hertz: a ratchet's pawl falling off each tooth, a gear's teeth, a clock.
//! The pace may be moved at any time and the ticks follow smoothly, each falling where in its
//! sample it should. No machine is quite even: each tick's time and strength wander by chance,
//! by its unevenness; a wheel a little off its centre presses harder on one side, so the ticks
//! swell and fade once a turn, by its eccentricity over its count of teeth; and a clock's tick
//! and tock, or a two-pawl ratchet's, differ every other one.
//!
//! # Crackling
//!
//! Hits at random, so many a second on average (Poisson's), their energies by a power law
//! between the least and the most, many small and few large, as the snaps of anything crumpled,
//! crushed, torn, or burning are measured to fall: the exponent near 1 for paper and foil,
//! higher for what gives way in small pieces alone.

use super::Chance;

/// The acceleration of what falls, in metres a second squared.
pub const GRAVITY: f64 = 9.81;

/// A hit: how fast the two meet, in metres a second; how far into the sample it falls, from 0
/// up to 1; where along the body, as an offset from where it is usually struck, -1 to 1; and
/// which of two alike things it is, as a clock's tick and its tock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub speed: f64,
    pub late: f64,
    pub place: f32,
    pub other: bool,
}

/// A thing bouncing to rest.
#[derive(Clone, Copy, Debug)]
pub struct Bounce {
    rate: f64,
    pub(super) chance: Chance,
    /// The speed it next lands at, and the samples until it does.
    speed: f64,
    wait: f64,
    live: bool,
    /// Its other end's landing, where one is to come: its speed and the samples until it.
    second: Option<(f64, f64)>,
    /// What the pair give back at their best, how much it tumbles, how long it is, in metres,
    /// and how fast things fall.
    pub restitution: f64,
    pub tumble: f64,
    pub length: f64,
    pub gravity: f64,
}

/// The slowest landing heard, in metres a second: below it the thing lies still.
const STILL: f64 = 0.04;

impl Bounce {
    pub fn new(rate: f64, seed: u64) -> Self {
        Self {
            rate,
            chance: Chance::new(seed),
            speed: 0.0,
            wait: 0.0,
            live: false,
            second: None,
            restitution: 0.6,
            tumble: 0.0,
            length: 0.05,
            gravity: GRAVITY,
        }
    }

    /// Lets it fall from `height` metres, to land when it has fallen so far.
    pub fn drop(&mut self, height: f64) {
        let height = if height.is_finite() { height.clamp(0.0, 1000.0) } else { 0.0 };
        let gravity = self.gravity.max(0.01);
        self.speed = (2.0 * gravity * height).sqrt();
        self.wait = (2.0 * height / gravity).sqrt() * self.rate;
        self.live = self.speed > STILL;
        self.second = None;
    }

    /// Lands it now at `speed` metres a second, to bounce on from there.
    pub fn land(&mut self, speed: f64) {
        self.speed = if speed.is_finite() { speed.abs().min(1000.0) } else { 0.0 };
        self.wait = 0.0;
        self.live = self.speed > STILL;
        self.second = None;
    }

    pub fn live(&self) -> bool {
        self.live || self.second.is_some()
    }

    /// What lands this sample, if anything does.
    pub fn next(&mut self) -> Option<Hit> {
        if let Some((speed, wait)) = self.second {
            if wait < 1.0 {
                self.second = None;
                let place = self.chance.either() as f32;
                return Some(Hit { speed, late: wait.clamp(0.0, 0.999), place, other: true });
            }
            self.second = Some((speed, wait - 1.0));
        }
        if !self.live {
            return None;
        }
        if self.wait >= 1.0 {
            self.wait -= 1.0;
            return None;
        }
        let late = self.wait.clamp(0.0, 0.999);
        let landed = self.speed;
        let tumble = self.tumble.clamp(0.0, 1.0);
        let hit = Hit { speed: landed, late, place: (tumble * self.chance.either()) as f32, other: false };
        // Its other end, where it tumbles: as long after as its length takes to come down.
        if tumble > 0.0 && self.chance.unit() < tumble {
            let after = self.length.max(1e-3) / landed.max(0.5) * (0.3 + 0.7 * self.chance.unit());
            self.second = Some((landed * (0.4 + 0.5 * self.chance.unit()), late + after * self.rate));
        }
        let lively = landed * landed / (landed * landed + 0.09);
        let kept = self.restitution.clamp(0.0, 0.99) * lively * (1.0 - tumble * self.chance.unit());
        self.speed = landed * kept;
        self.wait = late + 2.0 * self.speed / self.gravity.max(0.01) * self.rate - 1.0;
        self.live = self.speed > STILL;
        Some(hit)
    }
}

/// Hits at a pace.
#[derive(Clone, Copy, Debug)]
pub struct Ticks {
    rate: f64,
    pub(super) chance: Chance,
    /// How far through the wait for the next tick, from 0 to 1, and how many have fallen.
    phase: f64,
    count: u64,
    /// When this tick falls within its turn, by chance: a share of a tick.
    lag: f64,
    /// Ticks a second.
    pub pace: f64,
    /// How fast each meets, in metres a second.
    pub speed: f64,
    /// How far each tick's time and strength wander, 0 to 1.
    pub uneven: f64,
    /// How many ticks a turn of the wheel is, and how much harder its heavy side presses, 0 to
    /// 1.
    pub teeth: u32,
    pub eccentric: f64,
    /// How much weaker every other tick is, 0 to 1.
    pub alternate: f64,
}

impl Ticks {
    pub fn new(rate: f64, seed: u64) -> Self {
        Self {
            rate,
            chance: Chance::new(seed),
            phase: 1.0,
            count: 0,
            lag: 0.0,
            pace: 0.0,
            speed: 1.0,
            uneven: 0.1,
            teeth: 12,
            eccentric: 0.0,
            alternate: 0.0,
        }
    }

    /// Begins again, its first tick at once.
    pub fn restart(&mut self) {
        (self.phase, self.count, self.lag) = (1.0, 0, 0.0);
    }

    /// The tick that falls this sample, if one does.
    pub fn next(&mut self) -> Option<Hit> {
        let pace = if self.pace.is_finite() { self.pace.clamp(0.0, 0.45 * self.rate) } else { 0.0 };
        if pace <= 0.0 {
            return None;
        }
        let step = pace / self.rate;
        let due = 1.0 + self.lag;
        let before = self.phase;
        self.phase += step;
        if self.phase < due {
            return None;
        }
        let late = ((due - before) / step).clamp(0.0, 0.999);
        self.phase -= 1.0;
        let uneven = self.uneven.clamp(0.0, 1.0);
        // The next one's lag, never so far that it would fall before this one.
        self.lag = 0.25 * uneven * self.chance.either();
        let turn =
            std::f64::consts::TAU * (self.count % u64::from(self.teeth.max(1))) as f64 / f64::from(self.teeth.max(1));
        let other = self.count % 2 == 1;
        self.count += 1;
        let mut speed = self.speed * (1.0 + 0.5 * uneven * self.chance.either());
        speed *= 1.0 + self.eccentric.clamp(0.0, 1.0) * 0.8 * libm::sin(turn);
        if other {
            speed *= 1.0 - self.alternate.clamp(0.0, 1.0);
        }
        Some(Hit { speed: speed.max(0.0), late, place: (0.2 * uneven * self.chance.either()) as f32, other })
    }
}

/// Hits at random.
#[derive(Clone, Copy, Debug)]
pub struct Crackle {
    rate: f64,
    pub(super) chance: Chance,
    /// How many a second, on average.
    pub density: f64,
    /// The slowest and fastest they meet, in metres a second.
    pub least: f64,
    pub most: f64,
    /// The power law's exponent: energies fall as E^-exponent.
    pub exponent: f64,
}

impl Crackle {
    pub fn new(rate: f64, seed: u64) -> Self {
        Self { rate, chance: Chance::new(seed), density: 0.0, least: 0.05, most: 2.0, exponent: 1.0 }
    }

    /// The hit that falls this sample, if one does. No more than one falls in a sample: past
    /// some thousands a second they run together, and a hiss says it better.
    pub fn next(&mut self) -> Option<Hit> {
        let density = if self.density.is_finite() { self.density.max(0.0) } else { 0.0 };
        // A draw every sample, whether or not anything falls, so that what falls later is the
        // same whatever the density was before.
        let draw = self.chance.unit();
        if draw >= density / self.rate {
            return None;
        }
        let (least, most) = (self.least.max(1e-3), self.most.max(self.least.max(1e-3)));
        let (low, high) = (least * least, most * most);
        let u = self.chance.unit();
        let exponent = if self.exponent.is_finite() { self.exponent.clamp(0.0, 4.0) } else { 1.0 };
        let energy = if (exponent - 1.0).abs() < 1e-6 {
            low * libm::pow(high / low, u)
        } else {
            let q = 1.0 - exponent;
            libm::pow(libm::pow(low, q) + u * (libm::pow(high, q) - libm::pow(low, q)), 1.0 / q)
        };
        Some(Hit { speed: energy.sqrt(), late: self.chance.unit(), place: self.chance.either() as f32, other: false })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// Every hit of `seconds`, with the time it fell at.
    fn all(mut next: impl FnMut() -> Option<Hit>, seconds: f64) -> Vec<(f64, Hit)> {
        (0..(seconds * RATE) as usize).filter_map(|n| next().map(|hit| ((n as f64 + hit.late) / RATE, hit))).collect()
    }

    #[test]
    fn a_ball_s_bounces_come_closer_and_softer_and_end() {
        let mut bounce = Bounce::new(RATE, 1);
        bounce.restitution = 0.8;
        bounce.drop(1.0);
        let hits = all(|| bounce.next(), 10.0);
        assert!(hits.len() > 8 && !bounce.live(), "{} bounces", hits.len());
        // The first lands when a metre's fall is done, at the speed that gives.
        assert!((hits[0].0 - (2.0f64 / GRAVITY).sqrt()).abs() < 1e-4, "{}", hits[0].0);
        assert!((hits[0].1.speed - (2.0 * GRAVITY).sqrt()).abs() < 1e-9);
        for pair in hits.windows(3) {
            assert!(pair[1].1.speed < pair[0].1.speed);
            assert!(pair[2].0 - pair[1].0 < pair[1].0 - pair[0].0);
        }
        // Each flight is as long as the speed it left at keeps it up.
        let flight = hits[2].0 - hits[1].0;
        assert!((flight - 2.0 * hits[2].1.speed / GRAVITY).abs() < 1e-4, "{flight}");
    }

    #[test]
    fn what_tumbles_lands_on_both_ends_and_no_two_drops_are_alike() {
        let drop = |seed: u64, tumble: f64| {
            let mut bounce = Bounce::new(RATE, seed);
            (bounce.tumble, bounce.length) = (tumble, 0.02);
            bounce.drop(1.0);
            all(|| bounce.next(), 6.0)
        };
        assert!(drop(1, 0.0).iter().all(|(_, hit)| !hit.other && hit.place == 0.0));
        let tumbled = drop(1, 0.8);
        assert!(tumbled.iter().any(|(_, hit)| hit.other) && tumbled.iter().any(|(_, hit)| hit.place != 0.0));
        assert_ne!(tumbled.len(), 0);
        assert_ne!(
            drop(1, 0.8).iter().map(|h| h.0).collect::<Vec<_>>(),
            drop(2, 0.8).iter().map(|h| h.0).collect::<Vec<_>>()
        );
        assert_eq!(drop(3, 0.8), drop(3, 0.8));
    }

    #[test]
    fn ticks_fall_at_their_pace_to_within_a_sample_s_part() {
        let mut ticks = Ticks::new(RATE, 1);
        (ticks.pace, ticks.uneven) = (37.3, 0.0);
        let hits = all(|| ticks.next(), 2.0);
        assert!((hits.len() as f64 - 2.0 * 37.3).abs() <= 1.0, "{}", hits.len());
        for pair in hits.windows(2) {
            assert!((pair[1].0 - pair[0].0 - 1.0 / 37.3).abs() < 1e-7, "{}", pair[1].0 - pair[0].0);
        }
    }

    #[test]
    fn uneven_ticks_wander_and_a_wheel_off_centre_swells_once_a_turn() {
        let mut ticks = Ticks::new(RATE, 1);
        (ticks.pace, ticks.uneven) = (50.0, 1.0);
        let hits = all(|| ticks.next(), 2.0);
        assert!((hits.len() as f64 - 100.0).abs() <= 2.0);
        let gaps: Vec<f64> = hits.windows(2).map(|pair| pair[1].0 - pair[0].0).collect();
        assert!(gaps.iter().all(|gap| *gap > 0.005) && gaps.iter().any(|gap| (gap - 0.02).abs() > 0.002));
        let mut wheel = Ticks::new(RATE, 1);
        (wheel.pace, wheel.uneven, wheel.teeth, wheel.eccentric) = (48.0, 0.0, 12, 1.0);
        let hits = all(|| wheel.next(), 1.0);
        // A quarter of a turn on, the heavy side; three quarters, the light.
        assert!(hits[3].1.speed > 1.7 && hits[9].1.speed < 0.3 && (hits[15].1.speed - hits[3].1.speed).abs() < 1e-9);
    }

    #[test]
    fn crackles_are_as_many_as_asked_and_mostly_small() {
        let mut crackle = Crackle::new(RATE, 7);
        (crackle.density, crackle.least, crackle.most) = (200.0, 0.05, 5.0);
        let hits = all(|| crackle.next(), 20.0);
        assert!((hits.len() as f64 / 4000.0 - 1.0).abs() < 0.1, "{}", hits.len());
        assert!(hits.iter().all(|(_, hit)| (0.05..=5.0).contains(&hit.speed)));
        // By a power law of 1, as many between 0.05 and 0.5 as between 0.5 and 5.
        let small = hits.iter().filter(|(_, hit)| hit.speed < 0.5).count() as f64;
        assert!((small / hits.len() as f64 - 0.5).abs() < 0.05, "{}", small / hits.len() as f64);
    }
}
