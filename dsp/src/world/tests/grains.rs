//! Grains, many, as a cloud in what holds them.

use super::*;

fn shaker(role: Role) -> Template {
    Template {
        role,
        shape: Shape::Shell,
        material: Material::Plastic,
        size: 0.05,
        thickness: 0.0015,
        modes: 8,
        decay: 0.04,
        top_decay: 0.02,
        place: [2.5, 2.0, 1.2],
        breaks: Some(crate::material::Failure::Never),
        ..Template::default()
    }
}

fn rice(material: Material) -> Template {
    Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material,
        size: 0.003,
        modes: 1,
        within: 0,
        count: 0.0,
        grains: 300.0,
        roundness: 0.2,
        ..Template::default()
    }
}

fn shaken(world: &mut World, seconds: f64) -> Vec<[f32; 2]> {
    let mut launch = strike(0, 1.0, Material::Felt);
    if let Launched::Strike { hand, .. } = &mut launch.what {
        *hand = Hand::Holds;
    }
    launch.direction = [1.0, 0.0, 0.0];
    launch.grip = Grip { motion: Motion::OnAndOn, stroke: 0.1, rate: 8.0, play: 0.0, velocity: 1.0, pressure: 3.0 };
    world.launch(launch);
    let mut heard = Vec::new();
    for _ in 0..(seconds * RATE) as usize {
        world.follow(&[(0, 1, 261.63, true)]);
        heard.push(world.step());
    }
    world.follow(&[]);
    heard
}

#[test]
fn grains_shaken_hiss_and_still_fall_quiet() {
    let mut world = world_of(&[(0, shaker(Role::Placed)), (1, rice(Material::Oak))]);
    world.set(1, rice(Material::Oak));
    // At rest, settled in the bottom, they are silent.
    let resting = run(&mut world, 24000);
    assert!(energy(&resting[12000..]) < 1e-20, "{}", energy(&resting[12000..]));
    let heard = shaken(&mut world, 1.0);
    let shaking = energy(&heard);
    assert!(shaking > 1e-6, "{shaking}");
    // Let go, home within two strokes, a quarter of a second, and quiet soon after: lying in
    // a pile, their agitation dies within milliseconds, and the shell rung by the last stroke
    // within a few tenths.
    let after = run(&mut world, 48000);
    assert!(energy(&after[24000..]) < shaking * 1e-5, "{} after {shaking}", energy(&after[24000..]));
}

#[test]
fn grains_falling_freely_are_silent_and_landing_chick() {
    let can = Template { role: Role::Launched, ..shaker(Role::Launched) };
    let mut world = on_oak(&[(0, can), (1, rice(Material::Oak))]);
    world.launch(dropped(0, [2.5, 2.0, 1.0], 0.0, [0.0; 3]));
    // Falling, 0.4 s from a metre: nothing among them stirs.
    let falling = run(&mut world, 18000);
    let stirred = world.bodies.iter().find(|b| b.live && b.form == Shape::Shell).map(|b| b.grains.agitation).unwrap();
    assert!(stirred < 1e-6, "stirred to {stirred} falling");
    assert!(energy(&falling) < 1e-20, "{}", energy(&falling));
    let landing = run(&mut world, 9600);
    assert!(energy(&landing) > 1e-6, "{}", energy(&landing));
}

#[test]
fn steel_shot_rings_its_shaker_harder_than_seeds() {
    let loud = |material: Material| {
        let mut world = world_of(&[(0, shaker(Role::Placed)), (1, rice(material))]);
        world.set(1, rice(material));
        run(&mut world, 4800);
        energy(&shaken(&mut world, 1.0))
    };
    let (seeds, shot) = (loud(Material::Oak), loud(Material::Steel));
    assert!(shot > 3.0 * seeds, "shot {shot}, seeds {seeds}");
}

#[test]
fn grains_ring_their_shaker_and_click_beside_it() {
    // Given as a blow of no length beside its true one, a grain's blow on its shaker rang
    // nothing, and all that was heard was the grains' own clicks.
    let heard = |clicks: f32, shell: f32| {
        let mut world = world_of(&[
            (0, Template { level: shell, ..shaker(Role::Placed) }),
            (1, Template { knock: clicks, ..rice(Material::Oak) }),
        ]);
        world.set(1, Template { knock: clicks, ..rice(Material::Oak) });
        run(&mut world, 4800);
        energy(&shaken(&mut world, 1.0))
    };
    let (shell, clicks) = (heard(0.0, 1.0), heard(1.0, 0.0));
    assert!(clicks > 0.0, "the grains click");
    // The shell rung by them is the most of what a shaker sounds.
    assert!(shell > 3.0 * clicks, "shell {shell}, clicks {clicks}");
}

#[test]
fn grains_in_a_jar_that_breaks_strike_its_pieces_by_their_own_modes() {
    // A piece of a broken jar rings as a bar, whose shapes are drawn for its own few modes; a
    // grain's blow once asked them for every mode there could be, and panicked.
    let jar = Template {
        role: Role::Placed,
        shape: Shape::Tube,
        material: Material::Glass,
        size: 0.08,
        thickness: 0.003,
        modes: 8,
        place: [2.5, 2.0, 0.8],
        ..Template::default()
    };
    let mut world = world_of(&[(0, jar), (1, rice(Material::Oak))]);
    world.set(1, rice(Material::Oak));
    run(&mut world, 4800);
    world.launch(strike(0, 40.0, Material::Steel));
    let heard = run(&mut world, 96_000);
    assert!(world.broken(0) > 0);
    assert!(heard.iter().all(|[l, r]| l.is_finite() && r.is_finite()));
}
