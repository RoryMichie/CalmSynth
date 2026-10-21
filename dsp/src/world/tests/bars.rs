//! Keys' bars struck by sticks, and chords in a full room.

use super::*;

/// Glass bars 2 cm thick, so 6 cm wide, one for each key 2 cm apart: each overlaps two
/// neighbours a side, as Rory's bells did.
fn bells() -> Template {
    Template {
        role: Role::Keys,
        shape: Shape::Bar,
        material: Material::Glass,
        tuned: true,
        thickness: 0.02,
        spacing: 0.02,
        place: [2.5, 2.5, 0.8],
        ..Template::default()
    }
}

/// A stick struck up at `key`'s bell at `speed`.
fn rung(key: u8) -> Launch {
    Launch {
        what: Launched::Strike {
            object: 0,
            from: [2.5, 1.5, 1.0],
            point: 0.5,
            striker: Striker::Stick,
            material: Material::Rubber,
            size: 0.2,
            mass: 0.001,
            hand: Hand::Lifts,
        },
        direction: [0.0, 0.0, -1.0],
        key,
        frequency: 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0),
        ..strike(0, 2.0, Material::Rubber)
    }
}

/// The keys the stick hit, in order.
fn sticks_hit(world: &mut World) -> Vec<u8> {
    let mut keys = Vec::new();
    world.take(|happening| {
        if happening.kind == HappeningKind::Hit && (happening.one == 202 || happening.other == 202) {
            keys.extend(happening.key);
        }
    });
    keys
}

#[test]
fn a_keys_stick_rings_its_own_bar_alone_though_its_neighbours_overlap_it() {
    let mut world = world_of(&[(0, bells())]);
    for key in 60..68 {
        world.launch(rung(key));
    }
    run(&mut world, (0.2 * RATE) as usize);
    let mut hit = sticks_hit(&mut world);
    hit.sort_unstable();
    assert_eq!(hit, (60..68).collect::<Vec<u8>>());
}

#[test]
fn with_the_room_full_of_bars_every_note_of_a_chord_is_struck() {
    // 24 bodies, 6 the surfaces: 30 keys played one by one fill it with bars, which stay.
    let mut world = world_of(&[(0, bells())]);
    for key in 30..60 {
        world.launch(rung(key));
        run(&mut world, (0.05 * RATE) as usize);
    }
    sticks_hit(&mut world);
    // A chord at one sample: each note's bar and stick are silent as they are made, and were
    // the quietest, the next note's to take.
    for key in [72, 76, 79, 84, 88, 91] {
        world.launch(rung(key));
    }
    run(&mut world, (0.2 * RATE) as usize);
    let mut hit = sticks_hit(&mut world);
    hit.sort_unstable();
    assert_eq!(hit, vec![72, 76, 79, 84, 88, 91]);
}
