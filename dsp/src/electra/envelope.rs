//! Electra X's envelope: attack, hold, decay, sustain, and release, each stage a curve its shape
//! bends, measured from Electra itself (docs/electra.md, section 5.2).
//!
//! The attack rises from where the envelope is to full in its time, as 1 - (1 - t)^k of the way,
//! t the share of the time gone: straight at shape 0, bowed up at shape 1 with k = 2^(1.07 shape),
//! 2.1. The decay falls to the sustain, and the release from where it is to nothing, as
//! (e^(-a t) - e^(-a)) / (1 - e^(-a)) of the way left, a from FALLS by the shape: straight at 0,
//! and at 1 a fall of 55 dB by 0.9 of the time, within 1 dB of Electra's through it at five shapes
//! and two times (E:/pypy/electra-work/env1.py). Each ends at its time exactly. The sustain is an
//! amplitude.

/// The decay's and release's a at the shape 0, 1/4, ... 1 (fitted).
const FALLS: [f32; 5] = [0.0, 1.277, 2.578, 4.159, 6.391];

/// The share of the way left at `t` of a fall of `a`.
fn fall(a: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if a < 1e-3 {
        return 1.0 - t;
    }
    let end = libm::expf(-a);
    (libm::expf(-a * t) - end) / (1.0 - end)
}

/// a by the shape.
fn falls(shape: f32) -> f32 {
    let at = shape.clamp(0.0, 1.0) * 4.0;
    let k = (at as usize).min(3);
    FALLS[k] + (FALLS[k + 1] - FALLS[k]) * (at - k as f32)
}

/// An envelope's controls: times in seconds, sustain 0 to 1, shape 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    pub sustain: f32,
    pub release: f32,
    pub shape: f32,
}

impl Default for Controls {
    /// Electra's volume envelope as Init Wavetable has it: no attack, a decay of 1.1 s to a
    /// sustain of 0.38, a release of 0.95 s, shape 7 of 9.
    fn default() -> Self {
        Self { attack: 0.0, hold: 0.0, decay: 1.1, sustain: 0.38, release: 0.95, shape: 0.765 }
    }
}

/// Electra's time law: a control from 0 to 1 as seconds, 0 to 21.1 (fitted to what Electra shows
/// across the range, within the 2 figures it shows, docs/electra.md, section 5.2).
pub fn seconds(control: f32) -> f32 {
    0.001_049 * (libm::expf(9.911 * control.clamp(0.0, 1.0)) - 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Idle,
    Attack,
    Hold,
    Decay,
    Sustain,
    Release,
}

/// One voice's envelope.
#[derive(Clone, Debug)]
pub struct ElectraEnvelope {
    rate: f32,
    stage: Stage,
    /// The share of the stage gone, 0 to 1.
    gone: f32,
    /// Where the stage began.
    from: f32,
    level: f32,
}

impl ElectraEnvelope {
    pub fn new(rate: f64) -> Self {
        Self { rate: rate as f32, stage: Stage::Idle, gone: 0.0, from: 0.0, level: 0.0 }
    }

    /// The key down: the attack from where it is.
    pub fn attack(&mut self) {
        self.stage = Stage::Attack;
        self.gone = 0.0;
        self.from = self.level;
    }

    /// The key up: the release from where it is.
    pub fn release(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
            self.gone = 0.0;
            self.from = self.level;
        }
    }

    pub fn idle(&self) -> bool {
        self.stage == Stage::Idle
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    /// Moves the share of a stage on by one sample of a stage `time` long; true where it ends.
    fn step(&mut self, time: f32) -> bool {
        let samples = time * self.rate;
        if samples <= 1.0 {
            self.gone = 1.0;
        } else {
            self.gone += 1.0 / samples;
        }
        if self.gone >= 1.0 {
            self.gone = 1.0;
            true
        } else {
            false
        }
    }

    pub fn next(&mut self, c: &Controls) -> f32 {
        let shape = c.shape.clamp(0.0, 1.0);
        let rising = libm::exp2f(1.07 * shape);
        let falling = falls(shape);
        let sustain = c.sustain.clamp(0.0, 1.0);
        match self.stage {
            Stage::Idle => self.level = 0.0,
            Stage::Attack => {
                let done = self.step(c.attack);
                let curve = 1.0 - libm::powf(1.0 - self.gone, rising);
                self.level = self.from + (1.0 - self.from) * curve;
                if done {
                    self.level = 1.0;
                    (self.stage, self.gone) = (Stage::Hold, 0.0);
                }
            }
            Stage::Hold => {
                self.level = 1.0;
                if c.hold <= 0.0 || self.step(c.hold) {
                    (self.stage, self.gone) = (Stage::Decay, 0.0);
                }
            }
            Stage::Decay => {
                let done = self.step(c.decay);
                self.level = sustain + (1.0 - sustain) * fall(falling, self.gone);
                if done {
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => self.level = sustain,
            Stage::Release => {
                let done = self.step(c.release);
                self.level = self.from * fall(falling, self.gone);
                if done {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn run(c: &Controls, held: f32, total: f32) -> Vec<f32> {
        let mut e = ElectraEnvelope::new(RATE);
        e.attack();
        let held = (held * RATE as f32) as usize;
        (0..(total * RATE as f32) as usize)
            .map(|n| {
                if n == held {
                    e.release();
                }
                e.next(c)
            })
            .collect()
    }

    #[test]
    fn the_time_law_is_electras_as_it_shows_it() {
        // What Electra shows at 0.5, 0.703 and 1.
        assert!((seconds(0.5) - 0.15).abs() < 0.005);
        assert!((seconds(0.703_125) - 1.1).abs() < 0.05);
        assert!((seconds(1.0) - 21.0).abs() < 0.5);
        assert_eq!(seconds(0.0), 0.0);
    }

    #[test]
    fn a_straight_attack_reaches_full_at_its_time_and_a_bowed_one_sooner_on_the_way() {
        let c = Controls { attack: 0.4, hold: 0.0, decay: 1.0, sustain: 1.0, release: 0.1, shape: 0.0 };
        let level = run(&c, 2.0, 1.0);
        let at = |t: f32| level[(t * RATE as f32) as usize];
        assert!((at(0.2) - 0.5).abs() < 0.01, "{}", at(0.2));
        assert!((at(0.401) - 1.0).abs() < 1e-3);
        // Shape 1, as measured: 0.767 at half the time, 0.46 at a quarter.
        let bowed = run(&Controls { shape: 1.0, ..c }, 2.0, 1.0);
        assert!((bowed[(0.2 * RATE) as usize] - 0.767).abs() < 0.01);
        assert!((bowed[(0.1 * RATE) as usize] - 0.46).abs() < 0.02);
    }

    #[test]
    fn decay_falls_to_the_sustain_and_release_to_nothing_in_their_times() {
        let c = Controls { attack: 0.0, hold: 0.1, decay: 0.4, sustain: 0.25, release: 0.4, shape: 0.5 };
        let level = run(&c, 1.0, 1.5);
        let at = |t: f32| level[(t * RATE as f32) as usize];
        assert_eq!(at(0.05), 1.0, "held");
        // Half way down at shape 0.5: 0.208 of the way left, as measured.
        assert!((at(0.3) - (0.25 + 0.75 * 0.208)).abs() < 0.02, "{}", at(0.3));
        assert!((at(0.8) - 0.25).abs() < 1e-4);
        assert!((at(1.2) - 0.25 * 0.208).abs() < 0.01, "{}", at(1.2));
        assert_eq!(at(1.45), 0.0);
        // Shape 1, as measured: 0.272 left at a fifth of the time, 0.042 at half, 0.010 at 0.7.
        let steep = run(&Controls { shape: 1.0, sustain: 0.0, ..c }, 2.0, 1.0);
        let at = |t: f32| steep[((0.1 + t * 0.4) * RATE as f32) as usize];
        assert!((at(0.2) - 0.272).abs() < 0.03 && (at(0.5) - 0.042).abs() < 0.005 && (at(0.7) - 0.010).abs() < 0.004, "{} {} {}", at(0.2), at(0.5), at(0.7));
    }
}
