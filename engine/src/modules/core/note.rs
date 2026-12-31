//! The note: the note being played, given out as signals, for sending where a connection can take
//! it, such as velocity to a filter's cutoff or pitch to an effect's time. Every module is told its
//! note without connections; this is for the rest. Every patch has one (the editing crate's `bare`
//! adds it), and it cannot be inserted, deleted, or replaced. Per voice to begin with, each voice
//! hearing its own note; global, the note is made of all voices, the key most lately pressed and a
//! gate open while any is held (`Note` in engine/src/module.rs).
//!
//! It also holds what is the patch's rather than any module's: the bend range, which every module
//! playing a pitch follows (docs/engine/voices.md, section 1); where the mod wheel starts; how the
//! notes' random numbers are seeded; and, in the category "polyphony", how its group's notes become
//! voices (`VoiceSettings` in engine/src/polyphony.rs; docs/engine/voices.md, section 3). The engine
//! reads them from it (`ModuleSpec::bend_range`, `wheel_start`, `note_seed`, `voice_settings`), the
//! patch's being its first note's, and `Document`'s methods for each read and set them there.
//!
//! Its notes-in inputs are cables (docs/engine/voices.md, section 2.2): with the gate in connected
//! from something copied for a source's channels, its group plays the notes they bring in place of
//! the keys; with it not, they are not heard.
//!
//! Tested in testing/tests/voices.rs (`the_note_module_sends_each_voice_s_own_velocity_gate_and_key`,
//! `the_note_module_says_while_the_pedal_is_down`) and testing/tests/midi.rs (the bend and its
//! range, the mod wheel, its fine part and where it starts, the pressures, random, order, the same
//! in any blocks).

use std::sync::Arc;

use calmsynth_dsp::pitch;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output as OutputPort, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// The note being played, as signals: its velocity, from 0 to 1; its gate, 1 while its key is
/// held and 0 after; its key, the key played in whole semitones from the A above middle C,
/// which moves at once to a key glided to; its pitch, in semitones from the same A, which
/// glides and is bent by the pitch wheel; the pedal, 1 while the sustain pedal is down; the mod
/// wheel, the pitch wheel, and channel pressure, which are the patch's and not the note's; the
/// pressure on the note's own key; a random number drawn when the note began; and its order,
/// how many keys were held (or voices sounded, by its setting) when it began, plus one. Per
/// voice, each voice hears its own note; global, the note most lately pressed, with a gate open
/// while any key is held. Every module is told its note without this; the note module is for
/// sending the note where a connection can take it, such as velocity to a level.
///
/// Its bend range is the semitones the pitch wheel bends every note at its ends, which every
/// module playing a pitch follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteSignals {
    pub bend_range: f32,
    /// Where the mod wheel is, 0 to 1, until the first message that moves it: a patch's, as a
    /// Serum preset keeps its wheel's place.
    pub wheel_start: f32,
    /// Whether the order counts the voices sounding, their tails among them but not those fading
    /// out, rather than the keys held (held or kept by the pedal), with which a new phrase starts
    /// at 1 while tails ring.
    pub order_sounding: bool,
    /// Where the notes' random values begin: at `seed` every time the patch is loaded, or by the
    /// clock when the instance is made (`Engine::set_time_seed`), so they differ each session. The
    /// command line draws by time from 0 unless given `--seed`, and the reference scheduler from 0,
    /// so tests and measures are the same every time. A patch the editing crate makes is by time;
    /// one saved before there was the setting loads fixed at 0, as it played.
    pub seed_by_time: bool,
    pub seed: u32,
    /// How its group's notes become voices (docs/ideas.md, section 2.6).
    pub voices: crate::polyphony::VoiceSettings,
}

impl Default for NoteSignals {
    fn default() -> Self {
        Self {
            bend_range: 2.0,
            wheel_start: 0.0,
            order_sounding: false,
            seed_by_time: false,
            seed: 0,
            voices: crate::polyphony::VoiceSettings::default(),
        }
    }
}

/// The most semitones the pitch wheel may bend.
pub const MOST_BEND: f64 = 48.0;

impl NoteSignals {
    /// The velocity.
    pub const VELOCITY: usize = 0;
    /// The gate, 1 while the key is held, the pedal holding back its release.
    pub const GATE: usize = 1;
    /// The key, a whole number.
    pub const KEY: usize = 2;
    /// The pitch, which glides.
    pub const PITCH: usize = 3;
    /// The sustain pedal, 1 while it is down: the patch's, not the note's. The pedal holds
    /// releases with nothing wired; this is for a patch that wants more, as a damper that follows
    /// the pedal and not only the key.
    pub const PEDAL: usize = 4;
    /// The mod wheel, controller 1 on any channel with its fine part, 0 to 1: the patch's.
    pub const MOD_WHEEL: usize = 5;
    /// The pitch wheel, -1 to 1, for sending elsewhere: every note is bent by it already. Its
    /// fourteen bits do not glide.
    pub const PITCH_BEND: usize = 6;
    /// Channel pressure, 0 to 1.
    pub const AFTERTOUCH: usize = 7;
    /// The pressure on the note's key, 0 to 1: poly aftertouch, or CLAP's pressure expression;
    /// nothing when the key goes down.
    pub const PRESSURE: usize = 8;
    /// Drawn when the note began, -1 to 1, the same in any blocks: from the count of keys pressed
    /// before it and the seed (`random_place` in engine/src/engine.rs), seed 0 drawing as before
    /// there were seeds.
    pub const RANDOM: usize = 9;
    /// 1 for the first note, 2 for one begun while another was held, and so on.
    pub const ORDER: usize = 10;
    /// A second random value drawn when the note began, -1 to 1, apart from the first: drawn at
    /// the same place with its top bit set (`SECOND_RANDOM`).
    pub const RANDOM_2: usize = 11;
    /// How many keys are held now, the same for every voice, changing as keys go down and up.
    pub const KEYS_HELD: usize = 12;

    /// The notes in (docs/ideas.md, section 2.4): where its gate is connected from something
    /// copied for a source's notes, its group plays the notes those cables bring, and not the
    /// keys; their pitch, in semitones from the A above middle C, their gate, their velocity, and
    /// their pressure, each of the channel the gate's note came by.
    pub const PITCH_IN: usize = 0;
    pub const GATE_IN: usize = 1;
    pub const VELOCITY_IN: usize = 2;
    pub const PRESSURE_IN: usize = 3;
}

/// A voice of the note: where its mod wheel, channel pressure, and key pressure are on their way,
/// each gliding to a new value in a straight line over a rest's glide (5 ms) as a macro does, as
/// their seven bits would otherwise click; none before the voice's first sample of a note, which
/// takes the value at once. Every other output is constant over a span.
struct NoteVoice {
    glides: [Option<crate::module::Rest>; 3],
    length: u32,
    order_sounding: bool,
}

impl ModuleSpec for NoteSignals {
    fn name(&self) -> &'static str {
        "note"
    }

    fn short_name(&self) -> &'static str {
        "note"
    }

    fn is_core(&self) -> bool {
        true
    }

    fn bend_range(&self) -> Option<f32> {
        Some(self.bend_range)
    }

    fn wheel_start(&self) -> Option<f32> {
        Some(self.wheel_start)
    }

    fn note_seed(&self) -> Option<crate::module::NoteSeed> {
        Some(if self.seed_by_time {
            crate::module::NoteSeed::ByTime
        } else {
            crate::module::NoteSeed::Fixed(self.seed)
        })
    }

    fn voice_settings(&self) -> Option<crate::polyphony::VoiceSettings> {
        Some(self.voices)
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        let mut unused = self.voices.unused();
        if self.seed_by_time {
            unused.push("seed");
        }
        unused
    }

    fn setting_nudge(&self, name: &str) -> Option<f64> {
        crate::polyphony::VoiceSettings::nudge(name)
    }

    fn with_voice_settings(&self, voices: crate::polyphony::VoiceSettings) -> Option<Arc<dyn ModuleSpec>> {
        Some(Arc::new(Self { voices, ..*self }))
    }

    fn settings(&self) -> Vec<Setting> {
        let own = vec![
            Setting {
                category: "",
                name: "bend range",
                value: SettingValue::Number { value: f64::from(self.bend_range), unit: "semitones" },
            },
            Setting {
                category: "",
                name: "mod wheel at start",
                value: SettingValue::Number { value: f64::from(self.wheel_start), unit: "" },
            },
            Setting {
                category: "",
                name: "order counts",
                value: SettingValue::Choice {
                    chosen: usize::from(self.order_sounding),
                    options: options::ORDER_COUNTS,
                },
            },
            Setting {
                category: "",
                name: "random seed",
                value: SettingValue::Choice { chosen: usize::from(self.seed_by_time), options: options::NOTE_SEEDS },
            },
            Setting {
                category: "",
                name: "seed",
                value: SettingValue::Number { value: f64::from(self.seed), unit: "" },
            },
        ];
        own.into_iter().chain(self.voices.settings()).collect()
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        if let Some(voices) = self.voices.with_setting(name, change) {
            changed.voices = voices?;
            return Ok(Arc::new(changed));
        }
        match name {
            "bend range" => {
                changed.bend_range = match change.number()? {
                    semitones if (0.0..=MOST_BEND).contains(&semitones) => semitones as f32,
                    _ => return Err(EditError::OutOfRange),
                }
            }
            "mod wheel at start" => {
                changed.wheel_start = match change.number()? {
                    at if (0.0..=1.0).contains(&at) => at as f32,
                    _ => return Err(EditError::OutOfRange),
                }
            }
            "order counts" => changed.order_sounding = change.choice(options::ORDER_COUNTS)? == 1,
            "random seed" => changed.seed_by_time = change.choice(options::NOTE_SEEDS)? == 1,
            "seed" => {
                changed.seed = match change.number()? {
                    seed if (0.0..=options::MOST_SEED).contains(&seed) && seed.fract() == 0.0 => seed as u32,
                    _ => return Err(EditError::OutOfRange),
                }
            }
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        // Cables: what is connected arrives as it is, never by way of a modulation.
        let notes_in =
            |name| Input { straight: true, ..Input::parameter(name, 0.0, Combines::Adds) }.in_category("notes in");
        vec![
            notes_in("pitch in").unit("semitones"),
            notes_in("gate in"),
            notes_in("velocity in"),
            notes_in("pressure in"),
        ]
    }

    fn outputs(&self) -> Vec<OutputPort> {
        vec![
            OutputPort::mono("velocity", 0.0, 1.0).sound(),
            OutputPort::mono("gate", 0.0, 1.0).sound(),
            // The keys of a keyboard, from its lowest to its highest.
            OutputPort::mono("key", -69.0, 58.0).sound(),
            OutputPort::mono("pitch", -69.0, 58.0).sound(),
            OutputPort::mono("pedal", 0.0, 1.0).sound(),
            OutputPort::mono("mod wheel", 0.0, 1.0).sound(),
            OutputPort::mono("pitch bend", -1.0, 1.0).sound(),
            OutputPort::mono("aftertouch", 0.0, 1.0).sound(),
            OutputPort::mono("pressure", 0.0, 1.0).sound(),
            OutputPort::mono("random", -1.0, 1.0).sound(),
            // A chord of up to eight, for a modulation to spread.
            OutputPort::mono("order", 1.0, 8.0).sound(),
            OutputPort::mono("random 2", -1.0, 1.0).sound(),
            OutputPort::mono("keys held", 0.0, 16.0).sound(),
        ]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<NoteVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        let length = crate::module::rest_glide_samples(config.sample_rate);
        Each::build(voices, || NoteVoice { glides: [None; 3], length, order_sounding: self.order_sounding })
    }
}

impl Voice for NoteVoice {
    fn note_on(&mut self, _: bool) {
        self.glides = [None; 3];
    }

    fn process(&mut self, note: &Note, _: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let gate = if note.gate { 1.0 } else { 0.0 };
        let key = f32::from(note.key) - 69.0;
        let pitch = pitch::semitones_between(440.0, note.frequency) as f32;
        outputs.mono(NoteSignals::VELOCITY).fill(note.velocity);
        outputs.mono(NoteSignals::GATE).fill(gate);
        outputs.mono(NoteSignals::KEY).fill(key);
        outputs.mono(NoteSignals::PITCH).fill(pitch);
        outputs.mono(NoteSignals::PEDAL).fill(if note.pedal { 1.0 } else { 0.0 });
        outputs.mono(NoteSignals::PITCH_BEND).fill(note.bend);
        outputs.mono(NoteSignals::RANDOM).fill(note.random);
        outputs.mono(NoteSignals::RANDOM_2).fill(note.random_2);
        outputs.mono(NoteSignals::KEYS_HELD).fill(note.keys_held);
        let order = if self.order_sounding { note.sounding_order } else { note.held_order };
        outputs.mono(NoteSignals::ORDER).fill(order);
        let targets = [note.wheel, note.aftertouch, note.pressure];
        let ports = [NoteSignals::MOD_WHEEL, NoteSignals::AFTERTOUCH, NoteSignals::PRESSURE];
        for ((glide, target), port) in self.glides.iter_mut().zip(targets).zip(ports) {
            crate::modules::modulators::glide_to(glide, target, self.length, outputs.mono(port));
        }
    }
}
