//! Bowls and their air: dropped, rocking, spun, and coconuts clapped.

use super::*;

fn the_bowl(world: &World) -> Option<&Body> {
    world.bodies.iter().find(|b| b.live && b.kind == Kind::Free && b.form == Shape::Bowl)
}

#[test]
fn a_bowl_dropped_mouth_up_settles_on_its_dome_and_mouth_down_falls_flat_on_its_rim() {
    // Its centre of mass is half its radius from its rim, so lying either way it is 4 cm up.
    for (elevation, ends) in [(90.0, 1.0), (85.0, 1.0), (-75.0, -1.0)] {
        let mut world = on_oak(&[(0, bowl(elevation))]);
        world.launch(dropped(0, [2.5, 2.0, 0.4], 0.5, [0.0; 3]));
        let mut seen = None;
        // Rocking on its dome, tipped 5 degrees, it settles in some 4 seconds.
        for _ in 0..200 {
            run(&mut world, 2400);
            if let Some(b) = the_bowl(&world) {
                seen = Some((b.axis[2], b.place[2]));
            }
        }
        let (axis, height) = seen.unwrap();
        assert!((axis - ends).abs() < 0.01, "from {elevation} degrees: its axis ends {axis}");
        assert!((height - 0.04).abs() < 0.005, "from {elevation} degrees: {height} m up");
    }
}

#[test]
fn a_bowl_spun_mouth_down_rolls_on_its_rim_and_its_air_falls_as_it_settles() {
    // Euler's disk, by a bowl's two moments of inertia: it rolls round on its rim for
    // seconds, and lowering itself flat closes the slit under its rim, so the air in it sounds
    // lower (Rory). With one moment of inertia it leaned further over and turned mouth up.
    let mut world = on_oak(&[(0, bowl(-45.0))]);
    world.launch(dropped(0, [2.5, 2.0, 0.12], 0.1, [0.0, 0.0, 38.0]));
    let mut gaps = Vec::new();
    let mut leaning = 0;
    for _ in 0..120 {
        run(&mut world, 2400);
        let b = the_bowl(&world).unwrap();
        gaps.push(b.cavity.gap);
        leaning += usize::from(b.axis[2] > -0.9 && b.axis[2] < -0.3);
    }
    let b = the_bowl(&world).unwrap();
    assert!(b.axis[2] < -0.999, "it ends flat: {:?}", b.axis);
    assert!(leaning > 40, "it rolls on its rim for {} of 120 twentieths", leaning);
    let open = gaps.iter().copied().fold(0.0, f64::max);
    assert!(open > 0.07 && *gaps.last().unwrap() < 0.005, "the slit from {open} to {:?}", gaps.last());
}

#[test]
fn a_bowl_rocking_on_its_dome_is_worked_once_a_sample() {
    // Its modes hardly move at its pole, and a contact that took them all for moving there met
    // a mass far lighter than the bowl's and was worked 64 times a sample for as long as it
    // rocked, which a few notes of a patch made more than a core.
    let mut world = on_oak(&[(0, bowl(85.0))]);
    world.launch(dropped(0, [2.5, 2.0, 0.3], 0.5, [0.0; 3]));
    run(&mut world, 48000);
    let before = world.worked;
    run(&mut world, 48000);
    let steps = (world.worked - before) as f64 / 48000.0;
    assert!(steps < 2.0, "{steps} steps a sample");
}

#[test]
fn a_coconut_clapped_again_and_again_sounds_alike_each_time() {
    // A striker from a distance of 0 begins touching, and the gap between the halves' rims
    // stepped shut: slid shut at 10 m/s it pushed out air no blow had, on every clap but the
    // first, whose held half's air had not begun.
    let coconut = |role: Role, elevation: f32, size: f64| Template {
        role,
        shape: Shape::Bowl,
        material: Material::Oak,
        size,
        thickness: 0.0045,
        modes: 8,
        mouth_elevation: elevation,
        place: [2.5, 2.5, 0.9],
        ..Template::default()
    };
    let mut world = on_oak(&[(0, coconut(Role::Placed, 90.0, 0.11)), (1, coconut(Role::Launched, -90.0, 0.115))]);
    world.set_air_levels(0.0, 0.0);
    let mut peaks = Vec::new();
    for _ in 0..3 {
        world.launch(Launch {
            what: Launched::Strike {
                object: 0,
                from: [2.5, 2.5, 1.5],
                point: 0.5,
                striker: Striker::Object(1),
                material: Material::Oak,
                size: 0.0,
                mass: 0.0,
                hand: Hand::Lifts,
            },
            direction: [0.0, 0.0, 1.0],
            speed: 1.7,
            ..strike(0, 0.0, Material::Steel)
        });
        peaks.push(run(&mut world, 12000).iter().fold(0.0f32, |most, [l, _]| most.max(l.abs())));
    }
    let (least, most) = (peaks.iter().copied().fold(f32::MAX, f32::min), peaks.iter().copied().fold(0.0, f32::max));
    assert!(most / least < 1.05, "{peaks:?}");
}

#[test]
fn coconut_halves_pressed_together_off_true_rock_shut_and_are_worked_once_a_sample() {
    // Met centre to centre, a half coming down along its own axis was pushed through its
    // middle and stayed tilted on one side of its rim for good, its air never shut in; and the
    // stiff contact of rim on rim was worked 64 times a sample while the key was held.
    let coconut = |role: Role, elevation: f32, size: f64| Template {
        role,
        shape: Shape::Bowl,
        material: Material::Oak,
        size,
        thickness: 0.006,
        modes: 16,
        mouth_elevation: elevation,
        place: [2.5, 2.5, 0.9],
        ..Template::default()
    };
    let mut world = on_oak(&[(0, coconut(Role::Placed, 90.0, 0.11)), (1, coconut(Role::Launched, -90.0, 0.115))]);
    world.launch(Launch {
        what: Launched::Strike {
            object: 0,
            from: [2.5, 2.5, 1.5],
            point: 0.5,
            striker: Striker::Object(1),
            material: Material::Oak,
            size: 0.0,
            mass: 0.3,
            hand: Hand::Presses,
        },
        direction: unit([0.05, 0.03, 1.0], [0.0, 0.0, 1.0]),
        speed: 1.5,
        distance: 0.04,
        ..strike(0, 0.0, Material::Steel)
    });
    run(&mut world, 24000);
    let before = world.worked;
    run(&mut world, 24000);
    let half = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free && b.form == Shape::Bowl).unwrap();
    assert!(half.axis[2] < -0.9999, "it rocks shut: {:?}", half.axis);
    assert!(half.cavity.gap < 0.001, "its air shut in: {}", half.cavity.gap);
    let steps = (world.worked - before) as f64 / 24000.0;
    assert!(steps < 1.5, "{steps} steps a sample");
}

fn coconut_halves(hand: Hand, lifting: f64) -> World {
    coconut_halves_by(hand, lifting, 0.3, 1.5)
}

/// The halves, the hand behind the striking half so heavy, in kilograms, and so fast.
fn coconut_halves_by(hand: Hand, lifting: f64, mass: f64, speed: f64) -> World {
    let coconut = |role: Role, elevation: f32, size: f64| Template {
        role,
        shape: Shape::Bowl,
        material: Material::Oak,
        size,
        thickness: 0.006,
        modes: 16,
        decay: 0.4,
        mouth_elevation: elevation,
        rim_gap: 0.02,
        place: [2.5, 2.5, 0.9],
        ..Template::default()
    };
    let mut world = on_oak(&[(0, coconut(Role::Placed, 90.0, 0.11)), (1, coconut(Role::Launched, -90.0, 0.115))]);
    world.set_air_levels(0.0, 0.0);
    world.launch(Launch {
        what: Launched::Strike {
            object: 0,
            from: [2.5, 2.5, 1.5],
            point: 0.5,
            striker: Striker::Object(1),
            material: Material::Oak,
            size: 0.0,
            mass,
            hand,
        },
        direction: unit([0.05, 0.03, 1.0], [0.0, 0.0, 1.0]),
        speed,
        distance: 0.04,
        lifting,
        ..strike(0, 0.0, Material::Steel)
    });
    world
}

#[test]
fn coconut_halves_pressed_and_drawn_apart_slowly_or_fast_are_all_but_silent() {
    // Rory: lifting makes almost no sound. The hand let go at once and the halves sprang back;
    // the air was heard by its flow through the slit alone, where outside its coming in and
    // the halves' drawing apart all but cancel; the hand came up to speed in a sample, the
    // gap stopped dead at the radius, and a half drawn away seemed to slide off the other:
    // each knocked, as loud as the clop at 3 m/s.
    for lifting in [0.5, 3.0] {
        let mut world = coconut_halves(Hand::Presses, lifting);
        let clop = run(&mut world, 48000).iter().take(4800).fold(0.0f32, |m, [l, _]| m.max(l.abs()));
        world.follow(&[(0, 1, 261.63, false)]);
        let lift = run(&mut world, 9600).iter().fold(0.0f32, |m, [l, _]| m.max(l.abs()));
        assert!(lift < clop / 30.0, "lifting at {lifting} m/s: {lift} Pa, the clop {clop}");
    }
}

#[test]
fn a_coconut_half_let_fall_rattling_on_the_other_is_worked_once_a_sample_mostly() {
    // A rim rattling and rolling on what it lay on began a contact every few samples, each
    // worked 64 times a sample (Rory: the processor spiked).
    let mut world = coconut_halves(Hand::LetsFall, 1.0);
    let mut worst = 0.0f64;
    for _ in 0..300 {
        let before = world.worked;
        run(&mut world, 480);
        worst = worst.max((world.worked - before) as f64 / 480.0);
    }
    assert!(worst < 16.0, "{worst} steps a sample at worst over 10 ms");
}

#[test]
fn a_heavier_hand_clops_the_coconut_halves_alike_and_no_louder_by_a_switch() {
    // Andrew Gillespie: the hand's mass a switch, light ones a tock and some 20 dB louder past
    // it, erratic between. Pressed 3 mm rim into rim, as a heavy hand presses oak, the other
    // half was taken to be sliding off, and the air between flew open and slammed shut.
    let clop = |mass: f64| {
        let mut world = coconut_halves_by(Hand::Presses, 1.0, mass, 2.2);
        let mut most = 0.0f64;
        for _ in 0..9600 {
            world.step();
            let air: f64 =
                world.bodies.iter().filter(|b| b.live && b.form == Shape::Bowl).map(|b| b.cavity.heard).sum();
            most = most.max(air.abs());
        }
        most
    };
    let clops: Vec<f64> = [0.3, 0.6, 0.9, 1.2, 1.6, 2.4].into_iter().map(clop).collect();
    let (least, most) = clops.iter().fold((f64::INFINITY, 0.0f64), |(l, m), &c| (l.min(c), m.max(c)));
    assert!(least > 0.0 && most < 3.0 * least, "{clops:?}");
}

#[test]
fn the_air_between_coconut_halves_pressed_together_never_clicks() {
    // The rims' places tremble at their contact's kilohertz, and the air, heard by its
    // squeezing's second change, made every tremble a click, its sharpest step 500 times what
    // it gave out on the whole (Rory: lots of tiny little clicks). Heard from 100 ms on, once
    // they are pressed together: before, the halves clop, part, and clop again, each a step of
    // its own, and the first some 3.4 times the rms.
    let mut world = coconut_halves(Hand::Presses, 3.0);
    run(&mut world, 4800);
    let mut air = Vec::new();
    for _ in 0..24000 {
        world.step();
        air.push(world.bodies.iter().filter(|b| b.live && b.form == Shape::Bowl).map(|b| b.cavity.heard).sum::<f64>());
    }
    let rms = (air.iter().map(|v| v * v).sum::<f64>() / air.len() as f64).sqrt();
    let sharpest = (1..air.len() - 1).map(|j| (air[j + 1] - 2.0 * air[j] + air[j - 1]).abs()).fold(0.0, f64::max);
    assert!(sharpest < 3.0 * rms, "sharpest {sharpest}, rms {rms}");
}

#[test]
fn a_ringing_tine_plucked_again_is_no_sharper_than_a_first_pluck() {
    // A tine's tip swings further than its thickness, and its surface's reach held to half
    // the thinner body's radius and clipped flipped from one end of a millimetre to the other
    // as it swung: a ringing tine plucked again clicked (Rory).
    let tine = Template {
        role: Role::Keys,
        shape: Shape::Tine,
        material: Material::Steel,
        thickness: 0.0012,
        modes: 4,
        tuned: true,
        place: [2.5, 1.8, 1.0],
        ..Template::default()
    };
    let mut world = world_of(&[(0, tine)]);
    let mut sharpest = Vec::new();
    for _ in 0..4 {
        let mut launch = strike(0, 1.4, Material::Rubber);
        if let Launched::Strike { point, size, mass, .. } = &mut launch.what {
            *point = 0.95;
            *size = 0.018;
            *mass = 0.008;
        }
        launch.key = 67;
        launch.frequency = 392.0;
        world.launch(launch);
        let heard = run(&mut world, 19200);
        let left: Vec<f32> = heard.iter().map(|[l, _]| *l).collect();
        sharpest.push((1..2000).map(|j| (left[j + 1] - 2.0 * left[j] + left[j - 1]).abs()).fold(0.0f32, f32::max));
    }
    // Clipped, the plucks again were 2 to 4.4 Pa a sample squared; held smoothly to the
    // larger's half radius, and the thumb taken away once it has pushed, they are as a first.
    assert!(sharpest.iter().all(|&s| s < 1.0), "{sharpest:?}");
}
