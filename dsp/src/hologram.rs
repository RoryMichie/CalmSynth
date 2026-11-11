//! The hologram: a glitch texture made as sound designers make one, by playing hours of music
//! hundreds of times too fast through a resampler with no filter, but with the music never
//! rendered. A piece is composed from a seed, and read one sample every `speed / rate` seconds of
//! it; everything in it above half that many a second folds, which is the whole sound.
//!
//! What folding makes of music, for a partial at f hertz read at a speed of big_r:
//!
//! ```text
//! heard at  fold((big_r * f) mod rate),  fold reflecting into 0 to rate / 2
//! ```
//!
//! * a note held in tune is a beep, and the same note again the same beep: a scale is a palette;
//! * a drone is a hum through the whole of it;
//! * vibrato and tremolo, a few hertz in the piece, are FM and AM at big_r times that, in the
//!   kilohertz: sidebands, the metal in it;
//! * a chorus's copies, a fraction of a hertz apart, are lines tens or hundreds of hertz apart;
//! * a motif played round and round is a little rhythm of blips.
//!
//! The piece is a function of the seed and the time alone, so any sample may be asked for at any
//! time ([`Hologram::sample`]), and a rendering is the same in any blocks. Under it all are the
//! piece's tuning, tempo, and drones. It is in movements, each with a key, a scale, the
//! instruments that play, and how each sounds; and a movement is in sections, each with a chord
//! and a loudness. Nine instruments: two drones, two pads, two melodies, an arpeggio, a bell, and
//! a bass, each playing a motif of a few notes over and over within a section. A note is a sum of
//! sines worked out in closed form from its start, so nothing is kept from sample to sample.
//!
//! Nothing above the notes comes round. Whatever in the piece repeats every p seconds is heard
//! every p / speed: a beat of a second, 356 times a second, is a tone, but sections of 30 seconds
//! each are a pulse 12 times a second, and four chords going round a loop twice a second (Rory, 12
//! November 2026, of sections all 32 beats long with their chords in fours: "macrostructure gets
//! sped up into rhythms"). So movements are of uneven length, from a fifth of the piece's own to
//! nearly twice it; each is cut in two at an uneven place, and its parts again, up to five times,
//! and what is left are its sections, the longest some thirty times the shortest; no chord and
//! no motif is said in two sections; the loudness runs from each section's to the next's in a line; and a
//! drone's tremolo is a wander, not a wave ([`wander`]).
//!
//! Hashing is splitmix64's finalizer, in whole numbers, and the arithmetic is libm's in 64 bits,
//! so a seed is the same sound on every machine.
//!
//! Two things are the player's. Humanize moves each note off the grid by up to half its length
//! either way, earlier or later, every note its own way, so that the notes' own grid is not heard
//! where the speed is low enough for it to be a rhythm (Rory, 12 November 2026: "splash the notes
//! off the grid"). And up to four pitches may be asked for, in
//! hertz as heard ("pick a few approximate pitches... some low tones in there"): each is a tone
//! held through the piece, and every pad note is moved to one of them or its octave. A note is
//! heard at g where the speed times its frequency is a whole number of the rate above or below
//! g, and such frequencies are rate / speed apart, so the nearest is never far ([`snap`]); its
//! harmonics then fold to g's own, so the tone is heard as a tone, down to any bass.
//!
//! How the piece is composed is its form ([`Form`]), five settings from 0 to 1 (Rory, 12 November
//! 2026: "some settings to control how the piece is composed... to make it denser, create more or
//! fewer patterns"). Density is how many instruments play in a movement and how few of their
//! notes are rests. Patterns is how much comes round: under a half, so many notes leave their
//! motif for one of their own, none keeping to it at 0; over a half, so many sections take one of
//! their movement's three themes for their chord and motifs, where each has its own. Change is
//! how long movements and sections are, 4 times as long at 0 and a quarter at 1. Regularity
//! brings back what "nothing above the notes comes round" took away: at 1 movements are of a
//! length and every one cut into 32 equal sections, a pulse. Motion is how deep vibrato and
//! tremolo are and how far copies are apart, none at 0 and twice at 1. At a half, a half, a
//! half, 0, and a half the piece is as it was before there were any, draw for draw.
//!
//! Three things read it. A [`Reader`] gives the piece's sound at a time, and remembers what it
//! worked out for the notes sounding and the section it is in, so that reading on costs the
//! sines and little more; it reads the same whatever it remembers. A [`Player`] steps through the
//! piece at the speed, which may move as it plays, making its samples at the controls' rate,
//! where they fold, and giving them at the host's by a windowed sinc of 16 samples, so that a
//! hologram is the same sound at any host rate, 8 samples late. And [`Hologram::sample`] is any
//! sample at any time, remembering nothing. A sine is a polynomial of the eleventh degree, within
//! 4 millionths of libm's, as sines are most of the cost.
//!
//! The hologram kit plays it (engine/src/modules/kits/hologram.rs), and render/examples/
//! hologram.rs renders it. Tested below: any sample at any time, a reader that remembers reading
//! as one that does not, a player at another rate as loud, a snapped note heard where asked,
//! seeds apart, and bounded.

use std::f64::consts::TAU;

use libm::{exp, pow};

/// What moves as a hologram plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    /// How many times too fast the piece is read.
    pub speed: f64,
    /// The samples a second it is made at; what folds, folds about half of it.
    pub rate: f64,
    /// How far sections differ in loudness, 0 to 1; at 0 none is louder than another, and none
    /// is a sudden loud one.
    pub dynamics: f64,
    /// The noise under the piece, 0 to 1.
    pub bed: f64,
    /// How far notes are moved off the grid, 0 to 1: at 1, up to half a note's length either way.
    pub humanize: f64,
    /// Pitches to be heard, in hertz; 0 for none.
    pub pitches: [f64; 4],
}

impl Default for Controls {
    fn default() -> Self {
        Self { speed: 356.0, rate: 44100.0, dynamics: 0.4, bed: 0.3, humanize: 0.5, pitches: [0.0; 4] }
    }
}

/// How a piece is composed, each from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Form {
    /// How many instruments play and how few notes are rests.
    pub density: f64,
    /// How much comes round: no motifs at 0, a motif to each section at a half, and sections
    /// sharing themes above.
    pub patterns: f64,
    /// How short movements and sections are.
    pub change: f64,
    /// How even their lengths are: at 1 all alike, a pulse.
    pub regularity: f64,
    /// How deep vibrato and tremolo are, and how far copies are apart.
    pub motion: f64,
}

impl Default for Form {
    fn default() -> Self {
        Self { density: 0.5, patterns: 0.5, change: 0.5, regularity: 0.0, motion: 0.5 }
    }
}

impl Form {
    /// How likely something is that was `chance` likely at a density of a half: nearly never at
    /// 0, and always at 1.
    fn likely(&self, chance: f64) -> f64 {
        if self.density <= 0.5 {
            chance * (0.15 + 0.85 * 2.0 * self.density)
        } else {
            chance + (1.0 - chance) * (2.0 * self.density - 1.0)
        }
    }
}

/// What a hologram is made from: a piece, where in it the first sample is, in seconds of the
/// piece, and its controls.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Settings {
    pub seed: u64,
    pub form: Form,
    pub position: f64,
    pub controls: Controls,
}

/// splitmix64's finalizer.
fn mix(x: u64) -> u64 {
    let x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    let x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// Numbers drawn one after another from a place in the piece.
struct Draw(u64);

impl Draw {
    fn of(seed: u64, keys: [u64; 4]) -> Self {
        Self(keys.iter().fold(mix(seed), |h, &k| mix(h ^ mix(k))))
    }

    /// From 0 up to 1.
    fn unit(&mut self) -> f64 {
        self.0 = mix(self.0);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.unit()
    }

    /// Between two, evenly in ratio.
    fn log(&mut self, low: f64, high: f64) -> f64 {
        low * pow(high / low, self.unit())
    }

    fn pick(&mut self, of: usize) -> usize {
        ((self.unit() * of as f64) as usize).min(of - 1)
    }

    fn among<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.pick(of.len())]
    }

    fn chance(&mut self, of: f64) -> bool {
        self.unit() < of
    }
}

/// The sine of so many cycles: the cycles brought within a quarter either side of nothing, and
/// Taylor's series to the eleventh power, within 4 millionths.
#[inline(always)]
fn wave(cycles: f64) -> f64 {
    let x = cycles - (cycles + 0.5).floor();
    let x = if x > 0.25 {
        0.5 - x
    } else if x < -0.25 {
        -0.5 - x
    } else {
        x
    };
    let y = TAU * x;
    let y2 = y * y;
    y * (1.0
        + y2 * (-1.0 / 6.0 + y2 * (1.0 / 120.0 + y2 * (-1.0 / 5040.0 + y2 * (1.0 / 362_880.0 - y2 / 39_916_800.0)))))
}

const SCALES: [&[i32]; 8] = [
    &[0, 2, 4, 5, 7, 9, 11],
    &[0, 2, 3, 5, 7, 8, 10],
    &[0, 2, 3, 5, 7, 9, 10],
    &[0, 2, 4, 6, 7, 9, 11],
    &[0, 2, 4, 7, 9],
    &[0, 3, 5, 7, 10],
    &[0, 2, 4, 6, 8, 10],
    &[0, 2, 3, 5, 7, 8, 11],
];

/// The semitones of a scale's degree, which may be below it or above.
fn degree(scale: &[i32], d: i32) -> i32 {
    let n = scale.len() as i32;
    scale[d.rem_euclid(n) as usize] + 12 * d.div_euclid(n)
}

/// The frequency nearest f that is heard at g when read at a speed and made at a rate: one for
/// which speed * f is a whole number of the rate above g, or below it.
fn snap(f: f64, g: f64, speed: f64, rate: f64) -> f64 {
    let x = speed * f;
    let above = (((x - g) / rate + 0.5).floor() * rate + g) / speed;
    let below = (((x + g) / rate + 0.5).floor() * rate - g) / speed;
    let nearer = if (above - f).abs() <= (below - f).abs() { above } else { below };
    if nearer > 0.0 { nearer } else { above.max(below) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Drone,
    Pad,
    Melody,
    Arpeggio,
    Bell,
    Bass,
}

const INSTRUMENTS: [Kind; 9] = [
    Kind::Drone,
    Kind::Drone,
    Kind::Pad,
    Kind::Pad,
    Kind::Melody,
    Kind::Melody,
    Kind::Arpeggio,
    Kind::Bell,
    Kind::Bass,
];
/// How many of them are drones, the first.
const DRONES: usize = 2;

/// Beats in a movement of the piece's own length, for each of its `sections`, and in the shortest
/// section a movement is cut into.
const SECTION: f64 = 32.0;
const SHORTEST: f64 = 8.0;
/// How much louder a sudden loud section is than its own loudness: 4 dB (Rory, 12 November 2026,
/// of 12 dB: "they can still exist, but they should be... only a bit louder").
const BUMP: f64 = 1.585;
/// The most partials of a note, and copies of it.
const PARTIALS: usize = 12;
const COPIES: usize = 3;
/// The piece's own highest partial, in hertz.
const HIGHEST: f64 = 18000.0;
/// The movement a drone's sound is drawn for: none, as it is the piece's.
const ALWAYS: u64 = u64::MAX;

/// A value from 0 to 1 that wanders without coming round, a new one each whole number of x.
fn wander(key: u64, x: f64) -> f64 {
    let whole = x.floor();
    let at = |i: f64| Draw::of(key, [i as i64 as u64, 0, 0, 0]).unit();
    let u = x - whole;
    let (a, b) = (at(whole), at(whole + 1.0));
    a + (b - a) * u * u * (3.0 - 2.0 * u)
}

/// A section of the piece: which, of which movement, and from when to when in seconds.
#[derive(Clone, Copy)]
struct Section {
    id: u64,
    movement: u64,
    start: f64,
    end: f64,
}

/// How an instrument sounds through a movement.
#[derive(Clone, Copy)]
struct Sound {
    plays: bool,
    partials: usize,
    amps: [f64; PARTIALS],
    ratios: [f64; PARTIALS],
    copies: usize,
    detune: [f64; COPIES],
    pan: [f64; COPIES],
    vibrato_rate: f64,
    /// As a share of the frequency.
    vibrato: f64,
    tremolo_rate: f64,
    tremolo: f64,
    attack: f64,
    release: f64,
    /// Seconds a struck note falls away in; 0 for one that is held.
    decay: f64,
    level: f64,
    octave: i32,
    rests: f64,
    motif: i64,
    /// What the tremolo wanders by, where it is not a wave.
    wanders: Option<u64>,
}

/// A note of the piece, all of it that does not move as it sounds.
#[derive(Clone, Copy)]
struct Playing {
    sound: Sound,
    bell: bool,
    /// When it begins on the grid, how far off it at a humanize of 1, and how long it is held.
    start: f64,
    off: f64,
    length: f64,
    /// Its frequency as written, and how fast it bends, as a share of it a second.
    f: f64,
    bend: f64,
    level: f64,
    /// For a pad, which of the pitches asked for it goes to, 0 up to 1 among them, and in which
    /// octave, as a ratio.
    goes: Option<(f64, f64)>,
}

/// A tone asked for: a drone's sound, and how far its copies are apart and how fast its tremolo
/// wanders, in hertz as heard.
#[derive(Clone, Copy)]
struct Tone {
    sound: Sound,
    f: f64,
    apart: [f64; COPIES],
    tremolo: f64,
}

/// A piece: all of it that is the seed's alone.
#[derive(Clone)]
pub struct Piece {
    seed: u64,
    form: Form,
    /// Middle C, in hertz.
    c4: f64,
    key: i32,
    scale: usize,
    /// Seconds.
    beat: f64,
    sections: i64,
    /// Beats to a note, for each instrument.
    beats: [f64; INSTRUMENTS.len()],
    /// The drones that play, each with its frequency.
    drones: [Option<(Sound, f64)>; DRONES],
    tones: [Tone; 4],
}

impl Piece {
    pub fn new(seed: u64, form: Form) -> Self {
        let mut d = Draw::of(seed, [0, 0, 0, 0]);
        let a4 = 440.0 * pow(2.0, d.range(-0.5, 0.5) / 12.0);
        let c4 = a4 * pow(2.0, -9.0 / 12.0);
        let key = d.pick(12) as i32;
        let scale = d.pick(SCALES.len());
        let beat = d.log(0.35, 1.4);
        let sections = 4 + d.pick(9) as i64;
        let mut beats = [SECTION; INSTRUMENTS.len()];
        for (beats, kind) in beats.iter_mut().zip(INSTRUMENTS) {
            *beats = match kind {
                Kind::Drone => SECTION,
                Kind::Pad => d.among(&[4.0, 8.0, 16.0]),
                Kind::Melody => d.among(&[1.0, 2.0, 4.0]),
                Kind::Arpeggio => d.among(&[0.25, 0.5]),
                Kind::Bell | Kind::Bass => d.among(&[2.0, 4.0, 8.0]),
            };
        }
        let plays = [d.chance(form.likely(0.7)), d.chance(form.likely(0.7))];
        let at = |semitones: i32| c4 * pow(2.0, f64::from(semitones) / 12.0);
        let drones = [0, 1].map(|drone| {
            let sound = sound(seed, &form, Kind::Drone, drone as u64, ALWAYS);
            plays[drone].then(|| (sound, at(key + [0, 7][drone] + 12 * sound.octave)))
        });
        let tones = [0, 1, 2, 3].map(|tone| {
            let sound = sound(seed, &form, Kind::Drone, 40 + tone, ALWAYS);
            let mut d = Draw::of(seed, [41, tone, 0, 0]);
            let mut apart = [0.0; COPIES];
            for apart in &mut apart[1..sound.copies] {
                *apart = d.range(-3.0, 3.0);
            }
            Tone { sound, f: at(key + 12 * sound.octave), apart, tremolo: d.range(0.2, 4.0) }
        });
        Self { seed, form, c4, key, scale, beat, sections, beats, drones, tones }
    }

    /// The section the piece is in at t.
    fn section(&self, t: f64) -> Section {
        let seed = self.seed;
        let (form, pace) = (self.form, pow(4.0, 1.0 - 2.0 * self.form.change));
        let length = SECTION * self.sections as f64 * self.beat * pace;
        let uneven = 1.0 - form.regularity;
        let edge = |k: f64| (k + 0.8 * uneven * Draw::of(seed, [10, k as i64 as u64, 0, 0]).unit()) * length;
        let k = (t / length).floor();
        let k = if t < edge(k) { k - 1.0 } else { k };
        let movement = k as i64 as u64;
        let (mut start, mut end, mut id) = (edge(k), edge(k + 1.0), mix(movement));
        for _ in 0..5 {
            let mut d = Draw::of(seed, [11, id, 0, 0]);
            if end - start < 2.0 * SHORTEST * self.beat * pace || !d.chance(0.85 + 0.15 * form.regularity) {
                break;
            }
            let cut = start + (end - start) * (0.5 + uneven * (d.range(0.25, 0.75) - 0.5));
            if t < cut {
                (end, id) = (cut, mix(id ^ 1));
            } else {
                (start, id) = (cut, mix(id ^ 2));
            }
        }
        Section { id, movement, start, end }
    }

    /// What a section's chord and motifs are drawn by: itself, or with more patterns one of its
    /// movement's three themes.
    fn theme(&self, section: Section) -> u64 {
        let mut d = Draw::of(self.seed, [51, section.id, 0, 0]);
        if d.chance(2.0 * self.form.patterns - 1.0) {
            mix(section.movement ^ mix(d.pick(3) as u64))
        } else {
            section.id
        }
    }

    /// A movement's key, in semitones from C, and its scale.
    fn movement(&self, movement: u64) -> (i32, usize) {
        let mut d = Draw::of(self.seed, [2, movement, 0, 0]);
        let key = self.key + d.among(&[0, 0, 0, 0, 5, 7, 2, -3, -5, 1]);
        let scale = if d.chance(0.7) { self.scale } else { d.pick(SCALES.len()) };
        (key, scale)
    }

    /// A section's chord, as the degree it stands on.
    fn chord(&self, section: u64) -> i32 {
        Draw::of(self.seed, [3, section, 0, 0]).among(&[0, 0, 3, 4, 5, 1, 2])
    }

    /// A section's own loudness, as a gain.
    fn loud(&self, section: u64, dynamics: f64) -> f64 {
        let mut d = Draw::of(self.seed, [4, section, 0, 0]);
        let gain = pow(10.0, -18.0 * dynamics * d.unit() / 20.0);
        if d.chance(0.03 * dynamics) { BUMP * gain } else { gain }
    }

    /// An instrument's note of a number, if there is one.
    fn note(&self, instrument: usize, i: i64) -> Option<Playing> {
        let kind = INSTRUMENTS[instrument];
        let length = self.beats[instrument] * self.beat;
        let start = i as f64 * length;
        let section = self.section(start + 1e-9);
        let sound = sound(self.seed, &self.form, kind, instrument as u64, section.movement);
        if !sound.plays {
            return None;
        }
        let place = (i - (section.start / length).floor() as i64).rem_euclid(sound.motif);
        let off = Draw::of(self.seed, [30 + instrument as u64, i as u64, 0, 0]).range(-0.5, 0.5) * length;
        // What the note is drawn by: its section's theme and its place in the motif; or, with
        // fewer patterns, itself alone.
        let theme = self.theme(section);
        let alone =
            Draw::of(self.seed, [50 + instrument as u64, i as u64, 0, 0]).chance(1.0 - 2.0 * self.form.patterns);
        let which = if alone { [theme, i as u64, 1] } else { [theme, place as u64, 0] };
        let mut d = Draw::of(self.seed, [5 + instrument as u64, which[0], which[1], which[2]]);
        if d.chance(1.0 - self.form.likely(1.0 - sound.rests)) {
            return None;
        }
        let chord = self.chord(theme);
        let (key, scale) = self.movement(section.movement);
        let (mut octave, mut bend) = (sound.octave, 0.0);
        let step = match kind {
            Kind::Drone => 0,
            Kind::Pad => chord + d.among(&[0, 2, 4, 6]),
            Kind::Melody => {
                octave += d.pick(2) as i32;
                if d.chance(0.2) {
                    bend = d.range(-0.03, 0.03) / length;
                }
                chord + d.pick(8) as i32
            }
            Kind::Arpeggio => chord + 2 * (place % 4) as i32 + d.among(&[0, 0, 7]),
            Kind::Bell => d.pick(10) as i32,
            Kind::Bass => chord,
        };
        let semitones = key + degree(SCALES[scale], step) + 12 * octave;
        let f = self.c4 * pow(2.0, f64::from(semitones) / 12.0);
        let level = sound.level * d.range(0.5, 1.0);
        let goes = (kind == Kind::Pad).then(|| (d.unit(), d.among(&[1.0, 2.0])));
        Some(Playing { sound, bell: kind == Kind::Bell, start, off, length, f, bend, level, goes })
    }
}

/// How an instrument sounds through a movement.
fn sound(seed: u64, form: &Form, kind: Kind, instrument: u64, movement: u64) -> Sound {
    let mut d = Draw::of(seed, [1, instrument, movement, 0]);
    let cents = |c: f64| pow(2.0, c / 1200.0);
    let mut s = Sound {
        plays: true,
        partials: 1,
        amps: [0.0; PARTIALS],
        ratios: [0.0; PARTIALS],
        copies: 1,
        detune: [1.0; COPIES],
        pan: [0.5; COPIES],
        vibrato_rate: 5.0,
        vibrato: 0.0,
        tremolo_rate: 1.0,
        tremolo: 0.0,
        attack: 0.003,
        release: 0.1,
        decay: 0.0,
        level: 0.5,
        octave: 0,
        rests: 0.0,
        motif: 1,
        wanders: (kind == Kind::Drone).then(|| mix(seed ^ mix(instrument))),
    };
    let (tilt, stretch);
    match kind {
        Kind::Drone => {
            s.partials = 3 + d.pick(8);
            tilt = d.range(0.8, 1.8);
            stretch = 1.0;
            s.copies = 1 + d.pick(3);
            s.tremolo_rate = d.log(0.03, 0.5);
            s.tremolo = d.range(0.0, 0.5);
            s.octave = -2 + d.pick(3) as i32;
        }
        Kind::Pad => {
            s.plays = d.chance(form.likely(0.8));
            s.partials = 2 + d.pick(9);
            tilt = d.range(1.0, 2.2);
            stretch = 1.0;
            s.copies = 2 + d.pick(2);
            s.vibrato_rate = d.range(4.0, 6.0);
            s.vibrato = cents(d.range(0.0, 6.0)) - 1.0;
            s.tremolo_rate = d.log(0.3, 6.0);
            s.tremolo = d.range(0.0, 0.4);
            s.attack = d.log(0.3, 4.0);
            s.release = d.log(0.5, 5.0);
            s.level = 0.6;
            s.octave = -1 + d.pick(3) as i32;
            s.rests = 0.15;
            s.motif = d.among(&[1, 2, 4]);
        }
        Kind::Melody => {
            s.plays = d.chance(form.likely(0.6));
            s.partials = 1 + d.pick(8);
            tilt = d.range(0.8, 2.0);
            stretch = 1.0;
            s.copies = 1 + d.pick(2);
            s.vibrato_rate = d.range(4.5, 7.0);
            s.vibrato = cents(d.range(0.0, 30.0)) - 1.0;
            s.tremolo_rate = d.log(2.0, 9.0);
            s.tremolo = d.range(0.0, 0.3);
            s.attack = d.log(0.01, 0.3);
            s.release = d.log(0.1, 1.5);
            s.octave = d.pick(3) as i32;
            s.rests = 0.25;
            s.motif = d.among(&[2, 3, 4, 6, 8]);
        }
        Kind::Arpeggio => {
            s.plays = d.chance(form.likely(0.5));
            s.partials = 1 + d.pick(6);
            tilt = d.range(1.0, 2.0);
            stretch = 1.0;
            s.decay = d.log(0.08, 0.6);
            s.octave = d.pick(3) as i32;
            s.rests = 0.1;
            s.motif = d.among(&[3, 4, 6, 8]);
        }
        Kind::Bell => {
            s.plays = d.chance(form.likely(0.5));
            s.partials = 4 + d.pick(5);
            tilt = d.range(0.3, 1.2);
            stretch = d.range(1.2, 2.0);
            s.decay = d.log(0.8, 6.0);
            s.level = 0.6;
            s.octave = 1 + d.pick(3) as i32;
            s.rests = 0.4;
            s.motif = d.among(&[2, 3, 5]);
        }
        Kind::Bass => {
            s.plays = d.chance(form.likely(0.6));
            s.partials = 2 + d.pick(5);
            tilt = d.range(1.2, 2.5);
            stretch = 1.0;
            s.attack = 0.02;
            s.release = d.log(0.1, 0.8);
            s.level = 0.7;
            s.octave = -3 + d.pick(2) as i32;
            s.rests = 0.1;
            s.motif = d.among(&[1, 2, 4]);
        }
    }
    let odd = d.chance(0.3);
    for k in 0..s.partials {
        let h = (k + 1) as f64;
        s.ratios[k] = pow(h, stretch);
        s.amps[k] = pow(h, -tilt) * d.range(0.4, 1.0) * if odd && k % 2 == 1 { 0.05 } else { 1.0 };
    }
    s.vibrato *= 2.0 * form.motion;
    s.tremolo = (s.tremolo * 2.0 * form.motion).min(1.0);
    let spread = d.range(2.0, 15.0);
    for c in 0..s.copies {
        s.detune[c] = if c == 0 { 1.0 } else { cents(2.0 * form.motion * spread * d.range(-1.0, 1.0)) };
        s.pan[c] = if s.copies == 1 { d.range(0.3, 0.7) } else { d.unit() };
    }
    s
}

/// Adds what a sound at f is at t, tau seconds after it began, its copies at `detune` and its
/// tremolo at so many a second.
#[allow(clippy::too_many_arguments)]
#[inline]
fn sing(
    sound: &Sound,
    detune: &[f64; COPIES],
    tremolo_rate: f64,
    bell: bool,
    f: f64,
    bend: f64,
    level: f64,
    t: f64,
    tau: f64,
    out: &mut (f64, f64),
) {
    let turn = tremolo_rate * t;
    let tremolo = 1.0 - sound.tremolo * sound.wanders.map_or(0.5 + 0.5 * wave(turn), |key| wander(key, turn));
    let wobble = sound.vibrato / (TAU * sound.vibrato_rate) * wave(sound.vibrato_rate * t);
    let gain = level * tremolo / (sound.copies as f64).sqrt();
    let along = tau + 0.5 * bend * tau * tau + wobble;
    for c in 0..sound.copies {
        let (mut sum, base) = (0.0, f * detune[c]);
        for k in 0..sound.partials {
            let fk = base * sound.ratios[k];
            if fk > HIGHEST {
                break;
            }
            let ring = if bell { exp(-tau * k as f64 * 0.5 / sound.decay) } else { 1.0 };
            sum += sound.amps[k] * ring * wave(fk * along);
        }
        out.0 += gain * sum * (1.0 - sound.pan[c]).sqrt();
        out.1 += gain * sum * sound.pan[c].sqrt();
    }
}

/// The notes of an instrument a reader remembers: the one sounding, the one before, and the one
/// after, which may have begun early.
const NEAR: usize = 3;

/// Reads a piece, remembering what it worked out for the notes sounding and the section it is
/// in. What it gives is the piece's alone: a reader that remembers nothing gives the same.
#[derive(Clone)]
pub struct Reader {
    notes: [[(i64, Option<Playing>); NEAR]; INSTRUMENTS.len() - DRONES],
    /// The section, the dynamics its loudness was worked out at, and its loudness and the next's.
    section: Option<(Section, f64, f64, f64)>,
    /// The movement the tones' levels are of, and the levels.
    levels: (u64, [f64; 4]),
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            notes: [[(i64::MIN, None); NEAR]; INSTRUMENTS.len() - DRONES],
            section: None,
            levels: (ALWAYS, [0.0; 4]),
        }
    }
}

impl Reader {
    /// The piece's sound at t seconds into it, left and right, for sample n of those made, which
    /// the bed is drawn by.
    pub fn read(&mut self, piece: &Piece, controls: &Controls, t: f64, n: u64) -> (f64, f64) {
        let mut out = (0.0, 0.0);
        for (sound, f) in piece.drones.iter().flatten() {
            sing(sound, &sound.detune, sound.tremolo_rate, false, *f, 0.0, sound.level, t, t, &mut out);
        }
        let (mut asked, mut places) = (0, [0; 4]);
        for (place, &pitch) in controls.pitches.iter().enumerate() {
            if pitch > 0.0 {
                places[asked] = place;
                asked += 1;
            }
        }
        for (instrument, notes) in self.notes.iter_mut().enumerate() {
            let instrument = instrument + DRONES;
            let i = (t / (piece.beats[instrument] * piece.beat)).floor() as i64;
            for i in i - 1..=i + 1 {
                let slot = &mut notes[i.rem_euclid(NEAR as i64) as usize];
                if slot.0 != i {
                    *slot = (i, piece.note(instrument, i));
                }
                let Some(note) = &slot.1 else { continue };
                let tau = t - note.start - controls.humanize * note.off;
                if tau < 0.0 {
                    continue;
                }
                let sound = &note.sound;
                let held = if sound.decay > 0.0 {
                    (tau / sound.attack).min(1.0) * exp(-tau / sound.decay)
                } else if tau > note.length {
                    (tau / sound.attack).min(1.0) * exp(-(tau - note.length) / sound.release)
                } else {
                    (tau / sound.attack).min(1.0)
                };
                if held < 1e-4 {
                    continue;
                }
                let f = match note.goes {
                    Some((which, octave)) if asked > 0 => {
                        let g = controls.pitches[places[((which * asked as f64) as usize).min(asked - 1)]] * octave;
                        snap(note.f, g, controls.speed, controls.rate)
                    }
                    _ => note.f,
                };
                let level = note.level * held;
                sing(sound, &sound.detune, sound.tremolo_rate, note.bell, f, note.bend, level, t, tau, &mut out);
            }
        }
        let section = match self.section {
            Some((section, ..)) if section.start <= t && t < section.end => section,
            _ => piece.section(t),
        };
        let (from, to) = match self.section {
            Some((was, dynamics, from, to)) if was.id == section.id && dynamics == controls.dynamics => (from, to),
            _ => {
                let next = piece.section(section.end + 1e-6);
                let (from, to) = (piece.loud(section.id, controls.dynamics), piece.loud(next.id, controls.dynamics));
                self.section = Some((section, controls.dynamics, from, to));
                (from, to)
            }
        };
        if asked > 0 {
            if self.levels.0 != section.movement {
                let level = |tone| Draw::of(piece.seed, [42, tone, section.movement, 0]).range(0.4, 1.0);
                self.levels = (section.movement, [0, 1, 2, 3].map(level));
            }
            // A tone asked for: a drone moved to be heard there, its copies and its tremolo a few
            // hertz as heard, not as played, so that it is one tone.
            for (place, (tone, &pitch)) in piece.tones.iter().zip(&controls.pitches).enumerate() {
                if pitch <= 0.0 {
                    continue;
                }
                let f = snap(tone.f, pitch, controls.speed, controls.rate);
                let detune = tone.apart.map(|apart| 1.0 + apart / (controls.speed * f));
                let level = tone.sound.level * self.levels.1[place];
                sing(&tone.sound, &detune, tone.tremolo / controls.speed, false, f, 0.0, level, t, t, &mut out);
            }
        }
        let mut noise = Draw::of(piece.seed, [9, n, 0, 0]);
        let bed = 0.5 * controls.bed;
        out.0 += bed * noise.range(-1.0, 1.0);
        out.1 += bed * noise.range(-1.0, 1.0);
        let gain = 0.3 * (from + (to - from) * (t - section.start) / (section.end - section.start));
        (gain * out.0, gain * out.1)
    }
}

/// The samples the player's sinc is across, and half of them, which is how late it is.
const TAPS: usize = 16;
const HALF: usize = TAPS / 2;

/// Plays a piece at a speed that may move, made at the controls' rate and given at the host's.
#[derive(Clone)]
pub struct Player {
    reader: Reader,
    /// Seconds of the piece gone by, and samples made.
    t: f64,
    n: u64,
    /// The last samples made, oldest first, and how far past the middle of them the host is.
    made: [[f64; 2]; TAPS],
    past: f64,
}

impl Default for Player {
    fn default() -> Self {
        Self { reader: Reader::default(), t: 0.0, n: 0, made: [[0.0; 2]; TAPS], past: 0.0 }
    }
}

impl Player {
    /// Back to the start, with nothing made.
    pub fn restart(&mut self) {
        (self.t, self.n, self.made, self.past) = (0.0, 0, [[0.0; 2]; TAPS], 0.0);
    }

    fn make(&mut self, piece: &Piece, controls: &Controls, position: f64) -> (f64, f64) {
        let made = self.reader.read(piece, controls, position + self.t, self.n);
        self.t += controls.speed / controls.rate;
        self.n += 1;
        made
    }

    /// The next sample at a host's rate, left and right, the piece read from `position` seconds
    /// into it on.
    pub fn next(&mut self, piece: &Piece, controls: &Controls, position: f64, host: f64) -> (f32, f32) {
        if host == controls.rate {
            let made = self.make(piece, controls, position);
            return (made.0 as f32, made.1 as f32);
        }
        self.past += controls.rate / host;
        while self.past >= 1.0 {
            let made = self.make(piece, controls, position);
            self.made.copy_within(1.., 0);
            self.made[TAPS - 1] = [made.0, made.1];
            self.past -= 1.0;
        }
        // A sinc as wide as the lower of the two rates passes, under a Hann window, its weights
        // made to sum to 1.
        let narrow = (host / controls.rate).min(1.0);
        let (mut left, mut right, mut all) = (0.0, 0.0, 0.0);
        for (j, made) in self.made.iter().enumerate() {
            let d = (HALF - 1) as f64 + self.past - j as f64;
            let x = narrow * d;
            let sinc = if x.abs() < 1e-9 { 1.0 } else { wave(x / 2.0) / (TAU / 2.0 * x) };
            let weight = sinc * (0.5 + 0.5 * wave(d / (2.0 * HALF as f64) + 0.25));
            left += weight * made[0];
            right += weight * made[1];
            all += weight;
        }
        ((left / all) as f32, (right / all) as f32)
    }
}

/// A hologram: a piece, and where and how it is read.
pub struct Hologram {
    settings: Settings,
    piece: Piece,
}

impl Hologram {
    pub fn new(settings: Settings) -> Self {
        Self { settings, piece: Piece::new(settings.seed, settings.form) }
    }

    /// The sample of a number, left and right: any, at any time.
    pub fn sample(&self, n: u64) -> (f32, f32) {
        let controls = &self.settings.controls;
        let t = self.settings.position + n as f64 * controls.speed / controls.rate;
        let (left, right) = Reader::default().read(&self.piece, controls, t, n);
        (left as f32, right as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seeded(seed: u64) -> Settings {
        Settings { seed, ..Settings::default() }
    }

    #[test]
    fn any_sample_at_any_time() {
        let hologram = Hologram::new(seeded(3));
        let forwards: Vec<_> = (0..2000).map(|n| hologram.sample(n)).collect();
        let again = Hologram::new(seeded(3));
        for n in (0..2000).rev() {
            assert_eq!(again.sample(n), forwards[n as usize], "sample {n}");
        }
    }

    #[test]
    fn a_reader_that_remembers_reads_as_one_that_does_not() {
        let controls = Controls { pitches: [55.0, 0.0, 110.0, 0.0], ..Controls::default() };
        let settings = Settings { seed: 5, form: Form::default(), position: 1234.5, controls };
        let (hologram, mut reader) = (Hologram::new(settings), Reader::default());
        for n in 0..30000 {
            let t = settings.position + n as f64 * controls.speed / controls.rate;
            let (left, right) = reader.read(&hologram.piece, &controls, t, n);
            assert_eq!((left as f32, right as f32), hologram.sample(n), "sample {n}");
        }
    }

    #[test]
    fn a_player_at_another_rate_is_as_loud() {
        let (piece, controls) = (Piece::new(2, Form::default()), Controls { dynamics: 0.0, ..Controls::default() });
        let loud = |host: f64| {
            let mut player = Player::default();
            let heard = (0..host as usize).map(|_| f64::from(player.next(&piece, &controls, 0.0, host).0).powi(2));
            (heard.sum::<f64>() / host).sqrt()
        };
        let (own, other, lower) = (loud(44100.0), loud(48000.0), loud(32000.0));
        assert!((other / own - 1.0).abs() < 0.1, "{own} at its own rate, {other} at 48000");
        assert!(lower < own && lower > 0.5 * own, "{own} at its own rate, {lower} at 32000");
    }

    #[test]
    fn the_sine_is_within_4_millionths() {
        for k in -4000..4000 {
            let cycles = f64::from(k) / 1000.0 + 0.000_37;
            assert!((wave(cycles) - libm::sin(TAU * cycles)).abs() < 4e-6, "at {cycles}");
        }
    }

    /// The sections of a piece from the start for so many seconds.
    fn sections(piece: &Piece, seconds: f64) -> Vec<Section> {
        let mut sections = vec![piece.section(0.0)];
        while sections[sections.len() - 1].end < seconds {
            sections.push(piece.section(sections[sections.len() - 1].end + 1e-6));
        }
        sections
    }

    #[test]
    fn the_form_composes_the_piece() {
        let piece = |form| Piece::new(7, form);
        let rms = |form| {
            let (piece, controls, mut reader) =
                (piece(form), Controls { bed: 0.0, dynamics: 0.0, ..Controls::default() }, Reader::default());
            let heard = (0..40000u64).map(|n| reader.read(&piece, &controls, n as f64 * 356.0 / 44100.0, n).0.powi(2));
            (heard.sum::<f64>() / 40000.0).sqrt()
        };
        // Denser is more sounding at once.
        let (sparse, dense) =
            (rms(Form { density: 0.0, ..Form::default() }), rms(Form { density: 1.0, ..Form::default() }));
        assert!(dense > 2.0 * sparse, "{sparse} sparse, {dense} dense");
        // With all the regularity there is, sections are of a length; with none, far from it.
        let lengths = |form| sections(&piece(form), 3000.0).iter().map(|s| s.end - s.start).collect::<Vec<_>>();
        let spread = |lengths: &[f64]| {
            lengths.iter().fold(0.0f64, |m, &l| m.max(l)) / lengths.iter().fold(f64::MAX, |m, &l| m.min(l))
        };
        assert!(spread(&lengths(Form { regularity: 1.0, ..Form::default() })) < 1.0001);
        assert!(spread(&lengths(Form::default())) > 4.0);
        // More change is shorter sections.
        let count = |change| lengths(Form { change, ..Form::default() }).len();
        assert!(
            count(1.0) > 3 * count(0.5) && count(0.5) > 3 * count(0.0),
            "{} {} {}",
            count(0.0),
            count(0.5),
            count(1.0)
        );
        // With all the patterns there are, a movement's sections share three themes; at a half each has its own.
        let themes = |patterns| {
            let piece = piece(Form { patterns, change: 1.0, ..Form::default() });
            let all = sections(&piece, 3000.0);
            let mut themes: Vec<u64> = all.iter().map(|&s| piece.theme(s)).collect();
            themes.sort_unstable();
            themes.dedup();
            (themes.len(), all.len())
        };
        let ((shared, of), (own, sections)) = (themes(1.0), themes(0.5));
        assert_eq!(own, sections);
        assert!(shared * 3 < of, "{shared} themes among {of} sections");
    }

    #[test]
    fn a_snapped_note_is_heard_where_asked() {
        for (f, g, speed) in [(130.8, 55.0, 356.0), (440.0, 110.0, 1000.0), (60.0, 261.6, 60.0), (2000.0, 41.2, 3000.0)]
        {
            let rate = 44100.0;
            let snapped = snap(f, g, speed, rate);
            assert!((snapped - f).abs() <= rate / speed / 2.0 + 1e-9, "{f} moved to {snapped}");
            for harmonic in 1..=4 {
                let turned = (speed * snapped * f64::from(harmonic)).rem_euclid(rate);
                let heard = turned.min(rate - turned);
                assert!((heard - g * f64::from(harmonic)).abs() < 1e-6, "{f} at {speed}: heard at {heard}");
            }
        }
    }

    #[test]
    fn seeds_are_apart_and_bounded() {
        let of = |seed| {
            let controls = Controls { dynamics: 0.0, ..Controls::default() };
            let hologram = Hologram::new(Settings { seed, controls, ..Settings::default() });
            (0..20000).map(|n| hologram.sample(n).0).collect::<Vec<_>>()
        };
        let (a, b) = (of(1), of(2));
        assert_ne!(a, b);
        for sound in [a, b] {
            let peak = sound.iter().fold(0.0f32, |peak, x| peak.max(x.abs()));
            assert!(peak > 0.01 && peak < 4.0, "peak {peak}");
        }
    }
}
