//! A motor: something turning, heard by what its turning does over and over (Farnell's
//! Designing Sound, 2010, has the electric motor so; Baldan and others' Sound Design Toolkit
//! likewise).
//!
//! * **Its poles.** Each turn its rotor passes so many poles, or its brushes so many segments
//!   of the commutator, or its gear so many teeth, and each is a small push on what holds it:
//!   the whine, at the poles times the turns a second, with its overtones as the pushes are
//!   short. No two poles are quite alike, so the pattern of a turn repeats, and beside the
//!   whine there is a buzz at the turns themselves.
//! * **Its weight off centre.** Nothing spins quite about its middle, and what is off centre
//!   pulls round once a turn, harder as the square of the speed: the hum or the shudder that
//!   comes up as it does.
//! * **Its rubbing.** Brushes on a commutator, a bearing's balls, the air through it: noise,
//!   louder as each pole passes and as it turns faster.
//!
//! * **Its flutter.** No motor holds its speed to the turn: its load, its supply, and its own
//!   poles pull it a little fast and slow, a few times a second, by a part in a hundred or
//!   less. It is why a real one never sits on a casing's resonance as a perfect one does.
//!
//! What is given is a push, in newtons to no particular scale, for a body: a motor is heard
//! through its casing and whatever it is bolted to, which is most of what tells a drill from a
//! fan. Its speed is the caller's to move, and that is the performance: a start is a rise that
//! slows as it nears its speed, a stop a long fall.
//!
//! # How loud it is, speed by speed
//!
//! A motor's push is all but a row of pure tones, at the turns a second and their multiples,
//! and a body answers a pure tone by where it falls among its modes: on one, many times louder
//! than between two. Its pull off centre grows as the square of its speed besides. So a motor
//! made as loud as anything else at one speed, as it first was, was whatever chance made it at
//! every other: an oak board's went from 45 dB under full scale to full scale between 20 and
//! 400 turns a second, and over it wherever a tone met a mode (Rory, 8 December 2026: the
//! motor will randomly get much louder than everything else). [`Loudness`] says instead how
//! loud a motor is through a body at every speed, broadly: what the body gives were each of its
//! modes as wide as a twelfth of an octave, which keeps how much is there and lets go of where
//! exactly. It is worked out, not played: a mode that dies as e^(-d t) and rings at `r` for
//! each newton second gives r^2 / (4 d) for each newton squared a hertz put in at its pitch,
//! and a motor's turn is a sum of humps whose tones are known,
//!
//! ```text
//! c(n) = S(n) / P * B(n / P),   S(n) = sum of strength(p) e^(-2 pi i n p / P)
//! |B(v)| = w / 2 * |sinc(v w) / (1 - (v w)^2) - sinc(v)|
//! ```
//!
//! P its poles and w their width. A motor is then made even by that at whatever speed it goes,
//! and louder as it goes faster only as far as it is told to be.

use super::Chance;

/// How a motor turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    /// Turns a second.
    pub turns: f64,
    /// Pushes a turn.
    pub poles: u32,
    /// How long each push is, as a share of the time between them, 0.05 to 1.
    pub width: f64,
    /// How unlike its poles are, 0 to 1.
    pub uneven: f64,
    /// How far off centre it is, 0 to 1, and the turns a second at which that pulls as hard as
    /// its poles push.
    pub off_centre: f64,
    pub shudders_at: f64,
    /// How much it rubs, 0 to 1.
    pub rub: f64,
    /// How far its speed wanders, 0 to 1: at 1, by a part in a hundred or so, a few times a
    /// second.
    pub flutter: f64,
}

impl Default for Turning {
    fn default() -> Self {
        Self { turns: 0.0, poles: 12, width: 0.35, uneven: 0.2, off_centre: 0.2, shudders_at: 50.0, rub: 0.2, flutter: 0.0 }
    }
}

/// A motor.
#[derive(Clone, Copy, Debug)]
pub struct Motor {
    rate: f64,
    pub(super) chance: Chance,
    turning: Turning,
    /// How far round it is, from 0 to 1.
    phase: f64,
    /// The rubbing's noise through a one-pole, so that it is not all hiss.
    rubbed: f64,
    /// Its flutter: a slow noise through two one-poles, and their coefficient.
    wander: [f64; 2],
    wander_pole: f64,
}

/// How many times a second a motor's speed wanders, about; and how far at the most, as a share
/// of its speed, for a wander of unit size.
const FLUTTERS_AT: f64 = 5.0;
const FLUTTER: f64 = 0.012;

/// A draw of pole `k`'s own, from -1 up to 1, the same every time.
fn own(k: u32) -> f64 {
    let mut z = (u64::from(k) + 77).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

impl Motor {
    pub fn new(rate: f64, seed: u64) -> Self {
        Self {
            rate,
            chance: Chance::new(seed),
            turning: Turning::default(),
            phase: 0.0,
            rubbed: 0.0,
            wander: [0.0; 2],
            wander_pole: (-std::f64::consts::TAU * FLUTTERS_AT / rate).exp(),
        }
    }

    /// How it turns, from now.
    pub fn set(&mut self, turning: &Turning) {
        let finite = |x: f64, low: f64, high: f64, otherwise: f64| {
            if x.is_finite() { x.clamp(low, high) } else { otherwise }
        };
        let poles = turning.poles.clamp(1, 1000);
        self.turning = Turning {
            // No faster than its pushes can be given: four samples to each.
            turns: finite(turning.turns, 0.0, self.rate / (4.0 * f64::from(poles)), 0.0),
            poles,
            width: finite(turning.width, 0.05, 1.0, 0.35),
            uneven: finite(turning.uneven, 0.0, 1.0, 0.0),
            off_centre: finite(turning.off_centre, 0.0, 1.0, 0.0),
            shudders_at: finite(turning.shudders_at, 0.1, 10_000.0, 50.0),
            rub: finite(turning.rub, 0.0, 1.0, 0.0),
            flutter: finite(turning.flutter, 0.0, 1.0, 0.0),
        };
    }

    /// The push this sample.
    #[inline]
    pub fn next(&mut self) -> f32 {
        let t = self.turning;
        let noise = self.chance.either();
        // Its flutter goes on whether it turns or not, so that a draw is a draw at every speed.
        let slow = self.chance.either();
        let pole = self.wander_pole;
        self.wander[0] = pole * self.wander[0] + (1.0 - pole) * slow;
        self.wander[1] = pole * self.wander[1] + (1.0 - pole) * self.wander[0];
        if t.turns <= 0.0 {
            return 0.0;
        }
        // A slow noise of about unit size, as the wind's gusts are.
        let wander = (self.wander[1] * ((1.0 + pole) / (1.0 - pole)).sqrt() * 1.2).clamp(-1.5, 1.5);
        self.phase += t.turns * (1.0 + FLUTTER * t.flutter * wander) / self.rate;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let through = self.phase * f64::from(t.poles);
        let pole = through as u32 % t.poles;
        let within = through - through.floor();
        // A raised cosine in the middle of its pole's time, with its mean over the turn taken
        // away so that it pushes as much as it pulls.
        let off = (within - 0.5).abs() / t.width;
        let hump = if off < 0.5 { 0.5 + 0.5 * (std::f64::consts::TAU * off).cos() } else { 0.0 };
        let strength = 1.0 + t.uneven * own(pole);
        let push = strength * (hump - 0.5 * t.width);
        let pull = t.off_centre * (t.turns / t.shudders_at).powi(2) * (std::f64::consts::TAU * self.phase).sin();
        // The rubbing: brighter as it turns faster, by a one-pole at 40 times the turns.
        let pole_at = (-std::f64::consts::TAU * (40.0 * t.turns).min(0.4 * self.rate) / self.rate).exp();
        self.rubbed = pole_at * self.rubbed + (1.0 - pole_at) * noise;
        let rub = t.rub * self.rubbed * (0.4 + hump) * 2.0;
        (push + pull + rub) as f32
    }
}

/// The slowest a motor's loudness is said at, in turns a second, how many steps there are to
/// each doubling of that, and how many in all: to 1024 turns a second.
const SLOWEST: f64 = 2.0;
const TO_A_DOUBLING: usize = 12;
const STEPS: usize = 9 * TO_A_DOUBLING + 1;

/// How many of a turn's tones are counted.
const TONES: usize = 8192;

/// How wide a mode is taken to be, as a share of its pitch either side taken together: a
/// twelfth of an octave.
const BROADLY: f64 = 0.1156;

/// How loud a motor is through a body at every speed, broadly (see the top of this file): the
/// root of the mean square of what the body gives, of full scale. Found once, off the audio
/// thread, from how the motor turns and what the body's modes are.
#[derive(Clone, Debug, PartialEq)]
pub struct Loudness {
    /// The natural logarithm of it at [`SLOWEST`] times 2^(k / [`TO_A_DOUBLING`]).
    ln: [f32; STEPS],
}

impl Loudness {
    /// Of a motor turning as `turning` says, whatever its speed, at `rate`, through a body
    /// whose modes are `modes`: each its pitch, in hertz, and what it gives, squared, for each
    /// newton squared a hertz put in there ([`Body::answers`](super::body::Body::answers)).
    pub fn of(rate: f64, turning: &Turning, modes: &[(f64, f64)]) -> Self {
        let mut made = Motor::new(rate, 0);
        made.set(&Turning { turns: 1.0, ..*turning });
        let t = made.turning;
        let poles = t.poles as usize;
        let strengths: Vec<f64> = (0..t.poles).map(|pole| 1.0 + t.uneven * own(pole)).collect();
        // What the poles' unlikeness does to tone n, by n's remainder over the poles: all of
        // them in step where it is none, and otherwise only what is unlike in them. Past a
        // hundred poles or so, what chance would make of it, which is the same to hear.
        let sum: f64 = strengths.iter().sum();
        let mean = sum / poles as f64;
        let unlike: f64 = strengths.iter().map(|s| (s - mean).powi(2)).sum();
        let in_step: Vec<f64> = (0..poles)
            .map(|m| {
                if m == 0 {
                    sum * sum
                } else if poles > 128 {
                    unlike
                } else {
                    let (mut re, mut im) = (0.0, 0.0);
                    for (pole, strength) in strengths.iter().enumerate() {
                        let turn = std::f64::consts::TAU * (m * pole % poles) as f64 / poles as f64;
                        re += strength * turn.cos();
                        im += strength * turn.sin();
                    }
                    re * re + im * im
                }
            })
            .collect();
        let sinc = |x: f64| {
            let y = std::f64::consts::PI * x;
            if y.abs() < 1e-9 { 1.0 } else { y.sin() / y }
        };
        // The power of each tone of a turn, and of all up to each: tone n is taken as spread
        // over n - 1/2 to n + 1/2, so that what is within a band moves smoothly with the band.
        let mut upto = vec![0.0f64; TONES + 1];
        for n in 1..=TONES {
            let v = n as f64 / poles as f64;
            let narrow = v * t.width;
            let hump = if (narrow - 1.0).abs() < 1e-6 { 0.5 } else { sinc(narrow) / (1.0 - narrow * narrow) };
            let shaped = 0.5 * t.width * (hump - sinc(v));
            let power = 2.0 * in_step[n % poles] / (poles * poles) as f64 * shaped * shaped;
            upto[n] = upto[n - 1] + power;
        }
        let within = |x: f64| -> f64 {
            let x = x.clamp(0.5, TONES as f64 + 0.5);
            let n = ((x + 0.5).floor() as usize).clamp(1, TONES);
            upto[n - 1] + (upto[n] - upto[n - 1]) * (x - (n as f64 - 0.5)).clamp(0.0, 1.0)
        };
        // The rubbing's push, squared, on average: twice its rub times 0.4 and the hump.
        let rubbed = 4.0 * t.rub * t.rub * (0.16 + 0.775 * t.width) / 3.0;
        let mut ln = [0.0f32; STEPS];
        for (step, ln) in ln.iter_mut().enumerate() {
            let turns = SLOWEST * 2f64.powf(step as f64 / TO_A_DOUBLING as f64);
            let pull = t.off_centre * (turns / t.shudders_at).powi(2);
            let rub_corner = (40.0 * turns).min(0.4 * rate);
            let mut power = 0.0;
            for &(hertz, answers) in modes {
                // In tones of this speed: where the mode is, and how wide, never narrower than
                // from one tone to the next.
                let at = hertz / turns;
                let wide = (at * BROADLY).max(1.0);
                let (low, high) = (at - 0.5 * wide, at + 0.5 * wide);
                let pulled = 0.5 * pull * pull * (high.min(1.5) - low.max(0.5)).max(0.0);
                let tones = (within(high) - within(low) + pulled) / (2.0 * wide * turns);
                let noise = rubbed / rate / (1.0 + (hertz / rub_corner).powi(2));
                power += answers * (tones + noise);
            }
            *ln = (0.5 * power.max(1e-60).ln()) as f32;
        }
        Self { ln }
    }

    /// How loud it is at `turns` a second.
    pub fn at(&self, turns: f64) -> f64 {
        self.ln_at(turns).exp()
    }

    fn ln_at(&self, turns: f64) -> f64 {
        let step = ((turns.max(SLOWEST) / SLOWEST).log2() * TO_A_DOUBLING as f64).clamp(0.0, (STEPS - 1) as f64);
        let below = (step.floor() as usize).min(STEPS - 2);
        let share = step - below as f64;
        f64::from(self.ln[below]) * (1.0 - share) + f64::from(self.ln[below + 1]) * share
    }

    /// What makes it as loud as `even` at `turns` a second, where it is as loud as `even` at
    /// `reference`, and as much louder as it goes faster as `growth` says: 0 not at all, the
    /// same at every speed, to 1 as it is.
    pub fn evens(&self, even: f64, turns: f64, reference: f64, growth: f64) -> f32 {
        let growth = if growth.is_finite() { growth.clamp(0.0, 1.0) } else { 0.0 };
        (even * (-((1.0 - growth) * self.ln_at(turns) + growth * self.ln_at(reference))).exp()) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn turned(turning: &Turning, samples: usize) -> Vec<f32> {
        let mut motor = Motor::new(RATE, 2);
        motor.set(turning);
        (0..samples).map(|_| motor.next()).collect()
    }

    /// The level of `hertz` in `piece`, by one bin under a Hann window.
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / RATE;
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }

    #[test]
    fn it_whines_at_its_poles_times_its_turns_and_pushes_as_much_as_it_pulls() {
        let plain = Turning { turns: 50.0, poles: 12, uneven: 0.0, off_centre: 0.0, rub: 0.0, ..Turning::default() };
        let out = turned(&plain, 48_000);
        assert!(level(&out, 600.0) > 0.2 && level(&out, 600.0) > 50.0 * level(&out, 50.0));
        assert!(level(&out, 1200.0) > 0.02, "short pushes have overtones");
        let mean = out.iter().map(|x| f64::from(*x)).sum::<f64>() / out.len() as f64;
        assert!(mean.abs() < 1e-3, "{mean}");
    }

    #[test]
    fn unlike_poles_buzz_at_the_turns_and_a_weight_off_centre_comes_up_with_the_speed() {
        let buzz = Turning { turns: 50.0, uneven: 1.0, off_centre: 0.0, rub: 0.0, ..Turning::default() };
        let out = turned(&buzz, 48_000);
        assert!((1..12).any(|h| level(&out, 50.0 * f64::from(h)) > 0.02), "nothing between the whine's overtones");
        let at = |turns: f64| {
            let lop = Turning { turns, uneven: 0.0, off_centre: 1.0, rub: 0.0, ..Turning::default() };
            level(&turned(&lop, 96_000), turns)
        };
        assert!((at(50.0) - 1.0).abs() < 0.05 && (at(100.0) / at(50.0) - 4.0).abs() < 0.2);
    }

    #[test]
    fn its_loudness_through_a_body_is_said_as_playing_it_finds_it() {
        use crate::foley::body::{Body, Build, Tuning};
        use crate::material::Material;
        use crate::shape::Shape;
        // What is said is said broadly, so it is held to what playing finds over many speeds
        // taken together, as power: speed by speed, a tone is on a mode or off it.
        let build = Build { shape: Shape::Box, material: Material::Plastic, size: 0.22, thickness: 0.003, modes: 24 };
        let body = Body::new(RATE, &build, &Tuning { held: 60.0, ..Tuning::default() });
        for turning in [
            Turning { uneven: 0.3, off_centre: 0.0, rub: 0.0, ..Turning::default() },
            Turning { uneven: 0.0, off_centre: 0.0, rub: 1.0, ..Turning::default() },
            Turning { uneven: 0.0, off_centre: 1.0, rub: 0.0, poles: 3, ..Turning::default() },
            Turning::default(),
        ] {
            let said = Loudness::of(RATE, &turning, &body.answers());
            for (low, high) in [(20.0, 40.0), (60.0, 120.0), (200.0, 400.0)] {
                let (mut said_power, mut played_power) = (0.0, 0.0);
                for k in 0..40 {
                    let turns = low * (high / low as f64).powf(f64::from(k) / 40.0);
                    said_power += said.at(turns).powi(2);
                    played_power += body.would_give(&turned(&Turning { turns, ..turning }, 48_000)).powi(2);
                }
                let db = 10.0 * (said_power / played_power).log10();
                assert!(db.abs() < 5.0, "{turning:?} from {low} to {high}: {db} dB");
            }
        }
    }

    #[test]
    fn made_even_it_is_as_loud_at_every_speed_or_louder_as_it_is_told() {
        let said = Loudness { ln: std::array::from_fn(|k| (0.01 * (k as f32 + 1.0)).ln()) };
        for turns in [3.0, 40.0, 700.0] {
            let even = f64::from(said.evens(0.063, turns, 100.0, 0.0)) * said.at(turns);
            assert!((even - 0.063).abs() < 1e-6, "{even}");
            // As it is: as loud as even at the reference, and as much louder or quieter than
            // that as it is.
            let real = f64::from(said.evens(0.063, turns, 100.0, 1.0)) * said.at(100.0);
            assert!((real - 0.063).abs() < 1e-6, "{real}");
        }
    }

    #[test]
    fn stopped_it_is_silent_and_it_is_the_same_every_time() {
        assert!(turned(&Turning::default(), 4800).iter().all(|x| *x == 0.0));
        let turning = Turning { turns: 31.0, rub: 1.0, ..Turning::default() };
        assert_eq!(turned(&turning, 4800), turned(&turning, 4800));
    }
}
