//! Hands that hold what they strike (docs/object-based-kit.md, section 4.4): a launcher whose
//! hand holds takes hold of its target as a key goes down and moves it along the launch's
//! direction, a stroke there and back or back and forth while the key is held (Rory: an egg
//! shaker shaken, as a hand does, not struck).
//!
//! What it holds is moved as the hand goes: a placed or keyed body is put where the hand is,
//! sample by sample, as its inputs would move it; a free one, loose or launched, is pulled after
//! the hand by a stiff, damped spring, or where the grip has play, moves freely within it and
//! knocks against the hand at its edge, a blow of the hand's material on its own.

use super::*;

/// How many hands may hold at once.
pub const MOST_GRIPS: usize = 8;

/// How stiffly a hand holds a free body: the spring rings at this many hertz, damped critically,
/// so that what it holds follows a stroke of a few hundredths of a second closely and sags a
/// third of a millimetre under its own weight.
const GRIP_HERTZ: f64 = 30.0;

/// How fast what a hand holds loosely must arrive at the edge of its play to knock against it, in
/// metres a second; slower, it rests against it, as in a palm.
const KNOCKING: f64 = 0.05;

/// The shortest a stroke there and back takes, in seconds, whatever the launch's speed.
const QUICKEST_STROKE: f64 = 0.005;

/// A hand holding a body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gripping {
    live: bool,
    /// The body held, and the sample it was made at, so that a slot taken by another body since
    /// is not held.
    body: usize,
    made: u64,
    /// The voice and note holding it: let go as its key is.
    voice: (usize, u64),
    grip: Grip,
    /// The way the stroke goes out, a unit vector, and where the body was when it was taken hold
    /// of, which a stroke goes out from and back to.
    axis: [f64; 3],
    anchor: [f64; 3],
    /// How fast a stroke there and back goes, in metres a second.
    speed: f64,
    holding: bool,
    /// There and back: the share of the stroke out it is at, eased from one share to another
    /// over a time.
    from: f64,
    to: f64,
    along: f64,
    lasting: f64,
    /// On and on: how many strokes it has gone, and once let go, how many it ends at, home.
    phase: f64,
    ends: Option<f64>,
    /// Whether it lay asleep where it was taken hold of, as a loose object hangs: put back to
    /// sleep there once the hand is done.
    was_asleep: bool,
    /// The hand's material, and where on the body it holds.
    material: Material,
    point: f32,
}

impl Gripping {
    pub(super) const NONE: Self = Self {
        live: false,
        body: 0,
        made: 0,
        voice: (0, 0),
        grip: Grip { motion: Motion::ThereAndBack, stroke: 0.0, rate: 0.0, play: 0.0, velocity: 0.0, pressure: 0.0 },
        axis: [0.0, 0.0, 1.0],
        anchor: [0.0; 3],
        speed: 1.0,
        holding: false,
        from: 0.0,
        to: 0.0,
        along: 0.0,
        lasting: 1.0,
        phase: 0.0,
        ends: None,
        was_asleep: false,
        material: Material::Felt,
        point: 0.5,
    };

    /// Where it has the body now, as metres out along its axis, and how fast that goes; and
    /// whether it is done, home and let go. Moves it on by `dt` seconds.
    fn advance(&mut self, dt: f64) -> (f64, f64, bool) {
        let stroke = self.grip.stroke;
        match self.grip.motion {
            Motion::ThereAndBack => {
                self.along += dt;
                let u = (self.along / self.lasting).clamp(0.0, 1.0);
                let pi = std::f64::consts::PI;
                let share = self.from + (self.to - self.from) * (1.0 - (pi * u).cos()) / 2.0;
                let rate =
                    if u < 1.0 { (self.to - self.from) * pi / (2.0 * self.lasting) * (pi * u).sin() } else { 0.0 };
                let done = !self.holding && u >= 1.0 && self.to == 0.0;
                (share * stroke, rate * stroke, done)
            }
            Motion::OnAndOn => {
                let reach = stroke * self.grip.velocity;
                self.phase += self.grip.rate * dt;
                let mut done = false;
                if let Some(ends) = self.ends
                    && self.phase >= ends
                {
                    self.phase = ends;
                    done = true;
                }
                let pi = std::f64::consts::PI;
                let out = reach * (1.0 - (pi * self.phase).cos()) / 2.0;
                let rate = if done { 0.0 } else { reach * pi * self.grip.rate / 2.0 * (pi * self.phase).sin() };
                (out, rate, done)
            }
        }
    }

    /// The share of the stroke out it is at now.
    fn share(&self) -> f64 {
        let u = (self.along / self.lasting).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * (1.0 - (std::f64::consts::PI * u).cos()) / 2.0
    }

    /// Its key let go: there and back, it comes back from where it is; on and on, it finishes the
    /// way it was going and the stroke back.
    fn let_go(&mut self) {
        if !self.holding {
            return;
        }
        self.holding = false;
        match self.grip.motion {
            Motion::ThereAndBack => {
                let share = self.share();
                self.from = share;
                self.to = 0.0;
                self.along = 0.0;
                self.lasting = (share * self.grip.stroke / self.speed).max(QUICKEST_STROKE);
            }
            Motion::OnAndOn => {
                let next = (self.phase / 2.0).ceil() * 2.0;
                self.ends = Some(if next <= self.phase { self.phase + 2.0 } else { next });
            }
        }
    }
}

impl World {
    /// Takes hold of body `target` for a launch whose hand holds: struck again while held, the
    /// hand goes out again from where it is.
    pub(super) fn take_hold(
        &mut self,
        target: usize,
        launch: &Launch,
        direction: [f64; 3],
        material: Material,
        point: f32,
    ) {
        let speed = if launch.speed.is_finite() { launch.speed.clamp(0.01, 1000.0) } else { 1.0 };
        let grip = Grip {
            stroke: if launch.grip.stroke.is_finite() { launch.grip.stroke.clamp(0.0, 2.0) } else { 0.0 },
            rate: if launch.grip.rate.is_finite() { launch.grip.rate.clamp(0.0, 200.0) } else { 0.0 },
            play: if launch.grip.play.is_finite() { launch.grip.play.clamp(0.0, 0.5) } else { 0.0 },
            velocity: if launch.grip.velocity.is_finite() { launch.grip.velocity.clamp(0.0, 1.0) } else { 1.0 },
            ..launch.grip
        };
        let voice = (launch.voice, launch.note);
        let made = self.bodies[target].made;
        if let Some(held) = self.grips.iter_mut().find(|g| g.live && g.body == target && g.made == made) {
            held.voice = voice;
            held.holding = true;
            held.ends = None;
            if held.grip.motion == Motion::ThereAndBack {
                let share = held.share();
                held.from = share;
                held.to = 1.0;
                held.along = 0.0;
                held.lasting = ((1.0 - share) * held.grip.stroke / held.speed).max(QUICKEST_STROKE);
            }
            return;
        }
        let Some(slot) = self.grips.iter().position(|g| !g.live) else { return };
        let body = &mut self.bodies[target];
        let was_asleep = body.asleep;
        body.gripped = true;
        body.still = false;
        if body.kind == Kind::Free {
            body.asleep = false;
            body.settling = 0.0;
            body.held = Held::No;
        }
        self.grips[slot] = Gripping {
            live: true,
            body: target,
            made,
            voice,
            grip,
            axis: direction,
            anchor: body.place,
            speed,
            holding: true,
            from: 0.0,
            to: 1.0,
            along: 0.0,
            lasting: (grip.stroke / speed).max(QUICKEST_STROKE),
            phase: 0.0,
            ends: None,
            was_asleep,
            material,
            point,
        };
    }

    /// Each hand lets go whose key is no longer held, `notes` as [`World::follow`] has them.
    pub(super) fn follow_grips(&mut self, notes: &[(usize, u64, f64, bool)]) {
        for grip in self.grips.iter_mut().filter(|g| g.live && g.holding) {
            let (voice, note) = grip.voice;
            let held = notes.iter().any(|&(v, n, _, gate)| v == voice && n == note && gate);
            if !held {
                grip.let_go();
            }
        }
    }

    /// Moves what each hand holds on by a sample of `dt` seconds.
    pub(super) fn work_grips(&mut self, dt: f64) {
        let w = std::f64::consts::TAU * GRIP_HERTZ;
        for g in 0..MOST_GRIPS {
            if !self.grips[g].live {
                continue;
            }
            let k = self.grips[g].body;
            if !self.bodies[k].live || self.bodies[k].made != self.grips[g].made || self.bodies[k].gone {
                self.grips[g].live = false;
                continue;
            }
            let (out, rate, done) = self.grips[g].advance(dt);
            let grip = self.grips[g];
            let hand = add(grip.anchor, scale(grip.axis, out));
            let moving = scale(grip.axis, rate);
            if done {
                self.grips[g].live = false;
                let body = &mut self.bodies[k];
                body.gripped = false;
                if body.kind != Kind::Free || grip.was_asleep {
                    // Home, and still: a placed body where its place is, a loose one hanging as it
                    // hung before it was taken hold of.
                    body.place = grip.anchor;
                    body.speed = [0.0; 3];
                    body.stepping = [0.0; 3];
                    if body.kind == Kind::Free {
                        body.asleep = true;
                        body.turning = [0.0; 3];
                    }
                }
                continue;
            }
            if self.bodies[k].kind != Kind::Free {
                let body = &mut self.bodies[k];
                body.place = hand;
                body.speed = moving;
                body.stepping = [0.0; 3];
                continue;
            }
            // A free body, pulled after the hand by a stiff spring damped every way, as a grip
            // holds it from sliding too. Held loosely, it is free along the stroke within the
            // play, half each way, and stopped at either end, resting there against the palm or
            // knocking against the fingers where it arrives faster than KNOCKING, as a shaker
            // held loosely does. Its play once a ball about the hand, it sagged into the bottom
            // of it and rolled up its side at each turn, as in a bowl, and hardly knocked.
            let body = &self.bodies[k];
            let between = sub(hand, body.place);
            let half = grip.grip.play / 2.0;
            let along = dot(between, grip.axis);
            let behind = if along > half {
                Some((grip.axis, along - half))
            } else if along < -half {
                Some((scale(grip.axis, -1.0), -along - half))
            } else {
                None
            };
            let free_along = half > 0.0;
            let lagging = sub(moving, body.speed);
            let (pull, damped) = if free_along {
                let across = sub(between, scale(grip.axis, along));
                (across, sub(lagging, scale(grip.axis, dot(lagging, grip.axis))))
            } else {
                (between, lagging)
            };
            let push = add(scale(pull, w * w), scale(damped, 2.0 * w));
            {
                let body = &mut self.bodies[k];
                body.asleep = false;
                for axis in 0..3 {
                    body.speed[axis] += push[axis] * dt;
                }
            }
            if !free_along {
                continue;
            }
            let Some((toward, stretch)) = behind else { continue };
            let away = -dot(sub(self.bodies[k].speed, moving), toward);
            if away > KNOCKING {
                self.knock_in_hand(g, toward, away, dt);
            } else if away > 0.0 {
                let body = &mut self.bodies[k];
                for axis in 0..3 {
                    body.speed[axis] += toward[axis] * away;
                }
            }
            let body = &mut self.bodies[k];
            body.place = add(body.place, scale(toward, stretch));
        }
    }

    /// What hand `g` holds, going away from it at `speed` along `-toward`, knocks against it at
    /// its play's edge: turned back as a blow of the hand's material on it gives back, its modes
    /// rung by the blow as long as Hertz's law has it, and heard by its knock.
    fn knock_in_hand(&mut self, g: usize, toward: [f64; 3], speed: f64, dt: f64) {
        let grip = self.grips[g];
        let k = grip.body;
        let hand = grip.material.properties();
        let body = &self.bodies[k];
        let restitution = hand.bounce_with(&body.material) * speed * speed / (speed * speed + LIVELY * LIVELY);
        let change = (1.0 + restitution) * speed;
        let mass = body.inertia();
        let curve = body.curve(scale(toward, -1.0)).max(1e-3);
        let stiffness = 4.0 / 3.0 * hand.against(&body.material) * curve.sqrt();
        let deepest = (5.0 * mass * speed * speed / (4.0 * stiffness)).powf(0.4);
        let tau = 2.94 * deepest / speed.max(1e-3);
        let shaped = pick(&self.shapes, body.shape);
        let phi: [f32; MOST_MODES] = std::array::from_fn(|m| {
            if m < body.modes { shaped.at(m, grip.point) * body.rung_toward(scale(toward, -1.0), m) } else { 0.0 }
        });
        let body = &mut self.bodies[k];
        // Heard by its knock here, all at once, and so left out of what its contacts' changes
        // of speed are heard by (Body::unheard).
        for axis in 0..3 {
            body.speed[axis] += toward[axis] * change;
            body.unheard[axis] += toward[axis] * change;
        }
        body.knock += change * dot(toward, body.toward) / dt;
        body.struck_by_blow(&phi, (mass * change) as f32, tau, UNRUNG);
        if speed >= TOLD_HIT {
            self.happened(Happening {
                kind: HappeningKind::Hit,
                one: self.code(k),
                other: 0,
                speed: speed as f32,
                key: None,
            });
        }
    }
}
