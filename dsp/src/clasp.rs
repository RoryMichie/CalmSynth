//! The filter clasp's arithmetic: where its two cutoffs are, its low pass and high pass joined,
//! and its downsampler, a sample and hold whose steps fall between samples.
//!
//! # The cutoffs
//!
//! Each filter has an end of its own, where its cutoff is with the clasp open, and the two share a
//! midpoint, where both are with it closed. Between, each moves in equal ratios, as a cutoff is
//! heard:
//!
//! ```text
//! cutoff = end * (midpoint / end) ^ morph        morph from 0, open, to 1, clasped
//! ```
//!
//! # The pair
//!
//! The low pass and the high pass are of one slope and one Q, of the state-variable filter
//! ([`crate::svf`]): a one-pole each at 6 dB, a section each at 12, two sections in a row each at
//! 24. Side by side they hear the same sound and are added; in a row the high pass hears the low
//! pass. With D = s^2 + k s + 1, k = 1 / Q, and s counted in cutoffs, clasped, both at one cutoff,
//! they come to
//!
//! ```text
//! side by side    6 dB   1 / (1 + s) + s / (1 + s) = 1          the sound
//!                12 dB   (1 + s^2) / D                           a notch, nothing at the midpoint
//!                24 dB   (1 + s^4) / D^2                         2 Q^2 at the midpoint: level
//!                                                                everywhere at a Q of 0.7071,
//!                                                                Linkwitz and Riley's crossover
//! in a row        6 dB   s / (1 + s)^2                           a band pass, a half at the midpoint
//!                12 dB   s^2 / D^2                               Q^2 at the midpoint
//!                24 dB   s^4 / D^4                               Q^4 at the midpoint
//! ```
//!
//! So what the clasp closes to is its slope's and its wiring's: side by side, a band taken out
//! between the two ends closes to the sound itself at 6 and 24 dB and to a notch at 12; in a row,
//! next to nothing between ends that do not overlap opens to a band pass that rings at the
//! midpoint. Ends the other way round, the low pass's above the high pass's, overlap: side by
//! side the band between them is twice as loud as the rest, and in a row it is a band pass that
//! narrows.
//!
//! # The hold
//!
//! A sample and hold taking `rate` samples a second: what it gives is the sound as it was at the
//! last of its ticks. Everything in the sound above half the rate folds down about the multiples
//! of the rate, and the steps add images of what is below above it, falling away as 1 / f. A
//! partial at f folds to |f - m rate|, so with the rate a whole multiple of a sound's pitch every
//! partial of the sound lands on a harmonic of the pitch again, and at any other rate between
//! them.
//!
//! That holds only if the ticks are where the rate puts them, which is between samples: a hold
//! that takes the sample after its tick has ticks a sample's fraction late, each by a different
//! fraction, and steps that fold about the host's rate besides. So here a tick at d of a sample
//! before sample n takes the sound as it was then, read between its samples by Catmull-Rom's
//! cubic, and the step is put there by polyBLEP's residual, of a step h:
//!
//! ```text
//! the sample before the step, 1 - d from it:   + h d^2 / 2
//! the sample after, d from it:                 - h (1 - d)^2 / 2
//! ```
//!
//! The cubic wants a sample after the tick and the residual changes the sample before it, so the
//! hold is two samples late, [`Hold::LATE`]. What is left off the harmonics at a whole multiple
//! is the cubic's error on what the sound has above a quarter of the host's rate, which no four
//! samples read well, and the steps' fold just under half the host's rate, polyBLEP's weakness.
//! Of the A at 440 Hz, a saw held at 8 times its pitch, what is off its harmonics is 37 dB under
//! the whole with the saw's harmonics to 5 kHz and 28 dB with them to 20 kHz, where a hold on
//! whole samples leaves it 19 and 13 dB under. Run at a higher rate, by an oversampler, the
//! cubic's error goes: the saw to 20 kHz through the clasp as it is made, held at 8, is 28 dB
//! under at the host's rate, 35 at twice it, 55 at four times, and 61 at eight
//! (testing/tests/specials.rs).
//!
//! The clock is counted in turns, one a tick, from the hold's first sample, which is its first
//! tick. Its offset, in turns, puts every tick so much of a hold later; an offset moved is the
//! clock moved, so that one that rises a turn a second takes a sample a second fewer.

use crate::svf::{LEAST_Q, MOST_Q, Svf};

/// A frequency in hertz held to what the cutoffs' law can take: from 1 Hz, not a number as 1.
fn hertz(value: f32) -> f32 {
    if value >= 1.0 { value.min(1.0e6) } else { 1.0 }
}

/// Where a filter's cutoff is, in hertz: `morph` of the way, in equal ratios, from its own `end`
/// to the `midpoint`. The frequencies are held from 1 Hz and the morph from 0 to 1, not a number
/// as the least.
pub fn cutoff(end: f32, midpoint: f32, morph: f32) -> f32 {
    between(hertz(end), hertz(midpoint), morph)
}

/// `morph` of the way from `from` to `to` in equal ratios, both above nothing: the cutoffs' law,
/// which the downsampler's multiples take too. The morph is held from 0 to 1, not a number as 0.
pub fn between(from: f32, to: f32, morph: f32) -> f32 {
    let morph = if morph >= 0.0 { morph.min(1.0) } else { 0.0 };
    from * (to / from).powf(morph)
}

/// The damping of a Q, held from [`LEAST_Q`] to [`MOST_Q`], not a number as the least.
pub fn damping(q: f32) -> f32 {
    1.0 / if q >= LEAST_Q { q.min(MOST_Q) } else { LEAST_Q }
}

/// How steep the two filters are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slope {
    /// One-poles, with no Q.
    Six,
    /// A state-variable section each.
    #[default]
    Twelve,
    /// Two sections in a row each.
    TwentyFour,
}

/// How the two filters are joined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wiring {
    /// Both hear the sound, and are added.
    #[default]
    SideBySide,
    /// The high pass hears the low pass.
    InARow,
}

/// A one-pole low pass in the state-variable filter's trapezoidal form, its cutoff warped as
/// g = tan(pi f / rate): the high pass is the sound less it.
#[inline(always)]
fn one_pole(state: &mut f32, x: f32, g: f32) -> f32 {
    let v = (x - *state) * g / (1.0 + g);
    let low = v + *state;
    *state = low + v;
    low
}

/// One channel's low pass and high pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pair {
    low: [Svf; 2],
    high: [Svf; 2],
    low_pole: f32,
    high_pole: f32,
}

impl Pair {
    pub const fn new() -> Self {
        Self { low: [Svf::new(); 2], high: [Svf::new(); 2], low_pole: 0.0, high_pole: 0.0 }
    }

    #[inline(always)]
    fn low_pass(&mut self, x: f32, g: f32, k: f32, slope: Slope) -> f32 {
        match slope {
            Slope::Six => one_pole(&mut self.low_pole, x, g),
            Slope::Twelve => self.low[0].tick(x, g, k).1,
            Slope::TwentyFour => {
                let first = self.low[0].tick(x, g, k).1;
                self.low[1].tick(first, g, k).1
            }
        }
    }

    #[inline(always)]
    fn high_pass(&mut self, x: f32, g: f32, k: f32, slope: Slope) -> f32 {
        let section = |filter: &mut Svf, x: f32| {
            let (v1, v2) = filter.tick(x, g, k);
            x - k * v1 - v2
        };
        match slope {
            Slope::Six => x - one_pole(&mut self.high_pole, x, g),
            Slope::Twelve => section(&mut self.high[0], x),
            Slope::TwentyFour => {
                let first = section(&mut self.high[0], x);
                section(&mut self.high[1], first)
            }
        }
    }

    /// Advances by one sample of `x`: the low pass at `low` and the high pass at `high`, each
    /// cutoff warped as g = tan(pi f / rate), both of the damping `k` and the `slope`, joined
    /// as `wiring` says.
    #[inline(always)]
    pub fn tick(&mut self, x: f32, low: f32, high: f32, k: f32, slope: Slope, wiring: Wiring) -> f32 {
        match wiring {
            Wiring::SideBySide => self.low_pass(x, low, k, slope) + self.high_pass(x, high, k, slope),
            Wiring::InARow => {
                let passed = self.low_pass(x, low, k, slope);
                self.high_pass(passed, high, k, slope)
            }
        }
    }
}

/// Catmull-Rom's cubic through `b` and `c`, `t` of the way from one to the other.
#[inline(always)]
fn catmull_rom([a, b, c, d]: [f32; 4], t: f32) -> f32 {
    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
}

/// The sample and hold, of two channels on one clock.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hold {
    /// How many samples it has heard, as far as 2.
    age: u8,
    /// The clock less the offset, in turns from 0 to 1: a tick where it passes 1.
    turn: f64,
    /// The offset the turn was last taken with.
    offset: f64,
    /// What is held, each channel.
    held: [f32; 2],
    /// The three samples before, each channel, the newest first.
    before: [[f32; 3]; 2],
    /// The sample to be given next, as far as it is known, each channel.
    next: [f32; 2],
}

impl Hold {
    /// How many samples late it is.
    pub const LATE: usize = 2;

    pub const fn new() -> Self {
        Self { age: 0, turn: 0.0, offset: 0.0, held: [0.0; 2], before: [[0.0; 3]; 2], next: [0.0; 2] }
    }

    /// Advances by one sample of `x`, taking `step` samples of the sound for each of the
    /// host's, its rate over the host's, and ticking `offset` turns late. A step of 1 or more
    /// gives the sound itself, late; one at or below nothing, or not a number, takes nothing new.
    #[inline(always)]
    pub fn tick(&mut self, x: [f32; 2], step: f64, offset: f64) -> [f32; 2] {
        let offset = if offset.is_finite() { offset } else { 0.0 };
        if step >= 1.0 {
            // A sample taken for every sample is the sound itself, as late as the hold is; the
            // clock begins again from here.
            let mut out = [0.0; 2];
            for channel in 0..2 {
                let [b, a, _] = self.before[channel];
                out[channel] = a;
                self.next[channel] = b;
                self.held[channel] = b;
                self.before[channel] = [x[channel], b, a];
            }
            (self.turn, self.offset, self.age) = (0.0, offset, (self.age + 1).min(2));
            return out;
        }
        // Whether the clock ticked between the sample two before this and the one before, and how
        // much of a sample before that one.
        let mut ticked = None;
        if self.age == 1 {
            // The first sample is the first tick, unless the offset puts it later.
            self.turn = (-offset).rem_euclid(1.0);
            if self.turn == 0.0 {
                ticked = Some(0.0);
            }
        } else if self.age > 1 {
            let moved = if step > 0.0 { step } else { 0.0 } - (offset - self.offset);
            let turn = self.turn + moved;
            if moved > 0.0 && turn >= 1.0 {
                ticked = Some((((turn - 1.0) / moved) as f32).clamp(0.0, 0.999_999));
            }
            self.turn = turn.rem_euclid(1.0);
        }
        self.offset = offset;
        self.age = (self.age + 1).min(2);
        let mut out = [0.0; 2];
        for channel in 0..2 {
            let [b, a, earliest] = self.before[channel];
            let mut next = self.held[channel];
            if let Some(d) = ticked {
                // The sound d before the sample before this one, and the step to it there.
                let taken = catmull_rom([earliest, a, b, x[channel]], 1.0 - d);
                let step = taken - self.held[channel];
                self.next[channel] += step * d * d / 2.0;
                next = taken - step * (1.0 - d) * (1.0 - d) / 2.0;
                self.held[channel] = taken;
            }
            out[channel] = std::mem::replace(&mut self.next[channel], next);
            self.before[channel] = [x[channel], b, a];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;
    use crate::svf::fast_tan;

    const RATE: f64 = 48_000.0;

    fn warped(hertz: f64) -> f32 {
        fast_tan((PI * hertz / RATE) as f32)
    }

    /// The level of a sine at `frequency` through a pair, once it has settled, and the most the
    /// pair's output differs from the sine itself.
    fn through(frequency: f64, low: f64, high: f64, q: f32, slope: Slope, wiring: Wiring) -> (f64, f64) {
        let mut pair = Pair::new();
        let (low, high, k) = (warped(low), warped(high), damping(q));
        let samples = 48_000;
        let (mut power, mut apart) = (0.0, 0.0f64);
        for n in 0..samples {
            let x = (2.0 * PI * frequency * n as f64 / RATE).sin() as f32;
            let y = pair.tick(x, low, high, k, slope, wiring);
            if n >= samples / 2 {
                power += f64::from(y).powi(2);
                apart = apart.max(f64::from((y - x).abs()));
            }
        }
        ((2.0 * power / (samples / 2) as f64).sqrt(), apart)
    }

    fn db(level: f64) -> f64 {
        20.0 * level.max(1e-9).log10()
    }

    #[test]
    fn a_cutoff_goes_from_its_end_to_the_midpoint_in_equal_ratios() {
        assert_eq!(cutoff(100.0, 700.0, 0.0), 100.0);
        assert!((cutoff(100.0, 700.0, 1.0) - 700.0).abs() < 1e-3);
        assert!((cutoff(3000.0, 700.0, 1.0) - 700.0).abs() < 1e-3);
        // Halfway is the mean of the two as ratios.
        assert!((cutoff(100.0, 400.0, 0.5) - 200.0).abs() < 1e-3);
        assert!((cutoff(3200.0, 800.0, 0.5) - 1600.0).abs() < 1e-2);
        // The morph is held from 0 to 1, and what is no frequency is 1 Hz.
        assert_eq!(cutoff(100.0, 700.0, -3.0), 100.0);
        assert!((cutoff(100.0, 700.0, 9.0) - 700.0).abs() < 1e-3);
        assert_eq!(cutoff(100.0, 700.0, f32::NAN), 100.0);
        assert_eq!(cutoff(f32::NAN, -5.0, 0.5), 1.0);
    }

    #[test]
    fn open_and_side_by_side_the_band_between_the_ends_is_taken_out() {
        for slope in [Slope::Six, Slope::Twelve, Slope::TwentyFour] {
            let level = |f: f64| db(through(f, 100.0, 3000.0, 0.7071, slope, Wiring::SideBySide).0);
            // Well outside the ends the sound is as it was, and midway between them, in ratios, it
            // is 24 dB down at 6 and at 12 dB an octave, and 53 at 24.
            assert!(
                level(10.0).abs() < 0.5 && level(18_000.0).abs() < 0.5,
                "{slope:?}: {} {}",
                level(10.0),
                level(18_000.0)
            );
            assert!(level(548.0) < -20.0, "{slope:?}: {}", level(548.0));
        }
    }

    #[test]
    fn clasped_side_by_side_it_is_the_sound_at_6_and_24_db_and_a_notch_at_12() {
        // One-poles at one cutoff add up to the sound itself.
        for f in [50.0, 700.0, 9000.0] {
            let (_, apart) = through(f, 700.0, 700.0, 0.7071, Slope::Six, Wiring::SideBySide);
            assert!(apart < 1e-5, "{f}: {apart}");
        }
        // A section each: (1 + s^2) / D, nothing at the midpoint and the notch's level about it.
        let k = f64::from(damping(0.7071));
        assert!(db(through(700.0, 700.0, 700.0, 0.7071, Slope::Twelve, Wiring::SideBySide).0) < -60.0);
        for f in [100.0, 350.0, 1400.0, 5000.0] {
            let w = (PI * f / RATE).tan() / (PI * 700.0 / RATE).tan();
            let want = (1.0 - w * w).abs() / (1.0 - w * w).hypot(k * w);
            let got = through(f, 700.0, 700.0, 0.7071, Slope::Twelve, Wiring::SideBySide).0;
            assert!((db(got) - db(want)).abs() < 0.05, "{f}: {} for {}", db(got), db(want));
        }
        // Two each at a Q of 0.7071: level at every frequency, the phase alone turned.
        for f in [50.0, 350.0, 700.0, 1400.0, 9000.0] {
            let got =
                through(f, 700.0, 700.0, std::f32::consts::FRAC_1_SQRT_2, Slope::TwentyFour, Wiring::SideBySide).0;
            assert!(db(got).abs() < 0.01, "{f}: {}", db(got));
        }
        // And 2 Q^2 at the midpoint at any other.
        let got = through(700.0, 700.0, 700.0, 2.0, Slope::TwentyFour, Wiring::SideBySide).0;
        assert!((db(got) - db(8.0)).abs() < 0.05, "{}", db(got));
    }

    #[test]
    fn clasped_in_a_row_it_rings_at_the_midpoint_by_its_q() {
        let at = |q: f32, slope| through(700.0, 700.0, 700.0, q, slope, Wiring::InARow).0;
        assert!((db(at(1.0, Slope::Six)) - db(0.5)).abs() < 0.05);
        assert!((db(at(3.0, Slope::Twelve)) - db(9.0)).abs() < 0.05);
        assert!((db(at(2.0, Slope::TwentyFour)) - db(16.0)).abs() < 0.05);
        // Far from it, next to nothing.
        assert!(db(through(50.0, 700.0, 700.0, 3.0, Slope::Twelve, Wiring::InARow).0) < -40.0);
        assert!(db(through(12_000.0, 700.0, 700.0, 3.0, Slope::Twelve, Wiring::InARow).0) < -40.0);
    }

    /// A saw of every harmonic of `pitch` below `top`, a second and a tenth of it.
    fn saw(pitch: f64, top: f64) -> Vec<f32> {
        (0..52_800)
            .map(|n| {
                let harmonics = (1..).take_while(|&h| f64::from(h) * pitch < top);
                harmonics.map(|h| (2.0 * PI * f64::from(h) * pitch * n as f64 / RATE).sin() / f64::from(h)).sum::<f64>()
                    as f32
                    * 0.5
            })
            .collect()
    }

    /// The saw held at `multiple` times its pitch: how much of the power of the last second is
    /// off the pitch's harmonics, in dB against the whole. The pitch is a whole number of hertz,
    /// so a second is whole cycles of every harmonic.
    fn off_harmonics(pitch: f64, top: f64, multiple: f64, whole_samples: bool) -> f64 {
        let sound = saw(pitch, top);
        let mut hold = Hold::new();
        let step = multiple * pitch / RATE;
        let (mut turn, mut held) = (1.0f64, 0.0f32);
        let made: Vec<f64> = sound
            .iter()
            .map(|&x| {
                if whole_samples {
                    // The plain hold: the sample after each tick.
                    turn += step;
                    if turn >= 1.0 {
                        turn -= 1.0;
                        held = x;
                    }
                    f64::from(held)
                } else {
                    f64::from(hold.tick([x, x], step, 0.0)[0])
                }
            })
            .collect();
        let last = &made[4800..];
        let mean = last.iter().sum::<f64>() / last.len() as f64;
        let whole = last.iter().map(|y| (y - mean).powi(2)).sum::<f64>() / last.len() as f64;
        let mut on = 0.0;
        for h in (1..).take_while(|&h| f64::from(h) * pitch < RATE / 2.0) {
            let w = 2.0 * PI * f64::from(h) * pitch / RATE;
            let (mut c, mut s) = (0.0, 0.0);
            for (n, y) in last.iter().enumerate() {
                c += y * (w * n as f64).cos();
                s += y * (w * n as f64).sin();
            }
            on += 2.0 * (c * c + s * s) / (last.len() as f64).powi(2);
        }
        10.0 * ((whole - on).max(1e-12) / whole).log10()
    }

    #[test]
    fn at_a_whole_multiple_of_a_pitch_what_folds_lands_on_its_harmonics() {
        // Harmonics to 5 kHz, which the cubic reads well: what is off the harmonics is the steps'
        // fold under half the rate, 36 to 44 dB down, where the hold on whole samples leaves 17
        // to 25.
        for (pitch, multiple) in [(440.0, 8.0), (110.0, 32.0), (880.0, 8.0)] {
            let here = off_harmonics(pitch, 5000.0, multiple, false);
            let plain = off_harmonics(pitch, 5000.0, multiple, true);
            assert!(here < -34.0, "{pitch} Hz at {multiple}: {here} dB");
            assert!(plain > here + 10.0, "{pitch} Hz at {multiple}: {plain} dB plain, {here} here");
        }
        // Every harmonic to 20 kHz: the cubic's error on the top octave besides.
        let here = off_harmonics(440.0, 20_000.0, 8.0, false);
        assert!(here < -26.0, "{here} dB");
        // Between whole multiples what folds lands between the harmonics.
        let between = off_harmonics(440.0, 5000.0, 8.5, false);
        assert!(between > -15.0, "{between} dB");
    }

    #[test]
    fn the_hold_is_two_samples_late_and_its_first_sample_is_its_first_tick() {
        // A steady sound from the first sample, held eight samples at a time: the step at the
        // first sample, half of it there as a step between samples is, two samples late.
        let mut hold = Hold::new();
        let out: Vec<f32> = (0..12).map(|_| hold.tick([1.0, -0.5], 0.125, 0.0)[0]).collect();
        assert_eq!(&out[..5], [0.0, 0.0, 0.5, 1.0, 1.0]);
        assert!(out[5..].iter().all(|&y| y == 1.0), "{out:?}");
        // Each channel holds its own sound on the one clock.
        let mut hold = Hold::new();
        let right: Vec<f32> = (0..6).map(|_| hold.tick([1.0, -0.5], 0.125, 0.0)[1]).collect();
        assert_eq!(right, [0.0, 0.0, -0.25, -0.5, -0.5, -0.5]);
    }

    #[test]
    fn a_ramp_is_held_at_each_tick_and_the_offset_puts_the_ticks_later() {
        // A ramp of 1 a sample, held four samples at a time: 0 from the first sample, 4 from the
        // fifth, 8 from the ninth, each two samples late, the samples about a step sharing it.
        let ramp = |offset: f64| {
            let mut hold = Hold::new();
            (0..16).map(|n| hold.tick([n as f32, 0.0], 0.25, offset)[0]).collect::<Vec<f32>>()
        };
        let out = ramp(0.0);
        // The first tick takes the ramp's first sample by the cubic with silence before it,
        // which is that sample, 0; the next takes 4, at sample 4, heard whole from sample 7.
        assert_eq!(&out[..6], [0.0; 6]);
        assert_eq!(out[6], 2.0);
        assert_eq!(&out[7..10], [4.0; 3]);
        assert_eq!(out[10], 6.0);
        assert_eq!(&out[11..14], [8.0; 3]);
        // Half a turn later, every tick is two samples later: 2, then 6, then 10.
        let late = ramp(0.5);
        assert_eq!(late[4], 1.0);
        assert_eq!(&late[5..8], [2.0; 3]);
        assert_eq!(late[8], 4.0);
        assert_eq!(&late[9..12], [6.0; 3]);
    }

    #[test]
    fn at_the_hosts_rate_or_above_the_hold_is_the_sound_late() {
        for step in [1.0, 2.5] {
            let mut hold = Hold::new();
            let sound: Vec<f32> = (0..200).map(|n| ((n * 7919) % 97) as f32 / 48.0 - 1.0).collect();
            let out: Vec<f32> = sound.iter().map(|&x| hold.tick([x, x], step, 0.0)[0]).collect();
            assert_eq!(&out[..2], [0.0; 2]);
            assert_eq!(&out[2..], &sound[..198], "{step}");
        }
    }

    #[test]
    fn a_step_of_nothing_holds_and_what_is_no_number_does_no_harm() {
        let mut hold = Hold::new();
        let mut last = 0.0;
        for n in 0..64 {
            let step = if n < 8 {
                0.5
            } else if n % 2 == 0 {
                0.0
            } else {
                f64::NAN
            };
            let out = hold.tick([n as f32, 0.0], step, if n == 20 { f64::NAN } else { 0.0 })[0];
            assert!(out.is_finite());
            last = out;
        }
        // Nothing taken since the steps stopped.
        assert!(last <= 8.0, "{last}");
    }
}
