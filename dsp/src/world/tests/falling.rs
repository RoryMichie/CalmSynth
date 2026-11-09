//! Falling, bouncing, and coming to rest; even loudness; the room's surfaces tuned.

use super::*;

#[test]
fn a_ball_dropped_on_the_floor_bounces_lower_each_time_and_comes_to_rest() {
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Rubber,
        size: 0.05,
        ..Template::default()
    };
    let mut world = world_of(&[(0, ball)]);
    world.launch(Launch {
        what: Launched::Throw { object: 0, from: [2.5, 2.0, 1.0], short_of: None },
        direction: [0.0, 0.0, -1.0],
        speed: 0.0,
        ..strike(0, 0.0, Material::Rubber)
    });
    // Its heights at each top of a bounce.
    let mut tops = Vec::new();
    let mut last = (1.0f64, -1.0f64);
    for _ in 0..(4.0 * RATE) as usize {
        world.step();
        let Some(place) = world.free_places().next() else { break };
        let rising = place[2] > last.0;
        if !rising && last.1 > 0.0 {
            tops.push(last.0);
        }
        last = (place[2], if rising { 1.0 } else { -1.0 });
    }
    assert!(tops.len() >= 3, "{tops:?}");
    let bounces: Vec<f64> = tops.iter().copied().filter(|&top| top > 0.026).collect();
    for pair in bounces.windows(2) {
        assert!(pair[1] < pair[0], "{tops:?}");
    }
    // Rubber on oak keeps about 0.55 of its speed, so about 0.3 of its height.
    let first_rise = (tops[0] - 0.025) / 0.975;
    assert!((0.2..0.5).contains(&first_rise), "{tops:?}");
}

#[test]
fn a_tuned_steel_ball_thrown_low_is_held_to_the_heaviest_keeps_its_pitch_and_falls_silent() {
    // Tuned to middle C, a steel ball would be ten metres across.
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Steel,
        tuned: true,
        ..Template::default()
    };
    let mut world = world_of(&[(0, ball)]);
    // The room it was written for, of plaster: in the kit's own, of panels, the ball sinks
    // into the north wall and lies leaning on it.
    let mut room = Room::default();
    room.surfaces[1..].fill(Some(Material::Plaster));
    world.set_room(room);
    let down = 60f64.to_radians();
    world.launch(Launch {
        what: Launched::Throw { object: 0, from: [2.5, 1.5, 1.2], short_of: Some(0.0) },
        direction: [0.0, down.cos(), -down.sin()],
        speed: 3.5,
        ..strike(0, 3.5, Material::Steel)
    });
    world.step();
    let thrown = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free).unwrap();
    assert!(thrown.mass <= HEAVIEST * 1.001 && thrown.mass > 0.9 * HEAVIEST, "{}", thrown.mass);
    assert!((thrown.lowest / 261.63 - 1.0).abs() < 1e-6, "{}", thrown.lowest);
    // Held to 21 cm, it lies on the floor, not a metre into it, and dies away to nothing:
    // held only to the room it lay humming in it.
    let heard = run(&mut world, (12.0 * RATE) as usize);
    assert!(energy(&heard[(11.0 * RATE) as usize..]) < 1e-8 * energy(&heard[..RATE as usize]));
    // Lying asleep, ringing out at middle C as steel does for some seconds, or taken away.
    assert!(world.bodies.iter().filter(|b| b.live && b.kind == Kind::Free).all(|b| b.asleep));
    assert!(world.bodies.iter().filter(|b| b.live && b.kind == Kind::Free).all(|b| b.place[2] > 0.0));
}

/// The loudest of the first 0.2 s of `template` launched by `launch` at each key, with no
/// falloff and no room, in decibels.
/// The loudest `template` gives out, at a metre, in its first 0.2 s, launched by `launch` at
/// each key, in decibels.
fn peaks_by_key(template: Template, keys: &[u8], launch: impl Fn(u8) -> Launch) -> Vec<f64> {
    keys.iter()
        .map(|&key| {
            let mut world = world_of(&[(0, template)]);
            world.launch(launch(key));
            run(&mut world, (0.2 * RATE) as usize);
            let peak = world
                .bodies
                .iter()
                .filter(|b| b.object == 0 && matches!(b.kind, Kind::Free | Kind::Key))
                .map(|b| b.peak)
                .fold(0.0f32, f32::max);
            20.0 * f64::from(peak).log10()
        })
        .collect()
}

#[test]
fn an_even_object_peaks_alike_at_every_key_and_one_as_it_is_does_not() {
    let key_of = |key: u8| 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
    let bar = Template {
        role: Role::Keys,
        shape: Shape::Bar,
        material: Material::Oak,
        tuned: true,
        place: [2.5, 2.5, 0.8],
        spacing: 0.0,
        ..Template::default()
    };
    let struck = |key: u8| Launch { key, frequency: key_of(key), ..strike(0, 3.0, Material::Rubber) };
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Rubber,
        tuned: true,
        ..Template::default()
    };
    let down = 60f64.to_radians();
    let thrown = |key: u8| Launch {
        what: Launched::Throw { object: 0, from: [2.5, 1.5, 1.2], short_of: Some(0.0) },
        direction: [0.0, down.cos(), -down.sin()],
        key,
        frequency: key_of(key),
        ..strike(0, 3.0, Material::Steel)
    };
    let tests: [(&str, Template, &[u8], &dyn Fn(u8) -> Launch); 2] =
        [("bar", bar, &[36, 60, 84], &struck), ("ball", ball, &[60, 72, 84, 96], &thrown)];
    for (name, template, keys, launch) in tests {
        let as_it_is = peaks_by_key(template, keys, launch);
        let even = peaks_by_key(Template { even: true, ..template }, keys, launch);
        let spread = |peaks: &[f64]| {
            peaks.iter().copied().fold(f64::MIN, f64::max) - peaks.iter().copied().fold(f64::MAX, f64::min)
        };
        // As it is, 14 dB between C 2 and C 6 for the bar, 17 between C 4 and C 7 for the ball.
        assert!(spread(&as_it_is) > 10.0, "{name}: {as_it_is:?}");
        assert!(spread(&even) < 4.0, "{name}: {even:?}");
        // EVEN_PEAK is 14 dB over a pascal; the ball lands faster than 3 m/s, having fallen.
        let target = 20.0 * EVEN_PEAK.log10();
        assert!(even.iter().all(|&peak| (peak - target).abs() < 6.0), "{name}: {even:?}");
    }
}

/// The height of a rubber ball's first bounce, dropped from a metre, and its mass.
fn first_bounce(template: Template, heaviest: f64) -> (f64, f64) {
    let mut world = world_of(&[(0, template)]);
    world.set_heaviest(heaviest);
    world.launch(Launch {
        what: Launched::Throw { object: 0, from: [2.5, 2.0, 1.0], short_of: None },
        direction: [0.0, 0.0, -1.0],
        speed: 0.0,
        ..strike(0, 0.0, Material::Rubber)
    });
    let mass = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free).unwrap().mass;
    let (mut top, mut landed) = (0.0f64, false);
    for _ in 0..(2.0 * RATE) as usize {
        world.step();
        let Some(place) = world.free_places().next() else { break };
        if place[2] < 0.1 {
            landed = true;
        } else if landed {
            top = top.max(place[2]);
        }
    }
    (top, mass)
}

#[test]
fn the_bounce_and_density_multipliers_and_the_heaviest_reach_the_body() {
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Rubber,
        size: 0.05,
        ..Template::default()
    };
    let (own, mass) = first_bounce(ball, HEAVIEST);
    let (livelier, _) = first_bounce(Template { bounce: 1.2, ..ball }, HEAVIEST);
    let (lighter, light) = first_bounce(Template { density: 0.5, ..ball }, HEAVIEST);
    // Rubber on oak keeps the lesser of their 0.8 and 0.55, which the bounce multiplies.
    assert!(livelier > own * 1.2, "{livelier} {own}");
    assert!((light / mass - 0.5).abs() < 1e-9, "{light} {mass}");
    assert!(lighter > 0.0, "{lighter}");
    // A big one held to a tenth of a kilogram, its size made smaller by the cube root.
    let big = Template { size: 0.3, ..ball };
    let (_, held) = first_bounce(big, 0.1);
    assert!((held - 0.1).abs() < 1e-6, "{held}");
}

#[test]
fn a_tuned_floor_rings_at_a_440_and_given_a_decay_rings_on_after_a_ball_lands() {
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Felt,
        size: 0.05,
        ..Template::default()
    };
    let landed = |tuning: Tuning| {
        let mut world = world_of(&[(0, ball)]);
        world.set_tuning(0, tuning);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [2.5, 2.0, 0.3], short_of: None },
            direction: [0.0, 0.0, -1.0],
            speed: 2.0,
            ..strike(0, 2.0, Material::Felt)
        });
        // Felt, so that it lands once and lies there.
        run(&mut world, (0.6 * RATE) as usize);
        (world.bodies[0].lowest, world.bodies[0].measure())
    };
    let (own, _) = landed(Tuning::default());
    // Oak at 440 Hz falls 60 dB in 0.6 s, and damped by the building in 0.06.
    let (tuned, damped) = landed(Tuning { tuned: true, ..Tuning::default() });
    let (_, ringing) = landed(Tuning { tuned: true, decay: 3.0, ..Tuning::default() });
    assert!((tuned - 440.0).abs() < 1e-9, "{tuned}");
    assert!((own - 440.0).abs() > 1.0, "{own}");
    // How much the floor holds 0.6 s on: the damped one only what the felt lying on it gives.
    assert!(ringing > 1e3 * damped, "{ringing} {damped}");
}

fn bounced(speed: f64) -> f64 {
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.02,
        ..Template::default()
    };
    let mut world = on_oak(&[(0, ball)]);
    world.set_gravity(0.0);
    world.launch(dropped(0, [2.5, 2.0, 0.02], speed, [0.0; 3]));
    let mut up = 0.0f64;
    for _ in 0..4800 {
        world.step();
        if let Some(ball) = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free) {
            up = up.max(ball.speed[2]);
        }
    }
    up / speed
}

#[test]
fn a_slow_blow_gives_back_less_than_a_fast_one() {
    // At every speed alike, a bead in an egg bounced smaller and smaller for a second, a zip:
    // below LIVELY a blow gives back less and less, as rough real surfaces do.
    let (slow, fast) = (bounced(0.1), bounced(3.0));
    assert!(fast > 0.45 && fast < 0.6, "steel on oak at 3 m/s keeps {fast}");
    assert!(slow < 0.5 * fast, "at 0.1 m/s it keeps {slow}, at 3 {fast}");
}

#[test]
fn a_ping_pong_ball_falls_no_faster_than_the_air_lets_it_and_a_steel_ball_nearly_as_freely() {
    // Without the air's drag, everything fell as in a vacuum, and a light ball thrown hard landed
    // as hard as a heavy one.
    let fastest = |template: Template| {
        let mut world = world_of(&[(0, template)]);
        let mut room = Room::default();
        room.size = [5.0, 4.0, 30.0];
        world.set_room(room);
        world.launch(dropped(0, [2.5, 2.0, 29.0], 0.0, [0.0; 3]));
        let mut most = 0.0f64;
        for _ in 0..(2.0 * RATE) as usize {
            world.step();
            if let Some(b) = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free) {
                most = most.max(length(b.speed));
            }
        }
        most
    };
    let ping = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Plastic,
        size: 0.04,
        solidity: 0.02,
        modes: 2,
        ..Template::default()
    };
    let steel = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.04,
        modes: 2,
        ..Template::default()
    };
    // Two seconds in a vacuum is 19.6 m/s.
    let (ping, steel) = (fastest(ping), fastest(steel));
    assert!(ping < 10.0, "a ping-pong ball at {ping} m/s");
    assert!(steel > 19.0, "a steel ball at {steel} m/s");
}
