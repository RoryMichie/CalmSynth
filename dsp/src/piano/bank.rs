//! The soundboard as it rings: its modes driven by the forces at the bridge and heard by a pair
//! of microphones.
//!
//! The bridge is driven at [`BRIDGE_BUSES`] places ([`bus_keys`]): two on the bass bridge and six
//! along the long one; and the board at two more at its front edge ([`front_of`]), for the keys. A note's force goes to the two places either side of its key, by how near each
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
//! first passes the bridge's filter (`Design::bridge_filter`), the bridge stiffening the board
//! against it by 3 dB an octave above a few hundred hertz.
//!
//! # The direct sound
//!
//! The modes are a plate's that loses little, so most of what they hold has crossed the board
//! many times, and a held partial is no louder at the microphone nearer its bridge: the modes
//! place a note by its first few milliseconds alone. A real board's ribs keep the treble near
//! where it is driven, and its rim takes more than a plate's edge does, so more of what is heard
//! of it comes straight from near the bridge. That is added here as what a small piece of the
//! board about each place gives by itself: the piece moves as an endless plate would under the
//! force, v = Y_point F, and is heard at each microphone as late as its distance and weaker by
//! it,
//!
//! ```text
//! p = rho_air / (2 pi R) * [`PIECE`] * Y_point * d/dt of F(t - R / c), below [`PIECE_CORNER`]
//! ```
//!
//! and level above the corner, the piece that moves together being smaller the higher the
//! frequency. It gives every note a place by both its time and its level between the
//! microphones, whatever the modes are doing, and is the kit's "direct" input.
//!
//! A mode's lateness at a microphone is only a phase, so the modes together are heard from the
//! first sample, at both microphones at once, sooner than sound could cross the air: left so,
//! they came before the direct sound and the ear placed the note by them, which is nowhere. So
//! what the modes give is held back until [`AFTER`] after the farthest place's direct sound has
//! reached the farther microphone: the direct sound is always first, as in the air it is.
//!
//! Last, what each microphone hears passes a high pass of two poles at the board's `open`
//! (`Design::open`): the plate here is as if set in a wall, and a board is not.

// Matrices and lists side by side are clearer by their indices.
#![allow(clippy::needless_range_loop)]

use std::f64::consts::TAU;

use super::board::{AIR, Board, Microphone};
use super::eigen::Complex;
use crate::oscillator::{sin_of_phase, step_of};
use crate::pitch::exp2;

/// How many places the board is driven at: eight on the bridge, and two at its front edge for
/// what comes from the keys and the action.
pub const BUSES: usize = 10;

/// How many of the places are on the bridge, the first so many.
pub const BRIDGE_BUSES: usize = 8;

/// The key each place on the bridge is under: the bass bridge's ends, and six evenly along the
/// long bridge.
pub fn bus_keys() -> [f64; BRIDGE_BUSES] {
    [21.0, 44.0, 45.0, 57.6, 70.2, 82.8, 95.4, 108.0]
}

/// Where each place is on a board of `design`, in metres across and back: the bridge's places
/// under their keys, and the front's a fifth of the way in from either side and a quarter of
/// the way back, where the hammers' and the keybed's knocks reach the board through the case.
pub fn bus_points(design: &super::board::Design) -> [[f64; 2]; BUSES] {
    let keys = bus_keys();
    std::array::from_fn(|bus| match bus {
        8 => [0.2 * design.width, 0.25 * design.depth],
        9 => [0.8 * design.width, 0.25 * design.depth],
        _ => design.bridge(keys[bus]),
    })
}

/// The two places at the front edge, and the share of a key's knock that goes to the second:
/// by where the key is along the keyboard.
pub fn front_of(key: f64) -> (usize, usize, f32) {
    (8, 9, ((key - 21.0) / 87.0).clamp(0.0, 1.0) as f32)
}

/// The two places a key's force goes to, and the share that goes to the second.
pub fn bus_of(key: f64) -> (usize, usize, f32) {
    let keys = bus_keys();
    if key < 45.0 {
        let along = ((key - keys[0]) / (keys[1] - keys[0])).clamp(0.0, 1.0);
        (0, 1, along as f32)
    } else {
        let along = ((key - keys[2]) / (keys[3] - keys[2])).clamp(0.0, (BRIDGE_BUSES - 3) as f64);
        let first = (along.floor() as usize).min(BRIDGE_BUSES - 4);
        (2 + first, 3 + first, (along - first as f64) as f32)
    }
}

/// A pair of microphones, the left and the right.
pub type Pair = [Microphone; 2];

/// Where the pair of microphones is put.
///
/// Three of the four are pairs of cardioids close together and turned apart, much as an ORTF
/// pair is: 12 cm apart and 55 degrees either side of straight ahead. Each hears its own side the
/// louder and the sooner, which places a note, and both hear the whole board nearly alike, so
/// the two sides are much the same sound. Two microphones far apart that hear all round are
/// another matter over a board: half its modes move one way on the left and the other way on
/// the right, and a pair astride its middle hears those exactly out of phase. So set, the
/// player's pair was 0.6 m apart and gave most notes with their two sides opposed, and the few
/// notes whose strings cross the bridge at the board's middle, G4 to B4, with their two sides
/// one (Rory, 27 November 2026: "a couple notes around g4-a4 which sound almost mono, whereas
/// everything else sounds too wide").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Microphones {
    /// Where the player sits: a quarter of a metre in front of the board and 0.45 m above it,
    /// near its middle, facing into the piano and a little down. The bass is to the left.
    Player,
    /// Close over the strings: near the board's middle, a quarter of the way back and a quarter
    /// of a metre up, facing down and apart. The most of the hammers.
    Close,
    /// Over the board's two sides, a third of the way back and 0.35 m up, a tenth of the way in
    /// from each side, hearing all round: the widest, its two sides often opposed, and not for
    /// a mix that may be heard in mono.
    Wide,
    /// Where a listener sits, 1.2 m off the treble side and 0.8 m up, facing the piano: the
    /// keyboard to the left, the tail to the right, and the whole piano one thing in the middle.
    Audience,
}

/// Every placement, in the order the kit lists them.
pub const MICROPHONES: [Microphones; 4] =
    [Microphones::Player, Microphones::Close, Microphones::Wide, Microphones::Audience];

/// Where across the board a pair that faces along it is put, as a share of its width: a little
/// off the middle. The board here is a rectangle, as a piano's is not, and every one of its
/// modes is either alike on its two halves or opposite; a pair at the very middle hears the
/// opposite ones exactly out of phase, whatever the pair, and those are the loudest in every
/// other band of frequencies up the keyboard (the modes of m half waves across are the ones the
/// air takes best from where they begin, 56, 203, 456, 811, 1267, 1825 Hz, to where the next
/// begin). Here both microphones are within one half wave of every such mode up to six across,
/// 0.4 to 0.5 of the width, so they hear each of them the same way up, to 2.5 kHz.
const OFF_MIDDLE: f64 = 0.45;

/// How far apart a pair of cardioids turned apart is, in metres.
const APART: f64 = 0.12;

/// A pair of cardioids [`APART`] apart about `middle`, set apart along `apart` (of length 1) and
/// each turned 55 degrees from `ahead` (of length 1, square to `apart`) toward its own side.
fn turned_apart(middle: [f64; 3], apart: [f64; 3], ahead: [f64; 3]) -> Pair {
    let (sine, cosine) = (libm::sin(55.0f64.to_radians()), libm::cos(55.0f64.to_radians()));
    let side = |sign: f64| {
        let at: [f64; 3] = std::array::from_fn(|k| middle[k] + sign * 0.5 * APART * apart[k]);
        let toward: [f64; 3] = std::array::from_fn(|k| cosine * ahead[k] + sign * sine * apart[k]);
        Microphone::cardioid(at, toward)
    };
    [side(-1.0), side(1.0)]
}

impl Microphones {
    /// How the board's modes are spread between the two microphones: for the wide pair, nothing,
    /// each microphone hearing them as it does; for the pairs turned apart, the spread, some 0.5.
    ///
    /// Spread so, both microphones hear every mode equally loud, as the two together hear it,
    /// and a quarter of a cycle apart by the spread, the left leading for one run of modes and
    /// the right for another, by a draw:
    ///
    /// ```text
    /// left = middle * (1 + i s k),   right = middle * (1 - i s k),   s = 1 or -1,   k the spread
    /// ```
    ///
    /// so that the two sides are alike by (1 - k^2) / (1 + k^2), 0.6, whatever the note, and
    /// lean to neither. As each microphone hears them, the modes of a rectangle are not that: they
    /// stand in patterns far more regular than a piano's, a microphone beside a still line of one
    /// hears little of it where its neighbour hears all, and whole bands of the keyboard leaned 8
    /// to 12 dB to one side, the treble's fundamentals to the left among them, while the notes
    /// between were all but one sound on both sides. Placing a note is the direct sound's.
    pub fn spread(self) -> Option<f64> {
        match self {
            Self::Wide => None,
            _ => Some(0.5),
        }
    }

    /// The pair over a board of `design`.
    pub fn pair(self, design: &super::board::Design) -> Pair {
        let (width, depth) = (design.width, design.depth);
        // Ahead and a little down, of length 1.
        let down = |ahead: [f64; 3], by: f64| {
            let tilted = [ahead[0], ahead[1], ahead[2] - by];
            let length = (tilted[0] * tilted[0] + tilted[1] * tilted[1] + tilted[2] * tilted[2]).sqrt();
            tilted.map(|part| part / length)
        };
        match self {
            Self::Player => turned_apart([OFF_MIDDLE * width, -0.25, 0.45], [1.0, 0.0, 0.0], down([0.0, 1.0, 0.0], 0.5)),
            Self::Close => turned_apart([OFF_MIDDLE * width, 0.25 * depth, 0.25], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            Self::Wide => [
                Microphone::all_round([0.1 * width, 0.33 * depth, 0.35]),
                Microphone::all_round([0.9 * width, 0.33 * depth, 0.35]),
            ],
            Self::Audience => {
                turned_apart([width + 1.2, 0.35 * depth, 0.8], [0.0, 1.0, 0.0], down([-1.0, 0.0, 0.0], 0.4))
            }
        }
    }
}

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
        (from..to.min(board.count())).map(|m| [board.heard(m, &pair[0]), board.heard(m, &pair[1])]).collect()
    }

    /// What the pair hears of every mode, on this thread.
    pub fn new(board: &Board, pair: &Pair) -> Self {
        Self { heard: Self::part(board, pair, 0, board.count()).into_boxed_slice() }
    }
}

/// The piece of board about a place on the bridge that is heard directly, in square metres, at
/// low frequencies; and the frequency above which it is smaller in proportion. They are set so
/// that the direct sound is some 6 dB under the modes' over a note's first half second, from A0
/// to C7: enough to be first and to place the note, and not so much as to be the note. With a
/// piece of 0.3 square metres and a corner of 1 kHz it was 5 dB over the modes in the bass and 13
/// over in the treble, and the piano was thin, bright, and loudest at the top.
pub const PIECE: f64 = 0.1;
pub const PIECE_CORNER: f64 = 300.0;

/// How long a line must be to hold the sound's way from any place to either microphone of
/// `pair`, in samples, as a power of two.
pub fn line_length(design: &super::board::Design, pair: &Pair, rate: f64) -> usize {
    let mut farthest = 0.0f64;
    for point in bus_points(design) {
        for microphone in pair {
            farthest = farthest.max(microphone.hears([point[0], point[1], 0.0]).0);
        }
    }
    (((farthest / super::board::SOUND + AFTER) * rate).ceil() as usize + 4).next_power_of_two()
}

/// How long after the last of the direct sound the modes are first heard, in seconds: the
/// board's ring is what has crossed it, and follows what comes straight from the bridge.
pub const AFTER: f64 = 0.002;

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
    /// The bridge's filter on each place's force: its two steps' coefficients, and for each
    /// place and step the last sample in and out; and what came out last, which is what the
    /// board was given.
    steps: [[f32; 3]; 2],
    passed: [[[f32; 2]; 2]; BUSES],
    filtered: [f32; BUSES],
    /// The sums a sample ago, and what turns their change into pascals.
    last: [f32; 2],
    to_pascals: f32,
    still: bool,
    /// The direct sound: for each place, a line of what its piece of board gives, and for each
    /// microphone how late it is heard, in samples, and how loud.
    lines: Box<[f32]>,
    line: usize,
    write: usize,
    late: [[f32; 2]; BUSES],
    loud: [[f32; 2]; BUSES],
    /// Each place's force a sample ago, the low pass on its change, and how many samples of its
    /// line still hold something.
    before: [f32; BUSES],
    changed: [f32; BUSES],
    holds: [usize; BUSES],
    direct_pole: f32,
    rate: f32,
    /// What the modes gave each microphone, kept until it is due, and how many samples that is.
    rung: Box<[[f32; 2]]>,
    after: usize,
    /// The high pass on what is heard, a board having no baffle: for each side its two stages,
    /// each the last sample in and out; and the pole.
    open: [[[f32; 2]; 2]; 2],
    open_pole: f32,
}



impl Bank {
    /// How much memory a bank of `modes` modes takes beyond itself, in bytes.
    pub fn memory(modes: usize, line: usize) -> usize {
        modes * ((4 + BUSES) * size_of::<f32>() + 2 * size_of::<[f32; 2]>())
            + BUSES * line * size_of::<f32>()
            + line * size_of::<[f32; 2]>()
    }

    /// The bank of `board`, heard by `pair` as `hearing` has it, its modes spread between the
    /// two by `spread` or heard by each as it hears them (`Microphones::spread`), at `rate`. It
    /// allocates: not for the audio thread.
    pub fn new(board: &Board, hearing: &Hearing, pair: &Pair, spread: Option<f64>, rate: f64) -> Self {
        let modes = board.count();
        let count = (0..modes).take_while(|&m| board.hertz(m) < 0.45 * rate).count();
        let list = || vec![0.0f32; modes].into_boxed_slice();
        let (mut c, mut s) = (list(), list());
        let mut drive = vec![0.0f32; BUSES * modes].into_boxed_slice();
        let (mut left, mut right) = (vec![[0.0f32; 2]; modes].into_boxed_slice(), vec![[0.0f32; 2]; modes].into_boxed_slice());
        let points = bus_points(&board.design);
        let mass = board.mode_mass();
        // What the microphones hear of each mode, the modes made alike as a piano's ribs and
        // rim make them (`Board::evened`): for a pair spread, what the two hear together, and
        // otherwise each its own.
        let raw = |side: usize| -> Vec<Complex> {
            (0..count).map(|m| hearing.heard.get(m).map_or(Complex::ZERO, |heard| heard[side])).collect()
        };
        let (heard_left, heard_right) = match spread {
            None => (board.evened(&raw(0)), board.evened(&raw(1))),
            Some(_) => {
                let middle: Vec<Complex> = raw(0).iter().zip(&raw(1)).map(|(&l, &r)| (l + r).scale(0.5)).collect();
                let middle = board.evened(&middle);
                (middle.clone(), middle)
            }
        };
        for m in 0..count {
            let kept = exp2(-board.fall(m) / rate * std::f64::consts::LOG2_E);
            let phase = step_of(board.hertz(m) / rate);
            c[m] = (kept * f64::from(sin_of_phase(phase.wrapping_add(1 << 62)))) as f32;
            s[m] = (kept * f64::from(sin_of_phase(phase))) as f32;
            for (bus, &point) in points.iter().enumerate() {
                drive[bus * modes + m] = (board.shape(m, point) / (mass * rate)) as f32;
            }
            let (l, r) = (heard_left[m], heard_right[m]);
            let (l, r) = match spread {
                None => (l, r),
                Some(spread) => {
                    // Which side leads, by a draw for each run of eight modes, some 160 Hz of
                    // them: SplitMix64 of the run's number. Drawn mode by mode, a partial between
                    // two modes that led opposite ways was made of them differently on each side,
                    // and one note in six leaned 6 to 9 dB.
                    let mut z = ((m / 8) as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                    let leads = if (z ^ (z >> 31)) & 1 == 0 { 1.0 } else { -1.0 };
                    let middle = (l + r).scale(0.5);
                    let turned = Complex::new(0.0, leads * spread.clamp(0.0, 1.0)) * middle;
                    (middle + turned, middle - turned)
                }
            };
            left[m] = [l.re as f32, l.im as f32];
            right[m] = [r.re as f32, r.im as f32];
        }
        let line = line_length(&board.design, pair, rate);
        let (mut late, mut loud) = ([[0.0f32; 2]; BUSES], [[0.0f32; 2]; BUSES]);
        let mut farthest = 0.0f64;
        for (bus, &point) in points.iter().enumerate() {
            for side in 0..2 {
                // Never nearer than 5 cm, so that the direct sound is never louder than a
                // microphone that close would hear it.
                let (away, gain) = pair[side].hears([point[0], point[1], 0.0]);
                let away = away.max(0.05);
                farthest = farthest.max(away);
                late[bus][side] = (away / super::board::SOUND * rate) as f32;
                loud[bus][side] = (AIR / (TAU * away) * PIECE * board.design.point() * gain) as f32;
            }
        }
        Self {
            count,
            re: list(),
            im: list(),
            c,
            s,
            drive,
            left,
            right,
            steps: board.design.bridge_filter(rate),
            passed: [[[0.0; 2]; 2]; BUSES],
            filtered: [0.0; BUSES],
            last: [0.0; 2],
            to_pascals: (AIR / TAU * rate) as f32,
            still: true,
            lines: vec![0.0f32; BUSES * line].into_boxed_slice(),
            line,
            write: 0,
            late,
            loud,
            before: [0.0; BUSES],
            changed: [0.0; BUSES],
            holds: [0; BUSES],
            direct_pole: (1.0 - libm::exp(-TAU * PIECE_CORNER / rate)) as f32,
            rate: rate as f32,
            open: [[[0.0; 2]; 2]; 2],
            open_pole: libm::exp(-TAU * board.design.open.clamp(1.0, 0.4 * rate) / rate) as f32,
            rung: vec![[0.0f32; 2]; line].into_boxed_slice(),
            after: (((farthest / super::board::SOUND + AFTER) * rate).round() as usize).min(line - 1),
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
        self.passed = [[[0.0; 2]; 2]; BUSES];
        self.last = [0.0; 2];
        self.still = true;
        self.lines.fill(0.0);
        self.open = [[[0.0; 2]; 2]; 2];
        self.rung.fill([0.0; 2]);
        self.before = [0.0; BUSES];
        self.changed = [0.0; BUSES];
        self.holds = [0; BUSES];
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
    /// writes what the microphones hear, in pascals: the modes, and the direct sound `direct`
    /// times over, sample by sample. A place whose force is nothing over the run, and has left
    /// nothing in its low pass or its line, costs nothing.
    pub fn run(&mut self, forces: [&[f32]; BUSES], direct: &[f32], left: &mut [f32], right: &mut [f32]) {
        let modes = self.re.len();
        let count = self.count;
        let mask = self.line - 1;
        let mut live = [false; BUSES];
        for (bus, force) in forces.iter().enumerate() {
            live[bus] = self.filtered[bus] != 0.0 || self.holds[bus] > 0 || force.iter().any(|&x| x != 0.0);
        }
        if self.still && !live.iter().any(|&l| l) {
            left.fill(0.0);
            right.fill(0.0);
            // The lines are all nothing, so where they are written is of no account.
            return;
        }
        self.still = false;
        for at in 0..left.len() {
            let (mut direct_left, mut direct_right) = (0.0f32, 0.0f32);
            for bus in 0..BUSES {
                if !live[bus] {
                    continue;
                }
                let force = forces[bus][at];
                let force = if force.is_nan() { 0.0 } else { force.clamp(-1e6, 1e6) };
                let mut given = force;
                for (step, kept) in self.steps.iter().zip(self.passed[bus].iter_mut()) {
                    let out = step[0] * given + step[1] * kept[0] - step[2] * kept[1];
                    *kept = [given, out];
                    given = out;
                }
                // Far below anything: put at nothing, so that the place can be left out again.
                if given.abs() < 1e-20 {
                    given = 0.0;
                    self.passed[bus] = [[0.0; 2]; 2];
                }
                self.filtered[bus] = given;
                let drive = &self.drive[bus * modes..bus * modes + count];
                for (re, drive) in self.re[..count].iter_mut().zip(drive) {
                    *re += drive * given;
                }
                // The direct sound: how fast the force changes, level above the corner, into the
                // place's line, and read as late as each microphone is far.
                let change = (given - self.before[bus]) * self.rate;
                self.before[bus] = given;
                self.changed[bus] += self.direct_pole * (change - self.changed[bus]);
                if self.changed[bus].abs() < 1e-20 {
                    self.changed[bus] = 0.0;
                }
                let line = &mut self.lines[bus * self.line..(bus + 1) * self.line];
                line[self.write & mask] = self.changed[bus];
                self.holds[bus] = if self.changed[bus] != 0.0 { self.line } else { self.holds[bus].saturating_sub(1) };
                let read = |late: f32| {
                    let whole = late as usize;
                    let part = late - whole as f32;
                    let (a, b) = (
                        line[self.write.wrapping_sub(whole) & mask],
                        line[self.write.wrapping_sub(whole + 1) & mask],
                    );
                    a + (b - a) * part
                };
                direct_left += self.loud[bus][0] * read(self.late[bus][0]);
                direct_right += self.loud[bus][1] * read(self.late[bus][1]);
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
            let now = [
                (sum_left[0] + sum_left[1]) + (sum_left[2] + sum_left[3]),
                (sum_right[0] + sum_right[1]) + (sum_right[2] + sum_right[3]),
            ];
            let direct = if direct[at].is_finite() { direct[at].clamp(0.0, 100.0) } else { 0.0 };
            // The modes' sound, kept until the direct sound has had its start.
            self.rung[self.write & mask] =
                [(now[0] - self.last[0]) * self.to_pascals, (now[1] - self.last[1]) * self.to_pascals];
            let due = self.rung[self.write.wrapping_sub(self.after) & mask];
            // The board has no baffle: two stages of high pass, y = pole * (y' + x - x').
            let mut heard = [due[0] + direct * direct_left, due[1] + direct * direct_right];
            for (side, sample) in heard.iter_mut().enumerate() {
                for stage in self.open[side].iter_mut() {
                    let out = self.open_pole * (stage[1] + *sample - stage[0]);
                    *stage = [*sample, out];
                    *sample = out;
                }
            }
            left[at] = heard[0];
            right[at] = heard[1];
            self.last = now;
            self.write = self.write.wrapping_add(1);
        }
    }
}
