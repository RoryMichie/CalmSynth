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
//! water      W = (sum over 16 paths k of e^(2 pi i (c_k + g_k turn - f t_k))) / 4
//!            H = |W|^depth / sqrt(Gamma(1 + depth)) * the way of (1 - phase) + phase W,
//!            and then each octave's power put back towards what it was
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
//! The water is what several choruses in a row are to a sound (Rory, 12 December 2026, of five
//! choruses of fifteen copies each, on a saw at C1: "watery"). Fifteen copies five times over are
//! three quarters of a million paths, each late by a time of its own within some 40 ms, and at
//! any moment that is one filter, W(f) = sum of a_k e^(-2 pi i f t_k). Paths with unrelated
//! phases add up to a number that is as likely anywhere on the plane: its size squared is spread
//! as e^(-x) is (Rayleigh's law for the size), so at every frequency the level is often near
//! nothing and now and then 6 dB up, and the pattern's detail along the spectrum is one over how
//! far apart the paths are in time. Measured on Rory's recording: each harmonic of the saw from
//! 130 Hz up coming and going by 20 to 30 dB, at a third of a hertz at the bottom and a little
//! over one at the top; harmonics 33 Hz apart moving together 0.7 of the time, and 65 Hz apart
//! 0.37; the two channels each their own; the pitch moved 1 to 5 cents. Sixteen paths are enough
//! for that law.
//!
//! Path k is late by t_k, a place of its own between nothing and the spread, drawn once, and
//! turned c_k, drawn once, and g_k of the rate more each second, g_k from about -1 to 1 and
//! nothing on average, so that the sound is not moved in pitch: every partial
//! then comes and goes at the same few rates whatever its frequency, as the chorus's do. The
//! drift moves the places themselves, each at its own pace back and forth between nothing and
//! the spread: a partial at f then turns f times as fast as its path's delay moves, so the
//! higher the faster, as under a chorus on lines, and the drift is the most hertz a partial at
//! 1 kHz is turned by it. What turns faster than half a bin is smeared, as above, so the drift
//! is for a long window and is small.
//!
//! What the chorus stack cannot do is in the three numbers after W. The depth is a power its
//! size is raised to: at 1 the paths as they are, at nothing no change of level at all, between
//! them the same pattern shallower, and the whole divided by sqrt(Gamma(1 + depth)), the mean of
//! |W|^(2 depth) under that law, so that it is as loud at every depth. The phase is how much of
//! W's turn a bin is given: all of it, the paths' own, which spread a click over the spread and
//! take a wave's shape apart, as a reverb does; none of it, levels alone, the wave's cycle kept.
//! Between them a bin is turned the way of (1 - phase) + phase W, the paths with so much of
//! the sound itself beside them, which is W's way held nearer to none. And keep power puts back what the pattern took from the sound's loudness. A
//! saw's power is nearly all in its first few harmonics, as 1 / h^2, so when the pattern has
//! those low the whole sound is low: the 6 dB the choruses' level wandered by, and why they
//! want a compressor after them. Here every window is looked at whole before a bin is changed
//! (calmsynth_dsp::stft's measure): for each channel and each octave from the origin, the power
//! that came in and the power the pattern would leave, and the octave's bins are then scaled by
//! (in / out)^(keep / 2), an octave being from half an octave under a whole number of octaves
//! above the origin to half an octave over, and the scale going from one's to the next's over
//! the tenth of an octave about where they meet. At 1 each
//! octave of each channel is as loud as it came in, at once and with nothing to attack or
//! release: an octave with one partial in it has that partial steady, and one with many has
//! them come and go against one another. The power counted is what will reach the sound: the
//! window is weighed again on the way back, which along the bins is each bin less half its two
//! neighbours, and what a pattern with fine detail puts at a window's ends is lost there.
//!
//! Measured on harmonics of 110 Hz as a saw has them, a rate of 1 Hz, a spread of 10 ms, and a
//! window of 4096: without it the sound's level over a twentieth of a second wanders 7.6 dB
//! for nine tenths of the time and 9.5 at the most; with it and no phase, 0.35 dB and 0.9;
//! with it and all the phase, 0.5 dB and 3.3. The dips that are left are where one of the first
//! harmonics passes through nothing: its turn goes round in no time there, the windows that
//! overlap have it both ways, and no scale of one window puts that back. Holding how fast a
//! bin's turn moves from window to window was tried and made it worse, a bin and its
//! neighbours then turning apart.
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
pub const MOST_VOICES: usize = 16;
/// The most the feedback is, either way.
pub const MOST_FEEDBACK: f32 = 0.99;
/// Where a pattern by octaves is laid from with no key tracking, in hertz.
pub const ORIGIN: f32 = 20.0;
/// The longest a flanger's delay is, the latest a chorus's copy, and the widest the water's
/// spread, in seconds.
pub const LONGEST: f32 = 0.2;
/// How many paths the water is.
pub const PATHS: usize = 16;
/// How many octaves from the origin the water keeps the power of, each its own.
const BANDS: usize = 16;

/// Which pattern, and what it does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    PanWave,
    Shimmer,
    Phaser,
    Flanger,
    Chorus,
    Water,
}

/// What a window is changed by, taken as the window is in. A mode uses those it has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// Turns a second: how fast the pattern moves, upward; the most hertz a chorus's copy is moved.
    pub rate: f32,
    /// Cycles, cells, or notches an octave.
    pub density: f32,
    pub depth: f32,
    /// The flanger's delay, the latest a chorus's copy is, and the water's spread, in seconds.
    pub delay: f32,
    /// The water's: the most hertz a partial at 1 kHz is turned by its paths' places moving;
    /// how much of the paths' turn a bin is given, from 0 to 1; and how far each octave's power
    /// is put back to what it was, 1 being all of it, from -1 to 2.
    pub drift: f32,
    pub phase: f32,
    pub keep: f32,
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
    const PRIMES: [f64; MOST_VOICES] =
        [2.0, 3.0, 5.0, 7.0, 11.0, 13.0, 17.0, 19.0, 23.0, 29.0, 31.0, 37.0, 41.0, 43.0, 47.0, 53.0];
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
    /// How late each of the chorus's voices is, each channel's, from 0 to 1 of the delay; and
    /// the water's paths.
    set: [[f64; PATHS]; 2],
    /// Of the water's paths: how far each is turned to begin with, in turns; how far of the
    /// rate it is turned, from -1 to 1; and how far of the drift its place moves.
    begun: [f64; PATHS],
    paces: [f64; PATHS],
    wanders: [f64; PATHS],
    /// The drift added up, in spreads.
    wander: f64,
    /// The water's gain for each bin of the window being worked, each channel's, before its
    /// octave is scaled; empty for another mode.
    gains: Box<[[Complex; 2]]>,
    /// Of that window, for each channel and octave: the power in, the power the gains would
    /// leave, and, once every bin is looked at, what the octave is scaled by.
    power_in: [[f64; BANDS]; 2],
    power_out: [[f64; BANDS]; 2],
    scales: [[f32; BANDS]; 2],
    scaled: bool,
    /// 1 / sqrt(Gamma(1 + depth)), for the window being worked.
    even: f32,

    /// The two bins before the one being looked at, the further first, each channel's, as each
    /// came in and as it would be left; and the octave the nearer is in.
    last: [[(Complex, Complex); 2]; 2],
    last_band: usize,

    /// Of the window being worked: what it is changed by, held to what each may be; the turn
    /// with the offset; the octaves bin 1 is above the origin; and for each of the chorus's
    /// voices e^(-2 pi i f t) at the bin to come and from one bin to the next.
    p: Params,
    at: f64,
    lay: f64,
    turned: [[(f64, f64); PATHS]; 2],
    steps: [[(f64, f64); PATHS]; 2],
}

impl Waves {
    /// A pattern for windows of `length` samples a `hop` apart at `rate`, a chorus of `voices`,
    /// drawing from `seed`.
    pub fn new(mode: Mode, voices: usize, seed: u64, length: usize, hop: usize, rate: f64) -> Self {
        let mut octaves = Vec::with_capacity(length / 2);
        octaves.extend((0..length / 2).map(|k| libm::log2f(k.max(1) as f32)));
        let mut set = [[0.0; PATHS]; 2];
        for (channel, set) in set.iter_mut().enumerate() {
            for (voice, set) in set.iter_mut().enumerate() {
                *set = 0.5 + 0.5 * f64::from(lattice(seed ^ 0xC0FF_EE00, voice as i64, channel as i64));
            }
        }
        let drawn = |which: u64| {
            let mut each = [0.0; PATHS];
            for (path, each) in each.iter_mut().enumerate() {
                *each = f64::from(lattice(seed ^ which, path as i64, 0));
            }
            each
        };
        // The paces come to nothing between them, so that the paths turn against one another
        // and the sound is not moved up or down with them: a mean of a tenth of the rate was a
        // harmonic at 100 Hz 7 cents flat at a rate of 1 Hz.
        let mut paces = drawn(0x9ACE_0002);
        let mean = paces.iter().sum::<f64>() / PATHS as f64;
        for pace in &mut paces {
            *pace -= mean;
        }
        let gains = if mode == Mode::Water { vec![[Complex::ZERO; 2]; length / 2] } else { Vec::new() };
        Self {
            mode,
            voices: voices.clamp(2, MOST_VOICES),
            seed,
            width: rate / length as f64,
            hop: hop as f64 / rate,
            octaves: octaves.into_boxed_slice(),
            turn: 0.0,
            set,
            begun: drawn(0xBE60_0001),
            paces,
            wanders: drawn(0x3A2D_0003),
            wander: 0.0,
            gains: gains.into_boxed_slice(),
            power_in: [[0.0; BANDS]; 2],
            power_out: [[0.0; BANDS]; 2],
            scales: [[1.0; BANDS]; 2],
            scaled: false,
            even: 1.0,
            last: [[(Complex::ZERO, Complex::ZERO); 2]; 2],
            last_band: 0,
            p: Params {
                rate: 0.0,
                density: 0.0,
                depth: 0.0,
                delay: 0.0,
                drift: 0.0,
                phase: 0.0,
                keep: 0.0,
                feedback: 0.0,
                stereo: 0.0,
                offset: 0.0,
                from: 0.0,
                mix: 0.0,
                origin: ORIGIN,
            },
            at: 0.0,
            lay: 0.0,
            turned: [[(1.0, 0.0); PATHS]; 2],
            steps: [[(1.0, 0.0); PATHS]; 2],
        }
    }

    /// How many bytes [`Waves::new`] allocates for windows of `length`.
    pub fn memory(mode: Mode, length: usize) -> usize {
        length / 2 * size_of::<f32>() + if mode == Mode::Water { length / 2 * size_of::<[Complex; 2]>() } else { 0 }
    }

    /// The pattern where it began.
    pub fn clear(&mut self) {
        self.turn = 0.0;
        self.wander = 0.0;
    }

    /// A window is in: `params` are taken, held to what each may be, and the pattern moved on a hop.
    pub fn begin(&mut self, params: &Params) {
        let p = Params {
            rate: finite_or(params.rate, 0.0).clamp(-100.0, 100.0),
            density: finite_or(params.density, 0.0).clamp(0.0, 64.0),
            depth: finite_or(params.depth, 0.0).clamp(0.0, 16.0),
            delay: finite_or(params.delay, 0.0).clamp(0.0, LONGEST),
            drift: finite_or(params.drift, 0.0).clamp(0.0, 50.0),
            phase: finite_or(params.phase, 0.0).clamp(0.0, 1.0),
            keep: finite_or(params.keep, 0.0).clamp(-1.0, 2.0),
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
        if self.mode == Mode::Water {
            // The places move so many spreads a second: the drift is in hertz at 1 kHz, a
            // thousandth of a second of delay for each turn.
            let spread = f64::from(p.delay);
            self.wander += f64::from(p.drift) * 0.001 / spread.max(1e-4) * self.hop;
            let own = f64::from(p.stereo.clamp(0.0, 1.0));
            for channel in 0..2 {
                for path in 0..PATHS {
                    let left = self.set[0][path];
                    let placed = left + (self.set[channel][path] - left) * own + self.wanders[path] * self.wander;
                    // Back and forth between nothing and the spread.
                    let folded = placed - 2.0 * libm::floor(placed * 0.5);
                    let late = if folded > 1.0 { 2.0 - folded } else { folded };
                    let angle = -TAU * self.width * late * spread;
                    let step = (libm::cos(angle), libm::sin(angle));
                    let moved = self.begun[path] + self.at * self.paces[path];
                    let begun = TAU * (moved - moved.floor());
                    let (c, s) = (libm::cos(begun), libm::sin(begun));
                    self.steps[channel][path] = step;
                    self.turned[channel][path] = (c * step.0 - s * step.1, c * step.1 + s * step.0);
                }
            }
            let depth = p.depth.min(8.0);
            self.even = 1.0 / libm::sqrtf(libm::tgammaf(1.0 + depth));
            self.power_in = [[0.0; BANDS]; 2];
            self.power_out = [[0.0; BANDS]; 2];
            self.last = [[(Complex::ZERO, Complex::ZERO); 2]; 2];
            self.scaled = false;
        }
        self.p = p;
    }

    /// How far bin `k` is into the pattern's octaves, for the water's bands: the octave it is
    /// in, and how far from that octave's middle towards the next's, from 0 to 1.
    #[inline]
    fn band(&self, k: usize) -> (usize, f32) {
        let octaves = (f64::from(self.octaves[k]) + self.lay).clamp(0.0, (BANDS - 1) as f64);
        let whole = libm::floor(octaves);
        (whole as usize, (octaves - whole) as f32)
    }

    /// How much of the pattern bin `k` is given: nothing below `from`, all of the mix from
    /// three times it up.
    #[inline]
    fn amount(&self, k: usize) -> f32 {
        let (p, hertz) = (self.p, (k as f64 * self.width) as f32);
        let low = if p.from > 0.0 { ((hertz - p.from) / (2.0 * p.from)).clamp(0.0, 1.0) } else { 1.0 };
        p.mix * low
    }

    /// Bin `k` of the window as it is, looked at before any is changed: the water's gain for
    /// it is worked out and kept, and its power, before and after, added to its octave's. The
    /// paths keep their place from bin to bin, so the bins come in order from 1.
    #[inline]
    pub fn measure(&mut self, k: usize, sides: [Complex; 2]) {
        if self.mode != Mode::Water {
            return;
        }
        let p = self.p;
        let amount = self.amount(k);
        let depth = p.depth.min(8.0);
        // The octave nearest: a bin past an octave's middle counts to the next.
        let (band, along) = self.band(k);
        let band = (band + usize::from(along >= 0.5)).min(BANDS - 1);
        for channel in 0..2 {
            let (mut re, mut im) = (0.0, 0.0);
            for path in 0..PATHS {
                let turned = &mut self.turned[channel][path];
                re += turned.0;
                im += turned.1;
                let step = self.steps[channel][path];
                *turned = (turned.0 * step.0 - turned.1 * step.1, turned.0 * step.1 + turned.1 * step.0);
            }
            let (re, im) = (re as f32 * 0.25, im as f32 * 0.25);
            let size = libm::sqrtf(re * re + im * im);
            let level = libm::powf(size, depth) * self.even;
            // The paths' own turn, held towards none: the way of what the paths come to with
            // so much of the sound itself beside them.
            let (to_re, to_im) = (1.0 - p.phase + p.phase * re, p.phase * im);
            let to = libm::sqrtf(to_re * to_re + to_im * to_im);
            let (turn_re, turn_im) = if to > 1e-6 { (to_re / to, to_im / to) } else { (1.0, 0.0) };
            let gain = Complex::new(1.0 + amount * (level * turn_re - 1.0), amount * level * turn_im);
            self.gains[k][channel] = gain;
            // The power that reaches the sound is the window's after it is weighed again on
            // the way back, which along the bins is each less half its two neighbours: so the
            // bin before this one can now be counted, as it came in and as it would be left.
            let (side, changed) = (sides[channel], sides[channel] * gain);
            let [(in_far, out_far), (in_near, out_near)] = self.last[channel];
            if k >= 2 {
                let weighed = |near: Complex, far: Complex, next: Complex| {
                    let (re, im) =
                        (0.5 * near.re - 0.25 * (far.re + next.re), 0.5 * near.im - 0.25 * (far.im + next.im));
                    f64::from(re).powi(2) + f64::from(im).powi(2)
                };
                self.power_in[channel][self.last_band] += weighed(in_near, in_far, side);
                self.power_out[channel][self.last_band] += weighed(out_near, out_far, changed);
            }
            self.last[channel] = [(in_near, out_near), (side, changed)];
        }
        self.last_band = band;
    }

    /// Bin `k` of the window, each side changed. The chorus keeps its place from bin to bin, so
    /// the bins come in order from 1.
    #[inline]
    pub fn bin(&mut self, k: usize, [left, right]: [Complex; 2]) -> [Complex; 2] {
        let p = self.p;
        let hertz = (k as f64 * self.width) as f32;
        let amount = self.amount(k);
        if self.mode == Mode::Water {
            if !self.scaled {
                // Every bin has been looked at: what each octave is scaled by.
                self.scaled = true;
                for channel in 0..2 {
                    for band in 0..BANDS {
                        let (was, left) = (self.power_in[channel][band], self.power_out[channel][band]);
                        self.scales[channel][band] = if was > 1e-30 && left > 1e-30 {
                            libm::powf((was / left) as f32, 0.5 * p.keep).clamp(1.0 / 64.0, 64.0)
                        } else {
                            1.0
                        };
                    }
                }
            }
            // An octave's scale is its own but for the tenth of an octave about where it meets
            // the next, over which the scale goes from the one's to the other's, in dB: no step
            // for the sound to ring at, and a partial near an octave's middle, with the few bins
            // the window spreads it over, wholly by its own octave's.
            let (band, along) = self.band(k);
            let along = ((along - 0.45) * 10.0).clamp(0.0, 1.0);
            let next = (band + 1).min(BANDS - 1);
            let scaled = |channel: usize| {
                let (a, b) = (self.scales[channel][band], self.scales[channel][next]);
                let scale = if a == b { a } else { a * libm::powf(b / a, along) };
                self.gains[k][channel].scale(scale)
            };
            return [left * scaled(0), right * scaled(1)];
        }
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
            Mode::Water => unreachable!(),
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

    fn measure(&mut self, k: usize, sides: [Complex; 2]) {
        self.waves.measure(k, sides);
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
        // The water looks at each window whole before it changes a bin.
        let stft = if mode == Mode::Water { Stft::new(bits, overlap).measuring() } else { Stft::new(bits, overlap) };
        let waves = Waves::new(mode, voices, seed, stft.len(), stft.hop(), rate);
        Self { stft, waves }
    }

    /// How many bytes [`SpectralWaves::new`] allocates.
    pub fn memory(mode: Mode, bits: u32) -> usize {
        let length = 1usize << bits.clamp(crate::stft::LEAST_BITS, crate::stft::MOST_BITS);
        Stft::memory(bits) + Waves::memory(mode, length)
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
            drift: 0.0,
            phase: 1.0,
            keep: 0.0,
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
        for mode in [Mode::PanWave, Mode::Shimmer, Mode::Phaser, Mode::Flanger, Mode::Chorus, Mode::Water] {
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

    /// The water's params: still, the paths as they are, within 10 ms, nothing put back.
    fn water() -> Params {
        Params {
            rate: 0.0,
            drift: 0.0,
            delay: 0.01,
            depth: 1.0,
            phase: 1.0,
            keep: 0.0,
            stereo: 1.0,
            from: 0.0,
            ..params()
        }
    }

    /// The levels, in dB, of sines through the water at 60 frequencies from 300 Hz, 97 Hz apart,
    /// lowest first.
    fn water_levels(p: &Params) -> Vec<f64> {
        let mut levels: Vec<f64> = (0..60)
            .map(|n| {
                let hertz = 300.0 + 97.0 * f64::from(n);
                let [left, _] = waved(Mode::Water, 12, &sine(40_000, hertz), p);
                level_at(&left[12_000..36_000], hertz)
            })
            .collect();
        levels.sort_by(f64::total_cmp);
        levels
    }

    #[test]
    fn the_waters_levels_are_spread_as_many_paths_are_and_its_depth_is_a_power() {
        // Sixteen paths with unrelated phases: a level's power is spread as e^(-x) is, a
        // twentieth of them under -12.9 dB and a twentieth over 4.8, and 1 on average.
        let levels = water_levels(&water());
        let (low, high) = (levels[3], levels[56]);
        assert!(low < -8.0 && high > 2.5 && high < 8.0, "{low} to {high}");
        let mean = db(levels.iter().map(|l| 10f64.powf(l / 10.0)).sum::<f64>() / 60.0);
        assert!(mean.abs() < 1.5, "{mean}");
        // At half the depth the same pattern is half as deep in dB, and as loud; at none it
        // is no pattern.
        let half = water_levels(&Params { depth: 0.5, ..water() });
        let (ratio, mean) =
            ((half[56] - half[3]) / (high - low), db(half.iter().map(|l| 10f64.powf(l / 10.0)).sum::<f64>() / 60.0));
        assert!((ratio - 0.5).abs() < 0.08 && mean.abs() < 1.5, "{ratio} of it, {mean} dB");
        let none = water_levels(&Params { depth: 0.0, phase: 0.0, ..water() });
        assert!(none[0] > -0.1 && none[59] < 0.1, "{} to {}", none[0], none[59]);
        // The paths' turn alone leaves the levels nearly alone: a partial whose bins are
        // turned different ways by the window's width is a little down, 3.5 dB at the worst.
        let turned = water_levels(&Params { depth: 0.0, ..water() });
        assert!(turned[0] > -4.5 && turned[59] < 0.5, "{} to {}", turned[0], turned[59]);
    }

    #[test]
    fn the_waters_phase_goes_from_levels_alone_to_the_paths_own_turn() {
        // With no depth and no phase nothing is changed; with no depth and all the phase every
        // level is kept and the wave is another.
        let sound = noise_sound(48_000, 29);
        let [left, _] = waved(Mode::Water, 12, &sound, &Params { depth: 0.0, phase: 0.0, ..water() });
        assert!(apart(&left, &sound) < 1e-3, "{}", apart(&left, &sound));
        let [left, _] = waved(Mode::Water, 12, &sound, &Params { depth: 0.0, ..water() });
        assert!(apart(&left, &sound) > 0.2);
        let change = db(power(&left[8192..40_000]) / power(&sound[8192..40_000]));
        assert!(change.abs() < 0.3, "{change} dB");
        // A click through levels alone is as much before itself as after; through the paths'
        // turn it is late, spread over the 10 ms, and next to none of it is early.
        let mut click = vec![0.0; 16_384];
        click[8192] = 1.0;
        let energy = |sound: &[f32]| sound.iter().map(|&y| f64::from(y).powi(2)).sum::<f64>();
        let [levels, _] = waved(Mode::Water, 12, &click, &Params { phase: 0.0, ..water() });
        let early = energy(&levels[..8192]) / (energy(&levels) - f64::from(levels[8192]).powi(2));
        assert!((early - 0.5).abs() < 0.05, "{early}");
        let [paths, _] = waved(Mode::Water, 12, &click, &water());
        let early = energy(&paths[..8192]) / energy(&paths);
        assert!(early < 0.01, "{early}");
        let within = energy(&paths[8192..8192 + 490]) / energy(&paths);
        assert!(within > 0.97, "{within}");
    }

    /// A sound of harmonics of 110 Hz to 5 kHz, each 1 / h, as a saw has them.
    fn sawn(samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|n| {
                (1..=45).map(|h| (TAU * 110.0 * f64::from(h) * n as f64 / RATE).sin() / f64::from(h)).sum::<f64>()
                    as f32
                    * 0.5
            })
            .collect()
    }

    /// How far apart, in dB, the quietest and loudest twentieths of a second of `sound` are.
    fn swing(sound: &[f32]) -> f64 {
        let powers: Vec<f64> = sound.chunks_exact(2400).map(power).collect();
        let (least, most) = powers.iter().fold((f64::MAX, 0.0f64), |(l, m), &p| (l.min(p), m.max(p)));
        db(most / least)
    }

    #[test]
    fn keeping_the_power_holds_a_saw_as_loud_as_it_came_in_while_its_harmonics_come_and_go() {
        // A saw's power is in its first few harmonics, so as the pattern moves the whole comes
        // and goes; with each octave's power put back it does not, and the harmonics still do.
        let sound = sawn(10 * 48_000);
        let moving = Params { rate: 1.0, origin: 110.0, ..water() };
        let through = |p: &Params| {
            let mut waves = SpectralWaves::new(Mode::Water, 12, 8, 4, 7, RATE);
            sound.iter().map(|&x| waves.next([x, x], p)[0]).collect::<Vec<f32>>()
        };
        let loose = through(&Params { phase: 0.0, ..moving });
        let kept = through(&Params { phase: 0.0, keep: 1.0, ..moving });
        let (loose_swing, kept_swing) = (swing(&loose[48_000..]), swing(&kept[48_000..]));
        assert!(loose_swing > 6.0, "{loose_swing} dB");
        assert!(kept_swing < 1.5, "{kept_swing} dB");
        let level = db(power(&kept[48_000..]) / power(&sound[48_000..]));
        assert!(level.abs() < 0.3, "{level} dB");
        // The third harmonic, one of three in its octave, still comes and goes by 10 dB or more.
        let range = |sound: &[f32], hertz: f64| {
            let levels: Vec<f64> = sound[48_000..].chunks_exact(4800).map(|chunk| level_at(chunk, hertz)).collect();
            levels.iter().fold((f64::MAX, f64::MIN), |(l, m), &x| (l.min(x), m.max(x)))
        };
        let (least, most) = range(&kept, 330.0);
        assert!(most - least > 10.0, "{least} to {most}");
        // And the first, alone in its octave, is steady.
        let (least, most) = range(&kept, 110.0);
        assert!(most - least < 1.5, "{least} to {most}");
        // With the paths' own turn a partial that passes through nothing turns over as it
        // does, and the windows that overlap there have it both ways: the whole is steady but
        // for a dip of 3 or 4 dB as one of the first harmonics does, where it wandered by 9.
        let loose = through(&moving);
        let kept = through(&Params { keep: 1.0, ..moving });
        let (loose_swing, kept_swing) = (swing(&loose[48_000..]), swing(&kept[48_000..]));
        assert!(loose_swing > 7.0 && kept_swing < 4.5, "{loose_swing} dB and {kept_swing} dB");
        let mut powers: Vec<f64> = kept[48_000..].chunks_exact(2400).map(power).collect();
        powers.sort_by(f64::total_cmp);
        let most_of_it = db(powers[powers.len() * 95 / 100] / powers[powers.len() * 5 / 100]);
        assert!(most_of_it < 1.0, "{most_of_it} dB");
    }

    #[test]
    fn the_water_is_still_at_no_rate_and_each_channel_has_paths_of_its_own() {
        let sound = sawn(4 * 48_000);
        let through = |p: &Params| {
            let mut waves = SpectralWaves::new(Mode::Water, 12, 8, 4, 7, RATE);
            let (mut left, mut right) = (Vec::new(), Vec::new());
            for &x in &sound {
                let [l, r] = waves.next([x, x], p);
                left.push(l);
                right.push(r);
            }
            [left, right]
        };
        let [left, right] = through(&Params { origin: 110.0, ..water() });
        assert!(swing(&left[48_000..]) < 0.5, "{}", swing(&left[48_000..]));
        assert!(apart(&left[48_000..], &right[48_000..]) > 0.05);
        let [left, right] = through(&Params { stereo: 0.0, origin: 110.0, ..water() });
        assert!(apart(&left, &right) < 1e-5);
        // The drift moves it too, the higher the faster: a partial at 4 kHz comes and goes more
        // times than one at 500 Hz.
        let turns = |hertz: f64| {
            let sound = sine(8 * 48_000, hertz);
            let mut waves = SpectralWaves::new(Mode::Water, 12, 8, 4, 7, RATE);
            let p = Params { drift: 1.0, ..water() };
            let out: Vec<f32> = sound.iter().map(|&x| waves.next([x, x], &p)[0]).collect();
            let levels: Vec<f64> = out[48_000..].chunks_exact(1200).map(power).collect();
            let mean = levels.iter().sum::<f64>() / levels.len() as f64;
            levels.windows(2).filter(|pair| (pair[0] < mean) != (pair[1] < mean)).count()
        };
        let (low, high) = (turns(500.0), turns(4000.0));
        assert!(low >= 1 && high > 2 * low, "{low} and {high}");
    }

    #[test]
    fn everything_stays_finite_at_its_ends() {
        let sound = noise_sound(12_000, 17);
        let wild = Params {
            rate: f32::NAN,
            density: 1e9,
            depth: f32::INFINITY,
            delay: 9.0,
            drift: f32::INFINITY,
            phase: f32::NAN,
            keep: -3.0,
            feedback: -7.0,
            stereo: f32::NAN,
            offset: f32::INFINITY,
            from: -3.0,
            mix: 4.0,
            origin: 0.0,
        };
        for mode in [Mode::PanWave, Mode::Shimmer, Mode::Phaser, Mode::Flanger, Mode::Chorus, Mode::Water] {
            let [left, right] = waved(mode, 9, &sound, &wild);
            assert!(left.iter().chain(&right).all(|y| y.is_finite() && y.abs() < 100.0), "{mode:?}");
        }
    }
}
