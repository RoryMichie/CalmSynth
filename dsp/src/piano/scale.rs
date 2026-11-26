//! A grand piano's scale: for each key, the strings and the hammer as a maker would specify
//! them, in SI units, from which everything else about the note follows.
//!
//! Nothing here is measured from one piano. The lengths, wire, and tensions follow the rules
//! makers work by, and come out near published scales of concert grands; the hammers are Chaigne
//! and Askenfelt's (1994) for C2, C4, and C7, joined by straight lines over the keys. A string's
//! own loss is `loss` + `top_loss` * w^2 nepers a second at w radians a second: 0.1 for a wound
//! string and 0.15 for a plain one, which is how fast a note's last sound falls, about 1 dB a
//! second, as a Yamaha C5's does (the Salamander grand's recordings); and Chaigne and Askenfelt's
//! 6.25e-9 above, twice that for a wound string.
//!
//! # Strings
//!
//! The speaking length doubles a little short of every octave down from 5 cm at C8, and is held
//! under the case's length in the bass:
//!
//! ```text
//! ideal  = 0.050 * 2^(0.93 * (108 - key) / 12)                      metres
//! length = ideal / (1 + (ideal / 2.05)^3)^(1/3)
//! ```
//!
//! 0.65 m at C4, 1.38 m where the plain wire ends, 2.01 m at A0. From A2 (key 45) up the strings
//! are plain steel, 0.775 mm at C8 and thicker by 0.00595 mm a key downward, and the tension is
//! whatever tunes that wire at that length, 650 to 900 N. Below A2 they are wound: the tension is
//! chosen, 700 N at the break rising to 1200 at A0, the copper is whatever mass tunes the string,
//! and the steel core, 1 mm at the break and 1.575 at A0, is what makes the string stiff.
//!
//! ```text
//! mass per metre  mu = density * pi d^2 / 4   (plain)      mu = T / (2 L f)^2   (wound)
//! tension         T  = mu (2 L f)^2           (plain)
//! inharmonicity   B  = pi^3 E d_core^4 / (64 T L^2)
//! impedance       Z  = sqrt(T mu)
//! ```
//!
//! B is 1.2e-4 at A0, falls to 7e-5 at the top of the wound strings, steps up to 1.4e-4 where
//! the plain wire begins, and rises from there to 3.5e-4 at C4 and 0.02 at C8: the knee a real
//! scale has at its bass break. A0 to E1 have one string, F1 to G#2 two, and A2 up three.
//!
//! A string also moves along its length. Its lowest such mode is at
//!
//! ```text
//! longitudinal = sqrt(E S_core / mu) / (2 L)
//! ```
//!
//! 14 to 15 times the note for plain wire whatever the tuning, and lower for a wound string,
//! whose copper adds mass and no stiffness.
//!
//! # Tuning
//!
//! A tuner tunes octaves so that partials meet, and a stiff string's partials are sharp, so the
//! treble comes out sharp of equal temperament and the bass flat. [`Scale::new`] does the same:
//! A#3 to A4 are equal temperament from A4 at 440 Hz; above, each note's second partial meets
//! the fourth of the note an octave below (its first meeting the second, from A5 up); below, each
//! note's fourth meets the second of the note an octave above (its sixth meeting the third, below
//! E2). C8 comes out some 30 cents sharp and A0 some 10 flat.
//!
//! # Hammers
//!
//! A hammer is a mass and a felt, the felt a spring that hardens as it is pressed: force = K *
//! compression^p. By key, in straight lines (the stiffness in its logarithm):
//!
//! ```text
//! key          21 (A0)   36 (C2)   60 (C4)   96 (C7)   108 (C8)
//! mass, g      6.1       4.9       2.97      2.2       2.0
//! K, N/m^p     8.7e7     4e8       4.5e9     1e12      6e12
//! p            2.2       2.3       2.5       3.0       3.15
//! strikes at   0.12      0.12      0.12      0.0625    0.055      of the length, from the near end
//! ```
//!
//! These are for one string; a hammer on three strings is three such side by side.

use std::f64::consts::PI;

/// The lowest and highest keys of a piano, A0 and C8, as MIDI numbers them.
pub const LOWEST_KEY: u8 = 21;
pub const HIGHEST_KEY: u8 = 108;

/// The first key with plain wire, A2: below it the strings are wound.
pub const FIRST_PLAIN: u8 = 45;

/// Young's modulus of steel wire, in pascals, and its density, in kilograms a cubic metre.
const STEEL: f64 = 2.0e11;
const STEEL_DENSITY: f64 = 7850.0;

/// One key's strings and hammer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    /// The note in equal temperament, in hertz, and as tuned.
    pub equal: f64,
    pub hertz: f64,
    /// How many strings the note has.
    pub strings: usize,
    /// The speaking length, in metres; the tension, in newtons; the mass, in kilograms a metre.
    pub length: f64,
    pub tension: f64,
    pub mass: f64,
    /// Whether the string is wound, and its steel's diameter, in metres.
    pub wound: bool,
    pub core: f64,
    /// The inharmonicity B: partial n is at n f sqrt((1 + B n^2) / (1 + B)).
    pub inharmonicity: f64,
    /// The string's wave impedance, sqrt(T mu), in kilograms a second.
    pub impedance: f64,
    /// The steel's stiffness along the string, E S, in newtons; and the lowest mode along the
    /// string, in hertz.
    pub along: f64,
    pub longitudinal: f64,
    /// The string's own losses: a partial at w radians a second falls by `loss` + `top_loss` *
    /// w^2 nepers a second, before the bridge takes anything.
    pub loss: f64,
    pub top_loss: f64,
    /// The hammer for one string: its mass, in kilograms; the felt's stiffness K and exponent p;
    /// and where it strikes, as a share of the length from the near end.
    pub hammer_mass: f64,
    pub felt: f64,
    pub exponent: f64,
    pub strike: f64,
}

impl Key {
    /// Partial `n`'s frequency over the note's, n from 1.
    pub fn ratio(&self, n: usize) -> f64 {
        let n = n as f64;
        let b = self.inharmonicity;
        n * ((1.0 + b * n * n) / (1.0 + b)).sqrt()
    }
}

/// A value by key, in straight lines between the places given and level beyond them.
fn by_key(key: f64, places: &[(f64, f64)]) -> f64 {
    let (first, last) = (places[0], places[places.len() - 1]);
    if key <= first.0 {
        return first.1;
    }
    if key >= last.0 {
        return last.1;
    }
    let above = places.iter().position(|place| place.0 >= key).expect("within the places");
    let (a, b) = (places[above - 1], places[above]);
    a.1 + (b.1 - a.1) * (key - a.0) / (b.0 - a.0)
}

/// One key as the scale has it, tuned to equal temperament; `key` is held within 0 to 127, the
/// rules running on beyond the piano's own keys.
fn untuned(key: u8) -> Key {
    let k = f64::from(key.min(127));
    let equal = 440.0 * libm::exp2((k - 69.0) / 12.0);
    let ideal = 0.050 * libm::exp2(0.93 * (108.0 - k) / 12.0);
    let length = ideal / libm::cbrt(1.0 + libm::pow(ideal / 2.05, 3.0));
    let wound = key < FIRST_PLAIN;
    let (tension, mass, core) = if wound {
        let below = f64::from(FIRST_PLAIN - 1) - k;
        let tension = 700.0 + 500.0 * (below / 23.0).min(1.5);
        (tension, tension / libm::pow(2.0 * length * equal, 2.0), 1.0e-3 + 0.025e-3 * below.min(35.0))
    } else {
        let diameter = (0.775e-3 + 0.00595e-3 * (108.0 - k)).max(0.6e-3);
        let mass = STEEL_DENSITY * PI * diameter * diameter / 4.0;
        (mass * libm::pow(2.0 * length * equal, 2.0), mass, diameter)
    };
    let section = PI * core * core / 4.0;
    let along = STEEL * section;
    Key {
        equal,
        hertz: equal,
        strings: if key < 29 {
            1
        } else if wound {
            2
        } else {
            3
        },
        length,
        tension,
        mass,
        wound,
        core,
        inharmonicity: PI.powi(3) * STEEL * core.powi(4) / (64.0 * tension * length * length),
        impedance: (tension * mass).sqrt(),
        along,
        longitudinal: (along / mass).sqrt() / (2.0 * length),
        // The air and the wire: what the slowest of a note's modes falls by, 1 dB a second in
        // the bass and 1.3 in the middle, as a grand's notes do once their first sound has gone.
        loss: if wound { 0.1 } else { 0.15 },
        top_loss: by_key(k, &[(44.0, 1.2e-8), (45.0, 6.25e-9)]),
        hammer_mass: by_key(k, &[(21.0, 6.1e-3), (36.0, 4.9e-3), (60.0, 2.97e-3), (96.0, 2.2e-3), (108.0, 2.0e-3)]),
        felt: libm::pow(10.0, by_key(k, &[(21.0, 7.94), (36.0, 8.602), (60.0, 9.653), (96.0, 12.0), (108.0, 12.78)])),
        exponent: by_key(k, &[(21.0, 2.2), (36.0, 2.3), (60.0, 2.5), (96.0, 3.0), (108.0, 3.15)]),
        strike: by_key(k, &[(60.0, 0.12), (96.0, 0.0625), (108.0, 0.055)]),
    }
}

/// How the scale's wire is made other than the rules have it: each a multiplier, 1 as they have
/// it. The stiffness is the inharmonicity's, and the losses the string's own two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wire {
    pub stiffness: f64,
    pub loss: f64,
    pub top_loss: f64,
}

impl Default for Wire {
    fn default() -> Self {
        Self { stiffness: 1.0, loss: 1.0, top_loss: 1.0 }
    }
}

/// Every key's strings and hammer, 0 to 127, tuned.
#[derive(Clone, Debug, PartialEq)]
pub struct Scale {
    keys: Box<[Key]>,
}

impl Scale {
    /// The scale, of `wire`, tuned as a tuner tunes it where `stretched`, and to equal
    /// temperament otherwise. The tuning follows the wire's stiffness, as a tuner would. It
    /// allocates: not for the audio thread.
    pub fn new(stretched: bool, wire: &Wire) -> Self {
        let within = |x: f64, least: f64, most: f64| if x.is_finite() { x.clamp(least, most) } else { 1.0 };
        let mut keys: Vec<Key> = (0..=127u8).map(untuned).collect();
        for key in &mut keys {
            key.inharmonicity *= within(wire.stiffness, 0.0, 16.0);
            key.loss *= within(wire.loss, 0.01, 100.0);
            key.top_loss *= within(wire.top_loss, 0.01, 100.0);
        }
        if stretched {
            // Upward from A4: the octave's lower note is already tuned.
            for key in 70..=127usize {
                let (low, high) = (keys[key - 12], keys[key]);
                let (of_low, of_high) = if key >= 81 { (2, 1) } else { (4, 2) };
                keys[key].hertz = low.hertz * low.ratio(of_low) / high.ratio(of_high);
            }
            // Downward from A#3: the octave's upper note is already tuned.
            for key in (0..58usize).rev() {
                let (low, high) = (keys[key], keys[key + 12]);
                let (of_low, of_high) = if key < 40 { (6, 3) } else { (4, 2) };
                keys[key].hertz = high.hertz * high.ratio(of_high) / low.ratio(of_low);
            }
        }
        Self { keys: keys.into_boxed_slice() }
    }

    /// The key's strings and hammer; a key past 127 is 127.
    pub fn key(&self, key: u8) -> &Key {
        &self.keys[usize::from(key.min(127))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_is_a_grands() {
        let scale = Scale::new(false, &Wire::default());
        let (a0, c2, c4, c7, c8) = (scale.key(21), scale.key(36), scale.key(60), scale.key(96), scale.key(108));
        assert!((c4.length - 0.654).abs() < 0.01 && (a0.length - 2.01).abs() < 0.03, "{} {}", c4.length, a0.length);
        assert!((c8.length - 0.050).abs() < 0.001);
        // Tensions a frame can bear, and every one a wire can.
        for key in LOWEST_KEY..=HIGHEST_KEY {
            let k = scale.key(key);
            assert!((550.0..=1300.0).contains(&k.tension), "key {key}: {} N", k.tension);
            let stress = k.tension / (PI * k.core * k.core / 4.0);
            assert!(stress < 2.0e9, "key {key}: {stress} Pa");
        }
        // The inharmonicity's knee at the break, and its size at the ends and the middle.
        assert!((2.5e-4..=4.5e-4).contains(&c4.inharmonicity), "{}", c4.inharmonicity);
        assert!((0.012..=0.03).contains(&c8.inharmonicity), "{}", c8.inharmonicity);
        assert!((5e-5..=3e-4).contains(&a0.inharmonicity), "{}", a0.inharmonicity);
        assert!(scale.key(44).inharmonicity < scale.key(45).inharmonicity);
        assert!(c2.inharmonicity < c4.inharmonicity && c4.inharmonicity < c7.inharmonicity);
        // One, two, and three strings.
        assert_eq!((a0.strings, c2.strings, c4.strings), (1, 2, 3));
        // The hammers as Chaigne and Askenfelt have them.
        assert!((c2.hammer_mass - 4.9e-3).abs() < 1e-9 && (c4.felt / 4.5e9 - 1.0).abs() < 0.01 && c7.exponent == 3.0);
        // Plain wire's lowest mode along the string is some 15 times the note.
        let times = c4.longitudinal / c4.equal;
        assert!((13.0..=17.0).contains(&times), "{times}");
        assert!(a0.longitudinal > 200.0 && a0.longitudinal < 1500.0, "{}", a0.longitudinal);
    }

    #[test]
    fn stretched_the_treble_is_sharp_and_the_bass_flat() {
        let (plain, stretched) = (Scale::new(false, &Wire::default()), Scale::new(true, &Wire::default()));
        let cents = |key: u8| 1200.0 * (stretched.key(key).hertz / plain.key(key).hertz).log2();
        assert_eq!(cents(69), 0.0);
        assert!((10.0..=60.0).contains(&cents(108)), "C8 {}", cents(108));
        assert!((-40.0..=-3.0).contains(&cents(21)), "A0 {}", cents(21));
        // Evenly: never a step of more than a few cents between neighbours.
        for key in LOWEST_KEY..HIGHEST_KEY {
            assert!((cents(key + 1) - cents(key)).abs() < 6.0, "key {key}");
        }
        // An octave's partials meet: C5's second and C4's fourth.
        let (c4, c5) = (stretched.key(60), stretched.key(72));
        assert!((c4.hertz * c4.ratio(4) / (c5.hertz * c5.ratio(2)) - 1.0).abs() < 1e-12);
    }
}
