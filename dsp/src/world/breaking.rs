//! Hard hits (docs/object-based-kit.md, section 8): wobble, dents, cracks, shattering, the pieces,
//! and spinning down.

use super::*;

impl World {
    /// Body `k` has been struck at `speed` metres a second, from `toward`: its wobble, and what
    /// fails of it past its strength.
    pub(super) fn blown(&mut self, k: usize, speed: f64, toward: [f64; 3]) {
        if !self.bodies[k].live || self.bodies[k].kind == Kind::Surface {
            return;
        }
        let now = self.now;
        let rate = self.rate;
        let body = &mut self.bodies[k];
        let template = body.template;
        // The wobble swings, A sin theta: a blow kicks its swing's speed, adding K to the phasor
        // A e^(i theta), in step or out of it. Added to A alone, every blow built it higher
        // whenever it came, and a rolling hand striking eight times a second took a thin plate's
        // modes many semitones about and into noise, 21 dB louder (Andrew Gillespie).
        let kick = template.wobble * (speed / 3.0) as f32;
        if kick != 0.0 && kick.is_finite() {
            let theta = std::f32::consts::TAU * body.wobble_phase;
            let (re, im) = (body.wobble * libm::cosf(theta) + kick, body.wobble * libm::sinf(theta));
            body.wobble = libm::hypotf(re, im);
            body.wobble_phase = (libm::atan2f(im, re) / std::f32::consts::TAU).rem_euclid(1.0);
        }
        let strength = if template.strength > 0.0 { template.strength } else { body.material.strength };
        let past = speed / strength.max(0.01) - 1.0;
        if past <= 0.0 {
            return;
        }
        let mut random = self.random ^ now.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (k as u64) << 40;
        if template.rattle > 0.0 {
            let chance = (f64::from(template.rattle) * past.min(1.0)) as f32;
            for m in 0..body.modes {
                if (draw(&mut random) as f32 + 1.0) / 2.0 < chance {
                    let after = ((draw(&mut random) + 1.0) / 2.0 * 0.3 * rate) as u64;
                    body.caught_at[m] = now + after;
                }
            }
        }
        let mut pieces: [Option<(f64, [f64; 3])>; MOST_PIECES] = [None; MOST_PIECES];
        let mut count = 0;
        let shards = template.shards.round().clamp(1.0, 8.0) as usize;
        let mut lose = |body: &mut Body, m: usize, random: &mut u64| {
            if body.damage.broken & (1 << m) == 0 {
                body.damage.broken |= 1 << m;
                // Each mode lost is so many shards, each a little apart in pitch and way.
                for _ in 0..shards {
                    if count >= pieces.len() {
                        break;
                    }
                    let hertz = body.mode_hertz(m) * (1.75 + 0.45 * draw(random));
                    let away = unit(
                        [
                            -toward[0] + draw(random) * 0.8,
                            -toward[1] + draw(random) * 0.8,
                            -toward[2].abs() + 0.6 + draw(random) * 0.3,
                        ],
                        [0.0, 0.0, 1.0],
                    );
                    pieces[count] = Some((hertz, scale(away, 0.35 * speed + 1.0)));
                    count += 1;
                }
            }
        };
        match template.breaks.unwrap_or(body.material.failure) {
            Failure::Dents => {
                for m in 0..body.modes {
                    let step = (draw(&mut random) + draw(&mut random) + draw(&mut random)) / 1.7;
                    body.damage.detune[m] += (0.3 * past * step) as f32;
                }
            }
            Failure::Cracks => {
                body.damage.deadness *= 1.0 + (0.4 * past) as f32;
                if (draw(&mut random) + 1.0) / 2.0 < (0.35 * past).min(1.0) {
                    let m = ((draw(&mut random) + 1.0) / 2.0 * body.modes as f64) as usize % body.modes.max(1);
                    lose(body, m, &mut random);
                }
            }
            Failure::Shatters => {
                let whole = past > 1.0 || body.damage.broken.count_ones() as usize * 2 >= body.modes;
                let many = if whole { body.modes } else { (past * 1.5).ceil() as usize };
                for _ in 0..many.min(body.modes) {
                    let m = (0..body.modes).find(|&m| body.damage.broken & (1 << m) == 0);
                    let Some(m) = m else { break };
                    // From a mode at random among those still whole.
                    let skip = ((draw(&mut random) + 1.0) / 2.0 * body.modes as f64) as usize;
                    let m = (0..body.modes)
                        .map(|j| (m + skip + j) % body.modes)
                        .find(|&j| body.damage.broken & (1 << j) == 0)
                        .unwrap_or(m);
                    lose(body, m, &mut random);
                }
            }
            Failure::Never => {}
        }
        let kind_of_body = body.kind;
        let (object, key, kind, damage, place, (material, props), thickness, level, spin, reach) = (
            body.object,
            body.key,
            body.kind,
            body.damage,
            body.place,
            (body.template.material, body.material),
            body.thickness,
            body.template.level,
            body.template.spin,
            body.radius,
        );
        let breaks_spinning =
            matches!(template.breaks.unwrap_or(body.material.failure), Failure::Shatters | Failure::Dents);
        self.random = random;
        match kind {
            Kind::Placed => self.damage[object * 128] = damage,
            Kind::Free if self.bodies[k].loose => self.damage[object * 128] = damage,
            Kind::Key => self.damage[object * 128 + usize::from(key & 0x7F)] = damage,
            _ => {}
        }
        let failed = match template.breaks.unwrap_or(self.bodies[k].material.failure) {
            Failure::Dents => Some(HappeningKind::Dented),
            Failure::Cracks => Some(HappeningKind::Cracked),
            Failure::Shatters => Some(HappeningKind::Shattered),
            Failure::Never => None,
        };
        if let Some(kind) = failed {
            let key = (kind_of_body == Kind::Key).then_some(key);
            let pieces = pieces.iter().flatten().count() as u32;
            self.happened(Happening { kind, one: self.code(k), other: pieces, speed: speed as f32, key });
        }
        let family = now.wrapping_mul(64).wrapping_add(k as u64) | 1;
        for (n, (hertz, speed)) in pieces.into_iter().flatten().enumerate() {
            let Some(slot) = self.free_slot(true) else { break };
            // Each just clear of what it broke from, along the way it flies.
            let away = unit(speed, [0.0, 0.0, 1.0]);
            let from = add(place, scale(away, reach + 0.012 + 0.004 * n as f64));
            self.make_piece(slot, hertz, speed, from, (material, props), thickness * 0.7, level, spin, breaks_spinning);
            self.bodies[slot].family = family;
            // A piece is known by what it broke from.
            self.bodies[slot].object = object;
        }
        // Shattered whole, it is gone, and lets out what was inside it to fall where it will: an
        // egg shaker shattered went on holding its beads, shaken as an egg no one could hear,
        // and what was in it met it no more as an egg but as a sphere they lay inside (Rory).
        let modes = self.bodies[k].modes.min(32);
        let whole = self.bodies[k].damage.broken.count_ones() as usize >= modes;
        if whole && failed == Some(HappeningKind::Shattered) && !self.bodies[k].template.holds_on {
            self.bodies[k].gone = true;
            self.end_contacts_of(k);
            if self.bodies[k].kind == Kind::Free && !self.bodies[k].loose {
                self.bodies[k].live = false;
            }
            for body in self.bodies.iter_mut().filter(|b| b.live && b.within == Some(k)) {
                body.within = None;
                body.asleep = false;
                body.settling = 0.0;
                body.still = false;
            }
            // A loose one, gone as a placed one is until repaired, waits at home, as it would
            // otherwise fall for good through what it meets no more.
            if self.bodies[k].loose {
                self.send_home(k);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn make_piece(
        &mut self,
        slot: usize,
        hertz: f64,
        speed: [f64; 3],
        place: [f64; 3],
        (material, props): (Material, Properties),
        thickness: f64,
        level: f32,
        spin: f32,
        spins: bool,
    ) {
        let now = self.now;
        self.end_contacts_of(slot);
        let spin_for = if spin > 0.0 {
            f64::from(spin)
        } else if spins {
            0.6 + 0.4 * (draw(&mut self.random) + 1.0)
        } else {
            0.0
        };
        let body = &mut self.bodies[slot];
        *body = Body::empty();
        body.made = now;
        let thickness = thickness.max(5e-4);
        let size = Shape::Bar.size_for(hertz, thickness, &props).min(0.3);
        body.live = true;
        body.kind = Kind::Free;
        body.shape = PIECE;
        body.object = OBJECTS;
        body.form = Shape::Bar;
        body.material = props;
        // A piece is far stronger for its size than what it broke from, and does not break again.
        body.template = Template {
            shape: Shape::Bar,
            material,
            size,
            thickness,
            level,
            spin: spin_for as f32,
            strength: 1e6,
            ..Template::default()
        };
        body.modes = 4;
        body.size = size;
        body.thickness = thickness;
        body.lowest = Shape::Bar.lowest(size, thickness, &props);
        body.follow = 1.0;
        body.mass = Shape::Bar.mass(size, thickness, &props);
        body.radius = Shape::Bar.radius(size, thickness).max(0.004);
        body.turn_inertia = turn_inertia(Shape::Bar, body.mass, size);
        body.area = Shape::Bar.area(size, thickness);
        body.volume = Shape::Bar.volume(size, thickness);
        body.place = place;
        body.place[2] = body.place[2].max(body.radius + 0.02);
        body.speed = speed;
        for (m, spread) in body.spread.iter_mut().enumerate() {
            *spread = ((m as f32) * 0.37).sin();
        }
        for m in 0..MOST_MODES {
            body.ratios[m] = extras()[PIECE - OBJECTS].ratio(m);
        }
    }

    /// Bodies asleep with a spin to give tick as Euler's disk does, and those that have stopped
    /// and gone quiet are taken away.
    pub(super) fn spin_down(&mut self, dt: f64) {
        let rate = self.rate;
        let mut floor_blows = 0.0f32;
        let farthest = FARTHEST;
        let listener = self.air.listener_place();
        // Slow enough to settle goes with gravity: weightless, a ball drifting off a floor it
        // touched is still flying, and settles only once it has all but stopped.
        let still = STILL * (self.gravity.abs() / 9.81).clamp(0.05, 1.0);
        for k in SURFACES..self.bodies.len() {
            // What still has something moving inside it is not done with: an egg dropped asleep
            // on the floor and gone quiet, its shell damped by a hand, was taken away with its
            // beads still running round inside it (Rory: I dropped it and heard no beads).
            let holding = self.bodies[k].live
                && self.bodies[k].asleep
                && self.bodies.iter().any(|b| b.live && b.within == Some(k) && !b.asleep);
            // A loose body goes home once it has come to rest and gone quiet, where its object
            // says so, or at once if it has left the room: it is its object's, and is never taken
            // away.
            let loose = self.bodies[k].live && self.bodies[k].loose;
            let away = loose && !self.bodies[k].gripped && !self.at_home(k);
            let returns = if loose { self.templates[self.bodies[k].object].returns } else { Returns::Stays };
            let body = &mut self.bodies[k];
            if !body.live {
                continue;
            }
            if body.kind == Kind::Free {
                let far = length(sub(body.place, listener)) > farthest || !body.place.iter().all(|x| x.is_finite());
                let lost = body.held == Held::Toward(Hand::Lifts) && body.age as f64 > 2.0 * rate;
                let lost = lost || matches!(body.held, Held::Toward(_)) && body.age as f64 > 4.0 * rate;
                // What is inside something stays, asleep, until it is shaken.
                // Quiet as it was last measured, or still, which is quiet, and is measured no more:
                // a loose ball asleep against the wall with its last measure over SILENT never
                // went home.
                let done = (body.asleep || body.held == Held::Away)
                    && body.spin_left <= 0.0
                    && (body.loudness < SILENT || body.still || body.recent < HEARD_QUIET)
                    && body.within.is_none()
                    && !holding;
                if body.loose {
                    if away && (far || done && returns == Returns::AtRest) {
                        self.send_home(k);
                        continue;
                    }
                } else if far || lost || (done && body.age as f64 > 0.05 * rate) {
                    body.live = false;
                    continue;
                }
                // Coming to rest on something.
                body.resting = body.support > 0.0;
                body.support -= dt;
                // What still rolls or spins is moving, by how fast its surface goes.
                let speed = length(body.speed).max(length(body.turning) * body.radius);
                // A bowl leaning on its rim is slow only for a moment before it tips, and one
                // put to sleep there would lie leaning for good: it settles only lying level,
                // mouth up or down.
                let level = body.form != Shape::Bowl || body.axis[2].abs() > LEVEL_BOWL;
                // A round body rolling as it goes rolls on, slowed by its rolling, until it is
                // slower still.
                let round =
                    matches!(body.form, Shape::Ball | Shape::Shell | Shape::Tube) && body.template.roundness > 0.5;
                let rolling = round
                    && length(body.speed) > STILL_ROLLING
                    && length(body.turning) * body.radius > 0.8 * length(body.speed);
                if !body.asleep
                    && !body.gripped
                    && !rolling
                    && body.held == Held::No
                    && speed < still
                    && body.resting
                    && level
                {
                    body.settling += dt;
                    if body.settling > SETTLING {
                        body.asleep = true;
                        body.speed = [0.0; 3];
                        body.turning = [0.0; 3];
                        if !body.spun && body.template.spin > 0.0 {
                            body.spun = true;
                            body.spin_total = f64::from(body.template.spin);
                            body.spin_left = body.spin_total;
                            body.spin_phase = 0.0;
                        }
                    }
                } else if speed >= still {
                    body.settling = 0.0;
                }
            }
            if body.kind == Kind::Key && body.loudness < SILENT && body.voice.is_none() && body.age as f64 > rate {
                body.live = false;
                continue;
            }
            body.age += u64::from(body.kind != Kind::Free);
            if body.spin_left > 0.0 {
                let left = body.spin_left;
                let total = body.spin_total.max(1e-3);
                let hertz = spin_rate(total, left);
                body.spin_phase += hertz * dt;
                if body.spin_phase >= 1.0 {
                    body.spin_phase -= 1.0;
                    // Each tick a blow on the rim where it touches, which goes round, weaker as
                    // it settles; and on the floor under it.
                    let tilt = (left / total).powf(1.0 / 3.0);
                    let blow = (body.mass * 0.2 * tilt) as f32;
                    body.ticks = body.ticks.wrapping_add(1);
                    let place = (body.ticks as f32 * 0.381_966).fract();
                    let phi: [f32; MOST_MODES] = std::array::from_fn(|m| {
                        if m < body.modes { libm::cosf((m as f32 + 2.0) * place * std::f32::consts::PI) } else { 0.0 }
                    });
                    body.struck_by(&phi, blow);
                    body.knock += f64::from(blow) / body.mass / dt * 0.05;
                    floor_blows += blow;
                }
                body.spin_left -= dt;
            }
        }
        if floor_blows > 0.0 && self.bodies[0].live {
            let floor = &mut self.bodies[0];
            let place = (self.now as f32 * 0.618_034).fract();
            let phi: [f32; MOST_MODES] = std::array::from_fn(|m| {
                if m < floor.modes { libm::sinf((m as f32 + 1.0) * place * std::f32::consts::PI) } else { 0.0 }
            });
            floor.struck_by(&phi, floor_blows);
        }
    }
}
