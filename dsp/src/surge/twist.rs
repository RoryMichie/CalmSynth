//! Surge XT's Twist oscillator, ported from Surge's TwistOscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1): Mutable Instruments' Plaits (crate::plaits) run at its own 48 kHz and
//! resampled to Surge's rate, twice the host's, by sst-basic-blocks' Lanczos resampler
//! (lanczos.rs).
//!
//! Once a block of 64 samples at twice the host's rate:
//!
//! ```text
//! note       = max(pitch, -24) + drift * drift_lfo
//! harmonics, timbre, morph, aux mix: lags toward the new values (Surge's -100..100 % as 0..1)
//! sub-block  = 1 sample if the LPG is on or FM is routed here, else 4
//! while the resampler wants more input to make 64 outputs:
//!     Plaits renders a sub-block with the lags' values, then each lag takes a step
//!     each sample (out / 32768, aux / 32768) is pushed into the resampler
//! 64 outputs are read; OUT and AUX are mixed by aux mix (or panned, Surge's extended range)
//! ```
//!
//! With the LPG on, Plaits' trigger is the voice's gate, so its envelope strikes at the note and
//! its LPG decays; Surge counts the LPG's block as Plaits' sub-block, one sample, though Plaits
//! counts its envelopes in blocks of 12, so its envelopes run twelve times as fast as on the
//! module (Surge issue 6760, kept in Surge for old patches' sake, and here). FM goes the other way:
//! the modulator, brought down to 48 kHz by a second resampler, is read a sample to each Plaits
//! sub-block from a ring that lags it by 32 samples, scaled to 137 notes, and Plaits' FM amount
//! is Surge's FM depth in Surge's decibels, 18 log2(gain), from -143.5 to 71.7 taken as 0 to 1.
//! A voice begins by running Plaits through a cycle or so of the note (between 1 and 2 cycles, at
//! random, unless retriggered) and throwing it away.
//!
//! Where it differs from Surge:
//!
//! * The FM input of a block is resampled and laid into the ring at the start of the next block,
//!   not of its own, so that the oscillator need not wait a block for its input; the ring's lag of
//!   32 samples at 48 kHz holds, so what Plaits reads is, except at the edges of a block, what
//!   Surge's reads a block later: the FM comes 32 host samples later than Surge's.
//! * Plaits' random numbers, the random start's length and the drift come from streams of the
//!   oscillator's own (plaits/stmlib.rs and common.rs say why).
//! * Surge's tuning tables are not here: the note is the note.
//!
//! Tested in the tests below (each engine sounds at the note, the LPG closes after the gate, the
//! aux mix and pan) and testing/tests/surge.rs.

use super::BLOCK_OS;
use super::common::{Character, DriftLfo, Lag, Random};
use super::lanczos::Lanczos;
use crate::plaits::voice::{Modulations, Patch, Voice};

/// The controls, in Plaits' units.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Controls {
    /// From 0 to 1: Surge's Harmonics, Timbre and Morph, -100 % to 100 %.
    pub harmonics: f32,
    pub timbre: f32,
    pub morph: f32,
    /// From 0 to 1: Surge's Aux Mix, -100 % to 100 % (all OUT to all AUX, or panned).
    pub aux_mix: f32,
    /// From 0 to 1: Surge's LPG Response and LPG Decay.
    pub lpg_response: f32,
    pub lpg_decay: f32,
    pub drift: f32,
    /// Surge's FM depth as a gain.
    pub fm_depth: f32,
}

impl Controls {
    fn finite(self) -> Self {
        let pick = |x: f32, limit: f32| if x.is_finite() { x.clamp(-limit, limit) } else { 0.0 };
        Self {
            harmonics: pick(self.harmonics, 1e3),
            timbre: pick(self.timbre, 1e3),
            morph: pick(self.morph, 1e3),
            aux_mix: pick(self.aux_mix, 1e3),
            lpg_response: pick(self.lpg_response, 1e3),
            lpg_decay: pick(self.lpg_decay, 1e3),
            drift: pick(self.drift, 1e3),
            fm_depth: pick(self.fm_depth, 1e6),
        }
    }
}

/// What is set when the oscillator is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    /// Plaits' engine, 0 to 15, in Surge's order (plaits::engines::NAMES).
    pub engine: usize,
    /// The LPG on: Surge's LPG Response not deactivated.
    pub lpg: bool,
    /// Aux mix pans OUT and AUX apart rather than mixing them (Surge's extended range).
    pub pan: bool,
    /// Surge's FM routed to this oscillator.
    pub fm: bool,
    pub retrigger: bool,
    pub character: Character,
}

impl Default for Setup {
    fn default() -> Self {
        Self { engine: 0, lpg: false, pan: false, fm: false, retrigger: false, character: Character::Neutral }
    }
}

const FM_RING: usize = BLOCK_OS << 1;
const PLAITS_RATE: f32 = 48_000.0;
/// Plaits' sub-blocks are at most 12 samples, Surge's max_subblock.
const MAX_SUBBLOCK: usize = 12;

/// One Twist oscillator, one voice of Surge's.
pub struct Twist {
    setup: Setup,
    rate_os: f64,
    voice: Voice,
    patch: Patch,
    modulations: Modulations,
    lanczos: Lanczos,
    fm_down: Lanczos,
    fm_ring: [f32; FM_RING],
    fm_wp: usize,
    fm_rp: usize,
    fm_pending: [f32; BLOCK_OS],
    harm: Lag,
    timb: Lag,
    morph: Lag,
    lpgcol: Lag,
    lpgdec: Lag,
    auxmix: Lag,
    drift_lfo: DriftLfo,
    character: (f32, f32, f32),
    character_on: bool,
    char_x: [f32; 2],
    char_y: [f32; 2],
    char_started: bool,
    out: [[f32; BLOCK_OS]; 2],
    at: usize,
    random: Random,
}

impl Twist {
    /// Bytes [`Twist::new`] allocates.
    pub fn memory(engine: usize) -> usize {
        size_of::<Self>() + 2 * Lanczos::MEMORY + Voice::engine_memory(engine)
    }

    /// At `rate`, the host's sample rate.
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let rate_os = 2.0 * rate;
        let mut random = Random::new(seed);
        let plaits_seed = (random.unit() * 16_777_216.0) as u32 ^ (seed as u32).wrapping_mul(2_654_435_761);
        let character = setup.character.coefficients(rate);
        Self {
            setup,
            rate_os,
            voice: Voice::new(setup.engine, plaits_seed),
            patch: Patch::default(),
            modulations: Modulations::default(),
            lanczos: Lanczos::new(PLAITS_RATE, rate_os as f32),
            fm_down: Lanczos::new(rate_os as f32, PLAITS_RATE),
            fm_ring: [0.0; FM_RING],
            fm_wp: 0,
            fm_rp: 0,
            fm_pending: [0.0; BLOCK_OS],
            harm: Lag::new(0.004),
            timb: Lag::new(0.004),
            morph: Lag::new(0.004),
            lpgcol: Lag::new(0.004),
            lpgdec: Lag::new(0.004),
            auxmix: Lag::new(0.004),
            drift_lfo: DriftLfo::default(),
            character,
            character_on: setup.character != Character::Neutral,
            char_x: [0.0; 2],
            char_y: [0.0; 2],
            char_started: false,
            out: [[0.0; BLOCK_OS]; 2],
            at: 0,
            random,
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The voice begun at `pitch`, a note as Surge numbers them, with `gate` the key's, as Surge
    /// makes an oscillator afresh for each voice.
    pub fn init(&mut self, pitch: f32, controls: Controls, gate: bool) {
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        self.voice.init();
        self.patch = Patch::default();
        self.modulations = Modulations::default();
        self.lanczos.clear();
        self.fm_down.clear();
        for lag in
            [&mut self.harm, &mut self.timb, &mut self.morph, &mut self.lpgcol, &mut self.lpgdec, &mut self.auxmix]
        {
            *lag = Lag::new(0.004);
        }
        self.drift_lfo.init(true, &mut self.random);
        self.char_started = false;
        self.fm_pending = [0.0; BLOCK_OS];

        let tpitch = pitch.max(-24.0);
        let dphase = f64::from(super::NOTE_ZERO_HERTZ as f32 * super::note_to_pitch(tpitch)) / self.rate_os;
        let mut cycle = (1.0 / dphase).max(1.0);
        let mut guard = 0;
        while cycle < 10.0 && guard < 64 {
            cycle *= 2.0;
            guard += 1;
        }
        if !self.setup.retrigger {
            cycle *= 1.0 + f64::from(self.random.unit());
        }
        self.fm_ring = [0.0; FM_RING];
        self.fm_rp = 0;
        self.fm_wp = (BLOCK_OS as f64 * 48_000.0 / self.rate_os) as usize & (FM_RING - 1);
        self.at = 0;
        let throwaway = (cycle.ceil() as usize).min(1 << 16);
        self.process_block(pitch, controls.finite(), gate, Some(throwaway));
    }

    /// The block begins at `pitch` with `gate`, the key's.
    pub fn begin_block(&mut self, pitch: f32, controls: Controls, gate: bool) {
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        self.process_block(pitch, controls.finite(), gate, None);
    }

    /// The FM input's sample at twice the host's rate, taken into the next block.
    #[inline]
    pub fn push_fm(&mut self, fm: f32) {
        self.fm_pending[self.at] = if fm.is_finite() { fm.clamp(-1e3, 1e3) } else { 0.0 };
    }

    /// The next sample at twice the host's rate, left and right.
    #[inline]
    pub fn next(&mut self) -> [f32; 2] {
        let s = [self.out[0][self.at], self.out[1][self.at]];
        self.at += 1;
        if self.at == BLOCK_OS {
            self.at = 0;
        }
        s
    }

    fn process_block(&mut self, pitch: f32, c: Controls, gate: bool, throwaway: Option<usize>) {
        let fm = self.setup.fm && throwaway.is_none();
        let pitch = pitch.max(-24.0);
        let driftv = self.drift_lfo.next(&mut self.random);
        let drift = if throwaway.is_some() { 0.0 } else { c.drift };
        self.patch.note = pitch + drift * driftv;
        self.patch.engine = self.setup.engine as i32;

        self.harm.set(c.harmonics.clamp(0.0, 1.0));
        self.timb.set(c.timbre.clamp(0.0, 1.0));
        self.morph.set(c.morph.clamp(0.0, 1.0));
        self.lpgcol.set(c.lpg_response.clamp(0.0, 1.0));
        self.lpgdec.set(c.lpg_decay.clamp(0.0, 1.0));
        self.auxmix.set(c.aux_mix.clamp(0.0, 1.0));

        let lpg = self.setup.lpg;
        let subblock = if lpg || fm { 1 } else { 4 };

        let mut norm_fm_depth = 0.0;
        if fm {
            for i in 0..BLOCK_OS {
                self.fm_down.push(self.fm_pending[i], 0.0);
            }
            const BL: f32 = -143.5;
            const BHI: f32 = 71.7;
            let oos = 1.0 / (BHI - BL);
            let db = (18.0 * libm::log2f(c.fm_depth)).clamp(-192.0, 96.0);
            let adb = db.clamp(BL, BHI);
            norm_fm_depth = ((adb - BL) * oos).clamp(0.0, 1.0);
            let mut l = [0.0f32; BLOCK_OS << 2];
            let mut r = [0.0f32; BLOCK_OS << 2];
            let generated = self.fm_down.populate_next(&mut l, &mut r);
            for &x in &l[..generated] {
                self.fm_ring[self.fm_wp] = x;
                self.fm_wp = (self.fm_wp + 1) & (FM_RING - 1);
            }
        }

        let required = throwaway.unwrap_or(BLOCK_OS);
        let mut total = required as i64 - self.lanczos.inputs_required(required) as i64;

        if lpg {
            self.modulations.trigger = if gate { 1.0 } else { 0.0 };
            self.modulations.trigger_patched = true;
        }

        let mut out16 = [0i16; MAX_SUBBLOCK];
        let mut aux16 = [0i16; MAX_SUBBLOCK];
        let mut guard = 0;
        while total < required as i64 && guard < 1 << 16 {
            guard += 1;
            self.patch.harmonics = self.harm.v;
            self.patch.timbre = self.timb.v;
            self.patch.morph = self.morph.v;
            self.patch.decay = self.lpgdec.v;
            self.patch.lpg_colour = self.lpgcol.v;
            self.harm.process();
            self.timb.process();
            self.morph.process();
            self.lpgdec.process();
            self.lpgcol.process();
            if fm {
                self.modulations.frequency_patched = true;
                self.modulations.frequency = 137.0 * self.fm_ring[self.fm_rp];
                self.fm_rp = (self.fm_rp + 1) & (FM_RING - 1);
                self.patch.frequency_modulation_amount = norm_fm_depth;
            } else {
                self.modulations.frequency_patched = false;
                self.patch.frequency_modulation_amount = 0.0;
            }
            self.voice.render(&self.patch, &self.modulations, &mut out16[..subblock], &mut aux16[..subblock]);
            for i in 0..subblock {
                self.lanczos.push(f32::from(out16[i]) / 32768.0, f32::from(aux16[i]) / 32768.0);
            }
            total = required as i64 - self.lanczos.inputs_required(required) as i64;
        }

        if throwaway.is_some() {
            self.lanczos.advance_read_pointer(required);
        } else {
            let mut tl = [0.0f32; BLOCK_OS];
            let mut tr = [0.0f32; BLOCK_OS];
            self.lanczos.populate_block(&mut tl, &mut tr);
            for i in 0..BLOCK_OS {
                let a = self.auxmix.v;
                if self.setup.pan {
                    self.out[0][i] = a * tl[i] + (1.0 - a) * tr[i];
                    self.out[1][i] = a * tr[i] + (1.0 - a) * tl[i];
                } else {
                    let o = a * tr[i] + (1.0 - a) * tl[i];
                    self.out[0][i] = o;
                    self.out[1][i] = o;
                }
                self.auxmix.process();
            }
        }
        self.lanczos.renormalize_phases();

        if throwaway.is_none() && self.character_on {
            let (b0, b1, a1) = self.character;
            for i in 0..BLOCK_OS {
                for side in 0..2 {
                    let x = self.out[side][i];
                    if !self.char_started {
                        self.char_x = [self.out[0][i], self.out[1][i]];
                        self.char_y = self.char_x;
                        self.char_started = true;
                    }
                    let y = a1 * self.char_y[side] + b0 * x + b1 * self.char_x[side];
                    self.char_y[side] = y;
                    self.char_x[side] = x;
                    self.out[side][i] = y;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(setup: Setup, controls: Controls, note: f32, gate_for: usize, blocks: usize) -> Vec<f32> {
        let mut osc = Twist::new(setup, 48_000.0, 3);
        osc.init(note, controls, true);
        let mut out = Vec::new();
        for b in 0..blocks {
            osc.begin_block(note, controls, b < gate_for);
            for _ in 0..BLOCK_OS {
                out.push(osc.next()[0]);
            }
        }
        out
    }

    /// The strength of `f` hertz in `x` at 96 kHz, by correlation.
    fn level(x: &[f32], f: f64) -> f64 {
        let w = 2.0 * std::f64::consts::PI * f / 96_000.0;
        let (mut s, mut c) = (0.0, 0.0);
        for (n, &v) in x.iter().enumerate() {
            s += f64::from(v) * (w * n as f64).sin();
            c += f64::from(v) * (w * n as f64).cos();
        }
        2.0 * (s * s + c * c).sqrt() / x.len() as f64
    }

    #[test]
    fn the_pitched_engines_sound_at_the_note() {
        let controls = Controls { harmonics: 0.5, timbre: 0.5, morph: 0.5, ..Controls::default() };
        for engine in [0, 1, 2, 3, 4, 5] {
            let setup = Setup { engine, ..Setup::default() };
            // The harmonic engine's peak is at timbre, the fundamental for 0, and narrowest at
            // the top of morph.
            let controls =
                if engine == 4 { Controls { timbre: 0.0, morph: 1.0, harmonics: 0.0, ..controls } } else { controls };
            let x = render(setup, controls, 57.0, 1000, 200);
            let tail = &x[x.len() - 9600..];
            let at = level(tail, 220.0);
            let off = level(tail, 220.0 * 1.0595);
            assert!(at > 0.01 && at > 4.0 * off, "engine {engine}: {at} at the note, {off} beside it");
            assert!(x.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn the_lpg_closes_after_the_gate() {
        let setup = Setup { engine: 0, lpg: true, ..Setup::default() };
        let controls = Controls { lpg_decay: 0.5, lpg_response: 0.5, ..Controls::default() };
        let x = render(setup, controls, 60.0, 50, 600);
        let rms = |s: &[f32]| (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt();
        let early = rms(&x[640..3200]);
        let late = rms(&x[x.len() - 3200..]);
        assert!(early > 0.01, "{early}");
        assert!(late < early * 0.01, "{late} against {early}");
    }

    #[test]
    fn aux_mix_moves_from_out_to_aux() {
        // The FM engine's AUX is its sub an octave below.
        let setup = Setup { engine: 2, ..Setup::default() };
        let controls = Controls { harmonics: 0.5, timbre: 0.0, morph: 0.5, aux_mix: 1.0, ..Controls::default() };
        let x = render(setup, controls, 69.0, 1000, 300);
        let tail = &x[x.len() - 9600..];
        assert!(level(tail, 220.0) > 4.0 * level(tail, 440.0));
    }
}
