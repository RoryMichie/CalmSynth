//! Contacts (docs/object-based-kit.md, section 3): where bodies meet, the push between them, and
//! their parting.

use super::*;

impl World {
    /// Finds the contacts this sample: those that go on, with their gaps and normals found again,
    /// and those that begin.
    /// How far bowl `k`'s rim is from what its mouth faces, the mean around the rim, which is
    /// how far the rim's centre is from it: a closed surface, or another bowl's mouth facing it,
    /// as two halves of a coconut are clapped; its radius, as good as open, where it faces
    /// nothing nearer. And whether it is another bowl's.
    pub(super) fn bowl_gap(&self, k: usize) -> (f64, f64, bool) {
        let body = &self.bodies[k];
        let (rim, a) = body.rim();
        let centre = add(body.place, rim);
        // Closed in by so much as its mouth faces it, from not at all at 45 degrees to wholly at
        // 30: a step would push all the air between at once.
        let closed = |facing: f64| {
            let x = ((facing - FACING) / (1.0 - FACING) * 2.0).clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        // Every distance smooth to the last: one stopped at the radius in a sample, a rim opening at
        // 3 m/s stopped dead there, and the air, heard by how fast its squeezing changes, knocked.
        let far = 4.0 * a;
        let (mut gap, mut joined, mut fresh) = (far, 0.0f64, body.made == self.now);
        for face in 0..SURFACES {
            if let Some((inward, by)) = self.room.plane(face, centre)
                && by > -a
            {
                let by = far + (by.clamp(0.0, far) - far) * closed(-dot(body.axis, inward));
                gap = gap.min(by);
            }
        }
        // A slab's faces close it in as the room's do, where the rim is over one: a board a coconut
        // is clopped on, a table a bowl is turned over on.
        for (j, other) in self.bodies.iter().enumerate() {
            let Some(half) = other.half else { continue };
            if j == k || !other.live || other.kind == Kind::Free {
                continue;
            }
            for axis in 0..3 {
                for side in [-1.0, 1.0] {
                    let mut outward = [0.0; 3];
                    outward[axis] = side;
                    let by = (centre[axis] - other.place[axis]) * side - half[axis];
                    let over =
                        (0..3).filter(|&o| o != axis).all(|o| (centre[o] - other.place[o]).abs() < half[o] + 0.5 * a);
                    if over && by > -0.2 * a {
                        let by = far + (by.clamp(0.0, far) - far) * closed(-dot(body.axis, outward));
                        gap = gap.min(by);
                    }
                }
            }
        }
        for (j, other) in self.bodies.iter().enumerate() {
            if j == k || !other.live || other.form != Shape::Bowl {
                continue;
            }
            let (their_rim, _) = other.rim();
            let between = sub(add(other.place, their_rim), centre);
            // Square to the axis as they stand, and along it as far apart as the hand has taken
            // the other: taken across from the lifted distance, a half drawn away seemed to slide
            // off the other, and its air kinked as it did.
            let along = dot(between, body.axis);
            let across = length(sub(between, scale(body.axis, along)));
            let along = along + other.cavity.lifted;
            // Wholly within half its radius of true and fading out by a whole one, as rims overlap
            // all round until one is off the other; and pressed into it, as far as rims are pressed,
            // still on it, fading only once its rim is half a radius past, within the other as
            // one bowl sits in another. Faded from a twentieth of a radius past, a coconut's half
            // pressed by a heavy hand pressed its rim 3 mm into the other's, and the air between
            // flew open at 15 m/s and slammed shut, a whump 12 dB over the clop (Andrew
            // Gillespie: the hand's mass a switch).
            let lined_up = (2.0 - 2.0 * across / a).clamp(0.0, 1.0) * ((along + 0.7 * a) / (0.2 * a)).clamp(0.0, 1.0);
            let by = far + (along.clamp(0.0, far) - far) * closed(-dot(body.axis, other.axis)) * lined_up;
            if by < gap {
                gap = by;
                fresh |= other.made == self.now;
            }
            // Their air is one as they close, and two as they part, by degrees: switched, the
            // volume halved in a sample as two halves drew apart, and their air jumped.
            joined = joined.max((1.0 - by / a).max(0.0).powi(2));
        }
        (a * ((gap + body.cavity.lifted) / a).tanh(), joined, fresh)
    }

    /// The most a free body may be across: half the room's least measure.
    pub(super) fn largest(&self) -> f64 {
        0.5 * self.room.size.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// How many of the contacts' slots to look through: none where none is live, as a quiet
    /// world's samples went on looking through all of them twice.
    pub(super) fn scanned(&self) -> usize {
        if self.live_contacts == 0 { 0 } else { self.contacts.len() }
    }

    pub(super) fn find_contacts(&mut self) {
        // Those held: their geometry again, and those that have parted ended.
        for k in 0..self.scanned() {
            if !self.contacts[k].live {
                continue;
            }
            let (a, b) = (self.contacts[k].a, self.contacts[k].b);
            // A striker taken away meets nothing more: it moves no more and rings on, and its
            // surface's swing could keep a contact from ever parting, pushing forever.
            if self.bodies[a].held == Held::Away || self.bodies[b].held == Held::Away {
                self.contacts[k].live = false;
                self.live_contacts -= 1;
                continue;
            }
            // A striker on its way to be lifted that has pushed and pushes no more has struck: its
            // hand lifts it, as a thumb goes past a tine it has plucked. Against what is free, a blow
            // that chatters goes on while they come together, as a block drives a ball. Waiting for the bodies to part,
            // a ringing tine swinging back into the thumb kept it there, buzzing.
            let held = |j: usize| self.bodies[j].held == Held::Toward(Hand::Lifts);
            let fixed = |j: usize| matches!(self.bodies[j].kind, Kind::Placed | Kind::Key);
            let leaving =
                fixed(a) || fixed(b) || closing(&self.bodies[a], &self.bodies[b], self.contacts[k].normal) <= 0.0;
            if (held(a) || held(b)) && self.contacts[k].peak > 0.0 && !self.contacts[k].pushing && leaving {
                self.part(k);
                continue;
            }
            match self.geometry(a, b) {
                // Apart by more than a centimetre is apart, whatever the modes say they reach.
                Some((_, gap)) if gap > PARTED => self.part(k),
                Some((normal, gap)) if self.bodies[a].live && self.bodies[b].live => {
                    self.contacts[k].normal = normal;
                    self.contacts[k].gap = gap;
                    let contact = self.contacts[k];
                    let reach = self.moved(&contact);
                    if gap - reach + contact.offset > 0.0 && closing(&self.bodies[a], &self.bodies[b], normal) <= 0.0 {
                        self.part(k);
                    }
                }
                _ => self.part(k),
            }
        }
        // New ones: every moving body against every other and the surfaces.
        for a in SURFACES..self.bodies.len() {
            let body = &self.bodies[a];
            if !body.live || body.kind != Kind::Free || body.asleep || body.held == Held::Away || body.gone {
                continue;
            }
            for b in 0..self.bodies.len() {
                if b == a || !self.bodies[b].live || self.bodies[b].held == Held::Away || self.bodies[b].gone {
                    continue;
                }
                // What is inside something meets only it and what else is inside it; what is
                // invisible meets only what is inside it.
                let (inside_a, inside_b) = (self.bodies[a].within, self.bodies[b].within);
                if (inside_a.is_some() || inside_b.is_some())
                    && inside_a != Some(b)
                    && inside_b != Some(a)
                    && inside_a != inside_b
                {
                    continue;
                }
                let invisible = |j: usize| self.bodies[j].template.presence == Presence::Invisible;
                if (invisible(a) && inside_b != Some(a)) || (invisible(b) && inside_a != Some(b)) {
                    continue;
                }
                // A pair of free bodies is found once, from the lower; pieces of one blow do not meet
                // for their first tenth of a second.
                if self.bodies[b].kind == Kind::Free && !self.bodies[b].asleep && b < a {
                    continue;
                }
                let family = self.bodies[a].family;
                if family != 0
                    && self.bodies[b].family == family
                    && (self.bodies[a].age.min(self.bodies[b].age) as f64) < 0.1 * self.rate
                {
                    continue;
                }
                // A striker aimed at a key meets no other key of its object: bars laid closer than
                // they are wide overlap, and a key's striker rang its neighbours (Rory).
                if let Some(target) = self.bodies[a].aimed
                    && b != target
                    && self.bodies[b].kind == Kind::Key
                    && self.bodies[b].object == self.bodies[target].object
                {
                    continue;
                }
                // Near enough to meet first, which is cheap and rarely so; only then whether they
                // are met already, which goes through every contact.
                let Some((normal, gap)) = self.geometry(a, b) else { continue };
                if gap >= 0.0 {
                    continue;
                }
                if self.contacts.iter().any(|c| c.live && ((c.a == a && c.b == b) || (c.a == b && c.b == a))) {
                    continue;
                }
                // A contact begins from what a sample or two of coming together makes: an overlap
                // deeper than that was there already, and is passed through rather than thrown
                // apart.
                // But not against the wall of what it is inside, which it cannot pass through: its
                // overlap fades there (UNSINKING). Its contact ended a little into a soft shell's
                // wall, a bead met the wall again only where the put-back held it, which neither
                // rubs nor holds it up, and five beads in a still rattle ran round in its wall for
                // good, never resting (Rory: objects moving long after they are heard).
                let coming = closing(&self.bodies[a], &self.bodies[b], normal);
                let both_free = self.bodies[b].kind == Kind::Free;
                let walled = inside_a == Some(b) || inside_b == Some(a);
                let fresh = !both_free || walled || -gap <= 3.0 * coming.max(0.0) / self.rate + 1e-4;
                if gap < 0.0 && coming > -1e-3 && fresh {
                    self.begin(a, b, normal, gap);
                }
            }
        }
    }

    /// The normal from body `a` toward `b` and the gap between them, for a free body `a`; nothing
    /// where they are too far apart to be worth looking at.
    pub(super) fn geometry(&self, a: usize, b: usize) -> Option<([f64; 3], f64)> {
        let (one, two) = (&self.bodies[a], &self.bodies[b]);
        // A body inside another meets its inner wall: the way out from the middle through it, and
        // what is left of the room inside.
        for (inner, outer, sign) in [(one, two, 1.0), (two, one, -1.0)] {
            if inner.within == Some(if sign > 0.0 { b } else { a }) {
                let out = sub(inner.place, outer.place);
                let distance = length(out);
                let way = if distance > 1e-12 { scale(out, 1.0 / distance) } else { [0.0, 0.0, -1.0] };
                let room = (outer.radius - outer.thickness).max(1e-4);
                return Some((scale(way, sign), room - inner.radius - distance));
            }
        }
        if two.kind == Kind::Surface {
            let met = self.room.against(b, one.place, one.radius, !one.outside);
            if one.form == Shape::Bowl {
                return met.map(|(normal, gap)| (normal, gap + one.radius - one.extent(normal)));
            }
            return met;
        }
        if let Some(half) = two.half {
            let low = sub(two.place, half);
            let high = add(two.place, half);
            let nearest = std::array::from_fn(|axis| one.place[axis].clamp(low[axis], high[axis]));
            let between = sub(nearest, one.place);
            let distance = length(between);
            let normal = if distance > 1e-9 { scale(between, 1.0 / distance) } else { [0.0, 0.0, -1.0] };
            return Some((normal, distance - one.extent(normal)));
        }
        if let Some(half) = one.half {
            // A box moving into a body: seen from the body, the other way round.
            let low = sub(one.place, half);
            let high = add(one.place, half);
            let nearest = std::array::from_fn(|axis| two.place[axis].clamp(low[axis], high[axis]));
            let between = sub(two.place, nearest);
            let distance = length(between);
            let normal = if distance > 1e-9 { scale(between, 1.0 / distance) } else { [0.0, 0.0, 1.0] };
            return Some((normal, distance - two.extent(scale(normal, -1.0))));
        }
        let between = sub(two.place, one.place);
        let near = one.radius + two.radius + 0.05;
        if dot(between, between) > near * near {
            return None;
        }
        // Two bowls mouth to mouth meet rim on rim: the other's rim is a plane, and this one's
        // meets it where it reaches furthest toward it, off its centre where they are not true,
        // so that pressed together they rock shut. Taken centre to centre, the push went through
        // the middle of a half that came down along its own axis, and it stayed tilted for good.
        if one.form == Shape::Bowl && two.form == Shape::Bowl && dot(one.axis, two.axis) < -FACING {
            let (their_rim, theirs) = two.rim();
            let (own_rim, own) = one.rim();
            let face = add(two.place, their_rim);
            let off = sub(add(one.place, own_rim), face);
            let across = length(sub(off, scale(two.axis, dot(off, two.axis))));
            if across < theirs.max(own) {
                let normal = scale(two.axis, -1.0);
                let nearest = add(one.place, one.arm(normal));
                return Some((normal, dot(sub(nearest, face), two.axis)));
            }
        }
        let distance = length(between);
        let normal = if distance > 1e-12 { scale(between, 1.0 / distance) } else { [0.0, 0.0, -1.0] };
        Some((normal, distance - one.extent(normal) - two.extent(scale(normal, -1.0))))
    }

    pub(super) fn begin(&mut self, a: usize, b: usize, normal: [f64; 3], gap: f64) {
        let Some(k) = self.contacts.iter().position(|c| !c.live) else { return };
        let point_a = self.bodies[a].strike_point();
        // Where a slab is met along its length, from its south end, which for a tine is the held
        // end: a ball on a bar's middle loses the modes still there, as a strike would; anything
        // else anywhere.
        let anywhere = (draw(&mut self.random) as f32 + 1.0) / 2.0;
        let along = match (self.bodies[b].half, self.bodies[b].form.has_places()) {
            (Some(half), true) if half[1] > 1e-6 => {
                let from_south = self.bodies[a].place[1] - (self.bodies[b].place[1] - half[1]);
                ((from_south / (2.0 * half[1])).clamp(0.0, 1.0)) as f32
            }
            _ => anywhere,
        };
        let point_b = self.bodies[b].strike_fresh_take().unwrap_or(along);
        let (one, two) = (&self.bodies[a], &self.bodies[b]);
        let met_at = closing(one, two, normal).max(0.0);
        let combined = one.material.against(&two.material);
        let back = scale(normal, -1.0);
        let (curve_a, curve_b) = (one.curve(normal), two.curve(back));
        let curvature = match (curve_a > 0.0, curve_b > 0.0 && two.half.is_none() && two.kind != Kind::Surface) {
            (true, true) => 1.0 / (1.0 / curve_a + 1.0 / curve_b),
            (true, false) => curve_a,
            (false, true) => curve_b,
            (false, false) => 0.01,
        };
        let mut stiffness = 4.0 / 3.0 * combined * curvature.max(1e-5).sqrt();
        // The mass the contact meets, all that moves where it touches: each body's rigid mass and
        // each of its modes that pushes back, a quarter of the body's over its shape there
        // squared, all of them moving at once, so 1 / m = the sum of 1 / M and phi^2 / (M / 4)
        // over both bodies. It is often far lighter than either body, and the contact is timed
        // by it, or it would ring faster than it is worked.
        let give = |body: &Body, point: f32, shaped: &Shaped, toward: [f64; 3]| -> f64 {
            let mut rigid = 1.0 / body.inertia();
            // A bowl met off its centre also turns: lighter, by the arm's square over its inertia.
            if body.form == Shape::Bowl && body.kind == Kind::Free && body.turn_inertia > 0.0 {
                let twist = cross(body.arm(toward), toward);
                rigid += dot(twist, twist) / body.turn_inertia;
            }
            if body.hollow() <= 0.0 || !body.mass.is_finite() || body.kind == Kind::Surface && body.mass > 1e3 {
                return rigid;
            }
            let modal = body.mass / 4.0 / body.hollow();
            // A bowl met near its pole hardly moves there in its modes, and meets the contact by
            // little more than its rigid mass.
            let shapes: f64 =
                (0..body.modes).map(|m| f64::from(shaped.at(m, point) * body.rung_toward(toward, m)).powi(2)).sum();
            rigid + shapes / modal
        };
        let yielding = give(one, point_a, pick(&self.shapes, one.shape), normal)
            + give(two, point_b, pick(&self.shapes, two.shape), back);
        let mass = if yielding > 0.0 && yielding.is_finite() { 1.0 / yielding } else { one.mass };
        // The contact is a spring, stiffest at its deepest, on the lightest mass it meets: it
        // rings at w = sqrt(1.5 K sqrt(deepest) / m), the deepest being what the blow presses in
        // or what the body's own weight does, whichever is more. It is worked often enough that
        // w is under 0.4 radians a step, and softened until it is no faster than FASTEST radians
        // a sample, which keeps its push and loses only what is above half the rate.
        let v = met_at.max(0.05);
        let weight = if one.kind == Kind::Free { one.mass * self.gravity.abs() } else { 0.0 };
        let deepest = |stiffness: f64| {
            let blow = (5.0 * mass * v * v / (4.0 * stiffness)).powf(0.4);
            let rest = (weight / stiffness).powf(2.0 / 3.0);
            blow.max(rest).max(1e-12)
        };
        // Stiffer at its deepest where the softer hardens (Properties::hardening), and timed so
        // from the start: timed by Hertz's alone, it was found too fast as it pressed in and
        // softened then, giving back less than it took, and a rubber ball dropped kept half its
        // speed at each bounce where rubber keeps four fifths.
        let (hardening, depth) = if one.material.hardening.0 >= two.material.hardening.0 {
            one.material.hardening
        } else {
            two.material.hardening
        };
        let harder = |deep: f64| {
            if hardening > 0.0 { (deep / depth).powf(hardening).min(1e4) * (1.5 + hardening) / 1.5 } else { 1.0 }
        };
        let ringing = |stiffness: f64| {
            let deep = deepest(stiffness);
            (1.5 * stiffness * harder(deep) * deep.sqrt() / mass).sqrt()
        };
        let most = 0.4 * self.rate;
        let w = ringing(stiffness);
        let unsoftened = stiffness;
        // A gentle one is worked once a sample, and so softened by the depth its blow will reach
        // until a sample holds it: softened by the depth it begins at, nothing, two steel marbles
        // meeting at 0.36 m/s stopped dead in a sample, and their knock cracked (Rory).
        let gentle = met_at < GENTLE;
        let substeps = if w <= most || gentle { 1 } else { SUBSTEPS };
        // Softened, it is heard as it would be unsoftened: see Body::unheard.
        let foretold = gentle && w > most;
        let most = if gentle { most } else { FASTEST * self.rate };
        if w > most {
            // w goes as K^0.4 at the blow's depth and K^(1/6) at rest's; the blow's law is the
            // faster to come down, and the loop makes sure of the other.
            stiffness *= (most / w).powf(2.5);
            for _ in 0..8 {
                let w = ringing(stiffness);
                if w <= most {
                    break;
                }
                stiffness *= (most / w).powi(6);
            }
        }
        // The lesser of the two materials', times what each object's bounce makes of it.
        let bounce = |t: &Template| if t.bounce.is_finite() { t.bounce.clamp(0.0, 100.0) } else { 1.0 };
        let restitution =
            (one.material.bounce_with(&two.material) * bounce(&one.template) * bounce(&two.template)).min(1.0);
        // Less as it meets more slowly: see LIVELY.
        let restitution = restitution * met_at * met_at / (met_at * met_at + LIVELY * LIVELY);
        let mut contact = Contact {
            live: true,
            a,
            b,
            normal,
            gap,
            stiffness,
            lambda: 8.0 * (1.0 - restitution) / (5.0 * restitution.max(0.05) * met_at.max(0.2)),
            met_at,
            phi_a: [0.0; MOST_MODES],
            phi_b: [0.0; MOST_MODES],
            substeps,
            mass,
            friction: one.material.rubs_with(&two.material),
            offset: 0.0,
            peak: 0.0,
            begun: self.now,
            pushing: false,
            foretold,
            restitution,
            radius: curvature.max(1e-5),
            hertz: unsoftened,
            hardening: (hardening, depth),
            rough: [0.0; 2],
            riding: [0.0; 2],
            fine: false,
            yields: one.material.yields.min(two.material.yields),
            deepest: 0.0,
            deepest_push: 0.0,
        };
        let (shape_a, shape_b) = (pick(&self.shapes, one.shape), pick(&self.shapes, two.shape));
        for m in 0..MOST_MODES {
            contact.phi_a[m] = if m < one.modes { shape_a.at(m, point_a) * one.rung_toward(normal, m) } else { 0.0 };
            contact.phi_b[m] = if m < two.modes { shape_b.at(m, point_b) * two.rung_toward(back, m) } else { 0.0 };
        }
        let overlap = -gap + self.moved(&contact);
        let fair = 3.0 * met_at / self.rate + 1e-6;
        contact.offset = (overlap - fair).max(0.0);
        if met_at >= TOLD_HIT {
            let key = [a, b].iter().find(|&&j| self.bodies[j].kind == Kind::Key).map(|&j| self.bodies[j].key);
            self.happened(Happening {
                kind: HappeningKind::Hit,
                one: self.code(a),
                other: self.code(b),
                speed: met_at as f32,
                key,
            });
        }
        if foretold {
            let (ia, ib) = (self.bodies[a].inertia(), self.bodies[b].inertia());
            let reduced = 1.0 / (1.0 / ia + 1.0 / ib);
            let blow = (1.0 + restitution) * met_at * reduced;
            for (j, inertia, sign) in [(a, ia, -1.0), (b, ib, 1.0)] {
                let body = &mut self.bodies[j];
                if inertia.is_finite() && body.kind == Kind::Free {
                    body.knock += sign * blow / inertia * dot(normal, body.toward) / (1.0 / self.rate);
                }
            }
            // And its modes are rung by what its blow would truly hold beside what its softened
            // pushes will: each mode by J (H(true) - H(softened)), H a half sine's spectrum at its
            // frequency, the blow as long as Hertz has it at its own stiffness, 2.94 * deepest / v,
            // the softened as half its period. Softened, every bead's tap on its egg lasted some
            // 160 microseconds, a steel bead's as a plastic one's, and rang nothing above a few
            // kilohertz (Rory: changing the beads' material does almost nothing). Its pushes still
            // ring the modes, as their modes push back on it: rung all at once and its pushes then
            // left out, a thin lid's modes pushed it up off the floor with nothing to take it from
            // them, and it rose faster than it fell.
            let v = met_at.max(1e-3);
            let deepest = (5.0 * reduced * v * v / (4.0 * unsoftened)).powf(0.4);
            let tau = 2.94 * deepest / v;
            let softened = std::f64::consts::PI / ringing(stiffness);
            let (phi_a, phi_b) = (contact.phi_a, contact.phi_b);
            self.bodies[a].struck_by_blow(&phi_a, blow as f32, tau, softened);
            self.bodies[b].struck_by_blow(&phi_b, blow as f32, tau, softened);
        }
        self.contacts[k] = contact;
        self.live_contacts += 1;
        // Only a bump wakes what sleeps; what comes to rest on it leaves it be; and nothing
        // inside it does, as a loose egg hanging where it was put would fall at its beads'
        // settling.
        if self.bodies[b].asleep && met_at > BUMP && self.bodies[a].within != Some(b) {
            self.bodies[b].settling = 0.0;
            self.bodies[b].asleep = false;
        }
    }

    /// How far the two surfaces of `contact` have moved toward each other by their modes, held
    /// to half a radius: against a surface, the body's own, as a thin soft shell's lowest
    /// mode, linear, would bend it further than it is wide and let it sink through the floor;
    /// between two bodies, the larger's, as a kalimba's tine, a millimetre thick, swings its tip
    /// further than that toward the thumb that plucks it again, and smoothly, as a ringing body
    /// swings through it fast. Held to the smaller's and clipped, a ringing tine's surface flipped from one end of a millimetre to the other as it
    /// swung, and every pluck of a ringing tine clicked (Rory).
    pub(super) fn moved(&self, contact: &Contact) -> f64 {
        let (one, two) = (&self.bodies[contact.a], &self.bodies[contact.b]);
        let moved = one.surface_moved(&contact.phi_a) + two.surface_moved(&contact.phi_b);
        let smaller = match (one.kind == Kind::Surface, two.kind == Kind::Surface) {
            (true, _) => two.radius,
            (_, true) => one.radius,
            _ => one.radius.max(two.radius),
        };
        let most = 0.5 * smaller.max(1e-4);
        if one.kind == Kind::Surface || two.kind == Kind::Surface {
            moved.clamp(-most, most)
        } else {
            most * (moved / most).tanh()
        }
    }

    /// Works contact `k` over a step of `dt` seconds.
    /// What a contact pushes with where its surfaces yield, given what Hertz's law has it push
    /// with, `spring`; and its deepest and its push there, to be kept. Thornton's (1997): the
    /// true overlap d found from Hertz's push at the true stiffness, softened or not; up to
    /// d_y = R (pi p / (2 E*))^2 as Hertz has it, and past it, pressing further, a pressure
    /// held to p over the patch, so that the push grows as the overlap,
    ///
    /// ```text
    /// F = F_y + pi p R (d - d_y)
    /// ```
    ///
    /// and coming back, elastically, as a patch flattened to a larger radius, from the deepest
    /// d_m and its push F_m to nothing at the dent's depth d_p:
    ///
    /// ```text
    /// R_p = 4 E* / (3 F_m) ((2 F_m + F_y) / (2 pi p))^1.5,   F = 4/3 E* sqrt(R_p) (d - d_p)^1.5
    /// ```
    ///
    /// So a hard blow on steel meets longer and pushes less than Hertz alone has it, its click
    /// duller, and gives back less of its speed, as (v_y / v)^(1/4) far past it.
    pub(super) fn yielded(contact: &Contact, spring: f64) -> (f64, f64, f64) {
        let (p, r, k) = (contact.yields, contact.radius.max(1e-6), contact.hertz.max(1e-9));
        let (deepest, most) = (contact.deepest, contact.deepest_push);
        if !(spring > 0.0 && spring.is_finite() && p.is_finite()) {
            return (spring, deepest, most);
        }
        let d = (spring / k).powf(2.0 / 3.0);
        let stiff = 0.75 * k / r.sqrt();
        let start = r * (std::f64::consts::PI * p / (2.0 * stiff)).powi(2);
        let at_start = k * start * start.sqrt();
        if d <= start && deepest <= start {
            return (spring, deepest.max(d), most.max(spring));
        }
        if d >= deepest {
            let push = at_start + std::f64::consts::PI * p * r * (d - start);
            return (push.min(spring), d, push.min(spring));
        }
        let flattened =
            4.0 * stiff / (3.0 * most) * ((2.0 * most + at_start) / (2.0 * std::f64::consts::PI * p)).powf(1.5);
        let back = 4.0 / 3.0 * stiff * flattened.sqrt();
        let dent = deepest - (most / back).powf(2.0 / 3.0);
        let push = back * (d - dent).max(0.0).powf(1.5);
        (if push.is_finite() { push.min(spring) } else { 0.0 }, deepest, most)
    }

    pub(super) fn push(&mut self, k: usize, dt: f64) {
        let contact = self.contacts[k];
        let (a, b) = (contact.a, contact.b);
        let normal = contact.normal;
        let moved = self.moved(&contact);
        let rigid = closing(&self.bodies[a], &self.bodies[b], normal);
        let overlap = -contact.gap + moved - contact.offset;
        let mut force = 0.0;
        if overlap > 0.0 {
            // The damping follows the bodies coming together, not their surfaces ringing: a
            // ringing surface's speed, clamped where the force would pull, would be rectified
            // into a push, and a piece on a piece would bounce higher each time. Nor does it
            // take the push away altogether, as it would for a body drifting off faster than it
            // came, which a resting or buzzing contact does: a surface then sinks into what it
            // touches unresisted, and meets the whole of Hertz's force at once when it turns.
            let rate = rigid;
            // Harder as a soft body is pressed further (Properties::hardening).
            let (hardening, depth) = contact.hardening;
            let harder = if hardening > 0.0 { (overlap / depth).powf(hardening).min(1e4) } else { 1.0 };
            force = contact.stiffness * harder * overlap * overlap.sqrt() * (1.0 + contact.lambda * rate).max(0.2);
            // A gentle or settled contact, softened to be worked once a sample, rings at a few
            // kilohertz where a real one rings far above hearing and dies at once: it is damped
            // critically, c = 2 sqrt(k m), k its stiffness at its depth, so that what rests on it
            // does not bounce on it. Undamped, steel marbles lying on one another chattered at
            // some 2 kHz in bursts, a pulse wave as they settled (Rory).
            // A gentle one is damped from its start, by as much as gives back its restitution,
            // zeta = -ln e / sqrt(pi^2 + ln^2 e), critically as that goes to nothing: damped by
            // Flores's law, whose speed it met at is held to no less than 0.2 m/s and whose push
            // is never less than a fifth, a gentle blow gave back nearly all it met, and a bead
            // rolling round inside its egg hopped off the wall and met it again every few
            // milliseconds, each a new blow and a new knock, and was never settled (Rory: the
            // beads zip).
            let settled = (self.now - contact.begun) as f64 > SETTLED * self.rate && contact.substeps == 1;
            let gentle = contact.met_at < GENTLE && contact.substeps == 1;
            if settled || gentle {
                let e = if settled { 0.0 } else { contact.restitution.clamp(1e-3, 1.0) };
                let zeta =
                    if e <= 1e-3 { 1.0 } else { -e.ln() / (std::f64::consts::PI.powi(2) + e.ln().powi(2)).sqrt() };
                let k = 1.5 * contact.stiffness * harder * overlap.sqrt();
                let spring = contact.stiffness * harder * overlap * overlap.sqrt();
                force = (spring + 2.0 * zeta * (k * contact.mass).sqrt() * rate).max(0.2 * spring);
            }
            if contact.yields.is_finite() {
                let spring = contact.stiffness * harder * overlap * overlap.sqrt();
                let (yielded, deepest, push) = Self::yielded(&contact, spring);
                if spring > 0.0 && yielded < spring {
                    force *= yielded / spring;
                }
                self.contacts[k].deepest = deepest;
                self.contacts[k].deepest_push = push;
            }
            if !force.is_finite() {
                force = 0.0;
            }
            force = force.min(1e9);
        }
        let impulse = force * dt;
        // What sleeps is held still by what only rests on it, met at no speed, as a pile settles
        // from the bottom up; only a bump wakes it. Pushed awake by it, a marble lying under
        // another fell back asleep at the sample's end, its speed stopped, and so every sample,
        // the contact catching and letting go of it a pulse at some 215 Hz (Rory: the last of
        // the beads settling buzzed as a pulse wave).
        let resting = contact.met_at <= BUMP;
        let inside = self.bodies[a].within == Some(b) || self.bodies[b].within == Some(a);
        let held = |body: &Body| if body.asleep && (resting || inside) { f64::INFINITY } else { body.inertia() };
        let (ia, ib) = (held(&self.bodies[a]), held(&self.bodies[b]));
        if impulse > 0.0 {
            // Along the normal, and friction along the surfaces where they touch, each surface
            // moving there by its body's speed and its turning: w x r, r from its centre to the
            // touch. Friction takes the sliding away, but no more than stops it, by the mass the
            // touch has along the surfaces, 1 / (1/ma + ra^2/Ia + 1/mb + rb^2/Ib): a ball thrown
            // spinning skids, grips, and rolls.
            let (one, two) = (&self.bodies[a], &self.bodies[b]);
            let free = |inertia: f64, body: &Body| inertia.is_finite() && body.turn_inertia > 0.0;
            let (turns_a, turns_b) = (free(ia, one), free(ib, two));
            let arm_a = if turns_a { one.arm(normal) } else { [0.0; 3] };
            let arm_b = if turns_b { two.arm(scale(normal, -1.0)) } else { [0.0; 3] };
            let surface_a = add(one.speed, cross(one.turning, arm_a));
            let surface_b = add(two.speed, cross(two.turning, arm_b));
            let relative = sub(surface_a, surface_b);
            let along = scale(normal, dot(relative, normal));
            let sliding = sub(relative, along);
            let slide = length(sliding);
            let rub = if slide > 1e-9 { scale(sliding, 1.0 / slide) } else { [0.0; 3] };
            let give = |inertia: f64, turns: bool, arm: [f64; 3], body: &Body| {
                let moves = if inertia.is_finite() { 1.0 / inertia } else { 0.0 };
                let spins = if turns { dot(arm, arm) / body.turn_inertia } else { 0.0 };
                moves + spins
            };
            let gives = give(ia, turns_a, arm_a, one) + give(ib, turns_b, arm_b, two);
            let rubbed = if gives > 0.0 { (contact.friction * impulse).min(slide / gives) } else { 0.0 };
            // Rolling, a soft body gives way ahead of where it touches and is slowed: a share of
            // the push, 0.02 (1 - restitution), against its turning across the normal; and
            // turning about the normal, as a top on the floor, is rubbed down by its friction.
            // A body less than round is slowed so as well by its friction, by how far it is from
            // round: a grain does not roll, and tumbles and slides to a stop (Rory: beads in a
            // shaker roll a little, but never on and on as marbles do).
            let roll = (0.02 * (1.0 - one.material.restitution.min(two.material.restitution))).max(0.002);
            let roll_of = |body: &Body| roll + contact.friction * f64::from(1.0 - body.template.roundness);
            for (k, inertia, turns, arm, sign) in [(a, ia, turns_a, arm_a, -1.0), (b, ib, turns_b, arm_b, 1.0)] {
                if !inertia.is_finite() {
                    continue;
                }
                let body = &mut self.bodies[k];
                let rub_force = scale(rub, sign * rubbed);
                for axis in 0..3 {
                    body.speed[axis] += rub_force[axis] / inertia;
                }
                if turns {
                    let twist = cross(arm, rub_force);
                    let reach = length(arm);
                    let about = scale(normal, dot(body.turning, normal));
                    let across = sub(body.turning, about);
                    let slowed = |w: [f64; 3], by: f64| {
                        let size = length(w);
                        if size > 1e-12 { scale(w, 1.0 - (by / size).min(1.0)) } else { w }
                    };
                    let across = slowed(across, roll_of(body) * impulse * reach / body.turn_inertia);
                    let about = slowed(about, contact.friction * impulse * 0.1 * reach / body.turn_inertia);
                    body.turning = add(add(across, about), body.turned_by(twist));
                }
                // Woken by a bump, it settles again from the start: still counted settled, it fell
                // back asleep, its speed stopped dead, at once, and so at every bump of a bead
                // running round its egg, each stop a knock, a burst of them (Rory). What only lies
                // on it, met at no speed, does not: a pile would never settle.
                if body.asleep && contact.met_at > BUMP {
                    body.settling = 0.0;
                }
                body.asleep = false;
            }
            for (k, inertia, turns, arm, sign) in [(a, ia, turns_a, arm_a, -1.0), (b, ib, turns_b, arm_b, 1.0)] {
                if inertia.is_finite() {
                    let body = &mut self.bodies[k];
                    for axis in 0..3 {
                        body.speed[axis] += sign * normal[axis] * impulse / inertia;
                    }
                    if contact.foretold {
                        for axis in 0..3 {
                            body.unheard[axis] += sign * normal[axis] * impulse / inertia;
                        }
                    }
                    // A bowl is pushed where it touches, off its centre: the push turns it, which
                    // rocks it on its dome and tips it onto its rim.
                    if turns && body.form == Shape::Bowl {
                        let twist = cross(arm, scale(normal, sign * impulse));
                        body.turning = add(body.turning, body.turned_by(twist));
                    }
                }
            }
            self.bodies[a].struck_by(&contact.phi_a, impulse as f32);
            self.bodies[b].struck_by(&contact.phi_b, impulse as f32);
            self.rough(k, ia, ib, force, dt);
        }
        let contact = &mut self.contacts[k];
        contact.peak = contact.peak.max(force);
        contact.pushing = force > 0.0;
        // The gap closes by how fast they come together.
        contact.gap -= closing(&self.bodies[a], &self.bodies[b], normal) * dt;
    }

    /// What rolls or slides in contact `k` goes over the roughness of the surfaces, and is heard
    /// to (docs/object-based-kit.md, section 3.12). Their height profile is a random one in the
    /// distance gone, of the two materials' rms heights together and their mean correlation
    /// length, smoothed over the contact's own patch, sqrt(R* overlap), as a ball feels nothing
    /// smaller than where it touches, and smoothed twice, so that it has a slope. The bodies
    /// ride it through the contact's own spring, Hertz's at the depth they rest at, unsoftened,
    /// as van den Doel's contact filter has it: slower than the spring rings they follow it, and
    /// faster it only presses them, the spring's push following the bumps' height. What the
    /// spring pushes beyond their resting push rings both bodies' modes and moves neither, and it
    /// never pulls: where the profile falls away faster than they can follow, it lets go, as a
    /// ball rolled fast over bumps leaves the floor. Pushed instead by their reduced mass times
    /// the profile's change of speed, with no spring between, a steel ball rolled on glass was
    /// asked to follow at a hundred and sixty times gravity. Sliding, by the share of its speed
    /// that slips, it is rougher, three times at a full slide, as scraping is noisier than
    /// rolling. `ia` and `ib` are the bodies' masses as the contact holds them, and `force` its
    /// push this step of `dt`.
    fn rough(&mut self, k: usize, ia: f64, ib: f64, force: f64, dt: f64) {
        let contact = self.contacts[k];
        let (one, two) = (&self.bodies[contact.a], &self.bodies[contact.b]);
        let along = sub(one.speed, two.speed);
        let across = sub(along, scale(contact.normal, dot(along, contact.normal)));
        let going = length(across);
        let reduced = 1.0 / (1.0 / ia + 1.0 / ib);
        if going < 1e-3 || !reduced.is_finite() || reduced <= 0.0 || force <= 0.0 {
            self.contacts[k].riding = [0.0; 2];
            return;
        }
        let (ra, rb) = (one.material.roughness, two.material.roughness);
        // How much of its going slips, at the surfaces where they touch.
        let arm = |body: &Body, toward: [f64; 3]| {
            if body.turn_inertia > 0.0 { cross(body.turning, body.arm(toward)) } else { [0.0; 3] }
        };
        let surface =
            sub(add(one.speed, arm(one, contact.normal)), add(two.speed, arm(two, scale(contact.normal, -1.0))));
        let slipping = length(sub(surface, scale(contact.normal, dot(surface, contact.normal))));
        let slip = (slipping / going).min(1.0);
        let height = (ra.0 * ra.0 + rb.0 * rb.0).sqrt() * (1.0 + 2.0 * slip);
        // Where they would rest, pressed by the push they have: Hertz's depth and patch.
        let pressed = force / contact.hertz.max(1e-9);
        let depth = (pressed * pressed).cbrt();
        let patch = (contact.radius * depth).sqrt();
        let grain = 0.5 * (ra.1 + rb.1);
        let smoothed = grain.max(patch);
        let height = height * (grain / smoothed).sqrt();
        let kept = (-going * dt / smoothed).exp();
        // Its innovation uniform, of unit variance: the profile wants its spread, not a normal's
        // shape, and a normal's draw, a logarithm, a root, and a cosine every sample of every
        // rolling contact, cost tennis a third more than before it rolled.
        let n = draw(&mut self.random) * 3f64.sqrt();
        // The contact's spring at that depth, and how fast it rings with them on it, damped a
        // little, as the surfaces' own loss does.
        let spring = 1.5 * contact.hertz * depth.sqrt();
        let w = (spring / reduced).sqrt();
        let contact = &mut self.contacts[k];
        contact.rough[0] = kept * contact.rough[0] + height * (1.0 - kept * kept).sqrt() * n;
        contact.rough[1] = kept * contact.rough[1] + (1.0 - kept) * contact.rough[0];
        let profile = contact.rough[1];
        let [riding, rate] = contact.riding;
        let pressed = (spring * (profile - riding) - 0.2 * w * reduced * rate).max(-force);
        let rate = rate + pressed / reduced * dt;
        contact.riding = [riding + rate * dt, rate];
        let impulse = pressed * dt;
        if impulse.is_finite() && impulse != 0.0 {
            let (a, b) = (contact.a, contact.b);
            let (phi_a, phi_b) = (contact.phi_a, contact.phi_b);
            self.bodies[a].struck_by(&phi_a, impulse as f32);
            self.bodies[b].struck_by(&phi_b, impulse as f32);
        }
    }

    /// Contact `k` parts: what the blow did is done to both, and a held striker's hand does as it
    /// says.
    pub(super) fn part(&mut self, k: usize) {
        let contact = self.contacts[k];
        self.contacts[k].live = false;
        self.live_contacts -= 1;
        let (a, b) = (contact.a, contact.b);
        // The hand does as it says with its striker, whichever of the two it is: a pair of free
        // bodies is held in the order they were found, a ball struck as often first as last.
        for (held, toward) in [(a, contact.normal), (b, scale(contact.normal, -1.0))] {
            if let Held::Toward(hand) = self.bodies[held].held {
                let body = &mut self.bodies[held];
                body.held = match hand {
                    // A rolling hand's every stroke is a strike that lifts (World::begin_roll).
                    Hand::Lifts | Hand::Rolls => Held::Away,
                    Hand::Presses => Held::Pressing,
                    // A holding hand makes no striker (World::take_hold).
                    Hand::LetsFall | Hand::Holds | Hand::Rubs | Hand::Damps => Held::No,
                };
                if body.held == Held::Pressing {
                    body.press = toward;
                    body.speed = scale(toward, 0.05);
                }
            }
        }
        // They part no faster than they met: a contact gives back no more than it took, whatever
        // its arithmetic did with a body that bent a long way.
        let parting = -closing(&self.bodies[a], &self.bodies[b], contact.normal);
        let most = contact.met_at.max(0.05);
        if parting > most {
            let excess = parting - most;
            let (ia, ib) = (self.bodies[a].inertia(), self.bodies[b].inertia());
            let share_a = if ia.is_finite() && ib.is_finite() {
                ib / (ia + ib)
            } else if ia.is_finite() {
                1.0
            } else {
                0.0
            };
            let normal = contact.normal;
            for axis in 0..3 {
                self.bodies[a].speed[axis] += normal[axis] * excess * share_a;
                self.bodies[b].speed[axis] -= normal[axis] * excess * (1.0 - share_a);
            }
        }
        if contact.met_at > 0.0 {
            self.blown(a, contact.met_at, contact.normal);
            self.blown(b, contact.met_at, scale(contact.normal, -1.0));
        }
    }
}
