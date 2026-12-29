//! The filter table: a wavetable read as a filter, its position moving through the frames
//! (Rory and Claude, 19 October 2026, after Kilohearts' Filter Table). A frame's harmonics are
//! a response, harmonic h the gain at h * cutoff / the cutoff harmonic, amplitude 1 being 0 dB;
//! the resonance scales the response's dB; the phase mode says how it becomes an impulse response,
//! minimum (no latency), linear or the frame's own (half the kernel late, made up by the host),
//! or raw, the frame's wave itself. The arithmetic is dsp/src/filter_table.rs.
//!
//! With its scan above 0 seconds, the position moves on by itself from where the input puts it,
//! first frame to last in that many seconds from the note's start, and holds at the last: the
//! key let go or not, as a recording's shape moves on however soon it is let go. Imitate puts a
//! recording's spectrum through time in a table so, for a synthesizer to sound through
//! (cli/src/imitate.rs).
//!
//! The cutoff harmonic is an input, 24 by default as Kilohearts have it: moved, it stretches or
//! squeezes the whole response about the cutoff, which no other filter does. The cutoff follows
//! the keyboard by its key tracking as the core filter's does. With auto gain on, the chain is
//! kept as loud as the sound it is given, as the superfilter's is; off by default, as darkening
//! is what a low pass is for.
//!
//! Its voiced output gives the voicing of the frames at its left side's position, which an import
//! of a recording keeps in each frame's DC (docs/files/wavetables.md, section 4.3), for a
//! crossfade from noise to a pitched carrier; 0 for a table drawn.
//!
//! A new one plays a table of sixteen frames: a 24 dB low pass from no resonance to a peak, a
//! band pass from narrow to wide, and a high pass from a peak to none ([`default_table`]). The
//! wavetable editor reads its frames as responses (`TableReads::Response`).
//!
//! The kernel is made afresh whenever its position, cutoff, cutoff harmonic, or resonance has
//! moved, between blocks of the convolution and only once the last has faded in, so at most
//! every 256 samples; the two sides share one unless their positions differ.
//!
//! Tested in testing/tests/filter_table.rs: a sine through the default low pass at, under, and
//! over its cutoff; the latency of each phase; raw's cycle; auto gain; the editor's readings. The
//! kernels and the convolution in dsp/src/filter_table.rs.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::filter_table::{Asked, Convolver, Designer, KERNEL, Phase, Responses};
use calmsynth_dsp::line::Line;
use calmsynth_dsp::superfilter::Makeup;
use calmsynth_dsp::wavetable::Wavetable;

use super::{tracked, tracking_setting};
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::mixing::mixed;
use crate::settings::{Setting, SettingChange, SettingValue, TableReads, options};

const PHASES: [Phase; 4] = [Phase::Minimum, Phase::Linear, Phase::Original, Phase::Raw];

/// The filter table.
#[derive(Clone, Debug)]
pub struct FilterTable {
    pub table: Arc<Wavetable>,
    pub table_name: String,
    pub phase: Phase,
    /// How far the cutoff follows the keyboard, (note / 440) ^ tracking.
    pub tracking: f64,
    pub auto_gain: bool,
    pub position: f32,
    pub cutoff: f32,
    /// The harmonic at the cutoff.
    pub reference: f32,
    pub resonance: f32,
    pub mix: f32,
    /// Seconds to move from the first frame to the last by itself; 0 for not at all.
    pub scan: f32,
    /// The table's frames as responses, made when it is set and shared by every voice.
    responses: Arc<Responses>,
}

impl Default for FilterTable {
    fn default() -> Self {
        Self::new(default_table(), "sweep".into())
    }
}

impl FilterTable {
    /// A filter table playing `table`, called `name`, as a new one is set otherwise.
    pub fn new(table: Arc<Wavetable>, name: String) -> Self {
        Self {
            responses: Arc::new(Responses::new(&table)),
            table,
            table_name: name,
            phase: Phase::Minimum,
            tracking: 0.0,
            auto_gain: false,
            position: 0.0,
            cutoff: 1000.0,
            reference: 24.0,
            resonance: 1.0,
            mix: 1.0,
            scan: 0.0,
        }
    }

    pub const AUDIO: usize = 0;
    pub const POSITION: usize = 1;
    pub const CUTOFF: usize = 2;
    pub const REFERENCE: usize = 3;
    pub const RESONANCE: usize = 4;
    pub const MIX: usize = 5;
    pub const SCAN: usize = 6;
    /// The voiced output.
    pub const VOICED: usize = 1;
}

/// The table a new filter table plays: sixteen frames, r the frequency over the cutoff. Frames
/// 1 to 6 a 24 dB low pass, two 2-pole ones in a row, its Q from 0.71 to 2.5, a peak of Q^2,
/// +16 dB at the most; 7 to 11 a band pass likewise, from Q 4 to 1, its peak 0 dB; 12 to 16 a
/// high pass, from Q 2.5 to 0.71.
///
/// ```text
/// D = (1 - r^2)^2 + (r / Q)^2
/// low pass 1 / D,   band pass (r / Q)^2 / D,   high pass r^4 / D
/// ```
pub fn default_table() -> Arc<Wavetable> {
    static TABLE: OnceLock<Arc<Wavetable>> = OnceLock::new();
    Arc::clone(TABLE.get_or_init(|| {
        let between = |from: f32, to: f32, t: f32| from * (to / from).powf(t);
        Arc::new(Wavetable::from_harmonics(16, |frame, harmonic| {
            let r = harmonic as f32 / 24.0;
            let (top, q) = match frame {
                0..=5 => (1.0, between(0.707, 2.5, frame as f32 / 5.0)),
                6..=10 => (0.0, between(4.0, 1.0, (frame - 6) as f32 / 4.0)),
                _ => (2.0, between(2.5, 0.707, (frame - 11) as f32 / 4.0)),
            };
            let d = (1.0 - r * r).powi(2) + (r / q).powi(2);
            match top as u8 {
                1 => 1.0 / d,
                0 => (r / q).powi(2) / d,
                _ => r.powi(4) / d,
            }
        }))
    }))
}

impl ModuleSpec for FilterTable {
    fn name(&self) -> &'static str {
        "filter table"
    }

    fn tables(&self) -> Vec<(&'static str, Arc<Wavetable>)> {
        vec![("table", Arc::clone(&self.table))]
    }

    fn table_reads(&self) -> TableReads {
        TableReads::Response
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "table", value: SettingValue::Table { name: self.table_name.clone() } },
            Setting {
                category: "",
                name: "phase mode",
                value: SettingValue::Choice {
                    chosen: PHASES.iter().position(|&p| p == self.phase).unwrap_or(0),
                    options: options::FILTER_TABLE_PHASES,
                },
            },
            tracking_setting(self.tracking),
            Setting { category: "", name: "auto gain", value: SettingValue::Switch(self.auto_gain) },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "table" => match change {
                SettingChange::Table(table, name) => {
                    changed.table = Arc::clone(table);
                    changed.table_name = name.clone();
                    changed.responses = Arc::new(Responses::new(table));
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "phase mode" => changed.phase = PHASES[change.choice(options::FILTER_TABLE_PHASES)?],
            "key tracking" => changed.tracking = change.number()?,
            "auto gain" => changed.auto_gain = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("position", self.position, Combines::Adds).range(0.0, 1.0).nudged_by(0.05),
            Input::parameter("cutoff", self.cutoff, Combines::Adds).unit("Hz").depth(0.0, 1000.0).nudged_by(50.0),
            // Held from 1 to 1024.
            Input::parameter("cutoff harmonic", self.reference, Combines::Adds)
                .range(1.0, 128.0)
                .depth(0.0, 8.0)
                .nudged_by(1.0)
                .random(12.0, 48.0),
            // Held from -4 to 4.
            Input::parameter("resonance", self.resonance, Combines::Adds)
                .range(-1.0, 2.0)
                .depth(0.0, 0.5)
                .nudged_by(0.1)
                .random(0.5, 2.0),
            Input::parameter("mix", self.mix, Combines::Adds),
            Input::parameter("scan", self.scan, Combines::Adds).unit("s").range(0.0, 60.0).nudged_by(0.1),
        ]
    }

    fn outputs(&self) -> Vec<Output> {
        vec![Output::audio("audio"), Output::mono("voiced", 0.0, 1.0)]
    }

    fn voicing(&self) -> Voicing {
        Voicing::Follow
    }

    fn latency(&self, _: &EngineConfig) -> usize {
        self.phase.latency()
    }

    fn memory(&self, _: &EngineConfig, voices: usize) -> usize {
        let late = self.phase.latency();
        let each = Designer::memory()
            + Convolver::memory()
            + 2 * KERNEL * size_of::<f32>()
            + 2 * (size_of::<Line>() + Line::storage_len(late) * size_of::<f32>());
        Each::<FilterTableVoice>::memory(voices) + voices * each
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let late = self.phase.latency();
        let period = (1.0 / config.sample_rate) as f32;
        Each::build(numbering.count, || FilterTableVoice {
            table: Arc::clone(&self.table),
            responses: Arc::clone(&self.responses),
            phase: self.phase,
            tracking: self.tracking,
            rate: config.sample_rate as f32,
            designer: Designer::new(),
            convolver: Convolver::new(),
            kernels: [vec![0.0; KERNEL].into_boxed_slice(), vec![0.0; KERNEL].into_boxed_slice()],
            dry: [Line::new(late), Line::new(late)].into(),
            late,
            designed: None,
            makeup: self.auto_gain.then(|| Makeup::new(period)),
            period,
            held: 0.0,
        })
    }
}

struct FilterTableVoice {
    table: Arc<Wavetable>,
    responses: Arc<Responses>,
    phase: Phase,
    tracking: f64,
    rate: f32,
    designer: Designer,
    convolver: Convolver,
    kernels: [Box<[f32]>; 2],
    /// The sound held back as long as the filtered sound is late, a side each.
    dry: Box<[Line]>,
    late: usize,
    /// What the kernels were made for, a side each; none before the first.
    designed: Option<[[u32; 4]; 2]>,
    makeup: Option<Makeup>,
    period: f32,
    /// Seconds since the note began, for the scan.
    held: f32,
}

impl Voice for FilterTableVoice {
    fn note_on(&mut self, _: bool) {
        self.held = 0.0;
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let span = inputs.span();
        let sound = inputs.stereo(FilterTable::AUDIO);
        let position = inputs.stereo(FilterTable::POSITION);
        let [cutoff, reference, resonance, mix, scan] =
            [FilterTable::CUTOFF, FilterTable::REFERENCE, FilterTable::RESONANCE, FilterTable::MIX, FilterTable::SCAN]
                .map(|port| inputs.mono(port));
        // Where the scan has moved the position to by the span's start, the same for both sides.
        let moved = |at: usize, held: f32| if scan[at] > 0.0 { held / scan[at] } else { 0.0 };
        let scale = tracked(note, self.tracking);
        // How voiced the frames are where the left side's position is, for a carrier to follow.
        if outputs.heard(FilterTable::VOICED) {
            for (out, &at) in outputs.mono(FilterTable::VOICED).iter_mut().zip(position[0]) {
                *out = self.responses.voiced_at(at);
            }
        }
        let [left, right] = outputs.stereo(0);
        for at in 0..span {
            let ahead = moved(at, self.held);
            self.held += self.period;
            if self.convolver.ready() {
                let asked = [0, 1].map(|c| Asked {
                    position: (position[c][at] + ahead).min(1.0),
                    cutoff: cutoff[at] * scale,
                    reference: reference[at],
                    resonance: resonance[at],
                });
                let bits = asked.map(|a| a.bits());
                if self.designed != Some(bits) {
                    let [first, second] = &mut self.kernels;
                    self.designer.design(&self.table, &self.responses, asked[0], self.phase, self.rate, first);
                    if bits[1] == bits[0] {
                        second.copy_from_slice(first);
                    } else {
                        self.designer.design(&self.table, &self.responses, asked[1], self.phase, self.rate, second);
                    }
                    self.convolver.take(first, second, self.designed.is_none());
                    self.designed = Some(bits);
                }
            }
            let x = [sound[0][at], sound[1][at]];
            let mut wet = self.convolver.next(x);
            let dry = [0, 1].map(|c| {
                self.dry[c].push(x[c]);
                self.dry[c].at(self.late)
            });
            if let Some(makeup) = &mut self.makeup {
                let gain = makeup.next(dry, wet);
                wet = wet.map(|w| w * gain);
            }
            left[at] = mixed(dry[0], wet[0], mix[at]);
            right[at] = mixed(dry[1], wet[1], mix[at]);
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.convolver.clear();
        for line in self.dry.iter_mut() {
            line.clear();
        }
        if self.makeup.is_some() {
            self.makeup = Some(Makeup::new(self.period));
        }
    }
}
