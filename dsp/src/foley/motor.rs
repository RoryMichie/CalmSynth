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
//! What is given is a push, in newtons to no particular scale, for a body: a motor is heard
//! through its casing and whatever it is bolted to, which is most of what tells a drill from a
//! fan. Its speed is the caller's to move, and that is the performance: a start is a rise that
//! slows as it nears its speed, a stop a long fall.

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
}

impl Default for Turning {
    fn default() -> Self {
        Self { turns: 0.0, poles: 12, width: 0.35, uneven: 0.2, off_centre: 0.2, shudders_at: 50.0, rub: 0.2 }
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
}

/// A draw of pole `k`'s own, from -1 up to 1, the same every time.
fn own(k: u32) -> f64 {
    let mut z = (u64::from(k) + 77).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 52) as f64 - 1.0
}

impl Motor {
    pub fn new(rate: f64, seed: u64) -> Self {
        Self { rate, chance: Chance::new(seed), turning: Turning::default(), phase: 0.0, rubbed: 0.0 }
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
        };
    }

    /// The push this sample.
    #[inline]
    pub fn next(&mut self) -> f32 {
        let t = self.turning;
        let noise = self.chance.either();
        if t.turns <= 0.0 {
            return 0.0;
        }
        self.phase += t.turns / self.rate;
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
    fn stopped_it_is_silent_and_it_is_the_same_every_time() {
        assert!(turned(&Turning::default(), 4800).iter().all(|x| *x == 0.0));
        let turning = Turning { turns: 31.0, rub: 1.0, ..Turning::default() };
        assert_eq!(turned(&turning, 4800), turned(&turning, 4800));
    }
}
