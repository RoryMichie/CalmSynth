//! The strings nobody struck: every key's strings, ringing with whatever moves the bridge under
//! them, where no damper holds them. With the pedal down that is all of them, the halo round a
//! pedalled note; with it up, the strings of the keys held and the top of the keyboard, which has
//! no dampers.
//!
//! A string's partial n pushes the bridge by S_n = (-1)^n n pi T / L newtons for each metre it
//! swings, and a bridge that moves u metres pushes the partial by the same number, so each
//! partial is a mode driven by the bridge's motion:
//!
//! ```text
//! z' = (i w - a) z + S_n / (m w) * u,     m = mass * length / 2,     u' = Y F
//! ```
//!
//! u being what the forces at the bridge move it, by the board's mean admittance and the key's
//! mobility (crate::piano::board). What the strings give back is strings * S_n * Im z, by how
//! much of it the bridge passes on. A partial exactly in tune with what drives it gives back, at
//! most, G / (a + G) of the force that drove it, G being what the bridge takes of it and a its
//! own loss: always less than it was given, so nothing can grow. And the strings here hear only
//! the forces of the notes played, never one another's or their own return, which would be a
//! second way round the bridge and is left out as Bank, Zambon, and Fontana leave it out.
//!
//! Each key has [`PARTIALS`] partials, its strings moving together. A partial falls by its own
//! loss and by what the bridge takes while its key is free, and within [`DAMPED`] seconds once
//! its damper is down. A key a voice is playing is not driven: the voice's strings are that
//! key's.

// Lists side by side are clearer by their indices.
#![allow(clippy::needless_range_loop)]

use std::f64::consts::{PI, TAU};

use super::bank::{BRIDGE_BUSES, BUSES, bus_of};
use super::board::Board;
use super::scale::Scale;
use crate::oscillator::{sin_of_phase, step_of};
use crate::pitch::exp2;

/// The keys of a piano, A0 to C8, and the first of them as MIDI numbers keys.
pub const KEYS: usize = 88;
pub const FIRST: u8 = 21;

/// How many partials each key's strings ring in.
pub const PARTIALS: usize = 16;

/// A damped string falls 60 dB in this many seconds.
pub const DAMPED: f64 = 0.15;

/// Every key's strings, as they ring.
pub struct Sympathetic {
    re: Box<[f32]>,
    im: Box<[f32]>,
    /// How each mode turns in a sample, its key free and its key damped.
    free: Box<[[f32; 2]]>,
    damped: Box<[[f32; 2]]>,
    /// What a metre of the bridge's motion adds to each mode in a sample, and the force each
    /// gives the plate for each unit of itself.
    drive: Box<[f32]>,
    back: Box<[f32]>,
    /// Each key's two places on the bridge and the share that is the second's.
    places: [(usize, usize, f32); KEYS],
    /// Whether each key is free, whether it is driven, and whether its modes are all at rest.
    is_free: [bool; KEYS],
    driven: [bool; KEYS],
    still: [bool; KEYS],
    /// How far the forces have moved the bridge at each place, in metres, what a newton moves
    /// it in a sample, and what it keeps of where it was.
    moved: [f32; BRIDGE_BUSES],
    yields: f32,
    keeps: f32,
}

impl Sympathetic {
    /// How much memory it takes beyond itself, in bytes.
    pub fn memory() -> usize {
        KEYS * PARTIALS * (4 * size_of::<f32>() + 2 * size_of::<[f32; 2]>())
    }

    /// The strings of `scale` on `board`, at `rate`, every key damped. It allocates: not for the
    /// audio thread.
    pub fn new(scale: &Scale, board: &Board, rate: f64) -> Self {
        let count = KEYS * PARTIALS;
        let list = || vec![0.0f32; count].into_boxed_slice();
        let turns = || vec![[0.0f32; 2]; count].into_boxed_slice();
        let (mut free, mut damped, mut drive, mut back) = (turns(), turns(), list(), list());
        let mut places = [(0usize, 1usize, 0.0f32); KEYS];
        for index in 0..KEYS {
            let number = FIRST + index as u8;
            let key = scale.key(number);
            places[index] = bus_of(f64::from(number));
            let mobility = board.design.mobility(f64::from(number));
            let reach = board.design.reach(f64::from(number));
            let mode_mass = key.mass * key.length / 2.0;
            for n in 0..PARTIALS {
                let at = index * PARTIALS + n;
                let hertz = key.hertz * key.ratio(n + 1);
                if hertz >= 0.45 * rate {
                    continue;
                }
                let w = TAU * hertz;
                let taken = 2.0 * key.hertz * key.impedance * board.seen(f64::from(number), hertz).re.max(0.0);
                let own = key.loss + key.top_loss * w * w;
                let fall_free = own + key.strings as f64 * taken;
                let fall_damped = fall_free + 6.907_755 / DAMPED;
                let phase = step_of(hertz / rate);
                let (cosine, sine) = (f64::from(sin_of_phase(phase.wrapping_add(1 << 62))), f64::from(sin_of_phase(phase)));
                let turn = |fall: f64| {
                    let kept = exp2(-fall / rate * std::f64::consts::LOG2_E);
                    [(kept * cosine) as f32, (kept * sine) as f32]
                };
                free[at] = turn(fall_free);
                damped[at] = turn(fall_damped);
                let sign = if n % 2 == 0 { -1.0 } else { 1.0 };
                let pushes = sign * (n + 1) as f64 * PI * key.tension / key.length;
                drive[at] = (pushes / (mode_mass * w) / rate * mobility) as f32;
                back[at] = (pushes * key.strings as f64 * reach) as f32;
            }
        }
        Self {
            re: list(),
            im: list(),
            free,
            damped,
            drive,
            back,
            places,
            is_free: [false; KEYS],
            driven: [false; KEYS],
            still: [true; KEYS],
            moved: [0.0; BRIDGE_BUSES],
            yields: (board.design.point() / rate) as f32,
            // The bridge comes back to where it rests: a high pass at 5 Hz on how far it is moved.
            keeps: libm::exp(-TAU * 5.0 / rate) as f32,
        }
    }

    /// Says whether key `index`, A0 being 0, is free of its damper, and whether the bridge
    /// drives it, which it does not while a voice is playing the key or its damper is down.
    pub fn set(&mut self, index: usize, free: bool, driven: bool) {
        self.is_free[index] = free;
        self.driven[index] = driven && free;
    }

    /// Whether everything is at rest: no string ringing and the bridge where it rests.
    pub fn still(&self) -> bool {
        self.still.iter().all(|&still| still) && self.moved.iter().all(|&moved| moved == 0.0)
    }

    /// Puts at rest every key whose strings are far below anything heard, and the bridge where
    /// it has all but come back: to be called on a grid of samples, so that what is at rest does
    /// not depend on how the spans are cut.
    pub fn settle(&mut self) {
        for index in 0..KEYS {
            if self.still[index] {
                continue;
            }
            let range = index * PARTIALS..(index + 1) * PARTIALS;
            let size: f32 =
                self.re[range.clone()].iter().zip(&self.im[range.clone()]).map(|(re, im)| re * re + im * im).sum();
            if size < 1e-30 {
                self.re[range.clone()].fill(0.0);
                self.im[range].fill(0.0);
                self.still[index] = true;
            }
        }
        for moved in &mut self.moved {
            // A femtometre: far below anything that rings a string.
            if moved.abs() < 1e-15 {
                *moved = 0.0;
            }
        }
    }

    /// Puts everything at rest.
    pub fn clear(&mut self) {
        self.re.fill(0.0);
        self.im.fill(0.0);
        self.still = [true; KEYS];
        self.moved = [0.0; BRIDGE_BUSES];
    }

    /// Rings the strings with the forces at the bridge, in newtons, and adds what they give
    /// back, `level` times over sample by sample, to `back` at each of the bridge's places.
    pub fn run(&mut self, forces: &[&[f32]; BUSES], level: &[f32], back: &mut [&mut [f32]; BRIDGE_BUSES]) {
        let span = level.len();
        let quiet = forces[..BRIDGE_BUSES].iter().all(|force| force.iter().all(|&x| x == 0.0));
        if quiet && self.still() {
            return;
        }
        for at in 0..span {
            for (bus, moved) in self.moved.iter_mut().enumerate() {
                let force = forces[bus][at];
                let force = if force.is_nan() { 0.0 } else { force.clamp(-1e6, 1e6) };
                *moved = self.keeps * *moved + self.yields * force;
            }
            let level = if level[at].is_finite() { level[at].clamp(0.0, 100.0) } else { 0.0 };
            for index in 0..KEYS {
                let (first, second, share) = self.places[index];
                let bridge = if self.driven[index] {
                    self.moved[first] + (self.moved[second] - self.moved[first]) * share
                } else {
                    0.0
                };
                if bridge == 0.0 && self.still[index] {
                    continue;
                }
                self.still[index] = false;
                let range = index * PARTIALS..(index + 1) * PARTIALS;
                let turns = if self.is_free[index] { &self.free[range.clone()] } else { &self.damped[range.clone()] };
                let (re, im) = (&mut self.re[range.clone()], &mut self.im[range.clone()]);
                let (drive, gives) = (&self.drive[range.clone()], &self.back[range]);
                let mut sum = 0.0f32;
                for n in 0..PARTIALS {
                    let (r, i) = (re[n] + drive[n] * bridge, im[n]);
                    let [c, s] = turns[n];
                    re[n] = c * r - s * i;
                    im[n] = s * r + c * i;
                    sum += gives[n] * im[n];
                }
                let given = sum * level;
                back[first][at] += given * (1.0 - share);
                back[second][at] += given * share;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piano::board::Design;

    const RATE: f64 = 48_000.0;

    /// A force at C4's place on the bridge, at C4's own frequency, for `seconds`, and what the
    /// strings give back there over the last tenth of a second, as a share of the force.
    fn back_from(free: &[u8], driven_hertz: f64, seconds: f64) -> f64 {
        let scale = Scale::new(true, &Default::default());
        let board = Board::new(Design::grand(128));
        let mut strings = Sympathetic::new(&scale, &board, RATE);
        for &key in free {
            strings.set(usize::from(key - FIRST), true, true);
        }
        let samples = (seconds * RATE) as usize;
        let (first, second, share) = bus_of(60.0);
        let mut forces = vec![vec![0.0f32; samples]; BUSES];
        for at in 0..samples {
            let force = (TAU * driven_hertz * at as f64 / RATE).sin() as f32;
            forces[first][at] = force * (1.0 - share);
            forces[second][at] = force * share;
        }
        let mut back = vec![vec![0.0f32; samples]; BRIDGE_BUSES];
        let level = vec![1.0f32; samples];
        let given: [&[f32]; BUSES] = std::array::from_fn(|bus| forces[bus].as_slice());
        {
            let mut out = back.iter_mut().map(|bus| bus.as_mut_slice()).collect::<Vec<_>>();
            let out: &mut [&mut [f32]; BRIDGE_BUSES] = (&mut out[..]).try_into().unwrap();
            strings.run(&given, &level, out);
        }
        assert!(back.iter().flatten().all(|x| x.is_finite()));
        let from = samples - 4800;
        let power: f64 = back.iter().map(|bus| bus[from..].iter().map(|&x| f64::from(x * x)).sum::<f64>()).sum();
        (power / 2400.0).sqrt()
    }

    /// A free string in tune with what moves the bridge rings with it and gives back a good
    /// part of the force, but never all of it; out of tune it gives back next to nothing; and
    /// damped, or not there, nothing to speak of.
    #[test]
    fn a_free_string_in_tune_rings_and_never_gives_back_more_than_it_was_given() {
        let scale = Scale::new(true, &Default::default());
        let c4 = scale.key(60).hertz;
        let in_tune = back_from(&[60], c4, 6.0);
        assert!(in_tune > 0.2 && in_tune < 1.0, "{in_tune} of the force");
        // C3's second partial is C4, near enough to ring: stiff strings put it a little off.
        let octave_below = back_from(&[48], c4, 6.0);
        assert!(octave_below > 0.005 && octave_below < in_tune, "{octave_below}");
        let out_of_tune = back_from(&[60], c4 * 1.03, 6.0);
        assert!(out_of_tune < 0.05 * in_tune, "{out_of_tune} beside {in_tune}");
        let nothing_free = back_from(&[], c4, 1.0);
        assert_eq!(nothing_free, 0.0);
    }

    /// Driven and then left, a free string rings on and a damped one stops; and once quiet,
    /// everything is at rest and costs nothing.
    #[test]
    fn a_damper_stops_a_string_and_quiet_is_rest() {
        let scale = Scale::new(true, &Default::default());
        let board = Board::new(Design::grand(128));
        let c4 = scale.key(60).hertz;
        let ring = |damp: bool| {
            let mut strings = Sympathetic::new(&scale, &board, RATE);
            strings.set(39, true, true);
            let (first, _, _) = bus_of(60.0);
            let level = vec![1.0f32; 48_000];
            let mut forces = vec![vec![0.0f32; 48_000]; BUSES];
            for at in 0..48_000 {
                forces[first][at] = (TAU * c4 * at as f64 / RATE).sin() as f32;
            }
            let mut back = vec![vec![0.0f32; 48_000]; BRIDGE_BUSES];
            let given: [&[f32]; BUSES] = std::array::from_fn(|bus| forces[bus].as_slice());
            let mut out = back.iter_mut().map(|bus| bus.as_mut_slice()).collect::<Vec<_>>();
            strings.run(&given, &level, (&mut out[..]).try_into().unwrap());
            if damp {
                strings.set(39, false, false);
            }
            let silence = vec![vec![0.0f32; 48_000]; BUSES];
            let given: [&[f32]; BUSES] = std::array::from_fn(|bus| silence[bus].as_slice());
            let mut after = vec![vec![0.0f32; 48_000]; BRIDGE_BUSES];
            let mut out = after.iter_mut().map(|bus| bus.as_mut_slice()).collect::<Vec<_>>();
            strings.run(&given, &level, (&mut out[..]).try_into().unwrap());
            strings.settle();
            let late: f64 = after.iter().map(|bus| bus[38_400..].iter().map(|&x| f64::from(x * x)).sum::<f64>()).sum();
            (late.sqrt(), strings.still())
        };
        let (free, free_still) = ring(false);
        let (damped, damped_still) = ring(true);
        assert!(free > 1e-3 && !free_still, "{free}");
        assert!(damped < 1e-4 * free, "{damped} beside {free}");
        // A second of a damped string is 400 dB: it is at rest, exactly.
        assert!(damped_still);
    }
}
