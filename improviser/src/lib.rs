//! The improviser: two hands meandering through jazz harmony, steered by what the player plays.
//!
//! It is driven by time: `advance` moves it on and gives the notes that fall in that time, and
//! `key_down` and `key_up` give it the player's notes at the time it has reached. It works in ticks
//! of 2 ms, every choice made on a tick in a fixed order from one seeded stream of chance, and a key
//! taken at the first tick on or after it, so the same seed and the same keys at the same times give
//! the same notes however the time is cut into calls (`the_same_however_time_is_cut`).
//!
//! The player steers, and by the settings is heard or not. What they play is:
//! * harmonized: the pitch classes of their phrase become a goal (harmony.rs) due within the
//!   longest deferral; a chord that takes them comes at once if it is a cheap step, else the
//!   harmony makes its way there by the deadline;
//! * a key: their notes of the last eight seconds, against Krumhansl and Kessler's key profiles; a
//!   key clearly better than the present one becomes a goal due within the deferral;
//! * echoed: when a phrase ends, the right hand plays it back, its rhythm kept and each note fitted
//!   to the chord as it comes, always when the player is not heard, and by deja vu when they are;
//!   and later, by deja vu, quoted again, moved, sometimes upside down or at half or double speed;
//! * a pull on the melody, towards their notes and the middle of where they play.
//!
//! The harmony changes at its own pace, on whole beats, every 1 to 8 beats around the chord length,
//! sooner when a goal falls due. The notes left sounding that the new chord will not take are cut.

mod hands;
mod harmony;
mod rng;
pub mod theory;
mod voicing;

use std::cmp::Ordering;
use std::collections::{BinaryHeap, VecDeque};

use hands::{Context, Hand, Quote, approach, fit};
pub use hands::{GESTURES, Gesture, HandSettings, TICK};
use harmony::{Harmony, Leaning};
use rng::Rng;
pub use theory::{Chord, Key};
use theory::{key_correlation, note_name, pc};
use voicing::Ranges;
use voicing::Voicing;

#[derive(Clone, Debug)]
pub struct Settings {
    pub left: HandSettings,
    pub right: HandSettings,
    /// 0 to 1: how far from the cheapest move it strays, and how far it travels for a new key.
    pub adventure: f64,
    /// Beats a chord lasts, on average.
    pub chord_beats: f64,
    /// 0 to 1: how soon it tires of a key and of a gesture.
    pub restlessness: f64,
    /// The longest, in seconds, before what the player plays is reflected.
    pub longest_deferral: f64,
    /// 0 to 1: how often it plays back the player's phrases.
    pub deja_vu: f64,
    /// Whether the player's own notes are heard, or only steer.
    pub player_heard: bool,
    /// Whether the right hand plays back the player's phrases.
    pub echoes: bool,
    /// Whether the key the player plays in becomes the harmony's goal.
    pub follows_keys: bool,
    /// Whether, with nothing else to aim for, the harmony aims for cadences.
    pub cadences: bool,
    /// Whether the hands play lines into each chord: the right onto its top note, the left onto
    /// its bass.
    pub lines: bool,
    /// Whether at a change the voices that stay are held and only those that move are struck, and
    /// what the chord will not take lets go as a pedal is changed; else the hands play the new
    /// chord whole, and what it will not take stops.
    pub voice_leading: bool,
    /// Whether the melody comes in arched phrases with rests between, and gestures are kept for a
    /// phrase or two.
    pub phrases: bool,
    pub key: Key,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            left: HandSettings {
                low: 28,
                high: 62,
                density: 1.0,
                pulse: 0.6,
                flurry: 0.2,
                flurry_seconds: 0.8,
                gestures: [0.2, 0.1, 0.35, 0.15, 0.2, 0.0],
                velocity: 0.55,
            },
            right: HandSettings {
                low: 55,
                high: 86,
                density: 2.0,
                pulse: 0.35,
                flurry: 0.5,
                flurry_seconds: 1.2,
                gestures: [0.15, 0.15, 0.0, 0.2, 0.05, 0.45],
                velocity: 0.6,
            },
            adventure: 0.4,
            chord_beats: 4.0,
            restlessness: 0.4,
            longest_deferral: 4.0,
            deja_vu: 0.4,
            player_heard: false,
            echoes: true,
            follows_keys: true,
            cadences: true,
            lines: true,
            voice_leading: true,
            phrases: true,
            key: Key { tonic: 0, minor: false },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Left,
    Right,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteEvent {
    /// Seconds from the start.
    pub time: f64,
    pub note: u8,
    /// 0 to 1; 0 for a note's end.
    pub velocity: f32,
    pub on: bool,
    pub part: Part,
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    event: NoteEvent,
    /// Which sounding of its key this begins or ends; an end not of the key's present sounding is
    /// dropped, as the key was struck again since.
    id: u64,
    seq: u64,
}

impl PartialEq for Pending {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Pending {}
impl PartialOrd for Pending {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Pending {
    /// Reversed, for the heap to give the earliest first; ends before beginnings at a time.
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .event
            .time
            .total_cmp(&self.event.time)
            .then(self.event.on.cmp(&other.event.on))
            .then(other.seq.cmp(&self.seq))
    }
}

#[derive(Clone, Copy, Debug)]
enum Input {
    Down(u8, f64),
    Up(u8),
}

#[derive(Clone, Copy, Debug)]
struct PhraseNote {
    at: f64,
    pitch: u8,
    velocity: f64,
    length: f64,
}

#[derive(Default)]
struct Player {
    held: Vec<(u8, f64)>,
    phrase: Vec<PhraseNote>,
    phrases: VecDeque<Vec<PhraseNote>>,
    /// Every note of the last while: when, which, how hard.
    recent: VecDeque<(f64, u8, f64)>,
    last_down: f64,
}

pub struct Improviser {
    settings: Settings,
    /// Chance in separate streams, so that what one part does leaves the others' draws alone:
    /// the harmony, each hand, and the rest (echoes, lines, the hands at the changes).
    harmony_rng: Rng,
    hand_rng: [Rng; 2],
    chance: Rng,
    now: f64,
    tick: u64,
    beat: f64,
    harmony: Harmony,
    hands: [Hand; 2],
    next_change: f64,
    last_change: f64,
    /// How far ahead of a change the next chord is chosen, in beats, for the hands to lead into it.
    lookahead: f64,
    /// The next chord, chosen ahead, and what led there.
    upcoming: Option<(Chord, Voicing, String)>,
    /// Whether the right hand is playing a line into the next chord, to land on its top note.
    line_into: bool,
    /// Keys held on past their ends, by the voice leading: until when.
    hold: [f64; 128],
    /// When each part last struck each key, that a key is not struck twice at once.
    struck: [[f64; 128]; 2],
    queue: BinaryHeap<Pending>,
    seq: u64,
    sounding: [Option<(u64, Part)>; 128],
    inputs: VecDeque<(u64, Input)>,
    player: Player,
    log: Vec<String>,
}

impl Improviser {
    pub fn new(settings: Settings, seed: u64) -> Self {
        let mut hand_rng = [Rng::new(seed ^ 0x1111_0000), Rng::new(seed ^ 0x2222_0000)];
        let ranges = Self::ranges(&settings);
        let hands =
            [Hand::new(true, &settings.left, &mut hand_rng[0]), Hand::new(false, &settings.right, &mut hand_rng[1])];
        let harmony = Harmony::new(settings.key, ranges);
        let settings_chord_beats = settings.chord_beats.max(1.0).round();
        let log = vec![format!("beat 0.0: {} in {}", harmony.chord.name(), harmony.key.name())];
        Self {
            settings,
            harmony_rng: Rng::new(seed),
            hand_rng,
            chance: Rng::new(seed ^ 0x3333_0000),
            now: 0.0,
            tick: 0,
            beat: 0.0,
            harmony,
            hands,
            next_change: settings_chord_beats,
            last_change: 0.0,
            lookahead: 1.0,
            upcoming: None,
            line_into: false,
            hold: [0.0; 128],
            struck: [[-10.0; 128]; 2],
            queue: BinaryHeap::new(),
            seq: 0,
            sounding: [None; 128],
            inputs: VecDeque::new(),
            player: Player::default(),
            log,
        }
    }

    fn ranges(s: &Settings) -> Ranges {
        Ranges { left: (s.left.low, s.left.high), right: (s.right.low, s.right.high) }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
    }

    /// What it has done since last asked: chord changes, goals, keys, echoes.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    pub fn chord(&self) -> Chord {
        self.harmony.chord
    }

    pub fn key(&self) -> Key {
        self.harmony.key
    }

    pub fn key_down(&mut self, note: u8, velocity: f64) {
        self.inputs.push_back((self.input_tick(), Input::Down(note.min(127), velocity)));
        if self.settings.player_heard {
            self.schedule(self.now, note, velocity, None, Part::Player);
        }
    }

    pub fn key_up(&mut self, note: u8) {
        self.inputs.push_back((self.input_tick(), Input::Up(note.min(127))));
    }

    /// The tick a key pressed now is taken at: the first on or after now, a hair's error forgiven.
    fn input_tick(&self) -> u64 {
        (self.now / TICK - 1e-6).ceil().max(0.0) as u64
    }

    /// Moves on by `seconds` at the tempo, adding the notes that begin or end within to `out`.
    pub fn advance(&mut self, seconds: f64, beats_per_minute: f64, out: &mut Vec<NoteEvent>) {
        let end = self.now + seconds;
        let bps = beats_per_minute / 60.0;
        loop {
            let t = self.tick as f64 * TICK;
            if t >= end {
                break;
            }
            self.release(t, true, out);
            while self.inputs.front().is_some_and(|(at, _)| *at <= self.tick) {
                let (_, input) = self.inputs.pop_front().unwrap();
                self.hear(t, input);
            }
            self.step(t, bps);
            self.beat += TICK * bps;
            self.tick += 1;
        }
        self.release(end, false, out);
        self.now = end;
    }

    /// Gives out the pending notes up to a time, keeping track of what sounds.
    fn release(&mut self, until: f64, inclusive: bool, out: &mut Vec<NoteEvent>) {
        while let Some(p) = self.queue.peek() {
            let t = p.event.time;
            if t > until || (!inclusive && t >= until) {
                break;
            }
            let p = self.queue.pop().unwrap();
            let key = p.event.note as usize;
            if p.event.on {
                if self.sounding[key].is_some() {
                    out.push(NoteEvent { on: false, velocity: 0.0, ..p.event });
                }
                self.sounding[key] = Some((p.id, p.event.part));
                self.hold[key] = 0.0;
                out.push(p.event);
            } else if self.sounding[key].is_some_and(|(id, _)| id == p.id) && self.hold[key] <= p.event.time + 1e-9 {
                self.sounding[key] = None;
                out.push(p.event);
            }
        }
    }

    /// Puts a note in the queue: its beginning now, and its end after `length`, or when the key
    /// comes up if it is the player's.
    fn schedule(&mut self, at: f64, note: u8, velocity: f64, length: Option<f64>, part: Part) {
        self.seq += 1;
        let id = self.seq;
        let on = NoteEvent { time: at, note, velocity: velocity.clamp(0.01, 1.0) as f32, on: true, part };
        self.queue.push(Pending { event: on, id, seq: id });
        if let Some(length) = length {
            self.seq += 1;
            let off = NoteEvent { time: at + length.max(0.03), note, velocity: 0.0, on: false, part };
            self.queue.push(Pending { event: off, id, seq: self.seq });
        }
    }

    /// Ends whatever sounds on a key, at a time, a hold on it let go.
    fn end(&mut self, at: f64, note: u8) {
        if let Some((id, part)) = self.sounding[note as usize] {
            self.hold[note as usize] = 0.0;
            self.seq += 1;
            let off = NoteEvent { time: at, note, velocity: 0.0, on: false, part };
            self.queue.push(Pending { event: off, id, seq: self.seq });
        }
    }

    /// Holds a sounding key on to a time, past the end it had, as a voice that stays.
    fn extend(&mut self, note: u8, until: f64) -> bool {
        match self.sounding[note as usize] {
            Some((id, part)) if part != Part::Player => {
                let k = note as usize;
                if until > self.hold[k] {
                    self.hold[k] = until;
                    self.seq += 1;
                    let off = NoteEvent { time: until, note, velocity: 0.0, on: false, part };
                    self.queue.push(Pending { event: off, id, seq: self.seq });
                }
                true
            }
            _ => false,
        }
    }

    fn hear(&mut self, t: f64, input: Input) {
        match input {
            Input::Down(note, velocity) => {
                let p = &mut self.player;
                if p.phrase.is_empty() || t - p.last_down > 0.8 {
                    self.close_phrase(t);
                }
                let p = &mut self.player;
                p.held.push((note, t));
                p.phrase.push(PhraseNote { at: t, pitch: note, velocity, length: 0.25 });
                p.recent.push_back((t, note, velocity));
                p.last_down = t;
                // The notes of about the last beat or two want harmonizing, by the deadline of the
                // first of them still waiting.
                let mask = p.recent.iter().filter(|(at, _, _)| t - at < 1.2).fold(0u16, |m, (_, n, _)| m | 1 << pc(*n));
                self.harmony.ask_for_tones(mask, t, t + self.settings.longest_deferral);
                self.consider_key(t);
            }
            Input::Up(note) => {
                let p = &mut self.player;
                if let Some(i) = p.held.iter().position(|(n, _)| *n == note) {
                    let (_, down) = p.held.remove(i);
                    if let Some(n) = p.phrase.iter_mut().rev().find(|n| n.pitch == note && n.at == down) {
                        n.length = t - down;
                    }
                }
                if self.settings.player_heard
                    && self.sounding[note as usize].is_some_and(|(_, part)| part == Part::Player)
                {
                    self.end(t, note);
                }
            }
        }
    }

    /// The key the player's recent notes suggest, made a goal if it is clearly not the present one.
    fn consider_key(&mut self, t: f64) {
        if !self.settings.follows_keys {
            return;
        }
        while self.player.recent.front().is_some_and(|(at, _, _)| t - at > 8.0) {
            self.player.recent.pop_front();
        }
        if self.player.recent.len() < 5 {
            return;
        }
        let mut histogram = [0.0; 12];
        for &(at, note, velocity) in &self.player.recent {
            histogram[pc(note) as usize] += velocity * (1.0 - (t - at) / 10.0);
        }
        let present = key_correlation(&histogram, self.harmony.key);
        let (best, score) =
            Key::all().map(|k| (k, key_correlation(&histogram, k))).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        // A relative is the same notes, told apart by the chords and not the tune: the player's
        // notes cannot ask for it, so it is not taken as a new key, nor as a new goal.
        let same = |a: Key, b: Key| a.major_tonic() == b.major_tonic();
        let goal = self.harmony.key_goal();
        if !same(best, self.harmony.key)
            && score > 0.55
            && score - present > 0.12
            && goal.is_none_or(|g| !same(g, best) && score - key_correlation(&histogram, g) > 0.12)
        {
            self.log.push(format!(
                "beat {:.1}: the player is in {}, due in {:.1} s",
                self.beat,
                best.name(),
                self.settings.longest_deferral
            ));
            self.harmony.ask_for_key(best, t, t + self.settings.longest_deferral);
        }
    }

    /// Ends the player's phrase, if they have one, keeping it and perhaps echoing it.
    fn close_phrase(&mut self, t: f64) {
        let phrase = std::mem::take(&mut self.player.phrase);
        if phrase.len() < 2 {
            return;
        }
        let echo = self.settings.echoes && (!self.settings.player_heard || self.chance.chance(self.settings.deja_vu));
        if echo && self.hands[1].quote.is_none() {
            self.line_into = false;
            let start = t.max(phrase.last().unwrap().at + 0.2) + self.chance.range(0.05, 0.4);
            let first = phrase[0].at;
            let jitter = (1.0 - self.settings.right.pulse) * 0.02;
            let notes = phrase
                .iter()
                .map(|n| (start + n.at - first + jitter * self.chance.normal(), n.pitch as i32, n.velocity, n.length))
                .collect();
            self.hands[1].quote = Some(Quote { notes, next: 0, fitted: true });
            self.log.push(format!("beat {:.1}: echoing the player's {} notes", self.beat, phrase.len()));
        }
        self.player.phrases.push_back(phrase);
        if self.player.phrases.len() > 8 {
            self.player.phrases.pop_front();
        }
    }

    /// A kept phrase quoted again: moved to start on a chord tone near the melody's middle, maybe
    /// upside down, maybe at half or double speed.
    fn recall(&mut self, t: f64) {
        let n = self.player.phrases.len();
        if n == 0 {
            return;
        }
        let phrase = self.player.phrases[self.chance.below(n)].clone();
        let s = &self.settings.right;
        let centre = (s.low as i32 + s.high as i32) / 2;
        let start_pitch =
            fit(centre + self.chance.below(7) as i32 - 3, self.harmony.chord, self.harmony.key, true, s.low, s.high)
                as i32;
        let flip = self.chance.chance(0.25);
        let speed = [0.5, 1.0, 2.0][self.chance.weighted(&[0.2, 0.6, 0.2])];
        let (first_at, first_pitch) = (phrase[0].at, phrase[0].pitch as i32);
        let notes = phrase
            .iter()
            .map(|n| {
                let interval = n.pitch as i32 - first_pitch;
                (
                    t + (n.at - first_at) / speed,
                    start_pitch + if flip { -interval } else { interval },
                    n.velocity,
                    n.length / speed,
                )
            })
            .collect();
        self.hands[1].quote = Some(Quote { notes, next: 0, fitted: true });
        self.log.push(format!(
            "beat {:.1}: recalling a phrase{}{}",
            self.beat,
            if flip { ", upside down" } else { "" },
            if speed != 1.0 { format!(", at {speed}x") } else { String::new() }
        ));
    }

    fn step(&mut self, t: f64, bps: f64) {
        // The player's phrase ends after a rest.
        if !self.player.phrase.is_empty() && self.player.held.is_empty() && t - self.player.last_down > 0.8 {
            self.close_phrase(t);
        }

        // A goal falling due brings the change forward to the next beat.
        let seconds_to_change = (self.next_change - self.beat) / bps;
        if self.upcoming.is_none()
            && self.harmony.goals.iter().any(|g| g.progress(t) > 0.6 && t + seconds_to_change > g.due)
        {
            self.next_change = self.next_change.min((self.beat.floor() + 1.0).max(self.last_change + 2.0));
        }
        // A little before the change, the next chord is chosen, and the hands set out for it.
        if self.upcoming.is_none() && self.beat >= self.next_change - self.lookahead && self.beat < self.next_change {
            let lean = self.leaning(bps);
            let ranges = Self::ranges(&self.settings);
            self.upcoming = Some(self.harmony.choose(t, &lean, ranges, &mut self.harmony_rng));
            if self.settings.lines {
                self.lead_into(t, bps);
            }
        }
        if self.beat >= self.next_change {
            self.change_chord(t, bps);
        }

        let recent_player = t - self.player.last_down < 0.6 && self.player.last_down > 0.0;
        let while_player = if self.settings.player_heard && recent_player { 0.25 } else { 1.0 };

        // A hand's quote or line, if it has one, plays instead of its own notes.
        let mut due = Vec::new();
        for h in 0..2 {
            let s = if h == 0 { &self.settings.left } else { &self.settings.right };
            let Some(q) = self.hands[h].quote.as_mut() else { continue };
            while q.next < q.notes.len() && q.notes[q.next].0 <= t {
                let (at, pitch, velocity, length) = q.notes[q.next];
                q.next += 1;
                let note = if q.fitted {
                    let strong = q.next == 1 || (self.beat.fract() < 0.12 || self.beat.fract() > 0.88);
                    fit(pitch, self.harmony.chord, self.harmony.key, strong, s.low, s.high)
                } else {
                    pitch.clamp(0, 127) as u8
                };
                due.push((at.max(t), note, velocity, length.max(0.06), h));
            }
            if q.next >= q.notes.len() {
                self.hands[h].quote = None;
            }
        }
        for (at, note, velocity, length, h) in due {
            self.pending_note(at, note, velocity, length, if h == 0 { Part::Left } else { Part::Right });
            if h == 1 {
                self.hands[1].set_last_note(note);
            }
        }

        for h in 0..2 {
            let s = if h == 0 { &self.settings.left } else { &self.settings.right };
            let mut damp = if h == 1 { while_player } else { 1.0 };
            if self.hands[h].quote.is_some() || t < self.hands[h].quiet_until {
                damp = 0.0;
            }
            if !self.hands[h].plays(s, t, self.beat, bps, damp, &mut self.hand_rng[h]) {
                continue;
            }
            if h == 1
                && self.hands[1].gesture == Gesture::Melody
                && self.settings.echoes
                && !self.player.phrases.is_empty()
                && self.chance.chance(self.settings.deja_vu * 0.12)
            {
                self.recall(t);
                continue;
            }
            self.play_hand(h, t, bps);
        }
    }

    /// A hand's note, unless the hand struck the same key a moment ago, a stutter no player means.
    fn pending_note(&mut self, at: f64, note: u8, velocity: f64, length: f64, part: Part) {
        let h = if part == Part::Left { 0 } else { 1 };
        let last = &mut self.struck[h][note as usize];
        if (at - *last).abs() < 0.2 {
            return;
        }
        *last = at;
        self.schedule(at, note, velocity, Some(length), part);
    }

    fn context(&self, bps: f64) -> (u16, Option<f64>, Option<f64>) {
        let recent: Vec<&(f64, u8, f64)> =
            self.player.recent.iter().filter(|(at, _, _)| self.now_tick() - at < 4.0).collect();
        let mask = recent.iter().fold(0u16, |m, (_, n, _)| m | 1 << pc(*n));
        let _ = bps;
        if recent.is_empty() {
            (0, None, None)
        } else {
            let k = recent.len() as f64;
            let centre = recent.iter().map(|(_, n, _)| *n as f64).sum::<f64>() / k;
            let velocity = recent.iter().map(|(_, _, v)| *v).sum::<f64>() / k;
            (mask, Some(centre), Some(velocity))
        }
    }

    fn now_tick(&self) -> f64 {
        self.tick as f64 * TICK
    }

    fn play_hand(&mut self, h: usize, t: f64, bps: f64) {
        let (player_mask, player_centre, player_velocity) = self.context(bps);
        let c = Context {
            phrases: self.settings.phrases,
            now: t,
            chord: self.harmony.chord,
            voicing: &self.harmony.voicing,
            key: self.harmony.key,
            beat: self.beat,
            beats_per_second: bps,
            player_mask,
            player_centre,
            player_velocity,
        };
        let s = if h == 0 { &self.settings.left } else { &self.settings.right };
        let played = self.hands[h].play(s, &c, &mut self.hand_rng[h]);
        let part = if h == 0 { Part::Left } else { Part::Right };
        for p in played {
            self.pending_note(t + p.after, p.note, p.velocity, p.length, part);
        }
    }

    fn leaning(&self, bps: f64) -> Leaning {
        Leaning {
            cadences: self.settings.cadences,
            adventure: self.settings.adventure,
            restlessness: self.settings.restlessness,
            chord_seconds: self.settings.chord_beats / bps,
        }
    }

    /// The hands set out for the chord coming: the right, a line from its last note to the new top
    /// note, landing on it at the change; the left, a bass note leading to the new bass a beat
    /// ahead. Each keeps quiet otherwise until the change.
    fn lead_into(&mut self, t: f64, bps: f64) {
        let Some((next, voicing, _)) = self.upcoming.clone() else { return };
        let window = (self.next_change - self.beat).clamp(0.0, 1.0);
        let change = t + (self.next_change - self.beat) / bps;
        let (chord, key) = (self.harmony.chord, self.harmony.key);

        let right = &self.hands[1];
        let pedalling = right.gesture == Gesture::Pedal && right.pedal.is_some();
        if right.quote.is_none() && !pedalling && window >= 0.25 && self.chance.chance(0.65) {
            let from = right.last_note().unwrap_or(self.harmony.voicing.top());
            let to = voicing.top();
            let size = [0.5, 1.0 / 3.0, 0.25][self.chance.weighted(&[0.45, 0.2, 0.35])];
            let slots = ((window + 1e-6) / size).floor() as usize;
            let line = approach(from, to, slots, chord, next, key, &mut self.chance);
            if !line.is_empty() {
                let s = &self.settings.right;
                let step = size / bps;
                let jitter = (1.0 - s.pulse) * 0.015;
                let m = line.len();
                let notes = line
                    .iter()
                    .enumerate()
                    .map(|(i, &n)| {
                        let at = change - (m - i) as f64 * step + jitter * self.chance.normal();
                        let velocity = s.velocity - 0.05 + 0.04 * i as f64 + 0.04 * self.chance.normal();
                        (at, n as i32, velocity, step * 1.05)
                    })
                    .collect();
                self.hands[1].quote = Some(Quote { notes, next: 0, fitted: false });
                self.hands[1].quiet_until = change;
                self.line_into = true;
            }
        }

        let left = &self.hands[0];
        let pedalling = left.gesture == Gesture::Pedal && left.pedal.is_some();
        if left.quote.is_none() && !pedalling && window >= 0.5 && self.chance.chance(0.45) {
            let b = voicing.bass as i32;
            let mut options = vec![(b - 1, 0.35), (b + 1, 0.25), (b + 7, 0.2), (b - 5, 0.2)];
            for d in [-2, 2] {
                if key.contains(pc((b + d) as u8)) {
                    options.push((b + d, 0.2));
                }
            }
            let s = &self.settings.left;
            options.retain(|(n, _)| (s.low as i32..=s.high as i32).contains(n));
            if !options.is_empty() {
                let weights: Vec<f64> = options.iter().map(|o| o.1).collect();
                let note = options[self.chance.weighted(&weights)].0;
                let span = window.min(1.0) / bps;
                let notes = vec![(change - span, note, s.velocity, span * 0.95)];
                self.hands[0].quote = Some(Quote { notes, next: 0, fitted: false });
                self.hands[0].quiet_until = change;
            }
        }
    }

    fn change_chord(&mut self, t: f64, bps: f64) {
        let lean = self.leaning(bps);
        let ranges = Self::ranges(&self.settings);
        let old = self.harmony.voicing.clone();
        let (chord, voicing, mut said) = match self.upcoming.take() {
            Some(u) => u,
            None => self.harmony.choose(t, &lean, ranges, &mut self.harmony_rng),
        };
        said += &self.harmony.commit(chord, voicing.clone(), t, &lean, &mut self.harmony_rng);
        let notes: Vec<String> = voicing.notes().iter().map(|&n| note_name(n)).collect();
        self.log.push(format!(
            "beat {:.1}: {} in {} ({}){}",
            self.beat,
            chord.name(),
            self.harmony.key.name(),
            notes.join(" "),
            said
        ));
        for h in 0..2 {
            let s = if h == 0 { &self.settings.left } else { &self.settings.right };
            self.hands[h].on_chord(chord, s, self.settings.restlessness, self.settings.phrases, &mut self.hand_rng[h]);
        }

        // The next change: a length of 1 to 8 beats near the chord length, from this beat.
        const LENGTHS: [f64; 4] = [1.0, 2.0, 4.0, 8.0];
        let wanted = self.settings.chord_beats.max(0.5);
        let weights: Vec<f64> = LENGTHS.iter().map(|l| (-(l / wanted).log2().abs() * 1.5).exp()).collect();
        let length = LENGTHS[self.harmony_rng.weighted(&weights)];
        self.last_change = self.beat.round();
        self.next_change = self.last_change + length;
        self.lookahead = if length >= 2.0 { 1.0 } else { 0.5 };

        if !self.settings.voice_leading {
            // The new chord whole: what it will not take stops, and the hands likely play it.
            for note in 0..128u8 {
                if let Some((_, part)) = self.sounding[note as usize]
                    && part != Part::Player
                    && !chord.accepts(pc(note))
                {
                    self.end(t + 0.004, note);
                }
            }
            if self.chance.chance(0.6 + 0.4 * self.settings.left.pulse) {
                self.play_hand(0, t, bps);
                self.hands[0].mark_played(t);
            }
            if self.hands[1].quote.is_none() && self.chance.chance(0.4) {
                self.play_hand(1, t, bps);
                self.hands[1].mark_played(t);
            }
            self.line_into = false;
            return;
        }

        // The voices, old to new, each part's in order from the bottom. A right-hand voice moving
        // by a step may come late, a suspension resolving: its old note held on until then.
        let gap_left = 1.0 / (self.settings.left.density.max(0.05) * bps);
        let gap_right = 1.0 / (self.settings.right.density.max(0.05) * bps);
        let mut late = [0.0f64; 4];
        let right_hits = self.line_into || (self.hands[1].quote.is_none() && self.chance.chance(0.55));
        for (i, l) in late.iter_mut().enumerate().take(3) {
            let (o, n) = (old.upper[i], voicing.upper[i]);
            if right_hits && o != n && (o as i32 - n as i32).abs() <= 2 && self.chance.chance(0.3) {
                *l = self.chance.range(0.1, 0.35) / bps;
                self.extend(o, t + *l);
            }
        }

        // What the new chord will not take lets go, as the pedal is changed, a little after; what
        // it takes rings on.
        for note in 0..128u8 {
            if let Some((_, part)) = self.sounding[note as usize]
                && part != Part::Player
                && !chord.accepts(pc(note))
                && !late.iter().zip(&old.upper).any(|(l, &o)| *l > 0.0 && o == note)
            {
                let lift = self.chance.range(0.02, 0.07);
                self.end(t + lift, note);
            }
        }

        // The left: the voices that move are struck, the ones that stay held; in stride, the bass.
        let left = &self.hands[0];
        let pedal_held = left.gesture == Gesture::Pedal && left.pedal.is_some_and(|p| chord.accepts(pc(p)));
        if self.chance.chance(0.6 + 0.3 * self.settings.left.pulse) {
            let stride = left.gesture == Gesture::Stride;
            let velocity = self.settings.left.velocity + 0.05 + 0.05 * self.chance.normal();
            let (o, n) = (old.left(), voicing.left());
            for i in 0..3 {
                if (i == 0 && pedal_held) || (stride && i > 0) {
                    continue;
                }
                let length = gap_left * self.chance.range(1.0, 1.4) * if stride { 0.9 } else { 1.0 };
                if n[i] == o[i] && self.extend(n[i], t + length) {
                    continue;
                }
                let after = if i == 0 { 0.0 } else { self.chance.range(0.0, 0.02) };
                self.pending_note(t + after, n[i], velocity - 0.05 * i as f64, length, Part::Left);
            }
            if stride {
                self.hands[0].stride_low = false;
            }
            self.hands[0].mark_played(t);
        }

        // The right: landing a line on the new top note, the inner voices that move perhaps with
        // it; or the moving voices alone, the rest held.
        if right_hits {
            let velocity = self.settings.right.velocity + 0.05 * self.chance.normal();
            let (o, n) = (old.upper, voicing.upper);
            for i in 0..4 {
                let top = i == 3;
                let length = gap_right * if top { self.chance.range(1.5, 2.5) } else { self.chance.range(1.0, 1.6) };
                if n[i] == o[i] {
                    self.extend(n[i], t + length);
                    continue;
                }
                if !top && self.line_into && self.chance.chance(0.5) {
                    continue;
                }
                let after = late[i] + if top { 0.0 } else { self.chance.range(0.0, 0.02) };
                let v = if top { velocity + 0.06 } else { velocity - 0.06 };
                self.pending_note(t + after, n[i], v, length, Part::Right);
            }
            self.hands[1].set_last_note(voicing.top());
            self.hands[1].mark_played(t);
        }
        self.line_into = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(cuts: &[f64], seed: u64) -> Vec<NoteEvent> {
        let mut imp = Improviser::new(Settings::default(), seed);
        let mut out = Vec::new();
        let mut keys = [(1.0, 64u8), (1.5, 67), (2.25, 71), (3.0, 70)].into_iter().peekable();
        let mut t = 0.0;
        let mut i = 0;
        while t < 20.0 {
            let mut step = cuts[i % cuts.len()].min(20.0 - t);
            i += 1;
            if let Some(&(at, _)) = keys.peek()
                && at < t + step
            {
                step = at - t;
            }
            imp.advance(step, 110.0, &mut out);
            t += step;
            if let Some(&(at, note)) = keys.peek()
                && (at - t).abs() < 1e-9
            {
                imp.key_down(note, 0.7);
                keys.next();
            }
        }
        out
    }

    #[test]
    fn the_same_however_time_is_cut() {
        // In 1024ths of a second, so the times add up exactly, as a host's samples do.
        let a = run(&[10.0 / 1024.0], 7);
        let b = run(&[22.0 / 1024.0, 512.0 / 1024.0, 1.0 / 1024.0, 133.0 / 1024.0], 7);
        assert!(a.len() > 50);
        if let Some(i) = (0..a.len().min(b.len())).find(|&i| a[i] != b[i]) {
            panic!("first differs at {i}: {:?} vs {:?}", a[i], b[i]);
        }
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(&b) {
            assert_eq!((x.note, x.on, x.part), (y.note, y.on, y.part));
            assert!((x.time - y.time).abs() < 1e-9);
        }
    }

    #[test]
    fn every_note_that_begins_ends_once() {
        let events = run(&[0.05], 3);
        let mut on = [false; 128];
        for e in &events {
            let k = e.note as usize;
            assert_ne!(on[k], e.on, "{e:?}");
            on[k] = e.on;
        }
    }
}
