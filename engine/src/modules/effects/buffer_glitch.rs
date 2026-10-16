//! The buffer glitch, short name "glitch": when a note begins, one period of the sound at the
//! note's pitch is caught, heard as it is caught, and then played over and over, so that the note
//! is the sound at that moment made a wave: in tune, a CD skipping on the note, and played as an
//! instrument, a synthesizer whose wave is whatever was sounding. The second time round, a
//! crossfade blends the sound still coming in into the start of what was caught, equal in power,
//! so the loop does not click. Each time round the loop may also fade (the feedback), darken (the
//! tone), and take in more of the sound (the input), so that with the feedback under 1 and the tone
//! low it is a plucked string, Karplus and Strong's, struck by what was caught.
//!
//! It is per voice when made: Buffr Glitch's eight voices are CalmSynth's voices. Its own envelope
//! opens with the key and closes after it, and holds the voice while it closes, so the release is
//! heard; it is an output too, to duck the dry sound with. It is not late.
//!
//! Ported from Robbert van der Helm's Buffr Glitch in NIH-plug (plugins/buffr_glitch,
//! GPL-3.0-or-later; CREDITS.md): its catch of a period, crossfade, and envelope. At its rests it
//! is Buffr Glitch, sample for sample. Where it differs:
//!
//! * Buffr Glitch multiplies its crossfade's milliseconds by the sample rate without dividing by
//!   1000, so any crossfade is held to the whole period: from 2 ms on, it always blends the whole
//!   second time round. Here 2 ms is 2 ms; a crossfade as long as the period, 0.5 s or more, is
//!   Buffr Glitch as it sounds.
//! * Its dry level and velocity sensitivity are not kept: the patch has its own gains, and the
//!   envelope output is there to duck the dry sound.
//! * The feedback, tone, input, and exact tuning are new, resting where it is Buffr Glitch. The
//!   feedback is a share each time round, not a decay time as the comb's is, as Buffr Glitch's loop
//!   is for ever.
//! * Its pitch is followed as it moves, where Buffr Glitch's is fixed when the key goes down; the
//!   catch is the period when the note began.
//!
//! Tested in testing/tests/glitch.rs: at its rests against Buffr Glitch's ring buffer copied line
//! for line, to the bit; at C6, 1046.5 Hz, whole samples 3.02 Hz flat, as Buffr Glitch is, exact
//! within 0.012 Hz, and through the tone at 15 kHz within 0.010 Hz; a feedback of 0.5 gone within
//! 4000 samples, the release holding the voice and then letting it go.

use std::sync::Arc;

use calmsynth_dsp::line::Line;

use crate::modules::dynamics::seconds_input;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

const TUNINGS: &[&str] = &["whole samples", "exact"];
/// A tone at or above this, in hertz, leaves the loop as it is.
const OPEN_TONE: f32 = 20_000.0;
/// The shortest period, in samples, the cubic reading the loop needs.
const SHORTEST: f32 = 3.0;

/// A buffer glitch. The tuning holds the period to whole samples, rounded up as Buffr Glitch's
/// is, or exact, read between samples by the cubic. The attack and release are in seconds to go
/// 60 dB of the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BufferGlitch {
    pub pitch: f32,
    pub crossfade: f32,
    pub attack: f32,
    pub release: f32,
    pub feedback: f32,
    pub tone: f32,
    pub input: f32,
    pub exact: bool,
    /// The lowest pitch the loop keeps, in hertz, 1 to 1000; it sizes the loop. At its rest of
    /// 2, half a second is caught, 96 kB a voice at 48 kHz.
    pub lowest: f32,
}

impl BufferGlitch {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const CROSSFADE: usize = 2;
    pub const ATTACK: usize = 3;
    pub const RELEASE: usize = 4;
    pub const FEEDBACK: usize = 5;
    pub const TONE: usize = 6;
    pub const INPUT: usize = 7;
    /// The envelope output.
    pub const ENVELOPE: usize = 1;
}

impl Default for BufferGlitch {
    /// Buffr Glitch's: its crossfade, attack, and release of 2 ms, the last two time constants as
    /// times to go 60 dB of the way, and its lowest note, MIDI's 0 two octaves down.
    fn default() -> Self {
        Self {
            pitch: 0.0,
            crossfade: 0.002,
            attack: 0.0138,
            release: 0.0138,
            feedback: 1.0,
            tone: OPEN_TONE,
            input: 0.0,
            exact: false,
            lowest: 2.0,
        }
    }
}

struct GlitchVoice {
    lines: [Line; 2],
    rate: f32,
    exact: bool,
    /// Samples since the note began, or since the module was built, and how many of them are the
    /// catch and the crossfade, worked out at the first.
    since: u64,
    caught: [u64; 2],
    blended: [u64; 2],
    level: f32,
    /// Each side's low pass.
    low: [f32; 2],
}

/// Samples the loop keeps, at `lowest` hertz.
fn longest(lowest: f32, config: &EngineConfig) -> usize {
    (config.sample_rate / f64::from(lowest)).ceil() as usize + 2
}

impl ModuleSpec for BufferGlitch {
    fn name(&self) -> &'static str {
        "buffer glitch"
    }

    fn short_name(&self) -> &'static str {
        "glitch"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "tuning",
                value: SettingValue::Choice {
                    chosen: self.exact as usize,
                    options: TUNINGS,
                },
            },
            Setting {
                category: "",
                name: "lowest",
                value: SettingValue::Number {
                    value: f64::from(self.lowest),
                    unit: "Hz",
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
            "tuning" => changed.exact = change.choice(TUNINGS)? == 1,
            "lowest" => match change.number()? {
                hertz if (1.0..=1000.0).contains(&hertz) => changed.lowest = hertz as f32,
                _ => return Err(EditError::OutOfRange),
            },
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0),
            seconds_input("crossfade", self.crossfade, 0.001),
            seconds_input("attack", self.attack, 0.001),
            seconds_input("release", self.release, 0.001),
            Input::parameter("feedback", self.feedback, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(-0.05, 0.05)
                .nudged_by(0.01),
            Input::parameter("tone", self.tone, Combines::Multiplies).unit("Hz"),
            Input::parameter("input", self.input, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![
            Output::audio("audio"),
            Output::mono("envelope", 0.0, 1.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let line = Line::storage_len(longest(self.lowest, config)) * size_of::<f32>();
        Each::<GlitchVoice>::memory(voices) + voices * 2 * line
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let longest = longest(self.lowest, config);
        Each::build(numbering.count, || GlitchVoice {
            lines: [Line::new(longest), Line::new(longest)],
            rate: config.sample_rate as f32,
            exact: self.exact,
            since: 0,
            caught: [0; 2],
            blended: [0; 2],
            level: 0.0,
            low: [0.0; 2],
        })
    }
}

/// What a time in seconds leaves of the way each sample: nothing for no time.
fn left_each_sample(seconds: f32, rate: f32) -> f32 {
    if seconds.is_nan() || seconds <= 0.0 {
        0.0
    } else {
        libm::powf(10.0, -3.0 / (seconds * rate))
    }
}

impl Voice for GlitchVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type G = BufferGlitch;
        let sound = inputs.stereo(G::AUDIO);
        // In hertz, the map having taken it from semitones.
        let pitch = inputs.stereo(G::PITCH);
        let [crossfade, attack, release, feedback, tone, input] =
            [G::CROSSFADE, G::ATTACK, G::RELEASE, G::FEEDBACK, G::TONE, G::INPUT]
                .map(|port| inputs.mono(port));
        let span = sound[0].len();
        let mut envelope = [0.0f32; crate::module::CHUNK];
        for (at, level) in envelope[..span].iter_mut().enumerate() {
            let (target, time) = if note.gate { (1.0, attack[at]) } else { (0.0, release[at]) };
            self.level = target + (self.level - target) * left_each_sample(time, self.rate);
            *level = self.level;
        }
        let [left, right] = outputs.stereo(0);
        for (channel, heard) in [left, right].into_iter().enumerate() {
            let line = &mut self.lines[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                let since = self.since + at as u64;
                let mut period = (self.rate / pitch[channel][at].max(1.0)).clamp(SHORTEST, line.longest() - 1.0);
                if since == 0 {
                    // The catch is a whole number of samples, as Buffr Glitch's is.
                    self.caught[channel] = period.ceil() as u64;
                    let fade = (crossfade[at].max(0.0) * self.rate).ceil() as u64;
                    self.blended[channel] = fade.min(self.caught[channel]);
                }
                let x = sound[channel][at];
                let fc = tone[at];
                let open = !(fc < OPEN_TONE);
                let a = if open {
                    1.0
                } else {
                    let a = 1.0 - libm::expf(-std::f32::consts::TAU * fc.max(1.0) / self.rate);
                    // a = 1 - exp(-2 pi tone / rate). The low pass delays the loop's fundamental,
                    // at w = 2 pi / period, by atan2((1 - a) sin w, 1 - (1 - a) cos w) / w
                    // samples; the period is shortened by as much, so the loop stays in tune
                    // (3.70 Hz flat at C6 through a tone of 15 kHz without it).
                    let w = std::f32::consts::TAU / period;
                    let k = 1.0 - a;
                    let phase = libm::atan2f(k * libm::sinf(w), 1.0 - k * libm::cosf(w));
                    period = (period - phase / w).max(SHORTEST);
                    a
                };
                if !self.exact {
                    period = period.ceil();
                }
                let caught = self.caught[channel];
                let y = if since < caught {
                    x
                } else {
                    let back = line.read(period - 1.0);
                    let low = &mut self.low[channel];
                    *low = if open { back } else { *low + a * (back - *low) };
                    let looped = feedback[at] * *low + input[at] * x;
                    // The crossfade, equal in power: x sqrt(1 - t) + looped sqrt(t).
                    let into = since - caught;
                    let blended = self.blended[channel];
                    if into < blended {
                        let t = into as f32 / (blended.max(2) - 1) as f32;
                        x * libm::sqrtf(1.0 - t) + looped * libm::sqrtf(t)
                    } else {
                        looped
                    }
                };
                let y = if y.is_finite() { y } else { 0.0 };
                line.push(y);
                *out = y * envelope[at];
            }
        }
        self.since += span as u64;
        outputs.mono(G::ENVELOPE).copy_from_slice(&envelope[..span]);
    }

    fn note_on(&mut self, _: bool) {
        self.since = 0;
        self.level = 0.0;
        self.low = [0.0; 2];
    }

    /// Held while the envelope is above 60 dB down, so the release is heard.
    fn holds(&self) -> bool {
        self.level > 0.001
    }

    fn ended(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.level = 0.0;
        self.low = [0.0; 2];
    }
}
