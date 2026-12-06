//! A blow: the push of one thing meeting another, for as long as they touch.
//!
//! Two things meeting press into one another by Hertz's law, the push going as the overlap to
//! the power 1.5, or steeper where one of them is soft and hardens as it is pressed (felt's
//! 2.5: calmsynth_dsp::material, `hardening`):
//!
//! ```text
//! F = K d^p,   K = (4/3) E* sqrt(R) / depth^h,   p = 1.5 + h
//! ```
//!
//! E* the two materials' stiffness together and R the radius of what strikes where it touches.
//! A mass m arriving at a speed v is stopped where the spring holds all it had, and is in touch
//! for a time that follows from that alone:
//!
//! ```text
//! deepest = ((p + 1) m v^2 / (2 K))^(1 / (p + 1))
//! contact = c(p) * deepest / v,   c(p) = 2 sqrt(pi) gamma(1 + 1 / (p + 1)) / gamma(1/2 + 1 / (p + 1))
//! ```
//!
//! c(1.5) is 2.94, Hertz's own. So twice as fast is a contact 0.87 times as long, and four
//! times as heavy 1.74 times: speed brightens a blow a little, weight darkens it a lot, and a
//! softer or a rounder striker darkens it too. The push over the contact is near a half sine to
//! the power p, and its area is the blow's impulse,
//!
//! ```text
//! J = (1 + e) m v
//! ```
//!
//! e what the pair give back, the lesser of the two materials', less as the blow is slower
//! (docs/object-based-kit.md, section 3.1). The body struck does not push back here, as the
//! object-based kit's does: a blow is said once, as it begins, and nothing it rings changes it.
//!
//! [`Pulses`] gives the push sample by sample. Each sample is the pulse's mean over that
//! sample, so a blow shorter than a sample, a steel ball's 35 microseconds, is its whole
//! impulse in the one or two samples it falls in, by how far into the sample it begins, and
//! one a few samples long is as smooth as it is.

use crate::material::Properties;

/// What strikes: its mass, in kilograms, the radius of it where it touches, in metres, and
/// what it is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Striker {
    pub mass: f64,
    pub radius: f64,
    pub material: Properties,
}

/// A blow as it is given: its impulse, in newton seconds, how long it lasts, in seconds, and
/// the power its half sine is raised to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blow {
    pub impulse: f64,
    pub contact: f64,
    pub power: f64,
}

/// The slowest a blow is taken to be, in metres a second.
const SLOWEST: f64 = 1e-3;

/// The speed below which a pair give back less and less, in metres a second.
const LIVELY: f64 = 0.3;

impl Striker {
    /// What the pair give back of a blow at `speed`.
    pub fn restitution(&self, struck: &Properties, speed: f64) -> f64 {
        let speed = speed.abs();
        self.material.bounce_with(struck) * speed * speed / (speed * speed + LIVELY * LIVELY)
    }

    /// Its blow on something of `struck` that does not move, at `speed` metres a second.
    pub fn blow(&self, struck: &Properties, speed: f64) -> Blow {
        let speed = if speed.is_finite() { speed.abs().max(SLOWEST) } else { SLOWEST };
        let mass = if self.mass.is_finite() { self.mass.clamp(1e-9, 1e6) } else { 0.01 };
        let radius = if self.radius.is_finite() { self.radius.clamp(1e-5, 100.0) } else { 0.01 };
        // The softer of the two says how the push hardens.
        let (hardens, depth) = if self.material.stiffness <= struck.stiffness {
            self.material.hardening
        } else {
            struck.hardening
        };
        let power = 1.5 + hardens;
        let stiffness = 4.0 / 3.0 * self.material.against(struck) * radius.sqrt() / depth.powf(hardens);
        let deepest = ((power + 1.0) * mass * speed * speed / (2.0 * stiffness)).powf(1.0 / (power + 1.0));
        let turn = 1.0 / (power + 1.0);
        let shape = 2.0 * std::f64::consts::PI.sqrt() * libm::tgamma(1.0 + turn) / libm::tgamma(0.5 + turn);
        Blow {
            impulse: (1.0 + self.restitution(struck, speed)) * mass * speed,
            contact: shape * deepest / speed,
            power,
        }
    }
}

/// How many blows may be going on at once: more, and the oldest is cut short.
pub const MOST_PULSES: usize = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Pulse {
    live: bool,
    /// Where this sample begins within the pulse, in samples from the pulse's start; below 0
    /// before it has begun.
    at: f64,
    /// How long it is, in samples.
    length: f64,
    power: f32,
    /// Its impulse over a sample's length, and over the area of the shape: what each sample's
    /// share of the shape is multiplied by to be newtons.
    scale: f64,
}

/// Blows as they are given, a sample at a time.
#[derive(Clone, Copy, Debug)]
pub struct Pulses {
    rate: f64,
    pulses: [Pulse; MOST_PULSES],
    live: usize,
}

impl Pulses {
    pub fn new(rate: f64) -> Self {
        Self { rate, pulses: [Pulse::default(); MOST_PULSES], live: 0 }
    }

    /// Begins `blow`, `late` of a sample into the sample next given, from 0 up to 1.
    pub fn strike(&mut self, blow: &Blow, late: f64) {
        if !(blow.impulse.is_finite() && blow.contact.is_finite() && blow.impulse != 0.0) {
            return;
        }
        let slot = self.pulses.iter().position(|p| !p.live).unwrap_or_else(|| {
            // The one nearest its end.
            (0..MOST_PULSES)
                .max_by(|&a, &b| {
                    let left = |p: &Pulse| p.at / p.length;
                    left(&self.pulses[a]).total_cmp(&left(&self.pulses[b]))
                })
                .unwrap_or(0)
        });
        let power = if blow.power.is_finite() { blow.power.clamp(1.0, 4.0) } else { 1.5 };
        let length = (blow.contact * self.rate).clamp(1e-3, 10.0 * self.rate);
        // The area of sin^p over a half turn, as a share of the length.
        let area = libm::tgamma(0.5 * (power + 1.0)) / (std::f64::consts::PI.sqrt() * libm::tgamma(0.5 * power + 1.0));
        self.pulses[slot] = Pulse {
            live: true,
            at: -late.clamp(0.0, 1.0),
            length,
            power: power as f32,
            scale: blow.impulse * self.rate / (area * length),
        };
        self.live = self.pulses.iter().filter(|p| p.live).count();
    }

    /// Whether any blow is going on.
    pub fn live(&self) -> bool {
        self.live > 0
    }

    /// The push this sample, in newtons.
    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.live == 0 {
            return 0.0;
        }
        let mut force = 0.0f64;
        for pulse in self.pulses.iter_mut().filter(|p| p.live) {
            let (from, to) = (pulse.at.max(0.0), (pulse.at + 1.0).min(pulse.length));
            if to > from {
                // Simpson's rule over what of the pulse this sample holds, in four pieces where
                // the pulse is only a few samples long and in one where it is smooth beside
                // a sample.
                let pieces = if pulse.length < 12.0 { 4 } else { 1 };
                let step = (to - from) / f64::from(pieces);
                let shape = |x: f64| {
                    let s = libm::sin(std::f64::consts::PI * x / pulse.length).max(0.0);
                    if pulse.power == 1.5 { s * s.sqrt() } else { libm::pow(s, f64::from(pulse.power)) }
                };
                let mut sum = 0.0;
                for piece in 0..pieces {
                    let a = from + step * f64::from(piece);
                    sum += step / 6.0 * (shape(a) + 4.0 * shape(a + 0.5 * step) + shape(a + step));
                }
                force += pulse.scale * sum;
            }
            pulse.at += 1.0;
            if pulse.at >= pulse.length {
                pulse.live = false;
                self.live -= 1;
            }
        }
        force as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Material;

    const RATE: f64 = 48_000.0;

    fn ball(material: Material, across: f64) -> Striker {
        let p = material.properties();
        let radius = across / 2.0;
        Striker { mass: 4.0 / 3.0 * std::f64::consts::PI * radius.powi(3) * p.density, radius, material: p }
    }

    #[test]
    fn a_steel_ball_s_blow_on_oak_is_as_long_as_the_object_kit_has_it() {
        // 1.27 cm of steel dropped a metre onto oak meets it for some 78 microseconds, and 5 cm
        // for some 310 (docs/object-based-kit.md, section 2.3).
        let oak = Material::Oak.properties();
        let speed = (2.0f64 * 9.81).sqrt();
        let small = ball(Material::Steel, 0.0127).blow(&oak, speed).contact;
        let large = ball(Material::Steel, 0.05).blow(&oak, speed).contact;
        assert!((small * 1e6 - 78.0).abs() < 8.0, "{} microseconds", small * 1e6);
        assert!((large * 1e6 - 310.0).abs() < 30.0, "{} microseconds", large * 1e6);
    }

    #[test]
    fn faster_is_a_little_shorter_and_heavier_a_lot_longer() {
        let oak = Material::Oak.properties();
        let rubber = ball(Material::Rubber, 0.03);
        let slow = rubber.blow(&oak, 1.0).contact;
        let fast = rubber.blow(&oak, 2.0).contact;
        assert!(fast < slow && fast > 0.75 * slow, "{}", fast / slow);
        let heavy = Striker { mass: rubber.mass * 4.0, ..rubber }.blow(&oak, 1.0).contact;
        assert!(heavy > 1.5 * slow, "{}", heavy / slow);
        // Felt hardens: a hard blow on it is much shorter than Hertz alone has it.
        let felt = ball(Material::Felt, 0.03);
        let (soft, hard) = (felt.blow(&oak, 0.5).contact, felt.blow(&oak, 4.0).contact);
        assert!(soft > 1.8 * hard, "{}", soft / hard);
    }

    #[test]
    fn a_pulse_s_area_is_its_impulse_however_long_it_is_and_wherever_it_begins() {
        for contact in [20e-6, 78e-6, 0.4e-3, 3e-3] {
            for late in [0.0, 0.3, 0.9] {
                let mut pulses = Pulses::new(RATE);
                pulses.strike(&Blow { impulse: 0.25, contact, power: 1.5 }, late);
                let area: f64 = (0..1000).map(|_| f64::from(pulses.next())).sum::<f64>() / RATE;
                assert!((area / 0.25 - 1.0).abs() < 0.01, "{contact} s, {late} late: {area}");
                assert!(!pulses.live());
            }
        }
    }

    #[test]
    fn a_blow_shorter_than_a_sample_is_shared_by_how_late_it_begins() {
        let mut pulses = Pulses::new(RATE);
        pulses.strike(&Blow { impulse: 1.0, contact: 1e-6, power: 1.5 }, 0.0);
        assert!(pulses.next() > 0.0 && pulses.next() == 0.0);
        // Begun nearly a sample late, a pulse a sample long falls mostly in the next.
        pulses.strike(&Blow { impulse: 1.0, contact: 1.0 / RATE, power: 1.5 }, 0.9);
        let (first, second) = (pulses.next(), pulses.next());
        assert!(second > 10.0 * first && first > 0.0, "{first} then {second}");
    }

    #[test]
    fn more_blows_than_there_is_room_for_cut_the_oldest_short() {
        let mut pulses = Pulses::new(RATE);
        for _ in 0..MOST_PULSES + 3 {
            pulses.strike(&Blow { impulse: 1.0, contact: 0.01, power: 2.5 }, 0.0);
            pulses.next();
        }
        assert!((0..2000).all(|_| pulses.next().is_finite()));
        assert!(!pulses.live());
    }
}
