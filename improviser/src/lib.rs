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

use hands::{Context, Hand, Quote, fit};
pub use hands::{GESTURES, Gesture, HandSettings, TICK};
use harmony::{Harmony, Leaning};
use rng::Rng;
pub use theory::{Chord, Key};
use theory::{key_correlation, note_name, pc};
use voicing::Ranges;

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
    rng: Rng,
    now: f64,
    tick: u64,
    beat: f64,
    harmony: Harmony,
    hands: [Hand; 2],
    next_change: f64,
    last_change: f64,
    queue: BinaryHeap<Pending>,
    seq: u64,
    sounding: [Option<(u64, Part)>; 128],
    inputs: VecDeque<(u64, Input)>,
    player: Player,
    log: Vec<String>,
}

impl Improviser {
    pub fn new(settings: Settings, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let ranges = Self::ranges(&settings);
        let hands = [Hand::new(true, &settings.left, &mut rng), Hand::new(false, &settings.right, &mut rng)];
        let harmony = Harmony::new(settings.key, ranges);
        let settings_chord_beats = settings.chord_beats.max(1.0).round();
        let log = vec![format!("beat 0.0: {} in {}", harmony.chord.name(), harmony.key.name())];
        Self {
            settings,
            rng,
            now: 0.0,
            tick: 0,
            beat: 0.0,
            harmony,
            hands,
            next_change: settings_chord_beats,
            last_change: 0.0,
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
                out.push(p.event);
            } else if self.sounding[key].is_some_and(|(id, _)| id == p.id) {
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

    /// Ends whatever sounds on a key, at a time.
    fn end(&mut self, at: f64, note: u8) {
        if let Some((id, part)) = self.sounding[note as usize] {
            self.seq += 1;
            let off = NoteEvent { time: at, note, velocity: 0.0, on: false, part };
            self.queue.push(Pending { event: off, id, seq: self.seq });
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
        let echo = !self.settings.player_heard || self.rng.chance(self.settings.deja_vu);
        if echo && self.hands[1].quote.is_none() {
            let start = t.max(phrase.last().unwrap().at + 0.2) + self.rng.range(0.05, 0.4);
            let first = phrase[0].at;
            let jitter = (1.0 - self.settings.right.pulse) * 0.02;
            let notes = phrase
                .iter()
                .map(|n| (start + n.at - first + jitter * self.rng.normal(), n.pitch as i32, n.velocity, n.length))
                .collect();
            self.hands[1].quote = Some(Quote { notes, next: 0 });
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
        let phrase = self.player.phrases[self.rng.below(n)].clone();
        let s = &self.settings.right;
        let centre = (s.low as i32 + s.high as i32) / 2;
        let start_pitch =
            fit(centre + self.rng.below(7) as i32 - 3, self.harmony.chord, self.harmony.key, true, s.low, s.high)
                as i32;
        let flip = self.rng.chance(0.25);
        let speed = [0.5, 1.0, 2.0][self.rng.weighted(&[0.2, 0.6, 0.2])];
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
        self.hands[1].quote = Some(Quote { notes, next: 0 });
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
        if self.harmony.goals.iter().any(|g| g.progress(t) > 0.6 && t + seconds_to_change > g.due) {
            self.next_change = self.next_change.min((self.beat.floor() + 1.0).max(self.last_change + 2.0));
        }
        if self.beat >= self.next_change {
            self.change_chord(t, bps);
        }

        let recent_player = t - self.player.last_down < 0.6 && self.player.last_down > 0.0;
        let while_player = if self.settings.player_heard && recent_player { 0.25 } else { 1.0 };

        // The quote, if the right hand has one, plays instead of the right hand's own notes.
        let mut due = Vec::new();
        if let Some(q) = self.hands[1].quote.as_mut() {
            let s = &self.settings.right;
            while q.next < q.notes.len() && q.notes[q.next].0 <= t {
                let (at, pitch, velocity, length) = q.notes[q.next];
                q.next += 1;
                let strong = q.next == 1 || (self.beat.fract() < 0.12 || self.beat.fract() > 0.88);
                let note = fit(pitch, self.harmony.chord, self.harmony.key, strong, s.low, s.high);
                due.push((at.max(t), note, velocity, length.max(0.08)));
            }
            if q.next >= q.notes.len() {
                self.hands[1].quote = None;
            }
        }
        for (at, note, velocity, length) in due {
            self.pending_note(at, note, velocity, length, Part::Right);
        }

        for h in 0..2 {
            let s = if h == 0 { &self.settings.left } else { &self.settings.right };
            let damp = if h == 1 { while_player } else { 1.0 };
            let playing_quote = h == 1 && self.hands[1].quote.is_some();
            if !self.hands[h].plays(s, t, self.beat, bps, if playing_quote { 0.0 } else { damp }, &mut self.rng) {
                continue;
            }
            if h == 1
                && self.hands[1].gesture == Gesture::Melody
                && !self.player.phrases.is_empty()
                && self.rng.chance(self.settings.deja_vu * 0.12)
            {
                self.recall(t);
                continue;
            }
            self.play_hand(h, t, bps);
        }
    }

    fn pending_note(&mut self, at: f64, note: u8, velocity: f64, length: f64, part: Part) {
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
        let played = self.hands[h].play(s, &c, &mut self.rng);
        let part = if h == 0 { Part::Left } else { Part::Right };
        for p in played {
            self.pending_note(t + p.after, p.note, p.velocity, p.length, part);
        }
    }

    fn change_chord(&mut self, t: f64, bps: f64) {
        let lean = Leaning {
            adventure: self.settings.adventure,
            restlessness: self.settings.restlessness,
            chord_seconds: self.settings.chord_beats / bps,
        };
        let ranges = Self::ranges(&self.settings);
        let said = self.harmony.next(t, &lean, ranges, &mut self.rng);
        let chord = self.harmony.chord;
        let notes: Vec<String> = self.harmony.voicing.notes().iter().map(|&n| note_name(n)).collect();
        self.log.push(format!(
            "beat {:.1}: {} in {} ({}){}",
            self.beat,
            chord.name(),
            self.harmony.key.name(),
            notes.join(" "),
            said
        ));

        // What the new chord will not take stops; what it takes rings on.
        for note in 0..128u8 {
            if let Some((_, part)) = self.sounding[note as usize]
                && part != Part::Player
                && !chord.accepts(pc(note))
            {
                self.end(t + 0.004, note);
            }
        }
        for h in 0..2 {
            let s = if h == 0 { &self.settings.left } else { &self.settings.right };
            self.hands[h].on_chord(chord, s, self.settings.restlessness, &mut self.rng);
        }

        // The next change: a length of 1 to 8 beats near the chord length, from this beat.
        const LENGTHS: [f64; 4] = [1.0, 2.0, 4.0, 8.0];
        let wanted = self.settings.chord_beats.max(0.5);
        let weights: Vec<f64> = LENGTHS.iter().map(|l| (-(l / wanted).log2().abs() * 1.5).exp()).collect();
        let length = LENGTHS[self.rng.weighted(&weights)];
        self.last_change = self.beat.round();
        self.next_change = self.last_change + length;

        // The change is heard: the left hand likely plays on it, the right perhaps.
        let left_p = 0.6 + 0.4 * self.settings.left.pulse;
        if self.rng.chance(left_p) {
            self.play_hand(0, t, bps);
        }
        if self.hands[1].quote.is_none() && self.rng.chance(0.4) {
            self.play_hand(1, t, bps);
        }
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
