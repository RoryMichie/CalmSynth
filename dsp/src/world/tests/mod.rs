use super::*;
use crate::air::Technique;

const RATE: f64 = 48_000.0;

fn world_of(templates: &[(usize, Template)]) -> World {
    let objects = std::array::from_fn(|k| {
        let t = templates.iter().find(|(j, _)| *j == k).map_or(Template::default(), |(_, t)| *t);
        (Arc::new(Shaped::new(t.shape, t.modes, None)), None)
    });
    let mut world = World::new(Making { rate: RATE, most_bodies: 24, objects });
    for &(k, t) in templates {
        world.set(k, t);
    }
    world
}

fn strike(object: usize, speed: f64, striker: Material) -> Launch {
    Launch {
        what: Launched::Strike {
            object,
            from: [2.5, 1.5, 1.0],
            point: 0.3,
            striker: Striker::Ball,
            material: striker,
            size: 0.03,
            mass: 0.0,
            hand: Hand::Lifts,
        },
        direction: [0.0, 0.0, 1.0],
        speed,
        distance: 0.0,
        key: 60,
        frequency: 261.63,
        voice: 0,
        note: 1,
        spin: [0.0; 3],
        lifting: 0.0,
        grip: Grip::default(),
        striker_silent: false,
    }
}

fn run(world: &mut World, samples: usize) -> Vec<[f32; 2]> {
    (0..samples).map(|_| world.step()).collect()
}

fn energy(heard: &[[f32; 2]]) -> f64 {
    heard.iter().map(|[l, r]| f64::from(l * l + r * r)).sum()
}

fn bowl(elevation: f32) -> Template {
    Template {
        role: Role::Launched,
        shape: Shape::Bowl,
        material: Material::Aluminium,
        size: 0.16,
        thickness: 0.0015,
        modes: 6,
        mouth_elevation: elevation,
        ..Template::default()
    }
}

fn on_oak(templates: &[(usize, Template)]) -> World {
    let mut world = world_of(templates);
    let mut room = Room::default();
    room.surfaces[0] = Some(Material::Oak);
    world.set_room(room);
    world
}

fn dropped(object: usize, from: [f64; 3], speed: f64, spin: [f64; 3]) -> Launch {
    Launch {
        what: Launched::Throw { object, from, short_of: None },
        direction: [0.0, 0.0, -1.0],
        speed,
        spin,
        ..strike(0, 0.0, Material::Steel)
    }
}

mod bars;
mod bowls;
mod breaking;
mod falling;
mod glide;
mod grains;
mod hands;
mod inside;
mod regressions;
mod rolling;
mod turning;
