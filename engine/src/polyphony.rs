//! Polyphony and glide: how many notes a patch sounds at once, and, played mono, which key it
//! plays and how its pitch gets there.
//!
//! Rory, 29 September 2026: a patch is poly, with so many voices, or mono, in one of two ways.
//! Mono with glide plays legato: a key pressed while another is held neither retriggers nor
//! starts a note, and the pitch glides to it, as a gentle moving bass wants. Mono retriggering
//! plays each key afresh, at once. Glide is only ever legato. Letting go of the key that is
//! playing goes back to the latest of the keys still held, in the same way.
//!
//! The glide moves only where a chunk begins, by a chunk's worth, so that where it is does not
//! depend on how the host cuts its blocks: a step every 32 samples, two thirds of a millisecond
//! at 48 kHz, which is far finer than a glide can be heard to step.

use calmsynth_dsp::mseg::{Bend, Curve};
use calmsynth_dsp::pitch::{frequency_of_key, semitones_from};

use crate::module::CHUNK;

/// How many notes a patch sounds at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Polyphony {
    /// So many voices, from 1 to [`crate::module::MOST_VOICES`].
    Poly(usize),
    /// One voice, played legato, gliding.
    MonoGlide,
    /// One voice, each key played afresh.
    MonoRetrigger,
}

impl Polyphony {
    /// How many voices it has.
    pub fn voices(self) -> usize {
        match self {
            Self::Poly(voices) => voices,
            Self::MonoGlide | Self::MonoRetrigger => 1,
        }
    }

    pub fn is_mono(self) -> bool {
        !matches!(self, Self::Poly(_))
    }
}

/// What becomes of the notes before when a note begins: those let go ring out through their
/// release, or every one not held fades out in the patch's fade time. A note taken because the
/// voices are full is let go, or faded, the same way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OldNotes {
    RingOut,
    FadeOut,
}

impl OldNotes {
    /// What a patch does that has not said: a mono patch fades its notes out, as most mono
    /// synthesizers do, and a poly patch lets them ring.
    pub fn for_polyphony(polyphony: Polyphony) -> Self {
        if polyphony.is_mono() { Self::FadeOut } else { Self::RingOut }
    }
}

/// A new patch's fade time, in seconds: 3 ms down a half cosine, as clean as 5 ms down a line.
pub const FADE_TIME: f64 = 0.003;

/// The shortest and longest fade times, in seconds.
pub const SHORTEST_FADE: f64 = 0.0001;
pub const LONGEST_FADE: f64 = 0.05;

/// How long a fade is, in samples, at least one.
pub fn fade_samples(seconds: f64, sample_rate: f64) -> u32 {
    (seconds * sample_rate).round().max(1.0) as u32
}

/// How loud a fading note is at the sample `done` samples into a fade of `length`: down half a
/// cosine, with no corner at either end, from just below full at the first sample to nothing at
/// the last and after. A straight line's corners are what is heard as a click.
pub fn fade_gain(done: u32, length: u32) -> f32 {
    if done >= length {
        0.0
    } else {
        0.5 + 0.5 * libm::cosf(core::f32::consts::PI * (done + 1) as f32 / length as f32)
    }
}

/// How a glide is measured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlideBy {
    /// Every glide takes the same time, however far it goes.
    Time,
    /// Every glide moves at the same speed, so an octave takes twice as long as a fifth and a
    /// bit.
    Rate,
}

/// How a patch glides, mono or by smart poly glide. Both measures are kept, so that changing
/// which is used loses neither.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    pub by: GlideBy,
    /// Seconds a glide takes, measured by time.
    pub time: f64,
    /// Semitones a second a glide moves, measured by rate.
    pub rate: f64,
    /// How far of the way the pitch has gone halfway through the glide's time, from 0 to 1, held
    /// within 0.001 of either end: a half is a straight line in semitones, less hangs back and
    /// then rushes into the key, more leaves at once and settles slowly. The MSEG's curved
    /// segment, and Serum's glide curve.
    pub halfway: f64,
    /// A note begun with no key held still glides, as a new note: a mono patch's from where the
    /// pitch of the note before is, smart poly glide's from where the last chord's voices are.
    pub always: bool,
}

/// A straight glide's halfway.
pub const STRAIGHT: f64 = 0.5;

impl Default for Glide {
    fn default() -> Self {
        Self {
            by: GlideBy::Time,
            time: 0.1,
            rate: 24.0,
            halfway: STRAIGHT,
            always: false,
        }
    }
}

/// The share of the way a glide bent to `halfway` has gone at the share `u` of its time:
/// (e^(k u) - 1) / (e^k - 1), k = 2 ln((1 - h) / h), the MSEG's curved segment, the same to the
/// bit; `u` itself for a half.
pub fn glide_share(u: f64, halfway: f64) -> f64 {
    let bend = Bend::new(halfway);
    if bend == Bend::STRAIGHT { u } else { Curve::Curved(bend).at(u) }
}

/// The most keys a mono patch keeps track of as held.
const MOST_HELD: usize = 128;

/// What a key pressed or released on a mono patch does to its one voice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MonoChange {
    /// A note begins, with no key held before: the voice is sounded afresh.
    Begin { key: u8, velocity: f32 },
    /// Another key plays on a note already sounding: retriggered afresh, or, legato, glided to
    /// with nothing told.
    Move { key: u8, velocity: f32, retrigger: bool },
    /// The last key held came up.
    End,
    /// Nothing that is heard: a key came up that was held but not playing.
    Nothing,
}

/// A voice's pitch, and its glide: where it is, where the glide set out from, and where it is
/// going, in semitones from the A at 440 Hz. It goes in a line, straight or bent, so many chunks
/// long, and arrives exactly on the last, as a sum of so many steps would not.
#[derive(Clone, Copy, Debug)]
pub struct Glider {
    pitch: f64,
    from: f64,
    target: f64,
    chunks: u64,
    gone: u64,
    /// How the line is bent.
    bend: Bend,
    /// The key it plays, or is gliding to.
    key: u8,
}

impl Default for Glider {
    fn default() -> Self {
        Self::new()
    }
}

impl Glider {
    pub const fn new() -> Self {
        Self {
            pitch: 0.0,
            from: 0.0,
            target: 0.0,
            chunks: 0,
            gone: 0,
            bend: Bend::STRAIGHT,
            key: 69,
        }
    }

    /// A key's pitch, in semitones from the A at 440 Hz.
    pub fn semitones(key: u8) -> f64 {
        f64::from(key) - 69.0
    }

    /// Where the pitch is, in semitones from the A at 440 Hz.
    pub fn pitch(&self) -> f64 {
        self.pitch
    }

    /// The key it plays, or is gliding to.
    pub fn key(&self) -> u8 {
        self.key
    }

    /// Whether it is on its way to its key.
    pub fn gliding(&self) -> bool {
        self.gone < self.chunks
    }

    /// The frequency the voice plays, in hertz: its key's exactly, unless it is on its way or
    /// at a pitch that is not its key's, a note's from a cable (docs/ideas.md, section 2).
    pub fn frequency(&self) -> f64 {
        if self.pitch == self.target && self.target == Self::semitones(self.key) {
            frequency_of_key(self.key)
        } else {
            semitones_from(440.0, self.pitch)
        }
    }

    /// Goes to the key at once.
    pub fn jump(&mut self, key: u8) {
        self.jump_to(key, Self::semitones(key));
    }

    /// Goes at once to `pitch`, in semitones from the A at 440 Hz, as `key`.
    pub fn jump_to(&mut self, key: u8, pitch: f64) {
        self.key = key;
        self.pitch = pitch;
        self.target = pitch;
        self.chunks = 0;
        self.gone = 0;
    }

    /// This glider, setting out for the key from where its pitch is, as the glide says.
    pub fn gliding_to(mut self, key: u8, glide: &Glide, sample_rate: f64) -> Self {
        self.glide_to(key, glide, sample_rate);
        self
    }

    /// A glider at the key, going nowhere.
    pub fn at(key: u8) -> Self {
        let mut glider = Self::new();
        glider.jump(key);
        glider
    }

    /// Sets out for the key from where the pitch is, as the glide says.
    pub fn glide_to(&mut self, key: u8, glide: &Glide, sample_rate: f64) {
        self.glide_to_pitch(key, Self::semitones(key), glide, sample_rate);
    }

    /// Sets out for `pitch`, as `key`, from where the pitch is, as the glide says.
    pub fn glide_to_pitch(&mut self, key: u8, pitch: f64, glide: &Glide, sample_rate: f64) {
        self.key = key;
        self.target = pitch;
        let samples = match glide.by {
            GlideBy::Time => glide.time * sample_rate,
            GlideBy::Rate if glide.rate > 0.0 => {
                (self.target - self.pitch).abs() / glide.rate * sample_rate
            }
            GlideBy::Rate => 0.0,
        };
        if samples < 1.0 || !samples.is_finite() {
            self.pitch = self.target;
            self.chunks = 0;
            self.gone = 0;
        } else {
            // Whole chunks, the time rounded up to the next.
            self.chunks = libm::ceil(samples / CHUNK as f64) as u64;
            self.gone = 0;
            self.from = self.pitch;
            self.bend = Bend::new(glide.halfway);
        }
    }

    /// Moves the pitch on by a chunk's worth, where a chunk begins.
    pub fn advance(&mut self) {
        if self.gone < self.chunks {
            self.gone += 1;
            let u = self.gone as f64 / self.chunks as f64;
            self.pitch = if self.gone == self.chunks {
                self.target
            } else if self.bend == Bend::STRAIGHT {
                self.from + (self.target - self.from) * u
            } else {
                self.from + (self.target - self.from) * Curve::Curved(self.bend).at(u)
            };
        }
    }
}

/// How a poly patch's notes glide: not at all; each note taking a voice of the chord before and
/// gliding it to its key (Rory's smart poly glide, 30 September 2026), in one of two ways; or each
/// note a voice of its own, setting out from the note struck last, as Serum's poly portamento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SmartGlide {
    Off,
    /// As each note of a chord comes, the notes so far and the voices of the chord before are
    /// paired again, the pairing that moves least in all with none crossing, and a voice whose
    /// note has changed turns to it from where it is.
    Retarget,
    /// Each note takes the free voice nearest it, for good.
    Nearest,
    /// Each note begins in a voice of its own at the pitch the note struck last has then, and
    /// glides to its key; the notes before ring on until their keys come up. A note begun with
    /// no key held plays at its key, unless the glide is always. No chords, and no window.
    FromLast,
}

/// Smart poly glide: how, and how long a chord stays open to notes after its first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PolyGlide {
    pub mode: SmartGlide,
    /// Seconds.
    pub window: f64,
}

impl Default for PolyGlide {
    fn default() -> Self {
        Self {
            mode: SmartGlide::Off,
            window: 0.05,
        }
    }
}

/// The most notes a chord pairs, and the most voices it pairs them with.
pub const MOST_PAIRED: usize = crate::module::MOST_RUNNING_VOICES;

/// Pairs notes with voices, by pitch, so that they move least in all, in semitones, with no two
/// pairs crossing: as many pairs as the fewer of them has. For each note in `notes`, the index in
/// `voices` of its voice, or none, in `into`. Pitch is on a line, so the notes and voices sorted
/// and paired in order are the best, where they are as many; where they are not, which of the
/// more to leave out is found over the two sorted lists, O(notes times voices). Nothing is
/// allocated. Of pairings that move as little, the one found is always the same.
pub fn pair(notes: &[f64], voices: &[f64], into: &mut [Option<usize>]) {
    let (m, p) = (notes.len().min(MOST_PAIRED), voices.len().min(MOST_PAIRED));
    let mut by_note = [0usize; MOST_PAIRED];
    let mut by_voice = [0usize; MOST_PAIRED];
    for (n, place) in by_note[..m].iter_mut().enumerate() {
        *place = n;
    }
    for (n, place) in by_voice[..p].iter_mut().enumerate() {
        *place = n;
    }
    by_note[..m].sort_by(|&a, &b| notes[a].total_cmp(&notes[b]).then(a.cmp(&b)));
    by_voice[..p].sort_by(|&a, &b| voices[a].total_cmp(&voices[b]).then(a.cmp(&b)));
    for slot in into.iter_mut() {
        *slot = None;
    }
    if m == 0 || p == 0 {
        return;
    }
    // best[i][j]: the least movement pairing the first i sorted notes with the first j sorted
    // voices, leaving out only of whichever are the more.
    const SIDE: usize = MOST_PAIRED + 1;
    let mut best = [f64::INFINITY; SIDE * SIDE];
    let at = |i: usize, j: usize| i * SIDE + j;
    let notes_left_out = m > p;
    for i in 0..=m {
        for j in 0..=p {
            let here = if i == 0 && j == 0 {
                0.0
            } else {
                let mut here = f64::INFINITY;
                if i > 0 && j > 0 {
                    let moved = (notes[by_note[i - 1]] - voices[by_voice[j - 1]]).abs();
                    here = best[at(i - 1, j - 1)] + moved;
                }
                let left_out = if notes_left_out {
                    (i > 0).then(|| best[at(i - 1, j)])
                } else {
                    (j > 0).then(|| best[at(i, j - 1)])
                };
                if let Some(left_out) = left_out {
                    if left_out < here {
                        here = left_out;
                    }
                }
                here
            };
            best[at(i, j)] = here;
        }
    }
    // Back from the end: leaving out wherever that was as good as pairing, so that of pairings
    // that move as little, the lower pitches are paired, as the nearest are taken lower first.
    let (mut i, mut j) = (m, p);
    while i > 0 && j > 0 {
        let left_out = if notes_left_out {
            best[at(i - 1, j)]
        } else {
            best[at(i, j - 1)]
        };
        if left_out <= best[at(i, j)] {
            if notes_left_out {
                i -= 1;
            } else {
                j -= 1;
            }
            continue;
        }
        let moved = (notes[by_note[i - 1]] - voices[by_voice[j - 1]]).abs();
        if best[at(i - 1, j - 1)] + moved <= best[at(i, j)] {
            if let Some(slot) = into.get_mut(by_note[i - 1]) {
                *slot = Some(by_voice[j - 1]);
            }
            i -= 1;
            j -= 1;
        } else if notes_left_out {
            i -= 1;
        } else {
            j -= 1;
        }
    }
}

/// What a chord is played by: how long it stays open to notes after its first, in samples; how
/// its notes glide; and the sample rate.
#[derive(Clone, Copy, Debug)]
pub struct ChordRules {
    pub window: u64,
    pub mode: SmartGlide,
    pub glide: Glide,
    pub sample_rate: f64,
}

/// What a chord asks of the voices.
#[derive(Clone, Copy, Debug)]
pub enum ChordMove {
    /// The voice glides to the key, legato; `fresh` where the chord has not taken it before, so
    /// that it is told its note has moved.
    Take { voice: usize, key: u8, fresh: bool },
    /// A note begins, as any note played does.
    Start { key: u8, velocity: f32 },
    /// A note begins, as any note played does, its pitch the glider's, on its way to the key.
    /// Where `slot` is given, the chord is told the voice it began in ([`Chords::began`]).
    Begin {
        key: u8,
        velocity: f32,
        glider: Glider,
        slot: Option<usize>,
    },
}

/// What a chord asks, in order. Nothing is allocated.
pub struct ChordMoves {
    moves: [ChordMove; 2 * MOST_PAIRED],
    count: usize,
}

impl ChordMoves {
    fn new() -> Self {
        Self {
            moves: [ChordMove::Start { key: 0, velocity: 0.0 }; 2 * MOST_PAIRED],
            count: 0,
        }
    }

    fn push(&mut self, change: ChordMove) {
        if self.count < self.moves.len() {
            self.moves[self.count] = change;
            self.count += 1;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = ChordMove> + '_ {
        self.moves[..self.count].iter().copied()
    }
}

/// What a chord needs to know of the voices.
pub trait ChordVoices {
    /// How many voices there are, the spares among them.
    fn count(&self) -> usize;
    /// Whether the voice is sounding, not fading, and held: a voice a chord may take.
    fn held(&self, voice: usize) -> bool;
    /// Whether its key has been let go though the patch has not yet heard so, its release held
    /// back or kept by the pedal.
    fn let_go(&self, voice: usize) -> bool;
    /// Its pitch, where it is and where it is going.
    fn glider(&self, voice: usize) -> Glider;
}

#[derive(Clone, Copy, Debug)]
struct Member {
    key: u8,
    velocity: f32,
    /// The place it has taken among those the chord may take.
    slot: Option<usize>,
    /// Begun as a note of its own, or let go before it could, and so no longer paired.
    gone: bool,
    /// Where its pitch is and is going, moved on with its voice and on after the voice has
    /// ended, so that a chord after a gap may set out from it; and whether it has a pitch, as a
    /// note waiting has none.
    glider: Glider,
    pitched: bool,
}

const NO_MEMBER: Member = Member {
    key: 0,
    velocity: 0.0,
    slot: None,
    gone: true,
    glider: Glider::new(),
    pitched: false,
};

/// Smart poly glide's chords: the one open, and the places its notes may take, which they glide.
///
/// A chord opens with a note played once the last chord's window has closed, and stays open to
/// notes for the window. When it opens, every voice held then is the chord before's and may be
/// taken, for as long as it is still held; the chord's own voices are never taken from it. Once
/// any of them has had its key let go, while the chord is open, only those let go may be taken
/// besides those already taken, so that a key the player still holds keeps its note in the new
/// chord. A note with no voice to take waits until no voice of its chord is gliding, and then
/// begins as a note of its own, joining the rest once they have arrived; where the chord has
/// taken nothing at all, as from silence, it begins at once. A note let go while it waits is
/// never heard.
///
/// Gliding always, a chord opened with no voice held takes the last chord's pitches instead,
/// where they have got to: a note that takes one begins in a voice of its own, setting out from
/// it, and is then the chord's, as a voice taken is.
///
/// From the last note there are no chords: each note begins in a voice of its own, at the pitch
/// of the note struck last.
pub struct Chords {
    open_until: Option<u64>,
    members: [Member; MOST_PAIRED],
    count: usize,
    /// The places a chord may take, as many as `slots`: for each, the voice in it (an old voice,
    /// or, for a pitch remembered, the voice a note began from it in, none until one has), the
    /// remembered pitch, whether it could be taken when the chord opened, where its pitch was
    /// then, whether the chord has taken it, and whether its key has been let go while the chord
    /// was open; and whether any has.
    slots: usize,
    voice: [Option<usize>; MOST_PAIRED],
    remembered: [Glider; MOST_PAIRED],
    before: [bool; MOST_PAIRED],
    origin: [f64; MOST_PAIRED],
    taken: [bool; MOST_PAIRED],
    up: [bool; MOST_PAIRED],
    any_up: bool,
    /// From the last note: the pitch of the note struck last, and whether one has been since
    /// the patch started over.
    last: Glider,
    sounded: bool,
}

impl Default for Chords {
    fn default() -> Self {
        Self::new()
    }
}

impl Chords {
    pub const fn new() -> Self {
        Self {
            open_until: None,
            members: [NO_MEMBER; MOST_PAIRED],
            count: 0,
            slots: 0,
            voice: [None; MOST_PAIRED],
            remembered: [Glider::new(); MOST_PAIRED],
            before: [false; MOST_PAIRED],
            origin: [0.0; MOST_PAIRED],
            taken: [false; MOST_PAIRED],
            up: [false; MOST_PAIRED],
            any_up: false,
            last: Glider::new(),
            sounded: false,
        }
    }

    /// Forgets every chord and every pitch, as when the patch starts over.
    pub fn clear(&mut self) {
        *self = Self::new();
    }

    fn waiting(&self, member: &Member) -> bool {
        !member.gone && member.slot.is_none()
    }

    fn start_waiting(&mut self, moves: &mut ChordMoves) {
        for member in &mut self.members[..self.count] {
            if !member.gone && member.slot.is_none() {
                member.gone = true;
                member.glider = Glider::at(member.key);
                member.pitched = true;
                moves.push(ChordMove::Start {
                    key: member.key,
                    velocity: member.velocity,
                });
            }
        }
    }

    /// A chord opens at sample `now`: the places it may take are the voices held, or, gliding
    /// always with none held, the last chord's pitches.
    fn open(&mut self, now: u64, rules: &ChordRules, voices: &impl ChordVoices) {
        let count = voices.count().min(MOST_PAIRED);
        let held = (0..count).any(|voice| voices.held(voice));
        if !held && rules.glide.always {
            let mut slots = 0;
            for member in &self.members[..self.count] {
                if member.pitched {
                    self.voice[slots] = None;
                    self.remembered[slots] = member.glider;
                    self.origin[slots] = member.glider.pitch();
                    self.before[slots] = true;
                    slots += 1;
                }
            }
            self.slots = slots;
        } else {
            for voice in 0..count {
                self.voice[voice] = Some(voice);
                self.before[voice] = voices.held(voice);
                self.origin[voice] = voices.glider(voice).pitch();
            }
            self.slots = count;
        }
        for slot in 0..self.slots {
            self.taken[slot] = false;
            self.up[slot] = false;
        }
        self.any_up = false;
        self.count = 0;
        self.open_until = Some(now + rules.window);
    }

    /// Member `index` takes `slot`: the voice there glides to its key, or a note begins from the
    /// pitch remembered there.
    fn take(&mut self, index: usize, slot: usize, rules: &ChordRules, voices: &impl ChordVoices, moves: &mut ChordMoves) {
        let (key, velocity) = (self.members[index].key, self.members[index].velocity);
        let fresh = !self.taken[slot];
        self.taken[slot] = true;
        let glider = match self.voice[slot] {
            Some(voice) => {
                moves.push(ChordMove::Take { voice, key, fresh });
                voices.glider(voice).gliding_to(key, &rules.glide, rules.sample_rate)
            }
            None => {
                let glider = self.remembered[slot].gliding_to(key, &rules.glide, rules.sample_rate);
                moves.push(ChordMove::Begin {
                    key,
                    velocity,
                    glider,
                    slot: Some(slot),
                });
                glider
            }
        };
        let member = &mut self.members[index];
        member.slot = Some(slot);
        member.glider = glider;
        member.pitched = true;
    }

    /// A key pressed at sample `now` of the stream.
    pub fn press(
        &mut self,
        now: u64,
        key: u8,
        velocity: f32,
        rules: &ChordRules,
        voices: &impl ChordVoices,
    ) -> ChordMoves {
        let mut moves = ChordMoves::new();
        if rules.mode == SmartGlide::FromLast {
            self.from_last(key, velocity, rules, voices, &mut moves);
            return moves;
        }
        if self.open_until.is_none_or(|until| now >= until) {
            // The notes of the chord before that still wait begin now.
            self.start_waiting(&mut moves);
            self.open(now, rules, voices);
        }
        if self.count == MOST_PAIRED || rules.mode == SmartGlide::Off {
            moves.push(ChordMove::Start { key, velocity });
            return moves;
        }
        self.members[self.count] = Member {
            key,
            velocity,
            slot: None,
            gone: false,
            glider: Glider::new(),
            pitched: false,
        };
        self.count += 1;
        // A place taken plays a key of this chord, so only one not taken is asked.
        for slot in 0..self.slots {
            if self.before[slot] && !self.taken[slot] && self.voice[slot].is_some_and(|voice| voices.let_go(voice)) {
                self.up[slot] = true;
                self.any_up = true;
            }
        }
        let takeable = |chords: &Self, slot: usize| {
            chords.before[slot]
                && chords.voice[slot].is_none_or(|voice| voices.held(voice))
                && (chords.taken[slot] || chords.up[slot] || !chords.any_up)
        };
        match rules.mode {
            SmartGlide::Nearest => {
                let pitch = Glider::semitones(key);
                let nearest = (0..self.slots)
                    .filter(|&slot| takeable(self, slot) && !self.taken[slot])
                    .min_by(|&a, &b| {
                        let (a_far, b_far) = ((self.origin[a] - pitch).abs(), (self.origin[b] - pitch).abs());
                        // Of two as near, the lower, and then the lower numbered.
                        a_far
                            .total_cmp(&b_far)
                            .then(self.origin[a].total_cmp(&self.origin[b]))
                            .then(a.cmp(&b))
                    });
                if let Some(slot) = nearest {
                    self.take(self.count - 1, slot, rules, voices, &mut moves);
                }
            }
            SmartGlide::Retarget => {
                let mut notes = [0.0; MOST_PAIRED];
                let mut who = [0usize; MOST_PAIRED];
                let mut paired = 0;
                for (index, member) in self.members[..self.count].iter().enumerate() {
                    if !member.gone {
                        notes[paired] = Glider::semitones(member.key);
                        who[paired] = index;
                        paired += 1;
                    }
                }
                let mut pool = [0.0; MOST_PAIRED];
                let mut pool_slot = [0usize; MOST_PAIRED];
                let mut pooled = 0;
                for slot in 0..self.slots {
                    if takeable(self, slot) {
                        pool[pooled] = self.origin[slot];
                        pool_slot[pooled] = slot;
                        pooled += 1;
                    }
                }
                let mut into = [None; MOST_PAIRED];
                pair(&notes[..paired], &pool[..pooled], &mut into[..paired]);
                for (n, &index) in who[..paired].iter().enumerate() {
                    let slot = into[n].map(|place| pool_slot[place]);
                    if slot != self.members[index].slot {
                        match slot {
                            Some(slot) => self.take(index, slot, rules, voices, &mut moves),
                            None => {
                                self.members[index].slot = None;
                                self.members[index].pitched = false;
                            }
                        }
                    }
                }
            }
            SmartGlide::Off | SmartGlide::FromLast => {}
        }
        // A chord that has taken nothing plays its notes at once.
        if self.members[..self.count].iter().all(|member| member.slot.is_none()) {
            self.start_waiting(&mut moves);
        }
        moves
    }

    /// From the last note: a note begins in a voice of its own, setting out from the pitch of
    /// the note struck last where a key is held, or always where the glide is; at its key
    /// otherwise, and for the first note since the patch started over.
    fn from_last(&mut self, key: u8, velocity: f32, rules: &ChordRules, voices: &impl ChordVoices, moves: &mut ChordMoves) {
        // Notes of a chord made before the mode changed, still waiting, begin now.
        self.start_waiting(moves);
        self.count = 0;
        self.open_until = None;
        let held = (0..voices.count().min(MOST_PAIRED)).any(|voice| voices.held(voice));
        if self.sounded && (held || rules.glide.always) {
            let glider = self.last.gliding_to(key, &rules.glide, rules.sample_rate);
            self.last = glider;
            moves.push(ChordMove::Begin {
                key,
                velocity,
                glider,
                slot: None,
            });
        } else {
            self.last = Glider::at(key);
            moves.push(ChordMove::Start { key, velocity });
        }
        self.sounded = true;
    }

    /// The voice a note begun from a pitch remembered began in, as [`ChordMove::Begin`] asked.
    pub fn began(&mut self, slot: usize, voice: usize) {
        if slot < self.slots {
            self.voice[slot] = Some(voice);
        }
    }

    /// A key let go: a note of the chord waiting for it is never heard.
    pub fn release(&mut self, key: u8) {
        for member in &mut self.members[..self.count] {
            if member.key == key && !member.gone && member.slot.is_none() {
                member.gone = true;
            }
        }
    }

    /// Where a chunk begins, once the voices have moved on: every pitch kept moves on with them,
    /// and the notes that wait begin once no voice of their chord is gliding.
    pub fn tick(&mut self, voices: &impl ChordVoices) -> ChordMoves {
        for member in &mut self.members[..self.count] {
            if member.pitched {
                member.glider.advance();
            }
        }
        for slot in 0..self.slots {
            if self.voice[slot].is_none() {
                self.remembered[slot].advance();
            }
        }
        self.last.advance();
        let mut moves = ChordMoves::new();
        let waiting = self.members[..self.count].iter().any(|member| self.waiting(member));
        let moving = self.members[..self.count].iter().any(|member| {
            !member.gone
                && member
                    .slot
                    .and_then(|slot| self.voice[slot])
                    .is_some_and(|voice| voices.glider(voice).gliding())
        });
        if waiting && !moving {
            self.start_waiting(&mut moves);
        }
        moves
    }
}

/// The keys held on a mono patch, in the order they were pressed, and where its pitch is.
#[derive(Clone, Copy, Debug)]
pub struct Mono {
    held: [u8; MOST_HELD],
    velocities: [f32; MOST_HELD],
    /// Each held key's pitch, in semitones from the A at 440 Hz: its own, or a cable's.
    pitches: [f64; MOST_HELD],
    count: usize,
    glider: Glider,
    /// Whether a note has sounded since the patch started over, so that there is a pitch to
    /// glide from always.
    sounded: bool,
}

impl Default for Mono {
    fn default() -> Self {
        Self::new()
    }
}

impl Mono {
    pub const fn new() -> Self {
        Self {
            held: [0; MOST_HELD],
            velocities: [0.0; MOST_HELD],
            pitches: [0.0; MOST_HELD],
            count: 0,
            glider: Glider::new(),
            sounded: false,
        }
    }

    /// The frequency the voice plays, in hertz: its key's exactly, unless it is on its way.
    pub fn frequency(&self) -> f64 {
        self.glider.frequency()
    }

    fn jump(&mut self, key: u8, pitch: f64) {
        self.glider.jump_to(key, pitch);
    }

    fn glide_to(&mut self, key: u8, pitch: f64, glide: &Glide, sample_rate: f64) {
        self.glider.glide_to_pitch(key, pitch, glide, sample_rate);
    }

    /// The key it plays or is gliding to: for a cable's notes, the channel the note came by.
    pub fn key(&self) -> u8 {
        self.glider.key()
    }

    /// Moves the pitch on by a chunk's worth, where a chunk begins.
    pub fn advance(&mut self) {
        self.glider.advance();
    }

    fn move_to(&mut self, key: u8, pitch: f64, velocity: f32, glide: Option<&Glide>, sample_rate: f64) -> MonoChange {
        match glide {
            Some(glide) => {
                self.glide_to(key, pitch, glide, sample_rate);
                MonoChange::Move {
                    key,
                    velocity,
                    retrigger: false,
                }
            }
            None => {
                self.jump(key, pitch);
                MonoChange::Move {
                    key,
                    velocity,
                    retrigger: true,
                }
            }
        }
    }

    /// A key pressed; `glide` where the patch plays legato.
    pub fn press(&mut self, key: u8, velocity: f32, glide: Option<&Glide>, sample_rate: f64) -> MonoChange {
        self.press_at(key, Glider::semitones(key), velocity, glide, sample_rate)
    }

    /// A note pressed by `key`, at `pitch`, in semitones from the A at 440 Hz: for a cable's
    /// notes, the key is the channel it came by, and the pitch the cable's.
    pub fn press_at(&mut self, key: u8, pitch: f64, velocity: f32, glide: Option<&Glide>, sample_rate: f64) -> MonoChange {
        self.forget(key);
        let begins = self.count == 0;
        if self.count == MOST_HELD {
            self.held.copy_within(1.., 0);
            self.velocities.copy_within(1.., 0);
            self.pitches.copy_within(1.., 0);
            self.count -= 1;
        }
        self.held[self.count] = key;
        self.velocities[self.count] = velocity;
        self.pitches[self.count] = pitch;
        self.count += 1;
        if begins {
            // Gliding always, a note begun sets out from where the note before has got to;
            // the first since the patch started over has nothing to set out from.
            match glide {
                Some(glide) if glide.always && self.sounded => self.glide_to(key, pitch, glide, sample_rate),
                _ => self.jump(key, pitch),
            }
            self.sounded = true;
            MonoChange::Begin { key, velocity }
        } else {
            self.move_to(key, pitch, velocity, glide, sample_rate)
        }
    }

    /// A key released; `glide` where the patch plays legato.
    pub fn release(&mut self, key: u8, glide: Option<&Glide>, sample_rate: f64) -> MonoChange {
        let playing = self.count > 0 && self.held[self.count - 1] == key;
        self.forget(key);
        match (playing, self.count) {
            (false, _) => MonoChange::Nothing,
            (true, 0) => MonoChange::End,
            (true, count) => {
                let (back, velocity, pitch) = (self.held[count - 1], self.velocities[count - 1], self.pitches[count - 1]);
                self.move_to(back, pitch, velocity, glide, sample_rate)
            }
        }
    }

    fn forget(&mut self, key: u8) {
        if let Some(at) = self.held[..self.count].iter().position(|&held| held == key) {
            self.held.copy_within(at + 1..self.count, at);
            self.velocities.copy_within(at + 1..self.count, at);
            self.pitches.copy_within(at + 1..self.count, at);
            self.count -= 1;
        }
    }

    /// A held note's pitch moved by its cable, the note the same: the voice follows it straight,
    /// if it is the note playing.
    pub fn retune(&mut self, key: u8, pitch: f64) {
        if let Some(at) = self.held[..self.count].iter().position(|&held| held == key) {
            self.pitches[at] = pitch;
            if at + 1 == self.count {
                self.jump(key, pitch);
            }
        }
    }

    /// Lets go of every key, and forgets the pitch, as when the patch starts over.
    pub fn clear(&mut self) {
        self.count = 0;
        self.sounded = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The least movement any non-crossing pairing of as many as the fewer has, by trying them
    /// all: for the pairing's tests.
    fn least(notes: &[f64], voices: &[f64]) -> f64 {
        fn go(notes: &[f64], voices: &[f64], pairs: usize) -> f64 {
            if pairs == 0 {
                return 0.0;
            }
            let mut best = f64::INFINITY;
            for i in 0..notes.len() {
                for j in 0..voices.len() {
                    let rest = go(&notes[i + 1..], &voices[j + 1..], pairs - 1);
                    best = best.min((notes[i] - voices[j]).abs() + rest);
                }
            }
            best
        }
        let (mut notes, mut voices) = (notes.to_vec(), voices.to_vec());
        notes.sort_by(f64::total_cmp);
        voices.sort_by(f64::total_cmp);
        go(&notes, &voices, notes.len().min(voices.len()))
    }

    #[test]
    fn pairing_moves_least_and_never_crosses() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut draw = |range: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % range) as f64
        };
        for _ in 0..2000 {
            let notes: Vec<f64> = (0..1 + draw(5) as usize).map(|_| draw(25)).collect();
            let voices: Vec<f64> = (0..1 + draw(5) as usize).map(|_| draw(25)).collect();
            let mut into = vec![None; notes.len()];
            pair(&notes, &voices, &mut into);
            let pairs: Vec<(f64, f64)> = into
                .iter()
                .enumerate()
                .filter_map(|(n, voice)| voice.map(|voice| (notes[n], voices[voice])))
                .collect();
            assert_eq!(pairs.len(), notes.len().min(voices.len()), "{notes:?} {voices:?}");
            let used: std::collections::HashSet<usize> = into.iter().flatten().copied().collect();
            assert_eq!(used.len(), pairs.len(), "no voice twice");
            let moved: f64 = pairs.iter().map(|(note, voice)| (note - voice).abs()).sum();
            assert!((moved - least(&notes, &voices)).abs() < 1e-9, "{notes:?} {voices:?}: {moved}");
            for a in &pairs {
                for b in &pairs {
                    assert!(!(a.0 < b.0 && a.1 > b.1), "crossed: {notes:?} {voices:?}");
                }
            }
        }
    }

    #[test]
    fn pairing_the_example_from_the_design() {
        // Voices at 0 and 4, notes at 3 and then 5: the nearest first would cross, 6 in all.
        let mut into = [None; 2];
        pair(&[3.0, 5.0], &[0.0, 4.0], &mut into);
        assert_eq!(into, [Some(0), Some(1)]);
    }

    const RATE: f64 = 48_000.0;

    fn by_time(seconds: f64) -> Glide {
        Glide {
            by: GlideBy::Time,
            time: seconds,
            ..Glide::default()
        }
    }

    #[test]
    fn the_first_key_begins_and_the_next_moves() {
        let mut mono = Mono::new();
        assert_eq!(mono.press(60, 1.0, None, RATE), MonoChange::Begin { key: 60, velocity: 1.0 });
        assert_eq!(
            mono.press(64, 0.5, None, RATE),
            MonoChange::Move { key: 64, velocity: 0.5, retrigger: true }
        );
        assert_eq!(mono.frequency(), frequency_of_key(64));
    }

    #[test]
    fn letting_go_of_the_playing_key_goes_back_to_the_latest_still_held() {
        let mut mono = Mono::new();
        mono.press(60, 1.0, None, RATE);
        mono.press(64, 0.5, None, RATE);
        mono.press(67, 0.25, None, RATE);
        // 64 was held but not playing.
        assert_eq!(mono.release(64, None, RATE), MonoChange::Nothing);
        assert_eq!(
            mono.release(67, None, RATE),
            MonoChange::Move { key: 60, velocity: 1.0, retrigger: true }
        );
        assert_eq!(mono.release(60, None, RATE), MonoChange::End);
    }

    #[test]
    fn a_glide_by_time_takes_its_time_whatever_the_distance() {
        for distance in [2u8, 12, 24] {
            let mut mono = Mono::new();
            mono.press(48, 1.0, Some(&by_time(0.1)), RATE);
            let change = mono.press(48 + distance, 1.0, Some(&by_time(0.1)), RATE);
            assert!(matches!(change, MonoChange::Move { retrigger: false, .. }));
            // 4800 samples is 150 chunks.
            for _ in 0..149 {
                mono.advance();
                assert_ne!(mono.frequency(), frequency_of_key(48 + distance));
            }
            mono.advance();
            assert_eq!(mono.frequency(), frequency_of_key(48 + distance));
        }
    }

    #[test]
    fn a_glide_by_rate_moves_at_its_rate_whatever_the_distance() {
        let rate = Glide {
            by: GlideBy::Rate,
            rate: 24.0,
            ..Glide::default()
        };
        // 24 semitones a second: an octave in half a second, 750 chunks.
        let mut mono = Mono::new();
        mono.press(48, 1.0, Some(&rate), RATE);
        mono.press(60, 1.0, Some(&rate), RATE);
        for _ in 0..749 {
            mono.advance();
        }
        assert_ne!(mono.frequency(), frequency_of_key(60));
        mono.advance();
        assert_eq!(mono.frequency(), frequency_of_key(60));
        // Halfway, it is halfway in pitch: a tritone up, not halfway in hertz.
        let mut mono = Mono::new();
        mono.press(48, 1.0, Some(&rate), RATE);
        mono.press(60, 1.0, Some(&rate), RATE);
        for _ in 0..375 {
            mono.advance();
        }
        assert!((mono.frequency() - semitones_from(frequency_of_key(48), 6.0)).abs() < 1e-6);
    }

    #[test]
    fn a_straight_glide_is_the_line_it_always_was_to_the_bit() {
        // The line as it was before glides could bend, worked here.
        let mut glider = Glider::new();
        glider.jump(48);
        glider.glide_to(67, &by_time(0.1), RATE);
        let (from, target, chunks) = (-21.0f64, -2.0f64, 150u64);
        for gone in 1..chunks {
            glider.advance();
            let line = from + (target - from) * (gone as f64 / chunks as f64);
            assert_eq!(glider.pitch().to_bits(), line.to_bits(), "{gone}");
        }
        glider.advance();
        assert_eq!(glider.pitch(), target);
    }

    #[test]
    fn the_curve_is_the_formula() {
        for halfway in [0.001f64, 0.01, 0.1, 0.3, 0.7, 0.9, 0.99, 0.999] {
            let k = 2.0 * ((1.0 - halfway) / halfway).ln();
            for step in 0..=20 {
                let u = step as f64 / 20.0;
                let formula = ((k * u).exp() - 1.0) / (k.exp() - 1.0);
                let share = glide_share(u, halfway);
                assert!((share - formula).abs() < 1e-8, "{halfway} at {u}: {share} against {formula}");
            }
            assert!((glide_share(0.5, halfway) - halfway).abs() < 1e-9);
        }
        // Held within 0.001 of either end, and a half straight.
        assert_eq!(glide_share(0.5, 0.0), glide_share(0.5, 0.001));
        assert_eq!(glide_share(0.5, 1.0), glide_share(0.5, 0.999));
        assert_eq!(glide_share(0.3, STRAIGHT), 0.3);
        // Serum's curve knob c: halfway c^2.5 / (c^2.5 + (1 - c)^2.5), so that k = 5 ln((1 - c) / c).
        for c in [0.1f64, 0.25, 0.4, 0.6, 0.75, 0.9] {
            let halfway = c.powf(2.5) / (c.powf(2.5) + (1.0 - c).powf(2.5));
            let serum = 5.0 * ((1.0 - c) / c).ln();
            assert!((2.0 * ((1.0 - halfway) / halfway).ln() - serum).abs() < 1e-9);
        }
    }

    #[test]
    fn always_glides_a_note_begun_from_the_last_but_not_the_first() {
        let glide = Glide {
            always: true,
            ..by_time(0.1)
        };
        let mut mono = Mono::new();
        assert_eq!(mono.press(60, 1.0, Some(&glide), RATE), MonoChange::Begin { key: 60, velocity: 1.0 });
        assert_eq!(mono.frequency(), frequency_of_key(60), "the first jumps");
        assert_eq!(mono.release(60, Some(&glide), RATE), MonoChange::End);
        assert_eq!(mono.press(64, 1.0, Some(&glide), RATE), MonoChange::Begin { key: 64, velocity: 1.0 });
        assert!((mono.frequency() - frequency_of_key(60)).abs() < 1e-9, "it sets out from the last");
        for _ in 0..150 {
            mono.advance();
        }
        assert_eq!(mono.frequency(), frequency_of_key(64));
        // Starting over forgets the pitch: the next note is a first.
        mono.release(64, Some(&glide), RATE);
        mono.clear();
        mono.press(67, 1.0, Some(&glide), RATE);
        assert_eq!(mono.frequency(), frequency_of_key(67));
    }

    /// Voices as a chord sees them: held or not, each at a key.
    struct Board {
        held: Vec<bool>,
        gliders: Vec<Glider>,
    }

    impl ChordVoices for Board {
        fn count(&self) -> usize {
            self.held.len()
        }
        fn held(&self, voice: usize) -> bool {
            self.held[voice]
        }
        fn let_go(&self, _: usize) -> bool {
            false
        }
        fn glider(&self, voice: usize) -> Glider {
            self.gliders[voice]
        }
    }

    fn rules(mode: SmartGlide, always: bool) -> ChordRules {
        ChordRules {
            window: 2400,
            mode,
            glide: Glide { always, ..by_time(0.1) },
            sample_rate: RATE,
        }
    }

    /// Where each note a chord begins sets out from.
    fn begun_from(moves: &ChordMoves) -> Vec<Option<f64>> {
        moves
            .iter()
            .map(|change| match change {
                ChordMove::Begin { glider, .. } => Some(glider.pitch() + 69.0),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn from_the_last_note_each_note_sets_out_from_the_note_struck_last() {
        let mut chords = Chords::new();
        let silent = Board { held: vec![false; 4], gliders: vec![Glider::new(); 4] };
        let rules = rules(SmartGlide::FromLast, false);
        // The first jumps; one struck while a key is held sets out from it.
        assert_eq!(begun_from(&chords.press(0, 60, 1.0, &rules, &silent)), [None]);
        let one = Board { held: vec![true, false, false, false], gliders: vec![Glider::at(60); 4] };
        assert_eq!(begun_from(&chords.press(0, 67, 1.0, &rules, &one)), [Some(60.0)]);
        // Halfway through 67's glide, the next sets out from where it has got to.
        for _ in 0..75 {
            chords.tick(&one);
        }
        assert_eq!(begun_from(&chords.press(2400, 72, 1.0, &rules, &one)), [Some(63.5)]);
        // With no key held, it jumps, unless the glide is always; then it sets out from 72's way.
        assert_eq!(begun_from(&chords.press(9000, 48, 1.0, &rules, &silent)), [None]);
        let always = self::rules(SmartGlide::FromLast, true);
        assert_eq!(begun_from(&chords.press(9100, 50, 1.0, &always, &silent)), [Some(48.0)]);
        // Starting over forgets: the next note jumps, always or not.
        chords.clear();
        assert_eq!(begun_from(&chords.press(9200, 50, 1.0, &always, &silent)), [None]);
    }

    #[test]
    fn gliding_always_a_chord_after_a_gap_begins_from_the_last_chords_pitches() {
        let mut chords = Chords::new();
        let silent = Board { held: vec![false; 4], gliders: vec![Glider::new(); 4] };
        let rules = rules(SmartGlide::Nearest, true);
        // From silence the first chord takes nothing and starts at once.
        assert_eq!(begun_from(&chords.press(0, 60, 1.0, &rules, &silent)), [None]);
        assert_eq!(begun_from(&chords.press(10, 64, 1.0, &rules, &silent)), [None]);
        // After a gap, each note begins from the nearest of 60 and 64, told of the voice.
        let moves = chords.press(10_000, 65, 1.0, &rules, &silent);
        assert_eq!(begun_from(&moves), [Some(64.0)]);
        let Some(ChordMove::Begin { slot: Some(slot), .. }) = moves.iter().next() else { panic!() };
        chords.began(slot, 2);
        assert_eq!(begun_from(&chords.press(10_010, 61, 1.0, &rules, &silent)), [Some(60.0)]);
        // Without always, it is as none.
        let mut chords = Chords::new();
        let rules = self::rules(SmartGlide::Nearest, false);
        chords.press(0, 60, 1.0, &rules, &silent);
        assert_eq!(begun_from(&chords.press(10_000, 65, 1.0, &rules, &silent)), [None]);
    }

    #[test]
    fn no_glide_time_is_a_jump() {
        let mut mono = Mono::new();
        mono.press(48, 1.0, Some(&by_time(0.0)), RATE);
        mono.press(60, 1.0, Some(&by_time(0.0)), RATE);
        assert_eq!(mono.frequency(), frequency_of_key(60));
    }
}

/// How a group's notes become voices (docs/ideas.md, section 2): its polyphony, its glide, how
/// many notes it holds, its smart glide, how long a key's release is held back, what becomes of
/// its notes before, its spares, and its fade time. The note module holds them, as settings in a
/// category of their own. The release hold, the fade time, and the chord window are kept in
/// milliseconds, as they are shown and saved, so that a patch saved and loaded has them to the
/// bit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoiceSettings {
    pub polyphony: Polyphony,
    pub glide: Glide,
    /// The most notes of a poly group that are held at once, or none for as many as it has.
    pub held: Option<usize>,
    /// Milliseconds a key's release is held back for.
    pub release_hold_ms: f64,
    /// What becomes of the notes before when one begins, or none for as the polyphony suits.
    pub old_notes: Option<OldNotes>,
    /// The voices beyond the group's own, for notes ringing out and fading.
    pub spares: usize,
    /// Milliseconds a note faded out takes.
    pub fade_ms: f64,
    pub smart_glide: SmartGlide,
    /// Milliseconds a chord stays open to notes after its first.
    pub window_ms: f64,
    /// Whether a key played again takes the voice that still sounds it, its modules going on
    /// from where they are, as a synthesizer with a voice for each key does.
    pub reuse: bool,
}

impl Default for VoiceSettings {
    fn default() -> Self {
        Self {
            polyphony: Polyphony::Poly(16),
            glide: Glide::default(),
            held: None,
            release_hold_ms: 0.0,
            old_notes: None,
            spares: crate::module::SPARE_VOICES,
            fade_ms: FADE_TIME * 1000.0,
            smart_glide: SmartGlide::Off,
            window_ms: PolyGlide::default().window * 1000.0,
            reuse: false,
        }
    }
}

/// The category the voice settings are shown under.
pub const VOICES_CATEGORY: &str = "polyphony";

/// What smart glide's modes are called, in the order of [`SmartGlide`]'s.
const SMART_GLIDES: &[&str] = &["off", "retargeting", "nearest", "from the last note"];
const GLIDES_BY: &[&str] = &["time", "rate"];
const OLD_NOTES: &[&str] = &["as the polyphony suits", "ring out", "fade out"];

/// The polyphonies, in Rory's order: mono with glide, mono retriggering, then 1 voice to the most.
fn polyphonies() -> &'static [&'static str] {
    crate::module::lasting_options(
        ["mono with glide".to_string(), "mono retriggering".to_string(), "1 voice".to_string()]
            .into_iter()
            .chain((2..=crate::module::MOST_VOICES).map(|n| format!("{n} voices"))),
    )
}

/// How many notes may be held: all, or 1 to the most voices.
fn helds() -> &'static [&'static str] {
    crate::module::lasting_options(
        std::iter::once("all".to_string()).chain((1..=crate::module::MOST_VOICES).map(|n| n.to_string())),
    )
}

impl VoiceSettings {
    /// The most notes the group can sound at once.
    pub fn voices(&self) -> usize {
        self.polyphony.voices()
    }

    /// How many voices the engine runs for it: its own and its spares.
    pub fn running(&self) -> usize {
        self.polyphony.voices() + self.spares
    }

    /// What becomes of the notes before, as said or as the polyphony suits.
    pub fn old_notes(&self) -> OldNotes {
        self.old_notes.unwrap_or(OldNotes::for_polyphony(self.polyphony))
    }

    /// Seconds a key's release is held back for.
    pub fn release_hold(&self) -> f64 {
        self.release_hold_ms / 1000.0
    }

    /// Seconds a note faded out takes.
    pub fn fade_time(&self) -> f64 {
        self.fade_ms / 1000.0
    }

    /// Smart poly glide, its window in seconds.
    pub fn poly_glide(&self) -> PolyGlide {
        PolyGlide {
            mode: self.smart_glide,
            window: self.window_ms / 1000.0,
        }
    }

    /// Whether the group glides: mono with glide, or poly with smart glide.
    pub fn glides(&self) -> bool {
        match self.polyphony {
            Polyphony::MonoGlide => true,
            // Retriggering glides only gliding always: from where the note before has got to,
            // each note still begun afresh.
            Polyphony::MonoRetrigger => self.glide.always,
            Polyphony::Poly(_) => self.smart_glide != SmartGlide::Off,
        }
    }

    pub fn set_polyphony(&mut self, polyphony: Polyphony) -> Result<(), crate::EditError> {
        if !(1..=crate::module::MOST_VOICES).contains(&polyphony.voices()) {
            return Err(crate::EditError::NoSuchNumberOfVoices);
        }
        self.polyphony = polyphony;
        Ok(())
    }

    /// Sets the glide; a time or rate below nothing, a halfway outside 0 to 1, or any not a
    /// number, is refused.
    pub fn set_glide(&mut self, glide: Glide) -> Result<(), crate::EditError> {
        if !(glide.time >= 0.0 && glide.rate >= 0.0 && glide.time.is_finite() && glide.rate.is_finite())
            || !(0.0..=1.0).contains(&glide.halfway)
        {
            return Err(crate::EditError::OutOfRange);
        }
        self.glide = glide;
        Ok(())
    }

    /// Sets the most notes held at once; none held is refused.
    pub fn set_held(&mut self, held: Option<usize>) -> Result<(), crate::EditError> {
        if held == Some(0) || held.is_some_and(|held| held > crate::module::MOST_VOICES) {
            return Err(crate::EditError::OutOfRange);
        }
        self.held = held;
        Ok(())
    }

    /// Sets how many milliseconds a key's release is held back; below nothing, or not a
    /// number, is refused.
    pub fn set_release_hold_ms(&mut self, ms: f64) -> Result<(), crate::EditError> {
        if !(ms >= 0.0 && ms.is_finite()) {
            return Err(crate::EditError::OutOfRange);
        }
        self.release_hold_ms = ms;
        Ok(())
    }

    pub fn set_spares(&mut self, spares: usize) -> Result<(), crate::EditError> {
        if !(1..=crate::module::MOST_SPARES).contains(&spares) {
            return Err(crate::EditError::OutOfRange);
        }
        self.spares = spares;
        Ok(())
    }

    /// Sets the fade time in milliseconds; outside 0.1 to 50, or not a number, is refused.
    pub fn set_fade_ms(&mut self, ms: f64) -> Result<(), crate::EditError> {
        if !(SHORTEST_FADE * 1000.0..=LONGEST_FADE * 1000.0).contains(&ms) {
            return Err(crate::EditError::OutOfRange);
        }
        self.fade_ms = ms;
        Ok(())
    }

    /// Sets the chord window in milliseconds; below nothing, or not a number, is refused.
    pub fn set_window_ms(&mut self, ms: f64) -> Result<(), crate::EditError> {
        if !(ms >= 0.0 && ms.is_finite()) {
            return Err(crate::EditError::OutOfRange);
        }
        self.window_ms = ms;
        Ok(())
    }

    /// The settings, in the order the tree shows them, in their category.
    pub fn settings(&self) -> Vec<crate::settings::Setting> {
        use crate::settings::{Setting, SettingValue};
        let number = |name, value: f64, unit| Setting {
            name,
            value: SettingValue::Number { value, unit },
            category: VOICES_CATEGORY,
        };
        let choice = |name, chosen, options| Setting {
            name,
            value: SettingValue::Choice { chosen, options },
            category: VOICES_CATEGORY,
        };
        let polyphony = match self.polyphony {
            Polyphony::MonoGlide => 0,
            Polyphony::MonoRetrigger => 1,
            Polyphony::Poly(voices) => voices + 1,
        };
        let smart = match self.smart_glide {
            SmartGlide::Off => 0,
            SmartGlide::Retarget => 1,
            SmartGlide::Nearest => 2,
            SmartGlide::FromLast => 3,
        };
        let old = match self.old_notes {
            None => 0,
            Some(OldNotes::RingOut) => 1,
            Some(OldNotes::FadeOut) => 2,
        };
        vec![
            choice("polyphony", polyphony, polyphonies()),
            choice("notes held", self.held.unwrap_or(0), helds()),
            choice("smart glide", smart, SMART_GLIDES),
            number("chord window", self.window_ms, "milliseconds"),
            choice("glide by", usize::from(self.glide.by == GlideBy::Rate), GLIDES_BY),
            number("glide time", self.glide.time, "seconds"),
            number("glide rate", self.glide.rate, "semitones per second"),
            number("glide halfway", self.glide.halfway, ""),
            Setting {
                name: "glide always",
                value: SettingValue::Switch(self.glide.always),
                category: VOICES_CATEGORY,
            },
            number("release hold", self.release_hold_ms, "milliseconds"),
            choice("old notes", old, OLD_NOTES),
            Setting {
                name: "spares",
                value: SettingValue::Whole {
                    value: self.spares as i64,
                    least: 1,
                    most: crate::module::MOST_SPARES as i64,
                },
                category: VOICES_CATEGORY,
            },
            number("fade time", self.fade_ms, "milliseconds"),
            Setting {
                name: "reuse old voice if key is played again",
                value: SettingValue::Switch(self.reuse),
                category: VOICES_CATEGORY,
            },
        ]
    }

    /// The settings that are kept but not in use as the others stand: a mono group's notes held
    /// and smart glide, the chord window where no chords are made, the glide of a group that
    /// does not glide, and whichever of its time and rate it is not measured by.
    pub fn unused(&self) -> Vec<&'static str> {
        let mut unused = Vec::new();
        let mono = self.polyphony.is_mono();
        if mono {
            unused.extend(["notes held", "smart glide", "reuse old voice if key is played again"]);
        }
        let chords = !mono && matches!(self.smart_glide, SmartGlide::Retarget | SmartGlide::Nearest);
        if !chords {
            unused.push("chord window");
        }
        if !self.glides() {
            unused.extend(["glide by", "glide time", "glide rate", "glide halfway"]);
            // Retriggering, gliding always is what makes it glide.
            if self.polyphony != Polyphony::MonoRetrigger {
                unused.push("glide always");
            }
        } else {
            unused.push(if self.glide.by == GlideBy::Time { "glide rate" } else { "glide time" });
        }
        unused
    }

    /// How far a nudge moves each of the numbers: a millisecond for the chord window and the
    /// release hold, half a millisecond for the fade time, a hundredth of a second or a
    /// semitone a second for the glide, and a twentieth for its halfway.
    pub fn nudge(name: &str) -> Option<f64> {
        match name {
            "chord window" | "release hold" => Some(1.0),
            "fade time" => Some(0.5),
            "glide time" => Some(0.01),
            "glide rate" => Some(1.0),
            "glide halfway" => Some(0.05),
            _ => None,
        }
    }

    /// The same settings with one changed by name, or none where `name` is not one of them.
    pub fn with_setting(
        &self,
        name: &str,
        change: &crate::settings::SettingChange,
    ) -> Option<Result<Self, crate::EditError>> {
        let mut changed = *self;
        let done = match name {
            "polyphony" => change.choice(polyphonies()).and_then(|chosen| {
                changed.set_polyphony(match chosen {
                    0 => Polyphony::MonoGlide,
                    1 => Polyphony::MonoRetrigger,
                    voices => Polyphony::Poly(voices - 1),
                })
            }),
            "notes held" => change
                .choice(helds())
                .and_then(|chosen| changed.set_held((chosen > 0).then_some(chosen))),
            "smart glide" => change.choice(SMART_GLIDES).map(|chosen| {
                changed.smart_glide = [SmartGlide::Off, SmartGlide::Retarget, SmartGlide::Nearest, SmartGlide::FromLast][chosen];
            }),
            "chord window" => change.number().and_then(|ms| changed.set_window_ms(ms)),
            "glide by" => change.choice(GLIDES_BY).and_then(|chosen| {
                let by = if chosen == 0 { GlideBy::Time } else { GlideBy::Rate };
                changed.set_glide(Glide { by, ..self.glide })
            }),
            "glide time" => change.number().and_then(|time| changed.set_glide(Glide { time, ..self.glide })),
            "glide rate" => change.number().and_then(|rate| changed.set_glide(Glide { rate, ..self.glide })),
            "glide halfway" => change
                .number()
                .and_then(|halfway| changed.set_glide(Glide { halfway, ..self.glide })),
            "glide always" => change
                .switch()
                .and_then(|always| changed.set_glide(Glide { always, ..self.glide })),
            "release hold" => change.number().and_then(|ms| changed.set_release_hold_ms(ms)),
            "old notes" => change.choice(OLD_NOTES).map(|chosen| {
                changed.old_notes = [None, Some(OldNotes::RingOut), Some(OldNotes::FadeOut)][chosen];
            }),
            "spares" => change
                .whole(1, crate::module::MOST_SPARES as i64)
                .and_then(|spares| changed.set_spares(spares as usize)),
            "fade time" => change.number().and_then(|ms| changed.set_fade_ms(ms)),
            "reuse old voice if key is played again" => change.switch().map(|reuse| changed.reuse = reuse),
            _ => return None,
        };
        Some(done.map(|()| changed))
    }
}
