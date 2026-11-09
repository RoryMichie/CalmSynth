//! What is inside: marbles and beads, shaken, thrown, settling, and let go.

use super::*;

#[test]
fn marbles_shaken_in_a_box_roll_to_rest_when_it_is_still() {
    // Put back at their first touch of the wall and their way out turned back in, marbles
    // bounced off it as hard as they came and never rolled, running round a still box for
    // as long as it was heard (Rory: it might be gravity). Round, they roll round it for
    // seconds, as marbles in a bowl do, where the false restarts of their contacts with the
    // wall had stopped them in one and a half; rolling as they go, they are not put to sleep at
    // half a metre a second, and roll on for tens of seconds; grains, of no roundness, rest
    // within one.
    for (roundness, seconds) in [(1.0, 30), (0.0, 1)] {
        marbles_shaken(roundness, seconds);
    }
}

fn marbles_shaken(roundness: f32, seconds: usize) {
    let boxy = Template {
        role: Role::Placed,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.1,
        thickness: 0.0015,
        modes: 8,
        decay: 0.04,
        place: [2.2, 2.0, 1.2],
        ..Template::default()
    };
    let marble = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.01,
        modes: 4,
        within: 0,
        count: 4.0,
        roundness,
        ..Template::default()
    };
    let mut world = world_of(&[(0, boxy), (1, marble)]);
    world.set(1, marble);
    run(&mut world, 24000);
    // Shaken 6 cm east and back in 40 ms strokes.
    for stroke in 0..8 {
        for i in 0..1920 {
            let t = i as f64 / 1920.0;
            let swing = 0.5 - 0.5 * (std::f64::consts::PI * t).cos();
            let swing = if stroke % 2 == 0 { swing } else { 1.0 - swing };
            if i % 16 == 0 {
                world.set(0, Template { place: [2.2 + 0.06 * swing, 2.0, 1.2], ..boxy });
                world.set(1, marble);
            }
            world.step();
        }
    }
    run(&mut world, seconds * 48000);
    let marbles: Vec<&Body> = world.bodies.iter().filter(|b| b.live && b.within.is_some()).collect();
    assert_eq!(marbles.len(), 4);
    assert!(
        marbles.iter().all(|b| b.asleep),
        "roundness {roundness}: {:?}",
        marbles.iter().map(|b| length(b.speed)).collect::<Vec<_>>()
    );
}

#[test]
fn beads_in_a_shaken_egg_stay_in_it_rattle_and_settle() {
    // Rory: an egg shaker, beads bouncing about inside a hollow ball.
    let egg = Template {
        role: Role::Placed,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.05,
        thickness: 0.0015,
        modes: 8,
        place: [2.5, 2.5, 1.0],
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Plastic,
        size: 0.004,
        modes: 3,
        within: 0,
        count: 5.0,
        ..Template::default()
    };
    let mut world = world_of(&[(0, egg), (1, bead)]);
    world.set(1, bead);
    let inside = |w: &World| {
        let egg = w.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
        let beads: Vec<&Body> = w.bodies.iter().filter(|b| b.live && b.within.is_some()).collect();
        let out = beads
            .iter()
            .map(|b| length(sub(b.place, egg.place)) + b.radius - (egg.radius - egg.thickness))
            .fold(f64::MIN, f64::max);
        (beads.len(), out, beads.iter().filter(|b| b.asleep).count())
    };
    // Poured in, bumping one another awake, they settle within a few seconds.
    run(&mut world, 3 * 48000);
    let (count, out, asleep) = inside(&world);
    assert_eq!((count, asleep), (5, 5), "five beads, settled");
    assert!(out < 1e-4, "{out}");
    // Shaken 3 cm east and back in 50 ms strokes, by its place, at a hand's speed at most.
    let mut hits = 0;
    let mut fastest = 0.0f64;
    for stroke in 0..6 {
        for i in 0..2400 {
            let t = i as f64 / 2400.0;
            let swing = if stroke % 2 == 0 {
                0.5 - 0.5 * (std::f64::consts::PI * t).cos()
            } else {
                0.5 + 0.5 * (std::f64::consts::PI * t).cos()
            };
            if i % 16 == 0 {
                world.set(0, Template { place: [2.5 + 0.03 * swing, 2.5, 1.0], ..egg });
                world.set(1, bead);
            }
            world.step();
            let egg = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
            fastest = fastest.max(length(egg.speed));
            let (_, out, _) = inside(&world);
            assert!(out < 1e-4, "a bead out by {out} m");
        }
        world.take(|h| hits += usize::from(h.kind == HappeningKind::Hit));
    }
    assert!(hits > 20, "{hits} hits");
    // Leapt, it moves no faster than a hand.
    world.set(0, Template { place: [2.4, 2.5, 1.0], ..egg });
    run(&mut world, 16);
    let egg_now = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
    assert!(length(egg_now.speed) <= HAND_FASTEST + 1e-9 && fastest < HAND_FASTEST, "{fastest} {:?}", egg_now.speed);
    // Jolted so, beads run round inside the egg as a roulette ball does, pressed to its wall,
    // losing little, for some seconds.
    run(&mut world, 15 * 48000);
    assert_eq!(inside(&world).2, 5, "settled again");
}

#[test]
fn beads_too_big_to_fit_are_held_so_they_do_and_said_to_be() {
    // Rory: beads too big for their egg, and that cannot break, overloaded the processor.
    let egg = Template {
        role: Role::Placed,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.05,
        thickness: 0.0015,
        place: [2.5, 2.5, 1.0],
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Plastic,
        size: 0.02,
        within: 0,
        count: 16.0,
        ..Template::default()
    };
    let mut world = world_of(&[(0, egg), (1, bead)]);
    world.set(1, bead);
    let room = 0.025 - 0.0015;
    let most = room * (0.5f64 / 16.0).cbrt();
    let beads: Vec<f64> = world.bodies.iter().filter(|b| b.live && b.within.is_some()).map(|b| b.radius).collect();
    assert_eq!(beads.len(), 16);
    assert!(beads.iter().all(|&r| r <= most * 1.001), "{beads:?}, at most {most}");
    let Some((Smaller::ToFit, size, 0)) = world.held(1) else { panic!("{:?}", world.held(1)) };
    assert!((size / 2.0 - most).abs() < 1e-6, "held to {size} m across");
    // Room enough again, they are made again as they say, and nothing is held.
    world.set(1, Template { size: 0.004, count: 5.0, ..bead });
    assert!(world.bodies.iter().filter(|b| b.live && b.within.is_some()).all(|b| (b.radius - 0.002).abs() < 1e-9));
    assert_eq!(world.bodies.iter().filter(|b| b.live && b.within.is_some()).count(), 5);
    run(&mut world, 48000);
}

#[test]
fn beads_follow_their_object_where_they_lie_and_are_made_anew_as_it_is_resized() {
    // Made once and kept, as what is thrown is, beads did not follow a change to their size
    // or material (Rory); grown where they lay, they would lie in one another.
    let egg = Template {
        role: Role::Placed,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.05,
        thickness: 0.0015,
        place: [2.5, 2.5, 1.0],
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Plastic,
        size: 0.004,
        within: 0,
        count: 5.0,
        ..Template::default()
    };
    let mut world = world_of(&[(0, egg), (1, bead)]);
    world.set(1, bead);
    run(&mut world, 3 * 48000);
    let lying = |w: &World| {
        w.bodies
            .iter()
            .filter(|b| b.live && b.within.is_some())
            .map(|b| (b.made, b.place, b.radius, b.mass))
            .collect::<Vec<_>>()
    };
    let before = lying(&world);
    // Of steel, they are steel where they lie.
    let steel = Template { material: Material::Steel, ..bead };
    world.set(1, steel);
    run(&mut world, 32);
    let after = lying(&world);
    assert_eq!(after.len(), 5);
    let heavier = Shape::Ball.mass(0.004, 0.004, &Material::Steel.properties());
    for ((made, place, _, _), (made_now, place_now, _, mass)) in before.iter().zip(&after) {
        assert_eq!(made, made_now, "the same beads");
        assert!(length(sub(*place, *place_now)) < 1e-6 && (mass / heavier - 1.0).abs() < 1e-9);
    }
    // Bigger, they are made anew, as many, as big as they now say.
    world.set(1, Template { size: 0.006, ..steel });
    run(&mut world, 32);
    let resized = lying(&world);
    assert_eq!(resized.len(), 5);
    assert!(
        resized.iter().all(|(made, _, radius, _)| *made > before[0].0 && (radius - 0.003).abs() < 1e-9),
        "{resized:?}"
    );
    // And so as the egg is.
    world.set(0, Template { size: 0.06, ..egg });
    run(&mut world, 32);
    let egg_grown = lying(&world);
    assert_eq!(egg_grown.len(), 5);
    assert!(egg_grown.iter().all(|(made, ..)| *made > resized[0].0));
}

#[test]
fn a_rattle_ball_thrown_about_the_room_keeps_its_beads_and_takes_them_with_it() {
    // Rory: a rattling ball that bounces around a room, beads inside a launched object.
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.07,
        thickness: 0.002,
        modes: 6,
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.005,
        modes: 3,
        within: 0,
        count: 5.0,
        ..Template::default()
    };
    let mut world = on_oak(&[(0, ball), (1, bead)]);
    world.launch(Launch {
        what: Launched::Throw { object: 0, from: [1.0, 2.0, 1.2], short_of: None },
        direction: unit([1.0, 0.3, 0.4], [1.0, 0.0, 0.0]),
        speed: 4.0,
        ..strike(0, 0.0, Material::Steel)
    });
    let beads = |w: &World| w.bodies.iter().filter(|b| b.live && b.within.is_some()).count();
    assert_eq!(beads(&world), 5);
    let mut rattles = 0;
    let mut travelled = 0.0f64;
    for _ in 0..(3.0 * RATE) as usize {
        world.step();
        let Some(ball) = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free && b.form == Shape::Shell) else {
            break;
        };
        travelled = travelled.max(length(sub(ball.place, [1.0, 2.0, 1.2])));
        for bead in world.bodies.iter().filter(|b| b.live && b.within.is_some()) {
            // Pressed into the wall no further than a contact squashes, a millimetre at most.
            let out = length(sub(bead.place, ball.place)) + bead.radius - (ball.radius - ball.thickness);
            assert!(out < 1e-3, "a bead out by {out} m");
        }
        // Object 2, a bead, hitting anything.
        world.take(|h| rattles += usize::from(h.kind == HappeningKind::Hit && (h.one == 2 || h.other == 2)));
    }
    assert!(travelled > 1.0, "it flew {travelled} m");
    assert!(rattles > 5, "{rattles} rattles");
    // Taken away, it takes its beads.
    for body in world.bodies.iter_mut().filter(|b| b.live && b.kind == Kind::Free && b.form == Shape::Shell) {
        body.live = false;
    }
    world.step();
    assert_eq!(beads(&world), 0);
}

#[test]
fn marbles_knock_as_loud_met_just_under_gentle_as_just_over() {
    // Softened and heard as it went, a gentle blow's knock was a twentieth of a hard one's
    // (Rory: marbles are louder than that, I can hear them in my hand): foretold, it goes
    // smoothly across GENTLE, louder as they meet faster.
    let marble = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.01,
        ..Template::default()
    };
    let loudest = |speed: f64| {
        let mut world = world_of(&[(0, marble), (1, marble)]);
        world.set_gravity(0.0);
        world.set_air_levels(0.0, 0.0);
        for (object, from, way) in [(0, [2.48, 2.0, 1.5], [1.0, 0.0, 0.0]), (1, [2.52, 2.0, 1.5], [-1.0, 0.0, 0.0])] {
            world.launch(Launch {
                what: Launched::Throw { object, from, short_of: None },
                direction: way,
                speed: speed / 2.0,
                ..strike(0, 0.0, Material::Steel)
            });
        }
        run(&mut world, 9600).iter().fold(0.0f32, |m, [l, r]| m.max(l.abs()).max(r.abs()))
    };
    let (under, over) = (loudest(0.9 * GENTLE), loudest(1.1 * GENTLE));
    assert!(under > 0.5 * over && under < over, "{under} Pa under, {over} over");
}

#[test]
fn a_gentle_contact_is_softened_by_the_depth_its_blow_will_reach() {
    // A gentle contact is worked once a sample, and must be soft enough to be: softened by
    // the depth it began at, nothing, steel marbles settling in a box met at 0.36 m/s with
    // their whole stiffness and stopped dead in a sample, their knock a crack (Rory).
    let marble = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.01,
        ..Template::default()
    };
    let mut world = world_of(&[(0, marble), (1, marble)]);
    world.set_gravity(0.0);
    for (object, from, way) in [(0, [2.4, 2.0, 1.5], [1.0, 0.0, 0.0]), (1, [2.6, 2.0, 1.5], [-1.0, 0.0, 0.0])] {
        world.launch(Launch {
            what: Launched::Throw { object, from, short_of: None },
            direction: way,
            speed: 0.18,
            ..strike(0, 0.0, Material::Steel)
        });
    }
    for _ in 0..48000 {
        world.step();
        if let Some(contact) = world.contacts.iter().find(|c| c.live) {
            let (k, m, v) = (contact.stiffness, contact.mass, contact.met_at.max(0.05));
            let deepest = (5.0 * m * v * v / (4.0 * k)).powf(0.4);
            let w = (1.5 * k * deepest.sqrt() / m).sqrt();
            assert!(contact.met_at < GENTLE && w <= 0.4 * RATE * 1.001, "{w} radians a second, {} a sample", w / RATE);
            assert!(contact.foretold);
            return;
        }
    }
    panic!("they never met");
}

#[test]
fn a_ball_hollowed_rings_lower_weighs_less_and_gives_and_solid_is_as_it_was() {
    // Rory: a ball's solidity, 0 a skin as thin as can be, 1 solid through.
    let ball = |solidity: f32| Template {
        role: Role::Placed,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.01,
        solidity,
        ..Template::default()
    };
    let made = |solidity: f32| {
        let world = world_of(&[(0, ball(solidity))]);
        let b = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap().clone();
        (b.lowest, b.mass, b.hollow(), b.thickness)
    };
    let props = Material::Steel.properties();
    let (solid, solid_mass, solid_gives, _) = made(1.0);
    assert!((solid - 0.42 * props.shear_speed() / 0.005).abs() < 1e-6 * solid, "solid as it was: {solid}");
    assert!((solid_mass - Shape::Ball.mass(0.01, 0.01, &props)).abs() < 1e-12 && solid_gives == 0.0);
    let mut last = solid;
    for solidity in [0.5f32, 0.2, 0.05, 0.0] {
        let (lowest, mass, gives, wall) = made(solidity);
        assert!(lowest < last && mass < solid_mass && gives > 0.0, "at {solidity}: {lowest} Hz, {mass} kg");
        last = lowest;
        if solidity == 0.05 {
            // A closed shell's skin, near 0.67 of its plate speed over its circumference: some
            // 110 kHz for steel so small, where solid it was 270 kHz. As a ring it was 6 kHz,
            // which no closed ball can be (shape.rs).
            let thin = crate::shape::sphere_mode(2, wall / 0.005, props.poisson) * props.plate_speed()
                / (std::f64::consts::TAU * 0.005);
            assert!((lowest / thin - 1.0).abs() < 0.1, "{lowest} against {thin}");
        }
    }
}

#[test]
fn a_body_asleep_woken_by_a_blow_settles_again_from_the_start() {
    // Still counted settled, a woken body fell back asleep at once, its speed stopped dead,
    // at every bump of a bead running round its egg: a burst of knocks (Rory).
    let egg = Template {
        role: Role::Placed,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.1,
        thickness: 0.002,
        place: [2.5, 2.0, 1.0],
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.01,
        within: 0,
        count: 2.0,
        ..Template::default()
    };
    let mut world = world_of(&[(0, egg), (1, bead)]);
    world.set(1, bead);
    run(&mut world, 5 * 48000);
    let beads: Vec<usize> =
        (0..world.bodies.len()).filter(|&j| world.bodies[j].live && world.bodies[j].within.is_some()).collect();
    assert!(beads.iter().all(|&j| world.bodies[j].asleep), "both settled");
    let (mover, lying) = (beads[0], beads[1]);
    let way = unit(sub(world.bodies[lying].place, world.bodies[mover].place), [1.0, 0.0, 0.0]);
    world.bodies[mover].asleep = false;
    world.bodies[mover].settling = 0.0;
    world.bodies[mover].speed = scale(way, 0.3);
    let mut woken = None;
    for i in 0..24000 {
        world.step();
        let body = &world.bodies[lying];
        if woken.is_none() && !body.asleep {
            woken = Some(i);
        }
        if let Some(at) = woken
            && body.asleep
        {
            assert!(i - at > (0.9 * SETTLING * RATE) as usize, "asleep again {} samples after it was woken", i - at);
            return;
        }
    }
    assert!(woken.is_some(), "it was never woken");
}

#[test]
fn an_egg_shattered_whole_lets_its_beads_fall_and_is_gone_until_mended() {
    // Rory: a shaker shattered went on holding its beads in an egg no one could hear.
    let egg = Template {
        role: Role::Placed,
        shape: Shape::Shell,
        material: Material::Glass,
        size: 0.06,
        thickness: 0.0015,
        modes: 8,
        breaks: Some(crate::material::Failure::Shatters),
        place: [2.5, 2.0, 0.5],
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.006,
        within: 0,
        count: 5.0,
        ..Template::default()
    };
    let mut world = on_oak(&[(0, egg), (1, bead)]);
    world.set(1, bead);
    run(&mut world, 4800);
    let mut blow = strike(0, 30.0, Material::Steel);
    if let Launched::Strike { from, .. } = &mut blow.what {
        *from = [2.5, 2.0, 0.5];
    }
    world.launch(blow);
    let mut loudest = 0.0f32;
    // Two seconds: steel beads off glass pieces bounce well, and one may still be hopping on
    // them at one and a half.
    for _ in 0..(2.0 * RATE) as usize {
        let [l, r] = world.step();
        loudest = loudest.max(l.abs()).max(r.abs());
        world.set(1, bead);
    }
    let shell = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
    assert!(shell.gone, "shattered whole");
    // Let out, they fall to the floor, and lie there or are taken away once still.
    let beads: Vec<&Body> = world.bodies.iter().filter(|b| b.live && b.object == 1 && b.shape == 1).collect();
    assert!(
        beads.iter().all(|b| b.within.is_none() && b.place[2] < 0.05),
        "on the floor: {:?}",
        beads.iter().map(|b| (b.place, b.speed, b.asleep, b.touching)).collect::<Vec<_>>()
    );
    assert!(loudest < 1000.0, "{loudest} Pa");
    // Mended, it is an egg again, with beads of its own inside.
    world.repair();
    world.set(1, bead);
    assert!(world.bodies.iter().filter(|b| b.live && b.within.is_some()).count() == 5);

    // Holding on, it goes on holding them, unheard.
    let holding = Template { holds_on: true, ..egg };
    let mut world = on_oak(&[(0, holding), (1, bead)]);
    world.set(1, bead);
    run(&mut world, 4800);
    let mut blow = strike(0, 30.0, Material::Steel);
    if let Launched::Strike { from, .. } = &mut blow.what {
        *from = [2.5, 2.0, 0.5];
    }
    world.launch(blow);
    run(&mut world, 24000);
    let shell = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
    assert!(!shell.gone && shell.damage.broken.count_ones() >= 8);
    assert_eq!(world.bodies.iter().filter(|b| b.live && b.within.is_some()).count(), 5);
}

#[test]
fn an_egg_dropped_is_kept_while_its_beads_still_move() {
    // Asleep on the floor and gone quiet, its shell damped by a hand, an egg was taken away
    // with its steel beads still running round inside it (Rory: I dropped it and heard no beads).
    let egg = Template {
        role: Role::Launched,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.05,
        thickness: 0.0015,
        modes: 8,
        decay: 0.04,
        top_decay: 0.02,
        breaks: Some(crate::material::Failure::Never),
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.004,
        modes: 3,
        within: 0,
        count: 5.0,
        breaks: Some(crate::material::Failure::Never),
        ..Template::default()
    };
    let mut world = on_oak(&[(0, egg), (1, bead)]);
    world.launch(Launch {
        what: Launched::Throw { object: 0, from: [2.5, 1.5, 1.5], short_of: None },
        direction: [0.0, 0.0, 1.0],
        speed: 2.1,
        ..strike(0, 0.0, Material::Steel)
    });
    for _ in 0..(3.0 * RATE) as usize {
        world.step();
        let moving = world.bodies.iter().any(|b| b.live && b.within.is_some() && !b.asleep);
        let egg = world.bodies.iter().any(|b| b.live && b.form == Shape::Shell);
        assert!(egg || !moving, "the egg was taken away with its beads moving");
        if !egg {
            break;
        }
    }
}

#[test]
fn a_bead_let_fall_in_a_still_egg_clicks_and_rolls_and_does_not_zip() {
    // A bead rolling round the curve of its egg hopped off the wall and met it again every few
    // milliseconds, each a blow and a knock, some 500 of them in a second and a half (Rory:
    // the beads zip; real ones stop after a click and maybe one tiny bounce).
    let egg = Template {
        role: Role::Placed,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.05,
        thickness: 0.0015,
        modes: 8,
        decay: 0.04,
        place: [2.5, 2.0, 1.2],
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Plastic,
        size: 0.004,
        modes: 3,
        within: 0,
        count: 1.0,
        // A grain's, as a shaker's beads are: round, it rocks in the bottom of the egg as a
        // marble in a bowl, for longer than this looks.
        roundness: 0.25,
        ..Template::default()
    };
    let mut world = world_of(&[(0, egg), (1, bead)]);
    world.set(1, bead);
    let j = world.bodies.iter().position(|b| b.live && b.within.is_some()).unwrap();
    // Thrown down and across inside it, as a hard shake would.
    world.bodies[j].speed = [1.5, 0.0, -1.5];
    let mut begun = 0;
    let mut seen = [false; MOST_CONTACTS];
    for _ in 0..(3.0 * RATE) as usize {
        world.step();
        for (k, c) in world.contacts.iter().enumerate() {
            begun += usize::from(c.live && !seen[k]);
            seen[k] = c.live;
        }
    }
    assert!(world.bodies[j].asleep, "settled");
    assert!(begun < 40, "{begun} contacts begun");
}

#[test]
fn a_thrown_rattle_s_beads_come_to_rest_in_it() {
    // A 7 cm plastic rattle with five hollow steel beads, thrown. Its beads' contacts with its
    // soft wall ended a little in it, and were never begun again, and those begun by the rattle
    // as it rolled never held the beads up once it slept: the beads ran round in its wall for
    // good, or lay still in it never sleeping (Rory: objects moving long after they are heard).
    let rattle = Template {
        role: Role::Launched,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.07,
        thickness: 0.001,
        modes: 6,
        ..Template::default()
    };
    let bead = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.008,
        modes: 3,
        within: 0,
        count: 5.0,
        solidity: 0.1,
        ..Template::default()
    };
    for (speed, turn) in [(1.5f64, 0.0f64), (1.5, 0.5), (3.0, -0.5), (5.0, 0.0)] {
        let mut world = on_oak(&[(0, rattle), (1, bead)]);
        world.set(1, bead);
        let up = 40f64.to_radians();
        world.launch(Launch {
            direction: [turn.sin() * up.cos(), turn.cos() * up.cos(), up.sin()],
            ..dropped(0, [2.5, 1.5, 1.2], speed, [0.0; 3])
        });
        run(&mut world, 30 * 48000);
        let awake = world.bodies.iter().filter(|b| b.live && b.within.is_some() && !b.asleep).count();
        assert_eq!(awake, 0, "thrown at {speed} m/s, turned {turn}");
    }
}
