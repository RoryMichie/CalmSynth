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

/// The shape of an envelope at one sample rate: what each stage does to the level each sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// What the attack adds.
    rise: f32,
    /// What the decay multiplies the distance to the sustain level by.
    decay: f32,
    sustain: f32,
    /// What the release multiplies the level by.
    release: f32,
    /// How many samples the decay lasts, where the mode ends it.
    decay_samples: u32,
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
        Self {
            rise: (1.0 / (attack * sample_rate).max(1.0)) as f32,
            decay: falling(decay),
            sustain,
            release: falling(release),
            decay_samples: libm::round((decay * sample_rate).max(1.0)) as u32,
            mode: Mode::Gated,
        }
    }

    /// The same shape in another mode.
    pub const fn with_mode(self, mode: Mode) -> Self {
        Self { mode, ..self }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Rest,
    Attack,
    /// Falling towards the sustain level, which it nears for as long as it is left to.
    Decay,
    Release,
}

/// Below this a release is over: 80 dB down.
const SILENT: f32 = 1e-4;

/// An envelope. Its level runs from 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    level: f32,
    stage: Stage,
    /// Samples into the decay.
    decayed: u32,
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
            ended: false,
        }
    }

    /// Whether the release came to its end, and the envelope to rest, at the sample just given.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Begins the attack, from whatever the level is.
    pub fn open(&mut self) {
        self.stage = Stage::Attack;
    }

    /// Begins the release, unless the envelope is at rest.
    pub fn close(&mut self) {
        if self.stage != Stage::Rest {
            self.stage = Stage::Release;
        }
    }

    /// Whether the envelope has run its course, or has yet to begin.
    pub fn at_rest(&self) -> bool {
        self.stage == Stage::Rest
    }

    /// The level at the next sample.
    pub fn next(&mut self, shape: &Shape) -> f32 {
        self.ended = false;
        match self.stage {
            Stage::Rest => {}
            Stage::Attack => {
                self.level += shape.rise;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                    self.decayed = 0;
                }
            }
            Stage::Decay => {
                self.level = shape.sustain + (self.level - shape.sustain) * shape.decay;
                self.decayed = self.decayed.saturating_add(1);
                if self.decayed >= shape.decay_samples {
                    match shape.mode {
                        Mode::Gated => {}
                        Mode::OneShot => self.stage = Stage::Release,
                        Mode::Looping => self.stage = Stage::Attack,
                    }
                }
            }
            Stage::Release => {
                self.level *= shape.release;
                if self.level < SILENT {
                    self.level = 0.0;
                    self.stage = Stage::Rest;
                    self.ended = true;
                }
            }
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 1000.0;

    fn levels(envelope: &mut Envelope, shape: &Shape, samples: usize) -> Vec<f32> {
        (0..samples).map(|_| envelope.next(shape)).collect()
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
}
