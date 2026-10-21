//! The shapes of the object-based kit's bodies (docs/object-based-kit.md, section 2.3): for each,
//! where its modes are, how each is shaped along it, and what its size and thickness make of it
//! in a material: its lowest mode, its mass, its surface, and the sphere or box it collides as.
//!
//! The lowest mode goes as the material's speed of sound and inversely as the size, to the first
//! power for a solid ball and the second for everything that bends:
//!
//! ```text
//! solid ball, radius a:                f1 = 0.42 * shear speed / a       (Lamb's 0S2, ka = 2.64)
//! free bar, thickness h, length L:     f1 = 1.028 * c * h / L^2          (beta L = 4.730)
//! tine, held at one end:               f1 = 0.1615 * c * h / L^2         (beta L = 1.875)
//! rod, diameter d:                     f1 = 0.890 * c * d / L^2          (radius of gyration d / 4)
//! plate, L by 1.5 L, resting on edges: f1 = (pi / 2) * h * c / sqrt(12 (1 - v^2)) * (1 / L^2 + 1 / (1.5 L)^2)
//! shell or bowl, radius a, wall h:     f1 = 0.1233 * c * h / a^2         (Rayleigh's ring, n = 2)
//! ```
//!
//! where c = sqrt(E / density). A ball's upper modes are Lamb's 0S_n by the Rayleigh wave's
//! approximation, (n + 0.5) / 2.5 of the lowest, near enough to be heard as a ball and not exact;
//! a shell's are Rayleigh's ring, n (n^2 - 1) / sqrt(n^2 + 1) over the lowest's, the ratios a
//! singing bowl or a bell's rim has. Tuning to a key turns the law the other way and finds the
//! size, the thickness kept.
//!
//! Every shape's modes are normalized to move 1 where they move most, and each has a quarter of
//! the body's mass, which is so for a free bar's, a tine's, and a plate's, and is taken for the
//! rest.

use crate::material::Properties;
use crate::modal::{Body, Modes};

/// A hollow ball's thinnest wall, as a share of its radius.
pub const THINNEST_SKIN: f64 = 0.02;

/// The most modes a body of the kit has.
pub const MOST_MODES: usize = 32;

/// A body's shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Ball,
    /// A closed hollow ball.
    Shell,
    /// Half a shell, open at its rim: a bowl, a bell, a coconut's half, which knows which way its
    /// mouth faces and meets things by its rim or its dome.
    Bowl,
    Bar,
    Tine,
    Rod,
    Plate,
    /// A piece of furniture: a hollow box whose panels ring, collided with as a box.
    Box,
    /// Modes where the player's formula puts them, sized as a bar.
    Formula,
}

impl Shape {
    pub const ALL: [Shape; 9] = [
        Shape::Ball,
        Shape::Shell,
        Shape::Bowl,
        Shape::Bar,
        Shape::Tine,
        Shape::Rod,
        Shape::Plate,
        Shape::Box,
        Shape::Formula,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Ball => "ball",
            Shape::Shell => "shell",
            Shape::Bowl => "bowl",
            Shape::Bar => "bar",
            Shape::Tine => "tine",
            Shape::Rod => "rod",
            Shape::Plate => "plate",
            Shape::Box => "box",
            Shape::Formula => "formula",
        }
    }

    /// How the lowest mode goes with the size: as 1 over it to this power.
    fn power(self) -> i32 {
        if self == Shape::Ball { 1 } else { 2 }
    }

    /// The lowest mode, in hertz, of this shape `size` metres long (a ball's or a shell's
    /// diameter) and `thickness` thick, in `material`.
    pub fn lowest(self, size: f64, thickness: f64, material: &Properties) -> f64 {
        let size = size.max(1e-4);
        let h = thickness.max(1e-5);
        let c = material.speed();
        match self {
            Shape::Ball => {
                // A ball's wall is its thickness, as thick as its radius when it is solid: thin,
                // it rings as a shell; filled in, as a solid ball, Lamb's, the two met smoothly.
                let a = size / 2.0;
                let fill = (h / a).clamp(THINNEST_SKIN, 1.0);
                let thin = |fill: f64| 0.1233 * c * fill * a / (a * a);
                let solid = 0.42 * material.shear_speed() / a;
                thin(fill) + (solid - thin(1.0)) * fill * fill
            }
            Shape::Shell | Shape::Bowl => 0.1233 * c * h / (size * size / 4.0),
            Shape::Bar | Shape::Formula => 1.028 * c * h / (size * size),
            Shape::Tine => 0.1615 * c * h / (size * size),
            Shape::Rod => 0.890 * c * h / (size * size),
            Shape::Plate | Shape::Box => {
                let v = material.poisson;
                std::f64::consts::FRAC_PI_2 * h * c / (12.0 * (1.0 - v * v)).sqrt()
                    * (1.0 / (size * size) + 1.0 / (2.25 * size * size))
            }
        }
    }

    /// The size, in metres, at which the lowest mode is at `hertz`, the thickness kept.
    pub fn size_for(self, hertz: f64, thickness: f64, material: &Properties) -> f64 {
        let at_one = self.lowest(1.0, thickness, material);
        let hertz = hertz.max(1.0);
        let power = 1.0 / f64::from(self.power());
        let mut size = (at_one / hertz).powf(power).clamp(1e-4, 100.0);
        // A hollow ball's lowest mode goes not quite as one over its size, its wall a share of it
        // that changes as it does: found again until it is there.
        for _ in 0..60 {
            let at = self.lowest(size, thickness, material);
            if !(at.is_finite() && at > 0.0) || (at / hertz - 1.0).abs() < 1e-10 {
                break;
            }
            // How it goes with the size just here, in logarithms, Newton's step by it.
            let nearby = self.lowest(size * 1.001, thickness, material);
            let slope = (nearby / at).ln() / 1.001f64.ln();
            let step = if slope.is_finite() && slope < -0.1 { (hertz / at).ln() / slope } else { -(hertz / at).ln() * power };
            size = (size * step.clamp(-2.0, 2.0).exp()).clamp(1e-4, 100.0);
        }
        size
    }

    /// The mass, in kilograms, of the shape `size` long and `thickness` thick in `material`.
    pub fn mass(self, size: f64, thickness: f64, material: &Properties) -> f64 {
        let (l, h) = (size.max(1e-4), thickness.max(1e-5));
        let volume = match self {
            Shape::Ball => {
                // Hollow, all but what is within its wall.
                let a = l / 2.0;
                let inner = (a - h.min(a)).max(0.0);
                4.0 / 3.0 * std::f64::consts::PI * (a * a * a - inner * inner * inner)
            }
            Shape::Shell => std::f64::consts::PI * l * l * h,
            Shape::Bowl => std::f64::consts::FRAC_PI_2 * l * l * h,
            Shape::Bar | Shape::Tine | Shape::Formula => l * 3.0 * h * h,
            Shape::Rod => l * std::f64::consts::FRAC_PI_4 * h * h,
            Shape::Plate => 1.5 * l * l * h,
            Shape::Box => 2.0 * (0.6 + 0.75 + 0.45) * l * l * h,
        };
        (volume * material.density).max(1e-6)
    }

    /// The shape's surface, in square metres, which it gives its sound out by.
    pub fn area(self, size: f64, thickness: f64) -> f64 {
        let (l, h) = (size.max(1e-4), thickness.max(1e-5));
        match self {
            Shape::Ball | Shape::Shell => std::f64::consts::PI * l * l,
            Shape::Bowl => std::f64::consts::FRAC_PI_2 * l * l,
            Shape::Bar | Shape::Tine | Shape::Formula => 2.0 * l * 3.0 * h,
            Shape::Rod => std::f64::consts::PI * h * l,
            Shape::Plate => 3.0 * l * l,
            Shape::Box => 2.0 * (0.6 + 0.75 + 0.45) * l * l,
        }
    }

    /// The volume it pushes the air aside by as a whole, in cubic metres, which a sudden stop
    /// gives out as a knock.
    pub fn volume(self, size: f64, thickness: f64) -> f64 {
        let (l, h) = (size.max(1e-4), thickness.max(1e-5));
        match self {
            Shape::Ball | Shape::Shell => std::f64::consts::PI / 6.0 * l * l * l,
            Shape::Bowl => std::f64::consts::PI / 12.0 * l * l * l,
            Shape::Bar | Shape::Tine | Shape::Formula => l * 3.0 * h * h,
            Shape::Rod => l * std::f64::consts::FRAC_PI_4 * h * h,
            Shape::Plate => 1.5 * l * l * h,
            Shape::Box => 0.6 * 0.75 * l * l * l,
        }
    }

    /// The radius of the sphere it collides as, in metres: a ball's or a shell's own, and for
    /// what is long and thin, half the larger of its thickness and its width. A bowl meets
    /// things by its rim and its dome, and this is only the sphere about its centre of mass,
    /// half its radius behind its rim, that holds it all, sqrt(1.25) of its radius.
    pub fn radius(self, size: f64, thickness: f64) -> f64 {
        let (l, h) = (size.max(1e-4), thickness.max(1e-5));
        match self {
            Shape::Ball | Shape::Shell => l / 2.0,
            Shape::Bowl => 1.25f64.sqrt() * l / 2.0,
            Shape::Bar | Shape::Tine | Shape::Formula => 1.5 * h,
            Shape::Rod => h / 2.0,
            Shape::Plate => h / 2.0 + 0.02 * l,
            Shape::Box => 0.375 * l,
        }
    }

    /// The size it gives its sound out across, in metres: below the frequency whose wavelength is
    /// 2 pi times this (ka = 1) it is small beside its sound, and above it a piston. A ball's,
    /// a shell's, a plate's, or a box's half size; a bar's or a tine's half width, as a long
    /// strip gives out across its width; a rod's radius.
    pub fn compact(self, size: f64, thickness: f64) -> f64 {
        let (l, h) = (size.max(1e-4), thickness.max(1e-5));
        match self {
            Shape::Ball | Shape::Shell | Shape::Bowl | Shape::Plate | Shape::Box => l / 2.0,
            Shape::Bar | Shape::Tine | Shape::Formula => 1.5 * h,
            Shape::Rod => h / 2.0,
        }
    }

    /// How far it must move, in metres, to stiffen as its glide says: a plate, a shell, or a
    /// box's panels stretch as they bend, which goes as their movement over their thickness; a
    /// bar, a tine, or a rod bends without stretching, its ends free to come in, and stiffens
    /// only as its curve grows beside its length, far less for the same movement; a ball, by its
    /// radius.
    pub fn glide_reach(self, size: f64, thickness: f64) -> f64 {
        let (l, h) = (size.max(1e-4), thickness.max(1e-5));
        match self {
            Shape::Plate | Shape::Shell | Shape::Bowl | Shape::Box => h,
            Shape::Bar | Shape::Tine | Shape::Rod | Shape::Formula => l,
            Shape::Ball => h.min(l / 2.0),
        }
    }

    /// For a box, half its width, depth, and height, in metres; nothing for a shape that
    /// collides as a sphere.
    pub fn half_box(self, size: f64) -> Option<[f64; 3]> {
        (self == Shape::Box).then(|| [size / 2.0, 0.3 * size, 0.375 * size])
    }

    /// The slab a shape lies in the room as, where it does not move, half its width (east to
    /// west), length (south to north), and thickness: a plate lying flat, and a bar, tine, rod,
    /// or formula's bar lying along the room's depth, so that bars spaced by key along the width
    /// lie side by side as a marimba's do. Nothing for a ball or a shell, which are spheres.
    pub fn half_slab(self, size: f64, thickness: f64) -> Option<[f64; 3]> {
        let (l, h) = (size.max(1e-4), thickness.max(1e-5));
        match self {
            Shape::Box => self.half_box(size),
            Shape::Plate => Some([0.75 * l, l / 2.0, h / 2.0]),
            Shape::Bar | Shape::Tine | Shape::Formula => Some([1.5 * h, l / 2.0, h / 2.0]),
            Shape::Rod => Some([h / 2.0, l / 2.0, h / 2.0]),
            Shape::Ball | Shape::Shell | Shape::Bowl => None,
        }
    }

    /// Whether the shape's modes have a place along its length, so where it is struck says
    /// which ring.
    pub fn has_places(self) -> bool {
        matches!(self, Shape::Bar | Shape::Tine | Shape::Rod | Shape::Plate | Shape::Box)
    }
}

/// The modes of a shape: each one's frequency over the lowest's, and its shape along the body.
pub struct Shaped {
    shape: Shape,
    ratios: [f64; MOST_MODES],
    /// For a bar, a tine, a rod, a plate, or a box: the modal bank's own modes, which hold their
    /// shapes.
    modes: Option<Modes>,
    count: usize,
}

impl Shaped {
    /// The lowest `count` modes of `shape`, up to [`MOST_MODES`]; a formula's ratios are given in
    /// `formula`, one for each mode from the first. It allocates: not for the audio thread.
    pub fn new(shape: Shape, count: usize, formula: Option<&[f32]>) -> Self {
        let count = count.clamp(1, MOST_MODES);
        let mut ratios = [1.0f64; MOST_MODES];
        let modes = match shape {
            Shape::Bar | Shape::Rod => Some(Modes::new(Body::Bar, count)),
            Shape::Tine => Some(Modes::new(Body::Tine, count)),
            Shape::Plate => Some(Modes::new(Body::Plate { aspect: 1.5 }, count)),
            Shape::Box => Some(Modes::new(Body::Plate { aspect: 1.25 }, count)),
            _ => None,
        };
        for (k, ratio) in ratios.iter_mut().enumerate().take(count) {
            let n = (k + 2) as f64;
            *ratio = match (shape, &modes) {
                (_, Some(modes)) => modes.ratio(k, 0.0),
                (Shape::Ball, _) => (n + 0.5) / 2.5,
                (Shape::Shell | Shape::Bowl, _) => {
                    let ring = |n: f64| n * (n * n - 1.0) / (n * n + 1.0).sqrt();
                    ring(n) / ring(2.0)
                }
                _ => {
                    let typed = formula.and_then(|table| table.get(k)).copied().unwrap_or((k + 1) as f32);
                    if typed.is_finite() && typed > 0.0 { f64::from(typed) } else { (k + 1) as f64 }
                }
            };
        }
        Self { shape, ratios, modes, count }
    }

    pub fn shape(&self) -> Shape {
        self.shape
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// Mode `k`'s frequency over the lowest's.
    pub fn ratio(&self, k: usize) -> f64 {
        self.ratios[k.min(MOST_MODES - 1)]
    }

    /// How far mode `k` moves at the place `x`, from 0 to 1 along the body, as a share of the
    /// most it moves anywhere. A ball's modes move alike everywhere; a shell's around its rim
    /// as cos(n pi x), n = k + 2.
    pub fn at(&self, k: usize, x: f32) -> f32 {
        let x = if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        match (&self.modes, self.shape) {
            (Some(modes), _) => modes.shape(k, x),
            (None, Shape::Shell | Shape::Bowl) => libm::cosf((k + 2) as f32 * std::f32::consts::PI * x),
            _ => 1.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Material;

    #[test]
    fn a_shape_tuned_to_a_pitch_has_its_lowest_mode_there() {
        for material in [Material::Steel, Material::Oak, Material::Glass] {
            let p = material.properties();
            for shape in Shape::ALL {
                let size = shape.size_for(440.0, 0.01, &p);
                let lowest = shape.lowest(size, 0.01, &p);
                assert!((lowest / 440.0 - 1.0).abs() < 1e-9 || size == 100.0 || size == 1e-4, "{shape:?} {lowest}");
            }
        }
    }

    #[test]
    fn a_straight_bar_of_oak_forty_centimetres_long_and_two_thick_is_near_the_c_above_middle_c() {
        // A marimba's bars are cut away underneath to sound an octave or two lower than this.
        let oak = Material::Oak.properties();
        let f = Shape::Bar.lowest(0.4, 0.02, &oak);
        assert!((480.0..540.0).contains(&f), "{f}");
    }

    #[test]
    fn a_bar_s_modes_are_the_free_bar_s_and_a_shell_s_a_bowl_s() {
        let bar = Shaped::new(Shape::Bar, 4, None);
        assert!((bar.ratio(1) - 2.756).abs() < 0.01 && (bar.ratio(2) - 5.404).abs() < 0.01);
        let shell = Shaped::new(Shape::Shell, 3, None);
        assert!((shell.ratio(1) - 2.83).abs() < 0.01 && (shell.ratio(2) - 5.42).abs() < 0.02);
        let ball = Shaped::new(Shape::Ball, 3, None);
        assert!((ball.ratio(1) - 1.4).abs() < 1e-9);
        let formula = Shaped::new(Shape::Formula, 3, Some(&[1.0, 3.5, f32::NAN]));
        assert_eq!((formula.ratio(1), formula.ratio(2)), (3.5, 3.0));
    }
}
