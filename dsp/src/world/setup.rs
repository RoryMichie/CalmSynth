//! Making a world and setting what it holds: the room, the listener, the objects, the notes, and
//! the launches.

use super::*;

impl World {
    /// The bytes a world of `most_bodies` bodies takes beyond its shapes' tables, at `rate`.
    pub fn memory(rate: f64, most_bodies: usize) -> usize {
        let bodies = most_bodies.max(SURFACES + OBJECTS + 2);
        bodies * size_of::<Body>()
            + MOST_CONTACTS * size_of::<Contact>()
            + OBJECTS * 128 * size_of::<Damage>()
            + OBJECTS * size_of::<Arc<Shaped>>()
            + OBJECTS * size_of::<Option<Arc<[f32]>>>()
            + Air::memory(rate, bodies)
    }

    /// A world, its objects not yet placed: [`World::set`] places them. It allocates.
    pub fn new(making: Making) -> Self {
        let bodies = making.most_bodies.max(SURFACES + OBJECTS + 2);
        // Made now if they are not yet, so that nothing is made while the world plays.
        extras();
        let mut shapes = Vec::with_capacity(OBJECTS);
        let mut levels = Vec::with_capacity(OBJECTS);
        for (shape, level) in making.objects.iter() {
            shapes.push(Arc::clone(shape));
            levels.push(level.clone());
        }
        let empty = Body::empty();
        let mut world = Self {
            rate: making.rate,
            now: 0,
            shapes: shapes.into_boxed_slice(),
            levels: levels.into_boxed_slice(),
            templates: [Template::default(); OBJECTS],
            bodies: vec![empty; bodies].into_boxed_slice(),
            contacts: vec![Contact::NONE; MOST_CONTACTS].into_boxed_slice(),
            damage: vec![Damage::NONE; OBJECTS * 128].into_boxed_slice(),
            air: Air::new(making.rate, bodies),
            room: Room::default(),
            gravity: 9.81,
            random: 0x2545_F491_4F6C_DD1D,
            happenings: [None; HAPPENINGS],
            told: 0,
            events: [0; OBJECTS],
            hit_speeds: [0.0; OBJECTS],
            held: [None; OBJECTS],
            #[cfg(test)]
            worked: 0,
            surface_hits: [false; SURFACES],
            surface_speeds: [0.0; SURFACES],
            inputs: [0.0; OBJECTS],
            live_contacts: 0,
            heaviest: HEAVIEST,
            tunings: [Tuning::default(); SURFACES],
            grips: [Gripping::NONE; MOST_GRIPS],
            rolls: [Rolling::NONE; MOST_ROLLS],
            rubs: [Rubbing::NONE; MOST_RUBS],
            damps: [None; MOST_RUBS],
        };
        world.set_room(Room::default());
        world
    }

    /// Sets the room, its surfaces made bodies again where their materials changed.
    pub fn set_room(&mut self, room: Room) {
        let changed = room.surfaces != self.room.surfaces || !self.bodies[0].live;
        self.room = room;
        if changed {
            for face in 0..SURFACES {
                self.make_surface(face);
            }
        }
        self.air.set_room(&self.room);
    }

    pub fn set_listener(&mut self, listener: Listener) {
        self.air.set_listener(listener);
    }

    /// How surface `face` rings, from the next retuning.
    pub fn set_tuning(&mut self, face: usize, tuning: Tuning) {
        let tuning = Tuning {
            pitch: if tuning.pitch.is_finite() { tuning.pitch.clamp(-96.0, 96.0) } else { 0.0 },
            decay: if tuning.decay.is_finite() { tuning.decay.clamp(0.0, 1000.0) } else { 0.0 },
            level: if tuning.level.is_finite() { tuning.level.clamp(0.0, 1e3) } else { 1.0 },
            ..tuning
        };
        if face >= SURFACES || self.tunings[face] == tuning {
            return;
        }
        self.tunings[face] = tuning;
        let body = &mut self.bodies[face];
        if body.live && body.kind == Kind::Surface {
            body.tuned_as(tuning);
        }
    }

    /// The heaviest a free body may be made, in kilograms, from what is made next.
    pub fn set_heaviest(&mut self, heaviest: f64) {
        self.heaviest = if heaviest.is_finite() { heaviest.clamp(0.001, 1e6) } else { HEAVIEST };
    }

    pub fn set_gravity(&mut self, gravity: f64) {
        self.gravity = if gravity.is_finite() { gravity.clamp(-100.0, 100.0) } else { 9.81 };
    }

    /// How the air carries what moves: the distance falloff, 1 as in air and 0 for every body as
    /// loud as at a metre, and the Doppler amount, 1 as in air.
    pub fn set_motion(&mut self, falloff: f64, doppler: f64) {
        self.air.set_motion(falloff, doppler);
    }

    /// The air's levels: of the reflections and of the room's tail, as plain multipliers.
    pub fn set_air_levels(&mut self, reflections: f32, tail: f32) {
        self.air.set_levels(reflections, tail);
    }

    /// Sets object `k` as its inputs and settings stand: a placed one is put in the room, or
    /// moved, and one that is no longer placed taken away.
    pub fn set(&mut self, k: usize, template: Template) {
        let template = template.sound();
        self.templates[k] = template;
        let placed = self.bodies.iter().position(|b| b.live && b.kind == Kind::Placed && b.object == k);
        match (template.role, placed) {
            (Role::Placed, None) => {
                if let Some(slot) = self.free_slot(false) {
                    self.make_object(slot, k, 0, Kind::Placed, 440.0);
                }
            }
            (Role::Placed, Some(_)) => {}
            (_, Some(slot)) => self.bodies[slot].live = false,
            _ => {}
        }
        if template.role != Role::Keys {
            for body in self.bodies.iter_mut().filter(|b| b.live && b.kind == Kind::Key && b.object == k) {
                body.live = false;
            }
        }
        self.set_loose(k);
        self.fill_inside(k);
        // What placed and keyed bodies are follows the template from here, at the next retuning.
    }

    /// Forgets every dent and break, and puts every placed and keyed body back as it was made.
    pub fn repair(&mut self) {
        self.damage.fill(Damage::NONE);
        for body in self.bodies.iter_mut().filter(|b| b.live && (b.loose || matches!(b.kind, Kind::Placed | Kind::Key)))
        {
            body.damage = Damage::NONE;
            body.still = false;
            body.gone = false;
        }
    }

    /// Forgets everything that moves and rings, as a world just made; the damage is kept.
    pub fn forget(&mut self) {
        for body in self.bodies.iter_mut() {
            if body.kind == Kind::Free {
                body.live = false;
            }
            body.re = [0.0; MOST_MODES];
            body.im = [0.0; MOST_MODES];
            body.wobble = 0.0;
            body.spin_left = 0.0;
            body.loudness = 0.0;
        }
        self.contacts.fill(Contact::NONE);
        self.live_contacts = 0;
        self.air.forget();
    }

    /// Follows the notes as they stand: each body struck or thrown by a voice's note goes on
    /// following its pitch while that voice plays it, and a striker pressed on is lifted once its
    /// key is let go. `notes` gives each sounding voice, its note's number, its pitch in hertz,
    /// and whether its key is held.
    pub fn follow(&mut self, notes: &[(usize, u64, f64, bool)]) {
        // A hand lets go over EASING, not at once: what it pressed on is bent by its pressing, and
        // let go in a sample springs back and knocks (Rory: lifting makes almost no sound).
        let easing = (EASING * self.rate).round().max(1.0) as u32;
        for body in self.bodies.iter_mut().filter(|b| b.live) {
            let Some((voice, note)) = body.voice else { continue };
            match notes.iter().find(|(v, ..)| *v == voice) {
                Some(&(_, n, hertz, gate)) if n == note => {
                    if hertz.is_finite() && hertz > 0.0 && body.struck > 0.0 {
                        body.follow = hertz / body.struck;
                    }
                    if !gate && body.held == Held::Pressing {
                        body.held = Held::Easing(easing);
                    }
                }
                // The voice is playing another note, or none: the body keeps where it was.
                _ => {
                    body.voice = None;
                    if body.held == Held::Pressing {
                        body.held = Held::Easing(easing);
                    }
                }
            }
        }
        self.follow_grips(notes);
        self.follow_rolls(notes);
        self.follow_rubs(notes);
        // A damping hand lifts as its key is let go.
        for damp in self.damps.iter_mut() {
            if let Some((_, _, (voice, note))) = *damp
                && !notes.iter().any(|&(v, n, _, gate)| v == voice && n == note && gate)
            {
                *damp = None;
            }
        }
        self.hush();
    }

    /// Launches what a note launches.
    pub fn launch(&mut self, launch: Launch) {
        let direction = unit(launch.direction, [0.0, 0.0, 1.0]);
        let speed = if launch.speed.is_finite() { launch.speed.clamp(0.0, 1000.0) } else { 0.0 };
        let hertz = if launch.frequency.is_finite() && launch.frequency > 0.0 { launch.frequency } else { 440.0 };
        if let Launched::Strike { hand: Hand::Rolls, .. } = launch.what {
            self.begin_roll(launch);
            return;
        }
        self.home_for_a_note();
        match launch.what {
            Launched::Throw { object, from, short_of } => {
                let object = object.min(OBJECTS - 1);
                let Some(slot) = self.free_slot(true) else { return };
                self.make_object(slot, object, launch.key, Kind::Free, hertz);
                let from = finite3(from, [2.5, 1.0, 1.0]);
                let start = match short_of {
                    Some(distance) => {
                        let distance = if distance.is_finite() { distance.max(0.0) } else { 0.0 };
                        let radius = self.bodies[slot].extent(direction);
                        match self.ahead(from, direction, radius, slot) {
                            Some(t) => add(from, scale(direction, (t - distance - 1e-6).max(0.0))),
                            None => from,
                        }
                    }
                    None => from,
                };
                let body = &mut self.bodies[slot];
                body.place = start;
                body.speed = scale(direction, speed);
                body.turning = launch.spin.map(|w| if w.is_finite() { w.clamp(-2000.0, 2000.0) } else { 0.0 });
                body.voice = Some((launch.voice, launch.note));
                self.fill_free(slot);
            }
            Launched::Strike { object, from, point, striker, material, size, mass, hand } => {
                let object = object.min(OBJECTS - 1);
                let Some(target) = self.target(object, launch.key, hertz, from) else { return };
                if hand == Hand::Holds {
                    self.take_hold(target, &launch, direction, material, point);
                    return;
                }
                if hand == Hand::Rubs {
                    self.begin_rub(target, &launch, material, point);
                    return;
                }
                if hand == Hand::Damps {
                    let made = self.bodies[target].made;
                    if let Some(slot) = self.damps.iter().position(Option::is_none) {
                        self.damps[slot] = Some((target, made, (launch.voice, launch.note)));
                    }
                    self.hush();
                    return;
                }
                let Some(slot) = self.free_slot_besides(true, Some(target)) else { return };
                match striker {
                    Striker::Object(k) => {
                        self.make_object(slot, k.min(OBJECTS - 1), launch.key, Kind::Free, hertz);
                        // An object struck with is held by a hand, whose mass is behind it while
                        // it is held: a coconut's half is a hand's few hundred grams, not its own
                        // sixty.
                        self.bodies[slot].hand = if mass.is_finite() { mass.clamp(0.0, 1000.0) } else { 0.0 };
                    }
                    Striker::Ball | Striker::Stick => {
                        self.make_striker(slot, striker, material, size, mass, launch.striker_silent)
                    }
                }
                let (centre, reach) = {
                    let t = &self.bodies[target];
                    (t.place, t.reach(direction))
                };
                let body = &mut self.bodies[slot];
                if body.form == Shape::Bowl {
                    body.axis = scale(direction, -1.0);
                }
                let distance = if launch.distance.is_finite() { launch.distance.clamp(0.0, 20.0) } else { 0.0 };
                // Just touching at a distance of 0: it begins on the surface, already moving.
                let away = reach + body.extent(scale(direction, -1.0)) + distance - 1e-7;
                body.place = add(centre, scale(direction, away));
                body.speed = scale(direction, -speed);
                body.held = Held::Toward(hand);
                body.lifting = if launch.lifting.is_finite() && launch.lifting > 0.0 {
                    launch.lifting.min(100.0)
                } else {
                    LIFTING
                };
                body.voice = Some((launch.voice, launch.note));
                body.struck = hertz;
                body.aimed = Some(target);
                body.turning = launch.spin.map(|w| if w.is_finite() { w.clamp(-2000.0, 2000.0) } else { 0.0 });
                if matches!(striker, Striker::Object(_)) {
                    self.fill_free(slot);
                }
                // Where the target is struck: remembered on the target for the contact to come.
                let target = &mut self.bodies[target];
                target.strike_point_set(point);
                if matches!(target.kind, Kind::Key | Kind::Free) && !target.loose {
                    target.voice = Some((launch.voice, launch.note));
                }
            }
        }
    }

    /// Marks each body a damping hand rests on, and wakes it to be tuned so.
    fn hush(&mut self) {
        for body in self.bodies.iter_mut() {
            body.hushed = false;
        }
        for &(k, made, _) in self.damps.iter().flatten() {
            if self.bodies[k].live && self.bodies[k].made == made {
                self.bodies[k].hushed = true;
                self.bodies[k].still = false;
            }
        }
    }

    /// Draws the world's chances afresh from `key`, so that what happens next, where a contact
    /// falls, how beads scatter, is as it was the last time the same key was so drawn: the kit's
    /// variation at none.
    pub fn reseed(&mut self, key: u8) {
        self.random = 0x2545_F491_4F6C_DD1D ^ (u64::from(key) + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
}
