//! What things are made of, for the object-based kit (docs/object-based-kit.md, section 2.2):
//! each material's stiffness, density, Poisson's ratio, loss, restitution, how it fails when
//! struck too hard, and, as a surface of a room, how much sound it takes at the low end and the
//! high. One choice of material sets every number a body of it needs; the kit's inputs move them
//! from there.
//!
//! The numbers are starting values from the handbooks, rounded: what a sound designer hears of a
//! material, not what an engineer would build a bridge with. Loss is the loss factor, so a mode at
//! f hertz falls 60 dB in 2.2 / (loss * f) seconds.

/// A material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Material {
    Steel,
    Brass,
    Aluminium,
    Glass,
    Oak,
    Bamboo,
    Plastic,
    Rubber,
    Felt,
    Brick,
    Concrete,
    Plaster,
    Carpet,
    /// Acoustic foam, 5 cm: soaks up the highs and lets the low mids by.
    Foam,
    /// An acoustic panel, 10 cm of mineral wool behind fabric: soaks up nearly everything, as a
    /// studio's walls do.
    AcousticPanel,
}

/// How a material gives way past its strength.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Bends out of shape, and out of tune with it, and stays so: metal.
    Dents,
    /// Breaks into pieces that fly off, and past a point goes all at once: glass.
    Shatters,
    /// Splits, going deader for it, and sheds a piece now and then: wood, plastic, brick.
    Cracks,
    /// Gives and comes back: rubber, felt, carpet.
    Never,
}

/// What a material is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Properties {
    /// Young's modulus, in pascals.
    pub stiffness: f64,
    /// In kilograms a cubic metre.
    pub density: f64,
    pub poisson: f64,
    /// The loss factor.
    pub loss: f64,
    /// The share of the speed a ball of it keeps bouncing off a hard floor of it.
    pub restitution: f64,
    pub failure: Failure,
    /// The speed of a blow, in metres a second, past which it begins to fail.
    pub strength: f64,
    /// As a surface: the share of sound it takes below about 500 Hz and above about 2 kHz.
    pub absorption: (f64, f64),
    /// As a surface of a room, how thick it is, in metres.
    pub thickness: f64,
    /// Its coefficient of friction, sliding on itself: what share of a push it takes from the
    /// speed along the surfaces.
    pub friction: f64,
    /// How rough its surface is, as it is usually finished: the root mean square of its height,
    /// and how far along it its bumps go on, both in metres; what rolls or slides on it follows
    /// them, and is heard to (docs/object-based-kit.md, section 3.12).
    pub roughness: (f64, f64),
    /// How much harder it pushes as it is pressed further than Hertz's law has a solid: its
    /// push goes as overlap^1.5 (overlap / its depth)^h, felt's h near 1, as a piano hammer's
    /// felt is measured, so a hard blow on a soft mallet is brighter as well as louder; and the
    /// depth it is as Hertz has it, in metres, an ordinary blow's.
    pub hardening: (f64, f64),
    /// The most pressure its surface bears, in pascals, before it gives way plastically under a
    /// blow, Thornton's limiting pressure, near its hardness: past it a contact's push grows
    /// only as the overlap, not as its 1.5th power, and what is pressed in is not all given
    /// back. Infinite for what does not: what breaks first, glass; and wood, stone, and the
    /// soft, whose static crushing would make every tap plastic, as quick small contacts
    /// on them are not.
    pub yields: f64,
}

impl Material {
    /// Every material, in the order the kit's choices list them.
    pub const ALL: [Material; 15] = [
        Material::Steel,
        Material::Brass,
        Material::Aluminium,
        Material::Glass,
        Material::Oak,
        Material::Bamboo,
        Material::Plastic,
        Material::Rubber,
        Material::Felt,
        Material::Brick,
        Material::Concrete,
        Material::Plaster,
        Material::Carpet,
        Material::Foam,
        Material::AcousticPanel,
    ];

    /// The material's name, as the kit's choices say it.
    pub fn name(self) -> &'static str {
        match self {
            Material::Steel => "steel",
            Material::Brass => "brass",
            Material::Aluminium => "aluminium",
            Material::Glass => "glass",
            Material::Oak => "oak",
            Material::Bamboo => "bamboo",
            Material::Plastic => "plastic",
            Material::Rubber => "rubber",
            Material::Felt => "felt",
            Material::Brick => "brick",
            Material::Concrete => "concrete",
            Material::Plaster => "plaster",
            Material::Carpet => "carpet",
            Material::Foam => "foam",
            Material::AcousticPanel => "acoustic panel",
        }
    }

    pub fn properties(self) -> Properties {
        let p = |stiffness: f64,
                 density: f64,
                 poisson: f64,
                 loss: f64,
                 restitution: f64,
                 failure: Failure,
                 strength: f64,
                 absorption: (f64, f64),
                 thickness: f64,
                 friction: f64| Properties {
            roughness: Material::roughness(self),
            hardening: Material::hardening(self),
            yields: Material::yields(self),
            stiffness,
            density,
            poisson,
            loss,
            restitution,
            failure,
            strength,
            absorption,
            thickness,
            friction,
        };
        use Failure::*;
        match self {
            Material::Steel => p(200e9, 7850.0, 0.29, 0.0002, 0.9, Dents, 12.0, (0.02, 0.03), 0.003, 0.15),
            Material::Brass => p(100e9, 8500.0, 0.34, 0.0004, 0.85, Dents, 8.0, (0.02, 0.03), 0.003, 0.2),
            Material::Aluminium => p(70e9, 2700.0, 0.33, 0.0005, 0.85, Dents, 6.0, (0.02, 0.03), 0.003, 0.2),
            Material::Glass => p(70e9, 2500.0, 0.22, 0.001, 0.9, Shatters, 3.0, (0.25, 0.04), 0.006, 0.1),
            Material::Oak => p(11e9, 700.0, 0.35, 0.008, 0.55, Cracks, 6.0, (0.2, 0.08), 0.02, 0.35),
            Material::Bamboo => p(20e9, 700.0, 0.3, 0.006, 0.6, Cracks, 8.0, (0.15, 0.1), 0.01, 0.3),
            Material::Plastic => p(2.5e9, 1100.0, 0.37, 0.02, 0.7, Cracks, 10.0, (0.05, 0.05), 0.005, 0.25),
            Material::Rubber => p(20e6, 1100.0, 0.49, 0.1, 0.8, Never, 1e9, (0.04, 0.08), 0.01, 0.8),
            Material::Felt => p(5e6, 300.0, 0.3, 0.3, 0.3, Never, 1e9, (0.1, 0.6), 0.01, 0.6),
            Material::Brick => p(15e9, 1900.0, 0.2, 0.01, 0.5, Cracks, 5.0, (0.02, 0.05), 0.2, 0.5),
            Material::Concrete => p(30e9, 2400.0, 0.2, 0.01, 0.5, Cracks, 8.0, (0.01, 0.02), 0.15, 0.5),
            Material::Plaster => p(5e9, 1000.0, 0.25, 0.02, 0.5, Cracks, 3.0, (0.25, 0.05), 0.0125, 0.4),
            Material::Carpet => p(2e6, 300.0, 0.3, 0.5, 0.2, Never, 1e9, (0.05, 0.5), 0.01, 0.7),
            Material::Foam => p(2e5, 30.0, 0.3, 0.4, 0.2, Never, 1e9, (0.3, 0.9), 0.05, 0.8),
            Material::AcousticPanel => p(1e5, 100.0, 0.2, 0.6, 0.1, Never, 1e9, (0.8, 0.95), 0.1, 0.7),
        }
    }
}

impl Material {
    /// Its surface's roughness, rms height and correlation length in metres, as handbooks give
    /// for its usual finish: polished steel and glass under a micrometre, planed oak some 10 with
    /// its grain half a millimetre, concrete some 80 a millimetre long.
    fn hardening(self) -> (f64, f64) {
        match self {
            Material::Felt => (1.0, 0.5e-3),
            Material::Carpet | Material::Foam | Material::AcousticPanel => (0.8, 2e-3),
            Material::Rubber => (0.3, 0.3e-3),
            _ => (0.0, 1.0),
        }
    }

    /// Thornton's limiting pressure (see [`Properties::yields`]): a hard steel's, as a hammer's,
    /// a bell's, or a bearing's, 5 GPa, which a steel ball meets on steel from some 2.6 m/s;
    /// brass 1.5 GPa and aluminium 1, from some half a metre a second, as they are soft.
    fn yields(self) -> f64 {
        match self {
            Material::Steel => 5e9,
            Material::Brass => 1.5e9,
            Material::Aluminium => 1e9,
            _ => f64::INFINITY,
        }
    }

    fn roughness(self) -> (f64, f64) {
        match self {
            Material::Steel | Material::Brass => (0.8e-6, 50e-6),
            Material::Aluminium => (1.0e-6, 50e-6),
            Material::Glass => (0.02e-6, 20e-6),
            Material::Oak => (10e-6, 500e-6),
            Material::Bamboo => (6e-6, 300e-6),
            Material::Plastic => (0.5e-6, 50e-6),
            Material::Rubber => (2e-6, 100e-6),
            Material::Felt => (50e-6, 1e-3),
            Material::Brick => (100e-6, 1e-3),
            Material::Concrete => (80e-6, 1e-3),
            Material::Plaster => (20e-6, 500e-6),
            Material::Carpet => (500e-6, 3e-3),
            Material::Foam | Material::AcousticPanel => (300e-6, 2e-3),
        }
    }
}

impl Properties {
    /// The speed of sound in it, sqrt(E / density), in metres a second: what a bar's or a plate's
    /// pitch goes with.
    pub fn speed(&self) -> f64 {
        (self.stiffness / self.density).sqrt()
    }

    /// The speed of a plate's stretching, sqrt(E / (density (1 - v^2))), which a closed shell's
    /// skin rings by.
    pub fn plate_speed(&self) -> f64 {
        self.speed() / (1.0 - self.poisson * self.poisson).max(1e-6).sqrt()
    }

    /// The speed of shear waves, which a solid ball's lowest modes go with.
    pub fn shear_speed(&self) -> f64 {
        (self.stiffness / (2.0 * self.density * (1.0 + self.poisson))).sqrt()
    }

    /// The stiffness two bodies meet with in Hertz's law: 1 / E* = (1 - v1^2) / E1 + (1 - v2^2) /
    /// E2.
    pub fn against(&self, other: &Properties) -> f64 {
        let one = (1.0 - self.poisson * self.poisson) / self.stiffness;
        let two = (1.0 - other.poisson * other.poisson) / other.stiffness;
        1.0 / (one + two)
    }

    /// The friction between the two, the geometric mean of their own, as handbooks take it.
    pub fn rubs_with(&self, other: &Properties) -> f64 {
        (self.friction * other.friction).sqrt()
    }

    /// The restitution of a blow between the two, the lesser of their own.
    pub fn bounce_with(&self, other: &Properties) -> f64 {
        self.restitution.min(other.restitution)
    }

    /// The seconds a mode at `hertz` takes to fall 60 dB.
    pub fn decay_at(&self, hertz: f64) -> f64 {
        2.2 / (self.loss * hertz.max(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steel_rings_eleven_seconds_at_a_kilohertz_and_oak_a_fifth_of_one() {
        assert!((Material::Steel.properties().decay_at(1000.0) - 11.0).abs() < 0.01);
        assert!((Material::Oak.properties().decay_at(1000.0) - 0.275).abs() < 0.01);
    }

    #[test]
    fn two_steels_meet_at_a_little_over_half_the_stiffness_of_one() {
        let steel = Material::Steel.properties();
        let met = steel.against(&steel);
        assert!((met / steel.stiffness - 0.5 / (1.0 - 0.29 * 0.29)).abs() < 1e-9);
    }

    #[test]
    fn every_material_is_named_once_and_its_numbers_are_sound() {
        for (k, material) in Material::ALL.iter().enumerate() {
            assert!(Material::ALL[..k].iter().all(|m| m.name() != material.name()));
            let p = material.properties();
            assert!(p.stiffness > 0.0 && p.density > 0.0 && p.loss > 0.0 && p.thickness > 0.0);
            assert!((0.0..=1.0).contains(&p.restitution) && (0.0..0.5).contains(&p.poisson));
            assert!((0.0..=1.0).contains(&p.absorption.0) && (0.0..=1.0).contains(&p.absorption.1));
        }
    }
}
