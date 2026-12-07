//! A blast: air driven outward all at once, by a charge, a muzzle, a burst tyre, a thunderclap.
//! What it gives a listener is a wave of pressure of one shape whatever made it (Friedlander's,
//! 1946): up at once to its peak, down through nothing by the end of its positive phase, on
//! below, and slowly back,
//!
//! ```text
//! p(t) = peak * (1 - t / T) * e^(-b t / T)
//! ```
//!
//! T the positive phase and b how quickly it falls, 1 for the textbook's wave. T is the size of
//! the thing: a pistol's muzzle some half a millisecond, a rifle's a millisecond or two, a
//! firework's five, a great charge tens; and the ear hears it as pitch, a crack or a boom. A
//! thing going faster than sound drags a different wave, an N: up at once, straight down through
//! nothing to as far below, and up at once again, T long, some 0.2 ms for a bullet,
//!
//! ```text
//! p(t) = peak * (1 - 2 t / T),  0 <= t < T
//! ```
//!
//! which a listener ahead of a rifle hears before the muzzle's own.
//!
//! Each sample given is the wave's mean over that sample, from its integral, so the rise is
//! where it falls within its sample and is no sharper than the rate holds. A blast is in the
//! air already and goes to no body: what it sounds like is where it happens, its ground, its
//! walls, and its distance.

/// The shape of a blast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wave {
    /// Friedlander's, falling as fast as the number: 1 is the textbook's.
    Blast { falls: f64 },
    /// An N.
    Shock,
}

/// A blast as it goes.
#[derive(Clone, Copy, Debug)]
pub struct Blast {
    rate: f64,
    wave: Wave,
    live: bool,
    /// Where this sample begins, in positive phases from the blast's start; and how many of
    /// them a sample is.
    at: f64,
    step: f64,
    peak: f64,
}

impl Blast {
    pub fn new(rate: f64) -> Self {
        Self { rate, wave: Wave::Shock, live: false, at: 0.0, step: 1.0, peak: 0.0 }
    }

    /// Fires it: a wave of `wave`'s shape, `peak` high, its positive phase (an N's whole
    /// length) `seconds` long, `late` of a sample into the sample next given.
    pub fn fire(&mut self, wave: Wave, peak: f64, seconds: f64, late: f64) {
        if !(peak.is_finite() && seconds.is_finite()) {
            return;
        }
        let seconds = seconds.clamp(1e-6, 10.0);
        self.wave = match wave {
            Wave::Blast { falls } => {
                Wave::Blast { falls: if falls.is_finite() { falls.clamp(0.05, 20.0) } else { 1.0 } }
            }
            Wave::Shock => Wave::Shock,
        };
        self.step = 1.0 / (seconds * self.rate);
        self.at = -late.clamp(0.0, 1.0) * self.step;
        self.peak = peak;
        self.live = true;
    }

    pub fn live(&self) -> bool {
        self.live
    }

    /// The wave's integral from its start to `u` positive phases on, in positive phases.
    fn integral(&self, u: f64) -> f64 {
        let u = u.max(0.0);
        match self.wave {
            // The integral of (1 - u) e^(-b u) is e^(-b u) (b u - b + 1) / b^2.
            Wave::Blast { falls: b } => ((-b * u).exp() * (b * u - b + 1.0) - (1.0 - b)) / (b * b),
            Wave::Shock => {
                let u = u.min(1.0);
                u - u * u
            }
        }
    }

    /// How loud a blast `seconds` long of this shape and a peak of 1 begins, as the root of
    /// its mean square over `over` seconds: for making it as loud as anything else.
    pub fn loudness(rate: f64, wave: Wave, seconds: f64, over: f64) -> f64 {
        let mut blast = Blast::new(rate);
        blast.fire(wave, 1.0, seconds, 0.0);
        let samples = ((over * rate) as usize).max(1);
        let energy: f64 = (0..samples).map(|_| f64::from(blast.next()).powi(2)).sum();
        (energy / samples as f64).sqrt()
    }

    /// The pressure this sample.
    #[inline]
    pub fn next(&mut self) -> f32 {
        if !self.live {
            return 0.0;
        }
        let (from, to) = (self.at, self.at + self.step);
        let mean = (self.integral(to) - self.integral(from)) / self.step;
        self.at = to;
        let done = match self.wave {
            // Until what is left of it is nothing beside its peak.
            Wave::Blast { falls } => falls * from > 30.0,
            Wave::Shock => from >= 1.0,
        };
        if done {
            self.live = false;
        }
        (self.peak * mean) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn fired(wave: Wave, seconds: f64, late: f64, samples: usize) -> Vec<f32> {
        let mut blast = Blast::new(RATE);
        blast.fire(wave, 1.0, seconds, late);
        (0..samples).map(|_| blast.next()).collect()
    }

    #[test]
    fn a_blast_rises_at_once_crosses_nothing_at_its_positive_phase_and_comes_back() {
        let out = fired(Wave::Blast { falls: 1.0 }, 0.002, 0.0, 9600);
        assert!(out[0] > 0.9 && out[0] <= 1.0, "{}", out[0]);
        let crossed = out.iter().position(|x| *x < 0.0).unwrap();
        assert!((crossed as i32 - 96).abs() <= 1, "{crossed} samples");
        let lowest = out.iter().fold(0.0f32, |l, x| l.min(*x));
        assert!((-0.2..-0.1).contains(&lowest), "{lowest}");
        assert!(out[9000..].iter().all(|x| *x == 0.0));
    }

    #[test]
    fn a_textbook_blast_pushes_as_much_as_it_pulls() {
        // The integral of (1 - u) e^(-u) over all of it is nothing: the air ends where it began.
        let out = fired(Wave::Blast { falls: 1.0 }, 0.001, 0.3, 4800);
        let sum: f64 = out.iter().map(|x| f64::from(*x)).sum();
        assert!(sum.abs() < 1e-3 * 48.0, "{sum}");
    }

    #[test]
    fn a_shock_is_an_n_as_long_as_it_says_and_sums_to_nothing() {
        let out = fired(Wave::Shock, 0.001, 0.0, 100);
        assert!(out[0] > 0.9 && out[47] < -0.9 && out[49..].iter().all(|x| *x == 0.0));
        assert!(out.iter().map(|x| f64::from(*x)).sum::<f64>().abs() < 1e-6);
        // One far shorter than a sample is next to nothing: all of it is above half the rate.
        let short = fired(Wave::Shock, 1e-6, 0.5, 4);
        assert!(short.iter().all(|x| x.abs() < 1e-6));
    }

    #[test]
    fn a_blast_begun_late_in_its_sample_is_mostly_in_the_next() {
        let out = fired(Wave::Blast { falls: 1.0 }, 0.002, 0.75, 4);
        assert!((out[0] - 0.25).abs() < 0.02 && out[1] > 0.9, "{} then {}", out[0], out[1]);
    }
}
