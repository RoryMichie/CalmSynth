//! A grand piano's soundboard as a plate: its modes, how readily it moves where each key's
//! strings cross the bridge, and what a microphone hears of each mode.
//!
//! # The plate
//!
//! The board is a rectangle resting on its edges, `width` across (the bass at 0, the treble at
//! the far side) and `depth` from the keyboard back to the tail, stiffer one way than the other
//! as a ribbed board is. Mode (m, n), with m half waves across and n from front to back, moves as
//! sin(m pi x / width) sin(n pi y / depth), at
//!
//! ```text
//! w^2 = (Dx (m pi / width)^4 + 2 sqrt(Dx Dy) (m pi / width)^2 (n pi / depth)^2 + Dy (n pi / depth)^4) / mass
//! ```
//!
//! radians a second, with Dx and Dy the bending stiffnesses in newton metres and `mass` kilograms
//! a square metre. Each mode's own mass is a quarter of the board's, and it falls by pi * (loss +
//! low_loss / f) * f nepers a second: the wood's own loss factor, and more for the lowest modes,
//! which give more of themselves to the air and the rim.
//!
//! The numbers ([`Design::grand`]) are an equivalent plate, not spruce's own: a board of 1.45 m
//! by 1.6 m, 11 kg a square metre with its ribs and bridges, stiff enough (11 500 N m, 13 000
//! across and 10 170 back) that its lowest mode is at 44 Hz, near where a grand's is, and that a
//! force at one point meets about 2800 kg/s, which is what bridges measure and what gives the
//! strings their decays (crate::piano::strings). Its modes are then one to about 28 Hz, 512 of
//! them reaching 14 kHz. Its loss factor, 0.02 and 2.5 / f more (0.08 at the lowest mode, as the
//! lowest modes of boards measure), makes a mode at 300 Hz ring a quarter of a second and one at
//! 5 kHz a forty-fifth: the knock is long and low, and the treble is heard at once. With a loss
//! factor of 0.02 throughout, the lowest modes rang so sharply that a bass note beside one was
//! pulled 15 cents out of tune; and with modes one to 34 Hz, a note between two of them rang
//! seven times as long as its neighbour on one.
//!
//! # The bridge
//!
//! A string ends on the bridge, which is on the board, and what the string feels there is how
//! readily that point moves for a force at each frequency, the admittance:
//!
//! ```text
//! Y(w) = sum over modes of shape(point)^2 * i w / (M (w_m^2 - w^2 + 2 i s_m w))
//! ```
//!
//! M the mode's mass and s_m its fall. The bridge is a heavy beam, and its own mass under the
//! strings holds the point stiller the higher the frequency:
//!
//! ```text
//! Y_seen = Y / (1 + i w * bridge_mass * Y)
//! ```
//!
//! and what force reaches the board is less by the same factor, which the bank takes as a low
//! pass at 1 / (2 pi * bridge_mass * Y_point), Y_point the admittance of an endless plate, 1 /
//! (8 sqrt(D mass)).
//!
//! The long bridge runs from the treble, near the keyboard on the right, back and to the left as
//! far as A2; the bass strings cross over the others to a bridge of their own near the tail, the
//! lowest still to the left ([`Design::bridge`]).
//!
//! # Microphones
//!
//! A plate set in a wall gives, at a point in the air, a pressure that is the sum over its
//! surface of each part's acceleration, as late as the sound takes to get there and weaker with
//! the distance (Rayleigh's integral):
//!
//! ```text
//! p(t) = rho_air / (2 pi) * d/dt of the integral of v(x, t - R / c) / R over the board
//! ```
//!
//! A mode rings at its own frequency, so its lateness at each part of the board is a turn of
//! phase, and the integral over its shape is one complex number for each mode and microphone,
//! worked out once ([`Board::heard`]): how loud that mode is there and at what phase. Lateness
//! and loudness both come of where the microphone is: a mode is heard sooner and louder by the
//! microphone nearer where it moves, the modes a string rings are those that move at its bridge,
//! and so a pair of microphones hears a note where it is. The lid, the rim, the room, and the
//! sound from under the board are not here.

use std::f64::consts::{PI, TAU};

use super::eigen::Complex;

/// The speed of sound in air, in metres a second, and the air's density, in kilograms a cubic
/// metre.
pub const SOUND: f64 = 343.0;
pub const AIR: f64 = 1.2;

/// The most modes a board has.
pub const MOST_MODES: usize = 1024;

/// A board, as numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    /// Across and from front to back, in metres.
    pub width: f64,
    pub depth: f64,
    /// The bending stiffness across and from front to back, in newton metres.
    pub stiff_across: f64,
    pub stiff_back: f64,
    /// Kilograms a square metre.
    pub mass: f64,
    /// The loss factor far up, and what is added to it low down, in hertz: a mode at f hertz has
    /// a loss factor of loss + low_loss / f, and falls by pi times that times f nepers a second.
    pub loss: f64,
    pub low_loss: f64,
    /// The bridge's mass under one note's strings, in kilograms.
    pub bridge_mass: f64,
    /// How many modes, the lowest so many.
    pub modes: usize,
}

impl Design {
    /// A concert grand's, with so many modes.
    pub fn grand(modes: usize) -> Self {
        Self {
            width: 1.45,
            depth: 1.6,
            stiff_across: 13_000.0,
            stiff_back: 10_170.0,
            mass: 11.0,
            loss: 0.02,
            low_loss: 2.5,
            bridge_mass: 0.04,
            modes: modes.clamp(1, MOST_MODES),
        }
    }

    /// Where key `key`'s strings cross the bridge, in metres across and back. The long bridge
    /// from C8, 0.90 of the way across and 0.12 back, bowing to A2, 0.22 across and 0.60 back;
    /// the bass bridge from G#2, 0.55 across and 0.84 back, to A0, 0.25 across and 0.93 back, near
    /// the tail, where the board's lowest modes hardly move: nearer the middle, a bass note beside
    /// the lowest mode gave it its sound in a second. A
    /// key beyond the piano's is at the bridge's end.
    pub fn bridge(&self, key: f64) -> [f64; 2] {
        let (across, back) = if key >= 45.0 {
            let along = ((108.0 - key) / 63.0).clamp(0.0, 1.0);
            // The bow: the bridge leaves the treble end running back, and turns left.
            let bowed = along * along * (3.0 - 2.0 * along);
            (0.90 - 0.68 * (0.6 * along + 0.4 * bowed), 0.12 + 0.48 * libm::pow(along, 0.8))
        } else {
            let along = ((44.0 - key) / 23.0).clamp(0.0, 1.0);
            (0.55 - 0.30 * along, 0.84 + 0.09 * along)
        };
        [across * self.width, back * self.depth]
    }

    /// The admittance of an endless plate of the board's stuff, in seconds a kilogram: what a
    /// point of the board comes to on average, a real number.
    pub fn point(&self) -> f64 {
        1.0 / (8.0 * ((self.stiff_across * self.stiff_back).sqrt() * self.mass).sqrt())
    }

    /// Above this, in hertz, the bridge's mass holds the board still: the corner of the low pass
    /// on what force reaches it.
    pub fn bridge_corner(&self) -> f64 {
        if self.bridge_mass > 0.0 { 1.0 / (TAU * self.bridge_mass * self.point()) } else { f64::INFINITY }
    }
}

/// A board's modes, lowest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub design: Design,
    /// Each mode's frequency, in hertz.
    hertz: Box<[f64]>,
    /// Each mode's half waves across and from front to back.
    waves: Box<[[u16; 2]]>,
}

impl Board {
    /// The lowest `design.modes` modes. It allocates: not for the audio thread.
    pub fn new(design: Design) -> Self {
        let count = design.modes.clamp(1, MOST_MODES);
        let cross = (design.stiff_across * design.stiff_back).sqrt();
        let square = |m: usize, n: usize| {
            let (a, b) = (m as f64 * PI / design.width, n as f64 * PI / design.depth);
            (design.stiff_across * a.powi(4) + 2.0 * cross * a * a * b * b + design.stiff_back * b.powi(4)) / design.mass
        };
        // Every pair within a square of half waves that holds more than enough, sorted.
        let side = ((4.0 * count as f64).sqrt().ceil() as usize + 8).min(4096);
        let mut pairs: Vec<(f64, usize, usize)> = Vec::with_capacity(side * side);
        for m in 1..=side {
            for n in 1..=side {
                pairs.push((square(m, n), m, n));
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // Only those below the least of the square's edges are sure to be the lowest.
        let sure = square(side, 1).min(square(1, side));
        pairs.retain(|pair| pair.0 < sure);
        pairs.truncate(count);
        Self {
            design,
            hertz: pairs.iter().map(|pair| pair.0.sqrt() / TAU).collect(),
            waves: pairs.iter().map(|pair| [pair.1 as u16, pair.2 as u16]).collect(),
        }
    }

    pub fn count(&self) -> usize {
        self.hertz.len()
    }

    /// Mode `m`'s frequency, in hertz.
    pub fn hertz(&self, m: usize) -> f64 {
        self.hertz[m]
    }

    /// Mode `m`'s fall, in nepers a second: pi * (loss + low_loss / f) * f.
    pub fn fall(&self, m: usize) -> f64 {
        PI * (self.design.loss * self.hertz[m] + self.design.low_loss)
    }

    /// Each mode's own mass, in kilograms: a quarter of the board's.
    pub fn mode_mass(&self) -> f64 {
        self.design.mass * self.design.width * self.design.depth / 4.0
    }

    /// How far mode `m` moves at `point`, metres across and back, as a share of its most.
    pub fn shape(&self, m: usize, point: [f64; 2]) -> f64 {
        let [across, back] = self.waves[m];
        libm::sin(f64::from(across) * PI * point[0] / self.design.width)
            * libm::sin(f64::from(back) * PI * point[1] / self.design.depth)
    }

    /// How readily `point` moves for a force at `hertz`, under the bridge's mass: velocity over
    /// force, in seconds a kilogram.
    pub fn admittance(&self, point: [f64; 2], hertz: f64) -> Complex {
        let w = TAU * hertz;
        let mass = self.mode_mass();
        let mut sum = Complex::ZERO;
        for m in 0..self.count() {
            let shape = self.shape(m, point);
            let own = TAU * self.hertz[m];
            let under = Complex::new(mass * (own * own - w * w), mass * 2.0 * self.fall(m) * w);
            sum = sum + Complex::new(0.0, w * shape * shape) / under;
        }
        let loaded = Complex::ONE + Complex::new(0.0, w * self.design.bridge_mass) * sum;
        sum / loaded
    }

    /// What a microphone at `microphone` (metres across, back, and above the board) hears of mode
    /// `m`: the integral over the board of the mode's shape, turned by the phase the sound's
    /// way there takes at the mode's frequency and weakened by the distance. The pressure there is
    /// rho_air / (2 pi) times the rate of change of the sum, over the modes, of the real part of
    /// this times the mode's velocity as a complex number.
    ///
    /// The board is summed on a grid of at least six points to each half wave of the mode and
    /// four to each wavelength in the air, each way.
    pub fn heard(&self, m: usize, microphone: [f64; 3]) -> Complex {
        let [across, back] = self.waves[m];
        let (width, depth) = (self.design.width, self.design.depth);
        let wavenumber = TAU * self.hertz[m] / SOUND;
        let points = |half_waves: u16, length: f64| {
            let for_shape = 6.0 * f64::from(half_waves);
            let for_air = 4.0 * length * self.hertz[m] / SOUND;
            (for_shape.max(for_air).ceil() as usize).clamp(8, 1024)
        };
        let (nx, ny) = (points(across, width), points(back, depth));
        let (dx, dy) = (width / nx as f64, depth / ny as f64);
        // The shape is a product, so each way's sines are worked once.
        let sines = |half_waves: u16, count: usize| -> Vec<f64> {
            (0..count).map(|k| libm::sin(f64::from(half_waves) * PI * (k as f64 + 0.5) / count as f64)).collect()
        };
        let (sx, sy) = (sines(across, nx), sines(back, ny));
        let height_squared = microphone[2] * microphone[2];
        let mut sum = Complex::ZERO;
        for (j, &shape_y) in sy.iter().enumerate() {
            let away_y = (j as f64 + 0.5) * dy - microphone[1];
            let (mut re, mut im) = (0.0, 0.0);
            for (i, &shape_x) in sx.iter().enumerate() {
                let away_x = (i as f64 + 0.5) * dx - microphone[0];
                // Never nearer than a centimetre: a microphone is not on the board.
                let distance = (away_x * away_x + away_y * away_y + height_squared).sqrt().max(0.01);
                let phase = wavenumber * distance;
                re += shape_x * libm::cos(phase) / distance;
                im -= shape_x * libm::sin(phase) / distance;
            }
            sum = sum + Complex::new(re * shape_y, im * shape_y);
        }
        sum.scale(dx * dy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grands_board_has_its_lowest_mode_and_its_modes_as_dense() {
        let board = Board::new(Design::grand(512));
        assert_eq!(board.count(), 512);
        assert!((35.0..=65.0).contains(&board.hertz(0)), "{}", board.hertz(0));
        assert!((0..511).all(|m| board.hertz(m) <= board.hertz(m + 1)));
        // About one to 28 Hz: the 512th is near 14 kHz.
        assert!((10_000.0..=20_000.0).contains(&board.hertz(511)), "{}", board.hertz(511));
        // The lowest moves most in the middle and not at an edge.
        assert!((board.shape(0, [0.725, 0.8]) - 1.0).abs() < 1e-9 && board.shape(0, [0.0, 0.8]).abs() < 1e-9);
    }

    /// Averaged over a band and over the bridge, a point moves as an endless plate's does; and
    /// the bridge's mass holds it stiller above its corner.
    #[test]
    fn a_point_moves_as_an_endless_plate_on_average() {
        let mut design = Design::grand(512);
        design.bridge_mass = 0.0;
        let board = Board::new(design);
        let (mut sum, mut count) = (0.0, 0.0);
        for key in [50.0, 60.0, 70.0, 80.0, 90.0] {
            for step in 0..200 {
                let hertz = 400.0 + 8.0 * step as f64;
                sum += board.admittance(design.bridge(key), hertz).re;
                count += 1.0;
            }
        }
        let mean = sum / count;
        assert!((mean / design.point()).log2().abs() < 0.6, "{mean} beside {}", design.point());
        let loaded = Board::new(Design::grand(512));
        let corner = loaded.design.bridge_corner();
        assert!((2000.0..=20_000.0).contains(&corner), "{corner}");
        let high = 4.0 * corner;
        let point = design.bridge(70.0);
        let (mut bare, mut held) = (0.0, 0.0);
        for step in 0..100 {
            bare += board.admittance(point, high + 5.0 * step as f64).abs();
            held += loaded.admittance(point, high + 5.0 * step as f64).abs();
        }
        assert!(held < 0.8 * bare, "{held} beside {bare}");
    }

    /// The bridge is on the board, the treble to the right and near the keyboard, the bass far
    /// back; and a point of the board takes nothing but takes sound: the real part is never
    /// below nothing.
    #[test]
    fn the_bridge_is_on_the_board_and_only_takes_sound() {
        let design = Design::grand(256);
        let board = Board::new(design);
        for key in 0..=127 {
            let [x, y] = design.bridge(f64::from(key));
            assert!(x > 0.1 && x < design.width - 0.1 && y > 0.1 && y < design.depth - 0.1, "key {key}: {x} {y}");
            for hertz in [30.0, 100.0, 440.0, 2000.0, 9000.0] {
                assert!(board.admittance([x, y], hertz).re >= 0.0, "key {key} at {hertz}");
            }
        }
        assert!(design.bridge(108.0)[0] > design.bridge(60.0)[0] && design.bridge(108.0)[1] < design.bridge(60.0)[1]);
        assert!(design.bridge(21.0)[1] > design.bridge(60.0)[1]);
    }

    /// The lowest mode, far below where the board's waves outrun the air's, is heard from
    /// straight above as a piston of its mean size: the integral of its shape over the distance,
    /// with next to no turn beyond the distance's own.
    #[test]
    fn a_microphone_far_above_hears_the_lowest_mode_as_a_piston() {
        let design = Design::grand(64);
        let board = Board::new(design);
        let height = 30.0;
        let heard = board.heard(0, [design.width / 2.0, design.depth / 2.0, height]);
        // The mean of sin sin over the board is (2 / pi)^2.
        let piston = (2.0 / PI).powi(2) * design.width * design.depth / height;
        assert!((heard.abs() / piston - 1.0).abs() < 0.02, "{} beside {piston}", heard.abs());
        let turn = TAU * board.hertz(0) / SOUND * height;
        let wanted = Complex::new(turn.cos(), -turn.sin());
        let got = heard.scale(1.0 / heard.abs());
        assert!((got - wanted).abs() < 0.05, "{got:?} beside {wanted:?}");
        // A mode with a line down its middle is not heard from straight above it at all.
        let odd = (0..64).find(|&m| board.shape(m, [design.width / 2.0, design.depth / 2.0]).abs() < 1e-9).unwrap();
        assert!(board.heard(odd, [design.width / 2.0, design.depth / 2.0, height]).abs() < 1e-3 * piston);
    }

    /// A microphone nearer one side hears a high mode there sooner and louder than one far
    /// off: what places a note.
    #[test]
    fn the_nearer_microphone_hears_more() {
        let design = Design::grand(256);
        let board = Board::new(design);
        let (near, far) = ([0.3, 0.5, 0.3], [0.3, 0.5, 2.4]);
        let (mut near_power, mut far_power) = (0.0, 0.0);
        for m in 100..200 {
            near_power += board.heard(m, near).norm();
            far_power += board.heard(m, far).norm();
        }
        assert!(near_power > 1.5 * far_power, "{near_power} beside {far_power}");
    }
}
