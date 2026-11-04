//! What Surge's oscillators share, from sst-basic-blocks: its one-pole smoother of controls and
//! its line across a block (Lag.h, BlockInterpolators.h), its drift, its unison's spread and pans,
//! and its character filter (OscillatorDriftUnisonCharacter.h).
//!
//! Surge draws its drift from the C library's `rand()`; here each oscillator has a stream of its
//! own ([`Random`]), so the drift wanders as Surge's does without being the same wander.

/// A stream of random numbers, xorshift from a seed: the same whatever the host's blocks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Random(u64);

impl Random {
    /// A stream from `seed`, spread by SplitMix64's step so that neighbouring seeds are far apart.
    pub fn new(seed: u64) -> Self {
        let mut z = seed.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Self((z ^ (z >> 31)) | 1)
    }

    /// The next draw, from 0 up to 1, as `rand() / RAND_MAX` is.
    #[inline]
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

/// Surge's lag: a one-pole smoother of a control, moved once a block, `v += rate (target - v)`.
/// Its first target is taken at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lag {
    pub v: f32,
    target: f32,
    rate: f32,
    first: bool,
}

impl Lag {
    pub fn new(rate: f32) -> Self {
        Self { v: 0.0, target: 0.0, rate, first: true }
    }

    /// Where it is to go, Surge's `newValue`.
    #[inline]
    pub fn set(&mut self, target: f32) {
        self.target = target;
        if self.first {
            self.v = target;
            self.first = false;
        }
    }

    /// There at once, Surge's `instantize`.
    #[inline]
    pub fn instantize(&mut self) {
        self.v = self.target;
        self.first = false;
    }

    /// One block's step, Surge's `process`.
    #[inline]
    pub fn process(&mut self) {
        self.v = self.v * (1.0 - self.rate) + self.target * self.rate;
    }
}

/// Surge's lipol: a control moved in a line across a block, from where it was to its new target,
/// reaching it on the block's last sample. Its first target is taken at once.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lipol {
    current: f32,
    target: f32,
    first: bool,
}

impl Default for Lipol {
    fn default() -> Self {
        Self { current: 0.0, target: 0.0, first: true }
    }
}

impl Lipol {
    /// The next block's target.
    #[inline]
    pub fn set_target(&mut self, target: f32) {
        self.current = self.target;
        self.target = target;
        if self.first {
            self.first = false;
            self.current = target;
        }
    }

    /// There at once.
    #[inline]
    pub fn instantize(&mut self) {
        self.current = self.target;
    }

    /// The value at sample `k` of a block `size` long.
    #[inline]
    pub fn at(&self, k: usize, size: usize) -> f32 {
        let step = (self.target - self.current) * (4.0 / size as f32);
        self.current + step * ((k + 1) as f32 * 0.25)
    }
}

/// Surge's drift: a random walk through a one-pole low pass with its pole at 1 - 10^-5, scaled
/// back up by 1 / sqrt(10^-5), moved once a block.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct DriftLfo {
    d: f32,
    d2: f32,
}

impl DriftLfo {
    /// Begun at nothing, or with `nonzero` a little way off it, as Surge begins a voice.
    pub fn init(&mut self, nonzero: bool, random: &mut Random) {
        self.d = 0.0;
        self.d2 = if nonzero { 0.0005 * random.unit() } else { 0.0 };
    }

    /// One block's step.
    #[inline]
    pub fn next(&mut self, random: &mut Random) -> f32 {
        const FILTER: f32 = 0.00001;
        const M: f32 = 316.227_77;
        let rand11 = random.unit() * 2.0 - 1.0;
        self.d2 = self.d2 * (1.0 - FILTER) + rand11 * FILTER;
        self.d = self.d2 * M;
        self.d
    }

    /// Where it is.
    #[inline]
    pub fn val(&self) -> f32 {
        self.d
    }
}

/// Surge's unison: how `voices` copies spread their detune from -1 to 1, how they are panned, and
/// the gain that keeps them as loud as one, 1 / sqrt(voices).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unison {
    voices: usize,
    mid: f32,
    half: usize,
    odd: bool,
    bias: f32,
    sqrt: f64,
}

impl Unison {
    pub fn new(voices: usize) -> Self {
        Self {
            voices,
            mid: voices as f32 * 0.5 - 0.5,
            half: voices >> 1,
            odd: voices & 1 == 1,
            bias: if voices == 1 { 1.0 } else { (2.0 / (voices as f64 - 1.0)) as f32 },
            sqrt: (voices as f64).sqrt(),
        }
    }

    /// Copy `voice`'s detune is `bias * voice + offset` times the spread.
    pub fn detune_bias(&self) -> f32 {
        self.bias
    }

    pub fn detune_offset(&self) -> f32 {
        if self.voices == 1 { 0.0 } else { -1.0 }
    }

    /// One over the gain: sqrt(voices).
    pub fn attenuation_inv(&self) -> f32 {
        self.sqrt as f32
    }

    /// Copy `voice`'s gains left and right, 1 - d and 1 + d, from -1 to 1 across the copies, every
    /// other one mirrored.
    pub fn pan(&self, voice: usize) -> (f32, f32) {
        if self.voices == 1 {
            return (1.0, 1.0);
        }
        let mut d = (voice as f32 - self.mid).abs() / self.mid;
        if self.odd && voice >= self.half {
            d = -d;
        }
        if voice & 1 == 1 {
            d = -d;
        }
        (1.0 - d, 1.0 + d)
    }
}

/// Surge's character: the patch's warm, neutral, or bright, a filter of one pole and one zero
/// over what an oscillator makes, `y = a1 y' + b0 x + b1 x'`. Its frequency, 5 kHz, is counted at
/// the host's rate though the oscillators run at twice it, as Surge's is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Character {
    Warm,
    Neutral,
    Bright,
}

impl Character {
    /// Its coefficients b0, b1, a1 at `sample_rate`, the host's.
    pub fn coefficients(self, sample_rate: f64) -> (f32, f32, f32) {
        let filt = {
            let f = (1.0 - 2.0 * 5000.0 / sample_rate) as f32;
            f * f
        };
        match self {
            Self::Warm => (1.0 - filt, 0.0, filt),
            Self::Neutral => (1.0, 0.0, 0.0),
            Self::Bright => {
                let a0 = 1.0 / (1.0 - filt);
                (a0, -filt * a0, 0.0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unison_spreads_from_one_side_to_the_other() {
        let unison = Unison::new(3);
        let detunes: Vec<f32> =
            (0..3).map(|v| unison.detune_bias() * v as f32 + unison.detune_offset()).collect();
        assert_eq!(detunes, vec![-1.0, 0.0, 1.0]);
        assert_eq!(Unison::new(1).pan(0), (1.0, 1.0));
        let (l, r) = Unison::new(2).pan(0);
        assert_eq!((l, r), (0.0, 2.0));
    }

    #[test]
    fn a_lipol_reaches_its_target_on_the_last_sample() {
        let mut line = Lipol::default();
        line.set_target(1.0);
        line.set_target(2.0);
        assert_eq!(line.at(63, 64), 2.0);
        assert!((line.at(0, 64) - (1.0 + 1.0 / 64.0)).abs() < 1e-6);
    }

    #[test]
    fn the_random_stream_is_between_0_and_1() {
        let mut random = Random::new(7);
        for _ in 0..10_000 {
            let x = random.unit();
            assert!((0.0..1.0).contains(&x));
        }
    }
}
