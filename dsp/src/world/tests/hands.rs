//! Loose objects, and hands that hold what they strike.

use super::*;

fn egg(role: Role) -> Template {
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

fn beads() -> Template {
    Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Plastic,
        size: 0.004,
        modes: 3,
        within: 0,
        count: 5.0,
        roundness: 0.25,
        ..Template::default()
    }
}

/// A hand holding object 0 by note `note` of voice 0, shaking it east.
fn held(motion: Motion, speed: f64, play: f64, material: Material, note: u64) -> Launch {
    shaken(motion, speed, 0.03, 8.0, play, material, note)
}

fn shaken(motion: Motion, speed: f64, stroke: f64, rate: f64, play: f64, material: Material, note: u64) -> Launch {
    let mut launch = strike(0, speed, material);
    if let Launched::Strike { hand, .. } = &mut launch.what {
        *hand = Hand::Holds;
    }
    launch.direction = [1.0, 0.0, 0.0];
    launch.note = note;
    launch.grip = Grip { motion, stroke, rate, play, velocity: 1.0, pressure: 3.0 };
    launch
}

fn the_egg(world: &World) -> &Body {
    world.bodies.iter().find(|b| b.live && b.form == Shape::Shell).unwrap()
}

#[test]
fn a_hand_takes_a_placed_egg_there_and_back_and_its_beads_with_it() {
    // Rory: press sends it thither and releasing sends it back.
    let mut world = world_of(&[(0, egg(Role::Placed)), (1, beads())]);
    world.set(1, beads());
    run(&mut world, 48000);
    world.launch(held(Motion::ThereAndBack, 1.0, 0.0, Material::Felt, 1));
    world.follow(&[(0, 1, 261.63, true)]);
    let mut furthest = 0.0f64;
    for _ in 0..4800 {
        world.step();
        furthest = furthest.max(the_egg(&world).place[0] - 2.5);
        world.follow(&[(0, 1, 261.63, true)]);
    }
    // Out its stroke in 30 ms, and there while the key is held.
    assert!((furthest - 0.03).abs() < 1e-9, "{furthest}");
    assert!((the_egg(&world).place[0] - 2.53).abs() < 1e-9);
    world.follow(&[]);
    run(&mut world, 4800);
    let egg = the_egg(&world);
    assert_eq!(egg.place, [2.5, 2.0, 1.2], "home");
    assert!(!egg.gripped);
    // Its beads came with it, and stayed in.
    for bead in world.bodies.iter().filter(|b| b.live && b.within.is_some()) {
        assert!(length(sub(bead.place, egg.place)) < egg.radius, "a bead out");
    }
}

#[test]
fn on_and_on_a_hand_shakes_at_its_rate_and_finishes_home() {
    let mut world = world_of(&[(0, egg(Role::Placed)), (1, beads())]);
    world.set(1, beads());
    run(&mut world, 48000);
    world.launch(held(Motion::OnAndOn, 1.0, 0.0, Material::Felt, 1));
    let mut turns = 0;
    let mut last = 0.0f64;
    for _ in 0..48000 {
        world.follow(&[(0, 1, 261.63, true)]);
        world.step();
        let speed = the_egg(&world).speed[0];
        if speed * last < 0.0 {
            turns += 1;
        }
        if speed != 0.0 {
            last = speed;
        }
    }
    // 8 strokes a second, each way one, turning out and back: 7 turns between 8 strokes, and
    // as many out as back.
    assert!((7..=8).contains(&turns), "{turns} turns in a second");
    world.follow(&[]);
    let mut done = None;
    for i in 0..48000 {
        world.step();
        if done.is_none() && !the_egg(&world).gripped {
            done = Some(i);
        }
    }
    let done = done.expect("let go");
    assert!(done <= 2 * 6000 + 10, "home within two strokes, after {done} samples");
    assert_eq!(the_egg(&world).place, [2.5, 2.0, 1.2]);
}

#[test]
fn a_loose_object_hangs_until_struck_and_comes_home_as_it_says() {
    // Rory: the ability for struck objects to bounce or roll away rather than just staying
    // where they are.
    for returns in [Returns::AtRest, Returns::NextNote, Returns::Stays] {
        let ball = Template {
            role: Role::Loose,
            shape: Shape::Ball,
            material: Material::Rubber,
            size: 0.06,
            modes: 4,
            place: [2.5, 2.0, 1.0],
            returns,
            ..Template::default()
        };
        let mut world = on_oak(&[(0, ball)]);
        run(&mut world, 24000);
        let home = [2.5, 2.0, 1.0];
        let ball = |w: &World| w.bodies.iter().find(|b| b.live && b.loose).unwrap().clone();
        assert_eq!(ball(&world).place, home, "hangs where it is put");
        assert!(ball(&world).asleep);
        // Struck from above and to the side, it flies down and away.
        // Struck by a 300 g block: a 3 cm oak ball of its own 10 g gives a 120 g rubber ball
        // under half a metre a second.
        let mut blow = strike(0, 4.0, Material::Oak);
        if let Launched::Strike { mass, .. } = &mut blow.what {
            *mass = 0.3;
        }
        blow.direction = unit([0.6, 0.0, 0.8], [0.0, 0.0, 1.0]);
        world.launch(blow);
        run(&mut world, 9600);
        assert!(length(sub(ball(&world).place, home)) > 0.3, "flew off");
        // A rubber ball rolls on for some ten seconds, slowed by its rolling.
        run(&mut world, 30 * 48000);
        let rested = ball(&world);
        match returns {
            Returns::AtRest => assert!(rested.place == home && rested.asleep, "home once at rest: {:?}", rested.place),
            _ => assert!(rested.place[2] < 0.1, "lies on the floor: {:?}", rested.place),
        }
        // The next note brings it home where it says so.
        let mut tap = strike(0, 0.5, Material::Felt);
        tap.direction = [0.0, 0.0, 1.0];
        world.launch(tap);
        let after = ball(&world);
        match returns {
            Returns::Stays => assert!(after.place[2] < 0.1),
            _ => assert_eq!(after.place, home),
        }
    }
}

#[test]
fn an_egg_held_loosely_knocks_against_the_hand_and_held_firmly_does_not() {
    // A free egg in a hand: with play, it knocks against it at each turn, a blow of the hand's
    // material, which is told as a hit; held firmly, it only follows.
    let knocks = |play: f64, material: Material| {
        let mut world = world_of(&[(0, egg(Role::Loose))]);
        run(&mut world, 4800);
        // Shaken hard, 6 cm 12 times a second, the hand at over a metre a second.
        world.launch(shaken(Motion::OnAndOn, 1.0, 0.06, 12.0, play, material, 1));
        let mut hits = 0;
        let mut furthest = 0.0f64;
        for _ in 0..48000 {
            world.follow(&[(0, 1, 261.63, true)]);
            world.step();
            furthest = furthest.max(length(sub(the_egg(&world).place, [2.5, 2.0, 1.2])));
            world.take(|h| hits += usize::from(h.kind == HappeningKind::Hit && h.one == 1));
        }
        (hits, furthest)
    };
    let (firm, firm_reach) = knocks(0.0, Material::Felt);
    // A centimetre's play, across which the egg arrives at the hand's turn fast enough to be told
    // as a hit, over 0.3 m/s.
    let (loose, loose_reach) = knocks(0.01, Material::Oak);
    assert_eq!(firm, 0);
    // Each stroke's turn a knock, and a smaller one as it bounces off: some 24 in a second.
    assert!(loose >= 20, "{loose} knocks in a second of 12 strokes");
    // It goes where the hand takes it, within a few millimetres as the spring follows, and no
    // further than half its play beyond.
    assert!(firm_reach < 0.063 && firm_reach > 0.057, "{firm_reach}");
    assert!(loose_reach < 0.063 + 0.005, "{loose_reach}");
}

#[test]
fn a_silent_object_meets_everything_unheard_and_an_invisible_one_only_what_is_inside_it() {
    // Rory: an invisible object is only possible right now if you shatter a shaker, but they
    // could be useful in general.
    let box_of = |presence: Presence| Template {
        role: Role::Placed,
        shape: Shape::Shell,
        material: Material::Oak,
        size: 0.3,
        thickness: 0.01,
        modes: 8,
        place: [2.5, 2.0, 1.0],
        presence,
        ..Template::default()
    };
    let marble = Template {
        role: Role::Inside,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.02,
        modes: 3,
        within: 0,
        count: 3.0,
        ..Template::default()
    };
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Rubber,
        size: 0.06,
        modes: 4,
        ..Template::default()
    };
    for presence in [Presence::Heard, Presence::Silent, Presence::Invisible] {
        let mut world = on_oak(&[(0, box_of(presence)), (1, marble), (2, ball)]);
        world.set(1, marble);
        run(&mut world, 24000);
        // A ball thrown down onto the box from above.
        world.launch(Launch {
            what: Launched::Throw { object: 2, from: [2.5, 2.0, 1.6], short_of: None },
            ..dropped(2, [2.5, 2.0, 1.6], 3.0, [0.0; 3])
        });
        let mut box_hit = false;
        let mut lowest = f64::INFINITY;
        for _ in 0..24000 {
            world.step();
            world.take(|h| {
                box_hit |= h.kind == HappeningKind::Hit && (h.one == 1 || h.other == 1) && (h.one == 3 || h.other == 3)
            });
            if let Some(b) = world.bodies.iter().find(|b| b.live && b.object == 2 && b.kind == Kind::Free) {
                lowest = lowest.min(b.place[2]);
            }
        }
        let shell = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
        // What is inside stays inside, whatever it is.
        for m in world.bodies.iter().filter(|b| b.live && b.within.is_some()) {
            assert!(length(sub(m.place, shell.place)) < shell.radius, "{presence:?}: a marble out");
        }
        match presence {
            // Met and heard: the ball lands on it, which rings.
            Presence::Heard => assert!(box_hit && lowest > 1.1 && shell.peak > 0.0, "{presence:?}"),
            // Met, its hit told, and unheard.
            Presence::Silent => assert!(box_hit && lowest > 1.1 && shell.peak == 0.0, "{presence:?}"),
            // Passed through, to the floor.
            Presence::Invisible => {
                assert!(!box_hit && lowest < 0.1 && shell.peak == 0.0, "{presence:?}: lowest {lowest}")
            }
        }
    }
}

#[test]
fn a_rolling_hand_strikes_at_its_rate_while_held_and_stops_when_let_go() {
    // A marimba's tremolo, a snare's roll: struck again and again while the key is held.
    let bar = Template {
        role: Role::Placed,
        shape: Shape::Bar,
        material: Material::Oak,
        size: 0.4,
        thickness: 0.02,
        modes: 4,
        place: [2.5, 2.0, 0.8],
        ..Template::default()
    };
    let mut world = world_of(&[(0, bar)]);
    let mut roll = strike(0, 2.0, Material::Rubber);
    if let Launched::Strike { hand, from, .. } = &mut roll.what {
        *hand = Hand::Rolls;
        *from = [2.5, 2.0, 1.0];
    }
    roll.grip.rate = 12.0;
    world.launch(roll);
    let mut strokes = Vec::new();
    for n in 0..72000 {
        world.follow(&[(0, 1, 261.63, n < 48000)]);
        world.step();
        world.take(|h| {
            if h.kind == HappeningKind::Hit && (h.one == 1 || h.other == 1) {
                strokes.push(n);
            }
        });
    }
    // 12 in the second the key is held, and none after.
    assert!((11..=13).contains(&strokes.len()), "{} strokes: {strokes:?}", strokes.len());
    assert!(strokes.iter().all(|&n| n < 48000 + 4800));
    // A little apart in time, as hands are, and near their rate.
    let gaps: Vec<usize> = strokes.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.iter().all(|&g| (3600..=4400).contains(&g)), "{gaps:?}");
    assert!(gaps.iter().any(|&g| g != gaps[0]), "a machine's: {gaps:?}");
}

#[test]
fn a_rolled_plate_wobbles_no_louder_for_being_struck_again_and_again() {
    // Andrew Gillespie: a thin steel plate rolled with a wobble of 2 came out 21 dB louder than
    // with none, as noise. Each blow added its kick to the wobble's depth whenever it came; a
    // swing kicked out of step with itself swings less.
    let rolled = |wobble: f32| {
        let plate = Template {
            role: Role::Placed,
            shape: Shape::Plate,
            material: Material::Steel,
            size: 0.4,
            thickness: 0.001,
            modes: 8,
            wobble,
            place: [2.5, 2.0, 0.8],
            ..Template::default()
        };
        let mut world = world_of(&[(0, plate)]);
        let mut roll = strike(0, 2.0, Material::Felt);
        if let Launched::Strike { hand, from, .. } = &mut roll.what {
            *hand = Hand::Rolls;
            *from = [2.5, 2.0, 1.0];
        }
        roll.grip.rate = 8.0;
        world.launch(roll);
        let mut heard = Vec::new();
        for n in 0..96000 {
            world.follow(&[(0, 1, 261.63, n < 72000)]);
            heard.push(world.step());
        }
        energy(&heard)
    };
    let (still, wobbling) = (rolled(0.0), rolled(2.0));
    assert!(wobbling < 2.0 * still && wobbling > 0.5 * still, "{wobbling} against {still}");
}

#[test]
fn a_bowl_rubbed_round_its_rim_sings_and_grows_and_falls_quiet_when_let_go() {
    // Rory: another hand mode, for singing bowls. A brass bowl 16 cm across, its rim rubbed by
    // an oak stick pressing 10 N, drawn round slowly at 0.1 m/s, as a bowl is played: its
    // friction, sticking and slipping, sets it ringing at its own pitch, coming up over seconds.
    // Drawn faster, 0.3 m/s, its friction hardly falls with the slip there, and it never comes up,
    // as a bowl rubbed too fast does not.
    let bowl = Template {
        role: Role::Placed,
        shape: Shape::Bowl,
        material: Material::Brass,
        size: 0.16,
        thickness: 0.004,
        modes: 6,
        place: [2.5, 2.0, 0.8],
        ..Template::default()
    };
    let mut world = world_of(&[(0, bowl)]);
    run(&mut world, 4800);
    let mut rub = strike(0, 0.1, Material::Oak);
    if let Launched::Strike { hand, .. } = &mut rub.what {
        *hand = Hand::Rubs;
    }
    rub.grip.pressure = 10.0;
    world.launch(rub);
    let mut held = Vec::new();
    for _ in 0..3 * 48000 {
        world.follow(&[(0, 1, 261.63, true)]);
        held.push(world.step());
    }
    let (first, last) = (energy(&held[..48000]), energy(&held[96000..]));
    assert!(first > 1e-6, "it sings: {first}");
    assert!(last > first, "and grows as it is rubbed: {first} then {last}");
    world.follow(&[]);
    // Let go, it rings on and dies as a struck brass bowl does: long.
    let after = run(&mut world, 48000);
    assert!(energy(&after) > 0.1 * energy(&held[96000..]), "rings on");
    // Its pitch is its own: the lowest mode's, as its zero crossings count it.
    let lowest = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap().mode_hertz(0);
    let crossings = after.windows(2).filter(|w| (w[0][0] < 0.0) != (w[1][0] < 0.0)).count() as f64 / 2.0;
    assert!((crossings / lowest - 1.0).abs() < 0.2, "{crossings} crossings a second, its lowest mode {lowest} Hz");
}

#[test]
fn a_hand_resting_on_a_ringing_bar_damps_it_and_lifted_lets_it_ring() {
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
    let rung = |damped: bool| {
        let mut world = world_of(&[(0, bar)]);
        let mut blow = strike(0, 2.0, Material::Rubber);
        if let Launched::Strike { from, .. } = &mut blow.what {
            *from = [2.5, 2.0, 1.0];
        }
        world.launch(blow);
        run(&mut world, 4800);
        if damped {
            let mut hand = strike(0, 0.0, Material::Felt);
            if let Launched::Strike { hand: h, .. } = &mut hand.what {
                *h = Hand::Damps;
            }
            hand.note = 2;
            world.launch(hand);
        }
        let mut heard = Vec::new();
        for _ in 0..24000 {
            world.follow(&[(0, 2, 261.63, damped)]);
            heard.push(world.step());
        }
        energy(&heard[12000..])
    };
    let (free, damped) = (rung(false), rung(true));
    assert!(damped < free / 100.0, "damped {damped}, ringing {free}");
}
