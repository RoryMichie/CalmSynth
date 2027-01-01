//! Two more additive sources: a wavetable's harmonics, and a body's modes.
//!
//! **The wavetable** gives the harmonics of a wavetable's frame, the frame chosen by the frame
//! input, from 0 at the first to 1 at the last, as the wavetable oscillator's. A frame is kept as
//! the spectrum of its cycle, an unscaled transform of its 2048 samples (calmsynth_dsp::wavetable),
//! bin n being harmonic n, so harmonic n of a frame is a sine of
//!
//! ```text
//! amplitude 2 |X_n| / 2048,   phase arg(X_n) / 2 pi + 1/4 cycles
//! ```
//!
//! (the cosine X_n says turned into a sine). Each frame's amplitudes and phases are worked out
//! once, when the module is built, and shared by its voices. Between two frames each harmonic's
//! amplitude moves in a straight line and its phase turns from one to the other the shorter way
//! round, the oscillator's "spectral" interpolation: so no harmonic dips between two frames that
//! both have it. A harmonic one frame has not fades in or out at the other frame's phase. A table's frames have 1024 harmonics, all a list holds; the partials setting
//! keeps fewer.
//!
//! **The modes** give a body's modes, the resonator's (calmsynth_dsp::modal): a bar, a tine, a
//! membrane, a plate, a string, or a tube closed at one end, mode n at its ratio times the pitch.
//! Each sounds as hard as the body is moved there by a strike at one place and heard at another:
//!
//! ```text
//! amplitude(n) = level * weight(n) * shape(n, strike) * shape(n, pickup)
//! ```
//!
//! weight(n) how readily mode n moves beside the lowest, shape(n, x) how far it moves at x along
//! the body. Where the strike or the pickup is on a mode's still line, the mode is silent; where a
//! shape is below 0 the amplitude is too, a sine turned over, as the mode is there. Nothing
//! decays: the envelopes module after it, its ratio about 0.5 to 0.8, gives a struck body its
//! life, the high modes dying first as they do.
//!
//! The wavetable's harmonic n sits at n times the pitch, or at its ratio formula of n where it
//! has one, as the harmonics' formula moves theirs: so a table can hold the modes of a bell, frame
//! by frame, each at its own ratio. And where its scan is more than 0 seconds, it moves through
//! the table by itself, first frame to last in that many seconds while the key is held, from
//! where the frame input puts it, holding where it is once the key is up and at the last frame
//! once it is there; with one shot on it goes on to the end after the key is up, as a mallet's
//! click plays out however short the note: a table measured off a recording, a frame every few milliseconds, plays each
//! partial's level as it moved (cli/src/imitate.rs).
//!
//! **Formants.** A table played away from its root, the pitch it was made at, moves every
//! partial with the note, and with them what shaped their levels: a body's resonances, a voice's
//! formants, so the higher the note, the smaller the body sounds, as a sample played faster does.
//! The formants input keeps that shape where it was: each partial takes the level the table has
//! at the frequency it now sits at, between the two partials of its own run that were nearest it
//! there, in a line in dB across their frequencies:
//!
//! ```text
//! source ratio s = ratio(k) * (pitch / root) ^ formants
//! level(k)       = a(j) ^ (1 - w) * a(j + 1) ^ w,   ratio(j) <= s < ratio(j + 1), w in octaves
//! ```
//!
//! below its run's lowest, the lowest's level; above its highest, nothing. A run is the partials
//! whose ratios rise one after another in the table: so a table of sines followed by partials of
//! noise keeps the two apart, each read among its own; below the first run, the lowest's level
//! holds, and below any other it fades, 24 dB an octave. At 0, or with no root, each partial plays
//! its own level, as a table always did.
//!
//! With a root, a partial's phase as the table moves it is its pitch moving: a drift, a vibrato,
//! so many hertz off. It is played as that: each frame's move of the phase, over the frame's
//! seconds, added to the partial's frequency, its phase left where it began, so the sine glides
//! rather than being turned a step at every frame, which would buzz at the frame's rate either
//! side of it. Played away from the root, each move is scaled by how far, the pitch over the root,
//! so a vibrato of 20 cents is 20 cents at every key, where the same hertz an octave down would be
//! twice as deep. A move is taken as at most a twentieth of the partial's frequency.
//!
//! **The harmonics' envelope.** Read so, every level of the first run, the harmonics, would be
//! the envelope's, and whatever shaped them finer than a resonance does, a clarinet's quiet even
//! harmonics, a pulse's missing ones, would be read off at the wrong harmonics as the note moved:
//! an octave up, a clarinet's every harmonic would take an even one's level. So the first run is
//! read as an envelope and each harmonic's place beneath it. The envelope is each harmonic's
//! level in dB, or where it is quieter than both its neighbours, the line between them: a dip of
//! one harmonic is the source's, and a broader shape the body's. Harmonic k takes
//!
//! ```text
//! level(k) dB = envelope(s) + (own(k) - envelope at k),   s = ratio(k) * (pitch / root) ^ formants
//! ```
//!
//! its own place beneath the envelope at most 60 dB. Played lower, the harmonics reach less far
//! up the envelope than they were measured across: more carry on past the last, at the spacing of
//! its last few, while their place on the envelope is within it and they are below half the
//! rate, each as far beneath it as the top eight were on average, at a phase of its own, gliding
//! as the run does on average.
//!
//! **The pitch track.** With it on, each frame's offset, the mean of its cycle (bin 0 over the
//! frame's length), is the pitch at that moment in octaves from the root, in a line between
//! frames: every partial is played at that much above or below the note, so a voice's every rise
//! and fall, a slide, a vibrato wider than a partial's phase can say, are played as they were and
//! moved with the note. The formants are kept about the note, not the moment's pitch: the table's
//! levels at a frame were measured at the moment's pitch, so the harmonic at a ratio of the note
//! over the root is still where it was.
//!
//! **Time tracking.** With a root and time tracking above 0, the scan moves through the table
//! at (pitch / root) ^ time tracking times its pace, from a sixteenth to sixteen times: at 1,
//! as a sample played faster, an octave up in half the time; a smaller bar or bell rings shorter.
//!
//! **Timbre tracking.** Played above its root with timbre tracking above 0, the partials' balance is read
//! where the table would be had it gone (pitch / root) ^ timbre tracking times as fast, while
//! the lowest three are as loud together as where the scan is: played higher, the higher
//! partials die away sooner against the lowest, as a smaller bar's or string's higher modes do,
//! but the note's lowest ring lasts as long as it did. Each partial takes its level at the
//! balance's frame, all of them scaled by the lowest three's power at the scan's frame over
//! theirs at the balance's, and none louder than at the scan's frame. Below its root it plays as
//! without it: read slower, the balance came out further from real notes below.
//!
//! **The register.** With register frames above 0, that many of the table's last frames are not
//! played as time but say how its harmonics change across the keyboard: frame i is the gain of
//! each harmonic, a partial between two taking the nearest's, at i / (frames - 1) of the way from three octaves below the root to three above,
//! taken in a line in dB between the two nearest frames and held past the furthest. A real
//! instrument's upper harmonics grow or fade as it plays higher or lower, as one recorded note
//! cannot show; the register says how, and the scan, the loop, and frame 1 are the frames before it.
//!
//! Both number partial n as n.

use std::sync::Arc;

use calmsynth_dsp::modal::{Body, Modes};
use calmsynth_dsp::wavetable::Wavetable;

use crate::document::EditError;
use crate::module::{Combines, EngineConfig, Input, Module, ModuleSpec, Numbering, Output, Signal, Voicing};
use crate::partials::{Context, List, Unit, alone};

/// The most harmonics a wavetable has: half its frame, as its spectrum has them.
pub const TABLE_HARMONICS: usize = calmsynth_dsp::wavetable::FRAME / 2;
use crate::settings::{Setting, SettingChange, SettingValue};

/// A wavetable's harmonics, as partials.
#[derive(Clone, Debug)]
pub struct WavetablePartials {
    pub table: Arc<Wavetable>,
    pub table_name: String,
    pub partials: usize,
    /// Where harmonic n sits, as a multiple of the pitch; n where none.
    pub ratios: super::harmonics::Formula,
    /// The pitch the table was made at, in hertz, which the formants are kept about; 0 for
    /// none.
    pub root: f32,
    /// Whether each frame's offset is the pitch then, in octaves from the root.
    pub pitch_track: bool,
    /// Whether the scan goes on to the last frame once the key is up, where it holds otherwise.
    pub one_shot: bool,
    /// How many of the table's last frames are its register, not its time: each harmonic's gain
    /// at keys spread evenly from three octaves below the root to three above.
    pub register: usize,
    /// The table's frames as amplitudes and phases, worked out once and shared by every voice.
    frames: Arc<std::sync::OnceLock<Arc<Frames>>>,
}

impl PartialEq for WavetablePartials {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.table, &other.table)
            && self.table_name == other.table_name
            && self.partials == other.partials
            && self.ratios.as_ref().map(|r| &r.0) == other.ratios.as_ref().map(|r| &r.0)
            && self.root == other.root
            && self.pitch_track == other.pitch_track
            && self.one_shot == other.one_shot
            && self.register == other.register
    }
}

impl WavetablePartials {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 3;
    pub const FRAME: usize = 4;
    pub const SCAN: usize = 5;
    pub const FORMANTS: usize = 6;
    pub const TIME: usize = 7;
    pub const LOOP_START: usize = 8;
    pub const LOOP_END: usize = 9;
    pub const TAIL: usize = 10;
    pub const TIMBRE: usize = 11;
    /// How many of the lowest partials keep their loudness through time with timbre tracking.
    pub const TIMBRE_HELD: usize = 3;
    /// The share of the loop the crossfade over its seam takes, at most.
    const SEAM: f32 = 0.25;
    /// The most register frames a table may have.
    pub const MOST_REGISTER: usize = 64;
    /// How far the register reaches either side of the root, in semitones.
    pub const REGISTER_REACH: f32 = 36.0;

    pub fn new(table: Arc<Wavetable>, name: &str) -> Self {
        Self { table, table_name: name.to_string(), partials: 256, ratios: None, root: 0.0, pitch_track: false, one_shot: false, register: 0, frames: Arc::default() }
    }

    fn frames(&self) -> Arc<Frames> {
        Arc::clone(self.frames.get_or_init(|| Frames::shared(&self.table, self.register)))
    }
}

/// Every frame's harmonics as amplitudes and phases, frame after frame.
#[derive(Debug)]
struct Frames {
    /// The frames of time, the table's less its register's.
    count: usize,
    /// The register's frames, after the frames of time.
    register: usize,
    amplitude: Box<[f32]>,
    phase: Box<[f32]>,
    /// Each frame's mean, its offset, which a table with a pitch track says its pitch with, in
    /// octaves from the root.
    bend: Box<[f32]>,
}

impl Frames {
    /// The frames of a table, worked out once for as long as anything plays it: a patch rebuilt
    /// with the same table, as a fit rebuilds one for every try, finds them made.
    fn shared(table: &Arc<Wavetable>, register: usize) -> Arc<Self> {
        use std::collections::HashMap;
        use std::sync::{Mutex, Weak};
        // Kept while the table lives, and let go with it.
        static MADE: Mutex<Option<HashMap<(usize, usize), (Weak<Wavetable>, Arc<Frames>)>>> = Mutex::new(None);
        let key = (Arc::as_ptr(table) as usize, register);
        let mut made = MADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let made = made.get_or_insert_with(HashMap::new);
        made.retain(|_, (t, _)| t.strong_count() > 0);
        if let Some((kept_table, frames)) = made.get(&key) {
            if kept_table.upgrade().is_some_and(|kept| Arc::ptr_eq(&kept, table)) {
                return Arc::clone(frames);
            }
        }
        let frames = Arc::new(Self::of(table, register));
        made.insert(key, (Arc::downgrade(table), Arc::clone(&frames)));
        frames
    }

    fn of(table: &Wavetable, register: usize) -> Self {
        let count = table.frames();
        // A table all register has no time: its first frame is played, and no register.
        let register = if register < count { register } else { 0 };
        let mut amplitude = vec![0.0; count * TABLE_HARMONICS].into_boxed_slice();
        let mut phase = vec![0.0; count * TABLE_HARMONICS].into_boxed_slice();
        let mut bend = vec![0.0; count].into_boxed_slice();
        for frame in 0..count {
            let spectrum = table.spectrum(frame);
            bend[frame] = spectrum[0].re / calmsynth_dsp::wavetable::FRAME as f32;
            for at in 0..TABLE_HARMONICS {
                let bin = spectrum[at + 1];
                amplitude[frame * TABLE_HARMONICS + at] = 2.0 * bin.abs() / calmsynth_dsp::wavetable::FRAME as f32;
                phase[frame * TABLE_HARMONICS + at] =
                    (libm::atan2(f64::from(bin.im), f64::from(bin.re)) / std::f64::consts::TAU + 0.25).rem_euclid(1.0)
                        as f32;
            }
        }
        Self { count: count - register, register, amplitude, phase, bend }
    }

    /// Harmonic `at` + 1's gain from the register `semitones` from the root: in a line in dB
    /// between the two nearest of its frames, held past the furthest; 1 with no register.
    #[inline]
    fn register_gain(&self, semitones: f32, at: usize) -> f32 {
        if self.register == 0 {
            return 1.0;
        }
        let reach = WavetablePartials::REGISTER_REACH;
        let along = ((semitones + reach) / (2.0 * reach)).clamp(0.0, 1.0) * (self.register - 1) as f32;
        let below = (along as usize).min(self.register - 1);
        let above = (below + 1).min(self.register - 1);
        let share = along - below as f32;
        let row = |frame: usize| self.amplitude[(self.count + frame) * TABLE_HARMONICS + at].max(1e-6);
        let (a, b) = (row(below), row(above));
        if share <= 0.0 { a } else { a * (b / a).powf(share) }
    }

    fn memory(frames: usize) -> usize {
        (2 * TABLE_HARMONICS + 1) * frames * std::mem::size_of::<f32>()
    }

    /// The pitch track at `position`, in octaves, in a line between frames.
    #[inline]
    fn bend_at(&self, position: f32) -> f32 {
        let along = position.clamp(0.0, 1.0) * (self.count - 1) as f32;
        let below = (along as usize).min(self.count - 1);
        let above = (below + 1).min(self.count - 1);
        let share = along - below as f32;
        self.bend[below] + (self.bend[above] - self.bend[below]) * share
    }

    /// Harmonic `at` + 1 at `position`, from 0 to 1 across the frames: its amplitude and phase.
    #[inline]
    fn at(&self, position: f32, at: usize) -> (f32, f32) {
        let along = position.clamp(0.0, 1.0) * (self.count - 1) as f32;
        let below = (along as usize).min(self.count - 1);
        let above = (below + 1).min(self.count - 1);
        let share = along - below as f32;
        let (a, b) = (self.amplitude[below * TABLE_HARMONICS + at], self.amplitude[above * TABLE_HARMONICS + at]);
        let (p, q) = (self.phase[below * TABLE_HARMONICS + at], self.phase[above * TABLE_HARMONICS + at]);
        // A harmonic a frame has not has no phase there: it takes the other frame's.
        let phase = if a < 1e-9 {
            q
        } else if b < 1e-9 {
            p
        } else {
            p + ((q - p + 0.5).rem_euclid(1.0) - 0.5) * share
        };
        (a + (b - a) * share, phase)
    }
}

struct WavetableUnit {
    frames: Arc<Frames>,
    partials: usize,
    /// Each harmonic's ratio to the pitch, 0 for one the formula does not reach.
    ratios: Box<[f32]>,
    /// Seconds the key has been held since it was last pressed, for the scan.
    held: f32,
    /// The same, as far as the partials' balance has gone, for timbre tracking.
    shape_held: f32,
    /// Each partial's level where the balance is read, for timbre tracking.
    shaped: Box<[f32]>,
    root: f32,
    /// Where each partial's run begins and ends, the end past its last.
    runs: Box<[(u32, u32)]>,
    /// Each partial's level at the frame, before the formants are kept.
    levels: Box<[f32]>,
    /// Each partial's phase in the table at the last frame, and the phase it was given, for
    /// scaling its moves by the pitch; none yet this note.
    table_phases: Box<[f32]>,
    given_phases: Box<[f32]>,
    fresh: bool,
    /// Each partial's frequency off its place, in hertz, from its phase's move over the last frame.
    offsets: Box<[f32]>,
    /// Which pass of the loop it was on at the frame before, 0 before the loop's end, for
    /// telling the loop's jump back; none yet this note.
    last_pass: Option<u32>,
    /// What each partial's phase has been turned by at the loop's jumps, so that, with no root
    /// to glide by, its phase goes on from where it was and does not click.
    phase_shifts: Box<[f32]>,
    pitch_track: bool,
    one_shot: bool,
    /// The first run's levels in dB, and its envelope, for the formants.
    decibels: Box<[f32]>,
    envelope: Box<[f32]>,
    /// Each partial's gain from the register at the frame.
    gains: Box<[f32]>,
}

impl ModuleSpec for WavetablePartials {
    fn name(&self) -> &'static str {
        "wavetable (additive)"
    }

    fn short_name(&self) -> &'static str {
        "wavetable"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn tables(&self) -> Vec<(&'static str, Arc<Wavetable>)> {
        vec![("table", Arc::clone(&self.table))]
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "table", value: SettingValue::Table { name: self.table_name.clone() } },
            Setting {
                category: "",
                name: "partials",
                value: SettingValue::Whole { value: self.partials as i64, least: 1, most: TABLE_HARMONICS as i64 },
            },
            Setting {
                category: "",
                name: "root",
                value: SettingValue::Number { value: f64::from(self.root), unit: "Hz" },
            },
            Setting { category: "", name: "pitch track", value: SettingValue::Switch(self.pitch_track) },
            Setting { category: "", name: "one shot", value: SettingValue::Switch(self.one_shot) },
            Setting {
                category: "",
                name: "ratio formula",
                value: SettingValue::Formula {
                    text: self.ratios.as_ref().map_or_else(|| "n".to_string(), |(text, _)| text.to_string()),
                    about: crate::settings::FormulaAbout::ModeRatio,
                },
            },
            Setting {
                category: "",
                name: "register frames",
                value: SettingValue::Whole {
                    value: self.register as i64,
                    least: 0,
                    most: WavetablePartials::MOST_REGISTER as i64,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match (name, change) {
            ("table", SettingChange::Table(table, name)) => {
                changed.table = Arc::clone(table);
                changed.table_name = name.clone();
                changed.frames = Arc::default();
            }
            ("table", _) => return Err(EditError::WrongKindOfValue),
            ("partials", change) => changed.partials = change.whole(1, TABLE_HARMONICS as i64)? as usize,
            ("ratio formula", SettingChange::Formula(table, text))
                if table.len() == crate::settings::FormulaAbout::ModeRatio.places() =>
            {
                changed.ratios = Some((Arc::from(text.as_str()), Arc::clone(table)));
            }
            ("ratio formula", SettingChange::Formula(..)) => return Err(EditError::OutOfRange),
            ("root", change) => changed.root = change.number()?.clamp(0.0, 20_000.0) as f32,
            ("pitch track", change) => changed.pitch_track = change.switch()?,
            ("one shot", change) => changed.one_shot = change.switch()?,
            ("register frames", change) => {
                changed.register = change.whole(0, WavetablePartials::MOST_REGISTER as i64)? as usize;
                changed.frames = Arc::default();
            }
            ("ratio formula", _) => return Err(EditError::WrongKindOfValue),
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, 1.0) },
            crate::tuned::ratio(crate::Signal::Mono),
            crate::tuned::linear(crate::Signal::Mono, true),
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("frame", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("scan", 0.0, Combines::Adds).range(0.0, 60.0).unit("seconds"),
            Input::parameter("formants", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("time tracking", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("loop start", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("loop end", 0.0, Combines::Adds).range(0.0, 1.0),
            Input::parameter("tail decay", 0.0, Combines::Adds).range(0.0, 60.0).unit("seconds").nudged_by(0.1),
            Input::parameter("timbre tracking", 0.0, Combines::Adds).range(0.0, 1.0),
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

    fn partial_unit(&self, _: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        let ratios = (0..TABLE_HARMONICS)
            .map(|at| match &self.ratios {
                Some((_, table)) => table.get(at).copied().unwrap_or(0.0),
                None => (at + 1) as f32,
            })
            .collect();
        let ratios: Box<[f32]> = ratios;
        // Runs of rising ratios: a new one wherever a ratio is no higher than the one before.
        let mut runs = vec![(0u32, 0u32); TABLE_HARMONICS];
        let mut start = 0;
        for at in 1..=TABLE_HARMONICS {
            if at == TABLE_HARMONICS || ratios[at] <= ratios[at - 1] {
                for run in &mut runs[start..at] {
                    *run = (start as u32, at as u32);
                }
                start = at;
            }
        }
        Some(Box::new(WavetableUnit {
            frames: self.frames(),
            partials: self.partials,
            ratios,
            held: 0.0,
            shape_held: 0.0,
            shaped: vec![0.0; TABLE_HARMONICS].into_boxed_slice(),
            root: self.root,
            runs: runs.into_boxed_slice(),
            levels: vec![0.0; TABLE_HARMONICS].into_boxed_slice(),
            table_phases: vec![0.0; TABLE_HARMONICS].into_boxed_slice(),
            given_phases: vec![0.0; TABLE_HARMONICS].into_boxed_slice(),
            fresh: true,
            offsets: vec![0.0; TABLE_HARMONICS].into_boxed_slice(),
            last_pass: None,
            phase_shifts: vec![0.0; TABLE_HARMONICS].into_boxed_slice(),
            pitch_track: self.pitch_track,
            one_shot: self.one_shot,
            decibels: vec![0.0; TABLE_HARMONICS].into_boxed_slice(),
            envelope: vec![0.0; TABLE_HARMONICS].into_boxed_slice(),
            gains: vec![1.0; TABLE_HARMONICS].into_boxed_slice(),
        }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<WavetableUnit>()
            + std::mem::size_of::<Frames>()
            + 2 * std::mem::size_of::<usize>()
            + 10 * TABLE_HARMONICS * std::mem::size_of::<f32>()
            + TABLE_HARMONICS * 2 * std::mem::size_of::<u32>()
            + Frames::memory(self.table.frames())
    }
}

impl Unit for WavetableUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let [hertz, level, frame, scan, formants, time, loop_start, loop_end, tail, timbre] = [
            WavetablePartials::PITCH,
            WavetablePartials::LEVEL,
            WavetablePartials::FRAME,
            WavetablePartials::SCAN,
            WavetablePartials::FORMANTS,
            WavetablePartials::TIME,
            WavetablePartials::LOOP_START,
            WavetablePartials::LOOP_END,
            WavetablePartials::TAIL,
            WavetablePartials::TIMBRE,
        ]
        .map(|at| context.values[at]);
        let start = frame;
        let frame = if scan > 0.0 { start + self.held / scan } else { start };
        // Looped: past its end it goes back to its start and plays through again, and over the
        // first quarter of each pass it fades from the loop's end, where it left, to where it
        // is, so the seam is not heard. Up to the loop's end it plays as it would unlooped.
        let (loop_start, loop_end) = (loop_start.clamp(0.0, 1.0), loop_end.clamp(0.0, 1.0));
        let length = loop_end - loop_start;
        let place = |frame: f32| {
            if length > 1e-4 && frame > loop_end {
                let into = (frame - loop_end).rem_euclid(length);
                let fade = WavetablePartials::SEAM * length;
                let seam = if into < fade { Some((loop_end, into / fade)) } else { None };
                (loop_start + into, seam, 1 + ((frame - loop_end) / length) as u32)
            } else {
                (frame, None, 0)
            }
        };
        let (frame, seam, pass) = place(frame);
        // With timbre tracking, the partials' balance is read where the table would be had it
        // gone faster higher up and slower lower down, as a smaller or larger body's higher
        // modes die sooner or later; their loudness together stays where the scan is, so the
        // note lasts as long at every key.
        let shaping = self.root > 0.0 && hertz > self.root && timbre > 0.0 && scan > 0.0;
        let shape = if shaping { Some(place(start + self.shape_held / scan)) } else { None };
        // Only the loop jumps: a frame input moved down, as an envelope or an LFO moves it, goes
        // through the table backwards, its phases with it, as it does upwards.
        let jumped = self.last_pass.is_some_and(|last| last != pass);
        self.last_pass = Some(pass);
        // Past the last frame, unlooped, it falls on by its tail decay, the seconds to go 60 dB.
        let past = if length > 1e-4 || tail <= 0.0 || scan <= 0.0 { 0.0 } else { (frame - 1.0).max(0.0) * scan };
        let level = if past > 0.0 { level * 10f32.powf(-3.0 * past / tail) } else { level };
        if context.note.gate || self.one_shot {
            // Played away from the root with time tracking, the table goes faster higher up
            // and slower lower down, as a smaller or larger body rings shorter or longer.
            let speed = if self.root > 0.0 && hertz > 0.0 && time > 0.0 {
                (hertz / self.root).powf(time.min(1.0)).clamp(0.0625, 16.0)
            } else {
                1.0
            };
            self.held += context.seconds * speed;
            let shape_speed = if self.root > 0.0 && hertz > self.root && timbre > 0.0 {
                (hertz / self.root).powf(timbre.min(1.0)).clamp(0.0625, 16.0)
            } else {
                1.0
            };
            self.shape_held += context.seconds * speed * shape_speed;
        }
        let count = self.partials.min(out.capacity());
        let scale = if self.root > 0.0 && hertz > 0.0 { hertz / self.root } else { 1.0 };
        // The pitch the table says it had then, where it says one.
        let played = if self.pitch_track { hertz * self.frames.bend_at(frame).exp2() } else { hertz };
        // Jumping back to the loop's start, its phases jump with it: taken afresh, not as moves.
        let starting = self.fresh || jumped;
        let gliding = self.root > 0.0 && hertz > 0.0 && context.seconds > 0.0;
        for at in 0..count {
            let (amplitude, phase) = self.frames.at(frame, at);
            self.levels[at] = match seam {
                Some((ahead, share)) => {
                    let (before, _) = self.frames.at(ahead, at);
                    before + (amplitude - before) * share
                }
                None => amplitude,
            };
            out.phase[at] = if !gliding {
                // A jump is never a note's first frame, which has no pass before it.
                if jumped {
                    self.phase_shifts[at] = (self.phase_shifts[at] + self.table_phases[at] - phase).rem_euclid(1.0);
                }
                self.table_phases[at] = phase;
                (phase + self.phase_shifts[at]).rem_euclid(1.0)
            } else if jumped && !self.fresh {
                self.table_phases[at] = phase;
                self.given_phases[at]
            } else if starting {
                self.table_phases[at] = phase;
                self.given_phases[at] = phase;
                self.offsets[at] = 0.0;
                phase
            } else {
                let moved = (phase - self.table_phases[at] + 0.5).rem_euclid(1.0) - 0.5;
                self.table_phases[at] = phase;
                self.offsets[at] = moved * scale / context.seconds;
                self.given_phases[at]
            };
        }
        // Timbre tracking: each partial as loud as where the balance is read, the lowest three
        // together as loud as where the scan is, so the note's lowest ring lasts as it did.
        if let Some((shape_frame, shape_seam, _)) = shape {
            let (mut now, mut then) = (0.0f32, 0.0f32);
            let lowest = (self.runs[0].1 as usize).min(count).min(WavetablePartials::TIMBRE_HELD);
            for at in 0..count {
                let (amplitude, _) = self.frames.at(shape_frame, at);
                let shaped = match shape_seam {
                    Some((ahead, share)) => {
                        let (before, _) = self.frames.at(ahead, at);
                        before + (amplitude - before) * share
                    }
                    None => amplitude,
                };
                self.shaped[at] = shaped;
                if at < lowest {
                    now += self.levels[at] * self.levels[at];
                    then += shaped * shaped;
                }
            }
            // A partial only dies sooner, never louder than the scan has it, where one the table
            // holds at its floor while the lowest fall on would be lifted.
            if then > 1e-24 {
                let gain = (now / then).sqrt();
                for at in 0..count {
                    self.levels[at] = (self.shaped[at] * gain).min(self.levels[at]);
                }
            }
        }
        self.fresh = !gliding;
        // How far the note is from the root, as a ratio, the share the formants keep.
        let shift = if self.root > 0.0 && formants > 0.0 && hertz > 0.0 {
            (hertz / self.root).powf(formants.min(1.0))
        } else {
            1.0
        };
        // The first run, the harmonics, read as an envelope and each harmonic's own place
        // beneath it.
        let first = if shift == 1.0 { 0 } else { (self.runs[0].1 as usize).min(count) };
        if first > 0 {
            self.envelope_of(first);
        }
        // The register: each harmonic turned as the same sort of instrument's is played so far
        // from where it was measured.
        let semitones = if self.root > 0.0 && hertz > 0.0 { 12.0 * (hertz / self.root).log2() } else { 0.0 };
        let register = &mut self.gains;
        let highest = self.ratios[..count].iter().copied().fold(0.0f32, f32::max).round().clamp(1.0, TABLE_HARMONICS as f32) as usize;
        for (at, gain) in register.iter_mut().enumerate().take(highest) {
            *gain = self.frames.register_gain(semitones, at);
        }
        let register = &self.gains;
        for at in 0..count {
            let ratio = self.ratios[at];
            let amplitude = if ratio <= 0.0 {
                0.0
            } else if shift == 1.0 {
                self.levels[at]
            } else if at < first {
                self.harmonic(ratio * shift, at, first)
            } else {
                self.kept(ratio * shift, at, count)
            };
            let place = ratio * played;
            out.frequency[at] = if gliding {
                let most = 0.05 * place.abs();
                place + self.offsets[at].clamp(-most, most)
            } else {
                place
            };
            // The register is by harmonic: a partial between two takes the nearest's.
            let harmonic = (ratio.round().max(1.0) as usize).min(TABLE_HARMONICS) - 1;
            out.amplitude[at] = amplitude * level * register[harmonic];
            out.pan[at] = 0.0;
            out.number[at] = (at + 1) as f32;
        }
        out.len = count;
        // Played lower with the formants kept, the harmonics reach only so far up the envelope
        // they were measured under: more carry on above them, as far as it goes.
        if shift < 1.0 && first >= 2 && played > 0.0 {
            self.carry_on(first, count, shift, played, level, gliding, crate::partials::FRAME as f32 / context.seconds.max(1e-9), out);
        }
    }

    fn note_on(&mut self, _: bool) {
        self.held = 0.0;
        self.shape_held = 0.0;
        self.fresh = true;
        self.last_pass = None;
        self.phase_shifts.fill(0.0);
    }
}

impl WavetableUnit {
    /// The envelope of the first `first` partials, the first run, in dB: each harmonic's level,
    /// or where it is quieter than both its neighbours, the line between them there. A dip of
    /// one harmonic is the source's own, as a clarinet's even harmonics or a pulse's missing
    /// ones are, and goes with the note; a broader shape, a body's or a voice's, stays put.
    fn envelope_of(&mut self, first: usize) {
        let top = self.levels[..first].iter().copied().fold(0.0f32, f32::max).max(1e-9);
        let floor = 20.0 * top.log10() - 120.0;
        for at in 0..first {
            self.decibels[at] = (20.0 * self.levels[at].max(1e-12).log10()).max(floor);
        }
        if first < 2 {
            self.envelope[0] = self.decibels[0];
            return;
        }
        self.envelope[0] = self.decibels[0];
        self.envelope[first - 1] = self.decibels[first - 1];
        for at in 1..first.saturating_sub(1) {
            let (r0, r, r1) = (self.ratios[at - 1], self.ratios[at], self.ratios[at + 1]);
            let w = if r1 > r0 { ((r - r0) / (r1 - r0)).clamp(0.0, 1.0) } else { 0.5 };
            let bridge = self.decibels[at - 1] + (self.decibels[at + 1] - self.decibels[at - 1]) * w;
            self.envelope[at] = self.decibels[at].max(bridge);
        }
    }

    /// The envelope at `source` times the root, in dB, in a line across the octaves between two
    /// harmonics: below the lowest, the lowest's; above the highest, nothing.
    fn envelope_at(&self, source: f32, first: usize) -> f32 {
        let ratios = &self.ratios[..first];
        let above = ratios.partition_point(|&r| r <= source);
        if above == 0 {
            return self.envelope[0];
        }
        if above == first {
            return if source <= ratios[first - 1] { self.envelope[first - 1] } else { f32::NEG_INFINITY };
        }
        let (r0, r1) = (ratios[above - 1], ratios[above]);
        let w = ((source / r0).ln() / (r1 / r0).ln()).clamp(0.0, 1.0);
        self.envelope[above - 1] + (self.envelope[above] - self.envelope[above - 1]) * w
    }

    /// Harmonic `at`'s level, its envelope's at `source` times the root and its own place beneath
    /// the envelope where it was.
    fn harmonic(&self, source: f32, at: usize, first: usize) -> f32 {
        let below = (self.decibels[at] - self.envelope[at]).max(-60.0);
        let made = 10f32.powf((self.envelope_at(source, first) + below) / 20.0);
        if made < 2e-9 { 0.0 } else { made }
    }

    /// Harmonics past the first run's last, at its spacing, while their place on the envelope is
    /// within it, they are below half the rate, and the list has room: each as far beneath the
    /// envelope as the top few harmonics were, gliding with the run.
    #[allow(clippy::too_many_arguments)]
    fn carry_on(
        &self,
        first: usize,
        count: usize,
        shift: f32,
        played: f32,
        level: f32,
        gliding: bool,
        rate: f32,
        out: &mut List,
    ) {
        let last = self.ratios[first - 1];
        let back = first.saturating_sub(5).min(first - 2);
        let spacing = (last - self.ratios[back]) / (first - 1 - back) as f32;
        if !(spacing > 0.0) {
            return;
        }
        let top = first.saturating_sub(8);
        let below = (top..first).map(|at| (self.decibels[at] - self.envelope[at]).max(-60.0)).sum::<f32>()
            / (first - top) as f32;
        // The run's glide, as a share of each partial's frequency, the louder weighed more.
        let glide = if gliding {
            let (mut sum, mut weight) = (0.0, 0.0);
            for at in 0..first {
                let place = self.ratios[at] * played;
                if place > 0.0 {
                    let w = self.levels[at];
                    sum += w * (self.offsets[at] / place).clamp(-0.05, 0.05);
                    weight += w;
                }
            }
            if weight > 0.0 { sum / weight } else { 0.0 }
        } else {
            0.0
        };
        let mut n = count;
        let mut ratio = last + spacing;
        while n < out.capacity() && ratio * shift <= last && ratio * played < 0.49 * rate {
            let made = 10f32.powf((self.envelope_at(ratio * shift, first) + below) / 20.0);
            out.frequency[n] = ratio * played * (1.0 + glide);
            out.amplitude[n] = if made < 2e-9 { 0.0 } else { made * level };
            out.pan[n] = 0.0;
            out.phase[n] = spread_phase(n);
            out.number[n] = (n + 1) as f32;
            n += 1;
            ratio += spacing;
        }
        out.len = n;
    }

    /// The level the table has at `source` times the root, among the run of partial `at`, of
    /// the first `count`.
    fn kept(&self, source: f32, at: usize, count: usize) -> f32 {
        let (start, end) = self.runs[at];
        let (start, end) = (start as usize, (end as usize).min(count));
        if end <= start {
            return 0.0;
        }
        let ratios = &self.ratios[start..end];
        // The first of the run above the source.
        let above = ratios.partition_point(|&r| r <= source);
        if above == 0 {
            // Below the first run, the harmonics, a body's lowest is as loud as its lowest
            // harmonic was. Below any other, what falls between harmonics, there was nothing:
            // it fades, 24 dB an octave, rather than every one of them playing the lowest's level.
            return if start == 0 { self.levels[start] } else { self.levels[start] * (source / ratios[0]).powi(4) };
        }
        if above == ratios.len() {
            return if source <= ratios[ratios.len() - 1] { self.levels[end - 1] } else { 0.0 };
        }
        let (j, r0, r1) = (start + above - 1, ratios[above - 1], ratios[above]);
        let w = ((source / r0).ln() / (r1 / r0).ln()).clamp(0.0, 1.0);
        let (a, b) = (self.levels[j].max(1e-9), self.levels[j + 1].max(1e-9));
        let made = a.powf(1.0 - w) * b.powf(w);
        if made < 2e-9 { 0.0 } else { made }
    }
}

/// A phase for an added harmonic, from its place: spread at random, the same every frame, so
/// the added harmonics neither line up into a click nor turn.
fn spread_phase(at: usize) -> f32 {
    let mut h = (at as u32).wrapping_add(1).wrapping_mul(0x9E37_79B9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 13;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Which body's modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeBody {
    Bar,
    Tine,
    Membrane,
    Plate,
    String,
    ClosedTube,
}

const BODIES: [ModeBody; 6] =
    [ModeBody::Bar, ModeBody::Tine, ModeBody::Membrane, ModeBody::Plate, ModeBody::String, ModeBody::ClosedTube];
const BODY_NAMES: &[&str] = &["bar", "tine", "membrane", "plate", "string", "closed tube"];

/// A body's modes, as partials.
#[derive(Clone, Debug, PartialEq)]
pub struct ModePartials {
    pub body: ModeBody,
    pub modes: usize,
    /// A plate's length over its width, from 1 to 16.
    pub aspect: f32,
    shapes: Arc<Modes>,
}

impl Default for ModePartials {
    fn default() -> Self {
        Self::new(ModeBody::Bar, 32, 1.5)
    }
}

impl ModePartials {
    pub const PITCH: usize = 0;
    pub const LEVEL: usize = 3;
    pub const STRIKE: usize = 4;
    pub const PICKUP: usize = 5;

    pub fn new(body: ModeBody, modes: usize, aspect: f32) -> Self {
        let made = match body {
            ModeBody::Bar => Body::Bar,
            ModeBody::Tine => Body::Tine,
            ModeBody::Membrane => Body::Membrane,
            ModeBody::Plate => Body::Plate { aspect },
            ModeBody::String => Body::String,
            ModeBody::ClosedTube => Body::ClosedTube,
        };
        let modes = modes.clamp(1, calmsynth_dsp::modal::MOST_MODES);
        Self { body, modes, aspect, shapes: Arc::new(Modes::new(made, modes)) }
    }
}

struct ModesUnit {
    shapes: Arc<Modes>,
    ratios: Box<[f32]>,
    modes: usize,
}

impl ModuleSpec for ModePartials {
    fn name(&self) -> &'static str {
        "modes"
    }

    fn short_name(&self) -> &'static str {
        "modes"
    }

    fn is_oscillator(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "body",
                value: SettingValue::Choice {
                    chosen: BODIES.iter().position(|&b| b == self.body).unwrap_or(0),
                    options: BODY_NAMES,
                },
            },
            Setting {
                category: "",
                name: "modes",
                value: SettingValue::Whole {
                    value: self.modes as i64,
                    least: 1,
                    most: calmsynth_dsp::modal::MOST_MODES as i64,
                },
            },
            Setting {
                category: "",
                name: "aspect",
                value: SettingValue::Number { value: f64::from(self.aspect), unit: "" },
            },
        ]
    }

    fn unused_settings(&self) -> Vec<&'static str> {
        if self.body == ModeBody::Plate { Vec::new() } else { vec!["aspect"] }
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let (mut body, mut modes, mut aspect) = (self.body, self.modes, self.aspect);
        match name {
            "body" => body = BODIES[change.choice(BODY_NAMES)?],
            "modes" => modes = change.whole(1, calmsynth_dsp::modal::MOST_MODES as i64)? as usize,
            "aspect" => match change.number()? {
                value if (1.0..=16.0).contains(&value) => aspect = value as f32,
                _ => return Err(EditError::OutOfRange),
            },
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(Self::new(body, modes, aspect)))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input { signal: Signal::Mono, ..Input::pitch("pitch", 0.0, 1.0) },
            crate::tuned::ratio(crate::Signal::Mono),
            crate::tuned::linear(crate::Signal::Mono, true),
            Input::parameter("level", 1.0, Combines::Multiplies).range(0.0, 2.0),
            Input::parameter("strike", 0.2, Combines::Adds).range(0.0, 1.0),
            Input::parameter("pickup", 0.7, Combines::Adds).range(0.0, 1.0),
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

    fn partial_unit(&self, _: &EngineConfig, _: usize) -> Option<Box<dyn Unit>> {
        let ratios = (0..self.modes).map(|k| self.shapes.ratio(k, 0.0) as f32).collect();
        Some(Box::new(ModesUnit { shapes: Arc::clone(&self.shapes), ratios, modes: self.modes }))
    }

    fn partial_unit_memory(&self, _: &EngineConfig, _: usize) -> usize {
        std::mem::size_of::<ModesUnit>() + self.modes * std::mem::size_of::<f32>()
    }
}

impl Unit for ModesUnit {
    fn frame(&mut self, context: &Context<'_>, out: &mut List) {
        let [hertz, level, strike, pickup] =
            [ModePartials::PITCH, ModePartials::LEVEL, ModePartials::STRIKE, ModePartials::PICKUP]
                .map(|at| context.values[at]);
        let count = self.modes.min(out.capacity());
        for at in 0..count {
            let moved = self.shapes.weight(at) * self.shapes.shape(at, strike) * self.shapes.shape(at, pickup);
            out.frequency[at] = self.ratios[at] * hertz;
            out.amplitude[at] = moved * level;
            out.pan[at] = 0.0;
            out.phase[at] = 0.0;
            out.number[at] = (at + 1) as f32;
        }
        out.len = count;
    }
}
