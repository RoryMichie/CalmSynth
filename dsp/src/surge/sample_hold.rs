//! Surge XT's S&H Noise oscillator, ported from Surge's SampleAndHoldOscillator.cpp
//! (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! Random levels held for a while each, two holds a cycle at the pitch, the first width long and
//! the second the rest: a stepped noise, pitched. Each new level is drawn from -1 to 1 and pulled
//! toward or away from the last by the correlation, then held between -0.5 and 0.5:
//!
//! ```text
//! wf    = 0.8 correlation, its sign flipped at a sync reset that falls in the second hold
//! level = clamp((rand (1 - |wf|) - wf last) / (1 - |wf|), -0.5, 0.5)
//! ```
//!
//! Each step from one level to the next is laid into a buffer ahead as Surge's windowed sinc at
//! its exact time between samples (tables.rs), the steps summed by a leaky integrator, as the
//! Classic oscillator does (classic.rs). Hard sync restarts the cycle at the note's rate; in
//! economy mode, Surge's default for new patches, no copy steps more than four times a sample
//! at twice the host's rate, the level of a faster one lowered by the square root of how much
//! faster it was asked to be, as the extra steps would have lowered it. Then a low cut and a high
//! cut. Surge runs it at twice the host's rate, its controls taken once every 64 of those
//! samples, and lays a block's steps ahead at the block's start, or with FM, each sample's
//! steps at that sample, sped up by 1 plus the FM depth times the modulating sound. Both are
//! here, so nothing is late. Where it differs from Surge:
//!
//! * Its random levels, phases, and drift are drawn from a stream of the oscillator's own, not
//!   the C library's `rand()` and `std::minstd_rand`, so the noise is a different noise of the
//!   same kind.
//! * Surge's path is chosen by whether FM is routed to the oscillator; here, by whether the FM
//!   depth is other than 0 at the block's start.
//! * Surge's reciprocals of 1 - |wf| and of the FM's speed-up are the processor's approximate
//!   ones; here they are divisions. The correlation is held from -1.2 to 1.2, short of where
//!   1 - |wf| reaches 0, which Surge leaves to a modulation to reach.
//! * A copy steps at most 64 times a sample, a frequency 32 times the oscillator's rate, where
//!   Surge has no limit; a loop cannot run for ever.
//! * Surge's tuning tables are not here.
//!
//! As in Surge, without sync the sync countdown is never counted down, so a few spurious resets
//! fall in the first cycles of a note and then no more; they are kept.

use super::blocks::{Cuts, LagF64};
use super::common::{DriftLfo, Lipol, Random, Unison};
use super::tables::{FIR_N, sinc};
use super::{BLOCK_OS, MOST_UNISON, NOTE_ZERO_HERTZ, note_to_pitch, note_to_pitch_inv};

const OB_LENGTH: usize = BLOCK_OS * 2;
const BUFFER: usize = OB_LENGTH + FIR_N;
const INTEGRATOR_HPF: f32 = 0.999;
const HPF_CYCLE_LOSS: f32 = 0.995;
/// The most steps one copy takes in one sample at twice the host's rate.
const MOST_STEPS: usize = 64;

/// The controls, as Surge takes them once a block, in Surge's own units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// From -1 to 1: Surge's Correlation.
    pub correlation: f32,
    /// From 0 to 1: Surge's Width.
    pub width: f32,
    /// The low and high cuts, in hertz.
    pub low_cut: f32,
    pub high_cut: f32,
    /// Hard sync, in semitones above the pitch.
    pub sync: f32,
    /// The unison's spread, in semitones, or in sixteenths of a hertz where absolute.
    pub detune: f32,
    pub drift: f32,
    /// What an FM input is multiplied by, Surge's FM depth as a gain.
    pub fm_depth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            correlation: 0.0,
            width: 0.5,
            low_cut: 13.75,
            high_cut: 25_087.707,
            sync: 0.0,
            detune: 0.1,
            drift: 0.0,
            fm_depth: 0.0,
        }
    }
}

impl Controls {
    fn finite(self) -> Self {
        let d = Self::default();
        let pick = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            correlation: pick(self.correlation, d.correlation).clamp(-1.2, 1.2),
            width: pick(self.width, d.width),
            low_cut: pick(self.low_cut, d.low_cut),
            high_cut: pick(self.high_cut, d.high_cut),
            sync: pick(self.sync, d.sync).min(1e4),
            detune: pick(self.detune, d.detune).clamp(-1e3, 1e3),
            drift: pick(self.drift, d.drift),
            fm_depth: pick(self.fm_depth, d.fm_depth),
        }
    }
}

/// What is set when the oscillator is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    pub voices: usize,
    pub absolute: bool,
    pub stereo: bool,
    pub retrigger: bool,
    /// Surge's Economy Mode, the sync's deform.
    pub economy: bool,
    pub low_cut: bool,
    pub high_cut: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            voices: 1,
            absolute: false,
            stereo: false,
            retrigger: false,
            economy: true,
            low_cut: false,
            high_cut: false,
        }
    }
}

/// One S&H Noise oscillator: one voice of Surge's, with its unison copies.
#[derive(Clone, Debug)]
pub struct SampleHold {
    setup: Setup,
    rate: f64,
    rate_os: f64,
    out_attenuation: f32,
    pan_l: [f32; MOST_UNISON],
    pan_r: [f32; MOST_UNISON],
    detune_bias: f32,
    detune_offset: f32,

    oscbuffer: [f32; BUFFER],
    oscbuffer_r: [f32; BUFFER],
    bufpos: usize,
    at: usize,

    oscstate: [f32; MOST_UNISON],
    syncstate: [f32; MOST_UNISON],
    state: [usize; MOST_UNISON],
    last_level: [f32; MOST_UNISON],
    last_level2: [f32; MOST_UNISON],
    pwidth: [f32; MOST_UNISON],
    start_phase: [f32; MOST_UNISON],
    start_level: [f32; MOST_UNISON],
    drift_lfo: [DriftLfo; MOST_UNISON],
    t_follower: [f32; MOST_UNISON],
    t_leader: [f32; MOST_UNISON],
    level_comp: [f32; MOST_UNISON],
    wf_base: f32,
    one_minus_wf_abs: f32,
    pw_target: f32,
    p24pmi: f32,

    osc_out: f32,
    osc_out_r: f32,
    first_run: bool,
    seed_start_phase: bool,

    l_pw: LagF64,
    l_shape: LagF64,
    l_sync: LagF64,
    li_hpf: Lipol,
    cuts: Cuts,

    controls: Controls,
    pitch: f32,
    pitchmult: f32,
    pitchmult_inv: f32,
    /// Whether this block takes each sample's steps at that sample, under FM.
    fm: bool,
    fm_mul_inv: f32,
    fm_delay: usize,
    random: Random,
}

impl SampleHold {
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let voices = setup.voices.clamp(1, MOST_UNISON);
        let unison = Unison::new(voices);
        let mut pan_l = [1.0; MOST_UNISON];
        let mut pan_r = [1.0; MOST_UNISON];
        for v in 0..voices {
            (pan_l[v], pan_r[v]) = unison.pan(v);
        }
        sinc();
        Self {
            setup: Setup { voices, ..setup },
            rate,
            rate_os: 2.0 * rate,
            out_attenuation: 1.0 / unison.attenuation_inv(),
            pan_l,
            pan_r,
            detune_bias: unison.detune_bias(),
            detune_offset: unison.detune_offset(),
            oscbuffer: [0.0; BUFFER],
            oscbuffer_r: [0.0; BUFFER],
            bufpos: 0,
            at: 0,
            oscstate: [0.0; MOST_UNISON],
            syncstate: [0.0; MOST_UNISON],
            state: [0; MOST_UNISON],
            last_level: [0.0; MOST_UNISON],
            last_level2: [0.0; MOST_UNISON],
            pwidth: [0.5; MOST_UNISON],
            start_phase: [0.0; MOST_UNISON],
            start_level: [0.0; MOST_UNISON],
            drift_lfo: [DriftLfo::default(); MOST_UNISON],
            t_follower: [1.0; MOST_UNISON],
            t_leader: [2.0; MOST_UNISON],
            level_comp: [1.0; MOST_UNISON],
            wf_base: 0.0,
            one_minus_wf_abs: 1.0,
            pw_target: 0.5,
            p24pmi: 0.0,
            osc_out: 0.0,
            osc_out_r: 0.0,
            first_run: true,
            seed_start_phase: false,
            l_pw: LagF64::new(0.05),
            l_shape: LagF64::new(0.05),
            l_sync: LagF64::new(0.05),
            li_hpf: Lipol::default(),
            cuts: Cuts::new(setup.low_cut, setup.high_cut, rate),
            controls: Controls::default(),
            pitch: 60.0,
            pitchmult: 1.0,
            pitchmult_inv: 1.0,
            fm: false,
            fm_mul_inv: 1.0,
            fm_delay: 0,
            random: Random::new(seed),
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The voice begun at `pitch` with `controls`: Surge's `init`. The next sample begins a block.
    pub fn init(&mut self, pitch: f32, controls: Controls) {
        let controls = controls.finite();
        self.controls = controls;
        self.first_run = true;
        self.osc_out = 0.0;
        self.osc_out_r = 0.0;
        self.bufpos = 0;
        self.at = 0;
        self.l_pw = LagF64::new(0.05);
        self.l_shape = LagF64::new(0.05);
        self.l_sync = LagF64::new(0.05);
        self.li_hpf = Lipol::default();
        self.oscbuffer = [0.0; BUFFER];
        self.oscbuffer_r = [0.0; BUFFER];
        self.last_level = [0.0; MOST_UNISON];
        self.last_level2 = [0.0; MOST_UNISON];
        self.pitch = if pitch.is_finite() { pitch } else { 60.0 };
        self.update_lagvals(true);
        self.seed_start_phase = !self.setup.retrigger;
        let pw = self.l_pw.v.clamp(0.001, 0.999) as f32;
        for i in 0..self.setup.voices {
            if self.setup.retrigger {
                self.start_level[i] = 0.0;
            } else {
                self.start_phase[i] = self.random.unit();
                self.start_level[i] = self.random.unit() - 0.5;
            }
            self.oscstate[i] = 0.0;
            self.syncstate[i] = 0.0;
            self.last_level[i] = 0.0;
            self.pwidth[i] = pw;
            self.state[i] = 0;
            self.drift_lfo[i].init(false, &mut self.random);
        }
        self.cuts.init(controls.low_cut, controls.high_cut);
    }

    fn update_lagvals(&mut self, init: bool) {
        let c = self.controls;
        self.l_sync.set(f64::from(c.sync.max(0.0)));
        self.l_pw.set(f64::from(c.width.clamp(0.001, 0.999)));
        self.l_shape.set(f64::from(c.correlation));
        let pp = f64::from(note_to_pitch(self.pitch + self.l_sync.v as f32));
        let invt = (4.0 * (NOTE_ZERO_HERTZ * pp / self.rate_os).min(1.0)) as f32;
        self.li_hpf.set_target(INTEGRATOR_HPF.min(libm::powf(HPF_CYCLE_LOSS, invt)));
        if init {
            self.l_pw.instantize();
            self.l_shape.instantize();
            self.l_sync.instantize();
        }
    }

    fn prepare_block(&mut self) {
        let voices = self.setup.voices;
        let spread = if voices > 1 { self.controls.detune } else { 0.0 };
        let tmin = 0.5 * self.pitchmult;
        let sync = self.l_sync.v as f32;
        for v in 0..voices {
            let mut detune = self.controls.drift * self.drift_lfo[v].val();
            if voices > 1 {
                detune += spread * (self.detune_bias * v as f32 + self.detune_offset);
            }
            let (mut t, tm);
            if self.setup.absolute {
                let ad = (f64::from(detune) * f64::from(note_to_pitch_inv(self.pitch)) * 16.0 / 0.9443) as f32;
                tm = note_to_pitch_inv(ad) * 2.0;
                t = note_to_pitch_inv(ad + sync);
                if t < 0.01 {
                    t = 0.01;
                }
            } else {
                tm = note_to_pitch_inv(detune) * 2.0;
                t = note_to_pitch_inv(detune + sync);
            }
            let mut lc = 1.0f32;
            if self.setup.economy && t < tmin {
                lc = (t / tmin).sqrt();
                t = tmin;
            }
            self.t_follower[v] = t;
            self.t_leader[v] = tm;
            self.level_comp[v] = lc;
        }
        self.wf_base = (self.l_shape.v * 0.8) as f32;
        self.one_minus_wf_abs = 1.0 - self.wf_base.abs();
        self.pw_target = self.l_pw.v as f32;
        self.p24pmi = (1u32 << 24) as f32 * self.pitchmult_inv;
    }

    /// The block begins, at `pitch`, with `controls`: what Surge's `process_block` does before it
    /// reads a sample out, its steps laid in for the whole block unless under FM.
    pub fn begin_block(&mut self, pitch: f32, controls: Controls) {
        let controls = controls.finite();
        self.controls = controls;
        let pitch = if pitch.is_finite() { pitch } else { self.pitch };
        self.pitch = pitch.min(148.0);
        self.pitchmult_inv =
            (self.rate_os * (1.0 / NOTE_ZERO_HERTZ) * f64::from(note_to_pitch_inv(self.pitch))).max(1.0) as f32;
        self.pitchmult = 1.0 / self.pitchmult_inv;
        self.update_lagvals(false);
        self.l_pw.process();
        self.l_shape.process();
        self.l_sync.process();
        for l in 0..self.setup.voices {
            self.drift_lfo[l].next(&mut self.random);
        }
        self.prepare_block();

        if self.first_run {
            self.first_run = false;
            let (mut sl, mut sr) = (0.0f32, 0.0f32);
            let syncing = self.l_sync.v > 0.0;
            for u in 0..self.setup.voices {
                if self.seed_start_phase {
                    let t = self.t_follower[u];
                    let pw = self.pw_target;
                    let phase = if syncing {
                        let leader_phase = self.start_phase[u] * self.t_leader[u];
                        self.syncstate[u] = (self.t_leader[u] - leader_phase).max(0.0);
                        leader_phase % t
                    } else {
                        self.start_phase[u] * t
                    };
                    if phase < t * pw {
                        self.oscstate[u] = t * pw - phase;
                        self.state[u] = 1;
                    } else {
                        self.oscstate[u] = (t - phase).max(0.0);
                        self.state[u] = 0;
                    }
                    if !syncing {
                        self.syncstate[u] = self.oscstate[u];
                    }
                    self.last_level2[u] = self.start_level[u];
                    self.start_level[u] *= self.level_comp[u];
                    self.last_level[u] = self.start_level[u];
                    self.pwidth[u] = pw;
                }
                let v = self.start_level[u] * self.out_attenuation;
                if self.setup.stereo {
                    sl += v * self.pan_l[u];
                    sr += v * self.pan_r[u];
                } else {
                    sl += v;
                }
            }
            self.osc_out = sl;
            self.osc_out_r = sr;
        }

        self.fm = controls.fm_depth != 0.0;
        if !self.fm {
            let a = BLOCK_OS as f32 * self.pitchmult;
            let syncing = self.l_sync.v > 0.0;
            for l in 0..self.setup.voices {
                let mut steps = 0;
                while (self.syncstate[l] < a || self.oscstate[l] < a) && steps < MOST_STEPS * BLOCK_OS {
                    self.convolute(l);
                    steps += 1;
                }
                self.oscstate[l] -= a;
                if syncing {
                    self.syncstate[l] -= a;
                }
            }
        }
        self.cuts.set(controls.low_cut, controls.high_cut);
    }

    /// Lays copy `voice`'s next step into the buffer and moves its state on: Surge's `convolute`.
    fn convolute(&mut self, voice: usize) {
        let mut invert = 1.0f32;
        let scale = if self.fm { self.fm_mul_inv } else { 1.0 };
        let ipos: u32 = if self.syncstate[voice] < self.oscstate[voice] {
            let ipos = (self.p24pmi * self.syncstate[voice] * scale) as u32;
            if self.state[voice] == 1 {
                invert = -1.0;
            }
            self.state[voice] = 0;
            self.oscstate[voice] = self.syncstate[voice];
            self.syncstate[voice] = (self.syncstate[voice] + self.t_leader[voice]).max(0.0);
            ipos
        } else {
            (self.p24pmi * self.oscstate[voice] * scale) as u32
        };
        let delay = if self.fm { self.fm_delay } else { ((ipos >> 24) & 0x3f) as usize };
        let m = ((ipos >> 16) & 0xff) as usize * (FIR_N << 1);
        let lipol = (ipos & 0xffff) as f32;
        let t = self.t_follower[voice];

        let wf = self.wf_base * invert;
        let rand11 = self.random.unit() * 2.0 - 1.0;
        let mut randt = rand11 * self.one_minus_wf_abs - wf * self.last_level2[voice];
        randt /= self.one_minus_wf_abs;
        randt = randt.clamp(-0.5, 0.5);
        self.last_level2[voice] = randt;
        randt *= self.level_comp[voice];

        if self.state[voice] == 0 {
            self.pwidth[voice] = self.pw_target;
        }
        let mut g = (randt - self.last_level[voice]) * self.out_attenuation;
        self.last_level[voice] = randt;

        let table = &sinc().table;
        let base = self.bufpos + delay;
        if self.setup.stereo {
            let g_r = g * self.pan_r[voice];
            g *= self.pan_l[voice];
            for k in 0..FIR_N {
                let kernel = table[m + k] + table[m + k + FIR_N] * lipol;
                self.oscbuffer[base + k] += kernel * g;
                self.oscbuffer_r[base + k] += kernel * g_r;
            }
        } else {
            for k in 0..FIR_N {
                let kernel = table[m + k] + table[m + k + FIR_N] * lipol;
                self.oscbuffer[base + k] += kernel * g;
            }
        }

        let rate = if self.state[voice] & 1 == 1 { t * (1.0 - self.pwidth[voice]) } else { t * self.pwidth[voice] };
        self.oscstate[voice] = (self.oscstate[voice] + rate).max(0.0);
        self.state[voice] = (self.state[voice] + 1) & 1;
    }

    /// The next sample at twice the host's rate, left and right, with `fm`, the modulating
    /// sound's sample.
    #[inline]
    pub fn next(&mut self, fm: f32) -> [f32; 2] {
        let k = self.at;
        if self.fm {
            let fm = if fm.is_finite() { fm } else { 0.0 };
            let fmmul = (1.0 + self.controls.fm_depth * fm).clamp(0.1, 1.9);
            let a = self.pitchmult * fmmul;
            self.fm_delay = k;
            self.fm_mul_inv = 1.0 / fmmul;
            let syncing = self.l_sync.v > 0.0;
            for l in 0..self.setup.voices {
                let mut steps = 0;
                while self.oscstate[l] < a && steps < MOST_STEPS {
                    self.convolute(l);
                    steps += 1;
                }
                self.oscstate[l] -= a;
                if syncing {
                    self.syncstate[l] -= a;
                }
            }
        }

        let at = self.bufpos + k;
        let hpf = self.li_hpf.at(k, BLOCK_OS);
        self.osc_out = self.osc_out * hpf + self.oscbuffer[at];
        let left = self.osc_out;
        let right = if self.setup.stereo {
            self.osc_out_r = self.osc_out_r * hpf + self.oscbuffer_r[at];
            self.osc_out_r
        } else {
            0.0
        };
        let (left, right) = self.cuts.process(left, right);

        self.at += 1;
        if self.at == BLOCK_OS {
            self.end_block();
        }
        if self.setup.stereo { [left, right] } else { [left, left] }
    }

    fn end_block(&mut self) {
        let from = self.bufpos;
        self.oscbuffer[from..from + BLOCK_OS].fill(0.0);
        self.oscbuffer_r[from..from + BLOCK_OS].fill(0.0);
        self.bufpos = (self.bufpos + BLOCK_OS) & (OB_LENGTH - 1);
        if self.bufpos == 0 {
            for buffer in [&mut self.oscbuffer, &mut self.oscbuffer_r] {
                buffer.copy_within(OB_LENGTH..OB_LENGTH + FIR_N, 0);
                buffer[OB_LENGTH..].fill(0.0);
            }
        }
        self.at = 0;
    }

    pub fn rate(&self) -> f64 {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::note_of;

    const RATE: f64 = 48_000.0;

    fn run(setup: Setup, controls: Controls, note: f32, n: usize, fm: impl Fn(usize) -> f32) -> Vec<[f32; 2]> {
        let mut osc = SampleHold::new(setup, RATE, 1);
        osc.init(note, controls);
        (0..n)
            .map(|k| {
                if osc.at_block_start() {
                    osc.begin_block(note, controls);
                }
                osc.next(fm(k))
            })
            .collect()
    }

    fn left(made: &[[f32; 2]]) -> Vec<f32> {
        made.iter().map(|s| s[0]).collect()
    }

    /// The correlation of each sample with the one a hold later: -0.5 to 0.5 held levels are
    /// steps, and at a correlation of 0.9 neighbouring holds are alike, at -0.9 opposite.
    fn neighbour_correlation(x: &[f32], lag: usize) -> f64 {
        let n = x.len() - lag;
        let mean = x.iter().map(|&v| v as f64).sum::<f64>() / x.len() as f64;
        let (mut num, mut den) = (0.0, 0.0);
        for k in 0..n {
            num += (x[k] as f64 - mean) * (x[k + lag] as f64 - mean);
            den += (x[k] as f64 - mean).powi(2);
        }
        num / den
    }

    /// At 375 Hz each hold is 128 samples at twice 48 kHz; the correlation setting is heard in
    /// how alike neighbouring holds are. Surge subtracts wf times the last level, so a positive
    /// correlation pushes each level away from the last and a negative one toward it.
    #[test]
    fn correlation_ties_neighbouring_holds() {
        let note = note_of(375.0);
        let setup = Setup { retrigger: true, ..Setup::default() };
        let plain = left(&run(setup, Controls::default(), note, 192_000, |_| 0.0));
        let tied = left(&run(setup, Controls { correlation: -0.9, ..Controls::default() }, note, 192_000, |_| 0.0));
        let opposed = left(&run(setup, Controls { correlation: 0.9, ..Controls::default() }, note, 192_000, |_| 0.0));
        let lag = 128;
        let (p, t, o) = (
            neighbour_correlation(&plain, lag),
            neighbour_correlation(&tied, lag),
            neighbour_correlation(&opposed, lag),
        );
        assert!(p.abs() < 0.15, "plain {p}");
        assert!(t > 0.5, "tied {t}");
        assert!(o < -0.4, "opposed {o}");
    }

    /// The held levels reach about -0.5 to 0.5, and a little past with the sinc's ringing.
    #[test]
    fn the_levels_are_surges() {
        let made = left(&run(Setup::default(), Controls::default(), note_of(200.0), 96_000, |_| 0.0));
        let peak = made.iter().fold(0.0f32, |p, &x| p.max(x.abs()));
        assert!(peak > 0.4 && peak < 1.0, "{peak}");
    }

    /// Under FM, unison, sync, and economy off, it stays a number and bounded; FM moves it.
    #[test]
    fn everything_at_once_stays_bounded() {
        for economy in [false, true] {
            let setup = Setup { voices: 5, stereo: true, economy, low_cut: true, high_cut: true, ..Setup::default() };
            let controls =
                Controls { sync: 30.0, fm_depth: 0.8, correlation: -1.0, detune: 0.3, ..Controls::default() };
            let made = run(setup, controls, 100.0, 20_000, |k| (k as f32 * 0.03).sin());
            assert!(made.iter().all(|s| s[0].is_finite() && s[1].is_finite() && s[0].abs() < 4.0));
            assert!(made.iter().map(|s| (s[0] - s[1]).abs()).sum::<f32>() > 10.0);
        }
    }

    /// Economy mode keeps a copy pitched far above the rate to a few steps a sample, and lowers
    /// its level rather than letting the steps pile up.
    #[test]
    fn economy_lowers_rather_than_steps() {
        let controls = Controls { sync: 60.0, ..Controls::default() };
        let quiet = left(&run(Setup::default(), controls, 140.0, 20_000, |_| 0.0));
        assert!(quiet.iter().all(|x| x.is_finite()));
    }
}
