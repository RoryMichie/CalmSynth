//! Surge XT's LFO, ported from Surge's LFOModulationSource.cpp/.h, with its correlated noise and
//! interpolators from sst-basic-blocks (CorrelatedNoise.h, Interpolators.h) and its sine from
//! sst-waveshapers' table (WaveshaperTables.h) as SurgeStorage's `lookup_waveshape_warp` reads it.
//!
//! One LFO is worked out once a block of 32 samples, as Surge works out every modulator: its phase
//! moves on by the rate's share of the block, its own DAHDSR envelope moves on a stage, and its
//! shape gives one value, which is then multiplied by the envelope and the amplitude. It gives
//! three values, as Surge's LFO has three outputs: the LFO, its raw wave, and its envelope; and two
//! flags, the step sequencer's and the MSEG's retriggers of the filter and amp envelopes.
//!
//! ```text
//! each block:
//!   phase += 32 / sample rate * hertz * ratemult       (Surge's envelope_rate table)
//!   envelope: delay -> attack (0 to 1) -> hold (1) -> decay (to sustain) -> held; release to 0,
//!             each stage's phase moving 32 / (sample rate * seconds) a block, straight lines
//!   phase past 1: wrap; new noise or S&H value; next step of the sequence
//!   wave = the shape at the phase, bent by the deform as its deform type says
//!   unipolar: wave = (wave + 1) / 2 (a step sequencer's negative steps held at 0)
//!   LFO = envelope * amplitude * wave;  raw = wave;  envelope = envelope
//! ```
//!
//! The shapes and their deforms are Surge's: sine, triangle, and saw bent by `bend1` (type 1, a
//! parabola applied twice), `bend2` (type 2, the phase pushed by a sine), or `bend3` (type 3, the
//! same about a quarter cycle, rescaled); the square's deform is its width; noise is correlated
//! noise read by a cubic through four values, the deform its correlation; sample and hold the same
//! noise held a cycle (type 1), or glided between values (type 2); the envelope its own DAHDSR
//! curved by a mix (type 1), a power (type 2), or noise and quantising (type 3); the step
//! sequencer's 16 steps glided or stepped by the deform (type 1), or by Shortcircuit XT's shape
//! (type 2), the phase its shuffle; and the MSEG, Surge's own (mseg.rs). The trigger modes are
//! Surge's: freerun from where the host's song is, keytrigger from the phase, and random.
//!
//! Where it differs from Surge:
//!
//! * The formula shape is Lua in Surge (FormulaModulationHelper.cpp) and is not ported: it gives
//!   0, its envelope and outputs at rest.
//! * Random values come from xorshift streams of the LFO's own ([`Random`]), seeded by whoever
//!   makes it, where Surge draws from `std::default_random_engine` and its storage's generator;
//!   noise, S&H, and random starts wander as Surge's do without being the same wander.
//! * Surge's envelope rate table is read exactly as Surge reads it, but held within the table: a
//!   rate or time modulated beyond 2^16 either way is held there, where Surge's reading
//!   extrapolates past its last entry.
//! * Surge's `rsqrt_ss` approximation in its correlated noise is an exact 1 / sqrt here.
//! * Surge's tempo-synced rate skips the table and is exact; here the rate is the module's, in
//!   hertz, multiplied by the host's pace before it arrives, and always read through the table,
//!   which differs from exact by at most a few parts in ten thousand.
//! * Surge's retrigger "from last" envelope mode is never set in Surge and is left out.
//!
//! Tested below: each shape's wave at known phases and deforms against Surge's formulas, the
//! envelope's stages and their timing, the trigger modes, the step sequencer's steps, loop,
//! shuffle, and triggers, and the MSEG played as the LFO plays it.

use super::BLOCK;
use super::common::Random;
use super::mseg::{EditMode, EvaluatorState, Mseg};

/// The step sequencer's steps.
pub const STEPS: usize = 16;

/// The shortest envelope time, Surge's 2^-8 seconds, shown as 0: a delay, attack, or hold at it
/// is skipped.
pub const SHORTEST_TIME: f32 = 1.0 / 256.0;

/// The release at which the envelope never releases, Surge's 2^5 seconds, shown as "Forever".
pub const FOREVER: f32 = 32.0;

/// The ten shapes, in Surge's order (`lfo_type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Sine,
    Triangle,
    Square,
    Ramp,
    Noise,
    SampleAndHold,
    Envelope,
    StepSequencer,
    Mseg,
    Formula,
}

impl Shape {
    pub const ALL: [Self; 10] = [
        Self::Sine,
        Self::Triangle,
        Self::Square,
        Self::Ramp,
        Self::Noise,
        Self::SampleAndHold,
        Self::Envelope,
        Self::StepSequencer,
        Self::Mseg,
        Self::Formula,
    ];

    /// How many deform types it has, Surge's `lt_num_deforms`: none where the deform has one
    /// meaning.
    pub fn deform_types(self) -> usize {
        match self {
            Self::Sine | Self::Triangle | Self::Ramp | Self::Envelope => 3,
            Self::SampleAndHold | Self::StepSequencer => 2,
            _ => 0,
        }
    }
}

/// How an attack sets the phase (`lfo_trigger_mode`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrigMode {
    /// From where the host's song is, so every voice and every note is in step.
    Freerun,
    /// From the phase, at every attack.
    Keytrigger,
    /// From a random phase (and a random step).
    Random,
}

/// The deform's type, Surge's `deform_type` of the deform parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeformType {
    One,
    Two,
    Three,
}

/// What does not move while the LFO plays: its shape and switches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub shape: Shape,
    pub trigmode: TrigMode,
    pub unipolar: bool,
    pub deform: DeformType,
    /// Surge's rate deactivated: the phase stands still, set by the phase parameter.
    pub rate_off: bool,
    /// Surge's delay deactivated: no envelope, as if it were always 1.
    pub envelope_off: bool,
    /// Surge's "extra outputs scaled by amplitude": the raw wave and envelope outputs times it.
    pub scaled_extras: bool,
}

impl Default for Setup {
    /// Surge's new LFO: a sine, keytriggered, bipolar.
    fn default() -> Self {
        Self {
            shape: Shape::Sine,
            trigmode: TrigMode::Keytrigger,
            unipolar: false,
            deform: DeformType::One,
            rate_off: false,
            envelope_off: false,
            scaled_extras: false,
        }
    }
}

/// What the LFO hears once a block, in natural units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Hertz: Surge's rate is its base-2 logarithm.
    pub rate: f32,
    /// Surge's phase parameter, 0 to 1 (held within 0 to 359/360 for the waves).
    pub phase: f32,
    /// The step sequencer's shuffle, -1 to 1: Surge's phase parameter as its extended value
    /// gives it.
    pub shuffle: f32,
    /// Surge's amplitude, its extended value: -1 to 1, held within -3 to 3.
    pub amplitude: f32,
    /// -1 to 1.
    pub deform: f32,
    /// Seconds: Surge's times are their base-2 logarithms, [`SHORTEST_TIME`] being its 0.
    pub delay: f32,
    pub attack: f32,
    pub hold: f32,
    pub decay: f32,
    /// 0 to 1.
    pub sustain: f32,
    /// Seconds, [`FOREVER`] or more never releasing.
    pub release: f32,
}

impl Default for Controls {
    /// Surge's defaults: 1 Hz, phase 0, amplitude 1, no delay, attack, or hold, a decay of 1 s to
    /// a sustain of 1, and a release of forever.
    fn default() -> Self {
        Self {
            rate: 1.0,
            phase: 0.0,
            shuffle: 0.0,
            amplitude: 1.0,
            deform: 0.0,
            delay: 0.0,
            attack: 0.0,
            hold: 0.0,
            decay: 1.0,
            sustain: 1.0,
            release: FOREVER,
        }
    }
}

impl Controls {
    /// Each control a finite number, its rest where it is not.
    pub fn finite(self) -> Self {
        let rest = Self::default();
        let f = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
        Self {
            rate: f(self.rate, rest.rate),
            phase: f(self.phase, rest.phase),
            shuffle: f(self.shuffle, rest.shuffle),
            amplitude: f(self.amplitude, rest.amplitude),
            deform: f(self.deform, rest.deform),
            delay: f(self.delay, rest.delay),
            attack: f(self.attack, rest.attack),
            hold: f(self.hold, rest.hold),
            decay: f(self.decay, rest.decay),
            sustain: f(self.sustain, rest.sustain),
            release: f(self.release, rest.release),
        }
    }
}

/// The step sequencer's data, Surge's `StepSequencerStorage`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepSequence {
    pub steps: [f32; STEPS],
    /// The loop's first and last steps, from 0.
    pub loop_start: i32,
    pub loop_end: i32,
    /// Bit k retriggers both envelopes at step k, bit 16 + k the filter envelope, bit 32 + k
    /// the amp envelope.
    pub trigmask: u64,
}

impl Default for StepSequence {
    fn default() -> Self {
        Self { steps: [0.0; STEPS], loop_start: 0, loop_end: 15, trigmask: 0 }
    }
}

/// What one block gives.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Block {
    /// Surge's output 0: the wave times the envelope and amplitude.
    pub lfo: f32,
    /// Output 1, the raw wave (times the envelope for the envelope shape).
    pub raw: f32,
    /// Output 2, the envelope.
    pub envelope: f32,
    pub retrigger_feg: bool,
    pub retrigger_aeg: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnvState {
    Delay,
    Attack,
    Hold,
    Decay,
    Release,
    MsegRelease,
    Stuck,
}

/// One LFO, Surge's `LFOModulationSource`.
#[derive(Clone, Debug)]
pub struct Lfo {
    setup: Setup,
    sample_rate: f64,
    phase: f32,
    target: f32,
    noised1: f32,
    env_phase: f32,
    prior_phase: f32,
    unwrapped: i32,
    prior_step: i32,
    ratemult: f32,
    env_releasestart: f32,
    iout: f32,
    wf_history: [f32; 4],
    step: i32,
    shuffle_id: i32,
    env_val: f32,
    env_state: EnvState,
    phase_initialized: bool,
    ever_attacked: bool,
    /// Surge's storage's generator, for random starts, and the LFO's own, for its noise.
    storage_random: Random,
    noise_random: Random,
    pub mseg_state: EvaluatorState,
}

/// Surge's `envelope_rate_linear_nowrap(x)`: the share of a stage a block moves through, for a
/// stage of 2^x seconds, read between the entries of Surge's table as Surge reads it.
pub fn envelope_rate(x: f32, sample_rate: f64) -> f32 {
    let x = x * 16.0 + 256.0;
    let x = if x.is_finite() { x.clamp(0.0, 511.0) } else { 0.0 };
    let e = (x as i32).clamp(0, 0x1ff - 1);
    let a = x - e as f32;
    let entry = |i: i32| -> f32 {
        let k = 2.0 * sample_rate * libm::pow(2.0, (f64::from(i) - 256.0) / 16.0) / (2 * BLOCK) as f64;
        (1.0 / k) as f32
    };
    (1.0 - a) * entry(e) + a * entry(e + 1)
}

/// The base-2 logarithm of a time in seconds, as Surge holds its times.
#[inline]
fn log_time(seconds: f32) -> f32 {
    libm::log2f(seconds.max(1e-9))
}

/// Whether a time is Surge's 0, at which its stage is skipped.
#[inline]
fn shortest(seconds: f32) -> bool {
    seconds <= SHORTEST_TIME
}

/// sst-waveshapers' sine table as SurgeStorage's `lookup_waveshape_warp` reads it: 1024 entries
/// of sin((i - 512) pi / 512), between which it goes in straight lines, 256 entries a unit of x.
fn sine_warp(x: f32) -> f32 {
    let x = x * 256.0 + 512.0;
    let e = x as i32;
    let a = x - e as f32;
    let entry = |i: i32| libm::sin(f64::from((i & 0x3ff) - 512) * std::f64::consts::PI / 512.0) as f32;
    (1.0 - a) * entry(e) + a * entry(e + 1)
}

/// sst-basic-blocks' `correlated_noise_o2mk2`: a second-order filtered noise whose correlation
/// runs from -1 (each value away from the last) through 0 (white) to 1 (slow), kept at the same
/// level.
fn correlated_noise(lastval: &mut f32, lastval2: &mut f32, correlation: f32, rand11: f32) -> f32 {
    let mut wfabs = correlation.abs() * 0.8;
    wfabs = 2.0 * wfabs - wfabs * wfabs;
    let wf = if correlation > 0.0 { wfabs } else { -wfabs };
    let m = 1.0 / libm::sqrtf(1.0 - wfabs);
    *lastval2 = rand11 * (1.0 - wfabs) - wf * *lastval2;
    *lastval = *lastval2 * (1.0 - wfabs) - wf * *lastval;
    *lastval * m
}

/// sst-basic-blocks' `cubic_ipol`.
fn cubic_ipol(y0: f32, y1: f32, y2: f32, y3: f32, mu: f32) -> f32 {
    let mu2 = mu * mu;
    let a0 = y3 - y2 - y0 + y1;
    let a1 = y0 - y1 - a0;
    let a2 = y2 - y0;
    a0 * mu * mu2 + a1 * mu2 + a2 * mu + y1
}

/// sst-basic-blocks' `quad_bspline`.
fn quad_bspline(y0: f32, y1: f32, y2: f32, mu: f32) -> f32 {
    0.5 * (y2 * (mu * mu) + y1 * (-2.0 * mu * mu + 2.0 * mu + 1.0) + y0 * (mu * mu - 2.0 * mu + 1.0))
}

impl Lfo {
    /// A new LFO, as Surge's `assign` leaves one: its envelope done, so that one never attacked
    /// gives nothing unless its envelope is off.
    pub fn new(setup: Setup, sample_rate: f64, seed: u64) -> Self {
        let mut lfo = Self {
            setup,
            sample_rate,
            phase: 0.0,
            target: 0.0,
            noised1: 0.0,
            env_phase: 0.0,
            prior_phase: -1000.0,
            unwrapped: 0,
            prior_step: -1,
            ratemult: 1.0,
            env_releasestart: 0.0,
            iout: 0.0,
            wf_history: [0.0; 4],
            step: 0,
            shuffle_id: 0,
            env_val: 0.0,
            env_state: EnvState::Stuck,
            phase_initialized: false,
            ever_attacked: false,
            storage_random: Random::new(seed),
            noise_random: Random::new(seed ^ 0x5EED_0F_A0_15E),
            mseg_state: EvaluatorState::new(seed ^ 0x0D0_15E_A5E),
        };
        lfo.assign();
        lfo
    }

    /// As Surge's `assign` leaves it, its random streams going on: what a new voice is.
    pub fn assign(&mut self) {
        let (storage, noise, mut mseg) = (self.storage_random, self.noise_random, self.mseg_state);
        mseg.reset();
        *self = Self {
            setup: self.setup,
            sample_rate: self.sample_rate,
            phase: 0.0,
            target: 0.0,
            noised1: 0.0,
            env_phase: 0.0,
            prior_phase: -1000.0,
            unwrapped: 0,
            prior_step: -1,
            ratemult: 1.0,
            env_releasestart: 0.0,
            iout: 0.0,
            wf_history: [0.0; 4],
            step: 0,
            shuffle_id: 0,
            env_val: 0.0,
            env_state: EnvState::Stuck,
            phase_initialized: false,
            ever_attacked: false,
            storage_random: storage,
            noise_random: noise,
            mseg_state: mseg,
        };
    }

    pub fn setup(&self) -> Setup {
        self.setup
    }

    /// The phase within the cycle, and the whole cycles before it.
    pub fn phase(&self) -> (i32, f32) {
        (self.unwrapped, self.phase)
    }

    #[inline]
    fn urng(&mut self) -> f32 {
        self.noise_random.unit() * 2.0 - 1.0
    }

    #[inline]
    fn noise(&mut self, correlation: f32) -> f32 {
        let r = self.urng();
        correlated_noise(&mut self.target, &mut self.noised1, correlation, r)
    }

    /// Surge's `startPhaseClamped`: the phase parameter, held short of a whole cycle for the
    /// waves and as it is for the shapes that read it otherwise.
    fn start_phase_clamped(&self, c: &Controls) -> f32 {
        match self.setup.shape {
            Shape::StepSequencer | Shape::Formula | Shape::Envelope | Shape::Mseg => c.phase,
            _ => c.phase.clamp(0.0, 1.0 - 1.0 / 360.0),
        }
    }

    /// An MSEG in envelope mode longer than a cycle has its phase span its whole length.
    fn mseg_envelope_phase_adjustment(&mut self, ms: &Mseg) {
        if self.setup.shape == Shape::Mseg && ms.edit == EditMode::Envelope && ms.total_duration > 1.0 {
            let phase = f64::from(self.phase * ms.total_duration);
            let whole = libm::trunc(phase);
            self.phase = (phase - whole) as f32;
            self.unwrapped = whole as i32;
        }
    }

    fn init_phase_from_start_phase(&mut self, c: &Controls, ms: &Mseg) {
        self.phase = self.start_phase_clamped(c);
        self.phase_initialized = true;
        if self.setup.shape == Shape::Triangle && self.setup.rate_off && !self.setup.unipolar {
            self.phase += 0.25;
        }
        self.phase = wrapped(self.phase);
        self.unwrapped = 0;
        self.mseg_envelope_phase_adjustment(ms);
    }

    /// The envelope's first stage that is not skipped.
    fn first_stage(&mut self, c: &Controls) {
        self.env_state = EnvState::Delay;
        if shortest(c.delay) {
            self.env_state = EnvState::Attack;
            if shortest(c.attack) {
                self.env_state = EnvState::Hold;
                self.env_val = 1.0;
                if shortest(c.hold) {
                    self.env_state = EnvState::Decay;
                }
            }
        }
    }

    fn wrap_step(&mut self, ss: &StepSequence) {
        if ss.loop_end >= ss.loop_start {
            if self.step > ss.loop_end {
                self.step = ss.loop_start;
            }
        } else if self.step >= ss.loop_start {
            self.step = ss.loop_end + 1;
        }
    }

    fn shuffle(&mut self, c: &Controls) {
        let shuffle = c.shuffle.clamp(-1.99, 1.99);
        self.shuffle_id = (self.shuffle_id + 1) & 1;
        self.ratemult = if self.shuffle_id != 0 { 1.0 / (1.0 - 0.5 * shuffle) } else { 1.0 / (1.0 + 0.5 * shuffle) };
    }

    #[inline]
    fn step_value(ss: &StepSequence, step: i32) -> f32 {
        ss.steps[(step & (STEPS as i32 - 1)) as usize]
    }

    /// Surge's `attack`: the envelope begun, the phase set by the trigger mode, and the shape
    /// readied. `song_seconds` is where the host's song is, in seconds at its tempo, for freerun.
    pub fn attack(&mut self, c: &Controls, ss: &StepSequence, ms: &Mseg, song_seconds: f64) {
        let c = &c.finite();
        self.mseg_state.reset();
        if !self.phase_initialized {
            self.init_phase_from_start_phase(c, ms);
        }
        self.env_val = 0.0;
        self.env_phase = 0.0;
        self.ratemult = 1.0;
        let first = !self.ever_attacked;
        self.ever_attacked = true;
        self.first_stage(c);
        let shape = self.setup.shape;
        let slider = wrapped(if shape == Shape::StepSequencer { 0.0 } else { self.start_phase_clamped(c) });
        match self.setup.trigmode {
            TrigMode::Keytrigger => {
                self.phase = slider;
                self.unwrapped = 0;
                self.step = 0;
                self.mseg_envelope_phase_adjustment(ms);
            }
            TrigMode::Random => {
                self.phase = self.storage_random.unit();
                self.unwrapped = 0;
                self.mseg_envelope_phase_adjustment(ms);
                self.step = if ss.loop_end == 0 {
                    0
                } else {
                    let r = (self.storage_random.unit() * 16_777_216.0) as i32;
                    (r % ss.loop_end.abs()) & (STEPS as i32 - 1)
                };
            }
            TrigMode::Freerun => {
                let mut start = slider;
                if shape == Shape::Mseg && ms.edit == EditMode::Envelope && ms.total_duration > 1.0 {
                    start *= ms.total_duration;
                }
                let seconds = if song_seconds.is_finite() { song_seconds } else { 0.0 };
                let total = (f64::from(start) + seconds * f64::from(c.rate)) as f32;
                let whole = libm::trunc(f64::from(total));
                self.phase = (f64::from(total) - whole) as f32;
                self.unwrapped = whole as i32;
                let i = whole as i32;
                self.step = i % (ss.loop_end - ss.loop_start + 1).max(1) + ss.loop_start;
            }
        }
        match shape {
            Shape::SampleAndHold => {
                if first || self.setup.trigmode != TrigMode::Freerun {
                    self.noised1 = 0.0;
                    self.target = 0.0;
                    if self.setup.deform == DeformType::Two {
                        for k in (0..4).rev() {
                            self.wf_history[k] = self.noise(0.0);
                        }
                        self.iout = self.noise(0.0);
                    } else {
                        let correlation = c.deform.clamp(-1.0, 1.0);
                        for _ in 0..3 {
                            self.iout = self.noise(correlation);
                        }
                    }
                }
            }
            Shape::StepSequencer => {
                self.wf_history[1] = Self::step_value(ss, self.step);
                self.wf_history[2] = Self::step_value(ss, self.step + STEPS as i32 - 1);
                self.wf_history[3] = Self::step_value(ss, self.step + STEPS as i32 - 2);
                self.step += 1;
                self.wrap_step(ss);
                self.shuffle(c);
                self.wf_history[0] = Self::step_value(ss, self.step);
            }
            Shape::Noise => {
                if first || self.setup.trigmode != TrigMode::Freerun {
                    let correlation = c.deform.clamp(-1.0, 1.0);
                    self.noised1 = 0.0;
                    self.target = 0.0;
                    for _ in 0..3 {
                        self.wf_history[3] = self.noise(correlation) * self.phase;
                    }
                    self.wf_history[2] = self.noise(correlation) * self.phase;
                    self.wf_history[1] = self.noise(correlation) * self.phase;
                    self.wf_history[0] = self.noise(correlation) * self.phase;
                    self.phase = 0.0;
                }
            }
            Shape::Triangle if !self.setup.unipolar => self.quarter(0.25),
            Shape::Sine if self.setup.unipolar => self.quarter(0.75),
            _ => {}
        }
    }

    /// The phase moved on so far, past a whole cycle wrapping.
    fn quarter(&mut self, by: f32) {
        self.phase += by;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.unwrapped += 1;
        }
    }

    /// Surge's `release`: the envelope released from where it is, unless its release is forever;
    /// then only an MSEG hears it, as its own release.
    pub fn release(&mut self, c: &Controls) {
        let release = if c.release.is_finite() { c.release } else { FOREVER };
        if release < FOREVER {
            self.env_releasestart = self.env_val;
            self.env_phase = 0.0;
            self.env_state = EnvState::Release;
        } else if matches!(self.setup.shape, Shape::Mseg | Shape::Formula) {
            self.env_state = EnvState::MsegRelease;
        }
    }

    /// Surge's `retriggerEnvelope`: the envelope begun again, the phase left where it is.
    pub fn retrigger_envelope(&mut self, c: &Controls) {
        self.env_phase = 0.0;
        self.first_stage(&c.finite());
    }

    /// Surge's `process_block`: one block's values.
    pub fn process_block(&mut self, c: &Controls, ss: &StepSequence, ms: &Mseg) -> Block {
        let c = &c.finite();
        let setup = self.setup;
        let shape = setup.shape;
        if !self.phase_initialized || (setup.trigmode == TrigMode::Keytrigger && setup.rate_off) {
            self.init_phase_from_start_phase(c, ms);
        }
        let mut block = Block::default();
        let frate = if setup.rate_off { 0.0 } else { envelope_rate(-libm::log2f(c.rate.max(1e-9)), self.sample_rate) };
        self.phase += frate * self.ratemult;
        if frate == 0.0 && self.phase == 0.0 && shape == Shape::StepSequencer {
            self.phase = 0.001;
        }
        if self.env_state != EnvState::Stuck && self.env_state != EnvState::MsegRelease {
            let time = match self.env_state {
                EnvState::Delay => c.delay,
                EnvState::Attack => c.attack,
                EnvState::Hold => c.hold,
                EnvState::Decay => c.decay,
                _ => c.release,
            };
            self.env_phase += envelope_rate(log_time(time), self.sample_rate);
            let sustain = c.sustain;
            if self.env_phase > 1.0 {
                match self.env_state {
                    EnvState::Delay => {
                        self.env_state = EnvState::Attack;
                        self.env_phase = 0.0;
                    }
                    EnvState::Attack => {
                        self.env_state = EnvState::Hold;
                        self.env_phase = 0.0;
                    }
                    EnvState::Hold => {
                        self.env_state = EnvState::Decay;
                        self.env_phase = 0.0;
                    }
                    EnvState::Decay => {
                        self.env_state = EnvState::Stuck;
                        self.env_phase = 0.0;
                        self.env_val = sustain;
                    }
                    EnvState::Release => {
                        self.env_state = EnvState::Stuck;
                        self.env_phase = 0.0;
                        self.env_val = 0.0;
                    }
                    _ => {}
                }
            }
            match self.env_state {
                EnvState::Delay => self.env_val = 0.0,
                EnvState::Attack => self.env_val = self.env_phase,
                EnvState::Hold => self.env_val = 1.0,
                EnvState::Decay => self.env_val = (1.0 - self.env_phase) + self.env_phase * sustain,
                EnvState::Release => self.env_val = (1.0 - self.env_phase) * self.env_releasestart,
                _ => {}
            }
        }
        if self.phase >= 1.0 || self.phase < 0.0 {
            if self.phase >= 2.0 {
                let whole = libm::truncf(self.phase);
                self.phase -= whole;
                self.unwrapped = self.unwrapped.wrapping_add(whole as i32);
            } else if self.phase < 0.0 {
                let p = self.phase as i32 - 1;
                let np = -(p as f32) + self.phase;
                if (0.0..1.0).contains(&np) {
                    self.phase = np;
                    self.unwrapped = self.unwrapped.wrapping_add(p);
                } else {
                    self.phase = 0.0;
                }
            } else {
                self.phase -= 1.0;
                self.unwrapped = self.unwrapped.wrapping_add(1);
            }
            match shape {
                Shape::SampleAndHold => {
                    if setup.deform == DeformType::Two {
                        self.wf_history.copy_within(0..3, 1);
                        self.wf_history[0] = self.noise(0.0);
                    } else {
                        self.iout = self.noise(c.deform.clamp(-1.0, 1.0));
                    }
                }
                Shape::Noise => {
                    self.wf_history.copy_within(0..3, 1);
                    self.wf_history[0] = self.noise(c.deform.clamp(-1.0, 1.0));
                }
                Shape::StepSequencer => {
                    let bit = |k: i32| ss.trigmask & 1u64.wrapping_shl(k as u32) != 0;
                    if bit(self.step) {
                        block.retrigger_feg = true;
                        block.retrigger_aeg = true;
                    }
                    if bit(16 + self.step) {
                        block.retrigger_feg = true;
                    }
                    if bit(32 + self.step) {
                        block.retrigger_aeg = true;
                    }
                    self.step += 1;
                    self.shuffle(c);
                    self.wrap_step(ss);
                    self.wf_history.copy_within(0..3, 1);
                    self.wf_history[0] = Self::step_value(ss, self.step);
                }
                _ => {}
            }
        }
        let mut useenv = self.env_val;
        if setup.envelope_off {
            useenv = 1.0;
        }
        let df = c.deform;
        let phase = self.phase;
        let tri = || -1.0 + 4.0 * if phase > 0.5 { 1.0 - phase } else { phase };
        match shape {
            Shape::Envelope => {
                let env = self.env_val;
                self.iout = match setup.deform {
                    DeformType::One => (1.0 - df) + df * env,
                    DeformType::Two => {
                        let mut v = if df > 0.0 {
                            libm::pow(f64::from(env), 1.0 + 9.0 * f64::from(df)) as f32
                        } else {
                            libm::pow(f64::from(env), 1.0 / (1.0 + 4.0 * f64::from(df.abs()))) as f32
                        };
                        if env != 0.0 {
                            v /= env;
                        }
                        v
                    }
                    DeformType::Three => {
                        let mut v = if df < 0.0 {
                            env + self.noise(1.0 - df.abs()) * 0.2
                        } else {
                            let quant = df * 24.0;
                            if quant > 1.0 {
                                (libm::round(f64::from(env * quant)) / f64::from(quant)) as f32
                            } else {
                                env
                            }
                        };
                        if env != 0.0 {
                            v /= env;
                        }
                        v
                    }
                };
            }
            Shape::Sine => self.iout = self.bent(sine_warp(2.0 - 4.0 * phase), df),
            Shape::Triangle => self.iout = self.bent(tri(), df),
            Shape::Ramp => self.iout = self.bent(1.0 - 2.0 * phase, df),
            Shape::Square => self.iout = if phase > 0.5 + 0.5 * df { -1.0 } else { 1.0 },
            Shape::SampleAndHold => {
                if setup.deform == DeformType::Two {
                    let h = self.wf_history;
                    self.iout = if df > 0.5 {
                        let linear = (1.0 - phase) * h[2] + phase * h[1];
                        let cubic = cubic_ipol(h[3], h[2], h[1], h[0], phase);
                        (2.0 - 2.0 * df) * linear + (2.0 * df - 1.0) * cubic
                    } else if df > -0.0001 {
                        let cf = (phase / (2.0 * df + 0.00001)).clamp(0.0, 1.0);
                        (1.0 - cf) * h[2] + cf * h[1]
                    } else if df > -0.5 {
                        let cf = ((1.0 - phase) / (-2.0 * df + 0.00001)).clamp(0.0, 1.0);
                        cf * h[1]
                    } else {
                        let cf = (phase / (2.0 + 2.0 * df + 0.00001)).clamp(0.0, 1.0);
                        (1.0 - cf) * h[1]
                    };
                }
            }
            Shape::Noise => {
                let h = self.wf_history;
                self.iout = cubic_ipol(h[3], h[2], h[1], h[0], phase);
            }
            Shape::StepSequencer => {
                let mut calc_phase = phase;
                if frate == 0.0 {
                    let p16 = phase * STEPS as f32;
                    let mut pstep = (p16 as i32) & (STEPS as i32 - 1);
                    let sphase = p16 - pstep as f32;
                    let last_step = ss.loop_end.max(ss.loop_start);
                    let loop_len = ((ss.loop_end - ss.loop_start).abs() + 1).max(1);
                    while pstep > last_step && pstep >= 0 {
                        pstep -= loop_len;
                    }
                    pstep &= STEPS as i32 - 1;
                    if pstep != self.prior_step {
                        self.prior_step = pstep;
                        let bit = |k: i32| ss.trigmask & 1u64.wrapping_shl(k as u32) != 0;
                        if bit(pstep) {
                            block.retrigger_feg = true;
                            block.retrigger_aeg = true;
                        }
                        if bit(16 + pstep) {
                            block.retrigger_feg = true;
                        }
                        if bit(32 + pstep) {
                            block.retrigger_aeg = true;
                        }
                    }
                    if self.prior_phase != phase {
                        self.prior_phase = phase;
                        for i in 0..4 {
                            self.wf_history[i] = Self::step_value(ss, pstep + 1 + STEPS as i32 - i as i32);
                        }
                    }
                    calc_phase = sphase;
                }
                self.iout = self.stepped(calc_phase, df);
            }
            Shape::Mseg => {
                self.mseg_state.released = matches!(self.env_state, EnvState::Release | EnvState::MsegRelease);
                self.iout = ms.value_at(self.unwrapped, phase, df, &mut self.mseg_state, false);
                block.retrigger_feg = self.mseg_state.retrigger_feg;
                block.retrigger_aeg = self.mseg_state.retrigger_aeg;
            }
            Shape::Formula => return Block::default(),
        }
        let mut io2 = self.iout;
        if setup.unipolar {
            if shape != Shape::StepSequencer {
                io2 = 0.5 + 0.5 * io2;
            } else if io2 < 0.0 {
                io2 = 0.0;
            }
        }
        let magnf = c.amplitude.clamp(-3.0, 3.0);
        block.lfo = useenv * magnf * io2;
        block.raw = io2;
        block.envelope = useenv;
        if setup.scaled_extras {
            block.raw *= magnf;
            block.envelope *= magnf;
        }
        if shape == Shape::Envelope {
            block.raw *= useenv;
        }
        block
    }

    /// A sine, triangle, or saw bent by the deform as its type says.
    fn bent(&self, x: f32, df: f32) -> f32 {
        match self.setup.deform {
            DeformType::One => bend1(x, df),
            DeformType::Two => {
                if f64::from(df) >= -1.0 / 4.5 {
                    bend2(x, df)
                } else {
                    (f64::from(bend2(x, df)) / (1.0 - ((f64::from(df) + 1.0 / 4.5) / 1.6))) as f32
                }
            }
            DeformType::Three => {
                (f64::from(bend3(x, df)) / (1.0 + 0.5 * f64::from(df.abs())) - 0.06 * f64::from(df)) as f32
            }
        }
    }

    /// The step sequencer's value between its steps.
    fn stepped(&self, phase: f32, df: f32) -> f32 {
        let h = self.wf_history;
        if self.setup.deform == DeformType::Two {
            // Shortcircuit XT's shape.
            if df > 0.5 {
                let linear = if phase > 0.5 {
                    let ph = phase - 0.5;
                    (1.0 - ph) * h[1] + ph * h[0]
                } else {
                    let ph = phase + 0.5;
                    (1.0 - ph) * h[2] + ph * h[1]
                };
                let qbs = quad_bspline(h[2], h[1], h[0], phase);
                (2.0 - 2.0 * df) * linear + (2.0 * df - 1.0) * qbs
            } else if df > -0.0001 {
                if phase > 0.5 {
                    let cf = (0.5 - (phase - 1.0) / (2.0 * df + 0.00001)).clamp(0.0, 1.0);
                    (1.0 - cf) * h[0] + cf * h[1]
                } else {
                    let cf = (0.5 - phase / (2.0 * df + 0.00001)).clamp(0.0, 1.0);
                    (1.0 - cf) * h[1] + cf * h[2]
                }
            } else if df > -0.5 {
                let cf = ((1.0 - phase) / (-2.0 * df + 0.00001)).clamp(0.0, 1.0);
                cf * h[1]
            } else {
                let cf = (phase / (2.0 + 2.0 * df + 0.00001)).clamp(0.0, 1.0);
                (1.0 - cf) * h[1]
            }
        } else if df > 0.5 {
            let linear = (1.0 - phase) * h[2] + phase * h[1];
            let cubic = cubic_ipol(h[3], h[2], h[1], h[0], phase);
            (2.0 - 2.0 * df) * linear + (2.0 * df - 1.0) * cubic
        } else if df > -0.0001 {
            let cf = (phase / (2.0 * df + 0.00001)).clamp(0.0, 1.0);
            (1.0 - cf) * h[2] + cf * h[1]
        } else if df > -0.5 {
            let cf = ((1.0 - phase) / (-2.0 * df + 0.00001)).clamp(0.0, 1.0);
            cf * h[1]
        } else {
            let cf = (phase / (2.0 + 2.0 * df + 0.00001)).clamp(0.0, 1.0);
            (1.0 - cf) * h[1]
        }
    }
}

/// A phase brought within 0 to 1.
fn wrapped(phase: f32) -> f32 {
    let phase = phase - libm::floorf(phase);
    if (0.0..1.0).contains(&phase) { phase } else { 0.0 }
}

/// Surge's `bend1`: x - a x^2 + a, twice, a half the deform.
fn bend1(mut x: f32, df: f32) -> f32 {
    let a = 0.5 * df.clamp(-3.0, 3.0);
    x = x - a * x * x + a;
    x = x - a * x * x + a;
    x
}

/// Surge's `bend2`: x pushed by a sine of itself.
fn bend2(x: f32, a: f32) -> f32 {
    let tau = 2.0 * std::f64::consts::PI;
    let xd = f64::from(x);
    (xd + 4.5 * f64::from(a) * libm::sin(f64::from(x) * tau) / tau) as f32
}

/// Surge's `bend3`: the same about a quarter, shifted back.
fn bend3(x: f32, a: f32) -> f32 {
    let tau = 2.0 * std::f64::consts::PI;
    let mut x = x + 0.25;
    x = (f64::from(x) + 4.5 * f64::from(a) * libm::sin(f64::from(x) * tau) / tau) as f32;
    (f64::from(x) - (0.25 + f64::from(a) / tau)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn mseg() -> Mseg {
        Mseg::init_voice()
    }

    /// The raw wave of `shape` standing at `phase` (the rate off, keytriggered: Surge's phase
    /// parameter sets where it is).
    fn standing(shape: Shape, deform: DeformType, phase: f32, df: f32) -> f32 {
        let setup = Setup { shape, deform, rate_off: true, ..Setup::default() };
        let c = Controls { phase, deform: df, ..Controls::default() };
        let mut lfo = Lfo::new(setup, SR, 1);
        let ss = StepSequence::default();
        let m = mseg();
        lfo.attack(&c, &ss, &m, 0.0);
        lfo.process_block(&c, &ss, &m).raw
    }

    #[test]
    fn the_envelope_rate_is_a_block_over_the_time() {
        assert!((envelope_rate(0.0, SR) - 32.0 / 48_000.0).abs() < 1e-9);
        assert!((envelope_rate(-3.0, SR) - 8.0 * 32.0 / 48_000.0).abs() < 1e-8);
        // Between entries, a straight line: within a part in 2,000 of exact.
        let exact = 32.0 / 48_000.0 / 2f64.powf(0.37);
        assert!(((f64::from(envelope_rate(0.37, SR)) - exact) / exact).abs() < 5e-4);
    }

    #[test]
    fn the_sine_is_a_sine_from_its_table() {
        for p in [0.0f32, 0.1, 0.25, 0.4, 0.5, 0.77] {
            let v = standing(Shape::Sine, DeformType::One, p, 0.0);
            assert!((v - (std::f32::consts::TAU * p).sin()).abs() < 2e-5, "{p}: {v}");
        }
    }

    #[test]
    fn bend1_bends_the_sine_triangle_and_saw() {
        let p = 0.1f32;
        let df = 0.6f32;
        let s = (std::f32::consts::TAU * p).sin();
        let v = standing(Shape::Sine, DeformType::One, p, df);
        assert!((v - bend1(s, df)).abs() < 2e-5);
        // bend1 by hand: a = 0.3.
        let mut x = s;
        x = x - 0.3 * x * x + 0.3;
        x = x - 0.3 * x * x + 0.3;
        assert!((v - x).abs() < 2e-5);
        let saw = standing(Shape::Ramp, DeformType::One, 0.3, df);
        assert!((saw - bend1(1.0 - 0.6, df)).abs() < 1e-6);
    }

    #[test]
    fn a_standing_triangle_is_moved_a_quarter() {
        // With the rate off a bipolar triangle starts a quarter on, at 0 rising.
        for p in [0.0f32, 0.2, 0.6] {
            let x = wrapped(p + 0.25);
            let tri = -1.0 + 4.0 * if x > 0.5 { 1.0 - x } else { x };
            assert!((standing(Shape::Triangle, DeformType::One, p, 0.0) - tri).abs() < 1e-6, "{p}");
        }
    }

    #[test]
    fn bend2_and_bend3_are_surges() {
        let x = 1.0 - 2.0 * 0.3f32;
        let a = 0.5f32;
        let two = f64::from(x) + 4.5 * 0.5 * (f64::from(x) * std::f64::consts::TAU).sin() / std::f64::consts::TAU;
        assert!((standing(Shape::Ramp, DeformType::Two, 0.3, a) - two as f32).abs() < 1e-5);
        // Below -1/4.5, rescaled.
        let a = -0.6f32;
        let raw = f64::from(x) + 4.5 * -0.6 * (f64::from(x) * std::f64::consts::TAU).sin() / std::f64::consts::TAU;
        let scaled = raw / (1.0 - ((-0.6 + 1.0 / 4.5) / 1.6));
        assert!((standing(Shape::Ramp, DeformType::Two, 0.3, a) - scaled as f32).abs() < 1e-5);
        let a = 0.4f32;
        let y = f64::from(x) + 0.25;
        let y = y + 4.5 * 0.4 * (y * std::f64::consts::TAU).sin() / std::f64::consts::TAU
            - (0.25 + 0.4 / std::f64::consts::TAU);
        let three = y / (1.0 + 0.5 * 0.4) - 0.06 * 0.4;
        assert!((standing(Shape::Ramp, DeformType::Three, 0.3, a) - three as f32).abs() < 1e-5);
    }

    #[test]
    fn the_squares_deform_is_its_width() {
        assert_eq!(standing(Shape::Square, DeformType::One, 0.4, 0.0), 1.0);
        assert_eq!(standing(Shape::Square, DeformType::One, 0.6, 0.0), -1.0);
        assert_eq!(standing(Shape::Square, DeformType::One, 0.6, 0.4), 1.0);
        assert_eq!(standing(Shape::Square, DeformType::One, 0.3, -0.6), -1.0);
    }

    /// `blocks` blocks of an LFO from an attack.
    fn run(setup: Setup, c: Controls, ss: &StepSequence, m: &Mseg, blocks: usize) -> Vec<Block> {
        let mut lfo = Lfo::new(setup, SR, 3);
        lfo.attack(&c, ss, m, 0.0);
        (0..blocks).map(|_| lfo.process_block(&c, ss, m)).collect()
    }

    #[test]
    fn a_cycle_takes_its_rate() {
        // At 15 Hz, a cycle is 48,000 / 15 / 32 = 100 blocks: a sine back at 0 rising.
        let c = Controls { rate: 15.0, ..Controls::default() };
        let out = run(Setup::default(), c, &StepSequence::default(), &mseg(), 200);
        let at = |k: usize| out[k - 1].lfo;
        assert!(at(25) > 0.99, "{}", at(25));
        assert!(at(50).abs() < 0.01);
        assert!(at(75) < -0.99);
        assert!(at(100).abs() < 0.01);
        assert!(at(101) > 0.0);
    }

    #[test]
    fn a_unipolar_sine_starts_at_its_lowest() {
        let setup = Setup { unipolar: true, ..Setup::default() };
        let c = Controls { rate: 0.01, ..Controls::default() };
        let out = run(setup, c, &StepSequence::default(), &mseg(), 1);
        assert!(out[0].lfo < 1e-3, "{}", out[0].lfo);
    }

    #[test]
    fn the_envelopes_stages_are_timed_in_blocks() {
        // Delay 0.1 s, attack 0.2 s, hold 0.1 s, decay 0.4 s to 0.5: 150, 300, 150, and 600
        // blocks at 48 kHz, each moving 1 / that a block.
        let setup = Setup { shape: Shape::Envelope, ..Setup::default() };
        let c = Controls { delay: 0.1, attack: 0.2, hold: 0.1, decay: 0.4, sustain: 0.5, ..Controls::default() };
        let out = run(setup, c, &StepSequence::default(), &mseg(), 1400);
        let env = |k: usize| out[k - 1].envelope;
        assert_eq!(env(150), 0.0);
        assert!(env(152) > 0.0 && env(152) < 0.01);
        assert!((env(151 + 150) - 0.5).abs() < 0.01, "{}", env(301));
        assert!((env(451) - 1.0).abs() < 0.005, "{}", env(451));
        assert_eq!(env(600), 1.0);
        assert!((env(602 + 300) - 0.75).abs() < 0.01, "{}", env(902));
        assert_eq!(env(1300), 0.5);
        // The envelope shape at deform 0 is the envelope itself.
        assert_eq!(out[1299].lfo, 0.5);
        assert_eq!(out[1299].raw, 0.5);
    }

    #[test]
    fn a_release_falls_from_where_it_was_unless_forever() {
        let setup = Setup { shape: Shape::Envelope, ..Setup::default() };
        let c = Controls { decay: 0.01, sustain: 0.8, release: 0.2, ..Controls::default() };
        let (ss, m) = (StepSequence::default(), mseg());
        let mut lfo = Lfo::new(setup, SR, 3);
        lfo.attack(&c, &ss, &m, 0.0);
        for _ in 0..100 {
            lfo.process_block(&c, &ss, &m);
        }
        lfo.release(&c);
        let out: Vec<f32> = (0..400).map(|_| lfo.process_block(&c, &ss, &m).envelope).collect();
        assert!((out[149] - 0.4).abs() < 0.01, "{}", out[149]);
        assert_eq!(out[399], 0.0);
        let forever = Controls { release: FOREVER, ..c };
        let mut lfo = Lfo::new(setup, SR, 3);
        lfo.attack(&forever, &ss, &m, 0.0);
        for _ in 0..100 {
            lfo.process_block(&forever, &ss, &m);
        }
        lfo.release(&forever);
        assert_eq!(lfo.process_block(&forever, &ss, &m).envelope, 0.8);
    }

    #[test]
    fn the_envelopes_deform_types_curve_it() {
        let setup = |deform| Setup { shape: Shape::Envelope, deform, ..Setup::default() };
        let c = Controls { attack: 1.0, deform: 0.5, ..Controls::default() };
        let (ss, m) = (StepSequence::default(), mseg());
        // Half way through the attack, 750 blocks: type 1 is e (0.5 + 0.5 e), type 2 e^5.5.
        let one = run(setup(DeformType::One), c, &ss, &m, 751);
        let e = one[750].envelope;
        assert!((one[750].lfo - e * (0.5 + 0.5 * e)).abs() < 1e-6);
        let two = run(setup(DeformType::Two), c, &ss, &m, 751);
        assert!((two[750].lfo - e.powf(5.5)).abs() < 1e-5);
        // Type 3 above 0 quantises to 12 levels.
        let three = run(setup(DeformType::Three), c, &ss, &m, 751);
        assert!((three[750].lfo - (e * 12.0).round() / 12.0).abs() < 1e-6);
    }

    #[test]
    fn the_envelope_off_is_always_1() {
        let setup = Setup { envelope_off: true, ..Setup::default() };
        let c = Controls { delay: 1.0, ..Controls::default() };
        let out = run(setup, c, &StepSequence::default(), &mseg(), 10);
        assert_eq!(out[9].envelope, 1.0);
        // Never attacked, the envelope is done and gives nothing, unless it is off.
        let mut lfo = Lfo::new(Setup::default(), SR, 3);
        let b = lfo.process_block(&Controls::default(), &StepSequence::default(), &mseg());
        assert_eq!(b.lfo, 0.0);
        let mut lfo = Lfo::new(setup, SR, 3);
        let b = lfo.process_block(&Controls { phase: 0.25, ..Controls::default() }, &StepSequence::default(), &mseg());
        assert!(b.lfo > 0.99);
    }

    fn sequence() -> StepSequence {
        let mut ss = StepSequence::default();
        for (k, step) in ss.steps.iter_mut().enumerate() {
            *step = k as f32 / 16.0 - 0.5;
        }
        ss
    }

    #[test]
    fn the_step_sequencer_plays_its_steps_in_turn() {
        // At 15 Hz a step is 100 blocks; deform 0 steps straight to each.
        let setup = Setup { shape: Shape::StepSequencer, ..Setup::default() };
        let c = Controls { rate: 15.0, ..Controls::default() };
        let mut ss = sequence();
        ss.loop_start = 2;
        ss.loop_end = 4;
        let out = run(setup, c, &ss, &mseg(), 800);
        let step = |k: usize| out[k * 100 + 50].lfo;
        let expected = [0, 1, 2, 3, 4, 2, 3, 4];
        for (k, &s) in expected.iter().enumerate() {
            assert!((step(k) - ss.steps[s]).abs() < 1e-6, "{k}: {} {}", step(k), ss.steps[s]);
        }
    }

    #[test]
    fn the_step_sequencers_deform_glides_between_steps() {
        // Deform 0.25: a straight glide over the first half of each step.
        let setup = Setup { shape: Shape::StepSequencer, ..Setup::default() };
        let c = Controls { rate: 15.0, deform: 0.25, ..Controls::default() };
        let ss = sequence();
        let out = run(setup, c, &ss, &mseg(), 300);
        // A quarter into step 1, halfway from step 0 to step 1.
        let v = out[100 + 24].lfo;
        let mid = 0.5 * (ss.steps[0] + ss.steps[1]);
        assert!((v - mid).abs() < 0.002, "{v} {mid}");
        assert!((out[100 + 75].lfo - ss.steps[1]).abs() < 1e-6);
    }

    #[test]
    fn shuffle_lengthens_one_step_of_each_pair() {
        // A shuffle of 0.5: the phase moves 1 / (1 - 0.25) and 1 / (1 + 0.25) times as fast, so
        // steps are 75 and 125 blocks at 15 Hz, alternately.
        let setup = Setup { shape: Shape::StepSequencer, ..Setup::default() };
        let c = Controls { rate: 15.0, shuffle: 0.5, ..Controls::default() };
        let ss = sequence();
        let out = run(setup, c, &ss, &mseg(), 400);
        let first_change = out.windows(2).position(|w| w[0].lfo != w[1].lfo).unwrap() + 1;
        let second = out[first_change..].windows(2).position(|w| w[0].lfo != w[1].lfo).unwrap() + 1;
        assert!((first_change as i32 - 75).abs() <= 1, "{first_change}");
        assert!((second as i32 - 125).abs() <= 1, "{second}");
    }

    #[test]
    fn a_steps_triggers_are_reported_as_it_begins() {
        let setup = Setup { shape: Shape::StepSequencer, ..Setup::default() };
        let c = Controls { rate: 15.0, ..Controls::default() };
        let mut ss = sequence();
        ss.trigmask = (1 << 1) | (1 << (16 + 2)) | (1 << (32 + 3));
        let out = run(setup, c, &ss, &mseg(), 450);
        let flags: Vec<(usize, bool, bool)> = out
            .iter()
            .enumerate()
            .filter(|(_, b)| b.retrigger_aeg || b.retrigger_feg)
            .map(|(k, b)| (k, b.retrigger_feg, b.retrigger_aeg))
            .collect();
        // Each step's bits are reported at the block it begins: steps 1, 2, and 3.
        assert_eq!(flags.len(), 3, "{flags:?}");
        assert_eq!((flags[0].1, flags[0].2), (true, true));
        assert_eq!((flags[1].1, flags[1].2), (true, false));
        assert_eq!((flags[2].1, flags[2].2), (false, true));
    }

    #[test]
    fn sample_and_hold_holds_a_cycle() {
        let setup = Setup { shape: Shape::SampleAndHold, ..Setup::default() };
        let c = Controls { rate: 15.0, ..Controls::default() };
        let out = run(setup, c, &StepSequence::default(), &mseg(), 1000);
        for cycle in 0..9 {
            let held = out[cycle * 100 + 10].lfo;
            assert!(out[cycle * 100 + 10..cycle * 100 + 95].iter().all(|b| b.lfo == held));
            assert!(held.abs() < 4.0);
        }
        assert_ne!(out[110].lfo, out[210].lfo);
    }

    #[test]
    fn noise_is_bounded_and_moves() {
        let setup = Setup { shape: Shape::Noise, ..Setup::default() };
        let c = Controls { rate: 100.0, ..Controls::default() };
        let out = run(setup, c, &StepSequence::default(), &mseg(), 5000);
        assert!(out.iter().all(|b| b.lfo.abs() < 6.0));
        let mean_square: f32 = out.iter().map(|b| b.lfo * b.lfo).sum::<f32>() / out.len() as f32;
        assert!(mean_square > 0.05, "{mean_square}");
    }

    #[test]
    fn correlated_noise_keeps_its_level() {
        // White noise of -1 to 1 has a mean square of 1/3; correlated, scaled back by 1 / sqrt.
        for correlation in [0.0f32, 0.5, -0.5] {
            let (mut a, mut b) = (0.0, 0.0);
            let mut random = Random::new(9);
            let n = 200_000;
            let sum: f64 = (0..n)
                .map(|_| f64::from(correlated_noise(&mut a, &mut b, correlation, random.unit() * 2.0 - 1.0)).powi(2))
                .sum();
            let ms = sum / f64::from(n);
            assert!(ms > 0.05 && ms < 1.0, "{correlation}: {ms}");
        }
    }

    #[test]
    fn freerun_starts_where_the_song_is() {
        // At 2 Hz, 1.125 seconds into the song is a quarter of a cycle: a sine at its top.
        let setup = Setup { trigmode: TrigMode::Freerun, ..Setup::default() };
        let c = Controls { rate: 2.0, ..Controls::default() };
        let (ss, m) = (StepSequence::default(), mseg());
        let mut lfo = Lfo::new(setup, SR, 3);
        lfo.attack(&c, &ss, &m, 1.125);
        assert!(lfo.process_block(&c, &ss, &m).lfo > 0.999);
        let mut lfo = Lfo::new(setup, SR, 3);
        lfo.attack(&c, &ss, &m, 1.375);
        assert!(lfo.process_block(&c, &ss, &m).lfo < -0.999);
    }

    #[test]
    fn the_mseg_plays_at_the_rate() {
        // The scene MSEG is a triangle a cycle long: at 15 Hz up to 1 at 25 blocks.
        let setup = Setup { shape: Shape::Mseg, ..Setup::default() };
        let c = Controls { rate: 15.0, ..Controls::default() };
        let m = Mseg::init_scene();
        let out = run(setup, c, &StepSequence::default(), &m, 100);
        assert!((out[24].lfo - 1.0).abs() < 1e-3, "{}", out[24].lfo);
        assert!((out[74].lfo + 1.0).abs() < 1e-3, "{}", out[74].lfo);
    }

    #[test]
    fn an_envelope_mseg_spans_its_whole_length_and_its_gate() {
        // The voice MSEG: up for a cycle, down to a half, a gated loop held at a half, and down to
        // 0 in a cycle once released.
        let setup = Setup { shape: Shape::Mseg, ..Setup::default() };
        let c = Controls { rate: 15.0, ..Controls::default() };
        let (ss, m) = (StepSequence::default(), Mseg::init_voice());
        let mut lfo = Lfo::new(setup, SR, 3);
        lfo.attack(&c, &ss, &m, 0.0);
        let out: Vec<f32> = (0..1000).map(|_| lfo.process_block(&c, &ss, &m).lfo).collect();
        assert!((out[99] - 1.0).abs() < 0.01);
        assert!((out[999] - 0.5).abs() < 1e-6);
        lfo.release(&c);
        let after: Vec<f32> = (0..200).map(|_| lfo.process_block(&c, &ss, &m).lfo).collect();
        assert!(after[49] < 0.5 && after[49] > 0.0);
        assert_eq!(after[199], 0.0);
    }

    #[test]
    fn the_formula_shape_is_silent() {
        let setup = Setup { shape: Shape::Formula, ..Setup::default() };
        let out = run(setup, Controls::default(), &StepSequence::default(), &mseg(), 10);
        assert!(out.iter().all(|b| *b == Block::default()));
    }

    #[test]
    fn nothing_that_is_not_a_number_poisons_it() {
        let nan = f32::NAN;
        let c = Controls {
            rate: nan,
            phase: nan,
            deform: nan,
            attack: nan,
            amplitude: f32::INFINITY,
            ..Controls::default()
        };
        for shape in Shape::ALL {
            let setup = Setup { shape, ..Setup::default() };
            let out = run(setup, c, &sequence(), &mseg(), 50);
            assert!(out.iter().all(|b| b.lfo.is_finite() && b.raw.is_finite()), "{shape:?}");
        }
    }
}
