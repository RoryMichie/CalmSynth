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
//! A prototype (Rory, 12 November 2026: "It might be easier to make a module in Rust rather than
//! use the code module"): no module plays it yet, and render/examples/hologram.rs renders it.
//! Tested below: any sample at any time, seeds apart, and bounded.

use std::f64::consts::TAU;

use libm::{exp, floor, pow, sin};

/// What a hologram is made from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Which piece.
    pub seed: u64,
    /// How many times too fast the piece is read.
    pub speed: f64,
    /// Where in the piece the first sample is, in seconds of the piece.
    pub position: f64,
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

impl Default for Settings {
    fn default() -> Self {
        Self { seed: 0, speed: 356.0, position: 0.0, rate: 44100.0, dynamics: 0.4, bed: 0.3, humanize: 0.5, pitches: [0.0; 4] }
    }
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
    let above = (floor((x - g) / rate + 0.5) * rate + g) / speed;
    let below = (floor((x + g) / rate + 0.5) * rate - g) / speed;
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

const INSTRUMENTS: [Kind; 9] =
    [Kind::Drone, Kind::Drone, Kind::Pad, Kind::Pad, Kind::Melody, Kind::Melody, Kind::Arpeggio, Kind::Bell, Kind::Bass];

/// Beats in a movement of the piece's own length, for each of its `sections`, and in the shortest
/// section a movement is cut into.
const SECTION: f64 = 32.0;
const SHORTEST: f64 = 8.0;
/// How much louder a sudden loud section is than its own loudness: 4 dB (Rory, 12 November 2026,
/// of 12 dB: "they can still exist, but they should be... only a bit louder").
const BUMP: f64 = 1.585;

/// A value from 0 to 1 that wanders without coming round, a new one each whole number of x.
fn wander(key: u64, x: f64) -> f64 {
    let whole = floor(x);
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
/// The most partials of a note, and copies of it.
const PARTIALS: usize = 12;
const COPIES: usize = 3;
/// The piece's own highest partial, in hertz.
const HIGHEST: f64 = 18000.0;
/// The movement a drone's sound is drawn for: none, as it is the piece's.
const ALWAYS: u64 = u64::MAX;

/// How an instrument sounds through a movement.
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

/// A hologram: a piece, and where and how fast it is read.
pub struct Hologram {
    settings: Settings,
    /// Middle C, in hertz.
    c4: f64,
    key: i32,
    scale: usize,
    /// Seconds.
    beat: f64,
    sections: i64,
    /// Beats to a note, for each instrument.
    beats: [f64; INSTRUMENTS.len()],
    drones: [bool; 2],
    /// How many pitches are asked for, and which of the settings' they are.
    asked: usize,
    places: [usize; 4],
}

impl Hologram {
    pub fn new(settings: Settings) -> Self {
        let mut d = Draw::of(settings.seed, [0, 0, 0, 0]);
        let a4 = 440.0 * pow(2.0, d.range(-0.5, 0.5) / 12.0);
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
        let drones = [d.chance(0.7), d.chance(0.7)];
        let (mut asked, mut places) = (0, [0; 4]);
        for (place, &pitch) in settings.pitches.iter().enumerate() {
            if pitch > 0.0 {
                places[asked] = place;
                asked += 1;
            }
        }
        Self { asked, places, settings, c4: a4 * pow(2.0, -9.0 / 12.0), key, scale, beat, sections, beats, drones }
    }

    fn sound(&self, kind: Kind, instrument: u64, movement: u64) -> Sound {
        let mut d = Draw::of(self.settings.seed, [1, instrument, movement, 0]);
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
            wanders: (kind == Kind::Drone).then(|| mix(self.settings.seed ^ mix(instrument))),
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
                s.plays = d.chance(0.8);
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
                s.plays = d.chance(0.6);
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
                s.plays = d.chance(0.5);
                s.partials = 1 + d.pick(6);
                tilt = d.range(1.0, 2.0);
                stretch = 1.0;
                s.decay = d.log(0.08, 0.6);
                s.octave = d.pick(3) as i32;
                s.rests = 0.1;
                s.motif = d.among(&[3, 4, 6, 8]);
            }
            Kind::Bell => {
                s.plays = d.chance(0.5);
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
                s.plays = d.chance(0.6);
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
        let spread = d.range(2.0, 15.0);
        for c in 0..s.copies {
            s.detune[c] = if c == 0 { 1.0 } else { cents(spread * d.range(-1.0, 1.0)) };
            s.pan[c] = if s.copies == 1 { d.range(0.3, 0.7) } else { d.unit() };
        }
        s
    }

    /// The section the piece is in at t.
    fn section(&self, t: f64) -> Section {
        let seed = self.settings.seed;
        let length = SECTION * self.sections as f64 * self.beat;
        let edge = |k: f64| (k + 0.8 * Draw::of(seed, [10, k as i64 as u64, 0, 0]).unit()) * length;
        let k = floor(t / length);
        let k = if t < edge(k) { k - 1.0 } else { k };
        let movement = k as i64 as u64;
        let (mut start, mut end, mut id) = (edge(k), edge(k + 1.0), mix(movement));
        for _ in 0..5 {
            let mut d = Draw::of(seed, [11, id, 0, 0]);
            if end - start < 2.0 * SHORTEST * self.beat || !d.chance(0.85) {
                break;
            }
            let cut = start + (end - start) * d.range(0.25, 0.75);
            if t < cut {
                (end, id) = (cut, mix(id ^ 1));
            } else {
                (start, id) = (cut, mix(id ^ 2));
            }
        }
        Section { id, movement, start, end }
    }

    /// A movement's key, in semitones from C, and its scale.
    fn movement(&self, movement: u64) -> (i32, usize) {
        let mut d = Draw::of(self.settings.seed, [2, movement, 0, 0]);
        let key = self.key + d.among(&[0, 0, 0, 0, 5, 7, 2, -3, -5, 1]);
        let scale = if d.chance(0.7) { self.scale } else { d.pick(SCALES.len()) };
        (key, scale)
    }

    /// A section's chord, as the degree it stands on.
    fn chord(&self, section: u64) -> i32 {
        Draw::of(self.settings.seed, [3, section, 0, 0]).among(&[0, 0, 3, 4, 5, 1, 2])
    }

    /// A section's own loudness, as a gain.
    fn loud(&self, section: u64) -> f64 {
        let mut d = Draw::of(self.settings.seed, [4, section, 0, 0]);
        let gain = pow(10.0, -18.0 * self.settings.dynamics * d.unit() / 20.0);
        if d.chance(0.03 * self.settings.dynamics) { BUMP * gain } else { gain }
    }

    /// The loudness at t, running from the section's own to the next's.
    fn loudness(&self, t: f64) -> f64 {
        let section = self.section(t);
        let next = self.section(section.end + 1e-6);
        let (from, to) = (self.loud(section.id), self.loud(next.id));
        from + (to - from) * (t - section.start) / (section.end - section.start)
    }

    /// Adds what a note sounds like at t, tau seconds after it began.
    #[allow(clippy::too_many_arguments)]
    fn sing(sound: &Sound, bell: bool, f: f64, bend: f64, level: f64, t: f64, tau: f64, out: &mut (f64, f64)) {
        let turn = sound.tremolo_rate * t;
        let tremolo = 1.0 - sound.tremolo * sound.wanders.map_or(0.5 + 0.5 * sin(TAU * turn), |key| wander(key, turn));
        let wobble = sound.vibrato / (TAU * sound.vibrato_rate) * sin(TAU * sound.vibrato_rate * t);
        let gain = level * tremolo / (sound.copies as f64).sqrt();
        for c in 0..sound.copies {
            let (mut sum, base) = (0.0, f * sound.detune[c]);
            for k in 0..sound.partials {
                let fk = base * sound.ratios[k];
                if fk > HIGHEST {
                    break;
                }
                let cycles = fk * (tau + 0.5 * bend * tau * tau + wobble);
                let ring = if bell { exp(-tau * k as f64 * 0.5 / sound.decay) } else { 1.0 };
                sum += sound.amps[k] * ring * sin(TAU * (cycles - floor(cycles)));
            }
            out.0 += gain * sum * (1.0 - sound.pan[c]).sqrt();
            out.1 += gain * sum * sound.pan[c].sqrt();
        }
    }

    /// Adds an instrument's note of a number, if it sounds at t.
    fn note(&self, instrument: usize, i: i64, t: f64, out: &mut (f64, f64)) {
        let kind = INSTRUMENTS[instrument];
        let length = self.beats[instrument] * self.beat;
        let start = i as f64 * length;
        let section = self.section(start + 1e-9);
        let sound = self.sound(kind, instrument as u64, section.movement);
        if !sound.plays {
            return;
        }
        let place = (i - floor(section.start / length) as i64).rem_euclid(sound.motif);
        let off = Draw::of(self.settings.seed, [30 + instrument as u64, i as u64, 0, 0]);
        let tau = t - start - self.settings.humanize * length * { off }.range(-0.5, 0.5);
        if tau < 0.0 {
            return;
        }
        let held = if sound.decay > 0.0 {
            (tau / sound.attack).min(1.0) * exp(-tau / sound.decay)
        } else {
            (tau / sound.attack).min(1.0) * if tau > length { exp(-(tau - length) / sound.release) } else { 1.0 }
        };
        if held < 1e-4 {
            return;
        }
        let mut d = Draw::of(self.settings.seed, [5 + instrument as u64, section.id, place as u64, 0]);
        if d.chance(sound.rests) {
            return;
        }
        let chord = self.chord(section.id);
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
        let mut f = self.c4 * pow(2.0, f64::from(semitones) / 12.0);
        if kind == Kind::Pad && self.asked > 0 {
            let g = self.settings.pitches[self.places[d.pick(self.asked)]] * d.among(&[1.0, 2.0]);
            f = snap(f, g, self.settings.speed, self.settings.rate);
        }
        let level = sound.level * held * d.range(0.5, 1.0);
        Self::sing(&sound, kind == Kind::Bell, f, bend, level, t, tau, out);
    }

    /// The sample of a number, left and right: any, at any time.
    pub fn sample(&self, n: u64) -> (f32, f32) {
        let seed = self.settings.seed;
        let t = self.settings.position + n as f64 * self.settings.speed / self.settings.rate;
        let mut out = (0.0, 0.0);
        for (instrument, kind) in INSTRUMENTS.iter().enumerate() {
            if *kind == Kind::Drone {
                if self.drones[instrument] {
                    let sound = self.sound(Kind::Drone, instrument as u64, ALWAYS);
                    let semitones = self.key + [0, 7][instrument] + 12 * sound.octave;
                    let f = self.c4 * pow(2.0, f64::from(semitones) / 12.0);
                    Self::sing(&sound, false, f, 0.0, sound.level, t, t, &mut out);
                }
                continue;
            }
            let i = floor(t / (self.beats[instrument] * self.beat)) as i64;
            for i in i - 1..=i + 1 {
                self.note(instrument, i, t, &mut out);
            }
        }
        let movement = self.section(t).movement;
        let speed = self.settings.speed;
        for tone in 0..self.asked {
            // A tone asked for: a drone moved to be heard there, its copies and its tremolo a few
            // hertz as heard, not as played, so that it is one tone.
            let mut sound = self.sound(Kind::Drone, 40 + tone as u64, ALWAYS);
            let mut d = Draw::of(seed, [41, tone as u64, 0, 0]);
            let f = self.c4 * pow(2.0, f64::from(self.key + 12 * sound.octave) / 12.0);
            let f = snap(f, self.settings.pitches[self.places[tone]], speed, self.settings.rate);
            for detune in &mut sound.detune[1..] {
                *detune = 1.0 + d.range(-3.0, 3.0) / (speed * f);
            }
            sound.tremolo_rate = d.range(0.2, 4.0) / speed;
            let level = sound.level * Draw::of(seed, [42, tone as u64, movement, 0]).range(0.4, 1.0);
            Self::sing(&sound, false, f, 0.0, level, t, t, &mut out);
        }
        let mut noise = Draw::of(seed, [9, n, 0, 0]);
        let bed = 0.5 * self.settings.bed;
        out.0 += bed * noise.range(-1.0, 1.0);
        out.1 += bed * noise.range(-1.0, 1.0);
        let gain = 0.3 * self.loudness(t);
        ((gain * out.0) as f32, (gain * out.1) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_sample_at_any_time() {
        let hologram = Hologram::new(Settings { seed: 3, ..Settings::default() });
        let forwards: Vec<_> = (0..2000).map(|n| hologram.sample(n)).collect();
        let again = Hologram::new(Settings { seed: 3, ..Settings::default() });
        for n in (0..2000).rev() {
            assert_eq!(again.sample(n), forwards[n as usize], "sample {n}");
        }
    }

    #[test]
    fn a_snapped_note_is_heard_where_asked() {
        for (f, g, speed) in [(130.8, 55.0, 356.0), (440.0, 110.0, 1000.0), (60.0, 261.6, 60.0), (2000.0, 41.2, 3000.0)] {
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
            let hologram = Hologram::new(Settings { seed, dynamics: 0.0, ..Settings::default() });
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
