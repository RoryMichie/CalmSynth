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
//! Last, what each microphone hears passes a high pass of two poles at [`OPEN`]: the plate here
//! is as if set in a wall, and a board is not.

// Matrices and lists side by side are clearer by their indices.
#![allow(clippy::needless_range_loop)]

use std::f64::consts::TAU;

use super::board::{AIR, Board};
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

/// Where a pair of microphones is: each as metres across the board, back from its front edge,
/// and above it.
pub type Pair = [[f64; 3]; 2];

/// Where the pair of microphones is put.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Microphones {
    /// Where the player sits: a quarter of a metre in front of the board and 0.45 m above it,
    /// 0.3 m either side of the middle. The bass is to the left.
    Player,
    /// Close over the strings: a quarter of the way back, a quarter of a metre up, a quarter and
    /// three quarters of the way across. The widest, and the most of the hammers.
    Close,
    /// Over the board's two sides, a third of the way back and 0.35 m up, a tenth of the way in
    /// from each side.
    Wide,
    /// Where a listener sits, 1.2 m off the treble side and 0.8 m up, the pair 0.8 m apart: the
    /// keyboard to the left, the tail to the right, and the whole piano one thing in the middle.
    Audience,
}

/// Every placement, in the order the kit lists them.
pub const MICROPHONES: [Microphones; 4] =
    [Microphones::Player, Microphones::Close, Microphones::Wide, Microphones::Audience];

impl Microphones {
    /// The pair over a board of `design`.
    pub fn pair(self, design: &super::board::Design) -> Pair {
        let (width, depth) = (design.width, design.depth);
        match self {
            Self::Player => [[0.5 * width - 0.3, -0.25, 0.45], [0.5 * width + 0.3, -0.25, 0.45]],
            Self::Close => [[0.25 * width, 0.25 * depth, 0.25], [0.75 * width, 0.25 * depth, 0.25]],
            Self::Wide => [[0.1 * width, 0.33 * depth, 0.35], [0.9 * width, 0.33 * depth, 0.35]],
            Self::Audience => [[width + 1.2, 0.35 * depth - 0.4, 0.8], [width + 1.2, 0.35 * depth + 0.4, 0.8]],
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
        (from..to.min(board.count())).map(|m| [board.heard(m, pair[0]), board.heard(m, pair[1])]).collect()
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
            farthest = farthest.max(distance(point, *microphone));
        }
    }
    (((farthest / super::board::SOUND + AFTER) * rate).ceil() as usize + 4).next_power_of_two()
}

/// How long after the last of the direct sound the modes are first heard, in seconds: the
/// board's ring is what has crossed it, and follows what comes straight from the bridge.
pub const AFTER: f64 = 0.002;

fn distance(point: [f64; 2], microphone: [f64; 3]) -> f64 {
    let (x, y) = (point[0] - microphone[0], point[1] - microphone[1]);
    (x * x + y * y + microphone[2] * microphone[2]).sqrt().max(0.05)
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

/// Below this, in hertz, a board gives less and less: it stands in no wall, and the sound from
/// its two faces, opposite in sign, meets round its edge and cancels where the wavelength is long
/// beside the board. Two poles of high pass here. A grand's A0 has next to nothing at its first
/// two partials, 27 and 55 Hz, and most at its third.
pub const OPEN: f64 = 100.0;

impl Bank {
    /// How much memory a bank of `modes` modes takes beyond itself, in bytes.
    pub fn memory(modes: usize, line: usize) -> usize {
        modes * ((4 + BUSES) * size_of::<f32>() + 2 * size_of::<[f32; 2]>())
            + BUSES * line * size_of::<f32>()
            + line * size_of::<[f32; 2]>()
    }

    /// The bank of `board`, heard by `pair` as `hearing` has it, at `rate`. It allocates: not for
    /// the audio thread.
    pub fn new(board: &Board, hearing: &Hearing, pair: &Pair, rate: f64) -> Self {
        let modes = board.count();
        let count = (0..modes).take_while(|&m| board.hertz(m) < 0.45 * rate).count();
        let list = || vec![0.0f32; modes].into_boxed_slice();
        let (mut c, mut s) = (list(), list());
        let mut drive = vec![0.0f32; BUSES * modes].into_boxed_slice();
        let (mut left, mut right) = (vec![[0.0f32; 2]; modes].into_boxed_slice(), vec![[0.0f32; 2]; modes].into_boxed_slice());
        let points = bus_points(&board.design);
        let mass = board.mode_mass();
        for m in 0..count {
            let kept = exp2(-board.fall(m) / rate * std::f64::consts::LOG2_E);
            let phase = step_of(board.hertz(m) / rate);
            c[m] = (kept * f64::from(sin_of_phase(phase.wrapping_add(1 << 62)))) as f32;
            s[m] = (kept * f64::from(sin_of_phase(phase))) as f32;
            for (bus, &point) in points.iter().enumerate() {
                drive[bus * modes + m] = (board.shape(m, point) / (mass * rate)) as f32;
            }
            let [l, r] = hearing.heard.get(m).copied().unwrap_or([Complex::ZERO; 2]);
            left[m] = [l.re as f32, l.im as f32];
            right[m] = [r.re as f32, r.im as f32];
        }
        let line = line_length(&board.design, pair, rate);
        let (mut late, mut loud) = ([[0.0f32; 2]; BUSES], [[0.0f32; 2]; BUSES]);
        let mut farthest = 0.0f64;
        for (bus, &point) in points.iter().enumerate() {
            for side in 0..2 {
                let away = distance(point, pair[side]);
                farthest = farthest.max(away);
                late[bus][side] = (away / super::board::SOUND * rate) as f32;
                loud[bus][side] = (AIR / (TAU * away) * PIECE * board.design.point()) as f32;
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
            open_pole: libm::exp(-TAU * OPEN / rate) as f32,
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
