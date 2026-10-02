//! A tube's bore as a waveguide: a wave goes in at the mouth, travels to the bell, comes back
//! turned over, duller and a little weaker, and is given back at the mouth, where whatever blows
//! the tube answers it.
//!
//! The bore is a delay line as long as the trip there and back, in samples at the rate. Closed
//! at the mouth, as a reed closes it, the trip is half the period of the note the tube plays:
//! the wave turns over at the bell and not at the reed, so two trips make a cycle and the tube
//! plays c / 4L, with only the odd harmonics, as a clarinet does. Open at the mouth, as a flute's
//! embouchure is, the trip is the whole period, as the wave turns over at both ends. The bell
//! reflects the lows and lets the highs out: the reflection is a one-pole low pass, and what the
//! tube gives out as sound is what arrives at the bell less what reflects, which is the highs,
//! so the bell is bright and passes no offset. The trip's loss is a decay, the time the tube
//! rings for 60 dB left alone, as the string's is.
//!
//! The tube is made to sit in a loop with a breath, and a loop has one connection a sample
//! late (docs/decided.md, every cycle has a delayed connection): the line is a sample shorter
//! than the trip for it, and shorter again by the bell's delay at the note. A tube with nothing
//! in a loop with it is a sample sharp for that.

use crate::line::Line;

/// Whether the mouth end is closed, as by a reed, or open, as a flute's is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouth {
    Closed,
    Open,
}

/// One channel of a bore.
pub struct Bore {
    line: Line,
    /// What the pitch, decay, and bell were heard as.
    heard: [f32; 3],
    /// The line's delay, in samples.
    delay: f32,
    /// The loss each trip, and the bell's low pass, c / (1 - b z^-1), and its state.
    loss: f32,
    c: f32,
    b: f32,
    filtered: f32,
    mouth: Mouth,
    rate: f32,
}

/// The phase delay, in samples, of c / (1 - b z^-1) at w radians a sample.
fn phase_delay(b: f64, w: f64) -> f64 {
    libm::atan2(b * w.sin(), 1.0 - b * w.cos()) / w
}

impl Bore {
    /// A bore whose lowest note is `lowest` hertz, at `rate`, with its mouth as `mouth` says.
    pub fn new(lowest: f32, rate: f32, mouth: Mouth) -> Self {
        Self {
            line: Line::new(Self::longest(lowest, rate)),
            heard: [f32::NAN; 3],
            delay: 2.0,
            loss: 0.0,
            c: 1.0,
            b: 0.0,
            filtered: 0.0,
            mouth,
            rate,
        }
    }

    /// The samples its line keeps, for its lowest note: a whole period, as an open mouth asks.
    pub fn longest(lowest: f32, rate: f32) -> usize {
        (rate / lowest.max(1.0)).ceil() as usize + 4
    }

    /// Becomes what `other` is, line and all, allocating nothing: `other` must have been made
    /// for the same lowest note, rate, and mouth.
    pub fn copy_from(&mut self, other: &Self) {
        self.line.copy_from(&other.line);
        self.heard = other.heard;
        self.delay = other.delay;
        self.loss = other.loss;
        self.c = other.c;
        self.b = other.b;
        self.filtered = other.filtered;
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        self.line.clear();
        self.filtered = 0.0;
    }

    fn tune(&mut self, hertz: f32, decay: f32, bell: f32) {
        let now = [hertz, decay, bell];
        if now.map(f32::to_bits) == self.heard.map(f32::to_bits) {
            return;
        }
        self.heard = now;
        let rate = f64::from(self.rate);
        let finite = |x: f32, otherwise: f64| if x.is_finite() { f64::from(x) } else { otherwise };
        let hertz = finite(hertz, 440.0).max(1.0);
        let period = rate / hertz;
        let trip = match self.mouth {
            Mouth::Closed => 0.5 * period,
            Mouth::Open => period,
        };
        let longest = f64::from(self.line.longest());
        let trip = trip.clamp(3.0, longest);
        // The bell's low pass, a pole from its cutoff; what it delays at the note comes off the
        // line, as does the sample the loop's delayed connection takes.
        let bell = finite(bell, 1500.0).clamp(20.0, 0.45 * rate);
        let b = (-std::f64::consts::TAU * bell / rate).exp();
        let w = std::f64::consts::TAU / (2.0 * trip);
        let w = match self.mouth {
            Mouth::Closed => w,
            Mouth::Open => 2.0 * w,
        };
        self.delay = (trip - 1.0 - phase_delay(b, w)).max(2.0) as f32;
        self.c = (1.0 - b) as f32;
        self.b = b as f32;
        // The loss each trip, for 60 dB in the decay; held under 1 so that nothing grows.
        let decay = finite(decay, 1000.0).clamp(0.001, 1000.0);
        self.loss = libm::pow(10.0, -3.0 * trip / (rate * decay)).min(0.99999) as f32;
    }

    /// The bore's next sample: `x` goes in at the mouth, and what comes back there, after the
    /// trip, is given with what the bell let out, as (back, sound).
    #[inline]
    pub fn next(&mut self, x: f32, hertz: f32, decay: f32, bell: f32) -> (f32, f32) {
        self.tune(hertz, decay, bell);
        // Read before the sample goes in: a delay of d is read d - 1 before the newest.
        let arrived = self.line.read(self.delay - 1.0);
        let filtered = self.c * arrived + self.b * self.filtered;
        self.filtered = filtered;
        let reflected = self.loss * filtered;
        self.line.push(if x.is_finite() { x } else { 0.0 });
        (-reflected, arrived - reflected)
    }
}

/// What a reed does with the pressure difference across it: the share of the wave that comes
/// back from the tube that it reflects, from fully open, where the reed is nearly shut and
/// reflects all, to a little, where it is wide open. McIntyre, Schumacher, and Woodhouse's
/// clarinet as the Synthesis ToolKit's ReedTable has it: a line from 0.7 at no difference,
/// falling 0.3 for each unit of difference, held from -1 to 1.
#[inline]
pub fn reed_reflection(difference: f32) -> f32 {
    (0.7 - 0.3 * difference).clamp(-1.0, 1.0)
}

/// What a jet of air does with how far it is bent, as the Synthesis ToolKit's JetTable has it:
/// x^3 - x, held from -1 to 1, the curve of a jet switching from one side of the edge to the
/// other. Where the jet rests, which the breath's pressure sets, its slope is 3 x^2 - 1: next
/// to nothing near a pressure of 0.58, which is why a flute blown gently does not speak, and
/// steep above 1, where it does.
#[inline]
pub fn jet(bent: f32) -> f32 {
    let bent = if bent.is_finite() { bent } else { 0.0 };
    (bent * bent * bent - bent).clamp(-1.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    /// A bore with a reed at its mouth, blown at `pressure`, as the breath module blows it, with
    /// the one sample of a delayed connection between.
    fn blown(mouth: Mouth, hertz: f32, pressure: f32, decay: f32, bell: f32, samples: usize) -> Vec<f32> {
        let mut bore = Bore::new(20.0, RATE, mouth);
        let mut back = 0.0f32;
        (0..samples)
            .map(|_| {
                let difference = back - pressure;
                let out = pressure + difference * reed_reflection(difference);
                let (returned, sound) = bore.next(out, hertz, decay, bell);
                back = returned;
                sound
            })
            .collect()
    }

    /// The level of `hertz` in `piece`, as an amplitude, by one bin under a Hann window.
    fn level(piece: &[f32], hertz: f64) -> f64 {
        let (mut re, mut im, mut weight) = (0.0, 0.0, 0.0);
        let n = piece.len() as f64;
        for (k, &sample) in piece.iter().enumerate() {
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * k as f64 / n).cos();
            let w = std::f64::consts::TAU * hertz * k as f64 / f64::from(RATE);
            re += window * f64::from(sample) * w.cos();
            im += window * f64::from(sample) * w.sin();
            weight += window;
        }
        2.0 * (re * re + im * im).sqrt() / weight
    }

    fn peak(piece: &[f32], near: f64) -> f64 {
        let mut best = near;
        for step in [2.0, 0.2, 0.02] {
            let centre = best;
            best = (-30..=30)
                .map(|s| centre * 2f64.powf(f64::from(s) * step / 1200.0))
                .max_by(|a, b| level(piece, *a).total_cmp(&level(piece, *b)))
                .unwrap();
        }
        best
    }

    #[test]
    fn a_reed_on_a_closed_bore_speaks_at_the_note_with_odd_harmonics() {
        for hertz in [110.0f32, 220.0, 440.0] {
            let sound = blown(Mouth::Closed, hertz, 0.7, 0.3, 1500.0, 48_000);
            let piece = &sound[24_000..];
            let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(loud > 0.05, "{hertz} Hz: it does not speak, {loud}");
            let heard = peak(piece, f64::from(hertz));
            let cents = 1200.0 * (heard / f64::from(hertz)).log2();
            assert!(cents.abs() < 15.0, "{hertz} Hz: {cents} cents out");
            // Odd harmonics over even, as a clarinet's.
            let odd = level(piece, 3.0 * heard);
            let even = level(piece, 2.0 * heard);
            assert!(odd > 4.0 * even, "{hertz} Hz: third {odd}, second {even}");
        }
    }

    #[test]
    fn a_bore_left_alone_rings_down_in_its_decay() {
        let mut bore = Bore::new(20.0, RATE, Mouth::Closed);
        let mut back = 0.0f32;
        let sound: Vec<f32> = (0..96_000)
            .map(|n| {
                // A pulse in, then the reed shut and reflecting all: the bore alone.
                let x = if n < 10 { 0.5 } else { back };
                let (returned, sound) = bore.next(x, 220.0, 0.5, 20_000.0);
                back = returned;
                sound
            })
            .collect();
        let at = |from: usize| level(&sound[from..from + 9600], 220.0);
        let fall = 20.0 * (at(4800) / at(4800 + 24_000)).log10();
        assert!((fall - 60.0).abs() < 3.0, "{fall} dB in half a second of a decay of half a second");
    }

    #[test]
    fn blown_too_softly_it_is_silent_and_what_comes_in_as_no_number_is_nothing() {
        let sound = blown(Mouth::Closed, 220.0, 0.2, 0.3, 1500.0, 24_000);
        let loud = sound[12_000..].iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(loud < 0.01, "{loud}");
        let mut bore = Bore::new(20.0, RATE, Mouth::Open);
        let (back, sound) = bore.next(f32::NAN, f32::NAN, f32::NAN, f32::NAN);
        assert!(back.is_finite() && sound.is_finite());
        assert_eq!(reed_reflection(0.0), 0.7);
        assert_eq!((reed_reflection(-5.0), reed_reflection(5.0)), (1.0, -0.8));
        assert_eq!(jet(2.0), 1.0);
        assert_eq!(jet(0.5), -0.375);
    }
}
