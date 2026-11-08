//! The whipcrack's response: an allpass whose delay rises with frequency, the lows first and the
//! highs last, the highs arriving with the sound itself at the time. An allpass chain does the
//! other way, its delay greatest in the lows; turned round in time, a response h(n) becoming
//! h(L - n), every delay tau(f) becomes L - tau(f), and the lows come first. Such a filter has
//! poles outside the unit circle and cannot run as a recursion, but as a finite response it can:
//! so it is designed outright by its delay, in the frequency domain, and convolved.
//!
//! ```text
//! u(f)   = clamp(log2(f / low) / log2(high / low), 0, 1)
//! tau(f) = lead + (time - lead) * u(f)^curve        seconds; lead = min(time / 4, 1 / low)
//! phase(f) = -2 pi * integral from 0 to f of tau
//! H(f) = e^(i phase(f)),  h = inverse transform of H, cut to time + lead
//! ```
//!
//! A level of 1 at every frequency, so its energy is 1: white noise through it is as loud. The
//! lows below low all come at the lead, a short time after the sound goes in, as a band that
//! low cannot be placed in time closer than about a period of it; the highs above high all at the
//! time. The phase is summed in cycles in double precision, as at two seconds it reaches tens of
//! thousands of them. Cut at time + lead, a raised-cosine fade over the last lead.
//!
//! Tested below: its energy, and the time each band arrives at.

use crate::fft::{Complex, ComplexFft, Direction};

/// The response at `rate` for a sweep that ends at `time` seconds, from `low` to `high` hertz,
/// bent by `curve`.
pub fn response(rate: f64, time: f64, low: f64, high: f64, curve: f64) -> Vec<f32> {
    let time = time.max(0.001);
    let low = low.clamp(1.0, rate * 0.49);
    let high = high.clamp(low * 1.0001, rate * 0.5);
    let curve = curve.clamp(0.05, 20.0);
    let lead = (time / 4.0).min(1.0 / low);
    let taps = ((time + lead) * rate).ceil() as usize;
    let bits = (2 * taps).next_power_of_two().max(1024).trailing_zeros();
    let n = 1usize << bits;
    let delay = |f: f64| {
        let u = if f <= low { 0.0 } else { ((f / low).log2() / (high / low).log2()).min(1.0) };
        lead + (time - lead) * u.powf(curve)
    };
    let step = rate / n as f64;
    let mut spectrum = vec![Complex::ZERO; n];
    let mut cycles = 0.0f64;
    let mut before = delay(0.0);
    spectrum[0] = Complex::new(1.0, 0.0);
    for k in 1..=n / 2 {
        let now = delay(k as f64 * step);
        cycles = (cycles + (before + now) / 2.0 * step).fract();
        before = now;
        let angle = -std::f64::consts::TAU * cycles;
        spectrum[k] = if k == n / 2 {
            // Real at the Nyquist frequency, as a real response must be.
            Complex::new(libm::cos(angle).signum() as f32, 0.0)
        } else {
            Complex::new(libm::cos(angle) as f32, libm::sin(angle) as f32)
        };
        if k < n / 2 {
            spectrum[n - k] = spectrum[k].conj();
        }
    }
    ComplexFft::new(bits, Direction::Inverse).run(&mut spectrum);
    let fade = ((lead * rate) as usize).max(1).min(taps);
    (0..taps)
        .map(|t| {
            let from_end = taps - t;
            let w = if from_end < fade { 0.5 - 0.5 * libm::cos(std::f64::consts::PI * from_end as f64 / fade as f64) } else { 1.0 };
            (f64::from(spectrum[t].re) / n as f64 * w) as f32
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::response;

    /// Where the response's energy lies in a band about `f`: the mean time, in seconds, of a
    /// sine at `f` under a Hann window `width` cycles long, correlated with the response.
    fn arrives(h: &[f32], rate: f64, f: f64) -> f64 {
        // The response through a band: its correlation with a windowed sine at each lag, the
        // envelope's peak.
        let cycles = 6.0;
        let len = (cycles * rate / f) as usize;
        let (mut best, mut at) = (0.0, 0);
        for lag in (0..h.len()).step_by(16) {
            let (mut re, mut im) = (0.0, 0.0);
            for j in 0..len {
                let n = lag + j;
                if n >= h.len() {
                    break;
                }
                let w = 0.5 - 0.5 * (std::f64::consts::TAU * j as f64 / len as f64).cos();
                let x = std::f64::consts::TAU * f * j as f64 / rate;
                re += f64::from(h[n]) * w * x.cos();
                im += f64::from(h[n]) * w * x.sin();
            }
            let size = re * re + im * im;
            if size > best {
                best = size;
                at = lag + len / 2;
            }
        }
        at as f64 / rate
    }

    #[test]
    fn the_lows_arrive_first_and_the_highs_at_the_time() {
        let rate = 48_000.0;
        let h = response(rate, 0.3, 50.0, 12_800.0, 1.0);
        let energy: f64 = h.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        assert!((energy - 1.0).abs() < 0.02, "{energy}");
        // 50 Hz to 12.8 kHz is eight octaves; lead 0.02 s, so each octave 0.035 s later.
        for (f, expected) in [(400.0, 0.02 + 0.28 * 3.0 / 8.0), (1600.0, 0.02 + 0.28 * 5.0 / 8.0), (6400.0, 0.02 + 0.28 * 7.0 / 8.0)] {
            let at = arrives(&h, rate, f);
            assert!((at - expected).abs() < 0.004, "{f} Hz at {at}, not {expected}");
        }
    }
}
