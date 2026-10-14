//! An envelope of attack, decay, sustain, and release.

/// What an envelope does once its decay has run its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Goes on towards the sustain level, held there until it is closed.
    Gated,
    /// Releases, whether it is closed or not: attack, decay, and release, whatever the gate does.
    OneShot,
    /// Attacks again, from where it is, until it is closed.
    Looping,
}

/// The curves of the stages, each given by its level halfway through, as a share of the stage's
/// height: 0.5 is a straight line; nearer 1, a stage that stays high and falls late (or, for the
/// attack, rises early); nearer 0, one that falls early (or rises late). Each is held from 1e-40
/// to 1 - 1e-15, k to about -184 and 69: Serum's sharpest decay falls 60 dB in 4% of its time,
/// its halfway level 1e-39.
///
/// The attack is always timed. The decay and release are timed where they have a curve, and
/// otherwise exponential, their times each a fall of 60 dB (Rory, 30 September 2026).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curves {
    pub attack: f64,
    pub decay: Option<f64>,
    pub release: Option<f64>,
}

impl Curves {
    /// A straight attack, and an exponential decay and release: the envelope as it was first made.
    pub const EXPONENTIAL: Self = Self {
        attack: 0.5,
        decay: None,
        release: None,
    };
}

/// A timed stage's curve: its progress p from 0 to 1 over the fraction x of its time is
/// (e^(k x) - 1) / (e^k - 1), a straight line where k is 0.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Curve {
    k: f64,
}

impl Curve {
    /// Below this, k is taken as 0: p - x is near k x (x - 1) / 2, so the curve then differs
    /// from a straight line by less than 2e-7, finer than a level's 32 bits resolve.
    const STRAIGHT: f64 = 1e-6;

    /// A rising stage whose level halfway through is `halfway` of its height. At x = 1/2,
    /// p = 1 / (e^(k/2) + 1), so k = 2 ln((1 - h) / h).
    fn rising(halfway: f64) -> Self {
        let h = Self::held(halfway);
        Self {
            k: 2.0 * libm::log((1.0 - h) / h),
        }
    }

    /// A falling stage, whose level halfway through is `halfway` of its height: what is left is
    /// 1 - p, so k = 2 ln(h / (1 - h)).
    fn falling(halfway: f64) -> Self {
        let h = Self::held(halfway);
        Self {
            k: 2.0 * libm::log(h / (1.0 - h)),
        }
    }

    fn held(halfway: f64) -> f64 {
        if halfway.is_nan() {
            0.5
        } else {
            halfway.clamp(1e-40, 1.0 - 1e-15)
        }
    }

    fn straight(self) -> bool {
        self.k.abs() < Self::STRAIGHT
    }
}

/// The shape of an envelope at one sample rate: what each stage does to the level each sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// How many samples the attack lasts from nothing.
    attack_samples: u32,
    attack: Curve,
    /// What the decay multiplies the distance to the sustain level by, while exponential.
    decay: f32,
    /// The decay's curve, where it is timed.
    decay_curve: Option<Curve>,
    sustain: f32,
    /// What the release multiplies the level by, while exponential.
    release: f32,
    /// The release's curve, where it is timed.
    release_curve: Option<Curve>,
    release_samples: u32,
    /// How many samples the decay lasts, where the mode or its curve ends it.
    decay_samples: u32,
    /// The decay's and release's times in samples, not rounded, for a timed stage that lasts
    /// its share of a fall from full.
    decay_length: f64,
    release_length: f64,
    /// Whether the timed decay and release each last their share of a fall from full: the
    /// decay, its time times the height from where it begins to the sustain level; the
    /// release, its time times the level it begins from.
    decay_from_full: bool,
    release_from_full: bool,
    /// How many samples the level is held at full between the attack and the decay.
    hold_samples: u32,
    mode: Mode,
}

impl Shape {
    /// `attack` is the seconds to rise from nothing to full, in a straight line; `decay` the
    /// seconds to fall 60 dB of the way from full to the `sustain` level; `release` the seconds
    /// to fall 60 dB from wherever the level is. No stage is shorter than one sample.
    pub fn new(attack: f64, decay: f64, sustain: f32, release: f64, sample_rate: f64) -> Self {
        // A fall of 60 dB is a factor of a thousand, spread evenly over the samples of the time.
        let falling = |seconds: f64| {
            let samples = (seconds * sample_rate).max(1.0);
            libm::exp(-libm::log(1000.0) / samples) as f32
        };
        let samples = |seconds: f64| libm::round((seconds * sample_rate).max(1.0)) as u32;
        Self {
            attack_samples: samples(attack),
            attack: Curve::rising(0.5),
            decay: falling(decay),
            decay_curve: None,
            sustain,
            release: falling(release),
            release_curve: None,
            release_samples: samples(release),
            decay_samples: samples(decay),
            decay_length: (decay * sample_rate).max(0.0),
            release_length: (release * sample_rate).max(0.0),
            decay_from_full: false,
            release_from_full: false,
            hold_samples: 0,
            mode: Mode::Gated,
        }
    }

    /// The same shape holding full for so many seconds between the attack and the decay.
    pub fn with_hold(self, seconds: f64, sample_rate: f64) -> Self {
        Self { hold_samples: libm::round((seconds * sample_rate).max(0.0)) as u32, ..self }
    }

    /// The same shape with its timed decay, its timed release, or both lasting their share of a
    /// fall from full, as an analog envelope's stages do, whose times are set for a full swing
    /// and whose rate holds whatever the height: a release from half the level lasts half its
    /// time. An exponential stage is left as it is.
    pub const fn from_full(self, decay: bool, release: bool) -> Self {
        Self { decay_from_full: decay, release_from_full: release, ..self }
    }

    /// The samples a timed stage of `length` samples lasts from full, for a fall of `height`,
    /// held from 0 to 1; never fewer than one.
    fn share_of(length: f64, height: f32) -> u32 {
        let height = if height.is_nan() { 0.0 } else { f64::from(height).clamp(0.0, 1.0) };
        libm::round((length * height).max(1.0)) as u32
    }

    /// The same shape in another mode.
    pub const fn with_mode(self, mode: Mode) -> Self {
        Self { mode, ..self }
    }

    /// The same shape with other curves. A timed decay or release lasts exactly its time, and a
    /// timed release ends with the level at nothing.
    pub fn with_curves(self, curves: Curves) -> Self {
        Self {
            attack: Curve::rising(curves.attack),
            decay_curve: curves.decay.map(Curve::falling),
            release_curve: curves.release.map(Curve::falling),
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Rest,
    Attack,
    /// Held at full for the hold's samples.
    Hold,
    /// Falling towards the sustain level, which it nears for as long as it is left to.
    Decay,
    Release,
}

/// Below this a release is over: 80 dB down.
const SILENT: f32 = 1e-4;

/// A timed stage under way: its time and curve, taken when it began, so that a time that moves
/// while it runs cannot make the level jump.
#[derive(Clone, Copy, Debug)]
struct Run {
    /// The level the stage began from.
    from: f32,
    /// The progress p itself where the curve is straight, and otherwise e^(k x).
    at: f64,
    /// What `at` gains each sample: added where straight, and otherwise multiplied.
    step: f64,
    /// e^k - 1, or 0 where the curve is straight.
    span: f64,
    /// Samples left.
    left: u32,
}

impl Run {
    /// A stage of `samples` samples on `curve`, begun at the progress `begun`: for the attack,
    /// the level it rises from, so that an attack begun again goes on along its curve.
    fn new(from: f32, curve: Curve, samples: u32, begun: f64) -> Self {
        let whole = f64::from(samples.max(1));
        let (at, step, span, gone) = if curve.straight() {
            (begun, 1.0 / whole, 0.0, begun)
        } else {
            let span = libm::expm1(curve.k);
            let at = 1.0 + begun * span;
            (
                at,
                libm::exp(curve.k / whole),
                span,
                libm::log(at) / curve.k,
            )
        };
        Self {
            from,
            at,
            step,
            span,
            left: libm::round((1.0 - gone) * whole).max(1.0) as u32,
        }
    }

    /// The progress at the next sample, 1 at the stage's last.
    fn advance(&mut self) -> f64 {
        self.left -= 1;
        if self.left == 0 {
            return 1.0;
        }
        if self.span == 0.0 {
            self.at += self.step;
            self.at.min(1.0)
        } else {
            self.at *= self.step;
            ((self.at - 1.0) / self.span).clamp(0.0, 1.0)
        }
    }

    /// The level at the progress `p`, from where the stage began towards `to`.
    fn level(&self, to: f32, p: f64) -> f32 {
        (f64::from(self.from) + (f64::from(to) - f64::from(self.from)) * p) as f32
    }
}

/// An envelope. Its level runs from 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    level: f32,
    stage: Stage,
    /// Samples into the decay.
    decayed: u32,
    /// The timed stage under way, or none where the stage has only just begun or is exponential.
    run: Option<Run>,
    /// Whether it came to rest at the sample just given.
    ended: bool,
}

impl Default for Envelope {
    fn default() -> Self {
        Self::new()
    }
}

impl Envelope {
    pub const fn new() -> Self {
        Self {
            level: 0.0,
            stage: Stage::Rest,
            decayed: 0,
            run: None,
            ended: false,
        }
    }

    /// Whether the release came to its end, and the envelope to rest, at the sample just given.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Begins the attack, from whatever the level is.
    pub fn open(&mut self) {
        self.begin(Stage::Attack);
    }

    /// Begins the release, unless the envelope is at rest.
    pub fn close(&mut self) {
        if self.stage != Stage::Rest {
            self.begin(Stage::Release);
        }
    }

    /// Whether the envelope has run its course, or has yet to begin.
    pub fn at_rest(&self) -> bool {
        self.stage == Stage::Rest
    }

    fn begin(&mut self, stage: Stage) {
        self.stage = stage;
        self.run = None;
        self.decayed = 0;
    }

    /// Whether every sample from the next on would be the level it is now, as long as nothing
    /// else changes: gated, in its decay, a timed run over or none under way, at a level the
    /// decay's next step leaves exactly where it is, its sustain.
    pub fn holding(&self, shape: &Shape) -> bool {
        self.stage == Stage::Decay
            && shape.mode == Mode::Gated
            && self.decayed >= 1
            && self.run.is_none_or(|run| run.left == 0)
            && (shape.sustain + (self.level - shape.sustain) * shape.decay).to_bits() == self.level.to_bits()
    }

    /// Moves on by so many samples of holding ([`Envelope::holding`]), the same as so many calls
    /// of [`Envelope::next`] would.
    pub fn hold(&mut self, samples: u32) {
        self.decayed = self.decayed.saturating_add(samples);
        self.ended = false;
    }

    /// The level at the next sample.
    pub fn next(&mut self, shape: &Shape) -> f32 {
        self.ended = false;
        match self.stage {
            Stage::Rest => {}
            Stage::Attack => {
                let level = self.level.clamp(0.0, 1.0);
                let run = self.run.get_or_insert_with(|| {
                    Run::new(0.0, shape.attack, shape.attack_samples, f64::from(level))
                });
                let p = run.advance();
                self.level = run.level(1.0, p);
                if p >= 1.0 {
                    self.level = 1.0;
                    self.begin(if shape.hold_samples > 0 { Stage::Hold } else { Stage::Decay });
                }
            }
            Stage::Hold => {
                self.level = 1.0;
                self.decayed = self.decayed.saturating_add(1);
                if self.decayed >= shape.hold_samples {
                    self.begin(Stage::Decay);
                }
            }
            Stage::Decay => {
                self.decayed = self.decayed.saturating_add(1);
                let ends = match (self.run, shape.decay_curve) {
                    // Timed, it reaches the sustain level at its last sample; the sustain may
                    // move while it runs, and the level follows it there.
                    (Some(mut run), _) if run.left > 0 => {
                        let p = run.advance();
                        self.level = run.level(shape.sustain, p);
                        self.run = Some(run);
                        run.left == 0
                    }
                    (None, Some(curve)) if self.decayed == 1 => {
                        let samples = if shape.decay_from_full {
                            Shape::share_of(shape.decay_length, self.level - shape.sustain)
                        } else {
                            shape.decay_samples
                        };
                        let mut run = Run::new(self.level, curve, samples, 0.0);
                        let p = run.advance();
                        self.level = run.level(shape.sustain, p);
                        self.run = Some(run);
                        run.left == 0
                    }
                    // Exponential, or timed and over: it nears the sustain level, so that a
                    // sustain moved afterwards is gone to smoothly.
                    _ => {
                        self.level = shape.sustain + (self.level - shape.sustain) * shape.decay;
                        self.run.is_none() && self.decayed >= shape.decay_samples
                    }
                };
                if ends {
                    match shape.mode {
                        Mode::Gated => {}
                        Mode::OneShot => self.begin(Stage::Release),
                        Mode::Looping => self.begin(Stage::Attack),
                    }
                }
            }
            Stage::Release => match (self.run, shape.release_curve) {
                (Some(mut run), _) => {
                    let p = run.advance();
                    self.level = run.level(0.0, p);
                    self.run = Some(run);
                    if run.left == 0 {
                        self.rest();
                    }
                }
                (None, Some(curve)) => {
                    let samples = if shape.release_from_full {
                        Shape::share_of(shape.release_length, self.level)
                    } else {
                        shape.release_samples
                    };
                    let mut run = Run::new(self.level, curve, samples, 0.0);
                    let p = run.advance();
                    self.level = run.level(0.0, p);
                    self.run = Some(run);
                    if run.left == 0 {
                        self.rest();
                    }
                }
                (None, None) => {
                    self.level *= shape.release;
                    if self.level < SILENT {
                        self.rest();
                    }
                }
            },
        }
        self.level
    }

    fn rest(&mut self) {
        self.level = 0.0;
        self.begin(Stage::Rest);
        self.ended = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 1000.0;

    fn levels(envelope: &mut Envelope, shape: &Shape, samples: usize) -> Vec<f32> {
        (0..samples).map(|_| envelope.next(shape)).collect()
    }

    fn timed(attack: f64, decay: f64, release: f64) -> Curves {
        Curves {
            attack,
            decay: Some(decay),
            release: Some(release),
        }
    }

    /// The gain of `db` decibels.
    fn gain(db: f64) -> f64 {
        libm::pow(10.0, db / 20.0)
    }

    #[test]
    fn it_rests_until_it_is_opened() {
        let shape = Shape::new(0.01, 0.1, 0.5, 0.1, RATE);
        let mut envelope = Envelope::new();
        assert!(
            levels(&mut envelope, &shape, 10)
                .iter()
                .all(|&level| level == 0.0)
        );
        assert!(envelope.at_rest());
    }

    #[test]
    fn the_attack_is_a_straight_line_of_the_length_asked_for() {
        let shape = Shape::new(0.01, 0.1, 0.5, 0.1, RATE);
        let mut envelope = Envelope::new();
        envelope.open();
        let attack = levels(&mut envelope, &shape, 10);
        for (sample, level) in attack.iter().enumerate() {
            assert!((level - (sample + 1) as f32 / 10.0).abs() < 1e-6);
        }
        assert_eq!(attack[9], 1.0);
    }

    #[test]
    fn the_decay_falls_60_db_of_the_way_to_the_sustain_level_in_its_time() {
        let shape = Shape::new(0.0, 0.1, 0.5, 0.1, RATE);
        let mut envelope = Envelope::new();
        envelope.open();
        let held = levels(&mut envelope, &shape, 101);
        assert_eq!(held[0], 1.0);
        let left = (held[100] - 0.5) / 0.5;
        assert!((left - 0.001).abs() < 1e-5, "{left} of the way is left");
    }

    #[test]
    fn the_release_ends_at_rest() {
        let shape = Shape::new(0.0, 0.1, 0.5, 0.1, RATE);
        let mut envelope = Envelope::new();
        envelope.open();
        levels(&mut envelope, &shape, 50);
        envelope.close();
        let released = levels(&mut envelope, &shape, 200);
        assert!(released.windows(2).all(|pair| pair[1] <= pair[0]));
        assert_eq!(released[199], 0.0);
        assert!(envelope.at_rest());
    }

    #[test]
    fn opened_again_it_rises_from_where_it_is() {
        let shape = Shape::new(0.01, 0.1, 0.5, 0.1, RATE);
        let mut envelope = Envelope::new();
        envelope.open();
        levels(&mut envelope, &shape, 60);
        let before = envelope.next(&shape);
        envelope.open();
        let after = envelope.next(&shape);
        assert!((after - (before + 0.1)).abs() < 1e-6);
    }

    #[test]
    fn a_timed_release_ends_at_nothing_on_its_last_sample() {
        let shape = Shape::new(0.0, 0.01, 0.5, 0.1, RATE).with_curves(timed(0.5, 0.5, 0.5));
        let mut envelope = Envelope::new();
        envelope.open();
        levels(&mut envelope, &shape, 50);
        envelope.close();
        let released = levels(&mut envelope, &shape, 100);
        assert!(released[98] > 0.0);
        assert_eq!(released[99], 0.0);
        assert!(envelope.ended());
        assert!(envelope.at_rest());
    }

    #[test]
    fn a_timed_release_halfway_at_a_half_is_a_straight_line() {
        let shape = Shape::new(0.0, 0.01, 0.5, 0.1, RATE).with_curves(timed(0.5, 0.5, 0.5));
        let mut envelope = Envelope::new();
        envelope.open();
        levels(&mut envelope, &shape, 50);
        envelope.close();
        let released = levels(&mut envelope, &shape, 100);
        for (sample, level) in released.iter().enumerate() {
            let straight = 0.5 * (1.0 - (sample + 1) as f32 / 100.0);
            assert!((level - straight).abs() < 1e-6, "{level} at {sample}");
        }
    }

    #[test]
    fn a_timed_stage_is_at_its_halfway_level_halfway_through() {
        for db in [-40.0, -12.0, -3.0, -0.5] {
            let h = gain(db);
            let shape = Shape::new(0.1, 0.1, 0.25, 0.1, RATE).with_curves(timed(h, h, h));
            let mut envelope = Envelope::new();
            envelope.open();
            let rising = levels(&mut envelope, &shape, 100);
            assert!(
                (f64::from(rising[49]) - h).abs() < 1e-4,
                "attack at {db} dB"
            );
            let falling = levels(&mut envelope, &shape, 100);
            let left = (f64::from(falling[49]) - 0.25) / 0.75;
            assert!((left - h).abs() < 1e-4, "decay at {db} dB: {left}");
            assert_eq!(falling[99], 0.25);
            envelope.close();
            let released = levels(&mut envelope, &shape, 100);
            let left = f64::from(released[49]) / 0.25;
            assert!((left - h).abs() < 1e-4, "release at {db} dB: {left}");
        }
    }

    #[test]
    fn a_release_halfway_near_0_db_holds_high_until_near_its_end() {
        let shape = Shape::new(0.0, 0.01, 1.0, 1.0, RATE).with_curves(timed(0.5, 0.5, gain(-0.01)));
        let mut envelope = Envelope::new();
        envelope.open();
        levels(&mut envelope, &shape, 20);
        envelope.close();
        let released = levels(&mut envelope, &shape, 1000);
        // With k = 2 ln(h / (1 - h)) = 13.5, what is left at x is near 1 - e^(-k (1 - x)): four
        // fifths of the way through, 0.93.
        assert!(released[799] > 0.9, "{}", released[799]);
        assert_eq!(released[999], 0.0);
    }

    #[test]
    fn a_timed_decay_reaches_the_sustain_level_on_its_last_sample_and_one_shot_releases() {
        let shape = Shape::new(0.0, 0.05, 0.5, 0.05, RATE)
            .with_curves(timed(0.5, gain(-20.0), 0.5))
            .with_mode(Mode::OneShot);
        let mut envelope = Envelope::new();
        envelope.open();
        let played = levels(&mut envelope, &shape, 101);
        assert_eq!(played[0], 1.0);
        assert_eq!(played[50], 0.5);
        assert!(played[51] < 0.5);
        assert_eq!(played[100], 0.0);
        assert!(envelope.at_rest());
    }

    #[test]
    fn a_timed_attack_begun_again_goes_on_along_its_curve() {
        let shape = Shape::new(0.1, 0.1, 0.5, 0.1, RATE).with_curves(timed(gain(-15.0), 0.5, 0.5));
        let mut alone = Envelope::new();
        alone.open();
        let whole = levels(&mut alone, &shape, 100);
        let mut again = Envelope::new();
        again.open();
        levels(&mut again, &shape, 40);
        again.open();
        let rest = levels(&mut again, &shape, 60);
        for (sample, level) in rest.iter().enumerate() {
            assert!(
                (level - whole[40 + sample]).abs() < 1e-3,
                "{level} at {sample}"
            );
        }
        assert_eq!(rest[59], 1.0);
    }

    #[test]
    fn a_release_from_full_lasts_its_share_of_its_time() {
        // A release of 0.1 s from full, from 0.5 lasts 50 samples, from 0.25 25, and from full
        // all 100; a decay of 0.1 s from full to 0.6 lasts 40.
        for (sustain, samples) in [(1.0, 100), (0.5, 50), (0.25, 25)] {
            let shape = Shape::new(0.0, 0.01, sustain, 0.1, RATE)
                .with_curves(timed(0.5, 0.5, 0.5))
                .from_full(false, true);
            let mut envelope = Envelope::new();
            envelope.open();
            levels(&mut envelope, &shape, 30);
            envelope.close();
            let released = levels(&mut envelope, &shape, samples);
            assert!(released[samples - 2] > 0.0, "{sustain}");
            assert_eq!(released[samples - 1], 0.0, "{sustain}");
            assert!(envelope.at_rest());
        }
        let shape = Shape::new(0.0, 0.1, 0.6, 0.1, RATE)
            .with_curves(timed(0.5, 0.5, 0.5))
            .from_full(true, false);
        let mut envelope = Envelope::new();
        envelope.open();
        let played = levels(&mut envelope, &shape, 42);
        assert!(played[39] > 0.6);
        assert_eq!(played[40], 0.6);
    }

    #[test]
    fn a_timed_release_keeps_the_time_it_began_with() {
        let short = Shape::new(0.0, 0.01, 1.0, 0.1, RATE).with_curves(timed(0.5, 0.5, 0.5));
        let long = Shape::new(0.0, 0.01, 1.0, 5.0, RATE).with_curves(timed(0.5, 0.5, 0.5));
        let mut envelope = Envelope::new();
        envelope.open();
        levels(&mut envelope, &short, 20);
        envelope.close();
        levels(&mut envelope, &short, 50);
        let rest = levels(&mut envelope, &long, 50);
        assert!((rest[0] - 0.49).abs() < 1e-6, "{}", rest[0]);
        assert_eq!(rest[49], 0.0);
        assert!(envelope.at_rest());
    }
}
