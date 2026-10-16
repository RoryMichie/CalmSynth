//! Parts of instruments that push back: a tube (docs/modules/filters/tube.md), and a breath
//! that blows it (docs/modules/oscillators/breath.md). The breath sends a wave into the tube, and the tube sends back
//! what returns from its bell; connected both ways they are a cycle, which the patch closes with
//! one connection a sample late, and the tube is made a sample shorter for it. What blows is a
//! reed or a jet, one nonlinear function in the loop with a linear tube (McIntyre, Schumacher,
//! and Woodhouse, 1983): blown harder, the tube overblows of itself.

use std::sync::Arc;

use calmsynth_dsp::line::Line;
use calmsynth_dsp::tube::{Bore, Mouth, jet, reed_reflection};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::random::{draw, seed};
use crate::settings::{Setting, SettingChange, SettingValue, options};

// ── The tube ──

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

// ── The breath ──

/// What blows: a reed, as a clarinet's, or a jet of air across an edge, as a flute's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreathKind {
    Reed,
    Jet,
}

const KINDS: [BreathKind; 2] = [BreathKind::Reed, BreathKind::Jet];

/// A breath, which blows a tube: it hears what comes back from the tube at its "back" input,
/// and gives the wave that goes in. It blows while the key is held, at its pressure, rising and
/// falling over 15 ms as a tongue starts and stops a note. A reed reflects the returning wave
/// by how far the pressure across it has it open (calmsynth_dsp::tube::reed_reflection); a jet
/// is bent by the returning wave and switches sides across the edge after its travel time,
/// which is a share of the tube's period, shorter as the breath is harder, so that a flute
/// blown harder jumps the octave. Noise is turbulence in the breath.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    pub kind: BreathKind,
    /// Where the pressure rests, as a share of what shuts the reed.
    pub pressure: f32,
    pub noise: f32,
    /// Where the pitch rests, for the jet's travel time.
    pub pitch: f32,
    /// The jet's travel time as a share of the tube's period, at a pressure of a half.
    pub jet: f32,
    /// The lowest note the jet is made for, in hertz, which sets the line it keeps.
    pub lowest: f32,
}

impl Breath {
    pub const PRESSURE: usize = 0;
    pub const BACK: usize = 1;
    pub const NOISE: usize = 2;
    pub const PITCH: usize = 3;
    pub const JET: usize = 4;
}

impl Default for Breath {
    fn default() -> Self {
        Self {
            kind: BreathKind::Reed,
            pressure: 0.7,
            noise: 0.05,
            pitch: 0.0,
            jet: 0.55,
            lowest: 20.0,
        }
    }
}

/// How long the breath takes to start and to stop, in seconds.
const TONGUE: f32 = 0.015;

/// What a jet's pressure is times the input's: the Synthesis ToolKit blows its flute at about
/// 1.1 to 1.3, where its reed shuts at 1, and the jet's curve is flat near 0.58 and clipped
/// past 1.4; so a pressure of 0.7 blows either.
const JET_PRESSURE: f32 = 1.6;

/// How far the breath's turbulence stirs the jet at any noise while it blows, as the instrument
/// kit's does: 60 dB under full scale, not heard, and what a tube begins from now that the jet's
/// rest is taken away and no longer kicks it.
const JET_STIR: f32 = 0.001;

struct BreathVoice {
    kind: BreathKind,
    /// How far the breath is on, from 0 to 1, and how far it moves a sample.
    blow: f32,
    step: f32,
    /// For each channel, the jet's travel, and the high pass that takes the offset out of
    /// what returns to it: its last input and output, and the pole.
    jets: [Line; 2],
    /// For each channel, where the jet rests, its steady breath, taken the same travel, so that
    /// what it gives is taken away as it arrives.
    steadies: [Line; 2],
    blocks: [(f32, f32); 2],
    block_pole: f32,
    random: u64,
    rate: f32,
}

impl ModuleSpec for Breath {
    fn name(&self) -> &'static str {
        "breath"
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        // The lowest sizes the jet's lines alone.
        if self.kind == BreathKind::Reed { vec!["lowest"] } else { Vec::new() }
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "kind",
                value: SettingValue::Choice {
                    chosen: KINDS.iter().position(|&k| k == self.kind).unwrap_or(0),
                    options: options::BREATHS,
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
            "kind" => Ok(Arc::new(Self {
                kind: KINDS[change.choice(options::BREATHS)?],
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
        let jet = self.kind == BreathKind::Jet;
        vec![
            Input::parameter("pressure", self.pressure, Combines::Adds)
                .range(0.0, 2.0)
                .depth(0.0, 0.3)
                .nudged_by(0.05),
            Input::audio("back"),
            Input::parameter("noise", self.noise, Combines::Adds)
                .depth(0.0, 0.1)
                .nudged_by(0.01),
            Input::pitch("pitch", self.pitch, 1.0).used(jet),
            Input::parameter("jet", self.jet, Combines::Adds)
                .range(0.05, 1.0)
                .depth(0.0, 0.1)
                .nudged_by(0.01)
                .used(jet),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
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
        Each::<BreathVoice>::memory(voices) + voices * 4 * line
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        let mut voice = 0;
        Each::build(numbering.count, || {
            let number = numbering.number(voice) + 1;
            voice += 1;
            BreathVoice {
                kind: self.kind,
                blow: 0.0,
                step: 1.0 / (TONGUE * rate).max(1.0),
                jets: [
                    Line::new(Bore::longest(self.lowest, rate)),
                    Line::new(Bore::longest(self.lowest, rate)),
                ],
                steadies: [
                    Line::new(Bore::longest(self.lowest, rate)),
                    Line::new(Bore::longest(self.lowest, rate)),
                ],
                blocks: [(0.0, 0.0); 2],
                block_pole: 1.0 - std::f32::consts::TAU * 10.0 / rate,
                random: seed(number),
                rate,
            }
        })
    }
}

impl Voice for BreathVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let pressure = inputs.mono(Breath::PRESSURE);
        let back = inputs.stereo(Breath::BACK);
        let noise = inputs.mono(Breath::NOISE);
        let pitch = inputs.stereo(Breath::PITCH);
        let jet_share = inputs.mono(Breath::JET);
        let [left, right] = outputs.stereo(0);
        let out = [left, right];
        let target = if note.gate { 1.0 } else { 0.0 };
        for at in 0..pressure.len() {
            // The tongue: on and off over TONGUE seconds, a straight line.
            self.blow += (target - self.blow).clamp(-self.step, self.step);
            // One draw a sample, for both sides, so that the sides alike give the same bits.
            let turbulence = draw(&mut self.random) as f32;
            let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
            let blown = (finite(pressure[at]) * self.blow).clamp(0.0, 4.0);
            let blown = blown * (1.0 + finite(noise[at]).clamp(0.0, 1.0) * turbulence);
            for channel in 0..2 {
                let returned = finite(back[channel][at]);
                let given = match self.kind {
                    BreathKind::Reed => {
                        let difference = returned - blown;
                        blown + difference * reed_reflection(difference)
                    }
                    BreathKind::Jet => {
                        // The Synthesis ToolKit's flute: the jet bent by half of what returns,
                        // turned over again at the open mouth, its travel time a share of the
                        // period, shorter as the breath is harder by the square root; and half
                        // of what returns reflected there, so that the wave turns over at both
                        // ends and one trip is a cycle.
                        // With no offset in it, as the ToolKit has it, so that the pressure
                        // alone sets where on its curve the jet works, and so its register.
                        let (last_in, last_out) = self.blocks[channel];
                        let temp = -returned - last_in + self.block_pole * last_out;
                        self.blocks[channel] = (-returned, temp);
                        // A jet works on its curve where a reed is shut: its pressure is the
                        // reed's times JET_PRESSURE, so that the one pressure input serves
                        // both, speaking from about a half and choking from about 0.9.
                        let blown = blown * JET_PRESSURE;
                        let bent = blown - 0.5 * temp + JET_STIR * self.blow * turbulence;
                        let hertz = pitch[channel][at];
                        let period = self.rate / if hertz.is_finite() { hertz.max(1.0) } else { 440.0 };
                        let share = finite(jet_share[at]).clamp(0.05, 1.0);
                        let travel = share * period * (1.0 / blown.max(0.1)).sqrt();
                        let line = &mut self.jets[channel];
                        let arrived = line.read(travel);
                        line.push(bent);
                        let steady_line = &mut self.steadies[channel];
                        let steady = steady_line.read(travel);
                        steady_line.push((finite(pressure[at]) * self.blow).clamp(0.0, 4.0) * JET_PRESSURE);
                        // A steady jet makes no sound, so where it rests on its curve, at the
                        // breath's pressure without its turbulence, is taken away (Rory, 4
                        // October 2026): with nothing coming back it gave a constant as large as
                        // full scale, which a chord added up. It is taken as long ago as the
                        // jet's own, so a breath beginning gives no step either, and a tube
                        // begins from the stir. The jet hears only what returns, high passed,
                        // so in a tube nothing else changes.
                        jet(arrived) - jet(steady) + 0.5 * temp
                    }
                };
                out[channel][at] = given;
            }
        }
    }

    /// While the breath is still stopping.
    fn holds(&self) -> bool {
        self.blow > 0.0
    }

    fn ended(&mut self) {
        self.blow = 0.0;
        for line in self.jets.iter_mut().chain(self.steadies.iter_mut()) {
            line.clear();
        }
        self.blocks = [(0.0, 0.0); 2];
    }
}

// ── The bow ──

/// A bow, which bows a string: it hears the string moving under it at its "string" input and
/// gives what the bow's friction adds to the string's motion, to be put into the string. The
/// string sticks to the bow until the difference between the bow's speed and its own tears it
/// loose, then slips, as Helmholtz found; the friction curve is the Synthesis ToolKit's,
/// `(|difference * slope| + 0.75)^-4` held to 1, the slope set by the force, from 5 at none to 1
/// at full. It bows while the key is held, landing and lifting over 15 ms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bow {
    /// The bow's speed, where the string's own motion is at full scale.
    pub velocity: f32,
    /// How hard the bow presses, from 0 to 1.
    pub force: f32,
}

impl Bow {
    pub const VELOCITY: usize = 0;
    pub const FORCE: usize = 1;
    pub const STRING: usize = 2;
}

impl Default for Bow {
    fn default() -> Self {
        Self {
            velocity: 0.5,
            force: 0.5,
        }
    }
}

struct BowVoice {
    /// How far the bow is down, from 0 to 1, and how far it moves a sample.
    down: f32,
    step: f32,
}

/// The friction between bow and string for a difference of `difference` in their speeds, by
/// `slope`, as the Synthesis ToolKit's BowTable has it.
#[inline]
fn friction(difference: f32, slope: f32) -> f32 {
    let bent = (difference * slope).abs() + 0.75;
    let bent = bent * bent;
    (1.0 / (bent * bent)).min(1.0)
}

impl ModuleSpec for Bow {
    fn name(&self) -> &'static str {
        "bow"
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::parameter("velocity", self.velocity, Combines::Adds)
                .range(0.0, 1.0)
                .depth(0.0, 0.1)
                .nudged_by(0.05),
            Input::parameter("force", self.force, Combines::Adds)
                .depth(0.0, 0.2)
                .nudged_by(0.05),
            Input::audio("string"),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<BowVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate as f32;
        Each::build(numbering.count, || BowVoice {
            down: 0.0,
            step: 1.0 / (TONGUE * rate).max(1.0),
        })
    }
}

impl Voice for BowVoice {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let velocity = inputs.mono(Bow::VELOCITY);
        let force = inputs.mono(Bow::FORCE);
        let string = inputs.stereo(Bow::STRING);
        let [left, right] = outputs.stereo(0);
        let out = [left, right];
        let target = if note.gate { 1.0 } else { 0.0 };
        for at in 0..velocity.len() {
            self.down += (target - self.down).clamp(-self.step, self.step);
            let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
            let speed = finite(velocity[at]) * self.down;
            let slope = 5.0 - 4.0 * finite(force[at]).clamp(0.0, 1.0);
            for channel in 0..2 {
                let difference = speed - finite(string[channel][at]);
                out[channel][at] = difference * friction(difference, slope) * self.down;
            }
        }
    }

    /// While the bow is still lifting.
    fn holds(&self) -> bool {
        self.down > 0.0
    }

    fn ended(&mut self) {
        self.down = 0.0;
    }
}
