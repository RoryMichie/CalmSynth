//! Surge XT's Conditioner, ported from Surge's ConditionerEffect.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1): a bass and a treble band, a stereo width with a low cut on the side,
//! a balance, and a limiter that looks ahead 128 samples.
//!
//! ```text
//! each block:
//!   bass   = peaking band at 77.78 Hz (-2.5 octaves from 440), 2 octaves wide, bass dB
//!   treble = peaking band at 11.84 kHz (4.75 octaves from 440), 2 octaves wide, treble dB
//!   side cut = high pass at its frequency, Q 0.4
//!   pregain = db_to_linear(-threshold)
//!   amp L, R  -> pregain / 2 * min(1, 1 -+ balance)       (each a lipol, smoothed)
//!   attack  = 0.001 (1 + 0.9 attack rate)^2,  release = 0.0001 (1 + 0.9 release rate)^2
//! each sample:
//!   x = treble(bass(x));  M = (L + R) / 2;  S = (L - R) / 2;  S = width side_cut(S)
//!   L = (M + S) amp L;  R = (M - S) amp R
//!   la = max(1, sqrt(2 peak^2))       peak: see below
//!   f1 += attack (la - f1);  f2 += release (f1 - f2);  f2 = max(f1, f2)
//!   out = postamp * the sound of 128 samples ago / f2
//! ```
//!
//! The limiter means to follow the loudest of the last 128 samples, which Surge keeps in a tree of
//! maxima over a ring of 128; but it reads the tree at `lookahead - 2`, entry 126 of the ring
//! itself, not the tree's root at `2 lookahead - 2`. So what it follows is the peak of the one
//! sample written when the ring was at 126, held for 128 samples until the next. This port reads
//! it the same way, so that it sounds as Surge does; the tree's other entries are never read and
//! are not kept. Its output is the sound 128 samples late.
//!
//! Surge works out its controls once a block of 32; so does this, at its own count of samples
//! from when it was made, so that it is the same whatever the host's blocks. The attack and
//! release rates are taken as they come, modulated past -1 to 1, as Surge takes them; for safety
//! alone they are held to 16 either way.
//!
//! Where it differs from Surge: the reciprocal of the gain is a division, where Surge's is the
//! processor's approximation (to 12 bits); Surge stops processing an effect a while after its
//! input falls silent, and then moves only its limiter's envelope; this one always runs. Its
//! meters are not kept.
//!
//! Tested below: a quiet sound passes 128 samples late and unchanged with everything flat; a loud
//! one is brought down towards the threshold; a width of 0 is mono.

use super::BLOCK;
use super::blocks::SurgeBiquad;
use super::fx_tone::{LipolBlock, db_to_linear, high_pass, omega, peak_eq};

/// Samples the limiter looks ahead, Surge's `lookahead`.
pub const LOOKAHEAD: usize = 128;

/// What the conditioner is set to, read at each block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// The bass and treble bands' gains in dB.
    pub bass: f32,
    pub treble: f32,
    /// What the side is multiplied by, held from -1 to 1.
    pub width: f32,
    /// -1 is left only, 1 right only.
    pub balance: f32,
    /// The side's low cut, in hertz.
    pub side_cut: f32,
    /// The limiter's threshold in dB, 0 and below: the sound is raised by its negative first.
    pub threshold: f32,
    /// The limiter's attack and release rates, -1 to 1.
    pub attack: f32,
    pub release: f32,
    /// The gain after the limiter in dB.
    pub gain: f32,
}

/// Which of the conditioner's filters are on: Surge's deactivation of each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switches {
    pub bass: bool,
    pub treble: bool,
    pub side_cut: bool,
}

/// Surge's Conditioner.
#[derive(Clone, Debug)]
pub struct Conditioner {
    switches: Switches,
    rate: f64,
    bass: SurgeBiquad,
    treble: SurgeBiquad,
    side: SurgeBiquad,
    amp: [LipolBlock; 2],
    width: LipolBlock,
    postamp: LipolBlock,
    attack: f32,
    release: f32,
    delayed: [[f32; LOOKAHEAD]; 2],
    /// The squared peak of the sample written at entry 126, all the limiter reads.
    held: f32,
    bufpos: usize,
    filtered: f32,
    filtered2: f32,
    k: usize,
}

fn finite(x: f32, or: f32) -> f32 {
    if x.is_finite() { x } else { or }
}

impl Conditioner {
    pub fn new(switches: Switches, rate: f64) -> Self {
        Self {
            switches,
            rate,
            bass: SurgeBiquad::default(),
            treble: SurgeBiquad::default(),
            side: SurgeBiquad::default(),
            amp: [LipolBlock::default(); 2],
            width: LipolBlock::default(),
            postamp: LipolBlock::default(),
            attack: 0.0,
            release: 0.0,
            delayed: [[0.0; LOOKAHEAD]; 2],
            held: 0.0,
            bufpos: 0,
            filtered: 1.0,
            filtered2: 1.0,
            k: 0,
        }
    }

    /// The same conditioner begun afresh, as Surge's when it is suspended.
    pub fn fresh(&self) -> Self {
        Self::new(self.switches, self.rate)
    }

    fn control(&mut self, c: &Controls) {
        // Taken as they come past -1 to 1, as Surge takes them; for safety alone held to 16 either
        // way, well short of where a rate's coefficient would pass 1.
        let am = 1.0 + 0.9 * finite(c.attack, 0.0).clamp(-16.0, 16.0);
        let rm = 1.0 + 0.9 * finite(c.release, 0.0).clamp(-16.0, 16.0);
        self.attack = 0.001 * am * am;
        self.release = 0.0001 * rm * rm;
        let w = |octaves: f32| omega(440.0 * f64::from(libm::exp2f(octaves)), self.rate);
        let (a, b) = peak_eq(w(-2.5), 2.0, finite(c.bass, 0.0));
        self.bass.set_coefficients(a, b);
        let (a, b) = peak_eq(w(4.75), 2.0, finite(c.treble, 0.0));
        self.treble.set_coefficients(a, b);
        let side = f64::from(finite(c.side_cut, 13.75).max(0.0));
        let (a, b) = high_pass(omega(side, self.rate), 0.4);
        self.side.set_coefficients(a, b);
        let pregain = db_to_linear(-finite(c.threshold, 0.0));
        let balance = finite(c.balance, 0.0);
        self.amp[0].set_target_smoothed(pregain * 0.5 * (1.0 - balance).clamp(-1.0, 1.0));
        self.amp[1].set_target_smoothed(pregain * 0.5 * (1.0 + balance).clamp(-1.0, 1.0));
        self.width.set_target_smoothed(finite(c.width, 1.0).clamp(-1.0, 1.0));
        self.postamp.set_target_smoothed(db_to_linear(finite(c.gain, 0.0)));
    }

    /// One sample, left and right; `c` is read at each block.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], c: &Controls) -> [f32; 2] {
        if self.k == 0 {
            self.control(c);
        }
        let k = self.k;
        let [mut l, mut r] = x;
        if self.switches.bass {
            self.bass.step();
            l = self.bass.run(0, l);
            r = self.bass.run(1, r);
        }
        if self.switches.treble {
            self.treble.step();
            l = self.treble.run(0, l);
            r = self.treble.run(1, r);
        }
        let m = 0.5 * (l + r);
        let mut s = 0.5 * (l - r);
        if self.switches.side_cut {
            self.side.step();
            s = self.side.run(0, s);
        }
        s *= self.width.at(k);
        let l = (m + s) * self.amp[0].at(k);
        let r = (m - s) * self.amp[1].at(k);

        let pos = self.bufpos;
        let (dl, dr) = (self.delayed[0][pos], self.delayed[1][pos]);
        let la = (2.0 * self.held).sqrt().max(1.0);
        self.filtered = (1.0 - self.attack) * self.filtered + self.attack * la;
        self.filtered2 = (1.0 - self.release) * self.filtered2 + self.release * self.filtered;
        if self.filtered > self.filtered2 {
            self.filtered2 = self.filtered;
        }
        let gain = 1.0 / self.filtered2;
        self.delayed[0][pos] = l;
        self.delayed[1][pos] = r;
        if pos == LOOKAHEAD - 2 {
            let peak = l.abs().max(r.abs());
            self.held = peak * peak;
        }
        self.bufpos = (pos + 1) & (LOOKAHEAD - 1);
        let post = self.postamp.at(k);
        let out = [gain * dl * post, gain * dr * post];

        self.k += 1;
        if self.k == BLOCK {
            self.k = 0;
            for (filter, on) in [
                (&mut self.bass, self.switches.bass),
                (&mut self.treble, self.switches.treble),
                (&mut self.side, self.switches.side_cut),
            ] {
                if on {
                    filter.flush();
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat() -> Controls {
        Controls {
            bass: 0.0,
            treble: 0.0,
            width: 1.0,
            balance: 0.0,
            side_cut: 13.75,
            threshold: 0.0,
            attack: 0.0,
            release: 0.0,
            gain: 0.0,
        }
    }

    const ON: Switches = Switches { bass: true, treble: true, side_cut: false };

    #[test]
    fn a_quiet_sound_passes_late_and_unchanged() {
        let mut c = Conditioner::new(ON, 48_000.0);
        let s = flat();
        // The amps' lipols begin at nothing and move a quarter of the way each block; once they
        // are there, at a threshold of 0 the amps' half is all that is done to a quiet sine.
        let x = |n: usize| 0.5 * (n as f32 * 0.01).sin();
        let out: Vec<[f32; 2]> = (0..20_000).map(|n| c.next([x(n), x(n)], &s)).collect();
        for n in 19_000..20_000 {
            assert!((out[n][0] - 0.5 * x(n - LOOKAHEAD)).abs() < 1e-4, "{n}: {} {}", out[n][0], x(n - LOOKAHEAD));
        }
    }

    #[test]
    fn a_loud_sound_is_brought_down() {
        let mut c = Conditioner::new(ON, 48_000.0);
        let s = Controls { threshold: -24.0, ..flat() };
        let x = |n: usize| (n as f32 * 0.01).sin();
        let peak = (0..96_000).map(|n| c.next([x(n), x(n)], &s)[0].abs()).skip(48_000).fold(0.0f32, f32::max);
        // Raised 24 dB and halved, about 8, it is held to within a little of full scale.
        assert!(peak < 1.5, "{peak}");
        assert!(peak > 0.5, "{peak}");
    }

    #[test]
    fn a_width_of_nothing_is_mono() {
        let mut c = Conditioner::new(ON, 48_000.0);
        let s = Controls { width: 0.0, ..flat() };
        let out: Vec<[f32; 2]> = (0..4_000).map(|n| c.next([(n as f32 * 0.01).sin() * 0.3, 0.0], &s)).collect();
        for o in &out[3_000..] {
            assert!((o[0] - o[1]).abs() < 1e-6);
        }
    }
}
