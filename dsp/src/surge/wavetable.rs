//! Surge XT's Wavetable oscillator, ported from Surge's WavetableOscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1).
//!
//! Each sample of the frame is a step: the oscillator walks the frame a sample at a time, and lays
//! each change of level into a buffer ahead as Surge's windowed sinc at its exact time, which a
//! leaky integrator then sums back to the wave. What it reads is the table at its mipmap level,
//! chosen once a cycle so that a step is never much shorter than a sample, between two frames by
//! the morph, through a vertical skew and a saturation:
//!
//! ```text
//! x = x - a x^2 + a                      a = skew vertical / 2
//! x = clamp(x (1 - c) + c x^3, -1, 1)    c = -8 saturate^3
//! ```
//!
//! How long each step lasts is bent by the horizontal skew, a cubic over the cycle, and shortened
//! by the formant, 2^(-formant / 12), the last step taking up what the formant took so that the
//! cycle keeps its length.
//!
//! The frame position comes from the morph once a block, and moves across the block in a line
//! from where it was: Surge's continuous morph (XT 1.4 on), or its legacy morph, which steps from
//! frame to frame by way of the end of the one it was in (XT 1.3.4 and before, which a patch saved
//! by them still plays). With continuous morph off, frames are stepped between, not blended.
//!
//! Each sample is made by itself, as classic.rs does. Where it differs from Surge:
//!
//! * Where a step falls in the block is measured from the block's start, as Surge's oscillator
//!   without FM measures it; Surge's under FM measures it from the sample, so that its morph and
//!   formant hardly move across a block.
//! * Surge's morph is smoothed before its modulation is added and not after; here the morph as it
//!   arrives, modulation and all, is used in continuous morph, and smoothed whole in legacy.
//! * Surge's samples (one-shot tables) are not here, nor its tuning tables, and its reciprocal
//!   approximations are divisions.

use super::common::{DriftLfo, Lag, Lipol, Random, Unison};
use super::table::{MOST_LEVELS, SurgeTable};
use super::tables::{FIR_N, sinc};
use super::{BLOCK_OS, MOST_UNISON, NOTE_ZERO_HERTZ, note_to_pitch, note_to_pitch_inv};

const OB_LENGTH: usize = BLOCK_OS * 2;
const BUFFER: usize = OB_LENGTH + FIR_N;
const HPF_CYCLE_LOSS: f32 = 0.99;
const MOST_STEPS: usize = 1 << 16;

/// The controls, in Surge's own units, taken once a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Where in the table, from 0 to 1.
    pub morph: f32,
    /// From -1 to 1.
    pub skew_vertical: f32,
    /// From 0 to 1.
    pub saturate: f32,
    /// Semitones, from 0.
    pub formant: f32,
    /// From -1 to 1.
    pub skew_horizontal: f32,
    /// Semitones, or sixteenths of a hertz where absolute.
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            morph: 0.0,
            skew_vertical: 0.0,
            saturate: 0.0,
            formant: 0.0,
            skew_horizontal: 0.0,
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
            morph: pick(self.morph, d.morph),
            skew_vertical: pick(self.skew_vertical, d.skew_vertical),
            saturate: pick(self.saturate, d.saturate),
            formant: pick(self.formant, d.formant).min(200.0),
            skew_horizontal: pick(self.skew_horizontal, d.skew_horizontal),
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
    /// Frames blended as the morph moves between them, Surge's extended morph; otherwise stepped.
    pub continuous: bool,
    /// Surge's morph as XT 1.3.4 and before had it.
    pub legacy: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self { voices: 1, absolute: false, stereo: false, retrigger: false, continuous: true, legacy: false }
    }
}

/// One Wavetable oscillator: one of Surge's voices, with its unison copies.
#[derive(Clone, Debug)]
pub struct SurgeWavetable {
    setup: Setup,
    rate_os: f64,
    integrator_hpf: f32,
    unison: Unison,
    out_attenuation: f32,
    pan_l: [f32; MOST_UNISON],
    pan_r: [f32; MOST_UNISON],

    oscbuffer: [f32; BUFFER],
    oscbuffer_r: [f32; BUFFER],
    bufpos: usize,
    at: usize,

    oscstate: [f32; MOST_UNISON],
    state: [usize; MOST_UNISON],
    last_level: [f32; MOST_UNISON],
    mipmap: [usize; MOST_UNISON],
    tableipol: [f32; MOST_UNISON],
    last_tableipol: [f32; MOST_UNISON],
    tableid: [usize; MOST_UNISON],
    drift_lfo: [DriftLfo; MOST_UNISON],

    osc_out: f32,
    osc_out_r: f32,
    first_run: bool,
    l_shape: Lag,
    l_vskew: Lag,
    l_hskew: Lag,
    l_clip: Lag,
    li_hpf: Lipol,
    formant_t: f32,
    formant_last: f32,
    hskew: f32,

    controls: Controls,
    pitch_t: f32,
    pitchmult: f32,
    pitchmult_inv: f32,
    /// Whether the table changed shape under the voice, as Surge's out-of-range check finds.
    random: Random,
}

impl SurgeWavetable {
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let mut hpf = (1.0 - 2.0 * 20.0 / rate) as f32;
        hpf *= hpf;
        let voices = setup.voices.clamp(1, MOST_UNISON);
        let unison = Unison::new(voices);
        let mut made = Self {
            setup: Setup { voices, ..setup },
            rate_os: 2.0 * rate,
            integrator_hpf: hpf,
            unison,
            out_attenuation: 1.0 / unison.attenuation_inv(),
            pan_l: [1.0; MOST_UNISON],
            pan_r: [1.0; MOST_UNISON],
            oscbuffer: [0.0; BUFFER],
            oscbuffer_r: [0.0; BUFFER],
            bufpos: 0,
            at: 0,
            oscstate: [0.0; MOST_UNISON],
            state: [0; MOST_UNISON],
            last_level: [0.0; MOST_UNISON],
            mipmap: [0; MOST_UNISON],
            tableipol: [0.0; MOST_UNISON],
            last_tableipol: [0.0; MOST_UNISON],
            tableid: [0; MOST_UNISON],
            drift_lfo: [DriftLfo::default(); MOST_UNISON],
            osc_out: 0.0,
            osc_out_r: 0.0,
            first_run: true,
            l_shape: Lag::new(0.05),
            l_vskew: Lag::new(0.05),
            l_hskew: Lag::new(0.05),
            l_clip: Lag::new(0.05),
            li_hpf: Lipol::default(),
            formant_t: 0.0,
            formant_last: 0.0,
            hskew: 0.0,
            controls: Controls::default(),
            pitch_t: 60.0,
            pitchmult: 1.0,
            pitchmult_inv: 1.0,
            random: Random::new(seed),
        };
        for v in 0..voices {
            (made.pan_l[v], made.pan_r[v]) = unison.pan(v);
        }
        sinc();
        made
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    fn nointerp(&self) -> usize {
        usize::from(!self.setup.continuous)
    }

    /// The morph as it is read: smoothed whole in legacy, as it arrives otherwise.
    fn morph(&self) -> f32 {
        if self.setup.legacy { self.l_shape.v } else { self.controls.morph.clamp(0.0, 1.0) }
    }

    fn update_lagvals(&mut self, init: bool) {
        let c = self.controls;
        self.l_vskew.set(c.skew_vertical.clamp(-1.0, 1.0));
        self.l_hskew.set(c.skew_horizontal.clamp(-1.0, 1.0));
        let a = c.saturate.clamp(0.0, 1.0);
        self.l_clip.set(-8.0 * a * a * a);
        self.l_shape.set(c.morph);
        self.formant_t = c.formant.max(0.0);
        let invt = (NOTE_ZERO_HERTZ * note_to_pitch(self.pitch_t) as f64 / self.rate_os).min(1.0) as f32;
        let hpf2 = self.integrator_hpf.min(libm::powf(HPF_CYCLE_LOSS, 4.0 * invt));
        self.li_hpf.set_target(hpf2);
        if init {
            for lag in [&mut self.l_shape, &mut self.l_vskew, &mut self.l_hskew, &mut self.l_clip] {
                lag.instantize();
            }
            self.formant_last = self.formant_t;
        }
    }

    /// The voice begun at `pitch`, a note as Surge numbers them, reading `table`.
    pub fn init(&mut self, table: &SurgeTable, pitch: f32, controls: Controls) {
        self.controls = controls.finite();
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        self.first_run = true;
        self.osc_out = 0.0;
        self.osc_out_r = 0.0;
        self.bufpos = 0;
        self.at = 0;
        self.oscbuffer = [0.0; BUFFER];
        self.oscbuffer_r = [0.0; BUFFER];
        self.last_level = [0.0; MOST_UNISON];
        for lag in [&mut self.l_shape, &mut self.l_vskew, &mut self.l_hskew, &mut self.l_clip] {
            *lag = Lag::new(0.05);
        }
        self.li_hpf = Lipol::default();
        self.pitch_t = pitch;
        self.update_lagvals(true);

        let nointerp = self.nointerp();
        let n = table.frames;
        let shape = self.morph() * (n as f32 - 1.0 + nointerp as f32) * 0.99999;
        let intpart = shape.trunc();
        let t_ipol = if self.setup.legacy { shape - intpart } else { shape };
        let t_id = (intpart.max(0.0) as usize).min((n + nointerp).saturating_sub(2));
        self.hskew = 0.0;
        self.tableipol = [t_ipol; MOST_UNISON];
        self.last_tableipol = [t_ipol; MOST_UNISON];
        self.tableid = [t_id; MOST_UNISON];

        for i in 0..self.setup.voices {
            self.oscstate[i] = 0.0;
            self.state[i] = if self.setup.retrigger {
                0
            } else {
                let drand = self.random.unit();
                ((drand * table.size as f32) as usize) & (table.size - 1)
            };
            self.last_level[i] = 0.0;
            self.mipmap[i] = 0;
            self.drift_lfo[i].init(false, &mut self.random);
        }
    }

    /// The block begins at `pitch` with `controls`.
    pub fn begin_block(&mut self, table: &SurgeTable, pitch: f32, controls: Controls) {
        self.controls = controls.finite();
        let pitch = if pitch.is_finite() { pitch } else { self.pitch_t };
        self.pitch_t = pitch.min(148.0);
        let inv = (self.rate_os * (1.0 / NOTE_ZERO_HERTZ) * note_to_pitch_inv(self.pitch_t) as f64).max(1.0);
        self.pitchmult_inv = inv as f32;
        self.pitchmult = 1.0 / self.pitchmult_inv;

        self.update_lagvals(false);
        for lag in [&mut self.l_shape, &mut self.l_vskew, &mut self.l_hskew, &mut self.l_clip] {
            lag.process();
        }

        let n = table.frames;
        let voices = self.setup.voices;
        if n == 1 || self.tableid[..voices].iter().any(|&id| id >= n) {
            self.tableipol = [0.0; MOST_UNISON];
            self.last_tableipol = [0.0; MOST_UNISON];
            self.tableid = [0; MOST_UNISON];
        } else {
            let nointerp = self.nointerp();
            let mut t_last_ipol = self.tableipol[0];
            let last_tableid = self.tableid[0];
            let shape = self.morph() * (n as f32 - 1.0 + nointerp as f32) * 0.99999;
            let intpart = shape.trunc();
            let mut t_ipol = if self.setup.legacy { shape - intpart } else { shape };
            let mut t_id = (intpart.max(0.0) as usize).min(n + nointerp - 2);
            if self.setup.legacy {
                // The legacy morph goes from frame to frame by way of the end of the one it is in.
                if t_id > last_tableid {
                    if t_last_ipol != 1.0 {
                        t_id = last_tableid;
                        t_ipol = 1.0;
                    } else {
                        t_last_ipol = 0.0;
                    }
                } else if t_id < last_tableid {
                    if t_last_ipol != 0.0 {
                        t_id = last_tableid;
                        t_ipol = 0.0;
                    } else {
                        t_last_ipol = 1.0;
                    }
                }
            }
            self.tableipol = [t_ipol; MOST_UNISON];
            self.last_tableipol = [t_last_ipol; MOST_UNISON];
            self.tableid = [t_id; MOST_UNISON];
        }

        for l in 0..voices {
            self.drift_lfo[l].next(&mut self.random);
        }
    }

    fn distort_level(&self, x: f32) -> f32 {
        let a = self.l_vskew.v * 0.5;
        let clip = self.l_clip.v;
        let x = x - a * x * x + a;
        (x * (1.0 - clip) + clip * x * x * x).clamp(-1.0, 1.0)
    }

    fn deform(&self, table: &SurgeTable, block_pos: f32, voice: usize) -> f32 {
        let nointerp = self.nointerp();
        let (mip, state) = (self.mipmap[voice], self.state[voice]);
        if self.setup.legacy {
            let tblip = (1.0 - block_pos) * self.last_tableipol[voice] + block_pos * self.tableipol[voice];
            let lipol = (1 - nointerp) as f32 * tblip;
            let id = self.tableid[voice];
            table.at(mip, id, state) * (1.0 - lipol) + table.at(mip, id + 1 - nointerp, state) * lipol
        } else {
            let bp = if nointerp == 1 { 1.0 } else { block_pos };
            let tblip = (1.0 - bp) * self.last_tableipol[voice] + bp * self.tableipol[voice];
            let from = tblip.floor().max(0.0) as usize;
            let to = (from + 1).min(table.frames - 1);
            let proc = (tblip - from as f32) * (1 - nointerp) as f32;
            table.at(mip, from, state) * (1.0 - proc) + table.at(mip, to, state) * proc
        }
    }

    fn convolute(&mut self, table: &SurgeTable, voice: usize, fm_inv: f32) {
        let samples_ahead = self.oscstate[voice] * self.pitchmult_inv;
        let block_pos = ((self.at as f32 + samples_ahead) / BLOCK_OS as f32).min(1.0);

        let mut detune = (self.controls.drift * self.drift_lfo[voice].val()) as f64;
        if self.setup.voices > 1 {
            detune += (self.controls.detune * (self.unison.detune_bias() * voice as f32 + self.unison.detune_offset()))
                as f64;
        }
        let detune = detune as f32;
        const P24: f32 = (1u32 << 24) as f32;
        let ipos = (P24 * (self.oscstate[voice] * self.pitchmult_inv * fm_inv)) as u32;

        if self.state[voice] == 0 {
            self.formant_last = self.formant_t;
            self.hskew = self.l_hskew.v;
        }
        if self.state[voice] == 0 || self.first_run {
            let a = table.dt * self.pitchmult_inv;
            const WTBIAS: f32 = 1.8;
            let mut mipmap = 0;
            while mipmap < MOST_LEVELS - 1
                && (table.size >> (mipmap + 1)) >= 2
                && a * ((1u32 << mipmap) as f32) < 0.5 * WTBIAS
            {
                mipmap += 1;
            }
            self.mipmap[voice] = mipmap.min(table.levels() - 1);
        }
        let wtsize = table.size >> self.mipmap[voice];
        self.state[voice] &= wtsize - 1;

        let delay = self.at;
        let m = ((ipos >> 16) & 0xff) as usize * (FIR_N << 1);
        let lipol = (ipos & 0xffff) as f32;

        let mut dt = table.dt * (1u32 << self.mipmap[voice]) as f32;
        let tempt = if self.setup.absolute {
            note_to_pitch_inv(detune * note_to_pitch_inv(self.pitch_t) * 16.0 / 0.9443).max(0.1)
        } else {
            note_to_pitch_inv(detune)
        };
        let mut xt = (self.state[voice] as f32 + 0.5) * dt;
        let taylorscale = libm::sqrtf(27.0 / 4.0);
        xt = 1.0 + self.hskew * 4.0 * xt * (xt - 1.0) * (2.0 * xt - 1.0) * taylorscale;
        let ft = block_pos * self.formant_t + (1.0 - block_pos) * self.formant_last;
        let formant = note_to_pitch(-ft);
        dt *= formant * xt;
        if self.state[voice] >= wtsize - 1 {
            dt += 1.0 - formant;
        }
        let t = dt * tempt;

        let newlevel = self.distort_level(self.deform(table, block_pos, voice));
        let mut g = (newlevel - self.last_level[voice]) * self.out_attenuation;
        self.last_level[voice] = newlevel;

        let sinc = &sinc().table;
        let base = self.bufpos + delay;
        if self.setup.stereo {
            let g_r = g * self.pan_r[voice];
            g *= self.pan_l[voice];
            for k in 0..FIR_N {
                let kernel = sinc[m + k] + sinc[m + k + FIR_N] * lipol;
                self.oscbuffer[base + k] += kernel * g;
                self.oscbuffer_r[base + k] += kernel * g_r;
            }
        } else {
            for k in 0..FIR_N {
                let kernel = sinc[m + k] + sinc[m + k + FIR_N] * lipol;
                self.oscbuffer[base + k] += kernel * g;
            }
        }

        self.oscstate[voice] = (self.oscstate[voice] + t).max(0.0);
        self.state[voice] = (self.state[voice] + 1) & (wtsize - 1);
    }

    /// The next sample at twice the host's rate, left and right, with `fm` the modulating sound.
    #[inline]
    pub fn next(&mut self, table: &SurgeTable, fm: f32) -> [f32; 2] {
        let fmmul = if fm.is_finite() { (1.0 + self.controls.fm_depth * fm).clamp(0.1, 1.9) } else { 1.0 };
        let a = self.pitchmult * fmmul;
        let fm_inv = 1.0 / fmmul;
        for l in 0..self.setup.voices {
            let mut steps = 0;
            while self.oscstate[l] < a && steps < MOST_STEPS {
                self.convolute(table, l, fm_inv);
                steps += 1;
            }
            self.oscstate[l] -= a;
        }

        let k = self.at;
        let at = self.bufpos + k;
        let hpf = self.li_hpf.at(k, BLOCK_OS);
        self.osc_out = self.osc_out * hpf + self.oscbuffer[at];
        let left = self.osc_out;
        let right = if self.setup.stereo {
            self.osc_out_r = self.osc_out_r * hpf + self.oscbuffer_r[at];
            self.osc_out_r
        } else {
            left
        };

        self.at += 1;
        if self.at == BLOCK_OS {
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
            self.first_run = false;
        }
        [left, right]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::note_of;

    const RATE: f64 = 48_000.0;

    fn saw_and_square(size: usize) -> SurgeTable {
        let saw: Vec<f32> = (0..size).map(|i| 1.0 - 2.0 * i as f32 / size as f32).collect();
        let square: Vec<f32> = (0..size).map(|i| if i < size / 2 { 0.8 } else { -0.8 }).collect();
        SurgeTable::from_frames(&[saw, square])
    }

    fn run(table: &SurgeTable, setup: Setup, controls: Controls, note: f32, n: usize) -> Vec<f32> {
        let mut osc = SurgeWavetable::new(setup, RATE, 3);
        osc.init(table, note, controls);
        (0..n)
            .map(|_| {
                if osc.at_block_start() {
                    osc.begin_block(table, note, controls);
                }
                osc.next(table, 0.0)[0]
            })
            .collect()
    }

    fn level(x: &[f32], hertz: f64, rate: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (k, &v) in x.iter().enumerate() {
            let w = std::f64::consts::TAU * hertz * k as f64 / rate;
            s += v as f64 * w.sin();
            c += v as f64 * w.cos();
        }
        2.0 * (s * s + c * c).sqrt() / x.len() as f64
    }

    /// The first frame, a saw, plays as a saw at the pitch; the morph at 1, the square, loses its
    /// even harmonics.
    #[test]
    fn the_morph_moves_from_the_first_frame_to_the_last() {
        let table = saw_and_square(256);
        let note = note_of(220.0);
        let rate = 2.0 * RATE;
        let setup = Setup { retrigger: true, ..Setup::default() };
        let saw = run(&table, setup, Controls::default(), note, 96_000);
        let saw = &saw[48_000..];
        let first = level(saw, 220.0, rate);
        assert!(first > 0.4, "{first}");
        assert!((level(saw, 440.0, rate) / first - 0.5).abs() < 0.03);
        let square = run(&table, setup, Controls { morph: 1.0, ..Controls::default() }, note, 96_000);
        let square = &square[48_000..];
        let first = level(square, 220.0, rate);
        assert!(level(square, 440.0, rate) < 0.02 * first, "{}", level(square, 440.0, rate) / first);
    }

    /// A formant shortens the cycle's steps and leaves its period: the pitch stays where it was.
    #[test]
    fn the_formant_keeps_the_pitch() {
        let table = saw_and_square(256);
        let note = note_of(220.0);
        let made = run(
            &table,
            Setup { retrigger: true, ..Setup::default() },
            Controls { formant: 12.0, ..Controls::default() },
            note,
            96_000,
        );
        let made = &made[48_000..];
        let rate = 2.0 * RATE;
        assert!(level(made, 220.0, rate) > 0.1);
        assert!(level(made, 330.0, rate) < 0.01);
    }

    /// Every control pushed and swept stays finite and bounded, legacy and continuous.
    #[test]
    fn extremes_stay_bounded() {
        let table = saw_and_square(2048);
        for legacy in [false, true] {
            for continuous in [false, true] {
                let setup = Setup { voices: 3, stereo: true, legacy, continuous, ..Setup::default() };
                let controls = Controls {
                    morph: 0.6,
                    skew_vertical: 1.0,
                    saturate: 1.0,
                    formant: 60.0,
                    skew_horizontal: -1.0,
                    ..Controls::default()
                };
                for note in [-10.0, 60.0, 148.0] {
                    let made = run(&table, setup, controls, note, 10_000);
                    assert!(made.iter().all(|x| x.is_finite() && x.abs() < 16.0), "note {note}");
                }
            }
        }
    }
}
