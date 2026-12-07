//! Renders the foley parts' sounds (dsp/src/foley) to WAV files, to be listened to and looked
//! at while they are worked on: `cargo run --release -p calmsynth-dsp --example foley -- <folder>
//! [name]`, every sound or the one named. Each is two channels of 32-bit floats at 48 kHz, as
//! loud as it came out, heard by a pair of microphones in the kit's studio or outside in a wood.

use calmsynth_dsp::air::{Air, Listener, Room, Technique};
use calmsynth_dsp::foley::blast::{Blast, Wave};
use calmsynth_dsp::foley::blow::Striker;
use calmsynth_dsp::foley::body::{BEGINNING, Build, Tuning};
use calmsynth_dsp::foley::events::{Bounce, Crackle, Hit, Ticks};
use calmsynth_dsp::foley::housing::{Housed, Housing};
use calmsynth_dsp::foley::liquid::{Flowing, Liquid};
use calmsynth_dsp::foley::motor::{Motor, Turning};
use calmsynth_dsp::foley::outdoors::{Outdoors, Standing};
use calmsynth_dsp::foley::roll::{Going, Rolling};
use calmsynth_dsp::foley::rub::{Rubbed, Rubbing};
use calmsynth_dsp::foley::scene::{self, Curve, Kind, PartSpec, Place, Point, Scene, SceneSpec};
use calmsynth_dsp::foley::wind::{Blowing, Wind};
use calmsynth_dsp::foley::{Bearings, Chance, EVEN, Struck, towards};
use calmsynth_dsp::material::Material;
use calmsynth_dsp::shape::Shape;

const RATE: f64 = 48_000.0;

fn write(folder: &str, name: &str, sound: &[[f32; 2]]) {
    let bytes = (sound.len() * 8) as u32;
    let mut file = Vec::with_capacity(44 + sound.len() * 8);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + bytes).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16u32.to_le_bytes());
    file.extend_from_slice(&3u16.to_le_bytes());
    file.extend_from_slice(&2u16.to_le_bytes());
    file.extend_from_slice(&(RATE as u32).to_le_bytes());
    file.extend_from_slice(&(RATE as u32 * 8).to_le_bytes());
    file.extend_from_slice(&8u16.to_le_bytes());
    file.extend_from_slice(&32u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&bytes.to_le_bytes());
    for frame in sound {
        file.extend_from_slice(&frame[0].to_le_bytes());
        file.extend_from_slice(&frame[1].to_le_bytes());
    }
    let path = std::path::Path::new(folder).join(format!("{name}.wav"));
    std::fs::write(&path, file).expect("the file could not be written");
    let peak = sound.iter().fold(0.0f32, |p, x| p.max(x[0].abs()).max(x[1].abs()));
    let power = sound.iter().map(|x| f64::from(x[0]).powi(2) + f64::from(x[1]).powi(2)).sum::<f64>();
    let rms = (power / (2 * sound.len()) as f64).sqrt();
    println!(
        "{name}: {:.1} s, peak {:.1} dB, rms {:.1} dB",
        sound.len() as f64 / RATE,
        20.0 * peak.log10(),
        20.0 * rms.log10()
    );
}

/// Where things are heard: the kit's air, a studio or the open, with whatever stands about
/// outside; each thing at a place said from the listener by the compass.
struct Stage {
    air: Air,
    room: Room,
    listener: Listener,
    places: Vec<[f64; 3]>,
    outdoors: Option<Outdoors>,
    count: u64,
}

impl Stage {
    /// The studio: an oak floor under walls and a ceiling of acoustic panels, 5 by 4 by 3
    /// metres, a pair of cardioids a little back from its middle.
    fn studio(things: usize) -> Self {
        let listener = Listener { place: [2.5, 1.2, 1.3], technique: Technique::Ortf, ..Listener::default() };
        Self::new(things, Room::default(), listener, None)
    }

    /// A wood: soft ground, no walls, and trees from 12 m off as far as can be heard.
    fn wood(things: usize) -> Self {
        let mut surfaces = [None; 6];
        surfaces[0] = Some(Material::Carpet);
        let room = Room { size: [30.0, 30.0, 30.0], surfaces };
        let listener = Listener { place: [15.0, 15.0, 1.6], technique: Technique::Ortf, ..Listener::default() };
        let mut outdoors = Outdoors::new(RATE);
        outdoors.set(&Standing { near: 12.0, far: 165.0, density: 600.0, ..Standing::default() }, 0.0, 11);
        Self::new(things, room, listener, Some(outdoors))
    }

    fn new(things: usize, room: Room, listener: Listener, outdoors: Option<Outdoors>) -> Self {
        let mut air = Air::new(RATE, things);
        air.set_room(&room);
        air.set_listener(listener);
        Self { air, room, listener, places: vec![listener.place; things], outdoors, count: 0 }
    }

    /// Puts thing `index` so many degrees round by the compass, so many up, and so many metres
    /// off.
    fn put(&mut self, index: usize, azimuth: f64, elevation: f64, distance: f64) {
        self.places[index] =
            towards(self.listener.place, self.listener.facing, Bearings::Compass, azimuth, elevation, distance);
    }

    /// What the microphones hear this sample, each thing giving what `given` says.
    fn hear(&mut self, given: &[f32]) -> [f32; 2] {
        if self.count % 16 == 0 {
            for (index, place) in self.places.iter().enumerate() {
                self.air.place(index, *place, true, &self.room);
            }
        }
        self.count += 1;
        let mut all = 0.0;
        for (index, x) in given.iter().enumerate() {
            self.air.give(index, *x);
            all += *x;
        }
        let mut heard = self.air.hear();
        if let Some(outdoors) = &mut self.outdoors {
            let back = outdoors.hear(all);
            heard = [heard[0] + back[0], heard[1] + back[1]];
        }
        heard
    }
}

fn ball(material: Material, across: f64) -> Striker {
    let p = material.properties();
    let radius = across / 2.0;
    Striker { mass: 4.0 / 3.0 * std::f64::consts::PI * radius.powi(3) * p.density, radius, material: p }
}

fn samples(seconds: f64) -> usize {
    (seconds * RATE) as usize
}

fn db(db: f64) -> f64 {
    10f64.powf(db / 20.0)
}

/// A steel ball 16 mm across let fall 30 cm onto an oak board lying on a table.
fn ball_on_board() -> Vec<[f32; 2]> {
    let build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.4, thickness: 0.018, modes: 32 };
    let tuning = Tuning { held: 6.0, ..Tuning::default() };
    let mut struck = Struck::new(RATE, &build, &tuning, ball(Material::Steel, 0.016));
    let mut bounce = Bounce::new(RATE, 1);
    bounce.restitution = 0.55;
    bounce.drop(0.3);
    let mut stage = Stage::studio(1);
    stage.put(0, 20.0, -25.0, 1.5);
    (0..samples(3.0))
        .map(|_| {
            if let Some(hit) = bounce.next() {
                struck.hit(&hit, 1.0);
            }
            stage.hear(&[struck.hear(0.0)])
        })
        .collect()
}

/// The casing of a 9 mm round: a brass tube a centimetre across, struck by the floor with its
/// own mass on its rim.
fn casing_struck() -> (Struck, Bounce) {
    let build = Build { shape: Shape::Tube, material: Material::Brass, size: 0.0099, thickness: 0.0003, modes: 8 };
    let tuning = Tuning { knock: 1.0, flaw: 0.6, ..Tuning::default() };
    let floor = Striker { mass: 0.004, radius: 0.0005, material: Material::Concrete.properties() };
    let struck = Struck::new(RATE, &build, &tuning, floor);
    let mut bounce = Bounce::new(RATE, 4);
    (bounce.restitution, bounce.tumble, bounce.length) = (0.62, 0.5, 0.019);
    (struck, bounce)
}

/// The empty casing of a 9 mm round let fall a metre onto concrete.
fn casing() -> Vec<[f32; 2]> {
    let (mut struck, mut bounce) = casing_struck();
    bounce.drop(1.0);
    let mut stage = Stage::studio(1);
    stage.put(0, -30.0, -40.0, 1.8);
    (0..samples(3.0))
        .map(|_| {
            if let Some(hit) = bounce.next() {
                struck.hit(&hit, 1.0);
            }
            stage.hear(&[struck.hear(0.0)])
        })
        .collect()
}

/// A ratchet: a steel pawl falling off each tooth onto the next, in a small steel frame held in
/// the hand, turned faster and then slower.
fn ratchet() -> Vec<[f32; 2]> {
    let build = Build { shape: Shape::Plate, material: Material::Steel, size: 0.07, thickness: 0.003, modes: 16 };
    let tuning = Tuning { held: 40.0, level: -6.0, ..Tuning::default() };
    let pawl = Striker { mass: 0.003, radius: 0.001, material: Material::Steel.properties() };
    let mut struck = Struck::new(RATE, &build, &tuning, pawl);
    let mut ticks = Ticks::new(RATE, 2);
    (ticks.teeth, ticks.eccentric, ticks.uneven, ticks.speed) = (24, 0.15, 0.25, 1.5);
    let mut stage = Stage::studio(1);
    stage.put(0, 0.0, 0.0, 1.0);
    let total = samples(3.0);
    (0..total)
        .map(|n| {
            let t = n as f64 / total as f64;
            // Up to 45 clicks a second by the middle and down again.
            ticks.pace = 8.0 + 37.0 * (std::f64::consts::PI * t).sin().powi(2);
            if let Some(hit) = ticks.next() {
                struck.hit(&hit, 1.0);
            }
            stage.hear(&[struck.hear(0.0)])
        })
        .collect()
}

/// A clock in a wooden case, tick and tock, four a second. Each beat is what an escapement
/// does (Rory: a real clock has a kind of sliding thunk as it ticks): a tooth of the escape
/// wheel slides along the pallet's face, pushing the pendulum, for some 25 ms; then it drops
/// off, and the next tooth lands on the other pallet with the whole train's weight behind it,
/// the tick; and the brass plates the works are held between ring a little with it.
fn clock() -> Vec<[f32; 2]> {
    let build = Build { shape: Shape::Box, material: Material::Oak, size: 0.3, thickness: 0.01, modes: 32 };
    // Two thirds as long a ring as oak hanging free in a hand's hold would have (Rory): its
    // own losses and what holds it both half as much again.
    let tuning = Tuning { held: 15.0, ring: 2.0 / 3.0, level: 6.0, ..Tuning::default() };
    // The train behind the tooth: far heavier than the tooth, so the blow is long and low.
    let tooth = Striker { mass: 0.03, radius: 0.003, material: Material::Brass.properties() };
    let mut case = Struck::new(RATE, &build, &tuning, tooth);
    let plate = Build { shape: Shape::Plate, material: Material::Brass, size: 0.09, thickness: 0.002, modes: 16 };
    let pallet = Striker { mass: 0.002, radius: 0.0008, material: Material::Steel.properties() };
    let mut works = Struck::new(RATE, &plate, &Tuning { held: 50.0, level: -14.0, ..Tuning::default() }, pallet);
    let mut slide = Rolling::new(RATE, 9, &Material::Steel.properties(), &Material::Brass.properties());
    let sliding =
        Going { mass: 0.005, radius: 0.0008, slip: 1.0, lumps: 0.0, press: 40.0, speed: 0.0, patchy: 0.0, flaw: 0.0 };
    let even = case.evens_rolling(&slide, &Going { speed: 0.08, ..sliding }) * db(-10.0) as f32;
    let mut ticks = Ticks::new(RATE, 3);
    (ticks.pace, ticks.uneven, ticks.alternate, ticks.speed) = (4.0, 0.05, 0.3, 0.6);
    let mut stage = Stage::studio(2);
    stage.put(0, 40.0, 10.0, 2.0);
    stage.put(1, 40.0, 10.0, 2.0);
    let length = samples(0.025);
    // The beat under way: how far through its slide, and the hit that ends it.
    let mut beat: Option<(usize, Hit)> = None;
    (0..samples(4.0))
        .map(|_| {
            if let Some(hit) = ticks.next() {
                beat = Some((0, hit));
            }
            if let Some((at, hit)) = beat {
                if at % 16 == 0 {
                    // The tooth quickens along the pallet's face until it drops off.
                    let through = at as f64 / length as f64;
                    slide.set(&Going { speed: 0.02 + 0.06 * through * hit.speed / 0.6, ..sliding });
                }
                if at == length {
                    slide.set(&sliding);
                    case.hit(&hit, 1.0);
                    works.hit(&hit, 1.0);
                    beat = None;
                } else {
                    beat = Some((at + 1, hit));
                }
            }
            let push = slide.next() * even;
            stage.hear(&[case.hear(push), works.hear(push)])
        })
        .collect()
}

/// A steel ball 4 cm across rolled along an oak board from the left to the right, set going,
/// slowing, and stopping.
fn rolling_ball() -> Vec<[f32; 2]> {
    let build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
    let tuning = Tuning { held: 6.0, ..Tuning::default() };
    let mut struck = Struck::new(RATE, &build, &tuning, ball(Material::Steel, 0.04));
    let mut rolling = Rolling::new(RATE, 6, &Material::Steel.properties(), &Material::Oak.properties());
    let going = Going { mass: 0.263, radius: 0.02, lumps: 0.15, ..Going::default() };
    let even = struck.evens_rolling(&rolling, &going);
    let mut stage = Stage::studio(1);
    let total = samples(5.0);
    let mut gone = 0.0;
    (0..total)
        .map(|n| {
            if n % 16 == 0 {
                let t = n as f64 / RATE;
                let speed = if t < 0.2 { 1.2 * t / 0.2 } else { (1.2 * (1.0 - (t - 0.2) / 4.3)).max(0.0) };
                rolling.set(&Going { speed, ..going });
                gone += speed * 16.0 / RATE;
                // Three metres of travel across the front, at table height.
                stage.put(0, -50.0 + 100.0 * gone / 2.7, -20.0, 1.6);
            }
            stage.hear(&[struck.hear(rolling.next() * even)])
        })
        .collect()
}

/// A ball rolled to and fro across the front on a sheet of `surface`, slower and faster twice
/// over and then to a stop: from a crawl of 0.15 m/s to 1.3 m/s.
fn rolled_on(roller: Material, across: f64, surface: Build, held: f64, level: f32, seed: u64) -> Vec<[f32; 2]> {
    rolled(roller, across, surface, held, level, seed, 0.0)
}

/// As [`rolled_on`], the ball with a flaw in it, a flat or a seam, that comes round to the
/// surface on `flawed` of its turns, by chance, as a ball's axis wanders: half the time it taps,
/// landing on the flat's far edge, and half it rubs, skidding for a few hundredths of a second.
fn rolled(
    roller: Material,
    across: f64,
    surface: Build,
    held: f64,
    level: f32,
    seed: u64,
    flawed: f64,
) -> Vec<[f32; 2]> {
    let tuning = Tuning { held, ..Tuning::default() };
    let striker = ball(roller, across);
    let mut struck = Struck::new(RATE, &surface, &tuning, striker);
    let mut rolling = Rolling::new(RATE, seed, &roller.properties(), &surface.material.properties());
    let going = Going { mass: striker.mass, radius: striker.radius, lumps: 0.15, patchy: 0.5, ..Going::default() };
    // Even, and then so many dB from it: what hops all the way is all peaks.
    let even = struck.evens_rolling(&rolling, &going) * db(f64::from(level)) as f32;
    let mut stage = Stage::studio(1);
    let mut gone = 0.0;
    let mut chance = Chance::new(seed + 100);
    let (mut turns, mut rubs) = (0u64, 0usize);
    (0..samples(12.0))
        .map(|n| {
            if n % 16 == 0 {
                let t = n as f64 / RATE;
                let speed = match t {
                    t if t < 0.3 => 0.15 * t / 0.3,
                    t if t < 8.3 => 0.15 + 1.15 * (std::f64::consts::PI * (t - 0.3) / 4.0).sin().powi(2),
                    t => (0.15 * (1.0 - (t - 8.3) / 2.0)).max(0.0),
                };
                gone += speed * 16.0 / RATE;
                // Each whole turn, its flaw may come round.
                let turned = (gone / (std::f64::consts::TAU * striker.radius)) as u64;
                if turned > turns {
                    turns = turned;
                    if chance.unit() < flawed {
                        if chance.unit() < 0.5 {
                            // It drops the height of the flat, a few hundredths of a millimetre
                            // and more the faster it goes.
                            let landing = 0.05 + 0.12 * speed * (0.5 + chance.unit());
                            struck.hit(&Hit { speed: landing, late: 0.0, place: 0.0, other: false }, 1.0);
                        } else {
                            rubs = (RATE * (0.02 + 0.03 * chance.unit())) as usize / 16;
                        }
                    }
                }
                let slip = if rubs > 0 { 0.7 } else { 0.0 };
                rubs = rubs.saturating_sub(1);
                rolling.set(&Going { speed, slip, ..going });
                // To and fro, a metre and a half each way, at table height; and where it is on
                // the sheet is where the sheet is pushed, so which of its modes ring changes as
                // it goes.
                let across = (std::f64::consts::PI * gone / 1.5).sin();
                stage.put(0, 45.0 * across, -20.0, 1.6);
                if n % 256 == 0 {
                    struck.body.tune(&Tuning { place: (0.5 + 0.42 * across) as f32, ..tuning });
                }
            }
            stage.hear(&[struck.hear(rolling.next() * even)])
        })
        .collect()
}

fn rolling_on_oak() -> Vec<[f32; 2]> {
    let board = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
    rolled_on(Material::Steel, 0.04, board, 6.0, 0.0, 61)
}

fn rolling_on_glass() -> Vec<[f32; 2]> {
    let sheet = Build { shape: Shape::Plate, material: Material::Glass, size: 0.8, thickness: 0.006, modes: 32 };
    rolled_on(Material::Steel, 0.04, sheet, 8.0, 0.0, 62)
}

fn rolling_on_concrete() -> Vec<[f32; 2]> {
    let floor = Build { shape: Shape::Plate, material: Material::Concrete, size: 3.0, thickness: 0.15, modes: 32 };
    rolled_on(Material::Steel, 0.04, floor, 30.0, -5.0, 63)
}

fn rolling_on_steel() -> Vec<[f32; 2]> {
    let sheet = Build { shape: Shape::Plate, material: Material::Steel, size: 1.0, thickness: 0.002, modes: 32 };
    rolled_on(Material::Steel, 0.04, sheet, 5.0, 0.0, 64)
}

/// A glass marble 16 mm across on the oak board.
fn marble_on_oak() -> Vec<[f32; 2]> {
    let board = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
    rolled_on(Material::Glass, 0.016, board, 6.0, -3.0, 65)
}

/// A billiard ball, 57 mm of hard plastic, on the sheet of glass: softer than steel and far
/// lighter for its size, it stays down and rumbles; and it has a flaw.
fn billiard_ball_on_glass() -> Vec<[f32; 2]> {
    let sheet = Build { shape: Shape::Plate, material: Material::Glass, size: 0.8, thickness: 0.006, modes: 32 };
    rolled(Material::Plastic, 0.057, sheet, 8.0, -4.0, 66, 0.3)
}

/// A wooden ball 6 cm across on the oak board, with a flaw.
fn wooden_ball_on_oak() -> Vec<[f32; 2]> {
    let board = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
    rolled(Material::Oak, 0.06, board, 6.0, -4.0, 67, 0.3)
}

/// A rubber ball 6 cm across on the oak board, with a flaw.
fn rubber_ball_on_oak() -> Vec<[f32; 2]> {
    let board = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.018, modes: 32 };
    rolled(Material::Rubber, 0.06, board, 6.0, -8.0, 68, 0.3)
}

/// Twigs snapping in a fire: small dry sticks, each a little bar of oak, giving way at random.
fn crackling() -> Vec<[f32; 2]> {
    let build = Build { shape: Shape::Bar, material: Material::Oak, size: 0.06, thickness: 0.004, modes: 10 };
    let tuning = Tuning { held: 30.0, knock: 1.0, level: -6.0, ..Tuning::default() };
    let snap = Striker { mass: 0.0005, radius: 0.0005, material: Material::Oak.properties() };
    let mut struck = Struck::new(RATE, &build, &tuning, snap);
    struck.wander = 0.5;
    struck.follows = 0.6;
    let mut crackle = Crackle::new(RATE, 8);
    (crackle.density, crackle.least, crackle.most, crackle.exponent) = (14.0, 0.05, 6.0, 1.2);
    let mut stage = Stage::studio(1);
    stage.put(0, 0.0, -30.0, 2.0);
    (0..samples(5.0))
        .map(|_| {
            if let Some(hit) = crackle.next() {
                struck.hit(&hit, 1.0);
            }
            stage.hear(&[struck.hear(0.0)])
        })
        .collect()
}

/// A tap dripping into a full sink, and then turned on to a trickle and a stream.
fn water() -> Vec<[f32; 2]> {
    let mut liquid = Liquid::new(RATE, 12);
    let drip = Flowing { density: 0.0, least: 1.5, most: 4.0, exponent: 1.0, rise: 0.8, depth: 0.3 };
    let stream = Flowing { density: 500.0, least: 0.3, most: 7.0, exponent: 2.0, rise: 0.4, depth: 0.8 };
    liquid.set(&drip);
    let drips = liquid.evens(EVEN, BEGINNING);
    liquid.set(&stream);
    let streams = liquid.evens(EVEN, BEGINNING);
    liquid.set(&drip);
    let mut stage = Stage::studio(1);
    stage.put(0, 15.0, -30.0, 1.2);
    let mut gain = drips;
    (0..samples(8.0))
        .map(|n| {
            let t = n as f64 / RATE;
            if t < 3.0 {
                // A drip every 0.7 s: one bubble of a few millimetres, and a small one after it.
                let since = n % samples(0.7);
                if since == samples(0.1) {
                    liquid.bubble(0.0028, 1.0);
                } else if since == samples(0.13) {
                    liquid.bubble(0.0012, 0.7);
                }
            } else if n % 16 == 0 {
                // Opened over two seconds: more and larger bubbles, and louder by the root of how many.
                let open = ((t - 3.0) / 2.0).clamp(0.0, 1.0);
                liquid.set(&Flowing { density: 20.0 + 480.0 * open * open, most: 3.0 + 4.0 * open, ..stream });
                gain = drips + (streams * (0.2 + 0.8 * open as f32) - drips) * (0.3 + 0.7 * open as f32);
            }
            stage.hear(&[liquid.next() * gain])
        })
        .collect()
}

/// Wind in the wires outside a window, gusting, over a low roar round the house's corner.
fn wind() -> Vec<[f32; 2]> {
    let mut wire = Wind::new(RATE, 21);
    let mut thin = Wind::new(RATE, 22);
    let mut corner = Wind::new(RATE, 23);
    let whistle =
        Blowing { across: 4.0, tone: 0.75, gusts: 0.5, gust_pace: 0.6, steepness: 0.6, reference: 12.0, speed: 0.0 };
    let mut stage = Stage::wood(3);
    stage.put(0, -40.0, 30.0, 6.0);
    stage.put(1, 60.0, 35.0, 8.0);
    stage.put(2, 180.0, 0.0, 4.0);
    (0..samples(10.0))
        .map(|n| {
            if n % 16 == 0 {
                // The wind itself: up to a gale and back, over ten seconds.
                let t = n as f64 / RATE;
                let speed = 6.0 + 9.0 * (std::f64::consts::PI * t / 10.0).sin().powi(2);
                wire.set(&Blowing { speed, ..whistle });
                thin.set(&Blowing { speed: 0.9 * speed, across: 2.5, ..whistle });
                corner.set(&Blowing {
                    speed,
                    across: 300.0,
                    tone: 0.0,
                    gusts: 0.6,
                    gust_pace: 0.4,
                    steepness: 0.5,
                    reference: 12.0,
                });
            }
            let even = EVEN as f32;
            stage.hear(&[wire.next() * even * 0.5, thin.next() * even * 0.35, corner.next() * even * 2.0])
        })
        .collect()
}

/// A wooden door on a dry hinge, pushed slowly open: a creak whose pace follows the push.
fn creak() -> Vec<[f32; 2]> {
    let build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.9, thickness: 0.035, modes: 32 };
    let tuning = Tuning { held: 12.0, place: 0.07, ..Tuning::default() };
    let mut struck = Struck::new(RATE, &build, &tuning, ball(Material::Steel, 0.01));
    let mut rubbing = Rubbing::new(RATE, 51);
    let hinge = Rubbed {
        speed: 0.0,
        press: 40.0,
        grip: 0.6,
        sliding: 0.5,
        falls_over: 0.002,
        stiffness: 60_000.0,
        mass: 0.02,
        uneven: 0.6,
    };
    // As loud as a blow of what one letting go gives: its spring's pull, for as long as it slips.
    let even = (EVEN / (struck.body.loudness(0.002) * 0.6 * 40.0 * 0.002)) as f32;
    let mut stage = Stage::studio(1);
    stage.put(0, -35.0, 0.0, 2.2);
    (0..samples(5.0))
        .map(|n| {
            if n % 16 == 0 {
                // Pushed, slowing, pushed again a little faster, and let go.
                let t = n as f64 / RATE;
                let speed = match t {
                    t if t < 0.3 => 0.0,
                    t if t < 2.2 => 0.012 * (std::f64::consts::PI * (t - 0.3) / 1.9).sin().powf(0.6),
                    t if t < 2.7 => 0.0,
                    t if t < 4.3 => 0.03 * (std::f64::consts::PI * (t - 2.7) / 1.6).sin().powf(0.6),
                    _ => 0.0,
                };
                rubbing.set(&Rubbed { speed, ..hinge });
            }
            stage.hear(&[rubbing.next(&mut struck.body, 0.0) * even])
        })
        .collect()
}

/// A brass singing bowl, struck softly and then rubbed round its rim until it sings.
fn singing_bowl() -> Vec<[f32; 2]> {
    let build = Build { shape: Shape::Bowl, material: Material::Brass, size: 0.16, thickness: 0.002, modes: 8 };
    let tuning = Tuning { flaw: 0.25, place: 0.11, ..Tuning::default() };
    let mallet = Striker { mass: 0.04, radius: 0.012, material: Material::Felt.properties() };
    let mut struck = Struck::new(RATE, &build, &tuning, mallet);
    let mut rubbing = Rubbing::new(RATE, 52);
    let stick = Rubbed { speed: 0.0, press: 10.0, grip: 0.5, ..Rubbed::default() };
    let even = (EVEN / struck.body.sings_at(0.15)) as f32;
    let mut stage = Stage::studio(1);
    stage.put(0, 0.0, -20.0, 1.2);
    (0..samples(9.0))
        .map(|n| {
            if n == samples(0.2) {
                // What the body gives is made even for the rubbing after, so the blow, even
                // already, is given that much less.
                struck.hit(&Hit { speed: 1.5, late: 0.0, place: 0.0, other: false }, 1.0 / f64::from(even));
            }
            if n % 16 == 0 {
                let t = n as f64 / RATE;
                rubbing.set(&Rubbed { speed: if (2.5..7.0).contains(&t) { 0.15 } else { 0.0 }, ..stick });
            }
            let blow = struck.pulses.next();
            stage.hear(&[rubbing.next(&mut struck.body, blow) * even])
        })
        .collect()
}

/// An electric drill: a motor in a plastic case, started, run, and let run down.
fn drill() -> Vec<[f32; 2]> {
    let can = Build { shape: Shape::Tube, material: Material::Steel, size: 0.04, thickness: 0.001, modes: 12 };
    let mut struck = Struck::new(RATE, &can, &Tuning { held: 80.0, ..Tuning::default() }, ball(Material::Steel, 0.01));
    let case = Build { shape: Shape::Box, material: Material::Plastic, size: 0.22, thickness: 0.003, modes: 24 };
    let mut housing = Housing::new(RATE, &case, &Tuning { held: 30.0, ..Tuning::default() });
    housing.set(&Housed { open: 0.15, mount: 0.6, boxy: 0.6 });
    let mut motor = Motor::new(RATE, 31);
    let turning =
        Turning { turns: 0.0, poles: 12, width: 0.3, uneven: 0.25, off_centre: 0.5, shudders_at: 180.0, rub: 0.5, flutter: 0.3 };
    // Measured at its working speed, through its can.
    let mut measured = motor;
    measured.set(&Turning { turns: 160.0, ..turning });
    let even = struck.evens_push(|| measured.next());
    let mut stage = Stage::studio(1);
    stage.put(0, 25.0, 0.0, 1.5);
    let mut turns = 0.0;
    (0..samples(6.0))
        .map(|n| {
            if n % 16 == 0 {
                // The trigger held from 0.3 to 3.5 s: it comes up as it nears its speed, and
                // runs down more slowly.
                let t = n as f64 / RATE;
                let (toward, over) = if (0.3..3.5).contains(&t) { (160.0, 0.25) } else { (0.0, 0.7) };
                turns += (toward - turns) * (1.0 - (-16.0 / (over * RATE)).exp());
                motor.set(&Turning { turns: if turns < 0.5 { 0.0 } else { turns }, ..turning });
            }
            let push = motor.next() * even;
            let inside = struck.hear(push);
            stage.hear(&[housing.hear(push, inside)])
        })
        .collect()
}

/// A 9 mm pistol fired twice in a wood, 7 m off to the left: its hammer, its muzzle's blast and
/// the gases after it, its slide going back and home, and its casing landing on a path.
fn pistol() -> Vec<[f32; 2]> {
    // The frame and slide, in the hand.
    let frame = Build { shape: Shape::Plate, material: Material::Steel, size: 0.18, thickness: 0.004, modes: 24 };
    let hammer = Striker { mass: 0.02, radius: 0.002, material: Material::Steel.properties() };
    let mut gun = Struck::new(RATE, &frame, &Tuning { held: 60.0, ..Tuning::default() }, hammer);
    let (mut brass, mut bounce) = casing_struck();
    let mut blast = Blast::new(RATE);
    let wave = Wave::Blast { falls: 1.0 };
    let length = 0.0006;
    let peak = EVEN / Blast::loudness(RATE, wave, length, BEGINNING);
    let mut gases = Wind::new(RATE, 41);
    let jet =
        Blowing { speed: 0.0, across: 9.0, tone: 0.0, gusts: 0.3, gust_pace: 30.0, steepness: 0.5, reference: 300.0 };
    let mut stage = Stage::wood(3);
    stage.put(0, -60.0, 0.0, 7.0);
    stage.put(1, -58.0, 0.0, 7.3);
    stage.put(2, -52.0, -12.0, 7.5);
    let shots = [0.5, 1.4];
    let hit = |speed: f64| Hit { speed, late: 0.0, place: 0.3, other: false };
    (0..samples(5.0))
        .map(|n| {
            let t = n as f64 / RATE;
            let mut gas = 0.0;
            for shot in shots {
                let since = n as i64 - samples(shot) as i64;
                match since {
                    0 => gun.hit(&hit(3.0), db(-14.0)),
                    // The powder takes a few milliseconds to burn and the bullet to leave.
                    192 => blast.fire(wave, peak * db(14.0), length, 0.0),
                    // The slide stopped at the back, and home again.
                    1100 => gun.hit(&hit(4.0), db(-6.0)),
                    2900 => gun.hit(&hit(3.0), db(-8.0)),
                    // The casing thrown out, to land when it has fallen a metre and a bit.
                    1200 => bounce.drop(1.2),
                    _ => {}
                }
                // The gases: out at the speed of sound and slowing over some 40 ms.
                if since >= 192 && n % 16 == 0 {
                    let after = (since - 192) as f64 / RATE;
                    gas = 340.0 * (-after / 0.012).exp();
                }
            }
            if n % 16 == 0 {
                gases.set(&Blowing { speed: if gas > 1.0 { gas } else { 0.0 }, ..jet });
            }
            if let Some(landing) = bounce.next() {
                brass.hit(&landing, db(-10.0));
            }
            let _ = t;
            let muzzle = blast.next() + gases.next() * (EVEN * db(8.0)) as f32;
            stage.hear(&[gun.hear(0.0), muzzle, brass.hear(0.0)])
        })
        .collect()
}

/// The pistol again, said as a scene (dsp/src/foley/scene.rs): four parts, each with a row of
/// points, and nothing wired by hand. Played under the one gain that puts its loudest at -3 dB.
fn pistol_as_a_scene() -> Vec<[f32; 2]> {
    use scene::{AZIMUTH, DISTANCE, ELEVATION, LEVEL, OWN};
    let at = |part: &mut PartSpec, azimuth: f64, elevation: f64, distance: f64| {
        (part.values[AZIMUTH], part.values[ELEVATION], part.values[DISTANCE]) = (azimuth, elevation, distance);
    };
    let shots = [0.5, 1.4];
    // The frame and slide, in the hand: the hammer, and the slide stopped at the back and home.
    let mut gun = PartSpec::new(Kind::Struck);
    gun.build = Build { shape: Shape::Plate, material: Material::Steel, size: 0.18, thickness: 0.004, modes: 24 };
    gun.tuning = Tuning { held: 60.0, place: 0.46, ..Tuning::default() };
    (gun.mass, gun.radius) = (0.02, 0.002);
    at(&mut gun, -60.0, 0.0, 7.0);
    for shot in shots {
        for (after, speed, level) in [(0.0, 3.0, -14.0), (0.0229, 4.0, -6.0), (0.0604, 3.0, -8.0)] {
            gun.row.push(Point::sets(shot + after - 0.001, OWN, speed, Curve::Held));
            gun.row.push(Point::sets(shot + after - 0.001, LEVEL, level, Curve::Held));
            gun.row.push(Point::fires(shot + after));
        }
    }
    // The muzzle's blast, 0.6 ms long, 4 ms after the hammer.
    let mut muzzle = PartSpec::new(Kind::Blast);
    muzzle.values[OWN] = 0.6;
    muzzle.values[LEVEL] = 14.0;
    at(&mut muzzle, -58.0, 0.0, 7.3);
    // The gases after it: out at the speed of sound and slowing over some 40 ms.
    let mut gases = PartSpec::new(Kind::Wind);
    gases.seed = 41;
    gases.values[LEVEL] = 8.0;
    // Still until the shot: a wind blows as it is made.
    gases.values[OWN] = 0.0;
    (gases.values[OWN + 1], gases.values[OWN + 3], gases.values[OWN + 4]) = (9.0, 0.3, 30.0);
    (gases.values[OWN + 5], gases.values[OWN + 6]) = (0.5, 300.0);
    at(&mut gases, -58.0, 0.0, 7.3);
    // The casing, thrown out to land a metre and a bit down.
    let mut brass = PartSpec::new(Kind::Dropped);
    brass.build = Build { shape: Shape::Tube, material: Material::Brass, size: 0.0099, thickness: 0.0003, modes: 8 };
    brass.tuning = Tuning { knock: 1.0, flaw: 0.6, ..Tuning::default() };
    (brass.meets, brass.mass, brass.radius, brass.seed) = (Material::Concrete, 0.004, 0.0005, 4);
    brass.values[LEVEL] = -10.0;
    (brass.values[OWN], brass.values[OWN + 1], brass.values[OWN + 2], brass.values[OWN + 3]) = (1.2, 0.62, 0.5, 1.9);
    at(&mut brass, -52.0, -12.0, 7.5);
    for shot in shots {
        muzzle.row.push(Point::fires(shot + 0.004));
        gases.row.push(Point::sets(shot + 0.004, OWN, 340.0, Curve::Ratio));
        gases.row.push(Point::sets(shot + 0.044, OWN, 12.0, Curve::Held));
        gases.row.push(Point::sets(shot + 0.045, OWN, 0.0, Curve::Held));
        brass.row.push(Point::fires(shot + 0.025));
    }
    let wood = Place::Open {
        ground: Some(Material::Carpet),
        standing: Some(Standing { near: 12.0, far: 165.0, density: 600.0, ..Standing::default() }),
    };
    let spec = SceneSpec { parts: vec![gun, muzzle, gases, brass], place: wood, ..SceneSpec::default() };
    let mut scene = Scene::new(RATE, &spec);
    let gain = db(-3.0) as f32 / scene.loudest(3.0);
    (0..samples(5.0)).map(|_| scene.next().map(|x| x * gain)).collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("a folder to write to");
    let only = args.next();
    let sounds: [(&str, fn() -> Vec<[f32; 2]>); 21] = [
        ("ball on board", ball_on_board),
        ("casing", casing),
        ("ratchet", ratchet),
        ("clock", clock),
        ("rolling ball", rolling_ball),
        ("crackling", crackling),
        ("water", water),
        ("wind", wind),
        ("creak", creak),
        ("singing bowl", singing_bowl),
        ("drill", drill),
        ("pistol", pistol),
        ("rolling on oak", rolling_on_oak),
        ("rolling on glass", rolling_on_glass),
        ("rolling on concrete", rolling_on_concrete),
        ("rolling on steel", rolling_on_steel),
        ("marble on oak", marble_on_oak),
        ("billiard ball on glass", billiard_ball_on_glass),
        ("wooden ball on oak", wooden_ball_on_oak),
        ("rubber ball on oak", rubber_ball_on_oak),
        ("pistol as a scene", pistol_as_a_scene),
    ];
    for (name, make) in sounds {
        if only.as_deref().is_none_or(|wanted| wanted == name) {
            write(&folder, name, &make());
        }
    }
}
