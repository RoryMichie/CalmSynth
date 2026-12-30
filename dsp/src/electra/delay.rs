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
//! - Wide (Electra's "Delay Wi"): echo k is A fb^(k - 1), A 0.36 on the left and 0.45 on the
//!   right, the left 15.3 ms behind; each pass through a one-pole low pass at 45 kHz over
//!   100^damping and a low cut, a one-pole high pass whose floor is 24 dB down
//!   ([`low_cut_corner`]), by its fourth control. (Its first echo is 5.6 dB louder at a low cut of
//!   exactly 0.05 or 0.25, which is left out.)
//! - Fat ("Delay Fa"): the same filters, by its second and third controls, a steady 3 dB down
//!   each echo whatever its controls, A 0.40. Its fourth control wobbles the time a little; that
//!   is left out.
//! - Dual ("Delay Du"): two lines, the left of the first time and the right of a second, each
//!   fed back into the other, so the left hears the sound after t_L, t_L + t_R, 2 t_L + t_R, and
//!   so on; A 0.575, the feedback its fourth control, the low pass its third.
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

/// Wide's first echo on each side, Fat's, and Dual's (measured against Delay's law).
pub const WIDE_GAIN: [f32; 2] = [0.36, 0.45];
pub const FAT_GAIN: f32 = 0.40;
pub const DUAL_GAIN: f32 = 0.575;
/// Fat's steady feedback: 3 dB down each echo.
pub const FAT_FEEDBACK: f32 = 0.708;
/// Wide's left side behind its right, in seconds.
pub const WIDE_OFFSET: f32 = 0.0153;
/// The low cut's floor, 24 dB down.
const LOW_CUT_FLOOR: f32 = 0.063;

/// The low cut's corner in hertz by its control: 2 kHz at 1, 380 Hz at a half (fitted from 250
/// Hz to 1 kHz at controls 0.5 to 1).
pub fn low_cut_corner(control: f32) -> f32 {
    2000.0 * libm::powf(27.9, control.clamp(0.0, 1.0) - 1.0)
}

/// Wide's, Fat's, and Dual's low pass corner in hertz by its control.
pub fn high_cut_corner(control: f32) -> f32 {
    45_000.0 * libm::powf(100.0, -control.clamp(0.0, 1.0))
}

/// Which delay. New kinds go at the end: a patch saves the type by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Delay,
    PingPong,
    Band,
    Diffuse,
    Wide,
    Fat,
    Dual,
}

impl Kind {
    pub const ALL: [Kind; 7] = [Kind::Delay, Kind::PingPong, Kind::Band, Kind::Diffuse, Kind::Wide, Kind::Fat, Kind::Dual];

    /// Electra's effect index of each, where it is made.
    pub fn of(index: usize) -> Option<Kind> {
        match index {
            6 => Some(Kind::Delay),
            7 => Some(Kind::Band),
            8 => Some(Kind::PingPong),
            45 => Some(Kind::Diffuse),
            43 => Some(Kind::Wide),
            44 => Some(Kind::Fat),
            46 => Some(Kind::Dual),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Kind::Delay => "delay",
            Kind::PingPong => "ping pong",
            Kind::Band => "band",
            Kind::Diffuse => "diffuse",
            Kind::Wide => "wide",
            Kind::Fat => "fat",
            Kind::Dual => "dual",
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
            Kind::Wide | Kind::Fat | Kind::Dual => high_cut_corner(d),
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
    /// The low cuts' low passes, and Wide's left side's offset.
    cuts: [Filter; 2],
    offset: Line,
}

impl ElectraDelay {
    /// A delay that can reach `longest` seconds at `rate`.
    pub fn new(rate: f32, longest: f32) -> Self {
        let n = (rate * longest) as usize + 4;
        Self {
            rate,
            lines: [Line::new(n), Line::new(n)],
            filters: [Filter::default(); 2],
            input: Filter::default(),
            cuts: [Filter::default(); 2],
            offset: Line::new((rate * WIDE_OFFSET) as usize + 4),
        }
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.filters.iter_mut().for_each(Filter::clear);
        self.input.clear();
        self.cuts.iter_mut().for_each(Filter::clear);
        self.offset.clear();
    }

    /// One pass through Wide's, Fat's, and Dual's filters on side `c`: the low pass, then the
    /// low cut, where it is above nothing.
    fn passes(&mut self, c: usize, x: f32, k: f32, cut: f32) -> f32 {
        let low = self.filters[c].low(x, k);
        if cut <= 0.0 {
            return low;
        }
        let corner = low_cut_corner(cut).min(0.45 * self.rate);
        let kc = 1.0 - libm::expf(-core::f32::consts::TAU * corner / self.rate);
        let under = self.cuts[c].low(low, kc);
        low - (1.0 - LOW_CUT_FLOOR) * under
    }

    /// The next stereo sample of Wide, Fat, or Dual: by the times in seconds (the right's for
    /// Dual), the feedback, the low pass's control, the low cut's control, and the mix.
    #[allow(clippy::too_many_arguments)]
    pub fn next_more(
        &mut self,
        kind: Kind,
        x: [f32; 2],
        seconds: f32,
        right_seconds: f32,
        feedback: f32,
        damping: f32,
        low_cut: f32,
        mix: f32,
    ) -> [f32; 2] {
        let back = (seconds.max(0.0) * self.rate).round() as usize;
        let m = mix.clamp(0.0, 1.0);
        let corner = kind.corner(damping).min(0.45 * self.rate);
        let k = 1.0 - libm::expf(-core::f32::consts::TAU * corner / self.rate);
        let wet = match kind {
            Kind::Dual => {
                let back_right = (right_seconds.max(0.0) * self.rate).round() as usize;
                let fb = feedback.clamp(0.0, 1.0);
                let heard = [self.lines[0].read(back), self.lines[1].read(back_right)];
                let w = [self.passes(0, heard[0], k, 0.0), self.passes(1, heard[1], k, 0.0)];
                self.lines[0].push(x[0] + fb * w[1]);
                self.lines[1].push(x[1] + fb * w[0]);
                [DUAL_GAIN * w[0], DUAL_GAIN * w[1]]
            }
            _ => {
                let (fb, gains) = match kind {
                    Kind::Fat => (FAT_FEEDBACK, [FAT_GAIN; 2]),
                    _ => (feedback.clamp(0.0, 1.0), WIDE_GAIN),
                };
                let mut out = [0.0; 2];
                for c in 0..2 {
                    let heard = self.lines[c].read(back);
                    let w = self.passes(c, heard, k, low_cut);
                    self.lines[c].push(x[c] + fb * w);
                    out[c] = gains[c] * w;
                }
                if kind == Kind::Wide {
                    let behind = (WIDE_OFFSET * self.rate).round() as usize;
                    let late = self.offset.read(behind);
                    self.offset.push(out[0]);
                    out[0] = late;
                }
                out
            }
        };
        [(1.0 - m) * x[0] + m * wet[0], (1.0 - m) * x[1] + m * wet[1]]
    }

    /// The next stereo sample of `x`, by kind, time in seconds, feedback and damping 0 to 1, and mix.
    pub fn next(&mut self, kind: Kind, x: [f32; 2], seconds: f32, feedback: f32, damping: f32, mix: f32) -> [f32; 2] {
        if matches!(kind, Kind::Wide | Kind::Fat | Kind::Dual) {
            return self.next_more(kind, x, seconds, seconds, feedback, damping, 0.0, mix);
        }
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

    /// The level in dB of the first echo of a sine through a kind, against the sine.
    fn first_echo(kind: Kind, hertz: f32, damping: f32, low_cut: f32) -> [f32; 2] {
        let rate = 48_000.0;
        let mut d = ElectraDelay::new(rate, 1.0);
        let w = core::f32::consts::TAU * hertz / rate;
        let (mut a, mut b) = (0.0f64, [0.0f64; 2]);
        // A burst of 0.2 s, its echo 0.3 s on: no second echo reaches the window.
        for i in 0..36_000 {
            let x = if i < 9_600 { libm::sinf(w * i as f32) } else { 0.0 };
            let y = d.next_more(kind, [x; 2], 0.3, 0.3, 0.0, damping, low_cut, 1.0);
            if (2_400..7_200).contains(&i) {
                a += f64::from(x * x);
            }
            if (16_800..21_600).contains(&i) {
                b[0] += f64::from(y[0] * y[0]);
                b[1] += f64::from(y[1] * y[1]);
            }
        }
        [(10.0 * (b[0] / a).log10()) as f32, (10.0 * (b[1] / a).log10()) as f32]
    }

    #[test]
    fn wide_fat_and_dual_are_as_measured() {
        // The first echo: Wide 0.45 on the right, Fat 0.40, Dual 0.575.
        assert!((first_echo(Kind::Wide, 300.0, 0.0, 0.0)[1] - 20.0 * 0.45f32.log10()).abs() < 0.3);
        assert!((first_echo(Kind::Fat, 300.0, 0.0, 0.0)[1] - 20.0 * 0.40f32.log10()).abs() < 0.3);
        assert!((first_echo(Kind::Dual, 300.0, 0.0, 0.0)[1] - 20.0 * 0.575f32.log10()).abs() < 0.3);
        // Electra's low cut, a pass: 12.2 dB down at 500 Hz and 7.7 at 1 kHz at 1, 1.9 at 500 Hz
        // at a half.
        let down = |hertz: f32, cut: f32| first_echo(Kind::Wide, hertz, 0.0, 0.0)[1] - first_echo(Kind::Wide, hertz, 0.0, cut)[1];
        assert!((down(500.0, 1.0) - 12.2).abs() < 1.5, "{}", down(500.0, 1.0));
        assert!((down(1000.0, 1.0) - 7.7).abs() < 1.5, "{}", down(1000.0, 1.0));
        assert!((down(500.0, 0.5) - 1.9).abs() < 1.0, "{}", down(500.0, 0.5));
        // The high cut at 1: 450 Hz, 9 dB down at 1 kHz.
        let dark = first_echo(Kind::Wide, 1000.0, 1.0, 0.0)[1];
        assert!((first_echo(Kind::Wide, 1000.0, 0.0, 0.0)[1] - dark - 8.8).abs() < 1.5);
    }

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
