//! A string after Karplus and Strong, made stiff: a delay line, a gentle loss filter, and a
//! chain of allpasses for the stiffness, fed back; its fundamental tuned and damped exactly.
//!
//! The loss is set by two times to fall 60 dB (docs/principles.md, section 1):
//! the decay, at the fundamental, and the top decay, at 4 kHz, or twice the fundamental where
//! that is higher, TOP_HERTZ, held under 0.45 of the rate. Pinned at half the rate, as the
//! reverb has it, a one-pole filter hardly touched what can be heard: a partial at 1.1 kHz fell
//! no faster than the fundamental (measured). With L = rate / f1 samples to a trip, the loop's gain at the
//! fundamental must be g1 = 10^(-3 L / (rate T60)), and at the top g_top likewise from the top
//! decay. The loss filter is one pole, H(z) = c / (1 - b z^-1), solved for both:
//!
//! ```text
//! c^2 = g1^2 (1 - 2 b cos w1 + b^2) = g_top^2 (1 - 2 b cos w_top + b^2)
//! => (g1^2 - g_top^2) b^2 - 2 (g1^2 cos w1 - g_top^2 cos w_top) b + (g1^2 - g_top^2) = 0
//! ```
//!
//! whose two roots are each other's reciprocals; b is the one from 0 to 1. The filter is loudest
//! at nothing, where the loop has a mode too, so b is held down where its gain there, c / (1 - b),
//! would come to 1; a high note of a long decay and a short top decay is brighter than asked
//! rather than growing. The filter's phase is allowed for in the delay at the fundamental, and at
//! the partials by the allpasses below, which with no stiffness are used only where the filter
//! would put a partial more than half a cent out, and may then have an a above 0.
//!
//! A stiff string's partials are sharp of whole multiples: partial n of a string whose
//! fundamental is f1 is at
//!
//! ```text
//! f_n = n f1 sqrt((1 + B n^2) / (1 + B))
//! ```
//!
//! for its inharmonicity B, about 1e-4 in a piano's middle and 1e-2 at its top. A trip round the
//! loop at partial n must then take T_n = n rate / f_n samples: fewer, the higher the partial.
//! Allpasses whose delay falls with frequency make it so (Van Duyne and Smith's stiff string): a
//! chain of first-order allpasses, (a + z^-1) / (1 + a z^-1), all with one a from -1 to 0. For a
//! small a, each one's delay goes as 1 - 2 a cos w, which falls with the square of the frequency
//! as a stiff string's must, so many gentle stages fit better than a few strong ones; measured
//! by the fit's own arithmetic, doubling the stages about halves the worst error. There are as
//! many as a period has room for, a third of its samples, up to MOST_STAGES; a is chosen so the
//! worst error over the partials up to 5 kHz, at most the 24th, is least, by a golden-section
//! search of 28 steps, and the delay line makes the fundamental exact. Worst errors so fitted, at 32 stages: 1.4
//! cents at C1, 2.0 at C2, 2.5 at C3, 1.6 at C4, and less above. Fitting takes about 15
//! microseconds (90 as first written), so it is done again only where the pitch has moved 10
//! cents or the stiffness has changed, and the strings of a unison share one fit; the line
//! follows the pitch every sample. With no stiffness there are no stages, and
//! every partial is a whole multiple, as the loss filter's phase is the only thing to bend them
//! and is allowed for. The line is read between samples by the Catmull-Rom cubic.
//!
//! What would put an offset into the loop is taken out of what the string gives out instead, by
//! a high pass at 5 Hz outside the loop, which turns no partial's phase inside it.
//!
//! A damper presses on the string at a place along it, from 0 to 1, with the
//! key up: each partial is damped by how far it moves there, sin^2(n pi place), so one with a
//! still point at the damper rings on, as a resonator's modes are damped by their shape at the
//! point. In the loop that is a comb on the loss, taken with no phase of its own: what is read
//! from the line at the loop's delay d, and the line at d - p L and at d + p L either side of
//! it, for the place's share p of the trip L,
//!
//! ```text
//! out' = (1 - k/2) out + (k/4) (line[d - pL] + line[d + pL])
//! => H(partial n) = 1 - k/2 + (k/2) cos(2 pi n p) = 1 - k sin^2(n pi p)
//! ```
//!
//! real and from 0 to 1 for k from 0 to 1, so no partial is moved, only quietened; the two taps
//! are the same distance either side of the loop's read, which is why there is no phase. k is
//! what takes the loop's gain at the fundamental, g1, down to the gain of the damped decay,
//! 1 - g_damped / g1, so a partial that moves fully at the damper falls 60 dB in the damped
//! decay and one that is still there falls in the decay. A place and its mirror, p and 1 - p,
//! damp alike, so the nearer end is used, and the tap reaches no further than the loop's delay
//! allows: the line is made half as long again for a string that has a damper, and at the very
//! top of the keyboard the tap is shortened to what fits. With no place, the damper is the loss
//! filter alone, retuned to the damped decay.

use crate::line::Line;

/// Where the top decay is heard, in hertz, unless twice the fundamental is higher.
pub const TOP_HERTZ: f64 = 4000.0;

/// The most allpasses that make the string stiff.
pub const MOST_STAGES: usize = 32;

/// The most strings [`KarplusStrong::rest_many`] runs side by side.
pub const MOST_TOGETHER: usize = 8;

/// One channel of a string.
pub struct KarplusStrong {
    line: Line,
    /// What the pitch, decay, top decay, and inharmonicity were heard as.
    heard: [f32; 4],
    /// The pitch and inharmonicity the allpasses were fitted for, and the allpasses' a.
    fitted: [f32; 3],
    a: f32,
    /// The fit last offered by another string, to the bit, taken or not: a string offered one
    /// it cannot keep takes it once and fits its own, and is not offered it again.
    offered: [u32; 3],
    /// How many allpasses are in use, and their states.
    used: usize,
    stages: [f32; MOST_STAGES],
    /// The loss filter's c and b, and its state.
    c: f32,
    b: f32,
    loss: f32,
    /// The delay line's delay, in samples; the whole trip, in samples; and the loop's gain at
    /// the fundamental, for the damper.
    delay: f32,
    trip: f32,
    g1: f32,
    /// The high pass on what it gives out: its last input and output, and its pole.
    dc: (f32, f32),
    dc_pole: f32,
    rate: f32,
}

/// The phase delay, in samples, of the loss filter c / (1 - b z^-1) at w.
fn loss_delay(b: f64, w: f64) -> f64 {
    libm::atan2(b * w.sin(), 1.0 - b * w.cos()) / w
}

/// The phase delay, in samples, of the allpass (a + z^-1) / (1 + a z^-1) at w, from 0 to pi.
fn allpass_delay(a: f64, w: f64) -> f64 {
    let (s, c) = (w.sin(), w.cos());
    -(libm::atan2(-s, a + c) - libm::atan2(-a * s, 1.0 + a * c)) / w
}

/// The same, given w's sine and cosine, by one arc tangent: the allpass's phase is that of
/// (a + e^-jw)(1 + a e^jw) = 2a + (1 + a^2) cos w - j (1 - a^2) sin w, for the fit, which
/// evaluates it for every partial at every step.
fn allpass_delay_at(a: f64, s: f64, c: f64, w: f64) -> f64 {
    -libm::atan2(s * (a * a - 1.0), 2.0 * a + c * (1.0 + a * a)) / w
}

/// How many steps the fit's golden-section search takes after its first two evaluations: the
/// interval of a, at most 1.9 wide, is narrowed to about a millionth, where the ternary search
/// of 40 steps before it reached a ten-millionth with two evaluations a step.
const FIT_STEPS: usize = 28;

/// The highest partial the allpasses are fitted to: the one nearest 5 kHz, from the second to
/// the twenty-fourth, and below a third of the rate.
fn fitted_partial(hertz: f64, rate: f64) -> u32 {
    let most = (rate / 3.0 / hertz).floor();
    (5000.0 / hertz).round().clamp(2.0, 24.0).min(most).max(2.0) as u32
}

impl KarplusStrong {
    /// A string whose lowest note is `lowest` hertz, at `rate`.
    pub fn new(lowest: f32, rate: f32) -> Self {
        Self::with_line(lowest, rate, Self::longest(lowest, rate))
    }

    /// The same, with a line that keeps `line` samples: [`KarplusStrong::longest_damped`] for a
    /// string with a damper, whose taps reach past the trip.
    pub fn with_line(lowest: f32, rate: f32, line: usize) -> Self {
        Self {
            line: Line::new(line.max(Self::longest(lowest, rate))),
            heard: [f32::NAN; 4],
            fitted: [f32::NAN; 3],
            a: 0.0,
            offered: [u32::MAX; 3],
            used: 0,
            stages: [0.0; MOST_STAGES],
            c: 0.0,
            b: 0.0,
            loss: 0.0,
            delay: 2.0,
            trip: 2.0,
            g1: 0.0,
            dc: (0.0, 0.0),
            dc_pole: 1.0 - std::f32::consts::TAU * 5.0 / rate,
            rate,
        }
    }

    /// Becomes what `other` is, line and all, allocating nothing: `other` must have been made
    /// for the same lowest note and rate.
    pub fn copy_from(&mut self, other: &Self) {
        self.line.copy_from(&other.line);
        self.heard = other.heard;
        self.fitted = other.fitted;
        self.a = other.a;
        self.offered = other.offered;
        self.used = other.used;
        self.stages = other.stages;
        self.c = other.c;
        self.b = other.b;
        self.loss = other.loss;
        self.delay = other.delay;
        self.trip = other.trip;
        self.g1 = other.g1;
        self.dc = other.dc;
    }

    /// The samples its line keeps, for its lowest note.
    pub fn longest(lowest: f32, rate: f32) -> usize {
        (rate / lowest.max(1.0)).ceil() as usize + 4
    }

    /// The samples the line of a string with a damper keeps: half as long again, for the
    /// damper's tap past the trip.
    pub fn longest_damped(lowest: f32, rate: f32) -> usize {
        Self::longest(lowest, rate) * 3 / 2
    }

    /// Stills the string: silence, as when it was made, tuned as it is.
    pub fn clear(&mut self) {
        self.line.clear();
        self.stages = [0.0; MOST_STAGES];
        self.loss = 0.0;
        self.dc = (0.0, 0.0);
    }

    /// The loop's gain for a trip of `trip` samples to fall 60 dB in `seconds`.
    fn gain(trip: f64, seconds: f64, rate: f64) -> f64 {
        libm::pow(10.0, -3.0 * trip / (rate * seconds))
    }

    /// The loss filter's c and b for a trip of `trip` samples at w1, falling 60 dB in `decay`
    /// seconds there and in `top` at w_top; and its gain at w1.
    fn loss(trip: f64, w1: f64, w_top: f64, decay: f64, top: f64, rate: f64) -> (f64, f64, f64) {
        const MOST: f64 = 0.99999;
        let g1 = Self::gain(trip, decay, rate).min(MOST);
        let top = top.min(decay);
        let g_top = libm::pow(10.0, -3.0 * trip / (rate * top));
        let (c1, c_top) = (w1.cos(), w_top.cos());
        // The root from 0 to 1 of p b^2 + q b + p = 0, whose roots are reciprocals.
        let root = |p: f64, q: f64| {
            if p.abs() < 1e-15 {
                return 0.0;
            }
            let d = (q * q - 4.0 * p * p).max(0.0).sqrt();
            let (r1, r2) = ((-q + d) / (2.0 * p), (-q - d) / (2.0 * p));
            [r1, r2].into_iter().find(|r| (0.0..1.0).contains(r)).unwrap_or(0.0)
        };
        let mut b = root(g1 * g1 - g_top * g_top, -2.0 * (g1 * g1 * c1 - g_top * g_top * c_top));
        let at = |b: f64| (1.0 - 2.0 * b * c1 + b * b).sqrt();
        if g1 * at(b) / (1.0 - b) > MOST {
            // Loudest at nothing: held to MOST there, and g1 at the fundamental.
            let m = MOST * MOST;
            b = root(m - g1 * g1, -2.0 * m + 2.0 * g1 * g1 * c1).min(b);
        }
        (g1 * at(b), b, g1)
    }

    /// Tunes the loop where what it was tuned for has changed.
    fn tune(&mut self, hertz: f32, decay: f32, top: f32, inharmonicity: f32) {
        let now = [hertz, decay, top, inharmonicity];
        if now.map(f32::to_bits) == self.heard.map(f32::to_bits) {
            return;
        }
        self.heard = now;
        let rate = f64::from(self.rate);
        let longest = self.line.longest() as f64;
        let hertz = if hertz.is_finite() { f64::from(hertz) } else { 440.0 };
        let trip = (rate / hertz.max(1.0)).clamp(3.0, longest);
        let hertz = rate / trip;
        let w1 = std::f64::consts::TAU / trip;
        let finite = |x: f32, otherwise: f64| if x.is_finite() { f64::from(x) } else { otherwise };
        let decay = finite(decay, 1000.0).clamp(0.001, 1000.0);
        let top = finite(top, 1000.0).clamp(0.001, 1000.0);
        let top_hertz = TOP_HERTZ.max(2.0 * hertz).min(0.45 * rate);
        let w_top = std::f64::consts::TAU * top_hertz / rate;
        let (c, b, g1) = Self::loss(trip, w1, w_top, decay, top, rate);
        self.trip = trip as f32;
        self.g1 = g1 as f32;
        let stiffness = finite(inharmonicity, 0.0).clamp(0.0, 0.1) as f32;
        // Fitting the allpasses takes a search, so it is done again only where the pitch has
        // moved 10 cents, the stiffness has changed, or the loss filter's pole has moved a
        // hundredth.
        let moved = (hertz as f32 / self.fitted[0]).log2().abs() > 10.0 / 1200.0;
        let lossy = (b as f32 - self.fitted[2]).abs() > 0.01;
        if moved || lossy || stiffness.to_bits() != self.fitted[1].to_bits() || self.fitted[0].is_nan() {
            self.fitted = [hertz as f32, stiffness, b as f32];
            let (used, a) = Self::fit(hertz, f64::from(stiffness), b, trip, rate);
            // Stages newly in use start from rest.
            for state in &mut self.stages[self.used.min(used)..used] {
                *state = 0.0;
            }
            (self.used, self.a) = (used, a as f32);
        }
        let a = f64::from(self.a);
        let chain = self.used as f64 * allpass_delay(a, w1);
        self.delay = (trip - loss_delay(b, w1) - chain).max(2.0) as f32;
        self.c = c as f32;
        self.b = b as f32;
    }

    /// Takes up the allpasses `from` was fitted with, for the other strings of a unison: the
    /// fit is found once, for the first string, and the rest take it, being within the ten cents
    /// over which a string keeps a fit anyway, at a cost of at most half a cent of worst error
    /// at the piano's detune of 2.5 cents (a test); one further off than that fits its own at its
    /// next sample. Nothing is done while the fits agree, which after the first sample they do,
    /// nor when `from` offers the fit it offered last: a string that took it and fitted its own
    /// keeps its own. Without that, such a string took the fit back every sample and fitted
    /// again, a search a sample, thirty times the cost of the whole string.
    pub fn adopt_fit(&mut self, from: &Self) {
        let offered = from.fitted.map(f32::to_bits);
        if offered == self.offered || offered == self.fitted.map(f32::to_bits) {
            return;
        }
        self.offered = offered;
        self.fitted = from.fitted;
        for state in &mut self.stages[self.used.min(from.used)..from.used] {
            *state = 0.0;
        }
        (self.used, self.a) = (from.used, from.a);
        // Tuned again at its next sample, where its delay is found from the fit it has now.
        self.heard = [f32::NAN; 4];
    }

    /// How many allpasses, and their a, for a string of inharmonicity `stiffness`: the a whose
    /// worst error over the partials fitted is least, by a golden-section search of
    /// [`FIT_STEPS`] steps, one evaluation each, over partials whose sines, cosines, and loss
    /// delays are worked out once. As first written, a ternary search of 40 steps with two
    /// evaluations each and every partial's trigonometry done afresh in each, it took about 90
    /// microseconds, and a chord of notes beginning in one block was a glitch
    /// (docs/engine/performance.md, section 8). The ternary search remains only as the tests'
    /// oracle.
    fn fit(hertz: f64, stiffness: f64, b: f64, trip: f64, rate: f64) -> (usize, f64) {
        use std::f64::consts::{PI, TAU};
        let stages = ((trip / 3.0).floor() as usize).min(MOST_STAGES);
        if stages == 0 {
            return (0, 0.0);
        }
        let m = stages as f64;
        let top = fitted_partial(hertz, rate);
        let w1 = TAU / trip;
        let stretch = |n: f64| ((1.0 + stiffness * n * n) / (1.0 + stiffness)).sqrt();
        let (s1, c1) = w1.sin_cos();
        let loss1 = loss_delay(b, w1);
        let line = |a: f64| trip - loss1 - m * allpass_delay_at(a, s1, c1, w1);
        // The most negative a that leaves the line two samples, by bisection.
        let mut low = -0.999f64;
        if line(low) < 2.0 {
            let mut high = 0.0;
            for _ in 0..40 {
                let middle = 0.5 * (low + high);
                if line(middle) < 2.0 {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            low = high;
        }
        // Each partial fitted: its frequency, its sine and cosine, the loss filter's delay there,
        // and the trip it is to make, trip / stretch(n); those near half the rate are left out.
        let mut partials = [(0.0f64, 0.0f64, 0.0f64, 0.0f64, 0.0f64); 24];
        let mut count = 0;
        for n in 2..=top {
            let n = f64::from(n);
            let w = TAU * n * stretch(n) / trip;
            if w >= PI * 0.95 {
                continue;
            }
            let (s, c) = w.sin_cos();
            partials[count] = (w, s, c, loss_delay(b, w), trip / stretch(n));
            count += 1;
        }
        let partials = &partials[..count];
        // The worst error over the partials fitted, as a share of the delay each is to make:
        // (got - want) / want, which for an error of a few cents is its logarithm to a part in a
        // million.
        let worst = |a: f64| {
            let d = line(a);
            partials
                .iter()
                .map(|&(w, s, c, loss, want)| {
                    let got = d + loss + m * allpass_delay_at(a, s, c, w);
                    ((got - want) / want).abs()
                })
                .fold(0.0, f64::max)
        };
        // With no stiffness, the stages are used only where the loss filter alone would put a
        // partial half a cent out.
        let half_cent = 0.5 / 1200.0 * std::f64::consts::LN_2;
        if stiffness <= 0.0 && worst(0.0) < half_cent {
            return (0, 0.0);
        }
        let mut high = if stiffness <= 0.0 { 0.9f64 } else { 0.0 };
        const GOLDEN: f64 = 0.618_033_988_749_895;
        let mut one = high - GOLDEN * (high - low);
        let mut two = low + GOLDEN * (high - low);
        let (mut at_one, mut at_two) = (worst(one), worst(two));
        for _ in 0..FIT_STEPS {
            if at_one < at_two {
                high = two;
                (two, at_two) = (one, at_one);
                one = high - GOLDEN * (high - low);
                at_one = worst(one);
            } else {
                low = one;
                (one, at_one) = (two, at_two);
                two = low + GOLDEN * (high - low);
                at_two = worst(two);
            }
        }
        (stages, 0.5 * (low + high))
    }

    /// The string's next sample, excited by `x`, at `hertz`, falling 60 dB in `decay` seconds
    /// at its fundamental and in `top` at 4 kHz, or twice the fundamental where that is higher
    /// (held under 0.45 of the rate), stiff by `inharmonicity`, held from 0 to 0.1.
    #[inline]
    pub fn next(&mut self, x: f32, hertz: f32, decay: f32, top: f32, inharmonicity: f32) -> f32 {
        let out = self.read_tuned(hertz, decay, top, inharmonicity, None);
        self.rest(x, out)
    }

    /// As [`KarplusStrong::next`], with a damper pressing at `place`, from 0 to 1 along the
    /// string, so that a partial that moves fully there falls 60 dB in `damped` seconds and
    /// one still there in the decay (the module's documentation). The string must have been made
    /// with a line of [`KarplusStrong::longest_damped`].
    #[inline]
    pub fn next_damped(
        &mut self,
        x: f32,
        hertz: f32,
        decay: f32,
        top: f32,
        inharmonicity: f32,
        damped: f32,
        place: f32,
    ) -> f32 {
        let out = self.read_tuned(hertz, decay, top, inharmonicity, Some((damped, place)));
        self.rest(x, out)
    }

    /// The first half of a sample: the string tuned and read at its delay, with a damper
    /// pressing where `damper` gives its damped decay and place, for [`KarplusStrong::rest`] or
    /// [`KarplusStrong::rest_many`] to finish.
    #[inline]
    pub fn read_tuned(
        &mut self,
        hertz: f32,
        decay: f32,
        top: f32,
        inharmonicity: f32,
        damper: Option<(f32, f32)>,
    ) -> f32 {
        self.tune(hertz, decay, top, inharmonicity);
        // Read before the sample goes in: a delay of d is read d - 1 before the newest.
        let read = self.delay - 1.0;
        let out = self.line.read(read);
        let Some((damped, place)) = damper else {
            return out;
        };
        // The nearer end's share of the trip, reaching no further than the line allows.
        let share = place.min(1.0 - place);
        let tap = (share * self.trip).min(read - 1.0).min(self.line.longest() - read);
        let damped = if damped.is_finite() { damped.clamp(0.001, 1000.0) } else { 1000.0 };
        let g_damped = Self::gain(f64::from(self.trip), f64::from(damped), f64::from(self.rate)) as f32;
        let k = (1.0 - g_damped / self.g1).clamp(0.0, 1.0);
        if tap > 0.0 && k > 0.0 {
            (1.0 - 0.5 * k) * out + 0.25 * k * (self.line.read(read - tap) + self.line.read(read + tap))
        } else {
            out
        }
    }

    /// The rest of a sample for several strings at once, each from what it read, `read`, which
    /// is given back as what each is heard to say: the same arithmetic as [`KarplusStrong::rest`]
    /// for each, to the bit, but the strings' allpass chains taken a stage at a time side by
    /// side. One chain is a wait on each stage's result before the next can begin, about eight
    /// cycles a stage, and a unison of three run one after another is three such waits; side by
    /// side the processor has the three in flight at once.
    pub fn rest_many(strings: &mut [Self], x: f32, read: &mut [f32]) {
        Self::rest_coupled(strings, x, read, 0.0);
    }

    /// As [`KarplusStrong::rest_many`], with the strings joined at a bridge that takes `takes`,
    /// from 0 to 1, of what they do together each trip (Weinreich's coupled piano strings, the
    /// resistive part): the mean of what comes back round the strings' loops, times `takes`, is
    /// taken from each. What the strings do alike then falls faster, by a gain of 1 - takes a
    /// trip, and what they do against one another is untouched; struck alike and a little out
    /// of tune, they give a note that falls quickly at first and slowly after, as a piano's
    /// does. With `takes` at 0 it is `rest_many` to the bit.
    pub fn rest_coupled(strings: &mut [Self], x: f32, read: &mut [f32], takes: f32) {
        let n = strings.len() as f32;
        Self::rest_joined(strings, x, read, takes > 0.0, |together| takes * together / n);
    }

    /// As [`KarplusStrong::rest_coupled`], the strings joined at a bridge that yields more at
    /// some frequencies than others ([`Bridge`]), so that each partial of what they do together
    /// is drawn off at a rate of its own.
    pub fn rest_bridged(strings: &mut [Self], x: f32, read: &mut [f32], bridge: &mut Bridge) {
        let n = strings.len() as f32;
        Self::rest_joined(strings, x, read, true, |together| bridge.take(together / n));
    }

    /// The rest of a sample for strings joined at a bridge: `takes` is given the sum of what
    /// comes back round the strings' loops, and says what is taken from each, where `joined`.
    #[inline(always)]
    fn rest_joined(
        strings: &mut [Self],
        x: f32,
        read: &mut [f32],
        joined: bool,
        mut takes: impl FnMut(f32) -> f32,
    ) {
        assert!(strings.len() <= MOST_TOGETHER && read.len() == strings.len());
        let mut v = [0.0f32; MOST_TOGETHER];
        for (k, string) in strings.iter_mut().enumerate() {
            let lossy = string.c * read[k] + string.b * string.loss;
            string.loss = lossy;
            v[k] = lossy;
        }
        // Strings fitted alike, as a unison's are once they share a fit, go as lanes: one
        // chain of vector arithmetic for all of them. Otherwise each goes in turn, a stage at a
        // time, the processor overlapping them.
        let first = &strings[0];
        let alike = strings.iter().all(|string| string.a.to_bits() == first.a.to_bits() && string.used == first.used);
        if alike {
            chains::lanes(strings, &mut v);
        } else {
            let most = strings.iter().map(|string| string.used).max().unwrap_or(0);
            for stage in 0..most {
                for (k, string) in strings.iter_mut().enumerate() {
                    if stage < string.used {
                        let a = string.a;
                        let y = a * v[k] + string.stages[stage];
                        string.stages[stage] = v[k] - a * y;
                        v[k] = y;
                    }
                }
            }
        }
        if joined {
            let mut together = 0.0;
            for &back in &v[..strings.len()] {
                together += back;
            }
            let taken = takes(together);
            for back in &mut v[..strings.len()] {
                *back -= taken;
            }
        }
        for (k, string) in strings.iter_mut().enumerate() {
            string.line.push(x + v[k]);
            let (last_in, last_out) = string.dc;
            let heard = read[k] - last_in + string.dc_pole * last_out;
            string.dc = (read[k], heard);
            read[k] = heard;
        }
    }

    /// The rest of a sample, from what was read: the loss, the stiffness, the line, and the
    /// offset taken out.
    #[inline(always)]
    pub fn rest(&mut self, x: f32, out: f32) -> f32 {
        let v = self.returned(out);
        self.keep(x, v, out)
    }

    /// What was read as it comes back round the loop, through the loss and the stiffness: the
    /// first part of [`KarplusStrong::rest`], for whatever must know it before it says what goes
    /// in, as a bow must; [`KarplusStrong::keep`] is the rest.
    #[inline(always)]
    pub fn returned(&mut self, out: f32) -> f32 {
        let lossy = self.c * out + self.b * self.loss;
        self.loss = lossy;
        chains::one(self.a, &mut self.stages[..self.used], lossy)
    }

    /// The loop as it was `delay` samples ago, at least 2, before this sample goes in: what went
    /// round then, for a bow or a finger part of the way along.
    #[inline(always)]
    pub fn tap(&self, delay: f32) -> f32 {
        self.line.read((delay - 1.0).max(1.0))
    }

    /// What [`KarplusStrong::keep`] will give out for what was read, `out`, before it is kept:
    /// for whatever must hear the string before it says what goes in.
    #[inline(always)]
    pub fn heard(&self, out: f32) -> f32 {
        out - self.dc.0 + self.dc_pole * self.dc.1
    }

    /// The whole trip round the loop, in samples, as last tuned.
    pub fn trip(&self) -> f32 {
        self.trip
    }

    /// The last part of a sample: `x` goes in with what [`KarplusStrong::returned`] gave, and
    /// what was read is given out with its offset taken out.
    #[inline(always)]
    pub fn keep(&mut self, x: f32, v: f32, out: f32) -> f32 {
        self.line.push(x + v);
        // The offset taken out of what it gives out.
        let (last_in, last_out) = self.dc;
        let heard = out - last_in + self.dc_pole * last_out;
        self.dc = (out, heard);
        heard
    }
}

/// How many echoes a [`Bridge`] has, and the longest, in seconds.
pub const BRIDGE_ECHOES: usize = 2;
pub const BRIDGE_LONGEST: f32 = 0.012;

/// A bridge that yields more at some frequencies than others, as a piano's does, its soundboard
/// answering some and not others; what the strings do together is drawn off each trip by how
/// much the bridge yields at that frequency, so each partial falls at a rate of its own where
/// [`KarplusStrong::rest_coupled`] draws off every partial alike. The bridge is an admittance
/// W, so much motion for so much force, the strings' joined force through it and back is
/// what a wave meeting it gives back (Smith's scattering junction): of what comes round the
/// strings together, the bridge takes
///
/// ```text
/// T(z) = 2 W(z) / (1 + W(z))
/// W(z) = w (1 + sum_j c_j z^(-d_j)),   sum_j |c_j| = spread < 1
/// ```
///
/// and gives back 1 - T = (1 - W) / (1 + W), at most 1 wherever W's real part is at least 0,
/// which the spread under 1 makes sure of: however it is set, the bridge cannot make a partial
/// grow. W's echoes, two of them, from half a millisecond to [`BRIDGE_LONGEST`], at
/// spread / 2 each with opposite signs, give its yielding a shape that changes every few tens
/// of hertz, so a note's partials each land somewhere different on it: a rate of decay from
/// (1 - spread) to (1 + spread) times what it would be, spread / 2 either way as a rule. Four
/// echoes made the rule spread / 2.8, and at 0.8 a C4's partials fell within a quarter of one
/// another's rates. w is chosen so that the real part
/// of W at the fundamental is what [`KarplusStrong::rest_coupled`]'s `takes` would make it,
/// w_t = takes / (2 - takes), so the fundamental's prompt decay is still the one asked for:
/// w = w_t / (1 + sum_j c_j cos(w1 d_j)). W's imaginary part moves each partial a little in
/// pitch, as a real bridge does; at the fundamental by about 1200 / ln 2 * Im(W) / pi cents,
/// a few cents in the treble. The equation is solved for what is taken at this sample, the
/// first term of W acting at once: with u = 2 mean - taken what goes into W,
///
/// ```text
/// taken = w (2 mean + sum_j c_j u(n - d_j)) / (1 + w)
/// ```
#[derive(Clone)]
pub struct Bridge {
    gain: f32,
    stretch: f32,
    echoes: [(usize, f32); BRIDGE_ECHOES],
    history: Box<[f32]>,
    at: usize,
}

impl Bridge {
    /// A bridge at rest that takes nothing, for strings at `rate`.
    pub fn new(rate: f32) -> Self {
        Self {
            gain: 0.0,
            stretch: 1.0,
            echoes: [(1, 0.0); BRIDGE_ECHOES],
            history: vec![0.0; Self::storage_len(rate)].into(),
            at: 0,
        }
    }

    /// How many samples a bridge at `rate` keeps.
    pub fn storage_len(rate: f32) -> usize {
        ((BRIDGE_LONGEST * rate).ceil() as usize + 2).next_power_of_two()
    }

    /// Sets the bridge for strings whose fundamental is `w1` radians a sample, to take `takes`
    /// of the fundamental each trip as [`KarplusStrong::rest_coupled`] would, with its yielding
    /// spread by `spread`, from 0 to 0.95, and its echoes placed by `turn`, from 0 to 1: a key
    /// of its own.
    pub fn set(&mut self, takes: f32, w1: f64, spread: f32, turn: f64, rate: f32) {
        let spread = if spread.is_finite() { spread.clamp(0.0, 0.95) } else { 0.0 };
        let takes = if takes.is_finite() { f64::from(takes).clamp(0.0, 1.0) } else { 0.0 };
        let mask = self.history.len() - 1;
        let shortest = 0.0005 * f64::from(rate);
        let longest = (f64::from(BRIDGE_LONGEST * rate)).min(mask as f64 - 1.0);
        let (mut real, mut imaginary) = (1.0, 0.0);
        for (j, echo) in self.echoes.iter_mut().enumerate() {
            // Each echo somewhere of its own between the shortest and the longest, by the
            // golden ratio's turns, which keep apart however many there are.
            let along = (turn + 0.618_033_988_749_895 * (j as f64 + 1.0) * (1.0 + turn)).rem_euclid(1.0);
            let delay = (shortest + along * (longest - shortest)).round().max(1.0);
            let sign = if j % 2 == 0 { 1.0 } else { -1.0 };
            let c = sign * f64::from(spread) / BRIDGE_ECHOES as f64;
            *echo = (delay as usize, c as f32);
            real += c * (w1 * delay).cos();
            imaginary -= c * (w1 * delay).sin();
        }
        let w = takes / (2.0 - takes) / real;
        self.gain = (w / (1.0 + w)) as f32;
        // What comes back at the fundamental, (1 - W) / (1 + W), turned by theta a trip, which
        // moves the strings together by theta / 2 pi of the note.
        let (wr, wi) = (w * real, w * imaginary);
        let theta = (-wi).atan2(1.0 - wr) - wi.atan2(1.0 + wr);
        self.stretch = (1.0 / (1.0 + theta / std::f64::consts::TAU)) as f32;
    }

    /// How much to tune the strings by for what they do together to sound at the note: the
    /// bridge's yielding turns the fundamental each trip (`set`), and a piano is tuned by ear,
    /// to what it sounds, so the strings are tuned to undo the turn. Their other way of moving,
    /// and what they do against one another, which the bridge does not take, are then off the
    /// note by as much, as a real bridge's give splits them (Weinreich).
    pub fn stretch(&self) -> f32 {
        self.stretch
    }

    /// Forgets what went through it.
    pub fn clear(&mut self) {
        self.history.fill(0.0);
        self.at = 0;
    }

    /// What is taken from each string, for `mean`, the mean of what comes back round them.
    #[inline(always)]
    pub fn take(&mut self, mean: f32) -> f32 {
        let mask = self.history.len() - 1;
        let mut past = 0.0;
        for &(delay, c) in &self.echoes {
            past += c * self.history[self.at.wrapping_sub(delay) & mask];
        }
        let taken = self.gain * (2.0 * mean + past);
        self.history[self.at & mask] = 2.0 * mean - taken;
        self.at = self.at.wrapping_add(1);
        taken
    }
}

/// The allpass chains, as arithmetic: one string's chain, and the chains of strings fitted alike
/// as lanes. Each is written twice, once plainly and once with the fused multiply-add, which the
/// processor is asked for at run time: a stage is y = a v + s, s = v - a y, and the next stage
/// waits on y, so a chain of 32 is 32 waits, of about eight cycles for a multiply and then an add
/// and four for the one fused instruction. The fused result is rounded once where the plain is
/// rounded twice, so the two differ in their last bits, and a machine without the instruction,
/// before 2013 or so, gives different bits from one with it: speed before determinism across
/// machines, as docs/principles.md, section 8, has it, and the same bits on any one machine.
#[allow(unsafe_code)]
mod chains {
    use super::KarplusStrong;
    use super::MOST_TOGETHER;

    #[inline(always)]
    fn one_plain(a: f32, stages: &mut [f32], mut v: f32) -> f32 {
        for state in stages {
            let y = a * v + *state;
            *state = v - a * y;
            v = y;
        }
        v
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "fma")]
    fn one_fused(a: f32, stages: &mut [f32], mut v: f32) -> f32 {
        for state in stages {
            let y = a.mul_add(v, *state);
            *state = (-a).mul_add(y, v);
            v = y;
        }
        v
    }

    /// One string's chain: what comes out, the states advanced.
    #[inline]
    pub fn one(a: f32, stages: &mut [f32], v: f32) -> f32 {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("fma") {
            // SAFETY: the processor has just said it has the instruction.
            return unsafe { one_fused(a, stages, v) };
        }
        one_plain(a, stages, v)
    }

    /// The lanes, plainly: `L` of them, 4 where the strings are four or fewer, which is one
    /// vector, and 8 otherwise. What goes down the chain, `v`, is a local, so that it stays in
    /// registers from stage to stage; through memory, as it first was, each stage waited on a
    /// store and a load as well as the arithmetic, and the lanes came out slower than the
    /// strings in turn (docs/engine/performance.md, section 9).
    #[inline(always)]
    fn lanes_plain<const L: usize>(strings: &mut [KarplusStrong], into: &mut [f32; MOST_TOGETHER]) {
        let (a, used, n) = (strings[0].a, strings[0].used, strings.len());
        let mut v = [0.0f32; L];
        v.copy_from_slice(&into[..L]);
        let mut s = [0.0f32; L];
        for stage in 0..used {
            for k in 0..n {
                s[k] = strings[k].stages[stage];
            }
            let mut y = [0.0f32; L];
            for k in 0..L {
                y[k] = a * v[k] + s[k];
            }
            for k in 0..L {
                s[k] = v[k] - a * y[k];
            }
            v = y;
            for k in 0..n {
                strings[k].stages[stage] = s[k];
            }
        }
        into[..L].copy_from_slice(&v);
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "fma")]
    fn lanes_fused<const L: usize>(strings: &mut [KarplusStrong], into: &mut [f32; MOST_TOGETHER]) {
        let (a, used, n) = (strings[0].a, strings[0].used, strings.len());
        let mut v = [0.0f32; L];
        v.copy_from_slice(&into[..L]);
        let mut s = [0.0f32; L];
        for stage in 0..used {
            for k in 0..n {
                s[k] = strings[k].stages[stage];
            }
            let mut y = [0.0f32; L];
            for k in 0..L {
                y[k] = a.mul_add(v[k], s[k]);
            }
            for k in 0..L {
                s[k] = (-a).mul_add(y[k], v[k]);
            }
            v = y;
            for k in 0..n {
                strings[k].stages[stage] = s[k];
            }
        }
        into[..L].copy_from_slice(&v);
    }

    /// The chains of strings fitted alike, the same a and as many stages, as lanes: `v` holds
    /// what goes into each and is left holding what comes out; lanes past the strings are left
    /// at whatever they hold.
    #[inline]
    pub fn lanes(strings: &mut [KarplusStrong], v: &mut [f32; MOST_TOGETHER]) {
        let four = strings.len() <= 4;
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("fma") {
            // SAFETY: the processor has just said it has the instruction.
            return unsafe { if four { lanes_fused::<4>(strings, v) } else { lanes_fused::<8>(strings, v) } };
        }
        if four {
            lanes_plain::<4>(strings, v);
        } else {
            lanes_plain::<8>(strings, v);
        }
    }
}

/// A place along a string, where it is struck or where it is heard, as a comb.
///
/// A blow at a place sets off a wave each way; the one that goes to the near end comes back
/// turned over, later by the trip to that end and back, which is the place's share of the whole
/// trip. So the sound and itself so much later, taken away, is what the string is given, and
/// halved, partial n is driven by sin(n pi place): not at all where the place is one of its
/// still points, which is why a string struck a seventh of the way along has no seventh partial.
/// What is heard at a place is the same sum of what passes it. A place of 0, or of 1, or
/// anything else that is not within the string, is no place at all: the sound goes through as it
/// is, which is the string as it was before it had places, and nothing is kept of it.
pub struct Place {
    line: Line,
    /// Whether the line holds the sound that has lately passed: it does while there is a place,
    /// and with none the sound is not kept, which costs nothing, and the line is cleared when
    /// next there is one.
    kept: bool,
}

impl Place {
    /// For a string whose lowest note is `lowest` hertz, at `rate`.
    pub fn new(lowest: f32, rate: f32) -> Self {
        Self { line: Line::new(KarplusStrong::longest(lowest, rate)), kept: false }
    }

    /// The samples of storage it takes.
    pub fn storage_len(lowest: f32, rate: f32) -> usize {
        Line::storage_len(KarplusStrong::longest(lowest, rate))
    }

    /// Becomes what `other` is, allocating nothing.
    pub fn copy_from(&mut self, other: &Self) {
        self.kept = other.kept;
        if other.kept {
            self.line.copy_from(&other.line);
        }
    }

    pub fn clear(&mut self) {
        if self.kept {
            self.line.clear();
        }
        self.kept = false;
    }

    /// What [`Place::next`] does for sound given no place: the sound is not kept.
    #[inline(always)]
    pub fn none(&mut self) {
        self.kept = false;
    }

    /// Whether `place` is a place along the string: above 0 and below 1.
    #[inline(always)]
    pub fn is_one(place: f32) -> bool {
        place > 0.0 && place < 1.0
    }

    /// `x` as it is at `place`, from 0 to 1 along a string whose period is `rate` over `hertz`
    /// samples. A place newly given starts from silence before it.
    #[inline]
    pub fn next(&mut self, x: f32, place: f32, hertz: f32, rate: f32) -> f32 {
        if !Self::is_one(place) {
            self.kept = false;
            return x;
        }
        if !self.kept {
            self.line.clear();
            self.kept = true;
        }
        self.line.push(x);
        let trip = rate / if hertz.is_finite() { hertz.max(1.0) } else { 440.0 };
        0.5 * (x - self.line.read(place * trip))
    }

    /// What was kept `share` of a period of `hertz` ago, at least 2 samples, before this
    /// sample's is kept by [`Place::keep`]: for a bow, which must know what it gave that long
    /// ago before it says what it gives now. Starts from silence, as [`Place::next`] does.
    #[inline]
    pub fn ago(&mut self, share: f32, hertz: f32, rate: f32) -> f32 {
        if !self.kept {
            self.line.clear();
            self.kept = true;
        }
        let trip = rate / if hertz.is_finite() { hertz.max(1.0) } else { 440.0 };
        self.line.read((share * trip - 1.0).max(1.0))
    }

    /// Keeps `x` for [`Place::ago`].
    #[inline(always)]
    pub fn keep(&mut self, x: f32) {
        self.line.push(x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// A string of 100 samples to a period fed a wave with every partial alike, through a place:
    /// each partial comes out by sin(n pi place).
    #[test]
    fn a_place_drives_each_partial_by_how_far_it_moves_there() {
        let hertz = RATE / 100.0;
        for place in [0.5f32, 1.0 / 7.0, 0.3] {
            let mut comb = Place::new(100.0, RATE);
            let out: Vec<f64> = (0..2000)
                .map(|k| {
                    let x: f64 = (1..=8).map(|n| (std::f64::consts::TAU * f64::from(n) * k as f64 / 100.0).sin()).sum();
                    f64::from(comb.next(x as f32, place, hertz, RATE))
                })
                .collect();
            for n in 1..=8 {
                let (mut re, mut im) = (0.0, 0.0);
                for (k, y) in out.iter().enumerate().skip(1000) {
                    let w = std::f64::consts::TAU * f64::from(n) * k as f64 / 100.0;
                    re += y * w.cos();
                    im += y * w.sin();
                }
                let heard = 2.0 * (re * re + im * im).sqrt() / 1000.0;
                let wanted = (std::f64::consts::PI * f64::from(n) * f64::from(place)).sin().abs();
                assert!((heard - wanted).abs() < 0.01, "place {place}, partial {n}: {heard}, not {wanted}");
            }
        }
        // No place at all: the sound as it is, to the bit.
        let mut comb = Place::new(100.0, RATE);
        for place in [0.0f32, 1.0, -0.2, f32::NAN] {
            assert_eq!(comb.next(0.37, place, hertz, RATE).to_bits(), 0.37f32.to_bits());
        }
        // A place given after none starts from silence, and not from what passed long before.
        for _ in 0..300 {
            comb.next(1.0, 0.5, hertz, RATE);
        }
        comb.next(1.0, 0.0, hertz, RATE);
        assert_eq!(comb.next(1.0, 0.5, hertz, RATE), 0.5);
    }

    #[test]
    fn a_string_cleared_is_silent_and_plays_as_new() {
        let mut string = KarplusStrong::new(20.0, RATE);
        let mut fresh = KarplusStrong::new(20.0, RATE);
        for n in 0..5000 {
            string.next(if n < 100 { 0.5 } else { 0.0 }, 220.0, 2.0, 0.5, 1e-3);
        }
        string.clear();
        for n in 0..5000 {
            let x = if n < 100 { 0.3 } else { 0.0 };
            let (a, b) = (string.next(x, 220.0, 2.0, 0.5, 1e-3), fresh.next(x, 220.0, 2.0, 0.5, 1e-3));
            assert_eq!(a.to_bits(), b.to_bits(), "sample {n}");
        }
    }

    fn pluck(hertz: f32, decay: f32, top: f32, stiffness: f32, samples: usize) -> Vec<f32> {
        let mut string = KarplusStrong::new(20.0, RATE);
        // A burst of a period of deterministic noise.
        let burst = (RATE / hertz) as usize;
        (0..samples)
            .map(|n| {
                let x = if n < burst { ((n * 7919 % 101) as f32 / 50.0) - 1.0 } else { 0.0 };
                string.next(x, hertz, decay, top, stiffness)
            })
            .collect()
    }

    /// The frequency, in hertz, of the loudest peak within 40 cents of `near`: the Fourier
    /// transform of half a second, from a quarter of a second in, under a Hann window, searched
    /// a twentieth of a cent at a time.
    fn peak(samples: &[f32], near: f64) -> f64 {
        let piece = &samples[12_000..36_000];
        let size = |hertz: f64| -> f64 {
            let (mut re, mut im) = (0.0, 0.0);
            let n = piece.len() as f64;
            for (k, &s) in piece.iter().enumerate() {
                let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
                let w = std::f64::consts::TAU * hertz * k as f64 / f64::from(RATE);
                re += window * f64::from(s) * w.cos();
                im += window * f64::from(s) * w.sin();
            }
            re * re + im * im
        };
        // Coarse, then fine about the best.
        let search = |centre: f64, step: f64, steps: i32| {
            (-steps..=steps)
                .map(|s| centre * 2f64.powf(f64::from(s) * step / 1200.0))
                .max_by(|a, b| size(*a).total_cmp(&size(*b)))
                .unwrap()
        };
        let coarse = search(near, 1.0, 40);
        search(coarse, 0.05, 20)
    }

    fn cents(heard: f64, wanted: f64) -> f64 {
        1200.0 * (heard / wanted).log2()
    }

    #[test]
    fn it_plays_in_tune_high_and_low_bright_and_dark() {
        for hertz in [55.0f32, 220.0, 880.0, 2637.0] {
            for top in [0.05f32, 0.5, 4.0] {
                let played = pluck(hertz, 4.0, top, 0.0, 36_000);
                let off = cents(peak(&played, f64::from(hertz)), f64::from(hertz));
                assert!(off.abs() < 0.5, "{hertz} Hz, top {top}: {off} cents");
            }
        }
    }

    /// With no stiffness, the partials are whole multiples of the fundamental: a string's
    /// octaves are pure.
    #[test]
    fn its_partials_are_whole_multiples_without_stiffness() {
        for (hertz, top) in [(65.4f32, 0.3f32), (220.0, 0.5), (110.0, 4.0)] {
            let played = pluck(hertz, 6.0, top, 0.0, 36_000);
            let f1 = peak(&played, f64::from(hertz));
            for n in 2..=6 {
                let off = cents(peak(&played, f1 * f64::from(n)), f1 * f64::from(n));
                assert!(off.abs() < 0.5, "{hertz} Hz top {top}, partial {n}: {off} cents");
            }
        }
    }

    /// Stiff, the partials are where a stiff string's are, fundamental in tune.
    #[test]
    fn its_partials_stretch_as_a_stiff_strings_do() {
        for (hertz, stiffness) in [(65.4f32, 2e-4f32), (261.6, 4e-4), (1046.5, 3e-3)] {
            let played = pluck(hertz, 6.0, 1.0, stiffness, 36_000);
            let f1 = peak(&played, f64::from(hertz));
            assert!(cents(f1, f64::from(hertz)).abs() < 0.5, "{hertz} Hz fundamental");
            let b = f64::from(stiffness);
            let most = fitted_partial(f64::from(hertz), f64::from(RATE));
            for n in 2..=most.min(12) {
                let n = f64::from(n);
                let wanted = f1 * n * ((1.0 + b * n * n) / (1.0 + b)).sqrt();
                let off = cents(peak(&played, wanted), wanted);
                assert!(off.abs() < 2.5, "{hertz} Hz B {b}, partial {n}: {off} cents");
            }
        }
    }

    /// The level of `hertz` in dB over a tenth of a second from `from`, by one bin under a
    /// Hann window, which keeps a loud fundamental from leaking into a quiet partial's bin.
    fn level(played: &[f32], hertz: f64, from: usize) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, &s) in played[from..from + 4800].iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / 4800.0).cos();
            let w = std::f64::consts::TAU * hertz * n as f64 / f64::from(RATE);
            re += window * f64::from(s) * w.cos();
            im += window * f64::from(s) * w.sin();
        }
        10.0 * (re * re + im * im).log10()
    }

    #[test]
    fn its_fundamental_falls_60_db_in_its_decay() {
        let hertz = 220.0;
        for (decay, top, stiffness) in [(1.0f32, 1.0f32, 0.0f32), (2.0, 0.2, 0.0), (2.0, 0.5, 1e-3)] {
            let played = pluck(hertz, decay, top, stiffness, 120_000);
            let f1 = peak(&played, f64::from(hertz));
            let fall = level(&played, f1, 4800) - level(&played, f1, 4800 + 24_000);
            let expected = 60.0 * 0.5 / f64::from(decay);
            assert!((fall - expected).abs() < 1.0, "{fall} dB in half a second, not {expected}");
        }
    }

    /// Over a fifth of a second: the fundamental 3 dB, as its decay is 4 seconds; the partial
    /// at 4 kHz 30 dB, as the top decay is 0.4; and those between between.
    #[test]
    fn its_high_partials_fall_in_the_top_decay() {
        let played = pluck(125.0, 4.0, 0.4, 0.0, 120_000);
        let f1 = peak(&played, 125.0);
        let fall = |n: f64| level(&played, f1 * n, 4800) - level(&played, f1 * n, 4800 + 9600);
        assert!((fall(1.0) - 3.0).abs() < 1.0, "{}", fall(1.0));
        assert!((fall(32.0) - 30.0).abs() < 3.0, "{}", fall(32.0));
        assert!(fall(8.0) > fall(1.0) + 1.0 && fall(16.0) > fall(8.0), "{} {}", fall(8.0), fall(16.0));
    }

    /// Plucked, then damped at its middle from a second in: the fundamental, which moves fully
    /// there, falls in the damped decay, and the second partial, still there, in the decay.
    #[test]
    fn a_damper_quietens_each_partial_by_how_far_it_moves_there() {
        let hertz = 220.0f32;
        let mut string = KarplusStrong::with_line(20.0, RATE, KarplusStrong::longest_damped(20.0, RATE));
        let burst = (RATE / hertz) as usize;
        let played: Vec<f32> = (0..120_000)
            .map(|n| {
                let x = if n < burst { ((n * 7919 % 101) as f32 / 50.0) - 1.0 } else { 0.0 };
                if n < 48_000 {
                    string.next(x, hertz, 6.0, 2.0, 0.0)
                } else {
                    string.next_damped(x, hertz, 6.0, 2.0, 0.0, 0.1, 0.5)
                }
            })
            .collect();
        let f1 = peak(&played, f64::from(hertz));
        // Over a quarter of a second from 48 100 samples in: the fundamental 60 dB in 0.1
        // seconds would be 150 dB, which the floor of the measurement cuts short, so at least
        // 60; the second partial, with a decay of 6 seconds, 2.5 dB.
        let fall = |n: f64| level(&played, f1 * n, 48_100) - level(&played, f1 * n, 48_100 + 12_000);
        assert!(fall(1.0) > 60.0, "fundamental fell {} dB", fall(1.0));
        assert!((fall(2.0) - 2.5).abs() < 1.5, "second partial fell {} dB", fall(2.0));
        // Before the damper, the string is the string as it was, to the bit.
        let mut plain = KarplusStrong::new(20.0, RATE);
        for n in 0..48_000 {
            let x = if n < burst { ((n * 7919 % 101) as f32 / 50.0) - 1.0 } else { 0.0 };
            assert_eq!(plain.next(x, hertz, 6.0, 2.0, 0.0).to_bits(), played[n].to_bits(), "sample {n}");
        }
    }

    #[test]
    fn nothing_grows_however_long_the_decay_and_short_the_top() {
        for hertz in [30.0f32, 440.0, 4186.0] {
            let played = pluck(hertz, 1000.0, 0.001, 0.02, 480_000);
            let early = played[4800..9600].iter().fold(0.0f32, |m, s| m.max(s.abs()));
            let late = played[470_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(late.is_finite() && late <= early * 1.01, "{hertz} Hz: {early} then {late}");
        }
    }
}

#[cfg(test)]
mod survey {
    use super::*;

    #[test]
    #[ignore]
    fn print_partials() {
        const RATE: f32 = 48_000.0;
        for (hertz, b) in [(65.4f32, 2e-4f32), (261.6, 4e-4), (1046.5, 3e-3), (4186.0, 2e-2)] {
            let mut string = KarplusStrong::new(20.0, RATE);
            let burst = (RATE / hertz) as usize;
            let played: Vec<f32> = (0..96_000)
                .map(|n| {
                    let x = if n < burst { ((n * 7919 % 101) as f32 / 50.0) - 1.0 } else { 0.0 };
                    string.next(x, hertz, 6.0, 1.0, b)
                })
                .collect();
            let piece = &played[12_000..96_000];
            let size = |f: f64| {
                let (mut re, mut im) = (0.0, 0.0);
                let n = piece.len() as f64;
                for (k, &s) in piece.iter().enumerate() {
                    let w = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
                    let p = std::f64::consts::TAU * f * k as f64 / f64::from(RATE);
                    re += w * f64::from(s) * p.cos();
                    im += w * f64::from(s) * p.sin();
                }
                re * re + im * im
            };
            let find = |near: f64| {
                let mut best = near;
                for step in [2.0, 0.2, 0.02] {
                    let c = best;
                    best = (-30..=30)
                        .map(|s| c * 2f64.powf(f64::from(s) * step / 1200.0))
                        .max_by(|a, b| size(*a).total_cmp(&size(*b)))
                        .unwrap();
                }
                best
            };
            let f1 = find(f64::from(hertz));
            let bb = f64::from(b);
            let k = fitted_partial(f64::from(hertz), 48_000.0);
            let mut line = format!(
                "{hertz} Hz B {b} fitted {k} stages {} a {}: f1 {:+.2}c;",
                string.used,
                string.a,
                1200.0 * (f1 / f64::from(hertz)).log2()
            );
            for n in 2..=24 {
                let n = f64::from(n);
                let wanted = f1 * n * ((1.0 + bb * n * n) / (1.0 + bb)).sqrt();
                if wanted > 20_000.0 {
                    break;
                }
                let got = find(wanted);
                line += &format!(" {n}:{:+.2}", 1200.0 * (got / wanted).log2());
            }
            println!("{line}");
        }
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    /// The fit as first written, the oracle the fast one is held to: a ternary search of 40
    /// steps, two evaluations each, every partial's trigonometry done afresh in each.
    fn fit_by_ternary_search(hertz: f64, stiffness: f64, b: f64, trip: f64, rate: f64) -> (usize, f64) {
        let stages = ((trip / 3.0).floor() as usize).min(MOST_STAGES);
        if stages == 0 {
            return (0, 0.0);
        }
        let m = stages as f64;
        let top = fitted_partial(hertz, rate);
        let w1 = std::f64::consts::TAU / trip;
        let stretch = |n: f64| ((1.0 + stiffness * n * n) / (1.0 + stiffness)).sqrt();
        let line = |a: f64| trip - loss_delay(b, w1) - m * allpass_delay(a, w1);
        // The most negative a that leaves the line two samples, by bisection.
        let mut low = -0.999f64;
        if line(low) < 2.0 {
            let mut high = 0.0;
            for _ in 0..40 {
                let middle = 0.5 * (low + high);
                if line(middle) < 2.0 {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            low = high;
        }
        // The worst error, as a ratio of delays, over the partials fitted.
        let worst = |a: f64| {
            let d = line(a);
            (2..=top)
                .map(|n| {
                    let n = f64::from(n);
                    let w = std::f64::consts::TAU * n * stretch(n) / trip;
                    if w >= std::f64::consts::PI * 0.95 {
                        return 0.0;
                    }
                    let got = d + loss_delay(b, w) + m * allpass_delay(a, w);
                    (got * stretch(n) / trip).ln().abs()
                })
                .fold(0.0, f64::max)
        };
        // With no stiffness, the stages are used only where the loss filter alone would put a
        // partial half a cent out.
        let half_cent = 0.5 / 1200.0 * std::f64::consts::LN_2;
        if stiffness <= 0.0 && worst(0.0) < half_cent {
            return (0, 0.0);
        }
        let mut high = if stiffness <= 0.0 { 0.9f64 } else { 0.0 };
        for _ in 0..40 {
            let (one, two) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
            if worst(one) < worst(two) {
                high = two;
            } else {
                low = one;
            }
        }
        (stages, 0.5 * (low + high))
    }

    /// The worst error over the partials fitted, in cents, of a chain of `used` allpasses of
    /// coefficient `a` on a string of `trip` samples.
    fn worst_cents(stiffness: f64, b: f64, trip: f64, rate: f64, used: usize, a: f64) -> f64 {
        let hertz = rate / trip;
        let m = used as f64;
        let w1 = std::f64::consts::TAU / trip;
        let stretch = |n: f64| ((1.0 + stiffness * n * n) / (1.0 + stiffness)).sqrt();
        let d = trip - loss_delay(b, w1) - m * allpass_delay(a, w1);
        (2..=fitted_partial(hertz, rate))
            .map(|n| {
                let n = f64::from(n);
                let w = std::f64::consts::TAU * n * stretch(n) / trip;
                let got = d + loss_delay(b, w) + m * allpass_delay(a, w);
                1200.0 * (got * stretch(n) / trip).log2().abs()
            })
            .fold(0.0, f64::max)
    }

    /// The piano's string at a key: its stiffness, decay, and top decay as the patch's functions
    /// of the key have them, and the loss filter's b for them.
    fn piano_string(key: u8, rate: f64) -> (f64, f64, f64) {
        let hertz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
        let trip = rate / hertz;
        let x = (f64::from(key) - 21.0) / 87.0;
        let stiffness = 0.0001 * 100f64.powf(x);
        let (decay, top) = (12.0 * 0.1f64.powf(x), 1.5 * 0.2f64.powf(x));
        let w1 = std::f64::consts::TAU / trip;
        let top_hertz = TOP_HERTZ.max(2.0 * hertz).min(0.45 * rate);
        let w_top = std::f64::consts::TAU * top_hertz / rate;
        let (_, b, _) = KarplusStrong::loss(trip, w1, w_top, decay, top, rate);
        (hertz, stiffness, b)
    }

    /// The golden-section fit lands where the ternary search did, to a ten-thousandth of a,
    /// over the piano's keys; and an outer string of a unison 2.5 cents off, given the middle
    /// string's fit, is within six tenths of a cent of its own, measured at 0.06 to 0.47 over
    /// the keys, the most at C5.
    #[test]
    fn the_fit_lands_where_the_ternary_search_did_and_a_unison_may_share_it() {
        let rate = 48_000.0;
        for key in [21u8, 33, 48, 60, 72, 84, 96, 108] {
            let (hertz, stiffness, b) = piano_string(key, rate);
            let trip = rate / hertz;
            let (used, a) = KarplusStrong::fit(hertz, stiffness, b, trip, rate);
            let (used_t, a_t) = fit_by_ternary_search(hertz, stiffness, b, trip, rate);
            assert_eq!(used, used_t, "key {key}");
            let own = worst_cents(stiffness, b, trip, rate, used, a);
            let by_ternary = worst_cents(stiffness, b, trip, rate, used_t, a_t);
            assert!((a - a_t).abs() < 1e-4, "key {key}: a {a} against {a_t}");
            assert!(own < by_ternary + 0.01, "key {key}: {own} cents against {by_ternary}");
            // The outer string of the unison, with the middle's fit.
            let off = hertz * 2f64.powf(0.025 / 12.0);
            let trip_off = rate / off;
            let (used_off, a_off) = KarplusStrong::fit(off, stiffness, b, trip_off, rate);
            let own_off = worst_cents(stiffness, b, trip_off, rate, used_off, a_off);
            let shared = worst_cents(stiffness, b, trip_off, rate, used, a);
            assert!(shared < own_off + 0.6, "key {key}: shared {shared} cents against own {own_off}");
            println!(
                "key {key}: {used} stages, a {a:.6} (ternary {a_t:.6}), worst {own:.2} cents (ternary {by_ternary:.2}); outer string shared {shared:.2} against own {own_off:.2}"
            );
        }
    }

    /// A unison wider than a fit holds: the strings within ten cents of the first take its fit,
    /// those further off fit their own once, and no string fits again while the pitch holds,
    /// where the furthest used to take the first's fit back and fit again every sample.
    #[test]
    fn a_wide_unison_fits_each_string_once() {
        let rate = 48_000.0;
        let hertz = 220.0f32;
        let cents = [-15.0f32, -12.5, 0.0, 15.0];
        let mut strings: Vec<KarplusStrong> = cents.iter().map(|_| KarplusStrong::new(20.0, rate)).collect();
        let mut fits = vec![Vec::new(); cents.len()];
        for t in 0..2000 {
            let x = if t < 50 { 0.5 } else { 0.0 };
            let mut read = [0.0f32; 4];
            let (first, others) = strings.split_first_mut().unwrap();
            read[0] = first.read_tuned(hertz * 2f32.powf(cents[0] / 1200.0), 4.0, 1.0, 0.001, None);
            // Each fit a string holds, as it changes, both after the offer and after tuning, so
            // that a fit taken and refitted within the sample is counted.
            let mut note = |k: usize, string: &KarplusStrong| {
                let now = string.fitted.map(f32::to_bits);
                if fits[k].last() != Some(&now) {
                    fits[k].push(now);
                }
            };
            note(0, first);
            for (k, string) in others.iter_mut().enumerate() {
                string.adopt_fit(first);
                if t > 0 {
                    note(k + 1, string);
                }
                read[k + 1] = string.read_tuned(hertz * 2f32.powf(cents[k + 1] / 1200.0), 4.0, 1.0, 0.001, None);
                note(k + 1, string);
            }
            KarplusStrong::rest_many(&mut strings, x, &mut read);
        }
        for (k, fit) in fits.iter().enumerate() {
            assert_eq!(fit.len(), 1, "string {k}, {} cents: fitted {} times", cents[k], fit.len());
        }
        assert_eq!(fits[1], fits[0], "the string 2.5 cents from the first takes its fit");
        for k in [2, 3] {
            let own = hertz * 2f32.powf(cents[k] / 1200.0);
            let fitted = f32::from_bits(fits[k][0][0]);
            assert!((fitted / own - 1.0).abs() < 1e-4, "string {k} fitted at {fitted} Hz for {own}");
        }
    }

    /// The worst error in cents over the partials fitted, for a chain whose delay at w is
    /// `chain(w)`, the line taking up the rest at the fundamental.
    fn worst_cents_of(stiffness: f64, b: f64, trip: f64, rate: f64, chain: &dyn Fn(f64) -> f64) -> f64 {
        let hertz = rate / trip;
        let w1 = std::f64::consts::TAU / trip;
        let stretch = |n: f64| ((1.0 + stiffness * n * n) / (1.0 + stiffness)).sqrt();
        let d = trip - loss_delay(b, w1) - chain(w1);
        (2..=fitted_partial(hertz, rate))
            .map(|n| {
                let n = f64::from(n);
                let w = std::f64::consts::TAU * n * stretch(n) / trip;
                if w >= std::f64::consts::PI * 0.95 {
                    return 0.0;
                }
                let got = d + loss_delay(b, w) + chain(w);
                1200.0 * (got * stretch(n) / trip).log2().abs()
            })
            .fold(0.0, f64::max)
    }

    fn golden(mut low: f64, mut high: f64, steps: usize, f: &dyn Fn(f64) -> f64) -> f64 {
        const G: f64 = 0.618_033_988_749_895;
        let (mut one, mut two) = (high - G * (high - low), low + G * (high - low));
        let (mut f1, mut f2) = (f(one), f(two));
        for _ in 0..steps {
            if f1 < f2 {
                high = two;
                (two, f2) = (one, f1);
                one = high - G * (high - low);
                f1 = f(one);
            } else {
                low = one;
                (one, f1) = (two, f2);
                two = low + G * (high - low);
                f2 = f(two);
            }
        }
        0.5 * (low + high)
    }

    /// A survey, not a test: the worst error over the piano's keys for chains of so many
    /// identical stages, and for chains of two groups of stages with a coefficient each.
    /// `cargo test -p calmsynth-dsp survey_stages -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn survey_stages() {
        let rate = 48_000.0;
        println!("key  trip  B        | identical stages: 2, 4, 8, 16, 32 (cents) | two groups: 2, 4, 8 (cents)");
        for key in [21u8, 27, 33, 39, 45, 51, 57, 63, 69, 75, 81, 87, 93, 99, 105] {
            let (hertz, stiffness, b) = piano_string(key, rate);
            let trip = rate / hertz;
            let most = ((trip / 3.0).floor() as usize).min(MOST_STAGES);
            let mut line = format!("{key:3}  {trip:6.1}  {stiffness:.5} |");
            for m in [2usize, 4, 8, 16, 32] {
                if m > most {
                    line += "      -";
                    continue;
                }
                let mf = m as f64;
                let worst = |a: f64| worst_cents_of(stiffness, b, trip, rate, &|w| mf * allpass_delay(a, w));
                let a = golden(-0.999, 0.0, 40, &worst);
                line += &format!(" {:6.2}", worst(a));
            }
            line += " |";
            for m in [2usize, 4, 8] {
                if m > most {
                    line += "      -";
                    continue;
                }
                let half = (m / 2) as f64;
                let worst2 = |a1: f64, a2: f64| {
                    worst_cents_of(stiffness, b, trip, rate, &|w| half * (allpass_delay(a1, w) + allpass_delay(a2, w)))
                };
                // A grid, then coordinate descent by golden sections.
                let (mut best, mut best_at) = (f64::INFINITY, (0.0, 0.0));
                for i in 0..40 {
                    for j in 0..=i {
                        let (a1, a2) = (-0.999 + 0.999 * f64::from(i) / 40.0, -0.999 + 0.999 * f64::from(j) / 40.0);
                        let e = worst2(a1, a2);
                        if e < best {
                            (best, best_at) = (e, (a1, a2));
                        }
                    }
                }
                let (mut a1, mut a2) = best_at;
                for _ in 0..4 {
                    a1 = golden((a1 - 0.05).max(-0.999), (a1 + 0.05).min(0.0), 30, &|x| worst2(x, a2));
                    a2 = golden((a2 - 0.05).max(-0.999), (a2 + 0.05).min(0.0), 30, &|x| worst2(a1, x));
                }
                line += &format!(" {:6.2}", worst2(a1, a2));
            }
            println!("{line}");
        }
    }
}
