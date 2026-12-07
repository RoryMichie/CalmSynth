//! Liquid: what water sounds like is its bubbles (Minnaert, 1933; van den Doel's liquid sounds,
//! 2005, whose model this is). Water itself, moving, is nearly silent. Each bubble of air it
//! closes over is a little spring, the air, with a little mass on it, the water about it, and
//! rings at a pitch that goes with its size alone:
//!
//! ```text
//! f = 3 / r hertz, r its radius in metres:  3 mm, 1 kHz;  1 mm, 3 kHz;  0.3 mm, 10 kHz
//! ```
//!
//! and dies quickly, losing its ring to the water's heat and its own sound, as e^(-d t),
//!
//! ```text
//! d = 0.13 / r + 0.0072 r^(-3/2)
//! ```
//!
//! some 87 a second at 3 mm, a ring of a twelfth of a second, and 1800 a second at 0.3 mm. A bubble
//! made near the surface rises to it as it rings, with less and less water over it to move, so
//! its pitch goes up as it dies, f (1 + rise * d * t): the "plink" of a drip. One deep down
//! keeps its pitch. Larger bubbles are louder, their amplitudes going as r^1.5.
//!
//! So liquid is how many bubbles a second, how large, and how deep: a drip is one of a few
//! millimetres rising; a trickle some tens a second, mostly small; a pour or a stream hundreds,
//! over the whole range; a boil few and large and deep. Their sizes fall by a power law between
//! the least and the most, many small and few large.
//!
//! A bubble here is a sine that swells from nothing, so it never clicks, turned and shrunk a
//! sample at a time as a mode is (calmsynth_dsp::modal), its turn stepped up as it rises. The
//! bubbles are a pool of [`MOST`]; one more takes the quietest's place.

use super::Chance;

/// The most bubbles ringing at once.
pub const MOST: usize = 48;

/// What a liquid is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flowing {
    /// Bubbles a second, on average.
    pub density: f64,
    /// The least and the most a bubble's radius is, in millimetres.
    pub least: f64,
    pub most: f64,
    /// How their sizes fall: so many times fewer for each time larger, as r^-exponent.
    pub exponent: f64,
    /// How much their pitch rises as they die, 0 deep to 1 at the surface.
    pub rise: f64,
    /// How far apart in loudness bubbles of one size are, 0 all alike to 1 from nothing up.
    pub depth: f64,
}

impl Default for Flowing {
    fn default() -> Self {
        Self { density: 0.0, least: 0.5, most: 5.0, exponent: 1.5, rise: 0.3, depth: 0.5 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Bubble {
    /// Its ring, a complex number turned each sample by (c, s) and shrunk. In double
    /// precision: the turn is itself turned every sample, and in single what rounding added to
    /// its size each time came, over a large bubble's long ring, to more than the bubble lost,
    /// so that a bubble of a few centimetres grew without end, 100 dB over full scale in
    /// seconds.
    re: f64,
    im: f64,
    c: f64,
    s: f64,
    /// How much further it is turned each sample than the last: the turn's own turn.
    rise_c: f64,
    rise_s: f64,
}

/// A liquid's bubbles.
#[derive(Clone, Copy, Debug)]
pub struct Liquid {
    rate: f64,
    pub(super) chance: Chance,
    flowing: Flowing,
    bubbles: [Bubble; MOST],
    live: usize,
}

/// A bubble's pitch, in hertz, and how fast it dies, as e^(-d t), for a radius in metres.
pub fn bubble(radius: f64) -> (f64, f64) {
    let radius = radius.max(1e-5);
    (3.0 / radius, 0.13 / radius + 0.0072 * radius.powf(-1.5))
}

impl Liquid {
    pub fn new(rate: f64, seed: u64) -> Self {
        Self {
            rate,
            chance: Chance::new(seed),
            flowing: Flowing::default(),
            bubbles: [Bubble::default(); MOST],
            live: 0,
        }
    }

    /// What it does, from now; the bubbles ringing ring on.
    pub fn set(&mut self, flowing: &Flowing) {
        let finite = |x: f64, low: f64, high: f64, otherwise: f64| {
            if x.is_finite() { x.clamp(low, high) } else { otherwise }
        };
        let least = finite(flowing.least, 0.05, 100.0, 0.5);
        self.flowing = Flowing {
            density: finite(flowing.density, 0.0, self.rate, 0.0),
            least,
            most: finite(flowing.most, least, 100.0, least),
            exponent: finite(flowing.exponent, 0.0, 6.0, 1.5),
            rise: finite(flowing.rise, 0.0, 1.0, 0.0),
            depth: finite(flowing.depth, 0.0, 1.0, 0.5),
        };
    }

    /// A radius by the power law, in metres, for a draw from 0 up to 1.
    fn radius(&self, u: f64) -> f64 {
        let (low, high) = (self.flowing.least * 1e-3, self.flowing.most * 1e-3);
        let q = 1.0 - self.flowing.exponent;
        if q.abs() < 1e-6 {
            low * libm::pow(high / low, u)
        } else {
            libm::pow(libm::pow(low, q) + u * (libm::pow(high, q) - libm::pow(low, q)), 1.0 / q)
        }
    }

    /// One bubble of `radius` metres, `level` times as loud as its size makes it, from now.
    pub fn bubble(&mut self, radius: f64, level: f64) {
        let (hertz, dies) = bubble(radius);
        if hertz >= 0.45 * self.rate {
            return;
        }
        let slot = self.bubbles.iter().position(|b| b.re == 0.0 && b.im == 0.0).unwrap_or_else(|| {
            (0..MOST)
                .min_by(|&a, &b| {
                    let size = |b: &Bubble| b.re * b.re + b.im * b.im;
                    size(&self.bubbles[a]).total_cmp(&size(&self.bubbles[b]))
                })
                .unwrap_or(0)
        });
        let turn = std::f64::consts::TAU * hertz / self.rate;
        let kept = (-dies / self.rate).exp();
        // Its turn grows by f * rise * d a second, each second: so much a sample, each sample.
        let grows = std::f64::consts::TAU * hertz * self.flowing.rise * dies / (self.rate * self.rate);
        // Amplitudes go as r^1.5, a 3 mm bubble's taken as 1; it begins a quarter turn off what
        // is heard, at nothing.
        let amplitude = level * (radius / 0.003).powf(1.5);
        self.bubbles[slot] = Bubble {
            re: 0.0,
            im: -amplitude,
            c: kept * turn.cos(),
            s: kept * turn.sin(),
            rise_c: grows.cos(),
            rise_s: grows.sin(),
        };
        self.live = self.bubbles.iter().filter(|b| b.re != 0.0 || b.im != 0.0).count();
    }

    /// How loud it is as it is set, as the root of its mean square: each bubble holds a^2 / (4
    /// d), and so many are made a second. For making it as loud as anything else.
    pub fn loudness(&self) -> f64 {
        const STEPS: usize = 32;
        let mut held = 0.0;
        for step in 0..STEPS {
            let radius = self.radius((step as f64 + 0.5) / STEPS as f64);
            let (hertz, dies) = bubble(radius);
            if hertz < 0.45 * self.rate {
                // Levels even from 1 - depth up to 1: their squares' mean.
                let depth = self.flowing.depth;
                let level = 1.0 - depth + depth * depth / 3.0;
                held += level * (radius / 0.003).powi(3) / (4.0 * dies) / STEPS as f64;
            }
        }
        (self.flowing.density * held).sqrt()
    }

    /// What makes it even: what it gives is to be multiplied by this to be as loud as `even`.
    /// Where its bubbles run together, by its loudness; where they come one at a time, a drip,
    /// by how loud a bubble of its middling size begins, over `beginning` seconds.
    pub fn evens(&self, even: f64, beginning: f64) -> f32 {
        let radius = self.radius(0.5);
        let (_, dies) = bubble(radius);
        let spent = 2.0 * dies * beginning;
        let one = (radius / 0.003).powf(1.5) * (0.5 * (1.0 - (-spent).exp()) / spent).sqrt();
        let loud = self.loudness().max(one);
        if loud > 0.0 { (even / loud) as f32 } else { 0.0 }
    }

    /// Whether any bubble rings.
    pub fn live(&self) -> bool {
        self.live > 0
    }

    /// What it gives this sample.
    #[inline]
    pub fn next(&mut self) -> f32 {
        // A draw every sample, whether or not a bubble is made.
        let draw = self.chance.unit();
        if draw < self.flowing.density / self.rate {
            let u = self.chance.unit();
            let radius = self.radius(u);
            let level = 1.0 - self.flowing.depth * self.chance.unit();
            self.bubble(radius, level);
        }
        if self.live == 0 {
            return 0.0;
        }
        let mut out = 0.0f64;
        let mut live = 0;
        for bubble in self.bubbles.iter_mut() {
            if bubble.re == 0.0 && bubble.im == 0.0 {
                continue;
            }
            let (re, im) = (bubble.re, bubble.im);
            bubble.re = bubble.c * re - bubble.s * im;
            bubble.im = bubble.s * re + bubble.c * im;
            // The turn itself turned on a little, which keeps its size.
            let (c, s) = (bubble.c, bubble.s);
            bubble.c = bubble.rise_c * c - bubble.rise_s * s;
            bubble.s = bubble.rise_s * c + bubble.rise_c * s;
            out += bubble.re;
            if bubble.re * bubble.re + bubble.im * bubble.im < 1e-14 {
                (bubble.re, bubble.im) = (0.0, 0.0);
            } else {
                live += 1;
            }
        }
        self.live = live;
        out as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn rms(piece: &[f32]) -> f64 {
        (piece.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / piece.len() as f64).sqrt()
    }

    /// How many times `piece` crosses nothing going up.
    fn crossings(piece: &[f32]) -> usize {
        piece.windows(2).filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0).count()
    }

    #[test]
    fn a_large_bubble_dies_as_it_should_and_does_not_grow() {
        // Four centimetres, rising: 75 Hz, dying as e^(-4.15 t), so 36 dB down in a second.
        let mut liquid = Liquid::new(RATE, 1);
        liquid.set(&Flowing { rise: 1.0, ..Flowing::default() });
        liquid.bubble(0.04, 1.0);
        let out: Vec<f32> = (0..192_000).map(|_| liquid.next()).collect();
        let (early, late) = (rms(&out[2400..12_000]), rms(&out[50_400..60_000]));
        let db = 20.0 * (late / early).log10();
        assert!((db + 36.0).abs() < 3.0, "{db} dB in a second");
        assert!(out.iter().all(|x| x.abs() < 60.0));
    }

    #[test]
    fn a_bubble_of_three_millimetres_rings_at_a_kilohertz_for_a_tenth_of_a_second() {
        let (hertz, dies) = bubble(0.003);
        assert!((hertz - 1000.0).abs() < 1e-9 && (80.0..95.0).contains(&dies), "{dies}");
        let mut liquid = Liquid::new(RATE, 1);
        liquid.set(&Flowing { rise: 0.0, ..Flowing::default() });
        liquid.bubble(0.003, 1.0);
        let out: Vec<f32> = (0..9600).map(|_| liquid.next()).collect();
        assert!(out[0].abs() < 0.2 && out.iter().all(|x| x.abs() <= 1.0), "it begins at nothing and never grows");
        assert!((crossings(&out[..4800]) as i32 - 100).abs() <= 1);
        // 60 dB down in 6.9 / d seconds, some 95 ms.
        let fall = 20.0 * (rms(&out[..480]) / rms(&out[4800..5280])).log10();
        assert!((fall - 8.686 * dies * 0.1).abs() < 1.0, "{fall} dB in a tenth of a second");
        assert!(!liquid.live(), "it is let go once it has rung out");
    }

    #[test]
    fn a_bubble_at_the_surface_rises_as_it_dies() {
        let mut liquid = Liquid::new(RATE, 1);
        liquid.set(&Flowing { rise: 1.0, ..Flowing::default() });
        liquid.bubble(0.003, 1.0);
        let out: Vec<f32> = (0..2400).map(|_| liquid.next()).collect();
        // f (1 + d t), d being some 87: about 1.4 kHz over its first 10 ms and 4.9 kHz over its
        // fifth.
        let (early, late) = (crossings(&out[..480]), crossings(&out[1920..2400]));
        assert!((13..=15).contains(&early) && (47..=51).contains(&late), "{early} then {late} crossings in 10 ms");
        assert!(out.iter().all(|x| x.abs() <= 1.0));
    }

    #[test]
    fn a_stream_is_as_loud_as_it_says_and_the_same_every_time() {
        let stream = Flowing { density: 400.0, least: 0.4, most: 6.0, ..Flowing::default() };
        let play = |seed: u64| {
            let mut liquid = Liquid::new(RATE, seed);
            liquid.set(&stream);
            let out: Vec<f32> = (0..240_000).map(|_| liquid.next()).collect();
            (rms(&out), liquid.loudness(), out)
        };
        let (heard, said, out) = play(3);
        let db = 20.0 * (heard / said).log10();
        assert!(db.abs() < 1.5, "{db} dB from what it says");
        assert_eq!(out, play(3).2);
        assert_ne!(out, play(4).2);
    }
}
