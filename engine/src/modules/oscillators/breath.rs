//! The breath, which blows a tube (filters/tube.rs): it hears the wave that comes back from the
//! tube at its "back" input and gives the wave that goes in. What blows is a reed, as a
//! clarinet's, or a jet of air across an edge, as a flute's: one nonlinear function in a loop with
//! a linear tube, after McIntyre, Schumacher, and Woodhouse (1983), as the Synthesis ToolKit has
//! it, the curves in calmsynth_dsp::tube. Blown harder, the tube overblows of itself.
//!
//! It is per voice. It blows while the key is held, starting and stopping over its tongue as a
//! player's does, so a breath and a tube sound with no envelope, and an envelope into the pressure
//! shapes it further; it holds its voice while the breath is still stopping. The bow shares the
//! tongue. The player wires the cycle: the breath's output into the tube's audio input, the tube's
//! "back" output into the breath's "back" input; the patch delays the closing connection by a
//! sample (docs/engine/graph.md), and the tube is made a sample shorter for it.
//!
//! On a tube at 220 Hz, a reed on a closed tube speaks from a pressure of about 0.4, plays from
//! 0.5, and overblows and chokes beyond 1.5; patches/clarinet.calmsynth is in tune within a cent,
//! its third harmonic 6 dB under the first and its second 35 dB under. A jet on an open tube
//! speaks from 0.6, is 13 cents flat at 0.7 and 27 sharp at 0.85, chokes from about 0.9, and plays
//! the octave with a jet of 0.3; its second harmonic is about 37 dB under the first, as the
//! ToolKit's flute gives. patches/flute.calmsynth (bell 3000 Hz) is 10 cents flat, breathy, and
//! odd in its harmonics.
//!
//! Tested in testing/tests/wind.rs: a jet with no tube giving no constant however many notes; a
//! reed on a closed tube and a jet on an open one at the note with their harmonics, the jet's
//! octave, and each choking; the tube ringing down and the voice let go; and the loop the same in
//! any blocks and as the reference. Two ignored surveys, `print_the_jet` and `print_the_bow`,
//! print them across their settings. Random patches include tubes and breaths.
//!
//! Open: the jet gives little of the even harmonics, where a real flute's are strong; Verge's jet
//! (calmsynth_dsp::tube::jet_switch), or a jet with an offset of its own, would be fuller. A
//! reed's stiffness as an input. A brass player's lips.

use std::sync::Arc;

use calmsynth_dsp::line::Line;
use calmsynth_dsp::tube::{Bore, jet, reed_reflection};

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::modules::random::{draw, seed};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// What blows: a reed, as a clarinet's, or a jet of air across an edge, as a flute's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreathKind {
    Reed,
    Jet,
}

const KINDS: [BreathKind; 2] = [BreathKind::Reed, BreathKind::Jet];

/// A breath, which blows a tube: it hears what comes back from the tube at its "back" input,
/// and gives the wave that goes in. It blows while the key is held, at its pressure, rising and
/// falling over its tongue. A reed reflects the returning wave
/// by how far the pressure across it has it open (calmsynth_dsp::tube::reed_reflection); a jet
/// is bent by the returning wave and switches sides across the edge after its travel time,
/// which is a share of the tube's period, shorter as the breath is harder, so that a flute
/// blown harder jumps the octave. Noise is turbulence in the breath.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    pub kind: BreathKind,
    /// Where the pressure rests, as a share of what shuts the reed. The same number blows either
    /// kind: a reed speaks from about 0.4, a jet from about 0.6.
    pub pressure: f32,
    /// The turbulence, as a share of the pressure, held from 0 to 1.
    pub noise: f32,
    /// Where the pitch rests, in semitones from the note, for the jet's travel time; best left at
    /// the tube's.
    pub pitch: f32,
    /// The jet's travel time as a share of the tube's period, exact at a pressure of 0.625 (a
    /// jet's pressure of 1) and shorter as the pressure rises. 0.55 lands within 15 cents of the
    /// note at a pressure of 0.7; 0.3 plays the octave.
    pub jet: f32,
    /// The lowest note the jet is made for, in hertz, from 5 to 1000, which sets the lines it
    /// keeps.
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

/// How long the breath takes to start and to stop, in seconds, as a tongue does; and the bow to
/// land and lift.
pub(super) const TONGUE: f32 = 0.015;

/// What a jet's pressure is times the input's: the Synthesis ToolKit blows its flute at about
/// 1.1 to 1.3, where its reed shuts at 1, and the jet's curve is flat near 0.58 and clipped
/// past 1.4; so a pressure of 0.7 blows either.
const JET_PRESSURE: f32 = 1.6;

/// How far the breath's turbulence stirs the jet at any noise while it blows, as the instrument
/// kit's does: 60 dB under full scale, not heard, and what a tube begins from, as the jet's rest
/// is taken away and does not kick it.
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
                        // period; and half of what returns reflected there, so that the wave
                        // turns over at both ends and one trip is a cycle.
                        // What returns is high passed at 10 Hz, so that it has no offset, as the
                        // ToolKit has it, and the pressure alone sets where on its curve the jet
                        // works, and so its register.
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
                        // Shorter as the breath is harder by the square root, as a jet's speed
                        // goes with the root of the pressure behind it: the pitch rises about 40
                        // cents over the playing range, as a flute's does, where shortening in
                        // proportion gives 160 cents, too much to play.
                        let travel = share * period * (1.0 / blown.max(0.1)).sqrt();
                        let line = &mut self.jets[channel];
                        let arrived = line.read(travel);
                        line.push(bent);
                        let steady_line = &mut self.steadies[channel];
                        let steady = steady_line.read(travel);
                        steady_line.push((finite(pressure[at]) * self.blow).clamp(0.0, 4.0) * JET_PRESSURE);
                        // A steady jet makes no sound, so where it rests on its curve, at the
                        // breath's pressure without its turbulence, is taken away: else, with
                        // nothing coming back, each voice gives a constant up to full scale,
                        // which a chord adds past it. It is taken as long ago as the jet's own,
                        // so a breath beginning gives no step either, and a tube begins from the
                        // stir. The jet hears only what returns, high passed, so in a tube
                        // nothing else changes: the flute patch's odd harmonics are within
                        // 0.1 dB, its pitch within 0.3 cents, and its envelope within 0.5 dB
                        // from 0.1 s on of the jet with its rest left in.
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
