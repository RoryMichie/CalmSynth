//! Resynthesis: a recording, analysed into partials (calmsynth_dsp::resynthesis), played as a
//! source of partials: every track sounding at the moment reached, each a partial of its own
//! (docs/engine/partials.md, section 10.10).
//!
//! The analysis is made once for a recording, the first time a patch with it is planned, and
//! shared by every voice and every plan after; it is kept whole in memory, as long as the
//! recording is. Changing the floor makes it anew.
//!
//! Where it is in the recording: in speed mode, it starts at the position when its note does and
//! moves at the speed, 1 as recorded, 0 holding still, below 0 backwards; in position mode, the
//! position says where, 0 the start and 1 the end, for an envelope or an LFO to scan. Off either
//! end it is silent, or with loop on, comes round again.
//!
//! Between two hops of the analysis each track moves in a line, its frequency in pitch; a track
//! at only one of the two fades to silence towards the other. Every track keeps one slot while it
//! sounds, so the render's sine for it carries on unbroken, and a slot let go rests a frame before
//! another takes it, while the render fades it out. Where more tracks sound than the list holds,
//! the loudest are kept.
//!
//! Its pitch: with a key tracking of 1, the recording as it was at the root key and moved with
//! the note; at 0, as recorded, the pitch input moving it in semitones. A partial's number is
//! its frequency over the pitch, to the nearest whole number, so choosing by number chooses
//! about the harmonics of the note.
//!
//! Tested in testing/tests/additive.rs.

use std::sync::{Arc, Mutex};

use calmsynth_dsp::pitch;
use calmsynth_dsp::resynthesis::Analysis;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, List, Unit, alone};
use crate::samples::{CarriedSample, SampleAudio, SampleReference};
use crate::settings::{Setting, SettingChange, SettingValue};

/// How it moves through the recording.
pub const TIME_MODES: &[&str] = &["speed", "position"];

/// A recording played as partials.
#[derive(Clone, Debug)]
pub struct Resynthesis {
    pub reference: SampleReference,
    pub audio: Option<Arc<SampleAudio>>,
    pub embedded: bool,
    pub changed: bool,
    /// How far below the loudest at each moment a partial is kept, in dB.
    pub floor: f64,
    pub root: u8,
    pub tracking: f64,
    /// Position mode, rather than speed.
    pub by_position: bool,
    pub looped: bool,
    /// The analysis, shared by its clones and made afresh for a new recording or floor.
    analysed: Arc<Mutex<Option<Arc<Analysis>>>>,
}

impl Default for Resynthesis {
    fn default() -> Self {
        Self {
            reference: SampleReference { name: "no recording".into(), ..SampleReference::default() },
            audio: None,
            embedded: false,
            changed: false,
            floor: 80.0,
            root: 60,
            tracking: 1.0,
            by_position: false,
            looped: false,
            analysed: Arc::default(),
        }
    }
}

impl Resynthesis {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 1;
    pub const SPEED: usize = 2;
    pub const POSITION: usize = 3;

    /// Resynthesis of `audio`, found at `reference`.
    pub fn with(audio: Arc<SampleAudio>, reference: SampleReference) -> Self {
        let mut resynthesis = Self::default();
        resynthesis.take(Some(audio), reference, true);
        resynthesis
    }

    /// Takes a recording: newly chosen, which brings its root key where its file has one; found
    /// again, which says whether it is the one the patch was made with; or not found, and silence.
    fn take(&mut self, audio: Option<Arc<SampleAudio>>, reference: SampleReference, fresh: bool) {
        self.analysed = Arc::default();
        self.changed = false;
        let Some(audio) = audio else {
            self.reference = reference;
            self.audio = None;
            return;
        };
        if fresh {
            self.root = audio.root.unwrap_or(self.root);
        } else if let Some(expected) = reference.hash.or(self.reference.hash) {
            self.changed = expected != audio.hash;
        }
        self.reference = SampleReference { hash: Some(audio.hash), ..reference };
        self.audio = Some(audio);
    }

    /// The analysis, made the first time it is asked for.
    pub fn analysis(&self) -> Option<Arc<Analysis>> {
        let audio = self.audio.as_ref()?;
        let mut analysed = self.analysed.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(analysis) = &*analysed {
            return Some(Arc::clone(analysis));
        }
        let channels: Vec<&[f32]> = audio.channels.iter().map(Vec::as_slice).collect();
        let analysis = Arc::new(Analysis::of(&channels, audio.rate, self.floor as f32));
        *analysed = Some(Arc::clone(&analysis));
        Some(analysis)
    }
}

impl ModuleSpec for Resynthesis {
    fn name(&self) -> &'static str {
        "additive/resynthesis"
    }

    fn short_name(&self) -> &'static str {
        "resynthesis"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn samples(&self) -> Vec<CarriedSample> {
        vec![CarriedSample {
            setting: "sample",
            reference: self.reference.clone(),
            audio: self.audio.clone(),
            embedded: self.embedded,
        }]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "sample",
                value: SettingValue::Sample {
                    name: self.reference.name.clone(),
                    missing: self.audio.is_none() && self.reference.hash.is_some(),
                    changed: self.changed,
                    absolute: self.reference.absolute.clone(),
                    relative: self.reference.relative.clone(),
                },
            },
            Setting {
                category: "",
                name: "time",
                value: SettingValue::Choice { chosen: usize::from(self.by_position), options: TIME_MODES },
            },
            Setting { category: "", name: "loop", value: SettingValue::Switch(self.looped) },
            Setting { category: "", name: "root key", value: SettingValue::Key { value: self.root } },
            Setting { category: "", name: "key tracking", value: SettingValue::Number { value: self.tracking, unit: "" } },
            Setting { category: "", name: "floor", value: SettingValue::Number { value: self.floor, unit: "dB" } },
            Setting { category: "", name: "embedded", value: SettingValue::Switch(self.embedded) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "sample" => match change {
                SettingChange::Sample(sample) => {
                    changed.take(sample.audio.clone(), sample.reference.clone(), sample.fresh)
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "time" => changed.by_position = change.choice(TIME_MODES)? == 1,
            "loop" => changed.looped = change.switch()?,
            "root key" => changed.root = change.whole(0, 127)? as u8,
            "key tracking" => changed.tracking = change.number()?.clamp(-2.0, 2.0),
            "floor" => {
                changed.floor = change.number()?.abs().clamp(10.0, 100.0);
                changed.analysed = Arc::default();
            }
            "embedded" => changed.embedded = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, self.tracking) },
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("speed", 1.0, Combines::Adds).range(-4.0, 4.0).depth(-0.1, 0.1),
            Input::parameter("position", 0.0, Combines::Adds).range(0.0, 1.0),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::partials("partials")]
    }

    fn voicing(&self) -> Voicing {
        Voicing::PerVoice
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        0
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        crate::partials::alone_memory(voices)
    }

    fn build(&self, _: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        alone(numbering)
    }

    fn partial_unit(&self, _: &EngineConfig, capacity: usize) -> Option<Box<dyn Unit>> {
        let analysis = self.analysis().unwrap_or_default();
        let most = analysis.most_peaks.max(1);
        let reference = pitch::tracked(pitch::frequency_of_key(self.root), self.tracking) as f32;
        Some(Box::new(ResynthesisUnit {
            analysis,
            reference,
            by_position: self.by_position,
            looped: self.looped,
            seconds: 0.0,
            fresh: true,
            heard: Vec::with_capacity(2 * most),
            kept: Vec::with_capacity(capacity),
            slots: Vec::with_capacity(capacity),
            next: Vec::with_capacity(capacity),
            used: vec![false; capacity],
            was_used: vec![false; capacity],
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, capacity: usize) -> usize {
        let most = self.analysis().map_or(1, |a| a.most_peaks.max(1));
        std::mem::size_of::<ResynthesisUnit>()
            + 2 * most * std::mem::size_of::<Heard>()
            + capacity * (std::mem::size_of::<Heard>() + 2 * std::mem::size_of::<(u32, u32)>() + 2)
    }
}

/// A track as heard at a moment, between two hops.
#[derive(Clone, Copy, Debug, Default)]
struct Heard {
    track: u32,
    frequency: f32,
    amplitude: f32,
    pan: f32,
}

struct ResynthesisUnit {
    analysis: Arc<Analysis>,
    /// The pitch at which the recording plays as it was.
    reference: f32,
    by_position: bool,
    looped: bool,
    /// Where it is in the recording, in seconds, in speed mode.
    seconds: f32,
    /// A note has begun, and its start is taken at the next frame.
    fresh: bool,
    /// Every track at the moment; those kept, in the order of their tracks.
    heard: Vec<Heard>,
    kept: Vec<Heard>,
    /// Each track sounding and its slot, in the order of their tracks, as of the last frame and
    /// as this one makes them.
    slots: Vec<(u32, u32)>,
    next: Vec<(u32, u32)>,
    /// Which slots this frame and the last give a track.
    used: Vec<bool>,
    was_used: Vec<bool>,
}

impl ResynthesisUnit {
    /// Every track heard `seconds` in, between the two hops about it.
    fn hear(&mut self, seconds: f32) {
        self.heard.clear();
        let analysis = &*self.analysis;
        if analysis.hop <= 0.0 || seconds < 0.0 {
            return;
        }
        let along = f64::from(seconds) / analysis.hop;
        let below = along.floor() as usize;
        let share = (along - below as f64) as f32;
        let (a, b) = (analysis.at(below), analysis.at(below + 1));
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            let (ta, tb) = (a.track.get(i).copied().unwrap_or(u32::MAX), b.track.get(j).copied().unwrap_or(u32::MAX));
            let heard = if ta == tb {
                let (fa, fb) = (a.frequency[i], b.frequency[j]);
                let h = Heard {
                    track: ta,
                    frequency: fa * (fb / fa).powf(share),
                    amplitude: a.amplitude[i] + (b.amplitude[j] - a.amplitude[i]) * share,
                    pan: a.pan[i] + (b.pan[j] - a.pan[i]) * share,
                };
                i += 1;
                j += 1;
                h
            } else if ta < tb {
                let h = Heard { track: ta, frequency: a.frequency[i], amplitude: a.amplitude[i] * (1.0 - share), pan: a.pan[i] };
                i += 1;
                h
            } else {
                let h = Heard { track: tb, frequency: b.frequency[j], amplitude: b.amplitude[j] * share, pan: b.pan[j] };
                j += 1;
                h
            };
            if heard.amplitude > 0.0 {
                self.heard.push(heard);
            }
        }
    }
}

impl Unit for ResynthesisUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let [hertz, level, speed, position] =
            [Resynthesis::PITCH, Resynthesis::LEVEL, Resynthesis::SPEED, Resynthesis::POSITION].map(|at| context.values[at]);
        let length = (self.analysis.hops().saturating_sub(1) as f64 * self.analysis.hop) as f32;
        if self.fresh {
            self.fresh = false;
            self.seconds = position.clamp(0.0, 1.0) * length;
        }
        let mut at = if self.by_position { position.clamp(0.0, 1.0) * length } else { self.seconds };
        if self.looped && length > 0.0 {
            at = at.rem_euclid(length);
        }
        if !self.by_position {
            self.seconds = at + speed * context.seconds;
        }
        if at <= length {
            self.hear(at);
        } else {
            self.heard.clear();
        }

        // The loudest the list holds, then in the order of their tracks again.
        let capacity = out.capacity();
        self.kept.clear();
        self.kept.extend_from_slice(&self.heard);
        if self.kept.len() > capacity {
            self.kept.select_nth_unstable_by(capacity - 1, |a, b| b.amplitude.total_cmp(&a.amplitude));
            self.kept.truncate(capacity);
            self.kept.sort_unstable_by_key(|h| h.track);
        }

        // Tracks sounding keep their slots; the rest take slots no track had last frame.
        std::mem::swap(&mut self.used, &mut self.was_used);
        self.used.fill(false);
        self.next.clear();
        // Those new to the list are gathered at its front, to be given slots after.
        let (mut new, mut before) = (0, 0);
        for place in 0..self.kept.len() {
            let track = self.kept[place].track;
            while before < self.slots.len() && self.slots[before].0 < track {
                before += 1;
            }
            if before < self.slots.len() && self.slots[before].0 == track {
                let slot = self.slots[before].1;
                self.used[slot as usize] = true;
                self.next.push((track, slot));
                before += 1;
            } else {
                self.kept.swap(new, place);
                new += 1;
            }
        }
        let mut free = 0;
        for place in 0..new {
            while free < capacity && (self.used[free] || self.was_used[free]) {
                free += 1;
            }
            if free == capacity {
                break;
            }
            self.used[free] = true;
            self.next.push((self.kept[place].track, free as u32));
        }
        self.next.sort_unstable();
        std::mem::swap(&mut self.slots, &mut self.next);

        // The list: every slot to the highest a track has, the rest empty.
        let top = self.used.iter().rposition(|&u| u).map_or(0, |at| at + 1);
        out.amplitude[..top].fill(0.0);
        out.number[..top].fill(0.0);
        out.frequency[..top].fill(0.0);
        out.pan[..top].fill(0.0);
        out.phase[..top].fill(0.0);
        let ratio = hertz / self.reference;
        let mut heard = self.heard.iter().peekable();
        for &(track, slot) in &self.slots {
            while heard.next_if(|h| h.track < track).is_some() {}
            let Some(h) = heard.next_if(|h| h.track == track) else { continue };
            let slot = slot as usize;
            let frequency = h.frequency * ratio;
            out.frequency[slot] = frequency;
            out.amplitude[slot] = h.amplitude * level;
            out.pan[slot] = h.pan;
            out.number[slot] = if hertz > 0.0 { (frequency / hertz).round().max(1.0) } else { 1.0 };
        }
        out.len = top;
    }

    fn note_on(&mut self, _: bool) {
        self.fresh = true;
    }
}
