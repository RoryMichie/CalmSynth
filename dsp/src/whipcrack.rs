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
//! With the band alone, the level is 1 within low to high and falls to nothing over half an
//! octave beyond each, as a raised cosine in octaves, a flat band pass: the rise of a bass alone,
//! say 40 to 300 Hz, under the whole sound at the time. The edges are soft so that the band does
//! not ring: a step in level rings for about one over its width in hertz, and half an octave at
//! 40 Hz is 12 Hz, some 80 ms, where a sixth would be 4 Hz and a quarter of a second. The ring
//! before the lows is cut at the response's start, as the lead is shorter: from 40 to 300 Hz in
//! 0.25 s, the level an octave below the band is -26 dB, and above it under -40.
//!
//! Otherwise a level of 1 at every frequency, so its energy is 1: white noise through it is as loud. The
//! lows below low all come at the lead, a short time after the sound goes in, as a band that
//! low cannot be placed in time closer than about a period of it; the highs above high all at the
//! time. The phase is summed in cycles in double precision, as at two seconds it reaches tens of
//! thousands of them. Cut at time + lead, a raised-cosine fade over the last lead.
//!
//! Tested below: its energy, and the time each band arrives at.

use crate::fft::{Complex, ComplexFft, Direction};

/// How far beyond each end of the band its edge falls away, in octaves, with the band alone.
pub const EDGE: f64 = 0.5;

/// The response at `rate` for a sweep that ends at `time` seconds, from `low` to `high` hertz,
/// bent by `curve`; with `band`, that band alone.
pub fn response(rate: f64, time: f64, low: f64, high: f64, curve: f64, band: bool) -> Vec<f32> {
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
    // The level: 1, or with the band alone 1 within it, a raised cosine in octaves at its edges.
    let level = |f: f64| {
        if !band {
            return 1.0;
        }
        let beyond = if f <= 0.0 {
            f64::INFINITY
        } else if f < low {
            (low / f).log2()
        } else if f > high {
            (f / high).log2()
        } else {
            0.0
        };
        if beyond >= EDGE { 0.0 } else { 0.5 + 0.5 * libm::cos(std::f64::consts::PI * beyond / EDGE) }
    };
    let step = rate / n as f64;
    let mut spectrum = vec![Complex::ZERO; n];
    let mut cycles = 0.0f64;
    let mut before = delay(0.0);
    spectrum[0] = Complex::new(level(0.0) as f32, 0.0);
    for k in 1..=n / 2 {
        let now = delay(k as f64 * step);
        cycles = (cycles + (before + now) / 2.0 * step).fract();
        before = now;
        let angle = -std::f64::consts::TAU * cycles;
        let a = level(k as f64 * step);
        spectrum[k] = if k == n / 2 {
            // Real at the Nyquist frequency, as a real response must be.
            Complex::new((a * libm::cos(angle).signum()) as f32, 0.0)
        } else {
            Complex::new((a * libm::cos(angle)) as f32, (a * libm::sin(angle)) as f32)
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
            let w = if from_end < fade {
                0.5 - 0.5 * libm::cos(std::f64::consts::PI * from_end as f64 / fade as f64)
            } else {
                1.0
            };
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
        let h = response(rate, 0.3, 50.0, 12_800.0, 1.0, false);
        let energy: f64 = h.iter().map(|&s| f64::from(s) * f64::from(s)).sum();
        assert!((energy - 1.0).abs() < 0.02, "{energy}");
        // 50 Hz to 12.8 kHz is eight octaves; lead 0.02 s, so each octave 0.035 s later.
        for (f, expected) in
            [(400.0, 0.02 + 0.28 * 3.0 / 8.0), (1600.0, 0.02 + 0.28 * 5.0 / 8.0), (6400.0, 0.02 + 0.28 * 7.0 / 8.0)]
        {
            let at = arrives(&h, rate, f);
            assert!((at - expected).abs() < 0.004, "{f} Hz at {at}, not {expected}");
        }
    }

    /// The response's level at `f`.
    fn level(h: &[f32], rate: f64, f: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, &s) in h.iter().enumerate() {
            let x = std::f64::consts::TAU * f * n as f64 / rate;
            re += f64::from(s) * x.cos();
            im -= f64::from(s) * x.sin();
        }
        (re * re + im * im).sqrt()
    }

    #[test]
    fn the_band_alone_is_flat_within_it_and_nothing_beyond_its_edges() {
        let rate = 48_000.0;
        let h = response(rate, 0.25, 40.0, 300.0, 2.0, true);
        for f in [45.0, 60.0, 100.0, 200.0, 290.0] {
            let at = level(&h, rate, f);
            assert!((at - 1.0).abs() < 0.03, "{at} at {f} Hz");
        }
        for f in [500.0, 1000.0, 5000.0] {
            let at = level(&h, rate, f);
            assert!(at < 0.01, "{at} at {f} Hz");
        }
        // An octave below: 0.048, -26 dB, as the low edge rings for longer than the lead before
        // the lows and is cut there.
        let at = level(&h, rate, 20.0);
        assert!(at < 0.06, "{at} at 20 Hz");
        // Still in time: 100 Hz, 1.32 of 2.91 octaves up, squared, at 0.025 + 0.225 * 0.206.
        let at = arrives(&h, rate, 100.0);
        let u: f64 = (100.0f64 / 40.0).log2() / (300.0f64 / 40.0).log2();
        assert!((at - (0.025 + 0.225 * u * u)).abs() < 0.01, "{at}");
    }
}
