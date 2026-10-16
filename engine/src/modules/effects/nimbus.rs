//! Nimbus: Surge XT's wrapping of Mutable Instruments' Clouds, Emilie Gillet's texture
//! synthesizer. It records what comes in and plays it back as grains, stretched (WSOLA), as a
//! looping delay, or through a phase vocoder, the mode, then through its own diffuser, pitch
//! shifter, filters, reverb, and feedback. Much of its granular work the granulator also does;
//! Nimbus is Clouds whole, with its sound. It is global when made, as the reverbs are.
//!
//! Its controls are Surge's, not natural units, as they are Clouds' knobs and not quantities: each
//! block, position, size, spread, feedback, and reverb are held 0 to 1; density and texture, -1 to
//! 1 here, are Clouds' 0 to 1 centred, (x + 1) / 2; the pitch is held to 48 semitones either way;
//! Clouds' gate follows the freeze. The trigger's rising edge is a trigger to Clouds for one block:
//! a grain in the granularizer, the window begun again in the pitch shifter, a tapped loop length
//! in the looping delay. Clouds has this input; Surge's effect leaves it unconnected. Clouds' own
//! dry/wet is held at 0.99999, as Surge's (Clouds reads past its crossfade's end at 1), and the
//! module's mix does the mixing. A change of mode or quality builds the module anew and its
//! recording starts again, as a change of quality does in Clouds anyway.
//!
//! Ported from sst-effects' Nimbus.h and NimbusImpl.h (GPL-3.0-or-later), Clouds' own code (MIT),
//! and stmlib's pieces (MIT): calmsynth_dsp::clouds, and CREDITS.md, section 4, lists each file.
//! It runs Clouds at 32 kHz in blocks of 8, its grain sizes, buffer lengths, and 16-bit and 8-bit
//! recording being its sound; up to 0.75 ms late, not declared, as Surge declares none. Where it
//! differs from Clouds and Surge:
//!
//! * Clouds' random numbers are this instance's own seeded stream, where stmlib's is one for the
//!   program, seeded 0x21: the grains' timing and pans, the glitches, and the spectral randomness
//!   differ from Surge's, as Surge's own do from one instance to the next.
//! * Where Clouds reads past what it has, this stays inside: the crossfade's one-past-the-end read,
//!   the grain table's 257th point, a read index outside the buffer (brought round fully, the same
//!   for every index Clouds makes), the warp's reads past the replayed magnitudes (read as
//!   nothing), and the correlator's last word. The correlator's shift by 32 bits is no shift, as on
//!   the x86 Surge runs on.
//! * The phase vocoder's transform is CalmSynth's own, a complex one of 4096 points, laid out and
//!   scaled as ShyFFT's; its rounding differs from ShyFFT's in the last bits.
//! * Clouds' lookup tables are worked out at the start from the formulas that made them
//!   (clouds/resources/lookup_tables.py), in double precision, where Clouds' are printed to ten
//!   figures; the half-band filter, a Remez design, is copied.
//! * The trigger input, which Surge does not connect.
//!
//! A C major chord through each mode with density 0.6, size 0.5, reverb 0.4, and feedback 0.3 is
//! heard in all four, trailing 60 dB in about 3 s through Clouds' reverb; twenty seconds of a dense
//! cloud render in 0.45 s. At a position of 0.3, near the start the grains read the silence
//! recorded before the sound, the longer the recording (mono and 8-bit qualities record longer)
//! the longer: that is Clouds, not a fault.
//!
//! Tested in dsp/src/clouds/mod.rs (every mode in every quality heard, finite, and within full
//! scale; the granularizer frozen plays on over what it held; the same seed plays the same) and
//! testing/tests/surge_reverbs.rs (`nimbus_is_the_same_whatever_the_blocks_in_every_mode`, with the
//! pitch, a trigger, freeze, texture, and position moved as it plays).

use std::sync::Arc;

use calmsynth_dsp::clouds::{self, Mode};

use crate::modules::random::seed;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The modes' names, Surge's, in Clouds' order.
const MODES: &[&str] = &["granularizer", "pitch shifter", "looping delay", "spectral madness"];
const MODES_IN_ORDER: [Mode; 4] = [Mode::Granular, Mode::Stretch, Mode::LoopingDelay, Mode::Spectral];
/// The qualities' names, Surge's.
const QUALITIES: &[&str] = &["32k 16-bit stereo", "32k 16-bit mono", "16k 8-bit stereo", "16k 8-bit mono"];

/// Nimbus: a mode and a quality, settings, and Surge's controls as inputs. The position is where
/// in the recording it reads, 0 the newest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nimbus {
    pub mode: Mode,
    pub quality: u32,
    pub position: f32,
    pub size: f32,
    pub pitch: f32,
    pub density: f32,
    pub texture: f32,
    pub spread: f32,
    pub feedback: f32,
    pub reverb: f32,
    pub freeze: f32,
    pub trigger: f32,
    pub mix: f32,
}

impl Nimbus {
    pub const AUDIO: usize = 0;
    pub const POSITION: usize = 1;
    pub const SIZE: usize = 2;
    pub const PITCH: usize = 3;
    pub const DENSITY: usize = 4;
    pub const TEXTURE: usize = 5;
    pub const SPREAD: usize = 6;
    pub const FEEDBACK: usize = 7;
    pub const REVERB: usize = 8;
    pub const FREEZE: usize = 9;
    pub const TRIGGER: usize = 10;
    pub const MIX: usize = 11;
}

impl Default for Nimbus {
    /// Surge's defaults: the granularizer at its best quality, every control at nothing, and
    /// half mixed.
    fn default() -> Self {
        Self {
            mode: Mode::Granular,
            quality: 0,
            position: 0.0,
            size: 0.0,
            pitch: 0.0,
            density: 0.0,
            texture: 0.0,
            spread: 0.0,
            feedback: 0.0,
            reverb: 0.0,
            freeze: 0.0,
            trigger: 0.0,
            mix: 0.5,
        }
    }
}

struct NimbusVoice {
    nimbus: clouds::Nimbus,
    mode: Mode,
    quality: u32,
    freeze: Gate,
    trigger: Gate,
}

impl ModuleSpec for Nimbus {
    fn name(&self) -> &'static str {
        "nimbus"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "mode",
                value: SettingValue::Choice {
                    chosen: MODES_IN_ORDER.iter().position(|&m| m == self.mode).unwrap_or(0),
                    options: MODES,
                },
            },
            Setting {
                category: "",
                name: "quality",
                value: SettingValue::Choice {
                    chosen: (self.quality as usize).min(QUALITIES.len() - 1),
                    options: QUALITIES,
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "mode" => changed.mode = MODES_IN_ORDER[change.choice(MODES)?],
            "quality" => changed.quality = change.choice(QUALITIES)? as u32,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let unit = |name, rest| Input::parameter(name, rest, Combines::Adds);
        let bipolar = |name, rest| Input::parameter(name, rest, Combines::Adds).range(-1.0, 1.0).depth(-1.0, 1.0);
        vec![
            Input::audio("audio"),
            unit("position", self.position),
            unit("size", self.size),
            Input::parameter("pitch", self.pitch, Combines::Adds)
                .unit("semitones")
                .range(-48.0, 48.0)
                .depth(-12.0, 12.0)
                .nudged_by(1.0),
            bipolar("density", self.density),
            bipolar("texture", self.texture),
            unit("spread", self.spread).used(self.mode == Mode::Granular),
            unit("feedback", self.feedback),
            unit("reverb", self.reverb),
            Input::gate("freeze", self.freeze, Combines::Adds),
            Input::gate("trigger", self.trigger, Combines::Adds).used(self.mode != Mode::Spectral),
            unit("mix", self.mix),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Global
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<NimbusVoice>::memory(voices) + voices * clouds::Nimbus::memory()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut voice = 0;
        Each::build(numbering.count, || {
            voice += 1;
            NimbusVoice {
                nimbus: clouds::Nimbus::new(config.sample_rate, seed(numbering.number(voice - 1)) as u32),
                mode: self.mode,
                quality: self.quality,
                freeze: Gate::default(),
                trigger: Gate::default(),
            }
        })
    }
}

impl Voice for NimbusVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type N = Nimbus;
        let sound = inputs.stereo(N::AUDIO);
        let [position, size, pitch, density, texture, spread, feedback, reverb, freeze, trigger, mix] = [
            N::POSITION,
            N::SIZE,
            N::PITCH,
            N::DENSITY,
            N::TEXTURE,
            N::SPREAD,
            N::FEEDBACK,
            N::REVERB,
            N::FREEZE,
            N::TRIGGER,
            N::MIX,
        ]
        .map(|port| inputs.mono(port));
        let (mode, quality) = (self.mode, self.quality);
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            self.freeze.hear(freeze[at]);
            self.trigger.hear(trigger[at]);
            let settings = clouds::Settings {
                mode,
                quality,
                position: position[at],
                size: size[at],
                pitch: pitch[at],
                density: density[at],
                texture: texture[at],
                spread: spread[at],
                feedback: feedback[at],
                reverb: reverb[at],
                freeze: self.freeze.open,
                trigger: self.trigger.open,
            };
            let wet = self.nimbus.next(x, &settings);
            let m = if mix[at].is_finite() { mix[at].clamp(0.0, 1.0) } else { 0.0 };
            left[at] = x[0] * (1.0 - m) + wet[0] * m;
            right[at] = x[1] * (1.0 - m) + wet[1] * m;
        }
    }
}
