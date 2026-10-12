//! Filters, each a module of its own (Rory, 29 September 2026). The core filter is the
//! state-variable filter in Andrew Simper's form, dsp/src/svf.rs, with its five responses; the
//! ladder is four one-poles in a saturated loop, dsp/src/ladder.rs. The disperser is a chain of
//! the state-variable filter's allpasses.

use std::sync::Arc;

use calmsynth_dsp::ladder::{Ladder as LadderStages, LadderResponse};
use calmsynth_dsp::crossover::warped;
use calmsynth_dsp::svf::{Coefficients, Response, Svf};
use calmsynth_dsp::chamberlin::{Chamberlin, ChamberlinResponse, DistortedComb, DistortedCombForm, DistortedCombSettings, LoopedLowPass, Ringing, Scream, ScreamSettings, soft_clip};
use calmsynth_dsp::saturating_ladder::SaturatingLadder;
use calmsynth_dsp::digital_ladder::{DigitalLadder, DigitalLadderResponse};
use calmsynth_dsp::feedback_comb::CombLoop;
use calmsynth_dsp::formant::{Formant as Vowels, FormantSettings, FormantTable};
use calmsynth_dsp::stage_phaser::{StagePhaser, StagePhaserSettings};

use crate::document::EditError;
use crate::module::{
    CHUNK,
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice,
    VoiceInputs, VoiceOutputs, Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue, options};

const RESPONSES: [Response; 7] = [
    Response::LowPass,
    Response::BandPass,
    Response::HighPass,
    Response::Notch,
    Response::Peak,
    Response::LowPass6,
    Response::HighPass6,
];

/// The core filter: low pass, band pass, high pass, notch, or peak, two poles, 12 dB an octave.
/// Its cutoff is in hertz and what is connected to it adds (Rory, 29 September 2026), a new
/// modulation reaching 1000 Hz above; its Q is 1 over its damping, 0.7071 the flattest low pass
/// that does not rise before it falls, and higher ringing more, from 0.1 to a million, where it is
/// all but lossless and rings until the note ends. With key tracking,
/// the cutoff is where it is for the A at 440 Hz, and moves with the note by that share of the
/// note's distance from it: at 1, an octave up doubles it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Filter {
    pub response: Response,
    /// Where the cutoff rests, in hertz.
    pub cutoff: f32,
    /// Where the Q rests.
    pub q: f32,
    /// How far the cutoff follows the keyboard, from 0 to 1.
    pub tracking: f64,
}

impl Filter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;

    /// A low pass at `cutoff` hertz, as flat as it can be, following nothing.
    pub fn low_pass(cutoff: f32) -> Self {
        Self {
            response: Response::LowPass,
            cutoff,
            q: std::f32::consts::FRAC_1_SQRT_2,
            tracking: 0.0,
        }
    }
}

struct FilterVoice {
    response: Response,
    tracking: f64,
    period: f32,
    channels: [Svf; 2],
}

impl ModuleSpec for Filter {
    fn name(&self) -> &'static str {
        "filter"
    }

    fn short_name(&self) -> &'static str {
        "filter"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: RESPONSES
                        .iter()
                        .position(|&r| r == self.response)
                        .unwrap_or(0),
                    options: options::RESPONSES,
                },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.response = RESPONSES[change.choice(options::RESPONSES)?],
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("Q", self.q, Combines::Adds)
                .range(0.0, 30.0)
                .used(!matches!(self.response, Response::LowPass6 | Response::HighPass6)),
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
        Each::<FilterVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || FilterVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [Svf::new(); 2],
        })
    }
}

impl Voice for FilterVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [Svf::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(Filter::AUDIO);
        let cutoff = inputs.stereo(Filter::CUTOFF);
        let q = inputs.mono(Filter::Q);
        let scale = if self.tracking == 0.0 {
            1.0
        } else {
            (note.frequency / 440.0).powf(self.tracking) as f32
        };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(
                self.response,
                audio[channel],
                cutoff[channel],
                scale,
                q,
                self.period,
                made,
            );
        }
    }
}

const CHAMBERLIN_RESPONSES: [ChamberlinResponse; 17] = [
    ChamberlinResponse::LowPass,
    ChamberlinResponse::BandPass,
    ChamberlinResponse::HighPass,
    ChamberlinResponse::Notch,
    ChamberlinResponse::Peak,
    ChamberlinResponse::LowPass6,
    ChamberlinResponse::HighPass6,
    ChamberlinResponse::LowBandHigh,
    ChamberlinResponse::LowPeakHigh,
    ChamberlinResponse::LowNotchHigh,
    ChamberlinResponse::BandPeakNotch,
    ChamberlinResponse::AddBass,
    ChamberlinResponse::LowShelf,
    ChamberlinResponse::Bell,
    ChamberlinResponse::HighShelf,
    ChamberlinResponse::LowShelf6,
    ChamberlinResponse::HighShelf6,
];

/// Chamberlin's state-variable filter, as Serum runs its own (dsp/src/chamberlin.rs): the sound
/// times its drive through a cubic soft clip, times its level, into the filter at four steps a
/// sample, the band's integrator saturating. Its cutoff and key tracking are the core filter's;
/// its Q is one over the damping, held half or more from nothing either way, negative for a
/// filter that rings up of itself and is held by its saturation, and 0 for no damping at all. Its
/// band and peak are not brought to 0 dB: at the centre they are the input times the Q.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChamberlinFilter {
    pub response: ChamberlinResponse,
    pub cutoff: f32,
    pub q: f32,
    pub tracking: f64,
}

impl ChamberlinFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const DRIVE: usize = 3;
    pub const LEVEL: usize = 4;
    pub const MORPH: usize = 5;
    pub const AMOUNT: usize = 6;

    /// A low pass at `cutoff` hertz, as flat as it can be, following nothing.
    pub fn low_pass(cutoff: f32) -> Self {
        Self {
            response: ChamberlinResponse::LowPass,
            cutoff,
            q: std::f32::consts::FRAC_1_SQRT_2,
            tracking: 0.0,
        }
    }
}

struct ChamberlinVoice {
    response: ChamberlinResponse,
    tracking: f64,
    period: f32,
    channels: [Chamberlin; 2],
}

impl ModuleSpec for ChamberlinFilter {
    fn name(&self) -> &'static str {
        "Chamberlin filter"
    }

    fn short_name(&self) -> &'static str {
        "chamberlin"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: CHAMBERLIN_RESPONSES
                        .iter()
                        .position(|&r| r == self.response)
                        .unwrap_or(0),
                    options: options::CHAMBERLIN_RESPONSES,
                },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.response = CHAMBERLIN_RESPONSES[change.choice(options::CHAMBERLIN_RESPONSES)?],
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0).used(!self.response.one_pole()),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::decibels("level", 0.0).range(-24.0, 24.0),
            Input::parameter("morph", 0.0, Combines::Adds)
                .range(0.0, 1.0)
                .used(self.response.blend() || self.response == ChamberlinResponse::AddBass),
            Input::parameter("amount", 0.0, Combines::Adds).range(-1.0, 8.0).used(self.response.shelf()),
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
        Each::<ChamberlinVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ChamberlinVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [Chamberlin::new(); 2],
        })
    }
}

impl Voice for ChamberlinVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [Chamberlin::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(ChamberlinFilter::AUDIO);
        let cutoff = inputs.stereo(ChamberlinFilter::CUTOFF);
        let q = inputs.mono(ChamberlinFilter::Q);
        let drive = inputs.mono(ChamberlinFilter::DRIVE);
        let level = inputs.mono(ChamberlinFilter::LEVEL);
        let morph = inputs.mono(ChamberlinFilter::MORPH);
        let amount = inputs.mono(ChamberlinFilter::AMOUNT);
        let scale = if self.tracking == 0.0 {
            1.0
        } else {
            (note.frequency / 440.0).powf(self.tracking) as f32
        };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(
                self.response,
                audio[channel],
                cutoff[channel],
                scale,
                q,
                drive,
                level,
                morph,
                amount,
                self.period,
                made,
            );
        }
    }
}

const VOWEL_TABLES: [FormantTable; 3] = [FormantTable::Sung, FormantTable::Spoken, FormantTable::Shifted];

/// Serum's formant filters (dsp/src/formant.rs): band passes at a vowel's formants, the vowel
/// chosen by the frequency's note and a second axis by the voice, summed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VowelFilter {
    pub frequency: f32,
    pub voice: f32,
    pub resonance: f32,
    pub dry: f32,
    pub wet: f32,
    pub table: FormantTable,
}

impl Default for VowelFilter {
    fn default() -> Self {
        Self { frequency: 1_000.0, voice: 0.5, resonance: 0.5, dry: 0.0, wet: 1.0, table: FormantTable::Sung }
    }
}

impl VowelFilter {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const VOICE: usize = 2;
    pub const RESONANCE: usize = 3;
    pub const GAIN: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct VowelVoice {
    table: FormantTable,
    rate: f32,
    channels: [Vowels; 2],
}

impl ModuleSpec for VowelFilter {
    fn name(&self) -> &'static str {
        "vowel filter"
    }

    fn short_name(&self) -> &'static str {
        "vowel"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "table",
            value: SettingValue::Choice {
                chosen: VOWEL_TABLES.iter().position(|&k| k == self.table).unwrap_or(0),
                options: options::VOWEL_TABLES,
            },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "table" => changed.table = VOWEL_TABLES[change.choice(options::VOWEL_TABLES)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(8.0, 22_000.0),
            Input::parameter("voice", self.voice, Combines::Adds).range(0.0, 1.0),
            Input::parameter("resonance", self.resonance, Combines::Adds).range(0.0, 1.0),
            Input::decibels("gain", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<VowelVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || VowelVoice { table: self.table, rate: config.sample_rate as f32, channels: [Vowels::new(); 2] })
    }
}

impl Voice for VowelVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [Vowels::new(); 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(VowelFilter::AUDIO);
        let [frequency, voice, resonance, gain, dry, wet] = [
            VowelFilter::FREQUENCY,
            VowelFilter::VOICE,
            VowelFilter::RESONANCE,
            VowelFilter::GAIN,
            VowelFilter::DRY,
            VowelFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = FormantSettings { frequency: frequency[at], voice: voice[at], resonance: resonance[at], gain: gain[at], dry: dry[at], wet: wet[at] };
                out[at] = self.channels[c].next(sound[c][at], &s, self.table, self.rate);
            }
        }
    }
}

const PHASER_FILTERS: [CombLoop; 4] = [CombLoop::Plain, CombLoop::LowPass, CombLoop::HighPass, CombLoop::Both];

/// Serum's filter phasers (dsp/src/stage_phaser.rs): the sound through Serum's soft clip and a
/// filter, plus the last stage fed back, through 2 to 8 allpasses on one coefficient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StagePhaserFilter {
    pub frequency: f32,
    pub feedback: f32,
    pub filter: f32,
    pub dry: f32,
    pub wet: f32,
    pub stages: usize,
    pub kind: CombLoop,
}

impl Default for StagePhaserFilter {
    fn default() -> Self {
        Self { frequency: 1_000.0, feedback: 0.5, filter: 0.0, dry: 0.5, wet: 0.5, stages: 4, kind: CombLoop::Plain }
    }
}

impl StagePhaserFilter {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const FILTER: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct StagePhaserVoice {
    stages: usize,
    kind: CombLoop,
    rate: f32,
    channels: [StagePhaser; 2],
}

impl ModuleSpec for StagePhaserFilter {
    fn name(&self) -> &'static str {
        "stage phaser"
    }

    fn short_name(&self) -> &'static str {
        "stages"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "stages",
                value: SettingValue::Choice { chosen: (self.stages / 2).clamp(1, 4) - 1, options: options::PHASER_STAGES },
            },
            Setting {
                category: "",
                name: "input filter",
                value: SettingValue::Choice {
                    chosen: PHASER_FILTERS.iter().position(|&k| k == self.kind).unwrap_or(0),
                    options: options::COMB_LOOP_FILTERS,
                },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "stages" => changed.stages = 2 * (change.choice(options::PHASER_STAGES)? + 1),
            "input filter" => changed.kind = PHASER_FILTERS[change.choice(options::COMB_LOOP_FILTERS)?],
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("filter", self.filter, Combines::Adds)
                .unit("octaves")
                .range(-12.0, 12.0)
                .nudged_by(0.5)
                .used(self.kind != CombLoop::Plain),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", self.dry, Combines::Adds),
            Input::parameter("wet", self.wet, Combines::Adds),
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
        Each::<StagePhaserVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || StagePhaserVoice {
            stages: self.stages,
            kind: self.kind,
            rate: config.sample_rate as f32,
            channels: [StagePhaser::new(); 2],
        })
    }
}

impl Voice for StagePhaserVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [StagePhaser::new(); 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(StagePhaserFilter::AUDIO);
        let [frequency, feedback, filter, drive, dry, wet] = [
            StagePhaserFilter::FREQUENCY,
            StagePhaserFilter::FEEDBACK,
            StagePhaserFilter::FILTER,
            StagePhaserFilter::DRIVE,
            StagePhaserFilter::DRY,
            StagePhaserFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = StagePhaserSettings { frequency: frequency[at], feedback: feedback[at], filter: filter[at], drive: drive[at], dry: dry[at], wet: wet[at] };
                out[at] = self.channels[c].next(sound[c][at], &s, self.kind, self.stages, self.rate);
            }
        }
    }
}

const DIGITAL_LADDER_RESPONSES: [DigitalLadderResponse; 4] = [
    DigitalLadderResponse::LowPass6,
    DigitalLadderResponse::LowPass12,
    DigitalLadderResponse::LowPass18,
    DigitalLadderResponse::LowPass24,
];

/// Serum's ladder (dsp/src/digital_ladder.rs): the sound times its drive through Serum's soft
/// clip, times its level, into four one-poles in a loop fed back a step late and held at the
/// loop's input, at four steps a sample. Its feedback is a plain multiplier, 4 where it rings on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DigitalLadderFilter {
    pub response: DigitalLadderResponse,
    pub cutoff: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for DigitalLadderFilter {
    fn default() -> Self {
        Self { response: DigitalLadderResponse::LowPass24, cutoff: 1_000.0, feedback: 0.0, tracking: 0.0 }
    }
}

impl DigitalLadderFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DRIVE: usize = 3;
    pub const LEVEL: usize = 4;
}

struct DigitalLadderVoice {
    response: DigitalLadderResponse,
    tracking: f64,
    period: f32,
    channels: [DigitalLadder; 2],
}

impl ModuleSpec for DigitalLadderFilter {
    fn name(&self) -> &'static str {
        "digital ladder"
    }

    fn short_name(&self) -> &'static str {
        "dladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: DIGITAL_LADDER_RESPONSES.iter().position(|&r| r == self.response).unwrap_or(3),
                    options: options::DIGITAL_LADDER_RESPONSES,
                },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.response = DIGITAL_LADDER_RESPONSES[change.choice(options::DIGITAL_LADDER_RESPONSES)?],
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 5.0).nudged_by(0.25),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::decibels("level", 0.0).range(-24.0, 24.0),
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
        Each::<DigitalLadderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DigitalLadderVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [DigitalLadder::new(); 2],
        })
    }
}

impl Voice for DigitalLadderVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [DigitalLadder::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(DigitalLadderFilter::AUDIO);
        let cutoff = inputs.stereo(DigitalLadderFilter::CUTOFF);
        let feedback = inputs.mono(DigitalLadderFilter::FEEDBACK);
        let drive = inputs.mono(DigitalLadderFilter::DRIVE);
        let level = inputs.mono(DigitalLadderFilter::LEVEL);
        let scale = if self.tracking == 0.0 {
            1.0
        } else {
            (note.frequency / 440.0).powf(self.tracking) as f32
        };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(self.response, audio[channel], cutoff[channel], scale, feedback, drive, level, self.period, made);
        }
    }
}

/// Serum's German LP (dsp/src/saturating_ladder.rs): Voipio's nonlinear zero-delay ladder, each
/// stage bent by tanh of its state, after Serum's drive and soft clip, twice a sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaturatingLadderFilter {
    pub cutoff: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for SaturatingLadderFilter {
    fn default() -> Self {
        Self { cutoff: 1_000.0, feedback: 0.0, tracking: 0.0 }
    }
}

impl SaturatingLadderFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const FEEDBACK: usize = 2;
    pub const DRIVE: usize = 3;
    pub const DRY: usize = 4;
    pub const WET: usize = 5;
}

struct SaturatingLadderVoice {
    tracking: f64,
    period: f32,
    channels: [SaturatingLadder; 2],
}

impl ModuleSpec for SaturatingLadderFilter {
    fn name(&self) -> &'static str {
        "saturating ladder"
    }

    fn short_name(&self) -> &'static str {
        "sladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "key tracking",
            value: SettingValue::Number { value: self.tracking, unit: "" },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 5.0).nudged_by(0.25),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", 0.0, Combines::Adds),
            Input::parameter("wet", 1.0, Combines::Adds),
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
        Each::<SaturatingLadderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || SaturatingLadderVoice {
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [SaturatingLadder::new(); 2],
        })
    }
}

impl Voice for SaturatingLadderVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [SaturatingLadder::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(SaturatingLadderFilter::AUDIO);
        let cutoff = inputs.stereo(SaturatingLadderFilter::CUTOFF);
        let [feedback, drive, dry, wet] = [
            SaturatingLadderFilter::FEEDBACK,
            SaturatingLadderFilter::DRIVE,
            SaturatingLadderFilter::DRY,
            SaturatingLadderFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let scale = if self.tracking == 0.0 { 1.0 } else { (note.frequency / 440.0).powf(self.tracking) as f32 };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(audio[channel], cutoff[channel], scale, feedback, drive, dry, wet, self.period, made);
        }
    }
}

/// Serum's Ring Mod and Ring Modx2 (dsp/src/chamberlin.rs, `Ringing`): the sound through
/// Serum's drive and soft clip, times a sine that the filter's stage rings at the frequency, or
/// times two, the second an interval away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingModulator {
    pub frequency: f32,
    pub interval: f32,
    pub two: bool,
    pub tracking: f64,
}

impl Default for RingModulator {
    fn default() -> Self {
        Self { frequency: 440.0, interval: 0.0, two: false, tracking: 0.0 }
    }
}

impl RingModulator {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const INTERVAL: usize = 2;
    pub const DRIVE: usize = 3;
    pub const DRY: usize = 4;
    pub const WET: usize = 5;
}

struct RingVoice {
    two: bool,
    tracking: f64,
    period: f32,
    rings: [[Ringing; 2]; 2],
    first: [f32; CHUNK],
    second: [f32; CHUNK],
    above: [f32; CHUNK],
}

impl ModuleSpec for RingModulator {
    fn name(&self) -> &'static str {
        "ring modulator"
    }

    fn short_name(&self) -> &'static str {
        "ring"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "rings",
                value: SettingValue::Choice { chosen: usize::from(self.two), options: options::RINGS },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number { value: self.tracking, unit: "" },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "rings" => changed.two = change.choice(options::RINGS)? == 1,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("frequency", self.frequency, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("interval", self.interval, Combines::Adds).unit("octaves").range(-12.0, 12.0).used(self.two),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", 0.0, Combines::Adds),
            Input::parameter("wet", 1.0, Combines::Adds),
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
        Each::<RingVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || RingVoice {
            two: self.two,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            rings: [[Ringing::new(); 2]; 2],
            first: [0.0; CHUNK],
            second: [0.0; CHUNK],
            above: [0.0; CHUNK],
        })
    }
}

impl Voice for RingVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.rings = [[Ringing::new(); 2]; 2];
        self.first.fill(0.0);
        self.second.fill(0.0);
        self.above.fill(0.0);
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(RingModulator::AUDIO);
        let frequency = inputs.stereo(RingModulator::FREQUENCY);
        let [interval, drive, dry, wet] =
            [RingModulator::INTERVAL, RingModulator::DRIVE, RingModulator::DRY, RingModulator::WET].map(|port| inputs.mono(port));
        let scale = if self.tracking == 0.0 { 1.0 } else { (note.frequency / 440.0).powf(self.tracking) as f32 };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            // A chunk at a time, so the rings' scratch is never short.
            let mut from = 0;
            while from < made.len() {
                let n = (made.len() - from).min(CHUNK);
                let span = from..from + n;
                let [ring, other] = &mut self.rings[channel];
                ring.run(&frequency[channel][span.clone()], scale, self.period, &mut self.first[..n]);
                if self.two {
                    for at in 0..n {
                        self.above[at] = frequency[channel][from + at] * libm::exp2f(interval[from + at]);
                    }
                    other.run(&self.above[..n], scale, self.period, &mut self.second[..n]);
                }
                for at in 0..n {
                    let i = from + at;
                    let x = soft_clip(audio[channel][i] * drive[i]);
                    let times = if self.two { self.first[at] * self.second[at] } else { self.first[at] };
                    made[i] = dry[i] * x + wet[i] * x * times;
                }
                from += n;
            }
        }
    }
}

/// Serum's French LP (dsp/src/chamberlin.rs, `LoopedLowPass`): two of the Chamberlin filter's
/// stages in a row, their sum fed back to the input through two short lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoopedLowPassFilter {
    pub cutoff: f32,
    pub q: f32,
    pub feedback: f32,
    pub tracking: f64,
}

impl Default for LoopedLowPassFilter {
    fn default() -> Self {
        Self { cutoff: 1_000.0, q: std::f32::consts::FRAC_1_SQRT_2, feedback: 0.5, tracking: 0.0 }
    }
}

impl LoopedLowPassFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const DRIVE: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct LoopedLowPassVoice {
    tracking: f64,
    period: f32,
    channels: [LoopedLowPass; 2],
}

impl ModuleSpec for LoopedLowPassFilter {
    fn name(&self) -> &'static str {
        "looped low pass"
    }

    fn short_name(&self) -> &'static str {
        "looped"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting { category: "", name: "key tracking", value: SettingValue::Number { value: self.tracking, unit: "" } }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 1.0),
            Input::decibels("drive", 0.0).range(-24.0, 24.0),
            Input::parameter("dry", 0.0, Combines::Adds),
            Input::parameter("wet", 1.0, Combines::Adds),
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
        Each::<LoopedLowPassVoice>::memory(voices) + voices * 2 * LoopedLowPass::bytes()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || LoopedLowPassVoice {
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [LoopedLowPass::new(), LoopedLowPass::new()],
        })
    }
}

impl Voice for LoopedLowPassVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(LoopedLowPassFilter::AUDIO);
        let cutoff = inputs.stereo(LoopedLowPassFilter::CUTOFF);
        let [q, feedback, drive, dry, wet] = [
            LoopedLowPassFilter::Q,
            LoopedLowPassFilter::FEEDBACK,
            LoopedLowPassFilter::DRIVE,
            LoopedLowPassFilter::DRY,
            LoopedLowPassFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let scale = if self.tracking == 0.0 { 1.0 } else { (note.frequency / 440.0).powf(self.tracking) as f32 };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(audio[channel], cutoff[channel], scale, q, drive, feedback, dry, wet, self.period, made);
        }
    }
}

/// Serum's Dist.Comb types (dsp/src/chamberlin.rs, `DistortedComb`): a comb fed back, driven into
/// a hard clip and gated, through the Chamberlin filter's stage.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DistortedCombFilter {
    pub form: DistortedCombForm,
}

impl Default for DistortedCombFilter {
    fn default() -> Self {
        Self { form: DistortedCombForm { filtered: false, band: false } }
    }
}

impl DistortedCombFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const FREQUENCY: usize = 3;
    pub const GAIN: usize = 4;
    pub const FEEDBACK: usize = 5;
    pub const DAMPING: usize = 6;
    pub const DRY: usize = 7;
    pub const WET: usize = 8;
}

struct DistortedCombVoice {
    form: DistortedCombForm,
    period: f32,
    channels: [DistortedComb; 2],
}

impl ModuleSpec for DistortedCombFilter {
    fn name(&self) -> &'static str {
        "distorted comb"
    }

    fn short_name(&self) -> &'static str {
        "dcomb"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "lines",
                value: SettingValue::Choice { chosen: usize::from(self.form.filtered), options: options::DISTORTED_COMB_LINES },
            },
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice { chosen: usize::from(self.form.band), options: options::DISTORTED_COMB_RESPONSES },
            },
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "lines" => changed.form.filtered = change.choice(options::DISTORTED_COMB_LINES)? == 1,
            "response" => changed.form.band = change.choice(options::DISTORTED_COMB_RESPONSES)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("cutoff", 2_000.0, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("Q", 0.7, Combines::Adds).range(0.0, 30.0),
            Input::parameter("frequency", 110.0, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("gain", 0.5, Combines::Adds).range(-1.0, 1.0),
            Input::parameter("feedback", 0.25, Combines::Adds).range(0.0, 2.0),
            Input::parameter("damping", 0.5, Combines::Adds).range(0.0, 1.0).used(self.form.filtered),
            Input::parameter("dry", 0.0, Combines::Adds),
            Input::parameter("wet", 1.0, Combines::Adds),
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

    fn memory(&self, config: &EngineConfig, voices: usize) -> usize {
        Each::<DistortedCombVoice>::memory(voices) + voices * 2 * DistortedComb::bytes(config.sample_rate)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DistortedCombVoice {
            form: self.form,
            period: (1.0 / config.sample_rate) as f32,
            channels: [DistortedComb::new(config.sample_rate), DistortedComb::new(config.sample_rate)],
        })
    }
}

impl Voice for DistortedCombVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.clear();
        }
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(DistortedCombFilter::AUDIO);
        let [cutoff, q, frequency, gain, feedback, damping, dry, wet] = [
            DistortedCombFilter::CUTOFF,
            DistortedCombFilter::Q,
            DistortedCombFilter::FREQUENCY,
            DistortedCombFilter::GAIN,
            DistortedCombFilter::FEEDBACK,
            DistortedCombFilter::DAMPING,
            DistortedCombFilter::DRY,
            DistortedCombFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = DistortedCombSettings {
                    cutoff: cutoff[at],
                    q: q[at],
                    frequency: frequency[at],
                    gain: gain[at],
                    feedback: feedback[at],
                    damping: damping[at],
                    dry: dry[at],
                    wet: wet[at],
                };
                out[at] = self.channels[c].next(sound[c][at], &s, self.form, self.period);
            }
        }
    }
}

/// Serum's Scream types (dsp/src/chamberlin.rs, `Scream`): an allpass fed back, driven into a hard
/// clip and gated, through the Chamberlin filter's stage.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScreamFilter {
    pub band: bool,
}

impl ScreamFilter {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const FREQUENCY: usize = 3;
    pub const FEEDBACK: usize = 4;
    pub const DRY: usize = 5;
    pub const WET: usize = 6;
}

struct ScreamVoice {
    band: bool,
    period: f32,
    channels: [Scream; 2],
}

impl ModuleSpec for ScreamFilter {
    fn name(&self) -> &'static str {
        "scream"
    }

    fn short_name(&self) -> &'static str {
        "scream"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "response",
            value: SettingValue::Choice { chosen: usize::from(self.band), options: options::DISTORTED_COMB_RESPONSES },
        }]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.band = change.choice(options::DISTORTED_COMB_RESPONSES)? == 1,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("cutoff", 2_000.0, Combines::Adds).unit("Hz").range(5.0, 22_000.0),
            Input::parameter("Q", 0.7, Combines::Adds).range(0.0, 30.0),
            Input::parameter("frequency", 300.0, Combines::Adds).unit("Hz").range(0.0, 22_000.0),
            Input::parameter("feedback", 0.5, Combines::Adds).range(0.0, 2.0),
            Input::parameter("dry", 0.0, Combines::Adds),
            Input::parameter("wet", 1.0, Combines::Adds),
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
        Each::<ScreamVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || ScreamVoice {
            band: self.band,
            period: (1.0 / config.sample_rate) as f32,
            channels: [Scream::new(); 2],
        })
    }
}

impl Voice for ScreamVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [Scream::new(); 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(ScreamFilter::AUDIO);
        let [cutoff, q, frequency, feedback, dry, wet] = [
            ScreamFilter::CUTOFF,
            ScreamFilter::Q,
            ScreamFilter::FREQUENCY,
            ScreamFilter::FEEDBACK,
            ScreamFilter::DRY,
            ScreamFilter::WET,
        ]
        .map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for (c, out) in [left, right].into_iter().enumerate() {
            for at in 0..sound[c].len() {
                let s = ScreamSettings { cutoff: cutoff[at], q: q[at], frequency: frequency[at], feedback: feedback[at], dry: dry[at], wet: wet[at] };
                out[at] = self.channels[c].next(sound[c][at], &s, self.band, self.period);
            }
        }
    }
}

const LADDER_RESPONSES: [LadderResponse; 6] = [
    LadderResponse::LowPass24,
    LadderResponse::LowPass12,
    LadderResponse::BandPass,
    LadderResponse::HighPass,
    LadderResponse::LowPass6,
    LadderResponse::LowPass18,
];

/// The ladder filter: four poles in a loop, 24 dB an octave, with a tanh where the loop begins, so
/// that it saturates as a transistor ladder does. Its cutoff and key tracking are the core
/// filter's; its Q is too, the gain at the cutoff over the passband, from 0.25, no resonance, to
/// 100; and its drive, in dB, resting at 0 and added to by what is connected (Rory, 2 October
/// 2026), which the filter is given as the gain the dB are, is how hard the signal meets the
/// tanh, which changes how it saturates and not how loud it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ladder {
    pub response: LadderResponse,
    /// Where the cutoff rests, in hertz.
    pub cutoff: f32,
    /// Where the Q rests.
    pub q: f32,
    /// Where the drive rests, in dB.
    pub drive: f32,
    /// How far the cutoff follows the keyboard, from 0 to 1.
    pub tracking: f64,
}

impl Ladder {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const Q: usize = 2;
    pub const DRIVE: usize = 3;

    /// A 24 dB low pass at `cutoff` hertz, with a little resonance, driven gently.
    pub fn low_pass(cutoff: f32) -> Self {
        Self {
            response: LadderResponse::LowPass24,
            cutoff,
            q: std::f32::consts::FRAC_1_SQRT_2,
            drive: 0.0,
            tracking: 0.0,
        }
    }
}

struct LadderVoice {
    response: LadderResponse,
    tracking: f64,
    period: f32,
    channels: [LadderStages; 2],
}

impl ModuleSpec for Ladder {
    fn name(&self) -> &'static str {
        "ladder filter"
    }

    fn short_name(&self) -> &'static str {
        "ladder"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: LADDER_RESPONSES
                        .iter()
                        .position(|&r| r == self.response)
                        .unwrap_or(0),
                    options: options::LADDER_RESPONSES,
                },
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Number {
                    value: self.tracking,
                    unit: "",
                },
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => {
                changed.response = LADDER_RESPONSES[change.choice(options::LADDER_RESPONSES)?]
            }
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::stereo_parameter("cutoff", self.cutoff, Combines::Adds)
                .unit("Hz")
                .depth(0.0, 1000.0)
                .nudged_by(50.0),
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0),
            Input::decibels("drive", self.drive).range(-24.0, 24.0),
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
        Each::<LadderVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let voices = numbering.count;
        Each::build(voices, || LadderVoice {
            response: self.response,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [LadderStages::new(); 2],
        })
    }
}

impl Voice for LadderVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [LadderStages::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(Ladder::AUDIO);
        let cutoff = inputs.stereo(Ladder::CUTOFF);
        let q = inputs.mono(Ladder::Q);
        let drive = inputs.mono(Ladder::DRIVE);
        let scale = if self.tracking == 0.0 {
            1.0
        } else {
            (note.frequency / 440.0).powf(self.tracking) as f32
        };
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            self.channels[channel].run(
                self.response,
                audio[channel],
                cutoff[channel],
                scale,
                q,
                drive,
                self.period,
                made,
            );
        }
    }
}

/// The key-tracking scale of a cutoff: 1 with none, and the note's distance from the A at
/// 440 Hz to the power of the tracking otherwise.
fn tracked(note: &Note, tracking: f64) -> f32 {
    if tracking == 0.0 {
        1.0
    } else {
        (note.frequency / 440.0).powf(tracking) as f32
    }
}

fn analog_inputs(cutoff: f32, resonance: f32) -> Vec<Input> {
    vec![
        Input::audio("audio"),
        Input::stereo_parameter("cutoff", cutoff, Combines::Adds)
            .unit("Hz")
            .depth(0.0, 1000.0)
            .nudged_by(50.0),
        Input::parameter("resonance", resonance, Combines::Adds)
            .depth(0.0, 0.25)
            .nudged_by(0.05),
    ]
}

fn tracking_setting(tracking: f64) -> Setting {
    Setting {
        category: "",
        name: "key tracking",
        value: SettingValue::Number {
            value: tracking,
            unit: "",
        },
    }
}

/// The Korg 35 of the MS-20, ported from Surge XT: low pass, 12 dB an octave, or high pass; its
/// resonance from 0 to 1, where it sings; its saturation from 0 to 4 in the loop, Surge's none to
/// extreme. Cutoff and key tracking as the core filter's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Korg35 {
    pub high_pass: bool,
    pub cutoff: f32,
    pub resonance: f32,
    pub saturation: f32,
    pub tracking: f64,
}

impl Korg35 {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;
    pub const SATURATION: usize = 3;
}

struct Korg35Voice {
    high_pass: bool,
    tracking: f64,
    period: f32,
    channels: [calmsynth_dsp::analog::Korg35; 2],
}

impl ModuleSpec for Korg35 {
    fn name(&self) -> &'static str {
        "Korg 35"
    }

    fn short_name(&self) -> &'static str {
        // Not "K35": its first would be "K351", heard as a number (Rory, 2 October 2026).
        "korg"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: usize::from(self.high_pass),
                    options: options::PASSES,
                },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.high_pass = change.choice(options::PASSES)? == 1,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        let mut inputs = analog_inputs(self.cutoff, self.resonance);
        inputs.push(
            Input::parameter("saturation", self.saturation, Combines::Adds)
                .range(0.0, 10.0)
                .depth(0.0, 1.0)
                .nudged_by(0.5),
        );
        inputs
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
        Each::<Korg35Voice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || Korg35Voice {
            high_pass: self.high_pass,
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [calmsynth_dsp::analog::Korg35::new(); 2],
        })
    }
}

impl Voice for Korg35Voice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [calmsynth_dsp::analog::Korg35::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(Korg35::AUDIO);
        let cutoff = inputs.stereo(Korg35::CUTOFF);
        let resonance = inputs.mono(Korg35::RESONANCE);
        let saturation = inputs.mono(Korg35::SATURATION);
        let scale = tracked(note, self.tracking);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let filter = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                *out = filter.next(
                    self.high_pass,
                    audio[channel][at],
                    cutoff[channel][at] * scale,
                    resonance[at],
                    saturation[at],
                    self.period,
                );
            }
        }
    }
}

/// The diode ladder of the TB-303, ported from Surge XT: four one-poles coupled as diodes couple
/// them, taken after one to four of them, 6 to 24 dB an octave; its resonance from 0 to 1.
/// Cutoff and key tracking as the core filter's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiodeLadder {
    /// How many poles it is taken after, 1 to 4.
    pub poles: usize,
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl DiodeLadder {
    pub const AUDIO: usize = 0;
    pub const CUTOFF: usize = 1;
    pub const RESONANCE: usize = 2;
}

struct DiodeVoice {
    poles: usize,
    tracking: f64,
    period: f32,
    channels: [calmsynth_dsp::analog::DiodeLadder; 2],
}

impl ModuleSpec for DiodeLadder {
    fn name(&self) -> &'static str {
        "diode ladder"
    }

    fn short_name(&self) -> &'static str {
        "diode"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "response",
                value: SettingValue::Choice {
                    chosen: self.poles.clamp(1, 4) - 1,
                    options: options::DIODE_RESPONSES,
                },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "response" => changed.poles = change.choice(options::DIODE_RESPONSES)? + 1,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        analog_inputs(self.cutoff, self.resonance)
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
        Each::<DiodeVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DiodeVoice {
            poles: self.poles.clamp(1, 4),
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
            channels: [calmsynth_dsp::analog::DiodeLadder::new(); 2],
        })
    }
}

impl Voice for DiodeVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.channels = [calmsynth_dsp::analog::DiodeLadder::new(); 2];
    }

    fn process(&mut self, note: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(DiodeLadder::AUDIO);
        let cutoff = inputs.stereo(DiodeLadder::CUTOFF);
        let resonance = inputs.mono(DiodeLadder::RESONANCE);
        let scale = tracked(note, self.tracking);
        let heard = outputs.stereo(0);
        for (channel, heard) in heard.into_iter().enumerate() {
            let filter = &mut self.channels[channel];
            for (at, out) in heard.iter_mut().enumerate() {
                *out = filter.next(
                    self.poles,
                    audio[channel][at],
                    cutoff[channel][at] * scale,
                    resonance[at],
                    self.period,
                );
            }
        }
    }
}

// ── The disperser ──

/// A disperser (docs/modules/filters/disperser.md): the sound through so many second-order allpasses, a
/// setting, all at the one frequency and Q, an allpass of twice that order. Its level is the
/// sound's at every frequency; what it changes is when each frequency arrives. Each stage turns
/// the phase by a whole cycle from the bass to the top, half of it at the frequency, and delays
/// the frequency most, by 4 Q / (2 pi f) seconds, over a band about f / Q wide: so many stages
/// draw a transient out into a chirp that falls toward the frequency from either side. Its mix,
/// from 0 to 1, mixes the sound back in; at a half, each frequency the stages turn by an odd
/// number of half cycles is cancelled.
///
/// The stages are refused past 1024 as a guard (docs/modules/filters/disperser.md, section 3): each is 16 bytes a voice, but
/// each costs its time on every sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disperser {
    pub stages: usize,
    pub frequency: f32,
    pub q: f32,
    pub mix: f32,
}

impl Disperser {
    pub const AUDIO: usize = 0;
    pub const FREQUENCY: usize = 1;
    pub const Q: usize = 2;
    pub const MIX: usize = 3;
    pub const MOST_STAGES: usize = 1024;
}

impl Default for Disperser {
    fn default() -> Self {
        Self {
            stages: 8,
            frequency: 500.0,
            q: 1.0,
            mix: 1.0,
        }
    }
}

struct DisperserVoice {
    /// Each stage's state, the two channels side by side.
    stages: Box<[[Svf; 2]]>,
    period: f32,
}

impl ModuleSpec for Disperser {
    fn name(&self) -> &'static str {
        "disperser"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![Setting {
            category: "",
            name: "stages",
            value: SettingValue::Whole {
                value: self.stages as i64,
                least: 1,
                most: Self::MOST_STAGES as i64,
            },
        }]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        match name {
            "stages" => Ok(Arc::new(Self {
                stages: change.whole(1, Self::MOST_STAGES as i64)? as usize,
                ..*self
            })),
            _ => Err(EditError::NoSuchSetting),
        }
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::parameter("frequency", self.frequency, Combines::Multiplies)
                .unit("Hz")
                .nudged_by(50.0),
            Input::parameter("Q", self.q, Combines::Adds).range(0.0, 30.0),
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
        Each::<DisperserVoice>::memory(voices) + voices * self.stages * size_of::<[Svf; 2]>()
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || DisperserVoice {
            stages: vec![[Svf::new(); 2]; self.stages].into_boxed_slice(),
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

impl Voice for DisperserVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.stages.fill([Svf::new(); 2]);
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(Disperser::AUDIO);
        let [frequency, q, mix] =
            [Disperser::FREQUENCY, Disperser::Q, Disperser::MIX].map(|port| inputs.mono(port));
        let [left, right] = outputs.stereo(0);
        for at in 0..sound[0].len() {
            let c = Coefficients::new(warped(frequency[at], self.period), q[at]);
            let dry = [sound[0][at], sound[1][at]];
            // Both channels through each stage together: two chains, neither waiting on the other.
            let mut s = dry;
            for [l, r] in self.stages.iter_mut() {
                s = [l.allpass(s[0], &c), r.allpass(s[1], &c)];
            }
            let m = mix[at].clamp(0.0, 1.0);
            left[at] = dry[0] * (1.0 - m) + s[0] * m;
            right[at] = dry[1] * (1.0 - m) + s[1] * m;
        }
    }
}

/// The static phaser (Rory, 6 October 2026, named so that typeahead does not land on the
/// phaser): first-order allpasses, all at its pitch, which follows the note in semitones, or
/// with no key tracking at its frequency in hertz; each turns the phase a quarter of a cycle
/// there. As Serum's phaser filters and its comb, measured in reference/serum-static-filters.md,
/// with A the stages, s the sign, and g the feedback, from 0 to 0.99:
/// `0.5 / (1 + g) * (1 + s A) / (1 - s g A)`. With two stages, positive is a notch at the pitch
/// and negative a band pass that rings there; more stages make more notches and peaks around it.
/// The feedback is solved with no delay in the loop, so it sounds the same at every sample rate;
/// Serum's loop holds about a sample and a low pass, so that its positive form peaks at a few
/// kilohertz where this one rises at the lowest and highest. Serum places its stages at half
/// its cutoff, so its 330 Hz is a pitch of 165 Hz here. Mixed with the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StaticPhaser {
    pub pitch: f32,
    pub frequency: f32,
    pub feedback: f32,
    pub mix: f32,
    pub stages: usize,
    pub negative: bool,
    /// Whether its pitch follows the keyboard; if not, its frequency is played.
    pub tracking: bool,
}

impl StaticPhaser {
    pub const AUDIO: usize = 0;
    pub const PITCH: usize = 1;
    pub const FREQUENCY: usize = 2;
    pub const FEEDBACK: usize = 3;
    pub const MIX: usize = 4;
    pub const MOST_STAGES: usize = 16;
    const MOST_FEEDBACK: f32 = 0.99;
}

impl Default for StaticPhaser {
    fn default() -> Self {
        Self {
            pitch: 0.0,
            frequency: 220.0,
            feedback: 0.5,
            mix: 1.0,
            stages: 2,
            negative: false,
            tracking: true,
        }
    }
}

struct StaticPhaserVoice {
    /// Each stage's integrator, a channel each.
    states: [[f32; StaticPhaser::MOST_STAGES]; 2],
    stages: usize,
    sign: f32,
    tracking: bool,
    period: f32,
}

impl ModuleSpec for StaticPhaser {
    fn name(&self) -> &'static str {
        "static phaser"
    }

    fn settings(&self) -> Vec<Setting> {
        vec![
            Setting {
                category: "",
                name: "stages",
                value: SettingValue::Whole {
                    value: self.stages as i64,
                    least: 1,
                    most: Self::MOST_STAGES as i64,
                },
            },
            Setting {
                category: "",
                name: "negative",
                value: SettingValue::Switch(self.negative),
            },
            Setting {
                category: "",
                name: "key tracking",
                value: SettingValue::Switch(self.tracking),
            },
        ]
    }

    fn with_setting(
        &self,
        name: &str,
        change: &SettingChange,
    ) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "stages" => changed.stages = change.whole(1, Self::MOST_STAGES as i64)? as usize,
            "negative" => changed.negative = change.switch()?,
            "key tracking" => changed.tracking = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn inputs(&self) -> Vec<Input> {
        vec![
            Input::audio("audio"),
            Input::pitch("pitch", self.pitch, 1.0).used(self.tracking),
            Input::frequency("frequency", self.frequency).used(!self.tracking),
            Input::parameter("feedback", self.feedback, Combines::Adds).range(0.0, 1.0),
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
        Each::<StaticPhaserVoice>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        Each::build(numbering.count, || StaticPhaserVoice {
            states: [[0.0; StaticPhaser::MOST_STAGES]; 2],
            stages: self.stages,
            sign: if self.negative { -1.0 } else { 1.0 },
            tracking: self.tracking,
            period: (1.0 / config.sample_rate) as f32,
        })
    }
}

impl Voice for StaticPhaserVoice {
    /// A voice let go, or heard again after standing still, forgets what its stages hold.
    fn ended(&mut self) {
        self.states = [[0.0; StaticPhaser::MOST_STAGES]; 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let sound = inputs.stereo(StaticPhaser::AUDIO);
        // In hertz, the map having taken the pitch from semitones.
        let pitch = inputs.stereo(if self.tracking {
            StaticPhaser::PITCH
        } else {
            StaticPhaser::FREQUENCY
        });
        let feedback = inputs.mono(StaticPhaser::FEEDBACK);
        let mix = inputs.mono(StaticPhaser::MIX);
        let [left, right] = outputs.stereo(0);
        for (channel, made) in [left, right].into_iter().enumerate() {
            let states = &mut self.states[channel][..self.stages];
            for (at, out) in made.iter_mut().enumerate() {
                let g = warped(pitch[channel][at].max(1.0), self.period);
                let a = g / (1.0 + g);
                // Each stage gives k times what goes in and 2 (1 - a) times its state, so the
                // chain gives k^n u + free, free what it would give of silence: the loop
                // u = x + s g y is then solved for u with no delay.
                let k = 2.0 * a - 1.0;
                let (mut through, mut free) = (1.0, 0.0);
                for state in states.iter() {
                    through *= k;
                    free = k * free + 2.0 * (1.0 - a) * *state;
                }
                let back = feedback[at].clamp(0.0, StaticPhaser::MOST_FEEDBACK);
                let x = sound[channel][at];
                let looped = self.sign * back;
                let fed = (x + looped * free) / (1.0 - looped * through);
                let mut s = fed;
                for state in states.iter_mut() {
                    // A first-order allpass: twice the one-pole low pass less what went in.
                    let v = (s - *state) * a;
                    let lowpassed = v + *state;
                    *state = lowpassed + v;
                    s = 2.0 * lowpassed - s;
                }
                let wet = 0.5 / (1.0 + back) * (fed + self.sign * s);
                let m = mix[at].clamp(0.0, 1.0);
                *out = x * (1.0 - m) + wet * m;
            }
        }
    }
}
