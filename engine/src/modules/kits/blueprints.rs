//! The sound script kit's blueprints: scripts written already (Rory, 8 December 2026: fire,
//! air, hisses and puffs, from a machine as well so with valves opening, explosions, engines,
//! anything for which the physics is well understood; it does not matter if they are only
//! combinations of smaller ones). Choosing one writes the whole script, and anything of it may
//! be changed after (docs/foley.md, section 11).
//!
//! Each is said in sizes, materials, and speeds as handbooks have them, and none was tuned by
//! ear before it was heard: they are places to begin. What is wanted of each:
//!
//! * A thing that goes on, a fire, an engine at idle, rain, loops while its key is held.
//! * A thing that happens, a shot, a door, an engine started and stopped, plays once.
//! * Its parts are named, so the tree says what each is.
//! * It is as loud as the others: each has a trim, in dB, on every part's level ([`TRIMS`]),
//!   found by playing it (testing/examples/blueprints.rs), so that the loudest of each is
//!   near the same.
//!
//! Smaller pieces that several share are functions here, a flame, a jet, a muzzle, and the
//! larger are made of them.

use calmsynth_dsp::foley::scene::{AZIMUTH, Curve, DISTANCE, ELEVATION, Kind, LEVEL, VALUES};
use calmsynth_dsp::material::Material;
use calmsynth_dsp::shape::Shape;

use super::sound_script::{ScriptPart, ScriptPoint, SoundScript};

use Curve::{Eased, Held, Ratio, Straight};

/// A part being written.
#[derive(Clone)]
struct P(ScriptPart);

/// Which of `kind`'s values is called `name`.
fn value(kind: Kind, name: &str) -> usize {
    (0..VALUES)
        .find(|value| kind.value(*value).is_some_and(|known| known.name == name))
        .unwrap_or_else(|| panic!("a {} has no {name}", kind.name()))
}

impl P {
    fn new(name: &str, kind: Kind) -> Self {
        let mut part = ScriptPart::new(kind);
        part.name = name.to_string();
        // Hanging free until it is said to be held.
        part.held = 0.0;
        Self(part)
    }

    /// Its body: a shape of a material, so many centimetres long or across and so many
    /// millimetres thick.
    fn body(mut self, shape: Shape, material: Material, size: f64, thickness: f64) -> Self {
        (self.0.shape, self.0.material, self.0.size, self.0.thickness) = (shape, material, size, thickness);
        self
    }

    /// What meets its body: a material, so many grams, touching over so many millimetres.
    fn striker(mut self, material: Material, grams: f64, radius: f64) -> Self {
        (self.0.meets, self.0.mass, self.0.radius) = (material, grams, radius);
        self
    }

    fn held(mut self, held: f64) -> Self {
        self.0.held = held;
        self
    }

    fn ring(mut self, ring: f64) -> Self {
        self.0.ring = ring;
        self
    }

    fn knock(mut self, knock: f64) -> Self {
        self.0.knock = knock;
        self
    }

    fn beating(mut self, flaw: f64) -> Self {
        self.0.flaw = flaw;
        self
    }

    fn modes(mut self, modes: usize) -> Self {
        self.0.modes = modes;
        self
    }

    /// How much louder a faster blow is, 0 to 1.
    fn follows(mut self, follows: f64) -> Self {
        self.0.follows = follows;
        self
    }

    fn poles(mut self, poles: u32) -> Self {
        self.0.poles = poles;
        self
    }

    fn cylinders(mut self, cylinders: u32) -> Self {
        self.0.cylinders = cylinders;
        self
    }

    fn seed(mut self, seed: u64) -> Self {
        self.0.seed = seed;
        self
    }

    fn housed(mut self) -> Self {
        self.0.housed = true;
        self
    }

    /// Where one of its values rests.
    fn is(mut self, name: &str, to: f32) -> Self {
        self.0.values[value(self.0.kind, name)] = to;
        self
    }

    fn level(mut self, db: f32) -> Self {
        self.0.values[LEVEL] = db;
        self
    }

    /// Where it is from the listener: degrees round by the compass, degrees up, and metres.
    fn at(mut self, direction: f32, elevation: f32, distance: f32) -> Self {
        (self.0.values[AZIMUTH], self.0.values[ELEVATION], self.0.values[DISTANCE]) = (direction, elevation, distance);
        self
    }

    /// A point that sets one of its values.
    fn sets(mut self, time: f32, name: &str, to: f32, curve: Curve) -> Self {
        let sets = Some(value(self.0.kind, name));
        self.0.points.push(ScriptPoint { time, to, sets, curve });
        self
    }

    /// One of its values along a line of points, each a time and what it is then.
    fn goes(mut self, name: &str, curve: Curve, line: &[(f32, f32)]) -> Self {
        for &(time, to) in line {
            self = self.sets(time, name, to, curve);
        }
        self
    }

    /// A point that triggers it.
    fn fires(mut self, time: f32) -> Self {
        assert!(self.0.kind.fires(), "a {} is not triggered", self.0.kind.name());
        self.0.points.push(ScriptPoint { time, to: 0.0, sets: None, curve: Held });
        self
    }

    /// Triggered at `time` at so many metres a second, or from so many metres up, and so loud:
    /// its first value and its level set just before.
    fn hit(self, time: f32, first: f32, level: f32) -> Self {
        let name = self.0.kind.values()[0].name;
        let before = (time - 0.002).max(0.0);
        self.sets(before, name, first, Held).sets(before, "level", level, Held).fires(time)
    }
}

/// A script being written.
struct S {
    kit: SoundScript,
    parts: Vec<P>,
}

/// Where a script is heard, where it is not the studio.
const OPEN: usize = 1;
const WOOD: usize = 2;

impl S {
    /// A script so many seconds long, played once.
    fn once(length: f32) -> Self {
        let mut kit = SoundScript::new();
        kit.length = length;
        Self { kit, parts: Vec::new() }
    }

    /// A script that goes round while its key is held and stops as it is released, each pass
    /// so many seconds long with new chances.
    fn held(length: f32) -> Self {
        let mut script = Self::once(length);
        (script.kit.looping, script.kit.ends, script.kit.same) = (1, 1, false);
        script
    }

    fn with(mut self, part: P) -> Self {
        self.parts.push(part);
        self
    }

    fn all(mut self, parts: Vec<P>) -> Self {
        self.parts.extend(parts);
        self
    }

    fn place(mut self, place: usize) -> Self {
        self.kit.place = place;
        self
    }

    fn ground(mut self, ground: Material) -> Self {
        self.kit.ground = ground;
        self
    }

    /// A housing of a material, so many centimetres long, its wall so many millimetres, so
    /// open, its parts so firmly fixed to it.
    fn housing(mut self, material: Material, size: f64, wall: f64, open: f64, mount: f64) -> Self {
        self.kit.housing = true;
        (self.kit.housing_material, self.kit.housing_size, self.kit.housing_wall) = (material, size, wall);
        (self.kit.open, self.kit.mount) = (open, mount);
        self
    }

    /// The script.
    fn done(self) -> SoundScript {
        let parts: Vec<ScriptPart> = self.parts.into_iter().map(|P(part)| part).collect();
        assert!((1..=super::sound_script::MOST_PARTS).contains(&parts.len()));
        self.kit.with_parts(parts)
    }
}

// What several blueprints are made of.

/// A flame so many centimetres across at its base: its roar, which is the air it draws in
/// burning unevenly, low and broad, and swelling as it puffs; a pool of fire puffs at
/// 1.5 / sqrt(across) times a second, across in metres (Cetegen and Ahmed's law), 4.7 Hz
/// for 10 cm and 1.9 for 60.
fn flame(name: &str, across: f32, level: f32) -> P {
    let puffs = 1.5 / (across * 0.01).sqrt();
    P::new(name, Kind::Wind)
        .is("speed", 2.5)
        .is("opening size", (across * 0.5).clamp(5.0, 400.0))
        .is("gusts", 0.8)
        .is("gust rate", puffs)
        .is("loudness growth", 0.7)
        .is("reference speed", 2.5)
        .level(level)
}

/// Gas let out of what burns: a hiss, far above the roar, that comes and goes.
fn sizzle(name: &str, level: f32) -> P {
    P::new(name, Kind::Wind)
        .is("speed", 30.0)
        .is("opening size", 1.0)
        .is("gusts", 1.0)
        .is("gust rate", 1.3)
        .is("loudness growth", 0.6)
        .is("reference speed", 30.0)
        .level(level)
}

/// Wood snapping as it burns: small sticks of oak giving way, so many a second.
fn snapping(name: &str, rate: f32, level: f32) -> P {
    P::new(name, Kind::Crackling)
        .body(Shape::Bar, Material::Oak, 6.0, 4.0)
        .striker(Material::Oak, 0.5, 0.5)
        .held(30.0)
        .knock(1.0)
        .modes(10)
        .follows(0.6)
        .is("rate", rate)
        .is("minimum speed", 0.05)
        .is("maximum speed", 6.0)
        .is("size spread", 1.2)
        .level(level)
}

/// Air let out of a nozzle so many millimetres across at so many metres a second: a hiss, as
/// loud as its level at that speed, and steadier than a wind.
fn jet(name: &str, speed: f32, across: f32) -> P {
    P::new(name, Kind::Wind)
        .is("speed", speed)
        .is("opening size", across)
        .is("gusts", 0.15)
        .is("gust rate", 20.0)
        .is("loudness growth", 0.5)
        .is("reference speed", speed)
}

/// A jet that is shut until it is opened: still, and then by its points.
fn shut(name: &str, speed: f32, across: f32) -> P {
    jet(name, speed, across).is("speed", 0.0)
}

/// A valve's own sound: its plunger or its flap stopped by its seat, steel on brass in a
/// small body.
fn valve(name: &str) -> P {
    P::new(name, Kind::Struck)
        .body(Shape::Tube, Material::Brass, 3.0, 2.0)
        .striker(Material::Steel, 8.0, 1.5)
        .held(60.0)
        .modes(8)
        .follows(0.5)
}

/// A blast so many milliseconds long: half of one a pistol's, tens a great charge's.
fn blast(name: &str, milliseconds: f32) -> P {
    P::new(name, Kind::Blast).is("duration", milliseconds)
}

/// The gases behind a blast: out at `speed` metres a second from something `across`
/// millimetres wide at `time`, and slowing to nothing over `over` seconds.
fn gases(name: &str, time: f32, speed: f32, across: f32, over: f32) -> P {
    shut(name, speed, across)
        .is("gusts", 0.3)
        .is("gust rate", 30.0)
        .sets(time, "speed", speed, Ratio)
        .sets(time + over, "speed", speed * 0.03, Held)
        .sets(time + over + 0.001, "speed", 0.0, Held)
}

/// What an explosion throws up coming down: stones and earth on the ground, from `time` for
/// `over` seconds, thick at first.
fn debris(name: &str, time: f32, over: f32, level: f32) -> P {
    P::new(name, Kind::Crackling)
        .body(Shape::Plate, Material::Concrete, 200.0, 100.0)
        .striker(Material::Brick, 30.0, 4.0)
        .held(40.0)
        .knock(0.5)
        .follows(0.7)
        .is("rate", 0.0)
        .is("minimum speed", 0.3)
        .is("maximum speed", 8.0)
        .is("size spread", 1.5)
        .level(level)
        .sets(time, "rate", 0.0, Held)
        .sets(time + 0.05, "rate", 120.0, Ratio)
        .sets(time + over, "rate", 1.0, Held)
        .sets(time + over + 0.01, "rate", 0.0, Held)
}

/// The empty casing of a 9 mm round, thrown out to fall so far onto concrete.
fn casing(name: &str) -> P {
    P::new(name, Kind::Dropped)
        .body(Shape::Tube, Material::Brass, 0.99, 0.3)
        .striker(Material::Concrete, 4.0, 0.5)
        .knock(1.0)
        .beating(0.6)
        .modes(8)
        .seed(4)
        .is("height", 1.2)
        .is("bounce", 0.62)
        .is("tumble", 0.5)
        .is("length", 1.9)
}

/// An engine: so many cylinders, its pipe so many centimetres, silenced so far.
fn engine(name: &str, cylinders: u32, pipe: f32, muffling: f32) -> P {
    P::new(name, Kind::Engine).cylinders(cylinders).is("pipe length", pipe).is("muffling", muffling)
}

/// An electric motor of so many poles in a small steel can, held.
fn motor(name: &str, poles: u32) -> P {
    P::new(name, Kind::Motor).body(Shape::Tube, Material::Steel, 4.0, 1.0).held(80.0).modes(12).poles(poles)
}

/// A floor to walk on.
fn floor(name: &str, material: Material) -> P {
    let (size, thickness, held) = match material {
        Material::Concrete | Material::Brick => (300.0, 150.0, 60.0),
        _ => (120.0, 22.0, 25.0),
    };
    P::new(name, Kind::Struck).body(Shape::Plate, material, size, thickness).held(held).modes(32)
}

// The blueprints.

fn campfire() -> SoundScript {
    S::held(8.0)
        .place(OPEN)
        .with(flame("flames", 40.0, -4.0).at(0.0, -20.0, 2.5))
        .with(sizzle("hiss", -16.0).at(-10.0, -25.0, 2.5))
        .with(snapping("crackle", 9.0, -3.0).at(8.0, -25.0, 2.5))
        .with(
            snapping("pops", 0.7, 4.0)
                .striker(Material::Oak, 3.0, 1.0)
                .is("minimum speed", 3.0)
                .seed(5)
                .at(-6.0, -25.0, 2.5),
        )
        .done()
}

fn fireplace() -> SoundScript {
    S::held(8.0)
        .with(flame("flames", 70.0, -2.0).at(0.0, -15.0, 2.2))
        .with(
            flame("draught", 200.0, -8.0)
                .is("speed", 4.0)
                .is("reference speed", 4.0)
                .is("gusts", 0.4)
                .seed(3)
                .at(0.0, 20.0, 2.3),
        )
        .with(sizzle("hiss", -18.0).at(12.0, -20.0, 2.2))
        .with(snapping("crackle", 6.0, -4.0).at(-8.0, -20.0, 2.2))
        .with(
            snapping("pops", 0.4, 4.0)
                .striker(Material::Oak, 4.0, 1.0)
                .is("minimum speed", 3.0)
                .seed(6)
                .at(5.0, -20.0, 2.2),
        )
        .done()
}

fn torch() -> SoundScript {
    // A flame on a stick, swung: it roars as the air goes by.
    S::once(4.0)
        .with(
            flame("flame", 12.0, 0.0)
                .at(-40.0, 10.0, 1.5)
                .goes("speed", Eased, &[(0.0, 2.5), (0.6, 9.0), (1.2, 3.0), (1.9, 10.0), (2.6, 3.0), (4.0, 2.5)])
                .is("reference speed", 9.0)
                .goes("direction", Eased, &[(0.0, -40.0), (0.6, 40.0), (1.2, 40.0), (1.9, -40.0), (4.0, -40.0)]),
        )
        .with(sizzle("hiss", -14.0).at(0.0, 10.0, 1.5))
        .done()
}

fn blowtorch() -> SoundScript {
    // Gas from a jet a millimetre and a half across, lit: the jet's hiss and the flame's roar,
    // which is steady, the gas and air being mixed before they burn.
    S::once(5.0)
        .with(valve("valve").at(0.0, 0.0, 1.0).hit(0.1, 0.6, -12.0))
        .with(
            shut("gas", 60.0, 1.5)
                .at(0.0, 0.0, 1.0)
                .level(-8.0)
                .goes("speed", Ratio, &[(0.1, 5.0), (0.5, 40.0), (1.0, 60.0), (4.4, 60.0), (4.6, 2.0)])
                .sets(4.61, "speed", 0.0, Held),
        )
        .with(
            flame("flame", 3.0, 0.0)
                .is("speed", 0.0)
                .is("opening size", 12.0)
                .is("gusts", 0.2)
                .is("gust rate", 25.0)
                .is("reference speed", 25.0)
                .at(0.0, 0.0, 1.1)
                .goes("speed", Ratio, &[(0.9, 1.0), (1.0, 30.0), (1.3, 25.0), (4.4, 25.0), (4.55, 1.0)])
                .sets(4.56, "speed", 0.0, Held),
        )
        .with(blast("lights", 6.0).is("falls", 3.0).at(0.0, 0.0, 1.1).level(-10.0).fires(0.95))
        .done()
}

fn match_struck() -> SoundScript {
    // The head dragged along the box's side, the flare as it catches, and the small flame.
    S::once(3.0)
        .with(
            P::new("scrape", Kind::Rolling)
                .body(Shape::Box, Material::Bamboo, 5.0, 0.5)
                .striker(Material::Oak, 0.2, 1.0)
                .held(40.0)
                .is("speed", 0.0)
                .is("slip", 1.0)
                .is("press", 200.0)
                .at(0.0, -10.0, 0.6)
                .goes("speed", Eased, &[(0.1, 0.0), (0.16, 0.9), (0.3, 0.0)]),
        )
        .with(
            shut("flare", 40.0, 2.0)
                .is("gusts", 0.6)
                .is("gust rate", 30.0)
                .at(0.0, -10.0, 0.6)
                .level(-2.0)
                .goes("speed", Ratio, &[(0.28, 2.0), (0.33, 40.0), (0.7, 12.0), (1.0, 2.0)])
                .sets(1.01, "speed", 0.0, Held),
        )
        .with(flame("flame", 1.0, -14.0).is("speed", 0.0).at(0.0, -10.0, 0.6).goes(
            "speed",
            Straight,
            &[(0.5, 0.0), (0.9, 2.5), (2.6, 2.5), (2.9, 0.0)],
        ))
        .done()
}

fn steam_hiss() -> SoundScript {
    // Steam from a leak 3 mm across at half the speed of sound, wavering.
    S::held(6.0).with(jet("steam", 170.0, 3.0).is("gusts", 0.35).is("gust rate", 6.0).at(20.0, 0.0, 2.0)).done()
}

fn air_puff() -> SoundScript {
    // A cylinder's worth let go at once: up in a few milliseconds, gone in a fifth of a second.
    S::once(1.0)
        .with(
            shut("puff", 120.0, 6.0)
                .at(0.0, 0.0, 1.5)
                .goes("speed", Ratio, &[(0.05, 20.0), (0.058, 120.0), (0.11, 60.0), (0.26, 4.0)])
                .sets(0.265, "speed", 0.0, Held),
        )
        .done()
}

fn pneumatic_valve() -> SoundScript {
    // A solenoid valve on a machine: it clacks open, the cylinder's air goes out by its port,
    // and it clacks shut.
    S::once(1.6)
        .with(valve("valve").at(-15.0, 0.0, 1.5).hit(0.1, 1.5, -6.0).hit(0.8, 1.0, -9.0))
        .with(
            shut("exhaust", 200.0, 4.0)
                .at(-15.0, 0.0, 1.5)
                .goes("speed", Ratio, &[(0.105, 30.0), (0.112, 200.0), (0.3, 90.0), (0.75, 12.0)])
                .sets(0.8, "speed", 0.0, Held),
        )
        .with(
            // The cylinder's piston reaching its stop.
            P::new("piston", Kind::Struck)
                .body(Shape::Tube, Material::Aluminium, 20.0, 3.0)
                .striker(Material::Rubber, 150.0, 8.0)
                .held(50.0)
                .at(-10.0, -5.0, 1.6)
                .hit(0.19, 1.2, -8.0),
        )
        .done()
}

fn air_brake() -> SoundScript {
    // A lorry's brakes let off: a great valve, a second of air from a port a centimetre
    // across, and its diaphragm coming home.
    S::once(2.5)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            valve("valve")
                .body(Shape::Tube, Material::Steel, 8.0, 4.0)
                .striker(Material::Steel, 60.0, 3.0)
                .at(30.0, -10.0, 4.0)
                .hit(0.1, 1.5, -8.0),
        )
        .with(
            shut("air", 250.0, 10.0)
                .at(30.0, -10.0, 4.0)
                .goes("speed", Ratio, &[(0.1, 60.0), (0.115, 250.0), (0.5, 150.0), (1.3, 15.0)])
                .sets(1.35, "speed", 0.0, Held),
        )
        .with(
            P::new("chamber", Kind::Struck)
                .body(Shape::Shell, Material::Steel, 18.0, 2.0)
                .striker(Material::Rubber, 300.0, 15.0)
                .held(30.0)
                .at(28.0, -12.0, 4.0)
                .hit(1.25, 1.0, -10.0),
        )
        .done()
}

fn spray_can() -> SoundScript {
    // Paint through a nozzle a third of a millimetre across, and the ball in the can.
    S::once(3.0)
        .with(
            P::new("ball", Kind::Dropped)
                .body(Shape::Tube, Material::Aluminium, 6.5, 0.2)
                .striker(Material::Glass, 5.0, 3.0)
                .held(30.0)
                .is("height", 0.08)
                .is("bounce", 0.5)
                .at(0.0, 0.0, 0.7)
                .fires(0.0)
                .fires(0.22)
                .fires(0.45),
        )
        .with(
            shut("spray", 40.0, 0.35)
                .at(0.0, 0.0, 0.7)
                .goes("speed", Ratio, &[(0.9, 10.0), (0.92, 40.0), (2.3, 38.0), (2.33, 5.0)])
                .sets(2.34, "speed", 0.0, Held),
        )
        .done()
}

fn tyre_deflating() -> SoundScript {
    // A valve's core out: fast and loud at first, and slower as the pressure goes.
    S::once(8.0)
        .with(
            shut("air", 200.0, 2.5)
                .is("loudness growth", 0.6)
                .at(-20.0, -30.0, 1.2)
                .goes("speed", Ratio, &[(0.05, 60.0), (0.08, 200.0), (2.0, 110.0), (5.0, 40.0), (7.5, 6.0)])
                .sets(7.6, "speed", 0.0, Held),
        )
        .done()
}

fn steam_locomotive() -> SoundScript {
    // Four exhausts to a turn of the wheels up the chimney, a little over two turns a second;
    // and the steam about the cylinders.
    let mut chuffs = shut("chuffs", 90.0, 60.0).is("gusts", 0.1).at(-30.0, 10.0, 12.0);
    let mut stack =
        P::new("blast pipe", Kind::Blast).is("duration", 9.0).is("falls", 2.0).at(-30.0, 10.0, 12.0).level(-8.0);
    for beat in 0..8 {
        let at = beat as f32 * 0.115;
        // Every fourth is a little the stronger, as one cylinder's always is.
        let most = if beat % 4 == 0 { 90.0 } else { 70.0 };
        chuffs = chuffs.sets(at, "speed", most, Ratio).sets(at + 0.075, "speed", 9.0, Held).sets(
            at + 0.08,
            "speed",
            0.0,
            Held,
        );
        stack = stack.fires(at);
    }
    let mut script = S::held(0.92)
        .place(OPEN)
        .with(chuffs)
        .with(stack)
        .with(jet("steam", 60.0, 5.0).is("gusts", 0.5).is("gust rate", 2.2).at(-25.0, -5.0, 12.0).level(-14.0))
        .with(
            P::new("rods", Kind::Ticking)
                .body(Shape::Rod, Material::Steel, 180.0, 60.0)
                .striker(Material::Steel, 2000.0, 20.0)
                .held(20.0)
                .is("rate", 4.35)
                .is("speed", 0.4)
                .is("tick-tock", 0.4)
                .at(-28.0, -5.0, 12.0)
                .level(-12.0),
        );
    script.kit.same = true;
    script.done()
}

fn kettle() -> SoundScript {
    // Water coming to the boil, and then its whistle: steam through a hole 2 mm across.
    S::once(10.0)
        .with(
            P::new("simmering", Kind::Liquid)
                .is("rate", 0.0)
                .is("smallest bubble", 0.4)
                .is("largest bubble", 3.0)
                .is("depth", 0.8)
                .at(10.0, -20.0, 1.5)
                .level(-10.0)
                .goes("rate", Ratio, &[(0.0, 5.0), (3.0, 150.0), (6.0, 900.0), (9.0, 900.0), (9.8, 20.0)])
                .goes("largest bubble", Straight, &[(0.0, 2.0), (6.0, 9.0)]),
        )
        .with(
            P::new("rumble", Kind::Wind)
                .is("speed", 0.0)
                .is("opening size", 30.0)
                .is("gusts", 0.5)
                .is("gust rate", 8.0)
                .is("reference speed", 4.0)
                .at(10.0, -20.0, 1.5)
                .level(-10.0)
                .goes("speed", Straight, &[(0.0, 0.0), (2.0, 3.0), (5.0, 4.0), (9.0, 4.0), (9.8, 0.0)]),
        )
        .with(
            shut("whistle", 26.0, 2.0)
                .is("tone", 0.9)
                .is("gusts", 0.1)
                .is("gust rate", 5.0)
                .is("loudness growth", 0.8)
                .at(10.0, -15.0, 1.5)
                .goes("speed", Ratio, &[(5.0, 6.0), (6.2, 22.0), (7.0, 26.0), (9.0, 26.0), (9.7, 5.0)])
                .sets(9.75, "speed", 0.0, Held),
        )
        .done()
}

fn wind_in_wires() -> SoundScript {
    // Wind past two wires, 4 mm and 2.5 mm thick, and round a corner.
    let wire = |name: &str, across: f32, seed: u64| {
        P::new(name, Kind::Wind)
            .is("speed", 11.0)
            .is("opening size", across)
            .is("tone", 0.75)
            .is("gusts", 0.5)
            .is("gust rate", 0.6)
            .is("loudness growth", 0.6)
            .is("reference speed", 13.0)
            .seed(seed)
    };
    S::held(10.0)
        .place(OPEN)
        .with(wire("wire", 4.0, 21).at(-40.0, 30.0, 6.0).level(-6.0))
        .with(wire("thin wire", 2.5, 22).is("speed", 10.0).at(60.0, 35.0, 8.0).level(-9.0))
        .with(wire("corner", 300.0, 23).is("tone", 0.0).is("gust rate", 0.4).at(180.0, 0.0, 4.0).level(2.0))
        .done()
}

fn gale() -> SoundScript {
    let gust = |name: &str, across: f32, seed: u64| {
        P::new(name, Kind::Wind)
            .is("speed", 22.0)
            .is("opening size", across)
            .is("gusts", 0.8)
            .is("gust rate", 0.35)
            .is("loudness growth", 0.6)
            .is("reference speed", 26.0)
            .seed(seed)
    };
    S::held(12.0)
        .place(OPEN)
        .with(gust("left", 600.0, 1).at(-70.0, 0.0, 5.0))
        .with(gust("right", 450.0, 2).at(70.0, 0.0, 5.0))
        .with(gust("eaves", 40.0, 3).is("tone", 0.35).at(10.0, 40.0, 6.0).level(-8.0))
        .with(gust("howl", 9.0, 4).is("tone", 0.8).is("speed", 18.0).at(-20.0, 30.0, 8.0).level(-14.0))
        .done()
}

fn firecracker() -> SoundScript {
    S::once(1.5)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            shut("fuse", 25.0, 0.6)
                .is("gusts", 0.8)
                .is("gust rate", 40.0)
                .at(15.0, -15.0, 5.0)
                .level(-22.0)
                .sets(0.0, "speed", 25.0, Held)
                .sets(0.4, "speed", 0.0, Held),
        )
        .with(blast("bang", 0.4).at(15.0, -15.0, 5.0).level(6.0).fires(0.4))
        .with(
            // Its paper, in shreds.
            P::new("paper", Kind::Crackling)
                .body(Shape::Plate, Material::Concrete, 200.0, 100.0)
                .striker(Material::Bamboo, 0.3, 1.0)
                .held(60.0)
                .is("rate", 0.0)
                .is("maximum speed", 1.0)
                .at(15.0, -15.0, 5.0)
                .level(-20.0)
                .goes("rate", Ratio, &[(0.55, 60.0), (1.1, 2.0)])
                .sets(1.11, "rate", 0.0, Held),
        )
        .done()
}

fn grenade() -> SoundScript {
    // A charge of a couple of hundred grams 25 m off in a wood: its blast, 3 ms long, the
    // gases after it, and what it throws up coming down.
    S::once(4.0)
        .place(WOOD)
        .with(blast("blast", 3.0).at(-20.0, -3.0, 25.0).level(8.0).fires(0.2))
        .with(gases("gases", 0.2, 340.0, 250.0, 0.25).at(-20.0, -3.0, 25.0).level(2.0))
        .with(debris("debris", 0.7, 1.6, -8.0).at(-10.0, -4.0, 18.0))
        .done()
}

fn explosion() -> SoundScript {
    // A great charge 60 m off: a blast 25 ms long, its fireball's roar, and the ground's
    // shake as a second, longer one.
    S::once(7.0)
        .place(WOOD)
        .with(blast("blast", 25.0).at(10.0, 0.0, 60.0).level(8.0).fires(0.1))
        .with(blast("ground", 70.0).is("falls", 0.6).at(10.0, -1.0, 60.0).level(2.0).fires(0.14))
        .with(
            shut("fireball", 120.0, 3000.0)
                .is("gusts", 0.7)
                .is("gust rate", 9.0)
                .is("loudness growth", 0.5)
                .at(10.0, 3.0, 60.0)
                .level(2.0)
                .goes("speed", Ratio, &[(0.1, 120.0), (0.8, 60.0), (3.0, 12.0), (5.5, 2.0)])
                .sets(5.6, "speed", 0.0, Held),
        )
        .with(debris("debris", 1.2, 3.5, -10.0).at(0.0, -1.5, 45.0))
        .done()
}

fn firework() -> SoundScript {
    // A shell: the lifting charge's thump, its whistle upward, the burst, and the stars'
    // crackle as they fall.
    S::once(6.0)
        .place(OPEN)
        .with(blast("lift", 4.0).at(-10.0, 0.0, 40.0).level(-4.0).fires(0.1))
        .with(
            shut("rising", 90.0, 14.0)
                .is("tone", 0.55)
                .at(-10.0, 5.0, 40.0)
                .level(-12.0)
                .goes("speed", Straight, &[(0.12, 90.0), (1.9, 25.0)])
                .sets(1.95, "speed", 0.0, Held)
                .goes("elevation", Eased, &[(0.12, 5.0), (1.9, 60.0)])
                .goes("distance", Straight, &[(0.12, 40.0), (1.9, 60.0)]),
        )
        .with(blast("burst", 5.0).at(-5.0, 60.0, 60.0).level(8.0).fires(2.1))
        .with(
            P::new("stars", Kind::Blast)
                .is("duration", 0.25)
                .at(0.0, 55.0, 58.0)
                .level(-6.0)
                .all_fire(&crackles(2.5, 2.3, 70, 11)),
        )
        .with(
            P::new("more stars", Kind::Blast)
                .is("duration", 0.18)
                .at(-15.0, 50.0, 58.0)
                .level(-9.0)
                .all_fire(&crackles(2.7, 2.4, 70, 12)),
        )
        .done()
}

/// Times for a crackle of small bursts: `count` of them from `from`, thick at first and
/// thinning over `over` seconds, by chance from `seed`, the same every time.
fn crackles(from: f32, over: f32, count: usize, seed: u64) -> Vec<f32> {
    let mut chance = calmsynth_dsp::foley::Chance::new(seed);
    let mut times: Vec<f32> = (0..count).map(|_| from + over * (chance.unit() as f32).powf(1.8)).collect();
    times.sort_by(f32::total_cmp);
    times
}

/// Times at random, evenly: `count` of them from `from` over `over` seconds, by chance from
/// `seed`, the same every time.
fn scattered(from: f32, over: f32, count: usize, seed: u64) -> Vec<f32> {
    let mut chance = calmsynth_dsp::foley::Chance::new(seed);
    let mut times: Vec<f32> = (0..count).map(|_| from + over * chance.unit() as f32).collect();
    times.sort_by(f32::total_cmp);
    times
}

impl P {
    /// Triggered at each of `times`.
    fn all_fire(mut self, times: &[f32]) -> Self {
        for &time in times {
            self = self.fires(time);
        }
        self
    }
}

fn thunder() -> SoundScript {
    // Lightning a kilometre and more long, heard from a few hundred metres: the nearest of it
    // a crack, and then the rest of its length arriving, each stretch a boom of its own, later
    // and duller the further it is.
    let stretch = |name: &str, milliseconds: f32, direction: f32, distance: f32, level: f32, times: &[f32]| {
        blast(name, milliseconds).is("falls", 0.7).at(direction, 35.0, distance).level(level).all_fire(times)
    };
    S::once(9.0)
        .place(WOOD)
        .with(stretch("crack", 4.0, -30.0, 60.0, 4.0, &[0.2, 0.26, 0.31]))
        .with(stretch("peal", 18.0, -10.0, 90.0, 6.0, &[0.45, 0.62, 0.9, 1.05, 1.4]))
        .with(stretch("roll", 45.0, 30.0, 100.0, 4.0, &[1.2, 1.7, 2.1, 2.5, 3.2, 3.9]))
        .with(stretch("far roll", 90.0, 60.0, 100.0, 0.0, &[2.8, 3.6, 4.4, 5.1, 6.0]))
        .with(
            shut("rumble", 40.0, 4000.0)
                .is("gusts", 0.9)
                .is("gust rate", 2.5)
                .at(20.0, 30.0, 100.0)
                .level(-4.0)
                .goes("speed", Ratio, &[(0.4, 40.0), (2.0, 30.0), (5.0, 12.0), (8.0, 2.0)])
                .sets(8.1, "speed", 0.0, Held),
        )
        .done()
}

fn balloon_pop() -> SoundScript {
    // A balloon 25 cm across: its pressure let go in a third of a millisecond, and its
    // rubber snapping back.
    S::once(1.0)
        .with(blast("pop", 0.35).at(0.0, 0.0, 1.5).level(4.0).fires(0.1))
        .with(
            P::new("rubber", Kind::Struck)
                .body(Shape::Shell, Material::Rubber, 25.0, 0.2)
                .striker(Material::Rubber, 2.0, 5.0)
                .at(0.0, 0.0, 1.5)
                .hit(0.1, 8.0, -12.0),
        )
        .done()
}

fn whip_crack() -> SoundScript {
    // The lash through the air, and its tip going faster than sound for a moment: a shock.
    S::once(1.2)
        .place(OPEN)
        .with(
            shut("lash", 70.0, 5.0)
                .is("tone", 0.3)
                .is("loudness growth", 0.8)
                .at(-10.0, 15.0, 3.0)
                .level(-10.0)
                .goes("speed", Ratio, &[(0.05, 8.0), (0.3, 70.0)])
                .sets(0.31, "speed", 0.0, Held)
                .goes("direction", Straight, &[(0.05, -40.0), (0.3, 20.0)]),
        )
        .with(blast("crack", 0.2).is("shock", 1.0).at(20.0, 10.0, 4.0).level(8.0).fires(0.3))
        .done()
}

fn cork_pop() -> SoundScript {
    // A sparkling wine's cork: the bottle's neck is a tube 18 mm across, so the pop is a
    // little longer and lower than a balloon's; and then the fizz.
    S::once(4.0)
        .with(blast("pop", 0.9).is("falls", 2.0).at(0.0, -10.0, 1.0).level(2.0).fires(0.1))
        .with(gases("gas", 0.1, 150.0, 18.0, 0.12).at(0.0, -10.0, 1.0).level(-8.0))
        .with(
            P::new("fizz", Kind::Liquid)
                .is("rate", 0.0)
                .is("smallest bubble", 0.1)
                .is("largest bubble", 0.7)
                .is("size spread", 2.0)
                .is("rise", 0.5)
                .at(0.0, -15.0, 1.0)
                .level(-10.0)
                .goes("rate", Ratio, &[(0.15, 3000.0), (1.5, 800.0), (3.8, 60.0)]),
        )
        .done()
}

/// A pistol's parts, fired at each of `shots`: its frame, struck by the hammer and by the
/// slide stopping at the back and coming home; its muzzle's blast, 0.6 ms long, 4 ms after
/// the hammer; the gases after it; and its casing thrown out.
fn pistol_parts(shots: &[f32], direction: f32, distance: f32) -> Vec<P> {
    let mut gun = P::new("action", Kind::Struck)
        .body(Shape::Plate, Material::Steel, 18.0, 4.0)
        .striker(Material::Steel, 20.0, 2.0)
        .held(60.0)
        .is("strike point", 0.46)
        .at(direction, 0.0, distance);
    let mut muzzle = blast("muzzle", 0.6).at(direction + 2.0, 0.0, distance + 0.3).level(14.0);
    let mut gas = shut("gases", 340.0, 9.0)
        .is("gusts", 0.3)
        .is("gust rate", 30.0)
        .at(direction + 2.0, 0.0, distance + 0.3)
        .level(8.0);
    let mut brass = casing("casing").at(direction + 8.0, -12.0, distance + 0.5).level(-10.0);
    for &shot in shots {
        gun = gun.hit(shot, 3.0, -14.0).hit(shot + 0.0229, 4.0, -6.0).hit(shot + 0.0604, 3.0, -8.0);
        muzzle = muzzle.fires(shot + 0.004);
        gas = gas.sets(shot + 0.004, "speed", 340.0, Ratio).sets(shot + 0.044, "speed", 12.0, Held).sets(
            shot + 0.045,
            "speed",
            0.0,
            Held,
        );
        brass = brass.fires(shot + 0.025);
    }
    vec![gun, muzzle, gas, brass]
}

fn pistol() -> SoundScript {
    S::once(3.0).place(WOOD).all(pistol_parts(&[0.1], -60.0, 7.0)).done()
}

fn rifle() -> SoundScript {
    // Heard from ahead and to one side: the bullet's shock goes by first, an N a fifth of a
    // millisecond long, and the muzzle's blast, 1.5 ms, comes after from further off.
    S::once(4.0)
        .place(WOOD)
        .with(blast("bullet", 0.2).is("shock", 1.0).at(10.0, 0.0, 8.0).level(8.0).fires(0.1))
        .with(blast("muzzle", 1.5).at(-70.0, 0.0, 60.0).level(12.0).fires(0.1))
        .with(gases("gases", 0.1, 340.0, 7.6, 0.08).at(-70.0, 0.0, 60.0).level(6.0))
        .with(
            P::new("bolt", Kind::Struck)
                .body(Shape::Rod, Material::Steel, 60.0, 20.0)
                .striker(Material::Steel, 80.0, 3.0)
                .held(40.0)
                .at(-70.0, 0.0, 60.0)
                .hit(1.5, 2.0, 0.0)
                .hit(1.72, 1.5, -2.0)
                .hit(2.0, 2.5, 0.0)
                .hit(2.2, 2.0, 2.0),
        )
        .done()
}

fn shotgun() -> SoundScript {
    // A twelve-gauge: a bore 18.5 mm across, so a longer, lower blast than a pistol's; its
    // pump, back and forward; and the plastic hull on the ground.
    S::once(4.0)
        .place(WOOD)
        .with(blast("muzzle", 1.8).at(40.0, 0.0, 10.0).level(14.0).fires(0.1))
        .with(gases("gases", 0.1, 340.0, 18.5, 0.09).at(40.0, 0.0, 10.0).level(8.0))
        .with(
            P::new("pump", Kind::Struck)
                .body(Shape::Tube, Material::Steel, 30.0, 2.0)
                .striker(Material::Steel, 250.0, 4.0)
                .held(50.0)
                .at(38.0, 0.0, 10.0)
                .hit(0.9, 2.5, -6.0)
                .hit(1.15, 3.0, -4.0),
        )
        .with(
            P::new("slide", Kind::Rolling)
                .body(Shape::Tube, Material::Steel, 30.0, 2.0)
                .striker(Material::Steel, 250.0, 6.0)
                .held(50.0)
                .is("speed", 0.0)
                .is("slip", 1.0)
                .at(38.0, 0.0, 10.0)
                .level(-10.0)
                .goes("speed", Eased, &[(0.78, 0.0), (0.84, 1.2), (0.9, 0.0), (1.02, 0.0), (1.09, 1.4), (1.15, 0.0)]),
        )
        .with(
            P::new("shell", Kind::Dropped)
                .body(Shape::Tube, Material::Plastic, 2.0, 0.62)
                .striker(Material::Concrete, 9.0, 1.0)
                .knock(1.0)
                .beating(0.5)
                .modes(6)
                .is("height", 1.0)
                .is("bounce", 0.45)
                .is("tumble", 0.6)
                .is("length", 7.0)
                .at(48.0, -8.0, 10.0)
                .level(-10.0)
                .fires(0.95),
        )
        .done()
}

fn machine_gun() -> SoundScript {
    // Ten rounds a second while the key is held.
    // Its casings are left out: one let fall is let fall again at the next round, and none
    // would land until the key came up.
    let mut script = S::held(0.1).place(WOOD).all(pistol_parts(&[0.0], 50.0, 25.0));
    script.parts.truncate(3);
    script.parts[1] = script.parts[1].clone().is("duration", 1.2);
    script.done()
}

fn car_idle() -> SoundScript {
    // A four-cylinder petrol engine at 800 turns a minute, through a silencer.
    S::held(4.0)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            engine("engine", 4, 280.0, 0.65)
                .is("rotation speed", 13.5)
                .is("throttle", 0.15)
                .is("variation", 0.35)
                .at(-20.0, -10.0, 4.0),
        )
        .with(fan("fan", 7).is("rotation speed", 22.0).at(-15.0, -10.0, 3.6).level(-14.0))
        .done()
}

/// A cooling fan of so many blades: the air it moves and its blades going by.
fn fan(name: &str, blades: u32) -> P {
    P::new(name, Kind::Motor)
        .body(Shape::Plate, Material::Plastic, 30.0, 2.0)
        .held(40.0)
        .poles(blades)
        .is("width", 0.8)
        .is("variation", 0.15)
        .is("off centre", 0.3)
        .is("rub", 0.9)
        .is("flutter", 0.2)
}

fn car_passing() -> SoundScript {
    // Away from the lights, by, and off: three gears, and from the left to the right.
    S::once(9.0)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            engine("engine", 4, 280.0, 0.6)
                .is("loudness growth", 0.5)
                .at(-80.0, 0.0, 40.0)
                .goes(
                    "rotation speed",
                    Straight,
                    &[(0.0, 14.0), (0.4, 20.0), (2.2, 62.0), (2.45, 38.0), (4.6, 66.0), (4.85, 46.0), (9.0, 58.0)],
                )
                .goes(
                    "throttle",
                    Straight,
                    &[
                        (0.0, 0.15),
                        (0.3, 0.8),
                        (2.2, 0.8),
                        (2.3, 0.1),
                        (2.5, 0.8),
                        (4.6, 0.8),
                        (4.7, 0.1),
                        (4.9, 0.6),
                        (9.0, 0.4),
                    ],
                )
                .goes("direction", Eased, &[(0.0, -80.0), (3.4, -60.0), (4.6, 0.0), (5.8, 60.0), (9.0, 80.0)])
                .goes("distance", Eased, &[(0.0, 40.0), (4.6, 6.0), (9.0, 70.0)]),
        )
        .with(
            // Its tyres on the road, and the air round it.
            P::new("tyres", Kind::Wind)
                .is("speed", 0.0)
                .is("opening size", 12.0)
                .is("gusts", 0.2)
                .is("gust rate", 8.0)
                .is("loudness growth", 0.7)
                .is("reference speed", 22.0)
                .at(-80.0, -1.0, 40.0)
                .level(-4.0)
                .goes("speed", Straight, &[(0.0, 0.0), (9.0, 24.0)])
                .goes("direction", Eased, &[(0.0, -80.0), (3.4, -60.0), (4.6, 0.0), (5.8, 60.0), (9.0, 80.0)])
                .goes("distance", Eased, &[(0.0, 40.0), (4.6, 6.0), (9.0, 70.0)]),
        )
        .done()
}

fn car_start() -> SoundScript {
    // The starter, a motor turning the engine over three times a second; it catches, flares,
    // and settles to its idle; and is switched off.
    S::once(8.0)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            motor("starter", 9)
                .is("rotation speed", 0.0)
                .is("rub", 0.6)
                .is("variation", 0.5)
                .is("flutter", 1.0)
                .at(-20.0, -10.0, 4.0)
                .level(-6.0)
                .goes(
                    "rotation speed",
                    Eased,
                    &[(0.2, 0.0), (0.35, 55.0), (0.6, 40.0), (0.85, 52.0), (1.1, 42.0), (1.3, 60.0), (1.5, 0.0)],
                ),
        )
        .with(
            engine("engine", 4, 280.0, 0.65)
                .is("rotation speed", 0.0)
                .is("variation", 0.5)
                .at(-20.0, -10.0, 4.0)
                .goes(
                    "rotation speed",
                    Eased,
                    &[
                        (0.3, 0.0),
                        (0.4, 3.5),
                        (1.2, 3.5),
                        (1.5, 26.0),
                        (2.3, 15.0),
                        (3.0, 13.5),
                        (6.5, 13.5),
                        (7.3, 0.0),
                    ],
                )
                .goes(
                    "throttle",
                    Straight,
                    &[(0.3, 0.05), (1.2, 0.1), (1.4, 0.7), (2.0, 0.2), (3.0, 0.15), (6.5, 0.15), (6.6, 0.0)],
                ),
        )
        .done()
}

fn race_car() -> SoundScript {
    // A flat-plane V8 on open pipes, up through a gear and off the throttle.
    S::once(6.0)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            engine("engine", 8, 90.0, 0.05)
                .is("variation", 0.15)
                .is("uneven firing", 0.0)
                .is("mechanical noise", 0.5)
                .is("loudness growth", 0.45)
                .at(-30.0, -5.0, 12.0)
                .goes("rotation speed", Ratio, &[(0.0, 60.0), (2.6, 145.0), (2.72, 105.0), (4.6, 148.0), (6.0, 70.0)])
                .goes(
                    "throttle",
                    Straight,
                    &[(0.0, 1.0), (2.6, 1.0), (2.65, 0.2), (2.75, 1.0), (4.6, 1.0), (4.7, 0.05), (6.0, 0.05)],
                ),
        )
        .done()
}

fn muscle_car() -> SoundScript {
    // A cross-plane V8, its banks fed unevenly: the burble.
    S::held(4.0)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            engine("engine", 8, 220.0, 0.3)
                .is("rotation speed", 11.0)
                .is("throttle", 0.25)
                .is("variation", 0.45)
                .is("uneven firing", 0.9)
                .at(15.0, -10.0, 4.0),
        )
        .done()
}

fn motorcycle() -> SoundScript {
    // A V-twin: two cylinders that fire close together and then wait.
    S::held(4.0)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            engine("engine", 2, 110.0, 0.2)
                .is("rotation speed", 16.0)
                .is("throttle", 0.3)
                .is("variation", 0.5)
                .is("uneven firing", 1.0)
                .is("mechanical noise", 0.5)
                .at(0.0, -10.0, 3.0),
        )
        .done()
}

fn lorry() -> SoundScript {
    // A six-cylinder diesel at idle, 600 turns a minute: every firing a knock, as diesel
    // lights all at once; a long pipe; and the injectors' clatter.
    S::held(4.0)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            engine("engine", 6, 450.0, 0.55)
                .is("rotation speed", 10.0)
                .is("throttle", 0.7)
                .is("variation", 0.3)
                .is("mechanical noise", 0.9)
                .at(-10.0, -5.0, 6.0),
        )
        .with(
            P::new("block", Kind::Ticking)
                .body(Shape::Box, Material::Steel, 90.0, 12.0)
                .striker(Material::Steel, 400.0, 6.0)
                .held(80.0)
                .is("rate", 30.0)
                .is("speed", 0.5)
                .is("variation", 0.35)
                .at(-10.0, -5.0, 5.8)
                .level(-10.0),
        )
        .done()
}

fn tractor() -> SoundScript {
    // Two big cylinders, slowly, up a short open stack.
    S::held(4.0)
        .place(OPEN)
        .with(
            engine("engine", 2, 100.0, 0.15)
                .is("rotation speed", 9.0)
                .is("throttle", 0.6)
                .is("variation", 0.5)
                .is("uneven firing", 0.5)
                .is("mechanical noise", 0.8)
                .at(25.0, 5.0, 8.0),
        )
        .done()
}

fn lawnmower() -> SoundScript {
    // One cylinder at 3000 turns a minute, hardly silenced, and its blade.
    S::held(4.0)
        .place(OPEN)
        .with(
            engine("engine", 1, 35.0, 0.3)
                .is("rotation speed", 50.0)
                .is("throttle", 0.5)
                .is("variation", 0.4)
                .is("mechanical noise", 0.7)
                .at(-25.0, -12.0, 6.0),
        )
        .with(
            P::new("blade", Kind::Wind)
                .is("speed", 75.0)
                .is("opening size", 60.0)
                .is("gusts", 0.2)
                .is("gust rate", 12.0)
                .is("reference speed", 75.0)
                .at(-25.0, -13.0, 6.0)
                .level(-8.0),
        )
        .done()
}

fn chainsaw() -> SoundScript {
    // A small two-stroke, which fires every turn, so twice the turns here: idling, then
    // opened up into the wood twice, and back.
    S::once(8.0)
        .place(WOOD)
        .with(
            engine("engine", 1, 28.0, 0.2)
                .is("variation", 0.6)
                .is("mechanical noise", 0.8)
                .is("loudness growth", 0.4)
                .at(20.0, -10.0, 8.0)
                .goes(
                    "rotation speed",
                    Eased,
                    &[
                        (0.0, 90.0),
                        (1.0, 95.0),
                        (1.4, 320.0),
                        (2.6, 270.0),
                        (3.4, 300.0),
                        (3.8, 100.0),
                        (4.6, 90.0),
                        (5.0, 330.0),
                        (6.6, 260.0),
                        (7.2, 95.0),
                        (8.0, 90.0),
                    ],
                )
                .goes(
                    "throttle",
                    Straight,
                    &[
                        (0.0, 0.1),
                        (1.0, 0.1),
                        (1.2, 1.0),
                        (3.4, 1.0),
                        (3.5, 0.1),
                        (4.6, 0.1),
                        (4.8, 1.0),
                        (6.6, 1.0),
                        (6.7, 0.1),
                    ],
                ),
        )
        .with(
            // The chain in the cut.
            P::new("chain", Kind::Rolling)
                .body(Shape::Rod, Material::Oak, 40.0, 30.0)
                .striker(Material::Steel, 300.0, 1.0)
                .held(30.0)
                .is("speed", 0.0)
                .is("slip", 1.0)
                .is("press", 3.0)
                .at(20.0, -10.0, 8.0)
                .level(-6.0)
                .goes(
                    "speed",
                    Eased,
                    &[(1.5, 0.0), (1.8, 9.0), (3.3, 7.0), (3.5, 0.0), (5.1, 0.0), (5.4, 10.0), (6.5, 7.0), (6.7, 0.0)],
                ),
        )
        .done()
}

fn propeller_plane() -> SoundScript {
    // A flat four at 2400 turns a minute and its two blades, overhead and off.
    let pass = |part: P| {
        part.goes("direction", Eased, &[(0.0, -80.0), (5.0, 0.0), (10.0, 80.0)])
            .goes("elevation", Eased, &[(0.0, 15.0), (5.0, 70.0), (10.0, 15.0)])
            .goes("distance", Eased, &[(0.0, 70.0), (5.0, 25.0), (10.0, 70.0)])
    };
    S::once(10.0)
        .place(OPEN)
        .with(pass(engine("engine", 4, 120.0, 0.1).is("rotation speed", 40.0).is("throttle", 0.7).is("variation", 0.2)))
        .with(pass(
            // The blades: two a turn, each a slap of air.
            engine("propeller", 4, 400.0, 0.75)
                .is("rotation speed", 40.0)
                .is("throttle", 1.0)
                .is("variation", 0.05)
                .is("uneven firing", 0.0)
                .is("mechanical noise", 0.0)
                .seed(2)
                .level(2.0),
        ))
        .done()
}

fn helicopter() -> SoundScript {
    // Two blades at five turns a second, each slapping the air as it comes round; the
    // turbine's whine; and the tail's buzz.
    S::held(4.0)
        .place(OPEN)
        .with(
            // Said as an engine of four cylinders at five turns a second: ten slaps a second,
            // long and low.
            engine("blades", 4, 900.0, 0.8)
                .is("rotation speed", 5.0)
                .is("throttle", 1.0)
                .is("variation", 0.1)
                .is("uneven firing", 0.0)
                .is("mechanical noise", 0.0)
                .at(-30.0, 40.0, 35.0)
                .level(4.0),
        )
        .with(
            P::new("wash", Kind::Wind)
                .is("speed", 20.0)
                .is("opening size", 500.0)
                .is("gusts", 1.0)
                .is("gust rate", 10.0)
                .is("reference speed", 20.0)
                .at(-30.0, 40.0, 35.0)
                .level(-4.0),
        )
        .with(
            P::new("turbine", Kind::Wind)
                .is("speed", 180.0)
                .is("opening size", 6.0)
                .is("tone", 0.85)
                .is("gusts", 0.05)
                .is("reference speed", 180.0)
                .at(-30.0, 40.0, 35.0)
                .level(-16.0),
        )
        .with(
            engine("tail rotor", 4, 60.0, 0.3)
                .is("rotation speed", 27.0)
                .is("throttle", 0.6)
                .is("variation", 0.05)
                .is("uneven firing", 0.0)
                .is("mechanical noise", 0.0)
                .seed(3)
                .at(-28.0, 40.0, 36.0)
                .level(-12.0),
        )
        .done()
}

fn jet_engine() -> SoundScript {
    // A turbofan run up: the jet's roar, the fan's whine rising with it, and the hiss of
    // the air going in.
    S::once(12.0)
        .place(OPEN)
        .ground(Material::Concrete)
        .with(
            shut("jet", 300.0, 800.0)
                .is("gusts", 0.3)
                .is("gust rate", 6.0)
                .is("loudness growth", 0.35)
                .at(-20.0, 0.0, 30.0)
                .level(2.0)
                .goes("speed", Ratio, &[(0.0, 15.0), (3.0, 60.0), (8.0, 300.0), (10.0, 300.0), (12.0, 120.0)]),
        )
        .with(
            shut("fan", 250.0, 9.0)
                .is("tone", 0.9)
                .is("gusts", 0.03)
                .is("loudness growth", 0.3)
                .at(-20.0, 0.0, 30.0)
                .level(-8.0)
                .goes("speed", Ratio, &[(0.0, 20.0), (3.0, 70.0), (8.0, 250.0), (10.0, 250.0), (12.0, 110.0)]),
        )
        .with(shut("intake", 150.0, 40.0).is("loudness growth", 0.3).at(-15.0, 0.0, 30.0).level(-8.0).goes(
            "speed",
            Ratio,
            &[(0.0, 10.0), (8.0, 150.0), (10.0, 150.0), (12.0, 60.0)],
        ))
        .done()
}

fn outboard() -> SoundScript {
    // A two-cylinder outboard, its exhaust under the water, and the wash.
    S::held(4.0)
        .place(OPEN)
        .with(
            engine("engine", 2, 60.0, 0.6)
                .is("rotation speed", 45.0)
                .is("throttle", 0.5)
                .is("variation", 0.4)
                .is("mechanical noise", 0.8)
                .at(-20.0, -5.0, 15.0),
        )
        .with(
            P::new("exhaust in the water", Kind::Liquid)
                .is("rate", 400.0)
                .is("smallest bubble", 2.0)
                .is("largest bubble", 14.0)
                .is("depth", 0.9)
                .at(-20.0, -5.0, 15.0)
                .level(-6.0),
        )
        .with(
            P::new("wash", Kind::Liquid)
                .is("rate", 1500.0)
                .is("smallest bubble", 0.3)
                .is("largest bubble", 4.0)
                .is("size spread", 2.0)
                .seed(2)
                .at(-10.0, -5.0, 14.0)
                .level(-8.0),
        )
        .done()
}

fn drill() -> SoundScript {
    // A motor in a plastic case: started, run, and let run down.
    S::once(6.0)
        .housing(Material::Plastic, 22.0, 3.0, 0.15, 0.6)
        .with(
            motor("motor", 12)
                .housed()
                .is("rotation speed", 0.0)
                .is("width", 0.3)
                .is("variation", 0.25)
                .is("off centre", 0.5)
                .is("wobble speed", 180.0)
                .is("rub", 0.5)
                .at(25.0, 0.0, 1.5)
                .goes(
                    "rotation speed",
                    Eased,
                    &[(0.3, 0.0), (0.9, 150.0), (1.4, 160.0), (3.5, 160.0), (4.3, 60.0), (5.6, 0.0)],
                ),
        )
        .with(
            // Its gears, three and a bit to one.
            P::new("gears", Kind::Ticking)
                .housed()
                .body(Shape::Tube, Material::Steel, 3.0, 2.0)
                .striker(Material::Steel, 3.0, 0.5)
                .held(100.0)
                .is("rate", 0.0)
                .is("speed", 0.3)
                .is("variation", 0.3)
                .is("off centre", 0.4)
                .at(25.0, 0.0, 1.5)
                .level(-12.0)
                .goes("rate", Eased, &[(0.3, 0.0), (0.9, 560.0), (1.4, 600.0), (3.5, 600.0), (4.3, 225.0), (5.6, 0.0)]),
        )
        .done()
}

fn electric_fan() -> SoundScript {
    S::held(4.0)
        .with(fan("blades", 5).is("rotation speed", 21.0).at(-30.0, 0.0, 2.0))
        .with(
            P::new("air", Kind::Wind)
                .is("speed", 5.0)
                .is("opening size", 25.0)
                .is("gusts", 0.15)
                .is("gust rate", 8.0)
                .is("reference speed", 5.0)
                .at(-30.0, 0.0, 2.0)
                .level(-2.0),
        )
        .with(motor("motor", 8).is("rotation speed", 21.0).is("rub", 0.1).at(-30.0, 0.0, 2.1).level(-18.0))
        .done()
}

fn vacuum_cleaner() -> SoundScript {
    // A universal motor at 500 turns a second with its fan, in its case; and the air at the
    // nozzle. Switched on, run, and off.
    S::once(8.0)
        .housing(Material::Plastic, 35.0, 3.0, 0.2, 0.5)
        .with(
            motor("motor", 2)
                .housed()
                .is("rotation speed", 0.0)
                .is("variation", 0.4)
                .is("off centre", 0.6)
                .is("wobble speed", 400.0)
                .is("rub", 0.8)
                .at(10.0, -30.0, 2.0)
                .goes("rotation speed", Eased, &[(0.2, 0.0), (1.4, 500.0), (5.8, 500.0), (7.8, 0.0)]),
        )
        .with(
            motor("fan", 9)
                .housed()
                .seed(2)
                .is("rotation speed", 0.0)
                .is("width", 0.7)
                .is("rub", 1.0)
                .at(10.0, -30.0, 2.0)
                .level(-6.0)
                .goes("rotation speed", Eased, &[(0.2, 0.0), (1.4, 500.0), (5.8, 500.0), (7.8, 0.0)]),
        )
        .with(shut("nozzle", 35.0, 30.0).is("gusts", 0.2).at(20.0, -40.0, 1.6).goes(
            "speed",
            Eased,
            &[(0.2, 0.0), (1.4, 35.0), (5.8, 35.0), (7.8, 0.0)],
        ))
        .done()
}

fn hair_dryer() -> SoundScript {
    S::held(4.0)
        .housing(Material::Plastic, 18.0, 2.0, 0.5, 0.4)
        .with(
            motor("motor", 3)
                .housed()
                .is("rotation speed", 280.0)
                .is("rub", 0.7)
                .is("off centre", 0.3)
                .at(30.0, 10.0, 0.6)
                .level(-6.0),
        )
        .with(jet("air", 18.0, 45.0).is("gusts", 0.1).at(30.0, 10.0, 0.6))
        .with(
            motor("fan", 11)
                .housed()
                .seed(2)
                .is("rotation speed", 280.0)
                .is("width", 0.8)
                .is("rub", 0.9)
                .at(30.0, 10.0, 0.6)
                .level(-10.0),
        )
        .done()
}

fn blender() -> SoundScript {
    // A fast motor in a base, and what it throws round the jug.
    S::once(5.0)
        .housing(Material::Plastic, 20.0, 4.0, 0.1, 0.8)
        .with(
            motor("motor", 2)
                .housed()
                .is("rotation speed", 0.0)
                .is("variation", 0.5)
                .is("off centre", 0.8)
                .is("wobble speed", 250.0)
                .is("rub", 0.7)
                .is("flutter", 1.0)
                .at(-10.0, -20.0, 1.2)
                .goes(
                    "rotation speed",
                    Eased,
                    &[(0.2, 0.0), (0.7, 280.0), (1.5, 240.0), (2.5, 300.0), (3.6, 310.0), (4.8, 0.0)],
                ),
        )
        .with(
            P::new("jug", Kind::Crackling)
                .body(Shape::Tube, Material::Glass, 14.0, 4.0)
                .striker(Material::Plastic, 4.0, 2.0)
                .held(40.0)
                .is("rate", 0.0)
                .is("maximum speed", 3.0)
                .at(-10.0, -10.0, 1.2)
                .level(-8.0)
                .goes("rate", Eased, &[(0.3, 0.0), (0.7, 180.0), (2.5, 60.0), (3.6, 30.0), (4.6, 0.0)]),
        )
        .with(
            P::new("slosh", Kind::Liquid)
                .is("rate", 0.0)
                .is("largest bubble", 8.0)
                .at(-10.0, -10.0, 1.2)
                .level(-10.0)
                .goes("rate", Eased, &[(0.3, 0.0), (0.9, 1200.0), (3.6, 1500.0), (4.8, 0.0)]),
        )
        .done()
}

fn transformer_hum() -> SoundScript {
    // A core pulled twice in every cycle of the mains, 50 Hz here, in a steel tank: 100 Hz and
    // its multiples.
    S::held(4.0)
        .with(
            P::new("core", Kind::Motor)
                .body(Shape::Box, Material::Steel, 60.0, 4.0)
                .held(15.0)
                .poles(2)
                .is("rotation speed", 50.0)
                .is("width", 0.6)
                .is("variation", 0.05)
                .is("off centre", 0.0)
                .is("rub", 0.03)
                .is("flutter", 0.0)
                .at(40.0, -10.0, 3.0),
        )
        .done()
}

fn servo() -> SoundScript {
    // A small geared motor making three moves.
    let moves: &[(f32, f32)] = &[
        (0.1, 0.0),
        (0.16, 140.0),
        (0.5, 140.0),
        (0.56, 0.0),
        (0.9, 0.0),
        (0.95, 90.0),
        (1.1, 90.0),
        (1.16, 0.0),
        (1.6, 0.0),
        (1.68, 180.0),
        (2.2, 160.0),
        (2.3, 0.0),
    ];
    S::once(2.6)
        .housing(Material::Plastic, 5.0, 1.5, 0.1, 0.8)
        .with(
            motor("motor", 5)
                .housed()
                .body(Shape::Tube, Material::Steel, 1.5, 0.5)
                .is("rotation speed", 0.0)
                .is("rub", 0.4)
                .at(0.0, -10.0, 0.8)
                .goes("rotation speed", Eased, moves),
        )
        .with(
            P::new("gears", Kind::Ticking)
                .housed()
                .body(Shape::Plate, Material::Plastic, 2.0, 1.0)
                .striker(Material::Plastic, 0.5, 0.3)
                .held(120.0)
                .is("rate", 0.0)
                .is("speed", 0.4)
                .is("variation", 0.4)
                .at(0.0, -10.0, 0.8)
                .level(-6.0)
                .goes("rate", Eased, &moves.iter().map(|&(time, turns)| (time, turns * 2.5)).collect::<Vec<_>>()),
        )
        .done()
}

fn dentists_drill() -> SoundScript {
    // An air turbine at five thousand turns a second is past hearing; what is heard is its
    // air, and its whine as it slows against the tooth.
    S::once(5.0)
        .with(
            shut("turbine", 180.0, 2.4)
                .is("tone", 0.93)
                .is("gusts", 0.08)
                .is("gust rate", 9.0)
                .is("loudness growth", 0.25)
                .at(0.0, 20.0, 0.4)
                .goes(
                    "speed",
                    Eased,
                    &[
                        (0.2, 30.0),
                        (0.6, 180.0),
                        (1.6, 180.0),
                        (2.0, 105.0),
                        (2.9, 120.0),
                        (3.3, 180.0),
                        (4.3, 180.0),
                        (4.8, 20.0),
                    ],
                )
                .sets(4.81, "speed", 0.0, Held),
        )
        .with(
            shut("air", 120.0, 1.2)
                .at(0.0, 20.0, 0.4)
                .level(-10.0)
                .goes("speed", Eased, &[(0.2, 20.0), (0.6, 120.0), (4.3, 120.0), (4.8, 10.0)])
                .sets(4.81, "speed", 0.0, Held),
        )
        .done()
}

fn clock() -> SoundScript {
    // Tick and tock, four a second, on a wooden case and the brass of the works.
    S::held(4.0)
        .with(
            P::new("case", Kind::Ticking)
                .body(Shape::Box, Material::Oak, 30.0, 10.0)
                .striker(Material::Brass, 30.0, 3.0)
                .held(15.0)
                .ring(0.67)
                .modes(32)
                .is("rate", 4.0)
                .is("speed", 0.6)
                .is("variation", 0.05)
                .is("tick-tock", 0.3)
                .at(40.0, 10.0, 2.0),
        )
        .with(
            P::new("works", Kind::Ticking)
                .body(Shape::Plate, Material::Brass, 9.0, 2.0)
                .striker(Material::Steel, 2.0, 0.8)
                .held(50.0)
                .modes(16)
                .is("rate", 4.0)
                .is("speed", 0.6)
                .is("variation", 0.05)
                .is("tick-tock", 0.3)
                .at(40.0, 10.0, 2.0)
                .level(-14.0),
        )
        .done()
}

fn ratchet() -> SoundScript {
    // A pawl falling off each tooth in a small steel frame, turned faster and slower.
    S::once(3.0)
        .with(
            P::new("pawl", Kind::Ticking)
                .body(Shape::Plate, Material::Steel, 7.0, 3.0)
                .striker(Material::Steel, 3.0, 1.0)
                .held(40.0)
                .modes(16)
                .is("speed", 1.5)
                .is("variation", 0.25)
                .is("off centre", 0.15)
                .at(0.0, 0.0, 1.0)
                .goes("rate", Eased, &[(0.0, 8.0), (1.5, 45.0), (3.0, 8.0)]),
        )
        .done()
}

fn wind_up_toy() -> SoundScript {
    // Wound, four turns of the key, and let go: its spring driving a train of gears that
    // runs down.
    let mut key = P::new("key", Kind::Ticking)
        .body(Shape::Plate, Material::Steel, 4.0, 1.0)
        .striker(Material::Steel, 1.0, 0.5)
        .held(80.0)
        .is("rate", 0.0)
        .is("speed", 1.2)
        .is("variation", 0.3)
        .at(-10.0, -20.0, 0.8);
    for turn in 0..4 {
        let at = 0.1 + turn as f32 * 0.55;
        key =
            key.sets(at, "rate", 30.0, Straight).sets(at + 0.3, "rate", 55.0, Held).sets(at + 0.32, "rate", 0.0, Held);
    }
    S::once(7.0)
        .with(key)
        .with(
            P::new("gears", Kind::Ticking)
                .body(Shape::Shell, Material::Steel, 6.0, 0.3)
                .striker(Material::Steel, 0.5, 0.3)
                .held(60.0)
                .is("rate", 0.0)
                .is("speed", 0.5)
                .is("variation", 0.2)
                .is("off centre", 0.5)
                .seed(2)
                .at(-10.0, -20.0, 0.8)
                .level(-4.0)
                .goes("rate", Ratio, &[(2.5, 140.0), (5.5, 60.0), (6.6, 6.0)])
                .sets(6.61, "rate", 0.0, Held),
        )
        .done()
}

fn door() -> SoundScript {
    // A wooden door: its handle, its dry hinge as it is pushed open, and shut again: the
    // latch, and the door on its frame.
    S::once(5.0)
        .with(
            P::new("latch", Kind::Struck)
                .body(Shape::Plate, Material::Brass, 12.0, 3.0)
                .striker(Material::Steel, 25.0, 1.5)
                .held(60.0)
                .at(-30.0, -5.0, 2.2)
                .hit(0.15, 0.8, -8.0)
                .hit(0.3, 1.2, -6.0)
                .hit(3.72, 2.0, -4.0),
        )
        .with(
            P::new("hinge", Kind::Rubbing)
                .body(Shape::Plate, Material::Oak, 90.0, 35.0)
                .held(12.0)
                .modes(32)
                .is("speed", 0.0)
                .is("press", 40.0)
                .is("grip", 0.6)
                .is("contact point", 0.07)
                .at(-38.0, 0.0, 2.2)
                .goes("speed", Eased, &[(0.4, 0.0), (1.2, 0.012), (2.1, 0.0), (2.9, 0.0), (3.3, 0.03), (3.7, 0.0)]),
        )
        .with(
            P::new("door", Kind::Struck)
                .body(Shape::Plate, Material::Oak, 200.0, 40.0)
                .striker(Material::Oak, 8000.0, 20.0)
                .held(15.0)
                .modes(32)
                .is("strike point", 0.9)
                .at(-32.0, 0.0, 2.2)
                .hit(3.7, 1.2, 2.0),
        )
        .done()
}

fn squeaky_hinge() -> SoundScript {
    // A gate's hinge, steel on steel and no oil: it sings, higher as it swings faster.
    S::once(3.0)
        .place(OPEN)
        .with(
            P::new("hinge", Kind::Rubbing)
                .body(Shape::Rod, Material::Steel, 12.0, 8.0)
                .held(8.0)
                .is("speed", 0.0)
                .is("press", 60.0)
                .is("stiffness", 0.0)
                .is("grip", 0.5)
                .is("slip range", 0.25)
                .is("contact point", 0.2)
                .at(20.0, 0.0, 3.0)
                .goes("speed", Eased, &[(0.1, 0.0), (0.7, 0.2), (1.3, 0.0), (1.6, 0.0), (2.1, 0.25), (2.8, 0.0)]),
        )
        .done()
}

/// A walk of `steps` steps, one every `apart` seconds: each a heel and then the ball of the
/// foot on `material`, left and right a little apart, coming by from the left.
fn walk(material: Material, steps: usize, apart: f32, heel: Material, grams: f64) -> Vec<P> {
    let mut heels = floor("heels", material).striker(heel, grams, 12.0).is("strike point", 0.3);
    let mut soles =
        floor("soles", material).striker(Material::Rubber, grams * 1.5, 30.0).is("strike point", 0.42).follows(0.5);
    for step in 0..steps {
        let at = 0.1 + step as f32 * apart;
        let harder = if step % 2 == 0 { 1.0 } else { 0.9 };
        let side = -50.0 + 100.0 * step as f32 / (steps - 1).max(1) as f32;
        heels = heels.sets(at - 0.01, "direction", side, Held).hit(at, 1.4 * harder, 0.0);
        soles = soles.sets(at - 0.01, "direction", side, Held).hit(at + 0.09, 0.8 * harder, -5.0);
    }
    vec![heels.at(-50.0, -28.0, 2.5), soles.at(-50.0, -28.0, 2.5)]
}

fn footsteps_on_wood() -> SoundScript {
    S::once(5.0).all(walk(Material::Oak, 8, 0.55, Material::Oak, 400.0)).done()
}

fn footsteps_on_concrete() -> SoundScript {
    S::once(5.0).all(walk(Material::Concrete, 8, 0.55, Material::Plastic, 300.0)).done()
}

fn footsteps_on_gravel() -> SoundScript {
    // Each step is stones turning under the foot: a burst of small blows, and a few after.
    let mut stones = P::new("stones", Kind::Crackling)
        .body(Shape::Plate, Material::Brick, 60.0, 40.0)
        .striker(Material::Brick, 8.0, 2.0)
        .held(120.0)
        .knock(0.6)
        .follows(0.6)
        .is("rate", 0.0)
        .is("minimum speed", 0.1)
        .is("maximum speed", 2.5)
        .at(-50.0, -35.0, 2.5);
    for step in 0..8 {
        let at = 0.1 + step as f32 * 0.6;
        let side = -50.0 + 100.0 * step as f32 / 7.0;
        stones = stones
            .sets(at - 0.01, "direction", side, Held)
            .sets(at, "rate", 500.0, Ratio)
            .sets(at + 0.16, "rate", 60.0, Ratio)
            .sets(at + 0.3, "rate", 3.0, Held)
            .sets(at + 0.31, "rate", 0.0, Held);
    }
    S::once(5.5).place(OPEN).with(stones).done()
}

fn ball_bouncing() -> SoundScript {
    // A steel ball 16 mm across let fall 30 cm onto an oak board.
    S::once(3.0)
        .with(
            P::new("ball", Kind::Dropped)
                .body(Shape::Plate, Material::Oak, 40.0, 18.0)
                .striker(Material::Steel, 16.8, 8.0)
                .held(6.0)
                .modes(32)
                .is("height", 0.3)
                .is("bounce", 0.55)
                .at(20.0, -25.0, 1.5)
                .fires(0.0),
        )
        .done()
}

fn ping_pong_ball() -> SoundScript {
    // A celluloid shell 40 mm across on a table.
    S::once(4.0)
        .with(
            P::new("ball", Kind::Dropped)
                .body(Shape::Shell, Material::Plastic, 4.0, 0.4)
                .striker(Material::Oak, 2.7, 4.0)
                .knock(0.5)
                .is("height", 0.4)
                .is("bounce", 0.88)
                .at(-10.0, -25.0, 1.5)
                .fires(0.0),
        )
        .with(
            P::new("table", Kind::Dropped)
                .body(Shape::Plate, Material::Oak, 150.0, 20.0)
                .striker(Material::Plastic, 2.7, 4.0)
                .held(10.0)
                .is("height", 0.4)
                .is("bounce", 0.88)
                .at(-10.0, -27.0, 1.5)
                .level(-8.0)
                .fires(0.0),
        )
        .done()
}

fn coin() -> SoundScript {
    // A coin 24 mm across spun down onto a table: it lands, tumbles, and rattles to rest.
    S::once(3.0)
        .with(
            P::new("coin", Kind::Dropped)
                .body(Shape::Plate, Material::Brass, 2.4, 1.8)
                .striker(Material::Oak, 6.0, 0.6)
                .knock(1.0)
                .modes(8)
                .is("height", 0.25)
                .is("bounce", 0.7)
                .is("tumble", 0.9)
                .is("length", 2.4)
                .at(15.0, -30.0, 1.0)
                .fires(0.0),
        )
        .with(
            P::new("rattle", Kind::Ticking)
                .body(Shape::Plate, Material::Brass, 2.4, 1.8)
                .striker(Material::Oak, 6.0, 0.6)
                .knock(1.0)
                .modes(8)
                .is("rate", 0.0)
                .is("speed", 0.3)
                .is("variation", 0.2)
                .at(15.0, -30.0, 1.0)
                .level(-8.0)
                .goes("rate", Ratio, &[(1.3, 12.0), (2.3, 110.0)])
                .goes("speed", Ratio, &[(1.3, 0.3), (2.3, 0.03)])
                .sets(2.31, "rate", 0.0, Held),
        )
        .done()
}

fn casing_dropped() -> SoundScript {
    S::once(3.0).with(casing("casing").at(-30.0, -40.0, 1.8).is("height", 1.0).fires(0.0)).done()
}

fn glass_breaking() -> SoundScript {
    // A pane struck through: the blow, the pane giving way in pieces, and the pieces landing.
    S::once(3.5)
        .with(
            P::new("pane", Kind::Struck)
                .body(Shape::Plate, Material::Glass, 60.0, 3.0)
                .striker(Material::Steel, 200.0, 5.0)
                .held(20.0)
                .modes(32)
                .at(-15.0, 5.0, 2.5)
                .hit(0.1, 6.0, 2.0),
        )
        .with(
            P::new("cracking", Kind::Crackling)
                .body(Shape::Plate, Material::Glass, 12.0, 3.0)
                .striker(Material::Glass, 15.0, 0.5)
                .held(30.0)
                .knock(0.5)
                .is("rate", 0.0)
                .is("minimum speed", 0.5)
                .is("maximum speed", 10.0)
                .at(-15.0, 0.0, 2.5)
                .goes("rate", Ratio, &[(0.1, 900.0), (0.25, 150.0), (0.5, 4.0)])
                .sets(0.51, "rate", 0.0, Held),
        )
        .with(
            P::new("pieces", Kind::Crackling)
                .body(Shape::Plate, Material::Glass, 5.0, 3.0)
                .striker(Material::Concrete, 10.0, 0.5)
                .held(15.0)
                .knock(1.0)
                .seed(3)
                .is("rate", 0.0)
                .is("minimum speed", 0.3)
                .is("maximum speed", 5.0)
                .is("size spread", 1.3)
                .at(-10.0, -28.0, 2.5)
                .level(-3.0)
                .goes("rate", Ratio, &[(0.5, 2.0), (0.62, 160.0), (1.0, 40.0), (2.2, 2.0)])
                .sets(2.21, "rate", 0.0, Held),
        )
        .with(
            P::new("large piece", Kind::Dropped)
                .body(Shape::Plate, Material::Glass, 14.0, 3.0)
                .striker(Material::Concrete, 40.0, 1.0)
                .knock(1.0)
                .is("height", 1.1)
                .is("bounce", 0.3)
                .is("tumble", 1.0)
                .is("length", 14.0)
                .at(-20.0, -28.0, 2.5)
                .level(-4.0)
                .fires(0.12),
        )
        .done()
}

fn bell() -> SoundScript {
    // A brass bell 20 cm across, hanging free, struck by its clapper.
    S::once(8.0)
        .with(
            P::new("bell", Kind::Struck)
                .body(Shape::Bowl, Material::Brass, 20.0, 6.0)
                .striker(Material::Steel, 150.0, 8.0)
                .beating(0.4)
                .modes(12)
                .is("strike point", 0.1)
                .at(0.0, 20.0, 2.2)
                .hit(0.05, 2.0, 0.0),
        )
        .done()
}

fn gong() -> SoundScript {
    // A sheet of brass 70 cm across and a felt beater.
    S::once(10.0)
        .with(
            P::new("gong", Kind::Struck)
                .body(Shape::Plate, Material::Brass, 70.0, 2.0)
                .striker(Material::Felt, 250.0, 30.0)
                .ring(2.0)
                .modes(32)
                .is("strike point", 0.45)
                .at(0.0, 0.0, 2.5)
                .hit(0.05, 3.0, 0.0),
        )
        .done()
}

fn wind_chimes() -> SoundScript {
    // Five aluminium tubes and a wooden clapper in a breeze.
    let lengths = [34.0, 31.0, 28.5, 25.5, 23.0];
    let mut script = S::held(10.0).place(OPEN);
    for (k, length) in lengths.into_iter().enumerate() {
        script = script.with(
            P::new(&format!("tube {}", k + 1), Kind::Crackling)
                .body(Shape::Rod, Material::Aluminium, length, 12.0)
                .striker(Material::Oak, 25.0, 6.0)
                .modes(6)
                .follows(0.8)
                .seed(k as u64 + 1)
                .is("rate", 0.5)
                .is("minimum speed", 0.1)
                .is("maximum speed", 1.2)
                .is("size spread", 0.6)
                .at(-20.0 + 10.0 * k as f32, 25.0, 2.5),
        );
    }
    script.done()
}

fn anvil() -> SoundScript {
    // A hammer on an anvil: three blows, and the hammer's own small bounces after each.
    let mut hammer = P::new("hammer", Kind::Dropped)
        .body(Shape::Bar, Material::Steel, 55.0, 110.0)
        .striker(Material::Steel, 900.0, 6.0)
        .held(4.0)
        .modes(12)
        .is("bounce", 0.5)
        .at(10.0, -15.0, 2.2);
    for (at, height) in [(0.0, 0.35), (0.75, 0.3), (1.5, 0.4)] {
        hammer = hammer.sets(at, "height", height, Held).fires(at + 0.01);
    }
    S::once(4.0).with(hammer).done()
}

fn marble_rolling() -> SoundScript {
    // A glass marble rolled along an oak board from the left to the right, slowing.
    S::once(5.0)
        .with(
            P::new("marble", Kind::Rolling)
                .body(Shape::Plate, Material::Oak, 90.0, 18.0)
                .striker(Material::Glass, 5.4, 8.0)
                .held(6.0)
                .modes(32)
                .is("speed", 0.0)
                .is("patchy", 0.5)
                .at(-50.0, -20.0, 1.6)
                .goes("speed", Eased, &[(0.0, 0.0), (0.2, 1.2), (4.5, 0.0)])
                .goes("direction", Straight, &[(0.0, -50.0), (4.5, 50.0)])
                .goes("contact point", Straight, &[(0.0, 0.1), (4.5, 0.9)]),
        )
        .done()
}

fn bowling() -> SoundScript {
    // A ball of seven kilograms set down on the lane, rolled its eighteen metres, and into
    // the pins.
    let mut pins = P::new("pins", Kind::Crackling)
        .body(Shape::Rod, Material::Oak, 38.0, 60.0)
        .striker(Material::Oak, 1500.0, 20.0)
        .held(10.0)
        .knock(0.6)
        .is("rate", 0.0)
        .is("minimum speed", 0.8)
        .is("maximum speed", 7.0)
        .is("size spread", 0.7)
        .at(15.0, -4.0, 18.0);
    pins = pins.goes("rate", Ratio, &[(3.0, 90.0), (3.25, 25.0), (4.2, 1.5)]).sets(4.21, "rate", 0.0, Held);
    S::once(5.0)
        .place(OPEN)
        .ground(Material::Oak)
        .with(
            P::new("set down", Kind::Struck)
                .body(Shape::Plate, Material::Oak, 300.0, 60.0)
                .striker(Material::Plastic, 7000.0, 108.0)
                .held(20.0)
                .modes(32)
                .at(-10.0, -30.0, 2.0)
                .hit(0.1, 1.0, 0.0),
        )
        .with(
            P::new("ball", Kind::Rolling)
                .body(Shape::Plate, Material::Oak, 300.0, 60.0)
                .striker(Material::Plastic, 7000.0, 108.0)
                .held(20.0)
                .modes(32)
                .is("speed", 0.0)
                .is("lumps", 0.05)
                .at(-10.0, -30.0, 2.0)
                .level(-4.0)
                .goes("speed", Straight, &[(0.1, 6.5), (3.0, 6.0)])
                .sets(3.01, "speed", 0.0, Held)
                .goes("distance", Straight, &[(0.1, 2.0), (3.0, 18.0)])
                .goes("elevation", Ratio, &[(0.1, -30.0), (1.0, -8.0), (3.0, -4.0)])
                .goes("direction", Straight, &[(0.1, -10.0), (3.0, 12.0)])
                .goes("contact point", Straight, &[(0.1, 0.05), (3.0, 0.95)]),
        )
        .with(pins)
        .done()
}

fn dripping_tap() -> SoundScript {
    // A drip every 0.7 s into a full sink: a bubble of a few millimetres and a small one after.
    let mut drips = P::new("drips", Kind::Liquid).is("rate", 0.0).is("rise", 0.8).is("depth", 0.3).at(15.0, -30.0, 1.2);
    for drip in 0..4 {
        let at = 0.1 + drip as f32 * 0.7;
        drips =
            drips.sets(at - 0.01, "bubble", 2.8, Held).fires(at).sets(at + 0.02, "bubble", 1.2, Held).fires(at + 0.03);
    }
    let mut script = S::held(2.8).with(drips);
    script.kit.ends = 0;
    script.done()
}

fn stream() -> SoundScript {
    let water = |name: &str, rate: f32, least: f32, most: f32, seed: u64| {
        P::new(name, Kind::Liquid)
            .is("rate", rate)
            .is("smallest bubble", least)
            .is("largest bubble", most)
            .is("size spread", 2.0)
            .is("rise", 0.4)
            .is("depth", 0.8)
            .seed(seed)
    };
    S::held(8.0)
        .place(OPEN)
        .with(water("near", 500.0, 0.3, 7.0, 12).at(-30.0, -30.0, 2.0))
        .with(water("far", 700.0, 0.3, 5.0, 13).at(40.0, -15.0, 5.0).level(-3.0))
        .with(water("pool", 30.0, 3.0, 14.0, 14).is("rise", 0.1).at(5.0, -30.0, 3.0).level(-4.0))
        .done()
}

fn pouring() -> SoundScript {
    // Water poured into a glass: the bubbles larger as the stream thickens, and the note of
    // the air left in the glass rising as it fills, a tube shut at its bottom, a quarter wave
    // of what is left of its 12 cm.
    S::once(6.0)
        .with(
            P::new("water", Kind::Liquid)
                .is("rate", 0.0)
                .is("smallest bubble", 0.4)
                .is("largest bubble", 5.0)
                .is("depth", 0.7)
                .at(0.0, -25.0, 0.8)
                .goes("rate", Eased, &[(0.1, 0.0), (0.5, 600.0), (4.8, 800.0), (5.2, 30.0), (5.6, 0.0)])
                .goes("largest bubble", Straight, &[(0.1, 3.0), (2.0, 7.0), (5.0, 4.0)]),
        )
        .with(
            // 0.2 * speed / size is the note: 700 Hz empty to 2.8 kHz nearly full.
            shut("glass", 35.0, 10.0)
                .is("tone", 0.8)
                .is("gusts", 0.4)
                .is("gust rate", 14.0)
                .is("loudness growth", 0.0)
                .at(0.0, -22.0, 0.8)
                .level(-12.0)
                .goes("speed", Ratio, &[(0.3, 35.0), (5.0, 140.0)])
                .sets(5.3, "speed", 0.0, Held),
        )
        .done()
}

fn rain() -> SoundScript {
    // Rain on wet ground and in puddles, all round.
    let drops = |name: &str, rate: f32, seed: u64| {
        P::new(name, Kind::Liquid)
            .is("rate", rate)
            .is("smallest bubble", 0.15)
            .is("largest bubble", 1.6)
            .is("size spread", 2.2)
            .is("rise", 0.2)
            .is("depth", 1.0)
            .seed(seed)
    };
    S::held(8.0)
        .place(OPEN)
        .with(drops("left", 2500.0, 1).at(-70.0, -20.0, 4.0))
        .with(drops("right", 2500.0, 2).at(70.0, -20.0, 4.0))
        .with(drops("behind", 2000.0, 3).at(180.0, -15.0, 6.0))
        .with(
            drops("puddle", 25.0, 4)
                .is("smallest bubble", 1.5)
                .is("largest bubble", 5.0)
                .is("rise", 0.7)
                .at(15.0, -40.0, 1.5)
                .level(-4.0),
        )
        .done()
}

fn rain_on_a_roof() -> SoundScript {
    // Rain on a sheet of corrugated steel overhead, and running off it.
    S::held(8.0)
        .with(
            P::new("roof", Kind::Crackling)
                .body(Shape::Plate, Material::Steel, 200.0, 0.6)
                .striker(Material::Rubber, 0.05, 1.5)
                .held(20.0)
                .modes(32)
                .follows(0.7)
                .is("rate", 900.0)
                .is("minimum speed", 3.0)
                .is("maximum speed", 9.0)
                .is("size spread", 1.5)
                .at(0.0, 60.0, 1.8),
        )
        .with(
            P::new("gutter", Kind::Liquid)
                .is("rate", 300.0)
                .is("smallest bubble", 0.5)
                .is("largest bubble", 6.0)
                .at(60.0, -10.0, 2.4)
                .level(-8.0),
        )
        .done()
}

fn boiling() -> SoundScript {
    S::held(6.0)
        .with(
            P::new("bubbles", Kind::Liquid)
                .is("rate", 350.0)
                .is("smallest bubble", 2.0)
                .is("largest bubble", 18.0)
                .is("size spread", 1.2)
                .is("rise", 0.15)
                .is("depth", 0.9)
                .at(0.0, -30.0, 1.0),
        )
        .with(
            P::new("pan", Kind::Crackling)
                .body(Shape::Bowl, Material::Steel, 24.0, 1.0)
                .striker(Material::Rubber, 2.0, 5.0)
                .held(60.0)
                .is("rate", 40.0)
                .is("maximum speed", 0.6)
                .at(0.0, -30.0, 1.0)
                .level(-12.0),
        )
        .with(sizzle("steam", -14.0).is("opening size", 3.0).is("gusts", 0.4).at(0.0, -20.0, 1.0))
        .done()
}

fn underwater() -> SoundScript {
    // Air let go below: large bubbles, slowly, their pitch hardly rising, and small ones after.
    S::held(6.0)
        .with(
            P::new("large", Kind::Liquid)
                .is("rate", 9.0)
                .is("smallest bubble", 6.0)
                .is("largest bubble", 40.0)
                .is("size spread", 1.0)
                .is("rise", 0.05)
                .is("depth", 0.6)
                .at(-10.0, -30.0, 1.5),
        )
        .with(
            P::new("small", Kind::Liquid)
                .is("rate", 120.0)
                .is("smallest bubble", 0.8)
                .is("largest bubble", 6.0)
                .is("rise", 0.1)
                .seed(2)
                .at(15.0, -20.0, 2.0)
                .level(-8.0),
        )
        .done()
}

fn frying() -> SoundScript {
    // Water in hot fat: each drop flashes to steam with a snap, thousands a minute, and the
    // steam hisses off.
    S::held(6.0)
        .with(
            P::new("spit", Kind::Liquid)
                .is("rate", 900.0)
                .is("smallest bubble", 0.08)
                .is("largest bubble", 0.6)
                .is("size spread", 1.6)
                .is("rise", 0.0)
                .is("depth", 1.0)
                .at(0.0, -30.0, 1.0),
        )
        .with(sizzle("steam", -8.0).is("gust rate", 4.0).is("gusts", 0.5).at(0.0, -28.0, 1.0))
        .with(
            P::new("pops", Kind::Blast)
                .is("duration", 0.15)
                .at(5.0, -30.0, 1.0)
                .level(-14.0)
                .all_fire(&scattered(0.0, 5.9, 40, 9)),
        )
        .done()
}

fn singing_bowl() -> SoundScript {
    // A brass bowl struck softly with felt, and then rubbed round its rim until it sings.
    S::once(9.0)
        .with(
            P::new("bowl", Kind::Rubbing)
                .body(Shape::Bowl, Material::Brass, 16.0, 2.0)
                .beating(0.25)
                .modes(8)
                .is("speed", 0.0)
                .is("press", 10.0)
                .is("stiffness", 0.0)
                .is("grip", 0.5)
                .is("slip range", 0.25)
                .is("contact point", 0.11)
                .at(0.0, -20.0, 1.2)
                .goes("speed", Held, &[(2.5, 0.15), (7.0, 0.0)]),
        )
        .with(
            P::new("mallet", Kind::Struck)
                .body(Shape::Bowl, Material::Brass, 16.0, 2.0)
                .striker(Material::Felt, 40.0, 12.0)
                .beating(0.25)
                .modes(8)
                .is("strike point", 0.11)
                .at(0.0, -20.0, 1.2)
                .hit(0.2, 1.5, 0.0),
        )
        .done()
}

fn wine_glass() -> SoundScript {
    // A wet finger round the rim of a glass.
    S::once(6.0)
        .with(
            P::new("glass", Kind::Rubbing)
                .body(Shape::Bowl, Material::Glass, 8.0, 1.0)
                .beating(0.15)
                .modes(6)
                .is("speed", 0.0)
                .is("press", 3.0)
                .is("stiffness", 0.0)
                .is("grip", 0.6)
                .is("slip range", 0.25)
                .is("contact point", 0.1)
                .at(0.0, -10.0, 0.8)
                .goes("speed", Eased, &[(0.2, 0.0), (0.8, 0.12), (4.5, 0.12), (5.0, 0.0)]),
        )
        .done()
}

fn creaking_floorboard() -> SoundScript {
    // A board on its nail, stepped on and off.
    S::once(3.0)
        .with(
            P::new("board", Kind::Rubbing)
                .body(Shape::Plate, Material::Oak, 180.0, 22.0)
                .held(15.0)
                .modes(32)
                .is("speed", 0.0)
                .is("press", 120.0)
                .is("stiffness", 150_000.0)
                .is("mass", 40.0)
                .is("contact point", 0.2)
                .at(10.0, -40.0, 1.8)
                .goes("speed", Eased, &[(0.1, 0.0), (0.5, 0.02), (1.0, 0.0), (1.6, 0.0), (1.9, 0.035), (2.3, 0.0)]),
        )
        .with(
            floor("step", Material::Oak)
                .striker(Material::Rubber, 600.0, 30.0)
                .at(10.0, -40.0, 1.8)
                .hit(0.08, 0.6, -8.0),
        )
        .done()
}

fn geiger_counter() -> SoundScript {
    // Each count a click of a small speaker's cone, at random, more as it nears.
    S::once(8.0)
        .with(
            P::new("clicks", Kind::Crackling)
                .body(Shape::Shell, Material::Plastic, 4.0, 0.3)
                .striker(Material::Steel, 0.3, 0.5)
                .held(300.0)
                .follows(0.0)
                .is("minimum speed", 1.0)
                .is("maximum speed", 1.0)
                .at(0.0, -10.0, 0.6)
                .goes("rate", Ratio, &[(0.0, 2.0), (4.0, 120.0), (5.0, 120.0), (8.0, 3.0)]),
        )
        .done()
}

fn sparks() -> SoundScript {
    // A loose wire arcing: each spark a blast a tenth of a millisecond long, in bursts, with
    // the hum between.
    let bursts: Vec<f32> = [0.2, 1.1, 1.5, 2.6, 3.3]
        .into_iter()
        .enumerate()
        .flat_map(|(k, from)| crackles(from, 0.35, 14, 20 + k as u64))
        .collect();
    S::once(4.0)
        .with(P::new("sparks", Kind::Blast).is("duration", 0.1).at(-20.0, 10.0, 1.5).level(2.0).all_fire(&bursts))
        .with(
            P::new("hum", Kind::Motor)
                .body(Shape::Box, Material::Steel, 30.0, 2.0)
                .held(30.0)
                .poles(2)
                .is("rotation speed", 50.0)
                .is("variation", 0.6)
                .is("off centre", 0.0)
                .is("rub", 0.5)
                .at(-20.0, 10.0, 1.6)
                .level(-14.0),
        )
        .done()
}

fn typewriter() -> SoundScript {
    // Keys, each a type bar on the platen through paper; the bell; and the carriage sent back.
    let keys = [0.1, 0.27, 0.41, 0.6, 0.72, 0.9, 1.21, 1.34, 1.5, 1.63, 1.86, 2.0, 2.13, 2.3];
    let mut bars = P::new("type bars", Kind::Struck)
        .body(Shape::Tube, Material::Rubber, 4.0, 6.0)
        .striker(Material::Steel, 12.0, 1.5)
        .held(80.0)
        .knock(0.8)
        .at(0.0, -20.0, 0.8);
    let mut frame = P::new("frame", Kind::Struck)
        .body(Shape::Box, Material::Steel, 35.0, 1.5)
        .striker(Material::Steel, 12.0, 1.5)
        .held(40.0)
        .at(0.0, -22.0, 0.8);
    for (k, at) in keys.into_iter().enumerate() {
        let hard = 2.0 + 0.6 * ((k * 7) % 5) as f32 / 4.0;
        bars = bars.hit(at, hard, 0.0);
        frame = frame.hit(at + 0.012, hard * 0.5, -8.0);
    }
    S::once(4.5)
        .with(bars)
        .with(frame)
        .with(
            P::new("bell", Kind::Struck)
                .body(Shape::Bowl, Material::Steel, 4.0, 1.0)
                .striker(Material::Steel, 2.0, 1.0)
                .modes(6)
                .at(20.0, -15.0, 0.8)
                .hit(2.45, 1.0, -8.0),
        )
        .with(
            P::new("carriage", Kind::Ticking)
                .body(Shape::Box, Material::Steel, 35.0, 1.5)
                .striker(Material::Steel, 4.0, 0.8)
                .held(40.0)
                .seed(2)
                .is("rate", 0.0)
                .is("speed", 0.8)
                .is("variation", 0.2)
                .at(0.0, -20.0, 0.8)
                .level(-6.0)
                .goes("rate", Eased, &[(2.8, 20.0), (3.1, 90.0), (3.5, 60.0)])
                .sets(3.51, "rate", 0.0, Held)
                .goes("direction", Straight, &[(2.8, 25.0), (3.5, -25.0)]),
        )
        .with(
            P::new("stop", Kind::Struck)
                .body(Shape::Box, Material::Steel, 35.0, 1.5)
                .striker(Material::Steel, 900.0, 6.0)
                .held(40.0)
                .at(-25.0, -20.0, 0.8)
                .hit(3.53, 0.8, 0.0),
        )
        .done()
}

fn sword() -> SoundScript {
    // Drawn, steel along the scabbard's throat until it sings; and two blades met.
    let blade = |name: &str, kind: Kind| P::new(name, kind).body(Shape::Bar, Material::Steel, 85.0, 5.0).modes(20);
    S::once(5.0)
        .with(
            blade("drawn", Kind::Rolling)
                .striker(Material::Brass, 60.0, 0.6)
                .is("speed", 0.0)
                .is("slip", 1.0)
                .is("press", 8.0)
                .at(-20.0, -10.0, 1.5)
                .level(-4.0)
                .goes("speed", Eased, &[(0.1, 0.0), (0.4, 2.2), (0.75, 2.8)])
                .sets(0.76, "speed", 0.0, Held)
                .goes("contact point", Straight, &[(0.1, 0.05), (0.75, 0.98)]),
        )
        .with(
            blade("clash", Kind::Struck)
                .striker(Material::Steel, 1100.0, 0.4)
                .held(3.0)
                .at(10.0, 0.0, 2.0)
                .sets(2.0, "strike point", 0.7, Held)
                .hit(2.0, 6.0, 0.0)
                .sets(2.6, "strike point", 0.55, Held)
                .hit(2.62, 4.0, -3.0)
                .sets(3.0, "strike point", 0.8, Held)
                .hit(3.05, 7.0, 1.0),
        )
        .with(
            blade("slide", Kind::Rolling)
                .striker(Material::Steel, 1100.0, 0.4)
                .held(3.0)
                .seed(2)
                .is("speed", 0.0)
                .is("slip", 1.0)
                .is("press", 4.0)
                .at(10.0, 0.0, 2.0)
                .level(-6.0)
                .goes("speed", Eased, &[(3.06, 3.0), (3.5, 0.5)])
                .sets(3.51, "speed", 0.0, Held)
                .goes("contact point", Straight, &[(3.06, 0.8), (3.5, 0.3)]),
        )
        .done()
}

fn hammering() -> SoundScript {
    // A nail driven into a plank on a bench: each blow lower as the nail goes in and the
    // plank takes more of it.
    let mut nail = P::new("nail", Kind::Struck)
        .body(Shape::Rod, Material::Steel, 7.0, 3.0)
        .striker(Material::Steel, 450.0, 8.0)
        .at(-10.0, -25.0, 1.5);
    let mut plank = P::new("plank", Kind::Struck)
        .body(Shape::Plate, Material::Oak, 100.0, 30.0)
        .striker(Material::Steel, 450.0, 8.0)
        .held(20.0)
        .modes(32)
        .at(-10.0, -27.0, 1.5);
    for blow in 0..6 {
        let at = 0.1 + blow as f32 * 0.42;
        let driven = blow as f32 / 5.0;
        nail = nail.hit(at, 4.0, -6.0 * driven);
        plank = plank.hit(at + 0.001, 4.0, -6.0 + 6.0 * driven);
    }
    nail.0.held = 30.0;
    S::once(3.5).with(nail).with(plank).done()
}

fn sawing() -> SoundScript {
    // A hand saw through a plank: each tooth a small blow, the stroke away cutting and the
    // stroke back not.
    let mut teeth = P::new("teeth", Kind::Ticking)
        .body(Shape::Plate, Material::Oak, 100.0, 25.0)
        .striker(Material::Steel, 2.0, 0.3)
        .held(25.0)
        .modes(32)
        .is("rate", 0.0)
        .is("speed", 1.0)
        .is("variation", 0.5)
        .at(-10.0, -25.0, 1.5);
    let mut blade = P::new("blade", Kind::Rolling)
        .body(Shape::Plate, Material::Steel, 55.0, 1.0)
        .striker(Material::Oak, 300.0, 1.0)
        .held(15.0)
        .is("speed", 0.0)
        .is("slip", 1.0)
        .at(-10.0, -22.0, 1.5)
        .level(-6.0);
    for stroke in 0..5 {
        let at = 0.1 + stroke as f32 * 0.8;
        teeth = teeth
            .goes("rate", Eased, &[(at, 20.0), (at + 0.2, 450.0), (at + 0.4, 20.0)])
            .sets(at + 0.41, "rate", 0.0, Held)
            .goes("rate", Eased, &[(at + 0.45, 20.0), (at + 0.6, 330.0), (at + 0.75, 20.0)])
            .sets(at + 0.76, "rate", 0.0, Held)
            .sets(at, "level", 0.0, Held)
            .sets(at + 0.45, "level", -9.0, Held);
        blade = blade.goes(
            "speed",
            Eased,
            &[(at, 0.0), (at + 0.2, 0.9), (at + 0.4, 0.0), (at + 0.45, 0.0), (at + 0.6, 0.7), (at + 0.75, 0.0)],
        );
    }
    S::once(4.5).with(teeth).with(blade).done()
}

fn knock_at_the_door() -> SoundScript {
    let mut door = P::new("door", Kind::Struck)
        .body(Shape::Plate, Material::Oak, 200.0, 40.0)
        .striker(Material::Oak, 400.0, 8.0)
        .held(15.0)
        .modes(32)
        .is("strike point", 0.4)
        .at(0.0, 0.0, 2.5);
    for (at, speed) in [(0.1, 1.6), (0.32, 1.9), (0.54, 1.7)] {
        door = door.hit(at, speed, 0.0);
    }
    S::once(2.0).with(door).done()
}

/// Every blueprint: what it is called, and what makes it. The first is none, which leaves a
/// script as it is.
const BLUEPRINTS: &[(&str, fn() -> SoundScript)] = &[
    ("none", SoundScript::new),
    // Fire.
    ("campfire", campfire),
    ("fireplace", fireplace),
    ("torch", torch),
    ("blowtorch", blowtorch),
    ("match", match_struck),
    // Air.
    ("steam hiss", steam_hiss),
    ("air puff", air_puff),
    ("pneumatic valve", pneumatic_valve),
    ("air brake", air_brake),
    ("spray can", spray_can),
    ("tyre deflating", tyre_deflating),
    ("steam locomotive", steam_locomotive),
    ("kettle", kettle),
    ("wind in wires", wind_in_wires),
    ("gale", gale),
    // Blasts.
    ("firecracker", firecracker),
    ("grenade", grenade),
    ("explosion", explosion),
    ("firework", firework),
    ("thunder", thunder),
    ("balloon pop", balloon_pop),
    ("whip crack", whip_crack),
    ("cork pop", cork_pop),
    ("sparks", sparks),
    // Guns.
    ("pistol", pistol),
    ("rifle", rifle),
    ("shotgun", shotgun),
    ("machine gun", machine_gun),
    // Engines.
    ("car idling", car_idle),
    ("car starting", car_start),
    ("car passing", car_passing),
    ("race car", race_car),
    ("muscle car", muscle_car),
    ("motorcycle", motorcycle),
    ("lorry", lorry),
    ("tractor", tractor),
    ("lawnmower", lawnmower),
    ("chainsaw", chainsaw),
    ("outboard motor", outboard),
    ("propeller plane", propeller_plane),
    ("helicopter", helicopter),
    ("jet engine", jet_engine),
    // Electric machines.
    ("drill", drill),
    ("electric fan", electric_fan),
    ("vacuum cleaner", vacuum_cleaner),
    ("hair dryer", hair_dryer),
    ("blender", blender),
    ("transformer hum", transformer_hum),
    ("servo", servo),
    ("dentist's drill", dentists_drill),
    // Mechanisms.
    ("clock", clock),
    ("ratchet", ratchet),
    ("wind-up toy", wind_up_toy),
    ("typewriter", typewriter),
    ("geiger counter", geiger_counter),
    // Doors, floors, and tools.
    ("door", door),
    ("knock at the door", knock_at_the_door),
    ("squeaky hinge", squeaky_hinge),
    ("creaking floorboard", creaking_floorboard),
    ("footsteps on wood", footsteps_on_wood),
    ("footsteps on concrete", footsteps_on_concrete),
    ("footsteps on gravel", footsteps_on_gravel),
    ("hammering", hammering),
    ("sawing", sawing),
    // Things struck, dropped, and rolled.
    ("ball bouncing", ball_bouncing),
    ("ping-pong ball", ping_pong_ball),
    ("coin", coin),
    ("casing", casing_dropped),
    ("glass breaking", glass_breaking),
    ("bell", bell),
    ("gong", gong),
    ("wind chimes", wind_chimes),
    ("anvil", anvil),
    ("sword", sword),
    ("marble rolling", marble_rolling),
    ("bowling", bowling),
    // Things rubbed.
    ("singing bowl", singing_bowl),
    ("wine glass", wine_glass),
    // Water.
    ("dripping tap", dripping_tap),
    ("stream", stream),
    ("pouring", pouring),
    ("rain", rain),
    ("rain on a roof", rain_on_a_roof),
    ("boiling", boiling),
    ("frying", frying),
    ("underwater", underwater),
];

/// What every part's level is moved by for each blueprint, in dB, in the order above: found
/// by playing each (testing/examples/blueprints.rs), so that each one's loudest is near the
/// same.
#[rustfmt::skip]
const TRIMS: [f32; BLUEPRINTS.len()] = [
    0.0, 2.0, 0.0, 4.0, 4.0, 4.0, 12.0, 18.0, 18.0, 20.0, 6.0, 14.0,
    28.0, 6.0, 20.0, 12.0, 11.0, 24.0, 24.0, 43.0, 24.0, 4.0, 5.0, 4.0,
    0.0, 7.0, 12.0, 14.0, 15.0, 15.0, 14.0, 21.0, 20.0, 15.0, 10.0, 18.0,
    14.0, 12.0, 9.0, 22.0, 31.0, 31.0, 31.0, 8.0, 7.0, 8.0, 0.0, 5.0,
    11.0, 5.0, 4.0, 16.0, 1.0, 0.0, -2.0, 4.0, 8.0, 12.0, 12.0, 10.0,
    8.0, 8.0, 2.0, -3.0, 5.0, 2.0, 5.0, 6.0, 1.0, -7.0, 8.0, -3.0,
    14.0, 6.0, -7.0, -3.0, 2.0, -2.0, -2.0, 12.0, 2.0, 4.0, 9.0, -4.0,
    3.0, -2.0, 1.0,
];

/// The blueprints' names, as the kit's choice lists them.
pub const NAMES: &[&str] = &{
    let mut names = [""; BLUEPRINTS.len()];
    let mut k = 0;
    while k < BLUEPRINTS.len() {
        names[k] = BLUEPRINTS[k].0;
        k += 1;
    }
    names
};

/// The script blueprint `chosen` writes, which says it was written from it.
pub fn make(chosen: usize) -> SoundScript {
    let chosen = chosen.min(BLUEPRINTS.len() - 1);
    let mut kit = (BLUEPRINTS[chosen].1)();
    kit.blueprint = chosen;
    let trim = TRIMS[chosen];
    for part in &mut kit.parts {
        part.values[LEVEL] += trim;
        for point in &mut part.points {
            if point.sets == Some(LEVEL) {
                point.to += trim;
            }
        }
    }
    kit
}
