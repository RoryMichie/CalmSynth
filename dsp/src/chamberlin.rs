//! Hal Chamberlin's state-variable filter, as Serum runs its own (serum-notes/serum-filter.md): the
//! sound through a cubic soft clip, then the filter at four steps a sample, its band's integrator
//! saturating, brought back to the rate. With low l, band b, a frequency coefficient f, and a
//! damping q (one over the pole's Q), each step of an input x is
//!
//! ```text
//! l = l + f b
//! h = x - q b - l
//! b = b + clamp(f h, -5/6, 5/6)
//! b = b - (f / 2) b^3
//! ```
//!
//! Small sounds meet the textbook filter, f = 2 sin(pi cutoff / (4 rate)); a resonance ringing loud
//! is held back by the clamp and the cubic, so that at no damping at all it rings on and on at a
//! level of its own rather than without end. The band is not brought to 0 dB: at the centre it is
//! the input times the Q, as Chamberlin's is, and so is the peak, the input plus (1 - q) b.

/// Which of its responses the filter gives: what Serum's types take from the same steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChamberlinResponse {
    LowPass,
    BandPass,
    HighPass,
    /// The input less q b: the low and high passes together.
    Notch,
    /// The input plus (1 - q) b: the input with the band pass at its Q added.
    Peak,
    /// Serum's 6 dB low pass: a one-pole on the same frequency coefficient, its first step of a
    /// pair driven by the input before and its second by the input now, which no Q touches.
    LowPass6,
    /// The input now less that one-pole's low.
    HighPass6,
    /// Serum's blends, three of the stage's outputs crossfaded by the morph: low, band, high.
    LowBandHigh,
    /// Low, peak, high.
    LowPeakHigh,
    /// Low, notch, high.
    LowNotchHigh,
    /// Band, peak, notch.
    BandPeakNotch,
    /// Serum's Add Bass: the stage's first step of a pair driven by the input and its second by
    /// sin(pi input), its low brought back to the rate and taken from the input times the
    /// morph, at half.
    AddBass,
    /// Serum's EQ types: the input plus the amount times the stage's low, its band, or its high,
    /// or the one-pole's low or high.
    LowShelf,
    Bell,
    HighShelf,
    LowShelf6,
    HighShelf6,
}

impl ChamberlinResponse {
    /// Whether it is the one-pole, which has no resonance.
    pub fn one_pole(self) -> bool {
        matches!(
            self,
            ChamberlinResponse::LowPass6
                | ChamberlinResponse::HighPass6
                | ChamberlinResponse::LowShelf6
                | ChamberlinResponse::HighShelf6
        )
    }

    /// Whether it is one of Serum's EQ types, which add the amount times a word to the input.
    pub fn shelf(self) -> bool {
        matches!(
            self,
            ChamberlinResponse::LowShelf
                | ChamberlinResponse::Bell
                | ChamberlinResponse::HighShelf
                | ChamberlinResponse::LowShelf6
                | ChamberlinResponse::HighShelf6
        )
    }

    /// Whether it is one of Serum's blends, which the morph moves.
    pub fn blend(self) -> bool {
        matches!(
            self,
            ChamberlinResponse::LowBandHigh
                | ChamberlinResponse::LowPeakHigh
                | ChamberlinResponse::LowNotchHigh
                | ChamberlinResponse::BandPeakNotch
        )
    }
}

/// A blend's weights at a morph from 0 to 1, as Serum sets them from Var: m = 2 morph, the first
/// output 1 - m down to nothing at a half, the second rising to full at a half and falling to
/// nothing at full, the third rising from a half.
pub fn blend_weights(morph: f32) -> [f32; 3] {
    let m = 2.0 * morph.clamp(0.0, 1.0);
    [(1.0 - m).max(0.0), if m < 1.0 { m } else { 2.0 - m }, (m - 1.0).max(0.0)]
}

/// How far a blend's weights glide toward the morph's a voice sample at Serum's 88.2 kHz.
const BLEND_GLIDE: f32 = 0.000_356_197_36;

/// The least Q either way, Chamberlin's damping of 2, two equal real poles, nearer nothing than
/// which the filter at four steps a sample is not sure to be stable near the top of the range. A Q
/// is one over the damping, so a negative Q is a damping below nothing: the filter rings up of
/// itself until the saturation holds it, at a level of its own, as Serum's does at full resonance,
/// its damping -0.00002 (a Q of -49,200). A Q of 0 is no damping at all.
pub const LEAST_Q: f32 = 0.5;

/// The steps a sample: Serum runs its voices at twice the rate and its filter twice a sample there.
pub const STEPS: usize = 4;

/// The most a band moves in a step.
const MOST_STEP: f32 = 5.0 / 6.0;

/// Serum's soft clip: held to 1.5 either way, then s - (4 / 27) s^3, which leaves small sounds as
/// they are and meets 1 with a flat top at 1.5.
#[inline(always)]
pub fn soft_clip(x: f32) -> f32 {
    let s = x.clamp(-1.5, 1.5);
    s - (4.0 / 27.0) * s * s * s
}

/// 2 sin(x) for x from 0 to 0.38, by its Taylor series to the fifth power: within 2e-7.
#[inline(always)]
fn twice_sin(x: f32) -> f32 {
    let x2 = x * x;
    2.0 * x * (1.0 - x2 * (1.0 / 6.0 - x2 * (1.0 / 120.0)))
}

/// One channel's filter: its low and band, the output its last step gave, and the input before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Chamberlin {
    low: f32,
    band: f32,
    last: f32,
    previous: f32,
    /// A blend's weights, gliding toward the morph's, and whether they have been set.
    weights: [f32; 3],
    weighed: bool,
    /// The last step's low, band, high, and notch, which a blend weighs afresh.
    words: [f32; 4],
}

impl Chamberlin {
    pub fn new() -> Self {
        Self::default()
    }

    /// One step of `x`, giving the response's output after it.
    #[inline(always)]
    fn step(&mut self, response: ChamberlinResponse, x: f32, f: f32, q: f32) -> f32 {
        let notch = x - q * self.band;
        self.low += f * self.band;
        let high = notch - self.low;
        let band = self.band + (f * high).clamp(-MOST_STEP, MOST_STEP);
        self.band = band - 0.5 * f * band * band * band;
        self.words = [self.low, self.band, high, notch];
        self.pick(response)
    }

    /// The response's output of the last step's words, a blend's by its weights now.
    #[inline(always)]
    fn pick(&self, response: ChamberlinResponse) -> f32 {
        let [low, band, high, notch] = self.words;
        let peak = band + notch;
        let [a, b, c] = self.weights;
        match response {
            ChamberlinResponse::LowPass => low,
            ChamberlinResponse::BandPass => band,
            ChamberlinResponse::HighPass => high,
            ChamberlinResponse::Notch => notch,
            ChamberlinResponse::Peak => peak,
            ChamberlinResponse::LowBandHigh => a * low + b * band + c * high,
            ChamberlinResponse::LowPeakHigh => a * low + b * peak + c * high,
            ChamberlinResponse::LowNotchHigh => a * low + b * notch + c * high,
            ChamberlinResponse::BandPeakNotch => a * band + b * peak + c * notch,
            ChamberlinResponse::AddBass | ChamberlinResponse::LowShelf => low,
            ChamberlinResponse::Bell => band,
            ChamberlinResponse::HighShelf => high,
            ChamberlinResponse::LowPass6
            | ChamberlinResponse::HighPass6
            | ChamberlinResponse::LowShelf6
            | ChamberlinResponse::HighShelf6 => unreachable!(),
        }
    }

    /// One step of the one-pole, driven by `driving`, giving its low or `x` less it.
    #[inline(always)]
    fn pole(&mut self, response: ChamberlinResponse, driving: f32, x: f32, f: f32) -> f32 {
        self.low += f * (driving - self.low);
        if matches!(response, ChamberlinResponse::LowPass6 | ChamberlinResponse::LowShelf6) {
            self.low
        } else {
            x - self.low
        }
    }

    /// Filters `input` into `output`, a sample at a time: each sample times `drive`, through the
    /// soft clip, times `level`, into the filter at the cutoff in hertz times `scale` and the Q,
    /// held [`LEAST_Q`] or more from nothing either way, or nothing. `period` is one over the sample rate. Of the four
    /// steps' outputs, each pair is brought to one as Serum brings its two to its rate, a quarter
    /// of the output before, half the first, and a quarter the second, and the two pairs are
    /// averaged. The cutoff is held to 0.48 of the rate.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        response: ChamberlinResponse,
        input: &[f32],
        cutoff: &[f32],
        scale: f32,
        q: &[f32],
        drive: &[f32],
        level: &[f32],
        morph: &[f32],
        amount: &[f32],
        period: f32,
        output: &mut [f32],
    ) {
        // A blend's weights glide as Serum's do, by its share a voice sample at 88.2 kHz, here a
        // pair of steps.
        let glide = 1.0 - (1.0 - BLEND_GLIDE).powf(88_200.0 * period / (STEPS / 2) as f32);
        let samples =
            input.iter().zip(cutoff).zip(q).zip(drive).zip(level).zip(morph).zip(amount).zip(output.iter_mut());
        for (((((((&x, &hertz), &q), &drive), &level), &morph), &amount), out) in samples {
            if response.blend() {
                let target = blend_weights(morph);
                if !self.weighed {
                    self.weights = target;
                    self.weighed = true;
                }
            }
            let along = (hertz * scale * period).clamp(0.0, 0.48);
            let f = twice_sin(std::f32::consts::PI * along / STEPS as f32);
            let q = if q == 0.0 { 0.0 } else { 1.0 / q.abs().max(LEAST_Q).copysign(q) };
            let x = soft_clip(x * drive) * level;
            let mut sum = 0.0;
            for _ in 0..STEPS / 2 {
                // The weights move once a pair, as Serum's do once a voice sample, before it;
                // the output before is the weighted words of the step before, as Serum's is.
                let before = if response.blend() {
                    let target = blend_weights(morph);
                    for (w, t) in self.weights.iter_mut().zip(target) {
                        *w += glide * (t - *w);
                    }
                    self.pick(response)
                } else {
                    self.last
                };
                let (first, second) = if response.one_pole() {
                    let first = self.pole(response, self.previous, x, f);
                    (first, self.pole(response, x, x, f))
                } else if response == ChamberlinResponse::AddBass {
                    let first = self.step(response, x, f, q);
                    (first, self.step(response, libm::sinf(std::f32::consts::PI * x), f, q))
                } else {
                    let first = self.step(response, x, f, q);
                    (first, self.step(response, x, f, q))
                };
                self.previous = x;
                let low = 0.25 * before + 0.5 * first + 0.25 * second;
                sum += if response == ChamberlinResponse::AddBass {
                    0.5 * (morph * x - low)
                } else if response.shelf() {
                    x + amount * low
                } else {
                    low
                };
                self.last = second;
            }
            *out = sum / (STEPS / 2) as f32;
        }
    }
}

/// Serum's Ring Mod's oscillator: the filter's stage at a damping of -0.1 with nothing coming in,
/// ringing up of itself until its saturation holds it, a sine at the cutoff, its low taken.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ringing(Chamberlin);

impl Ringing {
    /// Serum's damping: the ring grows a little each cycle until the band's cubic holds it.
    pub const DAMPING: f32 = -0.1;

    pub fn new() -> Self {
        Self::default()
    }

    /// The ring at `cutoff` hertz times `scale`, a sample at a time into `output`, brought back
    /// to the rate as the filter's responses are. It starts struck, so that it is ringing at
    /// once, as Serum's has rung since the voice was first played.
    pub fn run(&mut self, cutoff: &[f32], scale: f32, period: f32, output: &mut [f32]) {
        let f = &mut self.0;
        if f.low == 0.0 && f.band == 0.0 {
            f.band = 1.0;
        }
        for (&hertz, out) in cutoff.iter().zip(output.iter_mut()) {
            let along = (hertz * scale * period).clamp(0.0, 0.48);
            let coefficient = twice_sin(std::f32::consts::PI * along / STEPS as f32);
            let mut sum = 0.0;
            for _ in 0..STEPS / 2 {
                let before = f.last;
                let first = f.step(ChamberlinResponse::LowPass, 0.0, coefficient, Self::DAMPING);
                let second = f.step(ChamberlinResponse::LowPass, 0.0, coefficient, Self::DAMPING);
                sum += 0.25 * before + 0.5 * first + 0.25 * second;
                f.last = second;
            }
            *out = sum / (STEPS / 2) as f32;
        }
    }
}

/// Serum's French LP (serum-notes/serum-filter.md, section 4): the filter's stage, its low brought
/// back to the rate, held by the soft clip and fed back to the input through two lines a little under half and a third of the cutoff's period long, each
/// read through a one-pole on the stage's frequency and a tracker of its offset, times the
/// feedback, max(0.2, Var). Serum's loop runs a second stage after the first and adds it in,
/// but its setter leaves that stage's frequency at nothing, so it adds nothing, and is left out.
/// Once a voice sample at Serum's twice the rate, so twice a sample here, the two averaged.
pub struct LoopedLowPass {
    first: Chamberlin,
    lines: Vec<f32>,
    place: usize,
    lows: [f32; 2],
    offsets: [f32; 2],
    back: f32,
}

/// Each of the loop's lines, Serum's 8192 samples at its doubled rate.
const LOOP_LINE: usize = 8192;

impl Default for LoopedLowPass {
    fn default() -> Self {
        Self {
            first: Chamberlin::new(),
            lines: vec![0.0; 2 * LOOP_LINE],
            place: 0,
            lows: [0.0; 2],
            offsets: [0.0; 2],
            back: 0.0,
        }
    }
}

/// The soft clip with no drive, held to 1.5 either way first, as Serum's second clip is.
#[inline(always)]
fn clip(x: f32) -> f32 {
    soft_clip(x)
}

impl LoopedLowPass {
    pub fn new() -> Self {
        Self::default()
    }

    /// The bytes [`LoopedLowPass::new`] takes.
    pub fn bytes() -> usize {
        2 * LOOP_LINE * size_of::<f32>()
    }

    /// Forgets everything heard, as [`LoopedLowPass::new`] made it, without allocating.
    pub fn clear(&mut self) {
        self.first = Chamberlin::new();
        self.lines.fill(0.0);
        self.place = 0;
        self.lows = [0.0; 2];
        self.offsets = [0.0; 2];
        self.back = 0.0;
    }

    /// Filters `input` into `output`: each sample through the drive and clip, plus the loop's
    /// return times `feedback`, through the drive and clip again, into the stage at the cutoff in
    /// hertz times `scale` and the Q; out a quarter of its low, held to 1, times `wet`,
    /// and `dry` times the clipped sound.
    #[allow(clippy::too_many_arguments)]
    pub fn run(
        &mut self,
        input: &[f32],
        cutoff: &[f32],
        scale: f32,
        q: &[f32],
        drive: &[f32],
        feedback: &[f32],
        dry: &[f32],
        wet: &[f32],
        period: f32,
        output: &mut [f32],
    ) {
        let samples = input.iter().zip(cutoff).zip(q).zip(drive).zip(feedback).zip(dry).zip(wet).zip(output.iter_mut());
        for (((((((&raw, &hertz), &q), &drive), &feedback), &dry), &wet), out) in samples {
            let hertz = hertz * scale;
            let along = (hertz * period).clamp(0.0, 0.48);
            let f = twice_sin(std::f32::consts::PI * along / STEPS as f32);
            let q = if q == 0.0 { 0.0 } else { 1.0 / q.abs().max(LEAST_Q).copysign(q) };
            // The loop's lengths in voice samples at the doubled rate: the comb's period,
            // 2 rate / cutoff + 1, times Serum's shares, rounded.
            let whole = 2.0 / (hertz.max(1.0) * period) + 1.0;
            let lengths = [0.403_483 * whole, 0.320_029 * whole].map(|d| ((d + 0.5) as usize).clamp(1, LOOP_LINE - 1));
            let g = feedback.max(0.2);
            let x = soft_clip(raw * drive);
            let mut heard = 0.0;
            for _ in 0..2 {
                self.place = (self.place + 1) & (LOOP_LINE - 1);
                let u = soft_clip((g * self.back + x) * drive);
                let before = self.first.low;
                let a = self.first.step(ChamberlinResponse::LowPass, u, f, q);
                let b = self.first.step(ChamberlinResponse::LowPass, u, f, q);
                let sum = 0.25 * before + 0.5 * a + 0.25 * b;
                // Through the two lines, each read through a one-pole and an offset tracker.
                let mut v = clip(sum);
                for k in 0..2 {
                    let line = &mut self.lines[k * LOOP_LINE..(k + 1) * LOOP_LINE];
                    let read = line[(self.place + LOOP_LINE - lengths[k]) & (LOOP_LINE - 1)];
                    self.lows[k] += (read - self.lows[k]) * f;
                    self.offsets[k] += (self.lows[k] - self.offsets[k]) * 0.01;
                    line[self.place] = v;
                    v = self.lows[k] - self.offsets[k];
                }
                self.back = v;
                heard += (0.25 * wet * sum).clamp(-1.0, 1.0) + dry * x;
            }
            *out = 0.5 * heard;
        }
    }
}

/// Serum's Dist.Comb types (serum-notes/serum-filter.md, section 4): the sound plus the comb's last
/// output times the feedback, held to 1, into two lines a period of the comb's frequency long,
/// nested as allpasses (Dist.Comb 1) or in a row each read through a one-pole and an offset
/// tracker (Dist.Comb 2); what comes back driven 32 times the feedback into a hard clip, its
/// offset taken away by a 4 Hz tracker, times a gate that is 0.125 while sound comes in, into
/// the filter's stage, its low or band out. Once a voice sample at Serum's twice the rate, so
/// twice a sample here, the two averaged.
pub struct DistortedComb {
    stage: Chamberlin,
    lines: Vec<f32>,
    length: usize,
    place: usize,
    lows: [f32; 2],
    offsets: [f32; 2],
    blocker: f32,
    level: f32,
    back: f32,
}

/// What a distorted comb is given for a sample.
#[derive(Clone, Copy, Debug)]
pub struct DistortedCombSettings {
    /// The stage's cutoff, hertz.
    pub cutoff: f32,
    pub q: f32,
    /// The comb's frequency, hertz.
    pub frequency: f32,
    /// The lines' allpass gain.
    pub gain: f32,
    /// How much of the comb comes back, and how hard it is driven.
    pub feedback: f32,
    /// Dist.Comb 2's lines' one-pole coefficient, 0 to 1.
    pub damping: f32,
    pub dry: f32,
    pub wet: f32,
}

/// Which lines, and which word of the stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DistortedCombForm {
    /// The lines in a row through one-poles, Dist.Comb 2; nested, Dist.Comb 1, where false.
    pub filtered: bool,
    /// The stage's band, the BP types; its low where false.
    pub band: bool,
}

impl DistortedComb {
    fn length(sample_rate: f64) -> usize {
        // The longest period at the doubled rate, down to 5 Hz.
        ((4.0 * sample_rate / 5.0) as usize + 4).next_power_of_two()
    }

    /// The bytes [`DistortedComb::new`] takes at `sample_rate`.
    pub fn bytes(sample_rate: f64) -> usize {
        2 * Self::length(sample_rate) * size_of::<f32>()
    }

    pub fn new(sample_rate: f64) -> Self {
        let length = Self::length(sample_rate);
        Self {
            stage: Chamberlin::new(),
            lines: vec![0.0; 2 * length],
            length,
            place: 0,
            lows: [0.0; 2],
            offsets: [0.0; 2],
            blocker: 0.0,
            level: 0.0,
            back: 0.0,
        }
    }

    /// Forgets everything heard, as [`DistortedComb::new`] made it, without allocating.
    pub fn clear(&mut self) {
        self.stage = Chamberlin::new();
        self.lines.fill(0.0);
        self.place = 0;
        self.lows = [0.0; 2];
        self.offsets = [0.0; 2];
        self.blocker = 0.0;
        self.level = 0.0;
        self.back = 0.0;
    }

    /// The comb's sound of a sample `x`, at `period` one over the sample rate.
    pub fn next(&mut self, x: f32, s: &DistortedCombSettings, form: DistortedCombForm, period: f32) -> f32 {
        let along = (s.cutoff * period).clamp(0.0, 0.48);
        let f = twice_sin(std::f32::consts::PI * along / STEPS as f32);
        let q = if s.q == 0.0 { 0.0 } else { 1.0 / s.q.abs().max(LEAST_Q).copysign(s.q) };
        let mask = self.length - 1;
        // The comb's period in voice samples at the doubled rate, as the comb types', rounded.
        let back = ((2.0 / (s.frequency.max(5.0) * period) + 1.0 + 0.5) as usize).clamp(1, mask);
        let k = s.feedback;
        let g = s.gain.clamp(-0.999, 0.999);
        let c = s.damping.clamp(0.0, 1.0);
        // The offset's tracker, 4 Hz at the doubled rate.
        let blocking = 1.0 - libm::expf(-8.0 * std::f32::consts::PI * period * 0.5);
        let mut heard = 0.0;
        for _ in 0..2 {
            let u = ((k * self.back).clamp(-1.0, 1.0) + x).clamp(-1.0, 1.0);
            self.place = (self.place + 1) & mask;
            let n = self.place;
            let from = (n + self.length - back) & mask;
            let (a, b) = self.lines.split_at_mut(self.length);
            let z = if form.filtered {
                let mut v = u;
                for (k_line, line) in [&mut *a, &mut *b].into_iter().enumerate() {
                    let read = line[from];
                    self.lows[k_line] += (read - self.lows[k_line]) * c;
                    self.offsets[k_line] += (self.lows[k_line] - self.offsets[k_line]) * 0.01;
                    let out = self.lows[k_line] - self.offsets[k_line] - g * v;
                    line[n] = g * out + v;
                    v = out;
                }
                v
            } else {
                let t = g * a[from] + u;
                let v = b[from] - g * t;
                b[n] = g * v + t;
                let out = v - g * u;
                a[n] = out;
                out
            };
            let driven = (32.0 * k * z).clamp(-1.0, 1.0);
            let high = driven - self.blocker;
            self.blocker += high * blocking;
            // The gate: a leaky level of the sound coming in.
            self.level = (self.level + x).abs() * 0.5;
            let gate = if self.level > 1.584_89e-5 { 0.125 } else { self.level / 1.584_89e-5 * 0.12 + 0.005 };
            self.back = gate * high;
            let response = if form.band { ChamberlinResponse::BandPass } else { ChamberlinResponse::LowPass };
            let before = if form.band { self.stage.band } else { self.stage.low };
            let first = self.stage.step(response, self.back, f, q);
            let second = self.stage.step(response, self.back, f, q);
            let sum = 0.25 * before + 0.5 * first + 0.25 * second;
            heard += (s.wet * sum).clamp(-1.0, 1.0) + s.dry * x;
        }
        0.5 * heard
    }
}

/// Serum's Scream types (serum-notes/serum-filter.md, section 4): half the sound plus the loop's
/// last output times the feedback, held to 1, through a second-order allpass, driven ten times
/// the feedback into a hard clip, its offset taken away by a 4 Hz tracker, times a gate that is
/// 0.13 while sound comes in, into the filter's stage, its low or band out. Once a voice sample
/// at Serum's twice the rate, so twice a sample here, the two averaged.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scream {
    stage: Chamberlin,
    inputs: [f32; 2],
    outputs: [f32; 2],
    blocker: f32,
    level: f32,
    back: f32,
}

/// What a scream is given for a sample.
#[derive(Clone, Copy, Debug)]
pub struct ScreamSettings {
    /// The stage's cutoff, hertz.
    pub cutoff: f32,
    pub q: f32,
    /// The allpass's frequency, hertz.
    pub frequency: f32,
    pub feedback: f32,
    pub dry: f32,
    pub wet: f32,
}

impl Scream {
    pub fn new() -> Self {
        Self::default()
    }

    /// The scream's sound of a sample `x`; its stage's band where `band`, its low otherwise.
    pub fn next(&mut self, x: f32, s: &ScreamSettings, band: bool, period: f32) -> f32 {
        let along = (s.cutoff * period).clamp(0.0, 0.48);
        let f = twice_sin(std::f32::consts::PI * along / STEPS as f32);
        let q = if s.q == 0.0 { 0.0 } else { 1.0 / s.q.abs().max(LEAST_Q).copysign(s.q) };
        // RBJ's allpass at Q one half, at the doubled rate: alpha = sin w.
        let w = (std::f32::consts::TAU * s.frequency * period * 0.5).clamp(0.0, 1.5);
        let (alpha, cosine) = (libm::sinf(w), libm::cosf(w));
        let (b0, b1) = ((1.0 - alpha) / (1.0 + alpha), -2.0 * cosine / (1.0 + alpha));
        let k = s.feedback;
        let blocking = 1.0 - libm::expf(-8.0 * std::f32::consts::PI * period * 0.5);
        let x = 0.5 * x;
        let mut heard = 0.0;
        for _ in 0..2 {
            let u = ((k * self.back).clamp(-1.0, 1.0) + x).clamp(-1.0, 1.0);
            let [u1, u2] = self.inputs;
            let [y1, y2] = self.outputs;
            let y = b0 * u + b1 * u1 + u2 - b1 * y1 - b0 * y2;
            self.inputs = [u, u1];
            self.outputs = [y, y1];
            let driven = (10.0 * k * y).clamp(-1.0, 1.0);
            let high = driven - self.blocker;
            self.blocker += high * blocking;
            self.level = 0.95 * self.level + (0.05 * x).abs();
            let gate = if self.level > 0.001 { 0.13 } else { self.level / 0.001 * 0.05 + 0.08 };
            self.back = gate * high;
            let response = if band { ChamberlinResponse::BandPass } else { ChamberlinResponse::LowPass };
            let before = if band { self.stage.band } else { self.stage.low };
            let first = self.stage.step(response, self.back, f, q);
            let second = self.stage.step(response, self.back, f, q);
            let sum = 0.25 * before + 0.5 * first + 0.25 * second;
            heard += (s.wet * sum).clamp(-1.0, 1.0) + 2.0 * s.dry * x;
        }
        0.5 * heard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(response: ChamberlinResponse, input: &[f32], hertz: f32, q: f32, drive: f32) -> Vec<f32> {
        let n = input.len();
        let mut out = vec![0.0; n];
        Chamberlin::new().run(
            response,
            input,
            &vec![hertz; n],
            1.0,
            &vec![q; n],
            &vec![drive; n],
            &vec![1.0; n],
            &vec![0.5; n],
            &vec![0.0; n],
            1.0 / 48_000.0,
            &mut out,
        );
        out
    }

    fn sine(hertz: f32, amplitude: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| amplitude * (std::f32::consts::TAU * hertz * i as f32 / 48_000.0).sin()).collect()
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    fn morphed(response: ChamberlinResponse, input: &[f32], morph: f32) -> Vec<f32> {
        morphed_at(response, input, morph, 900.0)
    }

    fn morphed_at(response: ChamberlinResponse, input: &[f32], morph: f32, hertz: f32) -> Vec<f32> {
        let n = input.len();
        let mut out = vec![0.0; n];
        Chamberlin::new().run(
            response,
            input,
            &vec![hertz; n],
            1.0,
            &vec![3.0; n],
            &vec![1.0; n],
            &vec![1.0; n],
            &vec![morph; n],
            &vec![0.0; n],
            1.0 / 48_000.0,
            &mut out,
        );
        out
    }

    #[test]
    fn a_blend_at_its_ends_and_middle_is_its_three_responses_to_the_bit() {
        use ChamberlinResponse::*;
        let input: Vec<f32> = (0..4800).map(|i| ((i * 7919) % 97) as f32 / 97.0 - 0.5).collect();
        for (blend, [first, second, third]) in [
            (LowBandHigh, [LowPass, BandPass, HighPass]),
            (LowPeakHigh, [LowPass, Peak, HighPass]),
            (LowNotchHigh, [LowPass, Notch, HighPass]),
            (BandPeakNotch, [BandPass, Peak, Notch]),
        ] {
            for (morph, alone) in [(0.0, first), (0.5, second), (1.0, third)] {
                let a = morphed(blend, &input, morph);
                let b = morphed(alone, &input, morph);
                assert!(a.iter().zip(&b).all(|(x, y)| x.to_bits() == y.to_bits()), "{blend:?} at {morph}");
            }
        }
    }

    #[test]
    fn a_blend_between_is_the_weighted_sum_and_its_weights_glide() {
        // A quarter of the way, half low and half band, as Serum's Var at a quarter.
        assert_eq!(blend_weights(0.25), [0.5, 0.5, 0.0]);
        assert_eq!(blend_weights(0.8), [0.0, 0.39999998, 0.6]);
        // Moved at once from 0 to 1, the weights take about 30 ms to get most of the way.
        let n = 9600;
        let input: Vec<f32> = (0..n).map(|i| ((i * 7919) % 97) as f32 / 97.0 - 0.5).collect();
        let mut out = vec![0.0; n];
        let morph: Vec<f32> = (0..n).map(|i| if i < 100 { 0.0 } else { 1.0 }).collect();
        let mut f = Chamberlin::new();
        f.run(
            ChamberlinResponse::LowBandHigh,
            &input,
            &vec![900.0; n],
            1.0,
            &vec![3.0; n],
            &vec![1.0; n],
            &vec![1.0; n],
            &morph,
            &vec![0.0; n],
            1.0 / 48_000.0,
            &mut out,
        );
        assert!(f.weights[2] > 0.95 && f.weights[0] < 0.01, "{:?}", f.weights);
        let mut g = Chamberlin::new();
        g.run(
            ChamberlinResponse::LowBandHigh,
            &input[..1000],
            &vec![900.0; 1000],
            1.0,
            &vec![3.0; 1000],
            &vec![1.0; 1000],
            &vec![1.0; 1000],
            &morph[..1000],
            &vec![0.0; 1000],
            1.0 / 48_000.0,
            &mut out[..1000],
        );
        assert!(g.weights[0] > 0.3, "after 19 ms {:?}", g.weights);
    }

    #[test]
    fn add_bass_is_half_the_input_times_the_morph_less_the_low() {
        // A quiet 4 kHz sine against a cutoff of 20 Hz: the low has next to nothing of it, so
        // what comes out is half the sound times the morph.
        let n = 9600;
        let input = sine(4000.0, 0.01, n);
        for morph in [0.0f32, 0.5, 1.0] {
            let out = morphed_at(ChamberlinResponse::AddBass, &input, morph, 20.0);
            let gain = rms(&out[n / 2..]) / rms(&input[n / 2..]);
            assert!((gain - 0.5 * morph).abs() < 0.01, "{morph}: {gain}");
        }
    }

    #[test]
    fn the_looped_low_pass_passes_lows_and_cuts_highs_and_stays_finite() {
        let n = 48_000;
        let run = |hertz: f32, cutoff: f32, feedback: f32, drive: f32| {
            let input = sine(hertz, 0.05, n);
            let mut out = vec![0.0; n];
            LoopedLowPass::new().run(
                &input,
                &vec![cutoff; n],
                1.0,
                &vec![0.7; n],
                &vec![drive; n],
                &vec![feedback; n],
                &vec![0.0; n],
                &vec![1.0; n],
                1.0 / 48_000.0,
                &mut out,
            );
            out
        };
        let (low, high) = (run(100.0, 2000.0, 0.2, 1.0), run(8000.0, 500.0, 0.2, 1.0));
        assert!(rms(&low[n / 2..]) > 10.0 * rms(&high[n / 2..]), "{} {}", rms(&low[n / 2..]), rms(&high[n / 2..]));
        for out in [run(300.0, 300.0, 1.0, 16.0), run(50.0, 20_000.0, 1.0, 16.0)] {
            assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 2.0));
        }
    }

    #[test]
    fn a_distorted_comb_sounds_while_sound_comes_and_stays_finite() {
        let n = 48_000;
        for filtered in [false, true] {
            for band in [false, true] {
                let mut comb = DistortedComb::new(48_000.0);
                let s = DistortedCombSettings {
                    cutoff: 2000.0,
                    q: 0.7,
                    frequency: 110.0,
                    gain: 0.6,
                    feedback: 0.5,
                    damping: 0.5,
                    dry: 0.0,
                    wet: 1.0,
                };
                let input = sine(220.0, 0.3, n);
                let out: Vec<f32> = input
                    .iter()
                    .map(|&x| comb.next(x, &s, DistortedCombForm { filtered, band }, 1.0 / 48_000.0))
                    .collect();
                assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
                assert!(rms(&out[n / 2..]) > 1e-3, "{filtered} {band}: {}", rms(&out[n / 2..]));
            }
        }
    }

    #[test]
    fn a_scream_sounds_while_sound_comes_and_stays_finite() {
        let n = 48_000;
        for band in [false, true] {
            let mut scream = Scream::new();
            let s = ScreamSettings { cutoff: 2000.0, q: 0.7, frequency: 300.0, feedback: 0.8, dry: 0.0, wet: 1.0 };
            let out: Vec<f32> = sine(220.0, 0.3, n).iter().map(|&x| scream.next(x, &s, band, 1.0 / 48_000.0)).collect();
            assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
            assert!(rms(&out[n / 2..]) > 1e-3, "{band}: {}", rms(&out[n / 2..]));
        }
    }

    #[test]
    fn a_ring_is_a_steady_sine_at_its_cutoff() {
        // Ringing at 440 Hz: after its first moments a steady level, its zero crossings 440 a
        // second.
        let n = 48_000;
        let mut out = vec![0.0; n];
        Ringing::new().run(&vec![440.0; n], 1.0, 1.0 / 48_000.0, &mut out);
        let (early, late) = (rms(&out[12_000..24_000]), rms(&out[36_000..]));
        assert!(late > 0.1 && (early / late - 1.0).abs() < 0.01, "{early} then {late}");
        let crossings = out[24_000..].windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!((crossings as i32 - 220).abs() <= 2, "{crossings} rising crossings in half a second");
    }

    #[test]
    fn the_soft_clip_leaves_small_sounds_and_flattens_at_one() {
        assert!((soft_clip(0.01) - 0.01).abs() < 1e-6);
        assert_eq!(soft_clip(1.5), 1.0);
        assert_eq!(soft_clip(7.0), 1.0);
        assert_eq!(soft_clip(-7.0), -1.0);
    }

    #[test]
    fn a_quiet_sound_meets_the_textbook_filter() {
        // A quiet sine at the cutoff: the low pass is the input times the Q there, the band the
        // same, and an octave above the low pass falls by about 12 dB.
        let n = 48_000;
        for q in [0.7071f32, 2.0, 8.0] {
            let at = run(ChamberlinResponse::LowPass, &sine(1000.0, 0.01, n), 1000.0, q, 1.0);
            let gain = rms(&at[n / 2..]) / rms(&sine(1000.0, 0.01, n)[n / 2..]);
            assert!((gain / q - 1.0).abs() < 0.03, "Q {q}: the low pass at its cutoff is {gain}");
            let band = run(ChamberlinResponse::BandPass, &sine(1000.0, 0.01, n), 1000.0, q, 1.0);
            let gain = rms(&band[n / 2..]) / rms(&sine(1000.0, 0.01, n)[n / 2..]);
            assert!((gain / q - 1.0).abs() < 0.03, "Q {q}: the band at its centre is {gain}");
        }
        let above = run(ChamberlinResponse::LowPass, &sine(4000.0, 0.01, n), 1000.0, 0.7071, 1.0);
        let fell = 20.0 * (rms(&above[n / 2..]) / 0.01 * std::f32::consts::SQRT_2).log10();
        assert!((fell + 24.0).abs() < 1.0, "two octaves up the low pass is {fell} dB");
    }

    #[test]
    fn with_no_damping_a_ring_falls_only_as_its_saturation_takes_it() {
        // A click, then silence, at no damping: it rings on for seconds, falling only by the
        // band's cubic, which takes more the louder it rings.
        let n = 96_000;
        let mut click = vec![0.0; n];
        click[0] = 1.5;
        let out = run(ChamberlinResponse::BandPass, &click, 500.0, 0.0, 1.0);
        let (early, late) = (rms(&out[4_800..9_600]), rms(&out[n - 4_800..]));
        assert!(late < early && late > 0.2 * early, "{early} then {late}");
    }

    #[test]
    fn with_a_negative_q_it_rings_up_of_itself_to_a_level_of_its_own() {
        // Serum's full resonance: a quiet click grows to a steady ring, and a loud one falls to
        // the same, the saturation holding both.
        let n = 192_000;
        let level = |strike: f32| {
            let mut click = vec![0.0; n];
            click[0] = strike;
            let out = run(ChamberlinResponse::BandPass, &click, 500.0, -50.0, 1.0);
            assert!(out.iter().all(|s| s.is_finite()));
            rms(&out[n - 9_600..])
        };
        let (quiet, loud) = (level(0.01), level(50.0));
        assert!(
            quiet > 0.05 && (quiet / loud - 1.0).abs() < 0.05,
            "a quiet click rings at {quiet}, a loud one at {loud}"
        );
    }

    #[test]
    fn it_stays_finite_under_a_cutoff_swept_at_audio_rate() {
        let n = 48_000;
        let input: Vec<f32> = (0..n).map(|i| ((i * 7919) % 97) as f32 / 48.0 - 1.0).collect();
        let cutoff: Vec<f32> = (0..n).map(|i| 12_000.0 * (1.0 + (i as f32 * 0.37).sin())).collect();
        let q: Vec<f32> = (0..n).map(|i| [-1.0e6, 0.0, 0.5, 1.0e6][i % 4]).collect();
        let mut out = vec![0.0; n];
        for response in [
            ChamberlinResponse::LowPass,
            ChamberlinResponse::BandPass,
            ChamberlinResponse::HighPass,
            ChamberlinResponse::Notch,
            ChamberlinResponse::Peak,
        ] {
            Chamberlin::new().run(
                response,
                &input,
                &cutoff,
                1.0,
                &q,
                &vec![4.0; n],
                &vec![1.0; n],
                &vec![0.5; n],
                &vec![0.0; n],
                1.0 / 48_000.0,
                &mut out,
            );
            assert!(out.iter().all(|s| s.is_finite() && s.abs() < 1e4), "{response:?}");
        }
    }

    #[test]
    fn the_one_pole_falls_6_db_an_octave_and_its_high_pass_is_what_its_low_leaves() {
        // Well above the cutoff a low one-pole halves for each doubling; its high and low sum to
        // the sound.
        let n = 48_000;
        let level = |hertz: f32, response| rms(&run(response, &sine(hertz, 0.1, n), 200.0, 0.707, 1.0)[n / 2..]);
        let ratio = level(2_000.0, ChamberlinResponse::LowPass6) / level(4_000.0, ChamberlinResponse::LowPass6);
        assert!((ratio - 2.0).abs() < 0.1, "{ratio}");
        let x = sine(700.0, 0.1, n);
        let low = run(ChamberlinResponse::LowPass6, &x, 200.0, 0.707, 1.0);
        let high = run(ChamberlinResponse::HighPass6, &x, 200.0, 0.707, 1.0);
        let clipped: Vec<f32> = x.iter().map(|&v| soft_clip(v)).collect();
        let worst = (0..n).map(|i| (low[i] + high[i] - clipped[i]).abs()).fold(0.0f32, f32::max);
        assert!(worst < 0.02, "{worst}");
    }
}
