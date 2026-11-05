//! Surge XT's envelope, ported from Surge's ADSRModulationSource.h (GPL-3.0-or-later; CREDITS.md,
//! section 1): attack, decay, sustain, release, worked out once a block of 32 samples.
//!
//! Its times are Surge's: log2 of seconds, set from -8 to 5 but taken as they come, modulated past
//! either end, as Surge's envelope reads them; only the digital mode's stage rate holds the time
//! to -16 to 16, as Surge's table of rates runs, where a stage is far under a block or most of a
//! day. An attack within 0.01 of -8, or
//! modulated below it, is none.
//!
//! **Digital** (Surge's default) moves a phase by `rate = 32 / (rate * 2^time)` a block, the
//! blocks in the stage's time, and gives it through a curve:
//!
//! * attack: the phase rises from 0 to 1, given as sqrt(phase) (convex), phase (linear), or
//!   phase^2 (concave);
//! * decay: the phase falls towards the sustain by `rate` a block in the curve's own terms
//!   (linear: in the phase; quadratic: in its square root; cubic: in its cube root), so that the
//!   fall is a straight line, a parabola, or a cubic;
//! * release: the phase falls from 1 by `rate` a block, given as phase^(1 + shape) times where the
//!   release began; with the release frozen, the level holds where it was until the phase runs
//!   out, then stops.
//!
//! **Analog** charges a capacitor towards 1.5 V through the attack's coefficient until it passes
//! 1 V, then discharges it towards the sustain squared through the decay's while the gate is open,
//! and towards 0 through the release's once it closes; each coefficient 2^min(0, c - time), where
//! c = 2 - log2(rate / 32). (Surge has a corrected analog mode it never turns on; this is the one
//! it plays.)
//!
//! Surge's voice moves its gain in a line across each block, from the envelope's last value to
//! its new one; [`SurgeEnvelope::next`] gives the envelope so.

use super::BLOCK;

/// The shortest and longest times a stored time is set to, in log2 of seconds; modulation goes
/// past them.
pub const SHORTEST: f32 = -8.0;
pub const LONGEST: f32 = 5.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Attack,
    Decay,
    Release,
    Idle,
}

/// The controls, in Surge's units, taken once a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Log2 of seconds.
    pub attack: f32,
    pub decay: f32,
    /// From 0 to 1.
    pub sustain: f32,
    pub release: f32,
}

impl Default for Controls {
    /// Surge's amp envelope's defaults: no attack, a decay of a quarter of a second, full sustain,
    /// a release of a thirty-second.
    fn default() -> Self {
        Self { attack: SHORTEST, decay: -2.0, sustain: 1.0, release: -5.0 }
    }
}

impl Controls {
    fn finite(self) -> Self {
        let d = Self::default();
        let pick = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            attack: pick(self.attack, d.attack),
            decay: pick(self.decay, d.decay),
            sustain: pick(self.sustain, d.sustain),
            release: pick(self.release, d.release),
        }
    }
}

/// What is set and not moved: the curves and the mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    /// 0 convex, 1 linear, 2 concave.
    pub attack_shape: usize,
    /// 0 linear, 1 quadratic, 2 cubic.
    pub decay_shape: usize,
    pub release_shape: usize,
    pub analog: bool,
    /// Surge's "freeze release at sustain level".
    pub frozen_release: bool,
}

impl Default for Setup {
    /// Surge's defaults: a linear attack and decay, a cubic release, digital.
    fn default() -> Self {
        Self { attack_shape: 1, decay_shape: 1, release_shape: 2, analog: false, frozen_release: false }
    }
}

/// One of Surge's envelopes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeEnvelope {
    setup: Setup,
    /// The host's rate.
    rate: f32,
    stage: Stage,
    idle_blocks: u32,
    phase: f32,
    output: f32,
    scalestage: f32,
    v_c1: f32,
    v_c1_delayed: f32,
    discharge: bool,
    ungate_hold: f32,
    /// The value the last block reached, the line's start, and where in the block the next
    /// sample is.
    from: f32,
    at: usize,
}

impl SurgeEnvelope {
    pub fn new(setup: Setup, rate: f64) -> Self {
        Self {
            setup,
            rate: rate as f32,
            stage: Stage::Idle,
            idle_blocks: 1,
            phase: 0.0,
            output: 0.0,
            scalestage: 1.0,
            v_c1: 0.0,
            v_c1_delayed: 0.0,
            discharge: false,
            ungate_hold: 0.0,
            from: 0.0,
            at: 0,
        }
    }

    /// The stage's phase steps a block, Surge's `envelope_rate_linear_nowrap`.
    fn rate_of(&self, time: f32) -> f32 {
        let time = time.clamp(-16.0, 15.9);
        BLOCK as f32 / (self.rate * libm::exp2f(time))
    }

    /// A note begins it, from `start`, as Surge's `attackFrom`; the next sample begins a block.
    pub fn attack(&mut self, start: f32, controls: Controls) {
        let controls = controls.finite();
        self.phase = 0.0;
        self.output = 0.0;
        self.idle_blocks = 0;
        self.scalestage = 1.0;
        if start > 0.0 {
            self.output = start;
            self.phase = match self.setup.attack_shape {
                0 => start * start,
                1 => start,
                _ => start.sqrt(),
            };
        }
        self.v_c1 = start;
        self.v_c1_delayed = start;
        self.discharge = false;
        self.ungate_hold = 0.0;
        self.stage = Stage::Attack;
        if controls.attack - SHORTEST < 0.01 {
            self.stage = Stage::Decay;
            self.output = 1.0;
            self.phase = 1.0;
        }
        self.at = 0;
    }

    /// Begun again from `start` where it has not yet been released, as Surge's `retriggerFrom`
    /// does for a step sequencer's or an MSEG's trigger; released or idle, left as it is.
    pub fn retrigger(&mut self, start: f32, controls: Controls) {
        if matches!(self.stage, Stage::Attack | Stage::Decay) {
            self.attack(start, controls);
        }
    }

    /// Where it is, as Surge's `get_output` reads it: the value the last block worked out.
    pub fn level(&self) -> f32 {
        self.output
    }

    /// The gate closes: Surge's `release`.
    pub fn release(&mut self) {
        if matches!(self.stage, Stage::Attack | Stage::Decay) {
            self.scalestage = self.output;
            self.phase = 1.0;
            self.stage = Stage::Release;
        }
    }

    /// Whether it has finished.
    pub fn idle(&self) -> bool {
        self.stage == Stage::Idle && self.idle_blocks > 0
    }

    /// Whether the next sample begins a block.
    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The block begins: Surge's `process_block`.
    pub fn begin_block(&mut self, controls: Controls) {
        let c = controls.finite();
        self.from = self.output;
        if self.setup.analog {
            self.analog(c);
        } else {
            self.digital(c);
        }
    }

    fn analog(&mut self, c: Controls) {
        const V_CC: f32 = 1.5;
        let gate = matches!(self.stage, Stage::Attack | Stage::Decay);
        let v_gate = if gate { V_CC } else { 0.0 };
        self.discharge = (self.v_c1_delayed > 1.0 || self.discharge) && gate;
        self.v_c1_delayed = self.v_c1;
        let s = c.sustain.clamp(0.0, 1.0);
        let s = s * s;
        let v_attack = if self.discharge { 0.0 } else { v_gate };
        let v_decay = if self.discharge { s } else { V_CC };
        let v_release = v_gate;
        let diff_a = (v_attack - self.v_c1).max(0.0);
        let kernel = v_decay - self.v_c1;
        let diff_d = if self.discharge && gate { kernel } else { kernel.min(0.0) };
        let diff_r = (v_release - self.v_c1).min(0.0);
        let offset = 2.0 - libm::log2f(self.rate / BLOCK as f32);
        let coef = |time: f32| libm::exp2f((offset - time).min(0.0));
        self.v_c1 += diff_a * coef(c.attack);
        self.v_c1 += diff_d * coef(c.decay);
        self.v_c1 += diff_r * coef(c.release);
        self.output = self.v_c1;
        if gate {
            self.ungate_hold = self.output;
        } else if self.setup.frozen_release {
            self.output = self.ungate_hold;
        }
        if !gate && !self.discharge && self.v_c1 < 1e-6 {
            self.stage = Stage::Idle;
            self.output = 0.0;
            self.idle_blocks += 1;
        }
    }

    fn digital(&mut self, c: Controls) {
        match self.stage {
            Stage::Attack => {
                self.phase += self.rate_of(c.attack);
                if self.phase >= 1.0 {
                    self.phase = 1.0;
                    self.stage = Stage::Decay;
                }
                self.output = match self.setup.attack_shape {
                    0 => self.phase.sqrt(),
                    1 => self.phase,
                    _ => self.phase * self.phase,
                };
            }
            Stage::Decay => {
                let rate = self.rate_of(c.decay);
                let phase = self.phase;
                let (mut lo, hi) = match self.setup.decay_shape {
                    1 => {
                        let sx = phase.max(0.0).sqrt();
                        (phase - 2.0 * sx * rate + rate * rate, phase + 2.0 * sx * rate + rate * rate)
                    }
                    2 => {
                        let sx = libm::powf(phase.max(0.0), 0.333_333_3);
                        (
                            phase - 3.0 * sx * sx * rate + 3.0 * sx * rate * rate - rate * rate * rate,
                            phase + 3.0 * sx * sx * rate + 3.0 * sx * rate * rate + rate * rate * rate,
                        )
                    }
                    _ => (phase - rate, phase + rate),
                };
                if self.setup.decay_shape == 1 {
                    // Surge's bounds against bouncing off a low sustain.
                    if (c.sustain < 1e-3 && phase < 1e-4) || (c.sustain == 0.0 && c.decay < -7.0) {
                        lo = 0.0;
                    }
                    if rate > 1.0 && lo > c.sustain {
                        lo = c.sustain;
                    }
                }
                // Surge's limit_range, as it has it: the larger of lo and the smaller of hi.
                self.phase = c.sustain.min(hi).max(lo);
                self.output = self.phase;
            }
            Stage::Release => {
                self.phase -= self.rate_of(c.release);
                if !self.setup.frozen_release {
                    let mut output = self.phase;
                    for _ in 0..self.setup.release_shape {
                        output *= self.phase;
                    }
                    self.output = output * self.scalestage;
                }
                if self.phase < 0.0 {
                    self.stage = Stage::Idle;
                    self.output = 0.0;
                }
            }
            Stage::Idle => self.idle_blocks += 1,
        }
        self.output = self.output.clamp(0.0, 1.0);
    }

    /// The next sample: the line from the last block's value to this one's, reaching it on the
    /// block's last sample.
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.at += 1;
        let value = self.from + (self.output - self.from) * (self.at as f32 / BLOCK as f32);
        if self.at == BLOCK {
            self.at = 0;
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// Runs an envelope held for `held` samples, then released, for `n` samples in all.
    fn run(setup: Setup, controls: Controls, held: usize, n: usize) -> Vec<f32> {
        let mut env = SurgeEnvelope::new(setup, RATE);
        env.attack(0.0, controls);
        (0..n)
            .map(|k| {
                if env.at_block_start() {
                    if k >= held {
                        env.release();
                    }
                    env.begin_block(controls);
                }
                env.next()
            })
            .collect()
    }

    fn seconds(s: f32) -> f32 {
        libm::log2f(s)
    }

    /// A retrigger in the decay begins the attack again from where it is asked to; released, it
    /// is left to fall, as Surge's retriggerFrom leaves an envelope past its decay.
    #[test]
    fn a_retrigger_begins_it_again_until_released() {
        let controls = Controls { attack: seconds(0.1), decay: seconds(0.1), sustain: 0.2, ..Controls::default() };
        let mut env = SurgeEnvelope::new(Setup::default(), RATE);
        env.attack(0.0, controls);
        let mut last = 0.0;
        for _ in 0..24_000 {
            if env.at_block_start() {
                env.begin_block(controls);
            }
            last = env.next();
        }
        assert!((last - 0.2).abs() < 0.01, "{last}");
        env.retrigger(0.0, controls);
        env.begin_block(controls);
        assert!(env.next() < 0.05, "from nothing it starts at the bottom");
        env.release();
        let falling = env.level();
        env.retrigger(0.0, controls);
        assert_eq!(env.level(), falling, "released, a retrigger leaves it");
    }

    /// A linear attack of half a second reaches 1 in half a second, halfway at a quarter.
    #[test]
    fn a_linear_attack_takes_its_time() {
        let controls = Controls { attack: seconds(0.5), sustain: 1.0, ..Controls::default() };
        let made = run(Setup::default(), controls, 96_000, 48_000);
        assert!((made[12_000] - 0.5).abs() < 0.01, "{}", made[12_000]);
        assert!(made[24_032] > 0.999);
    }

    /// The decay falls to the sustain, in a time that is the whole fall from 1 to 0 in the curve's
    /// own terms: so a quadratic or cubic decay reaches a sustain of 0.3 sooner than a linear one.
    #[test]
    fn the_decay_reaches_the_sustain() {
        for shape in 0..3 {
            let setup = Setup { decay_shape: shape, ..Setup::default() };
            let controls = Controls { decay: seconds(0.25), sustain: 0.3, ..Controls::default() };
            let made = run(setup, controls, 96_000, 24_000);
            assert!((made[20_000] - 0.3).abs() < 1e-4, "shape {shape}: {}", made[20_000]);
            assert!(made[2_000] > 0.4 && made[2_000] < 1.0, "shape {shape}: {}", made[2_000]);
        }
    }

    /// The release falls from where it was to nothing in its time, and the envelope goes idle.
    #[test]
    fn the_release_ends_in_its_time() {
        let controls = Controls { release: seconds(0.5), ..Controls::default() };
        let mut env = SurgeEnvelope::new(Setup::default(), RATE);
        env.attack(0.0, controls);
        let mut made = Vec::new();
        for k in 0..72_000 {
            if env.at_block_start() {
                if k >= 4_800 {
                    env.release();
                }
                env.begin_block(controls);
            }
            made.push(env.next());
        }
        // Cubic: at half the release, (1/2)^3.
        assert!((made[4_800 + 12_000] - 0.125).abs() < 0.01, "{}", made[16_800]);
        assert!(made[4_800 + 24_100] == 0.0);
        assert!(env.idle());
    }

    /// The analog envelope rises, settles at the sustain squared, and falls away when released.
    #[test]
    fn the_analog_envelope_charges_and_discharges() {
        let setup = Setup { analog: true, ..Setup::default() };
        let controls = Controls { attack: seconds(0.05), decay: seconds(0.1), sustain: 0.5, release: seconds(0.1) };
        let made = run(setup, controls, 48_000, 96_000);
        let peak = made[..12_000].iter().cloned().fold(0.0, f32::max);
        assert!(peak > 0.95, "{peak}");
        assert!((made[47_000] - 0.25).abs() < 0.01, "{}", made[47_000]);
        assert!(made[95_000] < 1e-3);
    }

    /// Frozen, the release holds the level until its time runs out.
    #[test]
    fn a_frozen_release_holds() {
        let setup = Setup { frozen_release: true, ..Setup::default() };
        let controls = Controls { sustain: 0.6, release: seconds(0.5), ..Controls::default() };
        let made = run(setup, controls, 24_000, 72_000);
        assert!((made[30_000] - 0.6).abs() < 1e-4);
        assert_eq!(made[60_000], 0.0);
    }
}
