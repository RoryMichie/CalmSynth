//! Surge XT's Window oscillator, ported from Surge's WindowOscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1), with the window table it reads, Surge's resources/surge-shared/windows.wt
//! (GPL-3.0-or-later, carried here as windows.wt).
//!
//! A grain oscillator in integer arithmetic. A position runs through a window of 1024 samples once a
//! cycle of the note; each time round, a grain begins, and through the grain the window is read at
//! that position and a frame of the table at the position times the formant, so that the frame
//! repeats inside the window as the formant rises while the pitch stays the window's. Both are read
//! in 15-bit integers (table.rs) with an 8-tap windowed sinc at 256 places between samples, at a
//! mipmap level chosen once a block from how fast each is read:
//!
//! ```text
//! pos      += ratio                          16.16 fixed point, 1024 window samples a cycle
//! fpos      = (formant_mul * pos) >> 16  mod frame length
//! win       = (sum over 8 taps of sinc * window) >> 13
//! wave      = (sum over 8 taps of sinc * frame) >> 13, blended between two frames by morph
//! out      += (win * wave) >> 6              summed over the unison copies
//! sample    = out / (sqrt(voices) 2^24), then a low cut and a high cut, each a biquad
//! ```
//!
//! The frame a grain reads is chosen from morph as the grain begins; with continuous morph (Surge's
//! extended morph) it follows morph every block too and blends the two frames either side. The low
//! cut is sst-filters' BiquadFilter high pass and the high cut its LP2B low pass, at Q 0.707, their
//! coefficients set once a block and slid towards by a one-pole smoother every sample, as Surge's
//! are; each can be switched off, as Surge's can be deactivated.
//!
//! Each sample is made by itself, each copy's integer steps in Surge's order. Where it differs from
//! Surge:
//!
//! * Surge's samples (tables flagged as one-shots, played one frame a grain) are not here.
//! * The random start of each copy is drawn from a stream of its own, not the C library's `rand()`,
//!   as is the drift.
//! * The table's 15-bit integers are made from CalmSynth's float frames, which are a file's own
//!   samples to within rounding: a table Surge loaded from 16-bit integers may differ here in the
//!   last bit of a few samples.
//! * Surge's tuning tables are not here.
//!
//! Tested below (the window table read as Surge's, a grain at morph 0 is the window times the
//! frame, the formant raises the frame's harmonics and keeps the pitch, the cuts cut, unison wide
//! differs side to side, extremes bounded).

use std::sync::OnceLock;

use super::common::{DriftLfo, Lag, Random};
use super::table::{I16_TAPS, SurgeTable};
use super::{BLOCK, BLOCK_OS, MOST_UNISON, note_to_pitch, note_to_pitch_inv};
use crate::reverb1::{high_pass, low_pass_2b};

/// The most unison copies the Window oscillator plays: Surge's `MAX_UNISON - 1`.
pub const MOST_WINDOW_UNISON: usize = MOST_UNISON - 1;
/// The windows Surge offers, in its menu's order.
pub const WINDOWS: usize = 9;

/// Surge's window table, read once.
pub fn window_table() -> &'static SurgeTable {
    static TABLE: OnceLock<SurgeTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let bytes = include_bytes!("windows.wt");
        assert_eq!(&bytes[..4], b"vawt");
        let size = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let frames = u16::from_le_bytes(bytes[8..10].try_into().unwrap()) as usize;
        let data = &bytes[12..];
        let frames: Vec<Vec<i16>> = (0..frames)
            .map(|f| {
                (0..size)
                    .map(|i| {
                        let at = 2 * (f * size + i);
                        i16::from_le_bytes([data[at], data[at + 1]])
                    })
                    .collect()
            })
            .collect();
        SurgeTable::from_i15_frames(&frames)
    })
}

/// Surge's integer sinc, `sinctableI16`: 8 taps of a sinc cut off at the rate under a symmetric
/// Blackman window, in 14 bits, at 257 places between one sample and the next.
pub fn sinc_i16() -> &'static [i16; 257 * I16_TAPS] {
    static TABLE: OnceLock<[i16; 257 * I16_TAPS]> = OnceLock::new();
    TABLE.get_or_init(|| {
        use std::f64::consts::PI;
        let mut table = [0i16; 257 * I16_TAPS];
        let n = I16_TAPS;
        for j in 0..=256 {
            for i in 0..n {
                let t = -(i as f64) + n as f64 / 2.0 + j as f64 / 256.0 - 1.0;
                let w = t - (n / 2) as f64;
                let window =
                    0.42 - 0.5 * libm::cos(2.0 * PI * w / n as f64) + 0.08 * libm::cos(4.0 * PI * w / n as f64);
                let sinc = if t == 0.0 { 1.0 } else { libm::sin(PI * t) / (PI * t) };
                let val = (window * sinc) as f32;
                table[j * n + i] = (val * 16384.0) as i16;
            }
        }
        table
    })
}

/// The controls, in Surge's own units, taken once a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// Where in the table, from 0 to 1.
    pub morph: f32,
    /// Semitones, either way.
    pub formant: f32,
    /// The cuts, in hertz.
    pub low_cut: f32,
    pub high_cut: f32,
    /// Semitones, or sixteenths of a hertz where absolute.
    pub detune: f32,
    pub drift: f32,
    /// Surge's FM depth as a gain.
    pub fm_depth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            morph: 0.0,
            formant: 0.0,
            low_cut: LEAST_CUT,
            high_cut: MOST_CUT,
            detune: 0.1,
            drift: 0.0,
            fm_depth: 0.0,
        }
    }
}

/// The cuts' range, Surge's -60 to 70 semitones from 440 Hz.
pub const LEAST_CUT: f32 = 13.75;
pub const MOST_CUT: f32 = 25_087.707;

impl Controls {
    fn finite(self) -> Self {
        let d = Self::default();
        let pick = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            morph: pick(self.morph, d.morph),
            formant: pick(self.formant, d.formant).clamp(-200.0, 200.0),
            low_cut: pick(self.low_cut, d.low_cut).clamp(LEAST_CUT, MOST_CUT),
            high_cut: pick(self.high_cut, d.high_cut).clamp(LEAST_CUT, MOST_CUT),
            detune: pick(self.detune, d.detune).clamp(-1e3, 1e3),
            drift: pick(self.drift, d.drift),
            fm_depth: pick(self.fm_depth, d.fm_depth).clamp(-1e3, 1e3),
        }
    }
}

/// What is set when the oscillator is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setup {
    /// 1 to 15.
    pub voices: usize,
    pub absolute: bool,
    pub stereo: bool,
    pub retrigger: bool,
    /// Which of Surge's 9 windows.
    pub window: usize,
    /// Frames followed and blended as morph moves, Surge's extended morph; otherwise each grain
    /// takes the frame morph is at as it begins.
    pub continuous: bool,
    /// Whether the cuts are on, Surge's not deactivated.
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
            window: 0,
            continuous: false,
            low_cut: false,
            high_cut: false,
        }
    }
}

/// sst-filters' BiquadFilter as Surge's oscillators use it: transposed direct form II in doubles,
/// its coefficients slid towards their targets by a one-pole smoother every sample.
#[derive(Clone, Copy, Debug, Default)]
struct Biquad {
    /// b0, b1, b2, a1, a2 now, and where they go.
    now: [f64; 5],
    target: [f64; 5],
    started: bool,
    registers: [[f64; 2]; 2],
}

impl Biquad {
    fn set(&mut self, (a, b): ([f64; 3], [f64; 3])) {
        let inverse = 1.0 / a[0];
        self.target = [b[0] * inverse, b[1] * inverse, b[2] * inverse, a[1] * inverse, a[2] * inverse];
        if !self.started {
            self.now = self.target;
            self.started = true;
        }
    }

    /// One sample of each side, the coefficients moved first.
    #[inline]
    fn run(&mut self, x: [f32; 2]) -> [f32; 2] {
        for i in 0..5 {
            self.now[i] = self.now[i] * (1.0 - 0.004) + self.target[i] * 0.004;
        }
        let [b0, b1, b2, a1, a2] = self.now;
        let mut out = [0.0f32; 2];
        for side in 0..2 {
            let input = f64::from(x[side]);
            let [r0, r1] = &mut self.registers[side];
            let op = input * b0 + *r0;
            *r0 = input * b1 - a1 * op + *r1;
            *r1 = input * b2 - a2 * op;
            out[side] = op as f32;
        }
        out
    }

    /// What is too small to matter let go, as Surge does at the end of each 32 samples.
    fn flush(&mut self) {
        for side in &mut self.registers {
            for r in side {
                if r.abs() < 1e-30 {
                    *r = 0.0;
                }
            }
        }
    }
}

/// Surge's pan law for the Window oscillator's unison, `megapanL` and `megapanR`.
fn megapan(d: f32) -> (f32, f32) {
    let d = d.clamp(-2.0, 2.0);
    (1.0 - 0.75 * d - 0.25 * d * d, 1.0 + 0.75 * d - 0.25 * d * d)
}

/// The 64-bit product shifted down 16 bits, Surge's `BigMULr16`.
#[inline(always)]
fn big_mul_r16(a: u32, b: u32) -> u32 {
    ((a as u64 * b as u64) >> 16) as u32
}

/// The 8-tap read: `frame[at..at + 8]` against the sinc at `place`, its four pair sums added and
/// shifted down `shift` bits, in 32-bit integers as Surge's SSE2 does.
#[inline(always)]
fn read(sinc: &[i16; 257 * I16_TAPS], place: usize, frame: &[i16], at: usize, shift: u32) -> i32 {
    let kernel = &sinc[place * I16_TAPS..place * I16_TAPS + I16_TAPS];
    let taps = &frame[at..at + I16_TAPS];
    let mut sum = 0i32;
    for k in 0..I16_TAPS {
        sum = sum.wrapping_add(kernel[k] as i32 * taps[k] as i32);
    }
    sum >> shift
}

/// One Window oscillator: one of Surge's voices, with its unison copies.
#[derive(Clone, Debug)]
pub struct Window {
    setup: Setup,
    rate: f64,
    out_attenuation: f32,
    detune_bias: f32,
    detune_offset: f32,
    at: usize,

    pos: [u32; MOST_UNISON],
    ratio: [u32; MOST_UNISON],
    table: [[usize; 2]; MOST_UNISON],
    formant_mul: [u32; MOST_UNISON],
    gain: [[i32; 2]; MOST_UNISON],
    drift_lfo: [DriftLfo; MOST_UNISON],
    fm_lag: [f64; MOST_UNISON],
    fm_started: bool,
    mipmap_a: [usize; MOST_UNISON],
    mipmap_b: [usize; MOST_UNISON],

    l_morph: Lag,
    hp: Biquad,
    lp: Biquad,

    /// This block's frames, blend, formant, and each copy's pitch.
    block_table: usize,
    block_table_next: usize,
    f_table: f32,
    block_formant_mul: u32,
    block_f: [f32; MOST_UNISON],
    fm_strength: f64,

    controls: Controls,
    pitch: f32,
    random: Random,
}

impl Window {
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let voices = setup.voices.clamp(1, MOST_WINDOW_UNISON);
        window_table();
        sinc_i16();
        Self {
            setup: Setup { voices, window: setup.window.min(WINDOWS - 1), ..setup },
            rate,
            out_attenuation: 1.0 / ((voices as f32).sqrt() * 16_777_216.0),
            detune_bias: if voices == 1 { 1.0 } else { 2.0 / (voices as f32 - 1.0) },
            detune_offset: if voices == 1 { 0.0 } else { -1.0 },
            at: 0,
            pos: [0; MOST_UNISON],
            ratio: [0; MOST_UNISON],
            table: [[0; 2]; MOST_UNISON],
            formant_mul: [0; MOST_UNISON],
            gain: [[128; 2]; MOST_UNISON],
            drift_lfo: [DriftLfo::default(); MOST_UNISON],
            fm_lag: [0.0; MOST_UNISON],
            fm_started: false,
            mipmap_a: [0; MOST_UNISON],
            mipmap_b: [0; MOST_UNISON],
            l_morph: Lag::new(0.05),
            hp: Biquad::default(),
            lp: Biquad::default(),
            block_table: 0,
            block_table_next: 0,
            f_table: 0.0,
            block_formant_mul: 65536,
            block_f: [1.0; MOST_UNISON],
            fm_strength: 0.0,
            controls: Controls::default(),
            pitch: 60.0,
            random: Random::new(seed),
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The cuts' coefficients from the controls, at twice the host's rate.
    fn set_cuts(&mut self) {
        let omega = |hertz: f32| std::f64::consts::TAU * f64::from(hertz) / self.rate / 2.0;
        self.hp.set(high_pass(omega(self.controls.low_cut), 0.707));
        self.lp.set(low_pass_2b(omega(self.controls.high_cut), 0.707));
    }

    /// The voice begun at `pitch` with `controls`: Surge's `init`.
    pub fn init(&mut self, pitch: f32, controls: Controls) {
        self.controls = controls.finite();
        self.pitch = if pitch.is_finite() { pitch } else { 60.0 };
        self.at = 0;
        self.l_morph = Lag::new(0.05);
        self.l_morph.set(self.controls.morph.clamp(0.0, 1.0));
        self.l_morph.instantize();
        let size = window_table().size as u32;
        let voices = self.setup.voices;
        self.ratio = [0; MOST_UNISON];
        self.table = [[0; 2]; MOST_UNISON];
        self.formant_mul = [0; MOST_UNISON];
        self.fm_lag = [0.0; MOST_UNISON];
        self.fm_started = false;
        if voices == 1 {
            self.gain[0] = [128, 128];
            self.pos[0] = if self.setup.retrigger {
                (size + size) << 16
            } else {
                (size + (((self.random.unit() * 65536.0) as u32) & (size - 1))) << 16
            };
            self.drift_lfo[0].init(false, &mut self.random);
        } else {
            let odd = voices & 1 == 1;
            let mid = voices as f32 * 0.5 - 0.5;
            let half = voices >> 1;
            for i in 0..voices {
                let mut d = (i as f32 - mid).abs() / mid;
                if odd && i >= half {
                    d = -d;
                }
                if i & 1 == 1 {
                    d = -d;
                }
                let (l, r) = megapan(d);
                self.gain[i] = [((128.0 * l) as i32).clamp(0, 255), ((128.0 * r) as i32).clamp(0, 255)];
                self.pos[i] = if self.setup.retrigger {
                    (size + (size * i as u32) / voices as u32) << 16
                } else {
                    (size + (((self.random.unit() * 65536.0) as u32) & (size - 1))) << 16
                };
                // Surge's Window oscillator has always begun its copies' drift a little off nothing.
                self.drift_lfo[i].init(true, &mut self.random);
            }
        }
        self.hp = Biquad::default();
        self.lp = Biquad::default();
        self.set_cuts();
    }

    /// The block begins at `pitch` with `controls`, reading `wave`: Surge's `process_block` before
    /// its samples.
    pub fn begin_block(&mut self, wave: &SurgeTable, pitch: f32, controls: Controls) {
        self.controls = controls.finite();
        if pitch.is_finite() {
            self.pitch = pitch;
        }
        self.l_morph.set(self.controls.morph.clamp(0.0, 1.0));
        self.l_morph.process();
        let detune = if self.setup.absolute {
            self.controls.detune * note_to_pitch_inv(self.pitch.min(148.0)) * 16.0 / 0.9443
        } else {
            self.controls.detune
        };
        let fd = self.controls.fm_depth as f64;
        self.fm_strength = 32.0 * std::f64::consts::PI * fd * fd * fd;
        let window_size = window_table().size as f32;
        let samplerate_inv = (1.0 / self.rate) as f32;
        for l in 0..self.setup.voices {
            self.drift_lfo[l].next(&mut self.random);
            let f = note_to_pitch(
                self.pitch
                    + self.controls.drift * self.drift_lfo[l].val()
                    + detune * (self.detune_offset + self.detune_bias * l as f32),
            );
            self.block_f[l] = f;
            self.ratio[l] = Self::ratio_of(f, window_size, samplerate_inv);
        }

        let n = wave.frames;
        let product = n as f32 * self.l_morph.v;
        self.block_table = (product as i32).clamp(0, n as i32 - 1) as usize;
        self.block_table_next = (self.block_table + 1).min(n - 1);
        self.f_table = if self.setup.continuous { (product - self.block_table as f32).clamp(0.0, 1.0) } else { 0.0 };

        let mut formant_mul = (65536.0 * note_to_pitch(self.controls.formant)) as i32;
        let po2 = window_table().size_po2() as i32 - wave.size_po2() as i32;
        formant_mul = if po2 < 0 { (formant_mul << -po2).max(1) } else { (formant_mul >> po2).max(1) };
        self.block_formant_mul = formant_mul as u32;
        self.set_cuts();
    }

    /// The step a sample through the window at `f` times note 0's frequency, `Float2Int` of it.
    #[inline]
    fn ratio_of(f: f32, window_size: f32, samplerate_inv: f32) -> u32 {
        let x = 8.175_799_f32 * 32768.0 * f * window_size * samplerate_inv;
        (x + 0.5).clamp(0.0, i32::MAX as f32) as i32 as u32
    }

    /// Each copy's frames and mipmaps for the block, from its step at the block's first sample.
    fn begin_voices(&mut self, wave: &SurgeTable, first_ratio: &[u32; MOST_UNISON]) {
        let n = wave.frames;
        for so in 0..self.setup.voices {
            if self.table[so][0] >= n || self.setup.continuous {
                self.table[so][0] = self.block_table;
            }
            if self.table[so][1] >= n || self.setup.continuous {
                self.table[so][1] = self.block_table_next;
            }
            let ratio = first_ratio[so];
            let bs = big_mul_r16(ratio, 3u32.wrapping_mul(self.block_formant_mul));
            self.mipmap_b[so] = if bs > 0 {
                (32 - bs.leading_zeros() as i32 - 18).clamp(0, wave.size_po2() as i32 - 1) as usize
            } else {
                0
            };
            let ratio3 = 3u32.wrapping_mul(ratio);
            self.mipmap_a[so] = if ratio3 > 0 {
                (32 - ratio3.leading_zeros() as i32 - 18).clamp(0, window_table().size_po2() as i32 - 1) as usize
            } else {
                0
            };
        }
    }

    /// The next sample at twice the host's rate, left and right, reading `wave`, with `fm` the
    /// modulator's sample.
    #[inline]
    pub fn next(&mut self, wave: &SurgeTable, fm: f32) -> [f32; 2] {
        let fm_on = self.controls.fm_depth != 0.0;
        let fm = if fm.is_finite() { f64::from(fm) } else { 0.0 };
        let window_size = window_table().size as f32;
        let samplerate_inv = (1.0 / self.rate) as f32;
        let mut step = [0u32; MOST_UNISON];
        for l in 0..self.setup.voices {
            step[l] = if fm_on {
                if !self.fm_started {
                    self.fm_lag[l] = self.fm_strength;
                }
                let fmadj = (1.0 + self.fm_lag[l] * fm) as f32;
                let x = 8.175_799_f32 * 32768.0 * self.block_f[l] * fmadj * window_size * samplerate_inv;
                // A step made negative by deep FM runs the window backwards, as Surge's does.
                let ratio = (x + 0.5) as i32 as u32;
                self.fm_lag[l] = self.fm_lag[l] * (1.0 - 0.004) + self.fm_strength * 0.004;
                ratio
            } else {
                self.ratio[l]
            };
        }
        if fm_on {
            self.fm_started = true;
        }
        if self.at == 0 {
            self.begin_voices(wave, &step);
        }

        let windows = window_table();
        let sinc = sinc_i16();
        let size_mask = ((wave.size as u32) << 16).wrapping_sub(1);
        let size_mask_win = ((windows.size as u32) << 16) - 1;
        let window = self.setup.window;
        let (mut out_l, mut out_r) = (0i32, 0i32);
        for so in 0..self.setup.voices {
            let mut pos = self.pos[so].wrapping_add(step[so]);
            if pos & !size_mask_win != 0 {
                self.formant_mul[so] = self.block_formant_mul;
                self.table[so] = [self.block_table, self.block_table_next];
                pos &= size_mask_win;
            }
            self.pos[so] = pos;
            let (ma, mb) = (self.mipmap_a[so], self.mipmap_b[so]);
            let win_pos = (pos >> (16 + ma)) as usize;
            let win_spos = ((pos >> (8 + ma)) & 0xFF) as usize;
            let fpos = big_mul_r16(self.formant_mul[so], pos) & size_mask;
            let mpos = (fpos >> (16 + mb)) as usize;
            let mspos = ((fpos >> (8 + mb)) & 0xFF) as usize;

            let i_win = read(sinc, win_spos, windows.frame_i16(ma, window), win_pos, 13);
            let mut i_wave = read(sinc, mspos, wave.frame_i16(mb, self.table[so][0]), mpos, 13);
            let i_wave_p1 = read(sinc, mspos, wave.frame_i16(mb, self.table[so][1]), mpos, 13);
            i_wave = ((1.0 - self.f_table) * i_wave as f32 + self.f_table * i_wave_p1 as f32) as i32;

            if self.setup.stereo {
                let out = i_win.wrapping_mul(i_wave) >> 7;
                out_l = out_l.wrapping_add(out.wrapping_mul(self.gain[so][0]) >> 6);
                out_r = out_r.wrapping_add(out.wrapping_mul(self.gain[so][1]) >> 6);
            } else {
                out_l = out_l.wrapping_add(i_win.wrapping_mul(i_wave) >> 6);
            }
        }

        let mut sample = [out_l as f32 * self.out_attenuation, out_r as f32 * self.out_attenuation];
        if !self.setup.stereo {
            sample[1] = 0.0;
        }
        if self.setup.low_cut {
            sample = self.hp.run(sample);
        }
        if self.setup.high_cut {
            sample = self.lp.run(sample);
        }
        self.at += 1;
        if self.at % BLOCK == 0 {
            self.hp.flush();
            self.lp.flush();
        }
        if self.at == BLOCK_OS {
            self.at = 0;
        }
        if self.setup.stereo { sample } else { [sample[0], sample[0]] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::note_of;

    const RATE: f64 = 48_000.0;

    fn sine_table(size: usize) -> SurgeTable {
        let frame: Vec<f32> = (0..size).map(|i| (std::f32::consts::TAU * i as f32 / size as f32).sin()).collect();
        SurgeTable::from_frames(&[frame])
    }

    fn run(wave: &SurgeTable, setup: Setup, controls: Controls, note: f32, n: usize) -> Vec<[f32; 2]> {
        let mut osc = Window::new(setup, RATE, 1);
        osc.init(note, controls);
        (0..n)
            .map(|_| {
                if osc.at_block_start() {
                    osc.begin_block(wave, note, controls);
                }
                osc.next(wave, 0.0)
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

    #[test]
    fn the_window_table_is_surges() {
        let table = window_table();
        assert_eq!((table.size, table.frames), (1024, 9));
        // The first window, a Hann-like bump: silent at its ends, loudest in its middle.
        let first = table.frame_i16(0, 0);
        let middle = first[512 + 4];
        assert!(middle > 8000, "{middle}");
        assert!(first[4].abs() < 200 && first[1023 + 4].abs() < 200);
        // The integer sinc's middle place passes what is low at about unity.
        let sinc = sinc_i16();
        let sum: i32 = sinc[128 * 8..129 * 8].iter().map(|&x| x as i32).sum();
        assert!((sum - 16384).abs() < 400, "{sum}");
    }

    /// At morph 0 and no formant, each grain is the window times one cycle of the frame: a sine
    /// through a window is a sine at the pitch with a little of its neighbours, nothing between.
    #[test]
    fn a_grain_is_the_window_times_the_frame() {
        let wave = sine_table(1024);
        let note = note_of(220.0);
        let made: Vec<f32> =
            run(&wave, Setup { retrigger: true, ..Setup::default() }, Controls::default(), note, 96_000)
                .iter()
                .skip(48_000)
                .map(|s| s[0])
                .collect();
        let rate = 2.0 * RATE;
        let first = level(&made, 220.0, rate);
        assert!(first > 0.05, "fundamental {first}");
        assert!(level(&made, 330.0, rate) < 0.01 * first);
        assert!(level(&made, 6.0 * 220.0, rate) < 0.1 * first);
    }

    /// A formant of an octave plays two cycles of the frame in each window: the pitch stays, and
    /// what was at the fundamental moves to the second harmonic.
    #[test]
    fn the_formant_raises_the_harmonics_and_keeps_the_pitch() {
        let wave = sine_table(1024);
        let note = note_of(220.0);
        let controls = Controls { formant: 12.0, ..Controls::default() };
        let made: Vec<f32> = run(&wave, Setup { retrigger: true, ..Setup::default() }, controls, note, 96_000)
            .iter()
            .skip(48_000)
            .map(|s| s[0])
            .collect();
        let rate = 2.0 * RATE;
        let second = level(&made, 440.0, rate);
        assert!(second > 2.0 * level(&made, 220.0, rate), "{second}");
        assert!(level(&made, 330.0, rate) < 0.01 * second);
    }

    #[test]
    fn the_cuts_cut() {
        let wave = sine_table(1024);
        let note = note_of(220.0);
        let rate = 2.0 * RATE;
        let plain: Vec<f32> =
            run(&wave, Setup::default(), Controls::default(), note, 48_000).iter().skip(24_000).map(|s| s[0]).collect();
        let setup = Setup { low_cut: true, high_cut: true, ..Setup::default() };
        let controls = Controls { low_cut: 1000.0, high_cut: 2000.0, ..Controls::default() };
        let cut: Vec<f32> = run(&wave, setup, controls, note, 48_000).iter().skip(24_000).map(|s| s[0]).collect();
        let (a, b) = (level(&plain, 220.0, rate), level(&cut, 220.0, rate));
        assert!(b < 0.1 * a, "{b} against {a}");
    }

    #[test]
    fn wide_unison_differs_side_to_side_and_extremes_stay_bounded() {
        let wave = sine_table(256);
        let setup = Setup { voices: 5, stereo: true, ..Setup::default() };
        let made = run(&wave, setup, Controls { detune: 0.3, ..Controls::default() }, 60.0, 20_000);
        let difference: f32 = made.iter().map(|s| (s[0] - s[1]).abs()).sum();
        assert!(difference > 1.0);
        for (note, formant) in [(-40.0, -60.0), (150.0, 60.0), (60.0, 200.0), (130.0, -200.0)] {
            let made = run(&wave, setup, Controls { formant, ..Controls::default() }, note, 10_000);
            assert!(made.iter().all(|s| s[0].is_finite() && s[0].abs() < 4.0), "note {note} formant {formant}");
        }
    }
}
