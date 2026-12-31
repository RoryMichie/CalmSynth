//! Running what is handed over, on the audio side.

use calmsynth_dsp::pitch::frequency_of_key;

use crate::document::{End, ModuleId};
use crate::module::{
    CHUNK, MACROS, MIDI_CONTROLS, MOST_GROUPS, MOST_LANES, MOST_RUNNING_VOICES, Note, NoteTiming, Report, SYNC_TEMPO,
    midi_place,
};
use crate::modules::stack::{MOST_SOURCES, MOST_STACKED};
use crate::plan::{GroupPlaying, Handover, Parallel, Playing, Serial, Tapped};
use crate::polyphony::{
    ChordMove, ChordMoves, ChordRules, ChordVoices, Chords, Glide, Glider, Mono, MonoChange, OldNotes, PolyGlide,
    Polyphony, SmartGlide, fade_samples,
};
use crate::safety::{OVER, Safety};

/// What a player did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Played {
    /// A key went down. Keys are numbered as MIDI numbers them, and velocity runs from 0 to 1.
    Pressed { key: u8, velocity: f32 },
    /// A key came up.
    Released { key: u8 },
    /// A note began on a key, known by a number its host gave it, as CLAP's note id is: a key
    /// pressed, whose voice is that note's. Several notes may hold one key, each by its own
    /// number, beside the key pressed with none.
    PressedNote { key: u8, velocity: f32, note: u32 },
    /// The note of that number ended. While another note holds its key, or the key is held
    /// with no number, only the voices playing that note are let go, after the group's release
    /// hold and under the pedal as a key's are; the key itself, as MIDI notes, a mono group
    /// and smart glide know it, is still held. The last note to leave a key is the key coming
    /// up. A number that began no note is a key with no number coming up.
    ReleasedNote { key: u8, note: u32 },
    /// The host set a macro, one of [`MACROS`], to a value from 0 to 1.
    Macro { index: usize, value: f32 },
    /// Where an input rests was set, in the input's units: it moves there in a straight line
    /// over [`REST_GLIDE_SECONDS`](crate::module::REST_GLIDE_SECONDS). An input the patch does not
    /// have is left alone.
    Rest { input: End, value: f32 },
    /// The sustain pedal went down, or came up. While it is down every key's release is kept
    /// back, as the release hold keeps one for a time, and when it comes up every release kept
    /// is heard at that sample, in the order of the keys; a key pressed again while its release
    /// is kept has the release first. So every patch has the pedal with nothing wired, which is
    /// what a piano's dampers do; the note module says when it is down, for a patch that wants
    /// more.
    Pedal { down: bool },
    /// The host's tempo, in beats a minute, which modules synced to it follow from this sample
    /// ([`Pace`](crate::module::Pace)). Until it is told, the tempo is
    /// [`SYNC_TEMPO`](crate::module::SYNC_TEMPO); a tempo that is not above nothing is passed over.
    Tempo { bpm: f32 },
    /// Where the host's song is at this sample: its beat, the beat its bar began on, how many
    /// beats a bar is, and whether it plays ([`Transport::told`](crate::module::Transport::told)).
    /// Until it is told, it is stopped at the start, four beats a bar.
    Position { beats: f64, bar_start: f64, bar_length: f64, playing: bool },
    /// A MIDI controller moved: its channel, 1 to 16, its number, and its value, 0 to 127. A
    /// controller from 0 to 31 is the coarse part of a fine one, and 32 more its fine part, as
    /// MIDI has them.
    Controller { channel: u8, number: u8, value: u8 },
    /// The pitch wheel, -1 to 1.
    Bend { value: f32 },
    /// Channel pressure, 0 to 1.
    Aftertouch { value: f32 },
    /// The pressure on one key, 0 to 1: poly aftertouch, or the host's pressure expression.
    KeyPressure { key: u8, value: f32 },
    /// What the host's score says of the notes that begin from this sample until it says again
    /// (docs/engine/voices.md, section 1.2): a host that has the score says it before each note.
    /// Until it is told, every note has [`NoteTiming::UNTOLD`].
    Timing { timing: NoteTiming },
}

/// Something a player did, and when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    /// The sample of the block it falls on, which must be one the block has.
    pub at: usize,
    pub played: Played,
}

/// What a module told the player, and when: a probe's reading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub module: ModuleId,
    /// The sample of the stream it was made at, counted from the start.
    pub time: u64,
    /// What the module said; its voice is none where the module is global.
    pub report: Report,
}

/// The most readings the engine keeps before they are taken; more are dropped, and counted.
pub const MOST_READINGS: usize = 256;

/// What a tapped port gave over one span ([`Engine::process_tapped`]).
pub struct TapHeard<'a> {
    /// Which of the taps asked for.
    pub tap: usize,
    /// The sample of the stream the span began at.
    pub at: u64,
    /// For a per-voice module, the voice and its note; nothing for a global module.
    pub voice: Option<TapVoice>,
    /// Its first two channels: a port of one channel gives it as both.
    pub left: &'a [f32],
    pub right: &'a [f32],
}

/// A voice heard by a tap: its number, the key it plays, and how many keys had been pressed
/// before its note, which tells one note from the next on the same voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TapVoice {
    pub voice: usize,
    pub key: u8,
    pub press: u64,
}

/// Runs the plan it was last handed, on the state handed on with it. Nothing here allocates or
/// frees.
///
/// Time is cut into chunks of [`CHUNK`] samples counted from the start of the stream, whatever
/// the sizes of the host's blocks, and a span never crosses from one chunk into the next, nor
/// past an event.
///
/// At any one sample, things happen in this order: if the sample begins a chunk, voices that
/// have finished are let go; then what was played at that sample takes effect; then the sample
/// is made. A voice has finished when its key is released and none of its modules holds it.
/// Looking only where a chunk begins costs a finished voice at most one chunk more, and keeps
/// the moment a voice ends from depending on the sizes of the host's blocks.
pub struct Engine {
    running: Option<Box<Handover>>,
    /// Whether the last block's taps were told to the running handover, so that it is told
    /// again when they stop.
    tapping: bool,
    /// How far into the present chunk the stream is, and into the stream, in samples.
    into_chunk: usize,
    now: u64,
    /// A voice board for each group of voices (docs/ideas.md, section 2.6), in the order of the
    /// plan's groups, the patch's own first, `groups` of them in use; made with the engine, so
    /// that a plan of more groups takes boards that are there.
    boards: Vec<VoiceBoard>,
    groups: usize,
    /// What the host plays that is the patch's and not a group's.
    host: Host,
    /// The keys held, as MIDI notes gives them, a channel for each key (docs/ideas.md, section
    /// 2.3); and the place among the plan's groups of the channels of MIDI notes, where anything
    /// is copied for them, whose board is not used.
    keys: Keys,
    /// The groups that are sources of notes, as the plan has them.
    sources: Sources,
    /// Which channel of each source other than the keys began a note last, by its own gate.
    source_notes: Box<SourceNotes>,
    /// What modules have told the player and nobody has yet taken, in room made when the engine
    /// was; and how many were dropped for want of it.
    readings: Vec<Reading>,
    dropped: u64,
    /// Modules found unsound and not yet taken ([`Engine::take_unsound`]), in room made when
    /// the engine was; more than it has room for are lost, and found again a second on.
    unsound: Vec<ModuleId>,
    /// The limiter on the final output, and what of its going over full scale is to be told;
    /// and whether it is on, which the host turns on where the sound is heard.
    safety: Safety,
    safe: bool,
}

/// How many modules found unsound the engine keeps until they are taken.
const MOST_UNSOUND: usize = 64;

/// What a module found unsound tells the player ([`Report::reads`]).
pub const UNSOUND: &str = "not a number";

/// What the host plays that belongs to the patch and not to a group of its voices: the pedal,
/// the macros, the controllers, the wheels, the pressures, and the tempo, and where the notes'
/// random values begin.
struct Host {
    /// Whether the sustain pedal is down, which every note is told.
    pedal: bool,
    /// What each macro was most lately set to.
    macros: [f32; MACROS],
    /// The MIDI controllers, each 0 to 1 ([`midi_place`]), and the 7-bit values they were made
    /// from.
    midi: [f32; MIDI_CONTROLS],
    midi_raw: [u8; MIDI_CONTROLS],
    /// Whether a message has moved the mod wheel, after which a new plan's start for it is not
    /// taken.
    wheel_moved: bool,
    /// The pitch wheel, -1 to 1, and the semitones it bends at its ends, the note's setting.
    bend: f32,
    bend_range: f32,
    /// Channel pressure, and each key's own.
    aftertouch: f32,
    key_pressure: [f32; 128],
    /// The host's tempo over [`SYNC_TEMPO`], at which synced modules play.
    pace: f32,
    /// Where the host's song is.
    transport: crate::module::Transport,
    /// Where the notes' random values begin, as the patch's note says; and the number drawn from
    /// the clock for a patch that says by time, which whoever makes the engine gives.
    note_seed: crate::module::NoteSeed,
    time_seed: u64,
    /// The notes held that their host numbered, each its key and number, in the first
    /// `held_count` places; and the keys held with no number.
    held_notes: [(u8, u32); MOST_HELD_NOTES],
    held_count: usize,
    plain: [bool; 256],
    /// What the host's score last said of the notes to come, and what it had said when each key
    /// last went down, which is that key's note's.
    timing: NoteTiming,
    timing_of: [NoteTiming; 128],
}

impl Host {
    fn new() -> Self {
        Self {
            pedal: false,
            macros: [0.0; MACROS],
            midi: [0.0; MIDI_CONTROLS],
            midi_raw: [0; MIDI_CONTROLS],
            wheel_moved: false,
            bend: 0.0,
            bend_range: 2.0,
            aftertouch: 0.0,
            key_pressure: [0.0; 128],
            pace: 1.0,
            transport: crate::module::Transport::START,
            note_seed: crate::module::NoteSeed::Fixed(0),
            time_seed: 0,
            held_notes: [(0, 0); MOST_HELD_NOTES],
            held_count: 0,
            plain: [false; 256],
            timing: NoteTiming::UNTOLD,
            timing_of: [NoteTiming::UNTOLD; 128],
        }
    }

    /// A MIDI controller moved, on `channel` from 1: its value kept for that channel and for
    /// any. A coarse part sets its fine part to nothing, as MIDI has it, and a fine part makes
    /// the pair one value of 14 bits, (coarse + fine / 128) / 127 held to 1.
    fn controller(&mut self, channel: u8, number: u8, value: u8) {
        let number = number & 0x7F;
        let value = value & 0x7F;
        self.wheel_moved |= number == 1 || number == 33;
        for channel in [None, Some(channel.clamp(1, 16))] {
            let place = midi_place(channel, number);
            self.midi_raw[place] = value;
            self.midi[place] = f32::from(value) / 127.0;
            let (coarse, fine) = match number {
                0..=31 => (number, number + 32),
                32..=63 => (number - 32, number),
                _ => continue,
            };
            if number == coarse {
                self.midi_raw[midi_place(channel, fine)] = 0;
            }
            // The fine part fills in between the coarse part's steps, so that a controller of
            // seven bits alone reaches 1 at 127, and one of fourteen moves smoothly to there.
            let both = f32::from(self.midi_raw[midi_place(channel, coarse)])
                + f32::from(self.midi_raw[midi_place(channel, fine)]) / 128.0;
            self.midi[midi_place(channel, coarse)] = (both / 127.0).min(1.0);
        }
    }

    /// What was played that is the patch's and not a key's: a macro, a rest, the tempo, a
    /// controller, the wheels, or the pressures.
    fn play(&mut self, running: &mut Handover, played: Played, now: u64, sample_rate: f64) {
        match played {
            Played::Macro { index, value } => {
                if let Some(macro_value) = self.macros.get_mut(index) {
                    *macro_value = value.clamp(0.0, 1.0);
                }
            }
            Played::Rest { input, value } => {
                running.set_rest(input, value);
            }
            Played::Tempo { bpm } => {
                if let Some(pace) = pace_of(bpm) {
                    self.pace = pace;
                    self.transport.retime(now, pace, sample_rate);
                }
            }
            Played::Position { beats, bar_start, bar_length, playing } => {
                self.transport.told(now, beats, bar_start, bar_length, playing, sample_rate);
            }
            Played::Controller { channel, number, value } => self.controller(channel, number, value),
            Played::Bend { value } => {
                if !value.is_nan() {
                    self.bend = value.clamp(-1.0, 1.0);
                }
            }
            Played::Aftertouch { value } => {
                if !value.is_nan() {
                    self.aftertouch = value.clamp(0.0, 1.0);
                }
            }
            Played::KeyPressure { key, value } => {
                if !value.is_nan() {
                    self.key_pressure[usize::from(key & 0x7F)] = value.clamp(0.0, 1.0);
                }
            }
            Played::Timing { timing } => self.timing = timing.sound(),
            // The keys and the pedal are each group's (Engine::play).
            Played::Pressed { .. }
            | Played::Released { .. }
            | Played::PressedNote { .. }
            | Played::ReleasedNote { .. }
            | Played::Pedal { .. } => {}
        }
    }

    /// How many hold a key: its notes by number, and the key pressed with none.
    fn holders(&self, key: u8) -> usize {
        self.held_notes[..self.held_count].iter().filter(|held| held.0 == key).count()
            + usize::from(self.plain[usize::from(key)])
    }

    /// A key played, as the keys and the groups are to hear it: the key going down or coming
    /// up, with the number its voices are known by; or, for a note ending while its key is
    /// still held, the number whose voices alone are let go.
    fn told(&mut self, played: Played) -> (Played, Option<u32>, Option<(u8, Option<u32>)>) {
        if let Played::Pressed { key, .. } | Played::PressedNote { key, .. } = played {
            self.timing_of[usize::from(key & 0x7F)] = self.timing;
        }
        match played {
            Played::Pressed { key, .. } => {
                self.plain[usize::from(key)] = true;
                (played, None, None)
            }
            Played::PressedNote { key, velocity, note } => {
                let held = &mut self.held_notes[..self.held_count];
                let known = held.contains(&(key, note));
                // More notes held than are kept count of: a key with no number.
                let tag = if known {
                    Some(note)
                } else if self.held_count < MOST_HELD_NOTES {
                    self.held_notes[self.held_count] = (key, note);
                    self.held_count += 1;
                    Some(note)
                } else {
                    self.plain[usize::from(key)] = true;
                    None
                };
                (Played::Pressed { key, velocity }, tag, None)
            }
            Played::Released { .. } | Played::ReleasedNote { .. } => {
                let (key, tag) = match played {
                    Played::ReleasedNote { key, note } => {
                        match self.held_notes[..self.held_count].iter().position(|held| *held == (key, note)) {
                            Some(place) => {
                                self.held_count -= 1;
                                self.held_notes[place] = self.held_notes[self.held_count];
                                (key, Some(note))
                            }
                            None => (key, None),
                        }
                    }
                    Played::Released { key } => (key, None),
                    _ => unreachable!(),
                };
                if tag.is_none() {
                    self.plain[usize::from(key)] = false;
                }
                let only = (self.holders(key) > 0).then_some((key, tag));
                (Played::Released { key }, None, only)
            }
            played => (played, None, None),
        }
    }
}

/// The most notes held by their numbers at once; a note past them is a key with no number.
const MOST_HELD_NOTES: usize = 256;

/// The keys held, a channel for each key, as MIDI notes gives them (docs/ideas.md, section 2.3):
/// each held key's note, its number counted over every key from 1, and none of them ringing on,
/// as a channel's note ends with its key.
struct Keys {
    notes: [Note; MOST_LANES],
    /// As the modules hear them: bent by the wheel and told the controllers.
    heard: [Note; MOST_LANES],
    /// The keys held, rising, in the first `count` places; and the one pressed last of them.
    sounding: [usize; MOST_LANES],
    count: usize,
    newest: Option<usize>,
    /// The last note's number, and the place every key's note was pressed at, for the newest.
    number: u32,
    began: [u64; MOST_LANES],
    pressed: u64,
    fades: [Option<u32>; MOST_LANES],
    /// The note global modules hear where the patch's own group plays its cables' notes: the
    /// key pressed last, with a gate open while any is held; and as they hear it.
    global: [Note; 1],
    heard_global: [Note; 1],
    /// For a source of notes other than the keys: every channel, sounding; the latest key's note,
    /// as each channel hears it, for as many channels as the largest such source has; and no
    /// fades.
    every: [usize; MOST_LANES],
    root: [Note; MOST_LANES],
    root_count: usize,
    unfaded: [Option<u32>; MOST_LANES],
    /// A board for each group that may be a stack's channels (engine/src/modules/notes/stack.rs),
    /// made with the engine.
    stacks: Vec<StackBoard>,
}

/// A stack's channels as the engine gives them out (engine/src/modules/notes/stack.rs): the group of
/// the source each block carries; for each channel, whether it carries a note, of which block,
/// and which of the source's channels; and the channels that do, rising, each with its source's
/// note, its lane its block.
struct StackBoard {
    blocks: [Option<usize>; MOST_SOURCES],
    count_blocks: usize,
    channels: usize,
    used: [bool; MOST_STACKED],
    block_of: [u8; MOST_STACKED],
    lane_of: [u16; MOST_STACKED],
    sounding: [usize; MOST_STACKED],
    count: usize,
    notes: [Note; MOST_STACKED],
    unfaded: [Option<u32>; MOST_STACKED],
}

impl StackBoard {
    fn new() -> Self {
        Self {
            blocks: [None; MOST_SOURCES],
            count_blocks: 0,
            channels: 0,
            used: [false; MOST_STACKED],
            block_of: [0; MOST_STACKED],
            lane_of: [0; MOST_STACKED],
            sounding: [0; MOST_STACKED],
            count: 0,
            notes: [Note::NONE; MOST_STACKED],
            unfaded: [None; MOST_STACKED],
        }
    }

    /// Takes a plan's blocks and channels; where they differ from what it had, it starts
    /// afresh, giving every channel of a source that plays always a channel of its own, block by
    /// block, and every key held one for each block of the keys.
    fn configure(&mut self, blocks: &[Option<usize>], channels: usize, sources: &Sources, keys: &[usize]) {
        let count = blocks.len().min(MOST_SOURCES);
        if self.blocks[..self.count_blocks] == blocks[..count]
            && self.count_blocks == count
            && self.channels == channels
        {
            return;
        }
        *self = Self::new();
        self.blocks[..count].copy_from_slice(&blocks[..count]);
        self.count_blocks = count;
        self.channels = channels.min(MOST_STACKED);
        for k in 0..count {
            match self.blocks[k] {
                Some(group) if sources.channels[group] > 0 => {
                    for lane in 0..sources.channels[group] {
                        self.give(k, lane);
                    }
                }
                Some(group) if Some(group) == sources.keys => {
                    for &lane in keys {
                        self.give(k, lane);
                    }
                }
                _ => {}
            }
        }
    }

    /// The lowest channel free, given to the source's channel `lane` of block `k`.
    fn give(&mut self, k: usize, lane: usize) -> Option<usize> {
        let channel = (0..self.channels).find(|&channel| !self.used[channel])?;
        self.used[channel] = true;
        self.block_of[channel] = k as u8;
        self.lane_of[channel] = lane as u16;
        Some(channel)
    }

    /// A key went down: a channel for it in each block of the keys that has none, said by
    /// `told`.
    fn press(&mut self, keys_group: usize, lane: usize, told: &mut dyn FnMut(usize, bool)) {
        for k in 0..self.count_blocks {
            if self.blocks[k] != Some(keys_group) {
                continue;
            }
            let carried = (0..self.channels).any(|channel| {
                self.used[channel]
                    && usize::from(self.block_of[channel]) == k
                    && usize::from(self.lane_of[channel]) == lane
            });
            if !carried {
                let first = !self.used[..self.channels].iter().any(|&used| used);
                if let Some(channel) = self.give(k, lane) {
                    told(channel, first);
                }
            }
        }
    }

    /// A key came up: its channels let go, said by `told`.
    fn release(&mut self, keys_group: usize, lane: usize, told: &mut dyn FnMut(usize)) {
        for channel in 0..self.channels {
            if self.used[channel]
                && usize::from(self.lane_of[channel]) == lane
                && self.blocks[usize::from(self.block_of[channel])] == Some(keys_group)
            {
                self.used[channel] = false;
                told(channel);
            }
        }
    }

    /// The channels carrying notes, rising, each with its source's note as the modules hear it,
    /// its lane its block.
    fn hear(&mut self, sources: &Sources, keys_heard: &[Note], root: &Note) {
        self.count = 0;
        for channel in 0..self.channels {
            if !self.used[channel] {
                continue;
            }
            self.sounding[self.count] = channel;
            self.count += 1;
            let lane = usize::from(self.lane_of[channel]);
            let source = self.blocks[usize::from(self.block_of[channel])];
            let note = if source.is_some() && source == sources.keys { keys_heard[lane] } else { *root };
            self.notes[channel] = Note { lane: self.block_of[channel], ..note };
        }
    }

    fn playing(&self) -> GroupPlaying<'_> {
        GroupPlaying {
            sounding: &self.sounding[..self.count],
            newest: &self.sounding[..self.count.min(1)],
            notes: &self.notes,
            fades: &self.unfaded,
            fade_length: 1,
            owns: &[],
            stacked: &self.lane_of,
        }
    }
}

/// The most a note's number is before it goes back to 1: every whole number to it is a float
/// exactly.
const MOST_NUMBER: u32 = 1 << 24;

impl Keys {
    fn new() -> Self {
        Self {
            notes: [Note::NONE; MOST_LANES],
            heard: [Note::NONE; MOST_LANES],
            sounding: [0; MOST_LANES],
            count: 0,
            newest: None,
            number: 0,
            began: [0; MOST_LANES],
            pressed: 0,
            fades: [None; MOST_LANES],
            global: [Note::NONE],
            heard_global: [Note::NONE],
            every: std::array::from_fn(|lane| lane),
            root: [Note::NONE; MOST_LANES],
            root_count: 0,
            unfaded: [None; MOST_LANES],
            stacks: (0..MOST_GROUPS).map(|_| StackBoard::new()).collect(),
        }
    }

    /// What the channels of a source of notes other than the keys are playing: every one of
    /// `channels`, each the latest key's note; the first the newest.
    fn root_playing(&self, channels: usize) -> GroupPlaying<'_> {
        GroupPlaying {
            sounding: &self.every[..channels],
            newest: &self.every[..channels.min(1)],
            notes: &self.root,
            fades: &self.unfaded,
            fade_length: 1,
            owns: &[],
            stacked: &[],
        }
    }

    fn sounding(&self) -> &[usize] {
        &self.sounding[..self.count]
    }

    /// A key went down: its note, numbered after the last. Says whether no key was held before.
    fn press(&mut self, key: u8, velocity: f32, host: &Host) -> bool {
        let lane = usize::from(key & 0x7F);
        let first = self.count == 0;
        self.number = if self.number >= MOST_NUMBER - 1 { 1 } else { self.number + 1 };
        self.notes[lane] = Note {
            frequency: frequency_of_key(key),
            key,
            velocity,
            gate: true,
            pedal: host.pedal,
            lane: key,
            number: self.number,
            timing: host.timing_of[lane],
            ..Note::NONE
        };
        if !self.sounding().contains(&lane) {
            let place = self.sounding().partition_point(|&other| other < lane);
            self.sounding.copy_within(place..self.count, place + 1);
            self.sounding[place] = lane;
            self.count += 1;
        }
        self.began[lane] = self.pressed;
        self.pressed += 1;
        self.newest = Some(lane);
        self.global[0] = self.notes[lane];
        first
    }

    /// A key came up: its note ends there. Says whether it was held.
    fn release(&mut self, key: u8) -> bool {
        let lane = usize::from(key & 0x7F);
        let Some(place) = self.sounding().iter().position(|&other| other == lane) else {
            return false;
        };
        self.notes[lane].gate = false;
        self.sounding.copy_within(place + 1..self.count, place);
        self.count -= 1;
        self.global[0].gate = self.count > 0;
        let (sounding, began) = (&self.sounding[..self.count], &self.began);
        self.newest = sounding.iter().copied().max_by_key(|&other| began[other]);
        true
    }

    /// The notes as the modules hear them, as a group's are heard; and every stack's channels.
    fn hear(&mut self, host: &Host, sources: &Sources) {
        let bent = if host.bend == 0.0 { 1.0 } else { libm::exp2(f64::from(host.bend * host.bend_range) / 12.0) };
        let (wheel, aftertouch, bend) = (host.midi[midi_place(None, 1)], host.aftertouch, host.bend);
        let keys_held = self.count as f32;
        let heard = |note: &Note| Note {
            frequency: note.frequency * bent,
            bend,
            wheel,
            aftertouch,
            pressure: host.key_pressure[usize::from(note.key & 0x7F)],
            keys_held,
            ..*note
        };
        for place in 0..self.count {
            let lane = self.sounding[place];
            self.heard[lane] = heard(&self.notes[lane]);
        }
        self.heard_global[0] = heard(&self.global[0]);
        self.root[..self.root_count].fill(self.heard_global[0]);
        for (stack, board) in self.stacks.iter_mut().enumerate() {
            if sources.stack[stack] {
                board.hear(sources, &self.heard, &self.heard_global[0]);
            }
        }
    }

    fn playing(&self) -> GroupPlaying<'_> {
        GroupPlaying {
            sounding: self.sounding(),
            newest: match &self.newest {
                Some(lane) => std::slice::from_ref(lane),
                None => &[],
            },
            notes: &self.heard,
            fades: &self.fades,
            fade_length: 1,
            owns: &[],
            stacked: &[],
        }
    }
}

/// Which voices of a group are sounding, and what each is playing.
struct VoiceBoard {
    /// The group, as the plan names it: its flow, or none for the patch's own.
    key: Option<crate::document::ModuleId>,
    /// How many voices there are to give out, the spares among them, and how
    /// many of them may sound at once before a note is taken, the group's own.
    voices: usize,
    limit: usize,
    /// The most notes held at once, or none for as many as there are voices.
    held: Option<usize>,
    /// The numbers of the voices that are sounding, rising, in the first `count` places.
    sounding: [usize; MOST_RUNNING_VOICES],
    count: usize,
    /// The numbers of the voices most lately let go, in the first `gone_count` places.
    gone: [usize; MOST_RUNNING_VOICES],
    gone_count: usize,
    notes: [Note; MOST_RUNNING_VOICES],
    keys: [u8; MOST_RUNNING_VOICES],
    /// For each voice, the number its note's host knows the note by, where it gave one; and
    /// the number of the note being pressed now.
    tags: [Option<u32>; MOST_RUNNING_VOICES],
    pressing: Option<u32>,
    /// One note of a key let go while the key is still held ([`Played::ReleasedNote`]): for
    /// each voice, when its release held back is due, with how many are; and whether the pedal
    /// keeps its release, with whether any is kept.
    parting: [Option<u64>; MOST_RUNNING_VOICES],
    partings: usize,
    kept_voice: [bool; MOST_RUNNING_VOICES],
    keeping_voices: bool,
    /// For each voice, how many keys had been pressed before the one it plays.
    began: [u64; MOST_RUNNING_VOICES],
    /// For each voice taken from the group and fading out, how many samples it has faded; and
    /// how long a fade is.
    fades: [Option<u32>; MOST_RUNNING_VOICES],
    fade_length: u32,
    pressed: u64,
    /// The note a global module hears, of the patch's own group.
    global: [Note; 1],
    /// The notes as the modules hear them: bent by the wheel and told the controllers, made
    /// from `notes` and `global` before every span.
    heard: [Note; MOST_RUNNING_VOICES],
    heard_global: [Note; 1],
    polyphony: Polyphony,
    glide: Glide,
    sample_rate: f64,
    /// The keys held, and the pitch, when the group is mono.
    mono: Mono,
    /// What becomes of the notes before when one begins.
    old_notes: OldNotes,
    /// The voice a mono group's note is in: each note begun or retriggered takes a voice of its
    /// own, the one before fading out as a poly group's taken note does.
    mono_voice: usize,
    /// Smart poly glide: how, its window in samples, each voice's pitch, and the chords.
    poly_glide: PolyGlide,
    /// Whether a key played again takes the voice still sounding it.
    reuse: bool,
    window: u64,
    gliders: [Glider; MOST_RUNNING_VOICES],
    chords: Chords,
    /// For each key, whether it has been let go though the group has not yet heard so, its
    /// release held back or kept by the pedal.
    let_go: [bool; 256],
    /// For each key, when its release, held back, is to be heard; how many are; and for how
    /// many samples a release is held back.
    held_back: [Option<u64>; 256],
    holding: usize,
    hold: u64,
    /// The keys whose releases the pedal keeps.
    pedal: Pedal,
    /// Whether the group plays the notes its cables bring (docs/ideas.md, section 2.4), each known
    /// by the channel it came by, which stands where a key stands for the keys: for each
    /// channel, its note's pitch, number, and pressure as last brought; for each voice, its
    /// note's pressure, held once its gate closes; and the sample of the span a note is played
    /// at, from which a voice taken then fades.
    cabled: bool,
    pitch_of: [f64; 256],
    number_of: [u32; 256],
    pressure_of: [f32; 256],
    pressure: [f32; MOST_RUNNING_VOICES],
    offset: u32,
    /// For each channel, the gate as last heard from its cable: the number of the note it
    /// plays, or 0.
    heard_gate: [f32; MOST_LANES],
    /// For each voice, whether its note still holds the channel it came by.
    owns: [bool; MOST_RUNNING_VOICES],
}

impl VoiceBoard {
    fn new() -> Self {
        Self {
            key: None,
            voices: 0,
            limit: 0,
            held: None,
            sounding: [0; MOST_RUNNING_VOICES],
            count: 0,
            gone: [0; MOST_RUNNING_VOICES],
            gone_count: 0,
            notes: [Note::NONE; MOST_RUNNING_VOICES],
            keys: [0; MOST_RUNNING_VOICES],
            tags: [None; MOST_RUNNING_VOICES],
            pressing: None,
            parting: [None; MOST_RUNNING_VOICES],
            partings: 0,
            kept_voice: [false; MOST_RUNNING_VOICES],
            keeping_voices: false,
            began: [0; MOST_RUNNING_VOICES],
            fades: [None; MOST_RUNNING_VOICES],
            fade_length: 1,
            pressed: 0,
            global: [Note::NONE],
            heard: [Note::NONE; MOST_RUNNING_VOICES],
            heard_global: [Note::NONE],
            polyphony: Polyphony::Poly(1),
            glide: Glide {
                by: crate::polyphony::GlideBy::Time,
                time: 0.0,
                rate: 0.0,
                halfway: crate::polyphony::STRAIGHT,
                always: false,
            },
            sample_rate: 48_000.0,
            mono: Mono::new(),
            mono_voice: 0,
            old_notes: OldNotes::RingOut,
            poly_glide: PolyGlide::default(),
            reuse: false,
            window: 0,
            let_go: [false; 256],
            gliders: [Glider::new(); MOST_RUNNING_VOICES],
            chords: Chords::new(),
            held_back: [None; 256],
            holding: 0,
            hold: 0,
            pedal: Pedal::default(),
            cabled: false,
            pitch_of: [0.0; 256],
            number_of: [0; 256],
            pressure_of: [0.0; 256],
            pressure: [0.0; MOST_RUNNING_VOICES],
            offset: 0,
            heard_gate: [0.0; MOST_LANES],
            owns: [false; MOST_RUNNING_VOICES],
        }
    }

    /// The key a note by `key` plays: the key itself, or, for a cable's note, the key nearest its
    /// pitch.
    fn key_of(&self, key: u8) -> u8 {
        if self.cabled { key_of_pitch(self.pitch_of[usize::from(key)]) } else { key }
    }

    /// A fade begun at the sample a note is played at, so that it is so far into its fade at the
    /// span's start as to be at its start there.
    fn fade_begun(&self) -> Option<u32> {
        Some(0u32.wrapping_sub(self.offset))
    }

    fn sounding(&self) -> &[usize] {
        &self.sounding[..self.count]
    }

    /// The sounding voice whose note began last, alone, or nothing where none sounds.
    fn newest(&self) -> &[usize] {
        let sounding = self.sounding();
        match (0..sounding.len()).max_by_key(|&place| self.began[sounding[place]]) {
            Some(place) => &sounding[place..=place],
            None => &[],
        }
    }

    /// Where in the notes' random values the next note's is: so many notes on from the seed.
    fn random_place(&self, host: &Host) -> u64 {
        let seed = match host.note_seed {
            crate::module::NoteSeed::Fixed(seed) => u64::from(seed),
            crate::module::NoteSeed::ByTime => host.time_seed,
        };
        random_place(seed, self.pressed)
    }

    fn is_sounding(&self, voice: usize) -> bool {
        self.sounding().contains(&voice)
    }

    /// The notes as the modules hear them, for the span to come: each sounding voice's and the
    /// global note bent by the wheel and told the controllers; and whether each voice's note
    /// still holds its channel among the keys' (docs/engine/voices.md, section 2.3): for a group
    /// that plays its cables' notes, whether the channel's gate is still its number; for one that
    /// plays the keys, whether its key is held, pressed for this note.
    fn hear(&mut self, host: &Host, keys: &Keys) {
        for place in 0..self.count {
            let voice = self.sounding[place];
            let note = &self.notes[voice];
            let lane = usize::from(note.lane);
            self.owns[voice] = note.number != 0
                && lane < MOST_LANES
                && if self.cabled {
                    self.heard_gate[lane] == note.number as f32
                } else {
                    keys.notes[lane].gate && keys.notes[lane].number == note.number
                };
        }
        let bent = if host.bend == 0.0 { 1.0 } else { libm::exp2(f64::from(host.bend * host.bend_range) / 12.0) };
        let (wheel, aftertouch, bend) = (host.midi[midi_place(None, 1)], host.aftertouch, host.bend);
        let keys_held = keys.count as f32;
        let heard = |note: &Note, pressure: f32| Note {
            frequency: note.frequency * bent,
            bend,
            wheel,
            aftertouch,
            pressure,
            keys_held,
            ..*note
        };
        for place in 0..self.count {
            let voice = self.sounding[place];
            let note = &self.notes[voice];
            let pressure =
                if self.cabled { self.pressure[voice] } else { host.key_pressure[usize::from(note.key & 0x7F)] };
            self.heard[voice] = heard(note, pressure);
        }
        let global = &self.global[0];
        self.heard_global[0] = heard(global, host.key_pressure[usize::from(global.key & 0x7F)]);
    }

    /// What the group's voices are playing, as a plan is told it.
    fn playing(&self) -> GroupPlaying<'_> {
        GroupPlaying {
            sounding: self.sounding(),
            newest: self.newest(),
            notes: &self.heard,
            fades: &self.fades,
            fade_length: self.fade_length,
            owns: &self.owns,
            stacked: &[],
        }
    }

    /// Moves every fading voice on by a span.
    fn fade_on(&mut self, span: usize) {
        for &voice in &self.sounding[..self.count] {
            if let Some(done) = &mut self.fades[voice] {
                *done = done.wrapping_add(span as u32);
            }
        }
    }

    /// Silences every voice at once and starts over with so many.
    fn start_over(&mut self, voices: usize) {
        self.voices = voices;
        self.count = 0;
        self.fades = [None; MOST_RUNNING_VOICES];
        self.chords.clear();
        self.global[0].gate = false;
        self.mono.clear();
        self.mono_voice = 0;
    }

    /// The pedal went down or came up: every note is told.
    fn set_pedal(&mut self, down: bool) {
        for note in &mut self.notes {
            note.pedal = down;
        }
        self.global[0].pedal = down;
    }

    /// The glide, where the patch is mono and glides: legato, or retriggering and gliding always.
    fn legato(&self) -> Option<Glide> {
        match self.polyphony {
            Polyphony::MonoGlide => Some(self.glide),
            Polyphony::MonoRetrigger if self.glide.always => Some(self.glide),
            _ => None,
        }
    }

    /// Where a chunk begins, moves a mono patch's pitch on.
    fn glide_on(&mut self) {
        if self.polyphony.is_mono() {
            self.mono.advance();
            let frequency = self.mono.frequency();
            self.notes[self.mono_voice].frequency = frequency;
            self.global[0].frequency = frequency;
        } else if self.gliding() {
            for &voice in &self.sounding[..self.count] {
                self.gliders[voice].advance();
                self.notes[voice].frequency = self.gliders[voice].frequency();
            }
        }
    }

    /// Whether the patch glides its notes from chord to chord. A group playing its cables' notes
    /// does not yet (docs/ideas.md, section 2).
    fn gliding(&self) -> bool {
        !self.cabled && !self.polyphony.is_mono() && self.poly_glide.mode != SmartGlide::Off
    }

    /// The chords, and what they see of the voices, borrowed apart.
    fn chords_and_view(&mut self) -> (&mut Chords, ChordView<'_>) {
        let Self { chords, voices, sounding, count, fades, notes, keys, gliders, let_go, .. } = self;
        let view = ChordView { voices: *voices, sounding: &sounding[..*count], fades, notes, keys, gliders, let_go };
        (chords, view)
    }

    /// The sounding voice that has sounded longest of those `which` accepts.
    /// The sounding voice whose note began last of those `which` says.
    fn newest_of(&self, which: impl Fn(&Self, usize) -> bool) -> Option<usize> {
        self.sounding().iter().copied().filter(|&voice| which(self, voice)).max_by_key(|&voice| self.began[voice])
    }

    fn oldest(&self, which: impl Fn(usize) -> bool) -> Option<usize> {
        self.sounding().iter().copied().filter(|&voice| which(voice)).min_by_key(|&voice| self.began[voice])
    }

    /// What the host's score said of the note a key plays: what it had said when the key went
    /// down, or for a group that plays its cables' notes, whose keys are channels, what it last
    /// said.
    fn timing_of(&self, key: u8, host: &Host) -> NoteTiming {
        if self.cabled { host.timing } else { host.timing_of[usize::from(key & 0x7F)] }
    }

    /// Gives a voice to a key, and says which voice and whether it is a first note: no key held
    /// beforehand, and the voice not one reused, still sounding the key.
    ///
    /// In a poly patch, first, where as many notes are held as may be, the one held longest is
    /// released, as its key coming up would; then, where as many notes sound as the patch has
    /// voices, fading ones aside, the one that has sounded longest is taken, and fades out. The
    /// voice given is the lowest that is not sounding; if all are, which is only where more
    /// notes than there are spares have been taken within a fade, the one fading longest, cut
    /// off, and in a mono patch its one voice.
    fn press(&mut self, key: u8, velocity: f32, host: &mut Host) -> (usize, bool) {
        let first = !self.global[0].gate;
        let fading = |board: &Self, voice: usize| board.fades[voice].is_some();
        let held = |board: &Self, voice: usize| !fading(board, voice) && board.notes[voice].gate;
        let ringing = |board: &Self, voice: usize| !fading(board, voice) && !board.notes[voice].gate;
        let count = |board: &Self, which: &dyn Fn(&Self, usize) -> bool| {
            board.sounding().iter().filter(|&&voice| which(board, voice)).count()
        };
        // Its place among the notes, before any is let go or taken for it.
        let held_order = (count(self, &held) + 1) as f32;
        let sounding_order = (count(self, &|board, voice| !fading(board, voice)) + 1) as f32;
        host.key_pressure[usize::from(key & 0x7F)] = 0.0;
        // Reusing old voices, a key played again takes the voice still sounding it, the newest
        // such, unless it fades out: no note is let go or taken for it.
        let played_key = self.key_of(key);
        let reused = self
            .reuse
            .then(|| {
                self.newest_of(|board, voice| board.fades[voice].is_none() && board.notes[voice].key == played_key)
            })
            .flatten();
        // A voice reused carries its note on, as a legato note does: nothing first restarts.
        let first = first && reused.is_none();
        let voice = if let Some(voice) = reused {
            voice
        } else {
            // At most so many held: the note held longest is let go, as its key coming up would.
            if let Some(most) = self.held {
                while count(self, &held) >= most {
                    let Some(oldest) = self.oldest(|voice| held(self, voice)) else { break };
                    self.notes[oldest].gate = false;
                }
            }
            // The voices full of notes held: the oldest is taken, let go to ring out or faded.
            if count(self, &held) >= self.limit {
                if let Some(taken) = self.oldest(|voice| held(self, voice)) {
                    self.notes[taken].gate = false;
                    if self.old_notes == OldNotes::FadeOut {
                        self.fades[taken] = self.fade_begun();
                    }
                }
            }
            // The notes ringing out: every one faded, or as many as the spares hold, the oldest
            // fading to make room.
            match self.old_notes {
                OldNotes::FadeOut => {
                    for place in 0..self.count {
                        let voice = self.sounding[place];
                        if ringing(self, voice) {
                            self.fades[voice] = self.fade_begun();
                        }
                    }
                }
                OldNotes::RingOut => {
                    let spares = self.voices - self.limit;
                    while count(self, &ringing) >= spares {
                        let Some(oldest) = self.oldest(|voice| ringing(self, voice)) else { break };
                        self.fades[oldest] = self.fade_begun();
                    }
                }
            }
            match (0..self.voices).find(|&voice| !self.is_sounding(voice)) {
                Some(free) => {
                    let place = self.sounding().partition_point(|&voice| voice < free);
                    self.sounding.copy_within(place..self.count, place + 1);
                    self.sounding[place] = free;
                    self.count += 1;
                    free
                }
                None => self
                    .oldest(|voice| self.fades[voice].is_some())
                    .or_else(|| self.oldest(|_| true))
                    .expect("a patch has at least one voice"),
            }
        };
        self.fades[voice] = None;
        // A cable's note: by the channel it came by, at its pitch and its key nearest it.
        let (lane, pitch) = (usize::from(key), self.pitch_of[usize::from(key)]);
        let played = self.key_of(key);
        if self.cabled {
            self.gliders[voice].jump_to(played, pitch);
            self.pressure[voice] = self.pressure_of[lane];
        } else {
            self.gliders[voice].jump(key);
        }
        let note = Note {
            frequency: if self.cabled { self.gliders[voice].frequency() } else { frequency_of_key(key) },
            key: played,
            lane: key,
            number: self.number_of[lane],
            velocity,
            gate: true,
            pedal: host.pedal,
            random: random_of(self.random_place(host)),
            random_2: random_of(self.random_place(host) ^ SECOND_RANDOM),
            held_order,
            sounding_order,
            timing: self.timing_of(key, host),
            ..Note::NONE
        };
        self.notes[voice] = note;
        self.keys[voice] = key;
        self.tags[voice] = self.pressing;
        if self.parting[voice].take().is_some() {
            self.partings -= 1;
        }
        self.kept_voice[voice] = false;
        self.began[voice] = self.pressed;
        self.pressed += 1;
        self.global[0] = note;
        if self.polyphony.is_mono() {
            self.mono_voice = voice;
        }
        (voice, first)
    }

    fn release(&mut self, key: u8) {
        for place in 0..self.count {
            let voice = self.sounding[place];
            if self.keys[voice] == key {
                self.notes[voice].gate = false;
            }
        }
        self.global[0].gate = self.sounding().iter().any(|&voice| self.notes[voice].gate);
    }

    /// One note of a key ended while the key is still held: the voices playing it, by its
    /// number, or those of the key pressed with none, are let go, after the release hold and
    /// under the pedal. A mono group plays the key, which is still held.
    fn release_note(&mut self, key: u8, tag: Option<u32>, now: u64) {
        if self.polyphony.is_mono() {
            return;
        }
        for place in 0..self.count {
            let voice = self.sounding[place];
            if self.keys[voice] != key
                || self.tags[voice] != tag
                || !self.notes[voice].gate
                || self.fades[voice].is_some()
            {
                continue;
            }
            if self.hold > 0 {
                if self.parting[voice].replace(now + self.hold).is_none() {
                    self.partings += 1;
                }
            } else {
                self.part(voice);
            }
        }
    }

    /// A voice's own release, as the group is to hear it now: kept while the pedal is down.
    fn part(&mut self, voice: usize) {
        if self.pedal.down {
            self.kept_voice[voice] = true;
            self.keeping_voices = true;
        } else {
            self.notes[voice].gate = false;
            self.global[0].gate = self.sounding().iter().any(|&voice| self.notes[voice].gate);
        }
    }

    /// The voices' own releases held back and due.
    fn part_due(&mut self, now: u64) {
        for voice in 0..MOST_RUNNING_VOICES {
            if self.parting[voice].is_some_and(|due| due <= now) {
                self.parting[voice] = None;
                self.partings -= 1;
                self.part(voice);
            }
        }
    }

    /// The pedal came up: the voices' own releases it kept.
    fn part_kept(&mut self) {
        if !std::mem::take(&mut self.keeping_voices) {
            return;
        }
        for voice in 0..MOST_RUNNING_VOICES {
            if std::mem::take(&mut self.kept_voice[voice]) {
                self.notes[voice].gate = false;
            }
        }
        self.global[0].gate = self.sounding().iter().any(|&voice| self.notes[voice].gate);
    }

    /// Lets go of every sounding voice that `finished` says has finished, but a fading voice
    /// only once it has faded out, whatever its key and modules say. The voices let go are kept
    /// in [`VoiceBoard::gone`] until the next time, for their modules to be told.
    fn let_go(&mut self, finished: impl Fn(usize, &Note) -> bool) {
        let mut kept = 0;
        self.gone_count = 0;
        for place in 0..self.count {
            let voice = self.sounding[place];
            let gone = match self.fades[voice] {
                Some(done) => done >= self.fade_length,
                None => finished(voice, &self.notes[voice]),
            };
            if gone {
                self.fades[voice] = None;
                self.gone[self.gone_count] = voice;
                self.gone_count += 1;
            } else {
                self.sounding[kept] = voice;
                kept += 1;
            }
        }
        self.count = kept;
    }

    /// The voices most lately let go, rising.
    fn gone(&self) -> &[usize] {
        &self.gone[..self.gone_count]
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Self {
            running: None,
            tapping: false,
            into_chunk: 0,
            now: 0,
            boards: (0..MOST_GROUPS).map(|_| VoiceBoard::new()).collect(),
            groups: 1,
            host: Host::new(),
            keys: Keys::new(),
            sources: Sources::NONE,
            source_notes: Box::new(SourceNotes::new()),
            readings: Vec::with_capacity(MOST_READINGS),
            dropped: 0,
            unsound: Vec::with_capacity(MOST_UNSOUND),
            safety: Safety::default(),
            safe: false,
        }
    }

    /// The number a patch whose notes' random values are seeded by time begins from: the clock,
    /// when a plugin makes its engine. 0 until it is given, so that an offline rendering is the
    /// same every time.
    pub fn set_time_seed(&mut self, seed: u64) {
        self.host.time_seed = seed;
    }

    /// Takes the modules found unsound since this was last called: each gave out a sample
    /// that is not finite, for a voice sounding, and its state may now be not a number for
    /// good, as nothing resets a module's state in place. The cure is to build it anew,
    /// [`Planner::renew`](crate::Planner::renew), with the rings at its ports. A module is
    /// given once, and not again within a second, whether or not it is built anew; the player
    /// is told the same way, by a reading that reads [`UNSOUND`].
    pub fn take_unsound(&mut self) -> std::vec::Drain<'_, ModuleId> {
        self.unsound.drain(..)
    }

    /// Takes what modules have told the player since this was last called, in order of time
    /// within each module, and how many were dropped as there was no room for them.
    pub fn take_readings(&mut self) -> (std::vec::Drain<'_, Reading>, u64) {
        (self.readings.drain(..), std::mem::take(&mut self.dropped))
    }

    /// Takes up a handover in place of the one before, moving into it the state it carries over,
    /// and gives the one before back to be dropped on the editing side. What that one still holds
    /// is the state of what the edit removed.
    ///
    /// Notes that are sounding go on sounding, unless the patch has a different number of voices
    /// from before, in which case they are all cut off.
    pub fn install(&mut self, mut handover: Box<Handover>) -> Option<Box<Handover>> {
        if let Some(before) = self.running.as_mut() {
            handover.carry_from(before);
        }
        handover.tell_rests();
        let plan = handover.plan();
        let sample_rate = plan.sample_rate();
        // Each group's board in the plan's order: the board it had, wherever it was, or one made
        // afresh for a group new to the patch. The groups beyond the plan's keep theirs, out of
        // use. Nothing is allocated: the boards were all made with the engine.
        let groups = plan.voice_groups().len().min(MOST_GROUPS);
        let mut live = [false; MOST_GROUPS];
        live[..self.groups].fill(true);
        for (place, group) in plan.voice_groups().iter().take(groups).enumerate() {
            match (place..MOST_GROUPS).find(|&at| live[at] && self.boards[at].key == group.key) {
                Some(at) => {
                    self.boards.swap(place, at);
                    live.swap(place, at);
                }
                None => {
                    // A board in use here, perhaps a later group's, moves out of the way first.
                    if live[place] {
                        if let Some(free) = (place + 1..MOST_GROUPS).find(|&at| !live[at]) {
                            self.boards.swap(place, free);
                            live.swap(place, free);
                        }
                    }
                    self.boards[place] = VoiceBoard::new();
                    self.boards[place].key = group.key;
                }
            }
        }
        self.groups = groups;
        self.sources = Sources::of(plan, groups);
        // The groups may have moved: every channel's gate is heard afresh, a note sounding
        // taken as begun where the next span starts.
        *self.source_notes = SourceNotes::new();
        self.keys.root_count = self.sources.channels.iter().copied().max().unwrap_or(0);
        let (held, count) = (self.keys.sounding, self.keys.count);
        for (place, group) in plan.voice_groups().iter().enumerate().take(groups) {
            if self.sources.stack[place] {
                self.keys.stacks[place].configure(&group.blocks, group.running, &self.sources, &held[..count]);
            }
        }
        for (place, board) in self.boards.iter_mut().enumerate().take(groups) {
            let cabled = handover.cabled().iter().any(|cabled| cabled.group == place);
            if cabled != board.cabled {
                board.cabled = cabled;
                board.heard_gate = [0.0; MOST_LANES];
            }
        }
        for (board, group) in self.boards.iter_mut().zip(plan.voice_groups()).take(groups) {
            let settings = &group.settings;
            if group.running != board.voices || settings.polyphony.is_mono() != board.polyphony.is_mono() {
                board.start_over(group.running);
            }
            board.limit = settings.voices();
            board.held = settings.held;
            board.polyphony = settings.polyphony;
            board.glide = settings.glide;
            board.sample_rate = sample_rate;
            board.fade_length = fade_samples(settings.fade_time(), sample_rate);
            board.old_notes = settings.old_notes();
            board.poly_glide = settings.poly_glide();
            board.reuse = settings.reuse;
            board.window = (board.poly_glide.window * sample_rate).round() as u64;
            board.hold = (settings.release_hold() * sample_rate).round() as u64;
        }
        self.host.bend_range = plan.bend_range();
        self.host.note_seed = plan.note_seed();
        if !self.host.wheel_moved {
            let start = plan.wheel_start();
            let place = midi_place(None, 1);
            self.host.midi[place] = start;
            self.host.midi_raw[place] = (start * 127.0).round() as u8;
        }
        self.running.replace(handover)
    }

    /// Sets where an input rests, from the next sample made, as [`Played::Rest`] does: a knob
    /// turned while the patch plays, with no new plan. Says whether the patch has the input; a
    /// plan built after the setting has the value from the document, which is the same.
    pub fn set_rest(&mut self, input: End, value: f32) -> bool {
        self.running.as_mut().is_some_and(|running| running.set_rest(input, value))
    }

    /// Gives a module a sample in place of the one it is playing, from the next sample made,
    /// with no new plan: no note is cut, and each voice reads on from where it was. Every
    /// reference the module held to the sample before is handed to `was`, for the caller to
    /// drop where it may free. Says whether the patch has the module; a plan built after has
    /// the sample from the document, which is the same.
    pub fn set_sample(
        &mut self,
        module: crate::document::ModuleId,
        sample: &std::sync::Arc<calmsynth_dsp::sample::Prepared>,
        was: &mut dyn FnMut(std::sync::Arc<calmsynth_dsp::sample::Prepared>),
    ) -> bool {
        self.running.as_mut().is_some_and(|running| running.set_sample(module, sample, was))
    }

    /// How many samples late the output is.
    pub fn latency(&self) -> usize {
        self.running.as_ref().map_or(0, |running| running.plan().latency())
    }

    /// How many notes the plan running can sound at once, in every group.
    pub fn voices(&self) -> usize {
        self.running
            .as_ref()
            .map_or(0, |running| running.plan().voice_groups().iter().map(|group| group.settings.voices()).sum())
    }

    /// How many bytes the plan running and its state take, as the modules declare.
    pub fn memory(&self) -> usize {
        self.running.as_ref().map_or(0, |running| running.plan().memory())
    }

    /// How many shards the voices of the plan running are split among.
    pub fn shards(&self) -> usize {
        self.running.as_ref().map_or(1, |running| running.plan().shards())
    }

    /// Each voice of the patch's own group sounding, by its number: the key it plays or is
    /// gliding to, where its frequency is, in hertz, and whether it is held.
    pub fn voices_sounding(&self) -> impl Iterator<Item = (usize, u8, f64, bool)> + '_ {
        let board = &self.boards[0];
        board.sounding[..board.count].iter().map(|&voice| {
            let note = &board.notes[voice];
            (voice, board.keys[voice], note.frequency, note.gate)
        })
    }

    /// How many modules stand still this chunk (docs/engine/planning.md, section 9), for tests.
    #[doc(hidden)]
    pub fn standing_still(&self) -> usize {
        self.running.as_ref().map_or(0, |running| running.standing_still())
    }

    /// How many voices are sounding, in every group.
    pub fn sounding(&self) -> usize {
        self.boards[..self.groups].iter().map(|board| board.count).sum()
    }

    /// Turns the engine's safety on or off (docs/engine/safety.md): the limiter on the final
    /// output, its silencing of what is not a number, and its telling of the output going over
    /// full scale. Off until turned on: where the sound is heard, the plugin and the command
    /// line's render turn it on; an engine within a module (the instrument kit's), the
    /// wavetable editor's, and the tests, which take the output for a measuring point and send
    /// it pitches, gates, and note numbers far over 1, leave it off.
    pub fn set_safety(&mut self, on: bool) {
        self.safe = on;
    }

    /// Turns the safety's limiter on or off, its telling and its silencing of what is not a
    /// number staying as [`Engine::set_safety`] has them (docs/engine/safety.md, section 3): the
    /// controller's safety dialog turns it off for a player who limits after the plugin.
    pub fn set_limiting(&mut self, on: bool) {
        self.safety.set_limiting(on);
    }

    /// The loudest sample of the final output before the limiter since this was last asked,
    /// for the plugin's level tone; 0 where the safety is off.
    pub fn take_output_peak(&mut self) -> f32 {
        self.safety.take_peak()
    }

    /// Fills one block of the host's, of any length, left and right. `events` is what was played
    /// during it, in order of time. Voices split among shards are run one shard after another.
    pub fn process(&mut self, events: &[Event], left: &mut [f32], right: &mut [f32]) {
        self.process_with(events, left, right, &Serial);
    }

    /// As [`Engine::process`], with the shards of the voices run side by side by `parallel`.
    pub fn process_with(&mut self, events: &[Event], left: &mut [f32], right: &mut [f32], parallel: &dyn Parallel) {
        self.process_listening(events, &[], left, right, parallel, None);
    }

    /// As [`Engine::process_with`], with what the host sends in over the block: each channel's
    /// samples, as many as the block's, in the order of [`HOST_INPUT_CHANNELS`](crate::HOST_INPUT_CHANNELS),
    /// for the host input module. A channel not given is silence.
    pub fn process_with_input(
        &mut self,
        events: &[Event],
        input: &[&[f32]],
        left: &mut [f32],
        right: &mut [f32],
        parallel: &dyn Parallel,
    ) {
        self.process_listening(events, input, left, right, parallel, None);
    }

    /// As [`Engine::process`], handing `heard` what each of `taps` gave over every span: a
    /// per-voice module's once for each voice sounding, a global module's once. A tap the patch
    /// has no port for is passed over. For rendering offline: nothing here is for the plugin.
    /// `input` is what the host sends in, as [`Engine::process_with_input`] has it.
    pub fn process_tapped(
        &mut self,
        events: &[Event],
        input: &[&[f32]],
        left: &mut [f32],
        right: &mut [f32],
        taps: &[Tapped],
        heard: &mut dyn FnMut(TapHeard<'_>),
    ) {
        self.process_listening(events, input, left, right, &Serial, Some((taps, heard)));
    }

    fn process_listening(
        &mut self,
        events: &[Event],
        input: &[&[f32]],
        left: &mut [f32],
        right: &mut [f32],
        parallel: &dyn Parallel,
        mut listening: Option<(&[Tapped], &mut dyn FnMut(TapHeard<'_>))>,
    ) {
        assert_eq!(left.len(), right.len(), "the two channels are of a length");
        let Some(running) = self.running.as_mut() else {
            left.fill(0.0);
            right.fill(0.0);
            return;
        };
        // Every block while listening, as a new handover hears only its connections.
        match listening.as_ref() {
            Some((taps, _)) => {
                running.listen(taps);
                self.tapping = true;
            }
            None if self.tapping => {
                running.listen(&[]);
                self.tapping = false;
            }
            None => {}
        }
        let block = left.len();
        let host_input = crate::module::HostInput { start: self.now, channels: input };
        let mut events = events.iter().peekable();
        let mut done = 0;
        let groups = self.groups;
        while done < block {
            if self.into_chunk == 0 {
                // What stands still is settled first, as it holds no voice.
                running.begin_chunk();
                for (group, board) in self.boards[..groups].iter_mut().enumerate() {
                    board.let_go(|voice, note| !note.gate && !running.holds(group, voice));
                    for &voice in board.gone() {
                        running.voice_ended(group, voice);
                    }
                    for place in 0..board.count {
                        let voice = board.sounding[place];
                        board.notes[voice].held = running.held_apart(group, voice);
                    }
                    board.glide_on();
                    if board.gliding() {
                        let (chords, view) = board.chords_and_view();
                        let moves = chords.tick(&view);
                        make_moves(board, group, &mut self.host, running, &moves, self.now);
                    }
                }
            }
            // Releases held back and due now, in the order of their keys, before what is played
            // now; under the pedal, each is kept instead.
            // A group playing its cables' notes hears its releases held back where a chunk begins.
            let chunk_begins = self.into_chunk == 0;
            for (group, board) in self.boards[..groups].iter_mut().enumerate() {
                if board.partings > 0 {
                    board.part_due(self.now);
                }
                if board.holding > 0 && (!board.cabled || chunk_begins) {
                    for key in 0..=u8::MAX {
                        if board.held_back[usize::from(key)].is_some_and(|due| due <= self.now) {
                            board.held_back[usize::from(key)] = None;
                            board.holding -= 1;
                            pedal_release(board, group, &mut self.host, running, key, self.now);
                        }
                    }
                }
            }
            while let Some(event) = events.next_if(|event| event.at <= done) {
                hear(
                    &mut self.boards[..groups],
                    &mut self.keys,
                    self.sources,
                    &mut self.host,
                    running,
                    event.played,
                    self.now,
                );
            }
            let to_event = events.peek().map_or(usize::MAX, |event| event.at - done);
            let next_held_back = self.boards[..groups]
                .iter()
                .filter(|board| board.holding > 0 && !board.cabled)
                .flat_map(|board| board.held_back.iter().flatten())
                .chain(
                    self.boards[..groups]
                        .iter()
                        .filter(|board| board.partings > 0)
                        .flat_map(|board| board.parting.iter().flatten()),
                )
                .min()
                .copied();
            let to_held_back =
                next_held_back.map_or(usize::MAX, |next| usize::try_from(next - self.now).unwrap_or(usize::MAX));
            let span = (CHUNK - self.into_chunk).min(block - done).min(to_event).min(to_held_back);
            self.keys.hear(&self.host, &self.sources);
            if running.cabled().is_empty() {
                for board in &mut self.boards[..groups] {
                    board.hear(&self.host, &self.keys);
                }
                let playing = playing_of(&self.boards, &self.keys, self.sources, groups);
                running.run(
                    span,
                    &with_host(&playing[..groups], &self.boards, &self.keys, &self.host, false, self.now, host_input),
                    parallel,
                );
            } else {
                run_cabled(
                    &mut self.boards[..groups],
                    &self.keys,
                    self.sources,
                    &mut self.host,
                    running,
                    span,
                    chunk_begins,
                    self.now,
                    host_input,
                    parallel,
                );
            }
            if let Some((taps, heard)) = listening.as_mut() {
                tell_taps(
                    taps,
                    &mut **heard,
                    &self.boards[..groups],
                    &self.keys,
                    self.sources,
                    running,
                    span,
                    self.now,
                );
            }
            self.source_notes.hear(running, self.sources, span);
            gather(
                &mut self.readings,
                &mut self.dropped,
                &self.boards[..groups],
                &self.keys,
                self.sources,
                &self.source_notes,
                running,
                self.now,
            );
            self.source_notes.end_span();
            let (unsound, readings, now) = (&mut self.unsound, &mut self.readings, self.now);
            running.unsound(now, &mut |module| {
                if unsound.len() < unsound.capacity() {
                    unsound.push(module);
                }
                if readings.len() < readings.capacity() {
                    readings.push(Reading {
                        module,
                        time: now,
                        report: Report {
                            voice: None,
                            at: 0,
                            latest_only: false,
                            always: true,
                            reads: UNSOUND,
                            values: 0,
                            left: [0.0; 2],
                            right: [0.0; 2],
                        },
                    });
                }
            });
            for board in &mut self.boards[..groups] {
                board.fade_on(span);
            }
            let heard = running.heard(span);
            left[done..done + span].copy_from_slice(heard[0]);
            right[done..done + span].copy_from_slice(heard[1]);
            let rate = running.plan().sample_rate();
            let over = if !self.safe {
                None
            } else {
                self.safety.limit(&mut left[done..done + span], &mut right[done..done + span], rate, self.now)
            };
            if let Some(over) = over
                && self.readings.len() < self.readings.capacity()
            {
                self.readings.push(Reading {
                    module: running.plan().output(),
                    time: self.now,
                    report: Report {
                        voice: None,
                        at: 0,
                        latest_only: false,
                        always: true,
                        reads: OVER,
                        values: 1,
                        left: [over, 0.0],
                        right: [over, 0.0],
                    },
                });
            }
            done += span;
            self.now += span as u64;
            self.into_chunk = (self.into_chunk + span) % CHUNK;
        }
        // Anything left was timed past the end of the block, which is the caller's mistake. It
        // is played late and not lost.
        for event in events {
            debug_assert!(block == 0, "an event falls on a sample of its block");
            hear(
                &mut self.boards[..groups],
                &mut self.keys,
                self.sources,
                &mut self.host,
                running,
                event.played,
                self.now,
            );
        }
    }
}

/// The sustain pedal: whether it is down, and for each key whether its release is kept, with
/// how many are. A release kept is heard when the pedal comes up, in the order of the keys, or
/// just before its key is pressed again.
struct Pedal {
    down: bool,
    kept: [bool; 256],
    keeping: usize,
}

impl Default for Pedal {
    fn default() -> Self {
        Self { down: false, kept: [false; 256], keeping: 0 }
    }
}

/// What was played, as each group hears it, its release hold and then the pedal between it and
/// the key, or as the patch hears what is not a key or the pedal.
/// What each group's voices, and the keys' channels, are playing, in the plan's order of the
/// groups.
fn playing_of<'a>(
    boards: &'a [VoiceBoard],
    keys: &'a Keys,
    sources: Sources,
    groups: usize,
) -> [GroupPlaying<'a>; MOST_GROUPS] {
    std::array::from_fn(|group| {
        if sources.stack[group] {
            keys.stacks[group].playing()
        } else if sources.channels[group] > 0 {
            keys.root_playing(sources.channels[group])
        } else if Some(group) == sources.keys || group >= groups {
            keys.playing()
        } else {
            boards[group].playing()
        }
    })
}

/// The groups of a plan that are sources of notes (docs/engine/voices.md, section 2.4): the one
/// that plays the keys, MIDI notes, and how many channels each other has.
#[derive(Clone, Copy)]
struct Sources {
    keys: Option<usize>,
    channels: [usize; MOST_GROUPS],
    /// The stacks, whose channels their boards give out.
    stack: [bool; MOST_GROUPS],
}

impl Sources {
    const NONE: Self = Self { keys: None, channels: [0; MOST_GROUPS], stack: [false; MOST_GROUPS] };

    fn of(plan: &crate::plan::Plan, groups: usize) -> Self {
        let mut sources = Self::NONE;
        for (place, group) in plan.voice_groups().iter().take(groups).enumerate() {
            if group.notes.is_some() {
                if group.keys {
                    sources.keys = sources.keys.or(Some(place));
                } else if !group.blocks.is_empty() {
                    sources.stack[place] = true;
                } else {
                    sources.channels[place] = group.running.min(MOST_LANES);
                }
            }
        }
        sources
    }
}

/// What is played, as a plan is told it: the groups', and what is the patch's, the note global
/// modules hear being the keys' where the patch's own group plays its cables' notes.
fn with_host<'a>(
    groups: &'a [GroupPlaying<'a>],
    boards: &'a [VoiceBoard],
    keys: &'a Keys,
    host: &'a Host,
    keyed: bool,
    now: u64,
    host_input: crate::module::HostInput<'a>,
) -> Playing<'a> {
    Playing {
        groups,
        global: if keyed { &keys.heard_global } else { &boards[0].heard_global },
        macros: &host.macros,
        midi: &host.midi,
        pace: host.pace,
        transport: host.transport,
        now,
        keys_held: keys.sounding(),
        keys: &keys.heard,
        host_input,
    }
}

/// The most notes the groups that play their cables' notes begin at one sample, together.
const MOST_BEGUN: usize = 1024;

/// Runs a span of a plan with groups that play the notes their cables bring (docs/ideas.md,
/// section 2.4): what runs before them over the whole span; where a chunk begins, each note held
/// on taking its cable's pitch and pressure there; then what runs after them, in pieces cut at
/// every sample where a cable's gate changes, its notes heard there in between, the endings
/// first, in the order of their channels, then the beginnings in the order of their numbers. A
/// channel whose source no longer has it held is closed. Each goes through its group's release
/// hold and pedal, as a key's would.
#[allow(clippy::too_many_arguments)]
fn run_cabled(
    boards: &mut [VoiceBoard],
    keys: &Keys,
    sources: Sources,
    host: &mut Host,
    running: &mut Handover,
    span: usize,
    chunk_begins: bool,
    now: u64,
    host_input: crate::module::HostInput<'_>,
    parallel: &dyn Parallel,
) {
    let notes_group = sources.keys;
    let groups = boards.len();
    let keyed = running.plan().root_cabled();
    for board in boards.iter_mut() {
        board.hear(host, keys);
    }
    {
        let playing = playing_of(boards, keys, sources, groups);
        running.run_before(span, &with_host(&playing[..groups], boards, keys, host, keyed, now, host_input), parallel);
    }
    let cabled_count = running.cabled().len();
    // What a channel's cable brings at a sample: a part connected, or its source's own note's.
    let mut sounding = [false; MOST_LANES];
    for &lane in keys.sounding() {
        sounding[lane] = true;
    }
    // A channel of the keys is held while its key is; a channel of another source always is.
    let held = |_: &Handover, lanes: usize, lane: usize| -> bool {
        if Some(lanes) == notes_group {
            sounding[lane]
        } else if sources.stack[lanes] {
            lane < MOST_STACKED && keys.stacks[lanes].used[lane]
        } else {
            lane < sources.channels[lanes]
        }
    };
    let part = |running: &Handover, cabled: usize, which: usize, lane: usize, at: usize| -> f32 {
        let lanes = running.cabled()[cabled].lanes;
        if !held(running, lanes, lane) {
            return 0.0;
        }
        match running.cable(cabled, which, lane, at) {
            Some(value) => value,
            None => {
                let note = if Some(lanes) == notes_group {
                    &keys.notes[lane]
                } else if sources.stack[lanes] {
                    &keys.stacks[lanes].notes[lane]
                } else {
                    &keys.global[0]
                };
                match which {
                    0 => f32::from(note.key) - 69.0,
                    2 => note.velocity,
                    _ => note.pressure,
                }
            }
        }
    };
    let gate_at = |running: &Handover, cabled: usize, lane: usize, at: usize| -> f32 {
        if held(running, running.cabled()[cabled].lanes, lane) {
            running.cable(cabled, 1, lane, at).unwrap_or(0.0)
        } else {
            0.0
        }
    };
    // Where a chunk begins, each note held takes on its cable's pitch and pressure, as a glide
    // moves only there.
    if chunk_begins {
        for cabled in 0..cabled_count {
            let group = running.cabled()[cabled].group;
            let board = &mut boards[group];
            for place in 0..board.count {
                let voice = board.sounding[place];
                let lane = usize::from(board.keys[voice]);
                let number = board.notes[voice].number;
                if !board.notes[voice].gate
                    || lane >= MOST_LANES
                    || board.heard_gate[lane] != number as f32
                    || number == 0
                    || !held(running, running.cabled()[cabled].lanes, lane)
                {
                    continue;
                }
                let pitch = f64::from(part(running, cabled, 0, lane, 0));
                board.pressure[voice] = part(running, cabled, 3, lane, 0);
                board.pressure_of[lane] = board.pressure[voice];
                if pitch != board.pitch_of[lane] {
                    board.pitch_of[lane] = pitch;
                    let key = key_of_pitch(pitch);
                    if board.polyphony.is_mono() && voice == board.mono_voice {
                        board.mono.retune(board.keys[voice], pitch);
                        board.notes[voice].frequency = board.mono.frequency();
                    } else {
                        board.gliders[voice].jump_to(key, pitch);
                        board.notes[voice].frequency = board.gliders[voice].frequency();
                    }
                    board.notes[voice].key = key;
                }
            }
        }
    }
    let mut at = 0;
    loop {
        // The next sample at which any cable's gate is not as last heard.
        let mut next = span;
        for cabled in 0..cabled_count {
            let group = running.cabled()[cabled].group;
            for lane in 0..MOST_LANES {
                let was = boards[group].heard_gate[lane];
                if !held(running, running.cabled()[cabled].lanes, lane) {
                    if was != 0.0 {
                        next = at;
                    }
                    continue;
                }
                if let Some(changed) =
                    (at..next).find(|&sample| gate_at(running, cabled, lane, sample).to_bits() != was.to_bits())
                {
                    next = changed;
                }
            }
        }
        if next > at {
            for board in boards.iter_mut() {
                board.hear(host, keys);
            }
            let playing = playing_of(boards, keys, sources, groups);
            running.run_after(
                at,
                next,
                &with_host(&playing[..groups], boards, keys, host, keyed, now, host_input),
                parallel,
            );
        }
        if next == span {
            break;
        }
        // The endings, channel by channel; then the beginnings, by their numbers.
        let mut begun = [(0u32, 0u8, 0u8); MOST_BEGUN];
        let mut count = 0;
        for cabled in 0..cabled_count {
            let group = running.cabled()[cabled].group;
            for lane in 0..MOST_LANES {
                let was = boards[group].heard_gate[lane];
                let is = gate_at(running, cabled, lane, next);
                if is.to_bits() == was.to_bits() {
                    continue;
                }
                let board = &mut boards[group];
                board.offset = next as u32;
                if was != 0.0 {
                    hold_back(board, group, host, running, Played::Released { key: lane as u8 }, now + next as u64);
                }
                board.heard_gate[lane] = is;
                if is != 0.0 && count < MOST_BEGUN {
                    begun[count] = (is as u32, cabled as u8, lane as u8);
                    count += 1;
                }
            }
        }
        begun[..count].sort_unstable();
        for &(number, cabled, lane) in &begun[..count] {
            let (cabled, lane) = (usize::from(cabled), usize::from(lane));
            let group = running.cabled()[cabled].group;
            let (pitch, velocity, pressure) = (
                part(running, cabled, 0, lane, next),
                part(running, cabled, 2, lane, next),
                part(running, cabled, 3, lane, next),
            );
            let board = &mut boards[group];
            board.pitch_of[lane] = f64::from(pitch);
            board.number_of[lane] = number;
            board.pressure_of[lane] = pressure;
            board.offset = next as u32;
            hold_back(board, group, host, running, Played::Pressed { key: lane as u8, velocity }, now + next as u64);
        }
        for board in boards.iter_mut() {
            board.offset = 0;
        }
        at = next;
    }
    running.end_span(span);
}

fn hear(
    boards: &mut [VoiceBoard],
    keys: &mut Keys,
    sources: Sources,
    host: &mut Host,
    running: &mut Handover,
    played: Played,
    now: u64,
) {
    let notes_group = sources.keys;
    // A note its host numbered is its key going down, the voices it takes known by the number;
    // and its ending is its key coming up only when nothing else holds the key.
    let (played, tag, only) = host.told(played);
    let plays = |group: usize, board: &VoiceBoard| {
        Some(group) != notes_group && sources.channels[group] == 0 && !sources.stack[group] && !board.cabled
    };
    if let Some((key, tag)) = only {
        for (_, board) in boards.iter_mut().enumerate().filter(|(group, board)| plays(*group, board)) {
            board.release_note(key, tag, now);
        }
        return;
    }
    for board in boards.iter_mut() {
        board.pressing = tag;
    }
    match played {
        Played::Pressed { .. } | Played::Released { .. } | Played::Pedal { .. } => {
            // The keys first, as MIDI notes gives them, before any group's release hold or the
            // pedal: a key's channel ends as the key comes up.
            match played {
                Played::Pressed { key, velocity } => {
                    let first = keys.press(key, velocity, host);
                    if let Some(group) = notes_group {
                        running.note_on(group, usize::from(key & 0x7F), first, now, host.time_seed);
                        // Each stack gives the key a channel in each block of the keys.
                        for (stack, board) in
                            keys.stacks.iter_mut().enumerate().filter(|&(stack, _)| sources.stack[stack])
                        {
                            board.press(group, usize::from(key & 0x7F), &mut |channel, first| {
                                running.note_on(stack, channel, first, now, host.time_seed)
                            });
                        }
                    }
                    running.key_on(first, now, host.time_seed);
                    for board in boards.iter_mut() {
                        board.number_of[usize::from(key)] = keys.notes[usize::from(key & 0x7F)].number;
                    }
                }
                Played::Released { key } => {
                    if keys.release(key) {
                        if let Some(group) = notes_group {
                            running.voice_ended(group, usize::from(key & 0x7F));
                            for (stack, board) in
                                keys.stacks.iter_mut().enumerate().filter(|&(stack, _)| sources.stack[stack])
                            {
                                board.release(group, usize::from(key & 0x7F), &mut |channel| {
                                    running.voice_ended(stack, channel)
                                });
                            }
                        }
                    }
                }
                Played::Pedal { down } => {
                    host.pedal = down;
                    for note in &mut keys.notes {
                        note.pedal = down;
                    }
                }
                _ => {}
            }
            // A group that plays its cables' notes hears the pedal, and not the keys.
            let pedal = matches!(played, Played::Pedal { .. });
            for (group, board) in boards.iter_mut().enumerate().filter(|&(group, _)| {
                Some(group) != notes_group && sources.channels[group] == 0 && !sources.stack[group]
            }) {
                if pedal || !board.cabled {
                    hold_back(board, group, host, running, played, now);
                }
            }
            // A note that begins later, as smart glide's wait, is not known by this number.
            for board in boards.iter_mut() {
                board.pressing = None;
            }
        }
        played => {
            let sample_rate = boards.first().map_or(48_000.0, |board| board.sample_rate);
            host.play(running, played, now, sample_rate)
        }
    }
}

/// What was played, with the group's release hold between it and the pedal: a release held
/// back where the group holds one, and a key pressed again while its release is held back has
/// the release first.
fn hold_back(board: &mut VoiceBoard, group: usize, host: &mut Host, running: &mut Handover, played: Played, now: u64) {
    match played {
        Played::Released { key } if board.hold > 0 => {
            board.let_go[usize::from(key)] = true;
            let due = now + board.hold;
            if board.held_back[usize::from(key)].replace(due).is_none() {
                board.holding += 1;
            }
        }
        Played::Pressed { key, .. } => {
            if board.held_back[usize::from(key)].take().is_some() {
                board.holding -= 1;
                pedal_release(board, group, host, running, key, now);
            }
            pedal_play(board, group, host, running, played, now);
        }
        played => pedal_play(board, group, host, running, played, now),
    }
}

/// A key's release, as the group is to hear it now: kept while the pedal is down, and played
/// otherwise.
fn pedal_release(board: &mut VoiceBoard, group: usize, host: &mut Host, running: &mut Handover, key: u8, now: u64) {
    if board.pedal.down {
        board.let_go[usize::from(key)] = true;
        if !std::mem::replace(&mut board.pedal.kept[usize::from(key)], true) {
            board.pedal.keeping += 1;
        }
    } else {
        play(board, group, host, running, Played::Released { key }, now);
    }
}

/// What was played, with the pedal between it and the group: a release while the pedal is down
/// is kept; a key pressed again while its release is kept has the release first; the pedal
/// coming up plays every release kept, in the order of the keys.
fn pedal_play(board: &mut VoiceBoard, group: usize, host: &mut Host, running: &mut Handover, played: Played, now: u64) {
    match played {
        Played::Released { key } => pedal_release(board, group, host, running, key, now),
        Played::Pressed { key, .. } => {
            if std::mem::take(&mut board.pedal.kept[usize::from(key)]) {
                board.pedal.keeping -= 1;
                play(board, group, host, running, Played::Released { key }, now);
            }
            play(board, group, host, running, played, now);
        }
        Played::Pedal { down } => {
            if down == board.pedal.down {
                return;
            }
            board.pedal.down = down;
            board.set_pedal(down);
            if !down && board.pedal.keeping > 0 {
                for key in 0..=u8::MAX {
                    if std::mem::take(&mut board.pedal.kept[usize::from(key)]) {
                        board.pedal.keeping -= 1;
                        play(board, group, host, running, Played::Released { key }, now);
                    }
                }
            }
            if !down {
                board.part_kept();
            }
        }
        _ => {}
    }
}

/// Hands `heard` what each tap gave over a span that began at `now`.
#[allow(clippy::too_many_arguments)]
fn tell_taps(
    taps: &[Tapped],
    heard: &mut dyn FnMut(TapHeard<'_>),
    boards: &[VoiceBoard],
    keys: &Keys,
    sources: Sources,
    running: &Handover,
    span: usize,
    now: u64,
) {
    let notes_group = sources.keys;
    for (tap, &tapped) in taps.iter().enumerate() {
        let Some(place) = running.tap_place(tapped) else { continue };
        let side = |voice: usize, channel: usize| running.tapped(place, voice, channel.min(place.channels - 1), span);
        if place.per_voice && Some(place.group) == notes_group {
            for &lane in keys.sounding() {
                heard(TapHeard {
                    tap,
                    at: now,
                    voice: Some(TapVoice { voice: lane, key: keys.notes[lane].key, press: keys.began[lane] }),
                    left: side(lane, 0),
                    right: side(lane, 1),
                });
            }
        } else if place.per_voice && sources.channels[place.group] > 0 {
            for lane in 0..sources.channels[place.group] {
                heard(TapHeard {
                    tap,
                    at: now,
                    voice: Some(TapVoice { voice: lane, key: keys.global[0].key, press: 0 }),
                    left: side(lane, 0),
                    right: side(lane, 1),
                });
            }
        } else if place.per_voice {
            let voices = &boards[place.group];
            for &voice in &voices.sounding[..voices.count] {
                heard(TapHeard {
                    tap,
                    at: now,
                    voice: Some(TapVoice { voice, key: voices.keys[voice], press: voices.began[voice] }),
                    left: side(voice, 0),
                    right: side(voice, 1),
                });
            }
        } else {
            heard(TapHeard { tap, at: now, voice: None, left: side(0, 0), right: side(0, 1) });
        }
    }
}

/// The most notes the channels of the sources other than the keys begin in one span, together;
/// past it, the last are not heard as beginning until a later note does.
const MOST_SOURCE_BEGUN: usize = 512;

/// Which channel of each source other than the keys began a note last, by the source's own gate
/// as the engine hears a group's cables (section 2.2 of docs/engine/voices.md): a gate turning to
/// anything other than what was last heard, and not to 0, is a note begun; at one sample, notes
/// begin in the order of their numbers, then of their channels. Numbers are never compared but
/// within a sample, as they start again from 1 after the last a gate carries, and a source may
/// count each channel's apart. Heard after each span, so that a report made at a sample is told
/// only where its channel had begun the latest note by then.
struct SourceNotes {
    heard: [[f32; MOST_LANES]; MOST_GROUPS],
    /// The channel that began a note last before the span, for each group.
    latest: [Option<u8>; MOST_GROUPS],
    /// The span's beginnings in order: group, sample, channel.
    begun: [(u8, u8, u8); MOST_SOURCE_BEGUN],
    count: usize,
}

impl SourceNotes {
    fn new() -> Self {
        Self {
            heard: [[0.0; MOST_LANES]; MOST_GROUPS],
            latest: [None; MOST_GROUPS],
            begun: [(0, 0, 0); MOST_SOURCE_BEGUN],
            count: 0,
        }
    }

    /// Hears every source's gate over the span just run.
    fn hear(&mut self, running: &Handover, sources: Sources, span: usize) {
        self.count = 0;
        for (group, &channels) in sources.channels.iter().enumerate() {
            if channels == 0 || running.source_gate(group, 0, 0).is_none() {
                continue;
            }
            for at in 0..span {
                let mut now = [(0u32, 0u8); MOST_LANES];
                let mut beginning = 0;
                for lane in 0..channels.min(MOST_LANES) {
                    let is = running.source_gate(group, lane, at).unwrap_or(0.0);
                    let was = &mut self.heard[group][lane];
                    if is.to_bits() != was.to_bits() {
                        *was = is;
                        if is != 0.0 {
                            now[beginning] = (is as u32, lane as u8);
                            beginning += 1;
                        }
                    }
                }
                now[..beginning].sort_unstable();
                for &(_, lane) in &now[..beginning] {
                    if self.count < MOST_SOURCE_BEGUN {
                        self.begun[self.count] = (group as u8, at as u8, lane);
                        self.count += 1;
                    }
                }
            }
        }
    }

    /// The channel of `group` that had begun the latest note by sample `at` of the span.
    fn latest_at(&self, group: usize, at: usize) -> Option<usize> {
        self.begun[..self.count]
            .iter()
            .rev()
            .find(|&&(of, when, _)| usize::from(of) == group && usize::from(when) <= at)
            .map(|&(_, _, lane)| lane)
            .or(self.latest[group])
            .map(usize::from)
    }

    /// Carries each group's last beginning in the span over to the next.
    fn end_span(&mut self) {
        for &(group, _, lane) in &self.begun[..self.count] {
            self.latest[usize::from(group)] = Some(lane);
        }
        self.count = 0;
    }
}

/// Takes what the modules have to tell after a span that began at `now`. A per-voice report
/// that asks for the latest note only is kept only where its voice plays the key most lately
/// pressed, or, among a source's channels, where its channel began the source's latest note by
/// the report's sample; a global module's has no voice, and is kept only while a voice sounds.
#[allow(clippy::too_many_arguments)]
fn gather(
    readings: &mut Vec<Reading>,
    dropped: &mut u64,
    boards: &[VoiceBoard],
    keys: &Keys,
    sources: Sources,
    source_notes: &SourceNotes,
    running: &mut Handover,
    now: u64,
) {
    let notes_group = sources.keys;
    running.report(&mut |module, per_voice, group, mut report| {
        let voices = &boards[group];
        if per_voice && report.latest_only && sources.channels[group] > 0 {
            if source_notes.latest_at(group, report.at) != report.voice {
                return;
            }
        } else if per_voice {
            let voice = report.voice.unwrap_or(0);
            let (began, latest) = if Some(group) == notes_group {
                (keys.began[voice], keys.pressed.checked_sub(1))
            } else {
                (voices.began[voice], voices.pressed.checked_sub(1))
            };
            if report.latest_only && Some(began) != latest {
                return;
            }
        } else {
            if !report.always && boards.iter().all(|board| board.count == 0) {
                return;
            }
            report.voice = None;
        }
        if readings.len() == readings.capacity() {
            *dropped += 1;
            return;
        }
        readings.push(Reading { module, time: now + report.at as u64, report });
    });
}

/// The pace synced modules play at, at a tempo in beats a minute; nothing for a tempo that is not
/// above nothing.
pub fn pace_of(bpm: f32) -> Option<f32> {
    (bpm > 0.0 && bpm.is_finite()).then(|| (f64::from(bpm) / SYNC_TEMPO) as f32)
}

/// A key pressed or released, as a group hears it.
fn play(voices: &mut VoiceBoard, group: usize, host: &mut Host, running: &mut Handover, played: Played, now: u64) {
    if let Played::Pressed { key, .. } | Played::Released { key } = played {
        voices.let_go[usize::from(key)] = false;
    }
    match played {
        Played::Pressed { key, velocity } if voices.polyphony.is_mono() => {
            let (legato, rate) = (voices.legato(), voices.sample_rate);
            let change = if voices.cabled {
                let pitch = voices.pitch_of[usize::from(key)];
                voices.mono.press_at(key, pitch, velocity, legato.as_ref(), rate)
            } else {
                voices.mono.press(key, velocity, legato.as_ref(), rate)
            };
            play_mono(voices, group, host, running, change, now);
        }
        Played::Released { key } if voices.polyphony.is_mono() => {
            let (legato, rate) = (voices.legato(), voices.sample_rate);
            let change = voices.mono.release(key, legato.as_ref(), rate);
            play_mono(voices, group, host, running, change, now);
        }
        Played::Pressed { key, velocity } if voices.gliding() => {
            let rules = ChordRules {
                window: voices.window,
                mode: voices.poly_glide.mode,
                glide: voices.glide,
                sample_rate: voices.sample_rate,
            };
            let (chords, view) = voices.chords_and_view();
            let moves = chords.press(now, key, velocity, &rules, &view);
            make_moves(voices, group, host, running, &moves, now);
        }
        Played::Pressed { key, velocity } => {
            let (voice, first) = voices.press(key, velocity, host);
            running.note_on(group, voice, first, now, host.time_seed);
        }
        Played::Released { key } => {
            voices.release(key);
            if voices.gliding() {
                voices.chords.release(key);
            }
        }
        _ => {}
    }
}

/// The key nearest a pitch in semitones from the A at 440 Hz, within the keyboard.
fn key_of_pitch(pitch: f64) -> u8 {
    let key = libm::round(pitch) + 69.0;
    if key.is_nan() { 69 } else { key.clamp(0.0, 127.0) as u8 }
}

/// The random number of the note after `pressed` others, -1 to 1: splitmix64 of the count, so
/// that every rendering draws the same, and one note's has nothing to do with the next's.
/// What sets the second random value apart from the first: the top bit of where they are drawn.
pub const SECOND_RANDOM: u64 = 1 << 63;

/// Where a note's random value is drawn: its count among the notes, from the seed, which takes
/// the upper half of the bits, so that seed 0 is the sequence there was before seeds.
pub fn random_place(seed: u64, pressed: u64) -> u64 {
    pressed ^ seed.rotate_left(32)
}

pub fn random_of(pressed: u64) -> f32 {
    let mut z = pressed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    // The top 24 bits, which a float holds exactly, from -1 up to 1.
    (z >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

/// What a chord sees of the voices: which are held, and where their pitch is and is going.
struct ChordView<'a> {
    voices: usize,
    sounding: &'a [usize],
    fades: &'a [Option<u32>],
    notes: &'a [Note],
    keys: &'a [u8],
    gliders: &'a [Glider],
    let_go: &'a [bool; 256],
}

impl ChordVoices for ChordView<'_> {
    fn count(&self) -> usize {
        self.voices
    }

    fn held(&self, voice: usize) -> bool {
        self.sounding.contains(&voice) && self.fades[voice].is_none() && self.notes[voice].gate
    }

    fn let_go(&self, voice: usize) -> bool {
        self.let_go[usize::from(self.keys[voice])]
    }

    fn glider(&self, voice: usize) -> Glider {
        self.gliders[voice]
    }
}

/// Does what a chord asks: a voice taken glides to its key legato, told its note has moved the
/// first time the chord takes it; a note started is pressed as any is, and one begun from a pitch
/// sets out from there.
fn make_moves(
    voices: &mut VoiceBoard,
    group: usize,
    host: &mut Host,
    running: &mut Handover,
    moves: &ChordMoves,
    now: u64,
) {
    for change in moves.iter() {
        match change {
            ChordMove::Take { voice, key, fresh } => {
                let (glide, rate) = (voices.glide, voices.sample_rate);
                voices.gliders[voice].glide_to(key, &glide, rate);
                voices.keys[voice] = key;
                voices.notes[voice].key = key;
                voices.notes[voice].lane = key;
                voices.notes[voice].number = voices.number_of[usize::from(key)];
                voices.notes[voice].timing = voices.timing_of(key, host);
                voices.notes[voice].frequency = voices.gliders[voice].frequency();
                voices.global[0] = Note {
                    frequency: frequency_of_key(key),
                    key,
                    gate: true,
                    pedal: host.pedal,
                    ..voices.notes[voice]
                };
                if fresh {
                    running.note_moved(group, voice);
                }
            }
            ChordMove::Start { key, velocity } => {
                let (voice, first) = voices.press(key, velocity, host);
                running.note_on(group, voice, first, now, host.time_seed);
            }
            ChordMove::Begin { key, velocity, glider, slot } => {
                let (voice, first) = voices.press(key, velocity, host);
                voices.gliders[voice] = glider;
                voices.notes[voice].frequency = glider.frequency();
                running.note_on(group, voice, first, now, host.time_seed);
                if let Some(slot) = slot {
                    voices.chords.began(slot, voice);
                }
            }
        }
    }
}

/// What a key does to a mono patch's one voice. A note begun is a note pressed as poly presses
/// it; a move retriggered is the voice told of a note again, at the new key's pitch and
/// velocity; a move legato changes only where the pitch is going, and tells nothing.
fn play_mono(
    voices: &mut VoiceBoard,
    group: usize,
    host: &mut Host,
    running: &mut Handover,
    change: MonoChange,
    now: u64,
) {
    // Retriggering, a move is a note begun afresh, gliding from where the note before was.
    let change = match change {
        MonoChange::Move { key, velocity, .. } if voices.polyphony == Polyphony::MonoRetrigger => {
            MonoChange::Move { key, velocity, retrigger: true }
        }
        change => change,
    };
    match change {
        MonoChange::Begin { key, velocity } | MonoChange::Move { key, velocity, retrigger: true } => {
            // A note begun or retriggered takes a voice of its own, the one before fading out.
            let (voice, first) = voices.press(key, velocity, host);
            voices.notes[voice].frequency = voices.mono.frequency();
            voices.global[0] = voices.notes[voice];
            running.note_on(group, voice, first, now, host.time_seed);
        }
        MonoChange::Move { key, .. } => {
            let voice = voices.mono_voice;
            voices.keys[voice] = key;
            voices.notes[voice].key = voices.key_of(key);
            voices.notes[voice].lane = key;
            voices.notes[voice].number = voices.number_of[usize::from(key)];
            voices.notes[voice].timing = voices.timing_of(key, host);
            voices.pressure[voice] = voices.pressure_of[usize::from(key)];
            voices.notes[voice].frequency = voices.mono.frequency();
            running.note_moved(group, voice);
            voices.global[0] = voices.notes[voice];
        }
        MonoChange::End => {
            voices.notes[voices.mono_voice].gate = false;
            voices.global[0].gate = false;
        }
        MonoChange::Nothing => {}
    }
}
