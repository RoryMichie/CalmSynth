//! Pocket Verbs, Airwindows' six reverbs in one, ported from Surge's copy
//! (libs/airwindows/src/PocketVerbs.h, PocketVerbs.cpp, PocketVerbsProc.cpp; MIT, Chris Johnson).
//!
//! Each reverb is a network of 26 allpass filters per channel, A to Z, each followed by a short
//! average of its last two or three outputs, which darkens it a little. Chamber and Zarathustra
//! run all 26 in series, the later ones drawing on the first one's history as well as their own;
//! Spring, Tiled, and Stretch run them in series too, with different averages; Room runs them in
//! parallel, each fed the dry sound, and sums them. Each allpass is the plain golden-ratio one:
//!
//! ```text
//! constallpass = 0.618033988749894848204586
//! x -= line[the place before p] * constallpass;  line[p] = x;  x *= constallpass
//! step p back (wrapping at the line's length);    x += line[p]
//! ```
//!
//! Before the network the sound is driven into a sine (`sin(|x| gain)` with its sign), and after
//! it the sine is undone by its own series (`x -= 1 - cos(|x|)` with its sign, then `/ gain`), the
//! plugin's "console" trick, so that loud sound saturates gently as it enters the reverb.
//!
//! ```text
//! verbtype = (int)(type * 5.999) + 1          1 Chamber .. 6 Zarathustra
//! roomsize = 1.9 size^2 + 0.1                 each line's length is (int)(its most * roomsize),
//!                                             pushed up to a "primeish" length, held at its most
//! release = 0.00008 gate^3                    per sample; 0 turns the gate off
//! peak = max(peak - release, 2 |x|), at most 1, in each channel
//! gain = 0.5 + mix / 2
//! wetness = mix * peak;  out = dry (1 - wetness) + reverb wetness
//! ```
//!
//! So the gate is the mix following the input: with gate up, the reverb falls away as soon as
//! the sound it is fed gets quieter, faster the higher gate is. The longest line (A) holds 7573
//! samples at the most, whatever the sample rate: the reverb's size is in samples, not seconds,
//! as the plugin has it, and roomsize past 1 (size past about 0.69) holds every line at its most.
//!
//! When size changes, the plugin works out one line's new length per call of `processReplacing`
//! (every 4 samples in Surge), from Z to A, clearing the rest of that line past where it is, so a
//! change of size takes 26 calls to settle; so does this port. Room's sum uses `wetness`, which
//! the plugin sets to the mix at the start of each call and to the mix times the right channel's
//! peak after each sample, so it is kept between samples here as the plugin keeps it.
//!
//! The twelve bodies of the reverbs (six types, two channels) were transcribed from the plugin
//! by a script, statement for statement, with each run of seven statements that is exactly the
//! allpass above made a call of [`allpass`]; the irregularities of the plugin (the averages that
//! reach into another filter's history) are kept as they are.
//!
//! Where it differs from the plugin: its arrays are cleared whole, where the plugin's constructor
//! clears all but the last sample of each line and the first six of each seven-sample history
//! (the seventh, which the reverbs write before they read, it leaves as it finds it). The
//! plugin's random state (`fpd`) is never used by its `processReplacing`, so it is left out.
//!
//! Tested here (fully dry it is the sound itself; a click comes back as a tail in every type; the
//! lengths are the plugin's "primeish" ones) and with every Airwindows kind in
//! testing/tests/airwindows.rs.

use super::{Effect, Info, Parameter};

/// The lengths of the plugin's lines, A to Z (each channel has an `a` and an `o` line of each).
const SIZES: [usize; 26] = [
    15150, 14618, 14358, 13818, 13562, 13046, 11966, 11130, 10598, 9810, 9522, 8982, 8786, 8462, 8310, 7982, 7322,
    6818, 6506, 6002, 5838, 5502, 5010, 4850, 4296, 4180,
];

/// The most each line's delay may be, A to Z: the constructor's `maxdelayA` and on.
const MAXDELAY: [i32; 26] = [
    7573, 7307, 7177, 6907, 6779, 6521, 5981, 5563, 5297, 4903, 4759, 4489, 4391, 4229, 4153, 3989, 3659, 3407, 3251,
    2999, 2917, 2749, 2503, 2423, 2146, 2088,
];

/// The allpass filters' coefficient, the golden ratio's inverse.
const CONSTALLPASS: f64 = 0.618033988749894848204586;

const TYPES: &[&str] = &["chamber", "spring", "tiled", "room", "stretch", "zarathustra"];

pub const INFO: Info = Info {
    key: "pocket verbs",
    name: "Pocket Verbs",
    title: "Pocket Verbs",
    category: "airwindows/ambience",
    order: 250,
    about: "Airwindows' Pocket Verbs, as Surge XT carries it: six small, dense reverbs built from chains of allpass filters, from a chamber and a spring to a smooth, stretched smear and the endless Zarathustra, with a gate that lets the reverb fall away when the sound stops. It is for putting a sound in a space cheaply and characterfully, or, with the gate, for gated reverb on drums.",
    parameters: &[
        Parameter::choice(
            "type",
            0,
            TYPES,
            "Which reverb: chamber, spring, tiled, room, stretch (a smooth, unreal smear), or zarathustra (a space that rings on and on).",
        ),
        Parameter::plain(
            "size",
            0.5,
            "How long the reverb's lines are, from 0, small, to 1; past about 0.69 every line is at its longest. A change takes a moment to settle.",
        ),
        Parameter::plain(
            "gate",
            0.0,
            "How fast the reverb falls away when the sound gets quieter, from 0, never (no gate), to 1, at once.",
        ),
        Parameter::plain(
            "mix",
            0.5,
            "How much of the reverb is heard against the sound, from 0, dry, to 1, all reverb; it also drives the reverb harder.",
        ),
    ],
    flush_denormals: false,
    make: |_| Box::new(PocketVerbs::new()),
    memory: |_| size_of::<PocketVerbs>() + 4 * SIZES.iter().sum::<usize>() * size_of::<f64>(),
};

// The lines' letters, as indices into the arrays below.
const A: usize = 0;
const B: usize = 1;
const C: usize = 2;
const D: usize = 3;
const E: usize = 4;
const F: usize = 5;
const G: usize = 6;
const H: usize = 7;
const I: usize = 8;
const J: usize = 9;
const K: usize = 10;
const L: usize = 11;
const M: usize = 12;
const N: usize = 13;
const O: usize = 14;
const P: usize = 15;
const Q: usize = 16;
const R: usize = 17;
const S: usize = 18;
const T: usize = 19;
const U: usize = 20;
const V: usize = 21;
const W: usize = 22;
const X: usize = 23;
const Y: usize = 24;
const Z: usize = 25;

/// The plugin's state, in its names: `a_l[A]` is its `aAL`, `alp_l[A]` its `alpAL`, `d_l[A]` its
/// `dAL`, `delay[A]` its `delayA`, and so on.
pub struct PocketVerbs {
    a: f32,
    b: f32,
    c: f32,
    d: f32,
    d_l: [[f64; 7]; 26],
    d_r: [[f64; 7]; 26],
    a_l: [Box<[f64]>; 26],
    o_l: [Box<[f64]>; 26],
    a_r: [Box<[f64]>; 26],
    o_r: [Box<[f64]>; 26],
    alp_l: [i32; 26],
    out_l: [i32; 26],
    alp_r: [i32; 26],
    out_r: [i32; 26],
    delay: [i32; 26],
    saved_roomsize: f64,
    countdown: i32,
    peak_l: f64,
    peak_r: f64,
    // What `begin` works out for the loop, and `wetness`, which the loop changes.
    verbtype: i32,
    release: f64,
    wetnesstarget: f64,
    dryness: f64,
    wetness: f64,
    gain: f64,
}

/// One allpass filter, as the plugin writes it out 624 times:
///
/// ```text
/// allpasstemp = p - 1; if (allpasstemp < 0 || allpasstemp > delay) allpasstemp = delay;
/// x -= line[allpasstemp] * constallpass; line[p] = x; x *= constallpass;
/// p--; if (p < 0 || p > delay) p = delay;
/// x += line[p];
/// ```
#[inline(always)]
fn allpass(line: &mut [f64], p: &mut i32, delay: i32, mut x: f64) -> f64 {
    let mut allpasstemp = *p - 1;
    if allpasstemp < 0 || allpasstemp > delay {
        allpasstemp = delay;
    }
    x -= line[allpasstemp as usize] * CONSTALLPASS;
    line[*p as usize] = x;
    x *= CONSTALLPASS;
    *p -= 1;
    if *p < 0 || *p > delay {
        *p = delay;
    }
    x += line[*p as usize];
    x
}

/// A line's length for `roomsize`, as the plugin works it out: its most times roomsize, pushed up
/// until no number from 3 to 70 divides it (2 is tested only before the first push, as the
/// plugin's loop has it), and held at its most.
fn primeish(maxdelay: i32, roomsize: f64) -> i32 {
    let max = 70;
    let mut delay = (f64::from(maxdelay) * roomsize) as i32;
    let mut count = 2;
    while count <= max {
        if delay != count && delay % count == 0 {
            delay += 1;
            count = 2;
        }
        count += 1;
    }
    if delay > maxdelay {
        delay = maxdelay;
    }
    delay
}

impl PocketVerbs {
    pub fn new() -> Self {
        let lines = || SIZES.map(super::common::zeros);
        Self { a_l: lines(), o_l: lines(), a_r: lines(), o_r: lines(), ..Self::unbuffered() }
    }

    /// Everything as the constructor sets it but the lines, which are empty: what `new` fills in,
    /// and what `clear` gives the lines it has, cleared, without allocating.
    fn unbuffered() -> Self {
        let empty = || std::array::from_fn(|_| Box::default());
        Self {
            a: 0.0,
            b: 0.5,
            c: 0.0,
            d: 0.5,
            d_l: [[0.0; 7]; 26],
            d_r: [[0.0; 7]; 26],
            a_l: empty(),
            o_l: empty(),
            a_r: empty(),
            o_r: empty(),
            alp_l: [1; 26],
            out_l: [1; 26],
            alp_r: [1; 26],
            out_r: [1; 26],
            delay: [4; 26],
            saved_roomsize: -1.0,
            countdown: -1,
            peak_l: 1.0,
            peak_r: 1.0,
            verbtype: 1,
            release: 0.0,
            wetnesstarget: 0.0,
            dryness: 0.0,
            wetness: 0.0,
            gain: 0.0,
        }
    }
}

impl Default for PocketVerbs {
    fn default() -> Self {
        Self::new()
    }
}

impl Effect for PocketVerbs {
    fn set(&mut self, index: usize, value: f32) {
        match index {
            0 => self.a = value,
            1 => self.b = value,
            2 => self.c = value,
            3 => self.d = value,
            _ => {}
        }
    }

    fn begin(&mut self) {
        self.verbtype = (f64::from(self.a) * 5.999) as i32 + 1;
        let roomsize = (libm::pow(f64::from(self.b), 2.0) * 1.9) + 0.1;
        self.release = 0.00008 * libm::pow(f64::from(self.c), 3.0);
        if self.release == 0.0 {
            self.peak_l = 1.0;
            self.peak_r = 1.0;
        }
        self.wetnesstarget = f64::from(self.d);
        self.dryness = 1.0 - self.wetnesstarget;
        self.wetness = self.wetnesstarget;
        self.gain = 0.5 + (self.wetnesstarget * 0.5);

        if self.saved_roomsize != roomsize {
            self.saved_roomsize = roomsize;
            self.countdown = 26;
        }
        // One line a call, Z first: the left channel's lines, then the right's, each length
        // worked out afresh (the same both times), the line cleared past where it is but its
        // last sample.
        if self.countdown > 0 {
            let n = (self.countdown - 1) as usize;
            self.delay[n] = primeish(MAXDELAY[n], roomsize);
            self.a_l[n][self.alp_l[n] as usize..SIZES[n] - 1].fill(0.0);
            self.o_l[n][self.out_l[n] as usize..SIZES[n] - 1].fill(0.0);
            self.delay[n] = primeish(MAXDELAY[n], roomsize);
            self.a_r[n][self.alp_r[n] as usize..SIZES[n] - 1].fill(0.0);
            self.o_r[n][self.out_r[n] as usize..SIZES[n] - 1].fill(0.0);
            self.countdown -= 1;
        }
    }

    fn sample(&mut self, left: f32, right: f32) -> [f32; 2] {
        let mut input_l = f64::from(left);
        let mut input_r = f64::from(right);
        let mut dry_l = input_l;
        let mut dry_r = input_r;

        self.peak_l -= self.release;
        if self.peak_l < (input_l * 2.0).abs() {
            self.peak_l = (input_l * 2.0).abs();
        }
        if self.peak_l > 1.0 {
            self.peak_l = 1.0;
        }
        self.peak_r -= self.release;
        if self.peak_r < (input_r * 2.0).abs() {
            self.peak_r = (input_r * 2.0).abs();
        }
        if self.peak_r > 1.0 {
            self.peak_r = 1.0;
        }

        input_l *= self.gain;
        let bridgerectifier = libm::sin(input_l.abs());
        input_l = if input_l > 0.0 { bridgerectifier } else { -bridgerectifier };
        input_r *= self.gain;
        let bridgerectifier = libm::sin(input_r.abs());
        input_r = if input_r > 0.0 { bridgerectifier } else { -bridgerectifier };

        match self.verbtype {
            1 => input_l = self.chamber_left(input_l),
            2 => input_l = self.spring_left(input_l),
            3 => input_l = self.tiled_left(input_l),
            4 => input_l = self.room_left(input_l, dry_l),
            5 => input_l = self.stretch_left(input_l),
            6 => input_l = self.zarathustra_left(input_l),
            _ => {}
        }
        match self.verbtype {
            1 => input_r = self.chamber_right(input_r),
            2 => input_r = self.spring_right(input_r),
            3 => input_r = self.tiled_right(input_r),
            4 => input_r = self.room_right(input_r, dry_r),
            5 => input_r = self.stretch_right(input_r),
            6 => input_r = self.zarathustra_right(input_r),
            _ => {}
        }

        let bridgerectifier = 1.0 - libm::cos(input_l.abs());
        if input_l > 0.0 {
            input_l -= bridgerectifier;
        } else {
            input_l += bridgerectifier;
        }
        input_l /= self.gain;
        let bridgerectifier = 1.0 - libm::cos(input_r.abs());
        if input_r > 0.0 {
            input_r -= bridgerectifier;
        } else {
            input_r += bridgerectifier;
        }
        input_r /= self.gain;

        self.wetness = self.wetnesstarget;
        self.wetness *= self.peak_l;
        dry_l *= 1.0 - self.wetness;
        input_l *= self.wetness;
        input_l += dry_l;

        self.wetness = self.wetnesstarget;
        self.wetness *= self.peak_r;
        dry_r *= 1.0 - self.wetness;
        input_r *= self.wetness;
        input_r += dry_r;

        [input_l as f32, input_r as f32]
    }

    fn clear(&mut self) {
        let mut fresh = Self::unbuffered();
        std::mem::swap(&mut fresh.a_l, &mut self.a_l);
        std::mem::swap(&mut fresh.o_l, &mut self.o_l);
        std::mem::swap(&mut fresh.a_r, &mut self.a_r);
        std::mem::swap(&mut fresh.o_r, &mut self.o_r);
        for line in fresh.a_l.iter_mut().chain(&mut fresh.o_l).chain(&mut fresh.a_r).chain(&mut fresh.o_r) {
            line.fill(0.0);
        }
        (fresh.a, fresh.b, fresh.c, fresh.d) = (self.a, self.b, self.c, self.d);
        *self = fresh;
    }
}

/// The reverbs, transcribed.
impl PocketVerbs {
    /// Chamber, the left channel: the plugin's `case 1` for it, statement for statement.
    fn chamber_left(&mut self, mut input_l: f64) -> f64 {
        input_l = allpass(&mut self.a_l[A], &mut self.alp_l[A], self.delay[A], input_l);
        self.d_l[A][3] = self.d_l[A][2];
        self.d_l[A][2] = self.d_l[A][1];
        self.d_l[A][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[A][2] + self.d_l[A][3]) / 3.0;
        input_l = allpass(&mut self.a_l[B], &mut self.alp_l[B], self.delay[B], input_l);
        self.d_l[B][3] = self.d_l[B][2];
        self.d_l[B][2] = self.d_l[B][1];
        self.d_l[B][1] = input_l;
        input_l = (self.d_l[B][1] + self.d_l[B][2] + self.d_l[B][3]) / 3.0;
        input_l = allpass(&mut self.a_l[C], &mut self.alp_l[C], self.delay[C], input_l);
        self.d_l[C][3] = self.d_l[C][2];
        self.d_l[C][2] = self.d_l[C][1];
        self.d_l[C][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[C][2] + self.d_l[C][3]) / 3.0;
        input_l = allpass(&mut self.a_l[D], &mut self.alp_l[D], self.delay[D], input_l);
        self.d_l[D][3] = self.d_l[D][2];
        self.d_l[D][2] = self.d_l[D][1];
        self.d_l[D][1] = input_l;
        input_l = (self.d_l[D][1] + self.d_l[D][2] + self.d_l[D][3]) / 3.0;
        input_l = allpass(&mut self.a_l[E], &mut self.alp_l[E], self.delay[E], input_l);
        self.d_l[E][3] = self.d_l[E][2];
        self.d_l[E][2] = self.d_l[E][1];
        self.d_l[E][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[E][2] + self.d_l[E][3]) / 3.0;
        input_l = allpass(&mut self.a_l[F], &mut self.alp_l[F], self.delay[F], input_l);
        self.d_l[F][3] = self.d_l[F][2];
        self.d_l[F][2] = self.d_l[F][1];
        self.d_l[F][1] = input_l;
        input_l = (self.d_l[F][1] + self.d_l[F][2] + self.d_l[F][3]) / 3.0;
        input_l = allpass(&mut self.a_l[G], &mut self.alp_l[G], self.delay[G], input_l);
        self.d_l[G][3] = self.d_l[G][2];
        self.d_l[G][2] = self.d_l[G][1];
        self.d_l[G][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[G][2] + self.d_l[G][3]) / 3.0;
        input_l = allpass(&mut self.a_l[H], &mut self.alp_l[H], self.delay[H], input_l);
        self.d_l[H][3] = self.d_l[H][2];
        self.d_l[H][2] = self.d_l[H][1];
        self.d_l[H][1] = input_l;
        input_l = (self.d_l[H][1] + self.d_l[H][2] + self.d_l[H][3]) / 3.0;
        input_l = allpass(&mut self.a_l[I], &mut self.alp_l[I], self.delay[I], input_l);
        self.d_l[I][3] = self.d_l[I][2];
        self.d_l[I][2] = self.d_l[I][1];
        self.d_l[I][1] = input_l;
        input_l = (self.d_l[I][1] + self.d_l[I][2] + self.d_l[I][3]) / 3.0;
        input_l = allpass(&mut self.a_l[J], &mut self.alp_l[J], self.delay[J], input_l);
        self.d_l[J][3] = self.d_l[J][2];
        self.d_l[J][2] = self.d_l[J][1];
        self.d_l[J][1] = input_l;
        input_l = (self.d_l[J][1] + self.d_l[J][2] + self.d_l[J][3]) / 3.0;
        input_l = allpass(&mut self.a_l[K], &mut self.alp_l[K], self.delay[K], input_l);
        self.d_l[K][3] = self.d_l[K][2];
        self.d_l[K][2] = self.d_l[K][1];
        self.d_l[K][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[K][2] + self.d_l[K][3]) / 3.0;
        input_l = allpass(&mut self.a_l[L], &mut self.alp_l[L], self.delay[L], input_l);
        self.d_l[L][3] = self.d_l[L][2];
        self.d_l[L][2] = self.d_l[L][1];
        self.d_l[L][1] = input_l;
        input_l = (self.d_l[L][1] + self.d_l[L][2] + self.d_l[L][3]) / 3.0;
        input_l = allpass(&mut self.a_l[M], &mut self.alp_l[M], self.delay[M], input_l);
        self.d_l[M][3] = self.d_l[M][2];
        self.d_l[M][2] = self.d_l[M][1];
        self.d_l[M][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[M][2] + self.d_l[M][3]) / 3.0;
        input_l = allpass(&mut self.a_l[N], &mut self.alp_l[N], self.delay[N], input_l);
        self.d_l[N][3] = self.d_l[N][2];
        self.d_l[N][2] = self.d_l[N][1];
        self.d_l[N][1] = input_l;
        input_l = (self.d_l[N][1] + self.d_l[N][2] + self.d_l[N][3]) / 3.0;
        input_l = allpass(&mut self.a_l[O], &mut self.alp_l[O], self.delay[O], input_l);
        self.d_l[O][3] = self.d_l[O][2];
        self.d_l[O][2] = self.d_l[O][1];
        self.d_l[O][1] = input_l;
        input_l = (self.d_l[O][1] + self.d_l[O][2] + self.d_l[O][3]) / 3.0;
        input_l = allpass(&mut self.a_l[P], &mut self.alp_l[P], self.delay[P], input_l);
        self.d_l[P][3] = self.d_l[P][2];
        self.d_l[P][2] = self.d_l[P][1];
        self.d_l[P][1] = input_l;
        input_l = (self.d_l[P][1] + self.d_l[P][2] + self.d_l[P][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Q], &mut self.alp_l[Q], self.delay[Q], input_l);
        self.d_l[Q][3] = self.d_l[Q][2];
        self.d_l[Q][2] = self.d_l[Q][1];
        self.d_l[Q][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[Q][2] + self.d_l[Q][3]) / 3.0;
        input_l = allpass(&mut self.a_l[R], &mut self.alp_l[R], self.delay[R], input_l);
        self.d_l[R][3] = self.d_l[R][2];
        self.d_l[R][2] = self.d_l[R][1];
        self.d_l[R][1] = input_l;
        input_l = (self.d_l[R][1] + self.d_l[R][2] + self.d_l[R][3]) / 3.0;
        input_l = allpass(&mut self.a_l[S], &mut self.alp_l[S], self.delay[S], input_l);
        self.d_l[S][3] = self.d_l[S][2];
        self.d_l[S][2] = self.d_l[S][1];
        self.d_l[S][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[S][2] + self.d_l[S][3]) / 3.0;
        input_l = allpass(&mut self.a_l[T], &mut self.alp_l[T], self.delay[T], input_l);
        self.d_l[T][3] = self.d_l[T][2];
        self.d_l[T][2] = self.d_l[T][1];
        self.d_l[T][1] = input_l;
        input_l = (self.d_l[T][1] + self.d_l[T][2] + self.d_l[T][3]) / 3.0;
        input_l = allpass(&mut self.a_l[U], &mut self.alp_l[U], self.delay[U], input_l);
        self.d_l[U][3] = self.d_l[U][2];
        self.d_l[U][2] = self.d_l[U][1];
        self.d_l[U][1] = input_l;
        input_l = (self.d_l[U][1] + self.d_l[U][2] + self.d_l[U][3]) / 3.0;
        input_l = allpass(&mut self.a_l[V], &mut self.alp_l[V], self.delay[V], input_l);
        self.d_l[V][3] = self.d_l[V][2];
        self.d_l[V][2] = self.d_l[V][1];
        self.d_l[V][1] = input_l;
        input_l = (self.d_l[V][1] + self.d_l[V][2] + self.d_l[V][3]) / 3.0;
        input_l = allpass(&mut self.a_l[W], &mut self.alp_l[W], self.delay[W], input_l);
        self.d_l[W][3] = self.d_l[W][2];
        self.d_l[W][2] = self.d_l[W][1];
        self.d_l[W][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[W][2] + self.d_l[W][3]) / 3.0;
        input_l = allpass(&mut self.a_l[X], &mut self.alp_l[X], self.delay[X], input_l);
        self.d_l[X][3] = self.d_l[X][2];
        self.d_l[X][2] = self.d_l[X][1];
        self.d_l[X][1] = input_l;
        input_l = (self.d_l[X][1] + self.d_l[X][2] + self.d_l[X][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Y], &mut self.alp_l[Y], self.delay[Y], input_l);
        self.d_l[Y][3] = self.d_l[Y][2];
        self.d_l[Y][2] = self.d_l[Y][1];
        self.d_l[Y][1] = input_l;
        input_l = (self.d_l[Y][1] + self.d_l[Y][2] + self.d_l[Y][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Z], &mut self.alp_l[Z], self.delay[Z], input_l);
        self.d_l[Z][3] = self.d_l[Z][2];
        self.d_l[Z][2] = self.d_l[Z][1];
        self.d_l[Z][1] = input_l;
        input_l = (self.d_l[Z][1] + self.d_l[Z][2] + self.d_l[Z][3]) / 3.0;
        input_l = allpass(&mut self.o_l[A], &mut self.out_l[A], self.delay[A], input_l);
        self.d_l[A][6] = self.d_l[A][5];
        self.d_l[A][5] = self.d_l[A][4];
        self.d_l[A][4] = input_l;
        input_l = (self.d_l[A][4] + self.d_l[A][5] + self.d_l[A][6]) / 3.0;
        input_l = allpass(&mut self.o_l[B], &mut self.out_l[B], self.delay[B], input_l);
        self.d_l[B][6] = self.d_l[B][5];
        self.d_l[B][5] = self.d_l[B][4];
        self.d_l[B][4] = input_l;
        input_l = (self.d_l[B][4] + self.d_l[B][5] + self.d_l[B][6]) / 3.0;
        input_l = allpass(&mut self.o_l[C], &mut self.out_l[C], self.delay[C], input_l);
        self.d_l[C][6] = self.d_l[C][5];
        self.d_l[C][5] = self.d_l[C][4];
        self.d_l[C][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[C][5] + self.d_l[C][6]) / 3.0;
        input_l = allpass(&mut self.o_l[D], &mut self.out_l[D], self.delay[D], input_l);
        self.d_l[D][6] = self.d_l[D][5];
        self.d_l[D][5] = self.d_l[D][4];
        self.d_l[D][4] = input_l;
        input_l = (self.d_l[D][4] + self.d_l[D][5] + self.d_l[D][6]) / 3.0;
        input_l = allpass(&mut self.o_l[E], &mut self.out_l[E], self.delay[E], input_l);
        self.d_l[E][6] = self.d_l[E][5];
        self.d_l[E][5] = self.d_l[E][4];
        self.d_l[E][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[E][5] + self.d_l[E][6]) / 3.0;
        input_l = allpass(&mut self.o_l[F], &mut self.out_l[F], self.delay[F], input_l);
        self.d_l[F][6] = self.d_l[F][5];
        self.d_l[F][5] = self.d_l[F][4];
        self.d_l[F][4] = input_l;
        input_l = (self.d_l[F][4] + self.d_l[F][5] + self.d_l[F][6]) / 3.0;
        input_l = allpass(&mut self.o_l[G], &mut self.out_l[G], self.delay[G], input_l);
        self.d_l[G][6] = self.d_l[G][5];
        self.d_l[G][5] = self.d_l[G][4];
        self.d_l[G][4] = input_l;
        input_l = (self.d_l[G][4] + self.d_l[G][5] + self.d_l[G][6]) / 3.0;
        input_l = allpass(&mut self.o_l[H], &mut self.out_l[H], self.delay[H], input_l);
        self.d_l[H][6] = self.d_l[H][5];
        self.d_l[H][5] = self.d_l[H][4];
        self.d_l[H][4] = input_l;
        input_l = (self.d_l[H][4] + self.d_l[H][5] + self.d_l[H][6]) / 3.0;
        input_l = allpass(&mut self.o_l[I], &mut self.out_l[I], self.delay[I], input_l);
        self.d_l[I][6] = self.d_l[I][5];
        self.d_l[I][5] = self.d_l[I][4];
        self.d_l[I][4] = input_l;
        input_l = (self.d_l[I][4] + self.d_l[I][5] + self.d_l[I][6]) / 3.0;
        input_l = allpass(&mut self.o_l[J], &mut self.out_l[J], self.delay[J], input_l);
        self.d_l[J][6] = self.d_l[J][5];
        self.d_l[J][5] = self.d_l[J][4];
        self.d_l[J][4] = input_l;
        input_l = (self.d_l[J][4] + self.d_l[J][5] + self.d_l[J][6]) / 3.0;
        input_l = allpass(&mut self.o_l[K], &mut self.out_l[K], self.delay[K], input_l);
        self.d_l[K][6] = self.d_l[K][5];
        self.d_l[K][5] = self.d_l[K][4];
        self.d_l[K][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[K][5] + self.d_l[K][6]) / 3.0;
        input_l = allpass(&mut self.o_l[L], &mut self.out_l[L], self.delay[L], input_l);
        self.d_l[L][6] = self.d_l[L][5];
        self.d_l[L][5] = self.d_l[L][4];
        self.d_l[L][4] = input_l;
        input_l = (self.d_l[L][4] + self.d_l[L][5] + self.d_l[L][6]) / 3.0;
        input_l = allpass(&mut self.o_l[M], &mut self.out_l[M], self.delay[M], input_l);
        self.d_l[M][6] = self.d_l[M][5];
        self.d_l[M][5] = self.d_l[M][4];
        self.d_l[M][4] = input_l;
        input_l = (self.d_l[M][4] + self.d_l[M][5] + self.d_l[M][6]) / 3.0;
        input_l = allpass(&mut self.o_l[N], &mut self.out_l[N], self.delay[N], input_l);
        self.d_l[N][6] = self.d_l[N][5];
        self.d_l[N][5] = self.d_l[N][4];
        self.d_l[N][4] = input_l;
        input_l = (self.d_l[N][4] + self.d_l[N][5] + self.d_l[N][6]) / 3.0;
        input_l = allpass(&mut self.o_l[O], &mut self.out_l[O], self.delay[O], input_l);
        self.d_l[O][6] = self.d_l[O][5];
        self.d_l[O][5] = self.d_l[O][4];
        self.d_l[O][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[O][5] + self.d_l[O][6]) / 3.0;
        input_l = allpass(&mut self.o_l[P], &mut self.out_l[P], self.delay[P], input_l);
        self.d_l[P][6] = self.d_l[P][5];
        self.d_l[P][5] = self.d_l[P][4];
        self.d_l[P][4] = input_l;
        input_l = (self.d_l[P][4] + self.d_l[P][5] + self.d_l[P][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Q], &mut self.out_l[Q], self.delay[Q], input_l);
        self.d_l[Q][6] = self.d_l[Q][5];
        self.d_l[Q][5] = self.d_l[Q][4];
        self.d_l[Q][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[Q][5] + self.d_l[Q][6]) / 3.0;
        input_l = allpass(&mut self.o_l[R], &mut self.out_l[R], self.delay[R], input_l);
        self.d_l[R][6] = self.d_l[R][5];
        self.d_l[R][5] = self.d_l[R][4];
        self.d_l[R][4] = input_l;
        input_l = (self.d_l[R][4] + self.d_l[R][5] + self.d_l[R][6]) / 3.0;
        input_l = allpass(&mut self.o_l[S], &mut self.out_l[S], self.delay[S], input_l);
        self.d_l[S][6] = self.d_l[S][5];
        self.d_l[S][5] = self.d_l[S][4];
        self.d_l[S][4] = input_l;
        input_l = (self.d_l[S][4] + self.d_l[S][5] + self.d_l[S][6]) / 3.0;
        input_l = allpass(&mut self.o_l[T], &mut self.out_l[T], self.delay[T], input_l);
        self.d_l[T][6] = self.d_l[T][5];
        self.d_l[T][5] = self.d_l[T][4];
        self.d_l[T][4] = input_l;
        input_l = (self.d_l[T][4] + self.d_l[T][5] + self.d_l[T][6]) / 3.0;
        input_l = allpass(&mut self.o_l[U], &mut self.out_l[U], self.delay[U], input_l);
        self.d_l[U][6] = self.d_l[U][5];
        self.d_l[U][5] = self.d_l[U][4];
        self.d_l[U][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[U][5] + self.d_l[U][6]) / 3.0;
        input_l = allpass(&mut self.o_l[V], &mut self.out_l[V], self.delay[V], input_l);
        self.d_l[V][6] = self.d_l[V][5];
        self.d_l[V][5] = self.d_l[V][4];
        self.d_l[V][4] = input_l;
        input_l = (self.d_l[V][4] + self.d_l[V][5] + self.d_l[V][6]) / 3.0;
        input_l = allpass(&mut self.o_l[W], &mut self.out_l[W], self.delay[W], input_l);
        self.d_l[W][6] = self.d_l[W][5];
        self.d_l[W][5] = self.d_l[W][4];
        self.d_l[W][4] = input_l;
        input_l = (self.d_l[W][4] + self.d_l[W][5] + self.d_l[W][6]) / 3.0;
        input_l = allpass(&mut self.o_l[X], &mut self.out_l[X], self.delay[X], input_l);
        self.d_l[X][6] = self.d_l[X][5];
        self.d_l[X][5] = self.d_l[X][4];
        self.d_l[X][4] = input_l;
        input_l = (self.d_l[X][4] + self.d_l[X][5] + self.d_l[X][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Y], &mut self.out_l[Y], self.delay[Y], input_l);
        self.d_l[Y][6] = self.d_l[Y][5];
        self.d_l[Y][5] = self.d_l[Y][4];
        self.d_l[Y][4] = input_l;
        input_l = (self.d_l[Y][4] + self.d_l[Y][5] + self.d_l[Y][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Z], &mut self.out_l[Z], self.delay[Z], input_l);
        self.d_l[Z][6] = self.d_l[Z][5];
        self.d_l[Z][5] = self.d_l[Z][4];
        self.d_l[Z][4] = input_l;
        input_l = self.d_l[Z][4] + self.d_l[Z][5] + self.d_l[Z][6];
        input_l
    }

    /// Chamber, the right channel: the plugin's `case 1` for it, statement for statement.
    fn chamber_right(&mut self, mut input_r: f64) -> f64 {
        input_r = allpass(&mut self.a_r[A], &mut self.alp_r[A], self.delay[A], input_r);
        self.d_r[A][3] = self.d_r[A][2];
        self.d_r[A][2] = self.d_r[A][1];
        self.d_r[A][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[A][2] + self.d_r[A][3]) / 3.0;
        input_r = allpass(&mut self.a_r[B], &mut self.alp_r[B], self.delay[B], input_r);
        self.d_r[B][3] = self.d_r[B][2];
        self.d_r[B][2] = self.d_r[B][1];
        self.d_r[B][1] = input_r;
        input_r = (self.d_r[B][1] + self.d_r[B][2] + self.d_r[B][3]) / 3.0;
        input_r = allpass(&mut self.a_r[C], &mut self.alp_r[C], self.delay[C], input_r);
        self.d_r[C][3] = self.d_r[C][2];
        self.d_r[C][2] = self.d_r[C][1];
        self.d_r[C][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[C][2] + self.d_r[C][3]) / 3.0;
        input_r = allpass(&mut self.a_r[D], &mut self.alp_r[D], self.delay[D], input_r);
        self.d_r[D][3] = self.d_r[D][2];
        self.d_r[D][2] = self.d_r[D][1];
        self.d_r[D][1] = input_r;
        input_r = (self.d_r[D][1] + self.d_r[D][2] + self.d_r[D][3]) / 3.0;
        input_r = allpass(&mut self.a_r[E], &mut self.alp_r[E], self.delay[E], input_r);
        self.d_r[E][3] = self.d_r[E][2];
        self.d_r[E][2] = self.d_r[E][1];
        self.d_r[E][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[E][2] + self.d_r[E][3]) / 3.0;
        input_r = allpass(&mut self.a_r[F], &mut self.alp_r[F], self.delay[F], input_r);
        self.d_r[F][3] = self.d_r[F][2];
        self.d_r[F][2] = self.d_r[F][1];
        self.d_r[F][1] = input_r;
        input_r = (self.d_r[F][1] + self.d_r[F][2] + self.d_r[F][3]) / 3.0;
        input_r = allpass(&mut self.a_r[G], &mut self.alp_r[G], self.delay[G], input_r);
        self.d_r[G][3] = self.d_r[G][2];
        self.d_r[G][2] = self.d_r[G][1];
        self.d_r[G][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[G][2] + self.d_r[G][3]) / 3.0;
        input_r = allpass(&mut self.a_r[H], &mut self.alp_r[H], self.delay[H], input_r);
        self.d_r[H][3] = self.d_r[H][2];
        self.d_r[H][2] = self.d_r[H][1];
        self.d_r[H][1] = input_r;
        input_r = (self.d_r[H][1] + self.d_r[H][2] + self.d_r[H][3]) / 3.0;
        input_r = allpass(&mut self.a_r[I], &mut self.alp_r[I], self.delay[I], input_r);
        self.d_r[I][3] = self.d_r[I][2];
        self.d_r[I][2] = self.d_r[I][1];
        self.d_r[I][1] = input_r;
        input_r = (self.d_r[I][1] + self.d_r[I][2] + self.d_r[I][3]) / 3.0;
        input_r = allpass(&mut self.a_r[J], &mut self.alp_r[J], self.delay[J], input_r);
        self.d_r[J][3] = self.d_r[J][2];
        self.d_r[J][2] = self.d_r[J][1];
        self.d_r[J][1] = input_r;
        input_r = (self.d_r[J][1] + self.d_r[J][2] + self.d_r[J][3]) / 3.0;
        input_r = allpass(&mut self.a_r[K], &mut self.alp_r[K], self.delay[K], input_r);
        self.d_r[K][3] = self.d_r[K][2];
        self.d_r[K][2] = self.d_r[K][1];
        self.d_r[K][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[K][2] + self.d_r[K][3]) / 3.0;
        input_r = allpass(&mut self.a_r[L], &mut self.alp_r[L], self.delay[L], input_r);
        self.d_r[L][3] = self.d_r[L][2];
        self.d_r[L][2] = self.d_r[L][1];
        self.d_r[L][1] = input_r;
        input_r = (self.d_r[L][1] + self.d_r[L][2] + self.d_r[L][3]) / 3.0;
        input_r = allpass(&mut self.a_r[M], &mut self.alp_r[M], self.delay[M], input_r);
        self.d_r[M][3] = self.d_r[M][2];
        self.d_r[M][2] = self.d_r[M][1];
        self.d_r[M][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[M][2] + self.d_r[M][3]) / 3.0;
        input_r = allpass(&mut self.a_r[N], &mut self.alp_r[N], self.delay[N], input_r);
        self.d_r[N][3] = self.d_r[N][2];
        self.d_r[N][2] = self.d_r[N][1];
        self.d_r[N][1] = input_r;
        input_r = (self.d_r[N][1] + self.d_r[N][2] + self.d_r[N][3]) / 3.0;
        input_r = allpass(&mut self.a_r[O], &mut self.alp_r[O], self.delay[O], input_r);
        self.d_r[O][3] = self.d_r[O][2];
        self.d_r[O][2] = self.d_r[O][1];
        self.d_r[O][1] = input_r;
        input_r = (self.d_r[O][1] + self.d_r[O][2] + self.d_r[O][3]) / 3.0;
        input_r = allpass(&mut self.a_r[P], &mut self.alp_r[P], self.delay[P], input_r);
        self.d_r[P][3] = self.d_r[P][2];
        self.d_r[P][2] = self.d_r[P][1];
        self.d_r[P][1] = input_r;
        input_r = (self.d_r[P][1] + self.d_r[P][2] + self.d_r[P][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Q], &mut self.alp_r[Q], self.delay[Q], input_r);
        self.d_r[Q][3] = self.d_r[Q][2];
        self.d_r[Q][2] = self.d_r[Q][1];
        self.d_r[Q][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[Q][2] + self.d_r[Q][3]) / 3.0;
        input_r = allpass(&mut self.a_r[R], &mut self.alp_r[R], self.delay[R], input_r);
        self.d_r[R][3] = self.d_r[R][2];
        self.d_r[R][2] = self.d_r[R][1];
        self.d_r[R][1] = input_r;
        input_r = (self.d_r[R][1] + self.d_r[R][2] + self.d_r[R][3]) / 3.0;
        input_r = allpass(&mut self.a_r[S], &mut self.alp_r[S], self.delay[S], input_r);
        self.d_r[S][3] = self.d_r[S][2];
        self.d_r[S][2] = self.d_r[S][1];
        self.d_r[S][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[S][2] + self.d_r[S][3]) / 3.0;
        input_r = allpass(&mut self.a_r[T], &mut self.alp_r[T], self.delay[T], input_r);
        self.d_r[T][3] = self.d_r[T][2];
        self.d_r[T][2] = self.d_r[T][1];
        self.d_r[T][1] = input_r;
        input_r = (self.d_r[T][1] + self.d_r[T][2] + self.d_r[T][3]) / 3.0;
        input_r = allpass(&mut self.a_r[U], &mut self.alp_r[U], self.delay[U], input_r);
        self.d_r[U][3] = self.d_r[U][2];
        self.d_r[U][2] = self.d_r[U][1];
        self.d_r[U][1] = input_r;
        input_r = (self.d_r[U][1] + self.d_r[U][2] + self.d_r[U][3]) / 3.0;
        input_r = allpass(&mut self.a_r[V], &mut self.alp_r[V], self.delay[V], input_r);
        self.d_r[V][3] = self.d_r[V][2];
        self.d_r[V][2] = self.d_r[V][1];
        self.d_r[V][1] = input_r;
        input_r = (self.d_r[V][1] + self.d_r[V][2] + self.d_r[V][3]) / 3.0;
        input_r = allpass(&mut self.a_r[W], &mut self.alp_r[W], self.delay[W], input_r);
        self.d_r[W][3] = self.d_r[W][2];
        self.d_r[W][2] = self.d_r[W][1];
        self.d_r[W][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[W][2] + self.d_r[W][3]) / 3.0;
        input_r = allpass(&mut self.a_r[X], &mut self.alp_r[X], self.delay[X], input_r);
        self.d_r[X][3] = self.d_r[X][2];
        self.d_r[X][2] = self.d_r[X][1];
        self.d_r[X][1] = input_r;
        input_r = (self.d_r[X][1] + self.d_r[X][2] + self.d_r[X][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Y], &mut self.alp_r[Y], self.delay[Y], input_r);
        self.d_r[Y][3] = self.d_r[Y][2];
        self.d_r[Y][2] = self.d_r[Y][1];
        self.d_r[Y][1] = input_r;
        input_r = (self.d_r[Y][1] + self.d_r[Y][2] + self.d_r[Y][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Z], &mut self.alp_r[Z], self.delay[Z], input_r);
        self.d_r[Z][3] = self.d_r[Z][2];
        self.d_r[Z][2] = self.d_r[Z][1];
        self.d_r[Z][1] = input_r;
        input_r = (self.d_r[Z][1] + self.d_r[Z][2] + self.d_r[Z][3]) / 3.0;
        input_r = allpass(&mut self.o_r[A], &mut self.out_r[A], self.delay[A], input_r);
        self.d_r[A][6] = self.d_r[A][5];
        self.d_r[A][5] = self.d_r[A][4];
        self.d_r[A][4] = input_r;
        input_r = (self.d_r[A][4] + self.d_r[A][5] + self.d_r[A][6]) / 3.0;
        input_r = allpass(&mut self.o_r[B], &mut self.out_r[B], self.delay[B], input_r);
        self.d_r[B][6] = self.d_r[B][5];
        self.d_r[B][5] = self.d_r[B][4];
        self.d_r[B][4] = input_r;
        input_r = (self.d_r[B][4] + self.d_r[B][5] + self.d_r[B][6]) / 3.0;
        input_r = allpass(&mut self.o_r[C], &mut self.out_r[C], self.delay[C], input_r);
        self.d_r[C][6] = self.d_r[C][5];
        self.d_r[C][5] = self.d_r[C][4];
        self.d_r[C][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[C][5] + self.d_r[C][6]) / 3.0;
        input_r = allpass(&mut self.o_r[D], &mut self.out_r[D], self.delay[D], input_r);
        self.d_r[D][6] = self.d_r[D][5];
        self.d_r[D][5] = self.d_r[D][4];
        self.d_r[D][4] = input_r;
        input_r = (self.d_r[D][4] + self.d_r[D][5] + self.d_r[D][6]) / 3.0;
        input_r = allpass(&mut self.o_r[E], &mut self.out_r[E], self.delay[E], input_r);
        self.d_r[E][6] = self.d_r[E][5];
        self.d_r[E][5] = self.d_r[E][4];
        self.d_r[E][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[E][5] + self.d_r[E][6]) / 3.0;
        input_r = allpass(&mut self.o_r[F], &mut self.out_r[F], self.delay[F], input_r);
        self.d_r[F][6] = self.d_r[F][5];
        self.d_r[F][5] = self.d_r[F][4];
        self.d_r[F][4] = input_r;
        input_r = (self.d_r[F][4] + self.d_r[F][5] + self.d_r[F][6]) / 3.0;
        input_r = allpass(&mut self.o_r[G], &mut self.out_r[G], self.delay[G], input_r);
        self.d_r[G][6] = self.d_r[G][5];
        self.d_r[G][5] = self.d_r[G][4];
        self.d_r[G][4] = input_r;
        input_r = (self.d_r[G][4] + self.d_r[G][5] + self.d_r[G][6]) / 3.0;
        input_r = allpass(&mut self.o_r[H], &mut self.out_r[H], self.delay[H], input_r);
        self.d_r[H][6] = self.d_r[H][5];
        self.d_r[H][5] = self.d_r[H][4];
        self.d_r[H][4] = input_r;
        input_r = (self.d_r[H][4] + self.d_r[H][5] + self.d_r[H][6]) / 3.0;
        input_r = allpass(&mut self.o_r[I], &mut self.out_r[I], self.delay[I], input_r);
        self.d_r[I][6] = self.d_r[I][5];
        self.d_r[I][5] = self.d_r[I][4];
        self.d_r[I][4] = input_r;
        input_r = (self.d_r[I][4] + self.d_r[I][5] + self.d_r[I][6]) / 3.0;
        input_r = allpass(&mut self.o_r[J], &mut self.out_r[J], self.delay[J], input_r);
        self.d_r[J][6] = self.d_r[J][5];
        self.d_r[J][5] = self.d_r[J][4];
        self.d_r[J][4] = input_r;
        input_r = (self.d_r[J][4] + self.d_r[J][5] + self.d_r[J][6]) / 3.0;
        input_r = allpass(&mut self.o_r[K], &mut self.out_r[K], self.delay[K], input_r);
        self.d_r[K][6] = self.d_r[K][5];
        self.d_r[K][5] = self.d_r[K][4];
        self.d_r[K][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[K][5] + self.d_r[K][6]) / 3.0;
        input_r = allpass(&mut self.o_r[L], &mut self.out_r[L], self.delay[L], input_r);
        self.d_r[L][6] = self.d_r[L][5];
        self.d_r[L][5] = self.d_r[L][4];
        self.d_r[L][4] = input_r;
        input_r = (self.d_r[L][4] + self.d_r[L][5] + self.d_r[L][6]) / 3.0;
        input_r = allpass(&mut self.o_r[M], &mut self.out_r[M], self.delay[M], input_r);
        self.d_r[M][6] = self.d_r[M][5];
        self.d_r[M][5] = self.d_r[M][4];
        self.d_r[M][4] = input_r;
        input_r = (self.d_r[M][4] + self.d_r[M][5] + self.d_r[M][6]) / 3.0;
        input_r = allpass(&mut self.o_r[N], &mut self.out_r[N], self.delay[N], input_r);
        self.d_r[N][6] = self.d_r[N][5];
        self.d_r[N][5] = self.d_r[N][4];
        self.d_r[N][4] = input_r;
        input_r = (self.d_r[N][4] + self.d_r[N][5] + self.d_r[N][6]) / 3.0;
        input_r = allpass(&mut self.o_r[O], &mut self.out_r[O], self.delay[O], input_r);
        self.d_r[O][6] = self.d_r[O][5];
        self.d_r[O][5] = self.d_r[O][4];
        self.d_r[O][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[O][5] + self.d_r[O][6]) / 3.0;
        input_r = allpass(&mut self.o_r[P], &mut self.out_r[P], self.delay[P], input_r);
        self.d_r[P][6] = self.d_r[P][5];
        self.d_r[P][5] = self.d_r[P][4];
        self.d_r[P][4] = input_r;
        input_r = (self.d_r[P][4] + self.d_r[P][5] + self.d_r[P][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Q], &mut self.out_r[Q], self.delay[Q], input_r);
        self.d_r[Q][6] = self.d_r[Q][5];
        self.d_r[Q][5] = self.d_r[Q][4];
        self.d_r[Q][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[Q][5] + self.d_r[Q][6]) / 3.0;
        input_r = allpass(&mut self.o_r[R], &mut self.out_r[R], self.delay[R], input_r);
        self.d_r[R][6] = self.d_r[R][5];
        self.d_r[R][5] = self.d_r[R][4];
        self.d_r[R][4] = input_r;
        input_r = (self.d_r[R][4] + self.d_r[R][5] + self.d_r[R][6]) / 3.0;
        input_r = allpass(&mut self.o_r[S], &mut self.out_r[S], self.delay[S], input_r);
        self.d_r[S][6] = self.d_r[S][5];
        self.d_r[S][5] = self.d_r[S][4];
        self.d_r[S][4] = input_r;
        input_r = (self.d_r[S][4] + self.d_r[S][5] + self.d_r[S][6]) / 3.0;
        input_r = allpass(&mut self.o_r[T], &mut self.out_r[T], self.delay[T], input_r);
        self.d_r[T][6] = self.d_r[T][5];
        self.d_r[T][5] = self.d_r[T][4];
        self.d_r[T][4] = input_r;
        input_r = (self.d_r[T][4] + self.d_r[T][5] + self.d_r[T][6]) / 3.0;
        input_r = allpass(&mut self.o_r[U], &mut self.out_r[U], self.delay[U], input_r);
        self.d_r[U][6] = self.d_r[U][5];
        self.d_r[U][5] = self.d_r[U][4];
        self.d_r[U][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[U][5] + self.d_r[U][6]) / 3.0;
        input_r = allpass(&mut self.o_r[V], &mut self.out_r[V], self.delay[V], input_r);
        self.d_r[V][6] = self.d_r[V][5];
        self.d_r[V][5] = self.d_r[V][4];
        self.d_r[V][4] = input_r;
        input_r = (self.d_r[V][4] + self.d_r[V][5] + self.d_r[V][6]) / 3.0;
        input_r = allpass(&mut self.o_r[W], &mut self.out_r[W], self.delay[W], input_r);
        self.d_r[W][6] = self.d_r[W][5];
        self.d_r[W][5] = self.d_r[W][4];
        self.d_r[W][4] = input_r;
        input_r = (self.d_r[W][4] + self.d_r[W][5] + self.d_r[W][6]) / 3.0;
        input_r = allpass(&mut self.o_r[X], &mut self.out_r[X], self.delay[X], input_r);
        self.d_r[X][6] = self.d_r[X][5];
        self.d_r[X][5] = self.d_r[X][4];
        self.d_r[X][4] = input_r;
        input_r = (self.d_r[X][4] + self.d_r[X][5] + self.d_r[X][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Y], &mut self.out_r[Y], self.delay[Y], input_r);
        self.d_r[Y][6] = self.d_r[Y][5];
        self.d_r[Y][5] = self.d_r[Y][4];
        self.d_r[Y][4] = input_r;
        input_r = (self.d_r[Y][4] + self.d_r[Y][5] + self.d_r[Y][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Z], &mut self.out_r[Z], self.delay[Z], input_r);
        self.d_r[Z][6] = self.d_r[Z][5];
        self.d_r[Z][5] = self.d_r[Z][4];
        self.d_r[Z][4] = input_r;
        input_r = self.d_r[Z][4] + self.d_r[Z][5] + self.d_r[Z][6];
        input_r
    }

    /// Spring, the left channel: the plugin's `case 2` for it, statement for statement.
    fn spring_left(&mut self, mut input_l: f64) -> f64 {
        input_l = allpass(&mut self.a_l[A], &mut self.alp_l[A], self.delay[A], input_l);
        self.d_l[A][3] = self.d_l[A][2];
        self.d_l[A][2] = self.d_l[A][1];
        self.d_l[A][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[A][2] + self.d_l[A][3]) / 3.0;
        input_l = allpass(&mut self.a_l[B], &mut self.alp_l[B], self.delay[B], input_l);
        self.d_l[B][3] = self.d_l[B][2];
        self.d_l[B][2] = self.d_l[B][1];
        self.d_l[B][1] = input_l;
        input_l = (self.d_l[B][1] + self.d_l[B][2] + self.d_l[B][3]) / 3.0;
        input_l = allpass(&mut self.a_l[C], &mut self.alp_l[C], self.delay[C], input_l);
        self.d_l[C][3] = self.d_l[C][2];
        self.d_l[C][2] = self.d_l[C][1];
        self.d_l[C][1] = input_l;
        input_l = (self.d_l[C][1] + self.d_l[C][2] + self.d_l[C][3]) / 3.0;
        input_l = allpass(&mut self.a_l[D], &mut self.alp_l[D], self.delay[D], input_l);
        self.d_l[D][3] = self.d_l[D][2];
        self.d_l[D][2] = self.d_l[D][1];
        self.d_l[D][1] = input_l;
        input_l = (self.d_l[D][1] + self.d_l[D][2] + self.d_l[D][3]) / 3.0;
        input_l = allpass(&mut self.a_l[E], &mut self.alp_l[E], self.delay[E], input_l);
        self.d_l[E][3] = self.d_l[E][2];
        self.d_l[E][2] = self.d_l[E][1];
        self.d_l[E][1] = input_l;
        input_l = (self.d_l[E][1] + self.d_l[E][2] + self.d_l[E][3]) / 3.0;
        input_l = allpass(&mut self.a_l[F], &mut self.alp_l[F], self.delay[F], input_l);
        self.d_l[F][3] = self.d_l[F][2];
        self.d_l[F][2] = self.d_l[F][1];
        self.d_l[F][1] = input_l;
        input_l = (self.d_l[F][1] + self.d_l[F][2] + self.d_l[F][3]) / 3.0;
        input_l = allpass(&mut self.a_l[G], &mut self.alp_l[G], self.delay[G], input_l);
        self.d_l[G][3] = self.d_l[G][2];
        self.d_l[G][2] = self.d_l[G][1];
        self.d_l[G][1] = input_l;
        input_l = (self.d_l[G][1] + self.d_l[G][2] + self.d_l[G][3]) / 3.0;
        input_l = allpass(&mut self.a_l[H], &mut self.alp_l[H], self.delay[H], input_l);
        self.d_l[H][3] = self.d_l[H][2];
        self.d_l[H][2] = self.d_l[H][1];
        self.d_l[H][1] = input_l;
        input_l = (self.d_l[H][1] + self.d_l[H][2] + self.d_l[H][3]) / 3.0;
        input_l = allpass(&mut self.a_l[I], &mut self.alp_l[I], self.delay[I], input_l);
        self.d_l[I][3] = self.d_l[I][2];
        self.d_l[I][2] = self.d_l[I][1];
        self.d_l[I][1] = input_l;
        input_l = (self.d_l[I][1] + self.d_l[I][2] + self.d_l[I][3]) / 3.0;
        input_l = allpass(&mut self.a_l[J], &mut self.alp_l[J], self.delay[J], input_l);
        self.d_l[J][3] = self.d_l[J][2];
        self.d_l[J][2] = self.d_l[J][1];
        self.d_l[J][1] = input_l;
        input_l = (self.d_l[J][1] + self.d_l[J][2] + self.d_l[J][3]) / 3.0;
        input_l = allpass(&mut self.a_l[K], &mut self.alp_l[K], self.delay[K], input_l);
        self.d_l[K][3] = self.d_l[K][2];
        self.d_l[K][2] = self.d_l[K][1];
        self.d_l[K][1] = input_l;
        input_l = (self.d_l[K][1] + self.d_l[K][2] + self.d_l[K][3]) / 3.0;
        input_l = allpass(&mut self.a_l[L], &mut self.alp_l[L], self.delay[L], input_l);
        self.d_l[L][3] = self.d_l[L][2];
        self.d_l[L][2] = self.d_l[L][1];
        self.d_l[L][1] = input_l;
        input_l = (self.d_l[L][1] + self.d_l[L][2] + self.d_l[L][3]) / 3.0;
        input_l = allpass(&mut self.a_l[M], &mut self.alp_l[M], self.delay[M], input_l);
        self.d_l[M][3] = self.d_l[M][2];
        self.d_l[M][2] = self.d_l[M][1];
        self.d_l[M][1] = input_l;
        input_l = (self.d_l[M][1] + self.d_l[M][2] + self.d_l[M][3]) / 3.0;
        input_l = allpass(&mut self.a_l[N], &mut self.alp_l[N], self.delay[N], input_l);
        self.d_l[N][3] = self.d_l[N][2];
        self.d_l[N][2] = self.d_l[N][1];
        self.d_l[N][1] = input_l;
        input_l = (self.d_l[N][1] + self.d_l[N][2] + self.d_l[N][3]) / 3.0;
        input_l = allpass(&mut self.a_l[O], &mut self.alp_l[O], self.delay[O], input_l);
        self.d_l[O][3] = self.d_l[O][2];
        self.d_l[O][2] = self.d_l[O][1];
        self.d_l[O][1] = input_l;
        input_l = (self.d_l[O][1] + self.d_l[O][2] + self.d_l[O][3]) / 3.0;
        input_l = allpass(&mut self.a_l[P], &mut self.alp_l[P], self.delay[P], input_l);
        self.d_l[P][3] = self.d_l[P][2];
        self.d_l[P][2] = self.d_l[P][1];
        self.d_l[P][1] = input_l;
        input_l = (self.d_l[P][1] + self.d_l[P][2] + self.d_l[P][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Q], &mut self.alp_l[Q], self.delay[Q], input_l);
        self.d_l[Q][3] = self.d_l[Q][2];
        self.d_l[Q][2] = self.d_l[Q][1];
        self.d_l[Q][1] = input_l;
        input_l = (self.d_l[Q][1] + self.d_l[Q][2] + self.d_l[Q][3]) / 3.0;
        input_l = allpass(&mut self.a_l[R], &mut self.alp_l[R], self.delay[R], input_l);
        self.d_l[R][3] = self.d_l[R][2];
        self.d_l[R][2] = self.d_l[R][1];
        self.d_l[R][1] = input_l;
        input_l = (self.d_l[R][1] + self.d_l[R][2] + self.d_l[R][3]) / 3.0;
        input_l = allpass(&mut self.a_l[S], &mut self.alp_l[S], self.delay[S], input_l);
        self.d_l[S][3] = self.d_l[S][2];
        self.d_l[S][2] = self.d_l[S][1];
        self.d_l[S][1] = input_l;
        input_l = (self.d_l[S][1] + self.d_l[S][2] + self.d_l[S][3]) / 3.0;
        input_l = allpass(&mut self.a_l[T], &mut self.alp_l[T], self.delay[T], input_l);
        self.d_l[T][3] = self.d_l[T][2];
        self.d_l[T][2] = self.d_l[T][1];
        self.d_l[T][1] = input_l;
        input_l = (self.d_l[T][1] + self.d_l[T][2] + self.d_l[T][3]) / 3.0;
        input_l = allpass(&mut self.a_l[U], &mut self.alp_l[U], self.delay[U], input_l);
        self.d_l[U][3] = self.d_l[U][2];
        self.d_l[U][2] = self.d_l[U][1];
        self.d_l[U][1] = input_l;
        input_l = (self.d_l[U][1] + self.d_l[U][2] + self.d_l[U][3]) / 3.0;
        input_l = allpass(&mut self.a_l[V], &mut self.alp_l[V], self.delay[V], input_l);
        self.d_l[V][3] = self.d_l[V][2];
        self.d_l[V][2] = self.d_l[V][1];
        self.d_l[V][1] = input_l;
        input_l = (self.d_l[V][1] + self.d_l[V][2] + self.d_l[V][3]) / 3.0;
        input_l = allpass(&mut self.a_l[W], &mut self.alp_l[W], self.delay[W], input_l);
        self.d_l[W][3] = self.d_l[W][2];
        self.d_l[W][2] = self.d_l[W][1];
        self.d_l[W][1] = input_l;
        input_l = (self.d_l[W][1] + self.d_l[W][2] + self.d_l[W][3]) / 3.0;
        input_l = allpass(&mut self.a_l[X], &mut self.alp_l[X], self.delay[X], input_l);
        self.d_l[X][3] = self.d_l[X][2];
        self.d_l[X][2] = self.d_l[X][1];
        self.d_l[X][1] = input_l;
        input_l = (self.d_l[X][1] + self.d_l[X][2] + self.d_l[X][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Y], &mut self.alp_l[Y], self.delay[Y], input_l);
        self.d_l[Y][3] = self.d_l[Y][2];
        self.d_l[Y][2] = self.d_l[Y][1];
        self.d_l[Y][1] = input_l;
        input_l = (self.d_l[Y][1] + self.d_l[Y][2] + self.d_l[Y][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Z], &mut self.alp_l[Z], self.delay[Z], input_l);
        self.d_l[Z][3] = self.d_l[Z][2];
        self.d_l[Z][2] = self.d_l[Z][1];
        self.d_l[Z][1] = input_l;
        input_l = (self.d_l[Z][1] + self.d_l[Z][2] + self.d_l[Z][3]) / 3.0;
        input_l = allpass(&mut self.o_l[A], &mut self.out_l[A], self.delay[A], input_l);
        self.d_l[A][6] = self.d_l[A][5];
        self.d_l[A][5] = self.d_l[A][4];
        self.d_l[A][4] = input_l;
        input_l = (self.d_l[Y][1] + self.d_l[A][5] + self.d_l[A][6]) / 3.0;
        input_l = allpass(&mut self.o_l[B], &mut self.out_l[B], self.delay[B], input_l);
        self.d_l[B][6] = self.d_l[B][5];
        self.d_l[B][5] = self.d_l[B][4];
        self.d_l[B][4] = input_l;
        input_l = (self.d_l[X][1] + self.d_l[B][5] + self.d_l[B][6]) / 3.0;
        input_l = allpass(&mut self.o_l[C], &mut self.out_l[C], self.delay[C], input_l);
        self.d_l[C][6] = self.d_l[C][5];
        self.d_l[C][5] = self.d_l[C][4];
        self.d_l[C][4] = input_l;
        input_l = (self.d_l[W][1] + self.d_l[C][5] + self.d_l[C][6]) / 3.0;
        input_l = allpass(&mut self.o_l[D], &mut self.out_l[D], self.delay[D], input_l);
        self.d_l[D][6] = self.d_l[D][5];
        self.d_l[D][5] = self.d_l[D][4];
        self.d_l[D][4] = input_l;
        input_l = (self.d_l[V][1] + self.d_l[D][5] + self.d_l[D][6]) / 3.0;
        input_l = allpass(&mut self.o_l[E], &mut self.out_l[E], self.delay[E], input_l);
        self.d_l[E][6] = self.d_l[E][5];
        self.d_l[E][5] = self.d_l[E][4];
        self.d_l[E][4] = input_l;
        input_l = (self.d_l[U][1] + self.d_l[E][5] + self.d_l[E][6]) / 3.0;
        input_l = allpass(&mut self.o_l[F], &mut self.out_l[F], self.delay[F], input_l);
        self.d_l[F][6] = self.d_l[F][5];
        self.d_l[F][5] = self.d_l[F][4];
        self.d_l[F][4] = input_l;
        input_l = (self.d_l[T][1] + self.d_l[F][5] + self.d_l[F][6]) / 3.0;
        input_l = allpass(&mut self.o_l[G], &mut self.out_l[G], self.delay[G], input_l);
        self.d_l[G][6] = self.d_l[G][5];
        self.d_l[G][5] = self.d_l[G][4];
        self.d_l[G][4] = input_l;
        input_l = (self.d_l[S][1] + self.d_l[G][5] + self.d_l[G][6]) / 3.0;
        input_l = allpass(&mut self.o_l[H], &mut self.out_l[H], self.delay[H], input_l);
        self.d_l[H][6] = self.d_l[H][5];
        self.d_l[H][5] = self.d_l[H][4];
        self.d_l[H][4] = input_l;
        input_l = (self.d_l[R][1] + self.d_l[H][5] + self.d_l[H][6]) / 3.0;
        input_l = allpass(&mut self.o_l[I], &mut self.out_l[I], self.delay[I], input_l);
        self.d_l[I][6] = self.d_l[I][5];
        self.d_l[I][5] = self.d_l[I][4];
        self.d_l[I][4] = input_l;
        input_l = (self.d_l[Q][1] + self.d_l[I][5] + self.d_l[I][6]) / 3.0;
        input_l = allpass(&mut self.o_l[J], &mut self.out_l[J], self.delay[J], input_l);
        self.d_l[J][6] = self.d_l[J][5];
        self.d_l[J][5] = self.d_l[J][4];
        self.d_l[J][4] = input_l;
        input_l = (self.d_l[P][1] + self.d_l[J][5] + self.d_l[J][6]) / 3.0;
        input_l = allpass(&mut self.o_l[K], &mut self.out_l[K], self.delay[K], input_l);
        self.d_l[K][6] = self.d_l[K][5];
        self.d_l[K][5] = self.d_l[K][4];
        self.d_l[K][4] = input_l;
        input_l = (self.d_l[O][1] + self.d_l[K][5] + self.d_l[K][6]) / 3.0;
        input_l = allpass(&mut self.o_l[L], &mut self.out_l[L], self.delay[L], input_l);
        self.d_l[L][6] = self.d_l[L][5];
        self.d_l[L][5] = self.d_l[L][4];
        self.d_l[L][4] = input_l;
        input_l = (self.d_l[N][1] + self.d_l[L][5] + self.d_l[L][6]) / 3.0;
        input_l = allpass(&mut self.o_l[M], &mut self.out_l[M], self.delay[M], input_l);
        self.d_l[M][6] = self.d_l[M][5];
        self.d_l[M][5] = self.d_l[M][4];
        self.d_l[M][4] = input_l;
        input_l = (self.d_l[M][1] + self.d_l[M][5] + self.d_l[M][6]) / 3.0;
        input_l = allpass(&mut self.o_l[N], &mut self.out_l[N], self.delay[N], input_l);
        self.d_l[N][6] = self.d_l[N][5];
        self.d_l[N][5] = self.d_l[N][4];
        self.d_l[N][4] = input_l;
        input_l = (self.d_l[L][1] + self.d_l[N][5] + self.d_l[N][6]) / 3.0;
        input_l = allpass(&mut self.o_l[O], &mut self.out_l[O], self.delay[O], input_l);
        self.d_l[O][6] = self.d_l[O][5];
        self.d_l[O][5] = self.d_l[O][4];
        self.d_l[O][4] = input_l;
        input_l = (self.d_l[K][1] + self.d_l[O][5] + self.d_l[O][6]) / 3.0;
        input_l = allpass(&mut self.o_l[P], &mut self.out_l[P], self.delay[P], input_l);
        self.d_l[P][6] = self.d_l[P][5];
        self.d_l[P][5] = self.d_l[P][4];
        self.d_l[P][4] = input_l;
        input_l = (self.d_l[J][1] + self.d_l[P][5] + self.d_l[P][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Q], &mut self.out_l[Q], self.delay[Q], input_l);
        self.d_l[Q][6] = self.d_l[Q][5];
        self.d_l[Q][5] = self.d_l[Q][4];
        self.d_l[Q][4] = input_l;
        input_l = (self.d_l[I][1] + self.d_l[Q][5] + self.d_l[Q][6]) / 3.0;
        input_l = allpass(&mut self.o_l[R], &mut self.out_l[R], self.delay[R], input_l);
        self.d_l[R][6] = self.d_l[R][5];
        self.d_l[R][5] = self.d_l[R][4];
        self.d_l[R][4] = input_l;
        input_l = (self.d_l[H][1] + self.d_l[R][5] + self.d_l[R][6]) / 3.0;
        input_l = allpass(&mut self.o_l[S], &mut self.out_l[S], self.delay[S], input_l);
        self.d_l[S][6] = self.d_l[S][5];
        self.d_l[S][5] = self.d_l[S][4];
        self.d_l[S][4] = input_l;
        input_l = (self.d_l[G][1] + self.d_l[S][5] + self.d_l[S][6]) / 3.0;
        input_l = allpass(&mut self.o_l[T], &mut self.out_l[T], self.delay[T], input_l);
        self.d_l[T][6] = self.d_l[T][5];
        self.d_l[T][5] = self.d_l[T][4];
        self.d_l[T][4] = input_l;
        input_l = (self.d_l[F][1] + self.d_l[T][5] + self.d_l[T][6]) / 3.0;
        input_l = allpass(&mut self.o_l[U], &mut self.out_l[U], self.delay[U], input_l);
        self.d_l[U][6] = self.d_l[U][5];
        self.d_l[U][5] = self.d_l[U][4];
        self.d_l[U][4] = input_l;
        input_l = (self.d_l[E][1] + self.d_l[U][5] + self.d_l[U][6]) / 3.0;
        input_l = allpass(&mut self.o_l[V], &mut self.out_l[V], self.delay[V], input_l);
        self.d_l[V][6] = self.d_l[V][5];
        self.d_l[V][5] = self.d_l[V][4];
        self.d_l[V][4] = input_l;
        input_l = (self.d_l[D][1] + self.d_l[V][5] + self.d_l[V][6]) / 3.0;
        input_l = allpass(&mut self.o_l[W], &mut self.out_l[W], self.delay[W], input_l);
        self.d_l[W][6] = self.d_l[W][5];
        self.d_l[W][5] = self.d_l[W][4];
        self.d_l[W][4] = input_l;
        input_l = (self.d_l[C][1] + self.d_l[W][5] + self.d_l[W][6]) / 3.0;
        input_l = allpass(&mut self.o_l[X], &mut self.out_l[X], self.delay[X], input_l);
        self.d_l[X][6] = self.d_l[X][5];
        self.d_l[X][5] = self.d_l[X][4];
        self.d_l[X][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[X][5] + self.d_l[X][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Y], &mut self.out_l[Y], self.delay[Y], input_l);
        self.d_l[Y][6] = self.d_l[Y][5];
        self.d_l[Y][5] = self.d_l[Y][4];
        self.d_l[Y][4] = input_l;
        input_l = (self.d_l[B][1] + self.d_l[Y][5] + self.d_l[Y][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Z], &mut self.out_l[Z], self.delay[Z], input_l);
        self.d_l[Z][6] = self.d_l[Z][5];
        self.d_l[Z][5] = self.d_l[Z][4];
        self.d_l[Z][4] = input_l;
        input_l = self.d_l[Z][5] + self.d_l[Z][6];
        input_l
    }

    /// Spring, the right channel: the plugin's `case 2` for it, statement for statement.
    fn spring_right(&mut self, mut input_r: f64) -> f64 {
        input_r = allpass(&mut self.a_r[A], &mut self.alp_r[A], self.delay[A], input_r);
        self.d_r[A][3] = self.d_r[A][2];
        self.d_r[A][2] = self.d_r[A][1];
        self.d_r[A][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[A][2] + self.d_r[A][3]) / 3.0;
        input_r = allpass(&mut self.a_r[B], &mut self.alp_r[B], self.delay[B], input_r);
        self.d_r[B][3] = self.d_r[B][2];
        self.d_r[B][2] = self.d_r[B][1];
        self.d_r[B][1] = input_r;
        input_r = (self.d_r[B][1] + self.d_r[B][2] + self.d_r[B][3]) / 3.0;
        input_r = allpass(&mut self.a_r[C], &mut self.alp_r[C], self.delay[C], input_r);
        self.d_r[C][3] = self.d_r[C][2];
        self.d_r[C][2] = self.d_r[C][1];
        self.d_r[C][1] = input_r;
        input_r = (self.d_r[C][1] + self.d_r[C][2] + self.d_r[C][3]) / 3.0;
        input_r = allpass(&mut self.a_r[D], &mut self.alp_r[D], self.delay[D], input_r);
        self.d_r[D][3] = self.d_r[D][2];
        self.d_r[D][2] = self.d_r[D][1];
        self.d_r[D][1] = input_r;
        input_r = (self.d_r[D][1] + self.d_r[D][2] + self.d_r[D][3]) / 3.0;
        input_r = allpass(&mut self.a_r[E], &mut self.alp_r[E], self.delay[E], input_r);
        self.d_r[E][3] = self.d_r[E][2];
        self.d_r[E][2] = self.d_r[E][1];
        self.d_r[E][1] = input_r;
        input_r = (self.d_r[E][1] + self.d_r[E][2] + self.d_r[E][3]) / 3.0;
        input_r = allpass(&mut self.a_r[F], &mut self.alp_r[F], self.delay[F], input_r);
        self.d_r[F][3] = self.d_r[F][2];
        self.d_r[F][2] = self.d_r[F][1];
        self.d_r[F][1] = input_r;
        input_r = (self.d_r[F][1] + self.d_r[F][2] + self.d_r[F][3]) / 3.0;
        input_r = allpass(&mut self.a_r[G], &mut self.alp_r[G], self.delay[G], input_r);
        self.d_r[G][3] = self.d_r[G][2];
        self.d_r[G][2] = self.d_r[G][1];
        self.d_r[G][1] = input_r;
        input_r = (self.d_r[G][1] + self.d_r[G][2] + self.d_r[G][3]) / 3.0;
        input_r = allpass(&mut self.a_r[H], &mut self.alp_r[H], self.delay[H], input_r);
        self.d_r[H][3] = self.d_r[H][2];
        self.d_r[H][2] = self.d_r[H][1];
        self.d_r[H][1] = input_r;
        input_r = (self.d_r[H][1] + self.d_r[H][2] + self.d_r[H][3]) / 3.0;
        input_r = allpass(&mut self.a_r[I], &mut self.alp_r[I], self.delay[I], input_r);
        self.d_r[I][3] = self.d_r[I][2];
        self.d_r[I][2] = self.d_r[I][1];
        self.d_r[I][1] = input_r;
        input_r = (self.d_r[I][1] + self.d_r[I][2] + self.d_r[I][3]) / 3.0;
        input_r = allpass(&mut self.a_r[J], &mut self.alp_r[J], self.delay[J], input_r);
        self.d_r[J][3] = self.d_r[J][2];
        self.d_r[J][2] = self.d_r[J][1];
        self.d_r[J][1] = input_r;
        input_r = (self.d_r[J][1] + self.d_r[J][2] + self.d_r[J][3]) / 3.0;
        input_r = allpass(&mut self.a_r[K], &mut self.alp_r[K], self.delay[K], input_r);
        self.d_r[K][3] = self.d_r[K][2];
        self.d_r[K][2] = self.d_r[K][1];
        self.d_r[K][1] = input_r;
        input_r = (self.d_r[K][1] + self.d_r[K][2] + self.d_r[K][3]) / 3.0;
        input_r = allpass(&mut self.a_r[L], &mut self.alp_r[L], self.delay[L], input_r);
        self.d_r[L][3] = self.d_r[L][2];
        self.d_r[L][2] = self.d_r[L][1];
        self.d_r[L][1] = input_r;
        input_r = (self.d_r[L][1] + self.d_r[L][2] + self.d_r[L][3]) / 3.0;
        input_r = allpass(&mut self.a_r[M], &mut self.alp_r[M], self.delay[M], input_r);
        self.d_r[M][3] = self.d_r[M][2];
        self.d_r[M][2] = self.d_r[M][1];
        self.d_r[M][1] = input_r;
        input_r = (self.d_r[M][1] + self.d_r[M][2] + self.d_r[M][3]) / 3.0;
        input_r = allpass(&mut self.a_r[N], &mut self.alp_r[N], self.delay[N], input_r);
        self.d_r[N][3] = self.d_r[N][2];
        self.d_r[N][2] = self.d_r[N][1];
        self.d_r[N][1] = input_r;
        input_r = (self.d_r[N][1] + self.d_r[N][2] + self.d_r[N][3]) / 3.0;
        input_r = allpass(&mut self.a_r[O], &mut self.alp_r[O], self.delay[O], input_r);
        self.d_r[O][3] = self.d_r[O][2];
        self.d_r[O][2] = self.d_r[O][1];
        self.d_r[O][1] = input_r;
        input_r = (self.d_r[O][1] + self.d_r[O][2] + self.d_r[O][3]) / 3.0;
        input_r = allpass(&mut self.a_r[P], &mut self.alp_r[P], self.delay[P], input_r);
        self.d_r[P][3] = self.d_r[P][2];
        self.d_r[P][2] = self.d_r[P][1];
        self.d_r[P][1] = input_r;
        input_r = (self.d_r[P][1] + self.d_r[P][2] + self.d_r[P][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Q], &mut self.alp_r[Q], self.delay[Q], input_r);
        self.d_r[Q][3] = self.d_r[Q][2];
        self.d_r[Q][2] = self.d_r[Q][1];
        self.d_r[Q][1] = input_r;
        input_r = (self.d_r[Q][1] + self.d_r[Q][2] + self.d_r[Q][3]) / 3.0;
        input_r = allpass(&mut self.a_r[R], &mut self.alp_r[R], self.delay[R], input_r);
        self.d_r[R][3] = self.d_r[R][2];
        self.d_r[R][2] = self.d_r[R][1];
        self.d_r[R][1] = input_r;
        input_r = (self.d_r[R][1] + self.d_r[R][2] + self.d_r[R][3]) / 3.0;
        input_r = allpass(&mut self.a_r[S], &mut self.alp_r[S], self.delay[S], input_r);
        self.d_r[S][3] = self.d_r[S][2];
        self.d_r[S][2] = self.d_r[S][1];
        self.d_r[S][1] = input_r;
        input_r = (self.d_r[S][1] + self.d_r[S][2] + self.d_r[S][3]) / 3.0;
        input_r = allpass(&mut self.a_r[T], &mut self.alp_r[T], self.delay[T], input_r);
        self.d_r[T][3] = self.d_r[T][2];
        self.d_r[T][2] = self.d_r[T][1];
        self.d_r[T][1] = input_r;
        input_r = (self.d_r[T][1] + self.d_r[T][2] + self.d_r[T][3]) / 3.0;
        input_r = allpass(&mut self.a_r[U], &mut self.alp_r[U], self.delay[U], input_r);
        self.d_r[U][3] = self.d_r[U][2];
        self.d_r[U][2] = self.d_r[U][1];
        self.d_r[U][1] = input_r;
        input_r = (self.d_r[U][1] + self.d_r[U][2] + self.d_r[U][3]) / 3.0;
        input_r = allpass(&mut self.a_r[V], &mut self.alp_r[V], self.delay[V], input_r);
        self.d_r[V][3] = self.d_r[V][2];
        self.d_r[V][2] = self.d_r[V][1];
        self.d_r[V][1] = input_r;
        input_r = (self.d_r[V][1] + self.d_r[V][2] + self.d_r[V][3]) / 3.0;
        input_r = allpass(&mut self.a_r[W], &mut self.alp_r[W], self.delay[W], input_r);
        self.d_r[W][3] = self.d_r[W][2];
        self.d_r[W][2] = self.d_r[W][1];
        self.d_r[W][1] = input_r;
        input_r = (self.d_r[W][1] + self.d_r[W][2] + self.d_r[W][3]) / 3.0;
        input_r = allpass(&mut self.a_r[X], &mut self.alp_r[X], self.delay[X], input_r);
        self.d_r[X][3] = self.d_r[X][2];
        self.d_r[X][2] = self.d_r[X][1];
        self.d_r[X][1] = input_r;
        input_r = (self.d_r[X][1] + self.d_r[X][2] + self.d_r[X][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Y], &mut self.alp_r[Y], self.delay[Y], input_r);
        self.d_r[Y][3] = self.d_r[Y][2];
        self.d_r[Y][2] = self.d_r[Y][1];
        self.d_r[Y][1] = input_r;
        input_r = (self.d_r[Y][1] + self.d_r[Y][2] + self.d_r[Y][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Z], &mut self.alp_r[Z], self.delay[Z], input_r);
        self.d_r[Z][3] = self.d_r[Z][2];
        self.d_r[Z][2] = self.d_r[Z][1];
        self.d_r[Z][1] = input_r;
        input_r = (self.d_r[Z][1] + self.d_r[Z][2] + self.d_r[Z][3]) / 3.0;
        input_r = allpass(&mut self.o_r[A], &mut self.out_r[A], self.delay[A], input_r);
        self.d_r[A][6] = self.d_r[A][5];
        self.d_r[A][5] = self.d_r[A][4];
        self.d_r[A][4] = input_r;
        input_r = (self.d_r[Y][1] + self.d_r[A][5] + self.d_r[A][6]) / 3.0;
        input_r = allpass(&mut self.o_r[B], &mut self.out_r[B], self.delay[B], input_r);
        self.d_r[B][6] = self.d_r[B][5];
        self.d_r[B][5] = self.d_r[B][4];
        self.d_r[B][4] = input_r;
        input_r = (self.d_r[X][1] + self.d_r[B][5] + self.d_r[B][6]) / 3.0;
        input_r = allpass(&mut self.o_r[C], &mut self.out_r[C], self.delay[C], input_r);
        self.d_r[C][6] = self.d_r[C][5];
        self.d_r[C][5] = self.d_r[C][4];
        self.d_r[C][4] = input_r;
        input_r = (self.d_r[W][1] + self.d_r[C][5] + self.d_r[C][6]) / 3.0;
        input_r = allpass(&mut self.o_r[D], &mut self.out_r[D], self.delay[D], input_r);
        self.d_r[D][6] = self.d_r[D][5];
        self.d_r[D][5] = self.d_r[D][4];
        self.d_r[D][4] = input_r;
        input_r = (self.d_r[V][1] + self.d_r[D][5] + self.d_r[D][6]) / 3.0;
        input_r = allpass(&mut self.o_r[E], &mut self.out_r[E], self.delay[E], input_r);
        self.d_r[E][6] = self.d_r[E][5];
        self.d_r[E][5] = self.d_r[E][4];
        self.d_r[E][4] = input_r;
        input_r = (self.d_r[U][1] + self.d_r[E][5] + self.d_r[E][6]) / 3.0;
        input_r = allpass(&mut self.o_r[F], &mut self.out_r[F], self.delay[F], input_r);
        self.d_r[F][6] = self.d_r[F][5];
        self.d_r[F][5] = self.d_r[F][4];
        self.d_r[F][4] = input_r;
        input_r = (self.d_r[T][1] + self.d_r[F][5] + self.d_r[F][6]) / 3.0;
        input_r = allpass(&mut self.o_r[G], &mut self.out_r[G], self.delay[G], input_r);
        self.d_r[G][6] = self.d_r[G][5];
        self.d_r[G][5] = self.d_r[G][4];
        self.d_r[G][4] = input_r;
        input_r = (self.d_r[S][1] + self.d_r[G][5] + self.d_r[G][6]) / 3.0;
        input_r = allpass(&mut self.o_r[H], &mut self.out_r[H], self.delay[H], input_r);
        self.d_r[H][6] = self.d_r[H][5];
        self.d_r[H][5] = self.d_r[H][4];
        self.d_r[H][4] = input_r;
        input_r = (self.d_r[R][1] + self.d_r[H][5] + self.d_r[H][6]) / 3.0;
        input_r = allpass(&mut self.o_r[I], &mut self.out_r[I], self.delay[I], input_r);
        self.d_r[I][6] = self.d_r[I][5];
        self.d_r[I][5] = self.d_r[I][4];
        self.d_r[I][4] = input_r;
        input_r = (self.d_r[Q][1] + self.d_r[I][5] + self.d_r[I][6]) / 3.0;
        input_r = allpass(&mut self.o_r[J], &mut self.out_r[J], self.delay[J], input_r);
        self.d_r[J][6] = self.d_r[J][5];
        self.d_r[J][5] = self.d_r[J][4];
        self.d_r[J][4] = input_r;
        input_r = (self.d_r[P][1] + self.d_r[J][5] + self.d_r[J][6]) / 3.0;
        input_r = allpass(&mut self.o_r[K], &mut self.out_r[K], self.delay[K], input_r);
        self.d_r[K][6] = self.d_r[K][5];
        self.d_r[K][5] = self.d_r[K][4];
        self.d_r[K][4] = input_r;
        input_r = (self.d_r[O][1] + self.d_r[K][5] + self.d_r[K][6]) / 3.0;
        input_r = allpass(&mut self.o_r[L], &mut self.out_r[L], self.delay[L], input_r);
        self.d_r[L][6] = self.d_r[L][5];
        self.d_r[L][5] = self.d_r[L][4];
        self.d_r[L][4] = input_r;
        input_r = (self.d_r[N][1] + self.d_r[L][5] + self.d_r[L][6]) / 3.0;
        input_r = allpass(&mut self.o_r[M], &mut self.out_r[M], self.delay[M], input_r);
        self.d_r[M][6] = self.d_r[M][5];
        self.d_r[M][5] = self.d_r[M][4];
        self.d_r[M][4] = input_r;
        input_r = (self.d_r[M][1] + self.d_r[M][5] + self.d_r[M][6]) / 3.0;
        input_r = allpass(&mut self.o_r[N], &mut self.out_r[N], self.delay[N], input_r);
        self.d_r[N][6] = self.d_r[N][5];
        self.d_r[N][5] = self.d_r[N][4];
        self.d_r[N][4] = input_r;
        input_r = (self.d_r[L][1] + self.d_r[N][5] + self.d_r[N][6]) / 3.0;
        input_r = allpass(&mut self.o_r[O], &mut self.out_r[O], self.delay[O], input_r);
        self.d_r[O][6] = self.d_r[O][5];
        self.d_r[O][5] = self.d_r[O][4];
        self.d_r[O][4] = input_r;
        input_r = (self.d_r[K][1] + self.d_r[O][5] + self.d_r[O][6]) / 3.0;
        input_r = allpass(&mut self.o_r[P], &mut self.out_r[P], self.delay[P], input_r);
        self.d_r[P][6] = self.d_r[P][5];
        self.d_r[P][5] = self.d_r[P][4];
        self.d_r[P][4] = input_r;
        input_r = (self.d_r[J][1] + self.d_r[P][5] + self.d_r[P][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Q], &mut self.out_r[Q], self.delay[Q], input_r);
        self.d_r[Q][6] = self.d_r[Q][5];
        self.d_r[Q][5] = self.d_r[Q][4];
        self.d_r[Q][4] = input_r;
        input_r = (self.d_r[I][1] + self.d_r[Q][5] + self.d_r[Q][6]) / 3.0;
        input_r = allpass(&mut self.o_r[R], &mut self.out_r[R], self.delay[R], input_r);
        self.d_r[R][6] = self.d_r[R][5];
        self.d_r[R][5] = self.d_r[R][4];
        self.d_r[R][4] = input_r;
        input_r = (self.d_r[H][1] + self.d_r[R][5] + self.d_r[R][6]) / 3.0;
        input_r = allpass(&mut self.o_r[S], &mut self.out_r[S], self.delay[S], input_r);
        self.d_r[S][6] = self.d_r[S][5];
        self.d_r[S][5] = self.d_r[S][4];
        self.d_r[S][4] = input_r;
        input_r = (self.d_r[G][1] + self.d_r[S][5] + self.d_r[S][6]) / 3.0;
        input_r = allpass(&mut self.o_r[T], &mut self.out_r[T], self.delay[T], input_r);
        self.d_r[T][6] = self.d_r[T][5];
        self.d_r[T][5] = self.d_r[T][4];
        self.d_r[T][4] = input_r;
        input_r = (self.d_r[F][1] + self.d_r[T][5] + self.d_r[T][6]) / 3.0;
        input_r = allpass(&mut self.o_r[U], &mut self.out_r[U], self.delay[U], input_r);
        self.d_r[U][6] = self.d_r[U][5];
        self.d_r[U][5] = self.d_r[U][4];
        self.d_r[U][4] = input_r;
        input_r = (self.d_r[E][1] + self.d_r[U][5] + self.d_r[U][6]) / 3.0;
        input_r = allpass(&mut self.o_r[V], &mut self.out_r[V], self.delay[V], input_r);
        self.d_r[V][6] = self.d_r[V][5];
        self.d_r[V][5] = self.d_r[V][4];
        self.d_r[V][4] = input_r;
        input_r = (self.d_r[D][1] + self.d_r[V][5] + self.d_r[V][6]) / 3.0;
        input_r = allpass(&mut self.o_r[W], &mut self.out_r[W], self.delay[W], input_r);
        self.d_r[W][6] = self.d_r[W][5];
        self.d_r[W][5] = self.d_r[W][4];
        self.d_r[W][4] = input_r;
        input_r = (self.d_r[C][1] + self.d_r[W][5] + self.d_r[W][6]) / 3.0;
        input_r = allpass(&mut self.o_r[X], &mut self.out_r[X], self.delay[X], input_r);
        self.d_r[X][6] = self.d_r[X][5];
        self.d_r[X][5] = self.d_r[X][4];
        self.d_r[X][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[X][5] + self.d_r[X][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Y], &mut self.out_r[Y], self.delay[Y], input_r);
        self.d_r[Y][6] = self.d_r[Y][5];
        self.d_r[Y][5] = self.d_r[Y][4];
        self.d_r[Y][4] = input_r;
        input_r = (self.d_r[B][1] + self.d_r[Y][5] + self.d_r[Y][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Z], &mut self.out_r[Z], self.delay[Z], input_r);
        self.d_r[Z][6] = self.d_r[Z][5];
        self.d_r[Z][5] = self.d_r[Z][4];
        self.d_r[Z][4] = input_r;
        input_r = self.d_r[Z][5] + self.d_r[Z][6];
        input_r
    }

    /// Tiled, the left channel: the plugin's `case 3` for it, statement for statement.
    fn tiled_left(&mut self, mut input_l: f64) -> f64 {
        input_l = allpass(&mut self.a_l[A], &mut self.alp_l[A], self.delay[A], input_l);
        self.d_l[A][2] = self.d_l[A][1];
        self.d_l[A][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[A][2]) / 2.0;
        input_l = allpass(&mut self.a_l[B], &mut self.alp_l[B], self.delay[B], input_l);
        self.d_l[B][2] = self.d_l[B][1];
        self.d_l[B][1] = input_l;
        input_l = (self.d_l[B][1] + self.d_l[B][2]) / 2.0;
        input_l = allpass(&mut self.a_l[C], &mut self.alp_l[C], self.delay[C], input_l);
        self.d_l[C][2] = self.d_l[C][1];
        self.d_l[C][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[C][2]) / 2.0;
        input_l = allpass(&mut self.a_l[D], &mut self.alp_l[D], self.delay[D], input_l);
        self.d_l[D][2] = self.d_l[D][1];
        self.d_l[D][1] = input_l;
        input_l = (self.d_l[D][1] + self.d_l[D][2]) / 2.0;
        input_l = allpass(&mut self.a_l[E], &mut self.alp_l[E], self.delay[E], input_l);
        self.d_l[E][2] = self.d_l[E][1];
        self.d_l[E][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[E][2]) / 2.0;
        input_l = allpass(&mut self.a_l[F], &mut self.alp_l[F], self.delay[F], input_l);
        self.d_l[F][2] = self.d_l[F][1];
        self.d_l[F][1] = input_l;
        input_l = (self.d_l[F][1] + self.d_l[F][2]) / 2.0;
        input_l = allpass(&mut self.a_l[G], &mut self.alp_l[G], self.delay[G], input_l);
        self.d_l[G][2] = self.d_l[G][1];
        self.d_l[G][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[G][2]) / 2.0;
        input_l = allpass(&mut self.a_l[H], &mut self.alp_l[H], self.delay[H], input_l);
        self.d_l[H][2] = self.d_l[H][1];
        self.d_l[H][1] = input_l;
        input_l = (self.d_l[H][1] + self.d_l[H][2]) / 2.0;
        input_l = allpass(&mut self.a_l[I], &mut self.alp_l[I], self.delay[I], input_l);
        self.d_l[I][2] = self.d_l[I][1];
        self.d_l[I][1] = input_l;
        input_l = (self.d_l[I][1] + self.d_l[I][2]) / 2.0;
        input_l = allpass(&mut self.a_l[J], &mut self.alp_l[J], self.delay[J], input_l);
        self.d_l[J][2] = self.d_l[J][1];
        self.d_l[J][1] = input_l;
        input_l = (self.d_l[J][1] + self.d_l[J][2]) / 2.0;
        input_l = allpass(&mut self.a_l[K], &mut self.alp_l[K], self.delay[K], input_l);
        self.d_l[K][2] = self.d_l[K][1];
        self.d_l[K][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[K][2]) / 2.0;
        input_l = allpass(&mut self.a_l[L], &mut self.alp_l[L], self.delay[L], input_l);
        self.d_l[L][2] = self.d_l[L][1];
        self.d_l[L][1] = input_l;
        input_l = (self.d_l[L][1] + self.d_l[L][2]) / 2.0;
        input_l = allpass(&mut self.a_l[M], &mut self.alp_l[M], self.delay[M], input_l);
        self.d_l[M][2] = self.d_l[M][1];
        self.d_l[M][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[M][2]) / 2.0;
        input_l = allpass(&mut self.a_l[N], &mut self.alp_l[N], self.delay[N], input_l);
        self.d_l[N][2] = self.d_l[N][1];
        self.d_l[N][1] = input_l;
        input_l = (self.d_l[N][1] + self.d_l[N][2]) / 2.0;
        input_l = allpass(&mut self.a_l[O], &mut self.alp_l[O], self.delay[O], input_l);
        self.d_l[O][2] = self.d_l[O][1];
        self.d_l[O][1] = input_l;
        input_l = (self.d_l[O][1] + self.d_l[O][2]) / 2.0;
        input_l = allpass(&mut self.a_l[P], &mut self.alp_l[P], self.delay[P], input_l);
        self.d_l[P][2] = self.d_l[P][1];
        self.d_l[P][1] = input_l;
        input_l = (self.d_l[P][1] + self.d_l[P][2]) / 2.0;
        input_l = allpass(&mut self.a_l[Q], &mut self.alp_l[Q], self.delay[Q], input_l);
        self.d_l[Q][2] = self.d_l[Q][1];
        self.d_l[Q][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[Q][2]) / 2.0;
        input_l = allpass(&mut self.a_l[R], &mut self.alp_l[R], self.delay[R], input_l);
        self.d_l[R][2] = self.d_l[R][1];
        self.d_l[R][1] = input_l;
        input_l = (self.d_l[R][1] + self.d_l[R][2]) / 2.0;
        input_l = allpass(&mut self.a_l[S], &mut self.alp_l[S], self.delay[S], input_l);
        self.d_l[S][2] = self.d_l[S][1];
        self.d_l[S][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[S][2]) / 2.0;
        input_l = allpass(&mut self.a_l[T], &mut self.alp_l[T], self.delay[T], input_l);
        self.d_l[T][2] = self.d_l[T][1];
        self.d_l[T][1] = input_l;
        input_l = (self.d_l[T][1] + self.d_l[T][2]) / 2.0;
        input_l = allpass(&mut self.a_l[U], &mut self.alp_l[U], self.delay[U], input_l);
        self.d_l[U][2] = self.d_l[U][1];
        self.d_l[U][1] = input_l;
        input_l = (self.d_l[U][1] + self.d_l[U][2]) / 2.0;
        input_l = allpass(&mut self.a_l[V], &mut self.alp_l[V], self.delay[V], input_l);
        self.d_l[V][2] = self.d_l[V][1];
        self.d_l[V][1] = input_l;
        input_l = (self.d_l[V][1] + self.d_l[V][2]) / 2.0;
        input_l = allpass(&mut self.a_l[W], &mut self.alp_l[W], self.delay[W], input_l);
        self.d_l[W][2] = self.d_l[W][1];
        self.d_l[W][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[W][2]) / 2.0;
        input_l = allpass(&mut self.a_l[X], &mut self.alp_l[X], self.delay[X], input_l);
        self.d_l[X][2] = self.d_l[X][1];
        self.d_l[X][1] = input_l;
        input_l = (self.d_l[X][1] + self.d_l[X][2]) / 2.0;
        input_l = allpass(&mut self.a_l[Y], &mut self.alp_l[Y], self.delay[Y], input_l);
        self.d_l[Y][2] = self.d_l[Y][1];
        self.d_l[Y][1] = input_l;
        input_l = (self.d_l[Y][1] + self.d_l[Y][2]) / 2.0;
        input_l = allpass(&mut self.a_l[Z], &mut self.alp_l[Z], self.delay[Z], input_l);
        self.d_l[Z][2] = self.d_l[Z][1];
        self.d_l[Z][1] = input_l;
        input_l = (self.d_l[Z][1] + self.d_l[Z][2]) / 2.0;
        input_l = allpass(&mut self.o_l[A], &mut self.out_l[A], self.delay[A], input_l);
        self.d_l[A][5] = self.d_l[A][4];
        self.d_l[A][4] = input_l;
        input_l = (self.d_l[A][4] + self.d_l[A][5]) / 2.0;
        input_l = allpass(&mut self.o_l[B], &mut self.out_l[B], self.delay[B], input_l);
        self.d_l[B][5] = self.d_l[B][4];
        self.d_l[B][4] = input_l;
        input_l = (self.d_l[B][4] + self.d_l[B][5]) / 2.0;
        input_l = allpass(&mut self.o_l[C], &mut self.out_l[C], self.delay[C], input_l);
        self.d_l[C][5] = self.d_l[C][4];
        self.d_l[C][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[C][5]) / 2.0;
        input_l = allpass(&mut self.o_l[D], &mut self.out_l[D], self.delay[D], input_l);
        self.d_l[D][5] = self.d_l[D][4];
        self.d_l[D][4] = input_l;
        input_l = (self.d_l[D][4] + self.d_l[D][5]) / 2.0;
        input_l = allpass(&mut self.o_l[E], &mut self.out_l[E], self.delay[E], input_l);
        self.d_l[E][5] = self.d_l[E][4];
        self.d_l[E][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[E][5]) / 2.0;
        input_l = allpass(&mut self.o_l[F], &mut self.out_l[F], self.delay[F], input_l);
        self.d_l[F][5] = self.d_l[F][4];
        self.d_l[F][4] = input_l;
        input_l = (self.d_l[F][4] + self.d_l[F][5]) / 2.0;
        input_l = allpass(&mut self.o_l[G], &mut self.out_l[G], self.delay[G], input_l);
        self.d_l[G][5] = self.d_l[G][4];
        self.d_l[G][4] = input_l;
        input_l = (self.d_l[G][4] + self.d_l[G][5]) / 2.0;
        input_l = allpass(&mut self.o_l[H], &mut self.out_l[H], self.delay[H], input_l);
        self.d_l[H][5] = self.d_l[H][4];
        self.d_l[H][4] = input_l;
        input_l = (self.d_l[H][4] + self.d_l[H][5]) / 2.0;
        input_l = allpass(&mut self.o_l[I], &mut self.out_l[I], self.delay[I], input_l);
        self.d_l[I][5] = self.d_l[I][4];
        self.d_l[I][4] = input_l;
        input_l = (self.d_l[I][4] + self.d_l[I][5]) / 2.0;
        input_l = allpass(&mut self.o_l[J], &mut self.out_l[J], self.delay[J], input_l);
        self.d_l[J][5] = self.d_l[J][4];
        self.d_l[J][4] = input_l;
        input_l = (self.d_l[J][4] + self.d_l[J][5]) / 2.0;
        input_l = allpass(&mut self.o_l[K], &mut self.out_l[K], self.delay[K], input_l);
        self.d_l[K][5] = self.d_l[K][4];
        self.d_l[K][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[K][5]) / 2.0;
        input_l = allpass(&mut self.o_l[L], &mut self.out_l[L], self.delay[L], input_l);
        self.d_l[L][5] = self.d_l[L][4];
        self.d_l[L][4] = input_l;
        input_l = (self.d_l[L][4] + self.d_l[L][5]) / 2.0;
        input_l = allpass(&mut self.o_l[M], &mut self.out_l[M], self.delay[M], input_l);
        self.d_l[M][5] = self.d_l[M][4];
        self.d_l[M][4] = input_l;
        input_l = (self.d_l[M][4] + self.d_l[M][5]) / 2.0;
        input_l = allpass(&mut self.o_l[N], &mut self.out_l[N], self.delay[N], input_l);
        self.d_l[N][5] = self.d_l[N][4];
        self.d_l[N][4] = input_l;
        input_l = (self.d_l[N][4] + self.d_l[N][5]) / 2.0;
        input_l = allpass(&mut self.o_l[O], &mut self.out_l[O], self.delay[O], input_l);
        self.d_l[O][5] = self.d_l[O][4];
        self.d_l[O][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[O][5]) / 2.0;
        input_l = allpass(&mut self.o_l[P], &mut self.out_l[P], self.delay[P], input_l);
        self.d_l[P][5] = self.d_l[P][4];
        self.d_l[P][4] = input_l;
        input_l = (self.d_l[P][4] + self.d_l[P][5]) / 2.0;
        input_l = allpass(&mut self.o_l[Q], &mut self.out_l[Q], self.delay[Q], input_l);
        self.d_l[Q][5] = self.d_l[Q][4];
        self.d_l[Q][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[Q][5]) / 2.0;
        input_l = allpass(&mut self.o_l[R], &mut self.out_l[R], self.delay[R], input_l);
        self.d_l[R][5] = self.d_l[R][4];
        self.d_l[R][4] = input_l;
        input_l = (self.d_l[R][4] + self.d_l[R][5]) / 2.0;
        input_l = allpass(&mut self.o_l[S], &mut self.out_l[S], self.delay[S], input_l);
        self.d_l[S][5] = self.d_l[S][4];
        self.d_l[S][4] = input_l;
        input_l = (self.d_l[S][4] + self.d_l[S][5]) / 2.0;
        input_l = allpass(&mut self.o_l[T], &mut self.out_l[T], self.delay[T], input_l);
        self.d_l[T][5] = self.d_l[T][4];
        self.d_l[T][4] = input_l;
        input_l = (self.d_l[T][4] + self.d_l[T][5]) / 2.0;
        input_l = allpass(&mut self.o_l[U], &mut self.out_l[U], self.delay[U], input_l);
        self.d_l[U][5] = self.d_l[U][4];
        self.d_l[U][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[U][5]) / 2.0;
        input_l = allpass(&mut self.o_l[V], &mut self.out_l[V], self.delay[V], input_l);
        self.d_l[V][5] = self.d_l[V][4];
        self.d_l[V][4] = input_l;
        input_l = (self.d_l[V][4] + self.d_l[V][5]) / 2.0;
        input_l = allpass(&mut self.o_l[W], &mut self.out_l[W], self.delay[W], input_l);
        self.d_l[W][5] = self.d_l[W][4];
        self.d_l[W][4] = input_l;
        input_l = (self.d_l[W][4] + self.d_l[W][5]) / 2.0;
        input_l = allpass(&mut self.o_l[X], &mut self.out_l[X], self.delay[X], input_l);
        self.d_l[X][5] = self.d_l[X][4];
        self.d_l[X][4] = input_l;
        input_l = (self.d_l[X][4] + self.d_l[X][5]) / 2.0;
        input_l = allpass(&mut self.o_l[Y], &mut self.out_l[Y], self.delay[Y], input_l);
        self.d_l[Y][5] = self.d_l[Y][4];
        self.d_l[Y][4] = input_l;
        input_l = (self.d_l[Y][4] + self.d_l[Y][5]) / 2.0;
        input_l = allpass(&mut self.o_l[Z], &mut self.out_l[Z], self.delay[Z], input_l);
        self.d_l[Z][5] = self.d_l[Z][4];
        self.d_l[Z][4] = input_l;
        input_l = self.d_l[Z][4] + self.d_l[Z][5];
        input_l
    }

    /// Tiled, the right channel: the plugin's `case 3` for it, statement for statement.
    fn tiled_right(&mut self, mut input_r: f64) -> f64 {
        input_r = allpass(&mut self.a_r[A], &mut self.alp_r[A], self.delay[A], input_r);
        self.d_r[A][2] = self.d_r[A][1];
        self.d_r[A][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[A][2]) / 2.0;
        input_r = allpass(&mut self.a_r[B], &mut self.alp_r[B], self.delay[B], input_r);
        self.d_r[B][2] = self.d_r[B][1];
        self.d_r[B][1] = input_r;
        input_r = (self.d_r[B][1] + self.d_r[B][2]) / 2.0;
        input_r = allpass(&mut self.a_r[C], &mut self.alp_r[C], self.delay[C], input_r);
        self.d_r[C][2] = self.d_r[C][1];
        self.d_r[C][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[C][2]) / 2.0;
        input_r = allpass(&mut self.a_r[D], &mut self.alp_r[D], self.delay[D], input_r);
        self.d_r[D][2] = self.d_r[D][1];
        self.d_r[D][1] = input_r;
        input_r = (self.d_r[D][1] + self.d_r[D][2]) / 2.0;
        input_r = allpass(&mut self.a_r[E], &mut self.alp_r[E], self.delay[E], input_r);
        self.d_r[E][2] = self.d_r[E][1];
        self.d_r[E][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[E][2]) / 2.0;
        input_r = allpass(&mut self.a_r[F], &mut self.alp_r[F], self.delay[F], input_r);
        self.d_r[F][2] = self.d_r[F][1];
        self.d_r[F][1] = input_r;
        input_r = (self.d_r[F][1] + self.d_r[F][2]) / 2.0;
        input_r = allpass(&mut self.a_r[G], &mut self.alp_r[G], self.delay[G], input_r);
        self.d_r[G][2] = self.d_r[G][1];
        self.d_r[G][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[G][2]) / 2.0;
        input_r = allpass(&mut self.a_r[H], &mut self.alp_r[H], self.delay[H], input_r);
        self.d_r[H][2] = self.d_r[H][1];
        self.d_r[H][1] = input_r;
        input_r = (self.d_r[H][1] + self.d_r[H][2]) / 2.0;
        input_r = allpass(&mut self.a_r[I], &mut self.alp_r[I], self.delay[I], input_r);
        self.d_r[I][2] = self.d_r[I][1];
        self.d_r[I][1] = input_r;
        input_r = (self.d_r[I][1] + self.d_r[I][2]) / 2.0;
        input_r = allpass(&mut self.a_r[J], &mut self.alp_r[J], self.delay[J], input_r);
        self.d_r[J][2] = self.d_r[J][1];
        self.d_r[J][1] = input_r;
        input_r = (self.d_r[J][1] + self.d_r[J][2]) / 2.0;
        input_r = allpass(&mut self.a_r[K], &mut self.alp_r[K], self.delay[K], input_r);
        self.d_r[K][2] = self.d_r[K][1];
        self.d_r[K][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[K][2]) / 2.0;
        input_r = allpass(&mut self.a_r[L], &mut self.alp_r[L], self.delay[L], input_r);
        self.d_r[L][2] = self.d_r[L][1];
        self.d_r[L][1] = input_r;
        input_r = (self.d_r[L][1] + self.d_r[L][2]) / 2.0;
        input_r = allpass(&mut self.a_r[M], &mut self.alp_r[M], self.delay[M], input_r);
        self.d_r[M][2] = self.d_r[M][1];
        self.d_r[M][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[M][2]) / 2.0;
        input_r = allpass(&mut self.a_r[N], &mut self.alp_r[N], self.delay[N], input_r);
        self.d_r[N][2] = self.d_r[N][1];
        self.d_r[N][1] = input_r;
        input_r = (self.d_r[N][1] + self.d_r[N][2]) / 2.0;
        input_r = allpass(&mut self.a_r[O], &mut self.alp_r[O], self.delay[O], input_r);
        self.d_r[O][2] = self.d_r[O][1];
        self.d_r[O][1] = input_r;
        input_r = (self.d_r[O][1] + self.d_r[O][2]) / 2.0;
        input_r = allpass(&mut self.a_r[P], &mut self.alp_r[P], self.delay[P], input_r);
        self.d_r[P][2] = self.d_r[P][1];
        self.d_r[P][1] = input_r;
        input_r = (self.d_r[P][1] + self.d_r[P][2]) / 2.0;
        input_r = allpass(&mut self.a_r[Q], &mut self.alp_r[Q], self.delay[Q], input_r);
        self.d_r[Q][2] = self.d_r[Q][1];
        self.d_r[Q][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[Q][2]) / 2.0;
        input_r = allpass(&mut self.a_r[R], &mut self.alp_r[R], self.delay[R], input_r);
        self.d_r[R][2] = self.d_r[R][1];
        self.d_r[R][1] = input_r;
        input_r = (self.d_r[R][1] + self.d_r[R][2]) / 2.0;
        input_r = allpass(&mut self.a_r[S], &mut self.alp_r[S], self.delay[S], input_r);
        self.d_r[S][2] = self.d_r[S][1];
        self.d_r[S][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[S][2]) / 2.0;
        input_r = allpass(&mut self.a_r[T], &mut self.alp_r[T], self.delay[T], input_r);
        self.d_r[T][2] = self.d_r[T][1];
        self.d_r[T][1] = input_r;
        input_r = (self.d_r[T][1] + self.d_r[T][2]) / 2.0;
        input_r = allpass(&mut self.a_r[U], &mut self.alp_r[U], self.delay[U], input_r);
        self.d_r[U][2] = self.d_r[U][1];
        self.d_r[U][1] = input_r;
        input_r = (self.d_r[U][1] + self.d_r[U][2]) / 2.0;
        input_r = allpass(&mut self.a_r[V], &mut self.alp_r[V], self.delay[V], input_r);
        self.d_r[V][2] = self.d_r[V][1];
        self.d_r[V][1] = input_r;
        input_r = (self.d_r[V][1] + self.d_r[V][2]) / 2.0;
        input_r = allpass(&mut self.a_r[W], &mut self.alp_r[W], self.delay[W], input_r);
        self.d_r[W][2] = self.d_r[W][1];
        self.d_r[W][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[W][2]) / 2.0;
        input_r = allpass(&mut self.a_r[X], &mut self.alp_r[X], self.delay[X], input_r);
        self.d_r[X][2] = self.d_r[X][1];
        self.d_r[X][1] = input_r;
        input_r = (self.d_r[X][1] + self.d_r[X][2]) / 2.0;
        input_r = allpass(&mut self.a_r[Y], &mut self.alp_r[Y], self.delay[Y], input_r);
        self.d_r[Y][2] = self.d_r[Y][1];
        self.d_r[Y][1] = input_r;
        input_r = (self.d_r[Y][1] + self.d_r[Y][2]) / 2.0;
        input_r = allpass(&mut self.a_r[Z], &mut self.alp_r[Z], self.delay[Z], input_r);
        self.d_r[Z][2] = self.d_r[Z][1];
        self.d_r[Z][1] = input_r;
        input_r = (self.d_r[Z][1] + self.d_r[Z][2]) / 2.0;
        input_r = allpass(&mut self.o_r[A], &mut self.out_r[A], self.delay[A], input_r);
        self.d_r[A][5] = self.d_r[A][4];
        self.d_r[A][4] = input_r;
        input_r = (self.d_r[A][4] + self.d_r[A][5]) / 2.0;
        input_r = allpass(&mut self.o_r[B], &mut self.out_r[B], self.delay[B], input_r);
        self.d_r[B][5] = self.d_r[B][4];
        self.d_r[B][4] = input_r;
        input_r = (self.d_r[B][4] + self.d_r[B][5]) / 2.0;
        input_r = allpass(&mut self.o_r[C], &mut self.out_r[C], self.delay[C], input_r);
        self.d_r[C][5] = self.d_r[C][4];
        self.d_r[C][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[C][5]) / 2.0;
        input_r = allpass(&mut self.o_r[D], &mut self.out_r[D], self.delay[D], input_r);
        self.d_r[D][5] = self.d_r[D][4];
        self.d_r[D][4] = input_r;
        input_r = (self.d_r[D][4] + self.d_r[D][5]) / 2.0;
        input_r = allpass(&mut self.o_r[E], &mut self.out_r[E], self.delay[E], input_r);
        self.d_r[E][5] = self.d_r[E][4];
        self.d_r[E][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[E][5]) / 2.0;
        input_r = allpass(&mut self.o_r[F], &mut self.out_r[F], self.delay[F], input_r);
        self.d_r[F][5] = self.d_r[F][4];
        self.d_r[F][4] = input_r;
        input_r = (self.d_r[F][4] + self.d_r[F][5]) / 2.0;
        input_r = allpass(&mut self.o_r[G], &mut self.out_r[G], self.delay[G], input_r);
        self.d_r[G][5] = self.d_r[G][4];
        self.d_r[G][4] = input_r;
        input_r = (self.d_r[G][4] + self.d_r[G][5]) / 2.0;
        input_r = allpass(&mut self.o_r[H], &mut self.out_r[H], self.delay[H], input_r);
        self.d_r[H][5] = self.d_r[H][4];
        self.d_r[H][4] = input_r;
        input_r = (self.d_r[H][4] + self.d_r[H][5]) / 2.0;
        input_r = allpass(&mut self.o_r[I], &mut self.out_r[I], self.delay[I], input_r);
        self.d_r[I][5] = self.d_r[I][4];
        self.d_r[I][4] = input_r;
        input_r = (self.d_r[I][4] + self.d_r[I][5]) / 2.0;
        input_r = allpass(&mut self.o_r[J], &mut self.out_r[J], self.delay[J], input_r);
        self.d_r[J][5] = self.d_r[J][4];
        self.d_r[J][4] = input_r;
        input_r = (self.d_r[J][4] + self.d_r[J][5]) / 2.0;
        input_r = allpass(&mut self.o_r[K], &mut self.out_r[K], self.delay[K], input_r);
        self.d_r[K][5] = self.d_r[K][4];
        self.d_r[K][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[K][5]) / 2.0;
        input_r = allpass(&mut self.o_r[L], &mut self.out_r[L], self.delay[L], input_r);
        self.d_r[L][5] = self.d_r[L][4];
        self.d_r[L][4] = input_r;
        input_r = (self.d_r[L][4] + self.d_r[L][5]) / 2.0;
        input_r = allpass(&mut self.o_r[M], &mut self.out_r[M], self.delay[M], input_r);
        self.d_r[M][5] = self.d_r[M][4];
        self.d_r[M][4] = input_r;
        input_r = (self.d_r[M][4] + self.d_r[M][5]) / 2.0;
        input_r = allpass(&mut self.o_r[N], &mut self.out_r[N], self.delay[N], input_r);
        self.d_r[N][5] = self.d_r[N][4];
        self.d_r[N][4] = input_r;
        input_r = (self.d_r[N][4] + self.d_r[N][5]) / 2.0;
        input_r = allpass(&mut self.o_r[O], &mut self.out_r[O], self.delay[O], input_r);
        self.d_r[O][5] = self.d_r[O][4];
        self.d_r[O][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[O][5]) / 2.0;
        input_r = allpass(&mut self.o_r[P], &mut self.out_r[P], self.delay[P], input_r);
        self.d_r[P][5] = self.d_r[P][4];
        self.d_r[P][4] = input_r;
        input_r = (self.d_r[P][4] + self.d_r[P][5]) / 2.0;
        input_r = allpass(&mut self.o_r[Q], &mut self.out_r[Q], self.delay[Q], input_r);
        self.d_r[Q][5] = self.d_r[Q][4];
        self.d_r[Q][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[Q][5]) / 2.0;
        input_r = allpass(&mut self.o_r[R], &mut self.out_r[R], self.delay[R], input_r);
        self.d_r[R][5] = self.d_r[R][4];
        self.d_r[R][4] = input_r;
        input_r = (self.d_r[R][4] + self.d_r[R][5]) / 2.0;
        input_r = allpass(&mut self.o_r[S], &mut self.out_r[S], self.delay[S], input_r);
        self.d_r[S][5] = self.d_r[S][4];
        self.d_r[S][4] = input_r;
        input_r = (self.d_r[S][4] + self.d_r[S][5]) / 2.0;
        input_r = allpass(&mut self.o_r[T], &mut self.out_r[T], self.delay[T], input_r);
        self.d_r[T][5] = self.d_r[T][4];
        self.d_r[T][4] = input_r;
        input_r = (self.d_r[T][4] + self.d_r[T][5]) / 2.0;
        input_r = allpass(&mut self.o_r[U], &mut self.out_r[U], self.delay[U], input_r);
        self.d_r[U][5] = self.d_r[U][4];
        self.d_r[U][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[U][5]) / 2.0;
        input_r = allpass(&mut self.o_r[V], &mut self.out_r[V], self.delay[V], input_r);
        self.d_r[V][5] = self.d_r[V][4];
        self.d_r[V][4] = input_r;
        input_r = (self.d_r[V][4] + self.d_r[V][5]) / 2.0;
        input_r = allpass(&mut self.o_r[W], &mut self.out_r[W], self.delay[W], input_r);
        self.d_r[W][5] = self.d_r[W][4];
        self.d_r[W][4] = input_r;
        input_r = (self.d_r[W][4] + self.d_r[W][5]) / 2.0;
        input_r = allpass(&mut self.o_r[X], &mut self.out_r[X], self.delay[X], input_r);
        self.d_r[X][5] = self.d_r[X][4];
        self.d_r[X][4] = input_r;
        input_r = (self.d_r[X][4] + self.d_r[X][5]) / 2.0;
        input_r = allpass(&mut self.o_r[Y], &mut self.out_r[Y], self.delay[Y], input_r);
        self.d_r[Y][5] = self.d_r[Y][4];
        self.d_r[Y][4] = input_r;
        input_r = (self.d_r[Y][4] + self.d_r[Y][5]) / 2.0;
        input_r = allpass(&mut self.o_r[Z], &mut self.out_r[Z], self.delay[Z], input_r);
        self.d_r[Z][5] = self.d_r[Z][4];
        self.d_r[Z][4] = input_r;
        input_r = self.d_r[Z][4] + self.d_r[Z][5];
        input_r
    }

    /// Room, the left channel: the plugin's `case 4` for it, statement for statement.
    fn room_left(&mut self, mut input_l: f64, dry_l: f64) -> f64 {
        input_l = allpass(&mut self.a_l[A], &mut self.alp_l[A], self.delay[A], input_l);
        self.d_l[A][2] = self.d_l[A][1];
        self.d_l[A][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[B], &mut self.alp_l[B], self.delay[B], input_l);
        self.d_l[B][2] = self.d_l[B][1];
        self.d_l[B][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[C], &mut self.alp_l[C], self.delay[C], input_l);
        self.d_l[C][2] = self.d_l[C][1];
        self.d_l[C][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[D], &mut self.alp_l[D], self.delay[D], input_l);
        self.d_l[D][2] = self.d_l[D][1];
        self.d_l[D][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[E], &mut self.alp_l[E], self.delay[E], input_l);
        self.d_l[E][2] = self.d_l[E][1];
        self.d_l[E][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[F], &mut self.alp_l[F], self.delay[F], input_l);
        self.d_l[F][2] = self.d_l[F][1];
        self.d_l[F][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[G], &mut self.alp_l[G], self.delay[G], input_l);
        self.d_l[G][2] = self.d_l[G][1];
        self.d_l[G][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[H], &mut self.alp_l[H], self.delay[H], input_l);
        self.d_l[H][2] = self.d_l[H][1];
        self.d_l[H][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[I], &mut self.alp_l[I], self.delay[I], input_l);
        self.d_l[I][2] = self.d_l[I][1];
        self.d_l[I][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[J], &mut self.alp_l[J], self.delay[J], input_l);
        self.d_l[J][2] = self.d_l[J][1];
        self.d_l[J][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[K], &mut self.alp_l[K], self.delay[K], input_l);
        self.d_l[K][2] = self.d_l[K][1];
        self.d_l[K][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[L], &mut self.alp_l[L], self.delay[L], input_l);
        self.d_l[L][2] = self.d_l[L][1];
        self.d_l[L][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[M], &mut self.alp_l[M], self.delay[M], input_l);
        self.d_l[M][2] = self.d_l[M][1];
        self.d_l[M][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[N], &mut self.alp_l[N], self.delay[N], input_l);
        self.d_l[N][2] = self.d_l[N][1];
        self.d_l[N][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[O], &mut self.alp_l[O], self.delay[O], input_l);
        self.d_l[O][2] = self.d_l[O][1];
        self.d_l[O][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[P], &mut self.alp_l[P], self.delay[P], input_l);
        self.d_l[P][2] = self.d_l[P][1];
        self.d_l[P][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[Q], &mut self.alp_l[Q], self.delay[Q], input_l);
        self.d_l[Q][2] = self.d_l[Q][1];
        self.d_l[Q][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[R], &mut self.alp_l[R], self.delay[R], input_l);
        self.d_l[R][2] = self.d_l[R][1];
        self.d_l[R][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[S], &mut self.alp_l[S], self.delay[S], input_l);
        self.d_l[S][2] = self.d_l[S][1];
        self.d_l[S][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[T], &mut self.alp_l[T], self.delay[T], input_l);
        self.d_l[T][2] = self.d_l[T][1];
        self.d_l[T][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[U], &mut self.alp_l[U], self.delay[U], input_l);
        self.d_l[U][2] = self.d_l[U][1];
        self.d_l[U][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[V], &mut self.alp_l[V], self.delay[V], input_l);
        self.d_l[V][2] = self.d_l[V][1];
        self.d_l[V][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[W], &mut self.alp_l[W], self.delay[W], input_l);
        self.d_l[W][2] = self.d_l[W][1];
        self.d_l[W][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[X], &mut self.alp_l[X], self.delay[X], input_l);
        self.d_l[X][2] = self.d_l[X][1];
        self.d_l[X][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[Y], &mut self.alp_l[Y], self.delay[Y], input_l);
        self.d_l[Y][2] = self.d_l[Y][1];
        self.d_l[Y][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.a_l[Z], &mut self.alp_l[Z], self.delay[Z], input_l);
        self.d_l[Z][2] = self.d_l[Z][1];
        self.d_l[Z][1] = input_l;
        input_l = dry_l;
        input_l = allpass(&mut self.o_l[A], &mut self.out_l[A], self.delay[A], input_l);
        self.d_l[A][5] = self.d_l[A][4];
        self.d_l[A][4] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[A][2]) / 2.0;
        input_l = allpass(&mut self.o_l[B], &mut self.out_l[B], self.delay[B], input_l);
        self.d_l[B][5] = self.d_l[B][4];
        self.d_l[B][4] = input_l;
        input_l = (self.d_l[B][1] + self.d_l[B][2]) / 2.0;
        input_l = allpass(&mut self.o_l[C], &mut self.out_l[C], self.delay[C], input_l);
        self.d_l[C][5] = self.d_l[C][4];
        self.d_l[C][4] = input_l;
        input_l = (self.d_l[C][1] + self.d_l[C][2]) / 2.0;
        input_l = allpass(&mut self.o_l[D], &mut self.out_l[D], self.delay[D], input_l);
        self.d_l[D][5] = self.d_l[D][4];
        self.d_l[D][4] = input_l;
        input_l = (self.d_l[D][1] + self.d_l[D][2]) / 2.0;
        input_l = allpass(&mut self.o_l[E], &mut self.out_l[E], self.delay[E], input_l);
        self.d_l[E][5] = self.d_l[E][4];
        self.d_l[E][4] = input_l;
        input_l = (self.d_l[E][1] + self.d_l[E][2]) / 2.0;
        input_l = allpass(&mut self.o_l[F], &mut self.out_l[F], self.delay[F], input_l);
        self.d_l[F][5] = self.d_l[F][4];
        self.d_l[F][4] = input_l;
        input_l = (self.d_l[F][1] + self.d_l[F][2]) / 2.0;
        input_l = allpass(&mut self.o_l[G], &mut self.out_l[G], self.delay[G], input_l);
        self.d_l[G][5] = self.d_l[G][4];
        self.d_l[G][4] = input_l;
        input_l = (self.d_l[G][1] + self.d_l[G][2]) / 2.0;
        input_l = allpass(&mut self.o_l[H], &mut self.out_l[H], self.delay[H], input_l);
        self.d_l[H][5] = self.d_l[H][4];
        self.d_l[H][4] = input_l;
        input_l = (self.d_l[H][1] + self.d_l[H][2]) / 2.0;
        input_l = allpass(&mut self.o_l[I], &mut self.out_l[I], self.delay[I], input_l);
        self.d_l[I][5] = self.d_l[I][4];
        self.d_l[I][4] = input_l;
        input_l = (self.d_l[I][1] + self.d_l[I][2]) / 2.0;
        input_l = allpass(&mut self.o_l[J], &mut self.out_l[J], self.delay[J], input_l);
        self.d_l[J][5] = self.d_l[J][4];
        self.d_l[J][4] = input_l;
        input_l = (self.d_l[J][1] + self.d_l[J][2]) / 2.0;
        input_l = allpass(&mut self.o_l[K], &mut self.out_l[K], self.delay[K], input_l);
        self.d_l[K][5] = self.d_l[K][4];
        self.d_l[K][4] = input_l;
        input_l = (self.d_l[K][1] + self.d_l[K][2]) / 2.0;
        input_l = allpass(&mut self.o_l[L], &mut self.out_l[L], self.delay[L], input_l);
        self.d_l[L][5] = self.d_l[L][4];
        self.d_l[L][4] = input_l;
        input_l = (self.d_l[L][1] + self.d_l[L][2]) / 2.0;
        input_l = allpass(&mut self.o_l[M], &mut self.out_l[M], self.delay[M], input_l);
        self.d_l[M][5] = self.d_l[M][4];
        self.d_l[M][4] = input_l;
        input_l = (self.d_l[M][1] + self.d_l[M][2]) / 2.0;
        input_l = allpass(&mut self.o_l[N], &mut self.out_l[N], self.delay[N], input_l);
        self.d_l[N][5] = self.d_l[N][4];
        self.d_l[N][4] = input_l;
        input_l = (self.d_l[N][1] + self.d_l[N][2]) / 2.0;
        input_l = allpass(&mut self.o_l[O], &mut self.out_l[O], self.delay[O], input_l);
        self.d_l[O][5] = self.d_l[O][4];
        self.d_l[O][4] = input_l;
        input_l = (self.d_l[O][1] + self.d_l[O][2]) / 2.0;
        input_l = allpass(&mut self.o_l[P], &mut self.out_l[P], self.delay[P], input_l);
        self.d_l[P][5] = self.d_l[P][4];
        self.d_l[P][4] = input_l;
        input_l = (self.d_l[P][1] + self.d_l[P][2]) / 2.0;
        input_l = allpass(&mut self.o_l[Q], &mut self.out_l[Q], self.delay[Q], input_l);
        self.d_l[Q][5] = self.d_l[Q][4];
        self.d_l[Q][4] = input_l;
        input_l = (self.d_l[Q][1] + self.d_l[Q][2]) / 2.0;
        input_l = allpass(&mut self.o_l[R], &mut self.out_l[R], self.delay[R], input_l);
        self.d_l[R][5] = self.d_l[R][4];
        self.d_l[R][4] = input_l;
        input_l = (self.d_l[R][1] + self.d_l[R][2]) / 2.0;
        input_l = allpass(&mut self.o_l[S], &mut self.out_l[S], self.delay[S], input_l);
        self.d_l[S][5] = self.d_l[S][4];
        self.d_l[S][4] = input_l;
        input_l = (self.d_l[S][1] + self.d_l[S][2]) / 2.0;
        input_l = allpass(&mut self.o_l[T], &mut self.out_l[T], self.delay[T], input_l);
        self.d_l[T][5] = self.d_l[T][4];
        self.d_l[T][4] = input_l;
        input_l = (self.d_l[T][1] + self.d_l[T][2]) / 2.0;
        input_l = allpass(&mut self.o_l[U], &mut self.out_l[U], self.delay[U], input_l);
        self.d_l[U][5] = self.d_l[U][4];
        self.d_l[U][4] = input_l;
        input_l = (self.d_l[U][1] + self.d_l[U][2]) / 2.0;
        input_l = allpass(&mut self.o_l[V], &mut self.out_l[V], self.delay[V], input_l);
        self.d_l[V][5] = self.d_l[V][4];
        self.d_l[V][4] = input_l;
        input_l = (self.d_l[V][1] + self.d_l[V][2]) / 2.0;
        input_l = allpass(&mut self.o_l[W], &mut self.out_l[W], self.delay[W], input_l);
        self.d_l[W][5] = self.d_l[W][4];
        self.d_l[W][4] = input_l;
        input_l = (self.d_l[W][1] + self.d_l[W][2]) / 2.0;
        input_l = allpass(&mut self.o_l[X], &mut self.out_l[X], self.delay[X], input_l);
        self.d_l[X][5] = self.d_l[X][4];
        self.d_l[X][4] = input_l;
        input_l = (self.d_l[X][1] + self.d_l[X][2]) / 2.0;
        input_l = allpass(&mut self.o_l[Y], &mut self.out_l[Y], self.delay[Y], input_l);
        self.d_l[Y][5] = self.d_l[Y][4];
        self.d_l[Y][4] = input_l;
        input_l = (self.d_l[Y][1] + self.d_l[Y][2]) / 2.0;
        input_l = allpass(&mut self.o_l[Z], &mut self.out_l[Z], self.delay[Z], input_l);
        self.d_l[Z][5] = self.d_l[Z][4];
        self.d_l[Z][4] = input_l;
        input_l = self.d_l[B][4] * self.dryness;
        input_l += self.d_l[C][4] * self.dryness;
        input_l += self.d_l[D][4];
        input_l += self.d_l[E][4];
        input_l += self.d_l[F][4];
        input_l += self.d_l[G][4];
        input_l += self.d_l[H][4];
        input_l += self.d_l[I][4];
        input_l += self.d_l[J][4];
        input_l += self.d_l[K][4];
        input_l += self.d_l[L][4];
        input_l += self.d_l[M][4];
        input_l += self.d_l[N][4];
        input_l += self.d_l[O][4];
        input_l += self.d_l[P][4];
        input_l += self.d_l[Q][4];
        input_l += self.d_l[R][4];
        input_l += self.d_l[S][4];
        input_l += self.d_l[T][4];
        input_l += self.d_l[U][4];
        input_l += self.d_l[V][4];
        input_l += self.d_l[W][4];
        input_l += self.d_l[X][4];
        input_l += self.d_l[Y][4];
        input_l += self.d_l[Z][4] * self.wetness;
        input_l += self.d_l[B][5] * self.dryness;
        input_l += self.d_l[C][5] * self.dryness;
        input_l += self.d_l[D][5];
        input_l += self.d_l[E][5];
        input_l += self.d_l[F][5];
        input_l += self.d_l[G][5];
        input_l += self.d_l[H][5];
        input_l += self.d_l[I][5];
        input_l += self.d_l[J][5];
        input_l += self.d_l[K][5];
        input_l += self.d_l[L][5];
        input_l += self.d_l[M][5];
        input_l += self.d_l[N][5];
        input_l += self.d_l[O][5];
        input_l += self.d_l[P][5];
        input_l += self.d_l[Q][5];
        input_l += self.d_l[R][5];
        input_l += self.d_l[S][5];
        input_l += self.d_l[T][5];
        input_l += self.d_l[U][5];
        input_l += self.d_l[V][5];
        input_l += self.d_l[W][5];
        input_l += self.d_l[X][5];
        input_l += self.d_l[Y][5];
        input_l += self.d_l[Z][5] * self.wetness;
        input_l /= 26.0 + (self.wetness * 4.0);
        input_l
    }

    /// Room, the right channel: the plugin's `case 4` for it, statement for statement.
    fn room_right(&mut self, mut input_r: f64, dry_r: f64) -> f64 {
        input_r = allpass(&mut self.a_r[A], &mut self.alp_r[A], self.delay[A], input_r);
        self.d_r[A][2] = self.d_r[A][1];
        self.d_r[A][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[B], &mut self.alp_r[B], self.delay[B], input_r);
        self.d_r[B][2] = self.d_r[B][1];
        self.d_r[B][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[C], &mut self.alp_r[C], self.delay[C], input_r);
        self.d_r[C][2] = self.d_r[C][1];
        self.d_r[C][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[D], &mut self.alp_r[D], self.delay[D], input_r);
        self.d_r[D][2] = self.d_r[D][1];
        self.d_r[D][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[E], &mut self.alp_r[E], self.delay[E], input_r);
        self.d_r[E][2] = self.d_r[E][1];
        self.d_r[E][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[F], &mut self.alp_r[F], self.delay[F], input_r);
        self.d_r[F][2] = self.d_r[F][1];
        self.d_r[F][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[G], &mut self.alp_r[G], self.delay[G], input_r);
        self.d_r[G][2] = self.d_r[G][1];
        self.d_r[G][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[H], &mut self.alp_r[H], self.delay[H], input_r);
        self.d_r[H][2] = self.d_r[H][1];
        self.d_r[H][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[I], &mut self.alp_r[I], self.delay[I], input_r);
        self.d_r[I][2] = self.d_r[I][1];
        self.d_r[I][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[J], &mut self.alp_r[J], self.delay[J], input_r);
        self.d_r[J][2] = self.d_r[J][1];
        self.d_r[J][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[K], &mut self.alp_r[K], self.delay[K], input_r);
        self.d_r[K][2] = self.d_r[K][1];
        self.d_r[K][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[L], &mut self.alp_r[L], self.delay[L], input_r);
        self.d_r[L][2] = self.d_r[L][1];
        self.d_r[L][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[M], &mut self.alp_r[M], self.delay[M], input_r);
        self.d_r[M][2] = self.d_r[M][1];
        self.d_r[M][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[N], &mut self.alp_r[N], self.delay[N], input_r);
        self.d_r[N][2] = self.d_r[N][1];
        self.d_r[N][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[O], &mut self.alp_r[O], self.delay[O], input_r);
        self.d_r[O][2] = self.d_r[O][1];
        self.d_r[O][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[P], &mut self.alp_r[P], self.delay[P], input_r);
        self.d_r[P][2] = self.d_r[P][1];
        self.d_r[P][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[Q], &mut self.alp_r[Q], self.delay[Q], input_r);
        self.d_r[Q][2] = self.d_r[Q][1];
        self.d_r[Q][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[R], &mut self.alp_r[R], self.delay[R], input_r);
        self.d_r[R][2] = self.d_r[R][1];
        self.d_r[R][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[S], &mut self.alp_r[S], self.delay[S], input_r);
        self.d_r[S][2] = self.d_r[S][1];
        self.d_r[S][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[T], &mut self.alp_r[T], self.delay[T], input_r);
        self.d_r[T][2] = self.d_r[T][1];
        self.d_r[T][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[U], &mut self.alp_r[U], self.delay[U], input_r);
        self.d_r[U][2] = self.d_r[U][1];
        self.d_r[U][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[V], &mut self.alp_r[V], self.delay[V], input_r);
        self.d_r[V][2] = self.d_r[V][1];
        self.d_r[V][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[W], &mut self.alp_r[W], self.delay[W], input_r);
        self.d_r[W][2] = self.d_r[W][1];
        self.d_r[W][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[X], &mut self.alp_r[X], self.delay[X], input_r);
        self.d_r[X][2] = self.d_r[X][1];
        self.d_r[X][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[Y], &mut self.alp_r[Y], self.delay[Y], input_r);
        self.d_r[Y][2] = self.d_r[Y][1];
        self.d_r[Y][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.a_r[Z], &mut self.alp_r[Z], self.delay[Z], input_r);
        self.d_r[Z][2] = self.d_r[Z][1];
        self.d_r[Z][1] = input_r;
        input_r = dry_r;
        input_r = allpass(&mut self.o_r[A], &mut self.out_r[A], self.delay[A], input_r);
        self.d_r[A][5] = self.d_r[A][4];
        self.d_r[A][4] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[A][2]) / 2.0;
        input_r = allpass(&mut self.o_r[B], &mut self.out_r[B], self.delay[B], input_r);
        self.d_r[B][5] = self.d_r[B][4];
        self.d_r[B][4] = input_r;
        input_r = (self.d_r[B][1] + self.d_r[B][2]) / 2.0;
        input_r = allpass(&mut self.o_r[C], &mut self.out_r[C], self.delay[C], input_r);
        self.d_r[C][5] = self.d_r[C][4];
        self.d_r[C][4] = input_r;
        input_r = (self.d_r[C][1] + self.d_r[C][2]) / 2.0;
        input_r = allpass(&mut self.o_r[D], &mut self.out_r[D], self.delay[D], input_r);
        self.d_r[D][5] = self.d_r[D][4];
        self.d_r[D][4] = input_r;
        input_r = (self.d_r[D][1] + self.d_r[D][2]) / 2.0;
        input_r = allpass(&mut self.o_r[E], &mut self.out_r[E], self.delay[E], input_r);
        self.d_r[E][5] = self.d_r[E][4];
        self.d_r[E][4] = input_r;
        input_r = (self.d_r[E][1] + self.d_r[E][2]) / 2.0;
        input_r = allpass(&mut self.o_r[F], &mut self.out_r[F], self.delay[F], input_r);
        self.d_r[F][5] = self.d_r[F][4];
        self.d_r[F][4] = input_r;
        input_r = (self.d_r[F][1] + self.d_r[F][2]) / 2.0;
        input_r = allpass(&mut self.o_r[G], &mut self.out_r[G], self.delay[G], input_r);
        self.d_r[G][5] = self.d_r[G][4];
        self.d_r[G][4] = input_r;
        input_r = (self.d_r[G][1] + self.d_r[G][2]) / 2.0;
        input_r = allpass(&mut self.o_r[H], &mut self.out_r[H], self.delay[H], input_r);
        self.d_r[H][5] = self.d_r[H][4];
        self.d_r[H][4] = input_r;
        input_r = (self.d_r[H][1] + self.d_r[H][2]) / 2.0;
        input_r = allpass(&mut self.o_r[I], &mut self.out_r[I], self.delay[I], input_r);
        self.d_r[I][5] = self.d_r[I][4];
        self.d_r[I][4] = input_r;
        input_r = (self.d_r[I][1] + self.d_r[I][2]) / 2.0;
        input_r = allpass(&mut self.o_r[J], &mut self.out_r[J], self.delay[J], input_r);
        self.d_r[J][5] = self.d_r[J][4];
        self.d_r[J][4] = input_r;
        input_r = (self.d_r[J][1] + self.d_r[J][2]) / 2.0;
        input_r = allpass(&mut self.o_r[K], &mut self.out_r[K], self.delay[K], input_r);
        self.d_r[K][5] = self.d_r[K][4];
        self.d_r[K][4] = input_r;
        input_r = (self.d_r[K][1] + self.d_r[K][2]) / 2.0;
        input_r = allpass(&mut self.o_r[L], &mut self.out_r[L], self.delay[L], input_r);
        self.d_r[L][5] = self.d_r[L][4];
        self.d_r[L][4] = input_r;
        input_r = (self.d_r[L][1] + self.d_r[L][2]) / 2.0;
        input_r = allpass(&mut self.o_r[M], &mut self.out_r[M], self.delay[M], input_r);
        self.d_r[M][5] = self.d_r[M][4];
        self.d_r[M][4] = input_r;
        input_r = (self.d_r[M][1] + self.d_r[M][2]) / 2.0;
        input_r = allpass(&mut self.o_r[N], &mut self.out_r[N], self.delay[N], input_r);
        self.d_r[N][5] = self.d_r[N][4];
        self.d_r[N][4] = input_r;
        input_r = (self.d_r[N][1] + self.d_r[N][2]) / 2.0;
        input_r = allpass(&mut self.o_r[O], &mut self.out_r[O], self.delay[O], input_r);
        self.d_r[O][5] = self.d_r[O][4];
        self.d_r[O][4] = input_r;
        input_r = (self.d_r[O][1] + self.d_r[O][2]) / 2.0;
        input_r = allpass(&mut self.o_r[P], &mut self.out_r[P], self.delay[P], input_r);
        self.d_r[P][5] = self.d_r[P][4];
        self.d_r[P][4] = input_r;
        input_r = (self.d_r[P][1] + self.d_r[P][2]) / 2.0;
        input_r = allpass(&mut self.o_r[Q], &mut self.out_r[Q], self.delay[Q], input_r);
        self.d_r[Q][5] = self.d_r[Q][4];
        self.d_r[Q][4] = input_r;
        input_r = (self.d_r[Q][1] + self.d_r[Q][2]) / 2.0;
        input_r = allpass(&mut self.o_r[R], &mut self.out_r[R], self.delay[R], input_r);
        self.d_r[R][5] = self.d_r[R][4];
        self.d_r[R][4] = input_r;
        input_r = (self.d_r[R][1] + self.d_r[R][2]) / 2.0;
        input_r = allpass(&mut self.o_r[S], &mut self.out_r[S], self.delay[S], input_r);
        self.d_r[S][5] = self.d_r[S][4];
        self.d_r[S][4] = input_r;
        input_r = (self.d_r[S][1] + self.d_r[S][2]) / 2.0;
        input_r = allpass(&mut self.o_r[T], &mut self.out_r[T], self.delay[T], input_r);
        self.d_r[T][5] = self.d_r[T][4];
        self.d_r[T][4] = input_r;
        input_r = (self.d_r[T][1] + self.d_r[T][2]) / 2.0;
        input_r = allpass(&mut self.o_r[U], &mut self.out_r[U], self.delay[U], input_r);
        self.d_r[U][5] = self.d_r[U][4];
        self.d_r[U][4] = input_r;
        input_r = (self.d_r[U][1] + self.d_r[U][2]) / 2.0;
        input_r = allpass(&mut self.o_r[V], &mut self.out_r[V], self.delay[V], input_r);
        self.d_r[V][5] = self.d_r[V][4];
        self.d_r[V][4] = input_r;
        input_r = (self.d_r[V][1] + self.d_r[V][2]) / 2.0;
        input_r = allpass(&mut self.o_r[W], &mut self.out_r[W], self.delay[W], input_r);
        self.d_r[W][5] = self.d_r[W][4];
        self.d_r[W][4] = input_r;
        input_r = (self.d_r[W][1] + self.d_r[W][2]) / 2.0;
        input_r = allpass(&mut self.o_r[X], &mut self.out_r[X], self.delay[X], input_r);
        self.d_r[X][5] = self.d_r[X][4];
        self.d_r[X][4] = input_r;
        input_r = (self.d_r[X][1] + self.d_r[X][2]) / 2.0;
        input_r = allpass(&mut self.o_r[Y], &mut self.out_r[Y], self.delay[Y], input_r);
        self.d_r[Y][5] = self.d_r[Y][4];
        self.d_r[Y][4] = input_r;
        input_r = (self.d_r[Y][1] + self.d_r[Y][2]) / 2.0;
        input_r = allpass(&mut self.o_r[Z], &mut self.out_r[Z], self.delay[Z], input_r);
        self.d_r[Z][5] = self.d_r[Z][4];
        self.d_r[Z][4] = input_r;
        input_r = self.d_r[B][4] * self.dryness;
        input_r += self.d_r[C][4] * self.dryness;
        input_r += self.d_r[D][4];
        input_r += self.d_r[E][4];
        input_r += self.d_r[F][4];
        input_r += self.d_r[G][4];
        input_r += self.d_r[H][4];
        input_r += self.d_r[I][4];
        input_r += self.d_r[J][4];
        input_r += self.d_r[K][4];
        input_r += self.d_r[L][4];
        input_r += self.d_r[M][4];
        input_r += self.d_r[N][4];
        input_r += self.d_r[O][4];
        input_r += self.d_r[P][4];
        input_r += self.d_r[Q][4];
        input_r += self.d_r[R][4];
        input_r += self.d_r[S][4];
        input_r += self.d_r[T][4];
        input_r += self.d_r[U][4];
        input_r += self.d_r[V][4];
        input_r += self.d_r[W][4];
        input_r += self.d_r[X][4];
        input_r += self.d_r[Y][4];
        input_r += self.d_r[Z][4] * self.wetness;
        input_r += self.d_r[B][5] * self.dryness;
        input_r += self.d_r[C][5] * self.dryness;
        input_r += self.d_r[D][5];
        input_r += self.d_r[E][5];
        input_r += self.d_r[F][5];
        input_r += self.d_r[G][5];
        input_r += self.d_r[H][5];
        input_r += self.d_r[I][5];
        input_r += self.d_r[J][5];
        input_r += self.d_r[K][5];
        input_r += self.d_r[L][5];
        input_r += self.d_r[M][5];
        input_r += self.d_r[N][5];
        input_r += self.d_r[O][5];
        input_r += self.d_r[P][5];
        input_r += self.d_r[Q][5];
        input_r += self.d_r[R][5];
        input_r += self.d_r[S][5];
        input_r += self.d_r[T][5];
        input_r += self.d_r[U][5];
        input_r += self.d_r[V][5];
        input_r += self.d_r[W][5];
        input_r += self.d_r[X][5];
        input_r += self.d_r[Y][5];
        input_r += self.d_r[Z][5] * self.wetness;
        input_r /= 26.0 + (self.wetness * 4.0);
        input_r
    }

    /// Stretch, the left channel: the plugin's `case 5` for it, statement for statement.
    fn stretch_left(&mut self, mut input_l: f64) -> f64 {
        input_l = allpass(&mut self.a_l[A], &mut self.alp_l[A], self.delay[A], input_l);
        self.d_l[A][2] = self.d_l[A][1];
        self.d_l[A][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[A][2]) / 2.0;
        input_l = allpass(&mut self.a_l[B], &mut self.alp_l[B], self.delay[B], input_l);
        self.d_l[B][2] = self.d_l[B][1];
        self.d_l[B][1] = input_l;
        input_l = (self.d_l[B][1] + self.d_l[B][2]) / 2.0;
        input_l = allpass(&mut self.a_l[C], &mut self.alp_l[C], self.delay[C], input_l);
        self.d_l[C][2] = self.d_l[C][1];
        self.d_l[C][1] = input_l;
        input_l = (self.d_l[C][1] + self.d_l[C][2]) / 2.0;
        input_l = allpass(&mut self.a_l[D], &mut self.alp_l[D], self.delay[D], input_l);
        self.d_l[D][2] = self.d_l[D][1];
        self.d_l[D][1] = input_l;
        input_l = (self.d_l[D][1] + self.d_l[D][2]) / 2.0;
        input_l = allpass(&mut self.a_l[E], &mut self.alp_l[E], self.delay[E], input_l);
        self.d_l[E][2] = self.d_l[E][1];
        self.d_l[E][1] = input_l;
        input_l = (self.d_l[E][1] + self.d_l[E][2]) / 2.0;
        input_l = allpass(&mut self.a_l[F], &mut self.alp_l[F], self.delay[F], input_l);
        self.d_l[F][2] = self.d_l[F][1];
        self.d_l[F][1] = input_l;
        input_l = (self.d_l[F][1] + self.d_l[F][2]) / 2.0;
        input_l = allpass(&mut self.a_l[G], &mut self.alp_l[G], self.delay[G], input_l);
        self.d_l[G][2] = self.d_l[G][1];
        self.d_l[G][1] = input_l;
        input_l = (self.d_l[G][1] + self.d_l[G][2]) / 2.0;
        input_l = allpass(&mut self.a_l[H], &mut self.alp_l[H], self.delay[H], input_l);
        self.d_l[H][2] = self.d_l[H][1];
        self.d_l[H][1] = input_l;
        input_l = (self.d_l[H][1] + self.d_l[H][2]) / 2.0;
        input_l = allpass(&mut self.a_l[I], &mut self.alp_l[I], self.delay[I], input_l);
        self.d_l[I][2] = self.d_l[I][1];
        self.d_l[I][1] = input_l;
        input_l = (self.d_l[I][1] + self.d_l[I][2]) / 2.0;
        input_l = allpass(&mut self.a_l[J], &mut self.alp_l[J], self.delay[J], input_l);
        self.d_l[J][2] = self.d_l[J][1];
        self.d_l[J][1] = input_l;
        input_l = (self.d_l[J][1] + self.d_l[J][2]) / 2.0;
        input_l = allpass(&mut self.a_l[K], &mut self.alp_l[K], self.delay[K], input_l);
        self.d_l[K][2] = self.d_l[K][1];
        self.d_l[K][1] = input_l;
        input_l = (self.d_l[K][1] + self.d_l[K][2]) / 2.0;
        input_l = allpass(&mut self.a_l[L], &mut self.alp_l[L], self.delay[L], input_l);
        self.d_l[L][2] = self.d_l[L][1];
        self.d_l[L][1] = input_l;
        input_l = (self.d_l[L][1] + self.d_l[L][2]) / 2.0;
        input_l = allpass(&mut self.a_l[M], &mut self.alp_l[M], self.delay[M], input_l);
        self.d_l[M][2] = self.d_l[M][1];
        self.d_l[M][1] = input_l;
        input_l = (self.d_l[M][1] + self.d_l[M][2]) / 2.0;
        input_l = allpass(&mut self.a_l[N], &mut self.alp_l[N], self.delay[N], input_l);
        self.d_l[N][2] = self.d_l[N][1];
        self.d_l[N][1] = input_l;
        input_l = (self.d_l[N][1] + self.d_l[N][2]) / 2.0;
        input_l = allpass(&mut self.a_l[O], &mut self.alp_l[O], self.delay[O], input_l);
        self.d_l[O][2] = self.d_l[O][1];
        self.d_l[O][1] = input_l;
        input_l = (self.d_l[O][1] + self.d_l[O][2]) / 2.0;
        input_l = allpass(&mut self.a_l[P], &mut self.alp_l[P], self.delay[P], input_l);
        self.d_l[P][2] = self.d_l[P][1];
        self.d_l[P][1] = input_l;
        input_l = (self.d_l[P][1] + self.d_l[P][2]) / 2.0;
        input_l = allpass(&mut self.a_l[Q], &mut self.alp_l[Q], self.delay[Q], input_l);
        self.d_l[Q][2] = self.d_l[Q][1];
        self.d_l[Q][1] = input_l;
        input_l = (self.d_l[Q][1] + self.d_l[Q][2]) / 2.0;
        input_l = allpass(&mut self.a_l[R], &mut self.alp_l[R], self.delay[R], input_l);
        self.d_l[R][2] = self.d_l[R][1];
        self.d_l[R][1] = input_l;
        input_l = (self.d_l[R][1] + self.d_l[R][2]) / 2.0;
        input_l = allpass(&mut self.a_l[S], &mut self.alp_l[S], self.delay[S], input_l);
        self.d_l[S][2] = self.d_l[S][1];
        self.d_l[S][1] = input_l;
        input_l = (self.d_l[S][1] + self.d_l[S][2]) / 2.0;
        input_l = allpass(&mut self.a_l[T], &mut self.alp_l[T], self.delay[T], input_l);
        self.d_l[T][2] = self.d_l[T][1];
        self.d_l[T][1] = input_l;
        input_l = (self.d_l[T][1] + self.d_l[T][2]) / 2.0;
        input_l = allpass(&mut self.a_l[U], &mut self.alp_l[U], self.delay[U], input_l);
        self.d_l[U][2] = self.d_l[U][1];
        self.d_l[U][1] = input_l;
        input_l = (self.d_l[U][1] + self.d_l[U][2]) / 2.0;
        input_l = allpass(&mut self.a_l[V], &mut self.alp_l[V], self.delay[V], input_l);
        self.d_l[V][2] = self.d_l[V][1];
        self.d_l[V][1] = input_l;
        input_l = (self.d_l[V][1] + self.d_l[V][2]) / 2.0;
        input_l = allpass(&mut self.a_l[W], &mut self.alp_l[W], self.delay[W], input_l);
        self.d_l[W][2] = self.d_l[W][1];
        self.d_l[W][1] = input_l;
        input_l = (self.d_l[W][1] + self.d_l[W][2]) / 2.0;
        input_l = allpass(&mut self.a_l[X], &mut self.alp_l[X], self.delay[X], input_l);
        self.d_l[X][2] = self.d_l[X][1];
        self.d_l[X][1] = input_l;
        input_l = (self.d_l[X][1] + self.d_l[X][2]) / 2.0;
        input_l = allpass(&mut self.a_l[Y], &mut self.alp_l[Y], self.delay[Y], input_l);
        self.d_l[Y][2] = self.d_l[Y][1];
        self.d_l[Y][1] = input_l;
        input_l = (self.d_l[Y][1] + self.d_l[Y][2]) / 2.0;
        input_l = allpass(&mut self.a_l[Z], &mut self.alp_l[Z], self.delay[Z], input_l);
        self.d_l[Z][2] = self.d_l[Z][1];
        self.d_l[Z][1] = input_l;
        input_l = (self.d_l[Z][1] + self.d_l[Z][2]) / 2.0;
        input_l = allpass(&mut self.o_l[A], &mut self.out_l[A], self.delay[A], input_l);
        self.d_l[A][5] = self.d_l[A][4];
        self.d_l[A][4] = input_l;
        input_l = (self.d_l[A][4] + self.d_l[A][5]) / 2.0;
        input_l = allpass(&mut self.o_l[B], &mut self.out_l[B], self.delay[B], input_l);
        self.d_l[B][5] = self.d_l[B][4];
        self.d_l[B][4] = input_l;
        input_l = (self.d_l[B][4] + self.d_l[B][5]) / 2.0;
        input_l = allpass(&mut self.o_l[C], &mut self.out_l[C], self.delay[C], input_l);
        self.d_l[C][5] = self.d_l[C][4];
        self.d_l[C][4] = input_l;
        input_l = (self.d_l[C][4] + self.d_l[C][5]) / 2.0;
        input_l = allpass(&mut self.o_l[D], &mut self.out_l[D], self.delay[D], input_l);
        self.d_l[D][5] = self.d_l[D][4];
        self.d_l[D][4] = input_l;
        input_l = (self.d_l[D][4] + self.d_l[D][5]) / 2.0;
        input_l = allpass(&mut self.o_l[E], &mut self.out_l[E], self.delay[E], input_l);
        self.d_l[E][5] = self.d_l[E][4];
        self.d_l[E][4] = input_l;
        input_l = (self.d_l[E][4] + self.d_l[E][5]) / 2.0;
        input_l = allpass(&mut self.o_l[F], &mut self.out_l[F], self.delay[F], input_l);
        self.d_l[F][5] = self.d_l[F][4];
        self.d_l[F][4] = input_l;
        input_l = (self.d_l[F][4] + self.d_l[F][5]) / 2.0;
        input_l = allpass(&mut self.o_l[G], &mut self.out_l[G], self.delay[G], input_l);
        self.d_l[G][5] = self.d_l[G][4];
        self.d_l[G][4] = input_l;
        input_l = (self.d_l[G][4] + self.d_l[G][5]) / 2.0;
        input_l = allpass(&mut self.o_l[H], &mut self.out_l[H], self.delay[H], input_l);
        self.d_l[H][5] = self.d_l[H][4];
        self.d_l[H][4] = input_l;
        input_l = (self.d_l[H][4] + self.d_l[H][5]) / 2.0;
        input_l = allpass(&mut self.o_l[I], &mut self.out_l[I], self.delay[I], input_l);
        self.d_l[I][5] = self.d_l[I][4];
        self.d_l[I][4] = input_l;
        input_l = (self.d_l[I][4] + self.d_l[I][5]) / 2.0;
        input_l = allpass(&mut self.o_l[J], &mut self.out_l[J], self.delay[J], input_l);
        self.d_l[J][5] = self.d_l[J][4];
        self.d_l[J][4] = input_l;
        input_l = (self.d_l[J][4] + self.d_l[J][5]) / 2.0;
        input_l = allpass(&mut self.o_l[K], &mut self.out_l[K], self.delay[K], input_l);
        self.d_l[K][5] = self.d_l[K][4];
        self.d_l[K][4] = input_l;
        input_l = (self.d_l[K][4] + self.d_l[K][5]) / 2.0;
        input_l = allpass(&mut self.o_l[L], &mut self.out_l[L], self.delay[L], input_l);
        self.d_l[L][5] = self.d_l[L][4];
        self.d_l[L][4] = input_l;
        input_l = (self.d_l[L][4] + self.d_l[L][5]) / 2.0;
        input_l = allpass(&mut self.o_l[M], &mut self.out_l[M], self.delay[M], input_l);
        self.d_l[M][5] = self.d_l[M][4];
        self.d_l[M][4] = input_l;
        input_l = (self.d_l[M][4] + self.d_l[M][5]) / 2.0;
        input_l = allpass(&mut self.o_l[N], &mut self.out_l[N], self.delay[N], input_l);
        self.d_l[N][5] = self.d_l[N][4];
        self.d_l[N][4] = input_l;
        input_l = (self.d_l[N][4] + self.d_l[N][5]) / 2.0;
        input_l = allpass(&mut self.o_l[O], &mut self.out_l[O], self.delay[O], input_l);
        self.d_l[O][5] = self.d_l[O][4];
        self.d_l[O][4] = input_l;
        input_l = (self.d_l[O][4] + self.d_l[O][5]) / 2.0;
        input_l = allpass(&mut self.o_l[P], &mut self.out_l[P], self.delay[P], input_l);
        self.d_l[P][5] = self.d_l[P][4];
        self.d_l[P][4] = input_l;
        input_l = (self.d_l[P][4] + self.d_l[P][5]) / 2.0;
        input_l = allpass(&mut self.o_l[Q], &mut self.out_l[Q], self.delay[Q], input_l);
        self.d_l[Q][5] = self.d_l[Q][4];
        self.d_l[Q][4] = input_l;
        input_l = (self.d_l[Q][4] + self.d_l[Q][5]) / 2.0;
        input_l = allpass(&mut self.o_l[R], &mut self.out_l[R], self.delay[R], input_l);
        self.d_l[R][5] = self.d_l[R][4];
        self.d_l[R][4] = input_l;
        input_l = (self.d_l[R][4] + self.d_l[R][5]) / 2.0;
        input_l = allpass(&mut self.o_l[S], &mut self.out_l[S], self.delay[S], input_l);
        self.d_l[S][5] = self.d_l[S][4];
        self.d_l[S][4] = input_l;
        input_l = (self.d_l[S][4] + self.d_l[S][5]) / 2.0;
        input_l = allpass(&mut self.o_l[T], &mut self.out_l[T], self.delay[T], input_l);
        self.d_l[T][5] = self.d_l[T][4];
        self.d_l[T][4] = input_l;
        input_l = (self.d_l[T][4] + self.d_l[T][5]) / 2.0;
        input_l = allpass(&mut self.o_l[U], &mut self.out_l[U], self.delay[U], input_l);
        self.d_l[U][5] = self.d_l[U][4];
        self.d_l[U][4] = input_l;
        input_l = (self.d_l[U][4] + self.d_l[U][5]) / 2.0;
        input_l = allpass(&mut self.o_l[V], &mut self.out_l[V], self.delay[V], input_l);
        self.d_l[V][5] = self.d_l[V][4];
        self.d_l[V][4] = input_l;
        input_l = (self.d_l[V][4] + self.d_l[V][5]) / 2.0;
        input_l = allpass(&mut self.o_l[W], &mut self.out_l[W], self.delay[W], input_l);
        self.d_l[W][5] = self.d_l[W][4];
        self.d_l[W][4] = input_l;
        input_l = (self.d_l[W][4] + self.d_l[W][5]) / 2.0;
        input_l = allpass(&mut self.o_l[X], &mut self.out_l[X], self.delay[X], input_l);
        self.d_l[X][5] = self.d_l[X][4];
        self.d_l[X][4] = input_l;
        input_l = (self.d_l[X][4] + self.d_l[X][5]) / 2.0;
        input_l = allpass(&mut self.o_l[Y], &mut self.out_l[Y], self.delay[Y], input_l);
        self.d_l[Y][5] = self.d_l[Y][4];
        self.d_l[Y][4] = input_l;
        input_l = (self.d_l[Y][4] + self.d_l[Y][5]) / 2.0;
        input_l = allpass(&mut self.o_l[Z], &mut self.out_l[Z], self.delay[Z], input_l);
        self.d_l[Z][5] = self.d_l[Z][4];
        self.d_l[Z][4] = input_l;
        input_l = (self.d_l[Z][4] + self.d_l[Z][5]) / 2.0;
        input_l
    }

    /// Stretch, the right channel: the plugin's `case 5` for it, statement for statement.
    fn stretch_right(&mut self, mut input_r: f64) -> f64 {
        input_r = allpass(&mut self.a_r[A], &mut self.alp_r[A], self.delay[A], input_r);
        self.d_r[A][2] = self.d_r[A][1];
        self.d_r[A][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[A][2]) / 2.0;
        input_r = allpass(&mut self.a_r[B], &mut self.alp_r[B], self.delay[B], input_r);
        self.d_r[B][2] = self.d_r[B][1];
        self.d_r[B][1] = input_r;
        input_r = (self.d_r[B][1] + self.d_r[B][2]) / 2.0;
        input_r = allpass(&mut self.a_r[C], &mut self.alp_r[C], self.delay[C], input_r);
        self.d_r[C][2] = self.d_r[C][1];
        self.d_r[C][1] = input_r;
        input_r = (self.d_r[C][1] + self.d_r[C][2]) / 2.0;
        input_r = allpass(&mut self.a_r[D], &mut self.alp_r[D], self.delay[D], input_r);
        self.d_r[D][2] = self.d_r[D][1];
        self.d_r[D][1] = input_r;
        input_r = (self.d_r[D][1] + self.d_r[D][2]) / 2.0;
        input_r = allpass(&mut self.a_r[E], &mut self.alp_r[E], self.delay[E], input_r);
        self.d_r[E][2] = self.d_r[E][1];
        self.d_r[E][1] = input_r;
        input_r = (self.d_r[E][1] + self.d_r[E][2]) / 2.0;
        input_r = allpass(&mut self.a_r[F], &mut self.alp_r[F], self.delay[F], input_r);
        self.d_r[F][2] = self.d_r[F][1];
        self.d_r[F][1] = input_r;
        input_r = (self.d_r[F][1] + self.d_r[F][2]) / 2.0;
        input_r = allpass(&mut self.a_r[G], &mut self.alp_r[G], self.delay[G], input_r);
        self.d_r[G][2] = self.d_r[G][1];
        self.d_r[G][1] = input_r;
        input_r = (self.d_r[G][1] + self.d_r[G][2]) / 2.0;
        input_r = allpass(&mut self.a_r[H], &mut self.alp_r[H], self.delay[H], input_r);
        self.d_r[H][2] = self.d_r[H][1];
        self.d_r[H][1] = input_r;
        input_r = (self.d_r[H][1] + self.d_r[H][2]) / 2.0;
        input_r = allpass(&mut self.a_r[I], &mut self.alp_r[I], self.delay[I], input_r);
        self.d_r[I][2] = self.d_r[I][1];
        self.d_r[I][1] = input_r;
        input_r = (self.d_r[I][1] + self.d_r[I][2]) / 2.0;
        input_r = allpass(&mut self.a_r[J], &mut self.alp_r[J], self.delay[J], input_r);
        self.d_r[J][2] = self.d_r[J][1];
        self.d_r[J][1] = input_r;
        input_r = (self.d_r[J][1] + self.d_r[J][2]) / 2.0;
        input_r = allpass(&mut self.a_r[K], &mut self.alp_r[K], self.delay[K], input_r);
        self.d_r[K][2] = self.d_r[K][1];
        self.d_r[K][1] = input_r;
        input_r = (self.d_r[K][1] + self.d_r[K][2]) / 2.0;
        input_r = allpass(&mut self.a_r[L], &mut self.alp_r[L], self.delay[L], input_r);
        self.d_r[L][2] = self.d_r[L][1];
        self.d_r[L][1] = input_r;
        input_r = (self.d_r[L][1] + self.d_r[L][2]) / 2.0;
        input_r = allpass(&mut self.a_r[M], &mut self.alp_r[M], self.delay[M], input_r);
        self.d_r[M][2] = self.d_r[M][1];
        self.d_r[M][1] = input_r;
        input_r = (self.d_r[M][1] + self.d_r[M][2]) / 2.0;
        input_r = allpass(&mut self.a_r[N], &mut self.alp_r[N], self.delay[N], input_r);
        self.d_r[N][2] = self.d_r[N][1];
        self.d_r[N][1] = input_r;
        input_r = (self.d_r[N][1] + self.d_r[N][2]) / 2.0;
        input_r = allpass(&mut self.a_r[O], &mut self.alp_r[O], self.delay[O], input_r);
        self.d_r[O][2] = self.d_r[O][1];
        self.d_r[O][1] = input_r;
        input_r = (self.d_r[O][1] + self.d_r[O][2]) / 2.0;
        input_r = allpass(&mut self.a_r[P], &mut self.alp_r[P], self.delay[P], input_r);
        self.d_r[P][2] = self.d_r[P][1];
        self.d_r[P][1] = input_r;
        input_r = (self.d_r[P][1] + self.d_r[P][2]) / 2.0;
        input_r = allpass(&mut self.a_r[Q], &mut self.alp_r[Q], self.delay[Q], input_r);
        self.d_r[Q][2] = self.d_r[Q][1];
        self.d_r[Q][1] = input_r;
        input_r = (self.d_r[Q][1] + self.d_r[Q][2]) / 2.0;
        input_r = allpass(&mut self.a_r[R], &mut self.alp_r[R], self.delay[R], input_r);
        self.d_r[R][2] = self.d_r[R][1];
        self.d_r[R][1] = input_r;
        input_r = (self.d_r[R][1] + self.d_r[R][2]) / 2.0;
        input_r = allpass(&mut self.a_r[S], &mut self.alp_r[S], self.delay[S], input_r);
        self.d_r[S][2] = self.d_r[S][1];
        self.d_r[S][1] = input_r;
        input_r = (self.d_r[S][1] + self.d_r[S][2]) / 2.0;
        input_r = allpass(&mut self.a_r[T], &mut self.alp_r[T], self.delay[T], input_r);
        self.d_r[T][2] = self.d_r[T][1];
        self.d_r[T][1] = input_r;
        input_r = (self.d_r[T][1] + self.d_r[T][2]) / 2.0;
        input_r = allpass(&mut self.a_r[U], &mut self.alp_r[U], self.delay[U], input_r);
        self.d_r[U][2] = self.d_r[U][1];
        self.d_r[U][1] = input_r;
        input_r = (self.d_r[U][1] + self.d_r[U][2]) / 2.0;
        input_r = allpass(&mut self.a_r[V], &mut self.alp_r[V], self.delay[V], input_r);
        self.d_r[V][2] = self.d_r[V][1];
        self.d_r[V][1] = input_r;
        input_r = (self.d_r[V][1] + self.d_r[V][2]) / 2.0;
        input_r = allpass(&mut self.a_r[W], &mut self.alp_r[W], self.delay[W], input_r);
        self.d_r[W][2] = self.d_r[W][1];
        self.d_r[W][1] = input_r;
        input_r = (self.d_r[W][1] + self.d_r[W][2]) / 2.0;
        input_r = allpass(&mut self.a_r[X], &mut self.alp_r[X], self.delay[X], input_r);
        self.d_r[X][2] = self.d_r[X][1];
        self.d_r[X][1] = input_r;
        input_r = (self.d_r[X][1] + self.d_r[X][2]) / 2.0;
        input_r = allpass(&mut self.a_r[Y], &mut self.alp_r[Y], self.delay[Y], input_r);
        self.d_r[Y][2] = self.d_r[Y][1];
        self.d_r[Y][1] = input_r;
        input_r = (self.d_r[Y][1] + self.d_r[Y][2]) / 2.0;
        input_r = allpass(&mut self.a_r[Z], &mut self.alp_r[Z], self.delay[Z], input_r);
        self.d_r[Z][2] = self.d_r[Z][1];
        self.d_r[Z][1] = input_r;
        input_r = (self.d_r[Z][1] + self.d_r[Z][2]) / 2.0;
        input_r = allpass(&mut self.o_r[A], &mut self.out_r[A], self.delay[A], input_r);
        self.d_r[A][5] = self.d_r[A][4];
        self.d_r[A][4] = input_r;
        input_r = (self.d_r[A][4] + self.d_r[A][5]) / 2.0;
        input_r = allpass(&mut self.o_r[B], &mut self.out_r[B], self.delay[B], input_r);
        self.d_r[B][5] = self.d_r[B][4];
        self.d_r[B][4] = input_r;
        input_r = (self.d_r[B][4] + self.d_r[B][5]) / 2.0;
        input_r = allpass(&mut self.o_r[C], &mut self.out_r[C], self.delay[C], input_r);
        self.d_r[C][5] = self.d_r[C][4];
        self.d_r[C][4] = input_r;
        input_r = (self.d_r[C][4] + self.d_r[C][5]) / 2.0;
        input_r = allpass(&mut self.o_r[D], &mut self.out_r[D], self.delay[D], input_r);
        self.d_r[D][5] = self.d_r[D][4];
        self.d_r[D][4] = input_r;
        input_r = (self.d_r[D][4] + self.d_r[D][5]) / 2.0;
        input_r = allpass(&mut self.o_r[E], &mut self.out_r[E], self.delay[E], input_r);
        self.d_r[E][5] = self.d_r[E][4];
        self.d_r[E][4] = input_r;
        input_r = (self.d_r[E][4] + self.d_r[E][5]) / 2.0;
        input_r = allpass(&mut self.o_r[F], &mut self.out_r[F], self.delay[F], input_r);
        self.d_r[F][5] = self.d_r[F][4];
        self.d_r[F][4] = input_r;
        input_r = (self.d_r[F][4] + self.d_r[F][5]) / 2.0;
        input_r = allpass(&mut self.o_r[G], &mut self.out_r[G], self.delay[G], input_r);
        self.d_r[G][5] = self.d_r[G][4];
        self.d_r[G][4] = input_r;
        input_r = (self.d_r[G][4] + self.d_r[G][5]) / 2.0;
        input_r = allpass(&mut self.o_r[H], &mut self.out_r[H], self.delay[H], input_r);
        self.d_r[H][5] = self.d_r[H][4];
        self.d_r[H][4] = input_r;
        input_r = (self.d_r[H][4] + self.d_r[H][5]) / 2.0;
        input_r = allpass(&mut self.o_r[I], &mut self.out_r[I], self.delay[I], input_r);
        self.d_r[I][5] = self.d_r[I][4];
        self.d_r[I][4] = input_r;
        input_r = (self.d_r[I][4] + self.d_r[I][5]) / 2.0;
        input_r = allpass(&mut self.o_r[J], &mut self.out_r[J], self.delay[J], input_r);
        self.d_r[J][5] = self.d_r[J][4];
        self.d_r[J][4] = input_r;
        input_r = (self.d_r[J][4] + self.d_r[J][5]) / 2.0;
        input_r = allpass(&mut self.o_r[K], &mut self.out_r[K], self.delay[K], input_r);
        self.d_r[K][5] = self.d_r[K][4];
        self.d_r[K][4] = input_r;
        input_r = (self.d_r[K][4] + self.d_r[K][5]) / 2.0;
        input_r = allpass(&mut self.o_r[L], &mut self.out_r[L], self.delay[L], input_r);
        self.d_r[L][5] = self.d_r[L][4];
        self.d_r[L][4] = input_r;
        input_r = (self.d_r[L][4] + self.d_r[L][5]) / 2.0;
        input_r = allpass(&mut self.o_r[M], &mut self.out_r[M], self.delay[M], input_r);
        self.d_r[M][5] = self.d_r[M][4];
        self.d_r[M][4] = input_r;
        input_r = (self.d_r[M][4] + self.d_r[M][5]) / 2.0;
        input_r = allpass(&mut self.o_r[N], &mut self.out_r[N], self.delay[N], input_r);
        self.d_r[N][5] = self.d_r[N][4];
        self.d_r[N][4] = input_r;
        input_r = (self.d_r[N][4] + self.d_r[N][5]) / 2.0;
        input_r = allpass(&mut self.o_r[O], &mut self.out_r[O], self.delay[O], input_r);
        self.d_r[O][5] = self.d_r[O][4];
        self.d_r[O][4] = input_r;
        input_r = (self.d_r[O][4] + self.d_r[O][5]) / 2.0;
        input_r = allpass(&mut self.o_r[P], &mut self.out_r[P], self.delay[P], input_r);
        self.d_r[P][5] = self.d_r[P][4];
        self.d_r[P][4] = input_r;
        input_r = (self.d_r[P][4] + self.d_r[P][5]) / 2.0;
        input_r = allpass(&mut self.o_r[Q], &mut self.out_r[Q], self.delay[Q], input_r);
        self.d_r[Q][5] = self.d_r[Q][4];
        self.d_r[Q][4] = input_r;
        input_r = (self.d_r[Q][4] + self.d_r[Q][5]) / 2.0;
        input_r = allpass(&mut self.o_r[R], &mut self.out_r[R], self.delay[R], input_r);
        self.d_r[R][5] = self.d_r[R][4];
        self.d_r[R][4] = input_r;
        input_r = (self.d_r[R][4] + self.d_r[R][5]) / 2.0;
        input_r = allpass(&mut self.o_r[S], &mut self.out_r[S], self.delay[S], input_r);
        self.d_r[S][5] = self.d_r[S][4];
        self.d_r[S][4] = input_r;
        input_r = (self.d_r[S][4] + self.d_r[S][5]) / 2.0;
        input_r = allpass(&mut self.o_r[T], &mut self.out_r[T], self.delay[T], input_r);
        self.d_r[T][5] = self.d_r[T][4];
        self.d_r[T][4] = input_r;
        input_r = (self.d_r[T][4] + self.d_r[T][5]) / 2.0;
        input_r = allpass(&mut self.o_r[U], &mut self.out_r[U], self.delay[U], input_r);
        self.d_r[U][5] = self.d_r[U][4];
        self.d_r[U][4] = input_r;
        input_r = (self.d_r[U][4] + self.d_r[U][5]) / 2.0;
        input_r = allpass(&mut self.o_r[V], &mut self.out_r[V], self.delay[V], input_r);
        self.d_r[V][5] = self.d_r[V][4];
        self.d_r[V][4] = input_r;
        input_r = (self.d_r[V][4] + self.d_r[V][5]) / 2.0;
        input_r = allpass(&mut self.o_r[W], &mut self.out_r[W], self.delay[W], input_r);
        self.d_r[W][5] = self.d_r[W][4];
        self.d_r[W][4] = input_r;
        input_r = (self.d_r[W][4] + self.d_r[W][5]) / 2.0;
        input_r = allpass(&mut self.o_r[X], &mut self.out_r[X], self.delay[X], input_r);
        self.d_r[X][5] = self.d_r[X][4];
        self.d_r[X][4] = input_r;
        input_r = (self.d_r[X][4] + self.d_r[X][5]) / 2.0;
        input_r = allpass(&mut self.o_r[Y], &mut self.out_r[Y], self.delay[Y], input_r);
        self.d_r[Y][5] = self.d_r[Y][4];
        self.d_r[Y][4] = input_r;
        input_r = (self.d_r[Y][4] + self.d_r[Y][5]) / 2.0;
        input_r = allpass(&mut self.o_r[Z], &mut self.out_r[Z], self.delay[Z], input_r);
        self.d_r[Z][5] = self.d_r[Z][4];
        self.d_r[Z][4] = input_r;
        input_r = (self.d_r[Z][4] + self.d_r[Z][5]) / 2.0;
        input_r
    }

    /// Zarathustra, the left channel: the plugin's `case 6` for it, statement for statement.
    fn zarathustra_left(&mut self, mut input_l: f64) -> f64 {
        input_l = allpass(&mut self.a_l[A], &mut self.alp_l[A], self.delay[A], input_l);
        self.d_l[A][3] = self.d_l[A][2];
        self.d_l[A][2] = self.d_l[A][1];
        self.d_l[A][1] = input_l;
        input_l = (self.d_l[A][1] + self.d_l[A][2] + self.d_l[Z][3]) / 3.0;
        input_l = allpass(&mut self.a_l[B], &mut self.alp_l[B], self.delay[B], input_l);
        self.d_l[B][3] = self.d_l[B][2];
        self.d_l[B][2] = self.d_l[B][1];
        self.d_l[B][1] = input_l;
        input_l = (self.d_l[B][1] + self.d_l[B][2] + self.d_l[B][3]) / 3.0;
        input_l = allpass(&mut self.a_l[C], &mut self.alp_l[C], self.delay[C], input_l);
        self.d_l[C][3] = self.d_l[C][2];
        self.d_l[C][2] = self.d_l[C][1];
        self.d_l[C][1] = input_l;
        input_l = (self.d_l[C][1] + self.d_l[C][2] + self.d_l[C][3]) / 3.0;
        input_l = allpass(&mut self.a_l[D], &mut self.alp_l[D], self.delay[D], input_l);
        self.d_l[D][3] = self.d_l[D][2];
        self.d_l[D][2] = self.d_l[D][1];
        self.d_l[D][1] = input_l;
        input_l = (self.d_l[D][1] + self.d_l[D][2] + self.d_l[D][3]) / 3.0;
        input_l = allpass(&mut self.a_l[E], &mut self.alp_l[E], self.delay[E], input_l);
        self.d_l[E][3] = self.d_l[E][2];
        self.d_l[E][2] = self.d_l[E][1];
        self.d_l[E][1] = input_l;
        input_l = (self.d_l[E][1] + self.d_l[E][2] + self.d_l[E][3]) / 3.0;
        input_l = allpass(&mut self.a_l[F], &mut self.alp_l[F], self.delay[F], input_l);
        self.d_l[F][3] = self.d_l[F][2];
        self.d_l[F][2] = self.d_l[F][1];
        self.d_l[F][1] = input_l;
        input_l = (self.d_l[F][1] + self.d_l[F][2] + self.d_l[F][3]) / 3.0;
        input_l = allpass(&mut self.a_l[G], &mut self.alp_l[G], self.delay[G], input_l);
        self.d_l[G][3] = self.d_l[G][2];
        self.d_l[G][2] = self.d_l[G][1];
        self.d_l[G][1] = input_l;
        input_l = (self.d_l[G][1] + self.d_l[G][2] + self.d_l[G][3]) / 3.0;
        input_l = allpass(&mut self.a_l[H], &mut self.alp_l[H], self.delay[H], input_l);
        self.d_l[H][3] = self.d_l[H][2];
        self.d_l[H][2] = self.d_l[H][1];
        self.d_l[H][1] = input_l;
        input_l = (self.d_l[H][1] + self.d_l[H][2] + self.d_l[H][3]) / 3.0;
        input_l = allpass(&mut self.a_l[I], &mut self.alp_l[I], self.delay[I], input_l);
        self.d_l[I][3] = self.d_l[I][2];
        self.d_l[I][2] = self.d_l[I][1];
        self.d_l[I][1] = input_l;
        input_l = (self.d_l[I][1] + self.d_l[I][2] + self.d_l[I][3]) / 3.0;
        input_l = allpass(&mut self.a_l[J], &mut self.alp_l[J], self.delay[J], input_l);
        self.d_l[J][3] = self.d_l[J][2];
        self.d_l[J][2] = self.d_l[J][1];
        self.d_l[J][1] = input_l;
        input_l = (self.d_l[J][1] + self.d_l[J][2] + self.d_l[J][3]) / 3.0;
        input_l = allpass(&mut self.a_l[K], &mut self.alp_l[K], self.delay[K], input_l);
        self.d_l[K][3] = self.d_l[K][2];
        self.d_l[K][2] = self.d_l[K][1];
        self.d_l[K][1] = input_l;
        input_l = (self.d_l[K][1] + self.d_l[K][2] + self.d_l[K][3]) / 3.0;
        input_l = allpass(&mut self.a_l[L], &mut self.alp_l[L], self.delay[L], input_l);
        self.d_l[L][3] = self.d_l[L][2];
        self.d_l[L][2] = self.d_l[L][1];
        self.d_l[L][1] = input_l;
        input_l = (self.d_l[L][1] + self.d_l[L][2] + self.d_l[L][3]) / 3.0;
        input_l = allpass(&mut self.a_l[M], &mut self.alp_l[M], self.delay[M], input_l);
        self.d_l[M][3] = self.d_l[M][2];
        self.d_l[M][2] = self.d_l[M][1];
        self.d_l[M][1] = input_l;
        input_l = (self.d_l[M][1] + self.d_l[M][2] + self.d_l[M][3]) / 3.0;
        input_l = allpass(&mut self.a_l[N], &mut self.alp_l[N], self.delay[N], input_l);
        self.d_l[N][3] = self.d_l[N][2];
        self.d_l[N][2] = self.d_l[N][1];
        self.d_l[N][1] = input_l;
        input_l = (self.d_l[N][1] + self.d_l[N][2] + self.d_l[N][3]) / 3.0;
        input_l = allpass(&mut self.a_l[O], &mut self.alp_l[O], self.delay[O], input_l);
        self.d_l[O][3] = self.d_l[O][2];
        self.d_l[O][2] = self.d_l[O][1];
        self.d_l[O][1] = input_l;
        input_l = (self.d_l[O][1] + self.d_l[O][2] + self.d_l[O][3]) / 3.0;
        input_l = allpass(&mut self.a_l[P], &mut self.alp_l[P], self.delay[P], input_l);
        self.d_l[P][3] = self.d_l[P][2];
        self.d_l[P][2] = self.d_l[P][1];
        self.d_l[P][1] = input_l;
        input_l = (self.d_l[P][1] + self.d_l[P][2] + self.d_l[P][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Q], &mut self.alp_l[Q], self.delay[Q], input_l);
        self.d_l[Q][3] = self.d_l[Q][2];
        self.d_l[Q][2] = self.d_l[Q][1];
        self.d_l[Q][1] = input_l;
        input_l = (self.d_l[Q][1] + self.d_l[Q][2] + self.d_l[Q][3]) / 3.0;
        input_l = allpass(&mut self.a_l[R], &mut self.alp_l[R], self.delay[R], input_l);
        self.d_l[R][3] = self.d_l[R][2];
        self.d_l[R][2] = self.d_l[R][1];
        self.d_l[R][1] = input_l;
        input_l = (self.d_l[R][1] + self.d_l[R][2] + self.d_l[R][3]) / 3.0;
        input_l = allpass(&mut self.a_l[S], &mut self.alp_l[S], self.delay[S], input_l);
        self.d_l[S][3] = self.d_l[S][2];
        self.d_l[S][2] = self.d_l[S][1];
        self.d_l[S][1] = input_l;
        input_l = (self.d_l[S][1] + self.d_l[S][2] + self.d_l[S][3]) / 3.0;
        input_l = allpass(&mut self.a_l[T], &mut self.alp_l[T], self.delay[T], input_l);
        self.d_l[T][3] = self.d_l[T][2];
        self.d_l[T][2] = self.d_l[T][1];
        self.d_l[T][1] = input_l;
        input_l = (self.d_l[T][1] + self.d_l[T][2] + self.d_l[T][3]) / 3.0;
        input_l = allpass(&mut self.a_l[U], &mut self.alp_l[U], self.delay[U], input_l);
        self.d_l[U][3] = self.d_l[U][2];
        self.d_l[U][2] = self.d_l[U][1];
        self.d_l[U][1] = input_l;
        input_l = (self.d_l[U][1] + self.d_l[U][2] + self.d_l[U][3]) / 3.0;
        input_l = allpass(&mut self.a_l[V], &mut self.alp_l[V], self.delay[V], input_l);
        self.d_l[V][3] = self.d_l[V][2];
        self.d_l[V][2] = self.d_l[V][1];
        self.d_l[V][1] = input_l;
        input_l = (self.d_l[V][1] + self.d_l[V][2] + self.d_l[V][3]) / 3.0;
        input_l = allpass(&mut self.a_l[W], &mut self.alp_l[W], self.delay[W], input_l);
        self.d_l[W][3] = self.d_l[W][2];
        self.d_l[W][2] = self.d_l[W][1];
        self.d_l[W][1] = input_l;
        input_l = (self.d_l[W][1] + self.d_l[W][2] + self.d_l[W][3]) / 3.0;
        input_l = allpass(&mut self.a_l[X], &mut self.alp_l[X], self.delay[X], input_l);
        self.d_l[X][3] = self.d_l[X][2];
        self.d_l[X][2] = self.d_l[X][1];
        self.d_l[X][1] = input_l;
        input_l = (self.d_l[X][1] + self.d_l[X][2] + self.d_l[X][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Y], &mut self.alp_l[Y], self.delay[Y], input_l);
        self.d_l[Y][3] = self.d_l[Y][2];
        self.d_l[Y][2] = self.d_l[Y][1];
        self.d_l[Y][1] = input_l;
        input_l = (self.d_l[Y][1] + self.d_l[Y][2] + self.d_l[Y][3]) / 3.0;
        input_l = allpass(&mut self.a_l[Z], &mut self.alp_l[Z], self.delay[Z], input_l);
        self.d_l[Z][3] = self.d_l[Z][2];
        self.d_l[Z][2] = self.d_l[Z][1];
        self.d_l[Z][1] = input_l;
        input_l = (self.d_l[Z][1] + self.d_l[Z][2] + self.d_l[Z][3]) / 3.0;
        input_l = allpass(&mut self.o_l[A], &mut self.out_l[A], self.delay[A], input_l);
        self.d_l[A][6] = self.d_l[A][5];
        self.d_l[A][5] = self.d_l[A][4];
        self.d_l[A][4] = input_l;
        input_l = (self.d_l[C][1] + self.d_l[A][5] + self.d_l[A][6]) / 3.0;
        input_l = allpass(&mut self.o_l[B], &mut self.out_l[B], self.delay[B], input_l);
        self.d_l[B][6] = self.d_l[B][5];
        self.d_l[B][5] = self.d_l[B][4];
        self.d_l[B][4] = input_l;
        input_l = (self.d_l[B][4] + self.d_l[B][5] + self.d_l[B][6]) / 3.0;
        input_l = allpass(&mut self.o_l[C], &mut self.out_l[C], self.delay[C], input_l);
        self.d_l[C][6] = self.d_l[C][5];
        self.d_l[C][5] = self.d_l[C][4];
        self.d_l[C][4] = input_l;
        input_l = (self.d_l[C][4] + self.d_l[C][5] + self.d_l[C][6]) / 3.0;
        input_l = allpass(&mut self.o_l[D], &mut self.out_l[D], self.delay[D], input_l);
        self.d_l[D][6] = self.d_l[D][5];
        self.d_l[D][5] = self.d_l[D][4];
        self.d_l[D][4] = input_l;
        input_l = (self.d_l[D][4] + self.d_l[D][5] + self.d_l[D][6]) / 3.0;
        input_l = allpass(&mut self.o_l[E], &mut self.out_l[E], self.delay[E], input_l);
        self.d_l[E][6] = self.d_l[E][5];
        self.d_l[E][5] = self.d_l[E][4];
        self.d_l[E][4] = input_l;
        input_l = (self.d_l[E][4] + self.d_l[E][5] + self.d_l[E][6]) / 3.0;
        input_l = allpass(&mut self.o_l[F], &mut self.out_l[F], self.delay[F], input_l);
        self.d_l[F][6] = self.d_l[F][5];
        self.d_l[F][5] = self.d_l[F][4];
        self.d_l[F][4] = input_l;
        input_l = (self.d_l[F][4] + self.d_l[F][5] + self.d_l[F][6]) / 3.0;
        input_l = allpass(&mut self.o_l[G], &mut self.out_l[G], self.delay[G], input_l);
        self.d_l[G][6] = self.d_l[G][5];
        self.d_l[G][5] = self.d_l[G][4];
        self.d_l[G][4] = input_l;
        input_l = (self.d_l[G][4] + self.d_l[G][5] + self.d_l[G][6]) / 3.0;
        input_l = allpass(&mut self.o_l[H], &mut self.out_l[H], self.delay[H], input_l);
        self.d_l[H][6] = self.d_l[H][5];
        self.d_l[H][5] = self.d_l[H][4];
        self.d_l[H][4] = input_l;
        input_l = (self.d_l[H][4] + self.d_l[H][5] + self.d_l[H][6]) / 3.0;
        input_l = allpass(&mut self.o_l[I], &mut self.out_l[I], self.delay[I], input_l);
        self.d_l[I][6] = self.d_l[I][5];
        self.d_l[I][5] = self.d_l[I][4];
        self.d_l[I][4] = input_l;
        input_l = (self.d_l[I][4] + self.d_l[I][5] + self.d_l[I][6]) / 3.0;
        input_l = allpass(&mut self.o_l[J], &mut self.out_l[J], self.delay[J], input_l);
        self.d_l[J][6] = self.d_l[J][5];
        self.d_l[J][5] = self.d_l[J][4];
        self.d_l[J][4] = input_l;
        input_l = (self.d_l[J][4] + self.d_l[J][5] + self.d_l[J][6]) / 3.0;
        input_l = allpass(&mut self.o_l[K], &mut self.out_l[K], self.delay[K], input_l);
        self.d_l[K][6] = self.d_l[K][5];
        self.d_l[K][5] = self.d_l[K][4];
        self.d_l[K][4] = input_l;
        input_l = (self.d_l[K][4] + self.d_l[K][5] + self.d_l[K][6]) / 3.0;
        input_l = allpass(&mut self.o_l[L], &mut self.out_l[L], self.delay[L], input_l);
        self.d_l[L][6] = self.d_l[L][5];
        self.d_l[L][5] = self.d_l[L][4];
        self.d_l[L][4] = input_l;
        input_l = (self.d_l[L][4] + self.d_l[L][5] + self.d_l[L][6]) / 3.0;
        input_l = allpass(&mut self.o_l[M], &mut self.out_l[M], self.delay[M], input_l);
        self.d_l[M][6] = self.d_l[M][5];
        self.d_l[M][5] = self.d_l[M][4];
        self.d_l[M][4] = input_l;
        input_l = (self.d_l[M][4] + self.d_l[M][5] + self.d_l[M][6]) / 3.0;
        input_l = allpass(&mut self.o_l[N], &mut self.out_l[N], self.delay[N], input_l);
        self.d_l[N][6] = self.d_l[N][5];
        self.d_l[N][5] = self.d_l[N][4];
        self.d_l[N][4] = input_l;
        input_l = (self.d_l[N][4] + self.d_l[N][5] + self.d_l[N][6]) / 3.0;
        input_l = allpass(&mut self.o_l[O], &mut self.out_l[O], self.delay[O], input_l);
        self.d_l[O][6] = self.d_l[O][5];
        self.d_l[O][5] = self.d_l[O][4];
        self.d_l[O][4] = input_l;
        input_l = (self.d_l[O][4] + self.d_l[O][5] + self.d_l[O][6]) / 3.0;
        input_l = allpass(&mut self.o_l[P], &mut self.out_l[P], self.delay[P], input_l);
        self.d_l[P][6] = self.d_l[P][5];
        self.d_l[P][5] = self.d_l[P][4];
        self.d_l[P][4] = input_l;
        input_l = (self.d_l[P][4] + self.d_l[P][5] + self.d_l[P][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Q], &mut self.out_l[Q], self.delay[Q], input_l);
        self.d_l[Q][6] = self.d_l[Q][5];
        self.d_l[Q][5] = self.d_l[Q][4];
        self.d_l[Q][4] = input_l;
        input_l = (self.d_l[Q][4] + self.d_l[Q][5] + self.d_l[Q][6]) / 3.0;
        input_l = allpass(&mut self.o_l[R], &mut self.out_l[R], self.delay[R], input_l);
        self.d_l[R][6] = self.d_l[R][5];
        self.d_l[R][5] = self.d_l[R][4];
        self.d_l[R][4] = input_l;
        input_l = (self.d_l[R][4] + self.d_l[R][5] + self.d_l[R][6]) / 3.0;
        input_l = allpass(&mut self.o_l[S], &mut self.out_l[S], self.delay[S], input_l);
        self.d_l[S][6] = self.d_l[S][5];
        self.d_l[S][5] = self.d_l[S][4];
        self.d_l[S][4] = input_l;
        input_l = (self.d_l[S][4] + self.d_l[S][5] + self.d_l[S][6]) / 3.0;
        input_l = allpass(&mut self.o_l[T], &mut self.out_l[T], self.delay[T], input_l);
        self.d_l[T][6] = self.d_l[T][5];
        self.d_l[T][5] = self.d_l[T][4];
        self.d_l[T][4] = input_l;
        input_l = (self.d_l[T][4] + self.d_l[T][5] + self.d_l[T][6]) / 3.0;
        input_l = allpass(&mut self.o_l[U], &mut self.out_l[U], self.delay[U], input_l);
        self.d_l[U][6] = self.d_l[U][5];
        self.d_l[U][5] = self.d_l[U][4];
        self.d_l[U][4] = input_l;
        input_l = (self.d_l[U][4] + self.d_l[U][5] + self.d_l[U][6]) / 3.0;
        input_l = allpass(&mut self.o_l[V], &mut self.out_l[V], self.delay[V], input_l);
        self.d_l[V][6] = self.d_l[V][5];
        self.d_l[V][5] = self.d_l[V][4];
        self.d_l[V][4] = input_l;
        input_l = (self.d_l[V][4] + self.d_l[V][5] + self.d_l[V][6]) / 3.0;
        input_l = allpass(&mut self.o_l[W], &mut self.out_l[W], self.delay[W], input_l);
        self.d_l[W][6] = self.d_l[W][5];
        self.d_l[W][5] = self.d_l[W][4];
        self.d_l[W][4] = input_l;
        input_l = (self.d_l[W][4] + self.d_l[W][5] + self.d_l[W][6]) / 3.0;
        input_l = allpass(&mut self.o_l[X], &mut self.out_l[X], self.delay[X], input_l);
        self.d_l[X][6] = self.d_l[X][5];
        self.d_l[X][5] = self.d_l[X][4];
        self.d_l[X][4] = input_l;
        input_l = (self.d_l[X][4] + self.d_l[X][5] + self.d_l[X][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Y], &mut self.out_l[Y], self.delay[Y], input_l);
        self.d_l[Y][6] = self.d_l[Y][5];
        self.d_l[Y][5] = self.d_l[Y][4];
        self.d_l[Y][4] = input_l;
        input_l = (self.d_l[Y][4] + self.d_l[Y][5] + self.d_l[Y][6]) / 3.0;
        input_l = allpass(&mut self.o_l[Z], &mut self.out_l[Z], self.delay[Z], input_l);
        self.d_l[Z][6] = self.d_l[Z][5];
        self.d_l[Z][5] = self.d_l[Z][4];
        self.d_l[Z][4] = input_l;
        input_l = self.d_l[Z][4] + self.d_l[Z][5] + self.d_l[Z][6];
        input_l
    }

    /// Zarathustra, the right channel: the plugin's `case 6` for it, statement for statement.
    fn zarathustra_right(&mut self, mut input_r: f64) -> f64 {
        input_r = allpass(&mut self.a_r[A], &mut self.alp_r[A], self.delay[A], input_r);
        self.d_r[A][3] = self.d_r[A][2];
        self.d_r[A][2] = self.d_r[A][1];
        self.d_r[A][1] = input_r;
        input_r = (self.d_r[A][1] + self.d_r[A][2] + self.d_r[Z][3]) / 3.0;
        input_r = allpass(&mut self.a_r[B], &mut self.alp_r[B], self.delay[B], input_r);
        self.d_r[B][3] = self.d_r[B][2];
        self.d_r[B][2] = self.d_r[B][1];
        self.d_r[B][1] = input_r;
        input_r = (self.d_r[B][1] + self.d_r[B][2] + self.d_r[B][3]) / 3.0;
        input_r = allpass(&mut self.a_r[C], &mut self.alp_r[C], self.delay[C], input_r);
        self.d_r[C][3] = self.d_r[C][2];
        self.d_r[C][2] = self.d_r[C][1];
        self.d_r[C][1] = input_r;
        input_r = (self.d_r[C][1] + self.d_r[C][2] + self.d_r[C][3]) / 3.0;
        input_r = allpass(&mut self.a_r[D], &mut self.alp_r[D], self.delay[D], input_r);
        self.d_r[D][3] = self.d_r[D][2];
        self.d_r[D][2] = self.d_r[D][1];
        self.d_r[D][1] = input_r;
        input_r = (self.d_r[D][1] + self.d_r[D][2] + self.d_r[D][3]) / 3.0;
        input_r = allpass(&mut self.a_r[E], &mut self.alp_r[E], self.delay[E], input_r);
        self.d_r[E][3] = self.d_r[E][2];
        self.d_r[E][2] = self.d_r[E][1];
        self.d_r[E][1] = input_r;
        input_r = (self.d_r[E][1] + self.d_r[E][2] + self.d_r[E][3]) / 3.0;
        input_r = allpass(&mut self.a_r[F], &mut self.alp_r[F], self.delay[F], input_r);
        self.d_r[F][3] = self.d_r[F][2];
        self.d_r[F][2] = self.d_r[F][1];
        self.d_r[F][1] = input_r;
        input_r = (self.d_r[F][1] + self.d_r[F][2] + self.d_r[F][3]) / 3.0;
        input_r = allpass(&mut self.a_r[G], &mut self.alp_r[G], self.delay[G], input_r);
        self.d_r[G][3] = self.d_r[G][2];
        self.d_r[G][2] = self.d_r[G][1];
        self.d_r[G][1] = input_r;
        input_r = (self.d_r[G][1] + self.d_r[G][2] + self.d_r[G][3]) / 3.0;
        input_r = allpass(&mut self.a_r[H], &mut self.alp_r[H], self.delay[H], input_r);
        self.d_r[H][3] = self.d_r[H][2];
        self.d_r[H][2] = self.d_r[H][1];
        self.d_r[H][1] = input_r;
        input_r = (self.d_r[H][1] + self.d_r[H][2] + self.d_r[H][3]) / 3.0;
        input_r = allpass(&mut self.a_r[I], &mut self.alp_r[I], self.delay[I], input_r);
        self.d_r[I][3] = self.d_r[I][2];
        self.d_r[I][2] = self.d_r[I][1];
        self.d_r[I][1] = input_r;
        input_r = (self.d_r[I][1] + self.d_r[I][2] + self.d_r[I][3]) / 3.0;
        input_r = allpass(&mut self.a_r[J], &mut self.alp_r[J], self.delay[J], input_r);
        self.d_r[J][3] = self.d_r[J][2];
        self.d_r[J][2] = self.d_r[J][1];
        self.d_r[J][1] = input_r;
        input_r = (self.d_r[J][1] + self.d_r[J][2] + self.d_r[J][3]) / 3.0;
        input_r = allpass(&mut self.a_r[K], &mut self.alp_r[K], self.delay[K], input_r);
        self.d_r[K][3] = self.d_r[K][2];
        self.d_r[K][2] = self.d_r[K][1];
        self.d_r[K][1] = input_r;
        input_r = (self.d_r[K][1] + self.d_r[K][2] + self.d_r[K][3]) / 3.0;
        input_r = allpass(&mut self.a_r[L], &mut self.alp_r[L], self.delay[L], input_r);
        self.d_r[L][3] = self.d_r[L][2];
        self.d_r[L][2] = self.d_r[L][1];
        self.d_r[L][1] = input_r;
        input_r = (self.d_r[L][1] + self.d_r[L][2] + self.d_r[L][3]) / 3.0;
        input_r = allpass(&mut self.a_r[M], &mut self.alp_r[M], self.delay[M], input_r);
        self.d_r[M][3] = self.d_r[M][2];
        self.d_r[M][2] = self.d_r[M][1];
        self.d_r[M][1] = input_r;
        input_r = (self.d_r[M][1] + self.d_r[M][2] + self.d_r[M][3]) / 3.0;
        input_r = allpass(&mut self.a_r[N], &mut self.alp_r[N], self.delay[N], input_r);
        self.d_r[N][3] = self.d_r[N][2];
        self.d_r[N][2] = self.d_r[N][1];
        self.d_r[N][1] = input_r;
        input_r = (self.d_r[N][1] + self.d_r[N][2] + self.d_r[N][3]) / 3.0;
        input_r = allpass(&mut self.a_r[O], &mut self.alp_r[O], self.delay[O], input_r);
        self.d_r[O][3] = self.d_r[O][2];
        self.d_r[O][2] = self.d_r[O][1];
        self.d_r[O][1] = input_r;
        input_r = (self.d_r[O][1] + self.d_r[O][2] + self.d_r[O][3]) / 3.0;
        input_r = allpass(&mut self.a_r[P], &mut self.alp_r[P], self.delay[P], input_r);
        self.d_r[P][3] = self.d_r[P][2];
        self.d_r[P][2] = self.d_r[P][1];
        self.d_r[P][1] = input_r;
        input_r = (self.d_r[P][1] + self.d_r[P][2] + self.d_r[P][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Q], &mut self.alp_r[Q], self.delay[Q], input_r);
        self.d_r[Q][3] = self.d_r[Q][2];
        self.d_r[Q][2] = self.d_r[Q][1];
        self.d_r[Q][1] = input_r;
        input_r = (self.d_r[Q][1] + self.d_r[Q][2] + self.d_r[Q][3]) / 3.0;
        input_r = allpass(&mut self.a_r[R], &mut self.alp_r[R], self.delay[R], input_r);
        self.d_r[R][3] = self.d_r[R][2];
        self.d_r[R][2] = self.d_r[R][1];
        self.d_r[R][1] = input_r;
        input_r = (self.d_r[R][1] + self.d_r[R][2] + self.d_r[R][3]) / 3.0;
        input_r = allpass(&mut self.a_r[S], &mut self.alp_r[S], self.delay[S], input_r);
        self.d_r[S][3] = self.d_r[S][2];
        self.d_r[S][2] = self.d_r[S][1];
        self.d_r[S][1] = input_r;
        input_r = (self.d_r[S][1] + self.d_r[S][2] + self.d_r[S][3]) / 3.0;
        input_r = allpass(&mut self.a_r[T], &mut self.alp_r[T], self.delay[T], input_r);
        self.d_r[T][3] = self.d_r[T][2];
        self.d_r[T][2] = self.d_r[T][1];
        self.d_r[T][1] = input_r;
        input_r = (self.d_r[T][1] + self.d_r[T][2] + self.d_r[T][3]) / 3.0;
        input_r = allpass(&mut self.a_r[U], &mut self.alp_r[U], self.delay[U], input_r);
        self.d_r[U][3] = self.d_r[U][2];
        self.d_r[U][2] = self.d_r[U][1];
        self.d_r[U][1] = input_r;
        input_r = (self.d_r[U][1] + self.d_r[U][2] + self.d_r[U][3]) / 3.0;
        input_r = allpass(&mut self.a_r[V], &mut self.alp_r[V], self.delay[V], input_r);
        self.d_r[V][3] = self.d_r[V][2];
        self.d_r[V][2] = self.d_r[V][1];
        self.d_r[V][1] = input_r;
        input_r = (self.d_r[V][1] + self.d_r[V][2] + self.d_r[V][3]) / 3.0;
        input_r = allpass(&mut self.a_r[W], &mut self.alp_r[W], self.delay[W], input_r);
        self.d_r[W][3] = self.d_r[W][2];
        self.d_r[W][2] = self.d_r[W][1];
        self.d_r[W][1] = input_r;
        input_r = (self.d_r[W][1] + self.d_r[W][2] + self.d_r[W][3]) / 3.0;
        input_r = allpass(&mut self.a_r[X], &mut self.alp_r[X], self.delay[X], input_r);
        self.d_r[X][3] = self.d_r[X][2];
        self.d_r[X][2] = self.d_r[X][1];
        self.d_r[X][1] = input_r;
        input_r = (self.d_r[X][1] + self.d_r[X][2] + self.d_r[X][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Y], &mut self.alp_r[Y], self.delay[Y], input_r);
        self.d_r[Y][3] = self.d_r[Y][2];
        self.d_r[Y][2] = self.d_r[Y][1];
        self.d_r[Y][1] = input_r;
        input_r = (self.d_r[Y][1] + self.d_r[Y][2] + self.d_r[Y][3]) / 3.0;
        input_r = allpass(&mut self.a_r[Z], &mut self.alp_r[Z], self.delay[Z], input_r);
        self.d_r[Z][3] = self.d_r[Z][2];
        self.d_r[Z][2] = self.d_r[Z][1];
        self.d_r[Z][1] = input_r;
        input_r = (self.d_r[Z][1] + self.d_r[Z][2] + self.d_r[Z][3]) / 3.0;
        input_r = allpass(&mut self.o_r[A], &mut self.out_r[A], self.delay[A], input_r);
        self.d_r[A][6] = self.d_r[A][5];
        self.d_r[A][5] = self.d_r[A][4];
        self.d_r[A][4] = input_r;
        input_r = (self.d_r[C][1] + self.d_r[A][5] + self.d_r[A][6]) / 3.0;
        input_r = allpass(&mut self.o_r[B], &mut self.out_r[B], self.delay[B], input_r);
        self.d_r[B][6] = self.d_r[B][5];
        self.d_r[B][5] = self.d_r[B][4];
        self.d_r[B][4] = input_r;
        input_r = (self.d_r[B][4] + self.d_r[B][5] + self.d_r[B][6]) / 3.0;
        input_r = allpass(&mut self.o_r[C], &mut self.out_r[C], self.delay[C], input_r);
        self.d_r[C][6] = self.d_r[C][5];
        self.d_r[C][5] = self.d_r[C][4];
        self.d_r[C][4] = input_r;
        input_r = (self.d_r[C][4] + self.d_r[C][5] + self.d_r[C][6]) / 3.0;
        input_r = allpass(&mut self.o_r[D], &mut self.out_r[D], self.delay[D], input_r);
        self.d_r[D][6] = self.d_r[D][5];
        self.d_r[D][5] = self.d_r[D][4];
        self.d_r[D][4] = input_r;
        input_r = (self.d_r[D][4] + self.d_r[D][5] + self.d_r[D][6]) / 3.0;
        input_r = allpass(&mut self.o_r[E], &mut self.out_r[E], self.delay[E], input_r);
        self.d_r[E][6] = self.d_r[E][5];
        self.d_r[E][5] = self.d_r[E][4];
        self.d_r[E][4] = input_r;
        input_r = (self.d_r[E][4] + self.d_r[E][5] + self.d_r[E][6]) / 3.0;
        input_r = allpass(&mut self.o_r[F], &mut self.out_r[F], self.delay[F], input_r);
        self.d_r[F][6] = self.d_r[F][5];
        self.d_r[F][5] = self.d_r[F][4];
        self.d_r[F][4] = input_r;
        input_r = (self.d_r[F][4] + self.d_r[F][5] + self.d_r[F][6]) / 3.0;
        input_r = allpass(&mut self.o_r[G], &mut self.out_r[G], self.delay[G], input_r);
        self.d_r[G][6] = self.d_r[G][5];
        self.d_r[G][5] = self.d_r[G][4];
        self.d_r[G][4] = input_r;
        input_r = (self.d_r[G][4] + self.d_r[G][5] + self.d_r[G][6]) / 3.0;
        input_r = allpass(&mut self.o_r[H], &mut self.out_r[H], self.delay[H], input_r);
        self.d_r[H][6] = self.d_r[H][5];
        self.d_r[H][5] = self.d_r[H][4];
        self.d_r[H][4] = input_r;
        input_r = (self.d_r[H][4] + self.d_r[H][5] + self.d_r[H][6]) / 3.0;
        input_r = allpass(&mut self.o_r[I], &mut self.out_r[I], self.delay[I], input_r);
        self.d_r[I][6] = self.d_r[I][5];
        self.d_r[I][5] = self.d_r[I][4];
        self.d_r[I][4] = input_r;
        input_r = (self.d_r[I][4] + self.d_r[I][5] + self.d_r[I][6]) / 3.0;
        input_r = allpass(&mut self.o_r[J], &mut self.out_r[J], self.delay[J], input_r);
        self.d_r[J][6] = self.d_r[J][5];
        self.d_r[J][5] = self.d_r[J][4];
        self.d_r[J][4] = input_r;
        input_r = (self.d_r[J][4] + self.d_r[J][5] + self.d_r[J][6]) / 3.0;
        input_r = allpass(&mut self.o_r[K], &mut self.out_r[K], self.delay[K], input_r);
        self.d_r[K][6] = self.d_r[K][5];
        self.d_r[K][5] = self.d_r[K][4];
        self.d_r[K][4] = input_r;
        input_r = (self.d_r[K][4] + self.d_r[K][5] + self.d_r[K][6]) / 3.0;
        input_r = allpass(&mut self.o_r[L], &mut self.out_r[L], self.delay[L], input_r);
        self.d_r[L][6] = self.d_r[L][5];
        self.d_r[L][5] = self.d_r[L][4];
        self.d_r[L][4] = input_r;
        input_r = (self.d_r[L][4] + self.d_r[L][5] + self.d_r[L][6]) / 3.0;
        input_r = allpass(&mut self.o_r[M], &mut self.out_r[M], self.delay[M], input_r);
        self.d_r[M][6] = self.d_r[M][5];
        self.d_r[M][5] = self.d_r[M][4];
        self.d_r[M][4] = input_r;
        input_r = (self.d_r[M][4] + self.d_r[M][5] + self.d_r[M][6]) / 3.0;
        input_r = allpass(&mut self.o_r[N], &mut self.out_r[N], self.delay[N], input_r);
        self.d_r[N][6] = self.d_r[N][5];
        self.d_r[N][5] = self.d_r[N][4];
        self.d_r[N][4] = input_r;
        input_r = (self.d_r[N][4] + self.d_r[N][5] + self.d_r[N][6]) / 3.0;
        input_r = allpass(&mut self.o_r[O], &mut self.out_r[O], self.delay[O], input_r);
        self.d_r[O][6] = self.d_r[O][5];
        self.d_r[O][5] = self.d_r[O][4];
        self.d_r[O][4] = input_r;
        input_r = (self.d_r[O][4] + self.d_r[O][5] + self.d_r[O][6]) / 3.0;
        input_r = allpass(&mut self.o_r[P], &mut self.out_r[P], self.delay[P], input_r);
        self.d_r[P][6] = self.d_r[P][5];
        self.d_r[P][5] = self.d_r[P][4];
        self.d_r[P][4] = input_r;
        input_r = (self.d_r[P][4] + self.d_r[P][5] + self.d_r[P][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Q], &mut self.out_r[Q], self.delay[Q], input_r);
        self.d_r[Q][6] = self.d_r[Q][5];
        self.d_r[Q][5] = self.d_r[Q][4];
        self.d_r[Q][4] = input_r;
        input_r = (self.d_r[Q][4] + self.d_r[Q][5] + self.d_r[Q][6]) / 3.0;
        input_r = allpass(&mut self.o_r[R], &mut self.out_r[R], self.delay[R], input_r);
        self.d_r[R][6] = self.d_r[R][5];
        self.d_r[R][5] = self.d_r[R][4];
        self.d_r[R][4] = input_r;
        input_r = (self.d_r[R][4] + self.d_r[R][5] + self.d_r[R][6]) / 3.0;
        input_r = allpass(&mut self.o_r[S], &mut self.out_r[S], self.delay[S], input_r);
        self.d_r[S][6] = self.d_r[S][5];
        self.d_r[S][5] = self.d_r[S][4];
        self.d_r[S][4] = input_r;
        input_r = (self.d_r[S][4] + self.d_r[S][5] + self.d_r[S][6]) / 3.0;
        input_r = allpass(&mut self.o_r[T], &mut self.out_r[T], self.delay[T], input_r);
        self.d_r[T][6] = self.d_r[T][5];
        self.d_r[T][5] = self.d_r[T][4];
        self.d_r[T][4] = input_r;
        input_r = (self.d_r[T][4] + self.d_r[T][5] + self.d_r[T][6]) / 3.0;
        input_r = allpass(&mut self.o_r[U], &mut self.out_r[U], self.delay[U], input_r);
        self.d_r[U][6] = self.d_r[U][5];
        self.d_r[U][5] = self.d_r[U][4];
        self.d_r[U][4] = input_r;
        input_r = (self.d_r[U][4] + self.d_r[U][5] + self.d_r[U][6]) / 3.0;
        input_r = allpass(&mut self.o_r[V], &mut self.out_r[V], self.delay[V], input_r);
        self.d_r[V][6] = self.d_r[V][5];
        self.d_r[V][5] = self.d_r[V][4];
        self.d_r[V][4] = input_r;
        input_r = (self.d_r[V][4] + self.d_r[V][5] + self.d_r[V][6]) / 3.0;
        input_r = allpass(&mut self.o_r[W], &mut self.out_r[W], self.delay[W], input_r);
        self.d_r[W][6] = self.d_r[W][5];
        self.d_r[W][5] = self.d_r[W][4];
        self.d_r[W][4] = input_r;
        input_r = (self.d_r[W][4] + self.d_r[W][5] + self.d_r[W][6]) / 3.0;
        input_r = allpass(&mut self.o_r[X], &mut self.out_r[X], self.delay[X], input_r);
        self.d_r[X][6] = self.d_r[X][5];
        self.d_r[X][5] = self.d_r[X][4];
        self.d_r[X][4] = input_r;
        input_r = (self.d_r[X][4] + self.d_r[X][5] + self.d_r[X][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Y], &mut self.out_r[Y], self.delay[Y], input_r);
        self.d_r[Y][6] = self.d_r[Y][5];
        self.d_r[Y][5] = self.d_r[Y][4];
        self.d_r[Y][4] = input_r;
        input_r = (self.d_r[Y][4] + self.d_r[Y][5] + self.d_r[Y][6]) / 3.0;
        input_r = allpass(&mut self.o_r[Z], &mut self.out_r[Z], self.delay[Z], input_r);
        self.d_r[Z][6] = self.d_r[Z][5];
        self.d_r[Z][5] = self.d_r[Z][4];
        self.d_r[Z][4] = input_r;
        input_r = self.d_r[Z][4] + self.d_r[Z][5] + self.d_r[Z][6];
        input_r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(effect: &mut PocketVerbs, input: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|t| {
                if t % 4 == 0 {
                    effect.begin();
                }
                let x = input(t);
                effect.sample(x, -x)
            })
            .collect()
    }

    fn with_type(choice: usize) -> PocketVerbs {
        let mut verbs = PocketVerbs::new();
        verbs.set(0, Parameter::choice_value(TYPES, choice));
        verbs
    }

    #[test]
    fn fully_dry_it_is_the_sound() {
        for choice in 0..TYPES.len() {
            let mut verbs = with_type(choice);
            verbs.set(3, 0.0);
            let input = |t: usize| libm::sinf(t as f32 * 0.03) * 0.5;
            let out = run(&mut verbs, input, 4800);
            for (t, s) in out.iter().enumerate() {
                assert_eq!(s[0], input(t), "{}", TYPES[choice]);
                assert_eq!(s[1], -input(t), "{}", TYPES[choice]);
            }
        }
    }

    #[test]
    fn a_click_comes_back_as_a_tail_in_every_type() {
        for choice in 0..TYPES.len() {
            let mut verbs = with_type(choice);
            verbs.set(3, 1.0);
            // Let the lengths settle (26 calls) before the click.
            let out = run(&mut verbs, |t| if (200..204).contains(&t) { 0.5 } else { 0.0 }, 44_100);
            let energy =
                |range: std::ops::Range<usize>| out[range].iter().map(|s| f64::from(s[0]).powi(2)).sum::<f64>();
            let late = energy(4_000..20_000);
            assert!(late > 1e-9, "{}: {late}", TYPES[choice]);
            assert!(out.iter().all(|s| s[0].is_finite() && s[1].is_finite()), "{}", TYPES[choice]);
        }
    }

    #[test]
    fn the_lengths_are_primeish_and_within_their_lines() {
        for size in [0.0, 0.3, 0.5, 0.68, 1.0] {
            let mut verbs = PocketVerbs::new();
            verbs.set(1, size);
            run(&mut verbs, |_| 0.0, 4 * 27);
            let roomsize = libm::pow(f64::from(size), 2.0) * 1.9 + 0.1;
            for n in 0..26 {
                let delay = verbs.delay[n];
                assert!(delay >= (f64::from(MAXDELAY[n]) * roomsize) as i32 || delay == MAXDELAY[n], "{size} {n}");
                assert!(delay <= MAXDELAY[n] && (delay as usize) < SIZES[n], "{size} {n}");
                if delay < MAXDELAY[n] {
                    assert!((3..=70).all(|k| delay % k != 0), "{size} {n}: {delay}");
                }
            }
        }
    }
}
