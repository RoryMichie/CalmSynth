//! Filters after analog circuits, ported from Surge XT's sst-filters (GPL-3, as CalmSynth is;
//! Rory, 29 September 2026), which adapted them from Odin 2's by TheWaveWarden: the Korg 35 of
//! the MS-20, and the diode ladder of the TB-303. Surge runs them four voices at a time in SSE;
//! here they are a sample of one channel at a time, and where Surge takes a reciprocal by the
//! processor's twelve-bit estimate, these divide. Their cutoffs are held from 5 Hz to 0.3 of the
//! rate, as Surge holds them, and worked out every sample, so they may move at audio rate.

use crate::svf::fast_tan;

/// tan(pi f / rate), the cutoff held as Surge holds it.
#[inline(always)]
fn warped(hertz: f32, period: f32) -> f32 {
    let most = 0.3 / period;
    let hertz = if hertz.is_nan() { 5.0 } else { hertz.clamp(5.0, most) };
    fast_tan(std::f32::consts::PI * hertz * period)
}

/// A one-pole low pass of zero-delay feedback, (x - z) G + z, advancing `z`.
#[inline(always)]
fn low_pass(g: f32, x: f32, z: &mut f32) -> f32 {
    let v = (x - *z) * g;
    let out = v + *z;
    *z = v + out;
    out
}

/// A tanh fast enough to take every sample, held at 1 beyond 3, as Surge's clamped one is.
#[inline(always)]
fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    // The Padé approximant of tanh Surge uses, exact at nothing and meeting 1 at 3.
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

/// The Korg 35: a one-pole each way and a two-pole loop, low pass, 12 dB an octave, or high pass,
/// 6 dB an octave without resonance (measured: 20 dB down a decade below its cutoff),
/// its resonance from 0 to 1 (Surge's k, 1.96 at the most, held from 0.01), and a saturation from
/// 0 to 4 in the loop, Surge's none to extreme, blended in below 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Korg35 {
    low: f32,
    high: f32,
    second: f32,
}

impl Korg35 {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next sample of `x` through the filter.
    #[inline]
    pub fn next(
        &mut self,
        high_pass: bool,
        x: f32,
        cutoff: f32,
        resonance: f32,
        saturation: f32,
        period: f32,
    ) -> f32 {
        let g = warped(cutoff, period);
        let gp1 = 1.0 + g;
        let big_g = g / gp1;
        let k = (resonance * 1.96).clamp(0.01, 1.96);
        let (lb, hb) = if high_pass {
            (1.0 / gp1, -big_g / gp1)
        } else {
            ((k - k * big_g) / gp1, -1.0 / gp1)
        };
        let alpha = 1.0 / (1.0 - k * big_g + k * big_g * big_g);
        let saturation = if saturation.is_nan() { 0.0 } else { saturation.clamp(0.0, 4.0) };
        let blend = saturation.min(1.0);
        let saturate = |x: f32| x * (1.0 - blend) + soft_clip(x * saturation) * blend;
        if high_pass {
            let y1 = x - low_pass(big_g, x, &mut self.high);
            let s35 = hb * self.second + lb * self.low;
            let u = alpha * (y1 + s35);
            let y = saturate(k * u);
            let through = y - low_pass(big_g, y, &mut self.second);
            low_pass(big_g, through, &mut self.low);
            y / k
        } else {
            let y1 = low_pass(big_g, x, &mut self.low);
            let s35 = lb * self.second + hb * self.high;
            let u = saturate(alpha * (y1 + s35));
            let y = k * low_pass(big_g, u, &mut self.second);
            let _ = y - low_pass(big_g, y, &mut self.high);
            y / k
        }
    }
}

/// The diode ladder: four one-poles coupled as a TB-303's diodes couple them, not buffered as a
/// Moog's are, taken after the first, second, third, or fourth for 6 to 24 dB an octave, each
/// with Surge's level; its resonance from 0 to 1 (Surge's k, 16 at the most), the input raised
/// as the resonance takes the passband down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiodeLadder {
    z: [f32; 4],
    /// The feedback into the first three stages, as it was the sample before.
    feedback: [f32; 3],
}

impl DiodeLadder {
    pub fn new() -> Self {
        Self::default()
    }

    /// The next sample of `x` through the ladder, taken after `poles` stages, 1 to 4.
    #[inline]
    pub fn next(&mut self, poles: usize, x: f32, cutoff: f32, resonance: f32, period: f32) -> f32 {
        let g = warped(cutoff, period);
        let g4 = 0.5 * g / (1.0 + g);
        let g3 = 0.5 * g / (1.0 + g - 0.5 * g * g4);
        let g2 = 0.5 * g / (1.0 + g - 0.5 * g * g3);
        let g1 = g / (1.0 + g - g * g2);
        let gamma = g4 * g3 * g2 * g1;
        let alpha = g / (1.0 + g);
        let km = (resonance * 16.0).clamp(0.0, 16.0);
        let (sg3, sg2, sg1) = (g4, g4 * g3, g4 * g3 * g2);
        let gp1 = 1.0 + g;
        let hg = 0.5 * g;
        let beta1 = 1.0 / (gp1 - g * g2);
        let beta2 = 1.0 / (gp1 - hg * g3);
        let beta3 = 1.0 / (gp1 - hg * g4);
        let beta4 = 1.0 / gp1;
        let gamma1 = g1 * g2 + 1.0;
        let gamma2 = g2 * g3 + 1.0;
        let gamma3 = g3 * g4 + 1.0;
        let [z1, z2, z3, z4] = self.z;
        let fo = |beta: f32, delta: f32, feedback: f32, z: f32| (feedback * delta + z) * beta;
        let feedback3 = fo(beta4, 0.0, 0.0, z4);
        let feedback2 = fo(beta3, hg, self.feedback[2], z3);
        let feedback1 = fo(beta2, hg, self.feedback[1], z2);
        let (fo1, fo2, fo3, fo4) = (
            fo(beta1, g, feedback1, z1),
            fo(beta2, hg, feedback2, z2),
            fo(beta3, hg, feedback3, z3),
            fo(beta4, 0.0, 0.0, z4),
        );
        let sigma = sg1 * fo1 + sg2 * fo2 + sg3 * fo3 + fo4;
        self.feedback = [feedback1, feedback2, feedback3];
        let compensated = (0.3 * km + 1.0) * x;
        let u = (compensated - km * sigma) / (km * gamma + 1.0);
        let stage = |input: f32, gamma: f32, feedback: f32, epsilon: f32, feedback_output: f32, ma0: f32, z: &mut f32| {
            let i = input * gamma + feedback + epsilon * feedback_output;
            let v = (ma0 * i - *z) * alpha;
            let out = v + *z;
            *z = v + out;
            out
        };
        let mut z = self.z;
        let r1 = stage(u, gamma1, feedback1, g2, fo1, 1.0, &mut z[0]);
        let r2 = stage(r1, gamma2, feedback2, g3, fo2, 0.5, &mut z[1]);
        let r3 = stage(r2, gamma3, feedback3, g4, fo3, 0.5, &mut z[2]);
        let r4 = stage(r3, 1.0, 0.0, 0.0, fo4, 0.5, &mut z[3]);
        self.z = z;
        match poles {
            1 => r1 * 0.125,
            2 => r2 * 0.3,
            3 => r3 * 0.6,
            _ => r4 * 1.2,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// The level in dB of a sine at `frequency` through `filter`, settled.
    fn gain(mut filter: impl FnMut(f32) -> f32, frequency: f64) -> f64 {
        let n = 48_000;
        let mut power = 0.0;
        for k in 0..n {
            let x = (std::f64::consts::TAU * frequency * k as f64 / RATE).sin() as f32;
            let y = filter(x);
            if k >= n / 2 {
                power += f64::from(y).powi(2);
            }
        }
        10.0 * (power / (n / 2) as f64 * 2.0).log10()
    }

    #[test]
    fn a_korg_35_passes_below_and_cuts_above_or_the_other_way() {
        let period = (1.0 / RATE) as f32;
        let low = |f| {
            let mut k = Korg35::new();
            gain(move |x| k.next(false, x, 1000.0, 0.0, 0.0, period), f)
        };
        let high = |f| {
            let mut k = Korg35::new();
            gain(move |x| k.next(true, x, 1000.0, 0.0, 0.0, period), f)
        };
        assert!(low(100.0).abs() < 1.0, "{}", low(100.0));
        assert!(low(8000.0) < -30.0, "{}", low(8000.0));
        assert!(high(8000.0).abs() < 1.5, "{}", high(8000.0));
        // Without resonance its high pass falls 6 dB an octave, 20 a decade (measured).
        assert!((high(100.0) + 20.0).abs() < 1.0, "{}", high(100.0));
    }

    #[test]
    fn a_korg_35_rings_at_its_cutoff_with_resonance() {
        let period = (1.0 / RATE) as f32;
        let peak = |resonance| {
            let mut k = Korg35::new();
            gain(move |x| k.next(false, x, 1000.0, resonance, 0.0, period), 1000.0)
        };
        assert!(peak(0.9) > peak(0.1) + 6.0, "{} {}", peak(0.9), peak(0.1));
    }

    #[test]
    fn a_diode_ladder_falls_faster_with_more_poles() {
        let period = (1.0 / RATE) as f32;
        let at = |poles, f| {
            let mut d = DiodeLadder::new();
            gain(move |x| d.next(poles, x, 500.0, 0.0, period), f)
        };
        let falls: Vec<f64> = (1..=4).map(|poles| at(poles, 100.0) - at(poles, 8000.0)).collect();
        assert!(falls.windows(2).all(|w| w[1] > w[0] + 3.0), "{falls:?}");
        // Four poles, four octaves above the cutoff: 24 dB an octave, near enough.
        assert!(falls[3] > 60.0, "{falls:?}");
    }

    #[test]
    fn a_diode_ladder_rings_with_resonance_and_stays_finite_at_the_most() {
        let period = (1.0 / RATE) as f32;
        let peak = |resonance| {
            let mut d = DiodeLadder::new();
            gain(move |x| d.next(4, x, 1000.0, resonance, period), 1000.0)
        };
        assert!(peak(0.8) > peak(0.0) + 6.0, "{} {}", peak(0.8), peak(0.0));
        let mut d = DiodeLadder::new();
        let loudest = (0..48_000)
            .map(|k| d.next(4, if k < 10 { 1.0 } else { 0.0 }, 2000.0, 1.0, period).abs())
            .fold(0.0f32, f32::max);
        assert!(loudest.is_finite() && loudest < 10.0, "{loudest}");
    }
}
