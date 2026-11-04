//! The SXT filter: Surge XT's standard filters in one module, as its filter menu has them, a type
//! and a subtype: low pass, high pass, and band pass at 12 or 24 dB an octave, notch at 12 or 24,
//! and the allpass. The arithmetic is calmsynth_dsp::surge::filter.
//!
//! Why one module for them: they are one family in Surge, made by one coefficient maker from the
//! same two controls, and a Surge preset names a type and a subtype; the importer then maps a
//! filter slot onto one module and two settings. The ladders, the comb, and the sample and hold
//! are each a module of their own (legacy_ladder.rs, vintage_ladder.rs, sxt_comb.rs,
//! sxt_sample_and_hold.rs), because their subtypes mean different things and their sound is their
//! own; they share this file's voice.
//!
//! Every Surge filter here runs as Surge's scene runs it: the input raised to twice the rate by
//! the halfband Surge's scene uses (calmsynth_dsp::oversample), filtered there, and brought down;
//! its coefficients worked out once every 32 samples at the host's rate, counted from the voice's
//! beginning so it is the same whatever the host's blocks, and eased along a line across each
//! block as Surge's filter units do. Each side has its own coefficients, so a stereo cutoff is
//! heard; with both sides the same they are Surge's.
//!
//! The controls, and how Surge's map onto them (for the importer):
//!
//! * cutoff: a pitch, in semitones from 440 Hz, which is Surge's cutoff exactly (its -60 to 70).
//!   What is connected to it adds semitones, as Surge's modulation of the cutoff does; Surge's
//!   filter envelope amount (FEG Mod Amount, -96 to 96 semitones) is the filter envelope through
//!   a modulation of that depth.
//! * key tracking: the setting, a share of the note's distance from the A at 440 Hz, which is
//!   Surge's keytrack (-100% to 100% as -1 to 1). Surge counts from its keytrack root key, middle
//!   C (60) unless changed, so an importer adds keytrack × (69 − root) semitones to the cutoff.
//! * resonance: 0 to 1, Surge's 0% to 100%.
//!
//! Each voice begins afresh when it ends and is heard again, as each of Surge's voices begins its
//! filters. Where it differs from Surge: the halfbands' lateness, a few samples, is not declared,
//! as the SXT classic oscillator's is not; and Surge's tuning (scales other than equal
//! temperament) does not move the cutoff.
//!
//! Tested in calmsynth_dsp::surge::filter, and in testing/tests/surge.rs.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::filter::{Channel, Design, Standard, StandardFilter};

use super::tracking_setting;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The inputs every Surge filter has: the audio, its cutoff as a pitch in semitones from 440 Hz,
/// and its resonance.
pub(super) fn sxt_inputs(cutoff: f32, resonance: f32, tracking: f64) -> Vec<Input> {
    vec![
        Input::audio("audio"),
        Input::pitch("cutoff", cutoff, tracking).range(-60.0, 70.0).depth(-24.0, 24.0).nudged_by(1.0),
        Input::parameter("resonance", resonance, Combines::Adds).depth(0.0, 0.25).nudged_by(0.05),
    ]
}

/// The port of a Surge filter's audio, cutoff, and resonance.
pub(super) const AUDIO: usize = 0;
pub(super) const CUTOFF: usize = 1;
pub(super) const RESONANCE: usize = 2;

/// One voice of a Surge filter: each side raised, filtered, and brought down.
pub(super) struct SxtVoice<D: Design> {
    channels: [Channel<D>; 2],
    /// What is left of Surge's twice the rate: one within a flow at 2x, which raises and lowers
    /// nothing, the filter running once a sample at the flow's rate (docs/engine/flows.md,
    /// section 9.4).
    factor: Factor,
    raisers: [Raiser; 2],
    lowerers: [Lowerer; 2],
}

impl<D: Design> SxtVoice<D> {
    pub(super) fn new(design: D, config: &EngineConfig) -> Self {
        let factor = config.beyond(Factor::Two);
        let rate = (config.sample_rate * factor.times() as f64) as f32;
        Self {
            channels: [Channel::new(design, rate), Channel::new(design, rate)],
            factor,
            raisers: [Raiser::default(); 2],
            lowerers: [Lowerer::default(); 2],
        }
    }
}

impl<D: Design + Send + 'static> SxtVoice<D> {
    /// Bytes `voices` of them allocate.
    pub(super) const fn memory(voices: usize) -> usize {
        Each::<SxtVoice<D>>::memory(voices) + voices * 2 * Channel::<D>::memory()
    }
}

impl<D: Design + Send + 'static> Voice for SxtVoice<D> {
    /// A voice let go, or heard again after standing still, begins afresh, as Surge's do.
    fn ended(&mut self) {
        for channel in &mut self.channels {
            channel.reset();
        }
        self.raisers = [Raiser::default(); 2];
        self.lowerers = [Lowerer::default(); 2];
    }

    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        let audio = inputs.stereo(AUDIO);
        let cutoff = inputs.stereo(CUTOFF);
        let resonance = inputs.mono(RESONANCE);
        let heard = outputs.stereo(0);
        let (factor, times) = (self.factor, self.factor.times());
        for (side, heard) in heard.into_iter().enumerate() {
            let channel = &mut self.channels[side];
            for (at, out) in heard.iter_mut().enumerate() {
                let mut high = [0.0f32; 2];
                self.raisers[side].raise(factor, audio[side][at], &mut high);
                for x in &mut high[..times] {
                    *x = channel.next(*x, cutoff[side][at], resonance[at]);
                }
                *out = self.lowerers[side].lower(factor, &mut high);
            }
        }
    }
}

/// The types, in Surge's order within its menu.
pub const SXT_TYPES: &[&str] = &[
    "low pass 12 dB",
    "low pass 24 dB",
    "high pass 12 dB",
    "high pass 24 dB",
    "band pass 12 dB",
    "band pass 24 dB",
    "notch 12 dB",
    "notch 24 dB",
    "allpass",
];

const PASS_SUBTYPES: &[&str] = &["standard", "driven", "clean"];
const BP12_SUBTYPES: &[&str] = &["standard", "driven", "clean", "driven (legacy)", "clean (legacy)"];
const NOTCH_SUBTYPES: &[&str] = &["standard", "mild"];
const ALLPASS_SUBTYPES: &[&str] = &["standard"];

/// The subtypes of a type, in Surge's order: its subtype number is the place.
pub fn sxt_subtypes(kind: Standard) -> &'static [&'static str] {
    match kind {
        Standard::Bp12 => BP12_SUBTYPES,
        Standard::Notch12 | Standard::Notch24 => NOTCH_SUBTYPES,
        Standard::Allpass => ALLPASS_SUBTYPES,
        _ => PASS_SUBTYPES,
    }
}

/// Surge's standard filters: a type and its subtype, as Surge numbers them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeFilter {
    pub kind: Standard,
    pub subtype: usize,
    /// Semitones from 440 Hz.
    pub cutoff: f32,
    pub resonance: f32,
    pub tracking: f64,
}

impl SurgeFilter {
    pub const AUDIO: usize = AUDIO;
    pub const CUTOFF: usize = CUTOFF;
    pub const RESONANCE: usize = RESONANCE;
}

impl Default for SurgeFilter {
    /// Surge's first filter as Init Saw has it: low pass 12 dB, standard; its cutoff's default,
    /// 3 semitones above 440 Hz (523 Hz); no resonance or key tracking.
    fn default() -> Self {
        Self { kind: Standard::Lp12, subtype: 0, cutoff: 3.0, resonance: 0.0, tracking: 0.0 }
    }
}

impl ModuleSpec for SurgeFilter {
    fn name(&self) -> &'static str {
        "SXT filter"
    }

    fn short_name(&self) -> &'static str {
        "SXT filter"
    }

    fn settings(&self) -> Vec<Setting> {
        let kind = Standard::ALL.iter().position(|&k| k == self.kind).unwrap_or(0);
        vec![
            Setting { category: "", name: "type", value: SettingValue::Choice { chosen: kind, options: SXT_TYPES } },
            Setting {
                category: "",
                name: "subtype",
                value: SettingValue::Choice {
                    chosen: self.subtype.min(self.kind.subtypes() - 1),
                    options: sxt_subtypes(self.kind),
                },
            },
            tracking_setting(self.tracking),
        ]
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        match name {
            "type" => {
                changed.kind = Standard::ALL[change.choice(SXT_TYPES)?];
                changed.subtype = changed.subtype.min(changed.kind.subtypes() - 1);
            }
            "subtype" => changed.subtype = change.choice(sxt_subtypes(self.kind))?,
            "key tracking" => changed.tracking = change.number()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        sxt_inputs(self.cutoff, self.resonance, self.tracking)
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
        SxtVoice::<StandardFilter>::memory(voices)
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let design = StandardFilter::new(self.kind, self.subtype);
        Each::build(numbering.count, || SxtVoice::new(design, config))
    }
}
