//! Making bodies: slots in the pool, the surfaces, objects, and strikers.

use super::*;

impl World {
    /// A slot for a new body: one not live; for something free, failing that, the quietest free
    /// body's.
    pub(super) fn free_slot(&mut self, may_take: bool) -> Option<usize> {
        self.free_slot_besides(may_take, None)
    }

    /// A free slot, or with `may_take` the quietest free or keyed body's, other than `besides`,
    /// one made this sample, or a striker on its way: each is silent, and so the quietest, and a
    /// strike's striker took its own target's place, and a chord's notes one another's.
    pub(super) fn free_slot_besides(&mut self, may_take: bool, besides: Option<usize>) -> Option<usize> {
        let first = SURFACES;
        if let Some(slot) = (first..self.bodies.len()).find(|&k| !self.bodies[k].live) {
            return Some(slot);
        }
        if !may_take {
            return None;
        }
        let slot = (first..self.bodies.len())
            .filter(|&k| {
                let body = &self.bodies[k];
                Some(k) != besides
                    && matches!(body.kind, Kind::Free | Kind::Key)
                    && body.made != self.now
                    && !matches!(body.held, Held::Toward(_))
            })
            .min_by(|&a, &b| self.bodies[a].loudness.total_cmp(&self.bodies[b].loudness))?;
        self.end_contacts_of(slot);
        Some(slot)
    }

    pub(super) fn end_contacts_of(&mut self, body: usize) {
        for contact in self.contacts.iter_mut().filter(|c| c.live && (c.a == body || c.b == body)) {
            contact.live = false;
            self.live_contacts -= 1;
        }
    }

    /// How far a sphere of `radius` at `from` goes along the unit `direction` before it meets a
    /// closed surface or a placed or keyed body, other than body `besides`; nothing where it meets
    /// none.
    pub(super) fn ahead(&self, from: [f64; 3], direction: [f64; 3], radius: f64, besides: usize) -> Option<f64> {
        let mut nearest = if self.room.holds(from) { self.room.ahead(from, direction, radius) } else { None };
        for (k, body) in self.bodies.iter().enumerate() {
            if k == besides
                || !body.live
                || !matches!(body.kind, Kind::Placed | Kind::Key)
                || body.template.presence == Presence::Invisible
            {
                continue;
            }
            // A sphere of the two radii about the body, met along the ray.
            let reach = body.reach(scale(direction, -1.0)) + radius;
            let towards = sub(body.place, from);
            let along = dot(towards, direction);
            let across = dot(towards, towards) - along * along;
            if along <= 0.0 || across > reach * reach {
                continue;
            }
            let t = (along - (reach * reach - across).sqrt()).max(0.0);
            nearest = Some(nearest.map_or(t, |n: f64| n.min(t)));
        }
        nearest
    }

    /// The body struck for object `k` at `key`: the placed one; the key's, made if it is not
    /// there; or, for one launched only, a new one made at rest at `from`, to be struck away.
    pub(super) fn target(&mut self, k: usize, key: u8, hertz: f64, from: [f64; 3]) -> Option<usize> {
        let template = self.templates[k];
        match template.role {
            Role::Launched => {
                let slot = self.free_slot(true)?;
                self.make_object(slot, k, key, Kind::Free, hertz);
                self.bodies[slot].place = finite3(from, [2.5, 1.5, 1.0]);
                self.fill_free(slot);
                Some(slot)
            }
            Role::Placed => self.bodies.iter().position(|b| b.live && b.kind == Kind::Placed && b.object == k),
            Role::Loose => self.bodies.iter().position(|b| b.live && b.loose && b.object == k),
            Role::Keys => {
                if let Some(found) =
                    self.bodies.iter().position(|b| b.live && b.kind == Kind::Key && b.object == k && b.key == key)
                {
                    self.bodies[found].struck = hertz;
                    self.bodies[found].follow = 1.0;
                    return Some(found);
                }
                let slot = self.free_slot(true)?;
                self.make_object(slot, k, key, Kind::Key, hertz);
                Some(slot)
            }
            _ => None,
        }
    }

    pub(super) fn make_surface(&mut self, face: usize) {
        let room = self.room;
        let body = &mut self.bodies[face];
        *body = Body::empty();
        let Some(material) = room.surfaces[face] else {
            return;
        };
        let props = material.properties();
        let [w, d, h] = room.size;
        let (along, across) = match face {
            0 | 1 => (w, d),
            2 | 4 => (w, h),
            _ => (d, h),
        };
        let side = along.min(across).max(0.5);
        body.live = true;
        body.kind = Kind::Surface;
        body.shape = SURFACE;
        body.material = props;
        body.form = Shape::Plate;
        body.modes = SURFACE_MODES;
        body.size = side;
        body.thickness = props.thickness;
        body.follow = 1.0;
        body.mass = props.density * props.thickness * along * across;
        body.radius = 0.0;
        body.area = along * across;
        body.volume = 0.0;
        body.place = room.centre_of(face);
        body.template = Template { level: 1.0, material, ..Template::default() };
        body.tuned_as(self.tunings[face]);
        for m in 0..MOST_MODES {
            body.ratios[m] = extras()[SURFACE - OBJECTS].ratio(m);
        }
        let mut random = self.random ^ (face as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for spread in body.spread.iter_mut() {
            *spread = draw(&mut random) as f32;
        }
    }

    /// Makes body `slot` of object `k`, at `key`, struck by a note at `hertz`.
    pub(super) fn make_object(&mut self, slot: usize, k: usize, key: u8, kind: Kind, hertz: f64) {
        let now = self.now;
        self.end_contacts_of(slot);
        let template = self.templates[k];
        let damage = match kind {
            Kind::Placed => self.damage[k * 128],
            Kind::Key => self.damage[k * 128 + usize::from(key & 0x7F)],
            _ => Damage::NONE,
        };
        let seed = self.next_random();
        let body = &mut self.bodies[slot];
        *body = Body::empty();
        body.made = now;
        body.live = true;
        body.kind = kind;
        body.shape = k;
        body.object = k;
        body.key = key;
        body.template = template;
        body.damage = damage;
        body.struck = hertz;
        body.follow = 1.0;
        body.form = template.shape;
        body.modes = self.shapes[k].count();
        body.place = template.place;
        if kind == Kind::Key {
            body.place[0] += (f64::from(key) - 60.0) * template.spacing;
        }
        let mut random = seed;
        for spread in body.spread.iter_mut() {
            *spread = draw(&mut random) as f32;
        }
        let largest = 0.5 * self.room.size.iter().copied().fold(f64::INFINITY, f64::min);
        body.shape_up(&self.shapes[k], largest, self.heaviest);
        if kind == Kind::Free {
            self.held[k] = body.held_to.map(|(why, size)| (why, size, 0));
        }
        let body = &mut self.bodies[slot];
        let (up, round) =
            (f64::from(template.mouth_elevation).to_radians(), f64::from(template.mouth_direction).to_radians());
        body.axis = unit([up.cos() * round.sin(), up.cos() * round.cos(), up.sin()], [0.0, 0.0, 1.0]);
    }

    pub(super) fn make_striker(
        &mut self,
        slot: usize,
        striker: Striker,
        material: Material,
        size: f64,
        mass: f64,
        silent: bool,
    ) {
        let now = self.now;
        self.end_contacts_of(slot);
        let props = material.properties();
        let body = &mut self.bodies[slot];
        *body = Body::empty();
        body.made = now;
        let (shape, form, size, thickness) = match striker {
            Striker::Stick => {
                let size = if size > 0.0 { size } else { 0.35 };
                (STICK, Shape::Rod, size, size / 30.0)
            }
            _ => {
                let size = if size > 0.0 { size } else { 0.03 };
                (BALL, Shape::Ball, size, size)
            }
        };
        body.live = true;
        body.kind = Kind::Free;
        body.shape = shape;
        body.object = OBJECTS;
        body.form = form;
        body.material = props;
        let presence = if silent { Presence::Silent } else { Presence::Heard };
        body.template =
            Template { shape: form, material, size, thickness, level: 1.0, presence, ..Template::default() };
        body.modes = if form == Shape::Rod { 6 } else { 3 };
        body.size = size;
        body.thickness = thickness;
        body.lowest = form.lowest(size, thickness, &props);
        body.follow = 1.0;
        body.mass = if mass > 0.0 && mass.is_finite() { mass } else { form.mass(size, thickness, &props) };
        body.radius = form.radius(size, thickness);
        body.turn_inertia = turn_inertia(form, body.mass, size);
        body.area = form.area(size, thickness);
        body.volume = form.volume(size, thickness);
        body.strike_at = if form == Shape::Rod { 1.0 } else { 0.5 };
        for m in 0..MOST_MODES {
            body.ratios[m] = pick(&self.shapes, shape).ratio(m);
        }
    }
}
