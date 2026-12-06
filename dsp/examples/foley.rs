//! Renders the foley parts' sounds (dsp/src/foley) to WAV files, to be listened to and looked
//! at while they are worked on: `cargo run --release -p calmsynth-dsp --example foley -- <folder>
//! [name]`, every sound or the one named. Each is one channel of 32-bit floats at 48 kHz, as
//! loud as it came out.

use calmsynth_dsp::foley::Struck;
use calmsynth_dsp::foley::blow::Striker;
use calmsynth_dsp::foley::body::{Build, Tuning};
use calmsynth_dsp::foley::events::{Bounce, Crackle, Ticks};
use calmsynth_dsp::foley::roll::{Going, Rolling};
use calmsynth_dsp::material::Material;
use calmsynth_dsp::shape::Shape;

const RATE: f64 = 48_000.0;

fn write(folder: &str, name: &str, sound: &[f32]) {
    let bytes = (sound.len() * 4) as u32;
    let mut file = Vec::with_capacity(44 + sound.len() * 4);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + bytes).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&3u16.to_le_bytes());
    file.extend_from_slice(&1u16.to_le_bytes());
    file.extend_from_slice(&(RATE as u32).to_le_bytes());
    file.extend_from_slice(&(RATE as u32 * 4).to_le_bytes());
    file.extend_from_slice(&4u16.to_le_bytes());
    file.extend_from_slice(&32u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&bytes.to_le_bytes());
    for x in sound {
        file.extend_from_slice(&x.to_le_bytes());
    }
    let path = std::path::Path::new(folder).join(format!("{name}.wav"));
    std::fs::write(&path, file).expect("the file could not be written");
    let peak = sound.iter().fold(0.0f32, |p, x| p.max(x.abs()));
    let rms = (sound.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / sound.len() as f64).sqrt();
    println!("{name}: {:.1} s, peak {:.1} dB, rms {:.1} dB", sound.len() as f64 / RATE, 20.0 * peak.log10(), 20.0 * rms.log10());
}

fn ball(material: Material, across: f64) -> Striker {
    let p = material.properties();
    let radius = across / 2.0;
    Striker { mass: 4.0 / 3.0 * std::f64::consts::PI * radius.powi(3) * p.density, radius, material: p }
}

fn samples(seconds: f64) -> usize {
    (seconds * RATE) as usize
}

/// A steel ball 16 mm across let fall 30 cm onto an oak board lying on a table.
fn ball_on_board() -> Vec<f32> {
    let build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.4, thickness: 0.018, modes: 32 };
    let tuning = Tuning { held: 6.0, ..Tuning::default() };
    let mut struck = Struck::new(RATE, &build, &tuning, ball(Material::Steel, 0.016));
    let mut bounce = Bounce::new(RATE, 1);
    bounce.restitution = 0.55;
    bounce.drop(0.3);
    (0..samples(3.0))
        .map(|_| {
            if let Some(hit) = bounce.next() {
                struck.hit(&hit, 1.0);
            }
            struck.hear(0.0)
        })
        .collect()
}

/// The empty casing of a 9 mm round let fall a metre onto concrete: the casing is the body, a
/// brass tube a centimetre across, and what strikes it is the floor, by the casing's own mass
/// on its rim.
fn casing() -> Vec<f32> {
    let build = Build { shape: Shape::Tube, material: Material::Brass, size: 0.0099, thickness: 0.0003, modes: 8 };
    let tuning = Tuning { knock: 1.0, ..Tuning::default() };
    let floor = Striker { mass: 0.004, radius: 0.0005, material: Material::Concrete.properties() };
    let mut struck = Struck::new(RATE, &build, &tuning, floor);
    let mut bounce = Bounce::new(RATE, 4);
    (bounce.restitution, bounce.tumble, bounce.length) = (0.62, 0.5, 0.019);
    bounce.drop(1.0);
    (0..samples(3.0))
        .map(|_| {
            if let Some(hit) = bounce.next() {
                struck.hit(&hit, 1.0);
            }
            struck.hear(0.0)
        })
        .collect()
}

/// A ratchet: a steel pawl falling off each tooth onto the next, in a small steel frame held in
/// the hand, turned faster and then slower.
fn ratchet() -> Vec<f32> {
    let build = Build { shape: Shape::Plate, material: Material::Steel, size: 0.07, thickness: 0.003, modes: 16 };
    let tuning = Tuning { held: 40.0, ..Tuning::default() };
    let pawl = Striker { mass: 0.003, radius: 0.001, material: Material::Steel.properties() };
    let mut struck = Struck::new(RATE, &build, &tuning, pawl);
    let mut ticks = Ticks::new(RATE, 2);
    (ticks.teeth, ticks.eccentric, ticks.uneven, ticks.speed) = (24, 0.15, 0.25, 1.5);
    let total = samples(3.0);
    (0..total)
        .map(|n| {
            let t = n as f64 / total as f64;
            // Up to 45 clicks a second by the middle and down again.
            ticks.pace = 8.0 + 37.0 * (std::f64::consts::PI * t).sin().powi(2);
            if let Some(hit) = ticks.next() {
                struck.hit(&hit, 1.0);
            }
            struck.hear(0.0)
        })
        .collect()
}

/// A clock: a brass escapement in a wooden case, tick and tock, four a second.
fn clock() -> Vec<f32> {
    let build = Build { shape: Shape::Box, material: Material::Oak, size: 0.25, thickness: 0.008, modes: 24 };
    let tuning = Tuning { held: 10.0, ..Tuning::default() };
    let pallet = Striker { mass: 0.002, radius: 0.0008, material: Material::Brass.properties() };
    let mut struck = Struck::new(RATE, &build, &tuning, pallet);
    let mut ticks = Ticks::new(RATE, 3);
    (ticks.pace, ticks.uneven, ticks.alternate, ticks.speed) = (4.0, 0.05, 0.35, 0.4);
    (0..samples(4.0))
        .map(|_| {
            if let Some(hit) = ticks.next() {
                struck.hit(&hit, 1.0);
            }
            struck.hear(0.0)
        })
        .collect()
}

/// A steel ball 4 cm across rolled along an oak board, set going, slowing, and stopping.
fn rolling_ball() -> Vec<f32> {
    let build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
    let tuning = Tuning { held: 6.0, ..Tuning::default() };
    let mut struck = Struck::new(RATE, &build, &tuning, ball(Material::Steel, 0.04));
    let mut rolling = Rolling::new(RATE, 6, &Material::Steel.properties(), &Material::Oak.properties());
    let going = Going { mass: 0.263, radius: 0.02, lumps: 0.15, ..Going::default() };
    let even = struck.evens_rolling(&rolling, &going);
    let total = samples(5.0);
    (0..total)
        .map(|n| {
            if n % 16 == 0 {
                let t = n as f64 / RATE;
                let speed = if t < 0.2 { 1.2 * t / 0.2 } else { (1.2 * (1.0 - (t - 0.2) / 4.3)).max(0.0) };
                rolling.set(&Going { speed, ..going });
            }
            struck.hear(rolling.next() * even)
        })
        .collect()
}

/// Twigs snapping in a fire: small dry sticks, each a little bar of oak, giving way at random.
fn crackling() -> Vec<f32> {
    let build = Build { shape: Shape::Bar, material: Material::Oak, size: 0.06, thickness: 0.004, modes: 10 };
    let tuning = Tuning { held: 30.0, knock: 1.0, ..Tuning::default() };
    let snap = Striker { mass: 0.0005, radius: 0.0005, material: Material::Oak.properties() };
    let mut struck = Struck::new(RATE, &build, &tuning, snap);
    struck.wander = 0.5;
    let mut crackle = Crackle::new(RATE, 8);
    (crackle.density, crackle.least, crackle.most, crackle.exponent) = (14.0, 0.05, 6.0, 1.2);
    (0..samples(5.0))
        .map(|_| {
            if let Some(hit) = crackle.next() {
                struck.hit(&hit, 1.0);
            }
            struck.hear(0.0)
        })
        .collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("a folder to write to");
    let only = args.next();
    let sounds: [(&str, fn() -> Vec<f32>); 6] = [
        ("ball on board", ball_on_board),
        ("casing", casing),
        ("ratchet", ratchet),
        ("clock", clock),
        ("rolling ball", rolling_ball),
        ("crackling", crackling),
    ];
    for (name, make) in sounds {
        if only.as_deref().is_none_or(|wanted| wanted == name) {
            write(&folder, name, &make());
        }
    }
}
