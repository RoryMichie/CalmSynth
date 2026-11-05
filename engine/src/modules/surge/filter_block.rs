//! The filter block: Surge XT's whole per-voice filter section in one module, filter 1, the
//! waveshaper, and filter 2 in Surge's eight configurations, with the filter balance, the
//! feedback, the amp's gain inside the loop, and the scene's pan and width. The arithmetic is
//! calmsynth_dsp::surge::filter_block (and filter_types.rs for the filters); here are the module's
//! ports. It is one module, not three, because Surge's feedback runs a sample at a time at twice
//! the rate through all of it (docs/surge.md, section 6).
//!
//! It runs at twice the host's rate: its two sounds raised by the halfband Surge's scene comes
//! down by (calmsynth_dsp::oversample), the block run there, and the two sides brought down. Its
//! controls are taken once every 32 samples, counted from when the voice began, and moved in lines
//! across the block as Surge's are, so it is the same whatever the host's blocks.
//!
//! Its two sounds are Surge's DL and DR, what the oscillator mixer routes to filter 1 and to
//! filter 2. A source routed to both goes to both inputs, but in Serial 1 to 3, where Surge's
//! routefilter sends it to filter 1 alone (filter 2 hears filter 1's output there anyway; feeding
//! it the source too makes it heard unfiltered). Each input is a stereo sound; in every
//! configuration but Wide the block hears the average of its two sides (Surge's oscillators are
//! mono there, so this is their sound exactly), and in Wide filter 1's input gives its left and
//! filter 2's its right, as Surge's wide oscillators give DL their left and DR their right.
//!
//! For the importer, Surge's scene parameters map so:
//!
//! * Filter Configuration (`fb_config`, 0 to 7): the configuration setting's choice of the same
//!   index.
//! * Filter 1 and 2 Type and Subtype (`type`, `subtype`, sst-filters' numbers): the filter's type
//!   setting at calmsynth_dsp::surge::filter_types::menu_place(type), Surge's menu order, and its
//!   subtype setting at the subtype as it is. Off is the first type.
//! * Cutoff (`cutoff`, semitones from 440 Hz, -60 to 70): the cutoff input's rest, as stored,
//!   extended or not. Keytrack (`keytrack`, -100% to 100%): the key tracking setting, -1 to 1,
//!   plus keytrack * (69 - Keytrack Root Key) semitones on the rest, as Surge counts from its root
//!   (60 unless changed); a modulated keytrack is a modulation of the cutoff by the note's key.
//!   FEG Mod Amount (`envmod`, -96 to 96 semitones): the filter envelope modulating the cutoff by
//!   that many semitones.
//! * Filter 2 Offset Mode (`f2_cf_is_offset`): the filter 2 offset setting; Link Resonance
//!   (`f2_link_resonance`): the link resonance setting.
//! * Resonance (`resonance`, 0% to 100%): the resonance input, 0 to 1.
//! * Filter Balance (`f_balance`, -100% to 100%): the balance input, -1 to 1.
//! * Feedback (`feedback`, -100% to 100%, extended four times): the feedback input, -4 to 4, a
//!   stored v being v, or 4 v where extended.
//! * Waveshaper Type (`ws_type`, its WaveshaperType index): the waveshaper type setting's choice of
//!   the same index. Waveshaper Drive (`ws_drive`, -24 to 24 dB, extended twice): the drive input
//!   in dB, a stored v being v, or 2 v where extended.
//! * The amp: the gain input is Surge's in-loop Gain, db_to_linear(VCA Gain + Velocity > VCA Gain
//!   times (1 - velocity)) times the amp envelope, so the importer drives it with the envelope XT
//!   multiplying a rest of that gain. Volume (`volume`, kept as Surge's cube-law amplitude): the
//!   volume input, amp_to_linear(v) = v^3, times any MPE volume.
//! * Pan (`pan`, -100% to 100%): the pan input, -1 to 1, with any channel or MPE pan added. Width
//!   (`pan2`, -100% to 100%): the width input, -1 to 1, heard in Stereo and Wide.
//! * The patch's comb tuning (`correctlyTuneCombFilter`, false before Surge 1.8): the legacy comb
//!   tuning setting on where it is false.
//!
//! Each voice begins afresh, as each of Surge's voices begins its filter block.
//!
//! Tested in calmsynth_dsp::surge::filter_block (each configuration's flow) and filter_types.rs,
//! and in testing/tests/surge.rs. Checked against Surge XT itself (4 November 2026): Init Saw in
//! each of the eight configurations, with feedback, both filters set (standard, driven, and clean
//! passes, notch, comb, K35, diode ladder, vintage ladder, OB-Xd, tri-pole) and a waveshaper,
//! against the classic oscillator into this block, its gain from an envelope XT as Init's
//! amp envelope; the spectrograms side by side were alike in every harmonic and in the feedback's
//! undertones, Surge showing a little more at the very top (its oscillators' content above the
//! host's half rate reaching the shapers) and its scene's low cut, which is not the block's.

use std::sync::Arc;

use calmsynth_dsp::oversample::{Factor, Lowerer, Raiser};
use calmsynth_dsp::surge::filter_block::{Configuration, Controls, FilterBlock, Setup};
use calmsynth_dsp::surge::filter_types::{MENU, MENU_NAMES, Model, fut, subtypes_of};
use calmsynth_dsp::surge::waveshapers::Shape;

use super::waveshaper::SHAPE_NAMES;
use crate::document::EditError;
use crate::module::{
    Combines, Each, EngineConfig, Input, Module, ModuleSpec, Note, Numbering, Output, Voice, VoiceInputs, VoiceOutputs,
    Voicing,
};
use crate::settings::{Setting, SettingChange, SettingValue};

/// The configurations, in Surge's order.
pub const CONFIGURATIONS: &[&str] = &["serial 1", "serial 2", "serial 3", "dual 1", "dual 2", "stereo", "ring", "wide"];

/// One of the block's two filters: its type (Surge's number), subtype, and key tracking.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockFilter {
    pub number: usize,
    pub subtype: usize,
    pub tracking: f64,
    /// Where the cutoff rests, in semitones from 440 Hz, and the resonance.
    pub cutoff: f32,
    pub resonance: f32,
}

impl BlockFilter {
    fn model(&self, legacy_comb: bool) -> Option<Model> {
        Model::of_surge(self.number, self.subtype, legacy_comb)
    }
}

/// Surge XT's filter block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurgeFilterBlock {
    pub configuration: Configuration,
    pub filters: [BlockFilter; 2],
    pub shape: Shape,
    pub offset: bool,
    pub link_resonance: bool,
    pub legacy_comb: bool,
    pub balance: f32,
    pub feedback: f32,
    /// The waveshaper's drive in dB.
    pub drive: f32,
    pub gain: f32,
    pub volume: f32,
    pub pan: f32,
    pub width: f32,
}

impl SurgeFilterBlock {
    pub const FILTER_1: usize = 0;
    pub const FILTER_2: usize = 1;
    pub const CUTOFF_1: usize = 2;
    pub const RESONANCE_1: usize = 3;
    pub const CUTOFF_2: usize = 4;
    pub const RESONANCE_2: usize = 5;
    pub const BALANCE: usize = 6;
    pub const FEEDBACK: usize = 7;
    pub const DRIVE: usize = 8;
    pub const GAIN: usize = 9;
    pub const VOLUME: usize = 10;
    pub const PAN: usize = 11;
    pub const WIDTH: usize = 12;

    fn setup(&self) -> Setup {
        Setup {
            configuration: self.configuration,
            filters: [self.filters[0].model(self.legacy_comb), self.filters[1].model(self.legacy_comb)],
            shape: self.shape,
            offset: self.offset,
            link_resonance: self.link_resonance,
        }
    }

    fn type_setting(&self, which: usize) -> Setting {
        let filter = &self.filters[which];
        Setting {
            category: "",
            name: ["filter 1 type", "filter 2 type"][which],
            value: SettingValue::Choice {
                chosen: calmsynth_dsp::surge::filter_types::menu_place(filter.number).unwrap_or(0),
                options: &MENU_NAMES,
            },
        }
    }

    fn subtype_setting(&self, which: usize) -> Setting {
        let filter = &self.filters[which];
        let options = subtypes_of(filter.number);
        Setting {
            category: "",
            name: ["filter 1 subtype", "filter 2 subtype"][which],
            value: SettingValue::Choice { chosen: filter.subtype.min(options.len() - 1), options },
        }
    }
}

impl Default for SurgeFilterBlock {
    /// Surge's Init patch's filter section: Serial 1, filter 1 a low pass 12 dB at 3 semitones
    /// above 440 Hz (523 Hz), filter 2 off at the same, no resonance, balance, or feedback, the
    /// waveshaper off at 0 dB; the gain and volume at 1, centred, no width.
    fn default() -> Self {
        let filter = |number| BlockFilter { number, subtype: 0, tracking: 0.0, cutoff: 3.0, resonance: 0.0 };
        Self {
            configuration: Configuration::Serial1,
            filters: [filter(fut::LP12), filter(fut::NONE)],
            shape: Shape::None,
            offset: false,
            link_resonance: false,
            legacy_comb: false,
            balance: 0.0,
            feedback: 0.0,
            drive: 0.0,
            gain: 1.0,
            volume: 1.0,
            pan: 0.0,
            width: 0.0,
        }
    }
}

impl ModuleSpec for SurgeFilterBlock {
    fn name(&self) -> &'static str {
        "filters/surge xt/filter block"
    }

    fn short_name(&self) -> &'static str {
        "filter block"
    }

    fn settings(&self) -> Vec<Setting> {
        let configuration = Configuration::ALL.iter().position(|&c| c == self.configuration).unwrap_or(0);
        let tracking = |which: usize| Setting {
            category: "",
            name: ["filter 1 key tracking", "filter 2 key tracking"][which],
            value: SettingValue::Number { value: self.filters[which].tracking, unit: "" },
        };
        vec![
            Setting {
                category: "",
                name: "configuration",
                value: SettingValue::Choice { chosen: configuration, options: CONFIGURATIONS },
            },
            self.type_setting(0),
            self.subtype_setting(0),
            tracking(0),
            self.type_setting(1),
            self.subtype_setting(1),
            tracking(1),
            Setting { category: "", name: "filter 2 offset", value: SettingValue::Switch(self.offset) },
            Setting { category: "", name: "link resonance", value: SettingValue::Switch(self.link_resonance) },
            Setting {
                category: "",
                name: "waveshaper type",
                value: SettingValue::Choice { chosen: self.shape.index(), options: SHAPE_NAMES },
            },
            Setting { category: "", name: "legacy comb tuning", value: SettingValue::Switch(self.legacy_comb) },
        ]
    }

    /// A filter that is off has no subtype or key tracking, and filter 2 off has no offset or
    /// linked resonance; the legacy tuning is only a comb's.
    fn unused_settings(&self) -> Vec<&'static str> {
        let [one, two] = self.filters;
        let mut unused = Vec::new();
        if one.number == fut::NONE {
            unused.push("filter 1 subtype");
            // Filter 2's offset is from filter 1's cutoff, tracking and all.
            if two.number == fut::NONE || !self.offset {
                unused.push("filter 1 key tracking");
            }
        }
        if two.number == fut::NONE {
            unused.extend(["filter 2 subtype", "filter 2 key tracking", "filter 2 offset", "link resonance"]);
        }
        let comb = |f: BlockFilter| matches!(f.number, fut::COMB_POS | fut::COMB_NEG);
        if !comb(one) && !comb(two) {
            unused.push("legacy comb tuning");
        }
        unused
    }

    fn with_setting(&self, name: &str, change: &SettingChange) -> Result<Arc<dyn ModuleSpec>, EditError> {
        let mut changed = *self;
        let which = if name.starts_with("filter 2") { 1 } else { 0 };
        match name {
            "configuration" => changed.configuration = Configuration::ALL[change.choice(CONFIGURATIONS)?],
            "filter 1 type" | "filter 2 type" => {
                let filter = &mut changed.filters[which];
                filter.number = MENU[change.choice(&MENU_NAMES)?].number;
                filter.subtype = filter.subtype.min(subtypes_of(filter.number).len() - 1);
            }
            "filter 1 subtype" | "filter 2 subtype" => {
                let filter = &mut changed.filters[which];
                filter.subtype = change.choice(subtypes_of(filter.number))?;
            }
            "filter 1 key tracking" | "filter 2 key tracking" => changed.filters[which].tracking = change.number()?,
            "filter 2 offset" => changed.offset = change.switch()?,
            "link resonance" => changed.link_resonance = change.switch()?,
            "waveshaper type" => {
                changed.shape = Shape::of_index(change.choice(SHAPE_NAMES)?).ok_or(EditError::OutOfRange)?
            }
            "legacy comb tuning" => changed.legacy_comb = change.switch()?,
            _ => return Err(EditError::NoSuchSetting),
        }
        Ok(Arc::new(changed))
    }

    fn own_inputs(&self) -> Vec<Input> {
        let [one, two] = self.filters;
        let cutoff = |name, filter: BlockFilter, used: bool| {
            Input::pitch(name, filter.cutoff, filter.tracking)
                .range(-60.0, 70.0)
                .depth(-24.0, 24.0)
                .nudged_by(1.0)
                .used(used)
        };
        let resonance = |name, filter: BlockFilter, used: bool| {
            Input::parameter(name, filter.resonance, Combines::Adds).depth(0.0, 0.25).nudged_by(0.05).used(used)
        };
        let (on1, on2) = (one.number != fut::NONE, two.number != fut::NONE);
        let stereo = matches!(self.configuration, Configuration::Stereo | Configuration::Wide);
        let feeds_back = self.configuration != Configuration::Serial1;
        // The balance mixes in nothing where the stages it mixes are all left out: Serial 3's
        // first mix goes with filter 1 and the shaper, its second is never heard, and Wide's
        // second goes with filter 2.
        let shaped = self.shape != Shape::None;
        let balanced = match self.configuration {
            Configuration::Serial3 => on1 || shaped,
            Configuration::Wide => on1 || shaped || on2,
            _ => true,
        };
        vec![
            Input::audio("to filter 1"),
            Input::audio("to filter 2"),
            // Filter 2's offset is from filter 1's cutoff, and its linked resonance is filter
            // 1's, so filter 2 reads them with filter 1 off.
            cutoff("cutoff 1", one, on1 || (on2 && self.offset)),
            resonance("resonance 1", one, on1 || (on2 && self.link_resonance)),
            cutoff("cutoff 2", two, on2),
            resonance("resonance 2", two, on2 && !self.link_resonance),
            Input::parameter("balance", self.balance, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(-0.25, 0.25)
                .nudged_by(0.05)
                .used(balanced),
            Input::parameter("feedback", self.feedback, Combines::Adds)
                .range(-4.0, 4.0)
                .depth(0.0, 0.25)
                .nudged_by(0.05)
                .used(feeds_back),
            Input::decibels("drive", self.drive).range(-48.0, 48.0).used(self.shape != Shape::None),
            Input::parameter("gain", self.gain, Combines::Multiplies),
            Input::parameter("volume", self.volume, Combines::Multiplies),
            Input::parameter("pan", self.pan, Combines::Adds).range(-1.0, 1.0).depth(-0.25, 0.25).nudged_by(0.05),
            Input::parameter("width", self.width, Combines::Adds)
                .range(-1.0, 1.0)
                .depth(-0.25, 0.25)
                .nudged_by(0.05)
                .used(stereo),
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
        Each::<BlockVoice>::memory(voices) + voices * FilterBlock::memory(&self.setup())
    }

    fn build(&self, config: &EngineConfig, numbering: Numbering) -> Box<dyn Module> {
        let setup = self.setup();
        let factor = config.beyond(Factor::Two);
        let rate = (config.sample_rate * factor.times() as f64) as f32;
        Each::build(numbering.count, || BlockVoice {
            block: FilterBlock::new(setup, rate),
            factor,
            raisers: [Raiser::default(); 2],
            lowerers: [Lowerer::default(); 2],
        })
    }
}

struct BlockVoice {
    /// What is left of Surge's twice the rate: one within a flow at 2x (docs/engine/flows.md,
    /// section 9.4).
    factor: Factor,
    block: FilterBlock,
    raisers: [Raiser; 2],
    lowerers: [Lowerer; 2],
}

impl Voice for BlockVoice {
    fn process(&mut self, _: &Note, inputs: VoiceInputs<'_>, mut outputs: VoiceOutputs<'_>) {
        type M = SurgeFilterBlock;
        let one = inputs.stereo(M::FILTER_1);
        let two = inputs.stereo(M::FILTER_2);
        let cutoff = [inputs.stereo(M::CUTOFF_1), inputs.stereo(M::CUTOFF_2)];
        let resonance = [inputs.mono(M::RESONANCE_1), inputs.mono(M::RESONANCE_2)];
        let balance = inputs.mono(M::BALANCE);
        let feedback = inputs.mono(M::FEEDBACK);
        let drive = inputs.mono(M::DRIVE);
        let gain = inputs.mono(M::GAIN);
        let volume = inputs.mono(M::VOLUME);
        let pan = inputs.mono(M::PAN);
        let width = inputs.mono(M::WIDTH);
        let wide = self.block.setup().configuration == Configuration::Wide;
        let [left, right] = outputs.stereo(0);
        for at in 0..left.len() {
            // Surge's DL and DR.
            let (dl, dr) = if wide {
                (one[0][at], two[1][at])
            } else {
                (0.5 * (one[0][at] + one[1][at]), 0.5 * (two[0][at] + two[1][at]))
            };
            let mut high = [[0.0f32; 2]; 2];
            self.raisers[0].raise(self.factor, dl, &mut high[0]);
            self.raisers[1].raise(self.factor, dr, &mut high[1]);
            let mut heard = [[0.0f32; 2]; 2];
            for k in 0..self.factor.times() {
                if self.block.at_block_start() {
                    self.block.begin_block(&Controls {
                        cutoff: [[cutoff[0][0][at], cutoff[0][1][at]], [cutoff[1][0][at], cutoff[1][1][at]]],
                        resonance: [resonance[0][at], resonance[1][at]],
                        balance: balance[at],
                        feedback: feedback[at],
                        drive: drive[at],
                        gain: gain[at],
                        volume: volume[at],
                        pan: pan[at],
                        width: width[at],
                    });
                }
                let [l, r] = self.block.next(high[0][k], high[1][k]);
                heard[0][k] = l;
                heard[1][k] = r;
            }
            left[at] = self.lowerers[0].lower(self.factor, &mut heard[0]);
            right[at] = self.lowerers[1].lower(self.factor, &mut heard[1]);
        }
    }

    /// A voice let go, or heard again after standing still, begins afresh, as a new voice of
    /// Surge's does.
    fn ended(&mut self) {
        self.block.reset();
        self.raisers = [Raiser::default(); 2];
        self.lowerers = [Lowerer::default(); 2];
    }
}
