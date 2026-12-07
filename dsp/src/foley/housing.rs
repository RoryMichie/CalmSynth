//! What a machine's parts are in: its case, its chassis, its cabinet. Between a part and the
//! room there is often a box, and it does two things to what the part gives (Rory, 7 December
//! 2026: a body for the sound, one for the larger body all the sound is going on in, and then
//! the room).
//!
//! * **Its panels ring.** Whatever is bolted to it pushes on it as hard as it pushes on
//!   anything, and the box's panels, far larger than the part, give that push to the air far
//!   better than the part does: a motor on a sheet of steel is mostly the sheet. The panels are
//!   a body (calmsynth_dsp::foley::body), a box of the housing's size, wall, and material,
//!   pushed by its parts' pushes times their `mount`, how firmly they are fixed to it.
//! * **Its walls are in the way.** What the parts give to the air inside has to get out. A
//!   closed wall lets sound through by its mass alone, less and less as the pitch rises, 6 dB
//!   an octave from a corner of 224 / (density * thickness) hertz, far below hearing for
//!   anything but paper: so every octave heard is 6 dB under the one below, a muffle. And the
//!   air inside rings between the walls at its own pitches, a box's,
//!
//!   ```text
//!   f = c / 2 * sqrt((l / width)^2 + (m / depth)^2 + (n / height)^2)
//!   ```
//!
//!   the lowest [`CAVITY`] of them here, each dying as fast as the walls soak it up: the boxy
//!   colour of a thing inside a thing.
//!
//! By how `open` it is, what is heard goes from all through the wall, a sealed case, to all
//! straight out, the lid off; the panels ring either way.
//!
//! A wall's loss is so great, 37 dB at a kilohertz for 2 mm of steel, that a sealed case as it
//! is would leave nothing to balance: so what comes through is made up to be as loud at
//! [`MADE_UP_AT`] as it went in, and a housing changes how its parts sound and not how loud the
//! scene is. What is lost above that is lost.

use super::body::{Body, Build, SOUND, Tuning};
use crate::modal::{self, LANES, Lane, Tuned};
use crate::shape::Shape;

/// How many of the air's modes inside ring.
pub const CAVITY: usize = 8;

/// The frequency, in hertz, at which what comes through a closed wall is as loud as it went in.
pub const MADE_UP_AT: f64 = 300.0;

const BANK: usize = CAVITY / LANES;

/// How a housing is set.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Housed {
    /// 0 sealed to 1 open.
    pub open: f64,
    /// How firmly its parts are fixed to it, 0 not at all to 1 bolted.
    pub mount: f64,
    /// How much the air inside rings, 0 to 1.
    pub boxy: f64,
}

impl Default for Housed {
    fn default() -> Self {
        Self { open: 0.3, mount: 0.5, boxy: 0.5 }
    }
}

/// A housing.
pub struct Housing {
    rate: f64,
    /// Its panels.
    pub panels: Body,
    housed: Housed,
    /// The air inside: its modes, and what each is heard at.
    state: [Lane; BANK],
    tuned: [Tuned; BANK],
    heard: [[f32; LANES]; BANK],
    /// The wall: a one-pole's coefficient, what it holds, and what makes it up.
    pole: f32,
    held: f32,
    made_up: f32,
}

impl Housing {
    /// A housing of `build`, which is taken as a box whatever shape it says, its panels tuned
    /// as `tuning` says. It allocates: not for the audio thread.
    pub fn new(rate: f64, build: &Build, tuning: &Tuning) -> Self {
        Self::of(rate, Self::made(build), tuning)
    }

    /// What a housing of `build` is made of: a box, whatever shape the build says. It allocates:
    /// not for the audio thread.
    pub fn made(build: &Build) -> std::sync::Arc<super::body::Made> {
        super::body::Made::new(&Build { shape: Shape::Box, ..*build })
    }

    /// A housing of what is made already ([`Housing::made`]). It allocates nothing.
    pub fn of(rate: f64, made: std::sync::Arc<super::body::Made>, tuning: &Tuning) -> Self {
        let mut housing = Self {
            rate,
            panels: Body::of(rate, made, tuning),
            housed: Housed::default(),
            state: [Lane::default(); BANK],
            tuned: [Tuned::default(); BANK],
            heard: [[0.0; LANES]; BANK],
            pole: 0.0,
            held: 0.0,
            made_up: 1.0,
        };
        housing.set(&Housed::default());
        housing
    }

    /// The air's lowest modes in a box of `size`, in hertz, lowest first.
    pub fn cavity(size: [f64; 3]) -> [f64; CAVITY] {
        let mut all = [0.0f64; 64];
        let mut count = 0;
        for l in 0..4 {
            for m in 0..4 {
                for n in 0..4 {
                    if l + m + n > 0 {
                        let sum = (f64::from(l) / size[0]).powi(2)
                            + (f64::from(m) / size[1]).powi(2)
                            + (f64::from(n) / size[2]).powi(2);
                        all[count] = 0.5 * SOUND * sum.sqrt();
                        count += 1;
                    }
                }
            }
        }
        all[..count].sort_by(f64::total_cmp);
        std::array::from_fn(|k| all[k])
    }

    /// How it is set, from now: the wall and the air inside are found again from the panels'
    /// build.
    pub fn set(&mut self, housed: &Housed) {
        let finite = |x: f64, otherwise: f64| if x.is_finite() { x.clamp(0.0, 1.0) } else { otherwise };
        self.housed =
            Housed { open: finite(housed.open, 0.3), mount: finite(housed.mount, 0.5), boxy: finite(housed.boxy, 0.5) };
        let build = *self.panels.build_of();
        let p = build.material.properties();
        // The wall's corner, and what makes up its loss at the frequency it is made up at.
        let corner = (224.0 / (p.density * build.thickness).max(1e-3)).clamp(1.0, 0.4 * self.rate);
        self.pole = (-std::f64::consts::TAU * corner / self.rate).exp() as f32;
        self.made_up = (1.0 + (MADE_UP_AT / corner).powi(2)).sqrt() as f32;
        // The air inside: a box as wide, deep, and high as the shape's.
        let half = Shape::Box.half_box(build.size).unwrap_or([build.size / 2.0; 3]);
        let size = half.map(|x| 2.0 * x);
        let hertz = Self::cavity(size);
        let volume = size[0] * size[1] * size[2];
        let area = 2.0 * (size[0] * size[1] + size[1] * size[2] + size[0] * size[2]);
        // Sabine's, by what the walls take of the low end: a small hard box rings for a while.
        let decay = (0.161 * volume / (area * p.absorption.0.max(0.01))).clamp(0.005, 2.0);
        for lane in 0..BANK {
            let cycles: [f64; LANES] = std::array::from_fn(|l| hertz[lane * LANES + l] / self.rate);
            let falls = [1.0 / (decay * self.rate); LANES];
            // A mode driven at d a sample and dying as e^(-a t) stands a / (2 rate) ... times
            // over what goes in at its own pitch: so many times, the lowest most.
            let dies = std::f64::consts::LN_10 * 3.0 / decay;
            let drive: [f32; LANES] = std::array::from_fn(|l| {
                let stands = 4.0 / (1.0 + (lane * LANES + l) as f64 * 0.5);
                (stands * 2.0 * dies / self.rate) as f32
            });
            self.tuned[lane].set(&cycles, &falls, &drive);
            self.heard[lane] = std::array::from_fn(|l| modal::below_half_the_rate(cycles[l]));
        }
    }

    /// Stops its panels and the air inside it ringing.
    pub fn forget(&mut self) {
        self.panels.forget();
        self.state = [Lane::default(); BANK];
        self.held = 0.0;
    }

    /// What it gives this sample: its parts pushing it by `force` newtons, and giving out
    /// `inside` it.
    #[inline]
    pub fn hear(&mut self, force: f32, inside: f32) -> f32 {
        let h = self.housed;
        let panels = self.panels.hear(force * h.mount as f32);
        let inside = if inside.is_finite() { inside } else { 0.0 };
        if h.open >= 1.0 {
            return panels + inside;
        }
        let mut rings = [0.0f32];
        if h.boxy > 0.0 {
            modal::run(&mut self.state, &self.tuned, &self.heard, &[inside], &mut rings);
        }
        let within = inside + h.boxy as f32 * rings[0];
        self.held = self.pole * self.held + (1.0 - self.pole) * within;
        if self.held.abs() < 1e-20 {
            self.held = 0.0;
        }
        let through = self.held * self.made_up;
        panels + h.open as f32 * inside + (1.0 - h.open as f32) * through
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Material;

    const RATE: f64 = 48_000.0;

    fn case() -> Housing {
        let build = Build { shape: Shape::Box, material: Material::Steel, size: 0.3, thickness: 0.002, modes: 16 };
        Housing::new(RATE, &build, &Tuning { held: 20.0, ..Tuning::default() })
    }

    /// A sine at `hertz` put inside, and how loud it comes out once settled, beside how loud
    /// it went in.
    fn through(housing: &mut Housing, hertz: f64) -> f64 {
        let mut sum = 0.0;
        for n in 0..48_000 {
            let x = (std::f64::consts::TAU * hertz * n as f64 / RATE).sin() as f32;
            let y = housing.hear(0.0, x);
            if n >= 24_000 {
                sum += f64::from(y).powi(2);
            }
        }
        (sum / 24_000.0).sqrt() * 2f64.sqrt()
    }

    #[test]
    fn a_sealed_case_muffles_six_decibels_an_octave_and_an_open_one_does_not() {
        let mut sealed = case();
        sealed.set(&Housed { open: 0.0, boxy: 0.0, ..Housed::default() });
        let (low, high) = (through(&mut sealed, 300.0), through(&mut sealed, 4800.0));
        assert!((20.0 * low.log10()).abs() < 0.5, "{low} at what it is made up at");
        assert!(
            (20.0 * (low / high).log10() - 24.0).abs() < 1.0,
            "{} dB over four octaves",
            20.0 * (low / high).log10()
        );
        let mut open = case();
        open.set(&Housed { open: 1.0, ..Housed::default() });
        assert!((through(&mut open, 4800.0) - 1.0).abs() < 1e-3);
    }

    #[test]
    fn the_air_inside_rings_at_a_box_s_pitches() {
        // 30 by 18 by 22.5 cm: its longest way first, c / (2 * 0.3).
        let hertz = Housing::cavity([0.3, 0.18, 0.225]);
        assert!((hertz[0] - 571.7).abs() < 0.5 && (hertz[1] - 762.2).abs() < 0.5, "{hertz:?}");
        assert!(hertz.windows(2).all(|pair| pair[0] <= pair[1]));
        let at = |boxy: f64, hertz: f64| {
            let mut sealed = case();
            sealed.set(&Housed { open: 0.0, boxy, ..Housed::default() });
            through(&mut sealed, hertz)
        };
        assert!(at(1.0, 571.7) > 2.0 * at(0.0, 571.7), "{} beside {}", at(1.0, 571.7), at(0.0, 571.7));
        assert!(at(1.0, 400.0) < 1.5 * at(0.0, 400.0));
    }

    #[test]
    fn its_panels_ring_by_how_firmly_its_parts_are_fixed() {
        let rung = |mount: f64| {
            let mut housing = case();
            housing.set(&Housed { mount, ..Housed::default() });
            (0..4800)
                .map(|n| f64::from(housing.hear(if n == 0 { 1000.0 } else { 0.0 }, 0.0)).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        assert_eq!(rung(0.0), 0.0);
        assert!((rung(1.0) / rung(0.5) - 2.0).abs() < 1e-3);
    }
}
