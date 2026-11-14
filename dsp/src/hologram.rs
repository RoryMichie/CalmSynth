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
//! * a note that glides is a chirp, turning back wherever it folds;
//! * a drum, over in a few samples, is a click;
//! * vibrato and tremolo, a few hertz in the piece, are FM and AM at big_r times that, in the
//!   kilohertz: sidebands, the metal in it;
//! * a chorus's copies, a fraction of a hertz apart, are lines tens or hundreds of hertz apart;
//! * a motif played round and round is a little rhythm of blips.
//!
//! The piece is a function of the seed and the time alone, so any sample may be asked for at any
//! time ([`Hologram::sample`]), and a rendering is the same in any blocks. Under it all are the
//! piece's tuning, tempo, and ground. It is in movements, each with a key, a scale, the
//! instruments that play, and how each sounds; and a movement is in sections, each with a chord
//! and a loudness. Eleven instruments: two pads, two melodies, an arpeggio, a bell, a bass, two
//! of noise, a drum, and a voice that glides, each playing a motif of a few notes over and over
//! within a section. A note is a sum of sines worked out in closed form from its start, so nothing
//! is kept from sample to sample; a note of noise is values drawn by the sample's number.
//!
//! The ground is in the place of the piece's two drones, which were the ring in it (Rory, 14
//! November 2026: "a ring at a constant note which kicks in at a certain density... too
//! piercing"): a drone's partials folded each to wherever it fell, mostly high as hertz go, and
//! stayed there for the whole piece, and whether a seed had one was a draw against the density.
//! The benchmark, Almost in F read 356 times too fast, has a drone that is liked: lines 88.7 Hz
//! apart from 154 to 953 Hz, the loudest from 333 to 686, set off from the harmonics of 88.7 by
//! 66 Hz, and steady through all of it. So the ground is made as heard and not folded
//! ([`ground`]): ten lines the piece's key apart, 65 to 123 Hz, about a middle of 220 to 620 Hz,
//! each seed's set off its own way and swelling slowly; and over it, in a section, up to two
//! tones in the movement's scale from 260 to 2400 Hz, which come and go with the section, long
//! and short as sections are. It goes by the samples made and not the piece's time, so it is
//! where it is at any speed, and a speed that moves does not break it.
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
//! tremolo are and how far copies are apart, none at 0 and twice at 1.
//!
//! Four more make it more unlike itself (Rory, 14 November 2026: "a lack of novelty... we could
//! have more variance and don't"; of the benchmark, "mostly bleeps and blips, just very chaotic...
//! some noise-like bits in there, a lot of the time"). Against the benchmark the piece was too
//! clean: stacks of sines with hard edges and silence between, where the benchmark has clicks
//! some 30 times a second, noise between its tones, and things of every length at once. Noise,
//! clicks, and glides are how many movements have each: three in five at a half, none at 0, all
//! at 1; glides is also how often and how far a melody bends. Variety is how far movements
//! differ: each is denser or sparser than the piece by up to 0.7 ([`Form::through`]); each
//! instrument's notes are up to 8 times as long or as short from a movement to the next
//! ([`Piece::gear`]), a note of another pace's grid not played; and three movements in five have
//! a colour ([`colour`]), a band as heard that what folds into keeps its level and the rest
//! loses up to 26 dB, which no filter after the kit can do, as it is each movement's own. At a
//! variety of 0 every movement is composed alike, as all were.
//!
//! A movement variety makes busier is not louder for it (Rory, 15 November 2026, of dynamics at
//! 0: "there is too much I think--some elements are now too loud, though the quietest ones are
//! fine"): its notes are turned down to as loud as they would be together were every movement
//! composed alike, or as the piece's movements usually are, whichever is louder, and none is
//! turned up ([`Piece::even`]). So how far loud is from quiet is the dynamics' to say.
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
//! the ground's lines evenly apart, low, and heard where they are at two speeds, noise, clicks,
//! and glides in as many movements as asked, variety none at 0 and making no movement louder,
//! seeds apart, and bounded.

use std::f64::consts::TAU;

use libm::{exp, log2, pow};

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
    /// The ground under the piece, 0 to 1: its low drone and the tones that call over it.
    pub ground: f64,
}

impl Default for Controls {
    fn default() -> Self {
        Self { speed: 356.0, rate: 44100.0, dynamics: 0.4, bed: 0.3, humanize: 0.5, pitches: [0.0; 4], ground: 0.5 }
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
    /// How many movements have bursts of noise in them: none at 0, all at 1.
    pub noise: f64,
    /// How many movements have clicks in them.
    pub clicks: f64,
    /// How many movements have a voice that glides, and how often and how far a melody bends.
    pub glides: f64,
    /// How far movements differ in pace: at 0 every instrument's notes are of one length
    /// throughout, and at 1 up to 8 times as long or as short from a movement to the next.
    pub variety: f64,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            density: 0.5,
            patterns: 0.5,
            change: 0.5,
            regularity: 0.0,
            motion: 0.5,
            noise: 0.5,
            clicks: 0.5,
            glides: 0.5,
            variety: 0.5,
        }
    }
}

impl Form {
    /// The form through a movement: with variety, some movements are denser than the piece and
    /// some sparser, by up to 0.7 at a variety of 1.
    fn through(&self, seed: u64, movement: u64) -> Self {
        if movement == ALWAYS {
            return *self;
        }
        let by = 0.7 * self.variety * Draw::of(seed, [82, movement, 0, 0]).range(-1.0, 1.0);
        Self { density: (self.density + by).clamp(0.0, 1.0), ..*self }
    }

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

/// How likely something is that is `chance` likely with its setting at a half: never at 0, and
/// always at 1.
fn share(setting: f64, chance: f64) -> f64 {
    if setting <= 0.5 { chance * 2.0 * setting } else { chance + (1.0 - chance) * (2.0 * setting - 1.0) }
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
    Noise,
    Click,
    Sweep,
}

const INSTRUMENTS: [Kind; 13] = [
    Kind::Drone,
    Kind::Drone,
    Kind::Pad,
    Kind::Pad,
    Kind::Melody,
    Kind::Melody,
    Kind::Arpeggio,
    Kind::Bell,
    Kind::Bass,
    Kind::Noise,
    Kind::Noise,
    Kind::Click,
    Kind::Sweep,
];
/// How many of them are drones, the first, which no longer play: the ground is in their place.
const DRONES: usize = 2;
/// The movements a piece's usual loudness is reckoned over.
const USUAL: u64 = 16;
/// The most lines of the ground's drone, and tones calling over it in a section.
const LINES: usize = 10;
const CALLS: usize = 2;
/// How loud the ground's drone is at a ground of 1.
const GROUND: f64 = 0.8;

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
    /// For noise: how many samples as heard each of its values is held, and the frequency as
    /// heard it is about, 0 for about none.
    hold: f64,
    centre: f64,
    /// Its movement's colour: the frequency as heard its partials are loudest about, how far
    /// either side of it they are half as loud, in hertz, and how far the rest are brought down,
    /// 0 for not at all.
    colour: (f64, f64, f64),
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
    /// The movement it is of.
    movement: u64,
    /// For a pad, which of the pitches asked for it goes to, 0 up to 1 among them, and in which
    /// octave, as a ratio.
    goes: Option<(f64, f64)>,
    /// For noise: what it is drawn by, how long each value is held, and the frequency it is about.
    noise: Option<(u64, f64, f64)>,
}

/// The ground: a drone of lines evenly apart, as heard, and what tones calling over it are tuned to.
#[derive(Clone, Copy)]
struct Ground {
    /// The piece's key as heard, in hertz, which the lines are apart by.
    tonic: f64,
    /// Each line's frequency as heard, and its level left and right.
    lines: [(f64, f64, f64); LINES],
    /// How many times a second, as heard, each of three swells takes a new value.
    swells: [f64; 3],
}

/// A tone calling over the ground through a section, as heard.
#[derive(Clone, Copy)]
struct Call {
    f: f64,
    amps: [f64; 3],
    left: f64,
    right: f64,
    /// Seconds of the piece it comes and goes in.
    fade: f64,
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
    ground: Ground,
    tones: [Tone; 4],
    /// How loud a movement's instruments usually are together, were every movement composed
    /// alike ([`Piece::power`]).
    usual: f64,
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
                Kind::Noise => d.among(&[1.0, 2.0, 4.0, 8.0, 16.0]),
                Kind::Click => d.among(&[4.0, 8.0, 16.0]),
                Kind::Sweep => d.among(&[2.0, 4.0, 8.0]),
            };
        }
        let at = |semitones: i32| c4 * pow(2.0, f64::from(semitones) / 12.0);
        let ground = ground(seed, at(key) / 4.0);
        let tones = [0, 1, 2, 3].map(|tone| {
            let sound = sound(seed, &form, Kind::Drone, 40 + tone, ALWAYS);
            let mut d = Draw::of(seed, [41, tone, 0, 0]);
            let mut apart = [0.0; COPIES];
            for apart in &mut apart[1..sound.copies] {
                *apart = d.range(-3.0, 3.0);
            }
            Tone { sound, f: at(key + 12 * sound.octave), apart, tremolo: d.range(0.2, 4.0) }
        });
        let mut piece = Self { seed, form, c4, key, scale, beat, sections, beats, ground, tones, usual: 0.0 };
        let alike = Form { variety: 0.0, ..form };
        piece.usual = (0..USUAL).map(|movement| piece.power(&alike, movement, false)).sum::<f64>() / USUAL as f64;
        piece
    }

    /// How loud a movement's instruments are together in a form, as a power: reckoned from
    /// which play, how loud each is, how often it rests, and how long its notes ring, and so
    /// near enough to set one movement against another, not a measure.
    fn power(&self, form: &Form, movement: u64, geared: bool) -> f64 {
        let through = form.through(self.seed, movement);
        let mut power = 0.0;
        for (instrument, &kind) in INSTRUMENTS.iter().enumerate().skip(DRONES) {
            let sound = sound(self.seed, form, kind, instrument as u64, movement);
            if !sound.plays {
                continue;
            }
            let gear = if geared { self.gear(instrument, movement) } else { 0 };
            let length = self.beats[instrument] * self.beat * pow(2.0, f64::from(gear));
            // A struck note's power over its length: that of exp(-tau / decay), squared.
            let rings = if sound.decay > 0.0 {
                let x = 2.0 * length / sound.decay;
                (1.0 - exp(-x)) / x
            } else {
                1.0
            };
            let tone = if kind == Kind::Noise {
                1.0 / 3.0
            } else {
                sound.amps[..sound.partials].iter().map(|a| 0.5 * a * a).sum::<f64>()
            };
            // A note's level is drawn from a half of the sound's to the whole: 7/12 of its power.
            power += sound.level * sound.level * 7.0 / 12.0 * tone * rings * through.likely(1.0 - sound.rests);
        }
        power
    }

    /// What a movement's notes are turned down by, so that the movements variety makes busier
    /// are not louder for it: to as loud as it would be were every movement composed alike, or
    /// as the piece usually is, whichever is louder; and never up. 1 with no variety.
    fn even(&self, movement: u64) -> f64 {
        if self.form.variety <= 0.0 {
            return 1.0;
        }
        let alike = Form { variety: 0.0, ..self.form };
        let (own, is) = (self.power(&alike, movement, false), self.power(&self.form, movement, true));
        if is <= 0.0 { 1.0 } else { (own.max(self.usual) / is).sqrt().min(1.0) }
    }

    /// How many times over an instrument's notes are doubled in length through a movement, or
    /// halved.
    fn gear(&self, instrument: usize, movement: u64) -> i32 {
        let u = Draw::of(self.seed, [80, instrument as u64, movement, 0]).range(-1.0, 1.0);
        (u.signum() * pow(u.abs(), 1.5) * 3.0 * self.form.variety).round() as i32
    }

    /// The tones that call over the ground through a section.
    fn calls(&self, section: Section) -> [Option<Call>; CALLS] {
        let (key, scale) = self.movement(section.movement);
        let chord = self.chord(self.theme(section));
        [0, 1].map(|call| {
            let mut d = Draw::of(self.seed, [92, section.id, call, 0]);
            if !d.chance(self.form.through(self.seed, section.movement).likely(0.4)) {
                return None;
            }
            let semitones = key - self.key + degree(SCALES[scale], chord + d.among(&[0, 2, 4, 7]));
            let mut f = self.ground.tonic * pow(2.0, f64::from(semitones) / 12.0) * d.among(&[4.0, 8.0, 16.0]);
            while f > 2400.0 {
                f /= 2.0;
            }
            let (tilt, level, pan) = (d.range(1.5, 3.0), d.range(0.25, 0.6), d.range(0.15, 0.85));
            let amps = [1.0, pow(2.0, -tilt) * d.unit(), pow(3.0, -tilt) * d.unit()];
            let fade = d.log(0.6, 5.0).min(0.45 * (section.end - section.start));
            Some(Call { f, amps, left: level * (1.0 - pan).sqrt(), right: level * pan.sqrt(), fade })
        })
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
    fn note(&self, instrument: usize, gear: i32, i: i64) -> Option<Playing> {
        let kind = INSTRUMENTS[instrument];
        let length = self.beats[instrument] * self.beat * pow(2.0, f64::from(gear));
        let start = i as f64 * length;
        let section = self.section(start + 1e-9);
        // A note is its movement's: one of another pace's grid is not played.
        if self.gear(instrument, section.movement) != gear {
            return None;
        }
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
        if d.chance(1.0 - self.form.through(self.seed, section.movement).likely(1.0 - sound.rests)) {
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
                if d.chance(0.4 * self.form.glides) {
                    bend = 2.0 * self.form.glides * d.range(-0.03, 0.03) / length;
                }
                chord + d.pick(8) as i32
            }
            Kind::Arpeggio => chord + 2 * (place % 4) as i32 + d.among(&[0, 0, 7]),
            Kind::Bell | Kind::Click => d.pick(10) as i32,
            Kind::Bass => chord,
            Kind::Noise => 0,
            Kind::Sweep => {
                // By a fiftieth to two fifths of its pitch over its length, up or down: read at
                // a few hundred times too fast, a chirp across the whole of what is heard.
                bend = d.among(&[-1.0, 1.0]) * d.log(0.02, 0.4) / length;
                chord + d.pick(8) as i32
            }
        };
        let semitones = key + degree(SCALES[scale], step) + 12 * octave;
        let f = self.c4 * pow(2.0, f64::from(semitones) / 12.0);
        let level = sound.level * d.range(0.5, 1.0);
        let goes = (kind == Kind::Pad).then(|| (d.unit(), d.among(&[1.0, 2.0])));
        let noise = (kind == Kind::Noise).then(|| {
            let about = if sound.centre > 0.0 { sound.centre * pow(2.0, d.range(-0.7, 0.7)) } else { 0.0 };
            (mix(i as u64 ^ mix(instrument as u64)), sound.hold, about.min(20_000.0))
        });
        let bell = matches!(kind, Kind::Bell | Kind::Click);
        Some(Playing { sound, bell, start, off, length, f, bend, level, movement: section.movement, goes, noise })
    }
}

/// How an instrument sounds through a movement.
fn sound(seed: u64, form: &Form, kind: Kind, instrument: u64, movement: u64) -> Sound {
    let form = &form.through(seed, movement);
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
        hold: 1.0,
        centre: 0.0,
        colour: colour(seed, form, movement),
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
        Kind::Noise => {
            s.plays = d.chance(share(form.noise, 0.6));
            (tilt, stretch) = (1.0, 1.0);
            s.attack = 0.002;
            if d.chance(0.7) {
                s.decay = d.log(0.03, 2.0);
            } else {
                s.release = d.log(0.05, 0.5);
            }
            s.hold = d.among(&[1.0, 1.0, 2.0, 3.0, 4.0, 6.0, 9.0, 14.0, 22.0]);
            s.centre = if d.chance(0.6) { d.log(300.0, 14_000.0) } else { 0.0 };
            s.level = 0.65;
            s.rests = 0.45;
            s.motif = d.among(&[2, 3, 5, 8]);
        }
        Kind::Click => {
            s.plays = d.chance(share(form.clicks, 0.6));
            s.partials = 2 + d.pick(4);
            tilt = d.range(0.2, 1.0);
            stretch = d.range(1.3, 2.3);
            s.attack = 0.0005;
            s.decay = d.log(0.01, 0.2);
            s.level = 1.4;
            s.octave = -1 + d.pick(3) as i32;
            s.rests = 0.35;
            s.motif = d.among(&[3, 4, 5, 7, 8]);
        }
        Kind::Sweep => {
            s.plays = d.chance(share(form.glides, 0.5));
            s.partials = 1 + d.pick(3);
            tilt = d.range(1.2, 2.2);
            stretch = 1.0;
            s.attack = d.log(0.01, 0.2);
            s.release = d.log(0.05, 0.5);
            s.octave = d.pick(3) as i32;
            s.rests = 0.3;
            s.motif = d.among(&[1, 2, 3, 4, 6]);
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

/// A movement's colour: three in five have one, a band as heard that what folds into is as loud
/// as it was, and the rest quieter, the more so with more variety.
fn colour(seed: u64, form: &Form, movement: u64) -> (f64, f64, f64) {
    let mut d = Draw::of(seed, [81, movement, 0, 0]);
    if movement == ALWAYS || !d.chance(0.6) {
        return (0.0, 1.0, 0.0);
    }
    let about = d.log(250.0, 14_000.0);
    (about, about * d.range(0.4, 1.5), (form.variety * d.range(0.6, 1.9)).min(0.95))
}

/// A piece's ground: lines a tonic apart, as heard, about a middle, the loudest there; in one
/// seed in five harmonics of the tonic, in one an octave's odd harmonics, and otherwise set off
/// from them by a share of the tonic, as a folded note's are.
fn ground(seed: u64, tonic: f64) -> Ground {
    let mut d = Draw::of(seed, [90, 0, 0, 0]);
    let off = match d.pick(5) {
        0 | 1 => 0.0,
        2 => 0.5,
        _ => d.range(0.15, 0.85),
    };
    let (middle, width) = (d.log(220.0, 620.0), d.range(0.45, 0.9));
    let lowest = if off > 0.0 { 0.0 } else { 1.0 };
    let first = ((middle / tonic - off).round() - (LINES / 2) as f64 + 1.0).max(lowest);
    let mut lines = [(0.0, 0.0, 0.0); LINES];
    let mut power = 0.0;
    for (l, line) in lines.iter_mut().enumerate() {
        let f = tonic * (first + l as f64 + off);
        let octaves = log2(f / middle) / width;
        let (amp, pan) = (exp(-0.5 * octaves * octaves) * d.range(0.4, 1.0), d.range(0.2, 0.8));
        *line = (f, amp * (1.0 - pan).sqrt(), amp * pan.sqrt());
        power += amp * amp;
    }
    for line in &mut lines {
        (line.1, line.2) = (line.1 / power.sqrt(), line.2 / power.sqrt());
    }
    Ground { tonic, lines, swells: [d.log(0.5, 3.0), d.log(0.5, 3.0), d.log(0.5, 3.0)] }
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
    controls: &Controls,
    out: &mut (f64, f64),
) {
    let turn = tremolo_rate * t;
    let tremolo = 1.0 - sound.tremolo * sound.wanders.map_or(0.5 + 0.5 * wave(turn), |key| wander(key, turn));
    let wobble = sound.vibrato / (TAU * sound.vibrato_rate) * wave(sound.vibrato_rate * t);
    let (about, wide, depth) = sound.colour;
    let gain = level * tremolo / (sound.copies as f64).sqrt() / (1.0 - 0.3 * depth);
    let along = tau + 0.5 * bend * tau * tau + wobble;
    // How many times the rate a hertz of the piece is, as it is read now.
    let turns = controls.speed * (1.0 + bend * tau) / controls.rate;
    for c in 0..sound.copies {
        let (mut sum, base) = (0.0, f * detune[c]);
        for k in 0..sound.partials {
            let fk = base * sound.ratios[k];
            if fk > HIGHEST {
                break;
            }
            let mut ring = if bell { exp(-tau * k as f64 * 0.5 / sound.decay) } else { 1.0 };
            if depth > 0.0 {
                let x = fk * turns;
                let x = x - x.floor();
                let off = (controls.rate * x.min(1.0 - x) - about) / wide;
                ring *= 1.0 - depth + depth / (1.0 + off * off);
            }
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
    /// Each with its number and the pace it is of.
    notes: [[(i64, i32, Option<Playing>); NEAR]; INSTRUMENTS.len() - DRONES],
    /// The movement the instruments' paces are of, and each one's pace and its notes' length.
    gears: Option<(u64, [(i32, f64); INSTRUMENTS.len()])>,
    /// The section the calls are of, and the calls.
    calls: Option<(u64, [Option<Call>; CALLS])>,
    /// The section, the dynamics its loudness was worked out at, and its loudness and the next's.
    section: Option<(Section, f64, f64, f64)>,
    /// The movement the tones' levels are of, and the levels.
    levels: (u64, [f64; 4]),
    /// The last two movements notes were of, and what each one's are turned down by.
    evens: [(u64, f64); 2],
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            notes: [[(i64::MIN, 0, None); NEAR]; INSTRUMENTS.len() - DRONES],
            gears: None,
            calls: None,
            section: None,
            levels: (ALWAYS, [0.0; 4]),
            evens: [(ALWAYS, 1.0); 2],
        }
    }
}

impl Reader {
    /// The piece's sound at t seconds into it, left and right, for sample n of those made, which
    /// the bed is drawn by.
    pub fn read(&mut self, piece: &Piece, controls: &Controls, t: f64, n: u64) -> (f64, f64) {
        let mut out = (0.0, 0.0);
        let section = match self.section {
            Some((section, ..)) if section.start <= t && t < section.end => section,
            _ => piece.section(t),
        };
        let heard = n as f64 / controls.rate;
        if controls.ground > 0.0 {
            // The ground is made as heard, by the samples made and not the piece's time, so
            // that it is where it is at any speed.
            let ground = &piece.ground;
            let swell =
                [0, 1, 2].map(|s| 0.35 + 0.65 * wander(mix(piece.seed ^ (91 + s)), ground.swells[s as usize] * heard));
            for (l, &(f, left, right)) in ground.lines.iter().enumerate() {
                let line = controls.ground * GROUND * swell[l % 3] * wave(f * heard);
                out.0 += line * left;
                out.1 += line * right;
            }
            let calls = match self.calls {
                Some((id, calls)) if id == section.id => calls,
                _ => {
                    let calls = piece.calls(section);
                    self.calls = Some((section.id, calls));
                    calls
                }
            };
            for call in calls.iter().flatten() {
                let e = ((t - section.start).min(section.end - t) / call.fade).clamp(0.0, 1.0);
                let turn = call.f * heard;
                let sum = (0..3).map(|k| call.amps[k] * wave(turn * (k + 1) as f64)).sum::<f64>();
                let tone = controls.ground * e * e * (3.0 - 2.0 * e) * sum;
                out.0 += tone * call.left;
                out.1 += tone * call.right;
            }
        }
        let gears = match self.gears {
            Some((movement, gears)) if movement == section.movement => gears,
            _ => {
                let mut gears = [(0, 0.0); INSTRUMENTS.len()];
                for (instrument, gear) in gears.iter_mut().enumerate() {
                    let pace = piece.gear(instrument, section.movement);
                    *gear = (pace, piece.beats[instrument] * piece.beat * pow(2.0, f64::from(pace)));
                }
                self.gears = Some((section.movement, gears));
                gears
            }
        };
        let (mut asked, mut places) = (0, [0; 4]);
        for (place, &pitch) in controls.pitches.iter().enumerate() {
            if pitch > 0.0 {
                places[asked] = place;
                asked += 1;
            }
        }
        let evens = &mut self.evens;
        for (instrument, notes) in self.notes.iter_mut().enumerate() {
            let instrument = instrument + DRONES;
            let (gear, length) = gears[instrument];
            let i = (t / length).floor() as i64;
            for i in i - 1..=i + 1 {
                let slot = &mut notes[i.rem_euclid(NEAR as i64) as usize];
                if (slot.0, slot.1) != (i, gear) {
                    *slot = (i, gear, piece.note(instrument, gear, i));
                    if let Some(note) = &mut slot.2 {
                        // A note is as loud as its own movement's are, so none steps as it sounds.
                        if evens[0].0 != note.movement {
                            evens.swap(0, 1);
                            if evens[0].0 != note.movement {
                                evens[0] = (note.movement, piece.even(note.movement));
                            }
                        }
                        note.level *= evens[0].1;
                    }
                }
                let Some(note) = &slot.2 else { continue };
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
                if let Some((key, hold, about)) = note.noise {
                    // Values drawn every so many samples as heard, in a line from each to the
                    // next: the longer held, the duller; and about a frequency, by a sine at it.
                    let at = n as f64 / hold;
                    let (whole, u) = (at.floor(), at - at.floor());
                    let drawn = |j: f64| {
                        let mut d = Draw::of(piece.seed, [95, j as u64, key, 0]);
                        (d.range(-1.0, 1.0), d.range(-1.0, 1.0))
                    };
                    let (a, b) = (drawn(whole), drawn(whole + 1.0));
                    let ring = if about > 0.0 { 1.414 * wave(about * heard) } else { 1.0 };
                    out.0 += level * ring * (a.0 + (b.0 - a.0) * u);
                    out.1 += level * ring * (a.1 + (b.1 - a.1) * u);
                    continue;
                }
                sing(
                    sound,
                    &sound.detune,
                    sound.tremolo_rate,
                    note.bell,
                    f,
                    note.bend,
                    level,
                    t,
                    tau,
                    controls,
                    &mut out,
                );
            }
        }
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
                sing(
                    &tone.sound,
                    &detune,
                    tone.tremolo / controls.speed,
                    false,
                    f,
                    0.0,
                    level,
                    t,
                    t,
                    controls,
                    &mut out,
                );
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
            let (piece, controls, mut reader) = (
                piece(form),
                Controls { bed: 0.0, dynamics: 0.0, ground: 0.0, ..Controls::default() },
                Reader::default(),
            );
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

    /// How much of a sound is at a frequency, by Goertzel's sum, as an amplitude.
    fn at(sound: &[f64], hertz: f64, rate: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, &s) in sound.iter().enumerate() {
            re += s * wave(hertz * n as f64 / rate + 0.25);
            im += s * wave(hertz * n as f64 / rate);
        }
        2.0 * re.hypot(im) / sound.len() as f64
    }

    #[test]
    fn the_ground_is_heard_where_it_is_at_any_speed() {
        let piece = Piece::new(4, Form::default());
        let lines = piece.ground.lines;
        let loudest = lines.iter().fold(lines[0], |most, &line| if line.1 > most.1 { line } else { most });
        assert!(lines.windows(2).all(|pair| (pair[1].0 - pair[0].0 - piece.ground.tonic).abs() < 1e-9), "evenly apart");
        assert!(lines.iter().all(|line| line.0 < 2000.0), "low");
        let heard = |speed: f64, ground: f64| {
            let controls = Controls { speed, ground, bed: 0.0, dynamics: 0.0, ..Controls::default() };
            let mut reader = Reader::default();
            let left: Vec<f64> =
                (0..44100u64).map(|n| reader.read(&piece, &controls, n as f64 * speed / 44100.0, n).0).collect();
            at(&left, loudest.0, 44100.0)
        };
        for speed in [356.0, 1000.0] {
            let (with, without) = (heard(speed, 0.5), heard(speed, 0.0));
            assert!(with > 0.004 && with > 8.0 * without, "at {speed}: {with} with the ground, {without} without");
        }
    }

    #[test]
    fn noise_clicks_and_glides_are_in_as_many_movements_as_asked() {
        let plays = |form: Form, kind: Kind| {
            let instrument = INSTRUMENTS.iter().position(|&k| k == kind).unwrap() as u64;
            (0..200).filter(|&movement| sound(9, &form, kind, instrument, movement).plays).count()
        };
        let none = Form { noise: 0.0, clicks: 0.0, glides: 0.0, ..Form::default() };
        let all = Form { noise: 1.0, clicks: 1.0, glides: 1.0, ..Form::default() };
        for kind in [Kind::Noise, Kind::Click, Kind::Sweep] {
            assert_eq!(plays(none, kind), 0);
            assert_eq!(plays(all, kind), 200);
            let some = plays(Form::default(), kind);
            assert!(some > 70 && some < 150, "{some} of 200 movements at a half");
        }
    }

    #[test]
    fn variety_is_how_far_movements_differ() {
        let of = |variety| Piece::new(6, Form { variety, ..Form::default() });
        let gears = |piece: &Piece| (0..100).map(|movement| piece.gear(4, movement)).collect::<Vec<_>>();
        let (same, some, most) = (of(0.0), of(0.5), of(1.0));
        assert!(gears(&same).iter().all(|&gear| gear == 0));
        assert!(gears(&some).iter().all(|&gear| gear.abs() <= 2) && gears(&some).iter().any(|&gear| gear != 0));
        assert!(gears(&most).iter().any(|&gear| gear.abs() == 3));
        // With none, no movement is coloured or denser than another.
        for movement in 0..100 {
            assert_eq!(sound(6, &same.form, Kind::Pad, 2, movement).colour.2, 0.0);
            assert_eq!(same.form.through(6, movement), same.form);
        }
        let coloured = (0..100).filter(|&movement| sound(6, &some.form, Kind::Pad, 2, movement).colour.2 > 0.0).count();
        assert!(coloured > 40 && coloured < 80, "{coloured} of 100 movements coloured");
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

    #[test]
    fn variety_makes_no_movement_louder() {
        for seed in 0..6 {
            let piece = Piece::new(seed, Form { variety: 1.0, ..Form::default() });
            let alike = Form { variety: 0.0, ..piece.form };
            for movement in 0..40 {
                let (even, is) = (piece.even(movement), piece.power(&piece.form, movement, true));
                let most = piece.power(&alike, movement, false).max(piece.usual);
                assert!(even <= 1.0 && is * even * even <= most * 1.000_001, "{seed} {movement}: {even}");
            }
            assert!((0..40).any(|movement| piece.even(movement) < 0.9), "{seed}: some are turned down");
            let none = Piece::new(seed, alike);
            assert!((0..40).all(|movement| none.even(movement) == 1.0));
        }
    }
}
