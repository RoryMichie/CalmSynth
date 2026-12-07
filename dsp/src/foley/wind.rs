//! Air moving: what blows, hisses, howls, and roars. Air going smoothly is silent; what is
//! heard is its turbulence, eddies shed where it leaves an opening or passes an edge, and they
//! are shed at a pace that goes with the speed over the size of what sheds them (Strouhal's
//! number, near 0.2):
//!
//! ```text
//! f = 0.2 * speed / across
//! ```
//!
//! Past a wire, a twig, or a gap, something thin, they come one after another in order and are
//! all but a tone, a whistle at that pitch that slides as the wind gusts: the aeolian tone,
//! wind in wires, a draught under a door. Out of a nozzle or a valve, a jet, or round something
//! blunt, they are every size at once, and it is a hiss or a roar, broad about that frequency.
//! How loud goes with the speed steeply: a tone's power as its sixth power, a jet's as its
//! eighth (Lighthill's), so a little faster is a lot louder, which is why wind is heard in
//! gusts. That is kept, by `steepness`, from 0, as loud at every speed, to 1, as steep as it is.
//!
//! Here it is noise through a band pass at that frequency, as narrow as its `tone` says, from a
//! roar an octave or two wide to a whistle; and nothing blows evenly, so the speed itself
//! wanders by its `gusts`, a slow noise of its own, a few times a second.

use super::Chance;

/// How air is moving.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blowing {
    /// How fast, in metres a second.
    pub speed: f64,
    /// How far across what sheds it is, in millimetres: a wire's thickness, a nozzle's bore.
    pub across: f64,
    /// 0 a roar to 1 a whistle.
    pub tone: f64,
    /// How far its speed wanders, 0 to 1, and how many times a second.
    pub gusts: f64,
    pub gust_pace: f64,
    /// How steeply it is louder as it is faster, 0 not at all to 1 as it is.
    pub steepness: f64,
    /// The speed it is as loud as its level at, in metres a second.
    pub reference: f64,
}

impl Default for Blowing {
    fn default() -> Self {
        Self { speed: 0.0, across: 10.0, tone: 0.0, gusts: 0.2, gust_pace: 3.0, steepness: 0.3, reference: 10.0 }
    }
}

/// Air moving.
#[derive(Clone, Copy, Debug)]
pub struct Wind {
    rate: f64,
    pub(super) chance: Chance,
    blowing: Blowing,
    /// The band pass's two states, the gusts' two one-poles, and their coefficient.
    state: [f64; 2],
    gust: [f64; 2],
    gust_pole: f64,
    /// As the speed stood at the last retuning: the band pass's g, its damping, and the level.
    g: f64,
    k: f64,
    level: f64,
    count: u32,
}

/// How many samples the band pass is retuned every, counted from the start.
const EVERY: u32 = 16;

impl Wind {
    pub fn new(rate: f64, seed: u64) -> Self {
        let mut wind = Self {
            rate,
            chance: Chance::new(seed),
            blowing: Blowing::default(),
            state: [0.0; 2],
            gust: [0.0; 2],
            gust_pole: 0.0,
            g: 0.0,
            k: 1.0,
            level: 0.0,
            count: 0,
        };
        wind.set(&Blowing::default());
        wind
    }

    /// How it blows, from now.
    pub fn set(&mut self, blowing: &Blowing) {
        let finite = |x: f64, low: f64, high: f64, otherwise: f64| {
            if x.is_finite() { x.clamp(low, high) } else { otherwise }
        };
        self.blowing = Blowing {
            speed: finite(blowing.speed, 0.0, 1000.0, 0.0),
            across: finite(blowing.across, 0.01, 10_000.0, 10.0),
            tone: finite(blowing.tone, 0.0, 1.0, 0.0),
            gusts: finite(blowing.gusts, 0.0, 1.0, 0.0),
            gust_pace: finite(blowing.gust_pace, 0.05, 50.0, 3.0),
            steepness: finite(blowing.steepness, 0.0, 1.0, 0.3),
            reference: finite(blowing.reference, 0.01, 1000.0, 10.0),
        };
        self.gust_pole = (-std::f64::consts::TAU * self.blowing.gust_pace / self.rate).exp();
    }

    /// The band's middle, in hertz, for air at `speed` past something `across` millimetres.
    pub fn pitch(speed: f64, across: f64) -> f64 {
        0.2 * speed / (across.max(1e-6) * 1e-3)
    }

    fn retune(&mut self) {
        let b = self.blowing;
        // The gusts: a slow noise of about unit size, by which the speed is so many times itself.
        let pole = self.gust_pole;
        let wander = self.gust[1] * ((1.0 + pole) / (1.0 - pole)).sqrt() * 1.2;
        let speed = (b.speed * (1.0 + b.gusts * wander.clamp(-1.5, 1.5) * 0.6)).max(0.0);
        let hertz = Self::pitch(speed, b.across).clamp(5.0, 0.45 * self.rate);
        self.g = (std::f64::consts::PI * hertz / self.rate).tan();
        // A roar's band is two octaves wide and a whistle's a thirtieth of its pitch.
        let q = 0.6 * libm::pow(50.0, b.tone);
        self.k = 1.0 / q;
        // A tone's power goes as the sixth power of the speed and a jet's as the eighth: its
        // amplitude as the third to the fourth. And noise of unit power through a band so
        // narrow keeps pi f / (q rate) of it, which is made up.
        let law = (3.0 + (1.0 - b.tone)) * b.steepness;
        let kept = (std::f64::consts::PI * hertz / (q * self.rate)).min(1.0);
        self.level = if b.speed <= 0.0 { 0.0 } else { libm::pow(speed / b.reference, law) / kept.sqrt() };
    }

    /// What it gives this sample: as the root of its mean square, 1 at its reference speed.
    #[inline]
    pub fn next(&mut self) -> f32 {
        // The gusts go on whether it blows or not.
        let slow = self.chance.either();
        self.gust[0] = self.gust_pole * self.gust[0] + (1.0 - self.gust_pole) * slow;
        self.gust[1] = self.gust_pole * self.gust[1] + (1.0 - self.gust_pole) * self.gust[0];
        if self.count % EVERY == 0 {
            self.retune();
        }
        self.count = self.count.wrapping_add(1);
        // Even between -1 and 1 is a third of unit power.
        let noise = self.chance.either() * 3f64.sqrt() * self.level;
        if noise == 0.0 && self.state[0].abs() < 1e-12 && self.state[1].abs() < 1e-12 {
            self.state = [0.0; 2];
            return 0.0;
        }
        let (g, k) = (self.g, self.k);
        let high = (noise - (g + k) * self.state[0] - self.state[1]) / (1.0 + g * (g + k));
        let band = g * high + self.state[0];
        let low = g * band + self.state[1];
        self.state = [g * high + band, g * band + low];
        // The band's own height at its middle is 1 / k; times k, a band pass of unit height.
        (band * k) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn blown(blowing: &Blowing, samples: usize) -> Vec<f32> {
        let mut wind = Wind::new(RATE, 9);
        wind.set(blowing);
        (0..samples).map(|_| wind.next()).collect()
    }

    fn rms(piece: &[f32]) -> f64 {
        (piece.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / piece.len() as f64).sqrt()
    }

    /// The power of `piece` within 10 Hz of `hertz`, by bins a hertz apart.
    fn level(piece: &[f32], hertz: f64) -> f64 {
        (-10..=10)
            .map(|off| {
                let w = std::f64::consts::TAU * (hertz + f64::from(off)) / RATE;
                let (mut re, mut im) = (0.0, 0.0);
                for (k, &sample) in piece.iter().enumerate() {
                    re += f64::from(sample) * (w * k as f64).cos();
                    im += f64::from(sample) * (w * k as f64).sin();
                }
                re * re + im * im
            })
            .sum::<f64>()
            .sqrt()
    }

    #[test]
    fn still_air_is_silent() {
        assert_eq!(rms(&blown(&Blowing::default(), 4800)), 0.0);
    }

    #[test]
    fn a_whistle_is_at_a_fifth_of_the_speed_over_the_size() {
        // 20 m/s past a wire 4 mm thick: 1 kHz.
        let wire = Blowing { speed: 20.0, across: 4.0, tone: 1.0, gusts: 0.0, ..Blowing::default() };
        let out = blown(&wire, 96_000);
        let at = |hertz: f64| level(&out[48_000..], hertz);
        assert!(
            at(1000.0) > 4.0 * at(900.0) && at(1000.0) > 4.0 * at(1100.0),
            "{} {} {}",
            at(900.0),
            at(1000.0),
            at(1100.0)
        );
    }

    #[test]
    fn it_is_as_loud_as_one_at_its_reference_speed_whether_roar_or_whistle() {
        for tone in [0.0, 0.5, 1.0] {
            let blowing = Blowing { speed: 10.0, across: 2.0, tone, gusts: 0.0, ..Blowing::default() };
            let db = 20.0 * rms(&blown(&blowing, 480_000)[48_000..]).log10();
            assert!(db.abs() < 1.5, "tone {tone}: {db} dB");
        }
    }

    #[test]
    fn faster_is_louder_as_steeply_as_it_says_and_gusts_come_and_go() {
        let at = |speed: f64, steepness: f64| {
            rms(&blown(&Blowing { speed, steepness, gusts: 0.0, ..Blowing::default() }, 96_000)[9600..])
        };
        assert!((20.0 * (at(20.0, 0.0) / at(10.0, 0.0)).log10()).abs() < 1.0);
        // A jet's amplitude as the fourth power: 24 dB for twice the speed.
        let db = 20.0 * (at(20.0, 1.0) / at(10.0, 1.0)).log10();
        assert!((db - 24.0).abs() < 1.5, "{db} dB");
        let gusty = blown(&Blowing { speed: 10.0, gusts: 1.0, steepness: 1.0, ..Blowing::default() }, 480_000);
        let levels: Vec<f64> = (0..50).map(|k| rms(&gusty[k * 9600..(k + 1) * 9600])).collect();
        let (low, high) = levels.iter().fold((f64::MAX, 0.0f64), |(l, h), x| (l.min(*x), h.max(*x)));
        assert!(high > 4.0 * low, "{low} to {high}");
    }
}
