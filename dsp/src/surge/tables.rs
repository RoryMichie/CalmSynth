//! Surge's windowed sinc, from sst-basic-blocks' SurgeSincTableProvider: 12 taps of a sinc cut off
//! at 0.455 of the rate under a symmetric Blackman window, at 257 places between one sample and
//! the next, each followed by its difference to the next place over 65536, so that a position in
//! 65536ths of a 256th of a sample reads the table and corrects it to first order:
//!
//! ```text
//! kernel[i] = table[m + i] + frac * table[m + 12 + i]     m = 24 * (position in 256ths)
//! ```
//!
//! The 1x table, cut off at 0.85, is the one the effects that read between samples use.

use std::f64::consts::PI;
use std::sync::OnceLock;

/// Places between one sample and the next.
pub const FIR_M: usize = 256;
/// Taps.
pub const FIR_N: usize = 12;
/// Half the taps: where the kernel's middle is.
pub const FIR_OFFSET: usize = FIR_N / 2;

/// The tables, made once.
pub struct Sinc {
    /// Each place's 12 taps, then their differences to the next place's over 65536.
    pub table: [f32; (FIR_M + 1) * FIR_N * 2],
    /// Each place's 12 taps, cut off at 0.85.
    pub table_1x: [f32; (FIR_M + 1) * FIR_N],
}

fn sincf(x: f64) -> f64 {
    if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

fn symmetric_blackman(i: f64, n: usize) -> f64 {
    let i = i - (n / 2) as f64;
    let n = n as f64;
    0.42 - 0.5 * (2.0 * PI * i / n).cos() + 0.08 * (4.0 * PI * i / n).cos()
}

/// The tables, made the first time they are asked for.
pub fn sinc() -> &'static Sinc {
    static SINC: OnceLock<Sinc> = OnceLock::new();
    SINC.get_or_init(|| {
        let mut made = Sinc { table: [0.0; (FIR_M + 1) * FIR_N * 2], table_1x: [0.0; (FIR_M + 1) * FIR_N] };
        let (cutoff, cutoff_1x) = (0.455f32 as f64, 0.85f32 as f64);
        for j in 0..=FIR_M {
            for i in 0..FIR_N {
                let t = -(i as f64) + FIR_N as f64 / 2.0 + j as f64 / FIR_M as f64 - 1.0;
                let window = symmetric_blackman(t, FIR_N);
                made.table[j * FIR_N * 2 + i] = (window * cutoff * sincf(cutoff * t)) as f32;
                made.table_1x[j * FIR_N + i] = (window * cutoff_1x * sincf(cutoff_1x * t)) as f32;
            }
        }
        for j in 0..FIR_M {
            for i in 0..FIR_N {
                let next = made.table[(j + 1) * FIR_N * 2 + i] as f64;
                let here = made.table[j * FIR_N * 2 + i] as f64;
                made.table[j * FIR_N * 2 + FIR_N + i] = ((next - here) / 65536.0) as f32;
            }
        }
        made
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At every place the taps sum to near 1: the kernel's gain at 0 Hz.
    #[test]
    fn each_place_passes_what_is_low_at_about_unity() {
        let sinc = sinc();
        for j in 0..=FIR_M {
            let sum: f32 = sinc.table[j * FIR_N * 2..j * FIR_N * 2 + FIR_N].iter().sum();
            assert!((sum - 1.0).abs() < 0.02, "place {j}: {sum}");
        }
    }

    /// The differences carry one place to the next.
    #[test]
    fn the_differences_reach_the_next_place() {
        let sinc = sinc();
        for j in 0..FIR_M {
            for i in 0..FIR_N {
                let corrected = sinc.table[j * 24 + i] + 65536.0 * sinc.table[j * 24 + 12 + i];
                assert!((corrected - sinc.table[(j + 1) * 24 + i]).abs() < 1e-6);
            }
        }
    }
}
