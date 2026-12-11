//! The Ultracomb's arithmetic: up to 32 combs a channel, side by side, each a short delay line
//! whose length is put by a pattern and moved by a motion, added up with signs.
//!
//! The sound is split at a frequency, `from`, by a Linkwitz-Riley crossover of 24 dB an octave:
//! two Butterworth low passes in a row and two high passes, which added are the sound again at
//! every frequency, turned in phase about the split. Each comb k of a channel hears the highs,
//! and what it gave before, fed back through a one-pole low pass; the lows go by:
//!
//! ```text
//! read_k  = line_k read delay_k ago                    Catmull-Rom's cubic
//! damp_k += a (read_k - damp_k)                        a from the damping, in hertz
//! line_k <- highs + feedback * damp_k
//! wet     = sqrt((1 - feedback^2) / sum of gain_k^2) * sum of sign_k gain_k read_k
//! out     = lows + highs (1 - mix) + wet mix
//! ```
//!
//! With no feedback a comb is one late copy of the sound, and the whole is the sound heard at so
//! many delays at once. Copies of one sign at 1 / N each are a chorus stack's echoes, and come out
//! quiet with loud patches: N copies at random phases add to sqrt(N) of one, not N. Here each is
//! at 1 / sqrt(N), so that the whole is as loud as the sound wherever the copies fall apart, and
//! with alternating signs the copies cancel where they fall together, below 1 / (the delays'
//! spread), where the lows going by take their place. With signs the same they add
//! there to sqrt(N) of the sound, 15 dB at 32. With feedback each comb rings at the whole
//! multiples of 1 / delay_k, and the sum is scaled by sqrt(1 - feedback^2), what one comb's
//! ringing adds to a noise.
//!
//! The split is as steep as it is so that the combs hear next to nothing of a bass note's
//! fundamental: a gentler one, the sound less its two-pole low pass, left them a C1's fundamental
//! 6 dB down under a split at 90 Hz, which they gave back at a level of its own on each channel,
//! the bass 2 dB up and down and 1.4 dB less in the mono sum.
//!
//! A comb's gain_k is 1 for the first whole taps and the rest of the count for the one after, so
//! that the count moves smoothly. Its delay at rest is the pattern's:
//!
//! ```text
//! scattered   shortest + (longest - shortest) u_k            u_k drawn once, 0 to 1
//! even        shortest + (longest - shortest) k / (taps - 1)
//! geometric   shortest (longest / shortest) ^ (k / (taps - 1))
//! harmonic    longest / (k + 1)
//! ```
//!
//! Even combs of one sign are a comb of teeth 1 / (longest - shortest) * (taps - 1) apart, N
//! times as sharp as one echo's; of alternating signs, teeth at the odd multiples of half that.
//! Harmonic combs ring, with feedback, at a pitch of 1 / longest and each of its harmonics, comb
//! k at harmonic k + 1 and its multiples.
//!
//! Its motion adds to each delay, m_k from 0 to 1:
//!
//! ```text
//! drift, sines   delay_k = rest_k + depth s_k m_k            s_k drawn once, 0.2 to 1
//! wave           delay_k = rest_k + depth m_k                m_k a sine a k / taps of a turn on
//! sweep          delay_k = rest_k (1 + depth m / longest)    one sine for all: the pattern whole
//! still          delay_k = rest_k
//! ```
//!
//! Drift is calmsynth_dsp::drift's wander, each comb its own at the rate times a pace drawn
//! once, 0.1 to 1.2; sines are each comb's own at such a pace from a phase drawn once. The right
//! channel draws its own; the width takes what it draws from the left's, 0, to its own, 1, and
//! in wave and sweep puts it so much of a quarter turn behind.
//!
//! The sines are a parabola bent to within a thousandth of a sine, plain arithmetic, so the same
//! bits on every machine at less than libm's cost.
//!
//! The motion is worked out every eighth sample, counted from the first, and each delay goes in
//! a straight line between; and with no feedback, when every comb's line would hold the same
//! highs, one line a channel is read by all of them, which is the same sound. Rendered after
//! the voice sum of a held saw, less the saw alone, 32 drifting combs are 2.6 percent of the time
//! they play for, and 3.9 with feedback; each on a line of its own with its motion at every
//! sample they were 5.3. Eight are 0.9.

use crate::crossover::{Section, warped};
use crate::drift::Drift;
use crate::line::Line;

/// The most combs a channel.
pub const MOST: usize = 32;
/// The longest a comb's line keeps, in seconds: its delay with its motion is held within it.
pub const LONGEST: f64 = 0.06;
/// The most the feedback is, either way.
pub const MOST_FEEDBACK: f32 = 0.98;
/// The fastest the motion goes, in hertz.
pub const MOST_RATE: f32 = 1000.0;

/// Where the combs' delays lie at rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pattern {
    #[default]
    Scattered,
    Even,
    Geometric,
    Harmonic,
}

/// How the delays move.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    #[default]
    Drift,
    Sines,
    Wave,
    Sweep,
    Still,
}

/// The signs the combs are added up with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Signs {
    /// Plus, minus, plus, and on.
    #[default]
    Alternating,
    Same,
}

/// What a sample is combed by. Times in seconds, frequencies in hertz.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// How many combs a channel, 1 to [`MOST`]; a part of one is one so much quieter.
    pub taps: f32,
    pub shortest: f32,
    pub longest: f32,
    /// How far the motion takes a delay.
    pub depth: f32,
    pub rate: f32,
    pub feedback: f32,
    pub damping: f32,
    /// Below this the sound goes by untouched.
    pub from: f32,
    pub width: f32,
    pub mix: f32,
}

/// sin(2 pi cycles), within a thousandth: a parabola through the sine's zeros and peaks, bent
/// toward it by its own square.
#[inline(always)]
pub fn swing(cycles: f64) -> f64 {
    let x = 2.0 * (cycles - cycles.floor()) - 1.0;
    let y = 4.0 * x * (1.0 - x.abs());
    -(y + 0.225 * (y * y.abs() - y))
}

/// A number from 0 up to 1 that is the same every time for the same seed, comb, and draw.
fn draw(seed: u64, comb: usize, which: u64) -> f64 {
    let mut z = (seed << 20 ^ (comb as u64) << 8 ^ which).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

fn finite_or(value: f32, otherwise: f32) -> f32 {
    if value.is_finite() { value } else { otherwise }
}

/// What one comb draws once: where it lies in a scattered pattern, how much of the depth it
/// moves by, and how fast against the rate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Draws {
    place: f32,
    share: f32,
    pace: f32,
}

/// How many samples apart the motion is worked out; between, each delay goes in a straight line.
const STRIDE: u32 = 8;

/// The Ultracomb, for one voice.
pub struct Ultracomb {
    pattern: Pattern,
    motion: Motion,
    signs: Signs,
    rate: f64,
    /// What the combs hear, a channel: the highs, kept as long as a comb's line.
    highs: [Line; 2],
    /// The combs' own lines, the left's [`MOST`] and then the right's: what each hears with
    /// what it gave fed back. With no feedback every one would hold the highs, and none is
    /// written or read; the highs' own line is read in their place.
    lines: Box<[Line]>,
    /// How many samples more the combs' own lines are used for: as many as a line holds from
    /// the last sample with feedback, by when each holds the highs and nothing else again.
    ringing: usize,
    damped: [[f32; MOST]; 2],
    draws: [[Draws; MOST]; 2],
    drifts: [[Drift; MOST]; 2],
    /// Each comb's own sine, in turns, and the one all share in wave and sweep.
    turns: [[f64; MOST]; 2],
    turn: f64,
    /// How much of the depth each comb is moved by now, 0 to 1, and how much more each sample
    /// until the motion is next worked out; and how many samples have gone, modulo [`STRIDE`].
    along: [[f32; MOST]; 2],
    steps: [[f32; MOST]; 2],
    gone: u32,
    begun: bool,
    /// The crossover, a channel: two low passes in a row, and two high passes.
    split: [[Section; 4]; 2],
    /// What the delays at rest were last worked out for, as bits: the taps, the shortest, the
    /// longest, and the width; the delays, in seconds; each comb's gain with its sign; and one
    /// over the root of the sum of the gains' squares.
    asked: [u32; 4],
    rest: [[f32; MOST]; 2],
    gains: [f32; MOST],
    level: f32,
    /// The same for the split's cutoff and the damping, in hertz: each warped, and the damping's
    /// one-pole coefficient.
    heard: [u32; 2],
    split_g: f32,
    damp: f32,
}

impl Ultracomb {
    /// Samples a line keeps at `rate`.
    fn kept(rate: f64) -> usize {
        (LONGEST * rate).ceil() as usize + 2
    }

    /// An Ultracomb at `rate`, silent, drawing from `seed`.
    pub fn new(pattern: Pattern, motion: Motion, signs: Signs, seed: u64, rate: f64) -> Self {
        let mut lines = Vec::with_capacity(2 * MOST);
        lines.extend((0..2 * MOST).map(|_| Line::new(Self::kept(rate))));
        let mut draws = [[Draws::default(); MOST]; 2];
        let mut drifts = [[Drift::new(1); MOST]; 2];
        let mut turns = [[0.0; MOST]; 2];
        for channel in 0..2 {
            for k in 0..MOST {
                let draw = |which| draw(seed, 2 * k + channel, which);
                draws[channel][k] = Draws {
                    place: draw(0) as f32,
                    share: (0.2 + 0.8 * draw(1)) as f32,
                    pace: (0.1 + 1.1 * draw(2)) as f32,
                };
                turns[channel][k] = draw(3);
                drifts[channel][k] = Drift::new((draw(4) * (1u64 << 53) as f64) as u64 | 1);
            }
        }
        Self {
            pattern,
            motion,
            signs,
            rate,
            highs: [Line::new(Self::kept(rate)), Line::new(Self::kept(rate))],
            lines: lines.into_boxed_slice(),
            ringing: 0,
            damped: [[0.0; MOST]; 2],
            draws,
            drifts,
            turns,
            turn: 0.0,
            along: [[0.0; MOST]; 2],
            steps: [[0.0; MOST]; 2],
            gone: 0,
            begun: false,
            split: [[Section::default(); 4]; 2],
            asked: [f32::NAN.to_bits(); 4],
            rest: [[0.0; MOST]; 2],
            gains: [0.0; MOST],
            level: 1.0,
            heard: [f32::NAN.to_bits(); 2],
            split_g: 0.0,
            damp: 1.0,
        }
    }

    /// How many bytes [`Ultracomb::new`] allocates at `rate`.
    pub fn memory(rate: f64) -> usize {
        let line = Line::storage_len(Self::kept(rate)) * size_of::<f32>();
        2 * MOST * (size_of::<Line>() + line) + 2 * line
    }

    /// Silence in its lines and its filters; its motion carries on where it was.
    pub fn clear(&mut self) {
        self.highs.iter_mut().for_each(Line::clear);
        self.lines.iter_mut().for_each(Line::clear);
        self.ringing = 0;
        self.damped = [[0.0; MOST]; 2];
        self.split = [[Section::default(); 4]; 2];
    }

    /// The delays at rest, in seconds, and the gains, for so many taps between the shortest and
    /// the longest.
    fn rests(&mut self, taps: f32, shortest: f32, longest: f32, width: f32) {
        let span = longest - shortest;
        let last = (taps - 1.0).max(1.0);
        let ratio = if shortest > 0.0 { libm::powf(longest / shortest, 1.0 / last) } else { 1.0 };
        let mut along = shortest;
        let mut power = 0.0;
        for k in 0..MOST {
            let of = |channel: usize| match self.pattern {
                Pattern::Scattered => shortest + span * self.draws[channel][k].place,
                Pattern::Even => shortest + span * (k as f32 / last).min(1.0),
                Pattern::Geometric => along,
                Pattern::Harmonic => longest / (k + 1) as f32,
            };
            let left = of(0);
            self.rest[0][k] = left;
            self.rest[1][k] = left + (of(1) - left) * width;
            along = (along * ratio).min(longest);
            let gain = (taps - k as f32).clamp(0.0, 1.0);
            power += gain * gain;
            self.gains[k] = if self.signs == Signs::Alternating && k % 2 == 1 { -gain } else { gain };
        }
        self.level = 1.0 / libm::sqrtf(power);
    }

    /// Where each comb's motion is to be [`STRIDE`] samples on, and so how far it goes each
    /// sample until then; `pace` is the rate's turns a sample.
    fn moves(&mut self, pace: f64, width: f32, taps: f32) {
        let ahead = pace * f64::from(STRIDE);
        // In wave and sweep the right is a quarter turn behind at full width.
        let behind = 0.25 * f64::from(width);
        let mut lefts = [0.0f32; MOST];
        for channel in 0..2 {
            for k in 0..MOST {
                let draws = self.draws[channel][k];
                let own = match self.motion {
                    Motion::Drift => {
                        draws.share * (0.5 + 0.5 * self.drifts[channel][k].next(ahead * f64::from(draws.pace))) as f32
                    }
                    Motion::Sines => {
                        let turn = &mut self.turns[channel][k];
                        *turn += ahead * f64::from(draws.pace);
                        *turn -= turn.floor();
                        draws.share * (0.5 + 0.5 * swing(*turn)) as f32
                    }
                    Motion::Wave => {
                        let on = k as f64 / f64::from(taps) + channel as f64 * behind;
                        (0.5 + 0.5 * swing(self.turn - on)) as f32
                    }
                    Motion::Sweep => (0.5 + 0.5 * swing(self.turn - channel as f64 * behind)) as f32,
                    Motion::Still => 0.0,
                };
                // Combs that draw their own motion: the right's is taken from the left's toward
                // its own by the width.
                let to = match (self.motion, channel) {
                    (Motion::Drift | Motion::Sines, 0) => {
                        lefts[k] = own;
                        own
                    }
                    (Motion::Drift | Motion::Sines, _) => lefts[k] + (own - lefts[k]) * width,
                    _ => own,
                };
                if self.begun {
                    self.steps[channel][k] = (to - self.along[channel][k]) / STRIDE as f32;
                } else {
                    self.along[channel][k] = to;
                }
            }
        }
        self.begun = true;
        if matches!(self.motion, Motion::Wave | Motion::Sweep) {
            self.turn += ahead;
            self.turn -= self.turn.floor();
        }
    }

    /// The next sample of both channels.
    #[inline]
    pub fn tick(&mut self, x: [f32; 2], p: &Params) -> [f32; 2] {
        let period = 1.0 / self.rate;
        let taps = finite_or(p.taps, 1.0).clamp(1.0, MOST as f32);
        let longest = finite_or(p.longest, 0.0).clamp(0.0, LONGEST as f32);
        let shortest = finite_or(p.shortest, 0.0).clamp(0.0, longest);
        let width = finite_or(p.width, 1.0).clamp(0.0, 1.0);
        let depth = finite_or(p.depth, 0.0).clamp(0.0, LONGEST as f32);
        let feedback = finite_or(p.feedback, 0.0).clamp(-MOST_FEEDBACK, MOST_FEEDBACK);
        let mix = finite_or(p.mix, 1.0).clamp(0.0, 1.0);

        let asked = [taps, shortest, longest, width].map(f32::to_bits);
        if asked != self.asked {
            self.asked = asked;
            self.rests(taps, shortest, longest, width);
        }
        let heard = [p.from, p.damping].map(f32::to_bits);
        if heard != self.heard {
            self.heard = heard;
            self.split_g = warped(finite_or(p.from, 0.0).max(0.0), period as f32);
            let g = warped(finite_or(p.damping, 20_000.0).max(0.0), period as f32);
            self.damp = g / (1.0 + g);
        }
        if self.gone == 0 {
            let pace = f64::from(finite_or(p.rate, 0.0).clamp(0.0, MOST_RATE)) * period;
            self.moves(pace, width, taps);
        }
        self.gone = (self.gone + 1) % STRIDE;
        // With feedback, and for as long after it as a line holds, each comb has a line of its
        // own, which begins as the highs' line is.
        if feedback != 0.0 {
            if self.ringing == 0 {
                for (k, line) in self.lines.iter_mut().enumerate() {
                    line.copy_from(&self.highs[k / MOST]);
                }
            }
            self.ringing = self.highs[0].longest() as usize + 4;
        }
        let own = self.ringing > 0;
        if feedback == 0.0 && own {
            self.ringing -= 1;
        }

        let count = taps.ceil() as usize;
        let scale = self.level * libm::sqrtf(1.0 - feedback * feedback);
        let most = self.highs[0].longest() - 1.0;
        let rate = self.rate as f32;
        let sweep = if longest > 0.0 { depth / longest } else { 0.0 };
        let swept = self.motion == Motion::Sweep;

        let mut out = [0.0; 2];
        for channel in 0..2 {
            let (low, high) = if p.from > 0.0 {
                let (g, [a, b, c, d]) = (self.split_g, &mut self.split[channel]);
                let first = a.low_pass(x[channel], g);
                let above = c.high_pass(x[channel], g);
                (b.low_pass(first, g), d.high_pass(above, g))
            } else {
                (0.0, x[channel])
            };
            let mut sum = 0.0;
            for k in 0..count {
                let along = &mut self.along[channel][k];
                *along += self.steps[channel][k];
                let rest = self.rest[channel][k];
                let seconds = if swept { rest * (1.0 + sweep * *along) } else { rest + depth * *along };
                // Read before it is pushed, a line's delay of 1 is two samples ago.
                let delay = (seconds * rate - 1.0).clamp(1.0, most);
                let damped = &mut self.damped[channel][k];
                let read = if own {
                    let line = &mut self.lines[channel * MOST + k];
                    let read = line.read(delay);
                    *damped += self.damp * (read - *damped);
                    line.push(high + feedback * *damped);
                    read
                } else {
                    let read = self.highs[channel].read(delay);
                    *damped += self.damp * (read - *damped);
                    read
                };
                sum += self.gains[k] * read;
            }
            self.highs[channel].push(high);
            out[channel] = low + high * (1.0 - mix) + sum * scale * mix;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    const RATE: f64 = 48_000.0;

    fn params() -> Params {
        Params {
            taps: 32.0,
            shortest: 0.0005,
            longest: 0.03,
            depth: 0.005,
            rate: 0.5,
            feedback: 0.0,
            damping: 20_000.0,
            from: 90.0,
            width: 1.0,
            mix: 1.0,
        }
    }

    fn noise(samples: usize, seed: u64) -> Vec<f32> {
        let mut x = seed | 1;
        (0..samples)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0
            })
            .collect()
    }

    fn rms(sound: &[f32]) -> f64 {
        (sound.iter().map(|&y| f64::from(y).powi(2)).sum::<f64>() / sound.len() as f64).sqrt()
    }

    fn db(ratio: f64) -> f64 {
        20.0 * ratio.max(1e-12).log10()
    }

    /// Both channels of an Ultracomb hearing `sound` on both.
    fn combed(mut comb: Ultracomb, sound: &[f32], p: &Params) -> [Vec<f32>; 2] {
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for &x in sound {
            let [l, r] = comb.tick([x, x], p);
            left.push(l);
            right.push(r);
        }
        [left, right]
    }

    /// The level of `sound` at `hertz`, a sine of 1 reading 1.
    fn level_at(sound: &[f32], hertz: f64) -> f64 {
        let w = TAU * hertz / RATE;
        let (mut c, mut s) = (0.0, 0.0);
        for (n, &y) in sound.iter().enumerate() {
            c += f64::from(y) * (w * n as f64).cos();
            s += f64::from(y) * (w * n as f64).sin();
        }
        2.0 * c.hypot(s) / sound.len() as f64
    }

    #[test]
    fn the_swing_is_a_sine_within_a_thousandth() {
        for n in 0..=1000 {
            let cycles = n as f64 / 250.0 - 2.0;
            assert!((swing(cycles) - (TAU * cycles).sin()).abs() < 1.1e-3, "{cycles}");
        }
    }

    #[test]
    fn noise_comes_out_as_loud_as_it_went_in_whatever_the_count_the_signs_and_the_feedback() {
        let sound = noise(96_000, 5);
        for taps in [1.0, 2.0, 7.5, 32.0] {
            for signs in [Signs::Alternating, Signs::Same] {
                for feedback in [0.0, 0.7, -0.9] {
                    let comb = Ultracomb::new(Pattern::Scattered, Motion::Drift, signs, 3, RATE);
                    let p = Params { taps, feedback, from: 0.0, ..params() };
                    let [left, right] = combed(comb, &sound, &p);
                    for side in [&left, &right] {
                        // With feedback it is under, by 4 dB at 0.9, as the loop loses highs to the
                        // cubic that reads a moving line and to the damping, and never over.
                        let change = db(rms(&side[48_000..]) / rms(&sound[48_000..]));
                        let under = if feedback == 0.0 { -1.5 } else { -5.0 };
                        assert!(
                            change > under && change < 1.5,
                            "{taps} taps, {signs:?}, feedback {feedback}: {change} dB"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn below_its_from_the_sound_goes_by_and_alternating_signs_take_out_what_the_combs_have_there() {
        // A sine at 30 Hz, a period of 33 ms against delays within 2: combs of alternating signs
        // cancel it, and with the lows going by it is as it was; with all of it combed, all but gone.
        let sound: Vec<f32> = (0..96_000).map(|n| (TAU * 30.0 * n as f64 / RATE).sin() as f32).collect();
        let p = Params { longest: 0.002, depth: 0.0, ..params() };
        let by = combed(Ultracomb::new(Pattern::Scattered, Motion::Still, Signs::Alternating, 3, RATE), &sound, &p);
        assert!(db(level_at(&by[0][48_000..], 30.0)).abs() < 0.2, "{}", db(level_at(&by[0][48_000..], 30.0)));
        let p = Params { from: 0.0, ..p };
        let all = combed(Ultracomb::new(Pattern::Scattered, Motion::Still, Signs::Alternating, 3, RATE), &sound, &p);
        assert!(db(level_at(&all[0][48_000..], 30.0)) < -12.0, "{}", db(level_at(&all[0][48_000..], 30.0)));
        // Signs the same add there, toward sqrt(32) of the sound, 15 dB.
        let same = combed(Ultracomb::new(Pattern::Scattered, Motion::Still, Signs::Same, 3, RATE), &sound, &p);
        assert!(db(level_at(&same[0][48_000..], 30.0)) > 12.0, "{}", db(level_at(&same[0][48_000..], 30.0)));
    }

    #[test]
    fn even_combs_of_one_sign_are_a_comb_with_teeth_at_one_over_their_spacing() {
        // Eight combs a millisecond apart, from 1 to 8 ms: teeth at whole kilohertz, each
        // sqrt(8) of the sound, 9 dB, and between two teeth next to nothing.
        let p = Params { taps: 8.0, shortest: 0.001, longest: 0.008, from: 0.0, ..params() };
        let through = |hertz: f64, signs| {
            let sound: Vec<f32> = (0..24_000).map(|n| (TAU * hertz * n as f64 / RATE).sin() as f32).collect();
            let out = combed(Ultracomb::new(Pattern::Even, Motion::Still, signs, 3, RATE), &sound, &p);
            db(level_at(&out[0][4800..], hertz))
        };
        assert!((through(2000.0, Signs::Same) - 9.03).abs() < 0.2, "{}", through(2000.0, Signs::Same));
        assert!(through(2500.0, Signs::Same) < -30.0, "{}", through(2500.0, Signs::Same));
        // Of alternating signs, teeth at the odd multiples of 500 Hz.
        assert!((through(2500.0, Signs::Alternating) - 9.03).abs() < 0.2, "{}", through(2500.0, Signs::Alternating));
        assert!(through(2000.0, Signs::Alternating) < -30.0, "{}", through(2000.0, Signs::Alternating));
    }

    #[test]
    fn harmonic_combs_with_feedback_ring_at_one_over_the_longest_and_its_harmonics() {
        // Four combs of 10, 5, 3.33, and 2.5 ms, fed back: a click through them has more at 100,
        // 200, 300, and 400 Hz than midway between.
        let mut sound = vec![0.0; 96_000];
        sound[0] = 1.0;
        let p = Params { taps: 4.0, longest: 0.01, feedback: 0.9, from: 0.0, ..params() };
        let out = combed(Ultracomb::new(Pattern::Harmonic, Motion::Still, Signs::Same, 3, RATE), &sound, &p);
        let heard = &out[0][..];
        for harmonic in 1..=4 {
            let on = level_at(heard, 100.0 * harmonic as f64);
            let off = level_at(heard, 100.0 * harmonic as f64 + 50.0);
            assert!(db(on / off) > 10.0, "harmonic {harmonic}: {}", db(on / off));
        }
    }

    #[test]
    fn the_width_takes_the_right_channels_combs_from_the_lefts_to_its_own() {
        let sound = noise(48_000, 13);
        for motion in [Motion::Drift, Motion::Sines, Motion::Wave, Motion::Sweep] {
            for pattern in [Pattern::Scattered, Pattern::Even] {
                let narrow = Params { width: 0.0, ..params() };
                let [left, right] =
                    combed(Ultracomb::new(pattern, motion, Signs::Alternating, 3, RATE), &sound, &narrow);
                assert_eq!(left, right, "{pattern:?}, {motion:?}");
                let [left, right] =
                    combed(Ultracomb::new(pattern, motion, Signs::Alternating, 3, RATE), &sound, &params());
                assert_ne!(left, right, "{pattern:?}, {motion:?}");
            }
        }
    }

    #[test]
    fn it_is_the_sound_at_no_mix_and_every_pattern_and_motion_stays_finite_at_its_ends() {
        let sound = noise(24_000, 17);
        for pattern in [Pattern::Scattered, Pattern::Even, Pattern::Geometric, Pattern::Harmonic] {
            for motion in [Motion::Drift, Motion::Sines, Motion::Wave, Motion::Sweep, Motion::Still] {
                // With no split, the sound itself; with one, the sound turned in phase about the
                // split and as loud at every frequency.
                let dry = Params { mix: 0.0, from: 0.0, ..params() };
                let [left, _] = combed(Ultracomb::new(pattern, motion, Signs::Alternating, 3, RATE), &sound, &dry);
                let apart = left.iter().zip(&sound).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(apart < 1e-5, "{pattern:?}, {motion:?}: {apart}");
                let split = Params { mix: 0.0, ..params() };
                let [left, _] = combed(Ultracomb::new(pattern, motion, Signs::Alternating, 3, RATE), &sound, &split);
                assert!(db(rms(&left[4800..]) / rms(&sound[4800..])).abs() < 0.1, "{pattern:?}, {motion:?}");
                let wild = Params {
                    taps: f32::NAN,
                    shortest: -1.0,
                    longest: 9.0,
                    depth: 9.0,
                    rate: 1e6,
                    feedback: 5.0,
                    damping: f32::NAN,
                    from: f32::NAN,
                    width: 7.0,
                    mix: f32::INFINITY,
                };
                let [left, right] = combed(Ultracomb::new(pattern, motion, Signs::Same, 3, RATE), &sound, &wild);
                assert!(left.iter().chain(&right).all(|y| y.is_finite() && y.abs() < 100.0), "{pattern:?}, {motion:?}");
            }
        }
    }

    #[test]
    fn feedback_coming_and_going_is_as_if_every_comb_always_had_its_own_line() {
        // One hears no feedback at times, and reads the one line then; the other hears next to
        // none in its place, 1e-20, and so keeps every comb on its own line throughout. Each
        // stretch of none is longer than a line, so the first goes back to the one line.
        let sound = noise(40_000, 31);
        let run = |none: f32| {
            let mut comb = Ultracomb::new(Pattern::Scattered, Motion::Drift, Signs::Alternating, 3, RATE);
            let mut out = Vec::new();
            for (n, &x) in sound.iter().enumerate() {
                let feedback = if (n / 8000) % 2 == 1 { 0.8 } else { none };
                out.push(comb.tick([x, x], &Params { feedback, ..params() }));
            }
            out
        };
        let (one, own) = (run(0.0), run(1e-20));
        let apart = one.iter().zip(&own).map(|(a, b)| (a[0] - b[0]).abs().max((a[1] - b[1]).abs())).fold(0.0, f32::max);
        assert!(apart < 1e-6, "{apart}");
    }

    #[test]
    fn a_seed_draws_the_same_combs_every_time_and_another_seed_others() {
        let sound = noise(4800, 21);
        let run = |seed| {
            combed(Ultracomb::new(Pattern::Scattered, Motion::Drift, Signs::Alternating, seed, RATE), &sound, &params())
        };
        assert_eq!(run(4), run(4));
        assert_ne!(run(4), run(5));
    }
}
