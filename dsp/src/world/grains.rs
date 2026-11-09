//! Many grains in what holds them (docs/object-based-kit.md, section 3.11): a shaker's rice,
//! seeds, sand, or shot, too many to work one by one, worked as a cloud and by chance, in the
//! manner of Cook's PhISEM (1997) but driven by the world's own motion (Rory: the real "shhh"
//! of a shaker, which five to sixteen beads never make).
//!
//! The grains move together as one cloud, under gravity, free within a little of what holds them,
//! the less the fuller. Where the cloud meets the wall it is turned back as a lump, and what that
//! loses stirs the grains among themselves: their agitation, a mean square speed. So a container
//! falling freely is silent, its grains falling with it; landing, they chick; shaken, the cloud is
//! thrown from wall to wall. The agitation dies by the grains' collisions, each grain meeting
//! another at its speed over its free path, or landing again under gravity, whichever is
//! sooner, and keeping e^2 of what they meet with, sooner for grains less round. And where the
//! cloud meets the wall, every grain of it arrives at it, one after another as it piles against
//! it, each a sharp blow: the "ch" of a shaker. Collisions come by chance at that rate: a share of them strike the wall,
//! each a blow of a grain on the container's modes at a place drawn at random, as long as Hertz's
//! law has it; and every one is a grain's own click, a small sphere stopped. However many in a
//! sample, they are given as one of as many times the power, so the cost is the same for ten
//! grains as for ten thousand.

use super::*;

/// The most grains an object may be, as a cloud.
pub const MOST_GRAINS: f32 = 5000.0;

/// How fast the cloud must meet the wall to stir its grains, in metres a second: slower, it lies
/// on it, pressing it by its weight, as it does every sample at rest, and stirs nothing.
const RESTING: f64 = 0.02;

/// Grains, as a cloud in a body that holds them.
#[derive(Clone, Copy, Debug)]
pub(super) struct Grains {
    /// How many, and which object they are.
    pub(super) count: f64,
    object: usize,
    /// One grain's mass and radius, and the whole cloud's mass.
    mass: f64,
    radius: f64,
    cloud: f64,
    /// Their restitution among themselves and with the wall, their roundness, and how much of
    /// their push on the wall friction takes from their sliding along it, less as they roll.
    among: f64,
    wall: f64,
    round: f64,
    friction: f64,
    /// How far the cloud's centre may move from the container's, in metres; the mean free path
    /// between grains; and the share of collisions that are with the wall.
    pub(super) free: f64,
    pub(super) path: f64,
    pub(super) wall_share: f64,
    /// The cloud's place from the container's centre, and its speed.
    pub(super) place: [f64; 3],
    speed: [f64; 3],
    /// Their agitation, a mean square speed.
    pub(super) agitation: f64,
    /// A grain's click, heard as a body's knock is: what the clicks this sample stop of their
    /// speed, through the one-pole of ka = 1, and the last sample's.
    heard: f64,
    compact: f64,
    /// A grain's blow on the wall: the wall's and grain's stiffness for Hertz's law.
    stiffness: f64,
    random: u64,
    /// What their clicks gave out this sample, in pascals at a metre.
    pub(super) click: f64,
    /// Grains of a lump that met the wall still to arrive at it, how fast, and over how long.
    arriving: f64,
    arriving_at: f64,
    arriving_for: f64,
}

impl Grains {
    pub(super) const NONE: Self = Self {
        count: 0.0,
        object: 0,
        mass: 0.0,
        radius: 0.0,
        cloud: 0.0,
        among: 0.5,
        wall: 0.5,
        round: 1.0,
        friction: 0.3,
        free: 0.0,
        path: 1.0,
        wall_share: 0.0,
        place: [0.0; 3],
        speed: [0.0; 3],
        agitation: 0.0,
        heard: 0.0,
        compact: 1.0,
        stiffness: 1.0,
        random: 0x9E37_79B9_7F4A_7C15,
        click: 0.0,
        arriving: 0.0,
        arriving_at: 0.0,
        arriving_for: 1.0,
    };

    /// Whether they are still, nothing among them to be heard or worked.
    pub(super) fn quiet(&self) -> bool {
        self.count <= 0.0 || self.agitation < 1e-10 && self.heard.abs() < 1e-12 && self.arriving < 0.5
    }

    /// How much more their container is damped by lying in them than it would be: by the share of
    /// their mass in its own, a can of rice dull where an empty one rings.
    pub(super) fn damping(&self, container: f64) -> f64 {
        if self.count <= 0.0 { 1.0 } else { 1.0 + self.cloud / container.max(1e-9) }
    }

    fn draw(&mut self) -> f64 {
        draw(&mut self.random)
    }

    /// A draw from a normal distribution, by Box and Muller.
    fn gauss(&mut self) -> f64 {
        let u = (self.draw() * 0.5 + 0.5).max(1e-12);
        let v = self.draw() * 0.5 + 0.5;
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

impl World {
    /// The grains in body `c` as its objects now stand, found at every retuning: those of an
    /// object inside the object `c` is, by its grains.
    pub(super) fn find_grains(&mut self, c: usize, rate: f64) {
        let container = &self.bodies[c];
        let holds = container.live && !container.gone && container.kind != Kind::Surface && container.object < OBJECTS;
        let found = holds
            .then(|| {
                (0..OBJECTS).find(|&k| {
                    let t = &self.templates[k];
                    t.role == Role::Inside && t.within == container.object && k != container.object && t.grains >= 1.0
                })
            })
            .flatten();
        let Some(k) = found else {
            self.bodies[c].grains.count = 0.0;
            return;
        };
        let t = self.templates[k];
        let props = t.properties();
        let room = (container.radius - container.thickness).max(1e-4);
        // As many as there are fill no more than 0.6 of it, as spheres poured in fill at most
        // 0.64: bigger, they are made smaller.
        let count = f64::from(t.grains.min(MOST_GRAINS));
        let radius = (t.size / 2.0).min(room * (0.6 / count).cbrt()).max(1e-4);
        let mass = Shape::Ball.mass(2.0 * radius, 2.0 * radius, &props);
        let fill = count * (radius / room).powi(3);
        let free = ((room - radius) * (1.0 - 0.8 * fill.cbrt())).max(radius * 0.5);
        // Between grains, their spacing less their size; at least a fifth of a radius.
        let path = (2.0 * radius * (fill.max(1e-6).cbrt().recip() - 1.0)).max(0.2 * radius);
        let wall_share = (3.0 * radius / room * count.cbrt()).min(1.0) / 2.0;
        let grains = &mut self.bodies[c].grains;
        let fresh = grains.count <= 0.0 || grains.object != k;
        grains.count = count;
        grains.object = k;
        grains.mass = mass;
        grains.radius = radius;
        grains.cloud = mass * count;
        grains.among = props.bounce_with(&props);
        grains.wall = props.bounce_with(&self.bodies[c].material);
        grains.round = f64::from(t.roundness);
        let rubs = props.rubs_with(&self.bodies[c].material);
        grains.friction = rubs * (1.0 - grains.round) + 0.02 * grains.round;
        grains.free = free;
        grains.path = path;
        grains.wall_share = wall_share;
        grains.compact = 1.0 - (-343.0 / radius / rate).exp();
        grains.stiffness = 4.0 / 3.0 * props.against(&self.bodies[c].material) * radius.sqrt();
        if fresh {
            // Settled in the bottom, at rest.
            grains.place = [0.0, 0.0, -free];
            grains.speed = self.bodies[c].speed;
            grains.agitation = 0.0;
            grains.heard = 0.0;
            grains.random ^= (c as u64 + 1).wrapping_mul(0x2545_F491_4F6C_DD1D);
        }
    }

    /// Works the grains in body `c` over a sample of `dt` seconds, and gives what their clicks
    /// give out, in pascals at a metre.
    pub(super) fn work_grains(&mut self, c: usize, dt: f64) -> f64 {
        let gravity = self.gravity;
        let rate = self.rate;
        let k = self.bodies[c].grains.object;
        let heard = self.templates[k].presence == Presence::Heard;
        let level = f64::from(self.templates[k].level * self.templates[k].knock);
        let shaped = pick(&self.shapes, self.bodies[c].shape);
        let (container_speed, container_mass, moves) = {
            let b = &self.bodies[c];
            (b.speed, b.inertia(), b.kind == Kind::Free && !b.asleep && !b.gripped)
        };
        let g = &mut self.bodies[c].grains;
        if g.count <= 0.0 {
            return 0.0;
        }
        // The cloud falls, and moves within what holds it.
        g.speed[2] -= gravity * dt;
        let relative = sub(g.speed, container_speed);
        g.place = add(g.place, scale(relative, dt));
        let off = length(g.place);
        if off > g.free && off > 1e-12 {
            let out = scale(g.place, 1.0 / off);
            let going = dot(relative, out);
            g.place = scale(out, g.free);
            if going > 0.0 {
                // Stopped as a lump, as a bag of sand thrown at a wall is, all it had across the
                // wall stirring them, where it meets it faster than lying on it. Turned back
                // with their own restitution, as a ball would be, the cloud sloshed back and
                // forth out of time with the hand, and two strokes in three were silent.
                let stirs = going > RESTING;
                let back = going;
                g.speed = sub(g.speed, scale(out, back));
                if stirs {
                    g.agitation += going * going;
                    // Every grain of it arrives at the wall, one after another as the cloud
                    // piles against it, over as long as its way across takes: a lump of
                    // grains meeting a wall is hundreds of small sharp blows, a "ch", and given
                    // as one blow of it all, as long, it rang nothing above some 30 Hz.
                    let across = 2.0 * g.radius * g.count.cbrt();
                    g.arriving = g.count;
                    g.arriving_at = going;
                    g.arriving_for = (across / going).max(1e-3);
                }
                // The container is pushed as much the other way, where it is free to go.
                if moves && container_mass.is_finite() {
                    let push = scale(out, g.cloud * back / container_mass);
                    let body = &mut self.bodies[c];
                    body.speed = add(body.speed, push);
                }
            }
            // Along the wall, friction takes from their sliding no more than its share of their
            // push on it, as Coulomb has it: dragged to the wall's speed at once, they went
            // with a shaker however hard it was shaken, rode up its curve, and met its far
            // wall at a tenth of a metre a second.
            let g = &mut self.bodies[c].grains;
            let pushed = going.max(0.0);
            let relative = sub(g.speed, container_speed);
            let across = sub(relative, scale(out, dot(relative, out)));
            let sliding = length(across);
            if sliding > 1e-12 && pushed > 0.0 {
                let taken = (g.friction * pushed).min(sliding);
                g.speed = sub(g.speed, scale(across, taken / sliding));
            }
        }
        let g = &mut self.bodies[c].grains;
        // Their agitation dies by their collisions, each grain meeting another at its speed over
        // its free path, or, slower than gravity lets it fly so far, landing again within
        // s^2 / 2g: so a pile lying still is quiet within milliseconds, where by their free path
        // alone they cooled as a gas does, as 1 / t^2, and hissed on for a second.
        let speed = g.agitation.max(0.0).sqrt();
        let colliding = (speed / g.path).max(2.0 * gravity.abs() / speed.max(1e-6));
        let loss = colliding * (1.0 - g.among * g.among) * (1.0 + 2.0 * (1.0 - g.round));
        g.agitation *= (-loss * dt).exp();
        // So many collisions this sample, by chance.
        let expected = g.count * colliding / 2.0 * dt;
        let happened = if expected < 0.2 {
            if g.draw() * 0.5 + 0.5 < expected { 1.0 } else { 0.0 }
        } else {
            (expected + expected.sqrt() * g.gauss()).max(0.0).round()
        };
        let mut on_wall = 0.0;
        if happened > 0.0 {
            on_wall = (happened * g.wall_share + (happened * g.wall_share).sqrt() * g.gauss()).max(0.0).round();
        }
        // And those of a lump arriving.
        let mut arrived = 0.0;
        if g.arriving >= 0.5 {
            let expected = (g.count / g.arriving_for * dt).min(g.arriving);
            arrived = (expected + expected.sqrt() * g.gauss()).clamp(0.0, g.arriving).round();
            g.arriving -= arrived.max(expected.min(1.0));
        }
        // Each a grain's click: a small sphere stopped, (1 + e) / 2 of its speed, heard by its
        // jerk as a body's knock is, as many together as add in power.
        let stopped = ((1.0 + g.among) / 2.0 * speed * happened.sqrt()
            + (1.0 + g.wall) * g.arriving_at * arrived.sqrt())
            * g.gauss();
        let held = g.heard + g.compact * (stopped * rate - g.heard);
        let jerk = (held - g.heard) * rate;
        g.heard = held;
        let click = AIR_DENSITY * g.radius.powi(3) / (2.0 * 343.0) * jerk;
        // The wall struck by those at it, stirred or arriving, each a grain's blow as long as
        // Hertz's law has it, as many together as add in power, at a place drawn at random.
        let mut blows = [(0.0f64, 1.0f64); 2];
        let blow = |g: &Grains, hit: f64, many: f64| {
            let deepest = (5.0 * g.mass * hit * hit / (4.0 * g.stiffness)).powf(0.4);
            (g.mass * (1.0 + g.wall) * hit * many.sqrt(), 2.94 * deepest / hit.max(1e-3))
        };
        if on_wall > 0.0 {
            let hit = speed * (0.5 + 0.5 * (g.draw() + 1.0));
            blows[0] = blow(g, hit, on_wall);
        }
        if arrived > 0.0 {
            let hit = g.arriving_at * (0.75 + 0.25 * (g.draw() + 1.0));
            blows[1] = blow(g, hit, arrived);
        }
        let points = [g.draw(), g.draw()];
        let modes = self.bodies[c].modes;
        for (n, (impulse, tau)) in blows.into_iter().enumerate() {
            if impulse > 0.0 {
                let at = (points[n] as f32 + 1.0) / 2.0;
                // Only its own modes: a bar's or a membrane's shapes are drawn for no more.
                let phi: [f32; MOST_MODES] = std::array::from_fn(|m| if m < modes { shaped.at(m, at) } else { 0.0 });
                self.bodies[c].struck_by_blow(&phi, impulse as f32, tau, UNRUNG);
            }
        }
        let body = &mut self.bodies[c];
        if !body.grains.quiet() {
            body.still = false;
        }
        if heard && click.is_finite() { click * level } else { 0.0 }
    }
}
