//! Filters.

use crate::module::{Combines, Input, Note};
use crate::settings::{Setting, SettingValue};

mod chamberlin;
mod comb;
mod comb_reverb;
mod digital_ladder;
mod diode_ladder;
mod disperser;
mod distorted_comb;
mod eq;
mod feedback_comb;
mod filter;
mod formant;
mod korg_35;
mod ladder;
mod looped_low_pass;
mod resonator;
mod ring_modulator;
mod saturating_ladder;
mod scream;
pub(super) mod splitter;
mod stage_phaser;
mod static_phaser;
mod string;
mod tube;
mod vowel_filter;

pub use chamberlin::ChamberlinFilter;
pub use comb::Comb;
pub use comb_reverb::CombReverbFilter;
pub use digital_ladder::DigitalLadderFilter;
pub use diode_ladder::DiodeLadder;
pub use disperser::Disperser;
pub use distorted_comb::DistortedCombFilter;
pub use eq::EqBand;
pub use feedback_comb::FeedbackCombFilter;
pub use filter::Filter;
pub use formant::Formant;
pub use korg_35::Korg35;
pub use ladder::Ladder;
pub use looped_low_pass::LoopedLowPassFilter;
pub use resonator::{ModeFormula, Resonator, ResonatorKind};
pub use ring_modulator::RingModulator;
pub use saturating_ladder::SaturatingLadderFilter;
pub use scream::ScreamFilter;
pub use splitter::Splitter;
pub use stage_phaser::StagePhaserFilter;
pub use static_phaser::StaticPhaser;
pub use string::{MOST_STRINGS, StringResonator};
pub use tube::Tube;
pub use vowel_filter::VowelFilter;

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
