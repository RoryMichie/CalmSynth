//! Hands that rub (docs/object-based-kit.md, section 4.6): a launcher whose hand rubs presses a
//! stick on what it strikes and draws it along, round a bowl's or a shell's rim, or in place on
//! anything else, as a bow, for as long as its key is held; and the stick's friction, sticking
//! and slipping, sets the body singing at its own pitch, as a singing bowl's does (Rory: another
//! hand mode, for singing bowls).
//!
//! Friction by Karnopp's law, as a bowed string's is worked: each sample the stick sticks, the
//! surface where it presses going with it, while the push that takes is within static friction,
//! mu_s times the pressing force; past that it slips, friction falling with the slip's speed,
//! mu_d + (mu_s - mu_d) exp(-v / v_s) (Stribeck), which feeds the ring as a bow feeds a string.
//! What the surface does there is its modes', each by its shape along the way the stick goes:
//! round a rim, a ring mode of n waves moves along it a 1/n share of how far it moves out, a
//! quarter of a wave round, sin(n theta) / n; on anything else, its shape where it is struck.

use super::*;

/// How many hands may rub at once.
pub const MOST_RUBS: usize = 8;

/// The slip speed over which friction falls from static to sliding, in metres a second, as wood
/// on metal loses its grip over tenths of a metre a second; and how much of it they keep
/// sliding. Falling over 5 cm/s, its slope where a stick goes at 0.3 m/s fed a brass bowl's ring
/// at 0.15 a second where brass loses it at 0.4, and a bowl rubbed only died away.
const STRIBECK: f64 = 0.25;
const SLIDING_SHARE: f64 = 0.4;

/// A hand rubbing a body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rubbing {
    live: bool,
    body: usize,
    made: u64,
    voice: (usize, u64),
    /// How fast the stick goes along the surface, in metres a second, and how hard it presses,
    /// in newtons.
    speed: f64,
    pressure: f64,
    /// Where it is: round a rim, its angle; on anything else, the strike point.
    angle: f64,
    point: f32,
    round: bool,
    /// Static friction between the stick and the body, and whether the stick sticks.
    sticking: f64,
    stuck: bool,
}

impl Rubbing {
    pub(super) const NONE: Self = Self {
        live: false,
        body: 0,
        made: 0,
        voice: (0, 0),
        speed: 0.0,
        pressure: 0.0,
        angle: 0.0,
        point: 0.5,
        round: false,
        sticking: 0.5,
        stuck: true,
    };
}

impl World {
    /// Begins a hand rubbing body `target`, as a strike's launch says: its stick of `material`,
    /// pressing `launch.grip.pressure` newtons, drawn at the launch's speed from `point`.
    pub(super) fn begin_rub(&mut self, target: usize, launch: &Launch, material: Material, point: f32) {
        let Some(slot) = self
            .rubs
            .iter()
            .position(|r| r.live && r.body == target)
            .or_else(|| self.rubs.iter().position(|r| !r.live))
        else {
            return;
        };
        let body = &mut self.bodies[target];
        body.still = false;
        let round = matches!(body.form, Shape::Shell | Shape::Tube | Shape::Bowl);
        let sticking = material.properties().rubs_with(&body.material) * 1.4;
        let finite = |x: f64, low: f64, high: f64| if x.is_finite() { x.clamp(low, high) } else { low };
        self.rubs[slot] = Rubbing {
            live: true,
            body: target,
            made: body.made,
            voice: (launch.voice, launch.note),
            speed: finite(launch.speed, 0.0, 20.0),
            pressure: finite(launch.grip.pressure, 0.0, 1000.0),
            angle: std::f64::consts::PI * f64::from(point),
            point,
            round,
            sticking,
            stuck: true,
        };
    }

    /// Each hand stops rubbing whose key is no longer held.
    pub(super) fn follow_rubs(&mut self, notes: &[(usize, u64, f64, bool)]) {
        for rub in self.rubs.iter_mut().filter(|r| r.live) {
            let (voice, note) = rub.voice;
            if !notes.iter().any(|&(v, n, _, gate)| v == voice && n == note && gate) {
                rub.live = false;
            }
        }
    }

    /// Works each hand's friction on what it rubs over a sample of `dt` seconds.
    pub(super) fn work_rubs(&mut self, dt: f64) {
        for r in 0..MOST_RUBS {
            let rub = self.rubs[r];
            if !rub.live {
                continue;
            }
            let k = rub.body;
            if !self.bodies[k].live || self.bodies[k].made != rub.made || self.bodies[k].gone {
                self.rubs[r].live = false;
                continue;
            }
            let shaped = pick(&self.shapes, self.bodies[k].shape);
            let body = &mut self.bodies[k];
            // Its shapes along the way the stick goes, where it is.
            let along: [f32; MOST_MODES] = std::array::from_fn(|m| {
                if m >= body.ringing {
                    0.0
                } else if rub.round {
                    let n = (m + 2) as f64;
                    ((n * rub.angle).sin() / n) as f32
                } else {
                    shaped.at(m, rub.point)
                }
            });
            // How fast the surface goes there, and how much an impulse moves it: its modes' speed
            // and admittance, sum of shape^2 / modal mass.
            let mut surface = 0.0f64;
            let mut admittance = 0.0f64;
            for m in 0..body.ringing {
                let shape = f64::from(along[m]);
                surface -= shape * f64::from(body.w[m]) * f64::from(body.im[m]);
                admittance += shape * shape * f64::from(body.w[m]) * f64::from(body.push[m]);
            }
            let slip = rub.speed - surface;
            let held = rub.sticking * rub.pressure * dt;
            // Sticking, the push that keeps the surface with the stick; past static friction, it
            // slips, friction falling with how fast.
            let stick = if admittance > 1e-12 { -slip / admittance } else { 0.0 };
            let (impulse, stuck) = if stick.abs() <= held {
                (stick, true)
            } else {
                let sliding = SLIDING_SHARE + (1.0 - SLIDING_SHARE) * (-slip.abs() / STRIBECK).exp();
                (-slip.signum() * held * sliding, false)
            };
            if impulse.is_finite() && impulse != 0.0 {
                body.struck_by(&along, impulse as f32);
            }
            body.still = false;
            let rub = &mut self.rubs[r];
            rub.stuck = stuck;
            // Round a rim, the stick goes on round it.
            if rub.round {
                let radius = (self.bodies[k].size / 2.0).max(1e-3);
                rub.angle = (rub.angle + rub.speed * dt / radius) % std::f64::consts::TAU;
            }
        }
    }
}
