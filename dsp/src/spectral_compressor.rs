//! A compressor on every bin of a short-time Fourier transform, upward and downward: Robbert van
//! der Helm's Spectral Compressor, from NIH-plug (plugins/spectral_compressor, GPL-3.0-or-later),
//! ported and changed as CREDITS.md says.
//!
//! The sound is cut into windows of N samples, a new one every hop of H = N / overlap; each is
//! weighed by a periodic Hann window and transformed. Every bin's level is followed, rising in the
//! attack and falling in the release, and compressed by the compressor's curves against a
//! threshold that is a curve over the bins: down above it by the downward ratio, up below it by
//! the upward. The changed spectrum is transformed back, weighed by the window again, and the
//! windows added up. The square of a periodic Hann window, overlapped four or more times, adds up
//! to 3/8 of the overlap at every sample, so with nothing compressed the sound comes out as it
//! went in, late.
//!
//! The two channels go through one complex transform, the left as the real part and the right as
//! the imaginary, and are found from it by its symmetry as the convolver finds them; and back
//! through one, as Y = YL + i YR.
//!
//! A bin's level is the transform's size there over the square root of the sum of the window's
//! squares: white noise of a root mean square of 1 reads as 1 in every bin, whatever the window
//! and the overlap. NIH-plug's reads the same noise 12 dB lower at its default overlap of 16, and
//! by 3 dB more or less for each halving or doubling of the overlap.
//!
//! A window's work, three transforms with the sidechain and two without, every bin's level and
//! gain, and the adding up, is spread over the hop after the window is in, a share at each
//! sample, so that no host block has all of it; so the sound is late by N + H - 1 samples.
//! What it does depends only on how many samples have gone, never on how they were handed to it.

use crate::fft::{Complex, ComplexFft, Direction};

/// The smallest window, as bits: 64 samples.
pub const LEAST_BITS: u32 = 6;
/// The largest window, as bits: 32768 samples.
pub const MOST_BITS: u32 = 15;
/// Samples windowed, or added up, as one share of a window's work.
const SAMPLES_A_SHARE: usize = 256;
/// Bins worked out as one share of a window's work.
const BINS_A_SHARE: usize = 16;
/// Butterflies of a transform's stage, or samples of its first pass, as one share.
const BUTTERFLIES_A_SHARE: usize = 512;
/// How long after the compressor starts the levels take to come from following at once to
/// following in their attack and release, so that it does not open on a jump.
const SETTLING_SECONDS: f32 = 0.15;
/// The frequency at which a ratio's rolloff has its full effect.
const ROLLOFF_HERTZ: f32 = 22_050.0;
/// A level under which a bin is not raised: silence, and not a sound to bring up.
const FLOOR_DB: f32 = -100.0;

/// What sets the thresholds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// The threshold curve alone; with a slope of -3 dB an octave, the curve of pink noise.
    Curve,
    /// The curve over the sidechain's spectrum: each bin's thresholds are raised by the
    /// sidechain's level there, so that the sound is brought toward the sidechain's spectrum.
    SidechainMatch,
    /// The curve alone, but each bin's level is the sidechain's and not the sound's, so that the
    /// sidechain ducks the sound where it is loud, and raises it where it has holes.
    SidechainCompress,
}

impl Mode {
    pub fn sidechain(self) -> bool {
        self != Self::Curve
    }
}

/// One way of compressing, downward or upward: its threshold, in dB from the curve; its ratio;
/// its rolloff, from 0 to 1, how far the ratio's reciprocal is taken toward 1 at 22050 Hz, and
/// at any frequency by the share of the way it is from 1 Hz to there in octaves; and its knee,
/// in dB.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Way {
    pub threshold: f32,
    pub ratio: f32,
    pub rolloff: f32,
    pub knee: f32,
}

/// What a window is compressed by, taken as the window is in.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Params {
    /// The curve: its level, in dB, at its centre, in hertz, and its slope and curve, in dB an
    /// octave and an octave squared; at `o` octaves from the centre it is
    /// threshold + slope o + curve o^2.
    pub threshold: f32,
    pub centre: f32,
    pub slope: f32,
    pub curve: f32,
    pub downward: Way,
    pub upward: Way,
    /// Below this frequency, in hertz, nothing is raised: the bins a steady offset spreads into.
    pub upward_from: f32,
    /// In seconds to go 60 dB of the way, as every time in CalmSynth.
    pub attack: f32,
    pub release: f32,
    /// How much of the other channel's sidechain each channel hears, from 0 to 1, where the
    /// sidechain sets the levels or thresholds: at 1, both hear the mean of the two.
    pub link: f32,
}

/// A window's work, in shares, in order.
#[derive(Clone, Copy, Debug)]
struct Shares {
    /// Windowing the sound, and the sidechain, into the transforms.
    load: usize,
    /// The sidechain's transform; none without it.
    side: usize,
    /// The sound's transform.
    forward: usize,
    /// How many shares each pass of a transform is cut into.
    pieces: usize,
    /// Every bin's level and gain.
    bins: usize,
    /// The way back.
    inverse: usize,
    /// Adding the window up into what is to come out.
    add: usize,
}

impl Shares {
    fn total(&self) -> usize {
        self.load + self.side + self.forward + self.bins + self.inverse + self.add
    }
}

/// The compressor, for one voice.
pub struct SpectralCompressor {
    mode: Mode,
    /// The window's length, N, and the hop, H.
    length: usize,
    hop: usize,
    /// How many samples late the sound comes out.
    late: usize,
    rate: f32,
    /// The periodic Hann window.
    window: Box<[f32]>,
    /// The last 2N samples of the sound and of the sidechain, each [left, right], at the sample's
    /// number modulo 2N.
    sound: Box<[[f32; 2]]>,
    side: Box<[[f32; 2]]>,
    /// What is to come out, at its sample's number modulo 2N, added to by each window.
    out: Box<[[f32; 2]]>,
    forward: ComplexFft,
    inverse: ComplexFft,
    /// The window being worked, and the sidechain's.
    work: Box<[Complex]>,
    side_work: Box<[Complex]>,
    /// For each bin, from 0 to N/2: its frequency in octaves from 1 Hz; and the level followed on
    /// each side.
    octaves: Box<[f32]>,
    levels: Box<[[f32; 2]]>,
    /// How far the levels' attack and release are taken, from 0 just begun to 1 settled.
    settled: f32,
    /// Samples gone.
    count: u64,
    /// The window being worked: what it is compressed by, which share is next, and how many
    /// samples since it was in.
    params: Params,
    shares: Shares,
    done: usize,
    since: usize,
    /// Whether a window is being worked; none is until the first is in.
    working: bool,
    /// What the window being worked hears from the levels: what each level keeps of itself a
    /// window, rising and falling.
    keeps: [f32; 2],
}

impl SpectralCompressor {
    /// A compressor of windows of 2^`bits` samples overlapping `overlap` times, 4 or more, at
    /// `rate`, silent.
    pub fn new(bits: u32, overlap: usize, mode: Mode, rate: f32) -> Self {
        let bits = bits.clamp(LEAST_BITS, MOST_BITS);
        let length = 1usize << bits;
        let hop = length / overlap.clamp(4, length / 2);
        let bins = length / 2 + 1;
        let window = (0..length)
            .map(|n| {
                let phase = std::f64::consts::TAU * n as f64 / length as f64;
                (0.5 - 0.5 * libm::cos(phase)) as f32
            })
            .collect();
        let width = rate / length as f32;
        let octaves = (0..bins)
            .map(|k| libm::log2f(width * k.max(1) as f32))
            .collect();
        let side_len = if mode.sidechain() { 2 * length } else { 0 };
        let side_work_len = if mode.sidechain() { length } else { 0 };
        let pieces = (length / 2).div_ceil(BUTTERFLIES_A_SHARE);
        let passes = (bits as usize + 1) * pieces;
        let loads = length.div_ceil(SAMPLES_A_SHARE);
        let shares = Shares {
            load: loads,
            side: if mode.sidechain() { passes } else { 0 },
            forward: passes,
            pieces,
            bins: bins.div_ceil(BINS_A_SHARE),
            inverse: passes,
            add: loads,
        };
        Self {
            mode,
            length,
            hop,
            late: length + hop - 1,
            rate,
            window,
            sound: vec![[0.0; 2]; 2 * length].into_boxed_slice(),
            side: vec![[0.0; 2]; side_len].into_boxed_slice(),
            out: vec![[0.0; 2]; 2 * length].into_boxed_slice(),
            forward: ComplexFft::new(bits, Direction::Forward),
            inverse: ComplexFft::new(bits, Direction::Inverse),
            work: vec![Complex::ZERO; length].into_boxed_slice(),
            side_work: vec![Complex::ZERO; side_work_len].into_boxed_slice(),
            octaves,
            levels: vec![[0.0; 2]; bins].into_boxed_slice(),
            settled: 0.0,
            count: 0,
            params: Params::default(),
            shares,
            done: 0,
            since: 0,
            working: false,
            keeps: [0.0; 2],
        }
    }

    /// How many bytes [`SpectralCompressor::new`] allocates.
    pub fn memory(bits: u32, overlap: usize, mode: Mode) -> usize {
        let _ = overlap;
        let bits = bits.clamp(LEAST_BITS, MOST_BITS);
        let length = 1usize << bits;
        let bins = length / 2 + 1;
        let pair = size_of::<[f32; 2]>();
        let sidechain = mode.sidechain() as usize;
        length * size_of::<f32>()
            + (2 + 2 * sidechain + 2) * length * pair
            + 2 * ComplexFft::memory(bits)
            + (1 + sidechain) * length * size_of::<Complex>()
            + bins * size_of::<f32>()
            + bins * pair
    }

    /// How many samples late the sound comes out.
    pub fn latency(bits: u32, overlap: usize) -> usize {
        let length = 1usize << bits.clamp(LEAST_BITS, MOST_BITS);
        length + length / overlap.clamp(4, length / 2) - 1
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        self.sound.fill([0.0; 2]);
        self.side.fill([0.0; 2]);
        self.out.fill([0.0; 2]);
        self.levels.fill([0.0; 2]);
        self.settled = 0.0;
        self.count = 0;
        self.working = false;
        self.done = 0;
        self.since = 0;
    }

    /// The next sample: `sound` and `sidechain` in, compressed by `params` where a window is
    /// in at this sample; out comes the compressed sound, and the sound as it went in, as late.
    #[inline]
    pub fn next(
        &mut self,
        sound: [f32; 2],
        sidechain: [f32; 2],
        params: &Params,
    ) -> ([f32; 2], [f32; 2]) {
        let mask = 2 * self.length - 1;
        let now = self.count as usize & mask;
        let wet = std::mem::take(&mut self.out[now]);
        let dry = if self.count >= self.late as u64 {
            self.sound[(self.count as usize).wrapping_sub(self.late) & mask]
        } else {
            [0.0; 2]
        };
        self.sound[now] = sound;
        if self.mode.sidechain() {
            self.side[now] = sidechain;
        }
        self.count += 1;
        if self.count % self.hop as u64 == 0 {
            self.begin(params);
        }
        if self.working {
            let total = self.shares.total();
            let due = ((self.since + 1) * total).div_ceil(self.hop).min(total);
            while self.done < due {
                self.share(self.done);
                self.done += 1;
            }
            self.since += 1;
            self.working = self.done < total;
        }
        (wet, dry)
    }

    /// A window is in: what it is compressed by is taken now.
    fn begin(&mut self, params: &Params) {
        self.params = *params;
        self.done = 0;
        self.since = 0;
        self.working = true;
        let windows_a_second = self.rate / self.hop as f32;
        let keeps = |seconds: f32| {
            let seconds = seconds * self.settled;
            if seconds.is_nan() || seconds <= 0.0 {
                0.0
            } else {
                libm::powf(10.0, -3.0 / (seconds * windows_a_second))
            }
        };
        self.keeps = [keeps(params.attack), keeps(params.release)];
        self.settled = (self.settled + 1.0 / (SETTLING_SECONDS * windows_a_second)).min(1.0);
    }

    /// Share `which` of the window's work.
    fn share(&mut self, which: usize) {
        let s = self.shares;
        let mut at = which;
        if at < s.load {
            return self.load(at);
        }
        at -= s.load;
        if at < s.side {
            let (pass, from, to) = self.piece(at);
            return self.forward.pass_part(&mut self.side_work, pass, from, to);
        }
        at -= s.side;
        if at < s.forward {
            let (pass, from, to) = self.piece(at);
            return self.forward.pass_part(&mut self.work, pass, from, to);
        }
        at -= s.forward;
        if at < s.bins {
            return self.bins(at);
        }
        at -= s.bins;
        if at < s.inverse {
            let (pass, from, to) = self.piece(at);
            return self.inverse.pass_part(&mut self.work, pass, from, to);
        }
        at -= s.inverse;
        self.add(at);
    }

    /// Which pass of a transform, and which of its samples or butterflies, share `at` of the
    /// transform is: the first pass is cut by samples, the rest by butterflies.
    fn piece(&self, at: usize) -> (usize, usize, usize) {
        let pieces = self.shares.pieces;
        let (pass, piece) = (at / pieces, at % pieces);
        let each = if pass == 0 { self.length } else { self.length / 2 }.div_ceil(pieces);
        (pass, piece * each, (piece + 1) * each)
    }

    /// The window's samples from `piece` times [`SAMPLES_A_SHARE`], weighed, into the transforms:
    /// the window ends at the sample the window came in at, `since` samples before this one.
    fn load(&mut self, piece: usize) {
        let mask = 2 * self.length - 1;
        let ends = self.count as usize - self.since;
        let first = ends.wrapping_sub(self.length);
        let from = piece * SAMPLES_A_SHARE;
        let to = (from + SAMPLES_A_SHARE).min(self.length);
        for n in from..to {
            let w = self.window[n];
            let [l, r] = self.sound[first.wrapping_add(n) & mask];
            self.work[n] = Complex::new(l * w, r * w);
            if self.mode.sidechain() {
                let [l, r] = self.side[first.wrapping_add(n) & mask];
                self.side_work[n] = Complex::new(l * w, r * w);
            }
        }
    }

    /// The bins from `piece` times [`BINS_A_SHARE`]: each side's level followed, its gain worked
    /// out, and both put back for the way back.
    fn bins(&mut self, piece: usize) {
        let n = self.length;
        let half = n / 2;
        let p = self.params;
        // A bin's size, over this, is its level: see the module's comment.
        let scale = 1.0 / libm::sqrtf(0.375 * n as f32);
        let centre = libm::log2f(finite_or(p.centre, 420.0).max(1.0));
        let first_raised = (finite_or(p.upward_from, 20.0).max(0.0) * n as f32 / self.rate) as usize + 1;
        let link = finite_or(p.link, 0.0).clamp(0.0, 1.0) / 2.0;
        let [rising, falling] = self.keeps;
        let from = piece * BINS_A_SHARE;
        let to = (from + BINS_A_SHARE).min(half + 1);
        for k in from..to {
            let mirror = (n - k) & (n - 1);
            let (z, m) = (self.work[k], self.work[mirror].conj());
            let sides = [(z + m).scale(0.5), (z - m).scale(0.5).turned().scale(-1.0)];
            let heard = [sides[0].abs() * scale, sides[1].abs() * scale];
            let side = if self.mode.sidechain() {
                let (z, m) = (self.side_work[k], self.side_work[mirror].conj());
                let own = [
                    (z + m).abs() * 0.5 * scale,
                    (z - m).abs() * 0.5 * scale,
                ];
                [
                    own[0] * (1.0 - link) + own[1] * link,
                    own[1] * (1.0 - link) + own[0] * link,
                ]
            } else {
                [0.0; 2]
            };
            let o = self.octaves[k] - centre;
            let curve = p.threshold + p.slope * o + p.curve * o * o;
            let rolled = self.octaves[k].max(0.0) / libm::log2f(ROLLOFF_HERTZ);
            let mut gains = [1.0f32; 2];
            for c in 0..2 {
                let followed = if self.mode == Mode::SidechainCompress {
                    side[c]
                } else {
                    heard[c]
                };
                let level = &mut self.levels[k][c];
                let keeps = if *level > followed { falling } else { rising };
                *level = followed + (*level - followed) * keeps;
                let x = decibels(*level);
                let lifted = if self.mode == Mode::SidechainMatch {
                    decibels(side[c])
                } else {
                    0.0
                };
                let down = p.downward;
                let lowered = x - compressed(
                    x,
                    (curve + down.threshold + lifted).max(FLOOR_DB),
                    rolled_ratio(down.ratio, rolled * down.rolloff),
                    down.knee,
                );
                let up = p.upward;
                let ratio = rolled_ratio(up.ratio, rolled * up.rolloff);
                let raised = if k >= first_raised && ratio != 1.0 && x > FLOOR_DB {
                    raised(x, (curve + up.threshold + lifted).max(FLOOR_DB), ratio, up.knee)
                } else {
                    0.0
                };
                let gain = crate::decibels::gain(raised - lowered);
                gains[c] = if gain.is_finite() { gain } else { 1.0 };
            }
            let (l, r) = (sides[0].scale(gains[0]), sides[1].scale(gains[1]));
            self.work[k] = l + r.turned();
            if mirror != k {
                self.work[mirror] = l.conj() + r.conj().turned();
            }
        }
    }

    /// The window back, from `piece` times [`SAMPLES_A_SHARE`], weighed and added to what is to
    /// come out: its first sample comes out at the sample after this window's work is done.
    fn add(&mut self, piece: usize) {
        let mask = 2 * self.length - 1;
        let overlap = (self.length / self.hop) as f32;
        let scale = 1.0 / (self.length as f32 * 0.375 * overlap);
        let first = self.count as usize - self.since + self.hop - 1;
        let from = piece * SAMPLES_A_SHARE;
        let to = (from + SAMPLES_A_SHARE).min(self.length);
        for n in from..to {
            let w = self.window[n] * scale;
            let y = self.work[n];
            let out = &mut self.out[first.wrapping_add(n) & mask];
            out[0] += y.re * w;
            out[1] += y.im * w;
        }
    }
}

fn finite_or(value: f32, otherwise: f32) -> f32 {
    if value.is_finite() { value } else { otherwise }
}

/// A level in dB, with nothing at -100 dB and below.
#[inline]
fn decibels(level: f32) -> f32 {
    if level > 1e-5 {
        20.0 * std::f32::consts::LOG10_2 * libm::log2f(level)
    } else {
        FLOOR_DB
    }
}

/// A ratio whose reciprocal is taken `share` of the way to 1, held at 1 or more.
#[inline]
fn rolled_ratio(ratio: f32, share: f32) -> f32 {
    let ratio = finite_or(ratio, 1.0).max(1.0);
    let share = finite_or(share, 0.0).clamp(0.0, 1.0);
    if share == 0.0 {
        return ratio;
    }
    1.0 / (1.0 / ratio * (1.0 - share) + share)
}

/// The dB a level of `x` dB comes out at, above `threshold` by the `ratio` across a `knee`, as
/// Giannoulis, Massberg, and Reiss set it out; the compressor's curve.
#[inline]
fn compressed(x: f32, threshold: f32, ratio: f32, knee: f32) -> f32 {
    let knee = finite_or(knee, 0.0).max(0.0);
    let over = x - threshold;
    if 2.0 * over < -knee {
        x
    } else if knee > 0.0 && 2.0 * over.abs() <= knee {
        x + (1.0 / ratio - 1.0) * (over + knee / 2.0) * (over + knee / 2.0) / (2.0 * knee)
    } else {
        threshold + over / ratio
    }
}

/// The dB a level of `x` dB is raised by, below `threshold` by the `ratio` across a `knee`: the
/// mirror of [`compressed`].
#[inline]
fn raised(x: f32, threshold: f32, ratio: f32, knee: f32) -> f32 {
    let knee = finite_or(knee, 0.0).max(0.0);
    let under = threshold - x;
    if 2.0 * under < -knee {
        0.0
    } else if knee > 0.0 && 2.0 * under.abs() <= knee {
        (1.0 - 1.0 / ratio) * (under + knee / 2.0) * (under + knee / 2.0) / (2.0 * knee)
    } else {
        (1.0 - 1.0 / ratio) * under
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(samples: usize, seed: u64) -> Vec<[f32; 2]> {
        let mut x = seed | 1;
        let mut next = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
        };
        (0..samples).map(|_| [next(), next()]).collect()
    }

    fn untouched() -> Params {
        Params {
            threshold: 0.0,
            centre: 420.0,
            slope: -3.0,
            curve: 0.0,
            downward: Way { threshold: 0.0, ratio: 1.0, rolloff: 0.0, knee: 6.0 },
            upward: Way { threshold: 0.0, ratio: 1.0, rolloff: 0.75, knee: 6.0 },
            upward_from: 20.0,
            attack: 1.0,
            release: 2.0,
            link: 0.8,
        }
    }

    #[test]
    fn a_transform_in_passes_is_the_transform_whole() {
        let fft = ComplexFft::new(9, Direction::Forward);
        let data: Vec<Complex> = noise(512, 3).iter().map(|&[a, b]| Complex::new(a, b)).collect();
        let (mut whole, mut passes, mut parts) = (data.clone(), data.clone(), data);
        fft.run(&mut whole);
        for pass in 0..fft.passes() {
            fft.pass(&mut passes, pass);
            // In parts of 100, the last first.
            for from in (0..512).step_by(100).rev() {
                fft.pass_part(&mut parts, pass, from, from + 100);
            }
        }
        assert_eq!(whole, passes);
        assert_eq!(whole, parts);
    }

    #[test]
    fn with_nothing_compressed_the_sound_comes_out_as_it_went_in_late() {
        for (bits, overlap) in [(6, 4), (8, 8), (11, 16), (12, 32), (15, 4)] {
            let mut compressor = SpectralCompressor::new(bits, overlap, Mode::Curve, 48_000.0);
            let late = SpectralCompressor::latency(bits, overlap);
            let sound = noise(late + 3 * (1 << bits), 7);
            let mut worst = 0.0f32;
            for (n, &x) in sound.iter().enumerate() {
                let (wet, dry) = compressor.next(x, [0.0; 2], &untouched());
                if n >= late {
                    let was = sound[n - late];
                    assert_eq!(dry, was);
                    for c in 0..2 {
                        worst = worst.max((wet[c] - was[c]).abs());
                    }
                }
            }
            assert!(worst < 2e-5, "{bits} bits, {overlap} times: {worst}");
        }
    }

    #[test]
    fn white_noise_reads_its_root_mean_square_in_every_bin() {
        // Noise from -1 to 1 has a root mean square of 1 / sqrt 3, -4.8 dB: so a downward
        // threshold at -20 dB, ratio 1000, hard knee, brings every bin to about -20 dB, 15 dB
        // down; and one at 0 dB does nothing.
        let mut squash = untouched();
        squash.slope = 0.0;
        squash.threshold = -20.0;
        squash.downward = Way { threshold: 0.0, ratio: 1000.0, rolloff: 0.0, knee: 0.0 };
        squash.attack = 0.0;
        squash.release = 0.0;
        let mut compressor = SpectralCompressor::new(11, 16, Mode::Curve, 48_000.0);
        let sound = noise(48_000, 11);
        let (mut heard, mut went) = (0.0f64, 0.0f64);
        for (n, &x) in sound.iter().enumerate() {
            let (wet, _) = compressor.next(x, [0.0; 2], &squash);
            if n > 10_000 {
                heard += f64::from(wet[0] * wet[0]);
                went += f64::from(x[0] * x[0]);
            }
        }
        let down = 10.0 * (heard / went).log10();
        assert!((down + 15.2).abs() < 1.5, "{down} dB");
    }
}
