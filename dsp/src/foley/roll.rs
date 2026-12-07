//! Rolling and sliding: one thing going along another, heard by the roughness between them
//! (van den Doel, Kry, and Pai's FoleyAutomatic, 2001; docs/object-based-kit.md, section 3.12,
//! whose rolling this is, with all of the bodies' motion left out but the roller's up and down).
//!
//! What rolls rests on what it rolls on through the spring of their contact, Hertz's, pressed
//! by its weight to
//!
//! ```text
//! depth = (m g / K)^(2/3),  K = (4/3) E* sqrt(R),   patch = sqrt(R depth)
//! ```
//!
//! and goes over a surface that is never flat: a random height in the distance gone, so many
//! metres from the mean and its bumps so long (calmsynth_dsp::material, `roughness`; the two
//! surfaces' together). At a speed v the bumps go by at v / length hertz, so faster is brighter;
//! and nothing smaller than the patch is felt, a ball bridging what is finer than where it
//! touches: the contact flattens it. The height is noise through a one-pole at the bumps' pace,
//! made as high as the surfaces are, and then through two more at the patch's, which take away
//! what the patch bridges and leave it smooth enough to be followed: through one pole alone a
//! height's second change, which is what lifts a thing off it, is as large at every frequency
//! up to half the rate, and nothing could stay on it. (With both at the lower
//! pace and the height made up again after, a steel ball on glass, whose bumps are far finer
//! than its patch, was in the air nine tenths of the time at a walking pace.)
//!
//! The thing rides the height on its spring, up and down, as a mass does:
//!
//! ```text
//! m y'' = F - m g,   F = K d^1.5 + c d' where that is above 0,   d = height - y
//! ```
//!
//! c the contact's damping, as much as stops it ringing at the depth it is at, 2 sqrt(k m), k
//! the spring's stiffness there: the hops of a rolling thing are slow, centimetres a second,
//! and so slow a blow gives back next to nothing (docs/object-based-kit.md, section 3.1: real
//! beads stop after one click). It lands and stays down. (Damped lightly, a steel ball on oak
//! at a walking pace rang on its contact and was in the air nine tenths of the time, as loud at
//! every speed.) Slower than the spring rings, a few hundred hertz for a ball of steel, it follows the
//! bumps and pushes only by what lifting its mass takes; faster, it cannot follow and the bumps
//! press the spring; and where the surface falls away faster than it can fall, it leaves it,
//! pushes nothing, and lands, a small blow as long as Hertz has it. That is all the chatter of
//! a thing rolled fast, and nothing need be added for it. What is given out is the push beside
//! its weight, which over any while is nothing, as the thing goes neither up nor down for good.
//! (Held to no less than its weight taken away, with no motion, a fast ball pushed more than it
//! weighed for as long as it rolled, and rumbled 50 dB over what it should.)
//!
//! A sample cannot hold a spring that rings faster than about a radian in it, so past the
//! depth where Hertz's would, the push goes on as a straight line of that stiffness: a hard
//! landing is a little longer and softer than it would be, and stays what it is.
//!
//! No surface is the same all along either (Rory: the noise changes timbre as a ball goes on
//! its way, as though it meets slightly different surfaces): a board's grain, a floor's worn
//! and unworn places. By how patchy it is, the height is more or less than itself from one
//! stretch to the next, stretches some [`STRETCH`] metres long, by a slow chance of the distance
//! gone, up to twice or half at the most patchy.
//!
//! And a ball with a flaw in it, a flat or a seam, is heard to have one (Rory: the occasional
//! tap or rub from friction if the ball wasn't perfectly round). Its axis wanders, so the flaw
//! comes round to the surface only on some of its turns, a share of them by chance: half the
//! time it lands on the flat's far edge, a tap, harder the faster it goes, which is told to
//! whoever holds the body ([`Rolling::tapped`]); and half it skids for a few hundredths of a
//! second, as rough as sliding.
//!
//! Sliding is the same going over, rougher: what slips is dragged across every bump it would
//! have rolled over the top of, three times at a full slide. And nothing is quite round: by its
//! lumps, the height swells and fades once a turn, v / (2 pi R) times a second, which is how the
//! ear knows a rolling thing's size from its speed.

use super::Chance;
use super::events::GRAVITY;
use crate::material::Properties;

/// What is going along what, and how.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Going {
    /// How fast, in metres a second.
    pub speed: f64,
    /// Its mass, in kilograms, and its radius where it touches, in metres.
    pub mass: f64,
    pub radius: f64,
    /// How much of its speed slips, 0 rolling to 1 sliding.
    pub slip: f64,
    /// How far from round it is, 0 to 1.
    pub lumps: f64,
    /// How hard it is pressed down, as a multiple of its weight.
    pub press: f64,
    /// How unlike the surface is from one stretch to the next, 0 to 1.
    pub patchy: f64,
    /// The share of its turns on which a flaw in it comes round to the surface, 0 to 1.
    pub flaw: f64,
}

impl Default for Going {
    fn default() -> Self {
        Self { speed: 0.0, mass: 0.03, radius: 0.01, slip: 0.0, lumps: 0.2, press: 1.0, patchy: 0.3, flaw: 0.0 }
    }
}

/// One thing going along another.
#[derive(Clone, Copy, Debug)]
pub struct Rolling {
    rate: f64,
    pub(super) chance: Chance,
    /// The two surfaces' height together and its bumps' length, in metres, the stiffness they
    /// meet with, and what they give back.
    height: f64,
    length: f64,
    stiffness: f64,
    restitution: f64,
    /// As it is set: the height's one-poles' coefficients and what makes it the height; Hertz's
    /// K; the depth past which the push is a straight line, the push there, and the line's
    /// stiffness; its mass and its weight; and the turn.
    pole: f64,
    bridge: f64,
    scale: f64,
    hertz: f64,
    deep: f64,
    deep_push: f64,
    stiff: f64,
    mass: f64,
    weight: f64,
    turning: f64,
    lumps: f64,
    /// The patches: how patchy, their one-pole's coefficient and what makes its noise of unit
    /// size, and what it holds.
    patchy: f64,
    patch_pole: f64,
    patch_scale: f64,
    patch: f64,
    /// The flaw: how often, the speed it goes at, how many samples of a skid are left, and
    /// the tap that has fallen and not been taken.
    flaw: f64,
    speed: f64,
    skids: f64,
    skid: u32,
    tap: Option<f64>,
    moving: bool,
    asleep: bool,
    /// The height's three one-poles and the height last sample; where the thing's underside is
    /// above the surface's mean and how fast it rises; and how far round it is.
    held: [f64; 3],
    was: f64,
    y: f64,
    v: f64,
    turn: f64,
}

/// How long a stretch of a patchy surface is, in metres.
pub const STRETCH: f64 = 0.12;

/// The stiffest spring a sample holds, as the square of the radians it rings in one.
const HELD: f64 = 0.25;

impl Rolling {
    /// A thing of `roller` going along something of `surface`.
    pub fn new(rate: f64, seed: u64, roller: &Properties, surface: &Properties) -> Self {
        let mut rolling = Self {
            rate,
            chance: Chance::new(seed),
            height: 0.0,
            length: 1e-3,
            stiffness: 1e9,
            restitution: 0.5,
            pole: 0.0,
            bridge: 0.0,
            scale: 0.0,
            hertz: 1e9,
            deep: 1.0,
            deep_push: 0.0,
            stiff: 0.0,
            mass: 1.0,
            weight: 0.0,
            turning: 0.0,
            lumps: 0.0,
            patchy: 0.0,
            patch_pole: 0.0,
            patch_scale: 0.0,
            patch: 0.0,
            flaw: 0.0,
            speed: 0.0,
            skids: 1.0,
            skid: 0,
            tap: None,
            moving: false,
            asleep: true,
            held: [0.0; 3],
            was: 0.0,
            y: 0.0,
            v: 0.0,
            turn: 0.0,
        };
        rolling.of(roller, surface);
        rolling.set(&Going::default());
        rolling.forget();
        rolling
    }

    /// What it is made of and what it goes along.
    pub fn of(&mut self, roller: &Properties, surface: &Properties) {
        let (a, b) = (roller.roughness, surface.roughness);
        self.height = (a.0 * a.0 + b.0 * b.0).sqrt();
        // The rougher of the two says how long the bumps are: each by its share of the height's
        // square.
        self.length = (a.0 * a.0 * a.1 + b.0 * b.0 * b.1) / (a.0 * a.0 + b.0 * b.0).max(1e-30);
        self.stiffness = roller.against(surface);
        self.restitution = roller.bounce_with(surface).clamp(0.05, 0.99);
    }

    /// How it goes, from now.
    pub fn set(&mut self, going: &Going) {
        let finite = |x: f64, low: f64, high: f64| if x.is_finite() { x.clamp(low, high) } else { low };
        let speed = finite(going.speed.abs(), 0.0, 1000.0);
        let mass = finite(going.mass, 1e-6, 1e6);
        let radius = finite(going.radius, 1e-4, 100.0);
        let slip = finite(going.slip, 0.0, 1.0);
        self.moving = speed > 1e-3;
        self.mass = mass;
        self.weight = mass * GRAVITY * finite(going.press, 0.0, 1000.0);
        self.hertz = 4.0 / 3.0 * self.stiffness * radius.sqrt();
        let depth = (self.weight / self.hertz).powf(2.0 / 3.0);
        let patch = (radius * depth).sqrt();
        // The stiffest spring a sample holds rings half a radian in it; Hertz's is 1.5 K sqrt(d).
        self.stiff = HELD * mass * self.rate * self.rate;
        self.deep = (self.stiff / (1.5 * self.hertz)).powi(2);
        self.deep_push = self.hertz * self.deep * self.deep.sqrt();
        if self.moving {
            // The bumps go by at the speed over their length, and none finer than the patch is
            // felt. Still, the height stays as it was.
            let pace = |length: f64| (speed / (std::f64::consts::TAU * length)).min(0.45 * self.rate);
            let pole = (-std::f64::consts::TAU * pace(self.length) / self.rate).exp();
            self.pole = pole;
            self.bridge = (-std::f64::consts::TAU * pace(patch.max(1e-9)) / self.rate).exp();
            // Noise of unit power through a one-pole keeps (1 - p) / (1 + p) of it; the draws
            // are even between -1 and 1, a third of unit power.
            let kept = (1.0 - pole) / (1.0 + pole) / 3.0;
            self.scale = self.height * (1.0 + 2.0 * slip) / kept.max(1e-30).sqrt();
            // The patches go by at the speed over a stretch.
            let patch_pole = (-speed / (STRETCH * self.rate)).exp();
            self.patch_pole = patch_pole;
            self.patch_scale = (3.0 * (1.0 + patch_pole) / (1.0 - patch_pole)).sqrt();
        }
        self.patchy = finite(going.patchy, 0.0, 1.0);
        self.flaw = finite(going.flaw, 0.0, 1.0);
        self.speed = speed;
        // A skid is as rough as a slide beside what it is set to.
        self.skids = (1.0 + 2.0 * 0.7) / (1.0 + 2.0 * slip);
        self.turning = speed / radius / self.rate;
        self.lumps = finite(going.lumps, 0.0, 1.0);
    }

    /// Puts it at rest on a flat place, to begin again from there.
    pub fn forget(&mut self) {
        let depth = (self.weight / self.hertz).powf(2.0 / 3.0);
        (self.held, self.was, self.y, self.v, self.asleep) = ([0.0; 3], 0.0, -depth, 0.0, true);
    }

    /// The tap its flaw made this sample, if it made one: the speed it landed at, in metres a
    /// second, for whoever holds the body to strike it by. Taken once.
    pub fn tapped(&mut self) -> Option<f64> {
        self.tap.take()
    }

    /// The push this sample, in newtons, beside its weight.
    #[inline]
    pub fn next(&mut self) -> f32 {
        if self.moving {
            self.asleep = false;
            // Made the height as it goes in, so that what is held is in metres and a change of
            // speed changes only what comes after: made so as it came out, a change of speed
            // was a step in the height, and a slide begun again thumped (Rory: as though
            // someone is tapping forcefully on the clock).
            let slow = self.chance.either();
            self.patch = self.patch_pole * self.patch + (1.0 - self.patch_pole) * slow;
            // Of about unit size: twice or half where it is as far out as it commonly goes.
            let stretch = libm::exp2(self.patchy * (self.patch * self.patch_scale).clamp(-2.0, 2.0) * 0.5);
            let skids = if self.skid > 0 { self.skids } else { 1.0 };
            self.skid = self.skid.saturating_sub(1);
            let noise = self.chance.either() * self.scale * stretch * skids;
            self.held[0] = self.pole * self.held[0] + (1.0 - self.pole) * noise;
            self.held[1] = self.bridge * self.held[1] + (1.0 - self.bridge) * self.held[0];
            self.held[2] = self.bridge * self.held[2] + (1.0 - self.bridge) * self.held[1];
            self.turn += self.turning;
            if self.turn > std::f64::consts::TAU {
                self.turn -= std::f64::consts::TAU;
                // A turn done: its flaw may have come round. Nothing is drawn where it has none.
                if self.flaw > 0.0 && self.chance.unit() < self.flaw {
                    if self.chance.unit() < 0.5 {
                        self.tap = Some(0.05 + 0.12 * self.speed * (0.5 + self.chance.unit()));
                    } else {
                        self.skid = (self.rate * (0.02 + 0.03 * self.chance.unit())) as u32;
                    }
                }
            }
        } else if self.asleep {
            return 0.0;
        }
        let swell = 1.0 + self.lumps * (0.7 * libm::sin(self.turn) + 0.3 * libm::sin(2.0 * self.turn + 1.0));
        let height = self.held[2] * swell;
        let rising = (height - self.was) * self.rate;
        self.was = height;
        let dt = 1.0 / self.rate;
        let depth = height - self.y;
        let push = if depth > 0.0 {
            let root = depth.sqrt();
            let (spring, stiffness) = if depth < self.deep {
                (self.hertz * depth * root, 1.5 * self.hertz * root)
            } else {
                (self.deep_push + self.stiff * (depth - self.deep), self.stiff)
            };
            (spring + 2.0 * (stiffness * self.mass).sqrt() * (rising - self.v)).max(0.0)
        } else {
            0.0
        };
        self.v += (push - self.weight) / self.mass * dt;
        self.y += self.v * dt;
        let beside = push - self.weight;
        // Stopped, it settles where it is and is still.
        if !self.moving && beside.abs() < 1e-7 * self.weight.max(1e-9) && self.v.abs() < 1e-9 {
            self.asleep = true;
            return 0.0;
        }
        beside as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::Material;

    const RATE: f64 = 48_000.0;

    fn pushes(going: &Going, roller: Material, surface: Material, samples: usize) -> Vec<f32> {
        let mut rolling = Rolling::new(RATE, 5, &roller.properties(), &surface.properties());
        rolling.set(going);
        (0..samples).map(|_| rolling.next()).collect()
    }

    fn rms(piece: &[f32]) -> f64 {
        (piece.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / piece.len() as f64).sqrt()
    }

    /// The share of `piece`'s power above `hertz`, by a one-pole's difference.
    fn above(piece: &[f32], hertz: f64) -> f64 {
        let pole = (-std::f64::consts::TAU * hertz / RATE).exp();
        let mut held = 0.0;
        let high: Vec<f32> = piece
            .iter()
            .map(|x| {
                held = pole * held + (1.0 - pole) * f64::from(*x);
                (f64::from(*x) - held) as f32
            })
            .collect();
        (rms(&high) / rms(piece)).powi(2)
    }

    /// A steel ball 4 cm across.
    fn ball(speed: f64) -> Going {
        Going { speed, mass: 0.263, radius: 0.02, lumps: 0.0, patchy: 0.0, ..Going::default() }
    }

    #[test]
    fn what_lies_still_pushes_nothing_and_faster_is_louder_and_brighter() {
        assert_eq!(rms(&pushes(&ball(0.0), Material::Steel, Material::Oak, 4800)), 0.0);
        let slow = pushes(&ball(0.3), Material::Steel, Material::Oak, 48_000);
        let fast = pushes(&ball(2.0), Material::Steel, Material::Oak, 48_000);
        assert!(rms(&fast) > 2.0 * rms(&slow), "{} beside {}", rms(&fast), rms(&slow));
        let (bright, dull) = (above(&fast, 2000.0), above(&slow, 2000.0));
        assert!(bright > 1.5 * dull, "{bright} beside {dull}");
    }

    #[test]
    fn over_any_while_it_pushes_what_it_weighs_and_no_more() {
        // Fast enough on concrete that it is in the air much of the time.
        let out = pushes(&ball(3.0), Material::Steel, Material::Concrete, 480_000);
        let mean = out.iter().map(|x| f64::from(*x)).sum::<f64>() / out.len() as f64;
        assert!(mean.abs() < 0.02 * 0.263 * 9.81, "{mean} N beside its weight");
        assert!(out.iter().filter(|x| f64::from(**x) <= -0.263 * 9.81 + 1e-6).count() > out.len() / 10);
    }

    #[test]
    fn it_never_pulls_harder_than_it_weighs() {
        let fast = pushes(&ball(20.0), Material::Steel, Material::Concrete, 48_000);
        let weight = 0.263 * 9.81;
        assert!(fast.iter().all(|x| x.is_finite() && f64::from(*x) >= -weight - 1e-6));
        assert!(fast.iter().any(|x| f64::from(*x) <= -weight + 1e-6), "it never left the floor");
    }

    #[test]
    fn concrete_is_rougher_than_glass_and_sliding_rougher_than_rolling() {
        let on = |surface| rms(&pushes(&ball(0.5), Material::Steel, surface, 48_000));
        assert!(on(Material::Concrete) > 10.0 * on(Material::Glass));
        // Slowly on glass, where it never leaves it, three times the height is three times the push.
        let slid = pushes(&Going { slip: 1.0, ..ball(0.1) }, Material::Steel, Material::Glass, 48_000);
        let rolled = pushes(&ball(0.1), Material::Steel, Material::Glass, 48_000);
        assert!((rms(&slid) / rms(&rolled) - 3.0).abs() < 0.3, "{}", rms(&slid) / rms(&rolled));
    }

    #[test]
    fn a_lumpy_thing_swells_once_a_turn() {
        // 0.5 m/s on a radius of 2 cm: 3.98 turns a second.
        let going = Going { lumps: 1.0, ..ball(0.5) };
        let out = pushes(&going, Material::Steel, Material::Oak, 96_000);
        let turn = (RATE / 3.979) as usize;
        let loud: Vec<f64> = (0..8).map(|k| rms(&out[k * turn / 8..(k + 1) * turn / 8])).collect();
        let again: Vec<f64> = (0..8).map(|k| rms(&out[turn + k * turn / 8..turn + (k + 1) * turn / 8])).collect();
        // The quietest eighth of a turn is the same eighth the next time round.
        let least = |levels: &[f64]| (0..8).min_by(|a, b| levels[*a].total_cmp(&levels[*b])).unwrap();
        assert_eq!(least(&loud), least(&again), "{loud:?} {again:?}");
        let (low, high) = loud.iter().fold((f64::MAX, 0.0f64), |(l, h), x| (l.min(*x), h.max(*x)));
        assert!(high > 2.0 * low);
    }

    #[test]
    fn a_patchy_surface_is_louder_and_quieter_from_one_stretch_to_the_next() {
        // Slowly on glass, where the push goes as the height: at half a metre a second a stretch
        // goes by four times a second, so quarter seconds differ.
        let spread = |patchy: f64| {
            let out = pushes(&Going { patchy, ..ball(0.5) }, Material::Steel, Material::Glass, 480_000);
            let levels: Vec<f64> = (0..40).map(|k| rms(&out[k * 12_000..(k + 1) * 12_000])).collect();
            let (low, high) = levels.iter().fold((f64::MAX, 0.0f64), |(l, h), x| (l.min(*x), h.max(*x)));
            high / low
        };
        assert!(spread(1.0) > 1.4 * spread(0.0), "{} beside {}", spread(1.0), spread(0.0));
    }

    #[test]
    fn a_flawed_ball_taps_or_skids_on_its_share_of_its_turns_and_a_round_one_never() {
        // 1 m/s on a radius of 2 cm: 7.96 turns a second, 80 in ten seconds.
        let taps = |flaw: f64| {
            let mut rolling = Rolling::new(RATE, 5, &Material::Steel.properties(), &Material::Oak.properties());
            rolling.set(&Going { flaw, ..ball(1.0) });
            let mut taps = Vec::new();
            for _ in 0..480_000 {
                rolling.next();
                taps.extend(rolling.tapped());
            }
            taps
        };
        assert!(taps(0.0).is_empty());
        // Half of four tenths of 80 turns.
        let some = taps(0.4);
        assert!((8..=24).contains(&some.len()), "{} taps", some.len());
        assert!(some.iter().all(|speed| (0.1..0.25).contains(speed)));
    }

    #[test]
    fn a_change_of_speed_is_no_blow() {
        // Slowly on glass, stopped and begun again four times as fast, over and over: nothing
        // it pushes is far over what it pushes going steadily at the faster speed.
        let mut rolling = Rolling::new(RATE, 5, &Material::Steel.properties(), &Material::Glass.properties());
        let steady = pushes(&ball(0.2), Material::Steel, Material::Glass, 48_000);
        let most = steady.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        let mut worst = 0.0f32;
        for n in 0..96_000 {
            if n % 2400 == 0 {
                rolling.set(&ball([0.05, 0.0, 0.2, 0.0][(n / 2400) % 4]));
            }
            worst = worst.max(rolling.next().abs());
        }
        assert!(worst < 2.0 * most, "{worst} N beside {most}");
    }

    #[test]
    fn stopped_it_lets_go_and_is_silent() {
        let mut rolling = Rolling::new(RATE, 5, &Material::Steel.properties(), &Material::Oak.properties());
        rolling.set(&ball(1.0));
        for _ in 0..4800 {
            rolling.next();
        }
        rolling.set(&ball(0.0));
        let after: Vec<f32> = (0..48_000).map(|_| rolling.next()).collect();
        assert!(after.iter().all(|x| x.is_finite()) && after[24_000..].iter().all(|x| *x == 0.0));
    }
}
