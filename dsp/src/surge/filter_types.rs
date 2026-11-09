//! Every filter type of Surge XT's, as one thing a voice can hold: Surge's types and subtypes as
//! its sst-filters FilterConfiguration.h numbers and names them, its filter menu's order
//! (surge's FilterConfiguration.h, FilterSelectorMapper), and a [`FilterUnit`], one channel of any
//! of them stepped a sample at a time at twice the host's rate with Surge's coefficients made once
//! a block of 64 and slid across it (GPL-3.0-or-later; CREDITS.md, section 1).
//!
//! The arithmetic is each family's own file: the standard filters (filter.rs), the comb and the
//! sample and hold (comb.rs), the ladders (ladders.rs), the OB-Xd and Xpander (obxd.rs), the warps
//! (warp.rs), the tri-pole (tripole.rs), the Cytomic SVFs (cytomic.rs), the K35 and diode ladder
//! (analog_filters.rs). The first three families run as filter.rs's `Channel` runs them, the rest
//! as filter_unit.rs's `Stepper`; both take a block's controls where it begins and step the
//! coefficients along a line inside the unit, as Surge's QuadFilterUnit does. A [`FilterUnit`]
//! holds whichever one its [`Model`] wants, so a module or Surge's filter block can hold one of
//! any type and change it by a setting. Raising the sound to twice the rate and bringing it down
//! again are the module's, at its edge.
//!
//! [`Model::of_surge`] turns Surge's type and subtype numbers into a model as Surge's
//! FilterCoefficientMaker::MakeCoeffs and GetQFPtrFilterUnit pick them, so an importer can hand
//! over the numbers in a preset as they are.
//!
//! Where it differs from Surge: nothing but what each family's file lists. Surge's scene hands its
//! filters no extra controls (MakeCoeffs's extra is 0 there), so the Fast SVF's bell and shelves,
//! whose gain is the extra, are played by the filter block as Surge's scene plays them: the bell
//! with its amplitude held at 0.001 and the shelves at an amplitude of 0, that is a high pass (low
//! shelf) and a low pass (high shelf).
//!
//! Tested below: every type and subtype of Surge's menu makes a unit that passes sound and stays
//! finite, the menu holds every type but the cascades once, and each type's subtype count is
//! Surge's.

use super::analog_filters::{DiodeSetup, DiodeState, K35Setup, K35State};
use super::comb::{Comb, SampleAndHold};
use super::cytomic::{CascadeMode, CascadeSetup, CascadeState, SvfMode, SvfState};
use super::filter::{Channel, Standard, StandardFilter};
use super::filter_unit::{Controls, Stepper};
use super::ladders::{LegacyLadder, VintageLadder};
use super::obxd::{FourPoleMode, Obxd, ObxdState, TwoPoleMode};
use super::tripole::{TriPoleMode, TriPoleSetup, TriPoleState};
use super::warp::{Saturator, Warp, WarpResponse, WarpSetup, WarpState};

/// Surge's filter types by number, sst-filters' `FilterType`.
pub mod fut {
    pub const NONE: usize = 0;
    pub const LP12: usize = 1;
    pub const LP24: usize = 2;
    pub const LPMOOG: usize = 3;
    pub const HP12: usize = 4;
    pub const HP24: usize = 5;
    pub const BP12: usize = 6;
    pub const NOTCH12: usize = 7;
    pub const COMB_POS: usize = 8;
    pub const SNH: usize = 9;
    pub const VINTAGE_LADDER: usize = 10;
    pub const OBXD_2POLE_LP: usize = 11;
    pub const OBXD_4POLE: usize = 12;
    pub const K35_LP: usize = 13;
    pub const K35_HP: usize = 14;
    pub const DIODE: usize = 15;
    pub const CUTOFFWARP_LP: usize = 16;
    pub const CUTOFFWARP_HP: usize = 17;
    pub const CUTOFFWARP_N: usize = 18;
    pub const CUTOFFWARP_BP: usize = 19;
    pub const OBXD_2POLE_HP: usize = 20;
    pub const OBXD_2POLE_N: usize = 21;
    pub const OBXD_2POLE_BP: usize = 22;
    pub const BP24: usize = 23;
    pub const NOTCH24: usize = 24;
    pub const COMB_NEG: usize = 25;
    pub const APF: usize = 26;
    pub const CUTOFFWARP_AP: usize = 27;
    pub const RESONANCEWARP_LP: usize = 28;
    pub const RESONANCEWARP_HP: usize = 29;
    pub const RESONANCEWARP_N: usize = 30;
    pub const RESONANCEWARP_BP: usize = 31;
    pub const RESONANCEWARP_AP: usize = 32;
    pub const TRIPOLE: usize = 33;
    pub const CYTOMIC_SVF: usize = 34;
    pub const OBXD_XPANDER: usize = 35;
    pub const CASCADE_LP: usize = 36;
    pub const CASCADE_HP: usize = 37;
    pub const CASCADE_BP: usize = 38;
    pub const CASCADE_N: usize = 39;
    pub const CASCADE_PK: usize = 40;
    pub const CASCADE_AP: usize = 41;
    /// How many there are, Surge's num_filter_types.
    pub const COUNT: usize = 42;
}

const NO_SUBTYPES: &[&str] = &["standard"];
const DEF_SUBTYPES: &[&str] = &["standard", "driven", "clean"];
const BP12_SUBTYPES: &[&str] = &["standard", "driven", "clean", "driven (legacy)", "clean (legacy)"];
const NOTCH_SUBTYPES: &[&str] = &["standard", "mild"];
const COMB_SUBTYPES: &[&str] = &["50% wet", "100% wet"];
const LADDER_SUBTYPES: &[&str] = &["6 dB", "12 dB", "18 dB", "24 dB"];
const VINTAGE_SUBTYPES: &[&str] =
    &["type 1", "type 1 compensated", "type 2", "type 2 compensated", "type 3", "type 3 compensated"];
const OBXD_2POLE_SUBTYPES: &[&str] = &["standard", "pushed"];
const OBXD_4POLE_SUBTYPES: &[&str] = &["6 dB", "12 dB", "18 dB", "24 dB", "24 dB (legacy)"];
const K35_SUBTYPES: &[&str] =
    &["no saturation", "mild saturation", "moderate saturation", "heavy saturation", "extreme saturation"];
const CUTOFF_WARP_SUBTYPES: &[&str] = &[
    "1 stage tanh",
    "2 stages tanh",
    "3 stages tanh",
    "4 stages tanh",
    "1 stage soft clip",
    "2 stages soft clip",
    "3 stages soft clip",
    "4 stages soft clip",
    "1 stage OJD",
    "2 stages OJD",
    "3 stages OJD",
    "4 stages OJD",
];
const RESONANCE_WARP_SUBTYPES: &[&str] = &[
    "1 stage tanh",
    "2 stages tanh",
    "3 stages tanh",
    "4 stages tanh",
    "1 stage soft clip",
    "2 stages soft clip",
    "3 stages soft clip",
    "4 stages soft clip",
];
const TRIPOLE_SUBTYPES: &[&str] = &[
    "low low low, first stage",
    "low high low, first stage",
    "high low high, first stage",
    "high high high, first stage",
    "low low low, second stage",
    "low high low, second stage",
    "high low high, second stage",
    "high high high, second stage",
    "low low low, third stage",
    "low high low, third stage",
    "high low high, third stage",
    "high high high, third stage",
];
const CYTOMIC_SUBTYPES: &[&str] =
    &["low pass", "high pass", "band pass", "notch", "peak", "allpass", "bell", "low shelf", "high shelf"];
const XPANDER_SUBTYPES: &[&str] = &[
    "LP1", "LP2", "LP3", "LP4", "HP1", "HP2", "HP3", "BP2", "BP4", "N2", "PH3", "HP2+LP1", "HP3+LP1", "N2+LP1",
    "PH3+LP1",
];
const CASCADE_LP_SUBTYPES: &[&str] = &["standard", "driven", "compensated", "driven compensated"];
const CASCADE_SUBTYPES: &[&str] = &["standard", "driven"];

/// One of Surge's filter types: its number, its name here, and its subtypes' names, each in the
/// place of its number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurgeType {
    pub number: usize,
    pub name: &'static str,
    pub subtypes: &'static [&'static str],
}

const fn t(number: usize, name: &'static str, subtypes: &'static [&'static str]) -> SurgeType {
    SurgeType { number, name, subtypes }
}

/// Surge's filter menu, in its order (its FilterSelectorMapper): off, then the low passes, band
/// passes, high passes, notches, multis, and effects. The cascade SVFs are in sst-filters but not
/// in Surge's menu, so no Surge patch names them, and they are not here.
pub const MENU: [SurgeType; 36] = [
    t(fut::NONE, "off", NO_SUBTYPES),
    t(fut::LP12, "low pass 12 dB", DEF_SUBTYPES),
    t(fut::LP24, "low pass 24 dB", DEF_SUBTYPES),
    t(fut::LPMOOG, "low pass legacy ladder", LADDER_SUBTYPES),
    t(fut::VINTAGE_LADDER, "low pass vintage ladder", VINTAGE_SUBTYPES),
    t(fut::K35_LP, "low pass K35", K35_SUBTYPES),
    t(fut::DIODE, "low pass diode ladder", LADDER_SUBTYPES),
    t(fut::OBXD_2POLE_LP, "low pass OB-Xd 12 dB", OBXD_2POLE_SUBTYPES),
    t(fut::OBXD_4POLE, "low pass OB-Xd 24 dB", OBXD_4POLE_SUBTYPES),
    t(fut::CUTOFFWARP_LP, "low pass cutoff warp", CUTOFF_WARP_SUBTYPES),
    t(fut::RESONANCEWARP_LP, "low pass resonance warp", RESONANCE_WARP_SUBTYPES),
    t(fut::BP12, "band pass 12 dB", BP12_SUBTYPES),
    t(fut::BP24, "band pass 24 dB", DEF_SUBTYPES),
    t(fut::OBXD_2POLE_BP, "band pass OB-Xd 12 dB", OBXD_2POLE_SUBTYPES),
    t(fut::CUTOFFWARP_BP, "band pass cutoff warp", CUTOFF_WARP_SUBTYPES),
    t(fut::RESONANCEWARP_BP, "band pass resonance warp", RESONANCE_WARP_SUBTYPES),
    t(fut::HP12, "high pass 12 dB", DEF_SUBTYPES),
    t(fut::HP24, "high pass 24 dB", DEF_SUBTYPES),
    t(fut::K35_HP, "high pass K35", K35_SUBTYPES),
    t(fut::OBXD_2POLE_HP, "high pass OB-Xd 12 dB", OBXD_2POLE_SUBTYPES),
    t(fut::CUTOFFWARP_HP, "high pass cutoff warp", CUTOFF_WARP_SUBTYPES),
    t(fut::RESONANCEWARP_HP, "high pass resonance warp", RESONANCE_WARP_SUBTYPES),
    t(fut::NOTCH12, "notch 12 dB", NOTCH_SUBTYPES),
    t(fut::NOTCH24, "notch 24 dB", NOTCH_SUBTYPES),
    t(fut::OBXD_2POLE_N, "notch OB-Xd 12 dB", OBXD_2POLE_SUBTYPES),
    t(fut::CUTOFFWARP_N, "notch cutoff warp", CUTOFF_WARP_SUBTYPES),
    t(fut::RESONANCEWARP_N, "notch resonance warp", RESONANCE_WARP_SUBTYPES),
    t(fut::CYTOMIC_SVF, "multi fast SVF", CYTOMIC_SUBTYPES),
    t(fut::TRIPOLE, "multi tri-pole", TRIPOLE_SUBTYPES),
    t(fut::OBXD_XPANDER, "multi Xpander", XPANDER_SUBTYPES),
    t(fut::APF, "allpass", NO_SUBTYPES),
    t(fut::CUTOFFWARP_AP, "cutoff warp allpass", CUTOFF_WARP_SUBTYPES),
    t(fut::RESONANCEWARP_AP, "resonance warp allpass", RESONANCE_WARP_SUBTYPES),
    t(fut::COMB_POS, "comb +", COMB_SUBTYPES),
    t(fut::COMB_NEG, "comb -", COMB_SUBTYPES),
    t(fut::SNH, "sample and hold", NO_SUBTYPES),
];

/// The menu's names in order, as a choice's options.
pub const MENU_NAMES: [&str; 36] = {
    let mut names = [""; 36];
    let mut i = 0;
    while i < 36 {
        names[i] = MENU[i].name;
        i += 1;
    }
    names
};

/// The place in [`MENU`] of Surge's type number, or nothing for a number past its menu.
pub fn menu_place(number: usize) -> Option<usize> {
    MENU.iter().position(|t| t.number == number)
}

/// The subtypes Surge's type has, as named; a type without any has one, "standard", as Surge
/// stores 0.
pub fn subtypes_of(number: usize) -> &'static [&'static str] {
    match number {
        fut::CASCADE_LP => CASCADE_LP_SUBTYPES,
        fut::CASCADE_HP..=fut::CASCADE_AP => CASCADE_SUBTYPES,
        _ => menu_place(number).map_or(NO_SUBTYPES, |p| MENU[p].subtypes),
    }
}

/// Which filter a unit is, and how it is set: a family's own setup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Model {
    Standard(StandardFilter),
    Comb(Comb),
    SampleAndHold,
    LegacyLadder(LegacyLadder),
    VintageLadder(VintageLadder),
    Obxd(Obxd),
    Warp(WarpSetup),
    TriPole(TriPoleSetup),
    FastSvf(SvfMode),
    CascadeSvf(CascadeSetup),
    K35(K35Setup),
    Diode(DiodeSetup),
}

impl Model {
    /// The filter of Surge's type and subtype numbers, as Surge's coefficient maker and unit
    /// pointer pick it; nothing for Off (or a number past Surge's). A subtype past the type's last
    /// is taken as its last. `legacy_comb` is a patch of Surge's before 1.8, whose combs are tuned
    /// six samples short (its `correctlyTuneCombFilter` false).
    pub fn of_surge(number: usize, subtype: usize, legacy_comb: bool) -> Option<Model> {
        let subtype = subtype.min(subtypes_of(number).len() - 1);
        let standard = |kind| Some(Model::Standard(StandardFilter::new(kind, subtype)));
        let obxd2 = |mode| Some(Model::Obxd(Obxd::TwoPole(mode, subtype == 1)));
        let warp = |warp, response| {
            let saturator = match (warp, subtype / 4) {
                (_, 0) => Saturator::Tanh,
                (_, 1) => Saturator::SoftClip,
                _ => Saturator::Ojd,
            };
            Some(Model::Warp(WarpSetup { warp, response, stages: subtype % 4 + 1, saturator }))
        };
        let cascade = |mode| {
            let driven = subtype & 1 == 1;
            let compensated = mode == CascadeMode::LowPass && subtype & 2 == 2;
            Some(Model::CascadeSvf(CascadeSetup { mode, driven, compensated }))
        };
        use FourPoleMode::*;
        match number {
            fut::LP12 => standard(Standard::Lp12),
            fut::LP24 => standard(Standard::Lp24),
            fut::HP12 => standard(Standard::Hp12),
            fut::HP24 => standard(Standard::Hp24),
            fut::BP12 => standard(Standard::Bp12),
            fut::BP24 => standard(Standard::Bp24),
            fut::NOTCH12 => standard(Standard::Notch12),
            fut::NOTCH24 => standard(Standard::Notch24),
            fut::APF => standard(Standard::Allpass),
            fut::LPMOOG => Some(Model::LegacyLadder(LegacyLadder { subtype })),
            fut::COMB_POS | fut::COMB_NEG => Some(Model::Comb(Comb {
                negative: number == fut::COMB_NEG,
                all_wet: subtype == 1,
                legacy_tuning: legacy_comb,
            })),
            fut::SNH => Some(Model::SampleAndHold),
            fut::VINTAGE_LADDER => Some(Model::VintageLadder(VintageLadder::of_subtype(subtype))),
            fut::OBXD_2POLE_LP => obxd2(TwoPoleMode::LowPass),
            fut::OBXD_2POLE_BP => obxd2(TwoPoleMode::BandPass),
            fut::OBXD_2POLE_HP => obxd2(TwoPoleMode::HighPass),
            fut::OBXD_2POLE_N => obxd2(TwoPoleMode::Notch),
            fut::OBXD_4POLE => Some(Model::Obxd(Obxd::FourPole([Lp6, Lp12, Lp18, Lp24, Lp24Broken][subtype]))),
            fut::OBXD_XPANDER => Some(Model::Obxd(Obxd::FourPole(
                [Lp6, Lp12, Lp18, Lp24, Hp1, Hp2, Hp3, Bp2, Bp4, N2, Ph3, Hp2Lp1, Hp3Lp1, N2Lp1, Ph3Lp1][subtype],
            ))),
            fut::K35_LP => Some(Model::K35(K35Setup::of_subtype(true, subtype))),
            fut::K35_HP => Some(Model::K35(K35Setup::of_subtype(false, subtype))),
            fut::DIODE => Some(Model::Diode(DiodeSetup { poles: subtype + 1 })),
            fut::CUTOFFWARP_LP => warp(Warp::Cutoff, WarpResponse::LowPass),
            fut::CUTOFFWARP_HP => warp(Warp::Cutoff, WarpResponse::HighPass),
            fut::CUTOFFWARP_N => warp(Warp::Cutoff, WarpResponse::Notch),
            fut::CUTOFFWARP_BP => warp(Warp::Cutoff, WarpResponse::BandPass),
            fut::CUTOFFWARP_AP => warp(Warp::Cutoff, WarpResponse::AllPass),
            fut::RESONANCEWARP_LP => warp(Warp::Resonance, WarpResponse::LowPass),
            fut::RESONANCEWARP_HP => warp(Warp::Resonance, WarpResponse::HighPass),
            fut::RESONANCEWARP_N => warp(Warp::Resonance, WarpResponse::Notch),
            fut::RESONANCEWARP_BP => warp(Warp::Resonance, WarpResponse::BandPass),
            fut::RESONANCEWARP_AP => warp(Warp::Resonance, WarpResponse::AllPass),
            fut::TRIPOLE => Some(Model::TriPole(TriPoleSetup {
                mode: [
                    TriPoleMode::LowLowLow,
                    TriPoleMode::LowHighLow,
                    TriPoleMode::HighLowHigh,
                    TriPoleMode::HighHighHigh,
                ][subtype % 4],
                output: subtype / 4 + 1,
            })),
            fut::CYTOMIC_SVF => Some(Model::FastSvf(
                [
                    SvfMode::LowPass,
                    SvfMode::HighPass,
                    SvfMode::BandPass,
                    SvfMode::Notch,
                    SvfMode::Peak,
                    SvfMode::AllPass,
                    SvfMode::Bell,
                    SvfMode::LowShelf,
                    SvfMode::HighShelf,
                ][subtype],
            )),
            fut::CASCADE_LP => cascade(CascadeMode::LowPass),
            fut::CASCADE_HP => cascade(CascadeMode::HighPass),
            fut::CASCADE_BP => cascade(CascadeMode::BandPass),
            fut::CASCADE_N => cascade(CascadeMode::Notch),
            fut::CASCADE_PK => cascade(CascadeMode::Peak),
            fut::CASCADE_AP => cascade(CascadeMode::AllPass),
            _ => None,
        }
    }
}

/// One channel of a Surge filter of any type, or none, at twice the host's rate.
#[derive(Clone, Debug)]
pub enum FilterUnit {
    Off,
    Standard(Channel<StandardFilter>),
    Comb(Channel<Comb>),
    SampleAndHold(Channel<SampleAndHold>),
    LegacyLadder(Channel<LegacyLadder>),
    VintageLadder(Channel<VintageLadder>),
    Obxd(Stepper<ObxdState>),
    Warp(Stepper<WarpState>),
    TriPole(Stepper<TriPoleState>),
    FastSvf(Stepper<SvfState>),
    CascadeSvf(Stepper<CascadeState>),
    K35(Stepper<K35State>),
    Diode(Stepper<DiodeState>),
}

impl FilterUnit {
    /// A unit of `model` (none, for Off) at rest, running at `rate`, twice the host's. Allocates
    /// the comb's delay line, [`FilterUnit::memory`] bytes.
    pub fn new(model: Option<Model>, rate: f32) -> Self {
        let Some(model) = model else { return Self::Off };
        match model {
            Model::Standard(d) => Self::Standard(Channel::new(d, rate)),
            Model::Comb(d) => Self::Comb(Channel::new(d, rate)),
            Model::SampleAndHold => Self::SampleAndHold(Channel::new(SampleAndHold, rate)),
            Model::LegacyLadder(d) => Self::LegacyLadder(Channel::new(d, rate)),
            Model::VintageLadder(d) => Self::VintageLadder(Channel::new(d, rate)),
            Model::Obxd(s) => Self::Obxd(Stepper::new(s, rate)),
            Model::Warp(s) => Self::Warp(Stepper::new(s, rate)),
            Model::TriPole(s) => Self::TriPole(Stepper::new(s, rate)),
            Model::FastSvf(s) => Self::FastSvf(Stepper::new(s, rate)),
            Model::CascadeSvf(s) => Self::CascadeSvf(Stepper::new(s, rate)),
            Model::K35(s) => Self::K35(Stepper::new(s, rate)),
            Model::Diode(s) => Self::Diode(Stepper::new(s, rate)),
        }
    }

    /// Bytes [`FilterUnit::new`] allocates for `model`.
    pub const fn memory(model: Option<Model>) -> usize {
        match model {
            Some(Model::Comb(_)) => Channel::<Comb>::memory(),
            _ => 0,
        }
    }

    /// Whether it is Off, passing nothing through a filter.
    pub fn is_off(&self) -> bool {
        matches!(self, Self::Off)
    }

    /// At rest again, as a new voice's filter is, without allocating.
    pub fn reset(&mut self) {
        match self {
            Self::Off => {}
            Self::Standard(c) => c.reset(),
            Self::Comb(c) => c.reset(),
            Self::SampleAndHold(c) => c.reset(),
            Self::LegacyLadder(c) => c.reset(),
            Self::VintageLadder(c) => c.reset(),
            Self::Obxd(s) => s.reset(),
            Self::Warp(s) => s.reset(),
            Self::TriPole(s) => s.reset(),
            Self::FastSvf(s) => s.reset(),
            Self::CascadeSvf(s) => s.reset(),
            Self::K35(s) => s.reset(),
            Self::Diode(s) => s.reset(),
        }
    }

    /// One sample at twice the host's rate; `controls` are taken where a block begins (the cutoff
    /// in hertz, the resonance 0 to 1, and the extra control of those that have one). Off passes
    /// the sound as it is.
    #[inline]
    pub fn next(&mut self, x: f32, controls: Controls) -> f32 {
        let Controls { hertz, resonance, .. } = controls;
        match self {
            Self::Off => x,
            Self::Standard(c) => c.next(x, hertz, resonance),
            Self::Comb(c) => c.next(x, hertz, resonance),
            Self::SampleAndHold(c) => c.next(x, hertz, resonance),
            Self::LegacyLadder(c) => c.next(x, hertz, resonance),
            Self::VintageLadder(c) => c.next(x, hertz, resonance),
            Self::Obxd(s) => s.next(x, controls),
            Self::Warp(s) => s.next(x, controls),
            Self::TriPole(s) => s.next(x, controls),
            Self::FastSvf(s) => s.next(x, controls),
            Self::CascadeSvf(s) => s.next(x, controls),
            Self::K35(s) => s.next(x, controls),
            Self::Diode(s) => s.next(x, controls),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_holds_every_type_but_the_cascades_once() {
        for number in 0..fut::CASCADE_LP {
            assert_eq!(MENU.iter().filter(|t| t.number == number).count(), 1, "{number}");
        }
        let mut names = MENU_NAMES.to_vec();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), MENU.len());
    }

    /// Surge's fut_subcount, a type without subtypes counted as one.
    #[test]
    fn each_type_has_surges_subtypes() {
        let counts = [
            0, 3, 3, 4, 3, 3, 5, 2, 2, 0, 6, 2, 5, 5, 5, 4, 12, 12, 12, 12, 2, 2, 2, 3, 2, 2, 0, 12, 8, 8, 8, 8, 8, 12,
            9, 15, 4, 2, 2, 2, 2, 2,
        ];
        for (number, &count) in counts.iter().enumerate() {
            assert_eq!(subtypes_of(number).len(), count.max(1), "{number}");
        }
    }

    /// Every type and subtype makes a unit that passes a low and a high sine through and stays finite, with
    /// resonance; Off makes none and passes the sound.
    #[test]
    fn every_type_and_subtype_plays() {
        assert!(Model::of_surge(fut::NONE, 0, false).is_none());
        let rate = 96_000.0;
        for number in 1..fut::COUNT {
            for subtype in 0..subtypes_of(number).len() {
                let model = Model::of_surge(number, subtype, false);
                assert!(model.is_some(), "{number} {subtype}");
                let mut unit = FilterUnit::new(model, rate);
                let mut power = 0.0f64;
                for k in 0..9600 {
                    let phase = std::f32::consts::TAU * k as f32 / rate;
                    let x = 0.25 * (300.0 * phase).sin() + 0.25 * (4000.0 * phase).sin();
                    let controls = Controls { hertz: 1000.0, resonance: 0.5, extra: 0.0 };
                    let y = unit.next(x, controls);
                    assert!(y.is_finite(), "{number} {subtype}");
                    if k > 4800 {
                        power += f64::from(y * y);
                    }
                }
                assert!(power > 1e-6, "{number} {subtype} is silent");
            }
        }
        let mut off = FilterUnit::new(None, rate);
        assert_eq!(off.next(0.25, Controls { hertz: 1000.0, resonance: 0.0, extra: 0.0 }), 0.25);
    }
}
