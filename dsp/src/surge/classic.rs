//! Surge XT's Classic oscillator, ported from Surge's ClassicOscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1).
//!
//! A band-limited impulse train, integrated. Each cycle of two periods is four impulses (Surge's
//! "SuperOscillator"): their heights make a saw, a pulse, or anything between by the shape, and a
//! sub an octave down by the sub mix; the widths set where in the cycle the second and fourth
//! fall. Each impulse is laid into a buffer ahead as a windowed sinc (tables.rs) at its exact
//! time between samples, with the slope of the ramp between impulses as steps into a second
//! buffer, and the two are summed through a leaky integrator, whose leak follows the pitch, then
//! the character filter:
//!
//! ```text
//! dc  += dcbuffer[k]
//! out  = out' * hpf + oscbuffer[k] - dc * attenuation * pitchmult
//! y    = a1 y' + b0 out + b1 out'
//! ```
//!
//! Surge runs it at twice the host's rate, its controls taken once every 64 of those samples.
//! Here each sample is made by itself, every impulse that reaches it laid in first, which is what
//! Surge does for an oscillator under FM and the same, but for rounding, without; so an FM input
//! is heard sample by sample. Where it differs from Surge:
//!
//! * Surge's reciprocals are the processor's approximate ones (to 12 bits) in two places, the
//!   ramp's slope and a random start's; here they are divisions.
//! * The drift's random walk is drawn from a stream of its own, not the C library's `rand()`.
//! * Surge's tuning tables (scales other than equal temperament) are not here.

use super::common::{Character, DriftLfo, Lag, Lipol, Random, Unison};
use super::tables::{FIR_N, FIR_OFFSET, sinc};
use super::{BLOCK_OS, MOST_UNISON, NOTE_ZERO_HERTZ, note_to_pitch, note_to_pitch_inv};

/// The buffer's length, two blocks, and the kernel's overhang past it.
const OB_LENGTH: usize = BLOCK_OS * 2;
const BUFFER: usize = OB_LENGTH + FIR_N;
/// The leak's loss each cycle, before it is raised to the cycles a sample.
const HPF_CYCLE_LOSS: f32 = 0.995;
/// The most impulses one voice lays in for one sample, against a loop that never ends.
const MOST_IMPULSES: usize = 1 << 16;

/// The controls, as Surge takes them once a block: all in Surge's own units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// From -1, a pulse, through 0, a saw... to 1: Surge's shape.
    pub shape: f32,
    /// From 0 to 1.
    pub width1: f32,
    pub width2: f32,
    /// The sub an octave down, from 0 to 1.
    pub sub: f32,
    /// Hard sync, in semitones above the pitch, 0 being none.
    pub sync: f32,
    /// The unison's spread, in semitones, or in sixteenths of a hertz where it is absolute.
    pub detune: f32,
    /// The drift, from 0 to 1.
    pub drift: f32,
    /// What an FM input is multiplied by, Surge's FM depth as a gain.
    pub fm_depth: f32,
}

impl Default for Controls {
    /// Surge's defaults: a saw, both widths at half, no sub or sync, a spread of 10 cents.
    fn default() -> Self {
        Self { shape: 0.0, width1: 0.5, width2: 0.5, sub: 0.0, sync: 0.0, detune: 0.1, drift: 0.0, fm_depth: 0.0 }
    }
}

impl Controls {
    /// Each control a number, or where it is not, as it rests by default.
    fn finite(self) -> Self {
        let d = Self::default();
        let pick = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            shape: pick(self.shape, d.shape),
            width1: pick(self.width1, d.width1),
            width2: pick(self.width2, d.width2),
            sub: pick(self.sub, d.sub),
            sync: pick(self.sync, d.sync).min(1e4),
            detune: pick(self.detune, d.detune).clamp(-1e3, 1e3),
            drift: pick(self.drift, d.drift),
            fm_depth: pick(self.fm_depth, d.fm_depth),
        }
    }
}

/// What is set when the oscillator is made, not moved as it plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    /// 1 to 16.
    pub voices: usize,
    /// Whether the spread is in hertz, Surge's absolute.
    pub absolute: bool,
    /// Whether the copies are panned across the two sides, as Surge's wide filter configuration
    /// plays an oscillator; otherwise both sides are the same.
    pub stereo: bool,
    pub character: Character,
    /// Whether each note begins the wave at its start; otherwise at a random place in it.
    pub retrigger: bool,
}

impl Default for Setup {
    fn default() -> Self {
        Self { voices: 1, absolute: false, stereo: false, character: Character::Neutral, retrigger: false }
    }
}

/// One impulse of the four: its height, the level after it and at the end of its segment, and
/// the segment's length as a share of t, the four summing to 2.
struct Segment {
    g: f32,
    start_level: f32,
    end_level: f32,
    duration: f32,
}

fn segment(state: usize, level: f32, wf: f32, sub: f32, pw: f32, pw2: f32) -> Segment {
    let (g, duration) = match state & 3 {
        0 => {
            // The first impulse of the cycle is absolute rather than a step.
            let tg = ((1.0 + wf) * 0.5 + (1.0 - pw) * (-wf)) * (1.0 - sub) + 0.5 * sub * (2.0 - pw2);
            (tg - level, pw * pw2)
        }
        1 => (wf * (1.0 - sub) - sub, (1.0 - pw) * (2.0 - pw2)),
        2 => (1.0 - sub, pw * (2.0 - pw2)),
        _ => (wf * (1.0 - sub) + sub, (1.0 - pw) * pw2),
    };
    let start_level = level + g;
    Segment { g, start_level, end_level: start_level - duration * (1.0 + wf) * (1.0 - sub), duration }
}

/// One Classic oscillator: one voice of Surge's, with its unison copies.
#[derive(Clone, Debug)]
pub struct Classic {
    setup: Setup,
    /// The host's rate and twice it.
    rate: f64,
    rate_os: f64,
    integrator_hpf: f32,
    character: (f32, f32, f32),
    unison: Unison,
    out_attenuation: f32,
    pan_l: [f32; MOST_UNISON],
    pan_r: [f32; MOST_UNISON],

    oscbuffer: [f32; BUFFER],
    oscbuffer_r: [f32; BUFFER],
    dcbuffer: [f32; BUFFER],
    bufpos: usize,
    /// Where in the block the next sample is, from 0 to 63.
    at: usize,

    oscstate: [f32; MOST_UNISON],
    syncstate: [f32; MOST_UNISON],
    state: [usize; MOST_UNISON],
    last_level: [f32; MOST_UNISON],
    start_level: [f32; MOST_UNISON],
    pwidth: [f32; MOST_UNISON],
    pwidth2: [f32; MOST_UNISON],
    dc_uni: [f32; MOST_UNISON],
    drift_lfo: [DriftLfo; MOST_UNISON],

    dc: f32,
    osc_out: f32,
    osc_out2: f32,
    osc_out_r: f32,
    osc_out2_r: f32,
    first_run: bool,

    l_pw: Lag,
    l_pw2: Lag,
    l_shape: Lag,
    l_sub: Lag,
    l_sync: Lag,
    li_hpf: Lipol,

    controls: Controls,
    pitch: f32,
    pitchmult: f32,
    pitchmult_inv: f32,
    random: Random,
}

impl Classic {
    /// An oscillator at `rate`, the host's, drawing what is random from `seed`.
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let mut hpf = (1.0 - 2.0 * 20.0 / rate) as f32;
        hpf *= hpf;
        let voices = setup.voices.clamp(1, MOST_UNISON);
        let mut made = Self {
            setup: Setup { voices, ..setup },
            rate,
            rate_os: 2.0 * rate,
            integrator_hpf: hpf,
            character: setup.character.coefficients(rate),
            unison: Unison::new(voices),
            out_attenuation: 1.0,
            pan_l: [1.0; MOST_UNISON],
            pan_r: [1.0; MOST_UNISON],
            oscbuffer: [0.0; BUFFER],
            oscbuffer_r: [0.0; BUFFER],
            dcbuffer: [0.0; BUFFER],
            bufpos: 0,
            at: 0,
            oscstate: [0.0; MOST_UNISON],
            syncstate: [0.0; MOST_UNISON],
            state: [0; MOST_UNISON],
            last_level: [0.0; MOST_UNISON],
            start_level: [0.0; MOST_UNISON],
            pwidth: [0.0; MOST_UNISON],
            pwidth2: [0.0; MOST_UNISON],
            dc_uni: [0.0; MOST_UNISON],
            drift_lfo: [DriftLfo::default(); MOST_UNISON],
            dc: 0.0,
            osc_out: 0.0,
            osc_out2: 0.0,
            osc_out_r: 0.0,
            osc_out2_r: 0.0,
            first_run: true,
            l_pw: Lag::new(0.05),
            l_pw2: Lag::new(0.05),
            l_shape: Lag::new(0.05),
            l_sub: Lag::new(0.05),
            l_sync: Lag::new(0.05),
            li_hpf: Lipol::default(),
            controls: Controls::default(),
            pitch: 60.0,
            pitchmult: 1.0,
            pitchmult_inv: 1.0,
            random: Random::new(seed),
        };
        made.out_attenuation = 1.0 / made.unison.attenuation_inv();
        for v in 0..voices {
            (made.pan_l[v], made.pan_r[v]) = made.unison.pan(v);
        }
        sinc();
        made
    }

    /// Whether the next sample begins a block, where Surge takes its controls.
    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The voice begun at `pitch`, a note as Surge numbers them, with `controls`: Surge's `init`.
    /// The next sample begins a block.
    pub fn init(&mut self, pitch: f32, controls: Controls) {
        let controls = controls.finite();
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        self.controls = controls;
        self.first_run = true;
        self.osc_out = 0.0;
        self.osc_out2 = 0.0;
        self.osc_out_r = 0.0;
        self.osc_out2_r = 0.0;
        self.bufpos = 0;
        self.at = 0;
        self.dc = 0.0;
        self.oscbuffer = [0.0; BUFFER];
        self.oscbuffer_r = [0.0; BUFFER];
        self.dcbuffer = [0.0; BUFFER];
        self.last_level = [0.0; MOST_UNISON];
        for lag in [&mut self.l_pw, &mut self.l_pw2, &mut self.l_shape, &mut self.l_sub, &mut self.l_sync] {
            *lag = Lag::new(0.05);
        }
        self.li_hpf = Lipol::default();
        self.pitch = pitch;
        self.update_lagvals(true);

        let (bias, offset) = (self.unison.detune_bias(), self.unison.detune_offset());
        for i in 0..self.setup.voices {
            if self.setup.retrigger {
                self.oscstate[i] = 0.0;
                self.syncstate[i] = 0.0;
                self.last_level[i] = 0.0;
                self.start_level[i] = 0.0;
                self.dc_uni[i] = 0.0;
                self.state[i] = 0;
                self.pwidth[i] = self.l_pw.v.clamp(0.001, 0.999);
                self.pwidth2[i] = 2.0 * self.l_pw2.v;
            } else {
                // Begun at a random place in the cycle, with the state it would have had there.
                let detune = controls.detune * (bias * i as f32 + offset);
                let t = if self.setup.absolute {
                    note_to_pitch_inv(detune)
                } else {
                    let sync = self.l_sync.v.min((12 + 72 + 72) as f32 - pitch);
                    note_to_pitch_inv(detune + sync)
                };
                let pw = self.l_pw.v.clamp(0.001, 0.999);
                let pw2 = 2.0 * self.l_pw2.v;
                let wf = self.l_shape.v;
                let sub = self.l_sub.v;
                let cycle = 2.0 * t;
                let drand = self.random.unit();
                let mut leader_left = 0.0f32;
                let phase = if self.l_sync.v > 0.0 {
                    let leader_cycle = 2.0 * note_to_pitch_inv(detune);
                    let leader_phase = drand * leader_cycle;
                    leader_left = (leader_cycle - leader_phase).max(0.0);
                    leader_phase % cycle
                } else {
                    drand * cycle
                };
                let dcu = (1.0 + wf) * (1.0 - sub) / t;
                let (mut level, mut lvl_start, mut acc, mut seg) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                let mut s = 0usize;
                for step in 0..4 {
                    let sg = segment(s, level, wf, sub, pw, pw2);
                    seg = t * sg.duration;
                    lvl_start = sg.start_level;
                    level = sg.end_level;
                    if step == 3 || acc + seg >= phase {
                        break;
                    }
                    acc += seg;
                    s = (s + 1) & 3;
                }
                let elapsed = phase - acc;
                let frac = if seg > 0.0 { (elapsed / seg).clamp(0.0, 1.0) } else { 0.0 };
                self.oscstate[i] = (seg - elapsed).max(0.0);
                self.syncstate[i] = if self.l_sync.v > 0.0 { leader_left } else { self.oscstate[i] };
                self.last_level[i] = level;
                self.start_level[i] = lvl_start + (level - lvl_start) * frac;
                self.dc_uni[i] = dcu;
                self.dcbuffer[self.bufpos + FIR_OFFSET] += dcu;
                self.state[i] = (s + 1) & 3;
                self.pwidth[i] = pw;
                self.pwidth2[i] = pw2;
            }
            self.drift_lfo[i].init(false, &mut self.random);
        }
    }

    fn update_lagvals(&mut self, init: bool) {
        let c = self.controls;
        self.l_sync.set(c.sync.max(0.0));
        self.l_pw.set(c.width1.clamp(0.001, 0.999));
        self.l_pw2.set(c.width2.clamp(0.001, 0.999));
        self.l_shape.set(c.shape.clamp(-1.0, 1.0));
        self.l_sub.set(c.sub.clamp(0.0, 1.0));
        // The leak follows the pitch, sync and all, so that the integrator forgets its DC in
        // about the same number of cycles at every pitch.
        let pp = note_to_pitch(self.pitch + self.l_sync.v) as f64;
        let invt = 4.0 * (NOTE_ZERO_HERTZ * pp / self.rate_os).min(1.0);
        let hpf2 = self.integrator_hpf.min(libm::powf(HPF_CYCLE_LOSS, invt as f32));
        self.li_hpf.set_target(hpf2);
        if init {
            for lag in [&mut self.l_pw, &mut self.l_pw2, &mut self.l_shape, &mut self.l_sub, &mut self.l_sync] {
                lag.instantize();
            }
            self.li_hpf.instantize();
        }
    }

    /// The block begins, at `pitch`, with `controls`: what Surge's `process_block` does before
    /// it makes a sample. Called where [`Self::at_block_start`] says.
    pub fn begin_block(&mut self, pitch: f32, controls: Controls) {
        let controls = controls.finite();
        self.controls = controls;
        let pitch = if pitch.is_finite() { pitch } else { self.pitch };
        self.pitch = pitch.min(148.0);
        let inv = (self.rate_os * (1.0f32 / NOTE_ZERO_HERTZ as f32) as f64 * note_to_pitch_inv(self.pitch) as f64)
            .max(1.0);
        self.pitchmult_inv = inv as f32;
        self.pitchmult = 1.0 / self.pitchmult_inv;

        if self.first_run {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for u in 0..self.setup.voices {
                let v = self.start_level[u] * self.out_attenuation;
                if self.setup.stereo {
                    l += v * self.pan_l[u];
                    r += v * self.pan_r[u];
                } else {
                    l += v;
                }
            }
            self.osc_out = l;
            self.osc_out_r = r;
            self.first_run = false;
        }

        self.update_lagvals(false);
        for lag in [&mut self.l_pw, &mut self.l_pw2, &mut self.l_shape, &mut self.l_sub, &mut self.l_sync] {
            lag.process();
        }
        for l in 0..self.setup.voices {
            self.drift_lfo[l].next(&mut self.random);
        }
    }

    /// Lays the next impulse of copy `voice` into the buffers and moves its state on: Surge's
    /// `convolute` as an oscillator under FM has it.
    fn convolute(&mut self, voice: usize, fm_inv: f32) {
        let mut detune = self.controls.drift * self.drift_lfo[voice].val();
        if self.setup.voices > 1 {
            detune += self.controls.detune
                * (self.unison.detune_bias() * voice as f32 + self.unison.detune_offset());
        }
        let wf = self.l_shape.v;
        let sub = self.l_sub.v;
        const P24: f32 = (1u32 << 24) as f32;
        let absolute_t =
            |detune: f32, sync: f32, pitch: f32| note_to_pitch_inv(detune * note_to_pitch_inv(pitch) * 16.0 / 0.9443 + sync);

        let ipos: u32 = if self.l_sync.v > 0.0 && self.syncstate[voice] < self.oscstate[voice] {
            let ipos = (P24 * (self.syncstate[voice] * self.pitchmult_inv * fm_inv)) as u32;
            let t = if self.setup.absolute {
                absolute_t(detune, 0.0, self.pitch) * 2.0
            } else {
                note_to_pitch_inv(detune) * 2.0
            };
            self.state[voice] = 0;
            self.last_level[voice] += self.dc_uni[voice] * (self.oscstate[voice] - self.syncstate[voice]);
            self.oscstate[voice] = self.syncstate[voice];
            self.syncstate[voice] = (self.syncstate[voice] + t).max(0.0);
            ipos
        } else {
            (P24 * (self.oscstate[voice] * self.pitchmult_inv * fm_inv)) as u32
        };

        let delay = self.at;
        let m = ((ipos >> 16) & 0xff) as usize * (FIR_N << 1);
        let lipol = (ipos & 0xffff) as f32;

        let sync = self.l_sync.v.min((12 + 72 + 72) as f32 - self.pitch);
        let t = if self.setup.absolute {
            absolute_t(detune, sync, self.pitch).max(0.01)
        } else {
            note_to_pitch_inv(detune + sync)
        };
        let t_inv = 1.0 / t;

        if self.state[voice] == 0 {
            // The widths are taken for the whole cycle at its first impulse.
            self.pwidth[voice] = self.l_pw.v;
            self.pwidth2[voice] = 2.0 * self.l_pw2.v;
        }
        let seg = segment(self.state[voice], self.last_level[voice], wf, sub, self.pwidth[voice], self.pwidth2[voice]);
        self.last_level[voice] = seg.end_level;
        let mut g = seg.g * self.out_attenuation;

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

        let old_dc = self.dc_uni[voice];
        self.dc_uni[voice] = t_inv * (1.0 + wf) * (1.0 - sub);
        self.dcbuffer[base + FIR_OFFSET] += self.dc_uni[voice] - old_dc;

        self.oscstate[voice] = (self.oscstate[voice] + t * seg.duration).max(0.0);
        self.state[voice] = (self.state[voice] + 1) & 3;
    }

    /// The next sample at twice the host's rate, left and right, with `fm`, the modulating
    /// sound's sample, multiplied by the FM depth: Surge's frequency is scaled by 1 + depth fm,
    /// held from 0.1 to 1.9.
    #[inline]
    pub fn next(&mut self, fm: f32) -> [f32; 2] {
        let fmmul = if fm.is_finite() { (1.0 + self.controls.fm_depth * fm).clamp(0.1, 1.9) } else { 1.0 };
        let a = self.pitchmult * fmmul;
        let fm_inv = 1.0 / fmmul;
        let syncing = self.l_sync.v > 0.0;
        for l in 0..self.setup.voices {
            let mut laid = 0;
            while ((syncing && self.syncstate[l] < a) || self.oscstate[l] < a) && laid < MOST_IMPULSES {
                self.convolute(l, fm_inv);
                laid += 1;
            }
            self.oscstate[l] -= a;
            if syncing {
                self.syncstate[l] -= a;
            }
        }

        let k = self.at;
        let at = self.bufpos + k;
        let hpf = self.li_hpf.at(k, BLOCK_OS);
        let oa = self.out_attenuation * self.pitchmult;
        let (b0, b1, a1) = self.character;
        self.dc += self.dcbuffer[at];
        let last = self.osc_out;
        self.osc_out = self.osc_out * hpf + (self.oscbuffer[at] - self.dc * oa);
        self.osc_out2 = self.osc_out2 * a1 + (self.osc_out * b0 + last * b1);
        let left = self.osc_out2;
        let right = if self.setup.stereo {
            let last = self.osc_out_r;
            self.osc_out_r = self.osc_out_r * hpf + (self.oscbuffer_r[at] - self.dc * oa);
            self.osc_out2_r = self.osc_out2_r * a1 + (self.osc_out_r * b0 + last * b1);
            self.osc_out2_r
        } else {
            left
        };

        self.at += 1;
        if self.at == BLOCK_OS {
            self.end_block();
        }
        [left, right]
    }

    fn end_block(&mut self) {
        let from = self.bufpos;
        self.oscbuffer[from..from + BLOCK_OS].fill(0.0);
        self.oscbuffer_r[from..from + BLOCK_OS].fill(0.0);
        self.dcbuffer[from..from + BLOCK_OS].fill(0.0);
        self.bufpos = (self.bufpos + BLOCK_OS) & (OB_LENGTH - 1);
        if self.bufpos == 0 {
            // What overhangs the end of the buffer is carried to its start.
            for buffer in [&mut self.oscbuffer, &mut self.oscbuffer_r, &mut self.dcbuffer] {
                buffer.copy_within(OB_LENGTH..OB_LENGTH + FIR_N, 0);
                buffer[OB_LENGTH..].fill(0.0);
            }
        }
        self.at = 0;
    }

    /// The host's rate it was made for.
    pub fn rate(&self) -> f64 {
        self.rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::note_of;

    const RATE: f64 = 48_000.0;

    /// Runs one oscillator at a note for `n` samples at twice the rate.
    fn run(setup: Setup, controls: Controls, note: f32, n: usize) -> Vec<[f32; 2]> {
        let mut osc = Classic::new(setup, RATE, 1);
        osc.init(note, controls);
        (0..n)
            .map(|_| {
                if osc.at_block_start() {
                    osc.begin_block(note, controls);
                }
                osc.next(0.0)
            })
            .collect()
    }

    /// The level of `hertz` in `x` at `rate`, by correlation with a sine and cosine.
    fn level(x: &[f32], hertz: f64, rate: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (k, &v) in x.iter().enumerate() {
            let w = std::f64::consts::TAU * hertz * k as f64 / rate;
            s += v as f64 * w.sin();
            c += v as f64 * w.cos();
        }
        2.0 * (s * s + c * c).sqrt() / x.len() as f64
    }

    /// Default controls make a saw at the note's pitch: its harmonics fall as 1 / n.
    #[test]
    fn the_default_is_a_saw_at_the_pitch() {
        let note = note_of(440.0);
        let made: Vec<f32> = run(Setup { retrigger: true, ..Setup::default() }, Controls::default(), note, 96_000)
            .iter()
            .skip(48_000)
            .map(|s| s[0])
            .collect();
        let rate = 2.0 * RATE;
        let first = level(&made, 440.0, rate);
        assert!(first > 0.3, "fundamental {first}");
        for n in 2..6 {
            let ratio = level(&made, 440.0 * n as f64, rate) / first;
            assert!((ratio - 1.0 / n as f64).abs() < 0.03, "harmonic {n}: {ratio}");
        }
        // Nothing between the harmonics.
        assert!(level(&made, 660.0, rate) < 0.01 * first);
    }

    /// At a shape of -1 and widths of half, a square: its even harmonics gone.
    #[test]
    fn a_shape_of_minus_one_is_a_square() {
        let note = note_of(440.0);
        let controls = Controls { shape: -1.0, ..Controls::default() };
        let made: Vec<f32> = run(Setup { retrigger: true, ..Setup::default() }, controls, note, 96_000)
            .iter()
            .skip(48_000)
            .map(|s| s[0])
            .collect();
        let rate = 2.0 * RATE;
        let first = level(&made, 440.0, rate);
        assert!(first > 0.3, "fundamental {first}");
        assert!(level(&made, 880.0, rate) < 0.01 * first);
        let third = level(&made, 1320.0, rate) / first;
        assert!((third - 1.0 / 3.0).abs() < 0.03, "third {third}");
    }

    /// The sub mix all the way is a sound an octave down.
    #[test]
    fn the_sub_is_an_octave_down() {
        let note = note_of(440.0);
        let controls = Controls { sub: 1.0, ..Controls::default() };
        let made: Vec<f32> = run(Setup { retrigger: true, ..Setup::default() }, controls, note, 96_000)
            .iter()
            .skip(48_000)
            .map(|s| s[0])
            .collect();
        let rate = 2.0 * RATE;
        assert!(level(&made, 220.0, rate) > 0.3);
    }

    /// Unison copies panned apart differ side to side, and the sound is a number throughout.
    #[test]
    fn wide_unison_differs_side_to_side() {
        let setup = Setup { voices: 4, stereo: true, ..Setup::default() };
        let made = run(setup, Controls { detune: 0.3, ..Controls::default() }, 60.0, 20_000);
        assert!(made.iter().all(|s| s[0].is_finite() && s[1].is_finite()));
        let difference: f32 = made.iter().map(|s| (s[0] - s[1]).abs()).sum();
        assert!(difference > 10.0);
    }

    /// Hard sync, swept and pushed to the top, stays a number and stays bounded.
    #[test]
    fn sync_and_extremes_stay_bounded() {
        for (note, sync) in [(0.0, 60.0), (100.0, 60.0), (148.0, 0.0), (-20.0, 30.0)] {
            let made = run(Setup::default(), Controls { sync, ..Controls::default() }, note, 20_000);
            assert!(made.iter().all(|s| s[0].is_finite() && s[0].abs() < 8.0), "note {note} sync {sync}");
        }
    }
}
