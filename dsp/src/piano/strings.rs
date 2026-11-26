//! One note's strings as modes, and the voice that a hammer plays them with.
//!
//! # A note's modes
//!
//! Each partial of each string is a mode: partial n of a string of the scale's is at n f times
//! sqrt((1 + B n^2) / (1 + B)), and falls by the string's own loss. A note has up to three
//! strings, each moving two ways, toward the board and across it, and all of them end on one
//! point of the bridge, which moves. For one partial, the strings' motions a (complex, one for
//! each string and way) then go as
//!
//! ```text
//! a' = M a,   M = diag(i w_k - loss_k) - 2 f Z * (every string with every string) x [[Y, k Y], [k Y, h Y]]
//! ```
//!
//! Y the bridge's admittance at the partial's frequency (crate::piano::board), f the note and Z
//! the string's impedance, h how much more readily the bridge moves toward the board than
//! across ([`ACROSS`]), and k how far its motion leans ([`LEAN`], by a draw for each key). The
//! real part of Y takes the strings' sound, which is the note's decay; its imaginary part moves
//! their pitch. The strings of a note are a little out of tune with one another, by draws within
//! the detune, and a string's two ways are apart by a few parts in ten thousand.
//!
//! M's eigenvectors (crate::piano::eigen) are the ways the strings ring together, each at one
//! frequency with one decay, and they are what the voice runs: for three strings in tune, one
//! mode of all three moving together toward the board, which the bridge takes quickly, and others
//! of the strings moving against one another or across, which it hardly takes at all. That is
//! the piano's two decays, the prompt sound and the after-sound, and with the strings out of tune
//! its beats; which of the three a partial does comes of the detune beside what the bridge takes
//! at that frequency, and so differs partial by partial and key by key, as the board's modes
//! fall. Only the lowest [`MOST_LOW`] partials are given their motion across.
//!
//! With V the eigenvectors, scaled so that V^T is V's inverse, a force on the strings e (the
//! hammer's, alike on each string within a few percent and leaning a little across) drives mode
//! j by v_j^T e, and what the strings do on average toward the board is the modes by the same
//! vectors:
//!
//! ```text
//! z_j' = lambda_j z_j + (v_j^T e) * shape(n) * F / (m w)        m = mass * length / 2
//! y_n  = sum over the partial's modes of Im(h_j z_j),            h_j = (1 / strings) sum of (v_j toward + k v_j across)
//! ```
//!
//! # The voice
//!
//! A voice holds each mode as a complex number turned and shrunk each sample, as
//! crate::modal's are. Each sample:
//!
//! ```text
//! y_n     = the partials, from the modes
//! bridge  = strings * sum of (-1)^n * (n pi T / L) * y_n            the force on the bridge, newtons
//! along   = strings * (E S pi^2 / (4 L^2) * sum of n^2 y_n^2 + the modes along the string)
//! hammer  = the felt against the strings where it strikes, sum of shape(n) y_n
//! ```
//!
//! The hammer is a mass thrown at the strings with a felt between, force = K compression^p, for
//! as long as they touch, and they may touch more than once: the blow comes back along the string
//! and meets the hammer again in the bass. The force is found each sample from the compression
//! halfway to the next sample, the modes and the hammer being moved by it at once, so that a hard
//! felt on a light string is as steady as a soft one:
//!
//! ```text
//! F = K * max(0, (c_now + c_next_without_F - b F) / 2)^p,   b = what a newton moves the strings and the hammer in a sample
//! ```
//!
//! solved by Newton's method between its bounds.
//!
//! Along its length a string is stretched by its own swing, by the square of its slope. The
//! stretch, evened along the string, is a tension that swings at twice each partial's frequency;
//! and the lowest modes along the string are rung by pairs of partials at the sums of their
//! frequencies (Bank and Sujbert, 2005; Bank, Zambon, and Fontana, 2010). Mode k along the
//! string, at k times the lowest, is driven by
//!
//! ```text
//! F_k = -E S * k pi^3 / (4 L^2) * sum of n (n + k) y_n y_(n+k)
//! ```
//!
//! worked for k of 1 and 2 and used for every odd and even k, and gives the bridge E S (pi / L)
//! (-1)^k k times what it does beyond following the force at once. These are the phantom
//! partials and the ring of a bass string struck hard, and they grow with the square of the blow.

// Matrices and lists side by side are clearer by their indices.
#![allow(clippy::needless_range_loop)]

use std::f64::consts::{PI, TAU};

use super::board::Board;
use super::eigen::{self, Complex};
use super::scale::Key;
use crate::oscillator::{offset_of, sin_of_phase, step_of};
use crate::pitch::exp2;

/// The most partials a note has, and the most of them whose strings also move across.
pub const MOST_PARTIALS: usize = 160;
pub const MOST_LOW: usize = 32;

/// The most strings to a note.
pub const MOST_STRINGS: usize = 3;

/// The most modes a voice runs.
pub const MOST_MODES: usize = MOST_STRINGS * (MOST_PARTIALS + MOST_LOW);

/// The most modes along the string.
pub const MOST_ALONG: usize = 8;

/// The partials whose swing stretches the string are counted this far.
const MOST_STRETCHING: usize = 48;

/// How readily the bridge moves across the board, beside toward it. It is what a string swinging
/// across loses its sound by, and so how long a treble note's last sound rings, a treble note's
/// strings being too far out of tune to hold one another still: at 0.06, C6 and C7 rang on 25 dB
/// under their first sound for seconds, where a grand's are 45 and 55 under by then; at 0.3 they
/// had no last sound at all.
pub const ACROSS: f64 = 0.15;

/// The most the bridge's motion leans, as a share: a force toward the board moves it so much
/// across. Its square is under [`ACROSS`], so the bridge only ever takes sound.
pub const LEAN: f64 = 0.2;

const _: () = assert!(LEAN * LEAN < ACROSS);

/// How the modes along the string ring: each falls 60 dB in so many of its cycles over pi. At
/// 150 a note whose lowest mode along the string sat on one of its own partials' sums rang there
/// far over the rest: A3's, 15 times the note, was 25 dB under the whole note at 3.3 kHz and
/// beat against the partials beside it (Rory, 27 November 2026: "an unpleasant shimmer...
/// particularly A3, which is pathological").
const ALONG_Q: f64 = 40.0;

/// What a string's pull along itself does to the board it does by rocking the bridge, and a
/// rocking bridge bends the board the less the longer the board's waves: below this, in hertz,
/// the pull is passed on less by 6 dB an octave. Passed on whole, the swing of a bass note's
/// first partial pulled at twice its frequency 12 dB under the note's loudest partial, a hair
/// off the second partial, and beat with it.
const ROCKS_FROM: f64 = 1000.0;

/// How a piano's strings are made into modes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Making {
    /// The most a string of a note is out of tune with the note, in cents.
    pub detune: f64,
    /// No partial is made above this, in hertz.
    pub top: f64,
    /// What the draws begin from: another piano for another seed.
    pub seed: u64,
    /// How readily the bridge moves across the board, beside toward it ([`ACROSS`]).
    pub across: f64,
    /// How uneven a blow is over a note's strings, and how far it leans across, as so many times
    /// the usual: 8 percent either way of each. It is what rings the strings against one another
    /// and across, and so how loud a note's last sound is beside its first.
    pub uneven: f64,
}

impl Default for Making {
    fn default() -> Self {
        Self { detune: 1.0, top: 18_000.0, seed: 1, across: ACROSS, uneven: 1.0 }
    }
}

/// One note's modes, in SI units and whatever the sample rate.
#[derive(Clone, Debug, PartialEq)]
pub struct NoteModes {
    pub key: Key,
    /// How many partials, and how many of them have their motion across; the note's strings.
    pub partials: usize,
    pub low: usize,
    pub strings: usize,
    /// The modes, layer by layer: `strings` layers of `partials` modes, then `strings` of `low`.
    /// Each mode's frequency, in hertz; its fall, in nepers a second; how a force drives it,
    /// before the hammer's place is known; and how much of it is in the partial's swing.
    hertz: Box<[f64]>,
    fall: Box<[f32]>,
    drive: Box<[[f32; 2]]>,
    heard: Box<[[f32; 2]]>,
    /// For each partial, the force the plate is given for each metre of its swing, in newtons:
    /// the strings' force on the bridge, by how much of it the bridge passes on.
    bridge: Box<[f32]>,
    /// How much of the strings' force the bridge passes to the plate (`Design::reach`).
    pub reach: f32,
    /// The modes along the string: how many, each one's frequency and fall, and the lowest's
    /// frequency over the note's.
    pub along: usize,
}

/// A draw from -1 to 1, by SplitMix64 from `state`.
fn draw(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

impl NoteModes {
    /// Where layer `layer`'s modes are in the lists.
    fn layer(&self, layer: usize) -> std::ops::Range<usize> {
        if layer < self.strings {
            layer * self.partials..(layer + 1) * self.partials
        } else {
            let from = self.strings * self.partials + (layer - self.strings) * self.low;
            from..from + self.low
        }
    }

    /// How many layers: the strings, and as many again where any partial moves across.
    fn layers(&self) -> usize {
        if self.low > 0 { 2 * self.strings } else { self.strings }
    }

    /// How many modes in all.
    pub fn modes(&self) -> usize {
        self.strings * (self.partials + self.low)
    }

    /// Partial `n`'s modes, n from 0, each as its frequency in hertz and its fall in nepers a
    /// second: for the tests and the surveys.
    pub fn partial(&self, n: usize) -> Vec<(f64, f64)> {
        (0..self.layers())
            .filter(|&layer| layer < self.strings || n < self.low)
            .map(|layer| {
                let at = self.layer(layer).start + n;
                (self.hertz[at], f64::from(self.fall[at]))
            })
            .collect()
    }

    /// Key `number`'s modes, its strings ending on `board` at the key's place on the bridge. It
    /// allocates and takes some hundred microseconds: not for the audio thread.
    pub fn new(number: u8, key: &Key, board: &Board, making: &Making) -> Self {
        let strings = key.strings.clamp(1, MOST_STRINGS);
        let mut partials = 0;
        while partials < MOST_PARTIALS && key.hertz * key.ratio(partials + 1) < making.top {
            partials += 1;
        }
        let partials = partials.max(1);
        let low = partials.min(MOST_LOW);
        // How much of the strings' force the bridge passes to the plate under this key.
        let reach = board.design.reach(f64::from(number));
        let mut random = making.seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ (u64::from(number) << 32);
        // The strings' tunings about the note, the outer two either side and the third between;
        // one string is in tune with itself.
        let cents = making.detune.clamp(0.0, 50.0);
        let mut detunes = [0.0f64; MOST_STRINGS];
        for (string, detune) in detunes.iter_mut().enumerate().take(strings) {
            let side = match (strings, string) {
                (1, _) => 0.0,
                (_, 0) => -1.0,
                (_, 1) => 1.0,
                _ => 0.3,
            };
            *detune = side * cents * (0.6 + 0.4 * draw(&mut random).abs()) / 1200.0 * std::f64::consts::LN_2;
        }
        // How far apart a string's two ways are, how the hammer's force is shared, how much of
        // it goes across, and how the bridge leans, each by a draw.
        let split: [f64; MOST_STRINGS] = std::array::from_fn(|_| 3e-4 * draw(&mut random));
        let uneven = if making.uneven.is_finite() { making.uneven.clamp(0.0, 10.0) } else { 1.0 };
        let share: [f64; MOST_STRINGS] = std::array::from_fn(|_| 1.0 + (0.08 * uneven).min(0.9) * draw(&mut random));
        let slant: [f64; MOST_STRINGS] = std::array::from_fn(|_| (0.08 * uneven).min(0.9) * draw(&mut random));
        // Never so little that the bridge's lean could give back more than it takes.
        let across = if making.across.is_finite() { making.across.clamp(LEAN * LEAN + 0.01, 1.0) } else { ACROSS };
        let lean = LEAN * (0.3 + 0.7 * draw(&mut random).abs()) * if draw(&mut random) < 0.0 { -1.0 } else { 1.0 };
        let count = strings * (partials + low);
        let mut note = Self {
            key: *key,
            partials,
            low,
            strings,
            hertz: vec![0.0; count].into_boxed_slice(),
            fall: vec![0.0; count].into_boxed_slice(),
            drive: vec![[0.0; 2]; count].into_boxed_slice(),
            heard: vec![[0.0; 2]; count].into_boxed_slice(),
            bridge: vec![0.0; partials].into_boxed_slice(),
            reach: reach as f32,
            along: 0,
        };
        let mode_mass = key.mass * key.length / 2.0;
        for n in 0..partials {
            let number_n = (n + 1) as f64;
            let centre = TAU * key.hertz * key.ratio(n + 1);
            let admittance = board.seen(f64::from(number), centre / TAU);
            let coupling = admittance.scale(2.0 * key.hertz * key.impedance);
            let ways = if n < low { 2 } else { 1 };
            let size = strings * ways;
            // Worked about the partial's own frequency, so that what tells the strings apart is
            // not lost beside it.
            let mut solved = None;
            for attempt in 0..8 {
                let mut matrix = eigen::NOTHING;
                let nudge = 1.0 + 0.05 * attempt as f64;
                for string in 0..strings {
                    for way in 0..ways {
                        let at = string * ways + way;
                        let off = centre * (detunes[string] * nudge + if way == 1 { split[string] * nudge } else { 0.0 })
                            + 0.01 * attempt as f64 * at as f64;
                        let w = centre + off;
                        let loss = key.loss + key.top_loss * w * w;
                        matrix[at][at] = Complex::new(-loss, off);
                        for other in 0..strings {
                            for other_way in 0..ways {
                                let to = other * ways + other_way;
                                let bridge = match (way, other_way) {
                                    (0, 0) => 1.0,
                                    (1, 1) => across,
                                    _ => lean,
                                };
                                matrix[at][to] = matrix[at][to] - coupling.scale(bridge);
                            }
                        }
                    }
                }
                if let Some(found) = eigen::symmetric(&matrix, size) {
                    solved = Some(found);
                    break;
                }
            }
            // Never seen, but not left to chance: the strings as if nothing joined them.
            let solved = solved.unwrap_or_else(|| {
                let mut alone = eigen::Eigen { values: [Complex::ZERO; eigen::MOST], vectors: eigen::NOTHING };
                for at in 0..size {
                    let string = at / ways;
                    let off = centre * detunes[string];
                    alone.values[at] = Complex::new(-(key.loss + key.top_loss * centre * centre), off)
                        - coupling.scale(if at % ways == 0 { 1.0 } else { across });
                    alone.vectors[at][at] = Complex::ONE;
                }
                alone
            });
            // The quickest to fall first, so that the layers every partial has hold the modes
            // the bridge takes, which are the ones heard most.
            let mut order: Vec<usize> = (0..size).collect();
            order.sort_by(|&a, &b| solved.values[a].re.total_cmp(&solved.values[b].re));
            for (layer, &j) in order.iter().enumerate() {
                let at = note.layer(layer).start + n;
                let lambda = solved.values[j];
                note.hertz[at] = (centre + lambda.im) / TAU;
                // What the bridge gives back is never more than the strings lose.
                note.fall[at] = (-lambda.re).max(0.5 * key.loss) as f32;
                let (mut driven, mut heard) = (Complex::ZERO, Complex::ZERO);
                for string in 0..strings {
                    let toward = solved.vectors[string * ways][j];
                    let across = if ways == 2 { solved.vectors[string * ways + 1][j] } else { Complex::ZERO };
                    driven = driven + toward.scale(share[string]) + across.scale(slant[string]);
                    heard = heard + toward + across.scale(lean);
                }
                let driven = driven.scale(1.0 / (mode_mass * centre));
                let heard = heard.scale(1.0 / strings as f64);
                note.drive[at] = [driven.re as f32, driven.im as f32];
                note.heard[at] = [heard.re as f32, heard.im as f32];
            }
            let sign = if n % 2 == 0 { -1.0 } else { 1.0 };
            note.bridge[n] = (sign * number_n * PI * key.tension / key.length * strings as f64 * reach) as f32;
        }
        // Tuned as a tuner tunes: by what is heard. The bridge moves the first partial a little,
        // so the whole note is moved back by as much, the first partial's modes being weighed by
        // how much of each a blow gives the bridge.
        let (mut weighed, mut weight) = (0.0, 0.0);
        for layer in 0..note.layers() {
            let at = note.layer(layer).start;
            let (d, h) = (note.drive[at], note.heard[at]);
            let size = f64::from((d[0] * d[0] + d[1] * d[1]).sqrt() * (h[0] * h[0] + h[1] * h[1]).sqrt());
            weighed += size * note.hertz[at];
            weight += size;
        }
        if weight > 0.0 && weighed > 0.0 {
            let by = key.hertz * weight / weighed;
            for hertz in note.hertz.iter_mut() {
                *hertz *= by;
            }
        }
        // The modes along the string that can be heard.
        while note.along < MOST_ALONG && key.longitudinal * ((note.along + 1) as f64) < making.top {
            note.along += 1;
        }
        note
    }
}

/// What a voice gives each sample, in newtons: the strings' force on the bridge toward the
/// board and their force along themselves, each as the bridge passes it to the plate
/// (`Design::reach`), and the hammer's force on all the strings.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Forces {
    pub bridge: f32,
    pub along: f32,
    pub hammer: f32,
}

/// A blow, as a voice is given it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    /// How fast the hammer meets the strings, in metres a second.
    pub speed: f32,
    /// The felt's stiffness as so many times the scale's.
    pub hardness: f32,
    /// The hammer's mass as so many times the scale's.
    pub mass: f32,
    /// The felt's exponent as so many times the scale's: how much it hardens as it is pressed,
    /// and so how much brighter a hard blow is than a soft one. The felt is kept as stiff as it
    /// was at half a millimetre of compression, a moderate blow's.
    pub exponent: f32,
    /// Where the hammer strikes as so many times the scale's place.
    pub strike: f32,
    /// How long the strings ring as so many times what the scale and the board give.
    pub sustain: f32,
    /// The note's pitch over the key's own tuning.
    pub ratio: f32,
}

/// One note sounding: its modes, and the hammer while it is near the strings.
pub struct Voice {
    rate: f64,
    /// How many partials and how many low ones are below half the rate, of the note last struck.
    partials: usize,
    low: usize,
    strings: usize,
    /// Each mode as it rings, how it turns in a sample, and what it keeps of itself.
    re: Box<[f32]>,
    im: Box<[f32]>,
    c: Box<[f32]>,
    s: Box<[f32]>,
    kept: Box<[f32]>,
    /// What a newton of the hammer's force adds to each mode by the next sample.
    kick: Box<[[f32; 2]]>,
    /// Each partial's swing, and how far it moves where the hammer strikes.
    swing: Box<[f32]>,
    shape: Box<[f32]>,
    /// The hammer: whether it is still near the strings, where it is and how fast, in metres and
    /// metres a second, its mass and felt, and the force it last gave.
    striking: bool,
    hammer_at: f64,
    hammer_speed: f64,
    hammer_mass: f64,
    felt: f64,
    exponent: f64,
    force: f64,
    /// What a newton moves the strings where the hammer strikes, and the hammer, in a sample.
    yields: f64,
    /// The modes along the string, each a complex number, with how each turns and is driven.
    along: [[f32; 2]; MOST_ALONG],
    along_turn: [[f32; 2]; MOST_ALONG],
    along_count: usize,
    /// How many partials stretch the string; the stretch's force for each square metre of
    /// swing; a mode along's drive for each newton, its force on the bridge for each metre, and
    /// what it does at once for each newton; and the force that drives it for each square metre.
    stretching: usize,
    stretch: f32,
    along_drive: [f32; MOST_ALONG],
    along_bridge: [f32; MOST_ALONG],
    along_static: [f32; MOST_ALONG],
    along_force: [f32; MOST_ALONG],
    /// The high pass on the pull along the string ([`ROCKS_FROM`]): the last sample in and out,
    /// and its pole.
    rocked: [f32; 2],
    rocks: f32,
    /// The key the modes are of, or none.
    key: Option<u8>,
    ratio: f32,
}

impl Voice {
    /// How much memory a voice takes beyond itself, in bytes.
    pub fn memory() -> usize {
        MOST_MODES * (5 * size_of::<f32>() + size_of::<[f32; 2]>()) + 2 * MOST_PARTIALS * size_of::<f32>()
    }

    /// A voice at rest. It allocates: not for the audio thread.
    pub fn new(rate: f64) -> Self {
        let modes = || vec![0.0f32; MOST_MODES].into_boxed_slice();
        Self {
            rate,
            partials: 0,
            low: 0,
            strings: 1,
            re: modes(),
            im: modes(),
            c: modes(),
            s: modes(),
            kept: modes(),
            kick: vec![[0.0; 2]; MOST_MODES].into_boxed_slice(),
            swing: vec![0.0; MOST_PARTIALS].into_boxed_slice(),
            shape: vec![0.0; MOST_PARTIALS].into_boxed_slice(),
            striking: false,
            hammer_at: 0.0,
            hammer_speed: 0.0,
            hammer_mass: 1.0,
            felt: 0.0,
            exponent: 2.5,
            force: 0.0,
            yields: 0.0,
            along: [[0.0; 2]; MOST_ALONG],
            along_turn: [[0.0; 2]; MOST_ALONG],
            along_count: 0,
            stretching: 0,
            stretch: 0.0,
            along_drive: [0.0; MOST_ALONG],
            along_bridge: [0.0; MOST_ALONG],
            along_static: [0.0; MOST_ALONG],
            along_force: [0.0; MOST_ALONG],
            rocked: [0.0; 2],
            rocks: libm::exp(-TAU * ROCKS_FROM / rate) as f32,
            key: None,
            ratio: 1.0,
        }
    }

    /// Stills the strings and takes the hammer away.
    pub fn clear(&mut self) {
        self.re.fill(0.0);
        self.im.fill(0.0);
        self.along = [[0.0; 2]; MOST_ALONG];
        self.rocked = [0.0; 2];
        self.striking = false;
        self.force = 0.0;
        self.key = None;
    }

    /// Whether the hammer is still near the strings.
    pub fn striking(&self) -> bool {
        self.striking
    }

    /// Where layer `layer`'s modes are in the voice's lists, which are laid out as the note's
    /// with every layer at its full length.
    fn layer(note: &NoteModes, layer: usize) -> usize {
        note.layer(layer).start
    }

    /// Tunes every mode of `note` for a pitch `ratio` times the key's and a `sustain` times as
    /// long, each mode keeping what the dampers have left it (`damped`, or nothing damped).
    fn tune(&mut self, note: &NoteModes, ratio: f32, sustain: f32) {
        let ratio = if ratio.is_finite() { f64::from(ratio).clamp(0.01, 100.0) } else { 1.0 };
        let sustain = if sustain.is_finite() { f64::from(sustain).clamp(0.01, 100.0) } else { 1.0 };
        let per_rate = 1.0 / self.rate;
        // The partials below 0.45 of the rate, which are the first so many.
        let mut partials = 0;
        while partials < note.partials && note.key.hertz * note.key.ratio(partials + 1) * ratio < 0.45 * self.rate {
            partials += 1;
        }
        self.partials = partials;
        self.low = note.low.min(partials);
        self.strings = note.strings;
        const NEPERS_AS_OCTAVES: f64 = std::f64::consts::LOG2_E;
        for layer in 0..note.layers() {
            let from = Self::layer(note, layer);
            let count = if layer < note.strings { self.partials } else { self.low };
            for n in 0..count {
                let at = from + n;
                let kept = exp2(-f64::from(note.fall[at]) / sustain * per_rate * NEPERS_AS_OCTAVES) as f32;
                let phase = step_of(note.hertz[at] * ratio * per_rate);
                self.kept[at] = kept;
                self.c[at] = kept * sin_of_phase(phase.wrapping_add(1 << 62));
                self.s[at] = kept * sin_of_phase(phase);
            }
        }
        self.ratio = ratio as f32;
    }

    /// Moves the pitch to `ratio` times the key's while the note rings, every mode keeping its
    /// decay and what the dampers have done.
    pub fn bend(&mut self, note: &NoteModes, ratio: f32) {
        if ratio.to_bits() == self.ratio.to_bits() || !ratio.is_finite() {
            return;
        }
        let ratio64 = f64::from(ratio).clamp(0.01, 100.0);
        let per_rate = 1.0 / self.rate;
        for layer in 0..note.layers() {
            let from = Self::layer(note, layer);
            let count = if layer < note.strings { self.partials } else { self.low };
            for n in 0..count {
                let at = from + n;
                let cycles = note.hertz[at] * ratio64 * per_rate;
                // A mode bent past half the rate is still.
                let kept = if cycles < 0.49 { self.kept[at] } else { 0.0 };
                let phase = step_of(cycles);
                self.c[at] = kept * sin_of_phase(phase.wrapping_add(1 << 62));
                self.s[at] = kept * sin_of_phase(phase);
            }
        }
        self.ratio = ratio;
    }

    /// Throws the hammer at the strings of key `number`, whose modes are `note`. A voice still
    /// ringing with that key's strings keeps them as they move, and the hammer meets them so;
    /// with another key's, they are stilled first.
    pub fn strike(&mut self, number: u8, note: &NoteModes, blow: &Blow) {
        if self.key != Some(number) {
            self.clear();
            self.key = Some(number);
        }
        self.tune(note, blow.ratio, blow.sustain);
        let key = &note.key;
        let finite = |x: f32, otherwise: f64| if x.is_finite() { f64::from(x) } else { otherwise };
        // The hammer's place, never at an end or past the middle.
        let strike = (key.strike * finite(blow.strike, 1.0)).clamp(0.01, 0.5);
        for n in 0..self.partials {
            self.shape[n] = sin_of_phase(offset_of(((n + 1) as f64 * strike * 0.5) as f32));
        }
        // What a newton on each string, for a sample, has added to each mode a sample on: the
        // drive, by the hammer's place, turned as the mode turns.
        let step = 1.0 / self.rate;
        let mut yields = 0.0f64;
        for layer in 0..note.layers() {
            let from = Self::layer(note, layer);
            let count = if layer < note.strings { self.partials } else { self.low };
            for n in 0..count {
                let at = from + n;
                let shape = f64::from(self.shape[n]) * step;
                let (dr, di) = (f64::from(note.drive[at][0]) * shape, f64::from(note.drive[at][1]) * shape);
                let (c, s) = (f64::from(self.c[at]), f64::from(self.s[at]));
                let (kr, ki) = (c * dr - s * di, s * dr + c * di);
                self.kick[at] = [kr as f32, ki as f32];
                // Im(heard * kick), by the hammer's place: what a newton moves the strings there.
                yields +=
                    f64::from(self.shape[n]) * (f64::from(note.heard[at][0]) * ki + f64::from(note.heard[at][1]) * kr);
            }
        }
        self.hammer_mass = key.hammer_mass * finite(blow.mass, 1.0).clamp(0.05, 20.0);
        self.exponent = (key.exponent * finite(blow.exponent, 1.0)).clamp(1.0, 6.0);
        // force = K c^p: with another p, K is what gives the same force at half a millimetre.
        let same_at = libm::pow(0.0005, key.exponent - self.exponent);
        self.felt = key.felt * same_at * finite(blow.hardness, 1.0).clamp(1e-3, 1e3);
        self.yields = yields.max(0.0) + step * step / self.hammer_mass;
        // The hammer starts touching the strings as they are, moving at its speed.
        self.swings(note);
        self.hammer_at = f64::from(self.felt_at());
        self.hammer_speed = finite(blow.speed, 0.0).clamp(0.0, 20.0);
        self.striking = self.hammer_speed > 0.0;
        self.force = 0.0;
        // Along the string.
        self.stretching = self.partials.min(MOST_STRETCHING);
        while self.stretching > 0
            && key.hertz * key.ratio(self.stretching) * f64::from(self.ratio) > 0.25 * self.rate
        {
            self.stretching -= 1;
        }
        let length_squared = key.length * key.length;
        let passed = note.strings as f64 * f64::from(note.reach);
        self.stretch = (key.along * PI * PI / (4.0 * length_squared) * passed) as f32;
        self.along_count = 0;
        let along_mass = key.mass * key.length / 2.0;
        for k in 0..note.along {
            let number_k = (k + 1) as f64;
            let hertz = key.longitudinal * number_k;
            let cycles = hertz * step;
            if cycles >= 0.45 {
                break;
            }
            let w = TAU * hertz;
            let kept = exp2(-(w / (2.0 * ALONG_Q)) * step * std::f64::consts::LOG2_E);
            let phase = step_of(cycles);
            self.along_turn[k] = [
                (kept * f64::from(sin_of_phase(phase.wrapping_add(1 << 62)))) as f32,
                (kept * f64::from(sin_of_phase(phase))) as f32,
            ];
            self.along_force[k] = (-key.along * number_k * PI.powi(3) / (4.0 * length_squared)) as f32;
            self.along_drive[k] = (step / (along_mass * w)) as f32;
            let sign = if k % 2 == 0 { -1.0 } else { 1.0 };
            let to_bridge = key.along * PI / key.length * sign * number_k * passed;
            self.along_bridge[k] = to_bridge as f32;
            // What the mode does for a steady force, as it is run: its drive by s / ((1 - c)^2 +
            // s^2), which is 2 L / (k^2 pi^2 E S) but for the sampling, so that the two cancel
            // exactly where nothing moves.
            let [c, s] = self.along_turn[k].map(f64::from);
            let steady = f64::from(self.along_drive[k]) * s / ((1.0 - c) * (1.0 - c) + s * s);
            self.along_static[k] = (to_bridge * steady) as f32;
            self.along_count = k + 1;
        }
    }

    /// Lets the dampers fall on the strings of `note`: every partial falls 60 dB in `seconds`
    /// where the felt, at `point` along the string and `width` of its length wide, finds it
    /// moving, and rings on where it does not:
    ///
    /// ```text
    /// damped(n) = 1 - cos(2 pi n point) * sin(pi n width) / (pi n width)
    /// ```
    ///
    /// which is 1 on average and nothing for a partial with a still point under a narrow felt.
    pub fn damp(&mut self, note: &NoteModes, seconds: f32, point: f32, width: f32) {
        let seconds = if seconds.is_finite() { f64::from(seconds).clamp(0.001, 100.0) } else { 0.1 };
        let per_sample = 6.907_755 / (seconds * self.rate) * std::f64::consts::LOG2_E;
        for n in 0..self.partials {
            let number = (n + 1) as f32;
            let across = (std::f32::consts::PI * number * width.clamp(1e-4, 0.5)).min(std::f32::consts::PI);
            let sinc = sin_of_phase(offset_of(across / std::f32::consts::TAU)) / across;
            let cosine = sin_of_phase(offset_of(number * point).wrapping_add(1 << 62));
            let damped = f64::from((1.0 - cosine * sinc).max(0.0));
            let by = exp2(-per_sample * damped) as f32;
            for layer in 0..note.layers() {
                if layer >= note.strings && n >= self.low {
                    continue;
                }
                let at = Self::layer(note, layer) + n;
                self.kept[at] *= by;
                self.c[at] *= by;
                self.s[at] *= by;
            }
        }
    }

    /// Each partial's swing as the modes stand.
    #[inline]
    fn swings(&mut self, note: &NoteModes) {
        let (partials, low) = (self.partials, self.low);
        self.swing[..partials].fill(0.0);
        for layer in 0..note.layers() {
            let from = Self::layer(note, layer);
            let count = if layer < note.strings { partials } else { low };
            let (re, im) = (&self.re[from..from + count], &self.im[from..from + count]);
            let heard = &note.heard[from..from + count];
            for (((swing, re), im), heard) in self.swing[..count].iter_mut().zip(re).zip(im).zip(heard) {
                *swing += heard[0] * im + heard[1] * re;
            }
        }
    }

    /// How far the strings are moved where the hammer strikes, from the swings.
    #[inline]
    fn felt_at(&self) -> f32 {
        let mut sums = [0.0f32; 4];
        for (k, (swing, shape)) in self.swing[..self.partials].iter().zip(&self.shape[..self.partials]).enumerate() {
            sums[k % 4] += swing * shape;
        }
        (sums[0] + sums[1]) + (sums[2] + sums[3])
    }

    /// Turns every mode a sample on.
    #[inline]
    fn turn(&mut self, note: &NoteModes) {
        for layer in 0..note.layers() {
            let from = Self::layer(note, layer);
            let count = if layer < note.strings { self.partials } else { self.low };
            let (re, im) = (&mut self.re[from..from + count], &mut self.im[from..from + count]);
            let (c, s) = (&self.c[from..from + count], &self.s[from..from + count]);
            for (((re, im), c), s) in re.iter_mut().zip(im.iter_mut()).zip(c).zip(s) {
                let (r, i) = (*re, *im);
                *re = c * r - s * i;
                *im = s * r + c * i;
            }
        }
    }

    /// The force the felt gives, in newtons on each string, for a compression now of `now`
    /// metres and one a sample on of `next` were it to give nothing: the root of
    ///
    /// ```text
    /// F = K * max(0, (now + next - yields * F) / 2)^p
    /// ```
    ///
    /// which has one, between nothing and where the compression comes to nothing, found by
    /// Newton's method from the last force and by halving wherever that would leave the bounds.
    fn felt_force(&self, now: f64, next: f64) -> f64 {
        let both = now + next;
        if both <= 0.0 || self.felt <= 0.0 {
            return 0.0;
        }
        let (mut low, mut high) = (0.0f64, both / self.yields);
        let mut force = self.force.clamp(low, high);
        for _ in 0..40 {
            let pressed = 0.5 * (both - self.yields * force);
            let given = self.felt * libm::pow(pressed.max(0.0), self.exponent);
            let off = force - given;
            if off > 0.0 {
                high = force;
            } else {
                low = force;
            }
            if (high - low) <= 1e-9 * high.max(1e-12) {
                break;
            }
            // d(off)/dF = 1 + K p pressed^(p - 1) * yields / 2, never under 1.
            let slope = 1.0 + self.felt * self.exponent * libm::pow(pressed.max(0.0), self.exponent - 1.0) * 0.5 * self.yields;
            let stepped = force - off / slope;
            force = if stepped > low && stepped < high { stepped } else { 0.5 * (low + high) };
        }
        force.min(5000.0)
    }

    /// The next sample of the voice playing `note`, which must be the note it was last struck
    /// with.
    #[inline]
    pub fn next(&mut self, note: &NoteModes) -> Forces {
        self.swings(note);
        let partials = self.partials;
        // The bridge, from the swings as they stand.
        let mut sums = [0.0f32; 4];
        for (k, (swing, bridge)) in self.swing[..partials].iter().zip(&note.bridge[..partials]).enumerate() {
            sums[k % 4] += swing * bridge;
        }
        let bridge = (sums[0] + sums[1]) + (sums[2] + sums[3]);
        // The pull along the strings, as the rocking bridge passes it on: y = pole * (y' + x - x').
        let pull = self.along();
        let along = self.rocks * (self.rocked[1] + pull - self.rocked[0]);
        self.rocked = [pull, if along.abs() < 1e-20 { 0.0 } else { along }];
        // The hammer: the strings are turned first, so that the felt is pressed by where they
        // would be a sample on, and the force that makes it so is given to both.
        let mut hammer = 0.0;
        if self.striking {
            let now = self.hammer_at - f64::from(self.felt_at());
            self.turn(note);
            self.swings(note);
            let step = 1.0 / self.rate;
            let next = self.hammer_at + self.hammer_speed * step - f64::from(self.felt_at());
            let force = self.felt_force(now, next);
            self.force = force;
            self.hammer_speed -= force / self.hammer_mass * step;
            self.hammer_at += self.hammer_speed * step;
            if force > 0.0 {
                let given = force as f32;
                for layer in 0..note.layers() {
                    let from = Self::layer(note, layer);
                    let count = if layer < note.strings { partials } else { self.low };
                    let (re, im) = (&mut self.re[from..from + count], &mut self.im[from..from + count]);
                    for ((re, im), kick) in re.iter_mut().zip(im.iter_mut()).zip(&self.kick[from..from + count]) {
                        *re += kick[0] * given;
                        *im += kick[1] * given;
                    }
                }
            }
            hammer = (force * note.strings as f64) as f32;
            // Gone for good once it has fallen half a centimetre back from where the strings rest,
            // or is something no hammer is.
            if (force == 0.0 && self.hammer_speed < 0.0 && self.hammer_at < -0.005)
                || !self.hammer_at.is_finite()
                || !self.hammer_speed.is_finite()
            {
                self.striking = false;
                self.force = 0.0;
            }
        } else {
            self.turn(note);
        }
        Forces { bridge, along, hammer }
    }

    /// The strings' force along themselves, from the swings as they stand, and the modes along
    /// the string moved a sample on.
    #[inline]
    fn along(&mut self) -> f32 {
        let count = self.stretching;
        if count == 0 {
            return 0.0;
        }
        let swing = &self.swing[..count];
        // The swings by their numbers, n y_n, of which everything here is made.
        let mut numbered = [0.0f32; MOST_STRETCHING];
        for (n, (out, swing)) in numbered.iter_mut().zip(swing).enumerate() {
            *out = (n + 1) as f32 * swing;
        }
        let numbered = &numbered[..count];
        let mut squares = 0.0f32;
        for value in numbered {
            squares += value * value;
        }
        let mut force = self.stretch * squares;
        if self.along_count > 0 && squares > 1e-16 {
            let (mut odd, mut even) = (0.0f32, 0.0f32);
            for n in 0..count.saturating_sub(1) {
                odd += numbered[n] * numbered[n + 1];
            }
            for n in 0..count.saturating_sub(2) {
                even += numbered[n] * numbered[n + 2];
            }
            for k in 0..self.along_count {
                let driven = self.along_force[k] * if k % 2 == 0 { odd } else { even };
                let [c, s] = self.along_turn[k];
                let [re, im] = self.along[k];
                // Driven as a string's mode is, and heard a sample on.
                let re = re + self.along_drive[k] * driven;
                self.along[k] = [c * re - s * im, s * re + c * im];
                force += self.along_bridge[k] * self.along[k][1] - self.along_static[k] * driven;
            }
        } else if self.along_count > 0 {
            // Nothing drives them: they ring out, and are put at rest once far below hearing.
            for k in 0..self.along_count {
                let [c, s] = self.along_turn[k];
                let [re, im] = self.along[k];
                self.along[k] = [c * re - s * im, s * re + c * im];
                force += self.along_bridge[k] * self.along[k][1];
            }
        }
        force
    }

    /// The square of the modes' size as they stand: how much the strings still move.
    pub fn size(&self, note: &NoteModes) -> f32 {
        let mut sum = 0.0f32;
        for layer in 0..note.layers() {
            let from = Self::layer(note, layer);
            let count = if layer < note.strings { self.partials } else { self.low };
            for at in from..from + count {
                sum += self.re[at] * self.re[at] + self.im[at] * self.im[at];
            }
        }
        sum
    }
}
