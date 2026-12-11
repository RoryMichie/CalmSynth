//! The spectral waves' arithmetic: a pattern laid along the spectrum of a short-time Fourier
//! transform (calmsynth_dsp::stft) and moved, each bin of each channel changed by where it lies
//! in the pattern. Every mode is a gain H for each channel at each bin; the bin is then
//!
//! ```text
//! bin * (1 + mix * low(f) * (H - 1)),   low(f) = (f - from) / (2 from), held from 0 to 1
//! ```
//!
//! so that below `from` nothing is touched, from three times it up everything is, and the sound
//! itself, for the mix, is as late as what is changed. A window's pattern is taken as the window
//! comes in. With `turn` the rate added up over time plus the offset, and o(f) = log2(f / origin)
//! the octaves a bin is above the pattern's origin:
//!
//! ```text
//! pan wave   p = sin(2 pi (density o - turn)),  the right's `stereo` of a turn on
//!            H = sqrt(1 - sin(pi/2 * clamp(depth p, -1, 1)))
//! shimmer    p = twice a smooth noise over (density o, turn), each channel's its own
//!            H as the pan wave's
//! phaser     phi = 2 pi (density o - turn),     the right's `stereo` of a turn on
//!            H = 1 - depth + depth C(phi)
//! flanger    phi = 2 pi (f delay - turn),       the same
//! chorus     H = (sum over the voices v of e^(-2 pi i (f t_v - g_v turn))) / sqrt(V)
//!
//! C(phi) = (1 + e^(-i phi)) / 2 * sqrt(1 - a) / (1 - a e^(-i phi)),   a the feedback
//! ```
//!
//! The pan wave's and the shimmer's H squared is 1 - sin(..), from nothing to 2 and 1 on
//! average, so a wave that takes from one channel what it gives the other (a `stereo` of a half
//! turn, p the other way round) keeps each bin's power: the pan law of cos and sin about the
//! middle. A depth above 1 is held at the ends, a harder wave. The shimmer's noise is a lattice
//! of numbers drawn from -1 to 1, read between by smoothstep both ways; its `stereo` takes the
//! right's from the left's, 0, to its own, 1, or to the left's the other way round, -1, which is
//! a pan again.
//!
//! C is a comb in whatever phi is laid along: 1 / sqrt(1 - a) where phi is whole turns and
//! nothing halfway between, a phaser's notches where phi goes by octaves and a flanger's where
//! it goes by hertz, the teeth 1 / delay apart. It is what a late copy added to the sound gives,
//! the copy late by -d phi / d omega: the flanger's by its delay, the phaser's by
//! density / (f ln 2), more the lower. The feedback is that copy fed round: above nothing the peaks narrow, below nothing the
//! notches. Over a turn of phi its power is a half whatever the feedback, the mean of
//! |C|^2 with the sqrt(1 - a) left out being (1 - a) / 2: so feedback makes the peaks louder,
//! 6 dB at 0.75, and the whole no quieter, where peaks held at 1 left the whole 6 dB down at a
//! feedback of a half. A turn that grows moves the teeth up for ever; nothing has to come back
//! down, as a delay that sweeps must.
//!
//! The chorus is V copies of the sound, copy v late by t_v, from nothing to the delay, drawn
//! once, and moved g_v of the rate up or down in hertz, g_v from -1 to 1 by the square root of a
//! prime of its own as the chorus's rate spread is (engine/src/modules/effects/swing.rs). Two copies are then a comb whose teeth are
//! 1 / (t_v - t_w) apart and move at (g_v - g_w) of the rate for ever: V copies are V (V - 1) / 2
//! such combs, each of its own spacing and pace, some rising and some falling. Every partial
//! beats at the same few rates whatever its frequency, where copies detuned or on moving delays
//! beat faster the higher. No two copies stay together, so over time their power adds, and at
//! 1 / sqrt(V) each the chorus is as loud as the sound at every frequency, however many voices:
//! copies at 1 / V, as a chorus's are, are quiet wherever they fall apart. The right channel's
//! copies are set from the left's, 0, to its own, 1, by its `stereo`. Only how far apart two
//! copies are makes their comb, so nothing is lost by none of them being early; set either side
//! of the sound, as they first were, a click had a quarter of its energy before it, as far
//! before as the delay.
//!
//! A chorus of copies on wandering delays, each partial's phase 2 pi f t_v with t_v moving, was
//! tried first and is not here: a partial at f then turns at f times how fast its delay moves,
//! and anything that turns faster than about half a bin's width in hertz is smeared away by the
//! windows that overlap it, each having it still. At a wander of 4 ms and 6 Hz two such copies
//! were 3.4 dB down from 1 to 3 kHz. That chorus is the Ultracomb's work
//! (calmsynth_dsp::ultracomb), on lines.
//!
//! What the transform is to this: a pattern's detail narrower than a bin is not there, so a
//! pattern by octaves is coarse at the bottom, where a bin is a large part of an octave; and a
//! pattern moving faster than about half a bin's width in hertz is smeared, as each window has
//! it still: a phaser's notches passing a 1 kHz sine keep their depth to 10 a second at a window
//! of 2048, whose bins are 23 Hz, and have lost half of it by 40.

use crate::fft::Complex;
use crate::stft::{Bins, Stft};
use std::f64::consts::TAU;

/// The most voices a chorus has.
pub const MOST_VOICES: usize = 8;
/// The most the feedback is, either way.
pub const MOST_FEEDBACK: f32 = 0.95;
/// Where a pattern by octaves is laid from with no key tracking, in hertz.
pub const ORIGIN: f32 = 20.0;
/// The longest a flanger's delay is, and the latest a chorus's copy, in seconds.
pub const LONGEST: f32 = 0.05;

/// Which pattern, and what it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    PanWave,
    Shimmer,
    Phaser,
    Flanger,
    Chorus,
}

/// What a window is changed by, taken as the window is in. A mode uses those it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Turns a second: how fast the pattern moves, upward; the most hertz a chorus's copy is moved.
    pub rate: f32,
    /// Cycles, cells, or notches an octave.
    pub density: f32,
    pub depth: f32,
    /// The flanger's delay, and the latest a chorus's copy is, in seconds.
    pub delay: f32,
    pub feedback: f32,
    pub stereo: f32,
    /// Added to the turn.
    pub offset: f32,
    /// Below this, in hertz, nothing is touched.
    pub from: f32,
    pub mix: f32,
    /// Where a pattern by octaves is laid from, in hertz.
    pub origin: f32,
}

fn finite_or(value: f32, otherwise: f32) -> f32 {
    if value.is_finite() { value } else { otherwise }
}

/// How far of the rate voice `voice` of a chorus is moved, from -1 to 1: twice the fractional
/// part of the square root of the voice's prime, less 1, so that no two voices' paces are a
/// whole-number ratio apart.
fn pace_of(voice: usize) -> f64 {
    const PRIMES: [f64; MOST_VOICES] = [2.0, 3.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0];
    let x = libm::sqrt(PRIMES[voice]);
    2.0 * (x - libm::floor(x)) - 1.0
}

/// A number from -1 up to 1 that is the same every time for the same seed and place.
fn lattice(seed: u64, u: i64, v: i64) -> f32 {
    let mut z =
        (seed ^ (u as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (v as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
            .wrapping_add(0x5EED);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    ((z >> 11) as f64 / (1u64 << 52) as f64 - 1.0) as f32
}

/// A smooth noise over the plane, from -1 to 1: [`lattice`] at the whole places, and between
/// them smoothstep both ways.
fn noise(seed: u64, u: f64, v: f64) -> f32 {
    let (whole_u, whole_v) = (u.floor(), v.floor());
    let smooth = |t: f64| (t * t * (3.0 - 2.0 * t)) as f32;
    let (su, sv) = (smooth(u - whole_u), smooth(v - whole_v));
    let (iu, iv) = (whole_u as i64, whole_v as i64);
    let along = |v: i64| {
        let (a, b) = (lattice(seed, iu, v), lattice(seed, iu + 1, v));
        a + (b - a) * su
    };
    let (a, b) = (along(iv), along(iv + 1));
    a + (b - a) * sv
}

/// The gain of the pan wave and the shimmer for a pattern `p` at a depth: its square is
/// 1 - sin(pi/2 * depth p), the product held from -1 to 1.
#[inline]
fn level(p: f32, depth: f32) -> f32 {
    let along = (depth * p).clamp(-1.0, 1.0);
    libm::sqrtf((1.0 - libm::sinf(std::f32::consts::FRAC_PI_2 * along)).max(0.0))
}

/// The comb's gain at `phi`, in radians, for a depth and a feedback.
#[inline]
fn comb(phi: f64, depth: f32, feedback: f32) -> Complex {
    let (c, s) = (libm::cos(phi) as f32, -libm::sin(phi) as f32);
    let half = 0.5 * libm::sqrtf(1.0 - feedback);
    let (top_re, top_im) = (half * (1.0 + c), half * s);
    let (under_re, under_im) = (1.0 - feedback * c, -feedback * s);
    let size = under_re * under_re + under_im * under_im;
    let re = (top_re * under_re + top_im * under_im) / size;
    let im = (top_im * under_re - top_re * under_im) / size;
    Complex::new(1.0 - depth + depth * re, depth * im)
}

/// The pattern, for one voice.
pub struct Waves {
    mode: Mode,
    voices: usize,
    seed: u64,
    /// A bin's width, in hertz, and a hop, in seconds.
    width: f64,
    hop: f64,
    /// log2(k) for each bin k from 1; nothing for bin 0.
    octaves: Box<[f32]>,
    /// The rate added up, in turns.
    turn: f64,
    /// How late each of the chorus's voices is, each channel's, from 0 to 1 of the delay.
    set: [[f64; MOST_VOICES]; 2],
    /// Of the window being worked: what it is changed by, held to what each may be; the turn
    /// with the offset; the octaves bin 1 is above the origin; and for each of the chorus's
    /// voices e^(-2 pi i f t) at the bin to come and from one bin to the next.
    p: Params,
    at: f64,
    lay: f64,
    turned: [[(f64, f64); MOST_VOICES]; 2],
    steps: [[(f64, f64); MOST_VOICES]; 2],
}

impl Waves {
    /// A pattern for windows of `length` samples a `hop` apart at `rate`, a chorus of `voices`,
    /// drawing from `seed`.
    pub fn new(mode: Mode, voices: usize, seed: u64, length: usize, hop: usize, rate: f64) -> Self {
        let mut octaves = Vec::with_capacity(length / 2);
        octaves.extend((0..length / 2).map(|k| libm::log2f(k.max(1) as f32)));
        let mut set = [[0.0; MOST_VOICES]; 2];
        for (channel, set) in set.iter_mut().enumerate() {
            for (voice, set) in set.iter_mut().enumerate() {
                *set = 0.5 + 0.5 * f64::from(lattice(seed ^ 0xC0FF_EE00, voice as i64, channel as i64));
            }
        }
        Self {
            mode,
            voices: voices.clamp(2, MOST_VOICES),
            seed,
            width: rate / length as f64,
            hop: hop as f64 / rate,
            octaves: octaves.into_boxed_slice(),
            turn: 0.0,
            set,
            p: Params {
                rate: 0.0,
                density: 0.0,
                depth: 0.0,
                delay: 0.0,
                feedback: 0.0,
                stereo: 0.0,
                offset: 0.0,
                from: 0.0,
                mix: 0.0,
                origin: ORIGIN,
            },
            at: 0.0,
            lay: 0.0,
            turned: [[(1.0, 0.0); MOST_VOICES]; 2],
            steps: [[(1.0, 0.0); MOST_VOICES]; 2],
        }
    }

    /// How many bytes [`Waves::new`] allocates for windows of `length`.
    pub fn memory(length: usize) -> usize {
        length / 2 * size_of::<f32>()
    }

    /// The pattern where it began.
    pub fn clear(&mut self) {
        self.turn = 0.0;
    }

    /// A window is in: `params` are taken, held to what each may be, and the pattern moved on a hop.
    pub fn begin(&mut self, params: &Params) {
        let p = Params {
            rate: finite_or(params.rate, 0.0).clamp(-100.0, 100.0),
            density: finite_or(params.density, 0.0).clamp(0.0, 64.0),
            depth: finite_or(params.depth, 0.0).clamp(0.0, 16.0),
            delay: finite_or(params.delay, 0.0).clamp(0.0, LONGEST),
            feedback: finite_or(params.feedback, 0.0).clamp(-MOST_FEEDBACK, MOST_FEEDBACK),
            stereo: finite_or(params.stereo, 0.0).clamp(-16.0, 16.0),
            offset: finite_or(params.offset, 0.0).clamp(-1.0e6, 1.0e6),
            from: finite_or(params.from, 0.0).max(0.0),
            mix: finite_or(params.mix, 1.0).clamp(0.0, 1.0),
            origin: finite_or(params.origin, ORIGIN).max(1.0),
        };
        self.turn += f64::from(p.rate) * self.hop;
        self.at = self.turn + f64::from(p.offset);
        self.lay = libm::log2(self.width / f64::from(p.origin));
        if self.mode == Mode::Chorus {
            let own = f64::from(p.stereo.clamp(0.0, 1.0));
            for channel in 0..2 {
                for voice in 0..self.voices {
                    let left = self.set[0][voice];
                    let late = left + (self.set[channel][voice] - left) * own;
                    let angle = -TAU * self.width * late * f64::from(p.delay);
                    let step = (libm::cos(angle), libm::sin(angle));
                    let moved = self.at * pace_of(voice);
                    let begun = TAU * (moved - moved.floor());
                    let (c, s) = (libm::cos(begun), libm::sin(begun));
                    self.steps[channel][voice] = step;
                    self.turned[channel][voice] = (c * step.0 - s * step.1, c * step.1 + s * step.0);
                }
            }
        }
        self.p = p;
    }

    /// Bin `k` of the window, each side changed. The chorus keeps its place from bin to bin, so
    /// the bins come in order from 1.
    #[inline]
    pub fn bin(&mut self, k: usize, [left, right]: [Complex; 2]) -> [Complex; 2] {
        let p = self.p;
        let hertz = (k as f64 * self.width) as f32;
        let low = if p.from > 0.0 { ((hertz - p.from) / (2.0 * p.from)).clamp(0.0, 1.0) } else { 1.0 };
        let amount = p.mix * low;
        let octaves = f64::from(self.octaves[k]) + self.lay;
        let gains = match self.mode {
            Mode::PanWave => {
                let phase = f64::from(p.density) * octaves - (self.at - self.at.floor());
                let wave = |on: f32| libm::sin(TAU * (phase + f64::from(on))) as f32;
                [level(wave(0.0), p.depth), level(wave(p.stereo), p.depth)].map(|gain| Complex::new(gain, 0.0))
            }
            Mode::Shimmer => {
                let (u, v) = (f64::from(p.density) * octaves, self.at);
                let lefts = 2.0 * noise(self.seed, u, v);
                let stereo = p.stereo.clamp(-1.0, 1.0);
                let rights = if stereo >= 0.0 {
                    lefts + (2.0 * noise(self.seed ^ 0xA5A5_5A5A, u, v) - lefts) * stereo
                } else {
                    lefts * (1.0 + 2.0 * stereo)
                };
                [level(lefts, p.depth), level(rights, p.depth)].map(|gain| Complex::new(gain, 0.0))
            }
            Mode::Phaser | Mode::Flanger => {
                let turns = if self.mode == Mode::Phaser {
                    f64::from(p.density) * octaves
                } else {
                    f64::from(hertz) * f64::from(p.delay)
                };
                let phase = turns - (self.at - self.at.floor());
                let depth = p.depth.min(1.0);
                [comb(TAU * phase, depth, p.feedback), comb(TAU * (phase + f64::from(p.stereo)), depth, p.feedback)]
            }
            Mode::Chorus => {
                let scale = 1.0 / libm::sqrtf(self.voices as f32);
                let mut gains = [Complex::ZERO; 2];
                for channel in 0..2 {
                    let (mut re, mut im) = (0.0, 0.0);
                    for voice in 0..self.voices {
                        let turned = &mut self.turned[channel][voice];
                        re += turned.0;
                        im += turned.1;
                        let step = self.steps[channel][voice];
                        *turned = (turned.0 * step.0 - turned.1 * step.1, turned.0 * step.1 + turned.1 * step.0);
                    }
                    gains[channel] = Complex::new(re as f32 * scale, im as f32 * scale);
                }
                gains
            }
        };
        let blend = |gain: Complex| Complex::new(1.0 + amount * (gain.re - 1.0), amount * gain.im);
        [left * blend(gains[0]), right * blend(gains[1])]
    }
}

/// A [`Waves`] and what it is given, as the transform's [`Bins`].
struct Shaped<'a> {
    waves: &'a mut Waves,
    params: &'a Params,
}

impl Bins for Shaped<'_> {
    fn begin(&mut self) {
        self.waves.begin(self.params);
    }

    fn bin(&mut self, k: usize, sides: [Complex; 2]) -> [Complex; 2] {
        self.waves.bin(k, sides)
    }
}

/// The spectral waves, for one voice: the transform and the pattern.
pub struct SpectralWaves {
    stft: Stft,
    waves: Waves,
}

impl SpectralWaves {
    /// Windows of 2^`bits` samples overlapping `overlap` times at `rate`, a chorus of `voices`,
    /// drawing from `seed`.
    pub fn new(mode: Mode, bits: u32, overlap: usize, voices: usize, seed: u64, rate: f64) -> Self {
        let stft = Stft::new(bits, overlap);
        let waves = Waves::new(mode, voices, seed, stft.len(), stft.hop(), rate);
        Self { stft, waves }
    }

    /// How many bytes [`SpectralWaves::new`] allocates.
    pub fn memory(bits: u32) -> usize {
        let length = 1usize << bits.clamp(crate::stft::LEAST_BITS, crate::stft::MOST_BITS);
        Stft::memory(bits) + Waves::memory(length)
    }

    /// How many samples late the sound comes out.
    pub fn latency(bits: u32, overlap: usize) -> usize {
        Stft::latency(bits, overlap)
    }

    /// Silence, and the pattern where it began.
    pub fn clear(&mut self) {
        self.stft.clear();
        self.waves.clear();
    }

    /// The next sample: `sound` in, and out what went in [`SpectralWaves::latency`] samples
    /// before, changed by `params` as they were when each of its windows came in.
    #[inline]
    pub fn next(&mut self, sound: [f32; 2], params: &Params) -> [f32; 2] {
        self.stft.next(sound, &mut Shaped { waves: &mut self.waves, params })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn params() -> Params {
        Params {
            rate: 0.25,
            density: 1.5,
            depth: 0.8,
            delay: 0.002,
            feedback: 0.0,
            stereo: 0.5,
            offset: 0.0,
            from: 80.0,
            mix: 1.0,
            origin: ORIGIN,
        }
    }

    fn noise_sound(samples: usize, seed: u64) -> Vec<f32> {
        let mut x = seed | 1;
        (0..samples)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn sine(samples: usize, hertz: f64) -> Vec<f32> {
        (0..samples).map(|n| (TAU * hertz * n as f64 / RATE).sin() as f32).collect()
    }

    /// Both channels of the waves hearing `sound` on both, what went in late taken off the front.
    fn waved(mode: Mode, bits: u32, sound: &[f32], p: &Params) -> [Vec<f32>; 2] {
        let mut waves = SpectralWaves::new(mode, bits, 8, 4, 7, RATE);
        let late = SpectralWaves::latency(bits, 8);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for n in 0..sound.len() + late {
            let x = sound.get(n).copied().unwrap_or(0.0);
            let [l, r] = waves.next([x, x], p);
            if n >= late {
                left.push(l);
                right.push(r);
            }
        }
        [left, right]
    }

    /// The most two sounds differ at any sample.
    fn apart(a: &[f32], b: &[f32]) -> f32 {
        a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
    }

    fn power(sound: &[f32]) -> f64 {
        sound.iter().map(|&y| f64::from(y).powi(2)).sum::<f64>() / sound.len() as f64
    }

    fn db(ratio: f64) -> f64 {
        10.0 * ratio.max(1e-20).log10()
    }

    /// The level of `sound` at `hertz`, a sine of 1 reading 1, as a power in dB.
    fn level_at(sound: &[f32], hertz: f64) -> f64 {
        let w = TAU * hertz / RATE;
        let (mut c, mut s) = (0.0, 0.0);
        for (n, &y) in sound.iter().enumerate() {
            c += f64::from(y) * (w * n as f64).cos();
            s += f64::from(y) * (w * n as f64).sin();
        }
        db((2.0 * c.hypot(s) / sound.len() as f64).powi(2))
    }

    #[test]
    fn at_no_mix_and_below_its_from_the_sound_is_as_it_went_in() {
        let sound = noise_sound(24_000, 3);
        for mode in [Mode::PanWave, Mode::Shimmer, Mode::Phaser, Mode::Flanger, Mode::Chorus] {
            let [left, _] = waved(mode, 11, &sound, &Params { mix: 0.0, ..params() });
            let apart = left.iter().zip(&sound).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(apart < 1e-4, "{mode:?}: {apart}");
            // A sine at 40 Hz under a from of 80: the window spreads it a bin or two either side,
            // still under.
            let low = sine(24_000, 40.0);
            let [left, right] = waved(mode, 11, &low, &Params { depth: 1.0, ..params() });
            for side in [&left, &right] {
                let apart = side[4096..20_000].iter().zip(&low[4096..]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(apart < 2e-3, "{mode:?}: {apart}");
            }
        }
    }

    #[test]
    fn the_pan_wave_keeps_the_two_channels_power_and_their_sum() {
        let sound = noise_sound(96_000, 5);
        let [left, right] = waved(Mode::PanWave, 11, &sound, &params());
        let both = db((power(&left) + power(&right)) / (2.0 * power(&sound)));
        assert!(both.abs() < 0.3, "{both} dB");
        assert!(apart(&left, &right) > 0.1);
        // What one channel loses the other has: each bin's two gains squared add to 2, so each
        // channel alone has the sound's power on average, and their sum is within 1.5 dB of twice it.
        let sum: Vec<f32> = left.iter().zip(&right).map(|(l, r)| 0.5 * (l + r)).collect();
        let mono = db(power(&sum) / power(&sound));
        assert!(mono > -1.5 && mono < 0.1, "{mono} dB");
        // With the right no part of a turn on, the two channels are one, a wave in level.
        let [left, right] = waved(Mode::PanWave, 11, &sound, &Params { stereo: 0.0, ..params() });
        assert!(apart(&left, &right) < 1e-5, "{}", apart(&left, &right));
    }

    #[test]
    fn the_shimmers_stereo_goes_from_the_lefts_other_way_round_through_the_same_to_its_own() {
        let sound = noise_sound(96_000, 9);
        let p = Params { rate: 2.0, density: 3.0, depth: 2.0, stereo: 1.0, ..params() };
        let [left, right] = waved(Mode::Shimmer, 11, &sound, &p);
        assert!(apart(&left, &right) > 0.1);
        for side in [&left, &right] {
            let change = db(power(side) / power(&sound));
            assert!(change.abs() < 1.0, "{change} dB");
        }
        let [left, right] = waved(Mode::Shimmer, 11, &sound, &Params { stereo: 0.0, ..p });
        assert!(apart(&left, &right) < 1e-5, "{}", apart(&left, &right));
        // The other way round, a pan: the two channels' power together is the sound's.
        let [left, right] = waved(Mode::Shimmer, 11, &sound, &Params { stereo: -1.0, ..p });
        assert!(apart(&left, &right) > 0.1);
        let both = db((power(&left) + power(&right)) / (2.0 * power(&sound)));
        assert!(both.abs() < 0.3, "{both} dB");
    }

    #[test]
    fn the_phasers_notches_are_whole_octaves_apart_from_its_origin() {
        // One notch an octave from 20 Hz, still: nothing halfway between 640 and 1280 Hz in
        // octaves, 905 Hz, and everything at 1280.
        let p = Params { rate: 0.0, density: 1.0, depth: 1.0, stereo: 0.0, ..params() };
        let through = |hertz: f64, p: &Params| {
            let sound = sine(48_000, hertz);
            let [left, _] = waved(Mode::Phaser, 12, &sound, p);
            level_at(&left[8192..40_000], hertz)
        };
        assert!(through(905.1, &p) < -30.0, "{}", through(905.1, &p));
        assert!(through(1280.0, &p).abs() < 0.3, "{}", through(1280.0, &p));
        // Half a turn of offset puts the notch where the peak was; half the depth leaves half.
        assert!(through(1280.0, &Params { offset: 0.5, ..p }) < -30.0);
        assert!((through(905.1, &Params { depth: 0.5, ..p }) + 6.0).abs() < 0.5);
        // An origin an octave up, the same pattern; a fifth up, the pattern a fifth up.
        assert!(through(905.1, &Params { origin: 40.0, ..p }) < -30.0);
        assert!(through(905.1 * 1.5, &Params { origin: 30.0, ..p }) < -30.0);
    }

    #[test]
    fn the_flanger_is_the_sound_and_a_copy_its_delay_late() {
        // A delay of a millisecond: teeth at whole kilohertz, nothing at the odd 500s.
        let p = Params { rate: 0.0, delay: 0.001, depth: 1.0, stereo: 0.0, from: 0.0, ..params() };
        let through = |hertz: f64, p: &Params| {
            let sound = sine(48_000, hertz);
            let [left, _] = waved(Mode::Flanger, 11, &sound, p);
            level_at(&left[8192..40_000], hertz)
        };
        assert!(through(1500.0, &p) < -40.0, "{}", through(1500.0, &p));
        assert!(through(2000.0, &p).abs() < 0.1, "{}", through(2000.0, &p));
        // Feedback above nothing narrows the peaks, below nothing the notches: halfway from a
        // notch to a peak, 1750 Hz, is 3 dB down without it.
        let plain = through(1750.0, &p);
        assert!((plain + 3.01).abs() < 0.2, "{plain}");
        assert!(through(1750.0, &Params { feedback: 0.7, ..p }) < plain - 6.0);
        assert!(through(1750.0, &Params { feedback: -0.7, ..p }) > plain + 0.4);
        // And the peaks are louder for it, 6 dB at 0.75, the whole no quieter. The window has
        // the peak 0.7 dB short of that: the copy fed round rings for 16 ms, a good part of the
        // window's 43.
        let peak = through(2000.0, &Params { feedback: 0.75, ..p });
        assert!(peak > 5.0 && peak < 6.1, "{peak}");
        let noise = noise_sound(96_000, 23);
        for feedback in [0.0, 0.75, -0.75] {
            let [left, _] = waved(Mode::Flanger, 11, &noise, &Params { feedback, ..p });
            let change = db(power(&left) / power(&noise));
            assert!((change + 3.01).abs() < 0.5, "feedback {feedback}: {change} dB");
        }
        // A click comes out as itself and itself 48 samples on, a half each.
        let mut click = vec![0.0; 8192];
        click[2048] = 1.0;
        let [left, _] = waved(Mode::Flanger, 11, &click, &p);
        assert!((left[2048] - 0.5).abs() < 0.02 && (left[2096] - 0.5).abs() < 0.02, "{} {}", left[2048], left[2096]);
        let rest: f32 = left.iter().enumerate().filter(|(n, _)| ![2048, 2096].contains(n)).map(|(_, y)| y * y).sum();
        assert!(rest < 1e-3, "{rest}");
    }

    #[test]
    fn the_chorus_is_as_loud_as_the_sound_at_the_bottom_and_at_the_top_however_many_voices() {
        let sound = noise_sound(8 * 48_000, 13);
        for voices in [2, 4, 8] {
            let mut waves = SpectralWaves::new(Mode::Chorus, 11, 8, voices, 7, RATE);
            let p = Params { rate: 2.0, delay: 0.004, stereo: 1.0, from: 0.0, ..params() };
            let out: Vec<f32> = sound.iter().map(|&x| waves.next([x, x], &p)[0]).collect();
            // A band's power as the sum of the powers at tones spread over it.
            let band = |sound: &[f32], from: f64, to: f64| {
                (0..24)
                    .map(|n| 10f64.powf(level_at(sound, from + (to - from) * (n as f64 + 0.37) / 24.0) / 10.0))
                    .sum::<f64>()
            };
            for (from, to) in [(30.0, 60.0), (150.0, 400.0), (1000.0, 3000.0), (6000.0, 12_000.0)] {
                let change = db(band(&out[48_000..], from, to) / band(&sound[48_000..], from, to));
                assert!(change.abs() < 2.5, "{voices} voices, {from} to {to} Hz: {change} dB");
            }
        }
    }

    #[test]
    fn two_voices_of_a_chorus_are_a_comb_whose_teeth_move_at_the_difference_of_their_paces() {
        // A steady sine through two voices rises and falls 0.63 times a second at a rate of 1 Hz:
        // the voices are moved -0.17 and 0.46 of the rate. Its level over a second and a half
        // goes from next to nothing to sqrt(2) of the sine.
        let sound = sine(6 * 48_000, 1000.0);
        let mut waves = SpectralWaves::new(Mode::Chorus, 11, 8, 2, 7, RATE);
        let p = Params { rate: 1.0, delay: 0.004, from: 0.0, ..params() };
        let out: Vec<f32> = sound.iter().map(|&x| waves.next([x, x], &p)[0]).collect();
        let levels: Vec<f64> = out[48_000..].chunks(2400).map(|chunk| (2.0 * power(chunk)).sqrt()).collect();
        let (least, most) = levels.iter().fold((f64::MAX, 0.0f64), |(l, m), &x| (l.min(x), m.max(x)));
        assert!(least < 0.15 && (most - std::f64::consts::SQRT_2).abs() < 0.05, "{least} to {most}");
        // From one trough to the next, 1 / 0.632 seconds: 31.6 chunks of a twentieth.
        let troughs: Vec<usize> = (1..levels.len() - 1)
            .filter(|&n| levels[n] < 0.3 && levels[n] <= levels[n - 1] && levels[n] < levels[n + 1])
            .collect();
        assert!(troughs.len() >= 3, "{troughs:?}");
        let between = (troughs[troughs.len() - 1] - troughs[0]) as f64 / (troughs.len() - 1) as f64;
        assert!((between - 31.6).abs() < 1.5, "{between}");
    }

    #[test]
    fn everything_stays_finite_at_its_ends() {
        let sound = noise_sound(12_000, 17);
        let wild = Params {
            rate: f32::NAN,
            density: 1e9,
            depth: f32::INFINITY,
            delay: 9.0,
            feedback: -7.0,
            stereo: f32::NAN,
            offset: f32::INFINITY,
            from: -3.0,
            mix: 4.0,
            origin: 0.0,
        };
        for mode in [Mode::PanWave, Mode::Shimmer, Mode::Phaser, Mode::Flanger, Mode::Chorus] {
            let [left, right] = waved(mode, 9, &sound, &wild);
            assert!(left.iter().chain(&right).all(|y| y.is_finite() && y.abs() < 100.0), "{mode:?}");
        }
    }
}
