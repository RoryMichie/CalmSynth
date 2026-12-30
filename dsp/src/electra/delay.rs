//! Electra X's delays: Delay, Ping Pong, Delay Band (Electra's "Delay Ba"), and Delay Diffuse
//! ("Delay Di"). Measured from a click and from a burst of noise through each, at each control:
//!
//! - The time is a beat length from a table of 12, by the first control: an eighth of a beat up to
//!   two beats, with the dotted and triplet ones between (TIMES).
//! - The mix crossfades: the dry sound times 1 - mix, the echoes times the mix.
//! - Delay: each echo k is ECHO_GAIN times the feedback to the k, filtered k times by a one-pole
//!   low pass at 15 kHz over 2^(8 damping). Diffuse is the same, its low pass 15 kHz over
//!   2^(5.6 damping).
//! - Band: the same, filtered k times by a band pass instead, at 100 Hz times 2^(5 damping).
//! - Ping Pong: the echoes alternate, left first, each the square root of the feedback quieter
//!   than the last; its damping is a low pass on the sound going in, at 26 kHz over 2^(6 damping).
//!
//! Tested below and in testing/tests/electra.rs.

/// Each time in beats, by Electra's time control: index min(11, ceil(12 v) - 1).
pub const TIMES: [f32; 12] = [0.125, 0.1875, 0.25, 1.0 / 3.0, 0.375, 0.5, 2.0 / 3.0, 0.75, 1.0, 4.0 / 3.0, 1.5, 2.0];

/// The beats of Electra's time control.
pub fn beats(control: f32) -> f32 {
    let index = ((12.0 * control.clamp(0.0, 1.0)).ceil() as i32 - 1).clamp(0, 11);
    TIMES[index as usize]
}

/// How loud the first echo is, as a share of the feedback, for the delay, band, and diffuse
/// kinds; and for ping pong, of the feedback's square root (measured).
pub const ECHO_GAIN: f32 = 0.84;
pub const PING_GAIN: f32 = 0.93;

/// Which delay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Delay,
    PingPong,
    Band,
    Diffuse,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Delay, Kind::PingPong, Kind::Band, Kind::Diffuse];

    /// Electra's effect index of each, where it is made.
    pub fn of(index: usize) -> Option<Kind> {
        match index {
            6 => Some(Kind::Delay),
            7 => Some(Kind::Band),
            8 => Some(Kind::PingPong),
            45 => Some(Kind::Diffuse),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Delay => "delay",
            Kind::PingPong => "ping pong",
            Kind::Band => "band",
            Kind::Diffuse => "diffuse",
        }
    }

    /// The filter's corner or centre in hertz for a damping of 0 to 1.
    pub fn corner(self, damping: f32) -> f32 {
        let d = damping.clamp(0.0, 1.0);
        match self {
            Kind::Delay => 15_000.0 * libm::exp2f(-8.0 * d),
            Kind::Diffuse => 15_000.0 * libm::exp2f(-5.6 * d),
            Kind::Band => 100.0 * libm::exp2f(5.0 * d),
            Kind::PingPong => 26_000.0 * libm::exp2f(-6.0 * d),
        }
    }
}

/// A line of samples, read whole samples back.
#[derive(Clone, Debug)]
struct Line {
    samples: Vec<f32>,
    at: usize,
}

impl Line {
    fn new(length: usize) -> Self {
        Self { samples: vec![0.0; length.max(2)], at: 0 }
    }

    fn read(&self, back: usize) -> f32 {
        let n = self.samples.len();
        self.samples[(self.at + n - back.clamp(1, n - 1)) % n]
    }

    fn push(&mut self, x: f32) {
        self.samples[self.at] = x;
        self.at = (self.at + 1) % self.samples.len();
    }

    fn clear(&mut self) {
        self.samples.iter_mut().for_each(|s| *s = 0.0);
    }
}

/// A one-pole low pass, or a two-pole band pass, at a frequency.
#[derive(Clone, Copy, Debug, Default)]
struct Filter {
    a: f32,
    b: f32,
}

impl Filter {
    fn low(&mut self, x: f32, k: f32) -> f32 {
        self.a += k * (x - self.a);
        self.a
    }

    /// A state-variable band pass of Q 1.2 (fitted), its peak at unity.
    fn band(&mut self, x: f32, f: f32) -> f32 {
        let q = 1.0 / 1.2;
        let high = x - self.a - q * self.b;
        self.b += f * high;
        self.a += f * self.b;
        self.b * q
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

/// An Electra delay, stereo.
#[derive(Clone, Debug)]
pub struct ElectraDelay {
    rate: f32,
    lines: [Line; 2],
    filters: [Filter; 2],
    input: Filter,
}

impl ElectraDelay {
    /// A delay that can reach `longest` seconds at `rate`.
    pub fn new(rate: f32, longest: f32) -> Self {
        let n = (rate * longest) as usize + 4;
        Self { rate, lines: [Line::new(n), Line::new(n)], filters: [Filter::default(); 2], input: Filter::default() }
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.filters.iter_mut().for_each(Filter::clear);
        self.input.clear();
    }

    /// The next stereo sample of `x`, by kind, time in seconds, feedback and damping 0 to 1, and mix.
    pub fn next(&mut self, kind: Kind, x: [f32; 2], seconds: f32, feedback: f32, damping: f32, mix: f32) -> [f32; 2] {
        let back = (seconds.max(0.0) * self.rate).round() as usize;
        let fb = feedback.clamp(0.0, 1.0);
        let m = mix.clamp(0.0, 1.0);
        let corner = kind.corner(damping).min(0.45 * self.rate);
        let wet = match kind {
            Kind::PingPong => {
                // Left hears the sound and the right's echo; the right hears the left's.
                let k = 1.0 - libm::expf(-core::f32::consts::TAU * corner / self.rate);
                let going = self.input.low(0.5 * (x[0] + x[1]), k);
                let g = libm::sqrtf(fb);
                let left = g * (self.lines[0].read(back));
                let right = g * (self.lines[1].read(back));
                self.lines[0].push(going + right);
                self.lines[1].push(left);
                [PING_GAIN * left, PING_GAIN * right]
            }
            _ => {
                let mut out = [0.0; 2];
                for c in 0..2 {
                    let heard = self.lines[c].read(back);
                    let filtered = match kind {
                        Kind::Band => {
                            let f = 2.0 * libm::sinf(core::f32::consts::PI * corner / self.rate);
                            self.filters[c].band(heard, f)
                        }
                        _ => {
                            let k = 1.0 - libm::expf(-core::f32::consts::TAU * corner / self.rate);
                            self.filters[c].low(heard, k)
                        }
                    };
                    let w = fb * filtered;
                    self.lines[c].push(x[c] + w);
                    out[c] = ECHO_GAIN * w;
                }
                out
            }
        };
        [(1.0 - m) * x[0] + m * wet[0], (1.0 - m) * x[1] + m * wet[1]]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_are_electras_table() {
        assert_eq!(beats(0.0), 0.125);
        assert_eq!(beats(0.0938), 0.1875);
        assert_eq!(beats(0.25), 0.25);
        assert_eq!(beats(0.5), 0.5);
        assert_eq!(beats(0.75), 1.0);
        assert_eq!(beats(1.0), 2.0);
    }

    fn echoes(kind: Kind) -> Vec<[f32; 2]> {
        let mut d = ElectraDelay::new(1000.0, 1.0);
        (0..1000).map(|n| d.next(kind, if n == 0 { [1.0, 1.0] } else { [0.0, 0.0] }, 0.1, 0.5, 0.0, 1.0)).collect()
    }

    #[test]
    fn each_echo_is_the_feedback_quieter() {
        let y = echoes(Kind::Delay);
        let peak = |from: usize| y[from..from + 20].iter().map(|s| s[0]).fold(0.0f32, f32::max);
        let (a, b) = (peak(100), peak(200));
        assert!((a - ECHO_GAIN * 0.5).abs() < 0.05, "{a}");
        assert!((b / a - 0.5).abs() < 0.05, "{}", b / a);
    }

    #[test]
    fn ping_pong_starts_left_and_crosses() {
        let y = echoes(Kind::PingPong);
        let peak = |from: usize, c: usize| y[from..from + 20].iter().map(|s| s[c]).fold(0.0f32, f32::max);
        assert!(peak(100, 0) > 0.5 && peak(100, 1) < 1e-6);
        assert!(peak(200, 1) > 0.3 && peak(200, 0) < 1e-6);
    }
}
