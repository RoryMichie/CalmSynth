//! The combulator: Surge XT's Combulator, three comb filters side by side with a noise exciter
//! that follows the sound, a tone control, and two pans, run at twice the rate
//! (calmsynth_dsp::surge::effects::combulator has how). Global when made, and not late.
//!
//! Its controls, and how a Surge patch's stored values become them:
//!
//! * extra noise: Surge's percent as 0 to 1.
//! * frequency 1: hertz, `440 * 2^(v / 12)` of Surge's semitones (Surge's Center, or Frequency 1
//!   where both others are extended), 0.5 Hz to 25 kHz.
//! * offset 2, offset 3: semitones from frequency 1, as Surge stores them, -60 to 60; or, with
//!   "comb 2 absolute" or "comb 3 absolute" on (Surge's extended range for Offset 2 or 3, which
//!   turns it into Frequency 2 or 3), "frequency 2" or "frequency 3" in hertz, `440 * 2^(v / 12)`.
//! * feedback: Surge's percent as -1 to 1.
//! * tone: Surge's percent as -1 to 1; Surge's Tone deactivated is "tone filter" off.
//! * gain 1, 2, 3: a multiplier, Surge's amplitude (held to 0 to 2) cubed: its default 0.7937 is
//!   0.5, -6 dB.
//! * pan 2, pan 3: Surge's percent as -1 to 1.
//! * mix: Surge's percent as 0 to 1.
//!
//! Where it differs from Surge: its noise is its own (the dsp file's header).
//!
//! Tested in calmsynth_dsp::surge::effects::combulator and testing/tests/surge_effects_filters.rs.

use std::sync::Arc;

use calmsynth_dsp::surge::effects::combulator::{Combulator, Settings};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// Surge XT's Combulator.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeCombulator {
    pub noise: f32,
    /// Comb 1's frequency in hertz.
    pub frequency: f32,
    /// Combs 2 and 3: an offset in semitones from comb 1, or where absolute, a frequency in hertz.
    pub others: [f32; 2],
    pub absolute: [bool; 2],
    pub feedback: f32,
    pub tone: f32,
    pub tone_on: bool,
    pub gain: [f32; 3],
    pub pan: [f32; 2],
    pub mix: f32,
}

impl SurgeCombulator {
    pub const AUDIO: usize = 0;
    pub const NOISE: usize = 1;
    pub const FREQUENCY: usize = 2;
    /// Comb 2's offset or frequency; comb 3's is the next.
    pub const OTHER: usize = 3;
    pub const FEEDBACK: usize = 5;
    pub const TONE: usize = 6;
    /// Comb 1's gain; combs 2 and 3's are the next two.
    pub const GAIN: usize = 7;
    /// Comb 2's pan; comb 3's is the next.
    pub const PAN: usize = 10;
    pub const MIX: usize = 12;
}

impl Default for SurgeCombulator {
    /// Surge's defaults: comb 1 at C4 (261.63 Hz, 9 semitones under 440), the others a quarter
    /// semitone either side, feedback 75 percent, the tone in the middle, each comb at -6 dB, the
    /// others panned a quarter either way, all wet.
    fn default() -> Self {
        Self {
            noise: 0.0,
            frequency: 261.625_57,
            others: [0.25, -0.25],
            absolute: [false; 2],
            feedback: 0.75,
            tone: 0.0,
            tone_on: true,
            gain: [0.5; 3],
            pan: [0.25, -0.25],
            mix: 1.0,
        }
    }
}

fn semitones(hertz: f32) -> f32 {
    calmsynth_dsp::surge::filter::semitones_of(hertz)
}

struct CombulatorVoice {
    dsp: Combulator,
    absolute: [bool; 2],
}

impl ModuleSpec for SurgeCombulator {
    fn name(&self) -> &'static str {
        "effects/surge xt/combulator"
    }

    fn short_name(&self) -> &'static str {
        "combulator"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "comb 2 absolute", value: SettingValue::Switch(self.absolute[0]) },
            Setting { category: "", name: "comb 3 absolute", value: SettingValue::Switch(self.absolute[1]) },
            Setting { category: "", name: "tone filter", value: SettingValue::Switch(self.tone_on) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "comb 2 absolute" | "comb 3 absolute" => {
                let i = if name == "comb 2 absolute" { 0 } else { 1 };
                changed.absolute[i] = change.switch()?;
                // The comb stays where it was.
                if changed.absolute[i] != self.absolute[i] {
                    changed.others[i] = if changed.absolute[i] {
                        self.frequency * calmsynth_dsp::surge::note_to_pitch(self.others[i])
                    } else {
                        semitones(self.others[i]) - semitones(self.frequency)
                    };
                }
            }
            "tone filter" => changed.tone_on = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let other = |i: usize| {
            let (absolute, offset) = [("frequency 2", "offset 2"), ("frequency 3", "offset 3")][i];
            if self.absolute[i] {
                Input::parameter(absolute, self.others[i], Combines::Multiplies).unit("Hz").range(0.5, 25_087.707)
            } else {
                Input::parameter(offset, self.others[i], Combines::Adds)
                    .unit("semitones")
                    .range(-60.0, 60.0)
                    .depth(0.0, 12.0)
                    .nudged_by(0.25)
            }
        };
        vec![
            Input::audio("audio"),
            Input::parameter("extra noise", self.noise, Combines::Adds),
            Input::parameter("frequency 1", self.frequency, Combines::Multiplies).unit("Hz").range(0.5, 25_087.707),
            other(0),
            other(1),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("tone", self.tone, Combines::Adds).range(-1.0, 1.0).used(self.tone_on),
            Input::parameter("gain 1", self.gain[0], Combines::Multiplies).range(0.0, 8.0),
            Input::parameter("gain 2", self.gain[1], Combines::Multiplies).range(0.0, 8.0),
            Input::parameter("gain 3", self.gain[2], Combines::Multiplies).range(0.0, 8.0),
            Input::parameter("pan 2", self.pan[0], Combines::Adds).range(-1.0, 1.0),
            Input::parameter("pan 3", self.pan[1], Combines::Adds).range(-1.0, 1.0),
            Input::parameter("mix", self.mix, Combines::Adds),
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
        Each::<CombulatorVoice>::memory(voices) + voices * Combulator::memory()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let mut seed = 0u64;
        Each::build(numbering.count, || {
            seed += 1;
            CombulatorVoice { dsp: Combulator::new(config.sample_rate, self.tone_on, seed), absolute: self.absolute }
        })
    }
}

impl Voice for CombulatorVoice {
    /// A voice let go, or heard again after standing still, forgets what rings.
    fn ended(&mut self) {
        self.dsp.clear();
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type C = SurgeCombulator;
        let sound = inputs.stereo(C::AUDIO);
        let [left, right] = outputs.stereo(0);
        let unused = Settings {
            noise: 0.0,
            frequency: [0.0; 3],
            feedback: 0.0,
            tone: 0.0,
            gain: [0.0; 3],
            pan2: 0.0,
            pan3: 0.0,
            mix: 0.0,
        };
        for at in 0..sound[0].len() {
            let x = [sound[0][at], sound[1][at]];
            let settings = if self.dsp.at_block_start() {
                let first = semitones(inputs.mono(C::FREQUENCY)[at]);
                let other = |i: usize| {
                    let v = inputs.mono(C::OTHER + i)[at];
                    if self.absolute[i] { semitones(v) } else { first + v }
                };
                Settings {
                    noise: inputs.mono(C::NOISE)[at],
                    frequency: [first, other(0), other(1)],
                    feedback: inputs.mono(C::FEEDBACK)[at],
                    tone: inputs.mono(C::TONE)[at],
                    gain: [0, 1, 2].map(|i| inputs.mono(C::GAIN + i)[at]),
                    pan2: inputs.mono(C::PAN)[at],
                    pan3: inputs.mono(C::PAN + 1)[at],
                    mix: inputs.mono(C::MIX)[at],
                }
            } else {
                unused
            };
            let [l, r] = self.dsp.next(x, &settings);
            left[at] = l;
            right[at] = r;
        }
    }
}
