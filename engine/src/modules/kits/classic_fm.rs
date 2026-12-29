//! The classic FM kit: a DX7-style FM synthesizer in one module, under its own laws or the
//! DX7's. Under its own, it has a chosen number of operators, each reading a wave at a ratio of
//! the note or at a fixed frequency, and sending its output into the phase of an operator below
//! it or to the kit's output; any operator may be fed back from itself or any other. There are
//! no fixed algorithms: the destination and feedback-from settings express every DX7
//! algorithm's modulation paths, and each operator's phase input and output reach the rest.
//! Envelopes are outside it, one connected to each operator's index; the DX7's rate and level
//! scaling are whatever is connected to those. Per voice; a new kit is two operators as a stack.
//! Its short name is "FM".
//!
//! It is one module, not a patch of oscillators, so that nothing is on a cycle: operators as
//! separate modules would put every feedback loop on a cycle, which runs a sample at a time at
//! 50 to 70 ns a sample a voice (docs/engine/planning.md); inside the kit the operators run top
//! down in one loop and feedback is a one-sample history. The one trap left is cabling one of the
//! kit's operator outputs into one of its own phase inputs, which is a cycle and runs at its
//! price; routing within the kit is free only when the settings do it.
//!
//! Under the DX7's laws (engine/src/modules/kits/dx7.rs) it is a DX7 voice: six operators in one
//! of its 32 algorithms, each with the DX7's envelope, output level, keyboard scaling, velocity,
//! and frequency, and its pitch envelope, every input in the DX7's own numbers, 0 to 99 and the
//! like. Those are inputs rather than natural units (docs/principles.md) because each law is a
//! table or a sum of whole numbers on them, and a level in decibels would have to be rounded back
//! to its step to sound the same; the DX7 flow (flows/README.md, section 2) shows them as the
//! panel does. The DX7's LFO, one for the whole instrument, is the DX7 LFO module
//! (engine/src/modules/modulators/dx7_lfo.rs), whose wave and fade come in. With grit, the kit
//! works its sine and levels in whole numbers as the Mark I does.
//!
//! Tested in testing/tests/fm.rs: the sine oscillator to the bit, Bessel sidebands, the saw,
//! pulses, organs, and Shepard tone their harmonics and no aliasing to speak of, fixed
//! operators, feedback, the operators setting, saving, and any blocks; in testing/tests/dx7.rs,
//! the DX7's laws to Dexed's own code, routing, grit, and a voice within 0.1 dB of Dexed;
//! testing/tests/allocation.rs holds both laws to their declared memory.
//!
//! Open: the eight waves are as remembered, not checked against a TX81Z; whether a kit should
//! hold its own envelopes, for the DX7's rate and level scaling, outside the DX7's laws; under
//! the DX7's laws a fixed operator ignores the pitch input, and so the pitch wheel, where the
//! DX7 bends it.

use std::sync::Arc;

use calmsynth_dsp::oscillator::{Phase, apart, blep, offset_of, share, sin_of_phase, step_of};

use super::dx7::{self, Algorithm, Envelope, PitchEnvelope};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing, lasting, lasting_options,
};
use crate::modules::Retrigger;
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The most operators the setting takes: a guard against a slip of the keyboard, not a bound of
/// the kit's own, as the splitter's bands have.
pub const MOST_OPERATORS: usize = 1024;

/// The waves an operator may read. First the TX81Z's eight, from memory of that instrument: the
/// sine; the sine squared, keeping its sign; the sine's first half alone; that squared; the sine
/// at twice the rate over the first half alone, and nothing over the second; that squared,
/// keeping its sign; the same doubled sine with its second quarter turned up, so two bumps; and
/// those bumps squared.
///
/// Then the kit's own. The saw, rising through 0 where the cycle begins as the sine does, and
/// pulses high for a half, a quarter, and a tenth of the cycle: each pulse is 1 while high and
/// sits low enough for the rest that its average is 0, -w / (1 - w) for a width w, so a narrow
/// pulse is a quiet one and puts no offset on the output; the jumps of all four smoothed by
/// polyBLEP, as the VA oscillator's are, from how far the phase was read on since the sample
/// before, modulation and all. Two organs, sines at harmonics as a tonewheel organ's drawbars set
/// them, all pulled out: 8', 4', 2 2/3', and 2', harmonics 1 to 4; and those with 1 3/5', 1 1/3',
/// and 1', harmonics 1 to 6 and 8. And a Shepard tone's spectrum: sines at six octaves of the
/// pitch, harmonics 1 to 32, weighted by a raised cosine across them, loudest at the third and
/// fourth octaves up and faint at either end, so that which octave the note is in is ambiguous.
/// Its envelope moves with the pitch, as a wave's must; the endless rise of a Shepard tone needs
/// an envelope held still in hertz, which the filter wheel gives. A harmonic of an organ or
/// Shepard tone at or above half the sample rate is left out, so they do not alias. Each is
/// scaled so its peak is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wave {
    Sine,
    SineSquared,
    HalfSine,
    HalfSineSquared,
    DoubleSine,
    DoubleSineSquared,
    DoubleBumps,
    DoubleBumpsSquared,
    Saw,
    Square,
    QuarterPulse,
    TenthPulse,
    Organ,
    FullOrgan,
    Shepard,
}

/// The waves, in the order the wave setting lists them.
const WAVES: [Wave; 15] = [
    Wave::Sine,
    Wave::SineSquared,
    Wave::HalfSine,
    Wave::HalfSineSquared,
    Wave::DoubleSine,
    Wave::DoubleSineSquared,
    Wave::DoubleBumps,
    Wave::DoubleBumpsSquared,
    Wave::Saw,
    Wave::Square,
    Wave::QuarterPulse,
    Wave::TenthPulse,
    Wave::Organ,
    Wave::FullOrgan,
    Wave::Shepard,
];

/// The organ's harmonics, each at full strength, and one over the peak of their sum.
const ORGAN: [(u64, f32); 4] = [(1, 1.0), (2, 1.0), (3, 1.0), (4, 1.0)];
const ORGAN_SCALE: f32 = 1.0 / 3.232_385;
const FULL_ORGAN: [(u64, f32); 7] = [(1, 1.0), (2, 1.0), (3, 1.0), (4, 1.0), (5, 1.0), (6, 1.0), (8, 1.0)];
const FULL_ORGAN_SCALE: f32 = 1.0 / 5.226_131;
/// The Shepard tone's octaves, each weighted sin^2(pi (j + 1) / 7) for octave j from 0.
const SHEPARD: [(u64, f32); 6] =
    [(1, 0.188_255), (2, 0.611_260), (4, 0.950_484), (8, 0.950_484), (16, 0.611_260), (32, 0.188_255)];
const SHEPARD_SCALE: f32 = 1.0 / 1.893_622;

/// Sines at whole harmonics of a phase, those at or above half the sample rate left out, where
/// the phase moves `dt` of a cycle a sample; each harmonic's phase is the phase times it, exactly.
#[inline(always)]
fn harmonics(phase: Phase, dt: f64, parts: &[(u64, f32)], scale: f32) -> f32 {
    let mut sum = 0.0;
    for &(h, weight) in parts {
        if h as f64 * dt < 0.5 {
            sum += weight * sin_of_phase(phase.wrapping_mul(h));
        }
    }
    sum * scale
}

/// A pulse high, at 1, for a share `width` of the cycle from its start, and low enough for the
/// rest that its average is 0; its two jumps smoothed by polyBLEP.
#[inline(always)]
fn pulse(t: f64, dt: f64, width: f64) -> f64 {
    let low = -width / (1.0 - width);
    let plain = if t < width { 1.0 } else { low };
    // The jump is 1 - low; blep corrects one of 2.
    let half_jump = 0.5 * (1.0 - low);
    let after = t - width;
    plain + half_jump * (blep(t, dt) - blep(after - after.floor(), dt))
}

impl Wave {
    /// The wave at a phase, from -1 to 1, where the phase moved `dt` of a cycle since the sample
    /// before, from 0 to 0.5; a `dt` of 0 smooths nothing.
    #[inline(always)]
    fn at(self, phase: Phase, dt: f64) -> f32 {
        // The first half of the cycle is where the phase, taken as signed, is not negative.
        let first_half = (phase as i64) >= 0;
        match self {
            Wave::Saw => {
                let t = share(phase.wrapping_add(1 << 63));
                (2.0 * t - 1.0 - blep(t, dt)) as f32
            }
            Wave::Square => pulse(share(phase), dt, 0.5) as f32,
            Wave::QuarterPulse => pulse(share(phase), dt, 0.25) as f32,
            Wave::TenthPulse => pulse(share(phase), dt, 0.1) as f32,
            Wave::Organ => harmonics(phase, dt, &ORGAN, ORGAN_SCALE),
            Wave::FullOrgan => harmonics(phase, dt, &FULL_ORGAN, FULL_ORGAN_SCALE),
            Wave::Shepard => harmonics(phase, dt, &SHEPARD, SHEPARD_SCALE),
            Wave::Sine => sin_of_phase(phase),
            Wave::SineSquared => {
                let s = sin_of_phase(phase);
                s * s.abs()
            }
            Wave::HalfSine => {
                if first_half {
                    sin_of_phase(phase)
                } else {
                    0.0
                }
            }
            Wave::HalfSineSquared => {
                if first_half {
                    let s = sin_of_phase(phase);
                    s * s
                } else {
                    0.0
                }
            }
            Wave::DoubleSine => {
                if first_half {
                    sin_of_phase(phase << 1)
                } else {
                    0.0
                }
            }
            Wave::DoubleSineSquared => {
                if first_half {
                    let s = sin_of_phase(phase << 1);
                    s * s.abs()
                } else {
                    0.0
                }
            }
            Wave::DoubleBumps => {
                if first_half {
                    sin_of_phase(phase << 1).abs()
                } else {
                    0.0
                }
            }
            Wave::DoubleBumpsSquared => {
                if first_half {
                    let s = sin_of_phase(phase << 1);
                    s * s
                } else {
                    0.0
                }
            }
        }
    }
}

/// What an operator's output goes into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    /// The kit's output, as a carrier.
    Output,
    /// The phase of an operator below it, from 0, as a modulator.
    Operator(usize),
}

/// One operator, as its spec has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Operator {
    /// Where the ratio rests, in times the kit's pitch; used unless the operator is fixed.
    pub ratio: f32,
    /// Where the frequency rests, in hertz; used when the operator is fixed.
    pub frequency: f32,
    /// Where the index rests: the amplitude of the operator's output, the peak phase deviation
    /// in radians where it feeds another operator (the modulation index of the literature, so 1
    /// gives about two significant sidebands either side), and the gain where it feeds the
    /// output. "Index" rather than "level", as a level reads as decibels.
    pub index: f32,
    /// Where the feedback rests, in radians, of what the feedback source gave.
    pub feedback: f32,
    /// Whether the operator plays its frequency rather than its ratio of the pitch.
    pub fixed: bool,
    /// Every non-feedback path on the DX7 runs from a higher-numbered operator to a lower one, so
    /// a destination below covers every algorithm's paths but those where one operator feeds two
    /// (algorithms 19 and 20 among them); for those, a second operator at the same ratio and
    /// index, or the operator's output cabled onward.
    pub destination: Destination,
    /// The operator whose last two outputs, averaged, are fed back into this one's phase, from
    /// 0; itself where it is its own number. Above or below, this makes the DX7's odd algorithms
    /// plain: algorithm 4 is a chain 6, 5, 4 with operator 6 fed back from operator 4. The DX7
    /// has one feedback path an algorithm; here every operator may have one.
    pub feedback_from: usize,
    pub wave: Wave,
}

impl Operator {
    /// A carrier at the pitch, at full index, fed back from itself and not at all.
    pub fn carrier() -> Self {
        Self {
            ratio: 1.0,
            frequency: 440.0,
            index: 1.0,
            feedback: 0.0,
            fixed: false,
            destination: Destination::Output,
            feedback_from: 0,
            wave: Wave::Sine,
        }
    }
}

/// The laws a kit plays by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Laws {
    /// Its own: each operator's ratio or frequency, index, and feedback as its inputs say, its
    /// routing as its settings say, and its envelopes outside it.
    Free,
    /// The DX7's: six operators in one of its 32 algorithms, each with its own envelope, output
    /// level, scaling, and frequency in the DX7's numbers, with its pitch envelope and LFO inside
    /// (engine/src/modules/kits/dx7.rs). Choosing it makes six operators, and leaves only each
    /// operator's wave among the settings, and grit.
    Dx7,
}

/// One of a DX7 operator's inputs: its part of the name after "operator N", the lowest and
/// highest it takes, and where it rests, as the DX7's initial voice has it.
struct Dx7Part {
    name: &'static str,
    lowest: f32,
    highest: f32,
    rest: f32,
}

const fn part(name: &'static str, lowest: f32, highest: f32, rest: f32) -> Dx7Part {
    Dx7Part { name, lowest, highest, rest }
}

/// A DX7 operator's 21 inputs, in the order of the DX7's panel: its oscillator, its envelope,
/// its keyboard scaling, and its levels. Operator 1's output level rests at 99, the others' at 0.
const DX7_OPERATOR: [Dx7Part; 21] = [
    part("oscillator mode", 0.0, 1.0, 0.0),
    part("frequency coarse", 0.0, 31.0, 1.0),
    part("frequency fine", 0.0, 99.0, 0.0),
    part("detune", -7.0, 7.0, 0.0),
    part("EG rate 1", 0.0, 99.0, 99.0),
    part("EG rate 2", 0.0, 99.0, 99.0),
    part("EG rate 3", 0.0, 99.0, 99.0),
    part("EG rate 4", 0.0, 99.0, 99.0),
    part("EG level 1", 0.0, 99.0, 99.0),
    part("EG level 2", 0.0, 99.0, 99.0),
    part("EG level 3", 0.0, 99.0, 99.0),
    part("EG level 4", 0.0, 99.0, 0.0),
    part("break point", 0.0, 99.0, 39.0),
    part("left curve", 0.0, 3.0, 0.0),
    part("right curve", 0.0, 3.0, 0.0),
    part("left depth", 0.0, 99.0, 0.0),
    part("right depth", 0.0, 99.0, 0.0),
    part("rate scaling", 0.0, 7.0, 0.0),
    part("output level", 0.0, 99.0, 0.0),
    part("velocity sensitivity", 0.0, 7.0, 0.0),
    part("amplitude modulation sensitivity", 0.0, 3.0, 0.0),
];

/// Where each of a DX7 operator's inputs is among its 21.
mod op {
    pub const MODE: usize = 0;
    pub const COARSE: usize = 1;
    pub const FINE: usize = 2;
    pub const DETUNE: usize = 3;
    pub const RATE: usize = 4;
    pub const LEVEL: usize = 8;
    pub const BREAK_POINT: usize = 12;
    pub const LEFT_CURVE: usize = 13;
    pub const RIGHT_CURVE: usize = 14;
    pub const LEFT_DEPTH: usize = 15;
    pub const RIGHT_DEPTH: usize = 16;
    pub const RATE_SCALING: usize = 17;
    pub const OUTPUT_LEVEL: usize = 18;
    pub const VELOCITY: usize = 19;
    pub const AMPLITUDE: usize = 20;
}

/// The DX7 voice's own inputs, each with the category the controller shows it under. The LFO is
/// one for the whole instrument, a DX7 LFO module outside the kit, whose wave and fade come in.
/// On the DX7 the controllers belong to the instrument; here they are the kit's, and its wheel
/// and aftertouch are the note's (engine/src/modules/core/note.rs).
const DX7_VOICE: [(Dx7Part, &str); 24] = [
    (part("algorithm", 1.0, 32.0, 1.0), ""),
    (part("feedback", 0.0, 7.0, 0.0), ""),
    (part("oscillator key sync", 0.0, 1.0, 1.0), ""),
    (part("pitch EG rate 1", 0.0, 99.0, 99.0), "pitch EG"),
    (part("pitch EG rate 2", 0.0, 99.0, 99.0), "pitch EG"),
    (part("pitch EG rate 3", 0.0, 99.0, 99.0), "pitch EG"),
    (part("pitch EG rate 4", 0.0, 99.0, 99.0), "pitch EG"),
    (part("pitch EG level 1", 0.0, 99.0, 50.0), "pitch EG"),
    (part("pitch EG level 2", 0.0, 99.0, 50.0), "pitch EG"),
    (part("pitch EG level 3", 0.0, 99.0, 50.0), "pitch EG"),
    (part("pitch EG level 4", 0.0, 99.0, 50.0), "pitch EG"),
    (part("LFO", -1.0, 1.0, 0.0), "LFO"),
    (part("LFO fade", 0.0, 1.0, 0.0), "LFO"),
    (part("LFO pitch modulation depth", 0.0, 99.0, 0.0), "LFO"),
    (part("LFO amplitude modulation depth", 0.0, 99.0, 0.0), "LFO"),
    (part("LFO pitch modulation sensitivity", 0.0, 7.0, 3.0), "LFO"),
    (part("modulation wheel range", 0.0, 99.0, 0.0), "modulation wheel"),
    (part("modulation wheel pitch", 0.0, 1.0, 0.0), "modulation wheel"),
    (part("modulation wheel amplitude", 0.0, 1.0, 0.0), "modulation wheel"),
    (part("modulation wheel EG bias", 0.0, 1.0, 0.0), "modulation wheel"),
    (part("aftertouch range", 0.0, 99.0, 0.0), "aftertouch"),
    (part("aftertouch pitch", 0.0, 1.0, 0.0), "aftertouch"),
    (part("aftertouch amplitude", 0.0, 1.0, 0.0), "aftertouch"),
    (part("aftertouch EG bias", 0.0, 1.0, 0.0), "aftertouch"),
];

/// Where each of the DX7 voice's inputs is among its 24.
mod voice {
    pub const ALGORITHM: usize = 0;
    pub const FEEDBACK: usize = 1;
    pub const KEY_SYNC: usize = 2;
    pub const PITCH_RATE: usize = 3;
    pub const PITCH_LEVEL: usize = 7;
    pub const LFO: usize = 11;
    pub const LFO_FADE: usize = 12;
    pub const LFO_PITCH_DEPTH: usize = 13;
    pub const LFO_AMPLITUDE_DEPTH: usize = 14;
    pub const PITCH_SENSITIVITY: usize = 15;
    pub const WHEEL: usize = 16;
    pub const AFTERTOUCH: usize = 20;
}

/// The classic FM kit. The operators are numbered from 1 as the player sees them, and from 0
/// here; operator N runs first and feeds down, so a path from an operator to one above it can
/// only be feedback, a sample late.
#[derive(Clone, Debug, PartialEq)]
pub struct FmKit {
    /// Where the pitch rests, in semitones from the note.
    pub pitch: f32,
    pub retrigger: Retrigger,
    pub operators: Vec<Operator>,
    pub laws: Laws,
    /// Under the DX7's laws, the Mark I's grit: its sine and levels in whole numbers, as Dexed's
    /// Mark I core works them, and Dexed's 16-bit output.
    pub grit: bool,
}

impl FmKit {
    /// The pitch input.
    pub const PITCH: usize = 0;
    /// The trigger, used where the retrigger is every trigger: second, so that it keeps its
    /// number whatever the operators.
    pub const TRIGGER: usize = 1;
    /// The kit's output: every carrier added.
    pub const AUDIO: usize = 0;
    /// How many inputs each operator has.
    pub const PORTS: usize = 5;

    /// The inputs of operator `k`, from 0.
    pub const fn ratio(k: usize) -> usize {
        2 + Self::PORTS * k
    }
    pub const fn frequency(k: usize) -> usize {
        3 + Self::PORTS * k
    }
    pub const fn index(k: usize) -> usize {
        4 + Self::PORTS * k
    }
    pub const fn feedback(k: usize) -> usize {
        5 + Self::PORTS * k
    }
    pub const fn phase(k: usize) -> usize {
        6 + Self::PORTS * k
    }
    /// The output of operator `k`, from 0.
    pub const fn out(k: usize) -> usize {
        1 + k
    }

    /// Under the DX7's laws, input `part` of operator `k`, from 0, among the 21 each operator has
    /// after the six operators' own five.
    pub const fn dx7_operator(k: usize, part: usize) -> usize {
        2 + Self::PORTS * 6 + DX7_OPERATOR.len() * k + part
    }

    /// Under the DX7's laws, input `part` of the voice's own, after every operator's.
    pub const fn dx7_voice(part: usize) -> usize {
        2 + Self::PORTS * 6 + DX7_OPERATOR.len() * 6 + part
    }

    /// Under the DX7's laws, the input of operator `k` by its part's name, "EG rate 1".
    pub fn dx7_operator_port(k: usize, name: &str) -> Option<usize> {
        DX7_OPERATOR.iter().position(|p| p.name == name).map(|part| Self::dx7_operator(k, part))
    }

    /// Under the DX7's laws, the voice's input by its name, "LFO speed".
    pub fn dx7_voice_port(name: &str) -> Option<usize> {
        DX7_VOICE.iter().position(|(p, _)| p.name == name).map(Self::dx7_voice)
    }

    /// The DX7's initial voice: six operators under its laws, operator 1 alone heard, a sine.
    pub fn dx7() -> Self {
        Self { laws: Laws::Dx7, ..Self::stack(6) }
    }

    /// So many operators as a stack: each feeds the one below it at an index of 1, and the first
    /// is the carrier.
    pub fn stack(operators: usize) -> Self {
        let operators = operators.clamp(1, MOST_OPERATORS);
        Self {
            pitch: 0.0,
            retrigger: Retrigger::EveryNote,
            laws: Laws::Free,
            grit: false,
            operators: (0..operators)
                .map(|k| Operator {
                    destination: if k == 0 { Destination::Output } else { Destination::Operator(k - 1) },
                    feedback_from: k,
                    ..Operator::carrier()
                })
                .collect(),
        }
    }

    /// The same kit with operator `k` changed.
    pub fn with_operator(mut self, k: usize, operator: Operator) -> Self {
        self.operators[k] = operator;
        self
    }

    fn operator_name(k: usize) -> &'static str {
        lasting(&format!("operator {}", k + 1))
    }

    fn part_name(k: usize, part: &str) -> &'static str {
        lasting(&format!("operator {} {part}", k + 1))
    }

    /// The choices of operator `k`'s destination: the output, then each operator below it.
    fn destination_options(k: usize) -> &'static [&'static str] {
        lasting_options(std::iter::once("output".to_string()).chain((0..k).map(|j| format!("operator {}", j + 1))))
    }

    /// The choices of where operator `k`'s feedback comes from: itself, then every other.
    fn feedback_options(&self, k: usize) -> &'static [&'static str] {
        lasting_options(
            std::iter::once("itself".to_string())
                .chain((0..self.operators.len()).filter(|&j| j != k).map(|j| format!("operator {}", j + 1))),
        )
    }

    /// The operator a choice of `feedback_options` names, for operator `k`.
    fn feedback_chosen(&self, k: usize, choice: usize) -> usize {
        if choice == 0 { k } else { (0..self.operators.len()).filter(|&j| j != k).nth(choice - 1).unwrap_or(k) }
    }

    /// The setting named, as operator `k` and the part, where it is an operator's.
    fn operator_setting(name: &str) -> Option<(usize, &str)> {
        let rest = name.strip_prefix("operator ")?;
        let (number, part) = rest.split_once(' ')?;
        let k = number.parse::<usize>().ok()?.checked_sub(1)?;
        Some((k, part))
    }
}

/// One voice of a kit. Its state is boxes sized by the operator count, allocated when the module
/// is built and declared in its memory.
struct Kit {
    retrigger: Retrigger,
    period: f64,
    operators: Vec<Operator>,
    /// For each channel, each operator's phase; then for each channel, each operator's last
    /// output and the one before, for feedback.
    phases: Box<[Phase]>,
    history: Box<[f32]>,
    /// For each channel, where each operator was read the sample before, from which its saw's
    /// and pulses' jumps are smoothed and its organs' harmonics kept below half the sample rate.
    reads: Box<[Phase]>,
    /// What this sample's operators above have fed each operator, in radians, and each
    /// operator's output this sample.
    scratch: Box<[f32]>,
    /// Under the DX7's laws, what the voice keeps besides.
    dx7: Option<Box<Dx7Voice>>,
}

impl Kit {
    fn storage(operators: usize) -> (usize, usize, usize) {
        (2 * operators, 2 * 2 * operators, 2 * operators)
    }

    /// How far operator `k` of `reads` has been read on since the sample before, in cycles, the
    /// short way round, as [`Wave::at`] takes it; and `read` kept for the next.
    #[inline(always)]
    fn moved(reads: &mut [Phase], k: usize, read: Phase) -> f64 {
        let dt = apart(reads[k], read).abs().min(0.5);
        reads[k] = read;
        dt
    }
}

/// Where the attenuation of an operator starts that has not sounded: the Mark I core's silence.
const UNHEARD: i32 = 16383;

/// What a voice keeps under the DX7's laws.
struct Dx7Voice {
    sample_rate: f64,
    envelopes: [Envelope; 6],
    pitch: PitchEnvelope,
    /// Each operator's attenuation at the end of the block, as the Mark I core keeps it.
    attenuation: [i32; 6],
    /// Each operator's amplitude now, and what it is multiplied by each sample of the block, so
    /// that it goes from one block's attenuation to the next in equal steps of decibels.
    amplitude: [f32; 6],
    step: [f32; 6],
    /// Whether the operator is heard at either end of the block; one that is not gives nothing.
    sounding: [bool; 6],
    /// Each operator's frequency as a multiple of the pitch, or in hertz where it is fixed.
    factor: [f32; 6],
    fixed: [bool; 6],
    algorithm: Algorithm,
    algorithm_number: usize,
    /// What the averaged feedback is multiplied by, in cycles.
    feedback: f32,
    /// Samples until the next block begins.
    countdown: usize,
    /// The key and velocity the note began with, as MIDI numbers.
    key: i32,
    velocity: i32,
    /// A note has begun and the voice has not yet started it, which it does with its inputs as
    /// they are at the note's first sample.
    fresh: bool,
    down: bool,
    /// The Mark I's grit, where the kit has it.
    grit: Option<Grit>,
}

/// What a voice keeps for the Mark I's grit, as Dexed's EngineMkI keeps it: whole numbers, the
/// phase and every output in 2^24ths of a cycle, the attenuation in 1024ths of a doubling.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Grit {
    /// Each operator's attenuation now, and what is added to it before each sample of the block:
    /// from the last block's to this one's in equal steps, (to - from + 32) >> 6.
    attenuation: [i32; 6],
    step: [i32; 6],
    /// The operators the Mark I core plays at the block's attenuation all through it, heard or
    /// not, a bit each: in algorithms 4 and 6 with feedback, those on the loop below operator 6
    /// while operator 6 is heard, as its fb3 and fb2 run them.
    steady: u8,
    /// msfa's feedback shift, none for no feedback.
    shift: Option<i32>,
    /// For each channel, the feedback source's last two outputs, kept only while the operator
    /// fed back is heard, as msfa's fb_buf is.
    fed_back: [[i32; 2]; 2],
}

impl Dx7Voice {
    fn new(sample_rate: f64, grit: bool) -> Self {
        Self {
            sample_rate,
            envelopes: [Envelope::new(sample_rate); 6],
            pitch: PitchEnvelope::new(sample_rate),
            attenuation: [UNHEARD; 6],
            amplitude: [0.0; 6],
            step: [1.0; 6],
            sounding: [false; 6],
            factor: [1.0; 6],
            fixed: [false; 6],
            algorithm: dx7::algorithm(1),
            algorithm_number: 1,
            feedback: 0.0,
            countdown: 0,
            key: 60,
            velocity: 100,
            fresh: false,
            down: false,
            grit: grit.then(Grit::default),
        }
    }
}

/// An input's value as a whole number, as the DX7's are.
fn whole(value: f32) -> i32 {
    if value.is_finite() { value.round().clamp(-1e6, 1e6) as i32 } else { 0 }
}

/// The key nearest a frequency, as a MIDI number.
fn key_of(hertz: f32) -> i32 {
    if hertz > 0.0 && hertz.is_finite() {
        (69.0 + 12.0 * (hertz / 440.0).log2()).round().clamp(0.0, 127.0) as i32
    } else {
        60
    }
}

impl ModuleSpec for FmKit {
    fn name(&self) -> &'static str {
        "classic FM"
    }

    fn short_name(&self) -> &'static str {
        "FM"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    /// Free of anything, a kit runs fixed at 2 Hz, its operators keeping their ratios to that,
    /// and never restarts. Under the DX7's laws it is as it is.
    fn freed(&self) -> Option<Arc<dyn ModuleSpec>> {
        if self.laws == Laws::Dx7 {
            return None;
        }
        Some(Arc::new(Self {
            retrigger: Retrigger::Never,
            operators: self
                .operators
                .iter()
                .map(|operator| Operator { fixed: true, frequency: 2.0 * operator.ratio, ..*operator })
                .collect(),
            ..self.clone()
        }))
    }

    fn settings(&self) -> Vec<Setting> {
        let mut settings = vec![Setting {
            category: "",
            name: "laws",
            value: SettingValue::Choice { chosen: usize::from(self.laws == Laws::Dx7), options: options::FM_LAWS },
        }];
        let free = self.laws == Laws::Free;
        if !free {
            settings.push(Setting { category: "", name: "grit", value: SettingValue::Switch(self.grit) });
        }
        if free {
            settings.extend([
                Setting {
                    category: "",
                    name: "operators",
                    value: SettingValue::Whole {
                        value: self.operators.len() as i64,
                        least: 1,
                        most: MOST_OPERATORS as i64,
                    },
                },
                Setting {
                    category: "",
                    name: "retrigger",
                    value: SettingValue::Choice {
                        chosen: self.retrigger.oscillator_choice(),
                        options: options::OSCILLATOR_RETRIGGERS,
                    },
                },
            ]);
        }
        for (k, operator) in self.operators.iter().enumerate() {
            let category = Self::operator_name(k);
            if free {
                let feedback_options = self.feedback_options(k);
                settings.extend([
                    Setting {
                        category,
                        name: Self::part_name(k, "fixed"),
                        value: SettingValue::Switch(operator.fixed),
                    },
                    Setting {
                        category,
                        name: Self::part_name(k, "destination"),
                        value: SettingValue::Choice {
                            chosen: match operator.destination {
                                Destination::Output => 0,
                                Destination::Operator(j) => 1 + j,
                            },
                            options: Self::destination_options(k),
                        },
                    },
                    Setting {
                        category,
                        name: Self::part_name(k, "feedback from"),
                        value: SettingValue::Choice {
                            chosen: if operator.feedback_from == k {
                                0
                            } else {
                                1 + (0..self.operators.len())
                                    .filter(|&j| j != k)
                                    .position(|j| j == operator.feedback_from)
                                    .unwrap_or(0)
                            },
                            options: feedback_options,
                        },
                    },
                ]);
            }
            settings.push(Setting {
                category,
                name: Self::part_name(k, "wave"),
                value: SettingValue::Choice {
                    chosen: WAVES.iter().position(|&w| w == operator.wave).unwrap_or(0),
                    options: options::FM_WAVES,
                },
            });
        }
        settings
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        let free = self.laws == Laws::Free;
        match name {
            "laws" => {
                changed.laws = if change.choice(options::FM_LAWS)? == 1 { Laws::Dx7 } else { Laws::Free };
                if changed.laws == Laws::Dx7 {
                    changed.resize(6);
                }
            }
            "grit" if !free => changed.grit = change.switch()?,
            "operators" if free => changed.resize(change.whole(1, MOST_OPERATORS as i64)? as usize),
            "retrigger" if free => {
                changed.retrigger = Retrigger::for_oscillator(change.choice(options::OSCILLATOR_RETRIGGERS)?)
            }
            _ => {
                let (k, part) = Self::operator_setting(name).ok_or(EditError::NoSuchSetting)?;
                if k >= self.operators.len() {
                    return Err(EditError::NoSuchSetting);
                }
                match part {
                    "fixed" if free => changed.operators[k].fixed = change.switch()?,
                    "destination" if free => {
                        let chosen = change.choice(Self::destination_options(k))?;
                        changed.operators[k].destination =
                            if chosen == 0 { Destination::Output } else { Destination::Operator(chosen - 1) };
                    }
                    "feedback from" if free => {
                        let chosen = change.choice(self.feedback_options(k))?;
                        changed.operators[k].feedback_from = self.feedback_chosen(k, chosen);
                    }
                    "wave" => changed.operators[k].wave = WAVES[change.choice(options::FM_WAVES)?],
                    _ => return Err(EditError::NoSuchSetting),
                }
            }
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        // Kept once made (`module::kept`): there are many, each named at run time, and they
        // are asked for at every turn of a patch's loading and planning.
        crate::module::kept(self, Self::make_inputs)
    }

    fn outputs(&self) -> Vec<Output> {
        let mut outputs = vec![Output::audio("audio")];
        outputs.extend(
            (0..self.operators.len())
                .map(|k| Output::audio(Self::operator_name(k)).in_category(Self::operator_name(k))),
        );
        outputs
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let (phases, history, scratch) = Kit::storage(self.operators.len());
        let mut each = 2 * phases * size_of::<Phase>()
            + (history + scratch) * size_of::<f32>()
            + self.operators.len() * size_of::<Operator>();
        if self.laws == Laws::Dx7 {
            each += size_of::<Dx7Voice>();
        }
        Each::<Kit>::memory(voices) + voices * each + self.retrigger.memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let (phases, history, scratch) = Kit::storage(self.operators.len());
        let dx7 = self.laws == Laws::Dx7;
        if dx7 {
            dx7::prepare();
        }
        let module = Each::build(numbering.count, || Kit {
            retrigger: self.retrigger,
            period: 1.0 / config.sample_rate,
            operators: self.operators.clone(),
            phases: vec![0; phases].into_boxed_slice(),
            reads: vec![0; phases].into_boxed_slice(),
            history: vec![0.0; history].into_boxed_slice(),
            scratch: vec![0.0; scratch].into_boxed_slice(),
            dx7: dx7.then(|| Box::new(Dx7Voice::new(config.sample_rate, self.grit))),
        });
        self.retrigger.wrap(module, FmKit::TRIGGER, numbering)
    }
}

impl FmKit {
    /// So many operators: those beyond are taken, any feedback from them returning to the
    /// operator itself, and new ones feed the one below at an index of 1, as a stack does.
    /// Shrinking while a port that would go is connected is refused by the document's replace
    /// (`EditError::DifferentPorts`), not here.
    fn resize(&mut self, count: usize) {
        self.operators.truncate(count);
        for operator in &mut self.operators {
            if operator.feedback_from >= count {
                operator.feedback_from = usize::MAX;
            }
        }
        for (k, operator) in self.operators.iter_mut().enumerate() {
            if operator.feedback_from == usize::MAX {
                operator.feedback_from = k;
            }
        }
        while self.operators.len() < count {
            let k = self.operators.len();
            self.operators.push(Operator {
                destination: if k == 0 { Destination::Output } else { Destination::Operator(k - 1) },
                feedback_from: k,
                ..Operator::carrier()
            });
        }
    }
}

impl Kit {
    /// One sample of one channel: every operator from the last down to the first, each fed by
    /// those above it this sample and by its feedback source's last two outputs averaged, as the
    /// DX7 did, which keeps high feedback civil; what feeds the output is added up and returned.
    /// About 3 ns an operator a sample: an eight-operator kit is near 0.1 percent of a core a
    /// voice.
    ///
    /// Feedback is of the source's output after its index, so an operator at an index of 0 feeds
    /// nothing back, and what an operator hears of itself is its feedback times its index: a
    /// modulator at an index of 3.5 with a feedback of 1.5 is fed back about 5 radians, which is
    /// noise, where a saw-like tone wants about 1 to 1.5 in all. As its index falls, so does its
    /// feedback, which suits a pluck.
    #[inline(always)]
    fn sample(&mut self, channel: usize, hertz: f32, at: usize, inputs: &VoiceInputs<'_>) -> f32 {
        let n = self.operators.len();
        let (phases, _) = self.phases.split_at_mut(2 * n);
        let phases = &mut phases[channel * n..(channel + 1) * n];
        let reads = &mut self.reads[channel * n..(channel + 1) * n];
        let (last, before) = self.history.split_at_mut(2 * n);
        let last = &mut last[channel * n..(channel + 1) * n];
        let before = &mut before[channel * n..(channel + 1) * n];
        let (fed, out) = self.scratch.split_at_mut(n);
        fed.fill(0.0);
        let mut sum = 0.0f32;
        for k in (0..n).rev() {
            let operator = &self.operators[k];
            let frequency = if operator.fixed {
                inputs.mono(FmKit::frequency(k))[at]
            } else {
                hertz * inputs.mono(FmKit::ratio(k))[at]
            };
            let source = operator.feedback_from;
            let feedback = inputs.mono(FmKit::feedback(k))[at] * 0.5 * (last[source] + before[source]);
            let radians = fed[k] + feedback;
            let cycles = radians * (1.0 / std::f32::consts::TAU) + inputs.channel(FmKit::phase(k), channel)[at];
            // Read where the phase is, then step on, as the oscillator does, so that one
            // operator alone is the sine oscillator to the bit.
            let read = phases[k].wrapping_add(offset_of(cycles));
            phases[k] = phases[k].wrapping_add(step_of(f64::from(frequency) * self.period));
            let y = operator.wave.at(read, Self::moved(reads, k, read)) * inputs.mono(FmKit::index(k))[at];
            out[k] = y;
            match operator.destination {
                Destination::Operator(j) if j < k => fed[j] += y,
                _ => sum += y,
            }
        }
        before.copy_from_slice(last);
        last.copy_from_slice(out);
        sum
    }

    /// One sample of one channel under the DX7's laws: the same loop, the operators' amplitudes,
    /// frequencies, and routing as the block has them. Outputs and their feeding are in cycles,
    /// as msfa's are; what goes to the kit's output is halved, so that an operator at the top of
    /// its envelope at output level 99 is full scale, where Dexed plays an eighth as loud, -18 dB.
    /// Feedback is its source's last two outputs added, times `dx7::feedback_scale`, which
    /// averages them.
    #[inline(always)]
    fn dx7_sample(&mut self, d: &Dx7Voice, channel: usize, hertz: f32, at: usize, inputs: &VoiceInputs<'_>) -> f32 {
        const N: usize = 6;
        let (phases, _) = self.phases.split_at_mut(2 * N);
        let phases = &mut phases[channel * N..(channel + 1) * N];
        let reads = &mut self.reads[channel * N..(channel + 1) * N];
        let (last, before) = self.history.split_at_mut(2 * N);
        let last = &mut last[channel * N..(channel + 1) * N];
        let before = &mut before[channel * N..(channel + 1) * N];
        let (fed, out) = self.scratch.split_at_mut(N);
        fed.fill(0.0);
        let mut sum = 0.0f32;
        let algorithm = &d.algorithm;
        for k in (0..N).rev() {
            let frequency = if d.fixed[k] { d.factor[k] } else { hertz * d.factor[k] };
            let mut cycles = fed[k] + inputs.channel(FmKit::phase(k), channel)[at];
            if k == algorithm.fed_back {
                let source = algorithm.fed_from;
                cycles += d.feedback * (last[source] + before[source]);
            }
            let read = phases[k].wrapping_add(offset_of(cycles));
            phases[k] = phases[k].wrapping_add(step_of(f64::from(frequency) * self.period));
            let dt = Self::moved(reads, k, read);
            let y = if d.sounding[k] { self.operators[k].wave.at(read, dt) * d.amplitude[k] } else { 0.0 };
            out[k] = y;
            let mut into = algorithm.into[k];
            while into != 0 {
                fed[into.trailing_zeros() as usize] += y;
                into &= into - 1;
            }
            if algorithm.carriers & (1 << k) != 0 {
                sum += y;
            }
        }
        before.copy_from_slice(last);
        last.copy_from_slice(out);
        sum * 0.5
    }

    /// One sample of one channel under the DX7's laws with the Mark I's grit: the same loop in
    /// whole numbers, as Dexed's EngineMkI runs it. Each operator reads the Mark I's sine at its
    /// phase's top 24 bits, plus what feeds it, at its attenuation; what goes to the output is
    /// added, made 16-bit as Dexed makes it, and brought to the kit's level, eight times Dexed's.
    /// A wave other than the sine is the wave times the attenuation's level, cut to a whole
    /// number toward nothing.
    ///
    /// The phases' steps are the kit's own, not Dexed's frequency table, so the kit and Dexed part
    /// in the last bits of a frequency and a sample is seldom the same; what is heard, the grit's
    /// floor 60 to 90 dB down and its aliasing, is Dexed's (testing/tests/dx7.rs,
    /// `grit_is_dexeds_sixteen_bits_and_a_floor_far_down`). It costs nothing more than the clean
    /// sine, the table and a shift being cheaper than the sine.
    #[inline(always)]
    fn dx7_grit_sample(
        &mut self,
        d: &mut Dx7Voice,
        channel: usize,
        hertz: f32,
        at: usize,
        inputs: &VoiceInputs<'_>,
    ) -> f32 {
        const N: usize = 6;
        const UNIT: f32 = (1 << 24) as f32;
        let Some(g) = &mut d.grit else { return 0.0 };
        let (phases, _) = self.phases.split_at_mut(2 * N);
        let phases = &mut phases[channel * N..(channel + 1) * N];
        let reads = &mut self.reads[channel * N..(channel + 1) * N];
        let (_, out) = self.scratch.split_at_mut(N);
        let mut fed = [0i32; N];
        let mut ys = [0i32; N];
        let mut sum = 0i32;
        let algorithm = &d.algorithm;
        let [y0, y1] = g.fed_back[channel];
        for k in (0..N).rev() {
            let frequency = if d.fixed[k] { d.factor[k] } else { hertz * d.factor[k] };
            let outside = (offset_of(inputs.channel(FmKit::phase(k), channel)[at]) >> 40) as i32;
            let mut input = fed[k].wrapping_add(outside);
            if k == algorithm.fed_back {
                if let Some(shift) = g.shift {
                    input = input.wrapping_add(y0.wrapping_add(y1) >> (shift + 1));
                }
            }
            let phase = ((phases[k] >> 40) as i32).wrapping_add(input);
            phases[k] = phases[k].wrapping_add(step_of(f64::from(frequency) * self.period));
            let read = u64::from(phase as u32) << 40;
            let dt = Self::moved(reads, k, read);
            let y = if d.sounding[k] || g.steady & (1 << k) != 0 {
                let attenuation = g.attenuation[k] as u16;
                match self.operators[k].wave {
                    Wave::Sine => dx7::mark_sine(phase, attenuation),
                    wave => {
                        let level = dx7::amplitude(i32::from(attenuation)) * UNIT;
                        (wave.at(read, dt) * level) as i32
                    }
                }
            } else {
                0
            };
            ys[k] = y;
            out[k] = y as f32 / UNIT;
            let mut into = algorithm.into[k];
            while into != 0 {
                let j = into.trailing_zeros() as usize;
                fed[j] = fed[j].wrapping_add(y);
                into &= into - 1;
            }
            if algorithm.carriers & (1 << k) != 0 {
                sum = sum.wrapping_add(y);
            }
        }
        if g.shift.is_some() && d.sounding[algorithm.fed_back] {
            g.fed_back[channel] = [y1, ys[algorithm.fed_from]];
        }
        dx7::dexed_output(sum) * 8.0
    }

    /// The note begins under the DX7's laws, with the inputs as they are at its first sample: its
    /// key, from the pitch, so that what moves the pitch moves the scaling as the DX7's transpose
    /// does; its velocity; the oscillators back to the start if they are synced to the key; and
    /// every envelope from the bottom.
    fn dx7_start(&mut self, d: &mut Dx7Voice, note: &Note, inputs: &VoiceInputs<'_>) {
        d.key = key_of(inputs.channel(FmKit::PITCH, 0)[0]);
        d.velocity = (note.velocity * 127.0).round().clamp(0.0, 127.0) as i32;
        if whole(inputs.mono(FmKit::dx7_voice(voice::KEY_SYNC))[0]) >= 1 {
            self.phases.fill(0);
            self.reads.fill(0);
            self.history.fill(0.0);
            d.attenuation = [UNHEARD; 6];
            if let Some(g) = &mut d.grit {
                g.fed_back = [[0; 2]; 2];
            }
        }
        for k in 0..6 {
            let (rates, levels, outlevel, scaling) = Self::dx7_envelope(d, k, 0, inputs);
            d.envelopes[k].start(rates, levels, outlevel, scaling);
        }
        let (rates, levels) = Self::dx7_pitch_envelope(0, inputs);
        d.pitch.start(rates, levels);
        d.countdown = 0;
        d.down = true;
        d.fresh = false;
    }

    /// Operator `k`'s envelope as its inputs give it at `at`: its rates, its levels, its output
    /// level scaled by the key and velocity, and its rate scaling by the key.
    fn dx7_envelope(d: &Dx7Voice, k: usize, at: usize, inputs: &VoiceInputs<'_>) -> ([i32; 4], [i32; 4], i32, i32) {
        let value = |part: usize| whole(inputs.mono(FmKit::dx7_operator(k, part))[at]);
        let rates = [0, 1, 2, 3].map(|i| value(op::RATE + i));
        let levels = [0, 1, 2, 3].map(|i| value(op::LEVEL + i));
        let scaling = dx7::scale_level(
            d.key,
            value(op::BREAK_POINT),
            value(op::LEFT_DEPTH),
            value(op::RIGHT_DEPTH),
            value(op::LEFT_CURVE),
            value(op::RIGHT_CURVE),
        );
        let outlevel = dx7::output_level(value(op::OUTPUT_LEVEL), scaling, d.velocity, value(op::VELOCITY));
        (rates, levels, outlevel, dx7::scale_rate(d.key, value(op::RATE_SCALING)))
    }

    fn dx7_pitch_envelope(at: usize, inputs: &VoiceInputs<'_>) -> ([i32; 4], [i32; 4]) {
        let value = |part: usize| whole(inputs.mono(FmKit::dx7_voice(part))[at]);
        ([0, 1, 2, 3].map(|i| value(voice::PITCH_RATE + i)), [0, 1, 2, 3].map(|i| value(voice::PITCH_LEVEL + i)))
    }

    /// A block begins at `at`: the inputs read, every envelope stepped, the LFO and the
    /// controllers worked out, and each operator's amplitude, frequency, and routing set for the
    /// block, as msfa's Dx7Note::compute does once a block. Each input is read at that sample,
    /// rounded, and held to its range. Being once a block, and an operator heard at neither end
    /// of a block costing only its phase, the DX7's laws cost no more than a free kit of six.
    ///
    /// Per operator, as msfa has it: the output level scaled by the key and velocity, in steps of
    /// about 0.0235 dB; the envelope stepped with its rate scaling; amplitude modulation taken
    /// from the level; the attenuation, 1024 a doubling, reached from the last block's in equal
    /// steps of decibels over the block. A ratio operator's frequency is the pitch times 2 to its
    /// ratio's octaves plus the pitch modulation plus its detune; a fixed one's is its own, in
    /// hertz. The pitch modulation is the pitch envelope plus the LFO by its depth, delay, and
    /// sensitivity, or what the controllers assigned to pitch give if more, as Dexed has it.
    fn dx7_block(d: &mut Dx7Voice, at: usize, note: &Note, inputs: &VoiceInputs<'_>) {
        let value = |part: usize| whole(inputs.mono(FmKit::dx7_voice(part))[at]);
        let number = value(voice::ALGORITHM).clamp(1, 32) as usize;
        if number != d.algorithm_number {
            d.algorithm = dx7::algorithm(number);
            d.algorithm_number = number;
        }
        let feedback = value(voice::FEEDBACK);
        d.feedback = dx7::feedback_scale(feedback, &d.algorithm);
        // The LFO, as the DX7 LFO gives it: its wave from 0 to 2^24, and its delay's fade.
        let wave = inputs.mono(FmKit::dx7_voice(voice::LFO))[at];
        let wave = if wave.is_finite() {
            ((wave.clamp(-1.0, 1.0) * (1 << 23) as f32).round() as i32) + (1 << 23)
        } else {
            1 << 23
        };
        let fade = inputs.mono(FmKit::dx7_voice(voice::LFO_FADE))[at];
        let fade = if fade.is_finite() { (fade.clamp(0.0, 1.0) * (1 << 24) as f32).round() as i32 } else { 0 };
        // The controllers, each by its range to what it is assigned to; the EG bias wide open
        // where nothing is assigned to it.
        let mut pitch = 0;
        let mut amplitude = 0;
        let mut bias: Option<i32> = None;
        for (held, base) in [(note.wheel, voice::WHEEL), (note.aftertouch, voice::AFTERTOUCH)] {
            let amount = dx7::controller_amount((held * 127.0).round() as i32, value(base));
            if value(base + 1) >= 1 {
                pitch = pitch.max(amount);
            }
            if value(base + 2) >= 1 {
                amplitude = amplitude.max(amount);
            }
            if value(base + 3) >= 1 {
                bias = Some(bias.unwrap_or(0).max(amount));
            }
        }
        let sensitivity = dx7::PITCH_SENSITIVITY[value(voice::PITCH_SENSITIVITY).clamp(0, 7) as usize];
        let (rates, levels) = Self::dx7_pitch_envelope(at, inputs);
        d.pitch.change(rates, levels);
        let pitch_modulation =
            dx7::pitch_modulation(wave, fade, dx7::depth(value(voice::LFO_PITCH_DEPTH)), sensitivity, pitch)
                + d.pitch.step();
        let amplitude_modulation = dx7::amplitude_modulation(
            wave,
            fade,
            dx7::depth(value(voice::LFO_AMPLITUDE_DEPTH)),
            amplitude,
            bias.unwrap_or(127),
        );
        let octaves = f64::from(inputs.channel(FmKit::PITCH, 0)[at].max(1e-3)).log2();
        const OCTAVE: f64 = (1 << 24) as f64;
        for k in 0..6 {
            let part = |p: usize| whole(inputs.mono(FmKit::dx7_operator(k, p))[at]);
            let (rates, levels, outlevel, scaling) = Self::dx7_envelope(d, k, at, inputs);
            d.envelopes[k].change(rates, levels, outlevel, scaling);
            let sensitivity = dx7::AMPLITUDE_SENSITIVITY[part(op::AMPLITUDE).clamp(0, 3) as usize];
            let level = dx7::modulated_level(d.envelopes[k].step(), amplitude_modulation, sensitivity);
            let (from, to) = (d.attenuation[k], dx7::attenuation(level));
            d.sounding[k] = from <= dx7::SILENT || to <= dx7::SILENT;
            d.amplitude[k] = dx7::amplitude(from);
            d.step[k] = ((from - to) as f32 / (1024.0 * dx7::BLOCK as f32)).exp2();
            if let Some(g) = &mut d.grit {
                // As EngineMkI::render: an attenuation of nothing at the block's start is taken
                // as silence, and the steps are whole.
                let from = if from == 0 { UNHEARD } else { from };
                d.sounding[k] = from <= dx7::SILENT || to <= dx7::SILENT;
                g.attenuation[k] = from;
                g.step[k] = (to - from + (dx7::BLOCK as i32 >> 1)) >> 6;
            }
            d.attenuation[k] = to;
            let (coarse, fine, detune) = (part(op::COARSE), part(op::FINE), part(op::DETUNE).clamp(-7, 7));
            d.fixed[k] = part(op::MODE) >= 1;
            d.factor[k] = if d.fixed[k] {
                (f64::from(dx7::fixed_octaves(coarse, fine, detune)) / OCTAVE).exp2() as f32
            } else {
                let octaves = f64::from(dx7::ratio_octaves(coarse, fine) + pitch_modulation) / OCTAVE
                    + dx7::detune_octaves(octaves, detune);
                octaves.exp2() as f32
            };
        }
        if let Some(g) = &mut d.grit {
            g.shift = dx7::feedback_shift(feedback, &d.algorithm);
            // EngineMkI's fb3 and fb2: with feedback in algorithms 4 and 6 and operator 6 heard,
            // the operators on the loop below it play at the block's attenuation, unstepped.
            g.steady = match (g.shift, d.sounding[5], d.algorithm_number) {
                (Some(_), true, 4) => 0b1_1000,
                (Some(_), true, 6) => 0b1_0000,
                _ => 0,
            };
            for k in 0..6 {
                if g.steady & (1 << k) != 0 {
                    let to = d.attenuation[k];
                    g.attenuation[k] = if to == 0 { UNHEARD } else { to };
                    g.step[k] = 0;
                }
            }
        }
    }

    fn alike(&self, inputs: &VoiceInputs<'_>) -> bool {
        let n = self.operators.len();
        let pitch = inputs.stereo(FmKit::PITCH);
        pitch[0] == pitch[1]
            && (0..n).all(|k| {
                let phase = inputs.stereo(FmKit::phase(k));
                phase[0] == phase[1]
            })
            && self.phases[..n] == self.phases[n..]
            && self.reads[..n] == self.reads[n..]
            && self.history[..n] == self.history[n..2 * n]
            && self.history[2 * n..3 * n] == self.history[3 * n..]
    }

    /// Where the two sides were alike in every bit, inputs and state, the right is made the left,
    /// computed once, as the oscillator does.
    fn copy_left_to_right(&mut self, outputs: &mut VoiceOutputs<'_>) {
        let n = self.operators.len();
        for port in 0..=n {
            let [left, right] = outputs.stereo(port);
            right.copy_from_slice(left);
        }
        let (left, right) = self.phases.split_at_mut(n);
        right.copy_from_slice(left);
        let (left, right) = self.reads.split_at_mut(n);
        right.copy_from_slice(left);
        let (last, before) = self.history.split_at_mut(2 * n);
        let (last_left, last_right) = last.split_at_mut(n);
        last_right.copy_from_slice(last_left);
        let (before_left, before_right) = before.split_at_mut(n);
        before_right.copy_from_slice(before_left);
    }

    fn process_free(&mut self, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let n = self.operators.len();
        let span = inputs.span();
        let alike = self.alike(&inputs);
        let channels = if alike { 1 } else { 2 };
        for channel in 0..channels {
            let pitch = inputs.channel(FmKit::PITCH, channel);
            for at in 0..span {
                let sum = self.sample(channel, pitch[at], at, &inputs);
                outputs.stereo(FmKit::AUDIO)[channel][at] = sum;
                for k in 0..n {
                    outputs.stereo(FmKit::out(k))[channel][at] = self.scratch[n + k];
                }
            }
        }
        if alike {
            self.copy_left_to_right(&mut outputs);
        }
    }

    fn process_dx7(&mut self, d: &mut Dx7Voice, note: &Note, inputs: &VoiceInputs<'_>, outputs: &mut VoiceOutputs<'_>) {
        const N: usize = 6;
        if d.fresh {
            self.dx7_start(d, note, inputs);
        }
        if !note.gate && d.down {
            d.down = false;
            for envelope in &mut d.envelopes {
                envelope.key(false);
            }
            d.pitch.key(false);
        }
        let alike = self.alike(inputs) && d.grit.is_none_or(|g| g.fed_back[0] == g.fed_back[1]);
        let channels = if alike { 1 } else { 2 };
        for at in 0..inputs.span() {
            if d.countdown == 0 {
                Self::dx7_block(d, at, note, inputs);
                d.countdown = dx7::BLOCK;
            }
            d.countdown -= 1;
            match &mut d.grit {
                Some(g) => {
                    for k in 0..N {
                        g.attenuation[k] = g.attenuation[k].wrapping_add(g.step[k]);
                    }
                }
                None => {
                    for k in 0..N {
                        d.amplitude[k] *= d.step[k];
                    }
                }
            }
            for channel in 0..channels {
                let hertz = inputs.channel(FmKit::PITCH, channel)[at];
                let sum = if d.grit.is_some() {
                    self.dx7_grit_sample(d, channel, hertz, at, inputs)
                } else {
                    self.dx7_sample(d, channel, hertz, at, inputs)
                };
                outputs.stereo(FmKit::AUDIO)[channel][at] = sum;
                // An operator's own output gives what it gives: a carrier as the kit's output
                // does, a modulator in radians, as the kit's operators' outputs are.
                for k in 0..N {
                    let carried = if d.algorithm.carriers & (1 << k) != 0 { 0.5 } else { std::f32::consts::TAU };
                    outputs.stereo(FmKit::out(k))[channel][at] = self.scratch[N + k] * carried;
                }
            }
        }
        if alike {
            self.copy_left_to_right(outputs);
            if let Some(g) = &mut d.grit {
                g.fed_back[1] = g.fed_back[0];
            }
        }
    }
}

impl Voice for Kit {
    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        match self.dx7.take() {
            Some(mut d) => {
                self.process_dx7(&mut d, note, &inputs, &mut outputs);
                self.dx7 = Some(d);
            }
            None => self.process_free(inputs, outputs),
        }
    }

    fn note_on(&mut self, first: bool) {
        match &mut self.dx7 {
            Some(d) => d.fresh = true,
            None => {
                if self.retrigger.restarts(first) {
                    self.restart();
                }
            }
        }
    }

    /// Every operator back to the start of its wave, and what fed back forgotten; under the
    /// DX7's laws, as a key's note-on begins it, by its key sync.
    fn restart(&mut self) {
        match &mut self.dx7 {
            Some(d) => d.fresh = true,
            None => {
                self.phases.fill(0);
                self.reads.fill(0);
                self.history.fill(0.0);
            }
        }
    }

    /// Under the DX7's laws, a voice sounds on after its key while a carrier's envelope does: not
    /// yet through level 4, or holding a level 4 above 0, as an organ's does.
    fn holds(&self) -> bool {
        self.dx7.as_ref().is_some_and(|d| {
            d.fresh || (0..6).any(|k| d.algorithm.carriers & (1 << k) != 0 && d.envelopes[k].sounding())
        })
    }

    /// Under the DX7's laws, the voice let go is stilled as one built afresh.
    fn ended(&mut self) {
        if let Some(d) = &mut self.dx7 {
            **d = Dx7Voice::new(d.sample_rate, d.grit.is_some());
            self.phases.fill(0);
            self.reads.fill(0);
            self.history.fill(0.0);
        }
    }
}

impl FmKit {
    /// The inputs, made: [`ModuleSpec::own_inputs`] keeps them.
    fn make_inputs(&self) -> Vec<Input> {
        let dx7 = self.laws == Laws::Dx7;
        // Key tracking is 1 and not a setting: an operator that should ignore the keyboard is
        // set fixed instead.
        let mut inputs = vec![Input::pitch("pitch", self.pitch, 1.0), self.retrigger.input()];
        for (k, operator) in self.operators.iter().enumerate() {
            let category = Self::operator_name(k);
            inputs.extend([
                Input::parameter(Self::part_name(k, "ratio"), operator.ratio, Combines::Adds)
                    .unit("times")
                    .depth(0.0, 1.0)
                    .range(0.0, 16.0)
                    .used(!operator.fixed && !dx7)
                    .in_category(category),
                Input::parameter(Self::part_name(k, "frequency"), operator.frequency, Combines::Adds)
                    .unit("Hz")
                    .depth(-1.0, 1.0)
                    .used(operator.fixed && !dx7)
                    .in_category(category),
                // Randomize draws an index to 4, as one into the output is its gain, and
                // feedback to 1.5, past which it is mostly noise.
                Input::parameter(Self::part_name(k, "index"), operator.index, Combines::Adds)
                    .depth(0.0, 1.0)
                    .range(0.0, 20.0)
                    .random(0.0, 4.0)
                    .used(!dx7)
                    .in_category(category),
                Input::parameter(Self::part_name(k, "feedback"), operator.feedback, Combines::Adds)
                    .depth(0.0, 1.0)
                    .range(0.0, 10.0)
                    .random(0.0, 1.5)
                    .used(!dx7)
                    .in_category(category),
                Input::stereo_parameter(Self::part_name(k, "phase"), 0.0, Combines::Adds)
                    .unit("cycles")
                    .in_category(category),
            ]);
        }
        if dx7 {
            // The DX7's numbers, whole, each heard at once when set, a nudge a step.
            let number = |name: &'static str, part: &Dx7Part, rest: f32, category: &'static str| {
                let reach = ((part.highest - part.lowest) / 10.0).max(1.0);
                Input::parameter(name, rest, Combines::Adds)
                    .range(part.lowest, part.highest)
                    .depth(-reach, reach)
                    .nudged_by(1.0)
                    .stepping()
                    .in_category(category)
            };
            for k in 0..self.operators.len() {
                let category = Self::operator_name(k);
                for (place, part) in DX7_OPERATOR.iter().enumerate() {
                    let rest = if place == op::OUTPUT_LEVEL && k == 0 { 99.0 } else { part.rest };
                    inputs.push(number(Self::part_name(k, part.name), part, rest, category));
                }
            }
            for (place, (part, category)) in DX7_VOICE.iter().enumerate() {
                if place == voice::LFO || place == voice::LFO_FADE {
                    // The DX7 LFO's wave and fade, taken as they come.
                    inputs.push(Input {
                        straight: true,
                        ..Input::parameter(part.name, part.rest, Combines::Adds)
                            .range(part.lowest, part.highest)
                            .depth(0.0, 1.0)
                            .in_category(category)
                    });
                } else {
                    inputs.push(number(part.name, part, part.rest, category));
                }
            }
        }
        inputs
    }
}
