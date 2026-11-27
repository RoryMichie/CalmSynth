//! A grand piano's soundboard as a plate: its modes, how readily it moves where each key's
//! strings cross the bridge, and what a microphone hears of each mode.
//!
//! # The plate
//!
//! The board is a rectangle resting on its edges, `width` across (the bass at 0, the treble at
//! the far side) and `depth` from the keyboard back to the tail, stiffer one way than the other
//! as a ribbed board is. Mode (m, n), with m half waves across and n from front to back, moves as
//! sin(m pi x / width) sin(n pi y / depth), at
//!
//! ```text
//! w^2 = (Dx (m pi / width)^4 + 2 sqrt(Dx Dy) (m pi / width)^2 (n pi / depth)^2 + Dy (n pi / depth)^4) / mass
//! ```
//!
//! radians a second, with Dx and Dy the bending stiffnesses in newton metres and `mass` kilograms
//! a square metre. Each mode's own mass is a quarter of the board's, and it falls by pi * (loss +
//! low_loss / f) * f nepers a second: the wood's own loss factor, and more for the lowest modes,
//! which give more of themselves to the air and the rim.
//!
//! The numbers ([`Design::grand`]) are an equivalent plate, not spruce's own: a board of 1.4 m
//! by 1.45 m, 5 kg a square metre, and far stiffer across than back, 20 000 N m against 235, as
//! a board is along its ribs and between them. Three things come of the two stiffnesses, and
//! each is set to a grand's:
//!
//! * Their geometric mean, 2170 N m, with the mass, is how readily a point moves: a force
//!   there meets about 830 kg/s. That is what makes the strings of the middle of the keyboard
//!   fall as a grand's do, some 20 dB in their first second (a Yamaha C5's C4, recorded close,
//!   falls 24 dB/s at first and 1.4 after); at 2800 kg/s, which is nearer what is published for
//!   bridges, they took three times as long. The same mean gives the modes, one to about 20 Hz,
//!   512 of them reaching 10 kHz.
//! * The lowest mode is at 56 Hz, where a grand's is.
//! * Waves along the ribs outrun sound in the air from 300 Hz up, where between the ribs they
//!   do so only from 2.7 kHz, and a plate gives its sound to the air well only where its waves
//!   outrun the air's. As stiff one way as the other (2500 and 1880), the board gave little
//!   below 900 Hz, and the bass and the middle were 10 to 20 dB brighter than a grand's.
//!
//! Its loss factor, 0.01 and 8 / f more, with what each mode loses to the air it moves
//! ([`Board::fall`]), some 0.04 at middle C and 0.1 at 100 Hz, makes a mode at 100
//! Hz ring a fifth of a second and one at 5 kHz a fiftieth: the knock is long and low, and the
//! treble is heard at once. The loss low down is more than wood's own, and stands for what a real
//! board has and a plate has not, a bridge that joins many points and a rim that takes sound:
//! with 0.02 throughout, a note between two of the board's modes rang ten times as long as its
//! neighbour on one, and a bass note beside one of the lowest was pulled 15 cents out of tune.
//!
//! # The bridge
//!
//! A string ends on the bridge, which is on the board, and what the string feels there is how
//! readily that point moves for a force at each frequency, the admittance:
//!
//! ```text
//! Y(w) = sum over modes of shape(point)^2 * i w / (M (w_m^2 - w^2 + 2 i s_m w))
//! ```
//!
//! M the mode's mass and s_m its fall. But the strings do not end on the plate: they end on the
//! bridge, a beam glued along it over ribs that cross it, and a beam is harder to move the
//! shorter the waves that try. So the point the strings feel moves as the plate does at low
//! frequencies and less and less readily above [`Design::bridge_from`], by 3 dB an octave in
//! what it takes of a string's sound, up to [`BRIDGE_TOP`]:
//!
//! ```text
//! Y_seen = ((1 - even) Y + even Y_point) * stiffened(f)
//! stiffened(f) = product over two steps of (1 + (f / zero)^2) / (1 + (f / pole)^2)
//! ```
//!
//! the poles at `bridge_from` and ten times it and each zero sqrt(10) above its pole, which is a
//! slope of 10 dB a decade in steps. What force reaches the plate is less by the square root of
//! the same, so that the plate is given what the strings lose, and the bank runs the force
//! through that filter ([`Design::bridge_filter`]). It is why a piano is duller than its strings.
//! And the bridge is not as readily moved everywhere along itself: less toward the treble and
//! more toward the bass ([`Design::mobility`]), which is why a piano's treble strings ring as
//! long as they do.
//!
//! Y_point is what an endless plate of the board's stuff gives, 1 / (8 sqrt(D mass)), a real
//! number: what the point comes to on average, and what it would be if nothing came back from
//! the board's edges. A plate's modes at one point are far from even, a note on a mode losing its
//! sound ten times as fast as its neighbour between two, where a piano is made so that its notes
//! are alike; its bridge joins many points, and its ribs and rim scatter what a plate's edge
//! sends straight back. So half of what the strings feel is the mean ([`Design::even`]), which
//! leaves each note a decay of its own within a few dB of its neighbours'. Below three times the
//! lowest mode's frequency the mean is faded out, as a board takes nothing from a string below
//! its own lowest modes, which an endless plate would.
//!
//! The long bridge runs from the treble, near the keyboard on the right, back and to the left as
//! far as A2; the bass strings cross over the others to a bridge of their own near the tail, the
//! lowest still to the left ([`Design::bridge`]).
//!
//! # Microphones
//!
//! A plate set in a wall gives, at a point in the air, a pressure that is the sum over its
//! surface of each part's acceleration, as late as the sound takes to get there and weaker with
//! the distance (Rayleigh's integral):
//!
//! ```text
//! p(t) = rho_air / (2 pi) * d/dt of the integral of v(x, t - R / c) / R over the board
//! ```
//!
//! A mode rings at its own frequency, so its lateness at each part of the board is a turn of
//! phase, and the integral over its shape is one complex number for each mode and microphone,
//! worked out once ([`Board::heard`]): how loud that mode is there and at what phase. Lateness
//! and loudness both come of where the microphone is: a mode is heard sooner and louder by the
//! microphone nearer where it moves, the modes a string rings are those that move at its bridge,
//! and so a pair of microphones hears a note where it is. The lid, the rim, the room, and the
//! sound from under the board are not here.
//!
//! # What the air takes
//!
//! Two things are a piano's and not a bare rectangle's. A mode loses to the air what it gives
//! it ([`radiated`], [`Board::fall`]), so the modes heard best are stilled soonest. And the
//! modes are made alike in what they give ([`Design::scattered`], [`Board::evened`]): a
//! rectangle's come in families, a few of each sending a beam of sound and the rest next to
//! none, where a board's ribs, bridges, and rim scatter every one of them. Without the two, a
//! tap anywhere on the board was heard with a hump 10 to 13 dB tall about 540 Hz.

use std::f64::consts::{PI, TAU};

use super::eigen::Complex;

/// The speed of sound in air, in metres a second, and the air's density, in kilograms a cubic
/// metre.
pub const SOUND: f64 = 343.0;
pub const AIR: f64 = 1.2;

/// A microphone: where it is, in metres across the board, back from its front edge, and above
/// it; which way it faces, a direction of length 1; and how much it favours what is in front of
/// it, from 0, hearing all round alike, through 0.5, a cardioid, which hears nothing from behind.
/// What comes from a direction at an angle a to its facing is heard (1 - pattern) + pattern *
/// cos a times over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Microphone {
    pub at: [f64; 3],
    pub toward: [f64; 3],
    pub pattern: f64,
}

impl Microphone {
    /// One that hears all round alike, at `at`.
    pub fn all_round(at: [f64; 3]) -> Self {
        Self { at, toward: [0.0, 0.0, -1.0], pattern: 0.0 }
    }

    /// A cardioid at `at` facing `toward`, which is made of length 1.
    pub fn cardioid(at: [f64; 3], toward: [f64; 3]) -> Self {
        let length = (toward[0] * toward[0] + toward[1] * toward[1] + toward[2] * toward[2]).sqrt().max(1e-9);
        Self { at, toward: toward.map(|part| part / length), pattern: 0.5 }
    }

    /// How far it is from the place `from`, in metres, never under a centimetre, and how much of
    /// what comes from there it hears.
    pub fn hears(&self, from: [f64; 3]) -> (f64, f64) {
        let away: [f64; 3] = std::array::from_fn(|k| from[k] - self.at[k]);
        let distance = (away[0] * away[0] + away[1] * away[1] + away[2] * away[2]).sqrt().max(0.01);
        let cosine = (away[0] * self.toward[0] + away[1] * self.toward[1] + away[2] * self.toward[2]) / distance;
        (distance, (1.0 - self.pattern) + self.pattern * cosine)
    }
}

/// How far a grand's modes are alike in what they give the air ([`Design::scattered`]).
pub const SCATTERED: f64 = 0.75;

/// Over how many times a mode's frequency, either side, the modes are kept as loud together as
/// they were when they are made alike ([`Board::evened`]).
const KEPT_WITHIN: f64 = 4.0;

/// The most modes a board has.
pub const MOST_MODES: usize = 1024;

/// A board, as numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Design {
    /// Across and from front to back, in metres.
    pub width: f64,
    pub depth: f64,
    /// The bending stiffness across and from front to back, in newton metres.
    pub stiff_across: f64,
    pub stiff_back: f64,
    /// Kilograms a square metre.
    pub mass: f64,
    /// The loss factor far up, and what is added to it low down, in hertz: a mode at f hertz has
    /// a loss factor of loss + low_loss / f, and falls by pi times that times f nepers a second.
    pub loss: f64,
    pub low_loss: f64,
    /// The frequency above which the bridge stiffens the board against the strings, in hertz.
    pub bridge_from: f64,
    /// How much of what the strings feel at the bridge is the board's mean, an endless plate's,
    /// and not its modes at that point, from 0 to 1.
    pub even: f64,
    /// How readily the bridge moves, as so many times what [`Design::mobility`] has for each key.
    pub mobile: f64,
    /// Below this, in hertz, a board gives less and less of its sound to the air, having no
    /// baffle: the sound from its two faces, opposite in sign, meets round its edge and cancels
    /// where the wavelength is long beside the board. A grand's A0 has next to nothing at its
    /// first two partials, 27 and 55 Hz, and most at its third.
    pub open: f64,
    /// How much a mode loses for what it gives the air, as so many times what a board giving
    /// sound from one face loses ([`Board::fall`]): 1 for a piano's, 0 for none.
    pub air: f64,
    /// How far the board's modes are alike in what they give the air, from 0, each as a bare
    /// rectangle's is, to 1, each as the modes about it are on average ([`Board::evened`]).
    pub scattered: f64,
    /// How many modes, the lowest so many.
    pub modes: usize,
}

impl Design {
    /// A concert grand's, with so many modes.
    pub fn grand(modes: usize) -> Self {
        Self {
            width: 1.4,
            depth: 1.45,
            stiff_across: 20_000.0,
            stiff_back: 235.0,
            mass: 5.0,
            loss: 0.01,
            low_loss: 8.0,
            bridge_from: 800.0,
            even: 0.5,
            mobile: 1.0,
            open: 100.0,
            air: 1.0,
            scattered: SCATTERED,
            modes: modes.clamp(1, MOST_MODES),
        }
    }

    /// Where key `key`'s strings cross the bridge, in metres across and back. The long bridge
    /// from C8, 0.90 of the way across and 0.12 back, bowing to A2, 0.22 across and 0.60 back;
    /// the bass bridge from G#2, 0.55 across and 0.84 back, to A0, 0.25 across and 0.93 back, near
    /// the tail, where the board's lowest modes hardly move: nearer the middle, a bass note beside
    /// the lowest mode gave it its sound in a second. A
    /// key beyond the piano's is at the bridge's end.
    pub fn bridge(&self, key: f64) -> [f64; 2] {
        let (across, back) = if key >= 45.0 {
            let along = ((108.0 - key) / 63.0).clamp(0.0, 1.0);
            // The bow: the bridge leaves the treble end running back, and turns left.
            let bowed = along * along * (3.0 - 2.0 * along);
            (0.90 - 0.68 * (0.6 * along + 0.4 * bowed), 0.12 + 0.48 * libm::pow(along, 0.8))
        } else {
            let along = ((44.0 - key) / 23.0).clamp(0.0, 1.0);
            (0.55 - 0.30 * along, 0.84 + 0.09 * along)
        };
        [across * self.width, back * self.depth]
    }

    /// The admittance of an endless plate of the board's stuff, in seconds a kilogram: what a
    /// point of the board comes to on average, a real number.
    pub fn point(&self) -> f64 {
        1.0 / (8.0 * ((self.stiff_across * self.stiff_back).sqrt() * self.mass).sqrt())
    }

    /// How readily the bridge moves under key `key`'s strings, beside the plate's own point: a
    /// board is thicker, its ribs closer, and its bridge nearer the rim toward the treble, and
    /// thinner and freer toward the bass, by half an octave for each octave of keys about C3,
    ///
    /// ```text
    /// mobility(key) = min(max(2^(-0.5 * (key - 48) / 12), 0.7), 0.3 * 2^(1.5 * (key - 21) / 12)),   within 0.05 and 2.5
    /// ```
    ///
    /// the second for the lowest octave, whose end of the bass bridge is by the rim: 0.3 at A0,
    /// 1.2 at C2, 1 at C3, and no less than 0.7, which it is from C4 up: the strings
    /// of a treble note are too far out of tune with one another, in hertz, to move the bridge
    /// together, so each falls alone, and a grand's C7 still falls 33 dB a second. A0 rings far
    /// longer than C2 does.
    ///
    /// which is what a grand's decays ask: its strings' first partials all fall some 20 to 30
    /// dB a second at first from C4 to C7 (a Yamaha C5, recorded close), where a bridge as readily
    /// moved everywhere would have C7's fall eight times as fast as C4's. What a string gives
    /// the plate is less by the square root of the same ([`Design::reach`]).
    pub fn mobility(&self, key: f64) -> f64 {
        let falling = libm::exp2(-0.5 * (key - 48.0) / 12.0);
        // And less again toward the lowest keys, whose end of the bass bridge is by the rim.
        let rising = 0.3 * libm::exp2(1.5 * (key - 21.0) / 12.0);
        let mobile = if self.mobile.is_finite() { self.mobile.clamp(0.01, 100.0) } else { 1.0 };
        (falling.max(0.7).min(rising) * mobile).clamp(0.005, 25.0)
    }

    /// How much of the force of key `key`'s strings reaches the plate: the square root of
    /// [`Design::mobility`], so that the plate is given what the strings lose; and above C4 less
    /// than that, by 4.5 dB for each octave, what a treble string loses at the bridge being more
    /// and more lost there and in the rim beside it, and less and less given to the board. That
    /// last is set by ear's stand-in, a recording: beside its C4, a Yamaha C5's C6 is 9 dB
    /// quieter and its C7 12, and without it the kit's were 3 dB louder.
    pub fn reach(&self, key: f64) -> f64 {
        let lost = libm::pow(10.0, -4.5 / 20.0 * ((key - 60.0) / 12.0).max(0.0));
        self.mobility(key).sqrt() * lost
    }

    /// The two steps of the bridge's stiffening, each a pole and a zero in hertz
    /// ([`Design::stiffened`]).
    pub fn bridge_steps(&self) -> [[f64; 2]; 2] {
        let from = self.bridge_from.max(1.0);
        let up = 10f64.sqrt();
        [[from, from * up], [from * 10.0, from * 10.0 * up]]
    }

    /// How much of a string's sound the bridge lets the board take at `hertz`, beside what the
    /// plate alone would: 1 far below [`Design::bridge_from`], less by 3 dB an octave above.
    pub fn stiffened(&self, hertz: f64) -> f64 {
        self.bridge_steps()
            .iter()
            .map(|&[pole, zero]| (1.0 + (hertz / zero).powi(2)) / (1.0 + (hertz / pole).powi(2)))
            .product()
    }

    /// The filter a force passes on its way through the bridge to the plate, at `rate`: for
    /// each step, the coefficients (b0, b1, a1) of y = b0 x + b1 x' - a1 y', the step's pole and
    /// zero by the bilinear transform with each at its own frequency. Its gain is the square
    /// root of [`Design::stiffened`], and 1 for a steady force.
    pub fn bridge_filter(&self, rate: f64) -> [[f32; 3]; 2] {
        self.bridge_steps().map(|[pole, zero]| {
            let warp = |hertz: f64| libm::tan(PI * (hertz / rate).min(0.49));
            // A pole and a zero have just the gain whose square the step is.
            let (p, z) = (warp(pole), warp(zero));
            let b0 = (1.0 + 1.0 / z) / (1.0 + 1.0 / p);
            let b1 = (1.0 - 1.0 / z) / (1.0 + 1.0 / p);
            let a1 = (1.0 - 1.0 / p) / (1.0 + 1.0 / p);
            [b0 as f32, b1 as f32, a1 as f32]
        })
    }
}

/// A board's modes, lowest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub design: Design,
    /// Each mode's frequency, in hertz.
    hertz: Box<[f64]>,
    /// Each mode's half waves across and from front to back.
    waves: Box<[[u16; 2]]>,
    /// How well each mode gives its sound to the air, beside a piston of the board's size moving
    /// as fast ([`radiated`]).
    given: Box<[f64]>,
}

/// For each mode, the mean of `of` over the modes from 1 / `within` to `within` times its
/// frequency, as `size` sizes each: what the modes about it come to.
pub fn evened_about<T: Copy>(hertz: &[f64], of: &[T], within: f64, size: impl Fn(T) -> f64) -> Vec<f64> {
    let (mut from, mut to, mut sum) = (0, 0, 0.0);
    let mut about = Vec::with_capacity(hertz.len());
    for &at in hertz {
        while to < hertz.len() && hertz[to] <= within * at {
            sum += size(of[to]);
            to += 1;
        }
        while hertz[from] < at / within {
            sum -= size(of[from]);
            from += 1;
        }
        about.push((sum / (to - from) as f64).max(0.0));
    }
    about
}

/// `own` so far toward `about`, in proportion: own^(1 - by) * about^by, and nothing of nothing.
pub fn blend(own: f64, about: f64, by: f64) -> f64 {
    if own > 0.0 && about > 0.0 { libm::pow(own, 1.0 - by) * libm::pow(about, by) } else { own.max(0.0) * (1.0 - by) }
}

/// The square of the size of the integral of sin(q x) e^(i a x) over a length, q being so many
/// half waves in the length: what a mode's shape one way sends in the direction whose wavenumber
/// along the board is `a`.
fn sent(half_waves: u16, length: f64, a: f64) -> f64 {
    let q = f64::from(half_waves) * PI / length;
    // Where the two agree the integral is half the length.
    if ((a - q) * length).abs() < 1e-3 {
        return 0.25 * length * length;
    }
    let sign = if half_waves % 2 == 0 { 1.0 } else { -1.0 };
    2.0 * q * q * (1.0 - sign * libm::cos(a * length)) / ((q * q - a * a) * (q * q - a * a))
}

/// How well mode (`across`, `back`) of a board `width` by `depth`, set in a wall and ringing at
/// `hertz`, gives its sound to the air on one face: the power it gives, over what a piston of the
/// board's size would give moving as fast on average (Wallace, 1972). Far below 1 for a mode
/// whose waves are slower than the air's, whose humps and hollows cancel one another all but at
/// the edges; about 1 for one whose waves are faster; and most, some 2 or 3, where the two are as
/// fast, the mode's sound then leaving along the board.
///
/// ```text
/// given = 4 k / (pi^2 A) * integral over a from 0 to k of X(a) *
///         integral over u from 0 to pi / 2 of Y(sqrt(k^2 - a^2) sin u)
/// ```
///
/// k the air's wavenumber, A the board's area, and X and Y what the shape each way sends
/// ([`sent`]): the far sound's power summed over every direction above the board, with the
/// directions counted by their wavenumbers along it.
pub fn radiated(across: u16, back: u16, width: f64, depth: f64, hertz: f64) -> f64 {
    let k = TAU * hertz / SOUND;
    // Four points to each lobe of what a shape sends, each way.
    let steps = |length: f64| ((4.0 * k * length / PI).ceil() as usize).clamp(24, 4096);
    let (na, nu) = (steps(width), steps(depth * PI / 2.0));
    let mut sum = 0.0;
    for i in 0..na {
        let a = k * (i as f64 + 0.5) / na as f64;
        let reach = (k * k - a * a).max(0.0).sqrt();
        let mut inner = 0.0;
        for j in 0..nu {
            let u = 0.5 * PI * (j as f64 + 0.5) / nu as f64;
            inner += sent(back, depth, reach * libm::sin(u));
        }
        sum += sent(across, width, a) * inner;
    }
    let (da, du) = (k / na as f64, 0.5 * PI / nu as f64);
    4.0 * k / (PI * PI * width * depth) * sum * da * du
}

impl Board {
    /// The lowest `design.modes` modes. It allocates: not for the audio thread.
    pub fn new(design: Design) -> Self {
        let count = design.modes.clamp(1, MOST_MODES);
        let cross = (design.stiff_across * design.stiff_back).sqrt();
        let square = |m: usize, n: usize| {
            let (a, b) = (m as f64 * PI / design.width, n as f64 * PI / design.depth);
            (design.stiff_across * a.powi(4) + 2.0 * cross * a * a * b * b + design.stiff_back * b.powi(4)) / design.mass
        };
        // Every pair within a square of half waves that holds more than enough, sorted.
        // Wide enough that a board many times stiffer one way than the other, whose modes are
        // nearly all of few half waves the stiff way and many the other, still has its count.
        let side = ((4.0 * count as f64).sqrt().ceil() as usize * 4 + 8).min(4096);
        let mut pairs: Vec<(f64, usize, usize)> = Vec::with_capacity(side * side);
        for m in 1..=side {
            for n in 1..=side {
                pairs.push((square(m, n), m, n));
            }
        }
        pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // Only those below the least of the square's edges are sure to be the lowest.
        let sure = square(side, 1).min(square(1, side));
        pairs.retain(|pair| pair.0 < sure);
        pairs.truncate(count);
        let hertz: Box<[f64]> = pairs.iter().map(|pair| pair.0.sqrt() / TAU).collect();
        // What each mode gives the air, the costly part, a few modes at a time on every core.
        let mut own = vec![0.0f64; pairs.len()];
        let workers = std::thread::available_parallelism().map_or(1, |n| n.get()).clamp(1, 16);
        let next = std::sync::atomic::AtomicUsize::new(0);
        const AT_A_TIME: usize = 8;
        let parts = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                let (next, parts, pairs, hertz) = (&next, &parts, &pairs, &hertz);
                scope.spawn(move || {
                    loop {
                        let from = next.fetch_add(AT_A_TIME, std::sync::atomic::Ordering::Relaxed);
                        if from >= pairs.len() {
                            break;
                        }
                        let to = (from + AT_A_TIME).min(pairs.len());
                        let part: Vec<f64> = (from..to)
                            .map(|m| radiated(pairs[m].1 as u16, pairs[m].2 as u16, design.width, design.depth, hertz[m]))
                            .collect();
                        parts.lock().expect("no mode panics").push((from, part));
                    }
                });
            }
        });
        for (from, part) in parts.into_inner().expect("no mode panics") {
            own[from..from + part.len()].copy_from_slice(&part);
        }
        // Scattered: each mode's toward the mean of those within an octave of it.
        let about = evened_about(&hertz, &own, 2.0, |given| given);
        let scattered = design.scattered.clamp(0.0, 1.0);
        let given = own.iter().zip(&about).map(|(&own, &about)| blend(own, about, scattered)).collect();
        Self { design, hertz, waves: pairs.iter().map(|pair| [pair.1 as u16, pair.2 as u16]).collect(), given }
    }

    pub fn count(&self) -> usize {
        self.hertz.len()
    }

    /// Mode `m`'s frequency, in hertz.
    pub fn hertz(&self, m: usize) -> f64 {
        self.hertz[m]
    }

    /// How well mode `m` gives its sound to the air: its own ([`radiated`]), scattered
    /// ([`Board::evened`]).
    pub fn given(&self, m: usize) -> f64 {
        self.given[m]
    }

    /// What a microphone hears of each mode, `heard` as [`Board::heard`] has it mode by mode,
    /// with the modes made alike by [`Design::scattered`]: each keeps its phase, and its size
    /// goes so far toward the root mean square size of the modes within an octave of it,
    ///
    /// ```text
    /// |heard'| = |heard|^(1 - scattered) * about^scattered
    /// ```
    ///
    /// and then by as much as leaves the modes within [`KEPT_WITHIN`] either side as loud
    /// together as they were, so that the board is as bright and as loud as it was and only
    /// smoother: over two octaves either side and not one, or what the loudest modes had is
    /// handed to their near neighbours, and the hump is a wider one.
    ///
    /// A bare rectangle's modes come in families, one for each count of half waves across the
    /// ribs, and what the air takes of them is all or nothing: the first few of a family send a
    /// beam of sound along the board, loudest low over its front where a player sits, and the
    /// rest, whose humps and hollows cancel, send next to none. With the board as stiff along
    /// its ribs as it is here, the families of 1, 3, and 5 half waves begin at 56, 461, and 1272
    /// Hz, so a tap anywhere was heard with a hump 10 to 13 dB tall from 480 to 600 Hz, three
    /// modes each 25 dB over the common run, and the stretch below it all but empty (Rory, 28
    /// November 2026: "the board of the piano has a very strong resonance... even the hammer
    /// triggers it, and specific notes can make it sing unpleasantly"). A piano's board is no
    /// such thing: its ribs are apart, its bridges cross them, and its rim is no rectangle, and
    /// each scatters a wave into every direction, so that its modes are far more alike, none
    /// silent and none a beam. That is stood for here, as the mean at the bridge is by
    /// [`Design::even`]; what the modes lose to the air ([`Board::fall`]) is evened the same,
    /// by their mean, since a mode heard more gives more.
    pub fn evened(&self, heard: &[Complex]) -> Vec<Complex> {
        let hertz = &self.hertz[..heard.len()];
        let about = evened_about(hertz, heard, 2.0, |heard: Complex| heard.norm());
        let before = evened_about(hertz, heard, KEPT_WITHIN, |heard: Complex| heard.norm());
        let scattered = self.design.scattered.clamp(0.0, 1.0);
        let evened: Vec<Complex> = heard
            .iter()
            .zip(&about)
            .map(|(&heard, &about)| {
                let own = heard.abs();
                if own > 0.0 { heard.scale(blend(own, about.sqrt(), scattered) / own) } else { heard }
            })
            .collect();
        let after = evened_about(hertz, &evened, KEPT_WITHIN, |heard: Complex| heard.norm());
        evened
            .iter()
            .zip(before.iter().zip(&after))
            .map(|(&heard, (&before, &after))| if after > 0.0 { heard.scale((before / after).sqrt()) } else { heard })
            .collect()
    }

    /// Mode `m`'s fall, in nepers a second: the wood's and the rim's, pi * (loss + low_loss / f)
    /// * f, and what it loses to the air, air * rho_air * c * given / (2 mass). The last is a
    /// piston's from one face: a board moving at v gives the air rho_air c v^2 watts a square
    /// metre from a face, and holds mass v^2 joules a square metre at its fastest, so its
    /// motion falls by rho_air c / (2 mass) nepers a second for each face, 41 at 5 kg a square
    /// metre, and a mode by `given` times that. So the modes the air hears best are the ones it
    /// stills soonest. One face and not two, because this plate, as stiff along its ribs as it
    /// is, gives the air more below 1 kHz than a piano's board does; with one, the whole loss is
    /// what is measured of grands' boards, 2 to 4 percent from 500 Hz to 3 kHz (Ege, 2009).
    pub fn fall(&self, m: usize) -> f64 {
        let air = self.design.air.max(0.0) * AIR * SOUND * self.given[m] / (2.0 * self.design.mass);
        PI * (self.design.loss * self.hertz[m] + self.design.low_loss) + air
    }

    /// Each mode's own mass, in kilograms: a quarter of the board's.
    pub fn mode_mass(&self) -> f64 {
        self.design.mass * self.design.width * self.design.depth / 4.0
    }

    /// How far mode `m` moves at `point`, metres across and back, as a share of its most.
    pub fn shape(&self, m: usize, point: [f64; 2]) -> f64 {
        let [across, back] = self.waves[m];
        libm::sin(f64::from(across) * PI * point[0] / self.design.width)
            * libm::sin(f64::from(back) * PI * point[1] / self.design.depth)
    }

    /// How readily `point` moves for a force at `hertz`, as the strings on the bridge find it:
    /// velocity over force, in seconds a kilogram.
    pub fn admittance(&self, point: [f64; 2], hertz: f64) -> Complex {
        let w = TAU * hertz;
        let mass = self.mode_mass();
        let mut sum = Complex::ZERO;
        for m in 0..self.count() {
            let shape = self.shape(m, point);
            let own = TAU * self.hertz[m];
            let under = Complex::new(mass * (own * own - w * w), mass * 2.0 * self.fall(m) * w);
            sum = sum + Complex::new(0.0, w * shape * shape) / under;
        }
        // The mean is an endless plate's, which takes sound at any frequency; a board takes none
        // below its lowest modes, so the mean is faded out there, by the fourth power below
        // three times the lowest mode's frequency.
        let floor = 3.0 * self.hertz[0];
        let even = self.design.even.clamp(0.0, 1.0) / (1.0 + (floor / hertz.max(1e-3)).powi(4));
        let mean = Complex::new(self.design.point() * even, 0.0);
        (sum.scale(1.0 - even) + mean).scale(self.design.stiffened(hertz))
    }

    /// What key `key`'s strings feel at the bridge at `hertz`: the admittance at the key's place,
    /// by how readily the bridge moves there ([`Design::mobility`]).
    pub fn seen(&self, key: f64, hertz: f64) -> Complex {
        self.admittance(self.design.bridge(key), hertz).scale(self.design.mobility(key))
    }

    /// What `microphone` hears of mode `m`: the integral over the board of the mode's shape,
    /// turned by the phase the sound's way there takes at the mode's frequency, weakened by the
    /// distance, and by how much the microphone hears from that way. The pressure there is
    /// rho_air / (2 pi) times the rate of change of the sum, over the modes, of the real part of
    /// this times the mode's velocity as a complex number.
    ///
    /// The board is summed on a grid of at least six points to each half wave of the mode and
    /// four to each wavelength in the air, each way.
    pub fn heard(&self, m: usize, microphone: &Microphone) -> Complex {
        let [across, back] = self.waves[m];
        let (width, depth) = (self.design.width, self.design.depth);
        let wavenumber = TAU * self.hertz[m] / SOUND;
        let points = |half_waves: u16, length: f64| {
            let for_shape = 6.0 * f64::from(half_waves);
            let for_air = 4.0 * length * self.hertz[m] / SOUND;
            (for_shape.max(for_air).ceil() as usize).clamp(8, 1024)
        };
        let (nx, ny) = (points(across, width), points(back, depth));
        let (dx, dy) = (width / nx as f64, depth / ny as f64);
        // The shape is a product, so each way's sines are worked once.
        let sines = |half_waves: u16, count: usize| -> Vec<f64> {
            (0..count).map(|k| libm::sin(f64::from(half_waves) * PI * (k as f64 + 0.5) / count as f64)).collect()
        };
        let (sx, sy) = (sines(across, nx), sines(back, ny));
        let mut sum = Complex::ZERO;
        for (j, &shape_y) in sy.iter().enumerate() {
            let (mut re, mut im) = (0.0, 0.0);
            for (i, &shape_x) in sx.iter().enumerate() {
                // Never nearer than a centimetre: a microphone is not on the board.
                let (distance, gain) = microphone.hears([(i as f64 + 0.5) * dx, (j as f64 + 0.5) * dy, 0.0]);
                let phase = wavenumber * distance;
                let weighed = shape_x * gain / distance;
                re += weighed * libm::cos(phase);
                im -= weighed * libm::sin(phase);
            }
            sum = sum + Complex::new(re * shape_y, im * shape_y);
        }
        sum.scale(dx * dy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grands_board_has_its_lowest_mode_and_its_modes_as_dense() {
        let board = Board::new(Design::grand(512));
        assert_eq!(board.count(), 512);
        assert!((25.0..=65.0).contains(&board.hertz(0)), "{}", board.hertz(0));
        assert!((0..511).all(|m| board.hertz(m) <= board.hertz(m + 1)));
        // About one to 20 Hz: the 512th is near 10 kHz.
        assert!((8000.0..=14_000.0).contains(&board.hertz(511)), "{}", board.hertz(511));
        // The lowest moves most in the middle and not at an edge.
        assert!((board.shape(0, [0.7, 0.725]) - 1.0).abs() < 1e-9 && board.shape(0, [0.0, 0.725]).abs() < 1e-9);
    }

    /// Averaged over a band and over the bridge, a point moves as an endless plate's does; and
    /// the bridge's mass holds it stiller above its corner.
    #[test]
    fn a_point_moves_as_an_endless_plate_on_average() {
        let mut design = Design::grand(512);
        design.bridge_from = 1e9;
        design.even = 0.0;
        let board = Board::new(design);
        let (mut sum, mut count) = (0.0, 0.0);
        for key in [50.0, 60.0, 70.0, 80.0, 90.0] {
            for step in 0..200 {
                let hertz = 400.0 + 8.0 * step as f64;
                sum += board.admittance(design.bridge(key), hertz).re;
                count += 1.0;
            }
        }
        let mean = sum / count;
        assert!((mean / design.point()).log2().abs() < 0.6, "{mean} beside {}", design.point());
        // The bridge takes less above where it stiffens: a quarter of the sound two decades up,
        // and the filter the force passes is the square root of that.
        let stiff = Design::grand(512);
        assert!((stiff.stiffened(30.0) - 1.0).abs() < 0.02);
        let far = stiff.stiffened(1e7);
        assert!((far - 0.01).abs() < 0.002, "{far}");
        let (rate, hertz) = (48_000.0, 3000.0);
        let steps = stiff.bridge_filter(rate);
        let (mut re, mut im) = (1.0f64, 0.0f64);
        let w = TAU * hertz / rate;
        for [b0, b1, a1] in steps {
            let (b0, b1, a1) = (f64::from(b0), f64::from(b1), f64::from(a1));
            // (b0 + b1 e^-iw) / (1 + a1 e^-iw)
            let over = Complex::new(b0 + b1 * w.cos(), -b1 * w.sin());
            let under = Complex::new(1.0 + a1 * w.cos(), -a1 * w.sin());
            let step = Complex::new(re, im) * over / under;
            (re, im) = (step.re, step.im);
        }
        let gain = (re * re + im * im).sqrt();
        assert!((gain / stiff.stiffened(hertz).sqrt()).log2().abs() < 0.2, "{gain} beside {}", stiff.stiffened(hertz).sqrt());
    }

    /// The bridge is on the board, the treble to the right and near the keyboard, the bass far
    /// back; and a point of the board takes nothing but takes sound: the real part is never
    /// below nothing.
    #[test]
    fn the_bridge_is_on_the_board_and_only_takes_sound() {
        let design = Design::grand(256);
        let board = Board::new(design);
        for key in 0..=127 {
            let [x, y] = design.bridge(f64::from(key));
            assert!(x > 0.1 && x < design.width - 0.1 && y > 0.1 && y < design.depth - 0.1, "key {key}: {x} {y}");
            for hertz in [30.0, 100.0, 440.0, 2000.0, 9000.0] {
                assert!(board.admittance([x, y], hertz).re >= 0.0, "key {key} at {hertz}");
            }
        }
        assert!(design.bridge(108.0)[0] > design.bridge(60.0)[0] && design.bridge(108.0)[1] < design.bridge(60.0)[1]);
        assert!(design.bridge(21.0)[1] > design.bridge(60.0)[1]);
    }

    /// The lowest mode, far below where the board's waves outrun the air's, is heard from
    /// straight above as a piston of its mean size: the integral of its shape over the distance,
    /// with next to no turn beyond the distance's own.
    #[test]
    fn a_microphone_far_above_hears_the_lowest_mode_as_a_piston() {
        let design = Design::grand(64);
        let board = Board::new(design);
        let height = 30.0;
        let above = Microphone::all_round([design.width / 2.0, design.depth / 2.0, height]);
        let heard = board.heard(0, &above);
        // The mean of sin sin over the board is (2 / pi)^2.
        let piston = (2.0 / PI).powi(2) * design.width * design.depth / height;
        assert!((heard.abs() / piston - 1.0).abs() < 0.02, "{} beside {piston}", heard.abs());
        let turn = TAU * board.hertz(0) / SOUND * height;
        let wanted = Complex::new(turn.cos(), -turn.sin());
        let got = heard.scale(1.0 / heard.abs());
        assert!((got - wanted).abs() < 0.05, "{got:?} beside {wanted:?}");
        // A mode with a line down its middle is not heard from straight above it at all.
        let odd = (0..64).find(|&m| board.shape(m, [design.width / 2.0, design.depth / 2.0]).abs() < 1e-9).unwrap();
        assert!(board.heard(odd, &above).abs() < 1e-3 * piston);
        // A cardioid facing the board hears it as well, and one facing away hardly at all.
        let facing = Microphone::cardioid(above.at, [0.0, 0.0, -1.0]);
        let turned = Microphone::cardioid(above.at, [0.0, 0.0, 1.0]);
        assert!((board.heard(0, &facing).abs() / heard.abs() - 1.0).abs() < 0.01);
        assert!(board.heard(0, &turned).abs() < 0.01 * heard.abs());
    }

    /// A mode whose waves are far slower than the air's gives it little, and one whose waves are
    /// far faster gives it what a piston does; what a mode gives is what stills it, over the
    /// wood's own loss, and nothing where the air takes nothing.
    #[test]
    fn a_mode_gives_the_air_what_its_waves_let_it_and_loses_as_much() {
        let design = Design::grand(128);
        // Twenty half waves from front to back at 100 Hz: 14 cm a wave, where the air's is 3.4 m.
        assert!(radiated(1, 20, design.width, design.depth, 100.0) < 0.02);
        // One hump over the whole board at 5 kHz: a piston.
        let piston = radiated(1, 1, design.width, design.depth, 5000.0);
        assert!((0.8..=1.3).contains(&piston), "{piston}");
        let board = Board::new(design);
        let still = Board::new(Design { air: 0.0, ..design });
        for m in 0..board.count() {
            let wood = PI * (design.loss * board.hertz(m) + design.low_loss);
            assert!((still.fall(m) - wood).abs() < 1e-9);
            assert!(board.fall(m) >= wood && board.fall(m) <= wood + 0.5 * AIR * SOUND * 4.0 / design.mass, "mode {m}");
        }
        assert!((0..board.count()).any(|m| board.fall(m) > 1.3 * still.fall(m)));
    }

    /// A bare rectangle's modes are heard all or nothing, a few of them many times over those
    /// about them; scattered as a piano's are, none is, and the modes together are as loud as
    /// they were.
    #[test]
    fn no_mode_is_heard_far_over_those_about_it() {
        let design = Design::grand(128);
        let player = Microphone::all_round([0.45 * design.width, -0.25, 0.45]);
        // The most any mode from 300 Hz up is heard over the root mean square of those within
        // an octave of it, and the modes' whole power.
        let measured = |scattered: f64| {
            let board = Board::new(Design { scattered, ..design });
            let own: Vec<Complex> = (0..board.count()).map(|m| board.heard(m, &player)).collect();
            let heard = board.evened(&own);
            let hertz: Vec<f64> = (0..board.count()).map(|m| board.hertz(m)).collect();
            let about = evened_about(&hertz, &heard, 2.0, |heard: Complex| heard.norm());
            let most = (0..board.count())
                .filter(|&m| hertz[m] > 300.0)
                .map(|m| heard[m].abs() / about[m].sqrt())
                .fold(0.0, f64::max);
            (most, heard.iter().map(|heard| heard.norm()).sum::<f64>())
        };
        let (bare, bare_power) = measured(0.0);
        let (grand, grand_power) = measured(SCATTERED);
        let (even, _) = measured(1.0);
        assert!(bare > 2.5, "{bare}");
        assert!(grand < 1.6 && grand < 0.6 * bare, "{grand} beside {bare}");
        assert!(even < 1.25, "{even}");
        assert!((grand_power / bare_power).log2().abs() < 0.6, "{grand_power} beside {bare_power}");
    }

    /// A microphone nearer one side hears a high mode there sooner and louder than one far
    /// off: what places a note.
    #[test]
    fn the_nearer_microphone_hears_more() {
        let design = Design::grand(256);
        let board = Board::new(design);
        let (near, far) = (Microphone::all_round([0.3, 0.5, 0.3]), Microphone::all_round([0.3, 0.5, 2.4]));
        let (mut near_power, mut far_power) = (0.0, 0.0);
        for m in 100..200 {
            near_power += board.heard(m, &near).norm();
            far_power += board.heard(m, &far).norm();
        }
        assert!(near_power > 1.5 * far_power, "{near_power} beside {far_power}");
    }
}
