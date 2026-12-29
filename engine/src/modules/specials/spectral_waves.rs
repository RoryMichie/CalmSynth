//! The spectral waves, short name "specwave" (Rory, 11 December 2026: "I bet we can do chorus-like
//! things in the frequency domain, barber pole phasers and such"; "Inducing the effects you get
//! from flangers, phasers and such, but in a controlled way"): a pattern laid along the spectrum
//! of a short-time Fourier transform and moved, each bin of each channel changed by where it lies
//! in it. The arithmetic is calmsynth_dsp::spectral_waves, which has each mode's law, on
//! calmsynth_dsp::stft.
//!
//! Its modes, each with inputs of its own, which keep their rests and connections while another
//! mode is chosen. A mode's inputs are shown straight after the mode, each by what it is, "rate",
//! and not in a category of the mode's name at the module's end (Rory, 12 December 2026: "I
//! wouldn't like a category, I just want them next to each other", there being few of them): an
//! input says the setting it follows ([`Input::following`]) and has a label, its name, which
//! files and hosts keep, still being "pan wave rate".
//!
//! * pan wave: a sine along the octaves that takes from one channel what it gives the other, each
//!   bin's power kept, and rises for ever (Rory, of a render of it: "its slow barber-pole movement
//!   is quite pleasing to me, and at those settings it would work better as a fairly transparent
//!   widener"). Its stereo is how far of a turn the right channel's wave is on from the left's:
//!   at a half it is a pan, at nothing a wave in level alone.
//! * shimmer: the same law by a smooth noise along the octaves and over time, each channel its
//!   own: bands coming and going. Its stereo goes from the right's own noise, 1, through the
//!   left's, 0, to the left's the other way round, -1, a pan by noise.
//! * phaser: notches so many an octave, moving up for ever, or down at a rate below nothing.
//! * flanger: notches so many hertz apart, one over its delay, moving up for ever; with key
//!   tracking its delay is in cycles of the note, so the notches are so many harmonics apart
//!   whatever the key.
//! * chorus: copies of the sound, each a few milliseconds late and a few hertz up or down:
//!   between every two a comb moving at its own pace, some up and some down, every partial
//!   beating at the same few rates whatever its frequency, and the whole as loud as the sound
//!   however many voices.
//! * water (Rory, 12 December 2026, of five choruses of fifteen copies in a row on a saw at C1,
//!   with a compressor after them, "because my version necessitates it, but a custom one may
//!   not"; "with more control and less dynamic range from all those chorus voices phasing in and
//!   out"): what that many copies come to, sixteen paths within its spread whose sum has every
//!   partial coming and going on its own, and three things the choruses have not. Its depth is
//!   how deep that goes, from none to the paths as they are and past; its phase is how much of
//!   the paths' turn is given, from levels alone, the wave's cycle kept, to the smear of a
//!   small reverb; and keep power puts each octave's loudness back to what it came in at, in
//!   each window, which is the compressor it does not need. Its rate turns the paths, every
//!   partial at the same few paces; its drift moves their delays, the higher partials the
//!   faster, as under a chorus. With key tracking its spread is in cycles of the note and its
//!   octaves are laid from the note. Choosing it makes a window under 4096 one of 8192: the
//!   detail of 12 ms of paths is 80 Hz, and a window of 2048 has bins of 23 Hz four of which
//!   blur together. As made it is set by Rory's recording: a rate of 1 Hz and a drift of a
//!   half, for harmonics that come and go a few times in ten seconds at the bottom and twice
//!   as often at the top, and a spread of 12 ms, by how far apart harmonics moved together.
//!
//! Every number's range is wide, far past what is usual (Rory, 12 December 2026: "if the ranges
//! for the controls are narrow, they should be wider. That's just a golden rule of these kinds of
//! modules", "by a LOT"): rates to 100 Hz, densities to 64 an octave, the pan wave's and the
//! shimmer's depth to 16 and the water's to 8, delays and spreads to 200 ms or 16 cycles, feedback
//! to 0.99, `from` to 20 kHz, and the chorus to 16 voices. What the window cannot follow or hold is
//! then smeared or comes round before the sound, as the measurements below say, and is the
//! player's to find. The water's keep power goes from -1 to 2: past 1 an octave the pattern had
//! made quiet is made loud, and under nothing what the pattern does to the loudness is done again.
//!
//! Every mode's pattern moves at its rate added up over time, to which the offset is added: at a
//! rate of nothing the offset is where the pattern is, for an envelope or a slow modulation to
//! put it. Below `from` nothing is touched, and from three times it up everything is; the mix is
//! between the sound, as late, and the changed. A pattern by octaves is laid from 20 Hz, or with
//! key tracking from the note, so that each harmonic keeps its place in it whatever the key.
//!
//! It is late by the window and a hop less a sample, 2303 samples at 48 kHz at the defaults, 48
//! ms; at a window of 512, 575; at 8192, 9215, 192 ms; at 16384, 18431, 384 ms. It is global when made, as the spectral compressor is: per voice,
//! each voice pays for a whole transform, and each has a noise of its own for the shimmer and
//! copies of its own for the chorus. For all voices the note its key tracking goes by is the
//! newest key's.
//!
//! What the window is to it, measured:
//!
//! * A longer one has finer bins, which a pattern by octaves needs at the bottom, and is later
//!   and slower to follow, each window having the pattern still. A 1 kHz sine under a phaser's
//!   notches goes from 0.04 to 0.96 of itself at 10 notches a second at 2048, 0.13 to 0.87 at 20,
//!   and 0.36 to 0.64 at 40; at 512 it is 0.09 to 0.92 at 40; at 8192, 0.13 to 0.87 at 5.
//! * A comb is a late copy of the sound, and what it rings for has to be short beside the
//!   window, 43 ms at 2048: past that the copy comes round into the window's start, before the
//!   sound. A flanger of 2 ms with a feedback of 0.5 has a click's energy before the click 29 dB
//!   under the whole; with a feedback of 0.9, ringing 130 ms, 13 dB under, and 26 at 8192; of
//!   10 ms with 0.5, 14 dB under. The phaser's copy is density / (0.69 f) seconds late, 14 ms at
//!   100 Hz and one notch an octave, and has it 29 dB under.
//! * The pan wave and the shimmer change levels and no phases, so a click through them is
//!   spread as much before it as after: at the defaults within 0.2 ms either side, 18 dB of it
//!   before; at 4 cycles an octave and a depth of 4, within 1.2 ms.
//!
//! Its level against a saw at C1: the pan wave's two channels together 0.0 dB and their mono
//! sum 0.4 to 0.9 dB under; the shimmer within 1 dB, its bands moving 7 to 12 dB; the phaser and
//! the flanger 3 dB down at full depth whatever the feedback, a comb's half; the chorus of 4
//! voices at 1 Hz within 1.2 dB in each of four bands, and of 8 at 3 Hz within 2. A click
//! through the chorus has 25 dB less than the whole of it before the click. Its cost after the
//! voice sum: 1.4 percent of the time it plays for at 2048 and an overlap of 8, 0.7 at 4, 2.6 at
//! 16, where the spectral compressor is 3.6.
//!
//! Tested in dsp/src/stft.rs, dsp/src/spectral_waves.rs (each mode's law: the pan wave's power,
//! the shimmer's stereo, the phaser's notches and origin, the flanger as a copy its delay late,
//! the chorus's level and its combs' pace), and testing/tests/specials.rs.
//!
//! The water on a saw at C1 at a window of 8192, renders of which are in the KB's
//! fileshare/water, against Rory's recording of his choruses and compressor. Its harmonics
//! from 130 Hz up come and go by 13 to 15 dB for nine tenths of the time, what sixteen paths
//! give, where his go by 20 to 30; at a depth of 2, 18 to 27, and at a half, 9. They do so at
//! 0.4 Hz at the bottom, 0.6 in the middle, and 1 at the top, where his are 0.3, 0.9, and 1.2.
//! Harmonics 33 Hz apart move together 0.45 of the time, his 0.7. Its two channels' harmonics
//! are each their own, as his. With `from` at nothing, so that the first harmonics are in it,
//! its level over a twentieth of a second wanders 7.5 dB for nine tenths of the time with no
//! power kept and 1.7 with it, the saw itself reading 1.9 so measured, and the first four
//! harmonics still come and go by 5 dB. With no phase its peaks are 6 dB over its level, as
//! the saw's are, and with all of it 11.
//!
//! Open: a wave in the phase between the channels in place of their levels; a chorus's copies
//! each with a pan; the spectral compressor on calmsynth_dsp::stft, which was lifted out of it.

use std::sync::Arc;

pub use calmsynth_dsp::spectral_waves::Mode;
use calmsynth_dsp::spectral_waves::{MOST_VOICES, ORIGIN, Params, SpectralWaves as Core};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The modes, in the order of [`options::SPECTRAL_WAVES_MODES`].
const MODES: [Mode; 6] = [Mode::PanWave, Mode::Shimmer, Mode::Phaser, Mode::Flanger, Mode::Chorus, Mode::Water];
/// The windows it may have, in samples, the first of 2^8, and its overlaps, the first 4.
const WINDOWS: &[&str] = &["256", "512", "1024", "2048", "4096", "8192", "16384"];
/// The window the water is given where it is chosen at one under 4096, as bits.
const WATER_BITS: u32 = 13;
const OVERLAPS: &[&str] = &["4", "8", "16"];
const LEAST_BITS: u32 = 8;

/// A rate, a density, a depth, and a stereo: what the pan wave and the shimmer each have.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub rate: f32,
    pub density: f32,
    pub depth: f32,
    pub stereo: f32,
}

/// What the phaser has, and the flanger, whose notches are by its delay, in milliseconds, or
/// with key tracking by its cycles of the note, and not by a density.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comb {
    pub rate: f32,
    pub density: f32,
    pub delay: f32,
    pub cycles: f32,
    pub depth: f32,
    pub feedback: f32,
    pub stereo: f32,
}

/// What the water has: the most hertz a path is turned; the most a partial at 1 kHz is turned by
/// the paths' delays moving; how far apart in time the paths are, in milliseconds, or with key
/// tracking in cycles of the note; its depth, phase, and how far each octave's power is kept;
/// and how far the right's paths are from the left's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Water {
    pub rate: f32,
    pub drift: f32,
    pub spread: f32,
    pub cycles: f32,
    pub depth: f32,
    pub phase: f32,
    pub keep: f32,
    pub stereo: f32,
}

/// The spectral waves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpectralWaves {
    pub mode: Mode,
    /// The window, as bits, and how many times the windows overlap.
    pub bits: u32,
    pub overlap: usize,
    /// Whether a pattern by octaves is laid from the note, and the flanger's delay is in cycles
    /// of it.
    pub tracking: bool,
    /// How many copies the chorus is.
    pub voices: usize,
    pub offset: f32,
    pub from: f32,
    pub mix: f32,
    pub pan_wave: Wave,
    pub shimmer: Wave,
    pub phaser: Comb,
    pub flanger: Comb,
    /// The most hertz a copy of the chorus is moved, how late its latest copy is, in
    /// milliseconds, and how far the right's copies are from the left's.
    pub chorus_rate: f32,
    pub chorus_delay: f32,
    pub chorus_stereo: f32,
    pub water: Water,
}

impl Default for SpectralWaves {
    fn default() -> Self {
        Self {
            mode: Mode::PanWave,
            bits: 11,
            overlap: 8,
            tracking: false,
            voices: 4,
            offset: 0.0,
            from: 80.0,
            mix: 1.0,
            pan_wave: Wave { rate: 0.25, density: 1.5, depth: 0.8, stereo: 0.5 },
            shimmer: Wave { rate: 2.0, density: 3.0, depth: 2.0, stereo: 1.0 },
            phaser: Comb { rate: 0.1, density: 1.0, delay: 0.0, cycles: 0.0, depth: 1.0, feedback: 0.0, stereo: 0.25 },
            flanger: Comb {
                rate: 0.2,
                density: 0.0,
                delay: 2.0,
                cycles: 0.25,
                depth: 1.0,
                feedback: 0.5,
                stereo: 0.25,
            },
            chorus_rate: 1.0,
            chorus_delay: 4.0,
            chorus_stereo: 1.0,
            water: Water {
                rate: 1.0,
                drift: 0.5,
                spread: 12.0,
                cycles: 0.5,
                depth: 1.0,
                phase: 1.0,
                keep: 1.0,
                stereo: 1.0,
            },
        }
    }
}

impl SpectralWaves {
    pub const AUDIO: usize = 0;
    pub const OFFSET: usize = 1;
    pub const FROM: usize = 2;
    pub const MIX: usize = 3;
    pub const PAN_WAVE_RATE: usize = 4;
    pub const PAN_WAVE_DENSITY: usize = 5;
    pub const PAN_WAVE_DEPTH: usize = 6;
    pub const PAN_WAVE_STEREO: usize = 7;
    pub const SHIMMER_RATE: usize = 8;
    pub const SHIMMER_DENSITY: usize = 9;
    pub const SHIMMER_DEPTH: usize = 10;
    pub const SHIMMER_STEREO: usize = 11;
    pub const PHASER_RATE: usize = 12;
    pub const PHASER_DENSITY: usize = 13;
    pub const PHASER_DEPTH: usize = 14;
    pub const PHASER_FEEDBACK: usize = 15;
    pub const PHASER_STEREO: usize = 16;
    pub const FLANGER_RATE: usize = 17;
    pub const FLANGER_DELAY: usize = 18;
    pub const FLANGER_CYCLES: usize = 19;
    pub const FLANGER_DEPTH: usize = 20;
    pub const FLANGER_FEEDBACK: usize = 21;
    pub const FLANGER_STEREO: usize = 22;
    pub const CHORUS_RATE: usize = 23;
    pub const CHORUS_DELAY: usize = 24;
    pub const CHORUS_STEREO: usize = 25;
    pub const WATER_RATE: usize = 26;
    pub const WATER_DRIFT: usize = 27;
    pub const WATER_SPREAD: usize = 28;
    pub const WATER_CYCLES: usize = 29;
    pub const WATER_DEPTH: usize = 30;
    pub const WATER_PHASE: usize = 31;
    pub const WATER_KEEP: usize = 32;
    pub const WATER_STEREO: usize = 33;
}

struct WavesVoice {
    mode: Mode,
    tracking: bool,
    core: Core,
}

impl ModuleSpec for SpectralWaves {
    fn name(&self) -> &'static str {
        "spectral waves"
    }

    fn short_name(&self) -> &'static str {
        "specwave"
    }

    fn settings(&self) -> Vec<Setting> {
        let choice =
            |name, chosen, options| Setting { category: "", name, value: SettingValue::Choice { chosen, options } };
        vec![
            choice(
                "mode",
                MODES.iter().position(|&mode| mode == self.mode).unwrap_or(0),
                options::SPECTRAL_WAVES_MODES,
            ),
            choice("window", (self.bits - LEAST_BITS) as usize, WINDOWS),
            choice("overlap", self.overlap.trailing_zeros() as usize - 2, OVERLAPS),
            Setting { category: "", name: "key tracking", value: SettingValue::Switch(self.tracking) },
            Setting {
                category: "",
                name: "voices",
                value: SettingValue::Whole { value: self.voices as i64, least: 2, most: MOST_VOICES as i64 },
            },
        ]
    }

    /// The chorus alone has voices, and nothing by octaves or cycles for key tracking to move.
    fn unused_settings(&self) -> Vec<&'static str> {
        if self.mode == Mode::Chorus { vec!["key tracking"] } else { vec!["voices"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => {
                changed.mode = MODES[change.choice(options::SPECTRAL_WAVES_MODES)?];
                // The water's detail is finer than a short window has: chosen at one, it is
                // given a long one, which the player may then make what they like.
                if changed.mode == Mode::Water && self.mode != Mode::Water && changed.bits < 12 {
                    changed.bits = WATER_BITS;
                }
            }
            "window" => changed.bits = change.choice(WINDOWS)? as u32 + LEAST_BITS,
            "overlap" => changed.overlap = 4 << change.choice(OVERLAPS)?,
            "key tracking" => changed.tracking = change.switch()?,
            "voices" => changed.voices = change.whole(2, MOST_VOICES as i64)? as usize,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        // A mode's inputs come straight after the mode, each called by what it is.
        let of = |mode: Mode, label: &'static str, input: Input| {
            input.shown_as(label, "").following("mode").used(self.mode == mode)
        };
        let rate = |name, rest, most: f32| {
            Input::parameter(name, rest, Combines::Adds).unit("Hz").range(-most, most).depth(0.0, 0.25).nudged_by(0.05)
        };
        let density = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .range(0.0, 64.0)
                .depth(0.0, 1.0)
                .nudged_by(0.25)
                .random(0.25, 6.0)
        };
        let share = |name, rest, least: f32, most: f32| {
            Input::parameter(name, rest, Combines::Adds).range(least, most).depth(0.0, 0.25).nudged_by(0.05)
        };
        let turns =
            |name, rest| Input::parameter(name, rest, Combines::Adds).unit("cycles").depth(0.0, 0.25).nudged_by(0.05);
        let milliseconds = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .unit("milliseconds")
                .range(0.0, 200.0)
                .depth(0.0, 1.0)
                .nudged_by(0.25)
        };
        let (pan, shimmer, phaser, flanger, water) =
            (self.pan_wave, self.shimmer, self.phaser, self.flanger, self.water);
        vec![
            Input::audio("audio"),
            turns("offset", self.offset),
            // A frequency, and not a rate for tempo sync to move.
            Input::parameter("from", self.from, Combines::Adds)
                .unit("Hz")
                .pitched()
                .range(0.0, 20_000.0)
                .depth(0.0, 100.0)
                .nudged_by(10.0),
            Input::parameter("mix", self.mix, Combines::Adds),
            of(Mode::PanWave, "rate", rate("pan wave rate", pan.rate, 100.0)),
            of(Mode::PanWave, "density", density("pan wave density", pan.density)),
            of(Mode::PanWave, "depth", share("pan wave depth", pan.depth, 0.0, 16.0)),
            of(Mode::PanWave, "stereo", turns("pan wave stereo", pan.stereo)),
            of(Mode::Shimmer, "rate", rate("shimmer rate", shimmer.rate, 100.0).depth(0.0, 1.0).nudged_by(0.25)),
            of(Mode::Shimmer, "density", density("shimmer density", shimmer.density)),
            of(Mode::Shimmer, "depth", share("shimmer depth", shimmer.depth, 0.0, 16.0)),
            of(Mode::Shimmer, "stereo", share("shimmer stereo", shimmer.stereo, -1.0, 1.0)),
            of(Mode::Phaser, "rate", rate("phaser rate", phaser.rate, 100.0)),
            of(Mode::Phaser, "density", density("phaser density", phaser.density)),
            of(Mode::Phaser, "depth", share("phaser depth", phaser.depth, 0.0, 1.0)),
            of(Mode::Phaser, "feedback", share("phaser feedback", phaser.feedback, -0.99, 0.99)),
            of(Mode::Phaser, "stereo", turns("phaser stereo", phaser.stereo)),
            of(Mode::Flanger, "rate", rate("flanger rate", flanger.rate, 100.0)),
            of(Mode::Flanger, "delay", milliseconds("flanger delay", flanger.delay))
                .used(self.mode == Mode::Flanger && !self.tracking),
            of(Mode::Flanger, "cycles", turns("flanger cycles", flanger.cycles).range(0.0, 16.0))
                .used(self.mode == Mode::Flanger && self.tracking),
            of(Mode::Flanger, "depth", share("flanger depth", flanger.depth, 0.0, 1.0)),
            of(Mode::Flanger, "feedback", share("flanger feedback", flanger.feedback, -0.99, 0.99)),
            of(Mode::Flanger, "stereo", turns("flanger stereo", flanger.stereo)),
            of(Mode::Chorus, "rate", rate("chorus rate", self.chorus_rate, 100.0).range(0.0, 100.0).nudged_by(0.25)),
            of(Mode::Chorus, "delay", milliseconds("chorus delay", self.chorus_delay)),
            of(Mode::Chorus, "stereo", share("chorus stereo", self.chorus_stereo, 0.0, 1.0)),
            of(Mode::Water, "rate", rate("water rate", water.rate, 100.0).range(0.0, 100.0).nudged_by(0.1)),
            of(Mode::Water, "drift", rate("water drift", water.drift, 50.0).range(0.0, 50.0).nudged_by(0.05)),
            of(Mode::Water, "spread", milliseconds("water spread", water.spread).nudged_by(1.0))
                .used(self.mode == Mode::Water && !self.tracking),
            of(Mode::Water, "cycles", turns("water cycles", water.cycles).range(0.0, 16.0))
                .used(self.mode == Mode::Water && self.tracking),
            of(Mode::Water, "depth", share("water depth", water.depth, 0.0, 8.0)),
            of(Mode::Water, "phase", share("water phase", water.phase, 0.0, 1.0)),
            of(Mode::Water, "keep power", share("water keep power", water.keep, -1.0, 2.0)),
            of(Mode::Water, "stereo", share("water stereo", water.stereo, 0.0, 1.0)),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        Core::latency(self.bits, self.overlap)
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<WavesVoice>::memory(voices) + voices * Core::memory(self.mode, self.bits)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            // Each voice its own noise and its own copies, the same however the voices are split.
            let seed = numbering.seed(voice) as u64;
            voice += 1;
            WavesVoice {
                mode: self.mode,
                tracking: self.tracking,
                core: Core::new(self.mode, self.bits, self.overlap, self.voices, seed, config.sample_rate),
            }
        })
    }
}

impl Voice for WavesVoice {
    /// A voice let go, or heard again after standing still, is silent within, and its pattern
    /// begins again.
    fn ended(&mut self) {
        self.core.clear();
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type S = SpectralWaves;
        let sound = inputs.stereo(S::AUDIO);
        let at_each = |port| inputs.mono(port);
        let [offset, from, mix] = [S::OFFSET, S::FROM, S::MIX].map(at_each);
        // The mode's own inputs: its rate, its density, its depth, its feedback, its stereo, and
        // its delay; a mode without one of them hears another's, and does not use it.
        let [rate, density, depth, feedback, stereo, delay] = match self.mode {
            Mode::PanWave => [
                S::PAN_WAVE_RATE,
                S::PAN_WAVE_DENSITY,
                S::PAN_WAVE_DEPTH,
                S::PHASER_FEEDBACK,
                S::PAN_WAVE_STEREO,
                S::FLANGER_DELAY,
            ],
            Mode::Shimmer => [
                S::SHIMMER_RATE,
                S::SHIMMER_DENSITY,
                S::SHIMMER_DEPTH,
                S::PHASER_FEEDBACK,
                S::SHIMMER_STEREO,
                S::FLANGER_DELAY,
            ],
            Mode::Phaser => [
                S::PHASER_RATE,
                S::PHASER_DENSITY,
                S::PHASER_DEPTH,
                S::PHASER_FEEDBACK,
                S::PHASER_STEREO,
                S::FLANGER_DELAY,
            ],
            Mode::Flanger => [
                S::FLANGER_RATE,
                S::PHASER_DENSITY,
                S::FLANGER_DEPTH,
                S::FLANGER_FEEDBACK,
                S::FLANGER_STEREO,
                if self.tracking { S::FLANGER_CYCLES } else { S::FLANGER_DELAY },
            ],
            Mode::Chorus => [
                S::CHORUS_RATE,
                S::PHASER_DENSITY,
                S::PHASER_DEPTH,
                S::PHASER_FEEDBACK,
                S::CHORUS_STEREO,
                S::CHORUS_DELAY,
            ],
            Mode::Water => [
                S::WATER_RATE,
                S::PHASER_DENSITY,
                S::WATER_DEPTH,
                S::PHASER_FEEDBACK,
                S::WATER_STEREO,
                if self.tracking { S::WATER_CYCLES } else { S::WATER_SPREAD },
            ],
        }
        .map(at_each);
        let [drift, phase, keep] = [S::WATER_DRIFT, S::WATER_PHASE, S::WATER_KEEP].map(at_each);
        // A delay is in milliseconds, or the flanger's and the water's with key tracking in
        // cycles of the note.
        let pitch = note.frequency.max(1.0) as f32;
        let (unit, origin) = match (self.tracking, self.mode) {
            (true, Mode::Flanger | Mode::Water) => (1.0 / pitch, pitch),
            (true, _) => (0.001, pitch),
            (false, _) => (0.001, ORIGIN),
        };
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            let params = Params {
                rate: rate[at],
                density: density[at],
                depth: depth[at],
                delay: delay[at] * unit,
                drift: drift[at],
                phase: phase[at],
                keep: keep[at],
                feedback: feedback[at],
                stereo: stereo[at],
                offset: offset[at],
                from: from[at],
                mix: mix[at],
                origin,
            };
            let out = self.core.next([sound[0][at], sound[1][at]], &params);
            left[at] = out[0];
            right[at] = out[1];
        }
    }
}
