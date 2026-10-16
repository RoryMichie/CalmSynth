//! The tube.

use std::sync::Arc;

use calmsynth_dsp::line::Line;
use calmsynth_dsp::tube::{Bore, Mouth};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// A tube's bore (calmsynth_dsp::tube::Bore): what is put in at the mouth comes back from the
/// bell after the trip there and back, turned over, duller by the bell and weaker by the decay,
/// on its "back" output, for whatever blows the tube; and what the bell lets out is its sound.
/// Closed at the mouth its pitch is a clarinet's, c / 4L, with the odd harmonics; open, a
/// flute's, c / 2L. Its pitch is the note the tube plays with a breath in a loop with it; a
/// breath's reed pulls that a little flat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tube {
    pub mouth: Mouth,
    pub pitch: f32,
    /// Seconds the tube rings for 60 dB left alone.
    pub decay: f32,
    /// The bell's cutoff, in hertz: below it the bell reflects, above it lets out.
    pub bell: f32,
    /// The lowest note it can play, in hertz, which sets the line it keeps.
    pub lowest: f32,
}

const MOUTHS: [Mouth; 2] = [Mouth::Closed, Mouth::Open];

impl Tube {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const DECAY: usize = 2;
    pub const BELL: usize = 3;
    /// The outputs: the sound at the bell, and what comes back to the mouth.
    pub const SOUND: usize = 0;
    pub const BACK: usize = 1;
}

impl Default for Tube {
    fn default() -> Self {
        Self {
            mouth: Mouth::Closed,
            pitch: 0.0,
            decay: 0.3,
            bell: 1500.0,
            lowest: 20.0,
        }
    }
}

/// Below this amplitude a tube no longer holds its voice: 90 dB under full scale.
const HELD_ABOVE: f32 = 3.2e-5;

struct TubeVoice {
    bores: [Bore; 2],
    /// Whether the right bore is the left, having heard the same in every bit since it was last
    /// still; while it is, only the left is run, and its sound copied.
    alike: bool,
    /// For each channel, how many samples since its sound was last loud enough to hear; and
    /// within how many it is taken to ring still, two periods of its lowest note.
    quiet_for: [u32; 2],
    rings_within: u32,
    /// Samples since the key was let go, and the decay last heard, in seconds.
    released: u32,
    rings: f32,
    rate: f32,
}

impl ModuleSpec for Tube {
    fn name(&self) -> &'static str {
        "tube"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "mouth",
                value: SettingValue::Choice {
                    chosen: MOUTHS.iter().position(|&m| m == self.mouth).unwrap_or(0),
                    options: options::MOUTHS,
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
        match name {
            "mouth" => Ok(Arc::new(Self {
                mouth: MOUTHS[change.choice(options::MOUTHS)?],
                ..*self
            })),
            "lowest" => match change.number()? {
                hertz if (5.0..=1000.0).contains(&hertz) => Ok(Arc::new(Self {
                    lowest: hertz as f32,
                    ..*self
                })),
                _ => Err(EditError::OutOfRange),
            },
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0),
            Input::parameter("decay", self.decay, Combines::Adds)
                .unit("seconds")
                .depth(0.0, 0.2)
                .nudged_by(0.05),
            Input::parameter("bell", self.bell, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 500.0)
                .nudged_by(100.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio"), Output::audio("back")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        let rate = config.sample_rate as f32;
        let line = Line::storage_len(Bore::longest(self.lowest, rate)) * size_of::<f32>();
        Each::<TubeVoice>::memory(voices) + voices * 2 * line
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, || TubeVoice {
            bores: [
                Bore::new(self.lowest, rate, self.mouth),
                Bore::new(self.lowest, rate, self.mouth),
            ],
            alike: true,
            quiet_for: [u32::MAX; 2],
            rings_within: (2.0 * rate / self.lowest.max(1.0)).ceil() as u32,
            released: 0,
            rings: 0.0,
            rate,
        })
    }
}

impl Voice for TubeVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Tube::AUDIO);
        let pitch = inputs.stereo(Tube::PITCH);
        let decay = inputs.mono(Tube::DECAY);
        let bell = inputs.mono(Tube::BELL);
        let span = inputs.span();
        self.released = if note.gate { 0 } else { self.released.saturating_add(span as u32) };
        if let Some(&decay) = decay.last() {
            self.rings = if decay.is_finite() { decay.clamp(0.001, 1000.0) } else { 1000.0 };
        }
        let alike = crate::modules::same(sound[0], sound[1]) && crate::modules::same(pitch[0], pitch[1]);
        if self.alike && !alike {
            let [left, right] = &mut self.bores;
            right.copy_from(left);
            self.quiet_for[1] = self.quiet_for[0];
            self.alike = false;
        }
        let channels = if self.alike { 1 } else { 2 };
        for channel in 0..channels {
            let bore = &mut self.bores[channel];
            let [heard, back] = outputs.channel_pair(Tube::SOUND, Tube::BACK, channel);
            for at in 0..span {
                let (returned, out) = bore.next(sound[channel][at], pitch[channel][at], decay[at], bell[at]);
                heard[at] = out;
                back[at] = returned;
            }
            let quiet = &mut self.quiet_for[channel];
            *quiet = match heard.iter().rposition(|out| out.abs() >= HELD_ABOVE) {
                Some(last) => (heard.len() - 1 - last) as u32,
                None => quiet.saturating_add(heard.len() as u32),
            };
        }
        if self.alike {
            for port in [Tube::SOUND, Tube::BACK] {
                let [left, right] = outputs.stereo(port);
                right.copy_from_slice(left);
            }
        }
    }

    /// While it rings on after its key: until it has been 90 dB under full scale for two
    /// periods of its lowest note, and for no longer than one and a half of its decay.
    fn holds(&self) -> bool {
        let longest = 1.5 * f64::from(self.rings) * f64::from(self.rate);
        let quiet = if self.alike { self.quiet_for[0] } else { self.quiet_for[0].min(self.quiet_for[1]) };
        f64::from(self.released) < longest && quiet < self.rings_within
    }

    fn ended(&mut self) {
        for bore in &mut self.bores {
            bore.clear();
        }
        self.quiet_for = [u32::MAX; 2];
        self.alike = true;
    }
}
