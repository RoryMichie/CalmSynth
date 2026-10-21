//! Turning: rolling, backspin and topspin, and curving.

use super::*;

/// A 5 cm `material` ball thrown from `from` along `direction` at `speed`, turning by `spin`,
/// and the world it is in.
fn spun(material: Material, from: [f64; 3], direction: [f64; 3], speed: f64, spin: [f64; 3]) -> World {
    let ball = Template { role: Role::Launched, shape: Shape::Ball, material, size: 0.05, ..Template::default() };
    let mut world = world_of(&[(0, ball)]);
    world.launch(Launch {
        what: Launched::Throw { object: 0, from, short_of: None },
        direction,
        speed,
        spin,
        ..strike(0, speed, material)
    });
    world
}

fn the_ball(world: &World) -> &Body {
    world.bodies.iter().find(|b| b.live && b.kind == Kind::Free).unwrap()
}

#[test]
fn a_ball_slid_along_the_floor_without_spin_grips_and_rolls_at_five_sevenths_of_its_speed() {
    let mut world = spun(Material::Steel, [2.5, 1.0, 0.0251], [0.0, 1.0, 0.0], 2.0, [0.0; 3]);
    run(&mut world, (0.5 * RATE) as usize);
    let ball = the_ball(&world);
    // Rolling: its surface still where it touches, w r = v.
    let rolling = -ball.turning[0] * ball.radius;
    assert!((rolling / ball.speed[1] - 1.0).abs() < 0.02, "{rolling} {:?}", ball.speed);
    // Friction has turned 2/7 of its speed into turning; rolling slows it a little more.
    assert!((1.36..1.44).contains(&ball.speed[1]), "{:?}", ball.speed);
}

#[test]
fn backspin_bounces_a_ball_back_and_topspin_bounces_it_on() {
    // Dropped moving north at 1 m/s, turning 200 radians a second about the east-west axis.
    // Gripping, it leaves at (5 v - 2 r w) / 7, a solid ball's: -0.71 m/s, back.
    let bounced = |spin: f64| {
        let down = [0.0, 1.0, -3.0];
        let mut world = spun(Material::Rubber, [2.5, 1.0, 0.3], unit(down, [0.0; 3]), length(down), [spin, 0.0, 0.0]);
        for _ in 0..(0.5 * RATE) as usize {
            world.step();
            let ball = the_ball(&world);
            if ball.speed[2] > 0.5 {
                return ball.speed[1];
            }
        }
        panic!("it never bounced");
    };
    // Turning about east: its bottom moves north, so the floor pushes it south.
    let back = bounced(200.0);
    let on = bounced(-200.0);
    let none = bounced(0.0);
    assert!((-0.8..-0.5).contains(&back), "{back}");
    assert!(on > none + 0.5, "{on} {none}");
}

#[test]
fn a_ball_thrown_with_sidespin_curves() {
    // Weightless, thrown north at 10 m/s, a ping-pong-light ball: plastic, a tenth as dense.
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.04,
        thickness: 0.0004,
        ..Template::default()
    };
    let curve = |spin: f64| {
        let mut world = world_of(&[(0, ball)]);
        world.set_gravity(0.0);
        world.set_room(Room { size: [20.0, 20.0, 20.0], ..Room::default() });
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [10.0, 1.0, 10.0], short_of: None },
            direction: [0.0, 1.0, 0.0],
            speed: 10.0,
            spin: [0.0, 0.0, spin],
            ..strike(0, 10.0, Material::Plastic)
        });
        run(&mut world, (0.5 * RATE) as usize);
        the_ball(&world).place[0] - 10.0
    };
    // 50 turns a second about the vertical, anticlockwise from above: w x v points west.
    assert!(curve(0.0).abs() < 1e-9);
    assert!(curve(std::f64::consts::TAU * 50.0) < -0.3, "{}", curve(std::f64::consts::TAU * 50.0));
    assert!(curve(-std::f64::consts::TAU * 50.0) > 0.3);
}
