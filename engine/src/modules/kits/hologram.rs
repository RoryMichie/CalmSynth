//! The hologram kit: a glitch texture, the kind sound designers make by playing hours of ambient
//! music hundreds of times too fast through a resampler with no filter, made with no music to
//! find and no recording to tame (Rory, 12 November 2026: "specifically about producing useful
//! glitch sources"; "something I would actually use for modern sci-fi design"). A piece of music
//! is composed from the seed and never rendered; the kit reads it at the speed, and what folds is
//! the sound: beeps where notes are held, hums where drones are, metal where there is vibrato,
//! and noise under it (calmsynth_dsp::hologram, which says how, and why nothing in it comes
//! round as a rhythm).
//!
//! It is per voice, and each voice reads the piece by itself. A note begins at its key's place in
//! the piece, the position and so many seconds for each key from the lowest, so every key is a
//! texture of its own and the same one each time it is played; with restart off a voice reads on
//! from where it was. With key tracking, the speed follows the note, at 1 doubling each octave up
//! from middle C, glides and bends with it.
//!
//! How the piece is composed is nine settings, each from 0 to 1 (Rory, 12 November 2026: "some
//! settings to control how the piece is composed"): density, patterns, change, regularity, and
//! motion, and since 14 November noise, clicks, glides, and variety, which calmsynth_dsp::
//! hologram's `Form` says the whole of.
//!
//! The speed, the position, the dynamics, the bed, humanize, four pitches, and the ground are
//! inputs. The ground is the level of the low drone under the piece and the tones over it, which
//! are made as heard and so stay where they are at any speed; it is the last input, so that the
//! others are numbered as they were. A pitch
//! is in hertz as heard, and 0 is none: each is a tone held through the piece, and every pad note
//! goes to one of them or its octave, so the texture may be given a bass, or tuned. The piece is
//! made at the rate setting, 44100 Hz unless set, where it folds, and given at the engine's, so a
//! patch is the same sound at any host rate; a lower rate folds lower, and is duller. It is 8
//! samples late at any rate but its own, which is not declared, as a source has nothing to be in
//! time with. It makes nothing that holds a voice: an envelope after it does.
//!
//! About 5 percent of a core a voice at 44100 Hz (render/examples/hologram.rs).
//!
//! Tested in dsp/src/hologram.rs and testing/tests/hologram.rs: a note the same each time and in
//! any blocks, keys and seeds apart, a pitch asked for heard there, the ground an input and
//! where it is at another speed, key tracking moving the speed, and the same sound at another
//! engine rate; and as every kind is, in
//! testing/tests/kinds.rs and allocation.rs.

use std::fmt;
use std::sync::Arc;

use calmsynth_dsp::hologram::{Controls, Form, Piece, Player};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Middle C, in hertz, where key tracking leaves the speed as it is.
const MIDDLE_C: f64 = 261.625_565_300_598_6;

/// The hologram kit.
#[derive(Clone)]
pub struct HologramKit {
    /// Which piece: set by [`HologramKit::of`], as the piece is made with it.
    seed: u64,
    /// How the piece is composed: set by [`HologramKit::composed`], likewise.
    form: Form,
    /// The samples a second the piece is made at, where it folds.
    pub rate: f64,
    /// How far the speed follows the note: at 1 it doubles each octave up from middle C.
    pub tracking: f64,
    /// Seconds of the piece from one key's place to the next's.
    pub per_key: f64,
    /// Whether a note begins at its key's place, or reads on from where its voice was.
    pub restart: bool,
    piece: Arc<Piece>,
}

impl Default for HologramKit {
    fn default() -> Self {
        Self::of(0)
    }
}

impl fmt::Debug for HologramKit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HologramKit")
            .field("seed", &self.seed)
            .field("form", &self.form)
            .field("rate", &self.rate)
            .field("tracking", &self.tracking)
            .field("per_key", &self.per_key)
            .field("restart", &self.restart)
            .finish()
    }
}

impl PartialEq for HologramKit {
    fn eq(&self, other: &Self) -> bool {
        (self.seed, self.form, self.rate, self.tracking, self.per_key, self.restart)
            == (other.seed, other.form, other.rate, other.tracking, other.per_key, other.restart)
    }
}

impl HologramKit {
    pub const SPEED: usize = 0;
    pub const POSITION: usize = 1;
    pub const DYNAMICS: usize = 2;
    pub const BED: usize = 3;
    pub const HUMANIZE: usize = 4;
    /// The first of the four pitches.
    pub const PITCH: usize = 5;
    pub const GROUND: usize = 9;
    pub const AUDIO: usize = 0;
    /// The most a seed may be.
    pub const SEEDS: i64 = 999_999;

    /// The kit playing a seed's piece.
    pub fn of(seed: u64) -> Self {
        Self::composed(seed, Form::default())
    }

    /// The kit playing a seed's piece, composed in a form.
    pub fn composed(seed: u64, form: Form) -> Self {
        let piece = Arc::new(Piece::new(seed, form));
        Self { seed, form, rate: 44100.0, tracking: 0.0, per_key: 3600.0, restart: true, piece }
    }
}

struct HologramVoice {
    piece: Arc<Piece>,
    player: Player,
    rate: f64,
    tracking: f64,
    per_key: f64,
    restart: bool,
    host: f64,
}

impl ModuleSpec for HologramKit {
    fn name(&self) -> &'static str {
        "hologram"
    }

    fn settings(&self) -> Vec<Setting> {
        let number = |name, value, unit| Setting { category: "", name, value: SettingValue::Number { value, unit } };
        let composed =
            |name, value| Setting { category: "composition", name, value: SettingValue::Number { value, unit: "" } };
        vec![
            Setting {
                category: "",
                name: "seed",
                value: SettingValue::Whole { value: self.seed as i64, least: 0, most: Self::SEEDS },
            },
            number("rate", self.rate, "Hz"),
            number("key tracking", self.tracking, ""),
            number("seconds per key", self.per_key, "seconds"),
            Setting { category: "", name: "restart", value: SettingValue::Switch(self.restart) },
            composed("density", self.form.density),
            composed("patterns", self.form.patterns),
            composed("change", self.form.change),
            composed("regularity", self.form.regularity),
            composed("motion", self.form.motion),
            composed("noise", self.form.noise),
            composed("clicks", self.form.clicks),
            composed("glides", self.form.glides),
            composed("variety", self.form.variety),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let share = || Ok::<f64, EditError>(change.number()?.clamp(0.0, 1.0));
        match name {
            "seed" => changed.seed = change.whole(0, Self::SEEDS)? as u64,
            "density" => changed.form.density = share()?,
            "patterns" => changed.form.patterns = share()?,
            "change" => changed.form.change = share()?,
            "regularity" => changed.form.regularity = share()?,
            "motion" => changed.form.motion = share()?,
            "noise" => changed.form.noise = share()?,
            "clicks" => changed.form.clicks = share()?,
            "glides" => changed.form.glides = share()?,
            "variety" => changed.form.variety = share()?,
            "rate" => changed.rate = change.number()?.clamp(4000.0, 192_000.0),
            "key tracking" => changed.tracking = change.number()?.clamp(0.0, 1.0),
            "seconds per key" => changed.per_key = change.number()?.clamp(0.0, 36_000.0),
            "restart" => changed.restart = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        if (changed.seed, changed.form) != (self.seed, self.form) {
            changed.piece = Arc::new(Piece::new(changed.seed, changed.form));
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let share =
            |name, rest| Input::parameter(name, rest, Combines::Adds).range(0.0, 1.0).depth(0.0, 0.5).nudged_by(0.05);
        let pitch = |name| {
            Input::parameter(name, 0.0, Combines::Adds)
                .unit("Hz")
                .pitched()
                .range(0.0, 20_000.0)
                .depth(0.0, 110.0)
                .nudged_by(1.0)
                .random(0.0, 400.0)
        };
        vec![
            Input::parameter("speed", 356.0, Combines::Adds)
                .range(1.0, 10_000.0)
                .depth(0.0, 300.0)
                .nudged_by(10.0)
                .random(40.0, 3000.0),
            // In seconds of the piece, and said so in its description, not by a unit: a time in
            // seconds would give the kit a tempo sync, and the piece has nothing to do with the host's.
            Input::parameter("position", 0.0, Combines::Adds)
                .range(0.0, 360_000.0)
                .depth(0.0, 600.0)
                .nudged_by(60.0)
                .random(0.0, 36_000.0),
            share("dynamics", 0.4),
            share("bed", 0.3),
            share("humanize", 0.5),
            pitch("pitch 1"),
            pitch("pitch 2"),
            pitch("pitch 3"),
            pitch("pitch 4"),
            share("ground", 0.5),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    /// None declared: it is 8 samples late at any rate but its own, and has nothing to be in
    /// time with.
    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<HologramVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || HologramVoice {
            piece: self.piece.clone(),
            player: Player::default(),
            rate: self.rate,
            tracking: self.tracking,
            per_key: self.per_key,
            restart: self.restart,
            host: config.sample_rate,
        })
    }
}

impl Voice for HologramVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let speed = inputs.mono(HologramKit::SPEED);
        let position = inputs.mono(HologramKit::POSITION);
        let dynamics = inputs.mono(HologramKit::DYNAMICS);
        let bed = inputs.mono(HologramKit::BED);
        let humanize = inputs.mono(HologramKit::HUMANIZE);
        let pitches = [0, 1, 2, 3].map(|pitch| inputs.mono(HologramKit::PITCH + pitch));
        let ground = inputs.mono(HologramKit::GROUND);
        let [left, right] = outputs.stereo(HologramKit::AUDIO);
        let tracked = if self.tracking > 0.0 && note.frequency > 0.0 {
            libm::pow(note.frequency / MIDDLE_C, self.tracking)
        } else {
            1.0
        };
        let place = f64::from(note.key) * self.per_key;
        let within = |x: f32, low: f64, high: f64| if x.is_finite() { f64::from(x).clamp(low, high) } else { low };
        for n in 0..left.len() {
            let controls = Controls {
                speed: within(speed[n], 1.0, 10_000.0) * tracked,
                rate: self.rate,
                dynamics: within(dynamics[n], 0.0, 1.0),
                bed: within(bed[n], 0.0, 1.0),
                humanize: within(humanize[n], 0.0, 1.0),
                pitches: pitches.map(|pitch| within(pitch[n], 0.0, 20_000.0)),
                ground: within(ground[n], 0.0, 1.0),
            };
            let from = place + within(position[n], 0.0, 360_000.0);
            (left[n], right[n]) = self.player.next(&self.piece, &controls, from, self.host);
        }
    }

    fn note_on(&mut self, _: bool) {
        if self.restart {
            self.player.restart();
        }
    }
}
