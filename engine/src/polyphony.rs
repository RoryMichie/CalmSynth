//! Polyphony and glide: how many notes a patch sounds at once, and, played mono, which key it
//! plays and how its pitch gets there.
//!
//! Rory, 29 September 2026: a patch is poly, with so many voices, or mono, in one of two ways.
//! Mono with glide plays legato: a key pressed while another is held neither retriggers nor
//! starts a note, and the pitch glides to it, as a gentle moving bass wants. Mono retriggering
//! plays each key afresh, at once. Glide is only ever legato. Letting go of the key that is
//! playing goes back to the latest of the keys still held, in the same way.
//!
//! The glide moves only where a chunk begins, by a chunk's worth, so that where it is does not
//! depend on how the host cuts its blocks: a step every 32 samples, two thirds of a millisecond
//! at 48 kHz, which is far finer than a glide can be heard to step.

use calmsynth_dsp::pitch::{frequency_of_key, semitones_from};

use crate::module::CHUNK;

/// How many notes a patch sounds at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polyphony {
    /// So many voices, from 1 to [`crate::module::MOST_VOICES`].
    Poly(usize),
    /// One voice, played legato, gliding.
    MonoGlide,
    /// One voice, each key played afresh.
    MonoRetrigger,
}

impl Polyphony {
    /// How many voices it has.
    pub fn voices(self) -> usize {
        match self {
            Self::Poly(voices) => voices,
            Self::MonoGlide | Self::MonoRetrigger => 1,
        }
    }

    pub fn is_mono(self) -> bool {
        !matches!(self, Self::Poly(_))
    }

    /// How many voices the engine runs for it: a poly patch's own and the spares its taken
    /// notes fade out in, and a mono patch's one.
    pub fn running_voices(self) -> usize {
        match self {
            Self::Poly(voices) => voices + crate::module::SPARE_VOICES,
            Self::MonoGlide | Self::MonoRetrigger => 1,
        }
    }
}

/// How long a note taken from a full patch takes to fade out: 5 ms (Rory, 30 September 2026), so
/// many samples, at least one.
pub fn fade_samples(sample_rate: f64) -> u32 {
    (0.005 * sample_rate).round().max(1.0) as u32
}

/// How loud a fading note is at the sample `done` samples into a fade of `length`: a straight
/// line, from just below full at the first sample to nothing at the last and after.
pub fn fade_gain(done: u32, length: u32) -> f32 {
    if done >= length {
        0.0
    } else {
        (length - done - 1) as f32 / length as f32
    }
}

/// How a glide is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlideBy {
    /// Every glide takes the same time, however far it goes.
    Time,
    /// Every glide moves at the same speed, so an octave takes twice as long as a fifth and a
    /// bit.
    Rate,
}

/// How a mono patch glides. Both measures are kept, so that changing which is used loses
/// neither.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub by: GlideBy,
    /// Seconds a glide takes, measured by time.
    pub time: f64,
    /// Semitones a second a glide moves, measured by rate.
    pub rate: f64,
}

impl Default for Glide {
    fn default() -> Self {
        Self {
            by: GlideBy::Time,
            time: 0.1,
            rate: 24.0,
        }
    }
}

/// The most keys a mono patch keeps track of as held.
const MOST_HELD: usize = 128;

/// What a key pressed or released on a mono patch does to its one voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MonoChange {
    /// A note begins, with no key held before: the voice is sounded afresh.
    Begin { key: u8, velocity: f32 },
    /// Another key plays on a note already sounding: retriggered afresh, or, legato, glided to
    /// with nothing told.
    Move { key: u8, velocity: f32, retrigger: bool },
    /// The last key held came up.
    End,
    /// Nothing that is heard: a key came up that was held but not playing.
    Nothing,
}

/// The keys held on a mono patch, in the order they were pressed, and where its pitch is.
#[derive(Clone, Copy, Debug)]
pub struct Mono {
    held: [u8; MOST_HELD],
    velocities: [f32; MOST_HELD],
    count: usize,
    /// Where the pitch is, where the glide set out from, and where it is going, in semitones
    /// from the A at 440 Hz. It goes in a straight line, so many chunks long, and arrives exactly
    /// on the last, as a sum of so many steps would not.
    pitch: f64,
    from: f64,
    target: f64,
    chunks: u64,
    gone: u64,
    /// The key it plays, or last played.
    key: u8,
}

impl Default for Mono {
    fn default() -> Self {
        Self::new()
    }
}

impl Mono {
    pub const fn new() -> Self {
        Self {
            held: [0; MOST_HELD],
            velocities: [0.0; MOST_HELD],
            count: 0,
            pitch: 0.0,
            from: 0.0,
            target: 0.0,
            chunks: 0,
            gone: 0,
            key: 69,
        }
    }

    fn semitones(key: u8) -> f64 {
        f64::from(key) - 69.0
    }

    /// The frequency the voice plays, in hertz: its key's exactly, unless it is on its way.
    pub fn frequency(&self) -> f64 {
        if self.pitch == self.target {
            frequency_of_key(self.key)
        } else {
            semitones_from(440.0, self.pitch)
        }
    }

    fn jump(&mut self, key: u8) {
        self.key = key;
        self.pitch = Self::semitones(key);
        self.target = self.pitch;
        self.chunks = 0;
    }

    fn glide_to(&mut self, key: u8, glide: &Glide, sample_rate: f64) {
        self.key = key;
        self.target = Self::semitones(key);
        let samples = match glide.by {
            GlideBy::Time => glide.time * sample_rate,
            GlideBy::Rate if glide.rate > 0.0 => {
                (self.target - self.pitch).abs() / glide.rate * sample_rate
            }
            GlideBy::Rate => 0.0,
        };
        if samples < 1.0 || !samples.is_finite() {
            self.pitch = self.target;
            self.chunks = 0;
        } else {
            // Whole chunks, the time rounded up to the next.
            self.chunks = libm::ceil(samples / CHUNK as f64) as u64;
            self.gone = 0;
            self.from = self.pitch;
        }
    }

    /// Moves the pitch on by a chunk's worth, where a chunk begins.
    pub fn advance(&mut self) {
        if self.gone < self.chunks {
            self.gone += 1;
            self.pitch = if self.gone == self.chunks {
                self.target
            } else {
                self.from + (self.target - self.from) * (self.gone as f64 / self.chunks as f64)
            };
        }
    }

    fn move_to(&mut self, key: u8, velocity: f32, glide: Option<&Glide>, sample_rate: f64) -> MonoChange {
        match glide {
            Some(glide) => {
                self.glide_to(key, glide, sample_rate);
                MonoChange::Move {
                    key,
                    velocity,
                    retrigger: false,
                }
            }
            None => {
                self.jump(key);
                MonoChange::Move {
                    key,
                    velocity,
                    retrigger: true,
                }
            }
        }
    }

    /// A key pressed; `glide` where the patch plays legato.
    pub fn press(&mut self, key: u8, velocity: f32, glide: Option<&Glide>, sample_rate: f64) -> MonoChange {
        self.forget(key);
        let begins = self.count == 0;
        if self.count == MOST_HELD {
            self.held.copy_within(1.., 0);
            self.velocities.copy_within(1.., 0);
            self.count -= 1;
        }
        self.held[self.count] = key;
        self.velocities[self.count] = velocity;
        self.count += 1;
        if begins {
            self.jump(key);
            MonoChange::Begin { key, velocity }
        } else {
            self.move_to(key, velocity, glide, sample_rate)
        }
    }

    /// A key released; `glide` where the patch plays legato.
    pub fn release(&mut self, key: u8, glide: Option<&Glide>, sample_rate: f64) -> MonoChange {
        let playing = self.count > 0 && self.held[self.count - 1] == key;
        self.forget(key);
        match (playing, self.count) {
            (false, _) => MonoChange::Nothing,
            (true, 0) => MonoChange::End,
            (true, count) => {
                let (back, velocity) = (self.held[count - 1], self.velocities[count - 1]);
                self.move_to(back, velocity, glide, sample_rate)
            }
        }
    }

    fn forget(&mut self, key: u8) {
        if let Some(at) = self.held[..self.count].iter().position(|&held| held == key) {
            self.held.copy_within(at + 1..self.count, at);
            self.velocities.copy_within(at + 1..self.count, at);
            self.count -= 1;
        }
    }

    /// Lets go of every key, as when the patch starts over.
    pub fn clear(&mut self) {
        self.count = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    fn by_time(seconds: f64) -> Glide {
        Glide {
            by: GlideBy::Time,
            time: seconds,
            ..Glide::default()
        }
    }

    #[test]
    fn the_first_key_begins_and_the_next_moves() {
        let mut mono = Mono::new();
        assert_eq!(mono.press(60, 1.0, None, RATE), MonoChange::Begin { key: 60, velocity: 1.0 });
        assert_eq!(
            mono.press(64, 0.5, None, RATE),
            MonoChange::Move { key: 64, velocity: 0.5, retrigger: true }
        );
        assert_eq!(mono.frequency(), frequency_of_key(64));
    }

    #[test]
    fn letting_go_of_the_playing_key_goes_back_to_the_latest_still_held() {
        let mut mono = Mono::new();
        mono.press(60, 1.0, None, RATE);
        mono.press(64, 0.5, None, RATE);
        mono.press(67, 0.25, None, RATE);
        // 64 was held but not playing.
        assert_eq!(mono.release(64, None, RATE), MonoChange::Nothing);
        assert_eq!(
            mono.release(67, None, RATE),
            MonoChange::Move { key: 60, velocity: 1.0, retrigger: true }
        );
        assert_eq!(mono.release(60, None, RATE), MonoChange::End);
    }

    #[test]
    fn a_glide_by_time_takes_its_time_whatever_the_distance() {
        for distance in [2u8, 12, 24] {
            let mut mono = Mono::new();
            mono.press(48, 1.0, Some(&by_time(0.1)), RATE);
            let change = mono.press(48 + distance, 1.0, Some(&by_time(0.1)), RATE);
            assert!(matches!(change, MonoChange::Move { retrigger: false, .. }));
            // 4800 samples is 150 chunks.
            for _ in 0..149 {
                mono.advance();
                assert_ne!(mono.frequency(), frequency_of_key(48 + distance));
            }
            mono.advance();
            assert_eq!(mono.frequency(), frequency_of_key(48 + distance));
        }
    }

    #[test]
    fn a_glide_by_rate_moves_at_its_rate_whatever_the_distance() {
        let rate = Glide {
            by: GlideBy::Rate,
            rate: 24.0,
            ..Glide::default()
        };
        // 24 semitones a second: an octave in half a second, 750 chunks.
        let mut mono = Mono::new();
        mono.press(48, 1.0, Some(&rate), RATE);
        mono.press(60, 1.0, Some(&rate), RATE);
        for _ in 0..749 {
            mono.advance();
        }
        assert_ne!(mono.frequency(), frequency_of_key(60));
        mono.advance();
        assert_eq!(mono.frequency(), frequency_of_key(60));
        // Halfway, it is halfway in pitch: a tritone up, not halfway in hertz.
        let mut mono = Mono::new();
        mono.press(48, 1.0, Some(&rate), RATE);
        mono.press(60, 1.0, Some(&rate), RATE);
        for _ in 0..375 {
            mono.advance();
        }
        assert!((mono.frequency() - semitones_from(frequency_of_key(48), 6.0)).abs() < 1e-6);
    }

    #[test]
    fn no_glide_time_is_a_jump() {
        let mut mono = Mono::new();
        mono.press(48, 1.0, Some(&by_time(0.0)), RATE);
        mono.press(60, 1.0, Some(&by_time(0.0)), RATE);
        assert_eq!(mono.frequency(), frequency_of_key(60));
    }
}
