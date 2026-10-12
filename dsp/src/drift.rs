//! A slow, smooth wander from -1 to 1, for whatever is to meander as analog gear does: a delay's
//! time, a corner's frequency.
//!
//! It goes from one random point to the next by smoothstep, each point drawn evenly from -1 to 1
//! and each stretch between them lasting from half to one and a half periods of the rate, drawn
//! evenly too, so that the wander has no beat to it:
//!
//! ```text
//! value = from + (to - from) * (3 t^2 - 2 t^3),   t from 0 to 1 over the stretch
//! t += rate * seconds / length,                    length from 0.5 to 1.5
//! ```
//!
//! Smoothstep stays between its two points, so the value never leaves -1 to 1, and its slope is
//! nothing at every point, so the slope never jumps: a delay moved by it bends the pitch smoothly.
//! The slope is at most 1.5 (to - from) / length a stretch, so at most 6 times the rate a second.
//! Each drift draws from a stream of its own, so two drifts seeded apart wander apart.

/// A wander, seeded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drift {
    from: f64,
    to: f64,
    /// How far through the stretch, from 0 to 1.
    at: f64,
    /// How long the stretch is, in periods of the rate.
    length: f64,
    state: u64,
}

impl Drift {
    /// A wander drawing from `seed`, which is not nothing.
    pub fn new(seed: u64) -> Self {
        let mut made = Self {
            from: 0.0,
            to: 0.0,
            at: 0.0,
            length: 1.0,
            state: seed.max(1),
        };
        made.from = made.draw();
        made.to = made.draw();
        made.length = made.stretch();
        made
    }

    /// From -1 up to 1, by xorshift.
    fn draw(&mut self) -> f64 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 7;
        self.state ^= self.state << 17;
        (self.state >> 11) as f64 / (1u64 << 52) as f64 - 1.0
    }

    /// A stretch's length, from 0.5 to 1.5 periods.
    fn stretch(&mut self) -> f64 {
        1.0 + 0.5 * self.draw()
    }

    /// Where it is now.
    #[inline]
    pub fn value(&self) -> f64 {
        let t = self.at;
        self.from + (self.to - self.from) * t * t * (3.0 - 2.0 * t)
    }

    /// Moves on by `periods` of the rate, the rate times the seconds gone, and says where it is.
    #[inline]
    pub fn next(&mut self, periods: f64) -> f64 {
        self.at += periods.max(0.0) / self.length;
        while self.at >= 1.0 {
            // What is left over is carried into the next stretch at that stretch's pace.
            let over = (self.at - 1.0) * self.length;
            self.from = self.to;
            self.to = self.draw();
            self.length = self.stretch();
            self.at = over / self.length;
        }
        self.value()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_within_one_and_moves_smoothly() {
        let mut drift = Drift::new(12345);
        let (rate, period) = (2.0, 1.0 / 48_000.0);
        let mut before = drift.value();
        let (mut least, mut most) = (0.0f64, 0.0f64);
        for _ in 0..48_000 * 60 {
            let now = drift.next(rate * period);
            assert!((-1.0..=1.0).contains(&now));
            // At most 6 times the rate a second.
            assert!((now - before).abs() <= 6.0 * rate * period + 1e-12);
            least = least.min(now);
            most = most.max(now);
            before = now;
        }
        assert!(least < -0.8 && most > 0.8, "{least} to {most}");
    }

    #[test]
    fn two_seeds_wander_apart_and_one_seed_the_same() {
        let run = |seed| {
            let mut drift = Drift::new(seed);
            (0..1000).map(|_| drift.next(0.01)).collect::<Vec<_>>()
        };
        assert_eq!(run(7), run(7));
        assert_ne!(run(7), run(8));
    }

    #[test]
    fn its_stretches_last_a_period_on_average() {
        // Over many periods, about as many points are passed as periods.
        let mut drift = Drift::new(99);
        let mut points = 0;
        let mut to = drift.to;
        for _ in 0..100_000 {
            drift.next(0.01);
            if drift.to != to {
                points += 1;
                to = drift.to;
            }
        }
        assert!((900..1100).contains(&points), "{points} points in 1000 periods");
    }
}
