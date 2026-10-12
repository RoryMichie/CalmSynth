//! Surge XT's spring reverb, Jatin Chowdhury's (ChowDSP), ported from Surge's
//! src/common/dsp/effects/chowdsp/spring_reverb (GPL-3.0-or-later; CREDITS.md), with its
//! controls in natural units.
//!
//! Each side is a loop: the sound less the loop's delay, times its feedback, through a soft clip
//! (Surge's fasttanh) and a 40 Hz high pass, is the spring's input. Two lanes then pass sixteen
//! nested Schroeder allpasses, each two allpasses deep with Thiran fractional delays of
//! 0.35 + 3 size milliseconds: the input with a coefficient g = 0.5 - 0.4 spin, which chirps as
//! a spring does, and the spring's last output with -g, which goes into the loop's delay. The
//! input lane, less a network of four early reflections and fed back into it, through a low
//! pass at the damping, is the spring's output, and the next sample's second lane.
//!
//! ```text
//! delay   = 20.8 ms + 0.099 size s (+ chaos^3 of a wander up to 7 percent of it)
//! g_loop  = 0.001 ^ (delay / T60)
//! ```
//!
//! The reflections are four lines of 70, 170, 230, and 290 ms times the size, each falling 60 dB
//! in the decay, mixed by a Householder matrix and through a high shelf at 800 Hz of -1 to -10
//! dB as the damping darkens. A knock is a half sine of half a millisecond to a millisecond,
//! longer for a larger spring, of amplitude 2, put in after the high pass.
//!
//! The wander moves to a fresh random target every 50 ms along a raised cosine, where Surge's
//! never reaches one (`Wander`). Surge works out its control values once a block of 32; so does
//! this, at its own count of samples, but for the knock's gate, which is read every sample. Its
//! random draws, for the chaos and the knock, are this module's own seeded stream,
//! so that a patch plays the same every time.

use crate::line::Line;
use crate::reverb1::CONTROL;
use crate::svf::Svf;

const STAGES: usize = 16;
/// The loop's least delay, Surge's 1000 samples, taken as at 48 kHz.
const LEAST_DELAY: f64 = 1000.0 / 48_000.0;
/// The reflections' lengths at a size of 1, in seconds.
const REFLECTIONS: [f64; 4] = [0.07, 0.17, 0.23, 0.29];
/// The knock's shortest and longest, in seconds, at a size of nothing.
const SHORT_KNOCK: f64 = 0.0005;
const LONG_KNOCK: f64 = 0.001;
/// The damping's range in hertz.
pub const DAMPING_LOW: f32 = 4000.0;
pub const DAMPING_HIGH: f32 = 18_000.0;

/// What a spring is set to, at a control step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// From 0 to 1: the delay, the allpasses, and the reflections grow with it.
    pub size: f32,
    /// Seconds to fall 60 dB.
    pub decay: f32,
    /// From 0 to 1, how much of the early reflections.
    pub reflections: f32,
    /// From 0 to 1: the allpasses' coefficient, 0.5 - 0.4 spin.
    pub spin: f32,
    /// The low pass's frequency in hertz, from 4 to 18 kHz.
    pub damping: f32,
    /// From 0 to 1, how far the delay wanders.
    pub chaos: f32,
    /// Open, a gate: a knock as it opens.
    pub knock: bool,
}

/// Surge's tanh: a Pade approximant, held to its input from -5 to 5, where it is within 1e-4 of
/// tanh and before it turns back.
#[inline(always)]
fn fast_tanh(x: f32) -> f32 {
    let x = x.clamp(-5.0, 5.0);
    let x2 = x * x;
    x * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2))) / (135_135.0 + x2 * (62_370.0 + x2 * (3_150.0 + 28.0 * x2)))
}

/// The four lanes the allpasses carry: the left's input and loop, the right's.
type Lanes = [f32; 4];

/// A line of four lanes, read before it is written, as chowdsp's delay lines are.
struct Lines {
    lines: [Line; 4],
}

impl Lines {
    fn new(longest: usize) -> Self {
        Self { lines: [0; 4].map(|_| Line::new(longest)) }
    }

    /// Lane `lane` as it was `ago` samples before the sample about to be written, from 1.
    #[inline(always)]
    fn ago(&self, lane: usize, ago: usize) -> f32 {
        self.lines[lane].at(ago.max(1) - 1)
    }
}

/// A delay read by chowdsp's Thiran allpass interpolation, a fraction of a sample by a first
/// order allpass, as its Schroeder allpasses read theirs.
#[derive(Clone, Copy, Debug, Default)]
struct Thiran {
    whole: usize,
    alpha: f32,
}

impl Thiran {
    fn new(delay: f64) -> Self {
        let mut whole = delay.floor() as usize;
        let mut fraction = delay - whole as f64;
        if fraction < 0.618 && whole >= 1 {
            fraction += 1.0;
            whole -= 1;
        }
        Self { whole, alpha: ((1.0 - fraction) / (1.0 + fraction)) as f32 }
    }
}

/// A Schroeder allpass of the four lanes with an allpass nested in its delay, chowdsp's of order
/// two, both reading their lines by `Thiran`.
struct Nested {
    outer: Lines,
    inner: Lines,
    /// Each line's interpolator's last output, a lane each.
    outer_state: Lanes,
    inner_state: Lanes,
}

impl Nested {
    fn new(longest: usize) -> Self {
        Self {
            outer: Lines::new(longest),
            inner: Lines::new(longest),
            outer_state: [0.0; 4],
            inner_state: [0.0; 4],
        }
    }

    #[inline(always)]
    fn run(&mut self, x: Lanes, delay: Thiran, g: Lanes) -> Lanes {
        let mut out = [0.0; 4];
        for lane in 0..4 {
            let read = |lines: &Lines, state: &mut f32| {
                let newer = lines.ago(lane, delay.whole);
                let older = lines.ago(lane, delay.whole + 1);
                let y = older + delay.alpha * (newer - *state);
                *state = y;
                y
            };
            // The nested allpass, on what the outer line gives.
            let popped = read(&self.outer, &mut self.outer_state[lane]);
            let inner_out = read(&self.inner, &mut self.inner_state[lane]);
            let inner_in = popped + g[lane] * inner_out;
            self.inner.lines[lane].push(inner_in);
            let delay_out = inner_out - g[lane] * inner_in;
            let w = x[lane] + g[lane] * delay_out;
            self.outer.lines[lane].push(w);
            out[lane] = delay_out - g[lane] * w;
        }
        out
    }
}

/// A delay read by chowdsp's third-order Lagrange interpolation, for `delay` samples of at
/// least 2, before the sample about to be written.
#[inline(always)]
fn lagrange(line: &Line, delay: f32) -> f32 {
    let delay = delay.max(2.0);
    let whole = delay.floor();
    let int = whole as usize - 1;
    let frac = delay - whole + 1.0;
    let at = |k: usize| line.at(int + k - 1);
    let (v1, v2, v3, v4) = (at(0), at(1), at(2), at(3));
    let (d1, d2, d3) = (frac - 1.0, frac - 2.0, frac - 3.0);
    let c1 = -d1 * d2 * d3 / 6.0;
    let c2 = d2 * d3 * 0.5;
    let c3 = -d1 * d3 * 0.5;
    let c4 = d1 * d2 / 6.0;
    v1 * c1 + frac * (v2 * c2 + v3 * c3 + v4 * c4)
}

/// The four lines of early reflections, a side's.
struct Reflections {
    lines: [Line; 4],
    delays: [f32; 4],
    gains: [f32; 4],
    /// The shelf's coefficients b0, b1, a1, and its state.
    shelf: [f32; 3],
    held: f32,
}

impl Reflections {
    #[inline(always)]
    fn pop(&mut self) -> f32 {
        let out: [f32; 4] = std::array::from_fn(|i| lagrange(&self.lines[i], self.delays[i]));
        let householder = out.iter().sum::<f32>() * (-2.0 / 4.0);
        let mixed: f32 = (0..4).map(|i| (out[i] + householder) * self.gains[i]).sum::<f32>() / 4.0;
        let [b0, b1, a1] = self.shelf;
        let y = b0 * mixed + self.held;
        self.held = b1 * mixed - a1 * y;
        y
    }

    #[inline(always)]
    fn push(&mut self, x: f32) {
        for line in &mut self.lines {
            line.push(x);
        }
    }
}

/// The chaos's wander: from one random target to the next over a fixed time, along a raised
/// cosine, so the delay's slope, and so the pitch it bends, is continuous where segments join.
/// Surge redraws its target every block and restarts its ramp each time, so its delay never
/// reaches one and moves by a fraction of a percent; this reaches each.
#[derive(Clone, Copy, Debug, Default)]
struct Wander {
    from: f32,
    to: f32,
    /// Samples into the segment.
    at: usize,
}

/// Surge's spring reverb, stereo.
pub struct Spring {
    delay: [Line; 2],
    loop_delay: f32,
    feedback: f32,
    high_pass: [Svf; 2],
    low_pass: [Svf; 2],
    high_g: f32,
    low_g: f32,
    stages: [Nested; STAGES],
    thiran: Thiran,
    g: Lanes,
    lanes: Lanes,
    reflections: [Reflections; 2],
    rate: f64,
    countdown: usize,
    chaos: Wander,
    /// The knock: samples left, its length, and whether the gate was open.
    knocking: Option<(usize, usize)>,
    knock_open: bool,
    random: u64,
}

impl Spring {
    fn longest_delay(rate: f64) -> usize {
        // The chaos wanders up to 7 percent past the longest delay.
        ((LEAST_DELAY + 0.099) * 1.08 * rate).ceil() as usize + 8
    }

    fn longest_allpass(rate: f64) -> usize {
        (0.00335 * rate).ceil() as usize + 4
    }

    fn longest_reflection(rate: f64) -> usize {
        (0.29 * rate).ceil() as usize + 8
    }

    /// Samples of storage a spring takes at `rate`.
    pub fn storage(rate: f64) -> usize {
        2 * Line::storage_len(Self::longest_delay(rate))
            + STAGES * 2 * 4 * Line::storage_len(Self::longest_allpass(rate))
            + 2 * 4 * Line::storage_len(Self::longest_reflection(rate))
    }

    /// A silent spring at `rate`, its draws from a stream seeded by `seed`.
    pub fn new(rate: f64, seed: u64) -> Self {
        let reflections = || Reflections {
            lines: [0; 4].map(|_| Line::new(Self::longest_reflection(rate))),
            delays: [2.0; 4],
            gains: [0.0; 4],
            shelf: [1.0, 0.0, 0.0],
            held: 0.0,
        };
        Self {
            delay: [0, 1].map(|_| Line::new(Self::longest_delay(rate))),
            loop_delay: 1000.0,
            feedback: 0.0,
            high_pass: [Svf::new(); 2],
            low_pass: [Svf::new(); 2],
            high_g: (std::f64::consts::PI * 40.0 / rate).tan() as f32,
            low_g: 0.5,
            stages: std::array::from_fn(|_| Nested::new(Self::longest_allpass(rate))),
            thiran: Thiran::new(1.0),
            g: [0.0; 4],
            lanes: [0.0; 4],
            reflections: [reflections(), reflections()],
            rate,
            countdown: 0,
            chaos: Wander::default(),
            knocking: None,
            knock_open: false,
            random: seed | 1,
        }
    }

    /// Silence, as when it was made: every line and filter emptied, no knock, the wander and the
    /// controls begun afresh. The random stream goes on where it was, as it holds no sound.
    pub fn clear(&mut self) {
        for line in &mut self.delay {
            line.clear();
        }
        self.loop_delay = 1000.0;
        self.feedback = 0.0;
        self.high_pass = [Svf::new(); 2];
        self.low_pass = [Svf::new(); 2];
        self.low_g = 0.5;
        for stage in &mut self.stages {
            for line in stage.outer.lines.iter_mut().chain(&mut stage.inner.lines) {
                line.clear();
            }
            stage.outer_state = [0.0; 4];
            stage.inner_state = [0.0; 4];
        }
        self.thiran = Thiran::new(1.0);
        self.g = [0.0; 4];
        self.lanes = [0.0; 4];
        for side in &mut self.reflections {
            for line in &mut side.lines {
                line.clear();
            }
            side.delays = [2.0; 4];
            side.gains = [0.0; 4];
            side.shelf = [1.0, 0.0, 0.0];
            side.held = 0.0;
        }
        self.countdown = 0;
        self.chaos = Wander::default();
        self.knocking = None;
        self.knock_open = false;
    }

    /// A draw from 0 up to 1, by xorshift.
    fn uniform(&mut self) -> f32 {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 40) as f32 / (1u64 << 24) as f32
    }

    fn control(&mut self, s: &Settings) {
        let unit = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        let (size, reflections, spin, chaos) = (unit(s.size), unit(s.reflections), unit(s.spin), unit(s.chaos));
        let rate = self.rate as f32;
        let t60 = if s.decay.is_finite() { s.decay.clamp(0.01, 100.0) } else { 0.5 };
        let damping_hertz = if s.damping.is_finite() { s.damping.clamp(DAMPING_LOW, DAMPING_HIGH) } else { 8500.0 };
        // How dark, from 0 to 1, as Surge's damping: its frequency is 4 kHz times 4.5 to the
        // power of one less this.
        let damping = 1.0 - (damping_hertz / DAMPING_LOW).ln() / (DAMPING_HIGH / DAMPING_LOW).ln();

        let mut delay = (LEAST_DELAY * self.rate) as f32 + size * 0.099 * rate;
        // A segment of the wander lasts 50 ms; at its end a fresh target up to 7 percent of the
        // delay is drawn. The value is the wander's a control step on.
        let steps = ((0.05 * self.rate) as usize).max(1);
        if self.chaos.at >= steps {
            self.chaos = Wander { from: self.chaos.to, to: self.uniform() * delay * 0.07, at: 0 };
        }
        self.chaos.at = (self.chaos.at + CONTROL).min(steps);
        let along = 0.5 - 0.5 * (std::f32::consts::PI * self.chaos.at as f32 / steps as f32).cos();
        delay += chaos.powi(3) * (self.chaos.from + (self.chaos.to - self.chaos.from) * along);
        self.loop_delay = delay;
        // A trip round the loop is the delay and the allpasses twice, each stage two allpasses
        // deep, an allpass's group delay being its length on average over frequency. Surge's
        // decay counts the delay alone, so the spring rings about 2.7 times as long as it says;
        // here the decay is the time to fall 60 dB, and Surge's own figure, which the early
        // reflections take, is worked back from it.
        let allpass = (0.35 + 3.0 * size) / 1000.0 * rate;
        let trip = delay + (2 * STAGES * 2) as f32 * allpass;
        let t60 = t60 * delay / trip;
        self.feedback = 0.001f32.powf(delay / (t60 * rate));

        let g = 0.5 - 0.4 * spin;
        self.g = [g, -g, g, -g];
        self.thiran = Thiran::new(f64::from(allpass));
        self.low_g = (std::f32::consts::PI * damping_hertz / rate).tan();

        let skew = 0.95 * reflections * reflections;
        let gain = 0.23 * skew * (0.735 + 0.235 * size);
        let shelf_db = -1.0 - 9.0 * damping;
        let high = 10f32.powf(shelf_db / 20.0);
        // chowdsp's shelf: low gain 1, high gain `high`, at 800 Hz, by the bilinear transform.
        let rho = high.sqrt();
        let k = 1.0 / (std::f32::consts::PI * 800.0 / rate).tan();
        let (bs, r#as) = ([high / rho, 1.0], [1.0 / rho, 1.0]);
        let a0 = r#as[0] * k + r#as[1];
        let shelf = [(bs[0] * k + bs[1]) / a0, (-bs[0] * k + bs[1]) / a0, (-r#as[0] * k + r#as[1]) / a0];
        for side in &mut self.reflections {
            for i in 0..4 {
                let samples = REFLECTIONS[i] as f32 * size * rate;
                side.delays[i] = samples;
                side.gains[i] = 0.001f32.powf(samples / (t60 * rate)) * gain;
            }
            side.shelf = shelf;
        }
    }

    /// One sample of the spring alone, left and right, of one sample of sound; `settings` is
    /// read at each control step.
    #[inline]
    pub fn next(&mut self, x: [f32; 2], settings: &Settings) -> [f32; 2] {
        if self.countdown == 0 {
            self.control(settings);
            self.countdown = CONTROL;
        }
        self.countdown -= 1;
        // The knock, as the gate opens, heard at its sample however briefly it is open.
        if settings.knock && !self.knock_open && self.knocking.is_none() {
            let size = if settings.size.is_finite() { settings.size.clamp(0.0, 1.0) } else { 0.0 };
            let amount = f64::from(self.uniform());
            let seconds = (SHORT_KNOCK + (LONG_KNOCK - SHORT_KNOCK) * amount) * (1.0 + 0.5 * f64::from(size));
            let length = ((self.rate * seconds) as usize).max(1);
            self.knocking = Some((length, length));
        }
        self.knock_open = settings.knock;
        let knock = match self.knocking {
            Some((left, length)) if left > 0 => {
                let i = length - left;
                self.knocking = Some((left - 1, length));
                2.0 * (std::f32::consts::PI * i as f32 / length as f32).sin()
            }
            Some(_) if !self.knock_open => {
                self.knocking = None;
                0.0
            }
            _ => 0.0,
        };
        let root2 = std::f32::consts::SQRT_2;
        for side in 0..2 {
            let looped = lagrange(&self.delay[side], self.loop_delay);
            let clipped = fast_tanh(x[side] - self.feedback * looped);
            let (v1, v2) = self.high_pass[side].tick(clipped, self.high_g, root2);
            self.lanes[2 * side] = clipped - root2 * v1 - v2 + knock;
        }
        for stage in &mut self.stages {
            self.lanes = stage.run(self.lanes, self.thiran, self.g);
        }
        let mut out = [0.0f32; 2];
        for side in 0..2 {
            let lane = 2 * side;
            self.delay[side].push(self.lanes[lane + 1]);
            let mut y = self.lanes[lane] - self.reflections[side].pop();
            self.reflections[side].push(y);
            y = self.low_pass[side].tick(y, self.low_g, root2).1;
            out[side] = y;
            self.lanes[lane] = y;
            self.lanes[lane + 1] = y;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        Settings {
            size: 0.5,
            decay: 1.0,
            reflections: 1.0,
            spin: 0.5,
            damping: 8500.0,
            chaos: 0.0,
            knock: false,
        }
    }

    #[test]
    fn an_impulse_rings_and_dies_away_in_about_its_decay() {
        let mut spring = Spring::new(48_000.0, 7);
        let s = settings();
        let tail: Vec<f32> = (0..96_000)
            .map(|n| spring.next(if n == 0 { [1.0; 2] } else { [0.0; 2] }, &s)[0])
            .collect();
        let rms = |part: &[f32]| (part.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / part.len() as f64).sqrt();
        let early = rms(&tail[2_400..12_000]);
        let late = rms(&tail[48_000..57_600]);
        assert!(early > 1e-3, "{early}");
        // A second on, a decay of a second takes it down near 60 dB from where it was.
        let fall = 20.0 * (late / early).log10();
        assert!((-75.0..-40.0).contains(&fall), "{fall} dB");
        assert!(tail.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn a_knock_rings_it_with_nothing_put_in() {
        let mut spring = Spring::new(48_000.0, 7);
        let mut s = settings();
        let mut heard = 0.0f64;
        for n in 0..9_600 {
            s.knock = (64..2_000).contains(&n);
            heard += f64::from(spring.next([0.0; 2], &s)[0]).powi(2);
        }
        assert!(heard > 1e-3, "{heard}");
    }

    #[test]
    fn the_same_seed_plays_the_same_with_chaos() {
        let run = || {
            let mut spring = Spring::new(48_000.0, 11);
            let s = Settings { chaos: 1.0, ..settings() };
            (0..20_000).map(|n| spring.next([if n % 5000 == 0 { 1.0 } else { 0.0 }; 2], &s)[1]).collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn the_chaos_reaches_across_its_range() {
        let mut spring = Spring::new(48_000.0, 3);
        let s = Settings { chaos: 1.0, ..settings() };
        let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
        for _ in 0..96_000 {
            spring.next([0.0; 2], &s);
            low = low.min(spring.loop_delay);
            high = high.max(spring.loop_delay);
        }
        // Twenty segments of draws up to 7 percent span most of it; Surge's walk spanned under 1.
        let least = (LEAST_DELAY * 48_000.0) as f32 + 0.5 * 0.099 * 48_000.0;
        assert!(high - low > 0.04 * least, "{} of {least}", high - low);
    }

    #[test]
    fn a_knock_shorter_than_a_control_step_is_heard() {
        let mut spring = Spring::new(48_000.0, 7);
        let mut s = settings();
        let mut heard = 0.0f64;
        for n in 0..9_600 {
            s.knock = (40..43).contains(&n);
            heard += f64::from(spring.next([0.0; 2], &s)[0]).powi(2);
        }
        assert!(heard > 1e-3, "{heard}");
    }
}
