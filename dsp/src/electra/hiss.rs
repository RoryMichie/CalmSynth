//! Electra X's Noise effect (its effect 64): a hiss added to the sound, whatever the sound, which
//! goes on after the notes end (measured as the wet sound less a dry copy, work/electra nfx1.py).
//!
//! - Its second control a pink noise, PINK times the control squared in level, and its first a
//!   white noise, WHITE times the control squared; its third and fourth do nothing. The same
//!   noise on both sides (measured with the layer panned hard left, 2.2 dB up on the middle, which
//!   these levels take off).
//! - The mix crossfades from the dry sound to the sound with the hiss.
//!
//! The pink noise is white noise through Paul Kellet's filter, its level set to unit power.
//!
//! Tested below and in testing/tests/electra.rs.

/// The pink and white noises' levels at a control of 1.
pub const PINK: f32 = 0.277;
pub const WHITE: f32 = 0.144;
/// What brings Kellet's filter's output for a white noise of unit power back to unit power.
const PINK_SCALE: f32 = 0.333;

/// Electra's Noise effect, stereo, the same hiss on each side.
#[derive(Clone, Debug)]
pub struct Hiss {
    start: u32,
    seed: u32,
    pink: [f32; 7],
}

impl Hiss {
    pub fn new(seed: u32) -> Self {
        Self { start: seed | 1, seed: seed | 1, pink: [0.0; 7] }
    }

    /// As it was made, its noise starting over.
    pub fn clear(&mut self) {
        self.seed = self.start;
        self.pink = [0.0; 7];
    }

    /// A white noise of unit power.
    fn white(&mut self) -> f32 {
        let s = &mut self.seed;
        *s ^= *s << 13;
        *s ^= *s >> 17;
        *s ^= *s << 5;
        (*s as f32 / u32::MAX as f32 * 2.0 - 1.0) * 3f32.sqrt()
    }

    fn pink(&mut self, w: f32) -> f32 {
        let b = &mut self.pink;
        b[0] = 0.99886 * b[0] + w * 0.0555179;
        b[1] = 0.99332 * b[1] + w * 0.0750759;
        b[2] = 0.96900 * b[2] + w * 0.1538520;
        b[3] = 0.86650 * b[3] + w * 0.3104856;
        b[4] = 0.55000 * b[4] + w * 0.5329522;
        b[5] = -0.7616 * b[5] - w * 0.0168980;
        let out = b[0] + b[1] + b[2] + b[3] + b[4] + b[5] + b[6] + w * 0.5362;
        b[6] = w * 0.115926;
        out * PINK_SCALE
    }

    /// The next stereo sample: the sound with the hiss, by the pink and white controls, 0 to 1,
    /// and the mix.
    pub fn next(&mut self, x: [f32; 2], pink: f32, white: f32, mix: f32) -> [f32; 2] {
        let m = mix.clamp(0.0, 1.0);
        let p = pink.clamp(0.0, 1.0);
        let w = white.clamp(0.0, 1.0);
        let a = self.white();
        let b = self.white();
        let hiss = PINK * p * p * self.pink(a) + WHITE * w * w * b;
        [x[0] + m * hiss, x[1] + m * hiss]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_hiss_is_as_loud_as_electras() {
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        let mut h = Hiss::new(7);
        let pink: Vec<f32> = (0..200_000).map(|_| h.next([0.0; 2], 1.0, 0.0, 1.0)[0]).collect();
        assert!((rms(&pink[10_000..]) - PINK).abs() < 0.03, "{}", rms(&pink[10_000..]));
        let white: Vec<f32> = (0..200_000).map(|_| h.next([0.0; 2], 0.0, 1.0, 1.0)[0]).collect();
        assert!((rms(&white) - WHITE).abs() < 0.005, "{}", rms(&white));
        // Measured with both at a half: 0.097, 0.075 in the middle.
        let both: Vec<f32> = (0..200_000).map(|_| h.next([0.0; 2], 0.5, 0.5, 1.0)[0]).collect();
        assert!((rms(&both[10_000..]) - 0.075).abs() < 0.008, "{}", rms(&both[10_000..]));
    }
}
