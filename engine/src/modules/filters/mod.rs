//! The filters: each a module of its own, in a file of its own. The core filter is clean and may be
//! swept at audio rate; its siblings are filters with a character of their own, most of them
//! Serum's types as its code builds them, for the Serum import, or ported from Surge XT. Beside
//! them are the combs, resonators, and the band splitter, which ring or divide the sound.
//!
//! The cutoffs that follow the keyboard share one law, `tracked`, and one setting for it.

use crate::module::{Combines, Input, Note};
use crate::settings::{Setting, SettingValue};

mod band_reject;
mod chamberlin;
mod comb;
mod comb_reverb;
mod cytomic_svf;
mod digital_ladder;
mod diode_ladder;
mod disperser;
mod distorted_comb;
mod eq;
mod feedback_comb;
mod filter;
mod filter_table;
mod formant;
mod korg_35;
mod ladder;
mod legacy_ladder;
mod looped_low_pass;
mod obxd;
mod resonator;
mod ring_modulator;
mod saturating_ladder;
mod scream;
pub(super) mod splitter;
mod stage_phaser;
mod static_phaser;
mod string;
mod superfilter;
mod surge_unit;
mod sxt_comb;
mod sxt_filter;
mod sxt_sample_and_hold;
mod tri_pole;
mod tube;
mod vintage_ladder;
mod vowel_filter;
mod warp_filter;

pub use band_reject::BandReject;
pub use chamberlin::ChamberlinFilter;
pub use comb::Comb;
pub use comb_reverb::CombReverbFilter;
pub use cytomic_svf::{CascadeSvfFilter, FastSvfFilter};
pub use digital_ladder::DigitalLadderFilter;
pub use diode_ladder::DiodeLadder;
pub use disperser::Disperser;
pub use distorted_comb::DistortedCombFilter;
pub use eq::EqBand;
pub use feedback_comb::FeedbackCombFilter;
pub use filter::Filter;
pub use filter_table::{FilterTable, default_table as default_filter_table};
pub use formant::Formant;
pub use korg_35::Korg35;
pub use ladder::Ladder;
pub use legacy_ladder::LegacyLadder;
pub use looped_low_pass::LoopedLowPassFilter;
pub use obxd::{ObxdFilter, ObxdPoles};
pub use resonator::{ModeFormula, Resonator, ResonatorKind};
pub use ring_modulator::RingModulator;
pub use saturating_ladder::SaturatingLadderFilter;
pub use scream::ScreamFilter;
pub use splitter::Splitter;
pub use stage_phaser::StagePhaserFilter;
pub use static_phaser::StaticPhaser;
pub use string::{MOST_STRINGS, StringResonator};
pub use superfilter::{Band as SuperfilterBand, Superfilter};
pub use sxt_comb::SurgeComb;
pub use sxt_filter::SurgeFilter;
pub use sxt_sample_and_hold::SurgeSampleAndHold;
pub use tri_pole::TriPoleFilter;
pub use tube::Tube;
pub use vintage_ladder::VintageLadder;
pub use vowel_filter::VowelFilter;
pub use warp_filter::WarpFilter;

/// The key-tracking scale of a cutoff: 1 with none, and (note / 440) ^ tracking otherwise, so that
/// the cutoff is where it rests for the A at 440 Hz and at a tracking of 1 an octave up doubles it.
pub(crate) fn tracked(note: &Note, tracking: f64) -> f32 {
    if tracking == 0.0 { 1.0 } else { (note.frequency / 440.0).powf(tracking) as f32 }
}

/// The inputs of the filters ported from Surge XT: their cutoff as the core filter's, and their
/// resonance, 0 to 1.
fn analog_inputs(cutoff: f32, resonance: f32) -> Vec<Input> {
    vec![
        Input::audio("audio"),
        Input::stereo_parameter("cutoff", cutoff, Combines::Adds).unit("Hz").depth(0.0, 1000.0).nudged_by(50.0),
        Input::parameter("resonance", resonance, Combines::Adds).depth(0.0, 0.25).nudged_by(0.05),
    ]
}

/// The key tracking setting, a number: how far the cutoff follows the keyboard, by `tracked`.
pub(crate) fn tracking_setting(tracking: f64) -> Setting {
    Setting { category: "", name: "key tracking", value: SettingValue::Number { value: tracking, unit: "" } }
}
