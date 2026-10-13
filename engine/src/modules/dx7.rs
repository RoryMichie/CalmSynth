//! The Yamaha DX7's laws, which the classic FM kit plays under its DX7 laws
//! (docs/modules/kits/classic-fm.md, section 4): the envelope moving in the log domain with its
//! rates, its jump at the attack and its held segments; output level and keyboard level scaling
//! to attenuation; rate scaling; velocity; the pitch envelope; the LFO, its six waves and its
//! delay; the oscillator's ratio, fixed frequency, and detune; the pitch and amplitude modulation
//! sensitivities; and the 32 algorithms.
//!
//! Ported from Dexed's msfa engine (github.com/asb2m10/dexed, source/msfa: env.cc, pitchenv.cc,
//! lfo.cc, dx7note.cc, fm_core.cc, sin.cc; copyright 2012-2013 Google Inc. and 2016-2025 Pascal
//! Gauthier, Apache License 2.0), with the feedback of its Mark I core (source/engine/EngineMkI.cpp,
//! copyright 2015-2017 Pascal Gauthier, GPL-3.0-or-later). The laws are integer, as there, so that
//! a level or a time is the DX7's to the step; only the operators' sines and the gains between
//! two steps of the envelope are CalmSynth's own, in floating point. CREDITS.md, section 5.

use std::sync::OnceLock;

/// The envelopes, the pitch envelope, and the LFO step once every so many samples, at any sample
/// rate, their rates scaled to it: Dexed's block, N.
pub const BLOCK: usize = 64;

/// The DX7's 32 algorithms as msfa writes them, each operator from operator 6 first: its output
/// bus in the low two bits (0 the output), adding to what is there with 4, its input bus in bits
/// 4 and 5, fed back into with 64 and fed back from with 128.
const ALGORITHM_FLAGS: [[u8; 6]; 32] = [
    [0xc1, 0x11, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x11, 0x14, 0xc1, 0x14],
    [0xc1, 0x11, 0x14, 0x01, 0x11, 0x14],
    [0xc1, 0x11, 0x94, 0x01, 0x11, 0x14],
    [0xc1, 0x14, 0x01, 0x14, 0x01, 0x14],
    [0xc1, 0x94, 0x01, 0x14, 0x01, 0x14],
    [0xc1, 0x11, 0x05, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0xc5, 0x14, 0x01, 0x14],
    [0x01, 0x11, 0x05, 0x14, 0xc1, 0x14],
    [0x01, 0x05, 0x14, 0xc1, 0x11, 0x14],
    [0xc1, 0x05, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x05, 0x14, 0xc1, 0x14],
    [0xc1, 0x05, 0x05, 0x14, 0x01, 0x14],
    [0xc1, 0x05, 0x11, 0x14, 0x01, 0x14],
    [0x01, 0x05, 0x11, 0x14, 0xc1, 0x14],
    [0xc1, 0x11, 0x02, 0x25, 0x05, 0x14],
    [0x01, 0x11, 0x02, 0x25, 0xc5, 0x14],
    [0x01, 0x11, 0x11, 0xc5, 0x05, 0x14],
    [0xc1, 0x14, 0x14, 0x01, 0x11, 0x14],
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x14],
    [0x01, 0x14, 0x14, 0xc1, 0x14, 0x14],
    [0xc1, 0x14, 0x14, 0x14, 0x01, 0x14],
    [0xc1, 0x14, 0x14, 0x01, 0x14, 0x04],
    [0xc1, 0x14, 0x14, 0x14, 0x04, 0x04],
    [0xc1, 0x14, 0x14, 0x04, 0x04, 0x04],
    [0xc1, 0x05, 0x14, 0x01, 0x14, 0x04],
    [0x01, 0x05, 0x14, 0xc1, 0x14, 0x04],
    [0x04, 0xc1, 0x11, 0x14, 0x01, 0x14],
    [0xc1, 0x14, 0x01, 0x14, 0x04, 0x04],
    [0x04, 0xc1, 0x11, 0x14, 0x04, 0x04],
    [0xc1, 0x14, 0x04, 0x04, 0x04, 0x04],
    [0xc4, 0x04, 0x04, 0x04, 0x04, 0x04],
];

/// One algorithm as the kit runs it, its operators numbered from 0 for operator 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Algorithm {
    /// For each operator, the operators it feeds, a bit for each.
    pub into: [u8; 6],
    /// The operators that feed the output, a bit for each.
    pub carriers: u8,
    /// The operator fed back into, and the one whose output it is fed.
    pub fed_back: usize,
    pub fed_from: usize,
    /// How many more halvings the feedback has than its number says: 2 for algorithms 4, 6, and
    /// 32, as the Mark I core has them, and 0 for the rest.
    pub quieter: i32,
}

/// Algorithm `number`, from 1 to 32. msfa's buses are followed as it runs them, from operator 6
/// down: an operator writing a bus replaces what is there unless it adds, and an operator reading
/// a bus is fed by every operator whose output is in it.
pub fn algorithm(number: usize) -> Algorithm {
    let flags = &ALGORITHM_FLAGS[number.clamp(1, 32) - 1];
    let mut into = [0u8; 6];
    let mut carriers = 0u8;
    let mut buses = [0u8; 3];
    let (mut fed_back, mut fed_from) = (5, 5);
    for (place, &flag) in flags.iter().enumerate() {
        let k = 5 - place;
        let inbus = usize::from((flag >> 4) & 3);
        if inbus != 0 {
            for j in 0..6 {
                if buses[inbus] & (1 << j) != 0 {
                    into[j] |= 1 << k;
                }
            }
        }
        let outbus = usize::from(flag & 3);
        if outbus == 0 {
            carriers |= 1 << k;
        } else if flag & 4 != 0 {
            buses[outbus] |= 1 << k;
        } else {
            buses[outbus] = 1 << k;
        }
        if flag & 0x40 != 0 {
            fed_back = k;
        }
        if flag & 0x80 != 0 {
            fed_from = k;
        }
    }
    let quieter = if matches!(number, 4 | 6 | 32) { 2 } else { 0 };
    Algorithm { into, carriers, fed_back, fed_from, quieter }
}

/// How much of the average of the feedback source's last two outputs goes into the operator fed
/// back, in cycles of phase for an output of 1 (an operator at full level, before it is halved
/// into the kit's output): msfa's (y0 + y1) >> (shift + 1), its shift 8 less the feedback, 16 and
/// so nothing at 0, held to 16 for the algorithms whose feedback is quieter.
pub fn feedback_scale(feedback: i32, algorithm: &Algorithm) -> f32 {
    match feedback_shift(feedback, algorithm) {
        Some(shift) => (0.5f32).powi(shift + 1),
        None => 0.0,
    }
}

/// msfa's feedback shift: the sum of the source's last two outputs is shifted down by it and one
/// more. None for no feedback.
pub fn feedback_shift(feedback: i32, algorithm: &Algorithm) -> Option<i32> {
    (feedback > 0).then(|| (8 - feedback.min(7) + algorithm.quieter).min(16))
}

const LEVEL_TABLE: [i32; 20] = [0, 5, 9, 13, 17, 20, 23, 25, 27, 29, 31, 33, 35, 37, 39, 41, 42, 43, 45, 46];

/// An output level or an envelope level, 0 to 99, as the DX7's attenuation steps: below 20 a
/// table, above it the level plus 28.
pub fn scale_output_level(level: i32) -> i32 {
    let level = level.clamp(0, 99);
    if level >= 20 { 28 + level } else { LEVEL_TABLE[level as usize] }
}

/// How long a segment whose level does not change takes, in samples at 44.1 kHz, by its rate:
/// measured from two TF1s by Dexed, to rate 76; faster rates take 20 samples a step to 99.
const STATICS: [i32; 77] = [
    1764000, 1764000, 1411200, 1411200, 1190700, 1014300, 992250, 882000, 705600, 705600, 584325,
    507150, 502740, 441000, 418950, 352800, 308700, 286650, 253575, 220500, 220500, 176400, 145530,
    145530, 125685, 110250, 110250, 88200, 88200, 74970, 61740, 61740, 55125, 48510, 44100, 37485,
    31311, 30870, 27562, 27562, 22050, 18522, 17640, 15435, 14112, 13230, 11025, 9261, 9261, 7717,
    6615, 6615, 5512, 5512, 4410, 3969, 3969, 3439, 2866, 2690, 2249, 1984, 1896, 1808, 1411, 1367,
    1234, 1146, 926, 837, 837, 705, 573, 573, 529, 441, 441,
];

/// What a rate is scaled by at a sample rate: 44.1 kHz over it, in 2^24ths.
pub fn rate_multiplier(sample_rate: f64) -> u32 {
    ((44100.0 / sample_rate) * f64::from(1u32 << 24)) as u32
}

/// An operator's envelope: four rates and four levels, 0 to 99, in the log domain, stepped once a
/// block. Its level is in 2^24ths of a doubling of amplitude, so 16 more bits than the DX7's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Envelope {
    rates: [i32; 4],
    levels: [i32; 4],
    /// The output level, scaled by the keyboard and the velocity, in steps of about 0.0235 dB, 99
    /// times 32 being full.
    outlevel: i32,
    /// Added to every rate, in quarter octaves of speed.
    rate_scaling: i32,
    level: i32,
    target: i32,
    rising: bool,
    /// Which segment: 0 to 3, and 4 when the last is done.
    stage: usize,
    increment: i32,
    /// Samples left of a segment whose level does not change.
    held: i32,
    down: bool,
    multiplier: u32,
}

impl Envelope {
    /// An envelope at rest at the bottom, at a sample rate.
    pub fn new(sample_rate: f64) -> Self {
        Self {
            rates: [99; 4],
            levels: [99, 99, 99, 0],
            outlevel: 0,
            rate_scaling: 0,
            level: 0,
            target: 0,
            rising: false,
            stage: 4,
            increment: 0,
            held: 0,
            down: false,
            multiplier: rate_multiplier(sample_rate),
        }
    }

    /// Begins at a key: from the bottom, towards level 1 at rate 1.
    pub fn start(&mut self, rates: [i32; 4], levels: [i32; 4], outlevel: i32, rate_scaling: i32) {
        self.rates = rates.map(|r| r.clamp(0, 99));
        self.levels = levels.map(|l| l.clamp(0, 99));
        self.outlevel = outlevel;
        self.rate_scaling = rate_scaling;
        self.level = 0;
        self.down = true;
        self.advance(0);
    }

    /// Takes new rates, levels, output level, or scaling while it runs: the segment it is in
    /// heads for its new level at its new rate from where it is.
    pub fn change(&mut self, rates: [i32; 4], levels: [i32; 4], outlevel: i32, rate_scaling: i32) {
        let rates = rates.map(|r| r.clamp(0, 99));
        let levels = levels.map(|l| l.clamp(0, 99));
        if rates == self.rates && levels == self.levels && outlevel == self.outlevel && rate_scaling == self.rate_scaling {
            return;
        }
        self.rates = rates;
        self.levels = levels;
        self.outlevel = outlevel;
        self.rate_scaling = rate_scaling;
        if self.stage < 4 {
            self.target = self.target_of(self.levels[self.stage]);
            self.increment = self.increment_of(self.stage);
        }
    }

    /// The key let go, or pressed again: to the release, or back to the start.
    pub fn key(&mut self, down: bool) {
        if self.down != down {
            self.down = down;
            self.advance(if down { 0 } else { 3 });
        }
    }

    /// The level after one more block.
    pub fn step(&mut self) -> i32 {
        if self.held != 0 {
            self.held -= BLOCK as i32;
            if self.held <= 0 {
                self.held = 0;
                self.advance(self.stage + 1);
            }
        }
        if self.stage < 3 || (self.stage < 4 && !self.down) {
            if self.held != 0 {
            } else if self.rising {
                // Below about 50 dB down it jumps, and above it rises the faster the further it
                // has to go, as the DX7's attack does.
                const JUMP: i32 = 1716 << 16;
                if self.level < JUMP {
                    self.level = JUMP;
                }
                let gain = i64::from(((17 << 24) - self.level) >> 24);
                self.level = (i64::from(self.level) + gain * i64::from(self.increment)) as i32;
                if self.level >= self.target {
                    self.level = self.target;
                    self.advance(self.stage + 1);
                }
            } else {
                self.level -= self.increment;
                if self.level <= self.target {
                    self.level = self.target;
                    self.advance(self.stage + 1);
                }
            }
        }
        self.level
    }

    /// Whether it still sounds: not yet through its release, or holding a level 4 above 0.
    pub fn sounding(&self) -> bool {
        self.stage < 4 || self.levels[3] > 0
    }

    pub fn level(&self) -> i32 {
        self.level
    }

    fn target_of(&self, level: i32) -> i32 {
        let actual = ((scale_output_level(level) >> 1) << 6) + self.outlevel - 4256;
        actual.max(16) << 16
    }

    fn increment_of(&self, stage: usize) -> i32 {
        let qrate = (((self.rates[stage] * 41) >> 6) + self.rate_scaling).min(63);
        let increment = (4 + (qrate & 3)) << (2 + 6 + (qrate >> 2));
        ((i64::from(increment) * i64::from(self.multiplier)) >> 24) as i32
    }

    fn advance(&mut self, stage: usize) {
        self.stage = stage;
        if stage >= 4 {
            return;
        }
        let level = self.levels[stage];
        self.target = self.target_of(level);
        self.rising = self.target > self.level;
        // A segment that does not move, or an attack to level 0, still takes its time.
        if self.target == self.level || (stage == 0 && level == 0) {
            let rate = (self.rates[stage] + self.rate_scaling).min(99);
            let mut held = if rate < 77 { STATICS[rate.max(0) as usize] } else { 20 * (99 - rate) };
            if rate < 77 && stage == 0 && level == 0 {
                held /= 20;
            }
            self.held = ((i64::from(held) * i64::from(self.multiplier)) >> 24) as i32;
        } else {
            self.held = 0;
        }
        self.increment = self.increment_of(stage);
    }
}

const PITCH_RATES: [i32; 100] = [
    1, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 16,
    16, 17, 18, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 30, 31, 33, 34, 36, 37, 38, 39, 41, 42,
    44, 46, 47, 49, 51, 53, 54, 56, 58, 60, 62, 64, 66, 68, 70, 72, 74, 76, 79, 82, 85, 88, 91, 94,
    98, 102, 106, 110, 115, 120, 125, 130, 135, 141, 147, 153, 159, 165, 171, 178, 185, 193, 202,
    211, 232, 243, 254, 255,
];

const PITCH_LEVELS: [i32; 100] = [
    -128, -116, -104, -95, -85, -76, -68, -61, -56, -52, -49, -46, -43, -41, -39, -37, -35, -33,
    -32, -31, -30, -29, -28, -27, -26, -25, -24, -23, -22, -21, -20, -19, -18, -17, -16, -15, -14,
    -13, -12, -11, -10, -9, -8, -7, -6, -5, -4, -3, -2, -1, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
    12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35,
    38, 40, 43, 46, 49, 53, 58, 65, 73, 82, 92, 103, 115, 127,
];

/// A pitch envelope level, 0 to 99, in 2^24ths of an octave: 50 the pitch as it is, 0 and 99 four
/// octaves below and about four above.
pub fn pitch_level(level: i32) -> i32 {
    PITCH_LEVELS[level.clamp(0, 99) as usize] * (1 << 19)
}

/// The pitch envelope: four rates and four levels, straight in octaves, from level 4.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PitchEnvelope {
    rates: [i32; 4],
    levels: [i32; 4],
    level: i32,
    target: i32,
    rising: bool,
    stage: usize,
    increment: i32,
    down: bool,
    unit: i32,
}

impl PitchEnvelope {
    pub fn new(sample_rate: f64) -> Self {
        Self {
            rates: [99; 4],
            levels: [50; 4],
            level: 0,
            target: 0,
            rising: false,
            stage: 4,
            increment: 0,
            down: false,
            unit: (BLOCK as f64 * f64::from(1 << 24) / (21.3 * sample_rate) + 0.5) as i32,
        }
    }

    /// Begins at a key, from level 4.
    pub fn start(&mut self, rates: [i32; 4], levels: [i32; 4]) {
        self.rates = rates.map(|r| r.clamp(0, 99));
        self.levels = levels.map(|l| l.clamp(0, 99));
        self.level = pitch_level(self.levels[3]);
        self.down = true;
        self.advance(0);
    }

    /// New rates or levels while it runs: the segment it is in heads for its new level.
    pub fn change(&mut self, rates: [i32; 4], levels: [i32; 4]) {
        let rates = rates.map(|r| r.clamp(0, 99));
        let levels = levels.map(|l| l.clamp(0, 99));
        if rates == self.rates && levels == self.levels {
            return;
        }
        self.rates = rates;
        self.levels = levels;
        if self.stage < 4 {
            self.target = pitch_level(self.levels[self.stage]);
            self.increment = PITCH_RATES[self.rates[self.stage] as usize] * self.unit;
        }
    }

    pub fn key(&mut self, down: bool) {
        if self.down != down {
            self.down = down;
            self.advance(if down { 0 } else { 3 });
        }
    }

    /// The pitch after one more block, in 2^24ths of an octave.
    pub fn step(&mut self) -> i32 {
        if self.stage < 3 || (self.stage < 4 && !self.down) {
            if self.rising {
                self.level += self.increment;
                if self.level >= self.target {
                    self.level = self.target;
                    self.advance(self.stage + 1);
                }
            } else {
                self.level -= self.increment;
                if self.level <= self.target {
                    self.level = self.target;
                    self.advance(self.stage + 1);
                }
            }
        }
        self.level
    }

    fn advance(&mut self, stage: usize) {
        self.stage = stage;
        if stage < 4 {
            self.target = pitch_level(self.levels[stage]);
            self.rising = self.target > self.level;
            self.increment = PITCH_RATES[self.rates[stage] as usize] * self.unit;
        }
    }
}

const LFO_HERTZ: [f64; 100] = [
    0.062541, 0.125031, 0.312393, 0.437120, 0.624610, 0.750694, 0.936330, 1.125302, 1.249609,
    1.436782, 1.560915, 1.752081, 1.875117, 2.062494, 2.247191, 2.374451, 2.560492, 2.686728,
    2.873976, 2.998950, 3.188013, 3.369840, 3.500175, 3.682224, 3.812065, 4.000800, 4.186202,
    4.310716, 4.501260, 4.623209, 4.814636, 4.930480, 5.121901, 5.315191, 5.434783, 5.617346,
    5.750431, 5.946717, 6.062811, 6.248438, 6.431695, 6.564264, 6.749460, 6.868132, 7.052186,
    7.250580, 7.375719, 7.556294, 7.687577, 7.877738, 7.993605, 8.181967, 8.372405, 8.504848,
    8.685079, 8.810573, 8.986341, 9.122423, 9.300595, 9.500285, 9.607994, 9.798158, 9.950249,
    10.117361, 11.251125, 11.384335, 12.562814, 13.676149, 13.904338, 15.092062, 16.366612,
    16.638935, 17.869907, 19.193858, 19.425019, 20.833333, 21.034918, 22.502250, 24.003841,
    24.260068, 25.746653, 27.173913, 27.578599, 29.052876, 30.693677, 31.191516, 32.658393,
    34.317090, 34.674064, 36.416606, 38.197097, 38.550501, 40.387722, 40.749796, 42.625746,
    44.326241, 44.883303, 46.772685, 48.590865, 49.261084,
];

/// The LFO's speed, 0 to 99, as Dexed measured it from a DX7, in hertz before its ratio of 1.033.
pub fn lfo_hertz(speed: i32) -> f64 {
    LFO_HERTZ[speed.clamp(0, 99) as usize]
}

/// The DX7's LFO, one for the whole instrument, stepped once a block as msfa's is: its phase in
/// 2^32nds of a cycle, the sample and hold's state, and the delay's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lfo {
    unit: u32,
    ratio: u32,
    phase: u32,
    delta: u32,
    wave: i32,
    random: u8,
    sync: bool,
    delay: u32,
    delay_first: u32,
    delay_second: u32,
}

/// Where a key synced LFO starts, a sample short of half way: the triangle at its top.
pub const LFO_SYNC_PHASE: u32 = (1 << 31) - 1;

impl Lfo {
    /// At its start, at a sample rate, at speed 35, no delay, key synced, a triangle.
    pub fn new(sample_rate: f64) -> Self {
        let mut lfo = Self {
            unit: (BLOCK as f64 * 25_190_424.0 / sample_rate + 0.5) as i32 as u32,
            ratio: (4_437_500_000.0 * BLOCK as f64 / sample_rate) as u32,
            phase: 0,
            delta: 0,
            wave: 0,
            random: 0,
            sync: true,
            delay: 0,
            delay_first: 0,
            delay_second: 0,
        };
        lfo.set(35, 0, true, 0);
        lfo
    }

    /// Takes a speed and a delay of 0 to 99, key sync, and a wave of 0 to 5, from where it is.
    pub fn set(&mut self, speed: i32, delay: i32, sync: bool, wave: i32) {
        self.delta = (lfo_hertz(speed) * f64::from(self.ratio)) as u32;
        let a = 99 - delay.clamp(0, 99);
        if a == 99 {
            self.delay_first = u32::MAX;
            self.delay_second = u32::MAX;
        } else {
            let a = (16 + (a & 15)) << (1 + (a >> 4));
            self.delay_first = self.unit.wrapping_mul(a as u32);
            self.delay_second = self.unit.wrapping_mul(((a & 0xff80).max(0x80)) as u32);
        }
        self.wave = wave.clamp(0, 5);
        self.sync = sync;
    }

    /// A key pressed after silence: the delay starts again, and the phase too where it is synced.
    pub fn key(&mut self) {
        if self.sync {
            self.phase = LFO_SYNC_PHASE;
        }
        self.delay = 0;
    }

    /// The wave after one more block, from 0 to 2^24: triangle, saw down, saw up, square, sine,
    /// and sample and hold, which draws anew each time the phase wraps round.
    pub fn step(&mut self) -> i32 {
        self.phase = self.phase.wrapping_add(self.delta);
        let phase = self.phase;
        match self.wave {
            0 => {
                let x = (phase >> 7) as i32 ^ -((phase >> 31) as i32);
                x & ((1 << 24) - 1)
            }
            1 => ((!phase ^ (1 << 31)) >> 8) as i32,
            2 => ((phase ^ (1 << 31)) >> 8) as i32,
            3 => (((!phase) >> 7) & (1 << 24)) as i32,
            4 => (1 << 23) + (sine((phase >> 8) as i32) >> 1),
            _ => {
                if phase < self.delta {
                    self.random = self.random.wrapping_mul(179).wrapping_add(17);
                }
                (i32::from(self.random ^ 0x80) + 1) << 16
            }
        }
    }

    /// The delay after one more block, from 0 to 2^24: nothing until it is half way, then
    /// rising, then whole.
    pub fn step_delay(&mut self) -> i32 {
        let rate = if self.delay < (1 << 31) { self.delay_first } else { self.delay_second };
        let next = u64::from(self.delay) + u64::from(rate);
        if next > u64::from(u32::MAX) {
            return 1 << 24;
        }
        self.delay = next as u32;
        if next < (1 << 31) { 0 } else { ((next >> 7) & ((1 << 24) - 1)) as i32 }
    }
}

/// msfa's sine table for the LFO: 1024 points made by a rotation in fixed point, each with the
/// step to the next.
fn sine_table() -> &'static [i32; 2048] {
    static TABLE: OnceLock<[i32; 2048]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0i32; 2048];
        let dphase = 2.0 * std::f64::consts::PI / 1024.0;
        let c = (dphase.cos() * f64::from(1u32 << 30) + 0.5).floor() as i64;
        let s = (dphase.sin() * f64::from(1u32 << 30) + 0.5).floor() as i64;
        let r = 1i64 << 29;
        let (mut u, mut v) = (1i64 << 30, 0i64);
        for i in 0..512 {
            table[(i << 1) + 1] = ((v + 32) >> 6) as i32;
            table[((i + 512) << 1) + 1] = -(((v + 32) >> 6) as i32);
            let t = (u * s + v * c + r) >> 30;
            u = (u * c - v * s + r) >> 30;
            v = t;
        }
        for i in 0..1023 {
            table[i << 1] = table[(i << 1) + 3] - table[(i << 1) + 1];
        }
        table[2046] = -table[2047];
        table
    })
}

/// Makes the LFO's sine table and the Mark I core's, so that they are not made on the audio
/// thread.
pub fn prepare() {
    sine_table();
    mark_tables();
}

/// The Mark I core's tables (Dexed's EngineMkI): the logarithm of a quarter of a sine at 1024
/// points, -1024 log2(sin), and 2^x less 1 over an octave at 1024 points, times 4096, each
/// rounded to a whole number. Worked in double precision here, which gives Dexed's every entry.
fn mark_tables() -> &'static ([u16; 1024], [u16; 1024]) {
    static TABLES: OnceLock<([u16; 1024], [u16; 1024])> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut log = [0u16; 1024];
        let mut exp = [0u16; 1024];
        for i in 0..1024 {
            let x = libm::sin((0.5 + i as f64) / 1024.0 * std::f64::consts::FRAC_PI_2);
            log[i] = libm::round(-1024.0 * libm::log2(x)) as u16;
            exp[i] = libm::round((libm::exp2(i as f64 / 1024.0) - 1.0) * 4096.0) as u16;
        }
        (log, exp)
    })
}

/// The sign bit of the Mark I core's logarithmic sine.
const NEGATIVE: u16 = 0x8000;

/// The Mark I core's sine of a phase in 2^24ths of a cycle at an attenuation in 1024ths of a
/// doubling, in 2^24ths, as Dexed's EngineMkI works it: the phase's top 12 bits look up the
/// sine's logarithm in a quarter wave, the attenuation is added to it, and the sum is taken back
/// through the exponential table, its whole doublings a shift. A full sine at no attenuation
/// peaks at 8191 times 2^13, four times 2^24, the negative half a step further, as the integers
/// fall; every value is a multiple of 2^13. This is the Mark I's grit: a 12-bit phase, a 10-bit
/// logarithm and exponential, and the attenuation in steps of a 1024th of a doubling.
pub fn mark_sine(phase: i32, attenuation: u16) -> i32 {
    let (log, exp) = mark_tables();
    let phi = (phase >> 12) as u16;
    let index = usize::from(phi & 1023);
    let logarithm = match phi & 3072 {
        0 => log[index],
        1024 => log[index ^ 1023],
        2048 => log[index] | NEGATIVE,
        _ => log[index ^ 1023] | NEGATIVE,
    };
    let sum = logarithm.wrapping_add(attenuation);
    let negative = sum & NEGATIVE != 0;
    let sum = sum & !NEGATIVE;
    let result = (4096 + u32::from(exp[usize::from((sum & 0x3FF) ^ 0x3FF)])) >> (sum >> 10);
    let result = result as i32;
    if negative { (-result - 1).wrapping_shl(13) } else { result << 13 }
}

/// What Dexed makes of a voice's carriers added in 2^24ths, as a float: down to 16 bits, held
/// within them (a sum far below them gives the top, as Dexed's has it), over 32768, where a
/// carrier at the top of its envelope at output level 99 is an eighth.
pub fn dexed_output(sum: i32) -> f32 {
    let value = sum >> 4;
    let clipped = if value < -(1 << 24) {
        0x8000
    } else if value >= 1 << 24 {
        0x7fff
    } else {
        value >> 9
    };
    (clipped as f32 / 32768.0).clamp(-1.0, 1.0)
}

/// The sine of a phase in 2^24ths of a cycle, in 2^24ths, as msfa looks it up.
pub fn sine(phase: i32) -> i32 {
    const SHIFT: i32 = 14;
    let table = sine_table();
    let low = phase & ((1 << SHIFT) - 1);
    let place = ((phase >> (SHIFT - 1)) & (1023 << 1)) as usize;
    table[place + 1] + ((i64::from(table[place]) * i64::from(low)) >> SHIFT) as i32
}

const VELOCITY: [i32; 64] = [
    0, 70, 86, 97, 106, 114, 121, 126, 132, 138, 142, 148, 152, 156, 160, 163, 166, 170, 173, 174,
    178, 181, 184, 186, 189, 190, 194, 196, 198, 200, 202, 205, 206, 209, 211, 214, 216, 218, 220,
    222, 224, 225, 227, 229, 230, 232, 233, 235, 237, 238, 240, 241, 242, 243, 244, 246, 246, 248,
    249, 250, 251, 252, 253, 254,
];

/// What a velocity, 0 to 127, adds to the output level at a sensitivity of 0 to 7, in steps of
/// about 0.0235 dB: nothing at a sensitivity of 0, and at 7 from about 42 dB down at the softest
/// to 5 dB up at the hardest.
pub fn scale_velocity(velocity: i32, sensitivity: i32) -> i32 {
    let value = VELOCITY[(velocity.clamp(0, 127) >> 1) as usize] - 239;
    ((sensitivity.clamp(0, 7) * value + 7) >> 3) << 4
}

/// What the keyboard adds to every rate at a rate scaling of 0 to 7, in quarter octaves.
pub fn scale_rate(key: i32, sensitivity: i32) -> i32 {
    let x = (key / 3 - 7).clamp(0, 31);
    (sensitivity.clamp(0, 7) * x) >> 3
}

const EXP_SCALE: [i32; 33] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 14, 16, 19, 23, 27, 33, 39, 47, 56, 66, 80, 94, 110, 126,
    142, 158, 174, 190, 206, 222, 238, 250,
];

/// One side of keyboard level scaling, `group` thirds of an octave from the break point: the
/// curve 0 to 3, -LIN, -EXP, +EXP, +LIN.
fn scale_curve(group: i32, depth: i32, curve: i32) -> i32 {
    let scale = if curve == 0 || curve == 3 {
        (group * depth * 329) >> 12
    } else {
        (EXP_SCALE[group.clamp(0, 32) as usize] * depth * 329) >> 15
    };
    if curve < 2 { -scale } else { scale }
}

/// What keyboard level scaling adds to the output level at a key, in output level steps: the
/// break point 0 to 99 (A-1 to C8), each side's depth 0 to 99 and curve 0 to 3.
pub fn scale_level(key: i32, break_point: i32, left_depth: i32, right_depth: i32, left_curve: i32, right_curve: i32) -> i32 {
    let offset = key - break_point.clamp(0, 99) - 17;
    if offset >= 0 {
        scale_curve((offset + 1) / 3, right_depth.clamp(0, 99), right_curve.clamp(0, 3))
    } else {
        scale_curve(-(offset - 1) / 3, left_depth.clamp(0, 99), left_curve.clamp(0, 3))
    }
}

/// The output level at a key and velocity, before an envelope's levels: in steps of about 0.0235
/// dB, 99 times 32 at full.
pub fn output_level(level: i32, scaling: i32, velocity: i32, sensitivity: i32) -> i32 {
    let level = (scale_output_level(level) + scaling).min(127);
    ((level << 5) + scale_velocity(velocity, sensitivity)).max(0)
}

const COARSE: [i32; 32] = [
    -16777216, 0, 16777216, 26591258, 33554432, 38955489, 43368474, 47099600, 50331648, 53182516,
    55732705, 58039632, 60145690, 62083076, 63876816, 65546747, 67108864, 68576247, 69959732,
    71268397, 72509921, 73690858, 74816848, 75892776, 76922906, 77910978, 78860292, 79773775,
    80654032, 81503396, 82323963, 83117622,
];

/// A ratio's coarse 0 to 31 and fine 0 to 99, in 2^24ths of an octave: coarse 0 is a half, and
/// fine adds up to 99 hundredths of it.
pub fn ratio_octaves(coarse: i32, fine: i32) -> i32 {
    let fine = fine.clamp(0, 99);
    let fine = if fine > 0 { (24_204_406.323123 * (1.0 + 0.01 * f64::from(fine)).ln() + 0.5).floor() as i32 } else { 0 };
    COARSE[(coarse & 31) as usize] + fine
}

/// A fixed frequency's coarse (whose last two bits count: 1, 10, 100, or 1000 Hz), fine 0 to 99
/// (up to 99 hundredths of a decade more), and detune, -7 to 7, in 2^24ths of an octave above
/// 1 Hz. Only a detune above the middle moves it.
pub fn fixed_octaves(coarse: i32, fine: i32, detune: i32) -> i32 {
    let octaves = (4_458_616 * ((coarse & 3) * 100 + fine.clamp(0, 99))) >> 3;
    octaves + if detune > 0 { 13457 * detune.min(7) } else { 0 }
}

/// How far detune moves a ratio operator, in octaves, at a key whose frequency is 2 to the
/// `octaves`: measured by Dexed from a DX7, a cent or so a step about A 440, more in the bass.
/// `detune` is -7 to 7 here, the DX7's 0 to 14 less 7.
pub fn detune_octaves(octaves: f64, detune: i32) -> f64 {
    let ratio = 0.0209 * (-0.396 * (octaves as f32) as f64).exp() / 7.0;
    ratio * octaves * f64::from(detune.clamp(-7, 7))
}

/// The pitch modulation sensitivity, 0 to 7, as a depth of 0 to 255.
pub const PITCH_SENSITIVITY: [i32; 8] = [0, 10, 20, 33, 55, 92, 153, 255];

/// The amplitude modulation sensitivity, 0 to 3, in 2^24ths.
pub const AMPLITUDE_SENSITIVITY: [u32; 4] = [0, 4_342_338, 7_171_437, 16_777_216];

/// An LFO depth, 0 to 99, as 0 to 255.
pub fn depth(value: i32) -> i32 {
    (value.clamp(0, 99) * 165) >> 6
}

/// The pitch modulation of a block, in 2^24ths of an octave: the LFO at `lfo` (0 to 2^24) by its
/// delay (0 to 2^24), its depth, and its sensitivity, or what the controllers give if more.
pub fn pitch_modulation(lfo: i32, delay: i32, depth: i32, sensitivity: i32, controllers: i32) -> i32 {
    let pmd = (depth as u32).wrapping_mul(delay as u32);
    let senslfo = sensitivity * (lfo - (1 << 23));
    let from_lfo = ((i64::from(pmd) * i64::from(senslfo)) >> 39).abs() as i32;
    let from_controllers = ((i64::from(controllers) * i64::from(senslfo)) >> 14).abs() as i32;
    from_lfo.max(from_controllers) * if senslfo < 0 { -1 } else { 1 }
}

/// The amplitude modulation of a block, 0 to 2^24: the LFO by its delay and depth, what the
/// controllers give, and the EG bias, the most of them.
pub fn amplitude_modulation(lfo: i32, delay: i32, depth: i32, controllers: i32, bias: i32) -> u32 {
    let lfo = ((1 << 24) - lfo) as i64;
    let from_lfo = ((i64::from(depth) * i64::from(delay)) >> 8) as u32;
    let from_lfo = ((i64::from(from_lfo) * lfo) >> 24) as u32;
    let from_controllers = ((i64::from(controllers) * lfo) >> 7) as u32;
    let modulation = from_lfo.max(from_controllers);
    let bias = ((bias + 1) as u32) << 17;
    modulation.max((1u32 << 24).wrapping_sub(bias))
}

/// An envelope's level less what amplitude modulation takes at a sensitivity: Dexed's fit, which
/// takes about a hundredth of the level at no modulation and all of it at the most.
pub fn modulated_level(level: i32, modulation: u32, sensitivity: u32) -> i32 {
    if sensitivity == 0 {
        return level;
    }
    let sensamp = ((u64::from(modulation) * u64::from(sensitivity)) >> 24) as u32;
    let pt = ((sensamp as f32 / 262_144.0) as f64 * 0.07 + 12.2).exp() as u32;
    let taken = ((level as u64 * (u64::from(pt) << 4)) >> 28) as u32;
    level.wrapping_sub(taken as i32)
}

/// What a controller gives, its value 0 to 127 by its range 0 to 99.
pub fn controller_amount(value: i32, range: i32) -> i32 {
    let range = 0.01f32 * range.clamp(0, 99) as f32;
    (value as f32 * range) as i32
}

/// The attenuation of an envelope's level, as the Mark I core takes it: 1024 steps a doubling,
/// 16384 at silence.
pub fn attenuation(level: i32) -> i32 {
    16384 - (level >> 14)
}

/// Below this, at both ends of a block, an operator is silent, as the Mark I core leaves it.
pub const SILENT: i32 = 16384 - 100;

/// An operator's amplitude at an attenuation: 2 at the top of an envelope at output level 99, and
/// up to about 3.7 with velocity and scaling. As modulation it is in cycles of phase, so 2 swings
/// the phase two cycles, an index of 4 pi; into the output the kit halves it.
pub fn amplitude(attenuation: i32) -> f32 {
    (2.0 - attenuation as f32 / 1024.0).exp2()
}

/// The DX7's LFO as a module: one for every voice, as the DX7 has it, its speed, delay, key sync,
/// and wave in the DX7's numbers, giving out its wave and its delay's fade in, for a classic FM
/// kit under the DX7's laws (docs/modules/modulators/dx7-lfo.md). It is global by its nature, so
/// that every key pressed after silence starts it again for every voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dx7Lfo;

impl Dx7Lfo {
    pub const SPEED: usize = 0;
    pub const DELAY: usize = 1;
    pub const KEY_SYNC: usize = 2;
    pub const WAVE: usize = 3;
    /// The wave, from -1 to 1, 0 being the middle of its swing.
    pub const OUT: usize = 0;
    /// The delay's fade in, from 0 to 1.
    pub const FADE: usize = 1;
}

struct Dx7LfoState {
    lfo: Lfo,
    /// Samples until the next block, which are counted from when the module began.
    countdown: usize,
    /// A key has gone down after silence, to be heard at the next block.
    keyed: bool,
    wave: f32,
    delay: f32,
}

impl crate::module::ModuleSpec for Dx7Lfo {
    fn name(&self) -> &'static str {
        "DX7 LFO"
    }

    fn short_name(&self) -> &'static str {
        "LFO"
    }

    fn inputs(&self) -> Vec<crate::module::Input> {
        use crate::module::{Combines, Input};
        let number = |name: &'static str, rest: f32, highest: f32| {
            let reach = (highest / 10.0).max(1.0);
            Input::parameter(name, rest, Combines::Adds)
                .range(0.0, highest)
                .depth(-reach, reach)
                .nudged_by(1.0)
                .stepping()
        };
        vec![number("speed", 35.0, 99.0), number("delay", 0.0, 99.0), number("key sync", 1.0, 1.0), number("wave", 0.0, 5.0)]
    }

    fn outputs(&self) -> Vec<crate::module::Output> {
        use crate::module::Output;
        vec![Output::mono("LFO", -1.0, 1.0).sound(), Output::mono("fade", 0.0, 1.0).sound()]
    }

    fn voicing(&self) -> crate::module::Voicing {
        crate::module::Voicing::Global
    }

    fn voicing_is_fixed(&self) -> bool {
        true
    }

    fn latency(&self, _: &crate::module::EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &crate::module::EngineConfig, _: usize) -> usize {
        size_of::<Dx7LfoState>()
    }

    fn build(&self, config: &crate::module::EngineConfig, _: crate::module::Numbering) -> Box<dyn crate::module::Module> {
        prepare();
        Box::new(Dx7LfoState { lfo: Lfo::new(config.sample_rate), countdown: 0, keyed: false, wave: 0.0, delay: 0.0 })
    }
}

impl crate::module::Module for Dx7LfoState {
    fn process(&mut self, voices: &crate::module::Voices<'_>, inputs: crate::module::Inputs<'_>, mut outputs: crate::module::Outputs<'_>) {
        for &voice in voices.sounding() {
            let inputs = inputs.voice(voice);
            let mut outputs = outputs.voice(voice);
            let read = |port: usize, at: usize| {
                let value = inputs.mono(port)[at];
                if value.is_finite() { value.round() as i32 } else { 0 }
            };
            for at in 0..inputs.span() {
                if self.countdown == 0 {
                    self.countdown = BLOCK;
                    let sync = read(Dx7Lfo::KEY_SYNC, at) >= 1;
                    self.lfo.set(read(Dx7Lfo::SPEED, at), read(Dx7Lfo::DELAY, at), sync, read(Dx7Lfo::WAVE, at));
                    if self.keyed {
                        self.lfo.key();
                        self.keyed = false;
                    }
                    self.wave = (self.lfo.step() - (1 << 23)) as f32 / (1 << 23) as f32;
                    self.delay = self.lfo.step_delay() as f32 / (1 << 24) as f32;
                }
                self.countdown -= 1;
                outputs.mono(Dx7Lfo::OUT)[at] = self.wave;
                outputs.mono(Dx7Lfo::FADE)[at] = self.delay;
            }
        }
    }

    fn note_on(&mut self, _: usize, first: bool) {
        if first {
            self.keyed = true;
        }
    }
}
