//! The shaper table: a wavetable read as waveshaping curves, its position moving through the
//! frames (Rory and Claude, 19 October 2026, after Kilohearts' Shaper Table). A frame's samples
//! are the curve's output at inputs from -1 to 1; past the ends the overflow holds, repeats, or
//! mirrors it; the smooth blends towards a blurred copy, for a gentler sound. The drive is gain
//! before the curve and the bias an offset added before it, which moves the input along the
//! curve, so that even harmonics come; the DC filter, on by default, takes out the offset that
//! leaves. The phase turns every frame round before it is read, as a setting, since a turned
//! curve is made afresh. Antialiased by the antiderivative, and oversampled as the distortion
//! is. The arithmetic is dsp/src/shaper_table.rs.
//!
//! The curves are made when the table or the phase is set, held by the spec and shared by
//! every voice, as they are a table's worth of samples and sums.
//!
//! A new one plays a table of sixteen frames: a straight line, so the sound as it is; soft
//! clipping, tanh, harder and harder; hard clipping; and folding ([`default_table`]). The
//! wavetable editor reads its frames as curves (`TableReads::Curve`).
//!
//! Tested in testing/tests/shaper_table.rs: the first frame is the sound, half a sample late and
//! a little dulled; a curve's harmonics; the overflow; the bias's even harmonics and the DC
//! filter; the editor's readings. The curves in dsp/src/shaper_table.rs.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::oversample::{Factor, Oversampler};
use calmsynth_dsp::shaper_table::{Antialiased, Curves, Overflow};
use calmsynth_dsp::wavetable::{FRAME, Wavetable};

use super::FACTORS;
use crate::document::EditError;
use crate::minimixer::{Reckoned, static_makeup};
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::modules::mixing::mixed;
use crate::settings::{Setting, SettingChange, SettingValue, TableReads, options};

const OVERFLOWS: [Overflow; 3] = [Overflow::Repeat, Overflow::Hold, Overflow::Mirror];

/// The DC filter's corner, in hertz.
const DC_CORNER: f64 = 10.0;

/// The shaper table.
#[derive(Clone, Debug)]
pub struct ShaperTable {
    pub table: Arc<Wavetable>,
    pub table_name: String,
    /// Of a cycle, from 0 to 1.
    pub phase: f32,
    pub overflow: Overflow,
    pub oversampling: Factor,
    pub dc_filter: bool,
    pub position: f32,
    /// dB.
    pub drive: f32,
    pub bias: f32,
    pub smooth: f32,
    pub mix: f32,
    curves: Arc<Curves>,
}

impl Default for ShaperTable {
    fn default() -> Self {
        Self::new(default_table(), "drive".into())
    }
}

impl ShaperTable {
    pub const AUDIO: usize = 0;
    pub const POSITION: usize = 1;
    pub const DRIVE: usize = 2;
    pub const BIAS: usize = 3;
    pub const SMOOTH: usize = 4;
    pub const MIX: usize = 5;
    /// How many inputs of its own it has: the minimixer's input gain is the next, where it hears it.
    const OWN: usize = 6;

    /// A shaper table playing `table`, called `name`, as a new one is set otherwise.
    pub fn new(table: Arc<Wavetable>, name: String) -> Self {
        let curves = Arc::new(Curves::new(&table, 0.0));
        Self {
            table,
            table_name: name,
            phase: 0.0,
            overflow: Overflow::Hold,
            oversampling: Factor::Four,
            dc_filter: true,
            position: 0.0,
            drive: 0.0,
            bias: 0.0,
            smooth: 0.0,
            mix: 1.0,
            curves,
        }
    }
}

/// The table a new shaper table plays: sixteen curves of the input u from -1 to 1. Frame 1 is u
/// itself; 2 to 6 tanh(k u) / tanh(k), k from 1 to 6; 7 to 11 u held at 1 after k u, k from 1.25
/// to 3.2; 12 to 16 sin(pi k u / 2), k from 1 to 4, folding back past the top.
pub fn default_table() -> Arc<Wavetable> {
    static TABLE: OnceLock<Arc<Wavetable>> = OnceLock::new();
    Arc::clone(TABLE.get_or_init(|| {
        let curve = |frame: usize, u: f32| match frame {
            0 => u,
            1..=5 => {
                let k = [1.0f32, 2.0, 3.0, 4.5, 6.0][frame - 1];
                (k * u).tanh() / k.tanh()
            }
            6..=10 => (u * [1.25f32, 1.6, 2.0, 2.5, 3.2][frame - 6]).clamp(-1.0, 1.0),
            _ => (std::f32::consts::FRAC_PI_2 * [1.0f32, 1.5, 2.0, 3.0, 4.0][frame - 11] * u).sin(),
        };
        let frames: Vec<Vec<f32>> = (0..16)
            .map(|frame| (0..FRAME).map(|j| curve(frame, -1.0 + 2.0 * j as f32 / FRAME as f32)).collect())
            .collect();
        Arc::new(Wavetable::from_frames(&frames))
    }))
}

impl ModuleSpec for ShaperTable {
    fn name(&self) -> &'static str {
        "distortion/shaper table"
    }

    fn tables(&self) -> Vec<(&'static str, Arc<Wavetable>)> {
        vec![("table", Arc::clone(&self.table))]
    }

    fn table_reads(&self) -> TableReads {
        TableReads::Curve
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting { category: "", name: "table", value: SettingValue::Table { name: self.table_name.clone() } },
            Setting {
                category: "",
                name: "overflow",
                value: SettingValue::Choice {
                    chosen: OVERFLOWS.iter().position(|&o| o == self.overflow).unwrap_or(1),
                    options: options::OVERFLOWS,
                },
            },
            Setting {
                category: "",
                name: "phase",
                value: SettingValue::Number { value: f64::from(self.phase), unit: "cycles" },
            },
            Setting { category: "", name: "DC filter", value: SettingValue::Switch(self.dc_filter) },
            Setting {
                category: "",
                name: "oversampling",
                value: SettingValue::Choice {
                    chosen: FACTORS.iter().position(|&f| f == self.oversampling).unwrap_or(0),
                    options: options::OVERSAMPLING,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = self.clone();
        match name {
            "table" => match change {
                SettingChange::Table(table, name) => {
                    changed.table = Arc::clone(table);
                    changed.table_name = name.clone();
                    changed.curves = Arc::new(Curves::new(table, self.phase));
                }
                _ => return Err(EditError::WrongKindOfValue),
            },
            "overflow" => changed.overflow = OVERFLOWS[change.choice(options::OVERFLOWS)?],
            "phase" => {
                let phase = change.number()?;
                if !(0.0..=1.0).contains(&phase) {
                    return Err(EditError::OutOfRange);
                }
                changed.phase = phase as f32;
                changed.curves = Arc::new(Curves::new(&self.table, changed.phase));
            }
            "DC filter" => changed.dc_filter = change.switch()?,
            "oversampling" => changed.oversampling = FACTORS[change.choice(options::OVERSAMPLING)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("position", self.position, Combines::Adds).range(0.0, 1.0).nudged_by(0.05),
            Input::decibels("drive", self.drive).range(-24.0, 36.0).random(0.0, 18.0),
            Input::stereo_parameter("bias", self.bias, Combines::Adds)
                .range(-1.0, 1.0)
                .nudged_by(0.05)
                .random(-0.3, 0.3),
            Input::parameter("smooth", self.smooth, Combines::Adds).range(0.0, 1.0).nudged_by(0.05),
            Input::parameter("mix", self.mix, Combines::Adds),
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
        Each::<ShaperTableVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let rate = config.sample_rate * config.beyond(self.oversampling).times() as f64;
        Each::build(numbering.count, || ShaperTableVoice {
            curves: Arc::clone(&self.curves),
            overflow: self.overflow,
            factor: config.beyond(self.oversampling),
            dc: self.dc_filter.then_some(1.0 - (std::f64::consts::TAU * DC_CORNER / rate) as f32),
            shapers: [Antialiased::new(); 2],
            blockers: [[0.0; 2]; 2],
            oversamplers: [Oversampler::new(); 2],
            reckoned: Reckoned::new(config.sample_rate),
        })
    }
}

struct ShaperTableVoice {
    curves: Arc<Curves>,
    overflow: Overflow,
    factor: Factor,
    /// The DC filter's pole, where it is on.
    dc: Option<f32>,
    shapers: [Antialiased; 2],
    /// Each side's DC filter: the sample in and out before.
    blockers: [[f32; 2]; 2],
    oversamplers: [Oversampler; 2],
    reckoned: Reckoned,
}

impl Voice for ShaperTableVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(ShaperTable::AUDIO);
        let position = inputs.stereo(ShaperTable::POSITION);
        let bias = inputs.stereo(ShaperTable::BIAS);
        let [drive, smooth, mix] = [ShaperTable::DRIVE, ShaperTable::SMOOTH, ShaperTable::MIX].map(|p| inputs.mono(p));
        let heard = outputs.stereo(0);
        let (curves, overflow, dc) = (&*self.curves, self.overflow, self.dc);
        for (c, heard) in heard.into_iter().enumerate() {
            let shaper = &mut self.shapers[c];
            let blocker = &mut self.blockers[c];
            let oversampler = &mut self.oversamplers[c];
            for (at, out) in heard.iter_mut().enumerate() {
                let weights = curves.weights(position[c][at], smooth[at]);
                let (gain, offset, mix) = (drive[at], bias[c][at], mix[at]);
                *out = oversampler.run(self.factor, sound[c][at], |x| {
                    let mut y = shaper.next(curves, &weights, x * gain + offset, overflow);
                    if let Some(pole) = dc {
                        // y - x before + pole y before: a zero at nothing and a pole just inside.
                        let [before_in, before_out] = *blocker;
                        let blocked = y - before_in + pole * before_out;
                        *blocker = [y, blocked];
                        y = blocked;
                    }
                    mixed(x, y, mix)
                });
            }
        }
        // Static auto gain's makeup, where the minimixer asks: the reference sine through each
        // side's plain curve at the drive, its offset taken out whether or not the DC filter is.
        if let Some(gain) = Reckoned::input_gain(&inputs, &outputs, ShaperTable::OWN) {
            for (at, made) in outputs.mono(1).iter_mut().enumerate() {
                let (drive, smooth, mix) = (drive[at], smooth[at], mix[at]);
                let sides = [position[0][at], position[1][at], bias[0][at], bias[1][at]];
                *made = self.reckoned.next(
                    [gain[at], drive],
                    [sides[0], sides[1], sides[2], sides[3], smooth, mix],
                    || {
                        let weights = [0, 1].map(|c| curves.weights(sides[c], smooth));
                        static_makeup(gain[at], |y| {
                            [0, 1].map(|c| {
                                let shaped =
                                    curves.level(&weights[c], y * f64::from(drive) + f64::from(sides[2 + c]), overflow);
                                f64::from(mixed(y as f32, shaped as f32, mix))
                            })
                        })
                    },
                );
            }
        }
    }

    /// A voice let go, or heard again after standing still, forgets what it holds.
    fn ended(&mut self) {
        self.shapers = [Antialiased::new(); 2];
        self.blockers = [[0.0; 2]; 2];
        self.oversamplers = [Oversampler::new(); 2];
        self.reckoned.reset();
    }
}
