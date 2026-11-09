//! Every kind of module the synthesizer has, in one list: what a request names it by, what it is
//! called, whether the player may insert one, and how a new one is made. The plugin's catalogue,
//! the patch file's blanks, and the tests every kind is held to all read it, so that a new kind is
//! added here once and nowhere else.

use std::sync::{Arc, OnceLock};

use calmsynth_dsp::wavetable::Wavetable;

use crate::module::ModuleSpec;
use crate::modules::{
    CodeModule,
    Alternator, AlternatorOrder, Arpeggiator, BinauralPan, Bow, Breath, BufferGlitch, ChamberlinFilter, Chorus, Comb,
    CombReverbFilter, Comparator, Compressor, Constant, Control, Convolver, Counter, Crusher, DcBlocker, Delay,
    DigitalLadderFilter, DiodeLadder, Disperser, DistortedCombFilter, Distortion, DistortionShape, DryWet, Echo,
    Envelope, EnvelopeMode, EqBand, EqResponse, FeedbackCombFilter, Filter, FilterTable, Flanger, FlipFlop, Flow,
    FmKit, Follower, Formant, FrameInterpolation, FrequencyShifter, Function, Gain, GranularOscillator, Granulator,
    HallReverb, Imager, InstrumentKit, Korg35, Ladder, Logic, LogicOperator, LoopedLowPassFilter, Lorenz, Macro,
    Mallet, Map, Math, MathOperator, MidSideJoin, MidSideSplit, MidiController, MidiNotes, Modulation, Morph, Mseg,
    Multiband, Nimbus, Noise, NoiseColour, NoteSignals, Oscillator, Oversampling, Pan, PhaseInverter, Phaser, Pickup,
    PitchDetector, PitchShifter, PlateReverb, PolySequencer, ProbabilityGate, Probe, QuadChorusEffect, Resonator, ResonatorKind,
    Retrigger, Reverb, Reverb1, Reverb2, RingModulator, SampleAndHold, SaturatingLadderFilter, ScreamFilter,
    ShaperTable, SpectralCompressor, SpectralMatch, Autotune, Splitter, SpreadPhaserEffect, SpringReverb, Stack, StagePhaserFilter,
    StaticPhaser, StepSequencer, StringResonator, SummedVoices, Superfilter, Supertap, SweepFlangerEffect, TapeMachine,
    ThreeBandCompressor, HostInputSignals, TransportSignals, Tube, UnisonEffect, Vocoder, VowelFilter, WavetableOscillator, Width,
    SampleInterleaver, FilterWheel, Whipcrack, SurgeClassic, SurgeEnvelopeModule, SurgeLfo, SurgeFm2, SurgeFm3, SurgeSampleHold, SurgeSine, SurgeWavetable,
    SurgeTwist,
};
use crate::modules::SurgeFilter;
use crate::modules::LegacyLadder;
use crate::modules::VintageLadder;
use crate::modules::SurgeComb;
use crate::modules::SurgeString;
use crate::modules::SurgeSampleAndHold;
use crate::modules::{ObxdFilter, ObxdPoles};
use crate::modules::WarpFilter;
use crate::modules::TriPoleFilter;
use crate::modules::{CascadeSvfFilter, FastSvfFilter};
// Surge XT's EQ and tone effects.
use crate::modules::{SurgeEq, SurgeGraphicEq, SurgeConditioner, SurgeDistortion, SurgeWaveshaperEffect, SurgeExciter, SurgeNeuron, SurgeTreemonster};
use crate::modules::SurgeBonsai;
use crate::modules::{ModePartials, PartialMix, PartialMorph, Sidebands, WavetablePartials};
use crate::modules::{Flutter, Imprint, Intervals, Lag, Loudest, Operators, PartialCompressor, PartialFollower, PartialStack, Phase, Resynthesis};
use crate::modules::{ExcitableMorph, Magnet, NotHarmonic, OtherSpectralDelay, Saturator, SpectralDelay, SyncPartials};
use crate::modules::{Envelopes, Harmonics, Level, Notches, PartialFilter, Render, Spread, Stretch, Tilt};
use crate::settings::{SettingChange, SettingValue};

/// A kind of module, by two names (Rory, 5 November 2026): its shortname, which says what it is
/// everywhere, and its title, which the player's list shows.
#[derive(Clone, Copy)]
pub struct Kind {
    /// Its shortname: where the player's list puts it, then what it is, in lower case, a slash
    /// between each step, as "filters/surge xt/korg 35". It is what the engine calls it
    /// ([`ModuleSpec::name`]), what a saved patch has, and what a request names; no two kinds
    /// have one alike. A new one in a patch is named after its last step, "korg 35 1". The core
    /// modules, never in the list, have no category: "note", "summed voices".
    ///
    /// Moving a kind in the list moves its shortname, and the old one goes into [`RENAMED`], so
    /// that a patch saved before finds it.
    pub key: &'static str,
    /// What the player's list calls it, under its branch: "Korg 35". Two kinds in different
    /// branches may be called alike.
    pub title: &'static str,
    /// Whether the player may insert one. The core modules and modulations are made otherwise.
    pub insertable: bool,
    /// A new one, as it is when inserted.
    pub make: fn() -> Arc<dyn ModuleSpec>,
}

/// The categories of the player's list of kinds, in its order, each the first step of the
/// shortnames of the kinds in it. Kits hold a whole way of making sound
/// (engine/src/modules/kits/); physical is physical modelling, what excites and what rings;
/// flows are docs/engine/flows.md; notes are sources of notes and what works on notes before
/// they are voices; airwindows is every Airwindows effect, from airwin2rack's library
/// (engine/src/modules/airwindows/library.rs); airwindows ports are Airwindows' effects as Surge XT carries them, ported
/// (engine/src/modules/airwindows/); rory's specials are modules made for the fun of them.
/// Within a category, a branch "surge xt" or "serum" holds what was ported from that synth.
pub const CATEGORIES: &[&str] = &[
    "oscillators",
    "kits",
    "physical",
    "additive",
    "filters",
    "distortion",
    "effects",
    "mixing",
    "modulators",
    "logic",
    "notes",
    "flows",
    "airwindows",
    "airwindows ports",
    "debugging",
    "rory's specials",
];

/// What a module the engine calls `name` is, for a player who asks, as [`about`](crate::about)
/// has it; the output is there too, though it is not a kind.
pub fn description_of(name: &str) -> &'static str {
    crate::about::of(name).map_or("", |about| about.text)
}

/// Every kind, in the order the player's list has them. The output is not here: every document
/// makes its own.
pub fn kinds() -> &'static [Kind] {
    static KINDS: &[Kind] = &[
        Kind {
            key: "oscillators/basic waves",
            title: "basic waves",
            insertable: true,
            make: || Arc::new(Oscillator::ratio(1.0)),
        },
        Kind {
            key: "oscillators/wavetable",
            title: "wavetable",
            insertable: true,
            make: || {
                // Crossfaded between frames, as Serum and Vital play a table, so that a table
                // resampled over and over loses its top as Serum's does; and random phases drawn
                // by time, so that each note and each resample draws its own (the header of
                // engine/src/modules/oscillators/wavetable.rs, and its seed_by_time).
                Arc::new(WavetableOscillator {
                    table_name: "sine".into(),
                    interpolation: FrameInterpolation::Crossfade,
                    seed_by_time: true,
                    ..WavetableOscillator::ratio(sine_table(), 1.0)
                })
            },
        },
        Kind {
            key: "oscillators/granular",
            title: "granular",
            insertable: true,
            make: || Arc::new(GranularOscillator::empty()),
        },
        Kind {
            key: "oscillators/sampler",
            title: "sampler",
            insertable: true,
            make: || Arc::new(crate::modules::Sampler::empty()),
        },
        Kind {
            key: "oscillators/mseg",
            title: "MSEG",
            insertable: true,
            make: || Arc::new(Mseg::triangle()),
        },
        Kind {
            key: "oscillators/noise",
            title: "noise",
            insertable: true,
            make: || Arc::new(Noise { colour: NoiseColour::White, stereo: true }),
        },
        Kind {
            key: "oscillators/sample and hold",
            title: "sample and hold",
            insertable: true,
            make: || Arc::new(SampleAndHold::hertz(2.0)),
        },
        Kind {
            key: "oscillators/surge xt/classic",
            title: "classic",
            insertable: true,
            make: || Arc::new(SurgeClassic::default()),
        },
        Kind {
            key: "oscillators/surge xt/modern",
            title: "modern",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeModern::default()),
        },
        Kind {
            key: "oscillators/surge xt/sine",
            title: "sine",
            insertable: true,
            make: || Arc::new(SurgeSine::default()),
        },
        Kind {
            key: "oscillators/surge xt/wavetable",
            title: "wavetable",
            insertable: true,
            make: || Arc::new(SurgeWavetable::new(sine_table(), "sine")),
        },
        Kind {
            key: "oscillators/surge xt/window",
            title: "window",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeWindow::new(sine_table(), "sine")),
        },
        Kind {
            key: "oscillators/surge xt/fm2",
            title: "FM2",
            insertable: true,
            make: || Arc::new(SurgeFm2::default()),
        },
        Kind {
            key: "oscillators/surge xt/fm3",
            title: "FM3",
            insertable: true,
            make: || Arc::new(SurgeFm3::default()),
        },
        Kind {
            key: "oscillators/surge xt/string",
            title: "string",
            insertable: true,
            make: || Arc::new(SurgeString::default()),
        },
        Kind {
            key: "oscillators/surge xt/twist",
            title: "twist",
            insertable: true,
            make: || Arc::new(SurgeTwist::default()),
        },
        Kind {
            key: "oscillators/surge xt/alias",
            title: "alias",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeAlias::default()),
        },
        Kind {
            key: "oscillators/surge xt/s&h noise",
            title: "S&H noise",
            insertable: true,
            make: || Arc::new(SurgeSampleHold::default()),
        },
        Kind {
            key: "oscillators/surge xt/noise",
            title: "noise",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeNoise::default()),
        },
        Kind {
            key: "kits/classic fm",
            title: "classic FM",
            insertable: true,
            make: || Arc::new(FmKit::stack(2)),
        },
        Kind {
            key: "kits/instrument",
            title: "instrument",
            insertable: true,
            make: || Arc::new(InstrumentKit::piano()),
        },
        Kind {
            key: "kits/object-based",
            title: "object-based",
            insertable: true,
            make: || Arc::new(crate::modules::ObjectKit::new()),
        },
        Kind {
            key: "physical/bow",
            title: "bow",
            insertable: true,
            make: || Arc::new(Bow::default()),
        },
        Kind {
            key: "physical/breath",
            title: "breath",
            insertable: true,
            make: || Arc::new(Breath::default()),
        },
        Kind {
            key: "physical/mallet",
            title: "mallet",
            insertable: true,
            make: || Arc::new(Mallet::default()),
        },
        Kind {
            key: "physical/string",
            title: "string",
            insertable: true,
            make: || Arc::new(StringResonator::default()),
        },
        Kind {
            key: "physical/tube",
            title: "tube",
            insertable: true,
            make: || Arc::new(Tube::default()),
        },
        Kind {
            key: "physical/resonator",
            title: "resonator",
            insertable: true,
            make: || Arc::new(Resonator::new(ResonatorKind::Bar, 24)),
        },
        Kind {
            key: "additive/harmonics",
            title: "harmonics",
            insertable: true,
            make: || Arc::new(Harmonics::default()),
        },
        Kind {
            key: "additive/wavetable",
            title: "wavetable",
            insertable: true,
            make: || Arc::new(WavetablePartials::new(default_table(), "wavetable")),
        },
        Kind {
            key: "additive/resynthesis",
            title: "resynthesis",
            insertable: true,
            make: || Arc::new(Resynthesis::default()),
        },
        Kind {
            key: "additive/sync",
            title: "sync",
            insertable: true,
            make: || Arc::new(SyncPartials::default()),
        },
        Kind {
            key: "additive/modes",
            title: "modes",
            insertable: true,
            make: || Arc::new(ModePartials::default()),
        },
        Kind {
            key: "additive/fm synth",
            title: "FM synth",
            insertable: true,
            make: || Arc::new(Operators::default()),
        },
        Kind {
            key: "additive/level",
            title: "level",
            insertable: true,
            make: || Arc::new(Level::default()),
        },
        Kind {
            key: "additive/tilt",
            title: "tilt",
            insertable: true,
            make: || Arc::new(Tilt::default()),
        },
        Kind {
            key: "additive/filter",
            title: "filter",
            insertable: true,
            make: || Arc::new(PartialFilter::default()),
        },
        Kind {
            key: "additive/notches",
            title: "notches",
            insertable: true,
            make: || Arc::new(Notches::default()),
        },
        Kind {
            key: "additive/inharmonicity",
            title: "inharmonicity",
            insertable: true,
            make: || Arc::new(Stretch::default()),
        },
        Kind {
            key: "additive/envelopes",
            title: "envelopes",
            insertable: true,
            make: || Arc::new(Envelopes::default()),
        },
        Kind {
            key: "additive/spread",
            title: "spread",
            insertable: true,
            make: || Arc::new(Spread::default()),
        },
        Kind {
            key: "additive/flutter",
            title: "flutter",
            insertable: true,
            make: || Arc::new(Flutter::default()),
        },
        Kind {
            key: "additive/phase",
            title: "phase",
            insertable: true,
            make: || Arc::new(Phase::default()),
        },
        Kind {
            key: "additive/loudest",
            title: "loudest",
            insertable: true,
            make: || Arc::new(Loudest::default()),
        },
        Kind {
            key: "additive/saturator",
            title: "saturator",
            insertable: true,
            make: || Arc::new(Saturator::default()),
        },
        Kind {
            key: "additive/spectral echo",
            title: "spectral echo",
            insertable: true,
            make: || Arc::new(SpectralDelay::default()),
        },
        Kind {
            key: "additive/pitch changer",
            title: "pitch changer",
            insertable: true,
            make: || Arc::new(NotHarmonic::default()),
        },
        Kind {
            key: "additive/spectral dispersion",
            title: "spectral dispersion",
            insertable: true,
            make: || Arc::new(OtherSpectralDelay::default()),
        },
        Kind {
            key: "additive/magnet",
            title: "magnet",
            insertable: true,
            make: || Arc::new(Magnet::default()),
        },
        Kind {
            key: "additive/lag",
            title: "lag",
            insertable: true,
            make: || Arc::new(Lag::default()),
        },
        Kind {
            key: "additive/compressor",
            title: "compressor",
            insertable: true,
            make: || Arc::new(PartialCompressor::default()),
        },
        Kind {
            key: "additive/stack",
            title: "stack",
            insertable: true,
            make: || Arc::new(PartialStack::default()),
        },
        Kind {
            key: "additive/intervals",
            title: "intervals",
            insertable: true,
            make: || Arc::new(Intervals::default()),
        },
        Kind {
            key: "additive/fm",
            title: "FM",
            insertable: true,
            make: || Arc::new(Sidebands::default()),
        },
        Kind {
            key: "additive/mix",
            title: "mix",
            insertable: true,
            make: || Arc::new(PartialMix),
        },
        Kind {
            key: "additive/morph",
            title: "morph",
            insertable: true,
            make: || Arc::new(PartialMorph::default()),
        },
        Kind {
            key: "additive/auto morph",
            title: "auto morph",
            insertable: true,
            make: || Arc::new(ExcitableMorph::default()),
        },
        Kind {
            key: "additive/vocoder",
            title: "vocoder",
            insertable: true,
            make: || Arc::new(Imprint::default()),
        },
        Kind {
            key: "additive/follower",
            title: "follower",
            insertable: true,
            make: || Arc::new(PartialFollower::default()),
        },
        Kind {
            key: "additive/render",
            title: "render",
            insertable: true,
            make: || Arc::new(Render::default()),
        },
        Kind {
            key: "filters/state variable",
            title: "state variable",
            insertable: true,
            make: || Arc::new(Filter::low_pass(1000.0)),
        },
        Kind {
            key: "filters/ladder",
            title: "ladder",
            insertable: true,
            make: || Arc::new(Ladder::low_pass(1000.0)),
        },
        Kind {
            key: "filters/eq band",
            title: "EQ band",
            insertable: true,
            make: || Arc::new(EqBand { band: EqResponse::Bell, frequency: 1000.0, gain: 0.0, q: 1.0 }),
        },
        Kind {
            key: "filters/band splitter",
            title: "band splitter",
            insertable: true,
            make: || Arc::new(Splitter::new(3)),
        },
        Kind {
            key: "filters/superfilter",
            title: "superfilter",
            insertable: true,
            make: || Arc::new(Superfilter::default()),
        },
        Kind {
            key: "filters/filter table",
            title: "filter table",
            insertable: true,
            make: || Arc::new(FilterTable::default()),
        },
        Kind {
            key: "filters/formant",
            title: "formant",
            insertable: true,
            make: || Arc::new(Formant { vowel: 0.0, shift: 0.0 }),
        },
        Kind {
            key: "filters/disperser",
            title: "disperser",
            insertable: true,
            make: || Arc::new(Disperser::default()),
        },
        Kind {
            key: "filters/static phaser",
            title: "static phaser",
            insertable: true,
            make: || Arc::new(StaticPhaser::default()),
        },
        Kind {
            key: "filters/comb",
            title: "comb",
            insertable: true,
            make: || Arc::new(Comb::default()),
        },
        Kind {
            key: "filters/surge xt/filter",
            title: "filter",
            insertable: true,
            make: || Arc::new(SurgeFilter::default()),
        },
        Kind {
            key: "filters/surge xt/filter block",
            title: "filter block",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeFilterBlock::default()),
        },
        Kind {
            key: "filters/surge xt/low cut",
            title: "low cut",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeLowCut::default()),
        },
        Kind {
            key: "filters/surge xt/comb",
            title: "comb",
            insertable: true,
            make: || Arc::new(SurgeComb::default()),
        },
        Kind {
            key: "filters/surge xt/sample and hold",
            title: "sample and hold",
            insertable: true,
            make: || Arc::new(SurgeSampleAndHold::default()),
        },
        Kind {
            key: "filters/surge xt/diode ladder",
            title: "diode ladder",
            insertable: true,
            make: || Arc::new(DiodeLadder { poles: 4, cutoff: 1000.0, resonance: 0.3, tracking: 0.0 }),
        },
        Kind {
            key: "filters/surge xt/legacy ladder",
            title: "legacy ladder",
            insertable: true,
            make: || Arc::new(LegacyLadder::default()),
        },
        Kind {
            key: "filters/surge xt/vintage ladder",
            title: "vintage ladder",
            insertable: true,
            make: || Arc::new(VintageLadder::default()),
        },
        Kind {
            key: "filters/surge xt/korg 35",
            title: "Korg 35",
            insertable: true,
            make: || {
                Arc::new(Korg35 { high_pass: false, cutoff: 1000.0, resonance: 0.3, saturation: 1.0, tracking: 0.0 })
            },
        },
        Kind {
            key: "filters/surge xt/ob-xd 12 db",
            title: "OB-Xd 12 dB",
            insertable: true,
            make: || Arc::new(ObxdFilter::new(ObxdPoles::Twelve)),
        },
        Kind {
            key: "filters/surge xt/ob-xd 24 db",
            title: "OB-Xd 24 dB",
            insertable: true,
            make: || Arc::new(ObxdFilter { mode: 3, ..ObxdFilter::new(ObxdPoles::TwentyFour) }),
        },
        Kind {
            key: "filters/surge xt/xpander",
            title: "Xpander",
            insertable: true,
            make: || Arc::new(ObxdFilter::new(ObxdPoles::Xpander)),
        },
        Kind {
            key: "filters/surge xt/tri-pole",
            title: "tri-pole",
            insertable: true,
            make: || Arc::new(TriPoleFilter::default()),
        },
        Kind {
            key: "filters/surge xt/cutoff warp",
            title: "cutoff warp",
            insertable: true,
            make: || Arc::new(WarpFilter::new(calmsynth_dsp::surge::warp::Warp::Cutoff)),
        },
        Kind {
            key: "filters/surge xt/resonance warp",
            title: "resonance warp",
            insertable: true,
            make: || Arc::new(WarpFilter::new(calmsynth_dsp::surge::warp::Warp::Resonance)),
        },
        Kind {
            key: "filters/surge xt/fast svf",
            title: "fast SVF",
            insertable: true,
            make: || Arc::new(FastSvfFilter::default()),
        },
        Kind {
            key: "filters/surge xt/cascade svf",
            title: "cascade SVF",
            insertable: true,
            make: || Arc::new(CascadeSvfFilter::default()),
        },
        Kind {
            key: "filters/serum/chamberlin",
            title: "Chamberlin",
            insertable: true,
            make: || Arc::new(ChamberlinFilter::low_pass(1000.0)),
        },
        Kind {
            key: "filters/serum/mg ladder",
            title: "MG ladder",
            insertable: true,
            make: || Arc::new(DigitalLadderFilter::default()),
        },
        Kind {
            key: "filters/serum/german lp",
            title: "German LP",
            insertable: true,
            make: || Arc::new(SaturatingLadderFilter::default()),
        },
        Kind {
            key: "filters/serum/french lp",
            title: "French LP",
            insertable: true,
            make: || Arc::new(LoopedLowPassFilter::default()),
        },
        Kind {
            key: "filters/serum/comb",
            title: "comb",
            insertable: true,
            make: || Arc::new(FeedbackCombFilter::default()),
        },
        Kind {
            key: "filters/serum/distorted comb",
            title: "distorted comb",
            insertable: true,
            make: || Arc::new(DistortedCombFilter::default()),
        },
        Kind {
            key: "filters/serum/reverb comb",
            title: "reverb comb",
            insertable: true,
            make: || Arc::new(CombReverbFilter::default()),
        },
        Kind {
            key: "filters/serum/scream",
            title: "scream",
            insertable: true,
            make: || Arc::new(ScreamFilter::default()),
        },
        Kind {
            key: "filters/serum/phaser",
            title: "phaser",
            insertable: true,
            make: || Arc::new(StagePhaserFilter::default()),
        },
        Kind {
            key: "filters/serum/vowel",
            title: "vowel",
            insertable: true,
            make: || Arc::new(VowelFilter::default()),
        },
        Kind {
            key: "distortion/distortion",
            title: "distortion",
            insertable: true,
            make: || {
                Arc::new(Distortion {
                    shape: DistortionShape::Soft,
                    drive: 6.0,
                    bias: 0.2,
                    mix: 1.0,
                    oversampling: Oversampling::Four,
                    amount: 0.5,
                })
            },
        },
        Kind {
            key: "distortion/bit crusher",
            title: "bit crusher",
            insertable: true,
            make: || Arc::new(Crusher { bits: 8.0, mix: 1.0 }),
        },
        Kind {
            key: "distortion/pickup",
            title: "pickup",
            insertable: true,
            make: || Arc::new(Pickup::default()),
        },
        Kind {
            key: "distortion/shaper table",
            title: "shaper table",
            insertable: true,
            make: || Arc::new(ShaperTable::default()),
        },
        Kind {
            key: "distortion/surge xt/waveshaper",
            title: "waveshaper",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeWaveshaper::default()),
        },
        Kind {
            key: "distortion/surge xt/distortion",
            title: "distortion",
            insertable: true,
            make: || Arc::new(SurgeDistortion::default()),
        },
        Kind {
            key: "distortion/surge xt/waveshaper effect",
            title: "waveshaper effect",
            insertable: true,
            make: || Arc::new(SurgeWaveshaperEffect::default()),
        },
        Kind {
            key: "distortion/surge xt/hard clip",
            title: "hard clip",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeHardClip::default()),
        },
        Kind {
            key: "effects/reverb",
            title: "reverb",
            insertable: true,
            make: || Arc::new(Reverb::default()),
        },
        Kind {
            key: "effects/delay",
            title: "delay",
            insertable: true,
            make: || Arc::new(Delay { time: 0.25, longest: 1.0 }),
        },
        Kind {
            key: "effects/echo",
            title: "echo",
            insertable: true,
            make: || Arc::new(Echo::default()),
        },
        Kind {
            key: "effects/supertap",
            title: "supertap",
            insertable: true,
            make: || Arc::new(Supertap::default()),
        },
        Kind {
            key: "effects/chorus",
            title: "chorus",
            insertable: true,
            make: || Arc::new(Chorus::default()),
        },
        Kind {
            key: "effects/flanger",
            title: "flanger",
            insertable: true,
            make: || Arc::new(Flanger::default()),
        },
        Kind {
            key: "effects/phaser",
            title: "phaser",
            insertable: true,
            make: || Arc::new(Phaser::default()),
        },
        Kind {
            key: "effects/compressor",
            title: "compressor",
            insertable: true,
            make: || Arc::new(Compressor::default()),
        },
        Kind {
            key: "effects/multiband compressor",
            title: "multiband compressor",
            insertable: true,
            make: || Arc::new(Multiband::default()),
        },
        Kind {
            key: "effects/spectral compressor",
            title: "spectral compressor",
            insertable: true,
            make: || Arc::new(SpectralCompressor::default()),
        },
        Kind {
            key: "effects/spectral match",
            title: "spectral match",
            insertable: true,
            make: || Arc::new(SpectralMatch::default()),
        },
        Kind {
            key: "effects/autotune",
            title: "autotune",
            insertable: true,
            make: || Arc::new(Autotune::default()),
        },
        Kind {
            key: "effects/pitch shifter",
            title: "pitch shifter",
            insertable: true,
            make: || Arc::new(PitchShifter { shift: 12.0, window: 40.0, mix: 0.5 }),
        },
        Kind {
            key: "effects/frequency shifter",
            title: "frequency shifter",
            insertable: true,
            make: || Arc::new(FrequencyShifter { shift: 5.0, mix: 0.5 }),
        },
        Kind {
            key: "effects/ring modulator",
            title: "ring modulator",
            insertable: true,
            make: || Arc::new(RingModulator::default()),
        },
        Kind {
            key: "effects/convolver",
            title: "convolver",
            insertable: true,
            make: || Arc::new(Convolver::empty()),
        },
        Kind {
            key: "effects/granulator",
            title: "granulator",
            insertable: true,
            make: || Arc::new(Granulator::default()),
        },
        Kind {
            key: "effects/buffer glitch",
            title: "buffer glitch",
            insertable: true,
            make: || Arc::new(BufferGlitch::default()),
        },
        Kind {
            key: "effects/tape",
            title: "tape",
            insertable: true,
            make: || Arc::new(TapeMachine::default()),
        },
        Kind {
            key: "effects/vocoder",
            title: "vocoder",
            insertable: true,
            make: || Arc::new(Vocoder::default()),
        },
        Kind {
            key: "effects/surge xt/classic reverb",
            title: "classic reverb",
            insertable: true,
            make: || Arc::new(Reverb1::default()),
        },
        Kind {
            key: "effects/surge xt/lush reverb",
            title: "lush reverb",
            insertable: true,
            make: || Arc::new(Reverb2::default()),
        },
        Kind {
            key: "effects/surge xt/spring reverb",
            title: "spring reverb",
            insertable: true,
            make: || Arc::new(SpringReverb::default()),
        },
        Kind {
            key: "effects/surge xt/nimbus",
            title: "Nimbus",
            insertable: true,
            make: || Arc::new(Nimbus::default()),
        },
        Kind {
            key: "effects/surge xt/delay",
            title: "delay",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeDelay::default()),
        },
        Kind {
            key: "effects/surge xt/floaty delay",
            title: "floaty delay",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeFloatyDelay::default()),
        },
        Kind {
            key: "effects/surge xt/chorus",
            title: "chorus",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeChorus::default()),
        },
        Kind {
            key: "effects/surge xt/ensemble",
            title: "ensemble",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeEnsemble::default()),
        },
        Kind {
            key: "effects/surge xt/flanger",
            title: "flanger",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeFlanger::default()),
        },
        Kind {
            key: "effects/surge xt/phaser",
            title: "phaser",
            insertable: true,
            make: || Arc::new(crate::modules::SurgePhaser::default()),
        },
        Kind {
            key: "effects/surge xt/rotary speaker",
            title: "rotary speaker",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeRotary::default()),
        },
        Kind {
            key: "effects/surge xt/tape",
            title: "tape",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeTape::default()),
        },
        Kind {
            key: "effects/surge xt/vocoder",
            title: "vocoder",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeVocoder::default()),
        },
        Kind {
            key: "effects/surge xt/frequency shifter",
            title: "frequency shifter",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeFrequencyShifter::default()),
        },
        Kind {
            key: "effects/surge xt/ring modulator",
            title: "ring modulator",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeRingModulator::default()),
        },
        Kind {
            key: "effects/surge xt/resonator",
            title: "resonator",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeResonator::default()),
        },
        Kind {
            key: "effects/surge xt/combulator",
            title: "combulator",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeCombulator::default()),
        },
        Kind {
            key: "effects/surge xt/convolution",
            title: "convolution",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeConvolution::empty()),
        },
        Kind {
            key: "effects/surge xt/eq",
            title: "EQ",
            insertable: true,
            make: || Arc::new(SurgeEq::default()),
        },
        Kind {
            key: "effects/surge xt/graphic eq",
            title: "graphic EQ",
            insertable: true,
            make: || Arc::new(SurgeGraphicEq::default()),
        },
        Kind {
            key: "effects/surge xt/conditioner",
            title: "conditioner",
            insertable: true,
            make: || Arc::new(SurgeConditioner::default()),
        },
        Kind {
            key: "effects/surge xt/exciter",
            title: "exciter",
            insertable: true,
            make: || Arc::new(SurgeExciter::default()),
        },
        Kind {
            key: "effects/surge xt/chow",
            title: "chow",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeChow::default()),
        },
        Kind {
            key: "effects/surge xt/neuron",
            title: "neuron",
            insertable: true,
            make: || Arc::new(SurgeNeuron::default()),
        },
        Kind {
            key: "effects/surge xt/treemonster",
            title: "treemonster",
            insertable: true,
            make: || Arc::new(SurgeTreemonster::default()),
        },
        Kind {
            key: "effects/surge xt/bonsai",
            title: "bonsai",
            insertable: true,
            make: || Arc::new(SurgeBonsai::default()),
        },
        Kind {
            key: "effects/serum/hall reverb",
            title: "hall reverb",
            insertable: true,
            make: || Arc::new(HallReverb::default()),
        },
        Kind {
            key: "effects/serum/plate reverb",
            title: "plate reverb",
            insertable: true,
            make: || Arc::new(PlateReverb::default()),
        },
        Kind {
            key: "effects/serum/chorus",
            title: "chorus",
            insertable: true,
            make: || Arc::new(QuadChorusEffect::default()),
        },
        Kind {
            key: "effects/serum/flanger",
            title: "flanger",
            insertable: true,
            make: || Arc::new(SweepFlangerEffect::default()),
        },
        Kind {
            key: "effects/serum/phaser",
            title: "phaser",
            insertable: true,
            make: || Arc::new(SpreadPhaserEffect::default()),
        },
        Kind {
            key: "effects/serum/three-band compressor",
            title: "three-band compressor",
            insertable: true,
            make: || Arc::new(ThreeBandCompressor::default()),
        },
        Kind {
            key: "effects/serum/hyper",
            title: "hyper",
            insertable: true,
            make: || Arc::new(UnisonEffect::default()),
        },
        Kind {
            key: "mixing/gain",
            title: "gain",
            insertable: true,
            make: || Arc::new(Gain { amplitude: 1.0 }),
        },
        Kind {
            key: "mixing/pan",
            title: "pan",
            insertable: true,
            make: || Arc::new(Pan { pan: 0.0 }),
        },
        Kind {
            key: "mixing/binaural pan",
            title: "binaural pan",
            insertable: true,
            make: || Arc::new(BinauralPan::default()),
        },
        Kind {
            key: "mixing/width",
            title: "width",
            insertable: true,
            make: || Arc::new(Width { width: 1.0, mono_below: 0.0 }),
        },
        Kind {
            key: "mixing/imager",
            title: "imager",
            insertable: true,
            make: || Arc::new(Imager::default()),
        },
        Kind {
            key: "mixing/dry wet",
            title: "dry wet",
            insertable: true,
            make: || Arc::new(DryWet { dry: 1.0, wet: 1.0 }),
        },
        Kind {
            key: "mixing/mid side split",
            title: "mid side split",
            insertable: true,
            make: || Arc::new(MidSideSplit),
        },
        Kind {
            key: "mixing/mid side join",
            title: "mid side join",
            insertable: true,
            make: || Arc::new(MidSideJoin),
        },
        Kind {
            key: "mixing/phase inverter",
            title: "phase inverter",
            insertable: true,
            make: || Arc::new(PhaseInverter { inverted: [true, true] }),
        },
        Kind {
            key: "mixing/dc blocker",
            title: "DC blocker",
            insertable: true,
            make: || Arc::new(DcBlocker { frequency: 5.0 }),
        },
        Kind {
            key: "mixing/host input",
            title: "host input",
            insertable: true,
            make: || Arc::new(HostInputSignals::default()),
        },
        Kind {
            key: "mixing/surge xt/combinator",
            title: "combinator",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeCombinator::default()),
        },
        Kind {
            key: "mixing/surge xt/mid-side tool",
            title: "mid-side tool",
            insertable: true,
            make: || Arc::new(crate::modules::SurgeMsTool::default()),
        },
        Kind {
            key: "modulators/envelope",
            title: "envelope",
            insertable: true,
            make: || {
                Arc::new(Envelope {
                    attack: 0.005,
                    decay: 0.3,
                    sustain: 0.7,
                    release: 0.3,
                    retrigger: Retrigger::EveryNote,
                    mode: EnvelopeMode::Gated,
                    hold: 0.0,
                    retrigger_on_glide: false,
                    curves: Default::default(),
                })
            },
        },
        Kind {
            key: "modulators/constant",
            title: "constant",
            insertable: true,
            make: || Arc::new(Constant::default()),
        },
        Kind {
            key: "modulators/macro",
            title: "macro",
            insertable: true,
            make: || Arc::new(Macro::new(0)),
        },
        Kind {
            key: "modulators/midi controller",
            title: "MIDI controller",
            insertable: true,
            make: || Arc::new(MidiController::default()),
        },
        Kind {
            key: "modulators/level follower",
            title: "level follower",
            insertable: true,
            make: || Arc::new(Follower { attack: 0.005, release: 0.05 }),
        },
        Kind {
            key: "modulators/alternator",
            title: "alternator",
            insertable: true,
            make: || Arc::new(Alternator { steps: 2, order: AlternatorOrder::InTurn }),
        },
        Kind {
            key: "modulators/lorenz",
            title: "Lorenz",
            insertable: true,
            make: || Arc::new(Lorenz { speed: 1.0 }),
        },
        Kind {
            key: "modulators/dx7 lfo",
            title: "DX7 LFO",
            insertable: true,
            make: || Arc::new(crate::modules::dx7::Dx7Lfo),
        },
        Kind {
            key: "modulators/surge xt/lfo",
            title: "LFO",
            insertable: true,
            make: || Arc::new(SurgeLfo::default()),
        },
        Kind {
            key: "modulators/surge xt/envelope",
            title: "envelope",
            insertable: true,
            make: || Arc::new(SurgeEnvelopeModule::default()),
        },
        Kind {
            key: "logic/comparator",
            title: "comparator",
            insertable: true,
            make: || Arc::new(Comparator { hysteresis: 0.05 }),
        },
        Kind {
            key: "logic/logic",
            title: "logic",
            insertable: true,
            make: || Arc::new(Logic { operator: LogicOperator::And, invert: false }),
        },
        Kind {
            key: "logic/math",
            title: "math",
            insertable: true,
            make: || Arc::new(Math { operator: MathOperator::Min }),
        },
        Kind {
            key: "logic/function",
            title: "function",
            insertable: true,
            make: || Arc::new(Function::identity()),
        },
        Kind {
            key: "logic/code",
            title: "code",
            insertable: true,
            make: || Arc::new(CodeModule::default()),
        },
        Kind {
            key: "logic/map",
            title: "map",
            insertable: true,
            make: || Arc::new(Map::new()),
        },
        Kind {
            key: "logic/counter",
            title: "counter",
            insertable: true,
            make: || Arc::new(Counter { count: 2 }),
        },
        Kind {
            key: "logic/flip-flop",
            title: "flip-flop",
            insertable: true,
            make: || Arc::new(FlipFlop { retrigger: Retrigger::EveryNote }),
        },
        Kind {
            key: "logic/probability gate",
            title: "probability gate",
            insertable: true,
            make: || Arc::new(ProbabilityGate { probability: 0.5 }),
        },
        Kind {
            key: "notes/step sequencer",
            title: "step sequencer",
            insertable: true,
            make: || Arc::new(StepSequencer::default()),
        },
        Kind {
            key: "notes/polyphonic sequencer",
            title: "polyphonic sequencer",
            insertable: true,
            make: || Arc::new(PolySequencer::default()),
        },
        Kind {
            key: "notes/arpeggiator",
            title: "arpeggiator",
            insertable: true,
            make: || Arc::new(Arpeggiator::default()),
        },
        Kind {
            key: "notes/pitch detector",
            title: "pitch detector",
            insertable: true,
            make: || Arc::new(PitchDetector::default()),
        },
        Kind {
            key: "notes/stack",
            title: "stack",
            insertable: true,
            make: || Arc::new(Stack::default()),
        },
        Kind {
            key: "notes/transport",
            title: "transport",
            insertable: true,
            make: || Arc::new(TransportSignals),
        },
        Kind {
            key: "flows/flow",
            title: "flow",
            insertable: true,
            make: || Arc::new(Flow::default()),
        },
        Kind {
            key: "flows/control",
            title: "control",
            insertable: true,
            make: || Arc::new(Control::default()),
        },
        Kind {
            key: "flows/morph",
            title: "morph",
            insertable: true,
            make: || Arc::new(Morph::default()),
        },
        Kind {
            key: "debugging/probe",
            title: "probe",
            insertable: true,
            make: || Arc::new(Probe::default()),
        },
        Kind {
            key: "rory's specials/filter wheel",
            title: "filter wheel",
            insertable: true,
            make: || Arc::new(FilterWheel::default()),
        },
        Kind {
            key: "rory's specials/sample interleaver",
            title: "sample interleaver",
            insertable: true,
            make: || Arc::new(SampleInterleaver::default()),
        },
        Kind {
            key: "rory's specials/whipcrack",
            title: "whipcrack",
            insertable: true,
            make: || Arc::new(Whipcrack::default()),
        },
        Kind {
            key: "MIDI notes",
            title: "MIDI notes",
            insertable: false,
            make: || Arc::new(MidiNotes),
        },
        Kind {
            key: "note",
            title: "note",
            insertable: false,
            make: || Arc::new(NoteSignals::default()),
        },
        Kind {
            key: "summed voices",
            title: "summed voices",
            insertable: false,
            make: || Arc::new(SummedVoices { amplitude: 1.0 }),
        },
        Kind {
            key: "modulation",
            title: "modulation",
            insertable: false,
            make: || Arc::new(Modulation { lowest: -1.0, highest: 1.0, minimum: 0.0, maximum: 1.0 }),
        },
    ];
    with_airwindows(KINDS)
}

/// The kinds listed above, then Airwindows' effects from the library, then the ports of Surge's,
/// each a kind made from the list of them (engine/src/modules/airwindows/), put together once.
fn with_airwindows(kinds: &'static [Kind]) -> &'static [Kind] {
    static ALL: OnceLock<Vec<Kind>> = OnceLock::new();
    ALL.get_or_init(|| {
        kinds
            .iter()
            .copied()
            .chain(crate::modules::airwindows::library::kinds())
            .chain(crate::modules::airwindows::kinds())
            .collect()
    })
}

/// The kind whose shortname is `key`, exactly: what the engine calls it, and what a patch saved in
/// this format has.
pub fn by_name(key: &str) -> Option<&'static Kind> {
    kinds().iter().find(|kind| kind.key == key)
}

/// The kind a request names, more forgivingly than [`by_name`], so that the player and scripts
/// need not type a whole path: its shortname; a name it had before ([`renamed`]), so that what
/// worked before still does; or the last step of its shortname, or its title, where only one
/// kind has it. Letter case aside.
pub fn by_key(key: &str) -> Option<&'static Kind> {
    if let Some(kind) = by_name(key).or_else(|| renamed(key).and_then(by_name)) {
        return Some(kind);
    }
    let lower = key.to_lowercase();
    let one = |matches: &dyn Fn(&Kind) -> bool| {
        let mut found = kinds().iter().filter(|kind| matches(kind));
        match (found.next(), found.next()) {
            (Some(kind), None) => Some(kind),
            _ => None,
        }
    };
    one(&|kind| kind.key.eq_ignore_ascii_case(&lower))
        .or_else(|| one(&|kind| kind.last().eq_ignore_ascii_case(&lower)))
        .or_else(|| one(&|kind| kind.title.eq_ignore_ascii_case(&lower)))
}

/// The kinds whose shortnames end in `last` (letter case aside), where a request names it and
/// more than one has it: for saying which it might mean.
pub fn ambiguous(last: &str) -> Vec<&'static str> {
    let found: Vec<_> = kinds()
        .iter()
        .filter(|kind| kind.last().eq_ignore_ascii_case(last) || kind.title.eq_ignore_ascii_case(last))
        .map(|kind| kind.key)
        .collect();
    if found.len() > 1 { found } else { Vec::new() }
}

impl Kind {
    /// Where the player's list puts it: its shortname without its last step, as
    /// "filters/surge xt"; nothing for a core module.
    pub fn category(&self) -> &'static str {
        self.key.rsplit_once('/').map_or("", |(category, _)| category)
    }

    /// The first step of its category: the one of [`CATEGORIES`] it is under.
    pub fn top(&self) -> &'static str {
        self.category().split('/').next().unwrap_or("")
    }

    /// The last step of its shortname, which names a new one in a patch: "korg 35".
    pub fn last(&self) -> &'static str {
        last_step(self.key)
    }
}

/// The last step of a shortname: "korg 35" of "filters/surge xt/korg 35".
pub fn last_step(shortname: &str) -> &str {
    shortname.rsplit_once('/').map_or(shortname, |(_, last)| last)
}

/// What a kind is called now that a patch or request named `old` before: a kind's shortname
/// before it moved, or its name before kinds had shortnames (5 November 2026), or the key a
/// request named it by then. Nothing for a name that is no kind's old one.
pub fn renamed(old: &str) -> Option<&'static str> {
    RENAMED
        .iter()
        .find(|&&(was, _)| was == old)
        .map(|&(_, now)| now)
        .or_else(|| crate::modules::airwindows::renamed(old))
}

/// A shortcut in the player's list: a kind with some of its settings already chosen, so that
/// typing "saw" finds a VA oscillator playing a saw. It is only a way into the list; what it makes
/// is the kind itself, saved and shown as that kind, with the choices as any other settings. A
/// kind with shortcuts is not in the list itself, as one of them is always what it first makes.
pub struct Shortcut {
    /// What a request names it by, among the kinds' keys: "saw", "ladder high pass". No two are
    /// called alike.
    pub key: &'static str,
    /// What the player's list calls it, under its branch: "high pass" under "filters/ladder".
    /// Its branch says the kind, so two branches may hold one called alike (Rory, 2 November
    /// 2026: no prefixes); typeahead lands on the next from the cursor, so typing it again finds
    /// the other. Mostly its key.
    pub title: &'static str,
    /// Where the player's list puts it: one of [`CATEGORIES`], then the branches within it, with
    /// a slash between each, as "filters/ladder".
    pub category: &'static str,
    /// The key of the kind it makes.
    pub of: &'static str,
    /// The settings it chooses, each by its name and its option's, or for a switch "on" or
    /// "off".
    pub choices: &'static [(&'static str, &'static str)],
}

impl Shortcut {
    /// The kind it makes.
    pub fn kind(&self) -> &'static Kind {
        by_key(self.of).expect("a shortcut is to a kind in the list")
    }

    /// A new one, as it is when inserted: its kind as that is first made, with the choices made.
    pub fn make(&self) -> Arc<dyn ModuleSpec> {
        let mut made = (self.kind().make)();
        for &(name, option) in self.choices {
            let change = made
                .settings()
                .into_iter()
                .find(|setting| setting.name == name)
                .and_then(|setting| match setting.value {
                    SettingValue::Choice { options, .. } => {
                        options.iter().position(|&o| o == option).map(SettingChange::Choice)
                    }
                    SettingValue::Switch(_) => Some(SettingChange::Switch(option == "on")),
                    _ => None,
                })
                .expect("a shortcut chooses one of its kind's options");
            made = made.with_setting(name, &change).expect("a shortcut's choice is one its kind takes");
        }
        made
    }

    /// What it is, for a player who asks: that it is a shortcut, and to what, then what its kind
    /// is.
    pub fn description(&self) -> String {
        let kind = self.kind();
        let chosen = self
            .choices
            .iter()
            .map(|&(name, option)| match option {
                "on" | "off" => format!("{name} {option}"),
                _ => format!("its {name} set to {option}"),
            })
            .collect::<Vec<_>>()
            .join(", and ");
        format!("A shortcut to the {} module, with {chosen}.\n\n{}", kind.title, description_of(kind.key))
    }
}

/// Every shortcut, in the order of the player's list.
pub fn shortcuts() -> &'static [Shortcut] {
    const fn to(
        key: &'static str,
        category: &'static str,
        of: &'static str,
        choices: &'static [(&'static str, &'static str)],
    ) -> Shortcut {
        Shortcut { key, title: key, category, of, choices }
    }
    /// One whose key names its kind and whose title, under the kind's branch, does not.
    const fn under(
        key: &'static str,
        title: &'static str,
        category: &'static str,
        of: &'static str,
        choices: &'static [(&'static str, &'static str)],
    ) -> Shortcut {
        Shortcut { key, title, category, of, choices }
    }
    // A kind with shortcuts is a branch of them, named as the kind is, where the kind would be.
    const VA: &str = "oscillators/basic waves";
    const NOISE: &str = "oscillators/noise";
    const STATE_VARIABLE: &str = "filters/state variable";
    const LADDER: &str = "filters/ladder";
    const KORG: &str = "filters/surge xt/Korg 35";
    const DIODE: &str = "filters/surge xt/diode ladder";
    const EQ: &str = "filters/EQ band";
    const SPLITTER: &str = "filters/band splitter";
    const GATES: &str = "logic/gates";
    const MATH: &str = "logic/math";
    const INSTRUMENT: &str = "kits/instrument";
    const BREATH: &str = "physical/breath";
    const CHAMBERLIN: &str = "filters/serum/Chamberlin";
    const DIGITAL: &str = "filters/serum/MG ladder";
    const SCREAM: &str = "filters/serum/scream";
    const RESONATOR: &str = "physical/resonator";
    const NIMBUS: &str = "effects/surge xt/Nimbus";
    // The distortion's shortcuts are in the distortion category itself.
    const DISTORTION: &str = "distortion";
    static SHORTCUTS: &[Shortcut] = &[
        to("piano", INSTRUMENT, "kits/instrument", &[("preset", "piano")]),
        to("marimba", INSTRUMENT, "kits/instrument", &[("preset", "marimba")]),
        to("clarinet", INSTRUMENT, "kits/instrument", &[("preset", "clarinet")]),
        to("flute", INSTRUMENT, "kits/instrument", &[("preset", "flute")]),
        to("pan flute", INSTRUMENT, "kits/instrument", &[("preset", "pan flute")]),
        to("bowed string", INSTRUMENT, "kits/instrument", &[("preset", "bowed string")]),
        to("sine", VA, "oscillators/basic waves", &[("shape", "sine")]),
        to("triangle", VA, "oscillators/basic waves", &[("shape", "triangle")]),
        to("saw", VA, "oscillators/basic waves", &[("shape", "saw")]),
        to("square", VA, "oscillators/basic waves", &[("shape", "square")]),
        under("breath reed", "reed", BREATH, "physical/breath", &[("kind", "reed")]),
        under("breath jet", "jet", BREATH, "physical/breath", &[("kind", "jet")]),
        to("white noise", NOISE, "oscillators/noise", &[("colour", "white")]),
        to("pink noise", NOISE, "oscillators/noise", &[("colour", "pink")]),
        to("brown noise", NOISE, "oscillators/noise", &[("colour", "brown")]),
        to("low pass", STATE_VARIABLE, "filters/state variable", &[("response", "low pass")]),
        to("band pass", STATE_VARIABLE, "filters/state variable", &[("response", "band pass")]),
        to("high pass", STATE_VARIABLE, "filters/state variable", &[("response", "high pass")]),
        to("notch", STATE_VARIABLE, "filters/state variable", &[("response", "notch")]),
        to("peak", STATE_VARIABLE, "filters/state variable", &[("response", "peak")]),
        to("low pass 6 dB", STATE_VARIABLE, "filters/state variable", &[("response", "low pass 6 dB")]),
        to("high pass 6 dB", STATE_VARIABLE, "filters/state variable", &[("response", "high pass 6 dB")]),
        under("Chamberlin low pass", "low pass", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "low pass")]),
        under("Chamberlin band pass", "band pass", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "band pass")]),
        under("Chamberlin high pass", "high pass", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "high pass")]),
        under("Chamberlin notch", "notch", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "notch")]),
        under("Chamberlin peak", "peak", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "peak")]),
        under("Chamberlin low pass 6 dB", "low pass 6 dB", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "low pass 6 dB")]),
        under("Chamberlin high pass 6 dB", "high pass 6 dB", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "high pass 6 dB")]),
        under("Chamberlin low band high", "low band high", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "low band high")]),
        under("Chamberlin low peak high", "low peak high", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "low peak high")]),
        under("Chamberlin low notch high", "low notch high", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "low notch high")]),
        under("Chamberlin band peak notch", "band peak notch", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "band peak notch")]),
        under("Chamberlin add bass", "add bass", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "add bass")]),
        under("Chamberlin low shelf", "low shelf", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "low shelf")]),
        under("Chamberlin bell", "bell", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "bell")]),
        under("Chamberlin high shelf", "high shelf", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "high shelf")]),
        under("Chamberlin low shelf 6 dB", "low shelf 6 dB", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "low shelf 6 dB")]),
        under("Chamberlin high shelf 6 dB", "high shelf 6 dB", CHAMBERLIN, "filters/serum/chamberlin", &[("response", "high shelf 6 dB")]),
        under("ladder low pass 24 dB", "low pass 24 dB", LADDER, "filters/ladder", &[("response", "low pass 24 dB")]),
        under("ladder low pass 12 dB", "low pass 12 dB", LADDER, "filters/ladder", &[("response", "low pass 12 dB")]),
        under("ladder band pass", "band pass", LADDER, "filters/ladder", &[("response", "band pass")]),
        under("ladder high pass", "high pass", LADDER, "filters/ladder", &[("response", "high pass")]),
        under("Korg 35 low pass", "low pass", KORG, "filters/surge xt/korg 35", &[("response", "low pass")]),
        under("Korg 35 high pass", "high pass", KORG, "filters/surge xt/korg 35", &[("response", "high pass")]),
        under("diode ladder 24 dB", "24 dB", DIODE, "filters/surge xt/diode ladder", &[("response", "24 dB")]),
        under("diode ladder 18 dB", "18 dB", DIODE, "filters/surge xt/diode ladder", &[("response", "18 dB")]),
        under("diode ladder 12 dB", "12 dB", DIODE, "filters/surge xt/diode ladder", &[("response", "12 dB")]),
        under("diode ladder 6 dB", "6 dB", DIODE, "filters/surge xt/diode ladder", &[("response", "6 dB")]),
        under("digital ladder 24 dB", "24 dB", DIGITAL, "filters/serum/mg ladder", &[("response", "low pass 24 dB")]),
        under("digital ladder 18 dB", "18 dB", DIGITAL, "filters/serum/mg ladder", &[("response", "low pass 18 dB")]),
        under("digital ladder 12 dB", "12 dB", DIGITAL, "filters/serum/mg ladder", &[("response", "low pass 12 dB")]),
        under("digital ladder 6 dB", "6 dB", DIGITAL, "filters/serum/mg ladder", &[("response", "low pass 6 dB")]),
        under("scream low pass", "low pass", SCREAM, "filters/serum/scream", &[("response", "low pass")]),
        under("scream band pass", "band pass", SCREAM, "filters/serum/scream", &[("response", "band pass")]),
        under("resonator bar", "bar", RESONATOR, "physical/resonator", &[("kind", "bar")]),
        under("resonator tine", "tine", RESONATOR, "physical/resonator", &[("kind", "tine")]),
        under("resonator membrane", "membrane", RESONATOR, "physical/resonator", &[("kind", "membrane")]),
        under("resonator plate", "plate", RESONATOR, "physical/resonator", &[("kind", "plate")]),
        under("resonator string", "string", RESONATOR, "physical/resonator", &[("kind", "string")]),
        under("resonator closed tube", "closed tube", RESONATOR, "physical/resonator", &[("kind", "closed tube")]),
        under("resonator formula", "formula", RESONATOR, "physical/resonator", &[("kind", "formula")]),
        to("bell", EQ, "filters/eq band", &[("band", "bell")]),
        to("low shelf", EQ, "filters/eq band", &[("band", "low shelf")]),
        to("high shelf", EQ, "filters/eq band", &[("band", "high shelf")]),
        to("exact splitter", SPLITTER, "filters/band splitter", &[("sum", "exact")]),
        to("Linkwitz-Riley splitter", SPLITTER, "filters/band splitter", &[("sum", "Linkwitz-Riley")]),
        to("linear-phase splitter", SPLITTER, "filters/band splitter", &[("sum", "linear phase")]),
        under("Nimbus granularizer", "granularizer", NIMBUS, "effects/surge xt/nimbus", &[("mode", "granularizer")]),
        under("Nimbus pitch shifter", "pitch shifter", NIMBUS, "effects/surge xt/nimbus", &[("mode", "pitch shifter")]),
        under("Nimbus looping delay", "looping delay", NIMBUS, "effects/surge xt/nimbus", &[("mode", "looping delay")]),
        under("Nimbus spectral madness", "spectral madness", NIMBUS, "effects/surge xt/nimbus", &[("mode", "spectral madness")]),
        to("soft clipper", DISTORTION, "distortion/distortion", &[("shape", "soft")]),
        to("hard clipper", DISTORTION, "distortion/distortion", &[("shape", "hard")]),
        to("wavefolder", DISTORTION, "distortion/distortion", &[("shape", "fold")]),
        to("lopsided shaper", DISTORTION, "distortion/distortion", &[("shape", "lopsided")]),
        to("tube shaper", DISTORTION, "distortion/distortion", &[("shape", "tube")]),
        to("soft knee clipper", DISTORTION, "distortion/distortion", &[("shape", "soft knee")]),
        to("diode clipper", DISTORTION, "distortion/distortion", &[("shape", "diode")]),
        to("diode sine shaper", DISTORTION, "distortion/distortion", &[("shape", "diode sine")]),
        to("linear wavefolder", DISTORTION, "distortion/distortion", &[("shape", "linear fold")]),
        to("sine wavefolder", DISTORTION, "distortion/distortion", &[("shape", "sine fold")]),
        to("zero square shaper", DISTORTION, "distortion/distortion", &[("shape", "zero square")]),
        to("asymmetric shaper", DISTORTION, "distortion/distortion", &[("shape", "asymmetric")]),
        to("rectifier", DISTORTION, "distortion/distortion", &[("shape", "rectify")]),
        to("sine shaper", DISTORTION, "distortion/distortion", &[("shape", "sine shaper")]),
        to("stomp box", DISTORTION, "distortion/distortion", &[("shape", "stomp box")]),
        to("tape saturator", DISTORTION, "distortion/distortion", &[("shape", "tape")]),
        to("and", GATES, "logic/logic", &[("operator", "and")]),
        to("or", GATES, "logic/logic", &[("operator", "or")]),
        to("xor", GATES, "logic/logic", &[("operator", "xor")]),
        to("nand", GATES, "logic/logic", &[("operator", "and"), ("invert", "on")]),
        to("nor", GATES, "logic/logic", &[("operator", "or"), ("invert", "on")]),
        to("xnor", GATES, "logic/logic", &[("operator", "xor"), ("invert", "on")]),
        to("not", GATES, "logic/logic", &[("operator", "a"), ("invert", "on")]),
        to("min", MATH, "logic/math", &[("operator", "min")]),
        to("max", MATH, "logic/math", &[("operator", "max")]),
        to("difference", MATH, "logic/math", &[("operator", "difference")]),
        to("absolute value", MATH, "logic/math", &[("operator", "absolute value")]),
        to("crossfade", MATH, "logic/math", &[("operator", "crossfade")]),
    ];
    SHORTCUTS
}

/// One line of the player's list of what may be inserted: a kind, or a shortcut to one.
#[derive(Clone, Copy)]
pub enum Entry {
    Kind(&'static Kind),
    Shortcut(&'static Shortcut),
}

impl Entry {
    pub fn key(&self) -> &'static str {
        match self {
            Self::Kind(kind) => kind.key,
            Self::Shortcut(shortcut) => shortcut.key,
        }
    }

    /// What the player's list calls it, under its branch.
    pub fn title(&self) -> &'static str {
        match self {
            Self::Kind(kind) => kind.title,
            Self::Shortcut(shortcut) => shortcut.title,
        }
    }

    /// What it is called away from the list, where no branch says the kind: a shortcut by its
    /// key, "ladder high pass", a kind by its title.
    pub fn full_title(&self) -> &'static str {
        match self {
            Self::Kind(kind) => kind.title,
            Self::Shortcut(shortcut) => shortcut.key,
        }
    }

    /// Where the player's list puts it: a category, then any branches within, with a slash
    /// between each.
    pub fn category(&self) -> &'static str {
        match self {
            Self::Kind(kind) => kind.category(),
            Self::Shortcut(shortcut) => shortcut.category,
        }
    }

    pub fn description(&self) -> String {
        match self {
            Self::Kind(kind) => description_of(kind.key).to_string(),
            Self::Shortcut(shortcut) => shortcut.description(),
        }
    }

    pub fn make(&self) -> Arc<dyn ModuleSpec> {
        match self {
            Self::Kind(kind) => (kind.make)(),
            Self::Shortcut(shortcut) => shortcut.make(),
        }
    }
}

/// What the player may insert, in the order of their list: each category's together, the
/// categories in [`CATEGORIES`]'s order, and a kind with shortcuts given as its shortcuts in its
/// place.
pub fn catalogue() -> Vec<Entry> {
    let mut entries = Vec::new();
    for kind in kinds().iter().filter(|kind| kind.insertable) {
        let mut its = shortcuts().iter().filter(|s| s.of == kind.key).peekable();
        if its.peek().is_none() {
            entries.push(Entry::Kind(kind));
        }
        entries.extend(its.map(Entry::Shortcut));
    }
    entries.sort_by_key(|entry| {
        let top = entry.category().split('/').next();
        CATEGORIES.iter().position(|&c| Some(c) == top)
    });
    entries
}

/// The kind or shortcut a request names: a shortcut, or any kind the player may insert, listed
/// or not, as [`by_key`] finds it.
pub fn entry(key: &str) -> Option<Entry> {
    shortcuts()
        .iter()
        .find(|shortcut| shortcut.key == key)
        .map(Entry::Shortcut)
        .or_else(|| by_key(key).filter(|kind| kind.insertable).map(Entry::Kind))
}

/// The table a new wavetable oscillator plays: one frame, a sine, made once and shared (Rory,
/// 1 October 2026: a table to be written on, by the wavetable editor, and not one to be cleared
/// first).
pub fn sine_table() -> Arc<Wavetable> {
    static TABLE: OnceLock<Arc<Wavetable>> = OnceLock::new();
    Arc::clone(
        TABLE.get_or_init(|| {
            Arc::new(Wavetable::from_harmonics(1, |_, harmonic| if harmonic == 1 { 1.0 } else { 0.0 }))
        }),
    )
}

/// A table of 64 frames from a sine through a saw to a square, made once and shared: what a new
/// wavetable oscillator played until it was given [`sine_table`], and what the stress patches
/// and some tests still play.
pub fn default_table() -> Arc<Wavetable> {
    static TABLE: OnceLock<Arc<Wavetable>> = OnceLock::new();
    Arc::clone(TABLE.get_or_init(|| {
        let frames = 64;
        Arc::new(Wavetable::from_harmonics(frames, |frame, harmonic| {
            let along = frame as f32 / (frames - 1) as f32;
            let h = harmonic as f32;
            let saw = 2.0 / (std::f32::consts::PI * h);
            if harmonic == 1 {
                1.0 + (saw - 1.0) * (2.0 * along).min(1.0)
            } else if along <= 0.5 {
                saw * 2.0 * along
            } else if harmonic % 2 == 0 {
                saw * (2.0 - 2.0 * along)
            } else {
                saw * (1.0 + (2.0 * along - 1.0))
            }
        }))
    }))
}

/// Every kind's old names: (what a patch or request named it, what it is called now). The first
/// are its name and its request's key from before shortnames (5 November 2026); a kind moved
/// since adds a line, its old shortname and its new. Airwindows' ports are found by their own
/// list ([`crate::modules::airwindows::renamed`]).
pub const RENAMED: &[(&str, &str)] = &[
    ("VA oscillator", "oscillators/basic waves"),
    ("wavetable oscillator", "oscillators/wavetable"),
    ("granular oscillator", "oscillators/granular"),
    ("sampler", "oscillators/sampler"),
    ("MSEG", "oscillators/mseg"),
    ("noise", "oscillators/noise"),
    ("sample and hold", "oscillators/sample and hold"),
    ("classic oscillator", "oscillators/surge xt/classic"),
    ("modern oscillator", "oscillators/surge xt/modern"),
    ("sine oscillator", "oscillators/surge xt/sine"),
    ("wavetable oscillator XT", "oscillators/surge xt/wavetable"),
    ("window oscillator", "oscillators/surge xt/window"),
    ("FM2 oscillator", "oscillators/surge xt/fm2"),
    ("FM3 oscillator", "oscillators/surge xt/fm3"),
    ("string oscillator", "oscillators/surge xt/string"),
    ("twist oscillator", "oscillators/surge xt/twist"),
    ("alias oscillator", "oscillators/surge xt/alias"),
    ("S&H noise oscillator", "oscillators/surge xt/s&h noise"),
    ("noise XT", "oscillators/surge xt/noise"),
    ("classic FM kit", "kits/classic fm"),
    ("instrument kit", "kits/instrument"),
    ("object-based kit", "kits/object-based"),
    ("bow", "physical/bow"),
    ("breath", "physical/breath"),
    ("mallet", "physical/mallet"),
    ("string", "physical/string"),
    ("tube", "physical/tube"),
    ("resonator", "physical/resonator"),
    ("filter", "filters/state variable"),
    ("ladder filter", "filters/ladder"),
    ("EQ band", "filters/eq band"),
    ("band splitter", "filters/band splitter"),
    ("superfilter", "filters/superfilter"),
    ("filter table", "filters/filter table"),
    ("formant filter", "filters/formant"),
    ("disperser", "filters/disperser"),
    ("static phaser", "filters/static phaser"),
    ("comb", "filters/comb"),
    ("filter XT", "filters/surge xt/filter"),
    ("filter block", "filters/surge xt/filter block"),
    ("low cut", "filters/surge xt/low cut"),
    ("comb XT", "filters/surge xt/comb"),
    ("sample and hold XT", "filters/surge xt/sample and hold"),
    ("diode ladder", "filters/surge xt/diode ladder"),
    ("legacy ladder", "filters/surge xt/legacy ladder"),
    ("vintage ladder", "filters/surge xt/vintage ladder"),
    ("Korg 35", "filters/surge xt/korg 35"),
    ("OB-Xd 12 dB filter", "filters/surge xt/ob-xd 12 db"),
    ("OB-Xd 24 dB filter", "filters/surge xt/ob-xd 24 db"),
    ("Xpander filter", "filters/surge xt/xpander"),
    ("tri-pole filter", "filters/surge xt/tri-pole"),
    ("cutoff warp filter", "filters/surge xt/cutoff warp"),
    ("resonance warp filter", "filters/surge xt/resonance warp"),
    ("fast SVF filter", "filters/surge xt/fast svf"),
    ("cascade SVF filter", "filters/surge xt/cascade svf"),
    ("Chamberlin filter", "filters/serum/chamberlin"),
    ("digital ladder", "filters/serum/mg ladder"),
    ("saturating ladder", "filters/serum/german lp"),
    ("looped low pass", "filters/serum/french lp"),
    ("feedback comb", "filters/serum/comb"),
    ("distorted comb", "filters/serum/distorted comb"),
    ("comb reverb", "filters/serum/reverb comb"),
    ("scream", "filters/serum/scream"),
    ("stage phaser", "filters/serum/phaser"),
    ("vowel filter", "filters/serum/vowel"),
    ("distortion", "distortion/distortion"),
    ("bit crusher", "distortion/bit crusher"),
    ("pickup", "distortion/pickup"),
    ("shaper table", "distortion/shaper table"),
    ("waveshaper", "distortion/surge xt/waveshaper"),
    ("distortion XT", "distortion/surge xt/distortion"),
    ("waveshaper effect", "distortion/surge xt/waveshaper effect"),
    ("hard clip", "distortion/surge xt/hard clip"),
    ("reverb", "effects/reverb"),
    ("delay", "effects/delay"),
    ("echo", "effects/echo"),
    ("supertap", "effects/supertap"),
    ("chorus", "effects/chorus"),
    ("flanger", "effects/flanger"),
    ("phaser", "effects/phaser"),
    ("unison effect", "effects/serum/hyper"),
    // Serum's Hyper, where it is (Rory, 6 November 2026).
    ("effects/unison", "effects/serum/hyper"),
    ("compressor", "effects/compressor"),
    ("multiband compressor", "effects/multiband compressor"),
    ("spectral compressor", "effects/spectral compressor"),
    ("pitch shifter", "effects/pitch shifter"),
    ("frequency shifter", "effects/frequency shifter"),
    ("ring modulator", "effects/ring modulator"),
    ("convolver", "effects/convolver"),
    ("granulator", "effects/granulator"),
    ("buffer glitch", "effects/buffer glitch"),
    ("tape", "effects/tape"),
    ("vocoder", "effects/vocoder"),
    ("classic reverb", "effects/surge xt/classic reverb"),
    ("lush reverb", "effects/surge xt/lush reverb"),
    ("spring reverb", "effects/surge xt/spring reverb"),
    ("nimbus", "effects/surge xt/nimbus"),
    ("delay XT", "effects/surge xt/delay"),
    ("floaty delay", "effects/surge xt/floaty delay"),
    ("chorus XT", "effects/surge xt/chorus"),
    ("ensemble", "effects/surge xt/ensemble"),
    ("flanger XT", "effects/surge xt/flanger"),
    ("phaser XT", "effects/surge xt/phaser"),
    ("rotary speaker", "effects/surge xt/rotary speaker"),
    ("tape XT", "effects/surge xt/tape"),
    ("vocoder XT", "effects/surge xt/vocoder"),
    ("frequency shifter XT", "effects/surge xt/frequency shifter"),
    ("ring modulator XT", "effects/surge xt/ring modulator"),
    ("resonator XT", "effects/surge xt/resonator"),
    ("combulator", "effects/surge xt/combulator"),
    ("convolution", "effects/surge xt/convolution"),
    ("EQ XT", "effects/surge xt/eq"),
    ("graphic EQ", "effects/surge xt/graphic eq"),
    ("conditioner", "effects/surge xt/conditioner"),
    ("exciter", "effects/surge xt/exciter"),
    ("chow", "effects/surge xt/chow"),
    ("neuron", "effects/surge xt/neuron"),
    ("treemonster", "effects/surge xt/treemonster"),
    ("bonsai", "effects/surge xt/bonsai"),
    ("hall reverb", "effects/serum/hall reverb"),
    ("plate reverb", "effects/serum/plate reverb"),
    ("quad chorus", "effects/serum/chorus"),
    ("sweep flanger", "effects/serum/flanger"),
    ("spread phaser", "effects/serum/phaser"),
    ("three-band compressor", "effects/serum/three-band compressor"),
    ("gain", "mixing/gain"),
    ("pan", "mixing/pan"),
    ("binaural pan", "mixing/binaural pan"),
    ("width", "mixing/width"),
    ("imager", "mixing/imager"),
    ("dry wet", "mixing/dry wet"),
    ("mid side split", "mixing/mid side split"),
    ("mid side join", "mixing/mid side join"),
    ("phase inverter", "mixing/phase inverter"),
    ("DC blocker", "mixing/dc blocker"),
    ("combinator", "mixing/surge xt/combinator"),
    ("mid-side tool", "mixing/surge xt/mid-side tool"),
    ("envelope", "modulators/envelope"),
    ("constant", "modulators/constant"),
    ("macro", "modulators/macro"),
    ("MIDI controller", "modulators/midi controller"),
    ("level follower", "modulators/level follower"),
    ("alternator", "modulators/alternator"),
    ("Lorenz", "modulators/lorenz"),
    ("DX7 LFO", "modulators/dx7 lfo"),
    ("LFO", "modulators/surge xt/lfo"),
    ("envelope XT", "modulators/surge xt/envelope"),
    ("comparator", "logic/comparator"),
    ("logic", "logic/logic"),
    ("math", "logic/math"),
    ("function", "logic/function"),
    ("code", "logic/code"),
    ("map", "logic/map"),
    ("counter", "logic/counter"),
    ("flip-flop", "logic/flip-flop"),
    ("probability gate", "logic/probability gate"),
    ("step sequencer", "notes/step sequencer"),
    ("polyphonic sequencer", "notes/polyphonic sequencer"),
    ("arpeggiator", "notes/arpeggiator"),
    ("stack", "notes/stack"),
    ("transport", "notes/transport"),
    ("flow", "flows/flow"),
    ("control", "flows/control"),
    ("morph", "flows/morph"),
    ("probe", "debugging/probe"),
    ("filter wheel", "rory's specials/filter wheel"),
    ("sample interleaver", "rory's specials/sample interleaver"),
    ("whipcrack", "rory's specials/whipcrack"),
    ("va", "oscillators/basic waves"),
    ("wavetable", "oscillators/wavetable"),
    ("granular", "oscillators/granular"),
    ("mseg", "oscillators/mseg"),
    ("wavetable oscillator xt", "oscillators/surge xt/wavetable"),
    ("fm2 oscillator", "oscillators/surge xt/fm2"),
    ("fm3 oscillator", "oscillators/surge xt/fm3"),
    ("s&h noise oscillator", "oscillators/surge xt/s&h noise"),
    ("noise xt", "oscillators/surge xt/noise"),
    ("classic fm", "kits/classic fm"),
    ("instrument", "kits/instrument"),
    ("objects", "kits/object-based"),
    ("ladder", "filters/ladder"),
    ("eq", "filters/eq band"),
    ("splitter", "filters/band splitter"),
    ("formant", "filters/formant"),
    ("filter xt", "filters/surge xt/filter"),
    ("comb xt", "filters/surge xt/comb"),
    ("sample and hold xt", "filters/surge xt/sample and hold"),
    ("korg 35", "filters/surge xt/korg 35"),
    ("ob-xd 12 db", "filters/surge xt/ob-xd 12 db"),
    ("ob-xd 24 db", "filters/surge xt/ob-xd 24 db"),
    ("xpander", "filters/surge xt/xpander"),
    ("tri-pole", "filters/surge xt/tri-pole"),
    ("cutoff warp", "filters/surge xt/cutoff warp"),
    ("resonance warp", "filters/surge xt/resonance warp"),
    ("fast svf", "filters/surge xt/fast svf"),
    ("cascade svf", "filters/surge xt/cascade svf"),
    ("chamberlin", "filters/serum/chamberlin"),
    ("dladder", "filters/serum/mg ladder"),
    ("sladder", "filters/serum/german lp"),
    ("looped", "filters/serum/french lp"),
    ("fcomb", "filters/serum/comb"),
    ("dcomb", "filters/serum/distorted comb"),
    ("creverb", "filters/serum/reverb comb"),
    ("stages", "filters/serum/phaser"),
    ("vowel", "filters/serum/vowel"),
    ("distortion xt", "distortion/surge xt/distortion"),
    ("unison", "effects/serum/hyper"),
    ("multiband", "effects/multiband compressor"),
    ("ring", "effects/ring modulator"),
    ("delay xt", "effects/surge xt/delay"),
    ("chorus xt", "effects/surge xt/chorus"),
    ("flanger xt", "effects/surge xt/flanger"),
    ("phaser xt", "effects/surge xt/phaser"),
    ("tape xt", "effects/surge xt/tape"),
    ("vocoder xt", "effects/surge xt/vocoder"),
    ("frequency shifter xt", "effects/surge xt/frequency shifter"),
    ("ring modulator xt", "effects/surge xt/ring modulator"),
    ("resonator xt", "effects/surge xt/resonator"),
    ("eq xt", "effects/surge xt/eq"),
    ("graphic eq", "effects/surge xt/graphic eq"),
    ("hall", "effects/serum/hall reverb"),
    ("plate", "effects/serum/plate reverb"),
    ("quad", "effects/serum/chorus"),
    ("sweep", "effects/serum/flanger"),
    ("spread", "effects/serum/phaser"),
    ("three band", "effects/serum/three-band compressor"),
    ("dc blocker", "mixing/dc blocker"),
    ("midi controller", "modulators/midi controller"),
    ("lorenz", "modulators/lorenz"),
    ("dx7 lfo", "modulators/dx7 lfo"),
    ("lfo", "modulators/surge xt/lfo"),
    ("envelope xt", "modulators/surge xt/envelope"),
    ("wheel", "rory's specials/filter wheel"),
    ("interleaver", "rory's specials/sample interleaver"),
    ("voice sum", "summed voices"),
    // Additive kinds named for what they do (Rory, 9 November 2026).
    ("additive/spectral delay", "additive/spectral echo"),
    ("additive/the other spectral delay", "additive/spectral dispersion"),
    ("additive/absolutely not the harmonic series", "additive/pitch changer"),
    ("additive/stretch", "additive/inharmonicity"),
    ("additive/imprint", "additive/vocoder"),
    ("additive/excitable morph", "additive/auto morph"),
    ("additive/operators", "additive/fm synth"),
];
