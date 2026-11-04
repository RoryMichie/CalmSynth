//! sst-basic-blocks' Lanczos resampler (include/sst/basic-blocks/dsp/LanczosResampler.h), all of
//! it that Surge's Twist oscillator calls: a four-lobe Lanczos kernel tabled at 8192 points between
//! samples, two channels written into a ring twice over so that a read never wraps, and the input
//! and output phases it keeps in input samples.
//!
//! Where Surge reads four weights at a time in SIMD, this reads them one at a time in the same
//! order of sums (the two halves of eight added lane by lane, then the four lanes as Surge's
//! `sum_ps_to_float` adds them, (0 + 2) + (1 + 3)), so that it gives the same bits.

use std::sync::OnceLock;

const A: usize = 4;
const WIDTH: usize = 2 * A;
const TABLE_POINTS: usize = 8192;
const BUFFER: usize = 4096;

struct Tables {
    table: Box<[[f32; WIDTH]]>,
    dx: Box<[[f32; WIDTH]]>,
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        use std::f64::consts::PI;
        let kernel = |x: f64| {
            if x.abs() < 1e-7 { 1.0 } else { A as f64 * (PI * x).sin() * (PI * x / A as f64).sin() / (PI * PI * x * x) }
        };
        let dxs = 1.0 / TABLE_POINTS as f64;
        let table: Vec<[f32; WIDTH]> = (0..=TABLE_POINTS)
            .map(|t| {
                let x0 = dxs * t as f64;
                std::array::from_fn(|i| kernel(x0 + i as f64 - A as f64) as f32)
            })
            .collect();
        let mut dx: Vec<[f32; WIDTH]> =
            (0..TABLE_POINTS).map(|t| std::array::from_fn(|i| table[t + 1][i] - table[t][i])).collect();
        dx.push(dx[0]);
        Tables { table: table.into_boxed_slice(), dx: dx.into_boxed_slice() }
    })
}

/// Makes the kernel's tables, so that the first resampler made on the audio thread finds them.
pub fn warm() {
    let _ = tables();
}

/// sst-basic-blocks' LanczosResampler of two channels.
pub struct Lanczos {
    input: [Box<[f32]>; 2],
    wp: usize,
    phase_i: f64,
    phase_o: f64,
    d_phase_o: f64,
}

impl Lanczos {
    /// Bytes it allocates.
    pub const MEMORY: usize = 2 * 2 * BUFFER * size_of::<f32>();

    /// From `input_rate` to `output_rate`, both held in single precision as Surge holds them.
    pub fn new(input_rate: f32, output_rate: f32) -> Self {
        warm();
        Self {
            input: [0, 1].map(|_| vec![0.0; 2 * BUFFER].into_boxed_slice()),
            wp: 0,
            phase_i: 0.0,
            phase_o: 0.0,
            d_phase_o: f64::from(input_rate / output_rate),
        }
    }

    /// Back to as it was made.
    pub fn clear(&mut self) {
        for channel in &mut self.input {
            channel.fill(0.0);
        }
        self.wp = 0;
        self.phase_i = 0.0;
        self.phase_o = 0.0;
    }

    #[inline]
    pub fn push(&mut self, l: f32, r: f32) {
        self.input[0][self.wp] = l;
        self.input[0][self.wp + BUFFER] = l;
        self.input[1][self.wp] = r;
        self.input[1][self.wp + BUFFER] = r;
        self.wp = (self.wp + 1) & (BUFFER - 1);
        self.phase_i += 1.0;
    }

    #[inline]
    fn read(&self, x_back: f64) -> (f32, f32) {
        let t = tables();
        let p0 = self.wp as f64 - x_back;
        let idx0 = p0.floor();
        let off0 = 1.0 - (p0 - idx0);
        let mut idx = ((idx0 as i64 + BUFFER as i64) as usize) & (BUFFER - 1);
        if idx <= A {
            idx += BUFFER;
        }
        let off0byto = off0 * TABLE_POINTS as f64;
        let tidx = (off0byto as usize).min(TABLE_POINTS);
        let fidx = (off0byto - tidx as f64) as f32;
        let w: [f32; WIDTH] = std::array::from_fn(|i| t.table[tidx][i] + t.dx[tidx][i] * fidx);
        let sum = |c: usize| {
            let d = &self.input[c][idx - A..idx + A];
            let lanes: [f32; 4] = std::array::from_fn(|k| w[k] * d[k] + w[k + 4] * d[k + 4]);
            (lanes[0] + lanes[2]) + (lanes[1] + lanes[3])
        };
        (sum(0), sum(1))
    }

    /// How many more inputs it needs before it can give `desired` outputs.
    #[inline]
    pub fn inputs_required(&self, desired: usize) -> usize {
        let res = (A + 1) as f64 - (self.phase_i - self.phase_o - self.d_phase_o * desired as f64);
        (res + 1.0).max(0.0) as usize
    }

    /// populateNext: as many outputs as are ready, up to `l.len()`.
    pub fn populate_next(&mut self, l: &mut [f32], r: &mut [f32]) -> usize {
        let max = l.len().min(r.len());
        let mut populated = 0;
        while populated < max && (self.phase_i - self.phase_o) > (A + 1) as f64 {
            let (a, b) = self.read(self.phase_i - self.phase_o);
            l[populated] = a;
            r[populated] = b;
            self.phase_o += self.d_phase_o;
            populated += 1;
        }
        populated
    }

    /// populateNextBlockSizeOS: exactly `l.len()` outputs, the caller having checked there are
    /// enough.
    pub fn populate_block(&mut self, l: &mut [f32], r: &mut [f32]) {
        let r0 = self.phase_i - self.phase_o;
        let n = l.len().min(r.len());
        for i in 0..n {
            let (a, b) = self.read(r0 - i as f64 * self.d_phase_o);
            l[i] = a;
            r[i] = b;
        }
        self.phase_o += n as f64 * self.d_phase_o;
    }

    pub fn advance_read_pointer(&mut self, n: usize) {
        self.phase_o += n as f64 * self.d_phase_o;
    }

    pub fn renormalize_phases(&mut self) {
        self.phase_i -= self.phase_o;
        self.phase_o = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sine_comes_through_at_twice_the_rate() {
        let mut r = Lanczos::new(48_000.0, 96_000.0);
        let f = 1000.0 / 48_000.0;
        let mut n = 0;
        let mut out_l = vec![0.0f32; 4096];
        let mut out_r = vec![0.0f32; 4096];
        let mut got = 0;
        while got < 2048 {
            let x = (2.0 * std::f64::consts::PI * f * n as f64).sin() as f32;
            r.push(x, -x);
            n += 1;
            got += r.populate_next(&mut out_l[got..], &mut out_r[got..]);
        }
        // Past the start, each output is the sine at half the input's step.
        let peak = out_l[1000..2000].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((peak - 1.0).abs() < 0.01, "{peak}");
        for i in 1000..2000 {
            assert!((out_l[i] + out_r[i]).abs() < 1e-6);
        }
    }
}
