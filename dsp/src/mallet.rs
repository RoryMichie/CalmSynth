//! A mallet's blow: a short pulse of force, as long as the mallet and what it strikes are in
//! touch.
//!
//! The pulse is a raised cosine, the hump 0.5 - 0.5 cos(2 pi t / T) over a contact of T. Its
//! spectrum is level up to about half of 1 / T, 6 dB down at 1 / T, and nothing at 2 / T, so the
//! contact is what a mallet's hardness is to the ear, and 1 / T in hertz is the number a player
//! sets: felt on a low string is in touch for 4 ms, 250 Hz; a hard stick on a bar for 0.2 ms,
//! 5 kHz. The blow carries the same push however hard the mallet, its area, and so is taller as
//! it is shorter: full scale at [`REFERENCE`] hertz. What it strikes then rings as loud below
//! whatever the hardness, and brighter as the mallet hardens (calmsynth_dsp::modal, a pulse
//! rings a mode by its area).
//!
//! A share of noise may be mixed into the pulse, under the same hump: the rasp of felt and the
//! click of wood, which reaches far above where the pulse itself has anything, and makes no two
//! blows alike.
//!
//! The felt blow (3 October 2026) is the pulse a hammer of felt makes instead of the round hump:
//! felt is a hardening spring, its force the compression to the power [`FELT`], about 2.5, so
//! the pulse rises steeply, peaks sharply, and its spectrum falls off at nearer 12 dB an octave
//! above the hardness than the hump's 18; that is where a real treble's second and third partials
//! live. It is the motion of a mass on that spring,
//!
//! ```text
//! M c'' = -K c^p, c(0) = 0, c'(0) = v0
//! ```
//!
//! solved a sample at a time, with K, M, and v0 chosen so that against a string that does not
//! move the contact lasts 1 / hardness and the force peaks at the amplitude, as the hump's does:
//! the same equation with K = M = v0 = 1 has a contact T_p and a peak force f_p, found once by
//! integrating it, and the blow is that solution scaled in time and force. And the felt feels
//! the string: the compression is the hammer's position less the string's where it is struck,
//! times the string's give, so a string that gives way under the hammer lengthens and softens
//! the blow, as a softer spring in series would, and its
//! returning wave, which in the treble comes back several times during one contact, chops the
//! force into bumps that carry far above the hump's corner, as a real hammer's does.

use crate::oscillator::{Phase, offset_of, sin_of_phase};

/// The felt's law: force is compression to this power.
pub const FELT: f32 = 2.5;

/// What the felt's equation does with K = M = v0 = 1: its contact, in its own time, and its
/// peak force, found by integrating it finely once; the blow is this scaled.
#[derive(Clone, Copy, Debug, PartialEq)]
struct FeltShape {
    contact: f32,
    peak: f32,
}

impl FeltShape {
    /// Found once for the whole program and kept: the integration takes about 2 ms, and when it
    /// was done again for every felt blow made, which a voice let go did on the audio thread,
    /// it cost a block of 150 percent each time (docs/modules/oscillators/mallet.md, section 3.2).
    fn find() -> Self {
        static FOUND: std::sync::OnceLock<FeltShape> = std::sync::OnceLock::new();
        *FOUND.get_or_init(Self::integrate)
    }

    fn integrate() -> Self {
        let (mut c, mut v, mut t) = (0.0f64, 1.0f64, 0.0f64);
        let dt = 1e-4;
        let p = f64::from(FELT);
        let mut peak = 0.0f64;
        // Leapfrog, which keeps the energy, until the compression comes back to nothing.
        loop {
            let force = if c > 0.0 { libm::pow(c, p) } else { 0.0 };
            peak = peak.max(force);
            v -= force * dt;
            c += v * dt;
            t += dt;
            if c <= 0.0 && v < 0.0 {
                break;
            }
        }
        Self {
            contact: t as f32,
            peak: peak as f32,
        }
    }
}

/// How the blow is given: the round hump, the felt's law, or a pluck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlowShape {
    #[default]
    Round,
    Felt,
    /// A pluck (the instrument kit, 3 October 2026): the pulse at its peak from its first sample
    /// and falling straight to nothing over the contact, as a string let go from a plectrum
    /// springs back; its spectrum falls at 6 dB an octave above the hardness where the hump's
    /// falls at 18, so it is far brighter.
    Pluck,
}

/// The hardness, in hertz, at which a blow of amplitude 1 peaks at full scale.
pub const REFERENCE: f32 = 1000.0;

/// A quarter of a cycle, as a phase.
const QUARTER: Phase = 1 << 62;

/// How long a blow of `hardness` hertz is in touch, in samples at `rate`: the rate over the
/// hardness, never under two samples nor over half a second.
pub fn contact(hardness: f32, rate: f32) -> f32 {
    let hardness = if hardness.is_finite() { hardness } else { REFERENCE };
    (rate / hardness.max(2.0)).clamp(2.0, 0.5 * rate)
}

/// How tall a blow of `hardness` hertz is, for an amplitude of 1: its area is the same whatever
/// the hardness, so it is as tall as it is hard, and full scale at [`REFERENCE`].
pub fn height(hardness: f32, rate: f32) -> f32 {
    (rate / contact(hardness, rate)) / REFERENCE
}

/// One blow as it is given out, a sample at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blow {
    /// Samples given so far.
    given: u32,
    /// How long it is in touch, in samples.
    length: f32,
    peak: f32,
    /// The share of it that is noise, from 0 to 1.
    noise: f32,
    going: bool,
    shape: BlowShape,
    /// The felt's equation with K = M = v0 = 1, found once; and for the blow going, the
    /// hammer's position and velocity, its spring K and mass M, and the last force given.
    felt: Option<FeltShape>,
    position: f32,
    velocity: f32,
    k: f32,
    m: f32,
    force: f32,
    /// How far the part has moved under the hammer since the blow began, in the hammer's own
    /// measure, for [`Blow::next_against`].
    part: f32,
}

/// How many steps a sample of the felt's equation is taken in, for a contact of a few samples.
const FELT_STEPS: u32 = 4;

impl Blow {
    /// A blow given by the felt's law.
    pub fn felt() -> Self {
        Self {
            shape: BlowShape::Felt,
            felt: Some(FeltShape::find()),
            ..Self::default()
        }
    }

    /// A blow given as `shape` says.
    pub fn shaped(shape: BlowShape) -> Self {
        match shape {
            BlowShape::Round => Self::default(),
            BlowShape::Felt => Self::felt(),
            BlowShape::Pluck => Self {
                shape: BlowShape::Pluck,
                ..Self::default()
            },
        }
    }

    /// Over and at rest, as when it was made, keeping how it is shaped: for a voice let go.
    pub fn reset(&mut self) {
        let (shape, felt) = (self.shape, self.felt);
        *self = Self {
            shape,
            felt,
            ..Self::default()
        };
    }

    /// Begins a blow in touch for `length` samples, `peak` tall, with a share of `noise`. One
    /// already going is given up for it. A felt blow lasts so long and peaks so against a
    /// string that does not move.
    pub fn begin(&mut self, length: f32, peak: f32, noise: f32) {
        let finite = |x: f32, otherwise: f32| if x.is_finite() { x } else { otherwise };
        let length = finite(length, 2.0).max(2.0);
        let peak = finite(peak, 0.0);
        let (shape, felt) = (self.shape, self.felt);
        *self = Self {
            given: 0,
            length,
            peak,
            noise: finite(noise, 0.0).clamp(0.0, 1.0),
            going: true,
            shape,
            felt,
            ..Self::default()
        };
        if let Some(found) = felt {
            // Time scaled so the contact is the length, and force so the peak is the peak: with
            // c = xi(beta t), beta = T_p / length, K = peak / f_p, M = K / beta^2, v0 = beta.
            let beta = found.contact / length;
            self.k = peak / found.peak;
            self.m = self.k / (beta * beta);
            self.velocity = beta;
        }
    }

    /// The felt blow's next sample against a string whose displacement where it is struck is
    /// `string`, felt by `give` (0 for a string that does not move): what the hammer gives,
    /// which is nothing once it has left. The blow ends when the hammer leaves going away, or
    /// after four contacts' worth of time, so that a string moving away from it does not keep it
    /// for ever.
    #[inline]
    pub fn next_felt(&mut self, draw: f32, string: f32, give: f32) -> f32 {
        if !self.going {
            return 0.0;
        }
        let Some(_) = self.felt else {
            return self.next(draw);
        };
        let string = if string.is_finite() { string } else { 0.0 };
        let give = if give.is_finite() { give.max(0.0) } else { 0.0 };
        let dt = 1.0 / FELT_STEPS as f32;
        let mut force = 0.0;
        for _ in 0..FELT_STEPS {
            let compression = self.position - give * string;
            force = if compression > 0.0 {
                self.k * compression * compression * compression.sqrt()
            } else {
                0.0
            };
            self.velocity -= force / self.m * dt;
            self.position += self.velocity * dt;
        }
        self.given += 1;
        let compression = self.position - give * string;
        if (compression <= 0.0 && self.velocity < 0.0) || self.given as f32 > 4.0 * self.length {
            self.going = false;
        }
        self.force = force;
        let noise = self.noise * (3.0f32.sqrt() * draw);
        force * ((1.0 - self.noise) + noise)
    }

    /// The felt blow's next sample against a part that moves: the hammer and the part as two
    /// bodies with the felt between them, which is what they are. `speed` is how fast the part
    /// is moving where it is struck before the hammer acts at this sample, from the waves that
    /// come to that point; `yields` is how much faster each unit of the hammer's force makes it
    /// move at once, a half for a string struck at a point, the force going both ways along it.
    /// How far the part has moved since the blow began is the sum of its speed, and the felt
    /// is pressed by how far the hammer has come less `give` of that:
    ///
    /// ```text
    /// part += (speed + yields * force) / (length * peak / 4)
    /// compression = position - give * part,    force = K compression^2.5
    /// ```
    ///
    /// taken in the same steps as the hammer. The measure is the blow's own: against a part
    /// that does not move the hammer's force sums to about length * peak / 2 over the contact,
    /// so with `yields` at a half and `give` at 1 the part has moved, by the end, about as far
    /// as the hammer's own travel into the felt. So a blow that is twice as hard moves a part
    /// twice as far and is the same blow, and the force is always back on the hammer, which
    /// can only lose what the part takes: where [`Blow::next_felt`] felt the part's speed a
    /// sample late and took it for where the part was, and could be fed by a wave coming back.
    #[inline]
    pub fn next_against(&mut self, draw: f32, speed: f32, yields: f32, give: f32) -> f32 {
        if !self.going {
            return 0.0;
        }
        let Some(_) = self.felt else {
            return self.next(draw);
        };
        let speed = if speed.is_finite() { speed } else { 0.0 };
        let give = if give.is_finite() { give.max(0.0) } else { 0.0 };
        let dt = 1.0 / FELT_STEPS as f32;
        let measure = 4.0 / (self.length * self.peak.abs()).max(1e-20);
        let mut force = 0.0;
        for _ in 0..FELT_STEPS {
            let compression = self.position - give * self.part;
            force = if compression > 0.0 {
                self.k * compression * compression * compression.sqrt()
            } else {
                0.0
            };
            self.velocity -= force / self.m * dt;
            self.position += self.velocity * dt;
            self.part += (speed + yields * force) * measure * dt;
        }
        self.given += 1;
        let compression = self.position - give * self.part;
        if (compression <= 0.0 && self.velocity < 0.0) || self.given as f32 > 4.0 * self.length {
            self.going = false;
        }
        self.force = force;
        let noise = self.noise * (3.0f32.sqrt() * draw);
        force * ((1.0 - self.noise) + noise)
    }

    /// Whether it has more to give.
    pub fn going(&self) -> bool {
        self.going
    }

    /// How many samples it is in touch for.
    pub fn length(&self) -> f32 {
        self.length
    }

    /// The blow's next sample; nothing once it is over. `draw` is a number from -1 to 1, a
    /// new one for each sample, used where the blow has noise in it. A felt blow given this way
    /// is against a string that does not move.
    #[inline]
    pub fn next(&mut self, draw: f32) -> f32 {
        if !self.going {
            return 0.0;
        }
        if self.shape == BlowShape::Felt {
            return self.next_felt(draw, 0.0, 0.0);
        }
        // Read at the middle of the sample, so that the hump is the same either way round.
        let along = (self.given as f32 + 0.5) / self.length;
        self.given += 1;
        if (self.given as f32 + 0.5) >= self.length {
            self.going = false;
        }
        let pulse = match self.shape {
            BlowShape::Pluck => 1.0 - along,
            _ => 0.5 - 0.5 * sin_of_phase(offset_of(along).wrapping_add(QUARTER)),
        };
        // Noise as loud as the pulse it takes the place of: even from -1 to 1 has a root mean
        // square of 1 over the square root of 3.
        let noise = self.noise * (3.0f32.sqrt() * draw);
        self.peak * pulse * ((1.0 - self.noise) + noise)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn blow(hardness: f32) -> Vec<f32> {
        let mut blow = Blow::default();
        blow.begin(contact(hardness, RATE), height(hardness, RATE), 0.0);
        let mut out = Vec::new();
        while blow.going() {
            out.push(blow.next(0.0));
        }
        assert_eq!(blow.next(0.0), 0.0);
        out
    }

    #[test]
    fn a_blow_lasts_its_contact_and_peaks_at_full_scale_at_the_reference() {
        let reference = blow(1000.0);
        assert_eq!(reference.len(), 48);
        let peak = reference.iter().fold(0.0f32, |m, s| m.max(*s));
        assert!((peak - 1.0).abs() < 0.01, "{peak}");
        assert!(reference.iter().all(|&s| s >= 0.0));
        // The same from either end.
        for (a, b) in reference.iter().zip(reference.iter().rev()) {
            assert!((a - b).abs() < 1e-5);
        }
    }

    #[test]
    fn a_blow_has_the_same_area_however_hard() {
        let area = |hardness: f32| blow(hardness).iter().sum::<f32>() / RATE;
        let reference = area(1000.0);
        assert!((reference - 0.0005).abs() < 1e-5, "{reference}");
        for hardness in [100.0, 250.0, 3000.0, 8000.0] {
            let area = area(hardness);
            assert!((area / reference - 1.0).abs() < 0.05, "{hardness} Hz: {area}");
        }
    }

    /// 6 dB down at its hardness beside far below it, and next to nothing at twice it.
    #[test]
    fn a_blow_is_half_as_strong_at_its_hardness_and_gone_at_twice_it() {
        let pulse = blow(500.0);
        let at = |hertz: f64| {
            let (mut re, mut im) = (0.0, 0.0);
            for (n, &sample) in pulse.iter().enumerate() {
                let w = std::f64::consts::TAU * hertz * (n as f64 + 0.5) / f64::from(RATE);
                re += f64::from(sample) * w.cos();
                im += f64::from(sample) * w.sin();
            }
            (re * re + im * im).sqrt()
        };
        let below = at(10.0);
        assert!((at(500.0) / below - 0.5).abs() < 0.01, "{}", at(500.0) / below);
        assert!(at(1000.0) / below < 0.01, "{}", at(1000.0) / below);
    }

    #[test]
    fn noise_takes_the_pulses_place_under_the_same_hump() {
        let mut clean = Blow::default();
        let mut noisy = Blow::default();
        clean.begin(96.0, 1.0, 0.0);
        noisy.begin(96.0, 1.0, 1.0);
        let mut seed = 0x1234_5678_9ABC_DEF1u64;
        let (mut clean_power, mut noisy_power) = (0.0f64, 0.0f64);
        while clean.going() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let draw = ((seed >> 11) as f64 / (1u64 << 52) as f64 - 1.0) as f32;
            let (a, b) = (clean.next(draw), noisy.next(draw));
            clean_power += f64::from(a * a);
            noisy_power += f64::from(b * b);
        }
        let ratio = noisy_power / clean_power;
        assert!((0.5..2.0).contains(&ratio), "{ratio}");
    }

    fn felt_blow(hardness: f32, give: impl Fn(f32) -> f32) -> Vec<f32> {
        let mut blow = Blow::felt();
        blow.begin(contact(hardness, RATE), height(hardness, RATE), 0.0);
        let mut out = Vec::new();
        let mut string = 0.0;
        while blow.going() {
            let force = blow.next_felt(0.0, string, 1.0);
            string = give(force);
            out.push(force);
        }
        out
    }

    fn spectrum_at(pulse: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, &sample) in pulse.iter().enumerate() {
            let w = std::f64::consts::TAU * hertz * (n as f64 + 0.5) / f64::from(RATE);
            re += f64::from(sample) * w.cos();
            im += f64::from(sample) * w.sin();
        }
        (re * re + im * im).sqrt()
    }

    /// Against a string that does not move, the felt blow lasts its contact and peaks as the
    /// hump does, and it is sharper: far more of it above twice the hardness.
    #[test]
    fn a_felt_blow_lasts_its_contact_peaks_at_its_height_and_is_sharper() {
        let felt = felt_blow(500.0, |_| 0.0);
        let hump = blow(500.0);
        assert!((felt.len() as f32 - 96.0).abs() <= 2.0, "{} samples", felt.len());
        let peak = felt.iter().fold(0.0f32, |m, s| m.max(*s));
        assert!((peak - 0.5).abs() < 0.02, "{peak}");
        assert!(felt.iter().all(|&s| s >= 0.0));
        let below = spectrum_at(&felt, 10.0);
        let sharper = spectrum_at(&felt, 1000.0) / below;
        let rounder = spectrum_at(&hump, 1000.0) / spectrum_at(&hump, 10.0);
        assert!(sharper > 0.08 && sharper > 5.0 * rounder, "{sharper} against {rounder}");
        // The shape is the same whatever the hardness, scaled.
        let hard = felt_blow(4000.0, |_| 0.0);
        assert!((hard.len() as f32 - 12.0).abs() <= 2.0, "{} samples", hard.len());
        let hard_peak = hard.iter().fold(0.0f32, |m, s| m.max(*s));
        assert!((hard_peak - 4.0).abs() < 0.3, "{hard_peak}");
    }

    /// A string that gives way under the hammer lengthens and softens the blow, as a softer
    /// spring in series would; one that comes back at it shortens and hardens it.
    #[test]
    fn a_felt_blow_feels_the_string() {
        let still = felt_blow(500.0, |_| 0.0);
        let giving = felt_blow(500.0, |force| 0.5 * force);
        let still_peak = still.iter().fold(0.0f32, |m, s| m.max(*s));
        let giving_peak = giving.iter().fold(0.0f32, |m, s| m.max(*s));
        assert!(giving.len() > still.len(), "{} against {}", giving.len(), still.len());
        assert!(giving_peak < 0.9 * still_peak, "{giving_peak} against {still_peak}");
        // A wave coming back: the string pushed towards the hammer makes more force, sooner.
        let pushed = felt_blow(500.0, |force| -0.5 * force);
        let pushed_peak = pushed.iter().fold(0.0f32, |m, s| m.max(*s));
        assert!(pushed_peak > still_peak, "{pushed_peak} against {still_peak}");
        assert!(pushed.len() < still.len(), "{} against {}", pushed.len(), still.len());
        // It always ends, even against a string that runs away.
        let away = felt_blow(500.0, |_| 1000.0);
        assert!(away.len() <= 4 * 96 + 1);
        assert!(away.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn a_blow_is_held_to_what_can_be_played() {
        assert_eq!(contact(1e9, RATE), 2.0);
        assert_eq!(contact(0.0, RATE), 24_000.0);
        assert_eq!(contact(f32::NAN, RATE), 48.0);
        let mut blow = Blow::default();
        blow.begin(f32::NAN, f32::INFINITY, f32::NAN);
        assert!(blow.next(0.3).is_finite());
    }
}

#[cfg(test)]
mod cost {
    use super::*;

    /// A survey: what making a felt blow costs, which is the felt's equation integrated.
    /// `cargo test --release -p calmsynth-dsp felt_blow_cost -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn survey_felt_blow_cost() {
        let start = std::time::Instant::now();
        let mut blows = Vec::new();
        for _ in 0..20 {
            blows.push(Blow::felt());
        }
        let each = start.elapsed().as_secs_f64() / 20.0;
        println!("a felt blow made: {:.0} microseconds, {} blows", each * 1e6, blows.len());
    }
}
