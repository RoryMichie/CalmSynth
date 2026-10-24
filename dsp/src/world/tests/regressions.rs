//! Things that went wrong once, each held here.

use super::*;

#[test]
fn a_bowl_dropped_on_a_bowl_clangs_and_never_blasts() {
    // Where one bowl takes another's mouth for what its own faces, the slit between them came
    // and went at once, and pushed all the air between in a sample: 1900 Pa at a metre.
    let mut world = on_oak(&[(0, bowl(85.0)), (1, bowl(-80.0))]);
    world.launch(dropped(0, [2.5, 2.0, 0.6], 1.0, [0.0; 3]));
    run(&mut world, 48000);
    world.launch(dropped(1, [2.5, 2.0, 0.6], 1.0, [0.0; 3]));
    let loudest = run(&mut world, 48000).iter().fold(0.0f32, |most, [l, r]| most.max(l.abs()).max(r.abs()));
    assert!(loudest > 5.0 && loudest < 100.0, "{loudest} Pa");
}

#[test]
fn a_thin_lid_dropped_on_concrete_bounces_no_higher_than_it_fell_and_settles() {
    // A shell this thin bends a long way when it lands and buzzes on its rim as it settles,
    // which a contact timed by the body's mass alone, begun from the rigid gap alone, or
    // whose damping could take the push away, would blow up on.
    for thrown in [1.2, 3.0, 10.0] {
        let lid = Template {
            role: Role::Launched,
            shape: Shape::Shell,
            material: Material::Aluminium,
            size: 0.22,
            thickness: 0.001,
            modes: 6,
            spin: 3.0,
            ..Template::default()
        };
        let mut world = world_of(&[(0, lid)]);
        let mut room = Room::default();
        room.surfaces[0] = Some(Material::Concrete);
        world.set_room(room);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [2.5, 2.0, 0.6], short_of: None },
            direction: [0.0, 0.17, -0.98],
            speed: thrown,
            ..strike(0, 0.0, Material::Steel)
        });
        let falls_at = (thrown * thrown + 2.0 * 9.81 * 0.6).sqrt();
        let mut loudest = 0.0f32;
        for _ in 0..(4.0 * RATE) as usize {
            let [l, r] = world.step();
            loudest = loudest.max(l.abs()).max(r.abs());
            for body in world.bodies.iter().filter(|b| b.live && b.kind == Kind::Free) {
                assert!(length(body.speed) < falls_at * 1.05, "at {thrown}: {:?}", body.speed);
                assert!(body.place[2] < 0.7 + thrown * thrown / 19.6 && body.place[2] > 0.05, "{:?}", body.place);
            }
        }
        assert!(loudest < 100.0 * thrown as f32, "at {thrown}: {loudest} Pa");
    }
}

#[test]
fn a_ball_launched_only_and_struck_from_the_east_flies_west() {
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Shell,
        material: Material::Steel,
        size: 0.06,
        thickness: 0.001,
        ..Template::default()
    };
    let block = Template {
        role: Role::Launched,
        shape: Shape::Bar,
        material: Material::Oak,
        size: 0.4,
        thickness: 0.04,
        ..Template::default()
    };
    let mut world = world_of(&[(0, ball), (1, block)]);
    world.launch(Launch {
        what: Launched::Strike {
            object: 0,
            from: [2.5, 2.0, 1.5],
            point: 0.5,
            striker: Striker::Object(1),
            material: Material::Oak,
            size: 0.0,
            mass: 0.0,
            hand: Hand::Lifts,
        },
        direction: [1.0, 0.0, 0.0],
        speed: 5.0,
        ..strike(0, 5.0, Material::Oak)
    });
    run(&mut world, 2400);
    // The ball has gone west, at most as fast as the block met it, as they part no faster.
    let ball = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free && b.form == Shape::Shell).unwrap();
    assert!(ball.speed[0] < -3.0 && ball.place[0] < 2.4, "{:?} {:?}", ball.speed, ball.place);
}

#[test]
fn sticks_hammering_bells_leave_no_contact_behind_once_they_are_lifted() {
    // A lifted stick rings on where it stopped, its surface swinging further than the gap
    // it left: its contacts once never parted, pushing forever and worked 64 times a sample.
    let bell = Template {
        role: Role::Keys,
        shape: Shape::Shell,
        material: Material::Brass,
        thickness: 0.003,
        tuned: true,
        strength: 5.0,
        spacing: 0.02,
        ..Template::default()
    };
    let mut world = world_of(&[(0, bell)]);
    for n in 0..24u64 {
        let key = [60, 64, 67, 62][n as usize % 4];
        world.launch(Launch {
            what: Launched::Strike {
                object: 0,
                from: [2.5, 1.5, 1.0],
                point: 0.3,
                striker: Striker::Stick,
                material: Material::Oak,
                size: 0.3,
                mass: 0.0,
                hand: Hand::Lifts,
            },
            direction: [0.0, -0.87, 0.5],
            speed: 25.0,
            key,
            note: n + 1,
            ..strike(0, 25.0, Material::Oak)
        });
        run(&mut world, 3000);
    }
    run(&mut world, 48_000);
    // Pieces chipped off the sticks may still be sliding on the floor; nothing touches a bell.
    let on_bells = world.contacts.iter().filter(|c| c.live && world.bodies[c.b].kind == Kind::Key).count();
    assert_eq!(on_bells, 0);
}

#[test]
fn a_soft_shell_driven_into_the_floor_bounces_and_never_goes_through_it() {
    // A thin rubber shell's lowest mode is so soft that, linear, it bends further than the
    // shell is wide: its centre once sank past the floor, which then pushed it on down.
    let shell = Template {
        role: Role::Launched,
        shape: Shape::Shell,
        material: Material::Rubber,
        size: 0.067,
        thickness: 0.003,
        modes: 4,
        ..Template::default()
    };
    for speed in [3.0, 9.0, 30.0] {
        let mut world = world_of(&[(0, shell)]);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [2.5, 2.0, 1.0], short_of: None },
            direction: [0.0, 0.0, -1.0],
            speed,
            ..strike(0, 0.0, Material::Rubber)
        });
        let mut highest_after = 0.0f64;
        let mut landed = false;
        for _ in 0..(2.0 * RATE) as usize {
            world.step();
            let Some(place) = world.free_places().next() else { break };
            assert!(place[2] > 0.0, "at {speed}: {place:?}");
            landed |= place[2] < 0.05;
            if landed {
                highest_after = highest_after.max(place[2]);
            }
        }
        assert!(landed && highest_after > 0.1, "at {speed}: {highest_after}");
    }
}

#[test]
fn a_racket_that_strikes_a_ball_is_lifted_whichever_was_found_first() {
    // Struck from above, the ball is made before the racket and so is found first of the
    // pair: the hand once lifted the ball and left the racket to fly on into the floor.
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Rubber,
        size: 0.067,
        ..Template::default()
    };
    let racket = Template {
        role: Role::Launched,
        shape: Shape::Formula,
        material: Material::Aluminium,
        size: 0.27,
        thickness: 0.012,
        breaks: Some(Failure::Never),
        ..Template::default()
    };
    let mut world = world_of(&[(0, ball), (1, racket)]);
    world.launch(Launch {
        what: Launched::Strike {
            object: 0,
            from: [2.5, 2.0, 2.0],
            point: 0.5,
            striker: Striker::Object(1),
            material: Material::Oak,
            size: 0.0,
            mass: 0.0,
            hand: Hand::Lifts,
        },
        direction: [0.0, -0.3, 0.95],
        speed: 20.0,
        ..strike(0, 20.0, Material::Oak)
    });
    let mut hits = Vec::new();
    for _ in 0..(1.5 * RATE) as usize {
        world.step();
        world.take(|h| hits.push(h));
    }
    assert!(hits.iter().any(|h| h.one == 1 && h.other == 301), "{hits:?}");
    assert!(!hits.iter().any(|h| h.one == 2 && h.other == 301), "{hits:?}");
}

#[test]
fn a_pane_lies_as_a_slab_a_ball_dropped_anywhere_on_it_shatters_it() {
    let pane = Template {
        role: Role::Placed,
        shape: Shape::Plate,
        material: Material::Glass,
        size: 1.0,
        thickness: 0.006,
        modes: 8,
        strength: 0.5,
        place: [2.5, 2.0, 0.6],
        ..Template::default()
    };
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.04,
        ..Template::default()
    };
    // A metre wide by 0.75 either side of the middle east to west, half a metre north and south.
    for (x, y, on) in [(2.5, 2.0, true), (2.8, 2.3, true), (3.1, 1.7, true), (3.4, 2.0, false), (2.5, 2.6, false)] {
        let mut world = world_of(&[(0, ball), (1, pane)]);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [x, y, 2.0], short_of: None },
            direction: [0.0, 0.0, -1.0],
            speed: 2.0,
            ..strike(0, 0.0, Material::Steel)
        });
        let mut shattered = false;
        for _ in 0..(1.5 * RATE) as usize {
            world.step();
            world.take(|h| shattered |= h.kind == HappeningKind::Shattered);
        }
        assert_eq!(shattered, on, "dropped at {x}, {y}");
    }
}

#[test]
fn a_hard_ball_keeps_its_restitution_off_a_hard_wall_and_loses_a_little_as_it_yields() {
    // Worked in steps, a contact once moved its bodies by their speed at the sample's end,
    // and a steel ball kept 0.56 of its speed off a steel wall at 6 m/s, though 0.91 at 1.8.
    // Past some 2.6 m/s steel yields (Thornton), and keeps less as it goes faster, as
    // Goldsmith measured hardened steel balls on steel: some 0.9 at 1 m/s, 0.7 at 10, 0.6 at 30.
    let mut kept = Vec::new();
    let ball = Template {
        role: Role::Launched,
        shape: Shape::Ball,
        material: Material::Steel,
        size: 0.06,
        modes: 3,
        ..Template::default()
    };
    for speed in [2.0, 6.0, 20.0] {
        let mut world = world_of(&[(0, ball)]);
        world.set_room(Room { size: [4.0, 4.0, 3.0], surfaces: [Some(Material::Steel); 6] });
        world.set_gravity(0.0);
        world.launch(Launch {
            what: Launched::Throw { object: 0, from: [2.0, 2.0, 1.5], short_of: None },
            direction: [1.0, 0.0, 0.0],
            speed,
            ..strike(0, 0.0, Material::Steel)
        });
        // Off the east wall and back toward the west.
        for _ in 0..(2.5 / speed * RATE) as usize {
            world.step();
        }
        let after = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free).unwrap().speed[0];
        kept.push(-after / speed);
    }
    assert!(kept[0] > 0.78 && kept[0] < 0.95, "{kept:?}");
    assert!(kept.windows(2).all(|w| w[1] < w[0]) && kept[2] > 0.5, "{kept:?}");
}

#[test]
fn a_world_takes_the_memory_it_says() {
    let size = World::memory(RATE, 24);
    assert!(size > 0);
}

#[test]
fn a_ringing_shell_hops_on_the_floor_by_its_ringing_and_gains_nothing() {
    // A thin steel shell landing hard puts nearly all it had into ringing, and lying on the
    // floor hops on it for half a second, each hop as fast as the last, as a pot lid dropped
    // dances: a contact only pushes, so a surface ringing against the floor kicks the body up.
    // What it has, moving and ringing, never grows between its contacts, and is less at every
    // landing (seen while the loose kit was made, 21 October 2026).
    // A tube, as a pot lid's rim rings: a closed steel ball at 440 Hz is 2.6 m across.
    let shell = Template {
        role: Role::Launched,
        shape: Shape::Tube,
        material: Material::Steel,
        thickness: 0.001,
        modes: 6,
        tuned: true,
        ..Template::default()
    };
    let mut world = on_oak(&[(0, shell)]);
    world.launch(Launch { frequency: 440.0, ..dropped(0, [2.5, 2.0, 0.5], 5.0, [0.0; 3]) });
    let energy = |world: &World| {
        let b = world.bodies.iter().find(|b| b.live && b.kind == Kind::Free)?;
        let modal = b.mass / 4.0 / b.hollow();
        let ringing: f64 = (0..b.modes)
            .map(|m| 0.5 * modal * f64::from(b.w[m]).powi(2) * f64::from(b.re[m].powi(2) + b.im[m].powi(2)))
            .sum();
        Some(0.5 * b.mass * dot(b.speed, b.speed) + b.mass * 9.81 * (b.place[2] - b.radius) + ringing)
    };
    // A landing's is what it had in the air the sample before, as in the sample it lands some
    // of it is already in the contact's squeeze, which is not counted here, and the deeper it
    // lands the more.
    let (mut last, mut aloft, mut landings, mut hops) = (None::<f64>, 0.0, Vec::new(), 0);
    for _ in 0..2 * 48000 {
        world.step();
        let mut landed = false;
        world.take(|h| landed |= h.kind == HappeningKind::Hit);
        let Some(now) = energy(&world) else { break };
        if landed {
            landings.push(aloft);
            hops += 1;
        }
        if world.contacts.iter().any(|c| c.live) {
            last = None;
            continue;
        }
        if let Some(was) = last {
            assert!(now <= was * (1.0 + 1e-9), "{now} J after {was} J between contacts");
        }
        last = Some(now);
        aloft = now;
    }
    // Three as a tube, heavier for its length than the sphere it was, which hopped four times;
    // two since every mode of a ring meets the floor, where the odd ones met it at a node.
    assert!(hops >= 2, "{hops} hops");
    assert!(landings.windows(2).all(|w| w[1] < w[0]), "{landings:?}");
}



#[test]
fn coupled_modes_trade_their_sound_at_the_coupling_s_rate() {
    // Andrew Gillespie: a plate coupled at 0 to 10 Hz rang the same. Each pair's energy goes
    // from one to the other and back, a whole trade at the coupling's rate: at 2 Hz, the lowest
    // fades and swells twice in a second, where uncoupled it only falls.
    let lowest = |coupling: f32| {
        let plate = Template {
            role: Role::Placed,
            shape: Shape::Plate,
            material: Material::Steel,
            modes: 8,
            coupling,
            tuned: true,
            place: [2.5, 2.0, 0.8],
            ..Template::default()
        };
        let mut world = world_of(&[(0, plate)]);
        world.launch(strike(0, 1.0, Material::Felt));
        let mut amplitudes = Vec::new();
        for n in 0..48000 {
            world.step();
            if n % 480 == 0 && n >= 2400 {
                let b = world.bodies.iter().find(|b| b.live && b.kind == Kind::Placed).unwrap();
                amplitudes.push(f64::from(b.re[0].hypot(b.im[0])));
            }
        }
        amplitudes
    };
    let still = lowest(0.0);
    assert!(still.windows(2).all(|w| w[1] <= w[0] * 1.001), "{still:?}");
    let coupled = lowest(2.0);
    let most = coupled.iter().copied().fold(0.0, f64::max);
    // Its dips, and the swells after them.
    let dips = coupled.windows(3).filter(|w| w[1] < w[0] && w[1] <= w[2] && w[1] < 0.3 * most).count();
    assert!((2..=3).contains(&dips), "{dips} dips: {coupled:?}");
}

#[test]
fn steel_pressed_past_its_limit_pushes_less_than_hertz_and_gives_back_less_than_it_took() {
    // Thornton (1997): a 6 cm steel ball on steel, pressed to ten times where it yields and back.
    let p = 5e9;
    let r: f64 = 0.015;
    let stiff = 1.1e11;
    let hertz = 4.0 / 3.0 * stiff * r.sqrt();
    let start = r * (std::f64::consts::PI * p / (2.0 * stiff)).powi(2);
    let mut contact = Contact { yields: p, radius: r, hertz, ..Contact::NONE };
    let at = |contact: &mut Contact, d: f64| {
        let spring = hertz * d * d.sqrt();
        let (push, deepest, most) = World::yielded(contact, spring);
        contact.deepest = deepest;
        contact.deepest_push = most;
        (spring, push)
    };
    let steps = 1000;
    let (mut taken, mut given) = (0.0, 0.0);
    let mut last = 0.0;
    for n in 1..=steps {
        let d = 10.0 * start * n as f64 / steps as f64;
        let (spring, push) = at(&mut contact, d);
        if d <= start {
            assert!((push / spring - 1.0).abs() < 1e-9, "elastic below the limit");
        }
        taken += push * (d - last);
        last = d;
    }
    let (spring, push) = at(&mut contact, 10.0 * start);
    assert!(push < 0.6 * spring, "{push} {spring}");
    let mut dent = None;
    for n in (0..steps).rev() {
        let d = 10.0 * start * n as f64 / steps as f64;
        let (_, push) = at(&mut contact, d);
        given += push * (last - d);
        last = d;
        if push == 0.0 && dent.is_none() {
            dent = Some(d);
        }
    }
    assert!(dent.is_some_and(|d| d > start), "{dent:?}");
    assert!(given < 0.8 * taken && given > 0.1 * taken, "{given} of {taken}");
}
