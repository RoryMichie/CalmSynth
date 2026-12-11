//! The spectral waves, short name "specwave" (Rory, 11 December 2026: "I bet we can do chorus-like
//! things in the frequency domain, barber pole phasers and such"; "Inducing the effects you get
//! from flangers, phasers and such, but in a controlled way"): a pattern laid along the spectrum
//! of a short-time Fourier transform and moved, each bin of each channel changed by where it lies
//! in it. The arithmetic is calmsynth_dsp::spectral_waves, which has each mode's law, on
//! calmsynth_dsp::stft.
//!
//! Its modes, each with inputs of its own, which keep their rests and connections while another
//! mode is chosen:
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
//!
//! Every mode's pattern moves at its rate added up over time, to which the offset is added: at a
//! rate of nothing the offset is where the pattern is, for an envelope or a slow modulation to
//! put it. Below `from` nothing is touched, and from three times it up everything is; the mix is
//! between the sound, as late, and the changed. A pattern by octaves is laid from 20 Hz, or with
//! key tracking from the note, so that each harmonic keeps its place in it whatever the key.
//!
//! It is late by the window and a hop less a sample, 2303 samples at 48 kHz at the defaults, 48
//! ms; at a window of 512, 575. It is global when made, as the spectral compressor is: per voice,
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
const MODES: [Mode; 5] = [Mode::PanWave, Mode::Shimmer, Mode::Phaser, Mode::Flanger, Mode::Chorus];
/// The windows it may have, in samples, the first of 2^8, and its overlaps, the first 4.
const WINDOWS: &[&str] = &["256", "512", "1024", "2048", "4096", "8192"];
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
            "mode" => changed.mode = MODES[change.choice(options::SPECTRAL_WAVES_MODES)?],
            "window" => changed.bits = change.choice(WINDOWS)? as u32 + LEAST_BITS,
            "overlap" => changed.overlap = 4 << change.choice(OVERLAPS)?,
            "key tracking" => changed.tracking = change.switch()?,
            "voices" => changed.voices = change.whole(2, MOST_VOICES as i64)? as usize,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let of = |mode: Mode, category: &'static str, input: Input| input.in_category(category).used(self.mode == mode);
        let rate = |name, rest, most: f32| {
            Input::parameter(name, rest, Combines::Adds).unit("Hz").range(-most, most).depth(0.0, 0.25).nudged_by(0.05)
        };
        let density = |name, rest| {
            Input::parameter(name, rest, Combines::Adds)
                .range(0.0, 8.0)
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
                .range(0.0, 20.0)
                .depth(0.0, 1.0)
                .nudged_by(0.25)
        };
        let (pan, shimmer, phaser, flanger) = (self.pan_wave, self.shimmer, self.phaser, self.flanger);
        vec![
            Input::audio("audio"),
            turns("offset", self.offset),
            // A frequency, and not a rate for tempo sync to move.
            Input::parameter("from", self.from, Combines::Adds)
                .unit("Hz")
                .pitched()
                .range(0.0, 1000.0)
                .depth(0.0, 100.0)
                .nudged_by(10.0),
            Input::parameter("mix", self.mix, Combines::Adds),
            of(Mode::PanWave, "pan wave", rate("pan wave rate", pan.rate, 2.0)),
            of(Mode::PanWave, "pan wave", density("pan wave density", pan.density)),
            of(Mode::PanWave, "pan wave", share("pan wave depth", pan.depth, 0.0, 4.0)),
            of(Mode::PanWave, "pan wave", turns("pan wave stereo", pan.stereo)),
            of(Mode::Shimmer, "shimmer", rate("shimmer rate", shimmer.rate, 20.0).depth(0.0, 1.0).nudged_by(0.25)),
            of(Mode::Shimmer, "shimmer", density("shimmer density", shimmer.density)),
            of(Mode::Shimmer, "shimmer", share("shimmer depth", shimmer.depth, 0.0, 4.0)),
            of(Mode::Shimmer, "shimmer", share("shimmer stereo", shimmer.stereo, -1.0, 1.0)),
            of(Mode::Phaser, "phaser", rate("phaser rate", phaser.rate, 2.0)),
            of(Mode::Phaser, "phaser", density("phaser density", phaser.density)),
            of(Mode::Phaser, "phaser", share("phaser depth", phaser.depth, 0.0, 1.0)),
            of(Mode::Phaser, "phaser", share("phaser feedback", phaser.feedback, -0.95, 0.95)),
            of(Mode::Phaser, "phaser", turns("phaser stereo", phaser.stereo)),
            of(Mode::Flanger, "flanger", rate("flanger rate", flanger.rate, 2.0)),
            of(Mode::Flanger, "flanger", milliseconds("flanger delay", flanger.delay))
                .used(self.mode == Mode::Flanger && !self.tracking),
            of(Mode::Flanger, "flanger", turns("flanger cycles", flanger.cycles).range(0.0, 2.0))
                .used(self.mode == Mode::Flanger && self.tracking),
            of(Mode::Flanger, "flanger", share("flanger depth", flanger.depth, 0.0, 1.0)),
            of(Mode::Flanger, "flanger", share("flanger feedback", flanger.feedback, -0.95, 0.95)),
            of(Mode::Flanger, "flanger", turns("flanger stereo", flanger.stereo)),
            of(Mode::Chorus, "chorus", rate("chorus rate", self.chorus_rate, 10.0).range(0.0, 10.0).nudged_by(0.25)),
            of(Mode::Chorus, "chorus", milliseconds("chorus delay", self.chorus_delay)),
            of(Mode::Chorus, "chorus", share("chorus stereo", self.chorus_stereo, 0.0, 1.0)),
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
        Each::<WavesVoice>::memory(voices) + voices * Core::memory(self.bits)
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
        }
        .map(at_each);
        // A delay is in milliseconds, or the flanger's with key tracking in cycles of the note.
        let pitch = note.frequency.max(1.0) as f32;
        let (unit, origin) = match (self.tracking, self.mode) {
            (true, Mode::Flanger) => (1.0 / pitch, pitch),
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
