//! A sample of the world: gravity and the hands, the contacts worked, the bodies moved, and what
//! each gives out heard.

use super::*;

impl World {
    /// The next sample, left and right, in pascals at the microphones.
    pub fn step(&mut self) -> [f32; 2] {
        self.events = [0; OBJECTS];
        self.surface_hits = [false; SURFACES];
        if self.now.is_multiple_of(u64::from(RETUNED_EVERY)) {
            self.retune();
        }
        let dt = 1.0 / self.rate;
        for body in self.bodies.iter_mut() {
            body.knock = 0.0;
            body.unheard = [0.0; 3];
        }
        // What is inside something that moves is woken by it, and goes with it.
        for k in SURFACES..self.bodies.len() {
            let Some(outer) = self.bodies[k].within else { continue };
            if !self.bodies[k].live {
                continue;
            }
            // Its slot taken by another since, the body it was in is gone.
            if !self.bodies[outer].live || self.bodies[outer].made > self.bodies[k].made {
                self.bodies[k].live = false;
                continue;
            }
            let container = &self.bodies[outer];
            let moving = container.stepping != [0.0; 3]
                || container.gripped && length(container.speed) > 1e-6
                || container.kind == Kind::Free && !container.asleep && length(container.speed) > 0.01;
            if self.bodies[k].asleep && moving {
                let body = &mut self.bodies[k];
                body.asleep = false;
                body.settling = 0.0;
                body.still = false;
            }
        }
        // Gravity, the hands, and the air on what spins: Magnus's force, rho pi r^3 / 2 (w x v),
        // curving a spinning ball's flight, a ping-pong ball's far, a steel ball's hardly.
        for body in self.bodies.iter_mut().filter(|b| b.live && b.kind == Kind::Free && !b.asleep) {
            body.age += 1;
            if body.turning != [0.0; 3] && body.held == Held::No {
                let lift = 0.5 * AIR_DENSITY * std::f64::consts::PI * body.radius.powi(3) / body.mass.max(1e-9);
                let curve = cross(body.turning, body.speed);
                for axis in 0..3 {
                    body.speed[axis] += (lift * curve[axis] * dt).clamp(-1.0, 1.0);
                }
            }
            // And the air's drag, 1/2 rho Cd A v^2 against its way, a sphere's Cd of 0.47 on what it
            // shows the air, so a ping-pong ball falls no faster than some 8.6 m/s and a steel
            // ball as it would in a vacuum, nearly; and nothing light lands as hard as it would
            // without. Not on what is inside something, whose air goes with it.
            if body.held == Held::No && body.within.is_none() {
                let going = length(body.speed);
                let shown = std::f64::consts::PI * body.radius * body.radius;
                let slowed = 0.5 * AIR_DENSITY * DRAG * shown * going / body.mass.max(1e-9) * dt;
                body.speed = scale(body.speed, 1.0 / (1.0 + slowed));
            }
            match body.held {
                Held::No => body.speed[2] -= self.gravity * dt,
                Held::Pressing => {
                    // The hand leans on it at five times gravity, the way it came.
                    for (s, t) in body.speed.iter_mut().zip(body.press) {
                        *s += t * 50.0 * dt;
                    }
                }
                Held::Easing(left) => {
                    // Less and less, and then it lifts it away.
                    let share = f64::from(left) / (EASING * self.rate).max(1.0);
                    for (s, t) in body.speed.iter_mut().zip(body.press) {
                        *s += t * 50.0 * share * dt;
                    }
                    body.held = if left > 1 { Held::Easing(left - 1) } else { Held::Away };
                }
                _ => {}
            }
            body.was = body.speed;
        }
        // What hands hold goes where they take it (grip.rs), and rolling hands strike again.
        self.work_rolls();
        self.work_grips(dt);
        self.work_rubs(dt);
        self.find_contacts();
        // Each contact is timed again as it stands, as one that has gone deep is stiffer than
        // it began: a sample is worked once, or SUBSTEPS times where any contact would turn more
        // than 0.4 radians in a sample or began short, and a contact is softened where even
        // that is not enough.
        let mut substeps = 0;
        let unsinking = (-1.0 / (UNSINKING * self.rate)).exp();
        for k in 0..self.scanned() {
            if !self.contacts[k].live {
                continue;
            }
            // Against the wall of what it is inside, the overlap it began with fades, and it is
            // pushed out to where the wall is over a few milliseconds: kept, a marble sunk half a
            // millimetre into its box's wall as it was shaken was pushed by nothing there, and so
            // rubbed by nothing, and ran round inside the wall at 0.6 m/s long after the rest had
            // settled, until it struck them and they all clicked (Rory).
            let (a, b) = (self.contacts[k].a, self.contacts[k].b);
            if self.bodies[a].within == Some(b) || self.bodies[b].within == Some(a) {
                self.contacts[k].offset *= unsinking;
            }
            let contact = self.contacts[k];
            let moved = self.moved(&contact);
            let deep = (-contact.gap + moved - contact.offset).max(1e-12);
            // A soft body pressed further is stiffer (Properties::hardening): its spring there is
            // the push's rise with depth, (1.5 + h) / 1.5 of Hertz's times (deep / depth)^h. Timed
            // by Hertz's alone, a hard blow on a soft mallet rang faster than its steps, and a
            // tine plucked so gained what it was not given.
            let (hardening, depth) = contact.hardening;
            let harder = if hardening > 0.0 {
                (deep / depth).powf(hardening).min(1e4) * (1.5 + hardening) / 1.5
            } else {
                1.0
            };
            let ringing = |stiffness: f64| (1.5 * stiffness * harder * deep.sqrt() / contact.mass).sqrt();
            // Softened as it goes only where even its steps could not hold it: a spring softened
            // while it is pressed gives back less than it took, which took a tenth of a hard
            // ball's speed for every softening, steel on steel keeping 0.56 of it and not 0.9.
            // Its time is held to FASTEST where it begins.
            let most = 0.4 * SUBSTEPS as f64 * self.rate;
            let mut w = ringing(contact.stiffness);
            if w > most {
                self.contacts[k].stiffness *= (most / w).powi(2);
                w = most;
            }
            // A contact settled, its bodies resting or pressed together and no longer coming
            // together or apart, rings only far above anything heard: softened until a sample
            // holds it, it is worked once, where a coconut's halves pressed rim on rim were worked
            // 64 times a sample for as long as the key was held (Rory: the instance fell 13 ms
            // behind).
            // So is a gentle one, its surfaces met slower than GENTLE: a rim rattling and rolling
            // on what it lies on began a contact every few samples, each worked 64 times a sample
            // (Rory: a coconut's half let fall made the processor spike).
            let settled = contact.met_at < GENTLE
                || (self.now - contact.begun) as f64 > SETTLED * self.rate
                    && closing(&self.bodies[contact.a], &self.bodies[contact.b], contact.normal).abs() < SETTLED_SPEED;
            if settled {
                let held = 0.4 * self.rate;
                if w > held {
                    self.contacts[k].stiffness *= (held / w).powi(2);
                    w = held;
                }
                self.contacts[k].substeps = 1;
            }
            let needed = if w > 0.4 * self.rate || self.contacts[k].substeps > 1 { SUBSTEPS } else { 1 };
            self.contacts[k].fine = needed > 1;
            substeps = substeps.max(needed);
        }
        for body in self.bodies.iter_mut() {
            body.touching = false;
            body.resting = false;
        }
        if substeps > 0 {
            for contact in self.contacts.iter().filter(|c| c.live) {
                self.bodies[contact.a].touching = true;
                self.bodies[contact.b].touching = true;
                // Either may lie on the other: a bead's contact with its rattle's wall, begun by the
                // rattle as it rolled, has the rattle first, and the bead lying on the wall once
                // the rattle slept was never held up by it, and never slept.
                let holds = |body: &Body| body.kind != Kind::Free || body.asleep;
                if contact.normal[2] < -0.5 && holds(&self.bodies[contact.b]) {
                    self.bodies[contact.a].support = 0.02;
                }
                if contact.normal[2] > 0.5 && holds(&self.bodies[contact.a]) {
                    self.bodies[contact.b].support = 0.02;
                }
            }
            #[cfg(test)]
            {
                self.worked += substeps as u64;
            }
            // Each contact is worked in as many steps as it needs, and each body in as many as its
            // finest contact: all worked in the finest, every body touching anything was turned
            // 64 times a sample for one hard blow anywhere, and 16 marbles shaken in a box fell
            // behind (Rory). A contact or body worked once is worked at the first step.
            for body in self.bodies.iter_mut() {
                body.fine = false;
            }
            for k in 0..self.contacts.len() {
                let contact = self.contacts[k];
                if contact.live && contact.fine {
                    self.bodies[contact.a].fine = true;
                    self.bodies[contact.b].fine = true;
                }
            }
            let dt_sub = dt / substeps as f64;
            for step in 0..substeps {
                for k in 0..self.contacts.len() {
                    let fine = self.contacts[k].fine;
                    if self.contacts[k].live && (fine || step == 0) {
                        self.push(k, if fine { dt_sub } else { dt });
                    }
                }
                for body in self.bodies.iter_mut().filter(|b| b.live && b.touching && (b.fine || step == 0)) {
                    let dt_body = if body.fine {
                        body.turn_sub();
                        dt_sub
                    } else {
                        body.turn();
                        dt
                    };
                    // A body in a contact moves a step at a time with the speed the step gave it,
                    // so that where it is next sample is where its contact took it: moved by its
                    // speed at the sample's end, a body turned about in a contact jumped, and a
                    // hard ball lost half its speed off a wall.
                    if body.kind == Kind::Free && !body.asleep && body.held != Held::Away {
                        for axis in 0..3 {
                            body.place[axis] += body.speed[axis] * dt_body;
                        }
                    }
                }
            }
            // What the blows stopped or started of each free body, toward the listener.
            for body in self.bodies.iter_mut().filter(|b| b.live && b.touching && b.kind == Kind::Free) {
                for axis in 0..3 {
                    body.speed[axis] =
                        if body.speed[axis].is_finite() { body.speed[axis].clamp(-1000.0, 1000.0) } else { 0.0 };
                }
                body.knock += dot(sub(sub(body.speed, body.was), body.unheard), body.toward) / dt;
            }
        }
        // Where each bowl's mouth faces something, how far its rim is from it. One still is not
        // worked, its air with it, and its air begins again as it stands when it is woken: carried
        // on from where it was, a half gone still while its fellow was lifted away jumped.
        for k in SURFACES..self.bodies.len() {
            if self.bodies[k].still {
                self.bodies[k].cavity.begun = false;
            }
            if self.bodies[k].live && self.bodies[k].form == Shape::Bowl && !self.bodies[k].still {
                if self.bodies[k].held == Held::Away {
                    // A hand comes up to its speed over LIFTING_UP, as hands do: at once, the air
                    // was yanked, and heard by how it is squeezed it knocked.
                    let lifting = self.bodies[k].lifting;
                    let cavity = &mut self.bodies[k].cavity;
                    cavity.lifting_for += dt;
                    let up = (cavity.lifting_for / LIFTING_UP).min(1.0);
                    cavity.lifted += lifting * up * up * (3.0 - 2.0 * up) * dt;
                }
                let (gap, joined, fresh) = self.bowl_gap(k);
                // No faster than a rim moves, whatever the geometry says: a step in it would push
                // all the air between at once. But a bowl made this sample, or what its mouth
                // closes on, its striker beginning already touching, begins with its air at rest
                // as the gap stands: slid there, the gap pushed out air no blow had, a whump on
                // every clap of the coconuts but the first.
                let cavity = &mut self.bodies[k].cavity;
                let was = cavity.gap;
                let most = RIM_FASTEST * dt;
                if fresh || !was.is_finite() {
                    cavity.gap = gap;
                    cavity.begun = false;
                } else {
                    cavity.gap = was + (gap - was).clamp(-most, most);
                }
                cavity.joined = joined;
            }
        }
        // Free bodies move; every body not touching rings on.
        let mut out = [0.0f32; 2];
        for body in self.bodies.iter_mut().filter(|b| b.live && matches!(b.kind, Kind::Placed | Kind::Key)) {
            if body.stepping != [0.0; 3] {
                body.place = add(body.place, body.stepping);
            }
        }
        // Nothing gets out of what it is inside: a bead shaken through the wall in a sample is put
        // back, and its way out stopped. Only one through it, deeper than any contact presses: put
        // back at the first touch and its way out turned back in, every bead bounced off the wall
        // as hard as it came, never rolled, and a marble in a still box ran round it for good.
        for k in SURFACES..self.bodies.len() {
            let Some(outer) = self.bodies[k].within else { continue };
            if !self.bodies[k].live || !self.bodies[outer].live {
                continue;
            }
            let (centre, room, moving) = {
                let o = &self.bodies[outer];
                ((o.place), (o.radius - o.thickness).max(1e-4), o.speed)
            };
            let body = &mut self.bodies[k];
            let out = sub(body.place, centre);
            let distance = length(out);
            let most = (room - body.radius).max(0.0) + THROUGH * body.radius;
            if distance > most && distance > 1e-12 {
                let way = scale(out, 1.0 / distance);
                body.place = add(centre, scale(way, most));
                let relative = sub(body.speed, moving);
                let outward = dot(relative, way);
                if outward > 0.0 {
                    body.speed = sub(body.speed, scale(way, outward));
                }
            }
        }
        // The grains in what holds them, each a cloud stirred by how it moves (grains.rs).
        for c in SURFACES..self.bodies.len() {
            if self.bodies[c].live && self.bodies[c].grains.count > 0.0 {
                let click = self.work_grains(c, dt);
                self.bodies[c].grains.click = click;
            }
        }
        let now = self.now;
        for (index, body) in self.bodies.iter_mut().enumerate() {
            if !body.live {
                continue;
            }
            if body.kind == Kind::Free && !body.asleep && body.held != Held::Away {
                if !body.touching {
                    for axis in 0..3 {
                        body.place[axis] += body.speed[axis] * dt;
                    }
                }
                if body.form == Shape::Bowl {
                    // Its turning goes where its angular momentum says as its axis turns: a bowl
                    // turns more easily about a diameter than about its axis, and so precesses as
                    // a top, and rolls round on its rim as Euler's disk does.
                    let momentum = body.momentum();
                    body.axis = unit(add(body.axis, scale(cross(body.turning, body.axis), dt)), body.axis);
                    body.turning = body.turned_by(momentum);
                }
                // Out of the room only through an open face.
                if !body.outside && self.room.beyond(body.place).any(|face| self.room.surfaces[face].is_none()) {
                    body.outside = true;
                }
            }
            if body.still && !body.touching && body.knock == 0.0 {
                self.air.give(index, 0.0);
                continue;
            }
            let input = if body.shape < OBJECTS { self.inputs[body.shape] } else { 0.0 };
            if body.template.sound == Sound::Through && input != 0.0 {
                let push = (f64::from(input) * body.mass * IN_PUSH * dt) as f32;
                let shape = body.struck_shape;
                body.struck_by(&shape, push);
            }
            body.driven(dt);
            if !body.touching {
                body.turn();
            }
            body.catch_due(now);
            let mut pressure = body.pressure(self.rate, input);
            if body.form == Shape::Bowl {
                let air = body.cavity_sound(dt);
                #[cfg(test)]
                {
                    body.cavity.heard = air;
                }
                pressure += air;
            }
            body.recent = (body.recent * HEARD_FALLING).max(pressure.abs() as f32);
            // Silent or invisible, it rings and pushes as it would, and gives out nothing; its
            // grains are heard as their own object says.
            if body.template.presence != Presence::Heard {
                pressure = 0.0;
            }
            if body.grains.count > 0.0 {
                pressure += body.grains.click;
            }
            body.peak = body.peak.max(pressure.abs() as f32);
            self.air.give(index, pressure as f32);
        }
        self.spin_down(dt);
        let heard = self.air.hear();
        out[0] += heard[0];
        out[1] += heard[1];
        self.now += 1;
        out
    }
}
