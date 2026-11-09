//! Surge XT's Alias oscillator, ported from Surge's AliasOscillator.cpp (GPL-3.0-or-later;
//! CREDITS.md, section 1). "This oscillator is intentionally bad!", says its source: it is made to
//! alias.
//!
//! A 32-bit phase counter, whose top 8 bits make a byte each sample, nothing band-limited:
//!
//! ```text
//! upper  = phase >> 24                  (pulse: phase * wrap first, a fake hard sync)
//! masked = upper xor mask
//! ramp:   masked, folded to 255 - it above the threshold (a triangle)
//! pulse:  255 above the threshold, 0 below
//! noise:  an 8-bit xorshift stepped as the phase moves, every (threshold | 8) steps
//! byte   = (byte * wrap) mod 256        wrap from 1 to 16, but for pulse and noise
//! sine, TX, additive, memory, audio in: the byte, past the threshold moved up to 127 above
//!         it, indexes a table of 256 bytes, read backwards
//! out    = (byte - 127) / 255, crushed to 2^bits levels below 8 bits
//! ```
//!
//! The tables are Surge's 8-bit sine; its seven "TX" sines, shaped quadrant by quadrant as the
//! Sine oscillator's waveshapes 28, 2, 29, 4, 30, 6, and 31 are; the additive wave, 16 harmonics of
//! the 8-bit sine at amplitudes set by the player, summed in 8.8 fixed point; and the "memory"
//! waves, which read bytes of Surge's own memory as a wave.
//!
//! Where it differs from Surge, which matters most for the memory waves, since memory is Surge's
//! own and not reproducible:
//!
//! * Alias Mem reads the oscillator object's first 256 bytes. In Surge these are its pointer to
//!   its class's table of methods (8 bytes, an address that changes from run to run), 8 bytes of
//!   padding, and then the first 60 samples of its own output buffer as 32-bit floats: the samples
//!   this block has made so far, and past them the last block's, finished. Here the pointer and
//!   padding read as zeros, and the samples are read as Surge's are: the oscillator plays its own
//!   recent output, bytewise, as a wave.
//! * Step Seq Mem reads the first 256 bytes of the scene's step sequencers' storage: here the bytes
//!   of three untouched step sequencers (16 steps of 0, loop from 0 to 15, no shuffle, no
//!   triggers), as Surge's are in any patch whose first three step sequencers were never edited.
//! * Osc Mem, Scene Mem, and DAW Chunk Mem read Surge's oscillator storage (C++ objects of
//!   parameters, names, and strings), the scene's stored parameter values, and its editor's saved
//!   state, none of which CalmSynth has. They play as Alias Mem does here, said so in the module.
//! * Audio In reads Surge's input, raised to twice the rate, a block at a time, its left and right
//!   bytes interleaved into the table as each block begins. Here it is the module's audio in input,
//!   raised the same way, and the table is made from the block before, so that nothing waits on
//!   the input: the table is 64 samples (at twice the rate) later than Surge's.
//! * The random start of each copy, each copy's noise seed, and the drift are drawn from a stream
//!   of the oscillator's own, not the C library's `rand()`.
//! * Surge's tuning tables are not here.
//!
//! Where Surge's C++ converts a float or a double too big for its integer type, which the language
//! leaves undefined, the port does what Surge's compiled x86-64 code does: it converts through a
//! 64-bit integer and keeps the low bits.
//!
//! Tested below (the sine's table and its pitch, the ramp, the pulse's width by the threshold, the
//! additive table's harmonics, the crush, the memory waves, extremes bounded).

use std::sync::OnceLock;

use super::common::{Character, DriftLfo, Random, Unison};
use super::{BLOCK_OS, MOST_UNISON, NOTE_ZERO_HERTZ, note_to_pitch};

/// Surge's waves, in the order it saves them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Sine,
    Ramp,
    Pulse,
    Noise,
    AliasMem,
    OscMem,
    SceneMem,
    DawChunkMem,
    StepSeqMem,
    AudioIn,
    Tx2,
    Tx3,
    Tx4,
    Tx5,
    Tx6,
    Tx7,
    Tx8,
    Additive,
}

impl Wave {
    pub const ALL: [Wave; 18] = [
        Wave::Sine,
        Wave::Ramp,
        Wave::Pulse,
        Wave::Noise,
        Wave::AliasMem,
        Wave::OscMem,
        Wave::SceneMem,
        Wave::DawChunkMem,
        Wave::StepSeqMem,
        Wave::AudioIn,
        Wave::Tx2,
        Wave::Tx3,
        Wave::Tx4,
        Wave::Tx5,
        Wave::Tx6,
        Wave::Tx7,
        Wave::Tx8,
        Wave::Additive,
    ];

    /// Surge's index for it, as a patch saves it.
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&w| w == self).unwrap()
    }

    /// Whether it reads a table of 256 bytes.
    fn table_mode(self) -> bool {
        !matches!(self, Wave::Ramp | Wave::Pulse | Wave::Noise)
    }
}

/// How many harmonics the additive wave has.
pub const HARMONICS: usize = 16;

/// Surge's 8-bit sine, `alias_sinetable`.
const SINE: [u8; 256] = [
    0x7F, 0x82, 0x85, 0x88, 0x8B, 0x8F, 0x92, 0x95, 0x98, 0x9B, 0x9E, 0xA1, 0xA4, 0xA7, 0xAA, 0xAD, 0xB0, 0xB3, 0xB6,
    0xB8, 0xBB, 0xBE, 0xC1, 0xC3, 0xC6, 0xC8, 0xCB, 0xCD, 0xD0, 0xD2, 0xD5, 0xD7, 0xD9, 0xDB, 0xDD, 0xE0, 0xE2, 0xE4,
    0xE5, 0xE7, 0xE9, 0xEB, 0xEC, 0xEE, 0xEF, 0xF1, 0xF2, 0xF4, 0xF5, 0xF6, 0xF7, 0xF8, 0xF9, 0xFA, 0xFB, 0xFB, 0xFC,
    0xFD, 0xFD, 0xFE, 0xFE, 0xFE, 0xFE, 0xFE, 0xFF, 0xFE, 0xFE, 0xFE, 0xFE, 0xFE, 0xFD, 0xFD, 0xFC, 0xFB, 0xFB, 0xFA,
    0xF9, 0xF8, 0xF7, 0xF6, 0xF5, 0xF4, 0xF2, 0xF1, 0xEF, 0xEE, 0xEC, 0xEB, 0xE9, 0xE7, 0xE5, 0xE4, 0xE2, 0xE0, 0xDD,
    0xDB, 0xD9, 0xD7, 0xD5, 0xD2, 0xD0, 0xCD, 0xCB, 0xC8, 0xC6, 0xC3, 0xC1, 0xBE, 0xBB, 0xB8, 0xB6, 0xB3, 0xB0, 0xAD,
    0xAA, 0xA7, 0xA4, 0xA1, 0x9E, 0x9B, 0x98, 0x95, 0x92, 0x8F, 0x8B, 0x88, 0x85, 0x82, 0x7F, 0x7C, 0x79, 0x76, 0x73,
    0x6F, 0x6C, 0x69, 0x66, 0x63, 0x60, 0x5D, 0x5A, 0x57, 0x54, 0x51, 0x4E, 0x4B, 0x48, 0x46, 0x43, 0x40, 0x3D, 0x3B,
    0x38, 0x36, 0x33, 0x31, 0x2E, 0x2C, 0x29, 0x27, 0x25, 0x23, 0x21, 0x1E, 0x1C, 0x1A, 0x19, 0x17, 0x15, 0x13, 0x12,
    0x10, 0x0F, 0x0D, 0x0C, 0x0A, 0x09, 0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x03, 0x02, 0x01, 0x01, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x01, 0x02, 0x03, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09,
    0x0A, 0x0C, 0x0D, 0x0F, 0x10, 0x12, 0x13, 0x15, 0x17, 0x19, 0x1A, 0x1C, 0x1E, 0x21, 0x23, 0x25, 0x27, 0x29, 0x2C,
    0x2E, 0x31, 0x33, 0x36, 0x38, 0x3B, 0x3D, 0x40, 0x43, 0x46, 0x48, 0x4B, 0x4E, 0x51, 0x54, 0x57, 0x5A, 0x5D, 0x60,
    0x63, 0x66, 0x69, 0x6C, 0x6F, 0x73, 0x76, 0x79, 0x7C,
];

/// The Sine oscillator's quadrant waveshapes the TX waves are made of, from a sine and cosine.
fn quadrant_shape(mode: u32, s: f32, c: f32) -> f32 {
    let fh = |s: f32| if s >= 0.0 { 1.0 } else { 0.0 };
    let m28 = |s: f32, c: f32| {
        let sw = if s >= 0.0 { 1.0 } else { -1.0 };
        let pm = if s * c < 0.0 { 1.0 } else { -1.0 };
        sw + pm * c
    };
    match mode {
        2 => s * fh(s),
        4 => 2.0 * s * c * fh(s),
        6 => (2.0 * s * c * fh(s)).abs(),
        28 => m28(s, c),
        29 => {
            let h1 = fh(s);
            let q2 = if s >= 0.0 && c <= 0.0 { 1.0 } else { 0.0 };
            h1 + h1 * c * (-1.0 + 2.0 * q2)
        }
        30 => {
            let (s2, c2) = (2.0 * s * c, 1.0 - 2.0 * s * s);
            if s >= 0.0 { m28(s2, c2) } else { 0.0 }
        }
        31 => quadrant_shape(30, s, c).abs(),
        _ => s,
    }
}

/// The seven TX tables, made once as Surge's `shaped_sinetable` is.
fn tx_tables() -> &'static [[u8; 256]; 7] {
    static TABLES: OnceLock<[[u8; 256]; 7]> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut tables = [[0u8; 256]; 7];
        let d_phase = (2.0 * std::f64::consts::PI / 255.0) as f32;
        for (i, table) in tables.iter_mut().enumerate() {
            let mode = if i % 2 == 0 { i as u32 / 2 + 28 } else { i as u32 + 1 };
            for (k, entry) in table.iter_mut().enumerate() {
                let x = k as f32 * d_phase;
                let r = quadrant_shape(mode, libm::sinf(x), libm::cosf(x));
                *entry = ((r + 1.0) * 0.5 * 255.0) as u8;
            }
        }
        tables
    })
}

/// The additive wave's table from its 16 harmonics' amplitudes, each from -1 to 1, as Surge makes
/// it: normalised so the harmonics' squares sum to 127 squared, each harmonic of the 8-bit sine
/// multiplied in 8.8 fixed point and summed, held to plus or minus 127.
pub fn additive_table(amplitudes: &[f32; HARMONICS]) -> [u8; 256] {
    let squares: f32 = amplitudes.iter().map(|a| a * a).sum();
    let norm = if squares > 0.0 { 127.0 / squares.sqrt() } else { 0.0 };
    let amps: Vec<i32> = amplitudes.iter().map(|&a| (a * norm) as i32 as i8 as i32).collect();
    let mut table = [0u8; 256];
    for (s, entry) in table.iter_mut().enumerate() {
        let mut sample: i16 = 0;
        for (h, &amp) in amps.iter().enumerate() {
            let scaled = ((SINE[(s * (h + 1)) & 0xFF] as i32 - 0x7F) * amp) as i16;
            sample = sample.wrapping_add(scaled >> 8);
        }
        *entry = (sample.clamp(-0x7F, 0x7F) + 0x7F) as u8;
    }
    table
}

/// Surge's harmonics for the additive wave by default: 1 / n.
pub fn default_harmonics() -> [f32; HARMONICS] {
    std::array::from_fn(|i| 1.0 / (i + 1) as f32)
}

/// The bytes of three untouched step sequencers, as Surge's Step Seq Mem reads them.
fn step_seq_bytes() -> [u8; 256] {
    let mut bytes = [0u8; 256];
    // Each is 16 steps of 4 bytes, loop start, loop end, shuffle, 4 of padding, and a 64-bit mask:
    // 88 bytes, the loop end, 15, at 68 in each.
    for at in [68, 68 + 88, 68 + 176] {
        bytes[at] = 15;
    }
    bytes
}

/// The controls, in Surge's own units, taken once a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// From 0 to 1.
    pub wrap: f32,
    pub mask: f32,
    pub threshold: f32,
    /// From 1 to 8; at 8 none.
    pub bits: f32,
    /// Semitones, or sixteenths of a hertz where absolute.
    pub detune: f32,
    pub drift: f32,
    pub fm_depth: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self { wrap: 0.0, mask: 0.0, threshold: 0.5, bits: 8.0, detune: 0.2, drift: 0.0, fm_depth: 0.0 }
    }
}

impl Controls {
    fn finite(self) -> Self {
        let d = Self::default();
        let pick = |x: f32, rest: f32| if x.is_finite() { x } else { rest };
        Self {
            wrap: pick(self.wrap, d.wrap),
            mask: pick(self.mask, d.mask).clamp(-1e6, 1e6),
            threshold: pick(self.threshold, d.threshold),
            bits: pick(self.bits, d.bits),
            detune: pick(self.detune, d.detune).clamp(-1e3, 1e3),
            drift: pick(self.drift, d.drift),
            fm_depth: pick(self.fm_depth, d.fm_depth).clamp(-1e3, 1e3),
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
    pub character: Character,
    pub wave: Wave,
    /// The ramp folded unmasked above the threshold, the mask's deform in Surge.
    pub ramp_unmasked: bool,
    pub harmonics: [f32; HARMONICS],
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            voices: 1,
            absolute: false,
            stereo: false,
            retrigger: false,
            character: Character::Neutral,
            wave: Wave::Sine,
            ramp_unmasked: false,
            harmonics: default_harmonics(),
        }
    }
}

/// Surge's 8-bit xorshift for the noise wave, `UInt8RNG`.
#[derive(Clone, Copy, Debug)]
struct Rng8 {
    x: u8,
    y: u8,
    z: u8,
    a: u8,
    step_count: u8,
}

impl Rng8 {
    fn new(a: u8) -> Self {
        Self { x: 21, y: 229, z: 181, a, step_count: 0 }
    }

    fn step(&mut self) -> u8 {
        let t = self.x ^ (self.x << 3);
        self.x = self.y;
        self.y = self.z;
        self.z = self.a;
        self.a = self.a ^ (self.a >> 5) ^ (t ^ (t >> 2));
        self.a
    }

    fn step_to(&mut self, sc: u8, every: u8) -> u8 {
        let mut r = self.a;
        while self.step_count != sc {
            self.step_count = self.step_count.wrapping_add(1);
            if self.step_count % every == 0 {
                r = self.step();
            }
        }
        r
    }
}

/// A float converted to a narrower unsigned integer as Surge's x86-64 code does it: through a
/// 64-bit integer, keeping the low bits.
#[inline(always)]
fn wrap_u32(x: f64) -> u32 {
    x as i64 as u32
}

/// One Alias oscillator: one of Surge's voices, with its unison copies.
#[derive(Clone, Debug)]
pub struct Alias {
    setup: Setup,
    rate_os_inv: f64,
    character: (f32, f32, f32),
    filtered: bool,
    at: usize,
    unison_offsets: [f32; MOST_UNISON],
    mix_l: [f32; MOST_UNISON],
    mix_r: [f32; MOST_UNISON],
    phase: [u32; MOST_UNISON],
    rng8: [Rng8; MOST_UNISON],
    drift_lfo: [DriftLfo; MOST_UNISON],
    /// The FM depth's smoother, Surge's `lag<float, true>`.
    fmdepth: f32,
    fm_target: f32,
    fm_started: bool,
    prior_x: [f32; 2],
    prior_y: [f32; 2],

    /// The table a table wave reads: the sine's, a TX one, the additive, or the audio's.
    table: [u8; 256],
    /// The audio in, at twice the rate, this block's as it arrives and the last block's.
    audio_next: [[f32; BLOCK_OS]; 2],
    /// The output buffer as Alias Mem reads it: this block's samples so far and the last block's.
    made: [f32; BLOCK_OS],
    finished: [f32; BLOCK_OS],
    finished_next: [f32; BLOCK_OS],

    /// This block's controls as Surge works them out.
    increments: [u32; MOST_UNISON],
    wrap: f32,
    mask: u32,
    threshold: u8,
    crush: Option<(f32, f32)>,
    random: Random,
}

impl Alias {
    pub fn new(setup: Setup, rate: f64, seed: u64) -> Self {
        let voices = setup.voices.clamp(1, MOST_UNISON);
        let character = setup.character.coefficients(rate);
        let table = match setup.wave {
            Wave::Additive => additive_table(&setup.harmonics),
            Wave::StepSeqMem => step_seq_bytes(),
            Wave::Tx2 | Wave::Tx3 | Wave::Tx4 | Wave::Tx5 | Wave::Tx6 | Wave::Tx7 | Wave::Tx8 => {
                tx_tables()[setup.wave.index() - Wave::Tx2.index()]
            }
            _ => SINE,
        };
        Self {
            setup: Setup { voices, ..setup },
            rate_os_inv: 1.0 / (2.0 * rate),
            character,
            filtered: setup.character != Character::Neutral,
            at: 0,
            unison_offsets: [0.0; MOST_UNISON],
            mix_l: [1.0; MOST_UNISON],
            mix_r: [1.0; MOST_UNISON],
            phase: [0; MOST_UNISON],
            rng8: [Rng8::new(0); MOST_UNISON],
            drift_lfo: [DriftLfo::default(); MOST_UNISON],
            fmdepth: 0.0,
            fm_target: 0.0,
            fm_started: false,
            prior_x: [0.0; 2],
            prior_y: [0.0; 2],
            table,
            audio_next: [[0.0; BLOCK_OS]; 2],
            made: [0.0; BLOCK_OS],
            finished: [0.0; BLOCK_OS],
            finished_next: [0.0; BLOCK_OS],
            increments: [0; MOST_UNISON],
            wrap: 1.0,
            mask: 0,
            threshold: 127,
            crush: None,
            random: Random::new(seed),
        }
    }

    #[inline]
    pub fn at_block_start(&self) -> bool {
        self.at == 0
    }

    /// The voice begun: Surge's `init`.
    pub fn init(&mut self) {
        let voices = self.setup.voices;
        let unison = Unison::new(voices);
        let attenuation = 1.0 / unison.attenuation_inv();
        self.at = 0;
        self.fm_started = false;
        self.prior_x = [0.0; 2];
        self.prior_y = [0.0; 2];
        self.audio_next = [[0.0; BLOCK_OS]; 2];
        self.made = [0.0; BLOCK_OS];
        self.finished = [0.0; BLOCK_OS];
        self.finished_next = [0.0; BLOCK_OS];
        if self.setup.wave == Wave::AudioIn {
            self.table = [0; 256];
        }
        for u in 0..voices {
            self.unison_offsets[u] = unison.detune_bias() * u as f32 + unison.detune_offset();
            let (l, r) = unison.pan(u);
            (self.mix_l[u], self.mix_r[u]) = (l * attenuation, r * attenuation);
            self.phase[u] = if self.setup.retrigger {
                0
            } else {
                let high = (self.random.unit() * 65536.0) as u32;
                let low = (self.random.unit() * 65536.0) as u32;
                (high << 16) | low
            };
            self.rng8[u] = Rng8::new((self.random.unit() * 256.0) as u8);
            self.drift_lfo[u].init(false, &mut self.random);
        }
    }

    /// The block begins at `pitch` with `controls`.
    pub fn begin_block(&mut self, pitch: f32, controls: Controls) {
        let c = controls.finite();
        let pitch = if pitch.is_finite() { pitch } else { 60.0 };
        let (mut ud, mut abs_off) = (c.detune, 0.0f32);
        if self.setup.absolute {
            abs_off = ud * 16.0;
            ud = 0.0;
        }
        let fd = c.fm_depth;
        self.fm_target = 16.0 * fd * fd * fd;
        if !self.fm_started {
            self.fmdepth = self.fm_target;
            self.fm_started = true;
        }
        if self.setup.wave == Wave::AudioIn {
            // The last block's audio, its left and right bytes interleaved.
            for qs in 0..BLOCK_OS {
                let byte = |x: f32| ((wrap_u32(f64::from(x) * 4_294_967_295.0) >> 24) & 0xFF) as u8;
                let (l, r) = (byte(self.audio_next[0][qs]), byte(self.audio_next[1][qs]));
                self.table[4 * qs..4 * qs + 4].copy_from_slice(&[l, r, l, r]);
            }
        }
        self.wrap = 1.0 + c.wrap.clamp(0.0, 1.0) * 15.0;
        self.mask = wrap_u32(f64::from(255.0 * c.mask)).min(255);
        self.threshold = (255.0 * c.threshold.clamp(0.0, 1.0)) as u8;
        let bits = c.bits.clamp(1.0, 8.0);
        self.crush = if bits < 8.0 {
            let quant = libm::powf(2.0, bits);
            Some((quant, 1.0 / quant))
        } else {
            None
        };
        for u in 0..self.setup.voices {
            let lfodrift = c.drift * self.drift_lfo[u].next(&mut self.random);
            let note = pitch + lfodrift + ud * self.unison_offsets[u];
            let hertz =
                (NOTE_ZERO_HERTZ * note_to_pitch(note) as f64 + (abs_off * self.unison_offsets[u]) as f64).max(1.0);
            self.increments[u] = wrap_u32(hertz * self.rate_os_inv * 4_294_967_296.0);
        }
    }

    /// Byte `index` of the memory Alias Mem reads, as it stands at sample `i` of the block.
    fn memory_byte(&self, index: usize, i: usize) -> u8 {
        if index < 16 {
            return 0;
        }
        let f = (index - 16) / 4;
        let sample = if f < i { self.made[f] } else { self.finished[f] };
        sample.to_le_bytes()[(index - 16) % 4]
    }

    /// The next sample at twice the host's rate, left and right, with `fm` the modulator's sample
    /// and `audio` the audio in's.
    #[inline]
    pub fn next(&mut self, fm: f32, audio: [f32; 2]) -> [f32; 2] {
        let s = self.setup;
        let i = self.at;
        let fm = if fm.is_finite() { fm } else { 0.0 };
        for side in 0..2 {
            self.audio_next[side][i] = if audio[side].is_finite() { audio[side] } else { 0.0 };
        }
        let fm_shift = (f64::from(self.fmdepth * fm) * 4_294_967_296.0) as i64;
        let inv_bit_mask = 1.0 / 255.0f32;
        let (mut v_l, mut v_r) = (0.0f32, 0.0f32);
        for u in 0..s.voices {
            let phase = if s.wave == Wave::Pulse {
                wrap_u32(f64::from(self.phase[u] as f32 * self.wrap))
            } else {
                self.phase[u]
            };
            let upper = (phase >> 24) as u8;
            let masked = upper ^ self.mask as u8;
            let mut result = masked;
            match s.wave {
                Wave::Ramp => {
                    if upper > self.threshold {
                        result = if s.ramp_unmasked { 255 - upper } else { 255 - masked };
                    }
                }
                Wave::Pulse => result = if masked > self.threshold { 255 } else { 0 },
                Wave::Noise => {
                    result = self.rng8[u].step_to(upper, self.threshold | 8);
                    let shapes = ((result as i32 - 0x7F) as f32 * self.wrap) as i32;
                    result = (shapes.clamp(-0x7F, 0x7F - 1) + 0x7F) as u8;
                }
                _ => {}
            }
            if s.wave != Wave::Noise && s.wave != Wave::Pulse {
                result = (result as f32 * self.wrap) as i32 as u8;
            }
            let mut out = (result as f32 - 127.0) * inv_bit_mask;
            if s.wave.table_mode() {
                if result > self.threshold {
                    result = result.wrapping_add(0x7Fu8.wrapping_sub(self.threshold));
                }
                let index = 0xFF - result as usize;
                let byte = match s.wave {
                    Wave::AliasMem | Wave::OscMem | Wave::SceneMem | Wave::DawChunkMem => self.memory_byte(index, i),
                    _ => self.table[index],
                };
                out = (byte as f32 - 127.0) * inv_bit_mask;
            }
            if let Some((quant, dequant)) = self.crush {
                out = dequant * ((out * quant) as i32) as f32;
            }
            v_l += out * self.mix_l[u];
            v_r += out * self.mix_r[u];
            self.phase[u] = self.phase[u].wrapping_add(fm_shift as u32).wrapping_add(self.increments[u]);
        }
        self.made[i] = v_l;

        let mut out = [v_l, v_r];
        if !s.stereo {
            out[0] = 0.5 * (out[0] + out[1]);
        }
        if self.filtered {
            let (b0, b1, a1) = self.character;
            let sides = if s.stereo { 2 } else { 1 };
            for side in 0..sides {
                let y = a1 * self.prior_y[side] + b0 * out[side] + b1 * self.prior_x[side];
                self.prior_y[side] = y;
                self.prior_x[side] = out[side];
                out[side] = y;
            }
        }
        self.finished_next[i] = out[0];
        self.fmdepth = self.fmdepth * (1.0 - 0.004) + self.fm_target * 0.004;

        self.at += 1;
        if self.at == BLOCK_OS {
            self.at = 0;
            self.finished = self.finished_next;
        }
        if s.stereo { out } else { [out[0], out[0]] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surge::note_of;

    const RATE: f64 = 48_000.0;

    fn run(setup: Setup, controls: Controls, note: f32, n: usize) -> Vec<f32> {
        let mut osc = Alias::new(setup, RATE, 1);
        osc.init();
        (0..n)
            .map(|_| {
                if osc.at_block_start() {
                    osc.begin_block(note, controls);
                }
                osc.next(0.0, [0.0; 2])[0]
            })
            .skip(n / 2)
            .collect()
    }

    fn level(x: &[f32], hertz: f64) -> f64 {
        let (mut s, mut c) = (0.0, 0.0);
        for (k, &v) in x.iter().enumerate() {
            let w = std::f64::consts::TAU * hertz * k as f64 / (2.0 * RATE);
            s += v as f64 * w.sin();
            c += v as f64 * w.cos();
        }
        2.0 * (s * s + c * c).sqrt() / x.len() as f64
    }

    #[test]
    fn the_sine_is_at_the_pitch() {
        let made = run(Setup { retrigger: true, ..Setup::default() }, Controls::default(), note_of(375.0), 96_000);
        let first = level(&made, 375.0);
        assert!((first - 0.5).abs() < 0.03, "{first}");
        assert!(level(&made, 750.0) < 0.05 * first);
    }

    #[test]
    fn the_pulse_width_follows_the_threshold() {
        // At a threshold of a quarter, the pulse is high three quarters of the cycle: its fourth
        // harmonic is gone and its DC is a quarter of full scale up.
        let setup = Setup { retrigger: true, wave: Wave::Pulse, ..Setup::default() };
        let controls = Controls { threshold: 0.25, ..Controls::default() };
        let made = run(setup, controls, note_of(375.0), 96_000);
        let dc = made.iter().map(|&x| x as f64).sum::<f64>() / made.len() as f64;
        assert!((dc - 0.25).abs() < 0.03, "{dc}");
        assert!(level(&made, 4.0 * 375.0) < 0.05 * level(&made, 375.0));
    }

    #[test]
    fn the_additive_table_holds_its_harmonics() {
        let mut amplitudes = [0.0f32; HARMONICS];
        amplitudes[2] = 1.0;
        let table = additive_table(&amplitudes);
        // Only the third harmonic, at half of full scale: three cycles in 256 bytes.
        let x: Vec<f32> = table.iter().map(|&b| b as f32 - 127.0).collect();
        let at = |h: f64| {
            let (mut s, mut c) = (0.0, 0.0);
            for (k, &v) in x.iter().enumerate() {
                let w = std::f64::consts::TAU * h * k as f64 / 256.0;
                s += v as f64 * w.sin();
                c += v as f64 * w.cos();
            }
            2.0 * (s * s + c * c).sqrt() / 256.0
        };
        assert!((at(3.0) - 63.0).abs() < 4.0, "{}", at(3.0));
        assert!(at(1.0) < 2.0 && at(2.0) < 2.0);
    }

    #[test]
    fn the_crush_quantises() {
        let controls = Controls { bits: 2.0, ..Controls::default() };
        let made = run(Setup { retrigger: true, ..Setup::default() }, controls, note_of(375.0), 4_000);
        for x in made {
            assert!((x * 4.0 - (x * 4.0).round()).abs() < 1e-6, "{x}");
        }
    }

    #[test]
    fn every_wave_stays_bounded() {
        for wave in Wave::ALL {
            for (note, wrap, mask) in [(60.0, 0.0, 0.0), (150.0, 1.0, 0.5), (-30.0, 0.3, -0.2)] {
                let setup = Setup { voices: 3, stereo: true, wave, character: Character::Bright, ..Setup::default() };
                let made = run(setup, Controls { wrap, mask, bits: 5.5, ..Controls::default() }, note, 10_000);
                assert!(made.iter().all(|s| s.is_finite() && s.abs() < 4.0), "{wave:?} note {note}");
            }
        }
    }

    /// The memory wave reads the oscillator's own output: begun silent, its first sample reads a
    /// zero byte, and after that the bytes of what it has made, so it does not stay put.
    #[test]
    fn alias_mem_reads_its_own_output() {
        let setup = Setup { retrigger: true, wave: Wave::AliasMem, ..Setup::default() };
        let mut osc = Alias::new(setup, RATE, 1);
        osc.init();
        osc.begin_block(60.0, Controls::default());
        let first = osc.next(0.0, [0.0; 2])[0];
        assert!((first + 127.0 / 255.0).abs() < 1e-6, "{first}");
        let made = run(setup, Controls::default(), 60.0, 4_000);
        assert!(made.iter().any(|&x| (x - first).abs() > 0.01));
    }
}
