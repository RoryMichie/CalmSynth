//! Electra X's Reverb G (its effect 72), a gated reverb, measured from clicks and noise through it
//! (work/electra rg72.py, tfn.py, mixlaw.py).
//!
//! Each side on its own: a burst of dense echoes, the sides' unalike, its onset and end in twelve
//! steps of the first control (34 ms to 118 ms at its least, 542 ms to 1074 ms at its most; each
//! step twice the length of one three or four below, like note lengths at 120 beats a minute),
//! falling a few decibels across, then let go over about 50 ms; the same energy however long. Below a quarter the second control starts
//! it later: at 0 only its last third sounds. Then a one-pole low pass at 51 kHz times e to the
//! -5.3 times the third control (none at 0) and a one-pole low cut at 2100 Hz times the fourth
//! control's square. The mix crossfades from the dry sound.
//!
//! The echoes are velvet noise: 1500 a second, one a slot, each plus or minus, the slots' places
//! drawn by a fixed seed so that a preset sounds the same each time.
//!
//! Tested below and in testing/tests/electra.rs.

pub const DENSITY: f32 = 1500.0;
pub const RELEASE: f32 = 0.0112;
pub const RELEASE_LENGTH: f32 = 0.05;
pub const LONGEST: f32 = 1.2;
/// The fall across the burst in dB by the first control at 0, 0.25, 0.5, 0.75, 1 (measured).
pub const FALL: [f32; 5] = [-5.4, -4.0, -2.6, -2.0, -1.1];
/// The level in dB over the burst's shortening by the second control at 0, 0.25, 0.5, 0.75, 1
/// (measured).
pub const LEVEL: [f32; 5] = [-1.2, -0.94, 0.0, -0.3, -1.9];

fn table(t: &[f32; 5], c: f32) -> f32 {
    let at = c.clamp(0.0, 1.0) * 4.0;
    let k = (at as usize).min(3);
    t[k] + (t[k + 1] - t[k]) * (at - k as f32)
}

/// The burst's onset and end in seconds at each of the first control's twelve steps (measured).
pub const SPANS: [(f32, f32); 12] = [
    (0.034, 0.118),
    (0.050, 0.148),
    (0.068, 0.180),
    (0.090, 0.222),
    (0.100, 0.230),
    (0.134, 0.306),
    (0.180, 0.392),
    (0.202, 0.436),
    (0.270, 0.562),
    (0.360, 0.734),
    (0.406, 0.818),
    (0.542, 1.074),
];
/// The level over the burst's own, in dB (measured on a sawtooth and on noise).
pub const GAIN: f32 = 1.5;

/// The burst's onset and end in seconds by the first control: its step is the twelfths it
/// reaches past, so a twelfth exactly is still the step below.
pub fn span(size: f32) -> (f32, f32) {
    let step = (libm::ceilf(size.clamp(0.0, 1.0) * 12.0) as usize).clamp(1, 12) - 1;
    SPANS[step]
}

/// How much of the burst sounds, from its end back, by the second control.
pub fn kept(start: f32) -> f32 {
    (0.337 + 2.33 * start.clamp(0.0, 1.0)).min(1.0)
}

/// The low pass's corner in hertz by the third control.
pub fn high_cut(control: f32) -> f32 {
    51000.0 * libm::expf(-5.3 * control.clamp(0.0, 1.0))
}

/// The low cut's corner in hertz by the fourth control.
pub fn low_cut(control: f32) -> f32 {
    let c = control.clamp(0.0, 1.0);
    2100.0 * c * c
}

fn length(rate: f32) -> usize {
    (rate * LONGEST) as usize + 8
}

/// The most echoes a side holds.
fn most() -> usize {
    ((SPANS[11].1 + RELEASE_LENGTH) * DENSITY) as usize + 2
}

/// The echoes of one side, into `out` (which holds [`most`] without growing): each its delay in
/// samples and its gain.
fn echoes(out: &mut Vec<(u32, f32)>, rate: f32, size: f32, start: f32, seed: u32) {
    let (on, end) = span(size);
    let from = end - kept(start) * (end - on);
    let full = end - on;
    let last = end + RELEASE_LENGTH;
    let slot = 1.0 / DENSITY;
    let fall = table(&FALL, size);
    // The same energy however long: each echo's gain by the full burst's count.
    let count = (full * DENSITY).max(1.0);
    let base = libm::powf(10.0, (GAIN + table(&LEVEL, start)) / 20.0) / libm::sqrtf(count);
    let mut state = seed | 1;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        state as f32 / u32::MAX as f32
    };
    out.clear();
    let mut t = from;
    while t < last && out.len() < out.capacity() {
        let at = t + random() * slot;
        let sign = if random() < 0.5 { -1.0 } else { 1.0 };
        let shape = if at <= end {
            libm::powf(10.0, fall * (at - from) / (end - from).max(1e-6) / 20.0)
        } else {
            libm::powf(10.0, fall / 20.0) * libm::expf(-(at - end) / RELEASE)
        };
        let n = (at * rate) as u32;
        if (n as usize) < length(rate) - 1 {
            out.push((n, sign * base * shape));
        }
        t += slot;
    }
}

/// Electra's Reverb G, stereo.
#[derive(Clone, Debug)]
pub struct Gated {
    rate: f32,
    line: [Vec<f32>; 2],
    at: usize,
    held: [f32; 2],
    echoes: [Vec<(u32, f32)>; 2],
    low: [f32; 2],
    cut: [[f32; 2]; 2],
}

impl Gated {
    pub fn new(rate: f32) -> Self {
        let n = length(rate);
        let echoes = [Vec::with_capacity(most()), Vec::with_capacity(most())];
        Self { rate, line: [vec![0.0; n], vec![0.0; n]], at: 0, held: [-1.0; 2], echoes, low: [0.0; 2], cut: [[0.0; 2]; 2] }
    }

    /// The bytes `new` takes from the heap, and its echoes at their most.
    pub fn bytes(rate: f32) -> usize {
        2 * 4 * length(rate) + 2 * core::mem::size_of::<(u32, f32)>() * most()
    }

    pub fn clear(&mut self) {
        self.line.iter_mut().for_each(|l| l.iter_mut().for_each(|s| *s = 0.0));
        self.low = [0.0; 2];
        self.cut = [[0.0; 2]; 2];
    }

    /// One frame: the first and second controls (0 to 1), the low pass's and low cut's corners in
    /// hertz, and the mix.
    pub fn next(&mut self, x: [f32; 2], size: f32, start: f32, high_cut: f32, low_cut: f32, mix: f32) -> [f32; 2] {
        if (size - self.held[0]).abs() > 1e-4 || (start - self.held[1]).abs() > 1e-4 {
            self.held = [size, start];
            let [a, b] = &mut self.echoes;
            echoes(a, self.rate, size, start, 0x9e37_79b9);
            echoes(b, self.rate, size, start, 0x85eb_ca6b);
        }
        let n = self.line[0].len();
        let k = if high_cut >= 0.42 * self.rate { 1.0 } else { 1.0 - libm::expf(-core::f32::consts::TAU * high_cut.max(1.0) / self.rate) };
        let a = libm::expf(-core::f32::consts::TAU * low_cut.max(0.0) / self.rate);
        let mut out = [0.0; 2];
        for side in 0..2 {
            self.line[side][self.at] = x[side];
            let line = &self.line[side];
            let mut y = 0.0;
            for &(back, g) in &self.echoes[side] {
                y += g * line[(self.at + n - back as usize) % n];
            }
            self.low[side] += k * (y - self.low[side]);
            let c = a * (self.cut[side][1] + self.low[side] - self.cut[side][0]);
            self.cut[side] = [self.low[side], c];
            out[side] = c;
        }
        self.at = (self.at + 1) % n;
        let m = mix.clamp(0.0, 1.0);
        [x[0] + m * (out[0] - x[0]), x[1] + m * (out[1] - x[1])]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn electra_gated_reverb_bursts_where_measured() {
        let rate = 48000.0;
        let mut g = Gated::new(rate);
        let mut energy = Vec::new();
        for n in 0..(0.5 * rate) as usize {
            let x = if n == 0 { 1.0 } else { 0.0 };
            let [l, _] = g.next([x, x], 0.5, 0.5, 60000.0, 0.0, 1.0);
            energy.push(l * l);
        }
        let ms = |t: f32| energy[(t * rate) as usize..((t + 0.01) * rate) as usize].iter().sum::<f32>();
        // Measured: silent before 0.13 s, a burst to 0.31 s, gone by 0.36 s.
        assert!(ms(0.10) == 0.0);
        assert!(ms(0.2) > 0.0 && ms(0.29) > 0.0);
        assert!(ms(0.4) < 1e-4 * ms(0.2));
        let total: f32 = energy.iter().sum();
        assert!(total > 1.0 && total < 2.5, "{total}");
        assert_eq!(span(0.25), SPANS[2]);
        assert_eq!(span(0.26), SPANS[3]);
        assert_eq!(span(0.0), SPANS[0]);
        assert_eq!(span(1.0), SPANS[11]);
    }

    #[test]
    fn electra_gated_reverb_sides_are_unalike() {
        let (mut a, mut b) = (Vec::with_capacity(most()), Vec::with_capacity(most()));
        echoes(&mut a, 48000.0, 0.5, 0.5, 0x9e37_79b9);
        echoes(&mut b, 48000.0, 0.5, 0.5, 0x85eb_ca6b);
        assert!(!a.is_empty());
        assert_ne!(a, b);
    }
}
