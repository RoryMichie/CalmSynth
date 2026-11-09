//! The probe: passes its signal through untouched, to the bit, and tells the player what it heard,
//! spoken by the controller: a value, a mean, a range, a peak or RMS level, a note, or a frequency,
//! once, every interval, or at each opening of a trigger; in once and every interval, the trigger
//! opening begins it again as a note does, and a source's gate connected straight to it opens it at
//! every new note number, as an envelope's gate hears them. It is for finding out what a patch is
//! doing without having to hear it: how loud a sound is, how far an LFO reaches, what pitch a signal
//! carries. It does not detect pitch: a note is the signal read as semitones from the A at 440 Hz, as
//! the note module's pitch gives it. Its input is taken straight (docs/engine/graph.md), so a
//! modulator connected to it is heard in its own units. Its voicing follows its input; inserted into
//! a path of sound, a new probe reads peak.
//!
//! How the engine gathers a reporting module's readings, stamps them, keeps the latest note's, and
//! carries them to the controller is docs/engine/reports.md; how the controller says them is
//! controller/CalmSynth/Readings.cs.
//!
//! Tested in testing/tests/probe.rs: the sound through untouched; once at the windup after the note;
//! every interval summing the interval before; the first window's mean counted back as far as the
//! note; peak and RMS of a sine; a summary over what is not finite not a number; at a trigger from
//! the windup on; latest note against every voice; a source's gate into the trigger heard note by note with no gap between, as a new note in once; the latest of a source's channels by its own gate; a global probe without a voice and silent while
//! none sounds; the same readings to the bit in any blocks and among 2 to 8 shards, on threads or in
//! turn. controller/CalmSynth.Tests/CalmSynthTests.cs holds the speech.
//!
//! Open: a history of readings, to arrow through in the tree; and readings dropped for lack of room
//! are counted by the engine, but the count does not reach the controller.

use std::sync::Arc;

use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Gate, Input, Module, ModuleSpec, Note, Numbering, Output, Report, Voice, VoiceInputs,
    VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

/// What a probe tells: a summary of what it heard over its window, or what it heard last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeReads {
    /// The last sample, as a plain number.
    Value,
    /// The mean over the window.
    Mean,
    /// The lowest and highest over the window.
    Range,
    /// The largest size over the window, which the controller says in decibels.
    Peak,
    /// The root mean square over the window, which the controller says in decibels.
    Rms,
    /// The last sample, as semitones from the A at 440 Hz, which the controller says as a note.
    Note,
    /// The last sample, as hertz.
    Frequency,
}

const READS: [ProbeReads; 7] = [
    ProbeReads::Value,
    ProbeReads::Mean,
    ProbeReads::Range,
    ProbeReads::Peak,
    ProbeReads::Rms,
    ProbeReads::Note,
    ProbeReads::Frequency,
];

impl ProbeReads {
    /// Its words, as the setting and the reports have them.
    pub fn words(self) -> &'static str {
        options::PROBE_READS[READS.iter().position(|&reads| reads == self).unwrap_or(0)]
    }
}

/// When a probe tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeWhen {
    /// Once, at the windup.
    Once,
    /// At the windup and every interval after.
    Every,
    /// Each time its trigger opens, from the windup on.
    Trigger,
}

const WHENS: [ProbeWhen; 3] = [ProbeWhen::Once, ProbeWhen::Every, ProbeWhen::Trigger];

/// A probe: its sound goes through untouched, and it tells the player what it heard, in the
/// words its setting reads. Its clock starts at each note its voice is given, a global probe's
/// at each key pressed. Once or every interval, what it tells sums up the interval before, or
/// as much of it as there has been since the note; at a trigger, everything since the one
/// before. Per voice, it tells of the note most lately pressed only, or of every voice. It
/// holds no voice, and a global probe says nothing while no voice sounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Probe {
    pub reads: ProbeReads,
    pub when: ProbeWhen,
    /// Seconds from the note before it first tells, and before a trigger is heard.
    pub windup: f64,
    /// Seconds between tellings, and the window each sums up.
    pub interval: f64,
    /// Whether a per-voice probe tells of every voice, or only the note most lately pressed.
    pub every_voice: bool,
}

impl Probe {
    pub const AUDIO: usize = 0;
    pub const TRIGGER: usize = 1;

    /// The longest a probe keeps what it has to tell before the engine takes it, which it does
    /// after every span: more in one span are dropped.
    pub const KEPT: usize = 4;

    /// The shortest interval, in seconds.
    pub const SHORTEST: f64 = 0.001;
}

impl Default for Probe {
    fn default() -> Self {
        Self { reads: ProbeReads::Value, when: ProbeWhen::Once, windup: 0.5, interval: 1.0, every_voice: false }
    }
}

/// What a channel has heard over the window: the sums in 64 bits.
#[derive(Clone, Copy)]
struct Tally {
    count: u64,
    sum: f64,
    squares: f64,
    low: f32,
    high: f32,
    peak: f32,
    last: f32,
    /// Whether anything heard was infinite or not a number.
    unfinite: bool,
}

impl Tally {
    const EMPTY: Self = Self {
        count: 0,
        sum: 0.0,
        squares: 0.0,
        low: f32::INFINITY,
        high: f32::NEG_INFINITY,
        peak: 0.0,
        last: 0.0,
        unfinite: false,
    };

    #[inline]
    fn hear(&mut self, sample: f32) {
        self.count += 1;
        self.last = sample;
        if !sample.is_finite() {
            self.unfinite = true;
            return;
        }
        let wide = f64::from(sample);
        self.sum += wide;
        self.squares += wide * wide;
        self.low = self.low.min(sample);
        self.high = self.high.max(sample);
        self.peak = self.peak.max(sample.abs());
    }

    /// What it tells, as `reads` says: one number, or two for a range. A summary over anything
    /// not finite is not a number.
    fn tell(&self, reads: ProbeReads) -> [f32; 2] {
        let count = self.count.max(1) as f64;
        let summary = |value: f32| if self.unfinite { f32::NAN } else { value };
        match reads {
            ProbeReads::Value | ProbeReads::Note | ProbeReads::Frequency => [self.last, 0.0],
            ProbeReads::Mean => [summary((self.sum / count) as f32), 0.0],
            ProbeReads::Range => [summary(self.low), summary(self.high)],
            ProbeReads::Peak => [summary(self.peak), 0.0],
            ProbeReads::Rms => [summary((self.squares / count).sqrt() as f32), 0.0],
        }
    }
}

struct ProbeVoice {
    number: usize,
    reads: ProbeReads,
    when: ProbeWhen,
    latest_only: bool,
    /// In samples.
    windup: u64,
    interval: u64,
    /// Samples since the note; the first sample of the window; and the sample it next tells at.
    clock: u64,
    from: u64,
    next: u64,
    trigger: Gate,
    /// Whether the trigger hears note numbers, as from a source's gate, and the number it last
    /// heard: a change to another that is not 0 is a new note, as the gate opening is.
    numbered: bool,
    heard: f32,
    tallies: [Tally; 2],
    kept: [Option<Report>; Probe::KEPT],
}

impl ProbeVoice {
    /// Starts the clock afresh, as at a note.
    fn start(&mut self) {
        self.clock = 0;
        self.tallies = [Tally::EMPTY; 2];
        match self.when {
            ProbeWhen::Once | ProbeWhen::Every => {
                self.next = self.windup;
                self.from = (self.windup + 1).saturating_sub(self.interval);
            }
            ProbeWhen::Trigger => {
                self.next = u64::MAX;
                self.from = self.windup;
            }
        }
    }

    /// Keeps what the window heard, to be told, and starts a new window after `at`.
    fn tell(&mut self, at: usize) {
        let [left, right] = self.tallies.map(|tally| tally.tell(self.reads));
        let report = Report {
            voice: Some(self.number),
            at,
            latest_only: self.latest_only,
            always: false,
            reads: self.reads.words(),
            values: if self.reads == ProbeReads::Range { 2 } else { 1 },
            left,
            right,
        };
        if let Some(room) = self.kept.iter_mut().find(|kept| kept.is_none()) {
            *room = Some(report);
        }
        self.tallies = [Tally::EMPTY; 2];
        match self.when {
            ProbeWhen::Once => {
                self.from = u64::MAX;
                self.next = u64::MAX;
            }
            ProbeWhen::Every => {
                self.from = self.clock + 1;
                self.next = self.clock + self.interval;
            }
            ProbeWhen::Trigger => self.from = self.clock + 1,
        }
    }
}

fn seconds_setting(name: &'static str, value: f64) -> Setting {
    Setting { category: "", name, value: SettingValue::Number { value, unit: "seconds" } }
}

impl ModuleSpec for Probe {
    fn name(&self) -> &'static str {
        "debugging/probe"
    }

    fn reports(&self) -> bool {
        true
    }

    fn threaded(&self) -> Option<Arc<dyn ModuleSpec>> {
        // In a path of sound, how loud it is.
        Some(Arc::new(Self { reads: ProbeReads::Peak, ..*self }))
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "reads",
                value: SettingValue::Choice {
                    chosen: READS.iter().position(|&r| r == self.reads).unwrap_or(0),
                    options: options::PROBE_READS,
                },
            },
            Setting {
                category: "",
                name: "when",
                value: SettingValue::Choice {
                    chosen: WHENS.iter().position(|&w| w == self.when).unwrap_or(0),
                    options: options::PROBE_WHENS,
                },
            },
            seconds_setting("windup", self.windup),
            seconds_setting("interval", self.interval),
            Setting {
                category: "",
                name: "voices",
                value: SettingValue::Choice { chosen: usize::from(self.every_voice), options: options::PROBE_VOICES },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "reads" => changed.reads = READS[change.choice(options::PROBE_READS)?],
            "when" => changed.when = WHENS[change.choice(options::PROBE_WHENS)?],
            "windup" => match change.number()? {
                seconds if seconds.is_finite() && seconds >= 0.0 => changed.windup = seconds,
                _ => return Err(EditError::OutOfRange),
            },
            "interval" => match change.number()? {
                seconds if seconds.is_finite() && seconds >= Self::SHORTEST => changed.interval = seconds,
                _ => return Err(EditError::OutOfRange),
            },
            "voices" => changed.every_voice = change.choice(options::PROBE_VOICES)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            // Taken as it is, so that a modulator connected to it is heard in its own units.
            Input { straight: true, ..Input::audio("audio") },
            Input::gate("trigger", 0.0, Combines::Adds),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        Each::<ProbeVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let samples = |seconds: f64| (seconds * config.sample_rate).round().max(0.0) as u64;
        let mut voice = 0;
        Each::build(numbering.count, || {
            let mut made = ProbeVoice {
                number: numbering.number(voice),
                reads: self.reads,
                when: self.when,
                latest_only: !self.every_voice,
                windup: samples(self.windup),
                interval: samples(self.interval.max(Self::SHORTEST)).max(1),
                clock: 0,
                from: 0,
                next: 0,
                trigger: Gate::default(),
                numbered: numbering.hears_numbers(Probe::TRIGGER),
                heard: 0.0,
                tallies: [Tally::EMPTY; 2],
                kept: [None; Probe::KEPT],
            };
            voice += 1;
            made.start();
            made
        })
    }
}

impl Voice for ProbeVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let [left, right] = inputs.stereo(Probe::AUDIO);
        let trigger = inputs.mono(Probe::TRIGGER);
        let [out_left, out_right] = outputs.stereo(Probe::AUDIO);
        out_left.copy_from_slice(left);
        out_right.copy_from_slice(right);
        for at in 0..left.len() {
            let mut opened = self.trigger.hear(trigger[at]);
            if self.numbered {
                opened |= trigger[at] != self.heard && trigger[at] != 0.0 && self.heard != 0.0;
                self.heard = trigger[at];
            }
            // Opened, it tells at a trigger, and otherwise begins again as at a note.
            let opened = match self.when {
                ProbeWhen::Trigger => opened,
                ProbeWhen::Once | ProbeWhen::Every => {
                    if opened {
                        self.start();
                    }
                    false
                }
            };
            if self.clock >= self.from {
                self.tallies[0].hear(left[at]);
                self.tallies[1].hear(right[at]);
            }
            if self.clock == self.next || (opened && self.clock >= self.windup) {
                self.tell(at);
            }
            self.clock += 1;
        }
    }

    fn note_on(&mut self, _: bool) {
        self.start();
    }

    fn report(&mut self, out: &mut dyn FnMut(Report)) {
        for kept in &mut self.kept {
            if let Some(report) = kept.take() {
                out(report);
            }
        }
    }
}
