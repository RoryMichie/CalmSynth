//! A short-time Fourier transform for whatever changes a sound bin by bin, its work spread over
//! the hop: the spectral compressor's transform (calmsynth_dsp::spectral_compressor), lifted out
//! of it for the spectral waves, with what is done to each bin left to the caller.
//!
//! The sound is cut into windows of N samples, a new one every hop of H = N / overlap; each is
//! weighed by a periodic Hann window and transformed, its bins handed one by one to a [`Bins`],
//! transformed back, weighed by the window again, and the windows added up. The square of a
//! periodic Hann window, overlapped four or more times, adds up to 3/8 of the overlap at every
//! sample, so with no bin changed the sound comes out as it went in, late.
//!
//! The two channels go through one complex transform, the left as the real part and the right as
//! the imaginary, and are found from it by its symmetry: with Z the transform and M[k] the
//! conjugate of Z[N - k],
//!
//! ```text
//! left[k] = (Z[k] + M[k]) / 2        right[k] = (Z[k] - M[k]) / 2i
//! ```
//!
//! and back through one, as Y = left + i right. Bins 1 to N/2 - 1 are handed over; bin 0, what is
//! steady, and bin N/2 are real numbers a turn of phase would break, and stay as they are.
//!
//! A window's work, two transforms, every bin, and the adding up, is spread over the hop after
//! the window is in, a share at each sample, so that no host block has all of it; so the sound is
//! late by N + H - 1 samples. What it does depends only on how many samples have gone, never on
//! how they were handed to it.
//!
//! A change to the bins that is a filter, as a comb's teeth are an echo, is that filter only
//! while what the filter rings for is short beside the window: the transform is of the window as
//! though it went round for ever, so an echo that falls past the window's end comes back in at
//! its start, before the sound.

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

/// What is done to a window's bins.
pub trait Bins {
    /// A window is in: what its bins are changed by is taken now.
    fn begin(&mut self);

    /// Bin `k` of the window, the left channel's and the right's, as it is, before any is
    /// changed: called once for each bin from 1 to N/2 - 1, in order, after [`Bins::begin`] and
    /// before the first [`Bins::bin`], by a transform made [`Stft::measuring`] and by no other.
    /// For what changes a bin by the whole window, as by a band's power.
    fn measure(&mut self, _k: usize, _sides: [Complex; 2]) {}

    /// Bin `k` of the window, the left channel's and the right's, changed. Called once for each
    /// bin from 1 to N/2 - 1, in order, after [`Bins::begin`].
    fn bin(&mut self, k: usize, sides: [Complex; 2]) -> [Complex; 2];
}

/// A window's work, in shares, in order.
#[derive(Clone, Copy, Debug)]
struct Shares {
    /// Windowing the sound into the transform.
    load: usize,
    /// The transform, and the way back, each.
    transform: usize,
    /// How many shares each pass of a transform is cut into.
    pieces: usize,
    /// Every bin looked at before any is changed; none but for a transform that measures.
    measure: usize,
    /// Every bin.
    bins: usize,
    /// Adding the window up into what is to come out.
    add: usize,
}

impl Shares {
    fn total(&self) -> usize {
        self.load + 2 * self.transform + self.measure + self.bins + self.add
    }
}

/// The transform, for one voice.
pub struct Stft {
    /// The window's length, N, and the hop, H.
    length: usize,
    hop: usize,
    /// The periodic Hann window.
    window: Box<[f32]>,
    /// The last 2N samples of the sound, each [left, right], at the sample's number modulo 2N.
    sound: Box<[[f32; 2]]>,
    /// What is to come out, at its sample's number modulo 2N, added to by each window.
    out: Box<[[f32; 2]]>,
    forward: ComplexFft,
    inverse: ComplexFft,
    /// The window being worked.
    work: Box<[Complex]>,
    /// Samples gone.
    count: u64,
    shares: Shares,
    /// Of the window being worked: which share is next, and how many samples since it was in.
    done: usize,
    since: usize,
    /// Whether a window is being worked; none is until the first is in.
    working: bool,
}

impl Stft {
    /// A transform of windows of 2^`bits` samples overlapping `overlap` times, 4 or more, silent.
    pub fn new(bits: u32, overlap: usize) -> Self {
        let bits = bits.clamp(LEAST_BITS, MOST_BITS);
        let length = 1usize << bits;
        let hop = length / overlap.clamp(4, length / 2);
        let window = (0..length)
            .map(|n| {
                let phase = std::f64::consts::TAU * n as f64 / length as f64;
                (0.5 - 0.5 * libm::cos(phase)) as f32
            })
            .collect();
        let pieces = (length / 2).div_ceil(BUTTERFLIES_A_SHARE);
        let loads = length.div_ceil(SAMPLES_A_SHARE);
        let shares = Shares {
            load: loads,
            transform: (bits as usize + 1) * pieces,
            pieces,
            measure: 0,
            bins: (length / 2 + 1).div_ceil(BINS_A_SHARE),
            add: loads,
        };
        Self {
            length,
            hop,
            window,
            sound: vec![[0.0; 2]; 2 * length].into_boxed_slice(),
            out: vec![[0.0; 2]; 2 * length].into_boxed_slice(),
            forward: ComplexFft::new(bits, Direction::Forward),
            inverse: ComplexFft::new(bits, Direction::Inverse),
            work: vec![Complex::ZERO; length].into_boxed_slice(),
            count: 0,
            shares,
            done: 0,
            since: 0,
            working: false,
        }
    }

    /// The same transform, handing every bin of a window to [`Bins::measure`] before any to
    /// [`Bins::bin`]: more work in the same hop, and no later.
    pub fn measuring(mut self) -> Self {
        self.shares.measure = self.shares.bins;
        self
    }

    /// How many bytes [`Stft::new`] allocates.
    pub fn memory(bits: u32) -> usize {
        let bits = bits.clamp(LEAST_BITS, MOST_BITS);
        let length = 1usize << bits;
        length * size_of::<f32>()
            + 4 * length * size_of::<[f32; 2]>()
            + 2 * ComplexFft::memory(bits)
            + length * size_of::<Complex>()
    }

    /// How many samples late the sound comes out.
    pub fn latency(bits: u32, overlap: usize) -> usize {
        let length = 1usize << bits.clamp(LEAST_BITS, MOST_BITS);
        length + length / overlap.clamp(4, length / 2) - 1
    }

    /// The window's length, in samples.
    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    /// The hop, in samples.
    pub fn hop(&self) -> usize {
        self.hop
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        self.sound.fill([0.0; 2]);
        self.out.fill([0.0; 2]);
        self.count = 0;
        self.working = false;
        self.done = 0;
        self.since = 0;
    }

    /// The next sample: `sound` in, and out what went in [`Stft::latency`] samples before, its
    /// bins changed by `bins`.
    #[inline]
    pub fn next(&mut self, sound: [f32; 2], bins: &mut impl Bins) -> [f32; 2] {
        let mask = 2 * self.length - 1;
        let now = self.count as usize & mask;
        let wet = std::mem::take(&mut self.out[now]);
        self.sound[now] = sound;
        self.count += 1;
        if self.count % self.hop as u64 == 0 {
            bins.begin();
            self.done = 0;
            self.since = 0;
            self.working = true;
        }
        if self.working {
            let total = self.shares.total();
            let due = ((self.since + 1) * total).div_ceil(self.hop).min(total);
            while self.done < due {
                self.share(self.done, bins);
                self.done += 1;
            }
            self.since += 1;
            self.working = self.done < total;
        }
        wet
    }

    /// Share `which` of the window's work.
    fn share(&mut self, which: usize, bins: &mut impl Bins) {
        let s = self.shares;
        let mut at = which;
        if at < s.load {
            return self.load(at);
        }
        at -= s.load;
        if at < s.transform {
            let (pass, from, to) = self.piece(at);
            return self.forward.pass_part(&mut self.work, pass, from, to);
        }
        at -= s.transform;
        if at < s.measure {
            return self.measure(at, bins);
        }
        at -= s.measure;
        if at < s.bins {
            return self.bins(at, bins);
        }
        at -= s.bins;
        if at < s.transform {
            let (pass, from, to) = self.piece(at);
            return self.inverse.pass_part(&mut self.work, pass, from, to);
        }
        at -= s.transform;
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

    /// The window's samples from `piece` times [`SAMPLES_A_SHARE`], weighed, into the transform:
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
        }
    }

    /// The bins from `piece` times [`BINS_A_SHARE`], each side handed over to be looked at.
    fn measure(&mut self, piece: usize, bins: &mut impl Bins) {
        let n = self.length;
        let from = (piece * BINS_A_SHARE).max(1);
        let to = (piece * BINS_A_SHARE + BINS_A_SHARE).min(n / 2);
        for k in from..to {
            let (z, m) = (self.work[k], self.work[n - k].conj());
            bins.measure(k, [(z + m).scale(0.5), (z - m).scale(0.5).turned().scale(-1.0)]);
        }
    }

    /// The bins from `piece` times [`BINS_A_SHARE`], each side handed over and put back.
    fn bins(&mut self, piece: usize, bins: &mut impl Bins) {
        let n = self.length;
        let half = n / 2;
        let from = (piece * BINS_A_SHARE).max(1);
        let to = (piece * BINS_A_SHARE + BINS_A_SHARE).min(half);
        for k in from..to {
            let mirror = n - k;
            let (z, m) = (self.work[k], self.work[mirror].conj());
            let sides = [(z + m).scale(0.5), (z - m).scale(0.5).turned().scale(-1.0)];
            let [l, r] = bins.bin(k, sides);
            self.work[k] = l + r.turned();
            self.work[mirror] = l.conj() + r.conj().turned();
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

    /// Every bin as it is; and how many windows and bins it was handed.
    #[derive(Default)]
    struct Untouched {
        windows: usize,
        bins: usize,
        last: usize,
    }

    impl Bins for Untouched {
        fn begin(&mut self) {
            self.windows += 1;
            self.last = 0;
        }

        fn bin(&mut self, k: usize, sides: [Complex; 2]) -> [Complex; 2] {
            assert_eq!(k, self.last + 1, "the bins come in order");
            self.last = k;
            self.bins += 1;
            sides
        }
    }

    #[test]
    fn with_no_bin_changed_the_sound_comes_out_as_it_went_in_late() {
        for (bits, overlap) in [(6, 4), (8, 8), (11, 8), (12, 16), (15, 4)] {
            let mut stft = Stft::new(bits, overlap);
            let late = Stft::latency(bits, overlap);
            let sound = noise(late + 3 * (1 << bits), 7);
            let mut untouched = Untouched::default();
            let mut worst = 0.0f32;
            for (n, &x) in sound.iter().enumerate() {
                let wet = stft.next(x, &mut untouched);
                if n >= late {
                    let was = sound[n - late];
                    for c in 0..2 {
                        worst = worst.max((wet[c] - was[c]).abs());
                    }
                }
            }
            assert!(worst < 2e-5, "{bits} bits, {overlap} times: {worst}");
            // Every window but the one still being worked has handed over bins 1 to N/2 - 1.
            let whole = sound.len() / stft.hop() - 1;
            assert!(untouched.bins >= whole * ((1 << (bits - 1)) - 1), "{bits} bits: {}", untouched.bins);
        }
    }

    /// Every bin's power, looked at, and then every bin scaled so that the window has one power
    /// in each channel's bins whatever came in.
    #[derive(Default)]
    struct Levelled {
        power: [f64; 2],
        measured: usize,
        changed: usize,
    }

    impl Bins for Levelled {
        fn begin(&mut self) {
            self.power = [0.0; 2];
        }

        fn measure(&mut self, _: usize, sides: [Complex; 2]) {
            assert_eq!(self.changed % 511, 0, "no bin is changed before all are looked at");
            self.measured += 1;
            for c in 0..2 {
                self.power[c] += f64::from(sides[c].re).powi(2) + f64::from(sides[c].im).powi(2);
            }
        }

        fn bin(&mut self, _: usize, sides: [Complex; 2]) -> [Complex; 2] {
            assert_eq!(self.measured % 511, 0, "every bin is looked at before one is changed");
            self.changed += 1;
            // A power of a million, beside which the two bins that are left alone are nothing.
            [0, 1].map(|c| sides[c].scale((1e6 / self.power[c].max(1e-30)).sqrt() as f32))
        }
    }

    #[test]
    fn a_transform_that_measures_hands_every_bin_over_to_be_looked_at_before_any_is_changed() {
        let (bits, overlap) = (10, 8);
        let mut stft = Stft::new(bits, overlap).measuring();
        let late = Stft::latency(bits, overlap);
        let mut levelled = Levelled::default();
        // A sound that grows a hundredfold comes out at one level: each window's bins are
        // scaled by what the whole window had.
        let sound = noise(late + 24 * (1 << bits), 5);
        let mut powers = Vec::new();
        let mut sum = 0.0f64;
        for (n, &x) in sound.iter().enumerate() {
            let grown = 0.01 + n as f32 / sound.len() as f32;
            let wet = stft.next([x[0] * grown, x[1] * grown], &mut levelled);
            sum += f64::from(wet[0]).powi(2);
            if n % 4096 == 4095 {
                powers.push(sum);
                sum = 0.0;
            }
        }
        assert!(levelled.measured > 20 * 511);
        let settled = &powers[2..];
        let (least, most) = settled.iter().fold((f64::MAX, 0.0f64), |(l, m), &p| (l.min(p), m.max(p)));
        assert!(most / least < 1.3, "{least} to {most}");
        // Without it, the same transform asks nothing of `measure`.
        let mut plain = Stft::new(bits, overlap);
        let mut unmeasured = Levelled::default();
        for &x in &sound[..8192] {
            plain.next(x, &mut unmeasured);
        }
        assert_eq!(unmeasured.measured, 0);
    }

    /// Each channel by a gain of its own, and the left turned a quarter.
    struct Gains;

    impl Bins for Gains {
        fn begin(&mut self) {}

        fn bin(&mut self, _: usize, [left, right]: [Complex; 2]) -> [Complex; 2] {
            [left.turned().scale(0.5), right.scale(-2.0)]
        }
    }

    #[test]
    fn each_channel_is_changed_by_its_own_gain_and_a_turn_keeps_the_level() {
        let (bits, overlap) = (10, 8);
        let mut stft = Stft::new(bits, overlap);
        let late = Stft::latency(bits, overlap);
        let sound = noise(late + 8 * (1 << bits), 11);
        let (mut left, mut right, mut was) = (0.0f64, 0.0f64, [0.0f64; 2]);
        for (n, &x) in sound.iter().enumerate() {
            let wet = stft.next(x, &mut Gains);
            if n >= late + (1 << bits) {
                let before = sound[n - late];
                left += f64::from(wet[0]).powi(2);
                right += f64::from(wet[1]).powi(2);
                was[0] += f64::from(before[0]).powi(2);
                was[1] += f64::from(before[1]).powi(2);
            }
        }
        // But for bins 0 and N/2, two of a thousand, which stay as they are.
        assert!(((left / was[0]).sqrt() - 0.5).abs() < 0.01, "{}", (left / was[0]).sqrt());
        assert!(((right / was[1]).sqrt() - 2.0).abs() < 0.02, "{}", (right / was[1]).sqrt());
    }

    #[test]
    fn it_is_silent_again_once_cleared() {
        let mut stft = Stft::new(8, 4);
        let mut untouched = Untouched::default();
        for x in noise(1000, 3) {
            stft.next(x, &mut untouched);
        }
        stft.clear();
        for _ in 0..1000 {
            assert_eq!(stft.next([0.0; 2], &mut untouched), [0.0; 2]);
        }
    }
}
