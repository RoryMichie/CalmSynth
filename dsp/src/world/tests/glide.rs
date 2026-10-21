//! Glide, drive, and wobble.

use super::*;

fn steel_tine(glide: f32, wobble: f32, wobble_rate: f32, wobble_quickening: f32) -> Template {
    Template {
        role: Role::Placed,
        shape: Shape::Tine,
        material: Material::Steel,
        size: 0.06,
        thickness: 0.0012,
        modes: 4,
        strength: 1e5,
        glide,
        wobble,
        wobble_rate,
        wobble_quickening,
        ..Template::default()
    }
}

#[test]
fn a_tine_glides_by_its_length_and_no_further_than_an_octave() {
    // Measured over its thickness, a tine plucked hard swings dozens of times as far, and
    // glided three octaves, each mode its own way; struck by a rubber ball, it hardly moves at 3 m/s and is 4.6 semitones sharp at 30 (Rory: the kalimba's pitch spanned octaves).
    for (speed, least, most) in [(3.0, 0.0, 0.2), (30.0, 1.0, 12.0)] {
        let mut world = world_of(&[(0, steel_tine(1.0, 0.0, 6.0, 0.0))]);
        world.launch(strike(0, 0.0, Material::Steel));
        run(&mut world, 32);
        let rest = world.sounding_lowest(0, None).unwrap();
        world.launch(strike(0, speed, Material::Rubber));
        let mut highest = rest;
        for _ in 0..(0.3 * RATE) as usize / 16 {
            run(&mut world, 16);
            highest = highest.max(world.sounding_lowest(0, None).unwrap());
        }
        let semitones = 12.0 * (highest / rest).log2();
        assert!(semitones > least && semitones < most, "at {speed} m/s: {semitones} semitones");
    }
}

/// What a body holds, its modes and its drive's spring, in joules.
fn held(body: &Body) -> f64 {
    let modal_mass = body.mass / 4.0;
    let mut joules = 0.0;
    let mut x = 0.0f64;
    for m in 0..body.modes {
        let w = f64::from(body.w[m]);
        joules += 0.5 * modal_mass * w * w * f64::from(body.re[m] * body.re[m] + body.im[m] * body.im[m]);
        x += f64::from(body.struck_shape[m] * body.re[m]);
    }
    if body.drive_push > 0.0 {
        let u = (x * body.drive_over).powi(2);
        let most = body.drive_most;
        joules += body.drive_push / body.drive_over * most / 2.0 * (u - most * (1.0 + u / most).ln());
    }
    joules
}

#[test]
fn a_driven_tine_trades_among_its_modes_and_gains_nothing() {
    // A tine plucked at its tip by a thumb's 8 g, ringing for good, its drive and its glide
    // together: the glide once followed the swing within each cycle, which the drive's spring
    // ripples at twice the pitch, and pumped it 23 dB in half a second. A thumb of rubber, which
    // hardens as it is pressed, so a pluck at 15 m/s is bright of itself: the drive fills in on
    // top of it, where once it was three times as bright as a plain pluck from a thumb that did
    // not harden.
    let pluck = |drive: f32, speed: f64| {
        let mut tine = steel_tine(0.3, 0.0, 6.0, 0.0);
        tine.drive = drive;
        tine.decay = 1000.0;
        tine.top_decay = 1000.0;
        let mut world = world_of(&[(0, tine)]);
        let mut launch = strike(0, speed, Material::Rubber);
        if let Launched::Strike { point, size, mass, .. } = &mut launch.what {
            *point = 0.95;
            *size = 0.018;
            *mass = 0.008;
        }
        world.launch(launch);
        run(&mut world, 480);
        let body = |world: &World| world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap().clone();
        let start = held(&body(&world));
        let mut most = start;
        let mut upper = 0.0;
        for _ in 0..50 {
            run(&mut world, 480);
            let tine = body(&world);
            most = most.max(held(&tine));
            upper += (2..tine.modes)
                .map(|m| f64::from(tine.re[m].powi(2) + tine.im[m].powi(2)) * f64::from(tine.w[m]).powi(2))
                .sum::<f64>();
        }
        (start, most, upper)
    };
    for speed in [2.4, 15.0, 30.0] {
        let (start, most, _) = pluck(1.0, speed);
        assert!(most < start * 1.05, "at {speed} m/s: {start} J rose to {most}");
    }
    let (_, _, plain) = pluck(0.0, 15.0);
    let (_, _, driven) = pluck(1.0, 15.0);
    assert!(driven > 1.1 * plain, "the upper modes: {plain} plain, {driven} driven");
}

#[test]
fn a_quickening_wobble_speeds_up_as_it_settles() {
    let crossings = |quickening: f32| {
        let mut world = world_of(&[(0, steel_tine(0.0, 0.3, 20.0, quickening))]);
        world.launch(strike(0, 0.0, Material::Steel));
        run(&mut world, 32);
        let rest = world.sounding_lowest(0, None).unwrap();
        world.launch(strike(0, 20.0, Material::Steel));
        let mut sides = Vec::new();
        for _ in 0..(5.0 * RATE) as usize / 16 {
            run(&mut world, 16);
            sides.push(world.sounding_lowest(0, None).unwrap() > rest);
        }
        let per_second = (RATE / 16.0) as usize;
        let count = |from: usize| sides[from..from + per_second].windows(2).filter(|w| w[0] != w[1]).count();
        (count(per_second / 10), count(4 * per_second))
    };
    let (early, late) = crossings(0.0);
    assert!(early.abs_diff(late) <= 2, "steady: {early} then {late}");
    let (early, late) = crossings(3.0);
    assert!(late >= early + 6 && late <= 41, "quickening: {early} then {late}");
}
