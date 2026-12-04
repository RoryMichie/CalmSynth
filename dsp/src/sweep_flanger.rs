//! Serum's flanger, as its code builds it (serum-notes/serum-chorus.md, section 3): each channel
//! through the soft clip and a low pass at 8 kHz into a delay line, read where a phase folded into
//! a triangle puts it, the right's phase the left's plus the stereo offset, with feedback.
//!
//! ```text
//! p += rate / sample rate, wrapped;  the left at p, the right at p + stereo, each folded to a
//! triangle t from 0 to a half (1 - t past a half) and glided by 50 / sample rate of the way
//! a channel's delay glides likewise to (0.1 + depth t) ms
//! into = lowpass(clip(x)), Chamberlin's filter at two steps a sample, 8 kHz, damping 0.8753
//! read the line at its delay, then write clamp(into + 0.99 feedback read, -1, 1)
//! out = dry x + wet read
//! ```

use crate::chamberlin::soft_clip;
use crate::line::Line;

/// The longest delay, in milliseconds: the base and Serum's depth of 7 ms at a triangle's top.
pub const LONGEST_MS: f64 = 0.1 + 3.5 + 1.0;

#[derive(Clone, Copy, Debug)]
pub struct FlangerSettings {
    /// Hertz.
    pub rate: f64,
    /// Milliseconds, the delay's swing at a triangle's top of a half being half of it.
    pub depth: f64,
    pub feedback: f32,
    /// Cycles, the right's phase ahead of the left's.
    pub stereo: f64,
    pub dry: f32,
    pub wet: f32,
}

#[derive(Clone, Copy, Default)]
struct Lowpass {
    low: f32,
    band: f32,
}

impl Lowpass {
    fn next(&mut self, x: f32, f: f32) -> f32 {
        const DAMPING: f32 = 0.875_3;
        for _ in 0..2 {
            let before = x - DAMPING * self.band;
            self.low += f * self.band;
            let high = before - self.low;
            self.band = self.band + f * high - 0.15 * self.band * self.band * self.band;
        }
        self.low
    }
}

pub struct SweepFlanger {
    lines: [Line; 2],
    filters: [Lowpass; 2],
    triangles: [f64; 2],
    times: [f64; 2],
    phase: f64,
    rate: f64,
    f: f32,
    started: bool,
}

impl SweepFlanger {
    pub fn new(sample_rate: f64) -> Self {
        let longest = (LONGEST_MS * sample_rate / 1000.0).ceil() as usize + 4;
        Self {
            lines: [Line::new(longest), Line::new(longest)],
            filters: [Lowpass::default(); 2],
            triangles: [0.0; 2],
            times: [0.0; 2],
            phase: 0.0,
            rate: sample_rate,
            f: 2.0 * (std::f64::consts::PI * 8000.0f64.min(0.45 * sample_rate) / (2.0 * sample_rate)).sin() as f32,
            started: false,
        }
    }

    pub fn bytes(sample_rate: f64) -> usize {
        2 * Line::storage_len((LONGEST_MS * sample_rate / 1000.0).ceil() as usize + 4) * size_of::<f32>()
    }

    /// Silence, as when it was made; the phase carries on where it was.
    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.filters = [Lowpass::default(); 2];
        self.triangles = [0.0; 2];
        self.times = [0.0; 2];
        self.started = false;
    }

    pub fn next(&mut self, x: [f32; 2], s: &FlangerSettings) -> [f32; 2] {
        self.phase += s.rate.max(0.0) / self.rate;
        self.phase -= self.phase.floor();
        let glide = (50.0 / self.rate).min(1.0);
        let longest = f64::from(self.lines[0].longest());
        let ms = self.rate / 1000.0;
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let mut t = self.phase + if c == 1 { s.stereo } else { 0.0 };
            t -= t.floor();
            if t > 0.5 {
                t = 1.0 - t;
            }
            let target = (0.1 + s.depth.max(0.0) * t) * ms;
            if self.started {
                self.triangles[c] += glide * (t - self.triangles[c]);
                let target = (0.1 + s.depth.max(0.0) * self.triangles[c]) * ms;
                self.times[c] += glide * (target - self.times[c]);
            } else {
                self.triangles[c] = t;
                self.times[c] = target;
            }
            self.times[c] = self.times[c].clamp(1.0, longest);
            let into = self.filters[c].next(soft_clip(x[c]), self.f);
            let read = self.lines[c].read(self.times[c] as f32);
            self.lines[c].push((into + 0.99 * s.feedback.clamp(-1.0, 1.0) * read).clamp(-1.0, 1.0));
            out[c] = s.dry * x[c] + s.wet * read;
        }
        self.started = true;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_comes_back_after_the_base_and_the_swing() {
        // No rate, the phase at its start: the delay is the base, 0.1 ms, five samples at 48 kHz.
        let mut f = SweepFlanger::new(48_000.0);
        let s = FlangerSettings { rate: 0.0, depth: 7.0, feedback: 0.0, stereo: 0.0, dry: 0.0, wet: 1.0 };
        let out: Vec<f32> = (0..200).map(|i| f.next([if i == 0 { 0.3 } else { 0.0 }; 2], &s)[0]).collect();
        let at = out.iter().enumerate().fold((0, 0.0f32), |m, (i, &v)| if v.abs() > m.1.abs() { (i, v) } else { m }).0;
        assert!((4..=8).contains(&at), "the click comes back at {at}");
    }

    #[test]
    fn it_stays_finite_with_everything_at_its_most() {
        let mut f = SweepFlanger::new(44_100.0);
        let s = FlangerSettings { rate: 20.0, depth: 7.0, feedback: 1.0, stereo: 0.5, dry: 1.0, wet: 1.0 };
        for i in 0..100_000 {
            let x = if i % 89 < 44 { 2.0 } else { -2.0 };
            let y = f.next([x, -x], &s);
            assert!(y[0].is_finite() && y[1].is_finite());
        }
    }
}
