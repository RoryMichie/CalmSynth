//! Outside: what comes back from a place with no walls. A room answers a sound with a tail
//! that thickens at once and dies evenly; open ground answers with nothing but the ground; and
//! a wood, a canyon, a street of houses answer with echoes, each thing that stands there
//! sending a little of the sound back, late by twice its distance (Rory, 7 December 2026:
//! being in a huge forest surrounded by trees in the distance).
//!
//! Trees standing so many to the hectare between `near` and `far` are, to a sound made by the
//! listener, rings of scatterers: a ring at a distance d holds 2 pi d times its width of them,
//! each sends back an amplitude that has spread on the way out and again on the way back, as 1
//! / d^2, and its echo arrives 2 d / c late. So the first echoes are the nearest trees', few
//! and apart; they come thicker as the rings grow; and their power falls as d * d^-4, the
//! inverse cube of the time:
//!
//! ```text
//! power(t) ~ t^-3
//! ```
//!
//! not a room's e^(-t). It falls fast at first and then hangs: a long thin tail under a dry
//! sound, which is how a shot or a shout in a wood is known for one. The air and the leaves
//! take the highs on the way, more the further, so the late echoes are dull.
//!
//! Here that is one delay line, read at so many places ([`MOST`]), each an echo of its own
//! direction, heard between left and right by it. Where there are more trees than echoes, each
//! echo stands for its share of them, louder by the root of how many, as echoes that are not
//! in step add. The echoes are in four rings by distance, each ring through a one-pole of its
//! own for what the air and the leaves have taken by then, which costs four filters and not a
//! filter an echo.
//!
//! The scatterers are taken as round the listener, and a sound made a little way off is heard
//! back as one made there: for a wood in the distance the difference is small. What stands
//! nearer than a few metres belongs to the room's reflections, not here.

use super::Chance;
use super::body::SOUND;

/// The most echoes.
pub const MOST: usize = 96;

/// The furthest anything is heard back from, in metres.
pub const FURTHEST: f64 = 170.0;

const RINGS: usize = 4;

/// What stands about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Standing {
    /// How far the nearest and the furthest of them are, in metres.
    pub near: f64,
    pub far: f64,
    /// How many to the hectare: a park 50, a wood 500, a thicket 2000.
    pub density: f64,
    /// How much each sends back, as the width in metres of what it turns back: a trunk 0.3, a
    /// house 5.
    pub width: f64,
    /// How much the way there and back takes of the highs: 1 the air's own, more for leaves.
    pub dulls: f64,
    /// How loud what comes back is, a plain multiplier.
    pub level: f64,
}

impl Default for Standing {
    fn default() -> Self {
        Self { near: 15.0, far: 120.0, density: 400.0, width: 0.3, dulls: 3.0, level: 1.0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Echo {
    delay: u32,
    left: f32,
    right: f32,
    ring: u8,
}

/// The echoes of what stands about.
pub struct Outdoors {
    rate: f64,
    line: Box<[f32]>,
    now: usize,
    echoes: [Echo; MOST],
    count: usize,
    /// Each ring's one-pole, and what it holds, left and right.
    poles: [f32; RINGS],
    held: [[f32; 2]; RINGS],
    /// How many samples since anything was given.
    quiet: usize,
}

impl Outdoors {
    /// The bytes [`Outdoors::new`] allocates.
    pub fn memory(rate: f64) -> usize {
        ((2.0 * FURTHEST / SOUND * rate).ceil() as usize + 2) * size_of::<f32>()
    }

    /// It allocates: not for the audio thread.
    pub fn new(rate: f64) -> Self {
        let length = (2.0 * FURTHEST / SOUND * rate).ceil() as usize + 2;
        let mut outdoors = Self {
            rate,
            line: vec![0.0; length].into_boxed_slice(),
            now: 0,
            echoes: [Echo::default(); MOST],
            count: 0,
            poles: [0.0; RINGS],
            held: [[0.0; 2]; RINGS],
            quiet: usize::MAX / 2,
        };
        outdoors.set(&Standing::default(), 0.0, 1);
        outdoors
    }

    /// What stands about, where by `seed`, heard by a listener facing `facing` radians from
    /// north toward east. The echoes are all found again: a change is heard as one.
    pub fn set(&mut self, standing: &Standing, facing: f64, seed: u64) {
        let finite = |x: f64, low: f64, high: f64, otherwise: f64| {
            if x.is_finite() { x.clamp(low, high) } else { otherwise }
        };
        let near = finite(standing.near, 2.0, FURTHEST - 1.0, 15.0);
        let far = finite(standing.far, near + 1.0, FURTHEST, FURTHEST);
        let density = finite(standing.density, 0.0, 100_000.0, 400.0);
        let width = finite(standing.width, 0.0, 100.0, 0.3);
        let dulls = finite(standing.dulls, 0.0, 100.0, 3.0);
        let level = finite(standing.level, 0.0, 100.0, 1.0);
        let area = std::f64::consts::PI * (far * far - near * near);
        let standing_there = density / 10_000.0 * area;
        let count = (standing_there.round() as usize).min(MOST);
        self.count = count;
        if count == 0 {
            return;
        }
        // Each echo stands for so many.
        let stands_for = (standing_there / count as f64).max(1.0).sqrt();
        let mut chance = Chance::new(seed);
        for (k, echo) in self.echoes.iter_mut().enumerate().take(count) {
            // Evenly over the ground: as many again between sqrt(2) times as far. One to each
            // equal share of the ground, somewhere within it, so that none are bunched by chance.
            let share = (k as f64 + chance.unit()) / count as f64;
            let distance = (near * near + share * (far * far - near * near)).sqrt();
            let bearing = std::f64::consts::TAU * chance.unit() - facing;
            // What a thing `width` across sends back of what reaches it, a metre from it, is
            // about half its width; and it spreads on the way there and on the way back.
            let sends = 0.5 * width / (distance * distance) * stands_for * level;
            let sign = if chance.unit() < 0.5 { -1.0 } else { 1.0 };
            let right = 0.5 * (1.0 + bearing.sin());
            *echo = Echo {
                delay: ((2.0 * distance / SOUND * self.rate) as u32).min(self.line.len() as u32 - 1),
                left: (sign * sends * (1.0 - right).sqrt()) as f32,
                right: (sign * sends * right.sqrt()) as f32,
                ring: ((share * RINGS as f64) as usize).min(RINGS - 1) as u8,
            };
        }
        // Each ring's way there and back, and what it takes: the air's loss goes as the square
        // of the frequency, some 1.8e-9 dB a metre a hertz squared, and is 3 dB where that times
        // the way is 3.
        for ring in 0..RINGS {
            let share = (ring as f64 + 0.5) / RINGS as f64;
            let way = 2.0 * (near * near + share * (far * far - near * near)).sqrt();
            let corner = if dulls > 0.0 { (3.0 / (1.8e-9 * dulls * way)).sqrt() } else { 0.45 * self.rate };
            self.poles[ring] = (-std::f64::consts::TAU * corner.min(0.45 * self.rate) / self.rate).exp() as f32;
        }
    }

    /// Forgets what it has been given.
    pub fn forget(&mut self) {
        self.line.fill(0.0);
        self.held = [[0.0; 2]; RINGS];
        self.quiet = usize::MAX / 2;
    }

    /// Given `sound` this sample, what comes back, left and right.
    #[inline]
    pub fn hear(&mut self, sound: f32) -> [f32; 2] {
        let length = self.line.len();
        let sound = if sound.is_finite() { sound } else { 0.0 };
        self.line[self.now] = sound;
        self.quiet = if sound == 0.0 { self.quiet.saturating_add(1) } else { 0 };
        let mut out = [0.0f32; 2];
        if self.quiet <= length + self.rate as usize && self.count > 0 {
            let mut rings = [[0.0f32; 2]; RINGS];
            for echo in &self.echoes[..self.count] {
                let x = self.line[(self.now + length - echo.delay as usize) % length];
                rings[echo.ring as usize][0] += echo.left * x;
                rings[echo.ring as usize][1] += echo.right * x;
            }
            for ring in 0..RINGS {
                for side in 0..2 {
                    let held = self.poles[ring] * self.held[ring][side] + (1.0 - self.poles[ring]) * rings[ring][side];
                    self.held[ring][side] = if held.abs() < 1e-20 { 0.0 } else { held };
                    out[side] += held;
                }
            }
        }
        self.now = (self.now + 1) % length;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// What comes back from a click, as its power in each tenth of a second.
    fn answered(standing: &Standing, seed: u64) -> Vec<f64> {
        let mut outdoors = Outdoors::new(RATE);
        outdoors.set(standing, 0.0, seed);
        let out: Vec<[f32; 2]> = (0..48_000).map(|n| outdoors.hear(if n == 0 { 1.0 } else { 0.0 })).collect();
        (0..10)
            .map(|k| {
                out[k * 4800..(k + 1) * 4800].iter().map(|x| f64::from(x[0]).powi(2) + f64::from(x[1]).powi(2)).sum()
            })
            .collect()
    }

    #[test]
    fn nothing_comes_back_before_the_nearest_tree_s_echo_or_after_the_furthest_s() {
        let wood = Standing { near: 40.0, far: 100.0, dulls: 0.0, ..Standing::default() };
        let power = answered(&wood, 1);
        // 80 m there and back is 233 ms; 200 m, 583 ms.
        assert_eq!(power[0] + power[1], 0.0);
        assert!(power[2] > 0.0 && power[5] > 0.0);
        assert_eq!(power[6] + power[7] + power[8] + power[9], 0.0);
    }

    #[test]
    fn what_comes_back_falls_as_the_cube_of_the_time_and_not_as_a_room_does() {
        let wood = Standing { near: 10.0, far: 160.0, density: 2000.0, dulls: 0.0, ..Standing::default() };
        // Over many woods, so that no one tree's place says it.
        let mut power = vec![0.0; 10];
        for seed in 0..40 {
            for (sum, p) in power.iter_mut().zip(answered(&wood, seed)) {
                *sum += p;
            }
        }
        // Between 0.2 to 0.3 s and 0.8 to 0.9 s: the integral of t^-3 falls 42 times, 16.3 dB.
        let db = 10.0 * (power[2] / power[8]).log10();
        assert!((db - 16.3).abs() < 2.0, "{db} dB");
    }

    #[test]
    fn far_echoes_are_duller_and_a_sparse_wood_is_quieter_than_a_thick_one() {
        let crossings = |dulls: f64| {
            let mut outdoors = Outdoors::new(RATE);
            outdoors.set(&Standing { dulls, density: 3000.0, ..Standing::default() }, 0.0, 3);
            let mut chance = Chance::new(5);
            let out: Vec<f32> =
                (0..96_000).map(|n| outdoors.hear(if n < 4800 { chance.either() as f32 } else { 0.0 })[0]).collect();
            out[24_000..40_000].windows(2).filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0).count()
        };
        assert!(crossings(0.0) > 3 * crossings(10.0), "{} beside {}", crossings(0.0), crossings(10.0));
        let total = |density: f64| answered(&Standing { density, ..Standing::default() }, 2).iter().sum::<f64>();
        let db = 10.0 * (total(4000.0) / total(40.0)).log10();
        assert!((db - 20.0).abs() < 4.0, "{db} dB for a hundred times the trees");
    }

    #[test]
    fn open_ground_answers_with_nothing() {
        assert_eq!(answered(&Standing { density: 0.0, ..Standing::default() }, 1).iter().sum::<f64>(), 0.0);
    }
}
