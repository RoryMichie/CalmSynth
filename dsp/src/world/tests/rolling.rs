//! What rolls and slides is heard, by the roughness of what it goes over.

use super::*;

/// What is heard over a second, from half a second on, its changes, of a 4 cm steel ball set down rolling on
/// an oak floor at `speed`, the room's tail off.
fn rolled(speed: f64) -> f64 {
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.04,
        modes: 4,
        ..Template::default()
    };
    let mut world = on_oak(&[(0, ball)]);
    world.set_air_levels(1.0, 0.0);
    world.launch(Launch {
        // Set down at its resting height, so that no landing rings the floor beside its rolling.
        what: Launched::Throw { object: 0, from: [1.0, 2.0, 0.02], short_of: None },
        direction: [1.0, 0.0, 0.0],
        speed,
        spin: [0.0, speed / 0.02, 0.0],
        ..strike(0, 0.0, Material::Steel)
    });
    run(&mut world, 24000);
    // Each sample's change, as heard: the floor's lowest modes, a few hertz, ring on for
    // seconds after the ball is set down, unheard.
    let heard = run(&mut world, 48000);
    heard.windows(2).map(|w| f64::from((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2))).sum()
}

#[test]
fn a_ball_rolled_on_oak_is_heard_and_the_faster_the_louder() {
    // Its bumps' rate goes with its speed, v / their length, and so its sound: slowly, a soft
    // rumble, and fast, louder.
    let (still, slow, fast) = (rolled(0.0), rolled(0.5), rolled(2.0));
    assert!(slow > 100.0 * still, "rolled slowly {slow}, lying still {still}");
    assert!(fast > 2.0 * slow, "faster {fast}, slower {slow}");
}
