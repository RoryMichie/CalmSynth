//! The soundboard as it rings: its modes driven by the forces at the bridge and heard by a pair
//! of microphones.
//!
//! The bridge is driven at [`BUSES`] places ([`bus_keys`]): two on the bass bridge and six along
//! the long one. A note's force goes to the two places either side of its key, by how near each
//! is ([`bus_of`]), so that every key drives the board where it is, near enough, and the bank's
//! work does not grow with the notes sounding.
//!
//! Each mode is a complex number z, its velocity, turned and shrunk each sample as crate::modal's
//! are, and given the force at each place by the mode's shape there over its mass:
//!
//! ```text
//! z' = (c + i s) (z + sum over the places of shape(place) / M * F(place) / rate)
//! ```
//!
//! A microphone hears the sum of each mode by its complex number for that microphone
//! (crate::piano::board, `Board::heard`), and the pressure is how fast that sum changes:
//!
//! ```text
//! q = sum of Re(heard_m * z_m)      p = rho_air / (2 pi) * (q - q a sample ago) * rate
//! ```
//!
//! in pascals. It is the change in the sum and not each mode's own acceleration, so that the jump
//! in velocity a blow gives is in it and a steady force gives no pressure at all. A place's force
//! first passes a low pass at the bridge's corner (`Design::bridge_corner`), the bridge's mass
//! holding the board still above it.

// Matrices and lists side by side are clearer by their indices.
#![allow(clippy::needless_range_loop)]

use std::f64::consts::TAU;

use super::board::{AIR, Board};
use super::eigen::Complex;
use crate::oscillator::{sin_of_phase, step_of};
use crate::pitch::exp2;

/// How many places on the bridge the board is driven at.
pub const BUSES: usize = 8;

/// The key each place is under: the bass bridge's ends, and six evenly along the long bridge.
pub fn bus_keys() -> [f64; BUSES] {
    [21.0, 44.0, 45.0, 57.6, 70.2, 82.8, 95.4, 108.0]
}

/// The two places a key's force goes to, and the share that goes to the second.
pub fn bus_of(key: f64) -> (usize, usize, f32) {
    let keys = bus_keys();
    if key < 45.0 {
        let along = ((key - keys[0]) / (keys[1] - keys[0])).clamp(0.0, 1.0);
        (0, 1, along as f32)
    } else {
        let along = ((key - keys[2]) / (keys[3] - keys[2])).clamp(0.0, (BUSES - 3) as f64);
        let first = (along.floor() as usize).min(BUSES - 4);
        (2 + first, 3 + first, (along - first as f64) as f32)
    }
}

/// Where a pair of microphones is: each as metres across the board, back from its front edge,
/// and above it.
pub type Pair = [[f64; 3]; 2];

/// What each microphone of a pair hears of each mode of a board (`Board::heard`), mode by mode.
/// It is the costly part of making a piano, some tenths of a second for 512 modes, and may be
/// made a part at a time on several threads ([`Hearing::part`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Hearing {
    pub heard: Box<[[Complex; 2]]>,
}

impl Hearing {
    /// What the pair hears of modes `from` up to `to`.
    pub fn part(board: &Board, pair: &Pair, from: usize, to: usize) -> Vec<[Complex; 2]> {
        (from..to.min(board.count())).map(|m| [board.heard(m, pair[0]), board.heard(m, pair[1])]).collect()
    }

    /// What the pair hears of every mode, on this thread.
    pub fn new(board: &Board, pair: &Pair) -> Self {
        Self { heard: Self::part(board, pair, 0, board.count()).into_boxed_slice() }
    }
}

/// The board ringing.
pub struct Bank {
    /// How many modes are below half the rate.
    count: usize,
    re: Box<[f32]>,
    im: Box<[f32]>,
    c: Box<[f32]>,
    s: Box<[f32]>,
    /// For each place, each mode's velocity for a newton there for a sample.
    drive: Box<[f32]>,
    /// What each microphone hears of each mode.
    left: Box<[[f32; 2]]>,
    right: Box<[[f32; 2]]>,
    /// The low pass on each place's force, and what it keeps.
    filtered: [f32; BUSES],
    pole: f32,
    /// The sums a sample ago, and what turns their change into pascals.
    last: [f32; 2],
    to_pascals: f32,
    still: bool,
}

impl Bank {
    /// How much memory a bank of `modes` modes takes beyond itself, in bytes.
    pub fn memory(modes: usize) -> usize {
        modes * ((4 + BUSES) * size_of::<f32>() + 2 * size_of::<[f32; 2]>())
    }

    /// The bank of `board`, heard as `hearing` has it, at `rate`. It allocates: not for the
    /// audio thread.
    pub fn new(board: &Board, hearing: &Hearing, rate: f64) -> Self {
        let modes = board.count();
        let count = (0..modes).take_while(|&m| board.hertz(m) < 0.45 * rate).count();
        let list = || vec![0.0f32; modes].into_boxed_slice();
        let (mut c, mut s) = (list(), list());
        let mut drive = vec![0.0f32; BUSES * modes].into_boxed_slice();
        let (mut left, mut right) = (vec![[0.0f32; 2]; modes].into_boxed_slice(), vec![[0.0f32; 2]; modes].into_boxed_slice());
        let keys = bus_keys();
        let mass = board.mode_mass();
        for m in 0..count {
            let kept = exp2(-board.fall(m) / rate * std::f64::consts::LOG2_E);
            let phase = step_of(board.hertz(m) / rate);
            c[m] = (kept * f64::from(sin_of_phase(phase.wrapping_add(1 << 62)))) as f32;
            s[m] = (kept * f64::from(sin_of_phase(phase))) as f32;
            for (bus, &key) in keys.iter().enumerate() {
                drive[bus * modes + m] = (board.shape(m, board.design.bridge(key)) / (mass * rate)) as f32;
            }
            let [l, r] = hearing.heard.get(m).copied().unwrap_or([Complex::ZERO; 2]);
            left[m] = [l.re as f32, l.im as f32];
            right[m] = [r.re as f32, r.im as f32];
        }
        let corner = board.design.bridge_corner();
        let pole = if corner.is_finite() { 1.0 - libm::exp(-TAU * corner / rate) } else { 1.0 };
        Self {
            count,
            re: list(),
            im: list(),
            c,
            s,
            drive,
            left,
            right,
            filtered: [0.0; BUSES],
            pole: pole as f32,
            last: [0.0; 2],
            to_pascals: (AIR / TAU * rate) as f32,
            still: true,
        }
    }

    /// Whether every mode is at rest, exactly.
    pub fn still(&self) -> bool {
        self.still
    }

    /// Puts the board at rest.
    pub fn clear(&mut self) {
        self.re.fill(0.0);
        self.im.fill(0.0);
        self.filtered = [0.0; BUSES];
        self.last = [0.0; 2];
        self.still = true;
    }

    /// The square of the modes' size as they stand.
    pub fn size(&self) -> f32 {
        let mut sum = 0.0f32;
        for m in 0..self.count {
            sum += self.re[m] * self.re[m] + self.im[m] * self.im[m];
        }
        sum
    }

    /// Rings the board with the force at each place, in newtons, a run of samples at a time, and
    /// writes what the microphones hear, in pascals. A place whose force is nothing over the
    /// run, and has left nothing in its low pass, costs nothing.
    pub fn run(&mut self, forces: [&[f32]; BUSES], left: &mut [f32], right: &mut [f32]) {
        let modes = self.re.len();
        let count = self.count;
        let mut live = [false; BUSES];
        for (bus, force) in forces.iter().enumerate() {
            live[bus] = self.filtered[bus] != 0.0 || force.iter().any(|&x| x != 0.0);
        }
        if self.still && !live.iter().any(|&l| l) {
            left.fill(0.0);
            right.fill(0.0);
            return;
        }
        self.still = false;
        for at in 0..left.len() {
            for bus in 0..BUSES {
                if !live[bus] {
                    continue;
                }
                let force = forces[bus][at];
                let force = if force.is_nan() { 0.0 } else { force.clamp(-1e6, 1e6) };
                self.filtered[bus] += self.pole * (force - self.filtered[bus]);
                // Far below anything: put at nothing, so that the place can be left out again.
                if self.filtered[bus].abs() < 1e-20 {
                    self.filtered[bus] = 0.0;
                }
                let given = self.filtered[bus];
                let drive = &self.drive[bus * modes..bus * modes + count];
                for (re, drive) in self.re[..count].iter_mut().zip(drive) {
                    *re += drive * given;
                }
            }
            let (mut sum_left, mut sum_right) = ([0.0f32; 4], [0.0f32; 4]);
            let (re, im) = (&mut self.re[..count], &mut self.im[..count]);
            let (c, s) = (&self.c[..count], &self.s[..count]);
            let (heard_left, heard_right) = (&self.left[..count], &self.right[..count]);
            for m in 0..count {
                let (r, i) = (re[m], im[m]);
                let (turned_re, turned_im) = (c[m] * r - s[m] * i, s[m] * r + c[m] * i);
                re[m] = turned_re;
                im[m] = turned_im;
                sum_left[m % 4] += heard_left[m][0] * turned_re - heard_left[m][1] * turned_im;
                sum_right[m % 4] += heard_right[m][0] * turned_re - heard_right[m][1] * turned_im;
            }
            let now = [(sum_left[0] + sum_left[1]) + (sum_left[2] + sum_left[3]), (sum_right[0] + sum_right[1]) + (sum_right[2] + sum_right[3])];
            left[at] = (now[0] - self.last[0]) * self.to_pascals;
            right[at] = (now[1] - self.last[1]) * self.to_pascals;
            self.last = now;
        }
    }
}
