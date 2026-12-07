//! What a sound happens in: a thing of a shape, a size, and a material, which rings by its
//! modes when something pushes on it, and gives its ringing to the air.
//!
//! It is the object-based kit's body with the world taken away (docs/object-based-kit.md,
//! sections 2 and 6.4): it does not move, meets nothing, and cannot break; it is only what a
//! force, in newtons, sounds like through it, as a pressure a metre off. Its modes are the
//! shape's (calmsynth_dsp::shape), its lowest by the shape's law of its size and material, and
//! each falls as the material loses it, 60 dB in 2.2 / (loss * f) seconds: what a thing is made
//! of is heard almost wholly in how its modes die, its size in where they are, and its shape in
//! how they are spaced.
//!
//! A push F on mode k, of modal mass m, a quarter of the body's, shaped phi where it is pushed,
//! moves it as
//!
//! ```text
//! q'' + 2 a q' + w^2 q = phi F / m
//! ```
//!
//! so a blow of impulse J sets it going at a speed of phi J / m, and a surface of area A going
//! at a speed v, small beside its sound, gives out a pressure of rho A v' / (4 pi) at a metre:
//! by its acceleration, and, once it is large beside its sound (ka = 1, a the size it gives
//! out across), by its speed, as a piston. So mode k rings at
//!
//! ```text
//! amplitude = rho / (4 pi) * A / 4 * w / sqrt(1 + (f / corner)^2) * phi / m     pascals for each newton second
//! ```
//!
//! which is all the modal bank need be told (calmsynth_dsp::modal): each mode is driven by that
//! for every newton second put in, and what is heard is their sum. The bank's modes are band
//! passes with nothing below them, so a blow leaves no thump of offset behind it.
//!
//! A body that is free, as one dropped is, is also heard to stop: the knock, its whole self a
//! small sphere whose sudden change of speed is a dipole (Morse and Ingard),
//!
//! ```text
//! p = rho * 3 V / (8 pi c) * d/dt (F / M) = 3 / (8 pi c) * (rho / density) * dF/dt
//! ```
//!
//! through the same corner. For what rings far above hearing, a steel ball, a marble, a bead,
//! the knock is all there is of it.
//!
//! # More modes than can be counted
//!
//! A shape's modes are counted out one by one, up to 32 (calmsynth_dsp::shape), which for a
//! bar or a small tube is all that can be heard of it. A board or a sheet has thousands: a
//! plate's come at an even spacing in hertz, the closer the larger and thinner it is, and a
//! table top's first 32 end near a kilohertz, with as many again in every few hundred hertz
//! above. Left out, whatever rolls or rattles on it is heard as through a wall. But the ear
//! does not count them either: past a few to each of its own bands (Glasberg and Moore's, about
//! a ninth of the frequency wide above a kilohertz) it hears only how much is there and how
//! long it lasts. So above the counted modes a plate or a box is filled in: its true modes are
//! listed to the top of hearing, and in each band of the ear's that holds more than
//! [`TO_A_BAND`], that many of them are kept, each standing for its share of the band's, louder
//! by the root of how many, as modes that do not move together add. What is kept are real modes
//! of the plate, with their real shapes, so where it is struck still says which ring.
//!
//! # Pairs
//!
//! Every mode of a thing that is round about an axis, a tube, a bowl, a shell, is two: the
//! same wave round it, a quarter of a wave apart, cos n theta and sin n theta. In a perfect
//! thing they ring at one pitch and are one mode to the ear, as the shape has them. Nothing is
//! perfect: a seam, a dent, a thicker side puts them a little apart, and they beat, which is
//! the shimmer of a struck bowl and the warble of a dropped casing. By its flaw, each mode is
//! its pair, apart by up to that share of a percent, by a chance of the mode's own; a blow at
//! an angle theta rings them as cos n theta and sin n theta, so the same thing struck somewhere
//! else beats otherwise, as a real one does.
//!
//! A body is as loud as it is, 20 Pa at a metre for full scale, which puts a struck bar and a
//! dropped bead tens of decibels apart. [`Body::loudness`] says how loud a blow on it begins, so
//! that whoever strikes it may make its blows as loud as any other body's
//! ([`Struck`](super::Struck)).

use crate::material::Material;
use crate::modal::{self, LANES, Lane, Tuned};
use crate::pitch::exp2;
use crate::shape::{self, Shape, Shaped};
use std::sync::Arc;

/// The speed of sound, in metres a second, and the air's density, in kilograms a cubic metre.
pub const SOUND: f64 = 343.0;
pub const AIR: f64 = 1.2;

/// The pascals full scale stands for: 1 Pa is -26 dB, as the object-based kit has it.
pub const FULL_SCALE: f64 = 20.0;

/// How long a blow's beginning is, in seconds, over which its loudness is taken: long enough
/// that a click and a ring are weighed as the ear weighs them, a click far below a ring of its
/// height, and short enough that a thud is not lost beside a bell.
pub const BEGINNING: f64 = 0.005;

/// How many modes have a level and a pitch of their own.
pub const OWN: usize = 8;

/// The most modes a body rings by, counted, paired, and filled in.
pub const MOST_MODES: usize = 128;

/// How many modes are kept of each of the ear's bands where a plate is filled in.
pub const TO_A_BAND: usize = 3;

/// The highest a mode is filled in to, in hertz.
const TOP: f64 = 18_000.0;

const BANK: usize = MOST_MODES / LANES;

/// A mode a plate is filled in with: its frequency over the lowest's, its half waves along and
/// across, and how many modes it stands for, as the root of it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Filled {
    ratio: f64,
    along: f32,
    across: f32,
    stands_for: f32,
}

/// The ear's band at `hertz`, counted from the bottom of hearing: Glasberg and Moore's ERB
/// number.
fn band_of(hertz: f64) -> f64 {
    21.4 * (1.0 + 0.00437 * hertz).log10()
}

/// The modes a plate `aspect` times as long as it is wide is filled in with above its first
/// `counted`, its lowest at `lowest` hertz, to as many as `room`.
fn fill(aspect: f64, counted: usize, lowest: f64, room: usize) -> Vec<Filled> {
    let one = 1.0 + 1.0 / (aspect * aspect);
    let most = TOP / lowest.max(1e-3) * one;
    let mut all: Vec<(f64, usize, usize)> = Vec::new();
    let mut m = 1usize;
    while ((m * m) as f64) < most && all.len() < 2_000_000 {
        let mut n = 1usize;
        loop {
            let across = n as f64 / aspect;
            let ratio = (m * m) as f64 + across * across;
            if ratio >= most {
                break;
            }
            all.push((ratio, m, n));
            n += 1;
        }
        m += 1;
    }
    all.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let rest = all.get(counted..).unwrap_or(&[]);
    let mut filled = Vec::new();
    let mut from = 0;
    while from < rest.len() {
        let band = band_of(rest[from].0 / one * lowest).floor();
        let to = from + rest[from..].iter().take_while(|mode| band_of(mode.0 / one * lowest).floor() == band).count();
        let held = to - from;
        let kept = held.min(TO_A_BAND);
        for k in 0..kept {
            // Spread evenly through the band's.
            let (ratio, m, n) = rest[from + (2 * k + 1) * held / (2 * kept)];
            filled.push(Filled {
                ratio: ratio / one,
                along: m as f32,
                across: n as f32,
                stands_for: (held as f32 / kept as f32).sqrt(),
            });
        }
        from = to;
    }
    filled.truncate(room);
    filled
}

/// A draw of mode `k`'s own, from 0 up to 1, the same every time.
fn own_chance(k: usize) -> f64 {
    let mut z = (k as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
}

/// What a body is, which says where its modes are: changed off the audio thread, as a shape's
/// modes are found then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    pub shape: Shape,
    pub material: Material,
    /// How long it is, or across, in metres.
    pub size: f64,
    /// Its thickness, or its wall's, in metres.
    pub thickness: f64,
    /// How many modes are counted out for it, 1 to 32; a plate or a box is filled in above
    /// them, and what is round has each as a pair where it is flawed.
    pub modes: usize,
}

impl Default for Build {
    fn default() -> Self {
        Self { shape: Shape::Plate, material: Material::Oak, size: 0.3, thickness: 0.01, modes: 24 }
    }
}

/// How a body is set as it stands, which may change while it rings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// Every mode's pitch, in semitones from where the build puts it.
    pub pitch: f64,
    /// How long its modes ring, as a multiple of what its material gives them.
    pub ring: f64,
    /// The seconds its lowest mode takes to fall 60 dB, the others in the material's own
    /// proportion to it; 0 for the material's own.
    pub decay: f64,
    /// What holds it: how many times a second every mode falls 60 dB beside its own losses. 0
    /// hanging free; 25 in a hand.
    pub held: f64,
    /// Where it is pushed, from 0 to 1 along it, for a shape whose modes have places.
    pub place: f32,
    /// How much of its knock is heard, 0 for a thing held still to 1 for one stopped whole.
    pub knock: f32,
    /// Its level, in dB.
    pub level: f32,
    /// How far from perfect it is, 0 to 1: how far apart the two modes of each pair of a round
    /// thing are, in percent.
    pub flaw: f64,
    /// The first eight modes' levels, plain multipliers, and pitches, in semitones.
    pub levels: [f32; OWN],
    pub pitches: [f32; OWN],
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            ring: 1.0,
            decay: 0.0,
            held: 0.0,
            place: 0.37,
            knock: 0.0,
            level: 0.0,
            flaw: 0.3,
            levels: [1.0; OWN],
            pitches: [0.0; OWN],
        }
    }
}

/// What a build's modes are: its shape's, counted out, and what a plate or a box is filled in
/// with above them. Found once, off the audio thread, and shared by every body of the build, as
/// each voice's is, so that making a body of it allocates nothing.
pub struct Made {
    build: Build,
    shaped: Shaped,
    filled: Box<[Filled]>,
}

impl Made {
    /// It allocates: not for the audio thread.
    pub fn new(build: &Build) -> Arc<Self> {
        let build = sound(build);
        Arc::new(Self { build, shaped: Shaped::new(build.shape, build.modes, None), filled: Body::fill_of(&build) })
    }

    pub fn build(&self) -> &Build {
        &self.build
    }
}

/// A body.
pub struct Body {
    rate: f64,
    made: Arc<Made>,
    state: [Lane; BANK],
    tuned: [Tuned; BANK],
    heard: [[f32; LANES]; BANK],
    /// Each mode's frequency, in hertz, and what a newton second where it is pushed rings it
    /// at, in pascals at a metre, before the body's gain.
    hertz: [f64; MOST_MODES],
    rings: [f64; MOST_MODES],
    /// How fast each mode dies, as e^(-dies t).
    dies: [f64; MOST_MODES],
    /// What each mode gives out for each metre a second it goes, and what a newton second
    /// rings it at for each unit it moves where it is pushed: what [`Body::push_at`] needs.
    radiates: [f64; MOST_MODES],
    per_place: [f64; MOST_MODES],
    own_level: [f64; MOST_MODES],
    pairs: bool,
    counted: usize,
    corner: f64,
    /// How fast each mode's surface goes where it is pushed for each unit it is heard at, and
    /// how much a newton second there changes that speed: for what rubs it.
    speeds: [[f32; LANES]; BANK],
    /// How much a newton for a sample changes its surface's speed there.
    gives: f64,
    /// The knock: what dF/dt is multiplied by, the one-pole it goes through, and the last push.
    knock: f32,
    pole: f32,
    knocked: f32,
    last: f32,
    gain: f32,
    /// How many samples it has been given nothing, and whether its modes have rung out.
    idle: u32,
    asleep: bool,
}

impl Body {
    /// A body at `rate`, built and tuned as `build` and `tuning` say. It allocates: not for the
    /// audio thread.
    pub fn new(rate: f64, build: &Build, tuning: &Tuning) -> Self {
        Self::of(rate, Made::new(build), tuning)
    }

    /// A body of what is `made` already, tuned as `tuning` says. It allocates nothing.
    pub fn of(rate: f64, made: Arc<Made>, tuning: &Tuning) -> Self {
        let mut body = Self {
            rate,
            made,
            state: [Lane::default(); BANK],
            tuned: [Tuned::default(); BANK],
            heard: [[0.0; LANES]; BANK],
            hertz: [0.0; MOST_MODES],
            rings: [0.0; MOST_MODES],
            dies: [0.0; MOST_MODES],
            radiates: [0.0; MOST_MODES],
            per_place: [0.0; MOST_MODES],
            own_level: [1.0; MOST_MODES],
            pairs: false,
            counted: 0,
            corner: 1000.0,
            speeds: [[0.0; LANES]; BANK],
            gives: 0.0,
            knock: 0.0,
            pole: 0.0,
            knocked: 0.0,
            last: 0.0,
            gain: 1.0,
            idle: 0,
            asleep: true,
        };
        body.tune(tuning);
        body
    }

    /// Builds it again, keeping nothing of its ringing where its shape or its count of modes has
    /// changed. It allocates: not for the audio thread.
    pub fn build(&mut self, build: &Build, tuning: &Tuning) {
        let build = sound(build);
        if (build.shape, build.modes) != (self.made.build.shape, self.made.build.modes) {
            self.state = [Lane::default(); BANK];
        }
        if build != self.made.build {
            self.made = Made::new(&build);
        }
        self.tune(tuning);
    }

    /// What a plate or a box of `build` is filled in with; nothing for any other shape.
    fn fill_of(build: &Build) -> Box<[Filled]> {
        let aspect = match build.shape {
            Shape::Plate => 1.5,
            Shape::Box => 1.25,
            _ => return Box::new([]),
        };
        let lowest = build.shape.lowest(build.size, build.thickness, &build.material.properties());
        fill(aspect, build.modes, lowest, MOST_MODES - build.modes).into_boxed_slice()
    }

    /// Whether its modes come in pairs: what is round about an axis.
    fn paired(&self) -> bool {
        matches!(self.made.build.shape, Shape::Tube | Shape::Bowl | Shape::Shell)
    }

    /// How many modes it rings by as it is tuned.
    pub fn ringing(&self) -> usize {
        self.hertz.iter().filter(|hertz| **hertz > 0.0).count()
    }

    pub fn build_of(&self) -> &Build {
        &self.made.build
    }

    /// Where mode `k` is as it is tuned, in hertz; 0 for one it has not.
    pub fn mode_hertz(&self, k: usize) -> f64 {
        self.hertz[k.min(MOST_MODES - 1)]
    }

    /// Its mass, in kilograms.
    pub fn mass(&self) -> f64 {
        self.made.build.shape.mass(
            self.made.build.size,
            self.made.build.thickness,
            &self.made.build.material.properties(),
        )
    }

    /// Tunes it as it stands: its modes keep ringing, each from where it was. It allocates
    /// nothing and may be called as often as wanted.
    pub fn tune(&mut self, tuning: &Tuning) {
        let Build { shape, material, size, thickness, modes } = self.made.build;
        let p = material.properties();
        let finite = |x: f64, otherwise: f64| if x.is_finite() { x } else { otherwise };
        let pitch = finite(tuning.pitch, 0.0).clamp(-96.0, 96.0);
        let ring = finite(tuning.ring, 1.0).clamp(0.001, 1000.0);
        let held = finite(tuning.held, 0.0).clamp(0.0, 10_000.0);
        let lowest = shape.lowest(size, thickness, &p) * exp2(pitch / 12.0);
        let own_lowest = p.decay_at(lowest);
        let modal_mass = shape.mass(size, thickness, &p) / 4.0;
        let area = shape.area(size, thickness) / 4.0;
        let corner = SOUND / (std::f64::consts::TAU * shape.compact(size, thickness));
        let dt = 1.0 / self.rate;
        let counted = modes.min(self.made.shaped.count()).min(shape::MOST_MODES);
        let flaw = finite(tuning.flaw, 0.0).clamp(0.0, 1.0);
        let pairs = self.paired() && flaw > 0.0;
        (self.pairs, self.counted) = (pairs, counted);
        let place = if tuning.place.is_finite() { tuning.place.clamp(0.0, 1.0) } else { 0.5 };
        let total = if pairs { 2 * counted } else { counted + self.made.filled.len() }.min(MOST_MODES);
        let mut gives = 0.0;
        for lane in 0..BANK {
            let mut cycles = [0.6f64; LANES];
            let mut falls = [0.0f64; LANES];
            let mut drive = [0.0f32; LANES];
            for l in 0..LANES {
                let j = lane * LANES + l;
                if j >= total {
                    self.radiates[j] = 0.0;
                    self.per_place[j] = 0.0;
                    self.hertz[j] = 0.0;
                    self.rings[j] = 0.0;
                    self.dies[j] = 0.0;
                    self.heard[lane][l] = 0.0;
                    self.speeds[lane][l] = 0.0;
                    continue;
                }
                // Which counted mode it is, or stands above; its frequency over the lowest's;
                // and how far it moves where it is pushed.
                let phi = self.moves(j, place);
                let (k, ratio) = if pairs {
                    let k = j / 2;
                    let apart = 0.01 * flaw * (0.3 + 0.7 * own_chance(k));
                    (k, self.made.shaped.ratio(k) * if j % 2 == 0 { 1.0 - 0.5 * apart } else { 1.0 + 0.5 * apart })
                } else if j < counted {
                    (j, self.made.shaped.ratio(j))
                } else {
                    (j, self.made.filled[j - counted].ratio)
                };
                let own = if k < OWN && tuning.pitches[k].is_finite() { f64::from(tuning.pitches[k]) } else { 0.0 };
                let hertz = lowest * ratio * exp2(own.clamp(-48.0, 48.0) / 12.0);
                let material_decay = p.decay_at(hertz);
                let decay = if tuning.decay > 0.0 && tuning.decay.is_finite() {
                    tuning.decay * material_decay / own_lowest
                } else {
                    material_decay
                } * ring;
                let w = std::f64::consts::TAU * hertz;
                let radiated = AIR / (4.0 * std::f64::consts::PI) * area * w / (1.0 + (hertz / corner).powi(2)).sqrt();
                let rings = radiated * phi / modal_mass;
                cycles[l] = hertz / self.rate;
                falls[l] = (1.0 / decay + held) / self.rate;
                // The bank's drive is for each sample of a unit put in; a newton for a sample is
                // dt newton seconds.
                drive[l] = (rings * dt) as f32;
                let level =
                    if k < OWN && tuning.levels[k].is_finite() { tuning.levels[k].clamp(0.0, 100.0) } else { 1.0 };
                self.hertz[j] = hertz;
                self.radiates[j] = radiated;
                self.per_place[j] = radiated / modal_mass;
                self.own_level[j] = f64::from(level);
                self.rings[j] = rings * f64::from(level);
                self.dies[j] = (1.0 / decay + held) * std::f64::consts::LN_10 * 3.0;
                self.heard[lane][l] = level * modal::below_half_the_rate(cycles[l]);
                // Heard at 1, the mode's surface goes at 1 / radiated metres a second where it
                // moves most, and phi of that where it is pushed.
                self.speeds[lane][l] = if radiated > 0.0 { (phi / radiated) as f32 } else { 0.0 };
                gives += phi * phi / modal_mass;
            }
            self.tuned[lane].set(&cycles, &falls, &drive);
        }
        // What a newton for a sample changes the surface's speed by at once, as the bank
        // gives it; `gives` is the same for a blow of no length.
        let _ = gives;
        self.gives = f64::from(modal::yields(&self.tuned, &self.speeds));
        // The knock, through a one-pole at the corner.
        let knock = if tuning.knock.is_finite() { f64::from(tuning.knock.clamp(0.0, 1.0)) } else { 0.0 };
        let knocks = knock * 3.0 / (8.0 * std::f64::consts::PI * SOUND) * (AIR / p.density);
        self.pole = (-std::f64::consts::TAU * corner.min(0.45 * self.rate) / self.rate).exp() as f32;
        self.corner = corner;
        let level = if tuning.level.is_finite() { tuning.level.clamp(-120.0, 60.0) } else { 0.0 };
        self.gain = (10f64.powf(f64::from(level) / 20.0) / FULL_SCALE) as f32;
        self.knock = knocks as f32;
    }

    /// How far mode `j` moves at `place`, as a share of the most it moves anywhere; a filled-in
    /// mode's by how many it stands for.
    fn moves(&self, j: usize, place: f32) -> f64 {
        if self.pairs {
            let waves = (j / 2 + 2) as f64 * std::f64::consts::PI * f64::from(place);
            if j % 2 == 0 { waves.cos() } else { waves.sin() }
        } else if j < self.counted {
            f64::from(self.made.shaped.at(j, place))
        } else {
            let Some(filled) = self.made.filled.get(j - self.counted) else { return 0.0 };
            let x = std::f64::consts::PI * f64::from(place);
            let shape = (f64::from(filled.along) * x).sin() * (f64::from(filled.across) * x).sin();
            // Each gives out with a sign of its own, as a plate's modes do, some pushing the
            // air where others pull: all alike, they were all in step at a blow near a corner,
            // where every one of them moves the same way, and a ball rolled there clicked 8 dB
            // over one rolled at the far corner.
            let sign = if own_chance(j + 1000) < 0.5 { -1.0 } else { 1.0 };
            sign * shape * f64::from(filled.stands_for)
        }
    }

    /// Moves where it is pushed to `place`, from 0 to 1 along it, and nothing else: its modes
    /// ring on as they were tuned, each driven from now as it moves there. A thing rolling or
    /// rubbed along it calls this as it goes; it costs a tenth of tuning it again.
    pub fn push_at(&mut self, place: f32) {
        let place = if place.is_finite() { place.clamp(0.0, 1.0) } else { 0.5 };
        let dt = 1.0 / self.rate;
        for lane in 0..BANK {
            let mut drive = [0.0f32; LANES];
            for l in 0..LANES {
                let j = lane * LANES + l;
                if self.hertz[j] <= 0.0 {
                    continue;
                }
                let phi = self.moves(j, place);
                self.rings[j] = self.per_place[j] * phi * self.own_level[j];
                drive[l] = (self.per_place[j] * phi * dt) as f32;
                self.speeds[lane][l] = if self.radiates[j] > 0.0 { (phi / self.radiates[j]) as f32 } else { 0.0 };
            }
            self.tuned[lane].redrive(&drive);
        }
        self.gives = f64::from(modal::yields(&self.tuned, &self.speeds));
    }

    /// How loud a blow of a newton second, `contact` seconds long, begins: the root of the mean
    /// square of what it gives over its first [`BEGINNING`], of full scale and by its level.
    /// Each mode, rung as much as a blow so long rings it, gives half its amplitude squared for
    /// as long as it lasts of that; the knock, all it has, which is short:
    ///
    /// ```text
    /// integral of (dF/dt)^2 = J^2 pi^4 / (8 T^3),   a half sine's
    /// ```
    ///
    /// T no shorter than a sample and a half, as nothing shorter is given.
    pub fn loudness(&self, contact: f64) -> f64 {
        let contact = contact.max(1e-6);
        let mut energy = 0.0;
        for k in 0..MOST_MODES {
            if self.hertz[k] > 0.0 && self.hertz[k] < modal::MOST_CYCLES * self.rate {
                let rung = self.rings[k] * blow_keeps(std::f64::consts::TAU * self.hertz[k], contact);
                let spent = 2.0 * self.dies[k] * BEGINNING;
                let lasts = if spent > 1e-9 { (1.0 - (-spent).exp()) / spent } else { 1.0 };
                energy += 0.5 * rung * rung * lasts * BEGINNING;
            }
        }
        let given = contact.max(1.5 / self.rate);
        let through = 1.0 / (1.0 + (1.0 / (2.0 * given) / self.corner).powi(2)).sqrt();
        let knock = f64::from(self.knock) * through;
        energy += knock * knock * std::f64::consts::PI.powi(4) / (8.0 * given.powi(3));
        (energy / BEGINNING).sqrt() * f64::from(self.gain)
    }

    /// How loud `force`, in newtons a sample, would make it from rest, as the root of the mean
    /// square of what it gives over the last half of it, of full scale and by its level; its
    /// own ringing is left as it is. For measuring a push that goes on, a rolling's or a
    /// rubbing's, before it is played.
    pub fn would_give(&self, force: &[f32]) -> f64 {
        let mut state = [Lane::default(); BANK];
        let mut out = [0.0f32; 64];
        let (mut sum, mut count) = (0.0f64, 0usize);
        for (n, chunk) in force.chunks(64).enumerate() {
            modal::run(&mut state, &self.tuned, &self.heard, chunk, &mut out[..chunk.len()]);
            if n * 64 >= force.len() / 2 {
                sum += out[..chunk.len()].iter().map(|x| f64::from(*x).powi(2)).sum::<f64>();
                count += chunk.len();
            }
        }
        if count == 0 { 0.0 } else { (sum / count as f64).sqrt() * f64::from(self.gain) }
    }

    /// What each of its modes answers a push that goes on with: its pitch, in hertz, and the
    /// mean square of what it gives, of full scale and by its level, for each newton squared a
    /// hertz put in at that pitch. A mode that rings at r for each newton second and dies as
    /// e^(-d t) gives r^2 / (4 d). For saying how loud a push of a known spectrum is through it
    /// without playing it ([`Loudness`](super::motor::Loudness)). It allocates.
    pub fn answers(&self) -> Vec<(f64, f64)> {
        let gain = f64::from(self.gain);
        (0..MOST_MODES)
            .filter(|k| self.hertz[*k] > 0.0 && self.hertz[*k] < modal::MOST_CYCLES * self.rate && self.dies[*k] > 0.0)
            .map(|k| (self.hertz[k], (self.rings[k] * gain).powi(2) / (4.0 * self.dies[k])))
            .collect()
    }

    /// Stops its ringing.
    pub fn forget(&mut self) {
        self.state = [Lane::default(); BANK];
        (self.knocked, self.last, self.idle, self.asleep) = (0.0, 0.0, 0, true);
    }

    /// Whether it has rung out and is given nothing.
    pub fn asleep(&self) -> bool {
        self.asleep
    }

    /// Pushed by `force` newtons for this sample, what it gives out: its pressure a metre off,
    /// of full scale.
    #[inline]
    pub fn hear(&mut self, force: f32) -> f32 {
        let force = if force.is_finite() { force } else { 0.0 };
        if force == 0.0 && self.last == 0.0 {
            if self.asleep {
                return 0.0;
            }
            self.idle += 1;
            if self.idle % 64 == 0 && modal::size(&self.state) < 1e-24 && self.knocked.abs() < 1e-12 {
                self.forget();
                return 0.0;
            }
        } else {
            self.idle = 0;
            self.asleep = false;
        }
        let mut out = [0.0f32];
        if force == 0.0 {
            modal::ring(&mut self.state, &self.tuned, &self.heard, &mut out);
        } else {
            modal::run(&mut self.state, &self.tuned, &self.heard, &[force], &mut out);
        }
        let mut heard = out[0];
        if self.knock != 0.0 || self.knocked != 0.0 {
            let slope = (force - self.last) * self.rate as f32;
            self.knocked = self.pole * self.knocked + (1.0 - self.pole) * slope;
            heard += self.knock * self.knocked;
        }
        self.last = force;
        heard * self.gain
    }

    /// How fast its surface will go where it is pushed, in metres a second, after this sample
    /// if nothing pushes it; and how much faster for each newton that does: for what rubs it,
    /// which must know how the surface moves under it before it says how hard it pulls (see
    /// [`modal::ahead`] and [`modal::yields`]).
    pub fn surface(&self) -> (f64, f64) {
        (f64::from(modal::ahead(&self.state, &self.tuned, &self.speeds)), self.gives)
    }

    /// How loud it sings when its lowest mode's surface goes at `speed` metres a second where
    /// it is pushed, as the root of its mean square, of full scale and by its level: about what
    /// rubbing it at that speed brings it up to, for making a rubbing as loud as anything else.
    pub fn sings_at(&self, speed: f64) -> f64 {
        let per = self.speeds[0][0];
        if per == 0.0 { 0.0 } else { speed.abs() / f64::from(per.abs()) * f64::from(self.gain) / 2f64.sqrt() }
    }
}

/// How much of a mode at `w` radians a second a blow `contact` seconds long rings, beside a blow
/// of no length: a half sine's spectrum, level to about 1 / (2 contact) hertz and falling 12 dB
/// an octave past it.
pub fn blow_keeps(w: f64, contact: f64) -> f64 {
    1.0 / (1.0 + (w * contact / std::f64::consts::PI).powi(4)).sqrt()
}

/// The build with every number a number and within reason.
fn sound(build: &Build) -> Build {
    let finite = |x: f64, otherwise: f64| if x.is_finite() { x } else { otherwise };
    Build {
        size: finite(build.size, 0.3).clamp(1e-3, 30.0),
        thickness: finite(build.thickness, 0.01).clamp(1e-5, 10.0),
        modes: build.modes.clamp(1, MOST_MODES),
        ..*build
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// A body given one newton second in a sample, and what it gives for `samples`.
    fn struck(build: &Build, tuning: &Tuning, samples: usize) -> Vec<f32> {
        let mut body = Body::new(RATE, build, tuning);
        (0..samples).map(|n| body.hear(if n == 0 { RATE as f32 } else { 0.0 })).collect()
    }

    fn rms(piece: &[f32]) -> f64 {
        (piece.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / piece.len() as f64).sqrt()
    }

    /// The level of `hertz` in `piece`, by one bin under a Hann window.
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / RATE;
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }

    #[test]
    fn an_oak_bar_rings_at_its_shape_s_pitches_and_dies_as_oak_does() {
        let build = Build { shape: Shape::Bar, material: Material::Oak, size: 0.4, thickness: 0.02, modes: 6 };
        let out = struck(&build, &Tuning::default(), 24_000);
        let lowest = Shape::Bar.lowest(0.4, 0.02, &Material::Oak.properties());
        let at = level(&out[..4800], lowest);
        assert!(at > 10.0 * level(&out[..4800], lowest * 1.6), "the lowest mode is not where the shape puts it");
        assert!(level(&out[..4800], lowest * 2.756) > 10.0 * level(&out[..4800], lowest * 2.0));
        // Oak's loss of 0.008 at some 510 Hz: 60 dB in 0.54 s, so 30 dB in half of it.
        let decay = Material::Oak.properties().decay_at(lowest);
        let (early, late) = (2400, 2400 + (0.5 * decay * RATE) as usize);
        let fall = 20.0 * (level(&out[early..early + 4800], lowest) / level(&out[late..late + 4800], lowest)).log10();
        assert!((fall - 30.0).abs() < 1.5, "{fall} dB in half its decay");
    }

    #[test]
    fn steel_rings_far_longer_than_oak_in_the_same_shape() {
        let after = |material| {
            let build = Build { shape: Shape::Bar, material, size: 0.2, thickness: 0.01, modes: 8 };
            let out = struck(&build, &Tuning::default(), 48_000);
            rms(&out[24_000..]) / rms(&out[..2400])
        };
        assert!(after(Material::Steel) > 30.0 * after(Material::Oak));
    }

    #[test]
    fn loudness_is_what_a_blow_s_first_five_milliseconds_hold() {
        for (build, knock) in [
            (Build { shape: Shape::Bar, material: Material::Oak, size: 0.4, thickness: 0.02, modes: 12 }, 0.0),
            (Build { shape: Shape::Tube, material: Material::Brass, size: 0.03, thickness: 0.0005, modes: 8 }, 0.0),
            (Build { shape: Shape::Plate, material: Material::Steel, size: 0.3, thickness: 0.002, modes: 32 }, 0.0),
            (Build { shape: Shape::Ball, material: Material::Steel, size: 0.02, thickness: 0.01, modes: 2 }, 1.0),
        ] {
            let tuning = Tuning { knock, ..Tuning::default() };
            let out = struck(&build, &tuning, (BEGINNING * RATE) as usize);
            let said = Body::new(RATE, &build, &tuning).loudness(1e-6);
            let db = 20.0 * (rms(&out) / said).log10();
            assert!(db.abs() < 3.0, "{:?}: {db} dB from what it says", build.shape);
        }
    }

    #[test]
    fn a_body_held_dies_sooner_and_one_left_alone_falls_asleep() {
        let build = Build { shape: Shape::Bowl, material: Material::Brass, size: 0.16, thickness: 0.002, modes: 8 };
        let free = struck(&build, &Tuning::default(), 24_000);
        let held = struck(&build, &Tuning { held: 25.0, ..Tuning::default() }, 24_000);
        assert!(rms(&free[12_000..]) > 100.0 * rms(&held[12_000..]));
        let mut body = Body::new(RATE, &build, &Tuning { held: 200.0, ..Tuning::default() });
        body.hear(1000.0);
        for _ in 0..48_000 {
            body.hear(0.0);
        }
        assert!(body.asleep());
    }

    #[test]
    fn a_steel_ball_is_heard_only_by_its_knock() {
        let build = Build { shape: Shape::Ball, material: Material::Steel, size: 0.02, thickness: 0.01, modes: 4 };
        let silent = struck(&build, &Tuning::default(), 480);
        let knocked = struck(&build, &Tuning { knock: 1.0, ..Tuning::default() }, 480);
        assert!(rms(&silent) < 1e-6 * rms(&knocked), "{} beside {}", rms(&silent), rms(&knocked));
    }

    #[test]
    fn a_table_top_is_filled_in_to_the_top_of_hearing_and_a_bar_is_not() {
        let top = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
        let body = Body::new(RATE, &top, &Tuning::default());
        assert!(body.ringing() > 80, "{} modes", body.ringing());
        let highest = (0..MOST_MODES).map(|k| body.mode_hertz(k)).fold(0.0, f64::max);
        assert!(highest > 10_000.0, "{highest} Hz");
        // No more than three to a band of the ear's above the counted ones.
        let mut bands = std::collections::HashMap::new();
        for k in 32..MOST_MODES {
            if body.mode_hertz(k) > 0.0 {
                *bands.entry(band_of(body.mode_hertz(k)).floor() as i64).or_insert(0usize) += 1;
            }
        }
        assert!(bands.values().all(|held| *held <= TO_A_BAND), "{bands:?}");
        let bar = Build { shape: Shape::Bar, material: Material::Oak, size: 0.4, thickness: 0.02, modes: 12 };
        assert_eq!(Body::new(RATE, &bar, &Tuning::default()).ringing(), 12);
    }

    #[test]
    fn a_struck_board_has_as_much_in_its_high_bands_as_its_modes_there_would_give() {
        // What is filled in stands for all the modes of its bands. A blow of no length sets
        // every mode of a plate going as fast, but for its shape where it is struck, so, how it
        // gives out aside, the power in a band goes as how many modes it holds, and a plate's
        // come evenly in hertz: between 2 and 4 kHz, filled in, five times what is between 400
        // and 800 Hz, counted.
        let top = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
        let body = Body::new(RATE, &top, &Tuning { place: 0.31, ..Tuning::default() });
        let corner = SOUND / (std::f64::consts::TAU * 0.45);
        let power = |low: f64, high: f64| -> f64 {
            (0..MOST_MODES)
                .filter(|k| (low..high).contains(&body.mode_hertz(*k)))
                .map(|k| {
                    let hertz = body.mode_hertz(k);
                    (body.rings[k] / hertz).powi(2) * (1.0 + (hertz / corner).powi(2))
                })
                .sum()
        };
        let (counted, filled) = (power(400.0, 800.0), power(2000.0, 4000.0));
        let db = 10.0 * (filled / counted / 5.0).log10();
        assert!(db.abs() < 3.0, "{db} dB");
    }

    #[test]
    fn a_flawed_bowl_beats_and_a_perfect_one_does_not() {
        let build = Build { shape: Shape::Bowl, material: Material::Brass, size: 0.16, thickness: 0.002, modes: 1 };
        let lowest = Shape::Bowl.lowest(0.16, 0.002, &Material::Brass.properties());
        let swing = |flaw: f64| {
            let out = struck(&build, &Tuning { flaw, place: 0.125, ..Tuning::default() }, 96_000);
            // The level of its one pitch in tenths of a second, the loudest over the quietest.
            let levels: Vec<f64> = (0..20).map(|k| rms(&out[k * 4800..(k + 1) * 4800])).collect();
            let falling = levels.windows(2).all(|pair| pair[1] < pair[0]);
            (falling, levels[0])
        };
        assert!(swing(0.0).0, "a perfect bowl's ring only falls");
        // A whole percent apart at some 250 Hz: a beat or two a second, so its level rises again.
        assert!(!swing(1.0).0, "a flawed bowl's ring swells again, {lowest} Hz");
    }

    #[test]
    fn moving_where_it_is_pushed_is_as_tuning_it_there() {
        let build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
        let levels = [1.0, 0.5, 2.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        let there = Tuning { place: 0.81, levels, ..Tuning::default() };
        let tuned = struck(&build, &there, 4800);
        let mut body = Body::new(RATE, &build, &Tuning { place: 0.2, levels, ..Tuning::default() });
        body.push_at(0.81);
        let moved: Vec<f32> = (0..4800).map(|n| body.hear(if n == 0 { RATE as f32 } else { 0.0 })).collect();
        let worst = tuned.iter().zip(&moved).fold(0.0f32, |w, (a, b)| w.max((a - b).abs()));
        assert!(worst < 1e-4 * tuned.iter().fold(0.0f32, |m, x| m.max(x.abs())), "{worst}");
        assert!((body.loudness(1e-4) / Body::new(RATE, &build, &there).loudness(1e-4) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn what_is_not_a_number_goes_in_as_silence() {
        let mut body = Body::new(RATE, &Build::default(), &Tuning::default());
        for x in [f32::NAN, f32::INFINITY, 1.0, 0.0] {
            assert!(body.hear(x).is_finite());
        }
    }
}
