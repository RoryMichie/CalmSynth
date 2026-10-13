//! Running what is handed over, on the audio side.

use calmsynth_dsp::pitch::frequency_of_key;

use crate::document::{End, ModuleId};
use crate::module::{CHUNK, MACROS, MIDI_CONTROLS, MOST_RUNNING_VOICES, Note, Report, SYNC_TEMPO, midi_place};
use crate::plan::{Handover, Parallel, Playing, Serial, Tapped};
use crate::polyphony::{
    ChordMove, ChordMoves, ChordRules, ChordVoices, Chords, Glide, Glider, Mono, MonoChange, PolyGlide,
    OldNotes, Polyphony, SmartGlide, fade_samples,
};

/// What a player did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Played {
    /// A key went down. Keys are numbered as MIDI numbers them, and velocity runs from 0 to 1.
    Pressed { key: u8, velocity: f32 },
    /// A key came up.
    Released { key: u8 },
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
    voices: VoiceBoard,
    /// For each key, when its release, held back, is to be heard; how many are; and for how
    /// many samples a release is held back.
    held_back: [Option<u64>; 256],
    holding: usize,
    hold: u64,
    /// The sustain pedal: whether it is down, and the keys whose releases it keeps.
    pedal: Pedal,
    /// What modules have told the player and nobody has yet taken, in room made when the engine
    /// was; and how many were dropped for want of it.
    readings: Vec<Reading>,
    dropped: u64,
    /// Modules found unsound and not yet taken ([`Engine::take_unsound`]), in room made when
    /// the engine was; more than it has room for are lost, and found again a second on.
    unsound: Vec<ModuleId>,
}

/// How many modules found unsound the engine keeps until they are taken.
const MOST_UNSOUND: usize = 64;

/// What a module found unsound tells the player ([`Report::reads`]).
pub const UNSOUND: &str = "not a number";

/// Which voices are sounding, and what each is playing.
struct VoiceBoard {
    /// How many voices there are to give out, the spares among them, and how
    /// many of them may sound at once before a note is taken, the patch's own.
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
    /// For each voice, how many keys had been pressed before the one it plays.
    began: [u64; MOST_RUNNING_VOICES],
    /// For each voice taken from the patch and fading out, how many samples it has faded; and
    /// how long a fade is.
    fades: [Option<u32>; MOST_RUNNING_VOICES],
    fade_length: u32,
    pressed: u64,
    /// Where the notes' random values begin, as the patch's note says; and the number drawn from
    /// the clock for a patch that says by time, which whoever makes the engine gives.
    note_seed: crate::module::NoteSeed,
    time_seed: u64,
    /// The note a global module hears.
    global: [Note; 1],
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
    /// The notes as the modules hear them: bent by the wheel and told the controllers, made
    /// from `notes` and `global` before every span.
    heard: [Note; MOST_RUNNING_VOICES],
    heard_global: [Note; 1],
    /// The host's tempo over [`SYNC_TEMPO`], at which synced modules play.
    pace: f32,
    polyphony: Polyphony,
    glide: Glide,
    sample_rate: f64,
    /// The keys held, and the pitch, when the patch is mono.
    mono: Mono,
    /// What becomes of the notes before when one begins.
    old_notes: OldNotes,
    /// The voice a mono patch's note is in: each note begun or retriggered takes a voice of its
    /// own, the one before fading out as a poly patch's taken note does.
    mono_voice: usize,
    /// Smart poly glide: how, its window in samples, each voice's pitch, and the chords.
    poly_glide: PolyGlide,
    window: u64,
    gliders: [Glider; MOST_RUNNING_VOICES],
    chords: Chords,
    /// For each key, whether it has been let go though the patch has not yet heard so, its
    /// release held back or kept by the pedal.
    let_go: [bool; 256],
}

impl VoiceBoard {
    fn new() -> Self {
        Self {
            voices: 0,
            limit: 0,
            held: None,
            sounding: [0; MOST_RUNNING_VOICES],
            count: 0,
            gone: [0; MOST_RUNNING_VOICES],
            gone_count: 0,
            notes: [Note::NONE; MOST_RUNNING_VOICES],
            keys: [0; MOST_RUNNING_VOICES],
            began: [0; MOST_RUNNING_VOICES],
            fades: [None; MOST_RUNNING_VOICES],
            fade_length: 1,
            pressed: 0,
            note_seed: crate::module::NoteSeed::Fixed(0),
            time_seed: 0,
            global: [Note::NONE],
            pedal: false,
            macros: [0.0; MACROS],
            midi: [0.0; MIDI_CONTROLS],
            wheel_moved: false,
            midi_raw: [0; MIDI_CONTROLS],
            bend: 0.0,
            bend_range: 2.0,
            aftertouch: 0.0,
            key_pressure: [0.0; 128],
            heard: [Note::NONE; MOST_RUNNING_VOICES],
            heard_global: [Note::NONE],
            pace: 1.0,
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
            window: 0,
            let_go: [false; 256],
            gliders: [Glider::new(); MOST_RUNNING_VOICES],
            chords: Chords::new(),
        }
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
    fn random_place(&self) -> u64 {
        let seed = match self.note_seed {
            crate::module::NoteSeed::Fixed(seed) => u64::from(seed),
            crate::module::NoteSeed::ByTime => self.time_seed,
        };
        random_place(seed, self.pressed)
    }

    fn is_sounding(&self, voice: usize) -> bool {
        self.sounding().contains(&voice)
    }

    /// The notes as the modules hear them, for the span to come: each sounding voice's and the
    /// global note bent by the wheel and told the controllers.
    fn hear(&mut self) {
        let bent = if self.bend == 0.0 {
            1.0
        } else {
            libm::exp2(f64::from(self.bend * self.bend_range) / 12.0)
        };
        let (wheel, aftertouch, bend) = (self.midi[midi_place(None, 1)], self.aftertouch, self.bend);
        let heard = |note: &Note, key_pressure: &[f32; 128]| Note {
            frequency: note.frequency * bent,
            bend,
            wheel,
            aftertouch,
            pressure: key_pressure[usize::from(note.key & 0x7F)],
            ..*note
        };
        for place in 0..self.count {
            let voice = self.sounding[place];
            self.heard[voice] = heard(&self.notes[voice], &self.key_pressure);
        }
        self.heard_global[0] = heard(&self.global[0], &self.key_pressure);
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

    fn playing(&self) -> Playing<'_> {
        Playing {
            sounding: self.sounding(),
            newest: self.newest(),
            notes: &self.heard,
            global: &self.heard_global,
            macros: &self.macros,
            midi: &self.midi,
            pace: self.pace,
            fades: &self.fades,
            fade_length: self.fade_length,
        }
    }

    /// Moves every fading voice on by a span.
    fn fade_on(&mut self, span: usize) {
        for &voice in &self.sounding[..self.count] {
            if let Some(done) = &mut self.fades[voice] {
                *done += span as u32;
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
        self.pedal = down;
        for note in &mut self.notes {
            note.pedal = down;
        }
        self.global[0].pedal = down;
    }

    /// The glide, where the patch is mono and glides.
    fn legato(&self) -> Option<Glide> {
        (self.polyphony == Polyphony::MonoGlide).then_some(self.glide)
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

    /// Whether the patch glides its notes from chord to chord.
    fn gliding(&self) -> bool {
        !self.polyphony.is_mono() && self.poly_glide.mode != SmartGlide::Off
    }

    /// The chords, and what they see of the voices, borrowed apart.
    fn chords_and_view(&mut self) -> (&mut Chords, ChordView<'_>) {
        let Self {
            chords,
            voices,
            sounding,
            count,
            fades,
            notes,
            keys,
            gliders,
            let_go,
            ..
        } = self;
        let view = ChordView {
            voices: *voices,
            sounding: &sounding[..*count],
            fades,
            notes,
            keys,
            gliders,
            let_go,
        };
        (chords, view)
    }

    /// The sounding voice that has sounded longest of those `which` accepts.
    fn oldest(&self, which: impl Fn(usize) -> bool) -> Option<usize> {
        self.sounding()
            .iter()
            .copied()
            .filter(|&voice| which(voice))
            .min_by_key(|&voice| self.began[voice])
    }

    /// Gives a voice to a key, and says which voice and whether no key was held beforehand.
    ///
    /// In a poly patch, first, where as many notes are held as may be, the one held longest is
    /// released, as its key coming up would; then, where as many notes sound as the patch has
    /// voices, fading ones aside, the one that has sounded longest is taken, and fades out. The
    /// voice given is the lowest that is not sounding; if all are, which is only where more
    /// notes than there are spares have been taken within a fade, the one fading longest, cut
    /// off, and in a mono patch its one voice.
    fn press(&mut self, key: u8, velocity: f32) -> (usize, bool) {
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
        self.key_pressure[usize::from(key & 0x7F)] = 0.0;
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
                    self.fades[taken] = Some(0);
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
                        self.fades[voice] = Some(0);
                    }
                }
            }
            OldNotes::RingOut => {
                let spares = self.voices - self.limit;
                while count(self, &ringing) >= spares {
                    let Some(oldest) = self.oldest(|voice| ringing(self, voice)) else { break };
                    self.fades[oldest] = Some(0);
                }
            }
        }
        let voice = match (0..self.voices).find(|&voice| !self.is_sounding(voice)) {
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
        };
        self.fades[voice] = None;
        self.gliders[voice].jump(key);
        let note = Note {
            frequency: frequency_of_key(key),
            key,
            velocity,
            gate: true,
            pedal: self.pedal,
            random: random_of(self.random_place()),
            random_2: random_of(self.random_place() ^ SECOND_RANDOM),
            held_order,
            sounding_order,
            ..Note::NONE
        };
        self.notes[voice] = note;
        self.keys[voice] = key;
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
            voices: VoiceBoard::new(),
            held_back: [None; 256],
            holding: 0,
            hold: 0,
            pedal: Pedal::default(),
            readings: Vec::with_capacity(MOST_READINGS),
            dropped: 0,
            unsound: Vec::with_capacity(MOST_UNSOUND),
        }
    }

    /// The number a patch whose notes' random values are seeded by time begins from: the clock,
    /// when a plugin makes its engine. 0 until it is given, so that an offline rendering is the
    /// same every time.
    pub fn set_time_seed(&mut self, seed: u64) {
        self.voices.time_seed = seed;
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
        let (polyphony, glide) = handover.plan().polyphony();
        if handover.plan().running_voices() != self.voices.voices
            || polyphony.is_mono() != self.voices.polyphony.is_mono()
        {
            self.voices.start_over(handover.plan().running_voices());
        }
        self.voices.limit = handover.plan().voices();
        self.voices.held = handover.plan().held();
        self.voices.polyphony = polyphony;
        self.voices.glide = glide;
        self.voices.sample_rate = handover.plan().sample_rate();
        self.voices.fade_length = fade_samples(handover.plan().fade_time(), self.voices.sample_rate);
        self.voices.old_notes = handover.plan().old_notes();
        self.voices.poly_glide = handover.plan().poly_glide();
        self.voices.bend_range = handover.plan().bend_range();
        self.voices.note_seed = handover.plan().note_seed();
        if !self.voices.wheel_moved {
            let start = handover.plan().wheel_start();
            let place = midi_place(None, 1);
            self.voices.midi[place] = start;
            self.voices.midi_raw[place] = (start * 127.0).round() as u8;
        }
        self.voices.window =
            (self.voices.poly_glide.window * self.voices.sample_rate).round() as u64;
        self.hold = (handover.plan().release_hold() * self.voices.sample_rate).round() as u64;
        self.running.replace(handover)
    }

    /// Sets where an input rests, from the next sample made, as [`Played::Rest`] does: a knob
    /// turned while the patch plays, with no new plan. Says whether the patch has the input; a
    /// plan built after the setting has the value from the document, which is the same.
    pub fn set_rest(&mut self, input: End, value: f32) -> bool {
        self.running
            .as_mut()
            .is_some_and(|running| running.set_rest(input, value))
    }

    /// How many samples late the output is.
    pub fn latency(&self) -> usize {
        self.running
            .as_ref()
            .map_or(0, |running| running.plan().latency())
    }

    /// How many notes the plan running can sound at once.
    pub fn voices(&self) -> usize {
        self.running
            .as_ref()
            .map_or(0, |running| running.plan().voices())
    }

    /// How many bytes the plan running and its state take, as the modules declare.
    pub fn memory(&self) -> usize {
        self.running
            .as_ref()
            .map_or(0, |running| running.plan().memory())
    }

    /// How many shards the voices of the plan running are split among.
    pub fn shards(&self) -> usize {
        self.running
            .as_ref()
            .map_or(1, |running| running.plan().shards())
    }

    /// Each voice sounding, by its number: the key it plays or is gliding to, where its
    /// frequency is, in hertz, and whether it is held.
    pub fn voices_sounding(&self) -> impl Iterator<Item = (usize, u8, f64, bool)> + '_ {
        let board = &self.voices;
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

    /// How many voices are sounding.
    pub fn sounding(&self) -> usize {
        self.voices.count
    }

    /// Fills one block of the host's, of any length, left and right. `events` is what was played
    /// during it, in order of time. Voices split among shards are run one shard after another.
    pub fn process(&mut self, events: &[Event], left: &mut [f32], right: &mut [f32]) {
        self.process_with(events, left, right, &Serial);
    }

    /// As [`Engine::process`], with the shards of the voices run side by side by `parallel`.
    pub fn process_with(
        &mut self,
        events: &[Event],
        left: &mut [f32],
        right: &mut [f32],
        parallel: &dyn Parallel,
    ) {
        self.process_listening(events, left, right, parallel, None);
    }

    /// As [`Engine::process`], handing `heard` what each of `taps` gave over every span: a
    /// per-voice module's once for each voice sounding, a global module's once. A tap the patch
    /// has no port for is passed over. For rendering offline: nothing here is for the plugin.
    pub fn process_tapped(
        &mut self,
        events: &[Event],
        left: &mut [f32],
        right: &mut [f32],
        taps: &[Tapped],
        heard: &mut dyn FnMut(TapHeard<'_>),
    ) {
        self.process_listening(events, left, right, &Serial, Some((taps, heard)));
    }

    fn process_listening(
        &mut self,
        events: &[Event],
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
        let mut events = events.iter().peekable();
        let mut done = 0;
        while done < block {
            if self.into_chunk == 0 {
                // What stands still is settled first, as it holds no voice.
                running.begin_chunk();
                self.voices
                    .let_go(|voice, note| !note.gate && !running.holds(voice));
                for &voice in self.voices.gone() {
                    running.voice_ended(voice);
                }
                self.voices.glide_on();
                if self.voices.gliding() {
                    let (chords, view) = self.voices.chords_and_view();
                    let moves = chords.tick(&view);
                    make_moves(&mut self.voices, running, &moves, self.now);
                }
            }
            // Releases held back and due now, in the order of their keys, before what is played
            // now; under the pedal, each is kept instead.
            if self.holding > 0 {
                for key in 0..=u8::MAX {
                    if self.held_back[usize::from(key)].is_some_and(|due| due <= self.now) {
                        self.held_back[usize::from(key)] = None;
                        self.holding -= 1;
                        self.pedal.release(&mut self.voices, running, key, self.now);
                    }
                }
            }
            while let Some(event) = events.next_if(|event| event.at <= done) {
                match event.played {
                    Played::Released { key } if self.hold > 0 => {
                        self.voices.let_go[usize::from(key)] = true;
                        let due = self.now + self.hold;
                        if self.held_back[usize::from(key)].replace(due).is_none() {
                            self.holding += 1;
                        }
                    }
                    Played::Pressed { key, .. } => {
                        // Pressed again while its release is held back: the release first.
                        if self.held_back[usize::from(key)].take().is_some() {
                            self.holding -= 1;
                            self.pedal.release(&mut self.voices, running, key, self.now);
                        }
                        self.pedal.play(&mut self.voices, running, event.played, self.now);
                    }
                    played => self.pedal.play(&mut self.voices, running, played, self.now),
                }
            }
            let to_event = events.peek().map_or(usize::MAX, |event| event.at - done);
            let to_held_back = if self.holding == 0 {
                usize::MAX
            } else {
                let next = self.held_back.iter().flatten().min().copied().unwrap_or(u64::MAX);
                usize::try_from(next - self.now).unwrap_or(usize::MAX)
            };
            let span = (CHUNK - self.into_chunk)
                .min(block - done)
                .min(to_event)
                .min(to_held_back);
            self.voices.hear();
            running.run(span, &self.voices.playing(), parallel);
            if let Some((taps, heard)) = listening.as_mut() {
                tell_taps(taps, &mut **heard, &self.voices, running, span, self.now);
            }
            gather(&mut self.readings, &mut self.dropped, &self.voices, running, self.now);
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
                            reads: UNSOUND,
                            values: 0,
                            left: [0.0; 2],
                            right: [0.0; 2],
                        },
                    });
                }
            });
            self.voices.fade_on(span);
            let heard = running.heard(span);
            left[done..done + span].copy_from_slice(heard[0]);
            right[done..done + span].copy_from_slice(heard[1]);
            done += span;
            self.now += span as u64;
            self.into_chunk = (self.into_chunk + span) % CHUNK;
        }
        // Anything left was timed past the end of the block, which is the caller's mistake. It
        // is played late and not lost.
        for event in events {
            debug_assert!(block == 0, "an event falls on a sample of its block");
            self.pedal.play(&mut self.voices, running, event.played, self.now);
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
        Self {
            down: false,
            kept: [false; 256],
            keeping: 0,
        }
    }
}

impl Pedal {
    /// A key's release, as the patch is to hear it now: kept while the pedal is down, and
    /// played otherwise.
    fn release(&mut self, voices: &mut VoiceBoard, running: &mut Handover, key: u8, now: u64) {
        if self.down {
            voices.let_go[usize::from(key)] = true;
            if !std::mem::replace(&mut self.kept[usize::from(key)], true) {
                self.keeping += 1;
            }
        } else {
            play(voices, running, Played::Released { key }, now);
        }
    }

    /// What was played, with the pedal between it and the patch: a release while the pedal is
    /// down is kept; a key pressed again while its release is kept has the release first; the
    /// pedal coming up plays every release kept, in the order of the keys.
    fn play(&mut self, voices: &mut VoiceBoard, running: &mut Handover, played: Played, now: u64) {
        match played {
            Played::Released { key } => self.release(voices, running, key, now),
            Played::Pressed { key, .. } => {
                if std::mem::take(&mut self.kept[usize::from(key)]) {
                    self.keeping -= 1;
                    play(voices, running, Played::Released { key }, now);
                }
                play(voices, running, played, now);
            }
            Played::Pedal { down } => {
                if down == self.down {
                    return;
                }
                self.down = down;
                voices.set_pedal(down);
                if !down && self.keeping > 0 {
                    for key in 0..=u8::MAX {
                        if std::mem::take(&mut self.kept[usize::from(key)]) {
                            self.keeping -= 1;
                            play(voices, running, Played::Released { key }, now);
                        }
                    }
                }
            }
            played => play(voices, running, played, now),
        }
    }
}

/// Hands `heard` what each tap gave over a span that began at `now`.
fn tell_taps(
    taps: &[Tapped],
    heard: &mut dyn FnMut(TapHeard<'_>),
    voices: &VoiceBoard,
    running: &Handover,
    span: usize,
    now: u64,
) {
    for (tap, &tapped) in taps.iter().enumerate() {
        let Some(place) = running.tap_place(tapped) else { continue };
        let side = |voice: usize, channel: usize| {
            running.tapped(place, voice, channel.min(place.channels - 1), span)
        };
        if place.per_voice {
            for &voice in &voices.sounding[..voices.count] {
                heard(TapHeard {
                    tap,
                    at: now,
                    voice: Some(TapVoice {
                        voice,
                        key: voices.keys[voice],
                        press: voices.began[voice],
                    }),
                    left: side(voice, 0),
                    right: side(voice, 1),
                });
            }
        } else {
            heard(TapHeard {
                tap,
                at: now,
                voice: None,
                left: side(0, 0),
                right: side(0, 1),
            });
        }
    }
}

/// Takes what the modules have to tell after a span that began at `now`. A per-voice report
/// that asks for the latest note only is kept only where its voice plays the key most lately
/// pressed; a global module's has no voice, and is kept only while a voice sounds.
fn gather(
    readings: &mut Vec<Reading>,
    dropped: &mut u64,
    voices: &VoiceBoard,
    running: &mut Handover,
    now: u64,
) {
    let latest = voices.pressed.checked_sub(1);
    running.report(&mut |module, per_voice, mut report| {
        if per_voice {
            let voice = report.voice.unwrap_or(0);
            if report.latest_only && Some(voices.began[voice]) != latest {
                return;
            }
        } else {
            if voices.count == 0 {
                return;
            }
            report.voice = None;
        }
        if readings.len() == readings.capacity() {
            *dropped += 1;
            return;
        }
        readings.push(Reading {
            module,
            time: now + report.at as u64,
            report,
        });
    });
}

/// The pace synced modules play at, at a tempo in beats a minute; nothing for a tempo that is not
/// above nothing.
pub fn pace_of(bpm: f32) -> Option<f32> {
    (bpm > 0.0 && bpm.is_finite()).then(|| (f64::from(bpm) / SYNC_TEMPO) as f32)
}

fn play(voices: &mut VoiceBoard, running: &mut Handover, played: Played, now: u64) {
    if let Played::Pressed { key, .. } | Played::Released { key } = played {
        voices.let_go[usize::from(key)] = false;
    }
    match played {
        Played::Pressed { key, velocity } if voices.polyphony.is_mono() => {
            let (legato, rate) = (voices.legato(), voices.sample_rate);
            let change = voices.mono.press(key, velocity, legato.as_ref(), rate);
            play_mono(voices, running, change, now);
        }
        Played::Released { key } if voices.polyphony.is_mono() => {
            let (legato, rate) = (voices.legato(), voices.sample_rate);
            let change = voices.mono.release(key, legato.as_ref(), rate);
            play_mono(voices, running, change, now);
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
            make_moves(voices, running, &moves, now);
        }
        Played::Pressed { key, velocity } => {
            let (voice, first) = voices.press(key, velocity);
            running.note_on(voice, first, now, voices.time_seed);
        }
        Played::Released { key } => {
            voices.release(key);
            if voices.gliding() {
                voices.chords.release(key);
            }
        }
        Played::Macro { index, value } => {
            if let Some(macro_value) = voices.macros.get_mut(index) {
                *macro_value = value.clamp(0.0, 1.0);
            }
        }
        Played::Rest { input, value } => {
            running.set_rest(input, value);
        }
        Played::Tempo { bpm } => {
            if let Some(pace) = pace_of(bpm) {
                voices.pace = pace;
            }
        }
        // The pedal is between the keys and this, in [`Pedal::play`].
        Played::Pedal { .. } => {}
        Played::Controller { channel, number, value } => voices.controller(channel, number, value),
        Played::Bend { value } => {
            if !value.is_nan() {
                voices.bend = value.clamp(-1.0, 1.0);
            }
        }
        Played::Aftertouch { value } => {
            if !value.is_nan() {
                voices.aftertouch = value.clamp(0.0, 1.0);
            }
        }
        Played::KeyPressure { key, value } => {
            if !value.is_nan() {
                voices.key_pressure[usize::from(key & 0x7F)] = value.clamp(0.0, 1.0);
            }
        }
    }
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
fn make_moves(voices: &mut VoiceBoard, running: &mut Handover, moves: &ChordMoves, now: u64) {
    for change in moves.iter() {
        match change {
            ChordMove::Take { voice, key, fresh } => {
                let (glide, rate) = (voices.glide, voices.sample_rate);
                voices.gliders[voice].glide_to(key, &glide, rate);
                voices.keys[voice] = key;
                voices.notes[voice].key = key;
                voices.notes[voice].frequency = voices.gliders[voice].frequency();
                voices.global[0] = Note {
                    frequency: frequency_of_key(key),
                    key,
                    gate: true,
                    pedal: voices.pedal,
                    ..voices.notes[voice]
                };
                if fresh {
                    running.note_moved(voice);
                }
            }
            ChordMove::Start { key, velocity } => {
                let (voice, first) = voices.press(key, velocity);
                running.note_on(voice, first, now, voices.time_seed);
            }
            ChordMove::Begin {
                key,
                velocity,
                glider,
                slot,
            } => {
                let (voice, first) = voices.press(key, velocity);
                voices.gliders[voice] = glider;
                voices.notes[voice].frequency = glider.frequency();
                running.note_on(voice, first, now, voices.time_seed);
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
fn play_mono(voices: &mut VoiceBoard, running: &mut Handover, change: MonoChange, now: u64) {
    match change {
        MonoChange::Begin { key, velocity }
        | MonoChange::Move {
            key,
            velocity,
            retrigger: true,
        } => {
            // A note begun or retriggered takes a voice of its own, the one before fading out.
            let (voice, first) = voices.press(key, velocity);
            voices.notes[voice].frequency = voices.mono.frequency();
            voices.global[0] = voices.notes[voice];
            running.note_on(voice, first, now, voices.time_seed);
        }
        MonoChange::Move { key, .. } => {
            let voice = voices.mono_voice;
            voices.keys[voice] = key;
            voices.notes[voice].key = key;
            voices.notes[voice].frequency = voices.mono.frequency();
            running.note_moved(voice);
            voices.global[0] = voices.notes[voice];
        }
        MonoChange::End => {
            voices.notes[voices.mono_voice].gate = false;
            voices.global[0].gate = false;
        }
        MonoChange::Nothing => {}
    }
}
