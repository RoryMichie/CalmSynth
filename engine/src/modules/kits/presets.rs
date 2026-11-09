//! What an object of the object-based kit can be set to at once (docs/object-based-kit.md,
//! section 2.4): its shape, material, modes, and tuning, and its size, thickness, solidity,
//! roundness, and density, as handbooks and a ruler have them, so that a marble is a marble and a
//! casing a casing without the numbers found by hand (Rory: presets, with the empty casings of a
//! nine-millimetre bullet and a twelve-gauge shotgun shell among them). Choosing one sets those;
//! anything may be changed after.

use calmsynth_dsp::material::Material;
use calmsynth_dsp::shape::Shape;

/// One thing an object can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub name: &'static str,
    pub shape: Shape,
    pub material: Material,
    pub modes: usize,
    pub tuned: bool,
    /// In centimetres, as the kit's inputs are.
    pub size: f32,
    pub thickness: f32,
    pub solidity: f32,
    pub roundness: f32,
    /// A multiplier of its material's density, which slows its sound as it weighs it: not for a
    /// heavy part, which a tube's end is.
    pub density: f32,
    /// For a tube, the share of its mass in its solid end.
    pub end: f32,
    /// For what fills another object, its count of beads and its grains.
    pub inside: Option<(f32, f32)>,
}

const fn thing(
    name: &'static str,
    shape: Shape,
    material: Material,
    modes: usize,
    tuned: bool,
    size: f32,
    thickness: f32,
) -> Preset {
    Preset {
        name,
        shape,
        material,
        modes,
        tuned,
        size,
        thickness,
        solidity: 1.0,
        roundness: 1.0,
        density: 1.0,
        end: 0.0,
        inside: None,
    }
}

/// Everything an object can be set to, the first none, leaving it as it is.
pub const PRESETS: [Preset; 25] = [
    thing("none", Shape::Ball, Material::Steel, 4, false, 4.0, 1.0),
    // Struck, tuned to the keys.
    thing("wooden bar", Shape::Bar, Material::Oak, 8, true, 40.0, 2.0),
    thing("glockenspiel bar", Shape::Bar, Material::Steel, 6, true, 20.0, 0.8),
    thing("kalimba tine", Shape::Tine, Material::Steel, 4, true, 6.0, 0.12),
    thing("tubular bell", Shape::Rod, Material::Brass, 8, true, 150.0, 3.8),
    // Bowls and shells.
    thing("singing bowl", Shape::Bowl, Material::Brass, 6, false, 16.0, 0.4),
    thing("coconut half", Shape::Bowl, Material::Oak, 16, false, 11.0, 0.6),
    thing("tin can", Shape::Tube, Material::Aluminium, 8, false, 7.0, 0.03),
    Preset { end: 0.3, ..thing("glass jar", Shape::Tube, Material::Glass, 8, false, 8.0, 0.3) },
    thing("egg shaker", Shape::Shell, Material::Plastic, 8, false, 5.0, 0.15),
    thing("wooden block", Shape::Box, Material::Oak, 8, false, 10.0, 2.0),
    // Balls.
    thing("steel ball bearing", Shape::Ball, Material::Steel, 4, false, 1.0, 1.0),
    thing("glass marble", Shape::Ball, Material::Glass, 4, false, 1.6, 1.6),
    Preset { solidity: 0.02, ..thing("ping-pong ball", Shape::Ball, Material::Plastic, 4, false, 4.0, 0.04) },
    Preset { solidity: 0.09, ..thing("tennis ball", Shape::Ball, Material::Rubber, 4, false, 6.7, 0.3) },
    thing("felt mallet head", Shape::Ball, Material::Felt, 3, false, 3.0, 3.0),
    thing("rubber mallet head", Shape::Ball, Material::Rubber, 3, false, 3.0, 3.0),
    // The empty casing of a 9 mm round: brass, near a centimetre across and two long, its wall
    // some 0.3 mm at its mouth, ringing first near 5 to 6 kHz, its thick base some 0.6 of it;
    // and a twelve-gauge shotgun shell's, a plastic hull 2 cm across, its wall 0.62 mm, ringing
    // at E flat 6 (Rory: from D 6 to F sharp 6), its brass head some 0.65 of it. Each a tube,
    // which rolls one way and tumbles the other, landing on its end as often as its end weighs.
    Preset { end: 0.6, roundness: 0.4, ..thing("9 mm casing", Shape::Tube, Material::Brass, 6, false, 1.0, 0.03) },
    Preset {
        end: 0.65,
        roundness: 0.4,
        ..thing("12-gauge shell", Shape::Tube, Material::Plastic, 6, false, 2.0, 0.062)
    },
    // What fills another object: its beads, or its grains.
    Preset {
        roundness: 0.25,
        inside: Some((5.0, 0.0)),
        ..thing("shaker beads", Shape::Ball, Material::Plastic, 3, false, 0.4, 0.4)
    },
    Preset {
        roundness: 0.2,
        inside: Some((0.0, 300.0)),
        ..thing("rice", Shape::Ball, Material::Plastic, 1, false, 0.3, 0.3)
    },
    Preset {
        roundness: 0.6,
        inside: Some((0.0, 80.0)),
        ..thing("dried seeds", Shape::Ball, Material::Oak, 1, false, 0.6, 0.6)
    },
    Preset {
        roundness: 0.9,
        inside: Some((0.0, 200.0)),
        ..thing("steel shot", Shape::Ball, Material::Steel, 1, false, 0.2, 0.2)
    },
    Preset {
        roundness: 0.4,
        inside: Some((0.0, 3000.0)),
        ..thing("sand", Shape::Ball, Material::Glass, 1, false, 0.05, 0.05)
    },
    thing("rubber ball", Shape::Ball, Material::Rubber, 4, false, 6.0, 6.0),
];

/// The presets' names, as the kit's choice lists them.
pub const PRESET_NAMES: [&str; PRESETS.len()] = {
    let mut names = [""; PRESETS.len()];
    let mut k = 0;
    while k < PRESETS.len() {
        names[k] = PRESETS[k].name;
        k += 1;
    }
    names
};
