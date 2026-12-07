//! Rubbing: one thing dragged along another that grips it, lets go, and grips again. A creak,
//! a squeak, a squeal, a bowed bar, a wet finger round a glass are all this, and none of them
//! can be made by pushing on a body and listening: what the push is depends on how the body's
//! surface is moving under it at that moment. So this is the one part that works a body from
//! within, sample by sample, as the object-based kit's rubbing hand does
//! (docs/object-based-kit.md, section 4.6), whose friction this is.
//!
//! Friction by Karnopp's law. While the two are stuck, the surface goes with what rubs it, by
//! whatever push that takes; the most it can take is static friction, mu_s times how hard they
//! are pressed. Past that they slip, and friction falls with how fast, as most dry pairs lose
//! their grip (Stribeck),
//!
//! ```text
//! mu(v) = mu_d + (mu_s - mu_d) e^(-v / v_s)
//! ```
//!
//! which is what feeds a ring: friction that falls as the surface comes to meet it pushes most
//! when the surface goes its way, as a bow does a string. What the surface does is the body's
//! modes where it is rubbed ([`Body::surface`]): how fast it will go next sample left alone, and
//! how much a newton moves it at once.
//!
//! What rubs is not held rigidly either. A door's hinge pin, a chair's leg, a finger: each is
//! a mass on something springy, drawn along at a speed. Stuck, the spring winds up until it
//! pulls harder than static friction holds, the mass lets go and springs forward, catches, and
//! winds up again, so many times a second:
//!
//! ```text
//! pace = stiffness * speed / (2 (mu_s - mu_d) press)   about
//! ```
//!
//! where friction falls as soon as it slips at all; each letting go a jolt that rings the body.
//! (Where it falls only over a slip of tenths of a metre a second, the mass never gets going
//! fast enough to lose its grip, and trembles on its spring at the spring's own pitch instead,
//! whatever the speed.) That is a creak: slower drawn, the jolts come
//! apart into separate ticks; faster, they run into a groan and then a squeal as their pace
//! comes up to one of the body's modes, which then takes it over. And no surface grips alike
//! all along: by its unevenness, each time it catches it grips a little more or less than the
//! last, by chance, so the jolts are never quite evenly apart nor alike. Evenly apart, they are
//! a pulse wave, every overtone of their pace standing out in a row, and a creak sounded as
//! through a comb (Rory). With no spring, a stiffness
//! of 0, it is held rigidly, as a bow is, and only the body's own modes say what it sings.

use super::Chance;
use super::body::Body;

/// How a thing is rubbed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rubbed {
    /// How fast it is drawn along, in metres a second, and how hard it is pressed, in newtons.
    pub speed: f64,
    pub press: f64,
    /// Friction between the two while stuck, and while sliding fast as a share of that.
    pub grip: f64,
    pub sliding: f64,
    /// The slip over which friction falls from the one to the other, in metres a second: a
    /// quarter of one for what sings, as rosin or a wet finger keeps some grip while it slips;
    /// a few thousandths for what creaks, dry wood or a hinge, which lets go all at once.
    pub falls_over: f64,
    /// What it is held by: its stiffness, in newtons a metre, 0 for rigidly; and the mass that
    /// rubs, in kilograms.
    pub stiffness: f64,
    pub mass: f64,
    /// How unlike its grip is from one catch to the next, 0 to 1.
    pub uneven: f64,
}

impl Default for Rubbed {
    fn default() -> Self {
        Self {
            speed: 0.0,
            press: 5.0,
            grip: 0.5,
            sliding: 0.4,
            falls_over: 0.25,
            stiffness: 0.0,
            mass: 0.05,
            uneven: 0.3,
        }
    }
}

/// One thing rubbing a body.
#[derive(Clone, Copy, Debug)]
pub struct Rubbing {
    rate: f64,
    pub(super) chance: Chance,
    rubbed: Rubbed,
    /// Its grip this time, as a multiple of what it is set to.
    grips: f64,
    /// How far its spring is wound, in metres, and how fast the mass that rubs goes.
    wound: f64,
    going: f64,
    stuck: bool,
}

impl Rubbing {
    pub fn new(rate: f64, seed: u64) -> Self {
        Self {
            rate,
            chance: Chance::new(seed),
            rubbed: Rubbed::default(),
            grips: 1.0,
            wound: 0.0,
            going: 0.0,
            stuck: true,
        }
    }

    /// How it is rubbed, from now.
    pub fn set(&mut self, rubbed: &Rubbed) {
        let finite = |x: f64, low: f64, high: f64, otherwise: f64| {
            if x.is_finite() { x.clamp(low, high) } else { otherwise }
        };
        self.rubbed = Rubbed {
            speed: finite(rubbed.speed, -100.0, 100.0, 0.0),
            press: finite(rubbed.press, 0.0, 1e5, 0.0),
            grip: finite(rubbed.grip, 0.0, 10.0, 0.5),
            sliding: finite(rubbed.sliding, 0.0, 1.0, 0.4),
            falls_over: finite(rubbed.falls_over, 1e-4, 100.0, 0.25),
            stiffness: finite(rubbed.stiffness, 0.0, 1e9, 0.0),
            mass: finite(rubbed.mass, 1e-5, 1e4, 0.05),
            uneven: finite(rubbed.uneven, 0.0, 1.0, 0.0),
        };
    }

    /// Lets go: its spring unwound and its mass at rest.
    pub fn forget(&mut self) {
        (self.wound, self.going, self.stuck) = (0.0, 0.0, true);
    }

    /// Whether the two are stuck this sample.
    pub fn stuck(&self) -> bool {
        self.stuck
    }

    /// Rubs `body` for this sample, and gives what the body gives out, with `force` newtons
    /// pushed on it besides.
    #[inline]
    pub fn next(&mut self, body: &mut Body, force: f32) -> f32 {
        let r = self.rubbed;
        if r.press <= 0.0 || (r.speed == 0.0 && self.going == 0.0 && self.wound == 0.0) {
            return body.hear(force);
        }
        let dt = 1.0 / self.rate;
        let (surface, moved) = body.surface();
        if moved <= 0.0 {
            return body.hear(force);
        }
        let most = r.grip * self.grips * r.press;
        let rigid = r.stiffness <= 0.0;
        // The spring's pull on the mass that rubs, damped a little so that it does not ring on
        // by itself.
        let pull = if rigid {
            0.0
        } else {
            r.stiffness * self.wound + 0.2 * (r.stiffness * r.mass).sqrt() * (r.speed - self.going)
        };
        // The push that would leave the two going together after this sample.
        let (slip, stick) = if rigid {
            (r.speed - surface, (r.speed - surface) / moved)
        } else {
            let lightness = dt / r.mass;
            (self.going - surface, (self.going - surface + pull * lightness) / (moved + lightness))
        };
        let push = if stick.abs() <= most {
            if !self.stuck && !rigid {
                // Caught again, somewhere that grips a little otherwise. What is held rigidly
                // catches every cycle of what it sings, and would only be made to hiss.
                self.grips = 1.0 + 0.3 * r.uneven * self.chance.either();
            }
            self.stuck = true;
            stick
        } else {
            self.stuck = false;
            let fallen = r.sliding + (1.0 - r.sliding) * (-slip.abs() / r.falls_over).exp();
            stick.signum() * most * fallen
        };
        if !rigid {
            self.going += (pull - push) * dt / r.mass;
            self.wound += (r.speed - self.going) * dt;
        }
        body.hear(push as f32 + force)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foley::body::{Build, Tuning};
    use crate::material::Material;
    use crate::shape::Shape;

    const RATE: f64 = 48_000.0;

    fn rms(piece: &[f32]) -> f64 {
        (piece.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / piece.len() as f64).sqrt()
    }

    fn bowl() -> Body {
        let build = Build { shape: Shape::Bowl, material: Material::Brass, size: 0.16, thickness: 0.002, modes: 6 };
        Body::new(RATE, &build, &Tuning { flaw: 0.0, place: 0.11, ..Tuning::default() })
    }

    fn rubbed(body: &mut Body, rubbed: &Rubbed, samples: usize) -> Vec<f32> {
        let mut rubbing = Rubbing::new(RATE, 1);
        rubbing.set(rubbed);
        (0..samples).map(|_| rubbing.next(body, 0.0)).collect()
    }

    #[test]
    fn a_bowl_rubbed_firmly_and_slowly_comes_up_and_sings_on_at_its_own_pitch() {
        let mut body = bowl();
        let lowest = body.mode_hertz(0);
        let out = rubbed(&mut body, &Rubbed { speed: 0.1, press: 10.0, ..Rubbed::default() }, 144_000);
        let (first, third) = (rms(&out[..48_000]), rms(&out[96_000..]));
        assert!(third > first && third > 1e-4, "{first} then {third}");
        // Its pitch: crossings of the last second.
        let crossings = out[96_000..].windows(2).filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0).count() as f64;
        assert!((crossings / lowest - 1.0).abs() < 0.1, "{crossings} Hz beside {lowest}");
    }

    #[test]
    fn nothing_pressed_or_nothing_drawn_is_silent_and_everything_stays_a_number() {
        let mut body = bowl();
        assert_eq!(rms(&rubbed(&mut body, &Rubbed { speed: 0.1, press: 0.0, ..Rubbed::default() }, 4800)), 0.0);
        assert_eq!(rms(&rubbed(&mut body, &Rubbed { speed: 0.0, press: 10.0, ..Rubbed::default() }, 4800)), 0.0);
        let hard = Rubbed { speed: 50.0, press: 1e5, stiffness: 1e7, mass: 1e-4, ..Rubbed::default() };
        assert!(rubbed(&mut body, &hard, 48_000).iter().all(|x| x.is_finite()));
    }

    #[test]
    fn held_on_a_spring_it_lets_go_at_a_pace_that_goes_with_the_speed() {
        // A wooden door's hinge: an oak plate, rubbed by 50 g on a spring of 20 kN a metre.
        let jolts = |speed: f64| {
            let build = Build { shape: Shape::Plate, material: Material::Oak, size: 0.5, thickness: 0.02, modes: 16 };
            let mut body = Body::new(RATE, &build, &Tuning { held: 20.0, ..Tuning::default() });
            let mut rubbing = Rubbing::new(RATE, 1);
            let hinge = Rubbed {
                speed,
                press: 20.0,
                stiffness: 20_000.0,
                mass: 0.05,
                grip: 0.6,
                falls_over: 0.002,
                ..Rubbed::default()
            };
            rubbing.set(&hinge);
            // A letting go after 5 ms or more stuck: not the chatter within a slip.
            let (mut lets_go, mut held) = (0, 0);
            for _ in 0..96_000 {
                rubbing.next(&mut body, 0.0);
                if rubbing.stuck() {
                    held += 1;
                } else {
                    if held >= 240 {
                        lets_go += 1;
                    }
                    held = 0;
                }
            }
            lets_go
        };
        let (slow, fast) = (jolts(0.005), jolts(0.02));
        assert!(slow >= 4, "{slow} jolts in two seconds");
        assert!(fast as f64 > 2.5 * slow as f64 && (fast as f64) < 6.0 * slow as f64, "{slow} then {fast}");
    }
}
