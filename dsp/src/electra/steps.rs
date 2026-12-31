//! Electra X's step LFO: up to 16 steps, each a level from 0 to 1, played in turn at a speed, each
//! step drawn by one shape. Measured from Electra's matrix source "Step LFO" moving the pitch of a
//! sine, at three speeds; every shape keeps its form in steps at any speed, so the shapes here are
//! in steps.
//!
//! What was measured:
//! - The output is the step's level, 0 to 1. Steps holds floor(2 + 14 Steps) of them.
//! - Each speed is a step of a quarter of a beat over its label: "1/4" a beat, "1" a sixteenth.
//! - The smooth shapes glide from one level to the next ahead of the step: Smooth 1 over 0.12 of
//!   a step from 0.07 before it, Smooth 2 over 0.25 from 0.19 before, Smooth 5 over half from
//!   0.38 before, Smooth 10 over a whole step from 0.63 before.
//! - Linear goes straight from each level to the next across its step, and Cubic by a smoothstep.
//! - The analog shapes are a lag after the step, of time constant 0.34 (slow), 0.157 (medium),
//!   and 0.065 (fast) of a step; Analog Reverse reaches each step ahead of it, by 0.17 of a step.
//! - The rest draw a curve inside each step, times its level: saws, a triangle, a pulse in the
//!   first or second half, a cosine bump (or one centred on the step's start), decays of e^(-2.8u)
//!   and e^(-6.3u) to nothing at the end, attacks that mirror them, a half cosine, a half sine; and
//!   Sine +- swings a whole sine about the middle, as far as the level is from it.
//! - The second and third triangles peak a quarter and three quarters through the step.
//! - The FM shapes are a whole wave from 0 to 1 whatever the level, starting again each step,
//!   1 + floor(15 level) of them in the step: a sine from 0, a square high first, saws down and up
//!   (work/electra stfm*.py).
//! - Diffusion reads the level from a time up to half a step either side, mostly near, drawn anew
//!   each millisecond, so that the steps blur into each other near where they meet.
//!
//! Tested below and in testing/tests/electra.rs.

/// A step's shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Hold,
    /// From one level to the next over `width` of a step, from `ahead` before the step.
    Smooth { width: f32, ahead: f32 },
    Linear,
    Cubic,
    /// A lag after each step, of this time constant in steps.
    Lag(f32),
    /// Each step reached ahead of it, by this time constant in steps.
    LagAhead(f32),
    SawDown,
    SawUp,
    Triangle,
    PulseFirst,
    PulseSecond,
    Bump,
    BumpEarly,
    Decay(f32),
    Attack(f32),
    HalfCosine,
    HalfSine,
    SineSwing,
    Noise,
    /// A triangle peaking this far through the step.
    TriangleAt(f32),
    /// Whole waves, 1 + floor(15 level) of them a step.
    Fm(Wave),
    Diffusion,
}

/// The FM shapes' waves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wave {
    Sine,
    Square,
    SawDown,
    SawUp,
}

/// Each shape by Electra's index, its name, and the shape.
pub const SHAPES: &[(usize, &str, Shape)] = &[
    (0, "hold", Shape::Hold),
    (1, "smooth 1", Shape::Smooth { width: 0.12, ahead: 0.07 }),
    (2, "smooth 2", Shape::Smooth { width: 0.25, ahead: 0.19 }),
    (3, "smooth 5", Shape::Smooth { width: 0.5, ahead: 0.38 }),
    (4, "smooth 10", Shape::Smooth { width: 1.0, ahead: 0.63 }),
    (5, "linear", Shape::Linear),
    (6, "cubic", Shape::Cubic),
    (7, "analog slow", Shape::Lag(0.34)),
    (8, "analog medium", Shape::Lag(0.157)),
    (9, "analog fast", Shape::Lag(0.065)),
    (10, "analog reverse", Shape::LagAhead(0.17)),
    (12, "saw down", Shape::SawDown),
    (13, "saw up", Shape::SawUp),
    (14, "triangle", Shape::Triangle),
    (17, "pulse", Shape::PulseFirst),
    (18, "pulse late", Shape::PulseSecond),
    (19, "cosine", Shape::Bump),
    (20, "cosine early", Shape::BumpEarly),
    (21, "decay 1", Shape::Decay(2.8)),
    (22, "decay 2", Shape::Decay(6.3)),
    (23, "attack 1", Shape::Attack(2.8)),
    (24, "attack 2", Shape::Attack(6.3)),
    (25, "half cosine", Shape::HalfCosine),
    (26, "half sine", Shape::HalfSine),
    (27, "sine swing", Shape::SineSwing),
    (34, "noise", Shape::Noise),
    (15, "triangle early", Shape::TriangleAt(0.25)),
    (16, "triangle late", Shape::TriangleAt(0.75)),
    (29, "FM sine", Shape::Fm(Wave::Sine)),
    (30, "FM square", Shape::Fm(Wave::Square)),
    (31, "FM saw down", Shape::Fm(Wave::SawDown)),
    (32, "FM saw up", Shape::Fm(Wave::SawUp)),
    (35, "diffusion", Shape::Diffusion),
];

/// The shape of Electra's index, where it is made.
pub fn shape_of(index: usize) -> Option<usize> {
    SHAPES.iter().position(|&(i, _, _)| i == index)
}

/// Electra's speed labels, a step a quarter beat over each, and where each begins on the control.
const SPEEDS: [(f32, f32); 14] = [
    (0.0, 1.0 / 32.0),
    (9.5, 1.0 / 16.0),
    (18.5, 0.125),
    (27.5, 0.25),
    (37.0, 0.5),
    (46.0, 0.75),
    (55.0, 1.0),
    (64.5, 1.5),
    (73.5, 2.0),
    (82.5, 3.0),
    (91.5, 4.0),
    (101.0, 6.0),
    (110.0, 8.0),
    (119.0, 16.0),
];

/// Steps a second at 120 beats a minute, for Electra's speed control (0 to 1).
pub fn steps_per_second(control: f32) -> f32 {
    let at = control * 128.0;
    let label = SPEEDS.iter().rev().find(|&&(from, _)| at >= from).map_or(SPEEDS[0].1, |&(_, l)| l);
    // A step is a quarter beat over the label, and 120 beats a minute is 2 a second.
    8.0 * label
}

/// How many steps for Electra's Steps control (0 to 1).
pub fn count(control: f32) -> usize {
    ((2.0 + 14.0 * control.clamp(0.0, 1.0)).floor() as usize).clamp(2, 16)
}

/// The step LFO's state: where it is, in steps, and its lag and noise.
#[derive(Clone, Debug)]
pub struct StepLfo {
    rate: f32,
    position: f64,
    lagged: f32,
    seed: u32,
    noise: f32,
    noise_at: i64,
    fresh: bool,
    samples: u64,
}

impl StepLfo {
    pub fn new(rate: f32, seed: u32) -> Self {
        Self { rate, position: 0.0, lagged: 0.0, seed: seed.max(1), noise: 0.5, noise_at: -1, fresh: true, samples: 0 }
    }

    /// Back to the first step.
    pub fn restart(&mut self) {
        self.position = 0.0;
        self.noise_at = -1;
        self.fresh = true;
    }

    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        self.seed as f32 / u32::MAX as f32
    }

    /// The next sample, 0 to 1, of `levels` (the first `steps` of them), drawn by `shape`, moving
    /// `speed` steps a second; `once` plays the steps once and holds the last.
    pub fn next(&mut self, levels: &[f32; 16], steps: usize, shape: Shape, speed: f32, once: bool) -> f32 {
        let n = steps.clamp(1, 16) as i64;
        let p = self.position;
        let level = |i: i64| {
            let i = if once { i.clamp(0, n - 1) } else { i.rem_euclid(n) };
            levels[i as usize]
        };
        let k = p.floor() as i64;
        let u = (p - p.floor()) as f32;
        let (now, next) = (level(k), level(k + 1));
        let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t.clamp(0.0, 1.0);
        let step = f64::from(speed.max(0.0)) / f64::from(self.rate);
        if self.fresh {
            // Measured: a lag begins from the last step's level, as though it had been looping.
            self.lagged = level(-1);
            self.fresh = false;
        }
        let y = match shape {
            Shape::Hold => now,
            Shape::Smooth { width, ahead } => {
                if u >= 1.0 - ahead {
                    lerp(now, next, (u - (1.0 - ahead)) / width)
                } else if u < width - ahead {
                    lerp(level(k - 1), now, (u + ahead) / width)
                } else {
                    now
                }
            }
            Shape::Linear => lerp(now, next, u),
            Shape::Cubic => lerp(now, next, u * u * (3.0 - 2.0 * u)),
            Shape::Lag(tau) => {
                let keep = libm::expf(-(step as f32) / tau);
                self.lagged = now + (self.lagged - now) * keep;
                self.lagged
            }
            Shape::LagAhead(tau) => now + (next - now) * libm::expf(-(1.0 - u) / tau),
            Shape::SawDown => now * (1.0 - u),
            Shape::SawUp => now * u,
            Shape::Triangle => now * (1.0 - (2.0 * u - 1.0).abs()),
            Shape::PulseFirst => {
                if u < 0.5 {
                    now
                } else {
                    0.0
                }
            }
            Shape::PulseSecond => {
                if u >= 0.5 {
                    now
                } else {
                    0.0
                }
            }
            Shape::Bump => now * 0.5 * (1.0 - libm::cosf(core::f32::consts::TAU * u)),
            Shape::BumpEarly => {
                let q = p + 0.5;
                let v = (q - q.floor()) as f32;
                level(q.floor() as i64) * 0.5 * (1.0 - libm::cosf(core::f32::consts::TAU * v))
            }
            Shape::Decay(a) => now * fall(a, u),
            Shape::Attack(a) => now * (1.0 - fall(a, u)),
            Shape::HalfCosine => now * 0.5 * (1.0 + libm::cosf(core::f32::consts::PI * u)),
            Shape::HalfSine => now * libm::sinf(core::f32::consts::PI * u),
            Shape::SineSwing => 0.5 + (now - 0.5) * libm::sinf(core::f32::consts::TAU * u),
            Shape::Noise => {
                // A new draw each 32nd of a step, from a quarter to three quarters of the level.
                let at = (p * 32.0).floor() as i64;
                if at != self.noise_at {
                    self.noise_at = at;
                    self.noise = 0.25 + 0.5 * self.random();
                }
                now * self.noise
            }
            Shape::TriangleAt(peak) => now * if u < peak { u / peak } else { (1.0 - u) / (1.0 - peak) },
            Shape::Fm(wave) => {
                let cycles = 1.0 + libm::floorf(15.0 * now.clamp(0.0, 1.0) + 1e-4);
                let v = cycles * u;
                let v = v - libm::floorf(v);
                match wave {
                    Wave::Sine => 0.5 * (1.0 - libm::cosf(core::f32::consts::TAU * v)),
                    Wave::Square => {
                        if v < 0.5 {
                            1.0
                        } else {
                            0.0
                        }
                    }
                    Wave::SawDown => 1.0 - v,
                    Wave::SawUp => v,
                }
            }
            Shape::Diffusion => {
                let at = (self.samples as f64 * 1000.0 / f64::from(self.rate)) as i64;
                if at != self.noise_at {
                    self.noise_at = at;
                    // Measured: mostly near the edges, now and then further in.
                    self.noise = 0.5 * (self.random() + self.random()) - 0.5;
                }
                level((p + f64::from(self.noise)).floor() as i64)
            }
        };
        if !matches!(shape, Shape::Lag(_)) {
            self.lagged = y;
        }
        self.position += step;
        self.samples += 1;
        if once {
            self.position = self.position.min(n as f64 - 1e-9);
        } else if self.position >= 1e9 {
            self.position = self.position.rem_euclid(n as f64);
        }
        y
    }
}

/// e^(-a u), brought to 0 at the end of the step.
fn fall(a: f32, u: f32) -> f32 {
    let end = libm::expf(-a);
    (libm::expf(-a * u) - end) / (1.0 - end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels() -> [f32; 16] {
        let mut l = [0.0; 16];
        for (k, v) in l.iter_mut().enumerate() {
            *v = if k % 2 == 1 { 1.0 } else { 0.0 };
        }
        l
    }

    #[test]
    fn hold_plays_each_level_for_a_step_and_loops() {
        let mut lfo = StepLfo::new(1000.0, 1);
        let l = [0.0, 1.0, 0.5, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let got: Vec<f32> = (0..5000).map(|_| lfo.next(&l, 4, Shape::Hold, 1.0, false)).collect();
        assert_eq!(got[500], 0.0);
        assert_eq!(got[1500], 1.0);
        assert_eq!(got[2500], 0.5);
        assert_eq!(got[3500], 0.25);
        assert_eq!(got[4500], 0.0);
    }

    #[test]
    fn once_holds_the_last_step() {
        let mut lfo = StepLfo::new(1000.0, 1);
        let got: Vec<f32> = (0..5000).map(|_| lfo.next(&levels(), 2, Shape::Hold, 1.0, true)).collect();
        assert_eq!(got[4900], 1.0);
    }

    #[test]
    fn the_glides_reach_the_next_level_and_stay_within_the_levels() {
        for &(_, name, shape) in SHAPES {
            let mut lfo = StepLfo::new(1000.0, 1);
            for _ in 0..8000 {
                let y = lfo.next(&levels(), 4, shape, 1.0, false);
                assert!((-1e-4..=1.0001).contains(&y), "{name}: {y}");
            }
        }
        // Linear is halfway from 0 to 1 halfway through the first step.
        let mut lfo = StepLfo::new(1000.0, 1);
        let got: Vec<f32> = (0..1000).map(|_| lfo.next(&levels(), 4, Shape::Linear, 1.0, false)).collect();
        assert!((got[500] - 0.5).abs() < 0.01);
    }

    #[test]
    fn fm_shapes_make_whole_waves_by_the_level() {
        let mut l = [0.0; 16];
        l[1] = 0.2;
        let mut lfo = StepLfo::new(1000.0, 1);
        let got: Vec<f32> = (0..2000).map(|_| lfo.next(&l, 2, Shape::Fm(Wave::SawUp), 1.0, false)).collect();
        // Level 0: one saw a step; level 0.2: four.
        let resets = |s: &[f32]| s.windows(2).filter(|w| w[1] < w[0] - 0.5).count();
        assert_eq!(resets(&got[1..1000]), 0);
        assert_eq!(resets(&got[1001..2000]), 3);
        let mut lfo = StepLfo::new(1000.0, 1);
        let tri: Vec<f32> = (0..1000).map(|_| lfo.next(&[1.0; 16], 2, Shape::TriangleAt(0.25), 1.0, false)).collect();
        assert!((tri[250] - 1.0).abs() < 0.01 && (tri[625] - 0.5).abs() < 0.01);
    }

    #[test]
    fn diffusion_blurs_only_near_the_steps_edges() {
        let mut lfo = StepLfo::new(48000.0, 7);
        let mut l = [0.0; 16];
        l[1] = 1.0;
        let got: Vec<f32> = (0..192000).map(|_| lfo.next(&l, 4, Shape::Diffusion, 1.0, false)).collect();
        let share = |a: usize, b: usize| got[a..b].iter().filter(|&&y| y == 1.0).count() as f32 / (b - a) as f32;
        // Steps 0, 1, 2, 3 are 0, 1, 0, 0: the last quarter of step 0 is 1 about 0.29 of the time, the second half of
        // step 2 never.
        assert!((share(36000, 48000) - 0.29).abs() < 0.08, "{}", share(36000, 48000));
        assert_eq!(share(120000, 144000), 0.0);
        assert!(share(60000, 84000) > 0.93);
    }

    #[test]
    fn speeds_and_counts_are_electras() {
        // "1/4" is a step a beat, 2 a second at 120; "1" four times that.
        assert_eq!(steps_per_second(0.21484375), 2.0);
        assert_eq!(steps_per_second(0.4296875), 8.0);
        assert_eq!(steps_per_second(0.61), 16.0);
        assert_eq!(count(1.0), 16);
        assert_eq!(count(0.25), 5);
        assert_eq!(count(0.19), 4);
        assert_eq!(count(0.0), 2);
    }
}
