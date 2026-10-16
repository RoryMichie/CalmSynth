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
//! late (docs/engine/graph.md, section 3.2): the line is a sample shorter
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
    /// Where the delay leapt from, the samples the leap is faded over, and those left: what
    /// comes back is read at both delays and faded from the old to the new, where the pitch leaps
    /// rather than glides. A fade of 0 leaps.
    leapt_from: f32,
    fade: u32,
    fading: u32,
    /// Whether nothing has been heard since the bore was made or silenced, so that its first
    /// tuning is not a leap.
    fresh: bool,
}

/// A delay moving by more than this in one sample has leapt: a glide or a vibrato moves it by a
/// small part of a sample.
const LEAP: f32 = 1.0;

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
            leapt_from: 2.0,
            fade: 0,
            fading: 0,
            fresh: true,
        }
    }

    /// Fades a leap of the pitch over so many samples, rather than reading the line at once
    /// where the new note has it, which in a loop with a reed is a click: the wave coming back
    /// steps from where it was a trip ago to where it was a longer or a shorter trip ago.
    pub fn fade_leaps_over(&mut self, samples: u32) {
        self.fade = samples;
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
        self.leapt_from = other.leapt_from;
        self.fade = other.fade;
        self.fading = other.fading;
        self.fresh = other.fresh;
    }

    /// Silence, as when it was made.
    pub fn clear(&mut self) {
        self.line.clear();
        self.filtered = 0.0;
        self.fading = 0;
        self.fresh = true;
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
        let delay = (trip - 1.0 - phase_delay(b, w)).max(2.0) as f32;
        if self.fade > 0 && !self.fresh && (delay - self.delay).abs() > LEAP {
            self.leapt_from = self.delay;
            self.fading = self.fade;
        }
        self.fresh = false;
        self.delay = delay;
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
        let mut arrived = self.line.read(self.delay - 1.0);
        if self.fading > 0 {
            let old = self.fading as f32 / self.fade as f32;
            arrived += (self.line.read(self.leapt_from - 1.0) - arrived) * old;
            self.fading -= 1;
        }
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

/// How steeply the kit's jet switches sides: the slope of [`jet_switch`] where the jet rests on
/// the edge.
pub const JET_GAIN: f32 = 3.0;

/// What a jet of air gives the bore for how far it is displaced from the edge, as a flute
/// maker's measurements have it (Fletcher; Verge): all of it to one side or the other, the
/// hyperbolic tangent of the displacement, so a jet that rests off the edge spends longer on one
/// side than the other and gives the even harmonics, where one resting on the edge gives the
/// odd ones alone.
#[inline]
pub fn jet_switch(displaced: f32) -> f32 {
    let displaced = if displaced.is_finite() { displaced } else { 0.0 };
    libm::tanhf(JET_GAIN * displaced)
}

/// The corner of the high pass on what returns to a jet on a bore closed at the mouth, in
/// multiples of the note: a stopped pipe takes no steady flow (`jet_tuning`).
pub const STOPPED_BLOCK: f32 = 0.25;

/// How a jet and a bore are tuned together so that they speak at the note.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JetTuning {
    /// The bore's trip over the note's period.
    pub stretch: f32,
    /// The pole of the jet's low pass, c / (1 - pole z^-1) with c = 1 - pole.
    pub pole: f32,
    /// What the low pass delays the note by, in samples, which comes off the jet's travel.
    pub lag: f32,
    /// What the high pass on what returns leads the note by, in samples: in the bore's trip, and
    /// for a jet on a part of modes, which has no trip, added to its travel.
    pub lead: f32,
}

/// Tunes a jet's loop. The loop is the bore's trip, D samples, with all that turns the wave on
/// the way, H in all, and at the mouth half of what returns reflected and half bending the jet,
/// which answers after its travel with a gain g. Open at the mouth, the wave is turned over
/// there as at the bell, and the loop speaks where
///
/// ```text
/// H e^(-jwD) (1/2 - g e^(-j theta)) = 1,    theta = tau * share
/// ```
///
/// The size says what g the jet settles at, whatever its curve, g = cos(theta) / 2 +
/// sqrt(cos^2(theta) / 4 - 1/4 + 1/H^2), and the angle then says how long the trip must be for
/// the note: D = P (1 + phi / tau), phi the angle of 1/2 - g e^(-j theta). A travel of half the
/// period has phi at 0 and the bore at the note's own length; a shorter travel wants a longer
/// bore.
///
/// Closed at the mouth, the jet sits at the open end of a stopped pipe: what returns comes back
/// not turned over, the far end being closed, which the kit gives by turning it over at the
/// mouth, so the loop has one turn in it, -H e^(-jwD) (1/2 - g e^(-j theta)) = 1, and speaks
/// where D = P (1/2 + phi / tau): the trip half the period, the odd harmonics alone. H is the
/// loss of the one trip either way. A stopped pipe takes no steady flow, and in the loop the
/// flow a jet resting off the edge gives comes back to it not turned over and bends it further,
/// which far below the note nothing turns: the kit's high pass on what returns is at a quarter
/// of the note there (`STOPPED_BLOCK`), where its lead is part of the tuning as any high pass's.
///
/// `share` is the jet's travel, low pass and all, as a share of the period; `cutoff` the low
/// pass, in multiples of the note; `decay` and `bell` the bore's; `block_pole` the pole of the
/// high pass on what returns; `mouth` the bore's mouth.
#[allow(clippy::too_many_arguments)]
pub fn jet_tuning(
    hertz: f32,
    rate: f32,
    share: f32,
    cutoff: f32,
    decay: f32,
    bell: f32,
    block_pole: f32,
    mouth: Mouth,
) -> JetTuning {
    use std::f64::consts::TAU;
    let finite = |x: f32, otherwise: f64| if x.is_finite() { f64::from(x) } else { otherwise };
    let rate = f64::from(rate);
    let hertz = finite(hertz, 440.0).clamp(1.0, 0.45 * rate);
    let period = rate / hertz;
    let w = TAU / period;
    let (sin, cos) = (libm::sin(w), libm::cos(w));
    // A one-pole low pass's size and angle at the note.
    let low_pass = |pole: f64| {
        let (re, im) = (1.0 - pole * cos, pole * sin);
        ((1.0 - pole) / libm::sqrt(re * re + im * im), -libm::atan2(im, re))
    };
    let bell = finite(bell, 1500.0).clamp(20.0, 0.45 * rate);
    let (bell_size, _) = low_pass(libm::exp(-TAU * bell / rate));
    // The high pass on what returns: (1 - z^-1) / (1 - p z^-1), which leads.
    let p = f64::from(block_pole);
    let (block_re, block_im) = (1.0 - p * cos, p * sin);
    let block_size =
        libm::sqrt((1.0 - cos) * (1.0 - cos) + sin * sin) / libm::sqrt(block_re * block_re + block_im * block_im);
    let block_lead = libm::atan2(sin, 1.0 - cos) - libm::atan2(block_im, block_re);
    // The trip at the note: the whole period with the mouth open, half of it closed.
    let half = match mouth {
        Mouth::Open => 1.0,
        Mouth::Closed => 0.5,
    };
    let decay = finite(decay, 1000.0).clamp(0.001, 1000.0);
    let loss = libm::pow(10.0, -3.0 * half * period / (rate * decay)).min(0.99999);
    let h = (loss * bell_size * block_size).clamp(0.05, 0.99999);
    let theta = TAU * finite(share, 0.5).clamp(0.05, 1.0);
    let (c, s) = (libm::cos(theta), libm::sin(theta));
    let g = 0.5 * c + libm::sqrt(0.25 * c * c - 0.25 + 1.0 / (h * h));
    let phi = libm::atan2(g * s, 0.5 - g * c);
    let trip = period * (half + phi / TAU) + block_lead / w;
    let cutoff = finite(cutoff, 64.0).clamp(0.25, 64.0) * hertz;
    let pole = libm::exp(-TAU * cutoff.min(0.45 * rate) / rate);
    let (_, angle) = low_pass(pole);
    JetTuning {
        stretch: (trip / (half * period)).clamp(0.5, 2.0) as f32,
        pole: pole as f32,
        lag: (-angle / w) as f32,
        lead: (block_lead / w) as f32,
    }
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

    /// A jet on a bore, as the instrument kit runs them: the travel a share of the period less
    /// the low pass's lag, the bore stretched as the tuning says, the bore a sample late; on a
    /// closed bore what returns turned over and high passed at [`STOPPED_BLOCK`] of the note.
    fn jetted(mouth: Mouth, hertz: f32, share: f32, offset: f32, cutoff: f32, samples: usize) -> Vec<f32> {
        let stopped = mouth == Mouth::Closed;
        let corner = if stopped { STOPPED_BLOCK * hertz } else { 10.0 };
        let pole = (-std::f32::consts::TAU * corner / RATE).exp();
        let tuning = jet_tuning(hertz, RATE, share, cutoff, 0.3, 3000.0, pole, mouth);
        let mut bore = Bore::new(20.0, RATE, mouth);
        let mut line = Line::new(Bore::longest(20.0, RATE));
        let (mut back, mut block, mut filtered) = (0.0f32, (0.0f32, 0.0f32), 0.0f32);
        (0..samples)
            .map(|n| {
                let on = (n as f32 / (0.015 * RATE)).min(1.0);
                let heard = if stopped { -back } else { back };
                let temp = -heard - block.0 + pole * block.1;
                block = (-heard, temp);
                let travel = share * RATE / hertz - tuning.lag;
                let arrived = line.read((travel - 1.0).max(1.0));
                line.push(-0.5 * temp);
                filtered = (1.0 - tuning.pole) * arrived + tuning.pole * filtered;
                let x = 1.12 * on * jet_switch(filtered + offset) + 0.5 * temp;
                let (returned, sound) = bore.next(x, hertz / tuning.stretch, 0.3, 3000.0);
                back = returned;
                sound
            })
            .collect()
    }

    /// On a bore closed at the mouth, the jet speaks at the note from the first tenth of a
    /// second to the last: with its trip taken as a whole period it spoke 1200 to 1560 cents
    /// flat from C4 up, and turned over but bent by the flow it gives, the top keys cut in and
    /// out five times a second.
    #[test]
    fn a_jet_on_a_closed_bore_speaks_at_the_note_and_holds_it() {
        for hertz in [130.81f32, 261.63, 523.25, 1046.5, 2093.0, 2349.3] {
            for share in [0.45f32, 0.5, 0.55] {
                let sound = jetted(Mouth::Closed, hertz, share, 0.2, 1.0, 48_000);
                for from in (2400..=43_200).step_by(4800) {
                    let piece = &sound[from..from + 4800];
                    let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                    assert!(loud > 0.05, "{hertz} Hz, travel {share}, at {from}: it does not speak, {loud}");
                    let heard = peak(piece, f64::from(hertz));
                    let cents = 1200.0 * (heard / f64::from(hertz)).log2();
                    assert!(cents.abs() < 12.0, "{hertz} Hz, travel {share}, at {from}: {cents} cents out");
                }
            }
        }
    }

    #[test]
    fn a_jet_speaks_at_the_note_whatever_its_travel_and_its_offset_gives_the_even_harmonics() {
        for hertz in [130.81f32, 261.63, 523.25, 1046.5, 2093.0] {
            // The concert flute and the pan flute, as the kit has them, and a shorter travel.
            for (share, offset, cutoff, within) in [(0.5, 0.2, 1.0, 6.0), (0.5, 0.1, 16.0, 15.0), (0.4, 0.2, 1.0, 15.0)]
            {
                let sound = jetted(Mouth::Open, hertz, share, offset, cutoff, 48_000);
                let piece = &sound[24_000..];
                let loud = piece.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                assert!(loud > 0.05, "{hertz} Hz, travel {share}: it does not speak, {loud}");
                let heard = peak(piece, f64::from(hertz));
                let cents = 1200.0 * (heard / f64::from(hertz)).log2();
                assert!(cents.abs() < within, "{hertz} Hz, travel {share}, cutoff {cutoff}: {cents} cents out");
            }
        }
        // Off the edge and low passed, the second harmonic is within 20 dB of the first; on the
        // edge nearly, and not low passed, it is more than 25 dB under it.
        let second = |offset: f32, cutoff: f32| {
            let sound = jetted(Mouth::Open, 261.63, 0.5, offset, cutoff, 48_000);
            let piece = &sound[24_000..];
            let heard = peak(piece, 261.63);
            20.0 * (level(piece, 2.0 * heard) / level(piece, heard)).log10()
        };
        let (concert, pan) = (second(0.2, 1.0), second(0.1, 16.0));
        assert!(concert > -20.0, "a concert flute's second harmonic is {concert} dB");
        assert!(pan < -25.0, "a pan flute's second harmonic is {pan} dB");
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
