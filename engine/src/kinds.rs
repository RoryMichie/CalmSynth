//! Every kind of module the synthesizer has, in one list: what a request names it by, what it is
//! called, whether the player may insert one, and how a new one is made. The plugin's catalogue,
//! the patch file's blanks, and the tests every kind is held to all read it, so that a new kind is
//! added here once and nowhere else.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::wavetable::Wavetable;

use crate::module::ModuleSpec;
use crate::modules::{
    Alternator, AlternatorOrder, Comparator, Counter, Envelope, EnvelopeMode, Filter, FlipFlop,
    Gain, Ladder, Logic, LogicOperator, Lorenz, Macro, Math, MathOperator, Modulation, Noise,
    NoiseColour, NoteSignals, Oscillator, Pan, ProbabilityGate, Probe, Retrigger, SampleAndHold, Splitter, Delay, Echo, Chorus, Flanger, Reverb, Crusher, Distortion, DistortionShape, Oversampling, Phaser, StringResonator, Width, EqBand, EqResponse, Formant, FrequencyShifter, Compressor, Follower, DiodeLadder, Korg35, Comb, PitchShifter, Vocoder,
    SummedVoices, WavetableOscillator,
};

/// A kind of module.
pub struct Kind {
    /// What a request names it by: "va".
    pub key: &'static str,
    /// What the engine calls it, [`ModuleSpec::name`], as a saved patch has it.
    pub name: &'static str,
    /// What the player hears it called in a list: "VA oscillator".
    pub title: &'static str,
    /// Whether the player may insert one. The core modules and modulations are made otherwise.
    pub insertable: bool,
    /// Which of [`CATEGORIES`] the player's list of kinds puts it under.
    pub category: &'static str,
    /// What it is, for a player who asks: a sentence or two, in the words the player hears.
    pub description: &'static str,
    /// A new one, as it is when inserted.
    pub make: fn() -> Arc<dyn ModuleSpec>,
}

const OSCILLATORS: &str = "oscillators";
const FILTERS: &str = "filters";
const EFFECTS: &str = "effects";
const MIXING: &str = "mixing";
const MODULATORS: &str = "modulators";
const LOGIC: &str = "logic";
const DEBUGGING: &str = "debugging";
/// The modules every patch has, and modulations: never in the player's list.
const CORE: &str = "core";

/// The categories of the player's list of kinds, in its order.
pub const CATEGORIES: &[&str] = &[OSCILLATORS, FILTERS, EFFECTS, MIXING, MODULATORS, LOGIC, DEBUGGING];

/// What a module the engine calls `name` is, for a player who asks: its kind's description, or
/// the output's, which is not a kind. A kind described in [`about`](crate::about) is told from
/// there; the rest still have their first descriptions, here.
pub fn description_of(name: &str) -> &'static str {
    if let Some(about) = crate::about::of(name) {
        return about.text;
    }
    match by_name(name) {
        Some(kind) => kind.description,
        None if name == "output" => "What the host hears.",
        None => "",
    }
}

/// Every kind, in the order the player's list has them. The output is not here: every document
/// makes its own.
pub fn kinds() -> &'static [Kind] {
    static KINDS: &[Kind] = &[
        Kind {
            key: "va",
            name: "VA oscillator",
            title: "VA oscillator",
            insertable: true,
            category: OSCILLATORS,
            description: "A virtual analogue oscillator: a sine, triangle, saw, or square, the saw and square smoothed at their jumps so that they do not fold back. With no key tracking it plays its frequency, and is an LFO.",
            make: || Arc::new(Oscillator::ratio(1.0)),
        },
        Kind {
            key: "wavetable",
            name: "wavetable oscillator",
            title: "wavetable oscillator",
            insertable: true,
            category: OSCILLATORS,
            description: "Plays a table of single cycles, after Vital's: the frame chooses where in the table it plays. Up to 16 copies in unison, phase warps, and spectral warps; tables load from Serum's and Surge's files.",
            make: || {
                Arc::new(WavetableOscillator {
                    table_name: "sine to square".into(),
                    ..WavetableOscillator::ratio(default_table(), 1.0)
                })
            },
        },
        Kind {
            key: "envelope",
            name: "envelope",
            title: "envelope",
            insertable: true,
            category: MODULATORS,
            description: "Attack, decay, sustain, and release, from 0 to 1, open while the key is held and its gate is open. Gated, it holds at the sustain level; one-shot, it plays attack, decay, and release whatever the gate does; looping, it attacks again after each decay while the gate is open. Its end output is 1 for the sample its release ends.",
            make: || {
                Arc::new(Envelope {
                    attack: 0.005,
                    decay: 0.3,
                    sustain: 0.7,
                    release: 0.3,
                    retrigger: Retrigger::EveryNote,
                    mode: EnvelopeMode::Gated,
                    retrigger_on_glide: false,
                })
            },
        },
        Kind {
            key: "gain",
            name: "gain",
            title: "gain",
            insertable: true,
            category: MIXING,
            description: "Multiplies sound by its gain: at 1 the sound is as it was, at 0 silence.",
            make: || Arc::new(Gain { gain: 1.0 }),
        },
        Kind {
            key: "pan",
            name: "pan",
            title: "pan",
            insertable: true,
            category: MIXING,
            description: "Moves sound between the left, at -1, and the right, at 1.",
            make: || Arc::new(Pan { pan: 0.0 }),
        },
        Kind {
            key: "filter",
            name: "filter",
            title: "filter",
            insertable: true,
            category: FILTERS,
            description: "A state-variable filter of two poles: low pass, band pass, high pass, notch, or peak. Its cutoff and Q may move at audio rate.",
            make: || Arc::new(Filter::low_pass(1000.0)),
        },
        Kind {
            key: "ladder",
            name: "ladder filter",
            title: "ladder filter",
            insertable: true,
            category: FILTERS,
            description: "Four one-pole stages in a loop, as Moog's ladder, driven through one tanh: low pass of 24 or 12 dB an octave, band pass, or high pass.",
            make: || Arc::new(Ladder::low_pass(1000.0)),
        },
        Kind {
            key: "splitter",
            name: "band splitter",
            title: "band splitter",
            insertable: true,
            category: FILTERS,
            description: "Splits sound into bands by frequency, 2 to 8, each up to its top, the last up to the top of hearing. Exact, the bands add up to the sound, sloping 6 dB an octave and each 3 dB down at its crossover; Linkwitz-Riley, they slope 24 dB an octave, 6 dB down at the crossover, and add up to the sound in level with its phase turned.",
            make: || Arc::new(Splitter::new(3)),
        },
        Kind {
            key: "delay",
            name: "delay",
            title: "delay",
            insertable: true,
            category: EFFECTS,
            description: "The sound again, so many seconds later, and nothing more: for loops of your own in a cycle. Moving the time bends the pitch, as tape does. It keeps up to its longest, a setting, a second to begin with.",
            make: || Arc::new(Delay { time: 0.25, longest: 1.0 }),
        },
        Kind {
            key: "echo",
            name: "echo",
            title: "echo",
            insertable: true,
            category: EFFECTS,
            description: "Echoes, each so many dB quieter than the one before, through a low cut and a high cut, crossing from side to side by the cross, 1 for ping pong, and mixed with the sound by the mix. Saturate lets the feedback past 0 dB, a tanh holding it down.",
            make: || Arc::new(Echo::default()),
        },
        Kind {
            key: "chorus",
            name: "chorus",
            title: "chorus",
            insertable: true,
            category: EFFECTS,
            description: "Up to four copies of the sound, each delayed by a time swinging slowly about the delay by the depth, in milliseconds, the right side a quarter of a cycle behind the left, mixed with the sound.",
            make: || Arc::new(Chorus::default()),
        },
        Kind {
            key: "flanger",
            name: "flanger",
            title: "flanger",
            insertable: true,
            category: EFFECTS,
            description: "One copy of the sound delayed by a few milliseconds swinging about the delay, fed back into itself by the feedback, from -0.95 to 0.95, and mixed with the sound: the sweeping comb of a jet.",
            make: || Arc::new(Flanger::default()),
        },
        Kind {
            key: "reverb",
            name: "reverb",
            title: "reverb",
            insertable: true,
            category: EFFECTS,
            description: "A room of eight lines feeding one another. Its decay is the seconds it takes to fall 60 dB, and the top decay the same for the highest frequencies; a pre-delay before it begins; motion, 0 to 1, keeps its tail from ringing; the mix sets how much is heard. Its size, a setting, from 0.25 to 2.",
            make: || Arc::new(Reverb::default()),
        },
        Kind {
            key: "string",
            name: "string",
            title: "string",
            insertable: true,
            category: FILTERS,
            description: "A plucked string, rung by the sound put into it: a burst of noise plucks it, a steady sound bows it. It plays the note, falls 60 dB in its decay at its fundamental, and its brightness, in harmonics, is how far either side of the fundamental its loop lets through.",
            make: || Arc::new(StringResonator::default()),
        },
        Kind {
            key: "phaser",
            name: "phaser",
            title: "phaser",
            insertable: true,
            category: EFFECTS,
            description: "The sound through 2 to 12 allpasses sweeping from low to high and back at the rate, fed back by the feedback, and mixed with the sound; at a mix of a half the notches are deepest.",
            make: || Arc::new(Phaser::default()),
        },
        Kind {
            key: "width",
            name: "width",
            title: "width",
            insertable: true,
            category: MIXING,
            description: "Stereo width by mid and side: 0 mono, 1 as it was, 2 twice as wide; and mono below a frequency, for bass that stays in the middle. A mono below of nothing leaves the sides whole.",
            make: || Arc::new(Width { width: 1.0, mono_below: 0.0 }),
        },
        Kind {
            key: "distortion",
            name: "distortion",
            title: "distortion",
            insertable: true,
            category: EFFECTS,
            description: "The sound times the drive through a shape: soft, hard, fold, or lopsided by the bias for even harmonics, and mixed with the sound; oversampled 4 times to begin with, and antialiased, so that little folds back.",
            make: || Arc::new(Distortion { shape: DistortionShape::Soft, drive: 2.0, bias: 0.2, mix: 1.0, oversampling: Oversampling::Four }),
        },
        Kind {
            key: "bit crusher",
            name: "bit crusher",
            title: "bit crusher",
            insertable: true,
            category: EFFECTS,
            description: "Each sample rounded to so many bits, which need not be whole, mixed with the sound. For a lower rate, sample and hold.",
            make: || Arc::new(Crusher { bits: 8.0, mix: 1.0 }),
        },
        Kind {
            key: "eq",
            name: "EQ band",
            title: "EQ band",
            insertable: true,
            category: FILTERS,
            description: "A band of an equalizer: a bell, the gain in dB at its frequency and none far from it, as wide as its Q says; or a low or high shelf, the gain below or above its frequency and half of it there.",
            make: || Arc::new(EqBand { band: EqResponse::Bell, frequency: 1000.0, gain: 0.0, q: 1.0 }),
        },
        Kind {
            key: "formant",
            name: "formant filter",
            title: "formant filter",
            insertable: true,
            category: FILTERS,
            description: "Five band passes at a tenor's formants: the vowel from 0, a, through e, i, and o to 4, u, gliding between; the shift in semitones moves them all. A saw through it speaks.",
            make: || Arc::new(Formant { vowel: 0.0, shift: 0.0 }),
        },
        Kind {
            key: "frequency shifter",
            name: "frequency shifter",
            title: "frequency shifter",
            insertable: true,
            category: EFFECTS,
            description: "Moves every frequency up by the shift in hertz, or down below nothing, so that harmonics cease to be harmonic; mixed with the sound. A few hertz apart on the two sides, it swirls.",
            make: || Arc::new(FrequencyShifter { shift: 5.0, mix: 0.5 }),
        },
        Kind {
            key: "compressor",
            name: "compressor",
            title: "compressor",
            insertable: true,
            category: EFFECTS,
            description: "Above the threshold, the sound rises 1 dB for every ratio dB, across a soft knee, the reduction reached in the attack and let go in the release, each in seconds to go 60 dB of the way; then the makeup. Its reduction in dB is an output; with its sidechain on, it listens to the sidechain.",
            make: || Arc::new(Compressor::default()),
        },
        Kind {
            key: "level follower",
            name: "level follower",
            title: "level follower",
            insertable: true,
            category: MODULATORS,
            description: "How loud the sound is, from 0 to 1, rising in its attack and falling in its release, each in seconds to go 60 dB of the way: so a drum may open a filter, or a bass duck a pad.",
            make: || Arc::new(Follower { attack: 0.005, release: 0.05 }),
        },
        Kind {
            key: "korg 35",
            name: "Korg 35",
            title: "Korg 35",
            insertable: true,
            category: FILTERS,
            description: "The MS-20's filter, from Surge XT: low pass of 12 dB an octave, or high pass; its resonance from 0 to 1, where it sings; its saturation from 0 to 4 in the loop.",
            make: || Arc::new(Korg35 { high_pass: false, cutoff: 1000.0, resonance: 0.3, saturation: 1.0, tracking: 0.0 }),
        },
        Kind {
            key: "diode ladder",
            name: "diode ladder",
            title: "diode ladder",
            insertable: true,
            category: FILTERS,
            description: "The TB-303's filter, from Surge XT: four poles coupled as diodes couple them, taken after one to four for 6 to 24 dB an octave; its resonance from 0 to 1.",
            make: || Arc::new(DiodeLadder { poles: 4, cutoff: 1000.0, resonance: 0.3, tracking: 0.0 }),
        },
        Kind {
            key: "comb",
            name: "comb",
            title: "comb",
            insertable: true,
            category: FILTERS,
            description: "The sound fed back through a delay of one period of the note, falling 60 dB in its decay: ringing at the pitch and every harmonic, or, negative, at the odd harmonics an octave down. Mixed with the sound.",
            make: || Arc::new(Comb::default()),
        },
        Kind {
            key: "pitch shifter",
            name: "pitch shifter",
            title: "pitch shifter",
            insertable: true,
            category: EFFECTS,
            description: "Moves the sound's pitch by the shift in semitones, by two taps sweeping a window of milliseconds and crossfading; a longer window smears less and echoes more. Mixed with the sound.",
            make: || Arc::new(PitchShifter { shift: 12.0, window: 40.0, mix: 0.5 }),
        },
        Kind {
            key: "vocoder",
            name: "vocoder",
            title: "vocoder",
            insertable: true,
            category: EFFECTS,
            description: "The carrier, a saw or a chord, split into 4 to 32 bands from low to high, each turned up and down by how loud the modulator, a voice or a drum, is in the same band, with an attack and release.",
            make: || Arc::new(Vocoder::default()),
        },
        Kind {
            key: "noise",
            name: "noise",
            title: "noise",
            insertable: true,
            category: OSCILLATORS,
            description: "White, pink, or brown noise, each as loud as white.",
            make: || {
                Arc::new(Noise {
                    colour: NoiseColour::White,
                    stereo: true,
                })
            },
        },
        Kind {
            key: "sample and hold",
            name: "sample and hold",
            title: "sample and hold",
            insertable: true,
            category: OSCILLATORS,
            description: "An oscillator that holds a value until it takes the next, frequency times a second: drawn at random, or what its sound input hears, which brings the sound's rate down. Put into a path of sound, it holds that sound, 8000 times a second.",
            make: || Arc::new(SampleAndHold::hertz(2.0)),
        },
        Kind {
            key: "macro",
            name: "macro",
            title: "macro",
            insertable: true,
            category: MODULATORS,
            description: "One of the 1024 macros the host automates, from 0 to 1.",
            make: || Arc::new(Macro { index: 0 }),
        },
        Kind {
            key: "alternator",
            name: "alternator",
            title: "alternator",
            insertable: true,
            category: MODULATORS,
            description: "Counts the notes played on the whole instrument, and gives each note its step, from 0 at the first to 1 at the last. With two steps in turn, one note is 0 and the next 1: a flip-flop of notes.",
            make: || {
                Arc::new(Alternator {
                    steps: 2,
                    order: AlternatorOrder::InTurn,
                })
            },
        },
        Kind {
            key: "flip-flop",
            name: "flip-flop",
            title: "flip-flop",
            insertable: true,
            category: LOGIC,
            description: "Goes from -1 to 1, or 1 to -1, each time its trigger rises through 0.5, one sample late. From a square wave it makes one an octave down, a sub-oscillator; into a gate, it opens it every other time.",
            make: || {
                Arc::new(FlipFlop {
                    retrigger: Retrigger::EveryNote,
                })
            },
        },
        Kind {
            key: "lorenz",
            name: "Lorenz",
            title: "Lorenz",
            insertable: true,
            category: MODULATORS,
            description: "The Lorenz attractor: three outputs, x, y, and z, from about -1 to 1, that wander without ever repeating or running away. At a speed of 1 it swings from one side to the other about once a second.",
            make: || Arc::new(Lorenz { speed: 1.0 }),
        },
        Kind {
            key: "comparator",
            name: "comparator",
            title: "comparator",
            insertable: true,
            category: LOGIC,
            description: "1 while a is at b or above, and 0 once a falls more than the hysteresis below b, so a signal hovering at b does not chatter.",
            make: || Arc::new(Comparator { hysteresis: 0.05 }),
        },
        Kind {
            key: "logic",
            name: "logic",
            title: "logic",
            insertable: true,
            category: LOGIC,
            description: "And, or, xor, or a alone, on two gates open from 0.5; inverted, nand, nor, xnor, or not. Its output is 1 or 0.",
            make: || {
                Arc::new(Logic {
                    operator: LogicOperator::And,
                    invert: false,
                })
            },
        },
        Kind {
            key: "math",
            name: "math",
            title: "math",
            insertable: true,
            category: LOGIC,
            description: "The lower or higher of a and b, a less b, a without its sign, or a crossfade from a to b by the mix. On signals from 0 to 1, min is a fuzzy and and max a fuzzy or; on sound, absolute value puts it up an octave.",
            make: || {
                Arc::new(Math {
                    operator: MathOperator::Min,
                })
            },
        },
        Kind {
            key: "counter",
            name: "counter",
            title: "counter",
            insertable: true,
            category: LOGIC,
            description: "Lets through one in every count of the times its trigger opens, the first after a reset, as long as the trigger stays open. Its step says where in the count the latest opening fell, from 0 to 1.",
            make: || Arc::new(Counter { count: 2 }),
        },
        Kind {
            key: "probability gate",
            name: "probability gate",
            title: "probability gate",
            insertable: true,
            category: LOGIC,
            description: "Sends each opening of its trigger to a with the probability, or else to b, for as long as the trigger stays open.",
            make: || Arc::new(ProbabilityGate { probability: 0.5 }),
        },
        Kind {
            key: "probe",
            name: "probe",
            title: "probe",
            insertable: true,
            category: DEBUGGING,
            description: "Passes its sound through untouched and says what it hears: the value, mean, range, peak, RMS, note, or frequency. Once or every interval from its windup after each note, summing up the interval before; or at each opening of its trigger. Per voice, of the latest note or every voice.",
            make: || Arc::new(Probe::default()),
        },
        Kind {
            key: "note",
            name: "note",
            title: "note",
            insertable: false,
            category: CORE,
            description: "The note being played, as signals: its velocity, from 0 to 1; its gate, 1 while the key is held; its key, the key played in whole semitones from the A at 440 Hz; and its pitch, in semitones from the same A, which glides where the key jumps.",
            make: || Arc::new(NoteSignals),
        },
        Kind {
            key: "voice sum",
            name: "summed voices",
            title: "voice sum",
            insertable: false,
            category: CORE,
            description: "Where each voice ends and the voices are added together. What comes after it is heard once, for all of them.",
            make: || Arc::new(SummedVoices { gain: 1.0 }),
        },
        Kind {
            key: "modulation",
            name: "modulation",
            title: "modulation",
            insertable: false,
            category: CORE,
            description: "Puts a modulator onto an input in a straight line: its minimum where the modulator is at its lowest, and its maximum where it is at its highest.",
            make: || {
                Arc::new(Modulation {
                    lowest: -1.0,
                    highest: 1.0,
                    minimum: 0.0,
                    maximum: 1.0,
                })
            },
        },
    ];
    KINDS
}

/// The kind a request names.
pub fn by_key(key: &str) -> Option<&'static Kind> {
    kinds().iter().find(|kind| kind.key == key)
}

/// The kind the engine calls `name`.
pub fn by_name(name: &str) -> Option<&'static Kind> {
    kinds().iter().find(|kind| kind.name == name)
}

/// The table a new wavetable oscillator plays: 64 frames from a sine through a saw to a square,
/// made once and shared.
pub fn default_table() -> Arc<Wavetable> {
    static TABLE: OnceLock<Arc<Wavetable>> = OnceLock::new();
    Arc::clone(TABLE.get_or_init(|| {
        let frames = 64;
        Arc::new(Wavetable::from_harmonics(frames, |frame, harmonic| {
            let along = frame as f32 / (frames - 1) as f32;
            let h = harmonic as f32;
            let saw = 2.0 / (std::f32::consts::PI * h);
            if harmonic == 1 {
                1.0 + (saw - 1.0) * (2.0 * along).min(1.0)
            } else if along <= 0.5 {
                saw * 2.0 * along
            } else if harmonic % 2 == 0 {
                saw * (2.0 - 2.0 * along)
            } else {
                saw * (1.0 + (2.0 * along - 1.0))
            }
        }))
    }))
}
