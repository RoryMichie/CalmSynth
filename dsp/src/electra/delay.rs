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
//! - Wide (Electra's "Delay Wi"): its first echo the sound itself on each side, the left 15.3 ms
//!   behind, and each after it the feedback times the last, turned over; each pass through a
//!   one-pole low pass at 45 kHz over 100^damping and a low cut, a one-pole high pass whose floor
//!   is 24 dB down ([`low_cut_corner`]), by its fourth control (measured on a click, each echo
//!   against the sound in the same render, to within 0.002).
//! - Fat ("Delay Fa"): the same filters, by its second and third controls; the sound goes
//!   through 3 dB down whatever the mix, 0 too, and each echo is 0.708 times the mix times the last, turned
//!   over, the first as the sound: 3 dB down each at a mix of 1 and 9 dB at a half (measured on a
//!   click to within 0.1 dB). Its fourth control wobbles the time: the left's is longer by up
//!   to 6.08 ms times the control, as a cosine at 0.695 Hz goes, and the right's by the rest of
//!   it, the two summing to the 6.08 ms (fitted to its echoes to within 9 samples).
//! - Dual ("Delay Du"): two lines, the left of the first time and the right of a second, each
//!   fed back into the other, so the left hears the sound after t_L, t_L + t_R, 2 t_L + t_R, and
//!   so on; the first echo 0.915 less 0.172 times the feedback, its fourth control, each after it
//!   0.82 times the feedback times the last, turned over; the low pass its third, at 6.4 kHz
//!   over 21^control (fitted on noise).
//! - Echo (Electra's effect 48): two lines, the left its first control squared in seconds and
//!   the right its second squared; its fourth control turns the feedback from each line into the
//!   other's (at 0) through none (a half) to each into itself (at 1), ECHO_FEEDBACK times the
//!   square of its distance from a half into itself, turned over, and times its sixth power into
//!   the other; each pass through a one-pole low pass at 9 kHz over 2^(4.5 times its third
//!   control), and the echoes through a one-pole high pass at 90 Hz once, as they leave (their
//!   decay on a held saw is that of the low notes, which the high pass each time would take
//!   faster);
//!   the mix crossfades (measured from a blip and a burst of noise, self-referenced, work/electra
//!   echo1.py and echo2.py).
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

/// Dual's first echo at no feedback, what the feedback takes from it, and its echoes' share of the
/// feedback (measured).
pub const DUAL_GAIN: f32 = 0.915;
pub const DUAL_GAIN_FALL: f32 = 0.172;
pub const DUAL_FEEDBACK: f32 = 0.82;
/// Echo's first echo, and its feedback at a fourth control of 0 or 1; its high pass's corner.
pub const ECHO_LEVEL: f32 = 0.98;
pub const ECHO_FEEDBACK: f32 = 0.97;
pub const ECHO_LOW_CUT: f32 = 90.0;
/// Fat's echo at a mix of 1, of the last: 3 dB down.
pub const FAT_FEEDBACK: f32 = 0.708;
/// Fat's level, the sound and its echoes, at any mix, 0 too: 3 dB down (measured).
pub const FAT_LEVEL: f32 = 0.708;
/// Fat's wobble: the most its time grows at a fourth control of 1, in seconds; how fast it
/// wobbles; and where the wobble starts, in radians of its cosine.
pub const FAT_WOBBLE: f32 = 0.006083;
pub const FAT_WOBBLE_HZ: f32 = 0.695;
pub const FAT_WOBBLE_START: f32 = 5.48;
/// Wide's left side behind its right, in seconds.
pub const WIDE_OFFSET: f32 = 0.0153;
/// The low cut's floor, 24 dB down.
const LOW_CUT_FLOOR: f32 = 0.063;

/// The low cut's corner in hertz by its control: 2 kHz at 1, 380 Hz at a half (fitted from 250
/// Hz to 1 kHz at controls 0.5 to 1).
pub fn low_cut_corner(control: f32) -> f32 {
    2000.0 * libm::powf(27.9, control.clamp(0.0, 1.0) - 1.0)
}

/// Wide's and Fat's low pass corner in hertz by its control.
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
    Echo,
}

impl Kind {
    pub const ALL: [Kind; 8] = [Kind::Delay, Kind::PingPong, Kind::Band, Kind::Diffuse, Kind::Wide, Kind::Fat, Kind::Dual, Kind::Echo];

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
            48 => Some(Kind::Echo),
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
            Kind::Echo => "echo",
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
            Kind::Wide | Kind::Fat => high_cut_corner(d),
            // Measured on noise: darker than Wide's, 6.4 kHz at 0 to 300 Hz at 1.
            Kind::Dual => 6400.0 * libm::powf(21.0, -d),
            Kind::Echo => 9000.0 * libm::exp2f(-4.5 * d),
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

    /// `back` samples back, between samples.
    fn read_between(&self, back: f32) -> f32 {
        let n = self.samples.len();
        let back = back.clamp(1.0, (n - 2) as f32);
        let whole = back as usize;
        let part = back - whole as f32;
        let a = self.samples[(self.at + n - whole) % n];
        let b = self.samples[(self.at + n - whole - 1) % n];
        a + part * (b - a)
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
    /// Fat's wobble, in radians of its cosine.
    wobble: f32,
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
            wobble: FAT_WOBBLE_START,
        }
    }

    pub fn clear(&mut self) {
        self.lines.iter_mut().for_each(Line::clear);
        self.filters.iter_mut().for_each(Filter::clear);
        self.input.clear();
        self.cuts.iter_mut().for_each(Filter::clear);
        self.offset.clear();
        self.wobble = FAT_WOBBLE_START;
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
    /// Dual), the feedback, the low pass's control, the low cut's control, the mix, and Fat's
    /// wobble.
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
        wobble: f32,
    ) -> [f32; 2] {
        let back = (seconds.max(0.0) * self.rate).round() as usize;
        let m = mix.clamp(0.0, 1.0);
        let corner = kind.corner(damping).min(0.45 * self.rate);
        let k = 1.0 - libm::expf(-core::f32::consts::TAU * corner / self.rate);
        if kind == Kind::Fat {
            // The sound whole, and each echo the mix's share of FAT_FEEDBACK of the last.
            let g = FAT_FEEDBACK * m;
            let depth = FAT_WOBBLE * self.rate * wobble.clamp(0.0, 1.0);
            let turn = 0.5 * (1.0 + libm::cosf(self.wobble));
            self.wobble = (self.wobble + core::f32::consts::TAU * FAT_WOBBLE_HZ / self.rate) % core::f32::consts::TAU;
            let backs = [back as f32 + depth * turn, back as f32 + depth * (1.0 - turn)];
            let mut out = [0.0; 2];
            for c in 0..2 {
                let heard = self.lines[c].read_between(backs[c]);
                let echo = g * self.passes(c, heard, k, low_cut);
                // Measured: the echoes take turns, the first as the sound, the second turned
                // over, and so on: the line hears each turned over.
                self.lines[c].push(x[c] - echo);
                out[c] = FAT_LEVEL * (x[c] + echo);
            }
            return out;
        }
        let wet = match kind {
            Kind::Echo => {
                let back_right = (right_seconds.max(0.0) * self.rate).round() as usize;
                let turn = 2.0 * feedback.clamp(0.0, 1.0) - 1.0;
                let square = turn * turn;
                let (own, other) = if turn >= 0.0 { (ECHO_FEEDBACK * square, 0.0) } else { (0.0, ECHO_FEEDBACK * square * square * square) };
                let kc = 1.0 - libm::expf(-core::f32::consts::TAU * ECHO_LOW_CUT / self.rate);
                let heard = [self.lines[0].read(back), self.lines[1].read(back_right)];
                let low = [self.filters[0].low(heard[0], k), self.filters[1].low(heard[1], k)];
                self.lines[0].push(x[0] - own * low[0] + other * low[1]);
                self.lines[1].push(x[1] - own * low[1] + other * low[0]);
                let mut w = [0.0; 2];
                for c in 0..2 {
                    w[c] = ECHO_LEVEL * (low[c] - self.cuts[c].low(low[c], kc));
                }
                w
            }
            Kind::Dual => {
                let back_right = (right_seconds.max(0.0) * self.rate).round() as usize;
                let fb = DUAL_FEEDBACK * feedback.clamp(0.0, 1.0);
                let gain = DUAL_GAIN - DUAL_GAIN_FALL * feedback.clamp(0.0, 1.0);
                let heard = [self.lines[0].read(back), self.lines[1].read(back_right)];
                let w = [self.passes(0, heard[0], k, 0.0), self.passes(1, heard[1], k, 0.0)];
                self.lines[0].push(x[0] - fb * w[1]);
                self.lines[1].push(x[1] - fb * w[0]);
                [gain * w[0], gain * w[1]]
            }
            _ => {
                let fb = feedback.clamp(0.0, 1.0);
                let mut out = [0.0; 2];
                for c in 0..2 {
                    let heard = self.lines[c].read(back);
                    let w = self.passes(c, heard, k, low_cut);
                    self.lines[c].push(x[c] - fb * w);
                    out[c] = w;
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
        if matches!(kind, Kind::Wide | Kind::Fat | Kind::Dual | Kind::Echo) {
            return self.next_more(kind, x, seconds, seconds, feedback, damping, 0.0, mix, 0.0);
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
            let y = d.next_more(kind, [x; 2], 0.3, 0.3, 0.0, damping, low_cut, 1.0, 0.0);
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
    fn the_fat_delay_keeps_the_sound_whole_and_its_echoes_fall_by_the_mix() {
        // A burst of a 300 Hz sine 0.05 s long, its echoes 0.1 s apart: at a mix of a half the
        // burst 3 dB down, then echoes 9 dB down each.
        let rate = 48_000.0;
        let mut d = ElectraDelay::new(rate, 1.0);
        let w = core::f32::consts::TAU * 300.0 / rate;
        let mut energy = [0.0f64; 4];
        for i in 0..19_200 {
            let x = if i < 2_400 { libm::sinf(w * i as f32) } else { 0.0 };
            let y = d.next_more(Kind::Fat, [x; 2], 0.1, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0)[0];
            energy[i / 4_800] += f64::from(y * y);
        }
        let sent: f64 = (0..2_400).map(|i| f64::from(libm::sinf(w * i as f32)).powi(2)).sum();
        assert!((10.0 * (energy[0] / sent).log10() - 20.0 * 0.708f64.log10()).abs() < 0.1);
        for k in 1..4 {
            let got = 10.0 * (energy[k] / energy[0]).log10();
            let want = 20.0 * k as f64 * (0.708f64 * 0.5).log10();
            assert!((got - want).abs() < 0.3, "echo {k}: {got} dB, want {want}");
        }
        // The second echo is turned over: a click comes back +, then -.
        let mut d = ElectraDelay::new(rate, 1.0);
        let heard: Vec<f32> = (0..9_700).map(|i| d.next_more(Kind::Fat, [if i == 0 { 1.0 } else { 0.0 }; 2], 0.1, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0)[0]).collect();
        let near = |at: usize| heard[at - 2..at + 8].iter().sum::<f32>();
        assert!(near(4_800) > 0.5 && near(9_600) < -0.3, "{} {}", near(4_800), near(9_600));
    }

    #[test]
    fn the_fat_delay_s_wobble_lengthens_the_left_and_the_right_by_turns() {
        // A click at a wobble of 1: the first echoes' places, left and right, sum to the time
        // and 6.08 ms, the left the later where the wobble starts.
        let rate = 48_000.0;
        let mut d = ElectraDelay::new(rate, 1.0);
        let back = 12_000;
        let heard: Vec<[f32; 2]> =
            (0..back + 400).map(|i| d.next_more(Kind::Fat, [if i == 0 { 1.0 } else { 0.0 }; 2], 0.25, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0)).collect();
        let place = |c: usize| (back - 10..back + 400).max_by(|&a, &b| heard[a][c].abs().total_cmp(&heard[b][c].abs())).unwrap() - back;
        let (left, right) = (place(0), place(1));
        let most = (FAT_WOBBLE * rate) as usize;
        assert!((left + right).abs_diff(most) <= 3, "{left} + {right}, want {most}");
        assert!(left > right, "{left} {right}");
    }

    #[test]
    fn wide_fat_and_dual_are_as_measured() {
        // The first echo: Wide the sound itself, Fat 0.708 at a mix of 1 and 3 dB down with the
        // sound, Dual 0.915 at no feedback.
        assert!(first_echo(Kind::Wide, 300.0, 0.0, 0.0)[1].abs() < 0.3);
        assert!((first_echo(Kind::Fat, 300.0, 0.0, 0.0)[1] - 20.0 * (0.708f32 * 0.708).log10()).abs() < 0.3);
        assert!((first_echo(Kind::Dual, 300.0, 0.0, 0.0)[1] - 20.0 * 0.915f32.log10()).abs() < 0.3);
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
