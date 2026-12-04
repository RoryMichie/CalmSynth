//! Serum's chorus, as its code builds it (serum-notes/serum-chorus.md): each channel into two delay
//! lines, four in all, read where one phase's four quarters, folded into triangles, put them.
//!
//! ```text
//! p += rate / sample rate, wrapped;  tap i at p + i/4, folded: t = frac(...), 1 - t past a half
//! tap i's delay glides to base + depth t (base the first delay for taps 0 and 1, the second
//! for taps 2 and 3) by 50 / sample rate of the way a sample
//! the left feeds taps 0 and 2, the right taps 1 and 3; each line is read at its delay and
//! written x / 64 through the soft clip, plus the feedback times what it read, held to 1
//! wet = 32 times the low pass of the channel's two reads (Chamberlin's filter, two steps a
//! sample, Q 1.416); out = dry x + wet wet
//! ```

use crate::chamberlin::soft_clip;
use crate::line::Line;

/// The longest delay a tap reaches, in milliseconds: Serum's base of 20.1 and its depth of 125
/// at a triangle's top of a half.
pub const LONGEST_MS: f64 = 20.1 + 62.5 + 1.0;

/// What the chorus is given for a sample: hertz, milliseconds, and plain numbers.
#[derive(Clone, Copy, Debug)]
pub struct QuadSettings {
    pub rate: f64,
    pub first: f64,
    pub second: f64,
    pub depth: f64,
    pub feedback: f32,
    pub cutoff: f32,
    pub dry: f32,
    pub wet: f32,
}

/// Chamberlin's filter's low pass at two steps a sample, its band bent by 0.15 b^3.
#[derive(Clone, Copy, Default)]
struct Lowpass {
    low: f32,
    band: f32,
}

impl Lowpass {
    fn next(&mut self, x: f32, f: f32) -> f32 {
        const DAMPING: f32 = 0.706_431_4;
        for _ in 0..2 {
            let before = x - DAMPING * self.band;
            self.low += f * self.band;
            let high = before - self.low;
            self.band = self.band + f * high - 0.15 * self.band * self.band * self.band;
        }
        self.low
    }
}

pub struct QuadChorus {
    lines: [Line; 4],
    times: [f64; 4],
    filters: [Lowpass; 2],
    phase: f64,
    rate: f64,
    /// Whether the taps have had a sample: the first puts them where they are going.
    started: bool,
}

impl QuadChorus {
    pub fn new(sample_rate: f64) -> Self {
        let longest = (LONGEST_MS * sample_rate / 1000.0).ceil() as usize + 4;
        Self {
            lines: std::array::from_fn(|_| Line::new(longest)),
            times: [0.0; 4],
            filters: [Lowpass::default(); 2],
            phase: 0.0,
            rate: sample_rate,
            started: false,
        }
    }

    /// The bytes [`QuadChorus::new`] takes at `sample_rate`.
    pub fn bytes(sample_rate: f64) -> usize {
        4 * Line::storage_len((LONGEST_MS * sample_rate / 1000.0).ceil() as usize + 4) * size_of::<f32>()
    }

    /// Silence, as when it was made; the phase carries on where it was.
    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.times = [0.0; 4];
        self.filters = [Lowpass::default(); 2];
        self.started = false;
    }

    pub fn next(&mut self, x: [f32; 2], s: &QuadSettings) -> [f32; 2] {
        self.phase += s.rate.max(0.0) / self.rate;
        self.phase -= self.phase.floor();
        let ms = self.rate / 1000.0;
        let glide = (50.0 / self.rate).min(1.0);
        let longest = f64::from(self.lines[0].longest());
        for (i, time) in self.times.iter_mut().enumerate() {
            let mut t = self.phase + i as f64 / 4.0;
            t -= t.floor();
            if t > 0.5 {
                t = 1.0 - t;
            }
            let base = if i < 2 { s.first } else { s.second };
            let target = (base + s.depth * t) * ms;
            *time = if self.started { *time + glide * (target - *time) } else { target };
            *time = time.clamp(1.0, longest);
        }
        self.started = true;
        let f = 2.0
            * (std::f64::consts::PI * f64::from(s.cutoff.clamp(10.0, 0.45 * self.rate as f32)) / (2.0 * self.rate))
                .sin() as f32;
        let feedback = s.feedback.clamp(-0.99, 0.99);
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let into = soft_clip(x[c] / 64.0);
            let mut sum = 0.0f32;
            for line in [c, c + 2] {
                let read = self.lines[line].read(self.times[line] as f32);
                self.lines[line].push((into + feedback * read).clamp(-1.0, 1.0));
                sum += read;
            }
            let wet = 32.0 * self.filters[c].next(sum, f);
            out[c] = s.dry * x[c] + s.wet * wet;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> QuadSettings {
        QuadSettings {
            rate: 0.0,
            first: 5.0,
            second: 5.0,
            depth: 0.0,
            feedback: 0.0,
            cutoff: 15_000.0,
            dry: 0.0,
            wet: 1.0,
        }
    }

    #[test]
    fn a_quiet_sound_comes_back_at_its_own_level_a_delay_later() {
        // Both taps at 5 ms, no depth, the filter wide open: a click comes back once, at its
        // level (each tap half, as 32 / 64), 5 ms later.
        let rate = 48_000.0;
        let mut c = QuadChorus::new(rate);
        let s = settings();
        let mut out = Vec::new();
        for i in 0..2_000 {
            let x = if i == 0 { 0.5 } else { 0.0 };
            out.push(c.next([x, x], &s)[0]);
        }
        let (at, peak) =
            out.iter().enumerate().fold((0, 0.0f32), |m, (i, &v)| if v.abs() > m.1.abs() { (i, v) } else { m });
        assert!((at as i64 - 240).abs() <= 3, "the click comes back at {at}");
        let energy: f32 = out.iter().map(|v| v * v).sum();
        assert!(peak > 0.3 && (energy.sqrt() - 0.5).abs() < 0.1, "peak {peak}, energy {energy}");
    }

    #[test]
    fn it_stays_finite_with_everything_at_its_most() {
        let mut c = QuadChorus::new(44_100.0);
        let s = QuadSettings {
            rate: 20.0,
            first: 20.1,
            second: 0.1,
            depth: 125.0,
            feedback: 0.95,
            cutoff: 15_000.0,
            dry: 1.0,
            wet: 1.0,
        };
        for i in 0..100_000 {
            let x = if i % 89 < 44 { 2.0 } else { -2.0 };
            let y = c.next([x, -x], &s);
            assert!(y[0].is_finite() && y[1].is_finite());
        }
    }
}
