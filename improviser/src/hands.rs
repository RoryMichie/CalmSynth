//! The hands: when each plays, and what.
//!
//! When: a Hawkes process, Twist's particle dust given a memory. Each tick a hand plays with
//! chance rate * tick, where
//!
//! ```text
//! rate = density * beats_per_second
//!      * pulse_shape(phase within the grid)
//!      * (1 + excitation)
//!      * refractory(time since the hand last played)
//! ```
//!
//! pulse_shape is a von Mises bump on each grid point, exp(k * (cos(2 pi phase) - 1)), scaled to
//! average 1, its sharpness k growing with the pulse setting: at pulse 0 it is flat and the hand is
//! dust, at 1 it is all on the grid. Excitation jumps with every note and dies away over the flurry
//! length, so a note makes more notes soon after, in runs; while it is high the grid halves, and
//! the runs go twice as fast.
//!
//! The flurry setting is the branching ratio n: the number of further notes each note sets off, on
//! average. Below 1 every run dies out. A process whose own rate is mu, each note adding n of its
//! own, averages mu / (1 - n); so mu is the density times (1 - n), and the flurry setting groups
//! the notes into runs and rests without changing how many there are. With a firm pulse the rate is
//! raised, up to threefold at pulse 1, so that the grid points are nearly all taken, the refractory
//! term keeping each to one: density is then how full the grid is, not an average. The refractory term keeps a hand from playing twice at once.
//!
//! What: a gesture, kept a while and changed now and then at a chord change, by the hand's weights:
//! block chords, strums, stride (bass, then the chord), broken chords one note at a time, a pedal
//! held under the changes while the chords will take it, and melody. The melody walks on 1/f noise
//! (Voss and McCartney's sum of rows each redrawn half as often as the last), which wanders at
//! every scale as tunes do, pulled onto chord tones on the strong beats and onto the player's notes.

use crate::rng::Rng;
use crate::theory::{Chord, Key, clear_enough, pc};
use crate::voicing::Voicing;

pub const TICK: f64 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Block,
    Strum,
    Stride,
    Broken,
    Pedal,
    Melody,
}

pub const GESTURES: [Gesture; 6] =
    [Gesture::Block, Gesture::Strum, Gesture::Stride, Gesture::Broken, Gesture::Pedal, Gesture::Melody];

#[derive(Clone, Debug)]
pub struct HandSettings {
    /// The lowest and highest key it plays.
    pub low: u8,
    pub high: u8,
    /// Notes or chords a beat, on average.
    pub density: f64,
    /// 0, dust; 1, on the grid.
    pub pulse: f64,
    /// How much each note sets off more, 0 to 1.
    pub flurry: f64,
    /// How long a flurry's excitement lasts, in seconds.
    pub flurry_seconds: f64,
    /// How likely each gesture is, in the order of GESTURES.
    pub gestures: [f64; 6],
    pub velocity: f64,
}

/// A note a hand plays: how long after now, the key, how hard, how long.
#[derive(Clone, Copy, Debug)]
pub struct Played {
    pub after: f64,
    pub note: u8,
    pub velocity: f64,
    pub length: f64,
}

/// What a hand hears of the music when it plays.
pub struct Context<'a> {
    pub phrases: bool,
    pub now: f64,
    pub chord: Chord,
    pub voicing: &'a Voicing,
    pub key: Key,
    pub beat: f64,
    pub beats_per_second: f64,
    /// The player's pitch classes of late, and the middle of where they played.
    pub player_mask: u16,
    pub player_centre: Option<f64>,
    /// The player's velocity of late, 0 to 1, if they have played.
    pub player_velocity: Option<f64>,
}

#[derive(Clone, Debug, Default)]
struct Pink {
    rows: [f64; 5],
    count: u32,
}

impl Pink {
    fn next(&mut self, rng: &mut Rng) -> f64 {
        self.count = self.count.wrapping_add(1);
        let k = (self.count.trailing_zeros() as usize).min(4);
        self.rows[k] = rng.range(-1.0, 1.0);
        (self.rows.iter().sum::<f64>() + rng.range(-1.0, 1.0)) / 3.0
    }
}

/// A phrase being played back: its notes at their times, in seconds from the start of the music,
/// with pitches as recorded or moved, to be fitted to the chord as each comes.
#[derive(Clone, Debug)]
pub struct Quote {
    pub notes: Vec<(f64, i32, f64, f64)>,
    pub next: usize,
    /// Whether each note is fitted to the chord as it comes (a phrase recalled), or played as it
    /// is (a line already made for the chords it crosses).
    pub fitted: bool,
}

pub struct Hand {
    pub left: bool,
    pub gesture: Gesture,
    excitation: f64,
    last: f64,
    pub stride_low: bool,
    broken: usize,
    broken_rising: bool,
    pub pedal: Option<u8>,
    pink: Pink,
    melody_last: Option<u8>,
    pub quote: Option<Quote>,
    pub fresh: bool,
    norm: (f64, f64),
    /// Chords played under the present gesture.
    chords_held: u32,
    /// The melody's phrase: notes left, notes in all, where it peaks (0 to 1), how far it climbs
    /// (down, if less than 0), and the rest after it.
    phrase_left: u32,
    phrase_length: u32,
    phrase_peak: f64,
    phrase_height: f64,
    pub rest_until: f64,
    /// The hand keeps quiet until then, for a line into the next chord.
    pub quiet_until: f64,
}

impl Hand {
    pub fn new(left: bool, s: &HandSettings, rng: &mut Rng) -> Self {
        let mut h = Self {
            left,
            gesture: Gesture::Block,
            excitation: 0.0,
            last: -10.0,
            stride_low: true,
            broken: 0,
            broken_rising: true,
            pedal: None,
            pink: Pink::default(),
            melody_last: None,
            quote: None,
            fresh: true,
            norm: (-1.0, 1.0),
            chords_held: 0,
            phrase_left: 0,
            phrase_length: 0,
            phrase_peak: 0.5,
            phrase_height: 0.0,
            rest_until: 0.0,
            quiet_until: 0.0,
        };
        h.gesture = GESTURES[rng.weighted(&s.gestures)];
        h
    }

    pub fn grid(&self, s: &HandSettings) -> f64 {
        const GRIDS: [f64; 6] = [0.25, 1.0 / 3.0, 0.5, 1.0, 2.0, 4.0];
        let wanted = 1.0 / s.density.max(0.05);
        let g =
            GRIDS.iter().copied().min_by(|a, b| (a / wanted).ln().abs().total_cmp(&(b / wanted).ln().abs())).unwrap();
        if self.excitation > 2.0 { g / 2.0 } else { g }
    }

    fn sharpness(s: &HandSettings) -> f64 {
        24.0 * s.pulse * s.pulse
    }

    /// The pulse shape's height at a phase, scaled so that it averages 1 over the grid.
    fn shape(&mut self, s: &HandSettings, phase: f64) -> f64 {
        let k = Self::sharpness(s);
        if self.norm.0 != k {
            let mean =
                (0..64).map(|i| (k * ((std::f64::consts::TAU * i as f64 / 64.0).cos() - 1.0)).exp()).sum::<f64>()
                    / 64.0;
            self.norm = (k, 1.0 / mean);
        }
        (k * ((std::f64::consts::TAU * phase).cos() - 1.0)).exp() * self.norm.1
    }

    /// Whether the hand plays in this tick.
    pub fn plays(&mut self, s: &HandSettings, now: f64, beat: f64, bps: f64, damp: f64, rng: &mut Rng) -> bool {
        self.excitation *= (-TICK / s.flurry_seconds.max(0.01)).exp();
        let grid = self.grid(s);
        let phase = (beat / grid).fract();
        let grid_seconds = grid / bps;
        let since = now - self.last;
        let refractory_time = grid_seconds * (0.25 + 0.5 * s.pulse) + 0.03;
        let refractory = 1.0 - (-(since / refractory_time).powi(2)).exp();
        let n = s.flurry.clamp(0.0, 0.9);
        let base = s.density * bps;
        // With a firm pulse, a grid point is nearly always taken (a mean of one a point would miss
        // e^-1 of them, as chance does); the refractory term keeps it to one.
        let certainty = 1.0 + 2.0 * s.pulse * s.pulse;
        let rate = base * (1.0 - n) * certainty * self.shape(s, phase) * (1.0 + self.excitation) * refractory * damp;
        let p = 1.0 - (-rate * TICK).exp();
        if rng.chance(p) {
            self.last = now;
            let jump = n / (s.flurry_seconds.max(0.01) * base.max(0.01) * (1.0 - n));
            self.excitation = (self.excitation + jump).min(4.0 / (1.0 - n));
            true
        } else {
            false
        }
    }

    /// A strong moment: near the beat, by the pulse, or the first after a chord change.
    fn strong(&mut self, s: &HandSettings, beat: f64) -> bool {
        let b = beat.fract();
        self.fresh || (s.pulse > 0.3 && !(0.12..=0.88).contains(&b))
    }

    /// The hand has just played, at a change, as if by its own clock.
    pub fn mark_played(&mut self, now: f64) {
        self.last = now;
        self.fresh = false;
    }

    pub fn on_chord(&mut self, chord: Chord, s: &HandSettings, restlessness: f64, phrases: bool, rng: &mut Rng) {
        self.fresh = true;
        // A broken chord carries on from where it was, up or down, rather than starting again
        // from the bottom at every chord.
        if let Some(p) = self.pedal
            && !chord.accepts(pc(p))
        {
            self.pedal = None;
        }
        // A gesture is kept for a phrase or two, as a player keeps a pattern.
        self.chords_held += 1;
        let change = if phrases {
            self.chords_held >= 2 && rng.chance(0.08 + 0.35 * restlessness)
        } else {
            rng.chance(0.15 + 0.5 * restlessness)
        };
        if change {
            let g = GESTURES[rng.weighted(&s.gestures)];
            if g != self.gesture {
                self.pedal = None;
                self.chords_held = 0;
            }
            self.gesture = g;
        }
    }

    pub fn velocity(&self, s: &HandSettings, c: &Context, strong: bool, rng: &mut Rng) -> f64 {
        let base = match c.player_velocity {
            Some(v) => 0.6 * s.velocity + 0.4 * v,
            None => s.velocity,
        };
        let accent = if strong { 0.08 } else { -0.04 } - 0.02 * self.excitation.min(4.0);
        (base + accent + 0.06 * rng.normal()).clamp(0.05, 1.0)
    }

    /// What the hand plays now, by its gesture.
    pub fn play(&mut self, s: &HandSettings, c: &Context, rng: &mut Rng) -> Vec<Played> {
        let strong = self.strong(s, c.beat);
        self.fresh = false;
        let gap = 1.0 / (s.density.max(0.05) * c.beats_per_second);
        let part: Vec<u8> = if self.left { c.voicing.left().to_vec() } else { c.voicing.upper.to_vec() };
        let vel = self.velocity(s, c, strong, rng);
        let together = |notes: &[u8], length: f64, rng: &mut Rng| -> Vec<Played> {
            notes
                .iter()
                .map(|&note| Played {
                    after: rng.range(0.0, 0.008),
                    note,
                    velocity: vel,
                    length: length * rng.range(0.85, 1.15),
                })
                .collect()
        };
        match self.gesture {
            Gesture::Block => together(&part, gap * rng.range(0.8, 1.3), rng),
            Gesture::Strum => {
                let mut notes = part.clone();
                if rng.chance(0.2) {
                    notes.reverse();
                }
                let spacing = rng.range(0.012, 0.045);
                let length = gap * rng.range(1.2, 2.0);
                notes
                    .iter()
                    .enumerate()
                    .map(|(i, &note)| Played {
                        after: i as f64 * spacing * rng.range(0.7, 1.3),
                        note,
                        velocity: vel * (1.0 - 0.04 * i as f64),
                        length: length - i as f64 * spacing,
                    })
                    .collect()
            }
            Gesture::Stride => {
                let low = if s.pulse > 0.4 { (c.beat + 0.25).floor() as i64 % 2 == 0 } else { self.stride_low };
                self.stride_low = !low;
                let (bottom, top) = part.split_at(if self.left { 1 } else { 2 });
                if low {
                    let mut notes = bottom.to_vec();
                    let below = bottom[0].saturating_sub(12);
                    if self.left && below >= s.low && rng.chance(0.5) && clear_enough(below, bottom[0]) {
                        notes.push(below);
                    }
                    together(&notes, gap * 0.9, rng)
                        .into_iter()
                        .map(|p| Played { velocity: (p.velocity + 0.05).min(1.0), ..p })
                        .collect()
                } else {
                    together(top, gap * 0.75, rng)
                }
            }
            Gesture::Broken => {
                let i = self.broken.min(part.len() - 1);
                let note = part[i];
                if self.broken_rising {
                    if self.broken + 1 >= part.len() {
                        self.broken_rising = false;
                        self.broken = self.broken.saturating_sub(1);
                    } else {
                        self.broken += 1;
                    }
                } else if self.broken == 0 {
                    self.broken_rising = true;
                    self.broken = 1;
                } else {
                    self.broken -= 1;
                }
                vec![Played { after: 0.0, note, velocity: vel, length: gap * rng.range(2.0, 3.5) }]
            }
            Gesture::Pedal => {
                let held = if self.left { part[0] } else { part[part.len() - 1] };
                if let Some(p) = self.pedal {
                    let rest: Vec<u8> = part.iter().copied().filter(|&n| n != p && n != held).collect();
                    together(&rest, gap * 0.9, rng)
                } else {
                    self.pedal = Some(held);
                    vec![Played { after: 0.0, note: held, velocity: vel, length: 30.0 }]
                }
            }
            Gesture::Melody if !c.phrases => {
                let target = self.centre(s, c) + 9.0 * self.pink.next(rng);
                let note = self.melody_note(s, c, strong, target, rng);
                let mut played =
                    vec![Played { after: 0.0, note, velocity: vel + 0.05, length: gap * rng.range(0.9, 1.6) }];
                if strong && rng.chance(0.3) {
                    for &n in part.iter().filter(|&&n| n + 2 < note) {
                        played.push(Played {
                            after: rng.range(0.0, 0.01),
                            note: n,
                            velocity: vel * 0.8,
                            length: gap * 1.5,
                        });
                    }
                }
                played
            }
            Gesture::Melody => {
                if c.now < self.rest_until {
                    return Vec::new();
                }
                if self.phrase_left == 0 {
                    self.phrase_length = 4 + rng.below(7) as u32;
                    self.phrase_left = self.phrase_length;
                    self.phrase_peak = rng.range(0.3, 0.75);
                    self.phrase_height = if rng.chance(0.75) { rng.range(3.0, 9.0) } else { rng.range(-5.0, -2.0) };
                }
                let x = (self.phrase_length - self.phrase_left) as f64 / (self.phrase_length - 1).max(1) as f64;
                let arch =
                    if x < self.phrase_peak { x / self.phrase_peak } else { (1.0 - x) / (1.0 - self.phrase_peak) };
                self.phrase_left -= 1;
                let last = self.phrase_left == 0;
                let target = self.centre(s, c) - 2.0 + self.phrase_height * arch + 3.0 * self.pink.next(rng);
                let note = self.melody_note(s, c, strong || last, target, rng);
                let length = if last { gap * rng.range(2.0, 3.5) } else { gap * rng.range(0.9, 1.4) };
                if last {
                    self.rest_until = c.now + length * 0.8 + rng.range(0.3, 1.5) / c.beats_per_second;
                }
                let mut played = vec![Played { after: 0.0, note, velocity: vel + 0.05, length }];
                if (strong || last) && rng.chance(0.3) {
                    for &n in part.iter().filter(|&&n| n + 2 < note) {
                        played.push(Played {
                            after: rng.range(0.0, 0.01),
                            note: n,
                            velocity: vel * 0.8,
                            length: gap * 1.5,
                        });
                    }
                }
                played
            }
        }
    }

    /// The middle the melody wanders about: the hand's, drawn towards the player's.
    fn centre(&self, s: &HandSettings, c: &Context) -> f64 {
        let centre = (s.low as f64 + s.high as f64) / 2.0 + 2.0;
        match c.player_centre {
            Some(p) => 0.5 * centre + 0.5 * p,
            None => centre,
        }
    }

    /// The last note of the melody, or of a line, for the next line to start from.
    pub fn last_note(&self) -> Option<u8> {
        self.melody_last
    }

    pub fn set_last_note(&mut self, note: u8) {
        self.melody_last = Some(note);
    }

    /// The melody's next note: the nearest to the target that fits, by step rather than leap.
    pub fn melody_note(&mut self, s: &HandSettings, c: &Context, strong: bool, target: f64, rng: &mut Rng) -> u8 {
        let mut best = (f64::INFINITY, s.low);
        for note in s.low..=s.high {
            let p = pc(note);
            let mut cost = (note as f64 - target).abs();
            if strong {
                if !c.chord.accepts(p) {
                    continue;
                }
                if c.chord.is_tone(p) {
                    cost -= 0.5;
                }
            } else if !c.chord.accepts(p) && !c.key.contains(p) {
                continue;
            }
            if c.player_mask & 1 << p != 0 {
                cost -= 0.8;
            }
            if let Some(last) = self.melody_last {
                let leap = (note as i32 - last as i32).abs();
                if leap == 0 {
                    cost += 4.0;
                }
                cost += 0.2 * (leap - 2).max(0) as f64;
            }
            cost += rng.range(0.0, 0.6);
            if cost < best.0 {
                best = (cost, note);
            }
        }
        self.melody_last = Some(best.1);
        best.1
    }
}

/// A quoted note's pitch fitted to the chord: kept if the chord takes it, or on a weak beat the key
/// does; else the nearest pitch the chord takes, up or down; brought into the hand's range by
/// octaves.
pub fn fit(pitch: i32, chord: Chord, key: Key, strong: bool, low: u8, high: u8) -> u8 {
    let mut p = pitch;
    while p < low as i32 {
        p += 12;
    }
    while p > high as i32 {
        p -= 12;
    }
    let ok = |n: i32| chord.accepts(pc(n as u8)) || (!strong && key.contains(pc(n as u8)));
    if ok(p) {
        return p as u8;
    }
    for d in 1..=6 {
        for q in [p - d, p + d] {
            if (low as i32..=high as i32).contains(&q) && ok(q) {
                return q as u8;
            }
        }
    }
    p as u8
}

/// A line from one note into the next chord's top note, to land on it at the change: up to `slots`
/// notes before it, the last a neighbour of the target (a semitone below or above, or the step of
/// the scale), those before walking there from `from` through the present chord's notes and the
/// key's, or by its chord tones alone where the way is wide, an arpeggio.
pub fn approach(from: u8, to: u8, slots: usize, now: Chord, next: Chord, key: Key, rng: &mut Rng) -> Vec<u8> {
    if slots == 0 {
        return Vec::new();
    }
    let (from, to) = (from as i32, to as i32);
    let up = to >= from;
    let fits = |n: i32| key.contains(pc(n as u8)) || next.accepts(pc(n as u8));
    let scale_below = (1..=2).map(|d| to - d).find(|&n| fits(n)).unwrap_or(to - 1);
    let scale_above = (1..=2).map(|d| to + d).find(|&n| fits(n)).unwrap_or(to + 1);
    let options = [
        (to - 1, if up { 0.45 } else { 0.15 }),
        (scale_below, if up { 0.35 } else { 0.15 }),
        (to + 1, if up { 0.1 } else { 0.35 }),
        (scale_above, if up { 0.1 } else { 0.35 }),
    ];
    let weights: Vec<f64> = options.iter().map(|o| o.1).collect();
    let neighbour = options[rng.weighted(&weights)].0;
    let mut line = vec![neighbour];
    let k = slots - 1;
    let span = neighbour - from;
    let wide = span.abs() as f64 / (k + 1) as f64 > 3.0;
    let ok = |n: i32| {
        let p = pc(n.clamp(0, 127) as u8);
        if wide { now.is_tone(p) } else { now.accepts(p) || key.contains(p) }
    };
    for i in (1..=k).rev() {
        let ideal = (from as f64 + span as f64 * i as f64 / (k + 1) as f64).round() as i32;
        let found = (0..=6).flat_map(|d| [ideal - d, ideal + d]).find(|&q| ok(q));
        if let Some(q) = found
            && q != line[0]
            && q != to
            && q != from
        {
            line.insert(0, q);
        }
    }
    line.into_iter().map(|n| n.clamp(0, 127) as u8).collect()
}
