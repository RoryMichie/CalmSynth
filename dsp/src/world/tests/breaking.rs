//! Strikes, and what breaks: shattering, shards, dents; the same world, the same samples.

use super::*;

#[test]
fn a_tuned_bar_struck_rings_at_its_key_and_a_harder_strike_is_louder_and_brighter() {
    let bar = Template {
        role: Role::Keys,
        shape: Shape::Bar,
        material: Material::Oak,
        tuned: true,
        place: [2.5, 2.5, 0.8],
        ..Template::default()
    };
    let mut soft = world_of(&[(0, bar)]);
    soft.set_listener(Listener { technique: Technique::Coincident, ..Listener::default() });
    soft.launch(strike(0, 1.0, Material::Rubber));
    let quiet = run(&mut soft, 8000);
    let lowest = soft.sounding_lowest(0, Some(60)).unwrap();
    assert!((lowest / 261.63 - 1.0).abs() < 1e-6, "{lowest}");
    let mut hard = world_of(&[(0, bar)]);
    hard.set_listener(Listener { technique: Technique::Coincident, ..Listener::default() });
    hard.launch(strike(0, 8.0, Material::Rubber));
    let loud = run(&mut hard, 8000);
    assert!(energy(&quiet) > 0.0);
    assert!(energy(&loud) > 20.0 * energy(&quiet), "{} {}", energy(&loud), energy(&quiet));
}

#[test]
fn a_strike_at_any_speed_gives_only_numbers() {
    for material in [Material::Steel, Material::Glass, Material::Felt] {
        for speed in [0.0, 0.01, 3.0, 300.0, 1e6, f64::NAN] {
            let plate = Template {
                role: Role::Placed,
                shape: Shape::Plate,
                material,
                size: 0.3,
                thickness: 0.003,
                ..Template::default()
            };
            let mut world = world_of(&[(0, plate)]);
            world.launch(strike(0, speed, Material::Rubber));
            for [l, r] in run(&mut world, 4800) {
                assert!(l.is_finite() && r.is_finite(), "{material:?} at {speed}");
            }
        }
    }
}

#[test]
fn glass_struck_too_hard_breaks_and_its_pieces_fly_and_fall() {
    let glass = Template {
        role: Role::Placed,
        shape: Shape::Bar,
        material: Material::Glass,
        size: 0.25,
        thickness: 0.006,
        modes: 8,
        ..Template::default()
    };
    let mut world = world_of(&[(0, glass)]);
    world.launch(strike(0, 1.0, Material::Steel));
    run(&mut world, 2400);
    assert_eq!(world.broken(0), 0);
    world.launch(strike(0, 9.0, Material::Steel));
    run(&mut world, 240);
    assert!(world.broken(0) > 0);
    assert!(world.free_places().count() > 1);
    // Three seconds on, every piece is on the floor or gone.
    run(&mut world, 144_000);
    let after: Vec<f64> = world.free_places().map(|p| p[2]).collect();
    assert!(after.iter().all(|&z| z < 0.05), "{after:?}");
    // Repaired, it is whole again.
    world.repair();
    assert_eq!(world.broken(0), 0);
}

#[test]
fn four_shards_a_mode_shatter_glass_into_four_times_the_pieces() {
    let pieces = |shards: f32| {
        let glass = Template {
            role: Role::Placed,
            shape: Shape::Bar,
            material: Material::Glass,
            size: 0.25,
            thickness: 0.006,
            modes: 8,
            shards,
            ..Template::default()
        };
        let objects =
            std::array::from_fn(|k| (Arc::new(Shaped::new(Shape::Bar, if k == 0 { 8 } else { 1 }, None)), None));
        let mut world = World::new(Making { rate: RATE, most_bodies: 64, objects });
        world.set(0, glass);
        // Past twice its strength: all eight modes go.
        world.launch(strike(0, 9.0, Material::Steel));
        run(&mut world, 480);
        world.free_places().count() - 1
    };
    assert_eq!(pieces(1.0), 8);
    assert_eq!(pieces(4.0), 32);
}

#[test]
fn steel_struck_too_hard_dents_out_of_tune_and_stays_so_until_repaired() {
    let steel = Template {
        role: Role::Placed,
        shape: Shape::Plate,
        material: Material::Steel,
        size: 0.3,
        thickness: 0.002,
        ..Template::default()
    };
    let mut world = world_of(&[(0, steel)]);
    let before = {
        run(&mut world, 32);
        world.sounding_lowest(0, None).unwrap()
    };
    for _ in 0..4 {
        world.launch(strike(0, 40.0, Material::Steel));
        run(&mut world, 480);
    }
    assert!(world.detuned(0) != 0.0);
    let after = world.sounding_lowest(0, None).unwrap();
    assert!((after / before - 1.0).abs() > 1e-4, "{before} {after}");
    world.repair();
    run(&mut world, 32);
    assert!((world.sounding_lowest(0, None).unwrap() / before - 1.0).abs() < 1e-9);
}

#[test]
fn the_same_world_gives_the_same_samples() {
    let make = || {
        let bowl = Template {
            role: Role::Placed,
            shape: Shape::Shell,
            material: Material::Brass,
            size: 0.2,
            thickness: 0.003,
            glide: 2.0,
            wobble: 1.0,
            ..Template::default()
        };
        let mut world = world_of(&[(0, bowl)]);
        world.launch(strike(0, 20.0, Material::Steel));
        run(&mut world, 9600)
    };
    assert_eq!(make(), make());
}

#[test]
fn a_gentle_tap_rings_as_bright_as_its_blow_is_short() {
    // Softened to be worked once a sample, every gentle tap lasted some 160 microseconds and
    // rang nothing above a few kilohertz, a steel bead's as a plastic one's (Rory: changing the
    // beads' material does almost nothing). Rung as its true blow, steel's is brighter.
    let upper = |material: Material| {
        let plate = Template {
            role: Role::Placed,
            shape: Shape::Plate,
            material: Material::Aluminium,
            size: 0.05,
            thickness: 0.002,
            modes: 16,
            place: [2.5, 2.0, 0.5],
            ..Template::default()
        };
        let bead = Template { role: Role::Launched, shape: Shape::Ball, material, size: 0.006, ..Template::default() };
        let mut world = on_oak(&[(0, plate), (1, bead)]);
        world.set_gravity(0.0);
        world.launch(dropped(1, [2.5, 2.0, 0.505], 0.3, [0.0; 3]));
        run(&mut world, 480);
        let plate = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
        let energy = |m: usize| f64::from(plate.re[m].powi(2) + plate.im[m].powi(2)) * f64::from(plate.w[m]).powi(2);
        let all: f64 = (0..plate.modes).map(energy).sum();
        (8..plate.modes).map(energy).sum::<f64>() / all.max(1e-30)
    };
    let (plastic, steel) = (upper(Material::Plastic), upper(Material::Steel));
    assert!(
        steel > 1.5 * plastic,
        "the upper half of its modes holds {steel} of a steel tap, {plastic} of a plastic one"
    );
}

#[test]
fn a_felt_mallet_struck_harder_meets_for_shorter_than_hertz_alone_would_have() {
    // A hard blow on a soft mallet is brighter as well as louder: felt pressed further pushes
    // harder than Hertz's law has a solid push, as a piano hammer's does, so its blow shortens
    // with speed more than a solid's, which goes as v^-0.2.
    let met_for = |speed: f64| {
        let bar = Template {
            role: Role::Placed,
            shape: Shape::Bar,
            material: Material::Aluminium,
            size: 0.4,
            thickness: 0.01,
            modes: 4,
            place: [2.5, 2.0, 0.8],
            ..Template::default()
        };
        let mut world = world_of(&[(0, bar)]);
        let mut blow = strike(0, speed, Material::Felt);
        if let Launched::Strike { from, .. } = &mut blow.what {
            *from = [2.5, 2.0, 1.0];
        }
        world.launch(blow);
        let mut met = 0;
        for _ in 0..4800 {
            world.step();
            met += usize::from(world.contacts.iter().any(|c| c.live));
        }
        met as f64
    };
    let (soft, hard) = (met_for(0.5), met_for(4.0));
    // Hertz alone: 8^0.2, 1.52 times shorter.
    assert!(soft / hard > 2.0, "met for {soft} samples at 0.5 m/s, {hard} at 4");
}
