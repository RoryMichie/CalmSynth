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
    PitchShifter, PlateReverb, PolySequencer, ProbabilityGate, Probe, QuadChorusEffect, Resonator, ResonatorKind,
    Retrigger, Reverb, Reverb1, Reverb2, RingModulator, SampleAndHold, SaturatingLadderFilter, ScreamFilter,
    ShaperTable, SpectralCompressor, Splitter, SpreadPhaserEffect, SpringReverb, Stack, StagePhaserFilter,
    StaticPhaser, StepSequencer, StringResonator, SummedVoices, Superfilter, Supertap, SweepFlangerEffect, TapeMachine,
    ThreeBandCompressor, TransportSignals, Tube, UnisonEffect, Vocoder, VowelFilter, WavetableOscillator, Width,
    SampleInterleaver, FilterWheel, SurgeClassic, SurgeEnvelopeModule, SurgeLfo, SurgeFm2, SurgeFm3, SurgeSampleHold, SurgeSine, SurgeWavetable,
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
use crate::settings::{SettingChange, SettingValue};

/// A kind of module.
#[derive(Clone, Copy)]
pub struct Kind {
    /// What a request names it by: "va".
    pub key: &'static str,
    /// What the engine calls it, [`ModuleSpec::name`], as a saved patch has it.
    pub name: &'static str,
    /// What the player hears it called in a list: "VA oscillator".
    pub title: &'static str,
    /// Whether the player may insert one. The core modules and modulations are made otherwise.
    pub insertable: bool,
    /// Where the player's list of kinds puts it: one of [`CATEGORIES`], or a path whose first
    /// step is one and whose later steps are branches within it, with a slash between each, as
    /// "airwindows/saturation". [`Kind::top`] is its first step.
    pub category: &'static str,
    /// A new one, as it is when inserted.
    pub make: fn() -> Arc<dyn ModuleSpec>,
}

const OSCILLATORS: &str = "oscillators";
/// Kits: modules that hold a whole way of making sound, engine/src/modules/kits/.
const KITS: &str = "kits";
const FILTERS: &str = "filters";
const DISTORTION: &str = "distortion";
const EFFECTS: &str = "effects";
const MIXING: &str = "mixing";
const MODULATORS: &str = "modulators";
const LOGIC: &str = "logic";
/// Flows, their controls, and the morph: docs/engine/flows.md.
const FLOWS: &str = "flows";
/// Sources of notes and what works on notes before they are voices: engine/src/modules/notes/.
const NOTES: &str = "notes";
const DEBUGGING: &str = "debugging";
/// Rory's Specials: modules made for the fun of them, engine/src/modules/specials/.
const SPECIALS: &str = "rory's specials";
/// Surge XT's modules, ported (docs/surge.md): engine/src/modules/surge/.
const SURGE: &str = "surge xt";
/// Surge XT's oscillators, a branch of the oscillators.
const SURGE_OSCILLATORS: &str = "oscillators/surge xt";
/// Surge XT's effects, a branch of the effects.
const SURGE_EFFECTS: &str = "effects/surge xt";
/// Surge XT's envelope and LFO, a branch of the modulators.
const SURGE_MODULATORS: &str = "modulators/surge xt";
/// Airwindows' effects as Surge XT carries them, each its own kind, in a branch for each of
/// Surge's groups ("airwindows/saturation"): engine/src/modules/airwindows/.
const AIRWINDOWS: &str = "airwindows";
/// The modules every patch has, and modulations: never in the player's list.
const CORE: &str = "core";

/// The categories of the player's list of kinds, in its order.
pub const CATEGORIES: &[&str] =
    &[OSCILLATORS, KITS, FILTERS, DISTORTION, EFFECTS, MIXING, MODULATORS, LOGIC, NOTES, FLOWS, SURGE, AIRWINDOWS, DEBUGGING, SPECIALS];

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
            key: "va",
            name: "VA oscillator",
            title: "VA oscillator",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(Oscillator::ratio(1.0)),
        },
        // Surge XT's EQ and tone effects.
        Kind {
            key: "eq xt",
            name: "EQ XT",
            title: "EQ XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeEq::default()),
        },
        Kind {
            key: "graphic eq",
            name: "graphic EQ",
            title: "graphic EQ",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeGraphicEq::default()),
        },
        Kind {
            key: "conditioner",
            name: "conditioner",
            title: "conditioner",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeConditioner::default()),
        },
        Kind {
            key: "distortion xt",
            name: "distortion XT",
            title: "distortion XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeDistortion::default()),
        },
        Kind {
            key: "waveshaper effect",
            name: "waveshaper effect",
            title: "waveshaper effect",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeWaveshaperEffect::default()),
        },
        Kind {
            key: "exciter",
            name: "exciter",
            title: "exciter",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeExciter::default()),
        },
        Kind {
            key: "neuron",
            name: "neuron",
            title: "neuron",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeNeuron::default()),
        },
        Kind {
            key: "treemonster",
            name: "treemonster",
            title: "treemonster",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeTreemonster::default()),
        },
        Kind {
            key: "bonsai",
            name: "bonsai",
            title: "bonsai",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(SurgeBonsai::default()),
        },
        // End of Surge XT's EQ and tone effects.
        Kind {
            key: "classic fm",
            name: "classic FM kit",
            title: "classic FM kit",
            insertable: true,
            category: KITS,
            make: || Arc::new(FmKit::stack(2)),
        },
        Kind {
            key: "instrument",
            name: "instrument kit",
            title: "instrument kit",
            insertable: true,
            category: KITS,
            make: || Arc::new(InstrumentKit::piano()),
        },
        Kind {
            key: "objects",
            name: "object-based kit",
            title: "object-based kit",
            insertable: true,
            category: KITS,
            make: || Arc::new(crate::modules::ObjectKit::new()),
        },
        Kind {
            key: "wavetable",
            name: "wavetable oscillator",
            title: "wavetable oscillator",
            insertable: true,
            category: OSCILLATORS,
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
            key: "sampler",
            name: "sampler",
            title: "sampler",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(crate::modules::Sampler::empty()),
        },
        Kind {
            key: "granular",
            name: "granular oscillator",
            title: "granular oscillator",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(GranularOscillator::empty()),
        },
        Kind {
            key: "mseg",
            name: "MSEG",
            title: "MSEG",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(Mseg::triangle()),
        },
        Kind {
            key: "dx7 lfo",
            name: "DX7 LFO",
            title: "DX7 LFO",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(crate::modules::dx7::Dx7Lfo),
        },
        Kind {
            key: "midi controller",
            name: "MIDI controller",
            title: "MIDI controller",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(MidiController::default()),
        },
        Kind {
            key: "envelope",
            name: "envelope",
            title: "envelope",
            insertable: true,
            category: MODULATORS,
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
            key: "gain",
            name: "gain",
            title: "gain",
            insertable: true,
            category: MIXING,
            make: || Arc::new(Gain { amplitude: 1.0 }),
        },
        Kind {
            key: "dry wet",
            name: "dry wet",
            title: "dry wet",
            insertable: true,
            category: MIXING,
            make: || Arc::new(DryWet { dry: 1.0, wet: 1.0 }),
        },
        Kind {
            key: "pan",
            name: "pan",
            title: "pan",
            insertable: true,
            category: MIXING,
            make: || Arc::new(Pan { pan: 0.0 }),
        },
        Kind {
            key: "binaural pan",
            name: "binaural pan",
            title: "binaural pan",
            insertable: true,
            category: MIXING,
            make: || Arc::new(BinauralPan::default()),
        },
        Kind {
            key: "filter",
            name: "filter",
            title: "filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Filter::low_pass(1000.0)),
        },
        Kind {
            key: "chamberlin",
            name: "Chamberlin filter",
            title: "Chamberlin filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(ChamberlinFilter::low_pass(1000.0)),
        },
        Kind {
            key: "sladder",
            name: "saturating ladder",
            title: "saturating ladder",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(SaturatingLadderFilter::default()),
        },
        Kind {
            key: "ring",
            name: "ring modulator",
            title: "ring modulator",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(RingModulator::default()),
        },
        Kind {
            key: "looped",
            name: "looped low pass",
            title: "looped low pass",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(LoopedLowPassFilter::default()),
        },
        Kind {
            key: "dcomb",
            name: "distorted comb",
            title: "distorted comb",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(DistortedCombFilter::default()),
        },
        Kind {
            key: "scream",
            name: "scream",
            title: "scream",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(ScreamFilter::default()),
        },
        Kind {
            key: "vowel",
            name: "vowel filter",
            title: "vowel filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(VowelFilter::default()),
        },
        Kind {
            key: "stages",
            name: "stage phaser",
            title: "stage phaser",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(StagePhaserFilter::default()),
        },
        Kind {
            key: "creverb",
            name: "comb reverb",
            title: "comb reverb",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(CombReverbFilter::default()),
        },
        Kind {
            key: "fcomb",
            name: "feedback comb",
            title: "feedback comb",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(FeedbackCombFilter::default()),
        },
        Kind {
            key: "dladder",
            name: "digital ladder",
            title: "digital ladder",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(DigitalLadderFilter::default()),
        },
        Kind {
            key: "ladder",
            name: "ladder filter",
            title: "ladder filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Ladder::low_pass(1000.0)),
        },
        Kind {
            key: "splitter",
            name: "band splitter",
            title: "band splitter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Splitter::new(3)),
        },
        Kind {
            key: "disperser",
            name: "disperser",
            title: "disperser",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Disperser::default()),
        },
        Kind {
            key: "delay",
            name: "delay",
            title: "delay",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Delay { time: 0.25, longest: 1.0 }),
        },
        Kind {
            key: "echo",
            name: "echo",
            title: "echo",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Echo::default()),
        },
        Kind {
            key: "supertap",
            name: "supertap",
            title: "supertap",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Supertap::default()),
        },
        Kind {
            key: "tape",
            name: "tape",
            title: "tape",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(TapeMachine::default()),
        },
        Kind {
            key: "chorus",
            name: "chorus",
            title: "chorus",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Chorus::default()),
        },
        Kind {
            key: "flanger",
            name: "flanger",
            title: "flanger",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Flanger::default()),
        },
        Kind {
            key: "reverb",
            name: "reverb",
            title: "reverb",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Reverb::default()),
        },
        Kind {
            key: "hall",
            name: "hall reverb",
            title: "hall reverb",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(HallReverb::default()),
        },
        Kind {
            key: "plate",
            name: "plate reverb",
            title: "plate reverb",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(PlateReverb::default()),
        },
        Kind {
            key: "classic reverb",
            name: "classic reverb",
            title: "classic reverb",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Reverb1::default()),
        },
        Kind {
            key: "lush reverb",
            name: "lush reverb",
            title: "lush reverb",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Reverb2::default()),
        },
        Kind {
            key: "spring reverb",
            name: "spring reverb",
            title: "spring reverb",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(SpringReverb::default()),
        },
        Kind {
            key: "nimbus",
            name: "nimbus",
            title: "Nimbus",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Nimbus::default()),
        },
        Kind {
            key: "string",
            name: "string",
            title: "string",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(StringResonator::default()),
        },
        Kind {
            key: "resonator",
            name: "resonator",
            title: "resonator",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Resonator::new(ResonatorKind::Bar, 24)),
        },
        Kind {
            key: "mallet",
            name: "mallet",
            title: "mallet",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(Mallet::default()),
        },
        Kind {
            key: "pickup",
            name: "pickup",
            title: "pickup",
            insertable: true,
            category: DISTORTION,
            make: || Arc::new(Pickup::default()),
        },
        Kind {
            key: "tube",
            name: "tube",
            title: "tube",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Tube::default()),
        },
        Kind {
            key: "breath",
            name: "breath",
            title: "breath",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(Breath::default()),
        },
        Kind {
            key: "bow",
            name: "bow",
            title: "bow",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(Bow::default()),
        },
        Kind {
            key: "phaser",
            name: "phaser",
            title: "phaser",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Phaser::default()),
        },
        Kind {
            key: "width",
            name: "width",
            title: "width",
            insertable: true,
            category: MIXING,
            make: || Arc::new(Width { width: 1.0, mono_below: 0.0 }),
        },
        Kind {
            key: "imager",
            name: "imager",
            title: "imager",
            insertable: true,
            category: MIXING,
            make: || Arc::new(Imager::default()),
        },
        Kind {
            key: "dc blocker",
            name: "DC blocker",
            title: "DC blocker",
            insertable: true,
            category: MIXING,
            make: || Arc::new(DcBlocker { frequency: 5.0 }),
        },
        Kind {
            key: "mid side split",
            name: "mid side split",
            title: "mid side split",
            insertable: true,
            category: MIXING,
            make: || Arc::new(MidSideSplit),
        },
        Kind {
            key: "mid side join",
            name: "mid side join",
            title: "mid side join",
            insertable: true,
            category: MIXING,
            make: || Arc::new(MidSideJoin),
        },
        Kind {
            key: "phase inverter",
            name: "phase inverter",
            title: "phase inverter",
            insertable: true,
            category: MIXING,
            make: || Arc::new(PhaseInverter { inverted: [true, true] }),
        },
        Kind {
            key: "distortion",
            name: "distortion",
            title: "distortion",
            insertable: true,
            category: DISTORTION,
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
            key: "shaper table",
            name: "shaper table",
            title: "shaper table",
            insertable: true,
            category: DISTORTION,
            make: || Arc::new(ShaperTable::default()),
        },
        Kind {
            key: "bit crusher",
            name: "bit crusher",
            title: "bit crusher",
            insertable: true,
            category: DISTORTION,
            make: || Arc::new(Crusher { bits: 8.0, mix: 1.0 }),
        },
        Kind {
            key: "waveshaper",
            name: "waveshaper",
            title: "waveshaper",
            insertable: true,
            category: DISTORTION,
            make: || Arc::new(crate::modules::SurgeWaveshaper::default()),
        },
        Kind {
            key: "eq",
            name: "EQ band",
            title: "EQ band",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(EqBand { band: EqResponse::Bell, frequency: 1000.0, gain: 0.0, q: 1.0 }),
        },
        Kind {
            key: "filter table",
            name: "filter table",
            title: "filter table",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(FilterTable::default()),
        },
        Kind {
            key: "superfilter",
            name: "superfilter",
            title: "superfilter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Superfilter::default()),
        },
        Kind {
            key: "formant",
            name: "formant filter",
            title: "formant filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Formant { vowel: 0.0, shift: 0.0 }),
        },
        Kind {
            key: "frequency shifter",
            name: "frequency shifter",
            title: "frequency shifter",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(FrequencyShifter { shift: 5.0, mix: 0.5 }),
        },
        Kind {
            key: "compressor",
            name: "compressor",
            title: "compressor",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Compressor::default()),
        },
        Kind {
            key: "multiband",
            name: "multiband compressor",
            title: "multiband compressor",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Multiband::default()),
        },
        Kind {
            key: "three band",
            name: "three-band compressor",
            title: "three-band compressor",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(ThreeBandCompressor::default()),
        },
        Kind {
            key: "convolver",
            name: "convolver",
            title: "convolver",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Convolver::empty()),
        },
        Kind {
            key: "spectral compressor",
            name: "spectral compressor",
            title: "spectral compressor",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(SpectralCompressor::default()),
        },
        Kind {
            key: "buffer glitch",
            name: "buffer glitch",
            title: "buffer glitch",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(BufferGlitch::default()),
        },
        Kind {
            key: "granulator",
            name: "granulator",
            title: "granulator",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Granulator::default()),
        },
        Kind {
            key: "level follower",
            name: "level follower",
            title: "level follower",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(Follower { attack: 0.005, release: 0.05 }),
        },
        Kind {
            key: "korg 35",
            name: "Korg 35",
            title: "Korg 35",
            insertable: true,
            category: FILTERS,
            make: || {
                Arc::new(Korg35 { high_pass: false, cutoff: 1000.0, resonance: 0.3, saturation: 1.0, tracking: 0.0 })
            },
        },
        Kind {
            key: "diode ladder",
            name: "diode ladder",
            title: "diode ladder",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(DiodeLadder { poles: 4, cutoff: 1000.0, resonance: 0.3, tracking: 0.0 }),
        },
        Kind {
            key: "ob-xd 12 db",
            name: "OB-Xd 12 dB filter",
            title: "OB-Xd 12 dB filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(ObxdFilter::new(ObxdPoles::Twelve)),
        },
        Kind {
            key: "ob-xd 24 db",
            name: "OB-Xd 24 dB filter",
            title: "OB-Xd 24 dB filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(ObxdFilter { mode: 3, ..ObxdFilter::new(ObxdPoles::TwentyFour) }),
        },
        Kind {
            key: "xpander",
            name: "Xpander filter",
            title: "Xpander filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(ObxdFilter::new(ObxdPoles::Xpander)),
        },
        Kind {
            key: "cutoff warp",
            name: "cutoff warp filter",
            title: "cutoff warp filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(WarpFilter::new(calmsynth_dsp::surge::warp::Warp::Cutoff)),
        },
        Kind {
            key: "resonance warp",
            name: "resonance warp filter",
            title: "resonance warp filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(WarpFilter::new(calmsynth_dsp::surge::warp::Warp::Resonance)),
        },
        Kind {
            key: "tri-pole",
            name: "tri-pole filter",
            title: "tri-pole filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(TriPoleFilter::default()),
        },
        Kind {
            key: "fast svf",
            name: "fast SVF filter",
            title: "fast SVF filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(FastSvfFilter::default()),
        },
        Kind {
            key: "cascade svf",
            name: "cascade SVF filter",
            title: "cascade SVF filter",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(CascadeSvfFilter::default()),
        },
        Kind {
            key: "comb",
            name: "comb",
            title: "comb",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(Comb::default()),
        },
        Kind {
            key: "unison",
            name: "unison effect",
            title: "unison effect",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(UnisonEffect::default()),
        },
        Kind {
            key: "quad",
            name: "quad chorus",
            title: "quad chorus",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(QuadChorusEffect::default()),
        },
        Kind {
            key: "sweep",
            name: "sweep flanger",
            title: "sweep flanger",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(SweepFlangerEffect::default()),
        },
        Kind {
            key: "spread",
            name: "spread phaser",
            title: "spread phaser",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(SpreadPhaserEffect::default()),
        },
        Kind {
            key: "static phaser",
            name: "static phaser",
            title: "static phaser",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(StaticPhaser::default()),
        },
        Kind {
            key: "pitch shifter",
            name: "pitch shifter",
            title: "pitch shifter",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(PitchShifter { shift: 12.0, window: 40.0, mix: 0.5 }),
        },
        Kind {
            key: "vocoder",
            name: "vocoder",
            title: "vocoder",
            insertable: true,
            category: EFFECTS,
            make: || Arc::new(Vocoder::default()),
        },
        Kind {
            key: "noise",
            name: "noise",
            title: "noise",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(Noise { colour: NoiseColour::White, stereo: true }),
        },
        Kind {
            key: "sample and hold",
            name: "sample and hold",
            title: "sample and hold",
            insertable: true,
            category: OSCILLATORS,
            make: || Arc::new(SampleAndHold::hertz(2.0)),
        },
        Kind {
            key: "macro",
            name: "macro",
            title: "macro",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(Macro::new(0)),
        },
        Kind {
            key: "flow",
            name: "flow",
            title: "flow",
            insertable: true,
            category: FLOWS,
            make: || Arc::new(Flow::default()),
        },
        Kind {
            key: "control",
            name: "control",
            title: "control",
            insertable: true,
            category: FLOWS,
            make: || Arc::new(Control::default()),
        },
        Kind {
            key: "morph",
            name: "morph",
            title: "morph",
            insertable: true,
            category: FLOWS,
            make: || Arc::new(Morph::default()),
        },
        Kind {
            key: "alternator",
            name: "alternator",
            title: "alternator",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(Alternator { steps: 2, order: AlternatorOrder::InTurn }),
        },
        Kind {
            key: "flip-flop",
            name: "flip-flop",
            title: "flip-flop",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(FlipFlop { retrigger: Retrigger::EveryNote }),
        },
        Kind {
            key: "lorenz",
            name: "Lorenz",
            title: "Lorenz",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(Lorenz { speed: 1.0 }),
        },
        Kind {
            key: "comparator",
            name: "comparator",
            title: "comparator",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(Comparator { hysteresis: 0.05 }),
        },
        Kind {
            key: "logic",
            name: "logic",
            title: "logic",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(Logic { operator: LogicOperator::And, invert: false }),
        },
        Kind {
            key: "math",
            name: "math",
            title: "math",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(Math { operator: MathOperator::Min }),
        },
        Kind {
            key: "function",
            name: "function",
            title: "function",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(Function::identity()),
        },
        Kind {
            key: "code",
            name: "code",
            title: "code",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(CodeModule::default()),
        },
        Kind {
            key: "map",
            name: "map",
            title: "map",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(Map::new()),
        },
        Kind {
            key: "constant",
            name: "constant",
            title: "constant",
            insertable: true,
            category: MODULATORS,
            make: || Arc::new(Constant::default()),
        },
        Kind {
            key: "counter",
            name: "counter",
            title: "counter",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(Counter { count: 2 }),
        },
        Kind {
            key: "probability gate",
            name: "probability gate",
            title: "probability gate",
            insertable: true,
            category: LOGIC,
            make: || Arc::new(ProbabilityGate { probability: 0.5 }),
        },
        Kind {
            key: "probe",
            name: "probe",
            title: "probe",
            insertable: true,
            category: DEBUGGING,
            make: || Arc::new(Probe::default()),
        },
        Kind {
            key: "wheel",
            name: "filter wheel",
            title: "filter wheel",
            insertable: true,
            category: SPECIALS,
            make: || Arc::new(FilterWheel::default()),
        },
        Kind {
            key: "interleaver",
            name: "sample interleaver",
            title: "sample interleaver",
            insertable: true,
            category: SPECIALS,
            make: || Arc::new(SampleInterleaver::default()),
        },
        Kind {
            key: "classic oscillator",
            name: "classic oscillator",
            title: "classic oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(SurgeClassic::default()),
        },
        Kind {
            key: "wavetable oscillator xt",
            name: "wavetable oscillator XT",
            title: "wavetable oscillator XT",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(SurgeWavetable::new(sine_table(), "sine")),
        },
        Kind {
            key: "envelope xt",
            name: "envelope XT",
            title: "envelope XT",
            insertable: true,
            category: SURGE_MODULATORS,
            make: || Arc::new(SurgeEnvelopeModule::default()),
        },
        Kind {
            key: "sine oscillator",
            name: "sine oscillator",
            title: "sine oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(SurgeSine::default()),
        },
        Kind {
            key: "fm2 oscillator",
            name: "FM2 oscillator",
            title: "FM2 oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(SurgeFm2::default()),
        },
        Kind {
            key: "fm3 oscillator",
            name: "FM3 oscillator",
            title: "FM3 oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(SurgeFm3::default()),
        },
        Kind {
            key: "s&h noise oscillator",
            name: "S&H noise oscillator",
            title: "S&H noise oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(SurgeSampleHold::default()),
        },
        Kind {
            key: "mid-side tool",
            name: "mid-side tool",
            title: "mid-side tool",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeMsTool::default()),
        },
        Kind {
            key: "frequency shifter xt",
            name: "frequency shifter XT",
            title: "frequency shifter XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeFrequencyShifter::default()),
        },
        Kind {
            key: "ring modulator xt",
            name: "ring modulator XT",
            title: "ring modulator XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeRingModulator::default()),
        },
        Kind {
            key: "tape xt",
            name: "tape XT",
            title: "tape XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeTape::default()),
        },
        Kind {
            key: "chow",
            name: "chow",
            title: "chow",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeChow::default()),
        },
        Kind {
            key: "resonator xt",
            name: "resonator XT",
            title: "resonator XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeResonator::default()),
        },
        Kind {
            key: "combulator",
            name: "combulator",
            title: "combulator",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeCombulator::default()),
        },
        Kind {
            key: "vocoder xt",
            name: "vocoder XT",
            title: "vocoder XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeVocoder::default()),
        },
        Kind {
            key: "convolution",
            name: "convolution",
            title: "convolution",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeConvolution::empty()),
        },
        Kind {
            key: "twist oscillator",
            name: "twist oscillator",
            title: "twist oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(SurgeTwist::default()),
        },
        Kind {
            key: "string oscillator",
            name: "string oscillator",
            title: "string oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(SurgeString::default()),
        },
        Kind {
            key: "sample and hold xt",
            name: "sample and hold XT",
            title: "sample and hold XT",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(SurgeSampleAndHold::default()),
        },
        Kind {
            key: "comb xt",
            name: "comb XT",
            title: "comb XT",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(SurgeComb::default()),
        },
        Kind {
            key: "vintage ladder",
            name: "vintage ladder",
            title: "vintage ladder",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(VintageLadder::default()),
        },
        Kind {
            key: "legacy ladder",
            name: "legacy ladder",
            title: "legacy ladder",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(LegacyLadder::default()),
        },
        Kind {
            key: "filter xt",
            name: "filter XT",
            title: "filter XT",
            insertable: true,
            category: FILTERS,
            make: || Arc::new(SurgeFilter::default()),
        },
        Kind {
            key: "lfo",
            name: "LFO",
            title: "LFO",
            insertable: true,
            category: SURGE_MODULATORS,
            make: || Arc::new(SurgeLfo::default()),
        },
        Kind {
            key: "filter block",
            name: "filter block",
            title: "filter block",
            insertable: true,
            category: SURGE,
            make: || Arc::new(crate::modules::SurgeFilterBlock::default()),
        },
        Kind {
            key: "window oscillator",
            name: "window oscillator",
            title: "window oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(crate::modules::SurgeWindow::new(sine_table(), "sine")),
        },
        Kind {
            key: "modern oscillator",
            name: "modern oscillator",
            title: "modern oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(crate::modules::SurgeModern::default()),
        },
        Kind {
            key: "alias oscillator",
            name: "alias oscillator",
            title: "alias oscillator",
            insertable: true,
            category: SURGE_OSCILLATORS,
            make: || Arc::new(crate::modules::SurgeAlias::default()),
        },
        Kind {
            key: "delay xt",
            name: "delay XT",
            title: "delay XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeDelay::default()),
        },
        Kind {
            key: "chorus xt",
            name: "chorus XT",
            title: "chorus XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeChorus::default()),
        },
        Kind {
            key: "flanger xt",
            name: "flanger XT",
            title: "flanger XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeFlanger::default()),
        },
        Kind {
            key: "phaser xt",
            name: "phaser XT",
            title: "phaser XT",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgePhaser::default()),
        },
        Kind {
            key: "rotary speaker",
            name: "rotary speaker",
            title: "rotary speaker",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeRotary::default()),
        },
        Kind {
            key: "floaty delay",
            name: "floaty delay",
            title: "floaty delay",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeFloatyDelay::default()),
        },
        Kind {
            key: "ensemble",
            name: "ensemble",
            title: "ensemble",
            insertable: true,
            category: SURGE_EFFECTS,
            make: || Arc::new(crate::modules::SurgeEnsemble::default()),
        },
        Kind {
            key: "combinator",
            name: "combinator",
            title: "combinator",
            insertable: true,
            category: SURGE,
            make: || Arc::new(crate::modules::SurgeCombinator::default()),
        },
        Kind {
            key: "noise xt",
            name: "noise XT",
            title: "noise XT",
            insertable: true,
            category: SURGE,
            make: || Arc::new(crate::modules::SurgeNoise::default()),
        },
        Kind {
            key: "low cut",
            name: "low cut",
            title: "low cut",
            insertable: true,
            category: SURGE,
            make: || Arc::new(crate::modules::SurgeLowCut::default()),
        },
        Kind {
            key: "hard clip",
            name: "hard clip",
            title: "hard clip",
            insertable: true,
            category: SURGE,
            make: || Arc::new(crate::modules::SurgeHardClip::default()),
        },
        Kind {
            key: "step sequencer",
            name: "step sequencer",
            title: "step sequencer",
            insertable: true,
            category: NOTES,
            make: || Arc::new(StepSequencer::default()),
        },
        Kind {
            key: "polyphonic sequencer",
            name: "polyphonic sequencer",
            title: "polyphonic sequencer",
            insertable: true,
            category: NOTES,
            make: || Arc::new(PolySequencer::default()),
        },
        Kind {
            key: "arpeggiator",
            name: "arpeggiator",
            title: "arpeggiator",
            insertable: true,
            category: NOTES,
            make: || Arc::new(Arpeggiator::default()),
        },
        Kind {
            key: "stack",
            name: "stack",
            title: "stack",
            insertable: true,
            category: NOTES,
            make: || Arc::new(Stack::default()),
        },
        Kind {
            key: "transport",
            name: "transport",
            title: "transport",
            insertable: true,
            category: NOTES,
            make: || Arc::new(TransportSignals),
        },
        Kind {
            key: "MIDI notes",
            name: "MIDI notes",
            title: "MIDI notes",
            insertable: false,
            category: CORE,
            make: || Arc::new(MidiNotes),
        },
        Kind {
            key: "note",
            name: "note",
            title: "note",
            insertable: false,
            category: CORE,
            make: || Arc::new(NoteSignals::default()),
        },
        Kind {
            key: "voice sum",
            name: "summed voices",
            title: "voice sum",
            insertable: false,
            category: CORE,
            make: || Arc::new(SummedVoices { amplitude: 1.0 }),
        },
        Kind {
            key: "modulation",
            name: "modulation",
            title: "modulation",
            insertable: false,
            category: CORE,
            make: || Arc::new(Modulation { lowest: -1.0, highest: 1.0, minimum: 0.0, maximum: 1.0 }),
        },
    ];
    with_airwindows(KINDS)
}

/// The kinds listed above, then Airwindows' effects, each a kind made from the list of them
/// (engine/src/modules/airwindows/), put together once.
fn with_airwindows(kinds: &'static [Kind]) -> &'static [Kind] {
    static ALL: OnceLock<Vec<Kind>> = OnceLock::new();
    ALL.get_or_init(|| kinds.iter().copied().chain(crate::modules::airwindows::kinds()).collect())
}

/// The kind a request names.
pub fn by_key(key: &str) -> Option<&'static Kind> {
    kinds().iter().find(|kind| kind.key == key)
}

impl Kind {
    /// The first step of its category: the one of [`CATEGORIES`] it is under.
    pub fn top(&self) -> &'static str {
        self.category.split('/').next().unwrap_or(self.category)
    }
}

/// The kind the engine calls `name`.
pub fn by_name(name: &str) -> Option<&'static Kind> {
    kinds().iter().find(|kind| kind.name == name)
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
        format!("A shortcut to the {} module, with {chosen}. {}", kind.title, description_of(kind.name))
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
    const VA: &str = "oscillators/VA";
    const NOISE: &str = "oscillators/noise";
    const STATE_VARIABLE: &str = "filters/state variable";
    const LADDER: &str = "filters/ladder";
    const KORG: &str = "filters/Korg 35";
    const DIODE: &str = "filters/diode ladder";
    const EQ: &str = "filters/EQ";
    const SPLITTER: &str = "filters/band splitter";
    const GATES: &str = "logic/gates";
    const MATH: &str = "logic/math";
    const INSTRUMENT: &str = "kits/instrument kit";
    const BREATH: &str = "oscillators/breath";
    const CHAMBERLIN: &str = "filters/Chamberlin";
    const DIGITAL: &str = "filters/digital ladder";
    const SCREAM: &str = "filters/scream";
    const RESONATOR: &str = "filters/resonator";
    const NIMBUS: &str = "effects/Nimbus";
    static SHORTCUTS: &[Shortcut] = &[
        to("piano", INSTRUMENT, "instrument", &[("preset", "piano")]),
        to("marimba", INSTRUMENT, "instrument", &[("preset", "marimba")]),
        to("clarinet", INSTRUMENT, "instrument", &[("preset", "clarinet")]),
        to("flute", INSTRUMENT, "instrument", &[("preset", "flute")]),
        to("pan flute", INSTRUMENT, "instrument", &[("preset", "pan flute")]),
        to("bowed string", INSTRUMENT, "instrument", &[("preset", "bowed string")]),
        to("sine", VA, "va", &[("shape", "sine")]),
        to("triangle", VA, "va", &[("shape", "triangle")]),
        to("saw", VA, "va", &[("shape", "saw")]),
        to("square", VA, "va", &[("shape", "square")]),
        under("breath reed", "reed", BREATH, "breath", &[("kind", "reed")]),
        under("breath jet", "jet", BREATH, "breath", &[("kind", "jet")]),
        to("white noise", NOISE, "noise", &[("colour", "white")]),
        to("pink noise", NOISE, "noise", &[("colour", "pink")]),
        to("brown noise", NOISE, "noise", &[("colour", "brown")]),
        to("low pass", STATE_VARIABLE, "filter", &[("response", "low pass")]),
        to("band pass", STATE_VARIABLE, "filter", &[("response", "band pass")]),
        to("high pass", STATE_VARIABLE, "filter", &[("response", "high pass")]),
        to("notch", STATE_VARIABLE, "filter", &[("response", "notch")]),
        to("peak", STATE_VARIABLE, "filter", &[("response", "peak")]),
        to("low pass 6 dB", STATE_VARIABLE, "filter", &[("response", "low pass 6 dB")]),
        to("high pass 6 dB", STATE_VARIABLE, "filter", &[("response", "high pass 6 dB")]),
        under("Chamberlin low pass", "low pass", CHAMBERLIN, "chamberlin", &[("response", "low pass")]),
        under("Chamberlin band pass", "band pass", CHAMBERLIN, "chamberlin", &[("response", "band pass")]),
        under("Chamberlin high pass", "high pass", CHAMBERLIN, "chamberlin", &[("response", "high pass")]),
        under("Chamberlin notch", "notch", CHAMBERLIN, "chamberlin", &[("response", "notch")]),
        under("Chamberlin peak", "peak", CHAMBERLIN, "chamberlin", &[("response", "peak")]),
        under("Chamberlin low pass 6 dB", "low pass 6 dB", CHAMBERLIN, "chamberlin", &[("response", "low pass 6 dB")]),
        under("Chamberlin high pass 6 dB", "high pass 6 dB", CHAMBERLIN, "chamberlin", &[("response", "high pass 6 dB")]),
        under("Chamberlin low band high", "low band high", CHAMBERLIN, "chamberlin", &[("response", "low band high")]),
        under("Chamberlin low peak high", "low peak high", CHAMBERLIN, "chamberlin", &[("response", "low peak high")]),
        under("Chamberlin low notch high", "low notch high", CHAMBERLIN, "chamberlin", &[("response", "low notch high")]),
        under("Chamberlin band peak notch", "band peak notch", CHAMBERLIN, "chamberlin", &[("response", "band peak notch")]),
        under("Chamberlin add bass", "add bass", CHAMBERLIN, "chamberlin", &[("response", "add bass")]),
        under("Chamberlin low shelf", "low shelf", CHAMBERLIN, "chamberlin", &[("response", "low shelf")]),
        under("Chamberlin bell", "bell", CHAMBERLIN, "chamberlin", &[("response", "bell")]),
        under("Chamberlin high shelf", "high shelf", CHAMBERLIN, "chamberlin", &[("response", "high shelf")]),
        under("Chamberlin low shelf 6 dB", "low shelf 6 dB", CHAMBERLIN, "chamberlin", &[("response", "low shelf 6 dB")]),
        under("Chamberlin high shelf 6 dB", "high shelf 6 dB", CHAMBERLIN, "chamberlin", &[("response", "high shelf 6 dB")]),
        under("ladder low pass 24 dB", "low pass 24 dB", LADDER, "ladder", &[("response", "low pass 24 dB")]),
        under("ladder low pass 12 dB", "low pass 12 dB", LADDER, "ladder", &[("response", "low pass 12 dB")]),
        under("ladder band pass", "band pass", LADDER, "ladder", &[("response", "band pass")]),
        under("ladder high pass", "high pass", LADDER, "ladder", &[("response", "high pass")]),
        under("Korg 35 low pass", "low pass", KORG, "korg 35", &[("response", "low pass")]),
        under("Korg 35 high pass", "high pass", KORG, "korg 35", &[("response", "high pass")]),
        under("diode ladder 24 dB", "24 dB", DIODE, "diode ladder", &[("response", "24 dB")]),
        under("diode ladder 18 dB", "18 dB", DIODE, "diode ladder", &[("response", "18 dB")]),
        under("diode ladder 12 dB", "12 dB", DIODE, "diode ladder", &[("response", "12 dB")]),
        under("diode ladder 6 dB", "6 dB", DIODE, "diode ladder", &[("response", "6 dB")]),
        under("digital ladder 24 dB", "24 dB", DIGITAL, "dladder", &[("response", "low pass 24 dB")]),
        under("digital ladder 18 dB", "18 dB", DIGITAL, "dladder", &[("response", "low pass 18 dB")]),
        under("digital ladder 12 dB", "12 dB", DIGITAL, "dladder", &[("response", "low pass 12 dB")]),
        under("digital ladder 6 dB", "6 dB", DIGITAL, "dladder", &[("response", "low pass 6 dB")]),
        under("scream low pass", "low pass", SCREAM, "scream", &[("response", "low pass")]),
        under("scream band pass", "band pass", SCREAM, "scream", &[("response", "band pass")]),
        under("resonator bar", "bar", RESONATOR, "resonator", &[("kind", "bar")]),
        under("resonator tine", "tine", RESONATOR, "resonator", &[("kind", "tine")]),
        under("resonator membrane", "membrane", RESONATOR, "resonator", &[("kind", "membrane")]),
        under("resonator plate", "plate", RESONATOR, "resonator", &[("kind", "plate")]),
        under("resonator string", "string", RESONATOR, "resonator", &[("kind", "string")]),
        under("resonator closed tube", "closed tube", RESONATOR, "resonator", &[("kind", "closed tube")]),
        under("resonator formula", "formula", RESONATOR, "resonator", &[("kind", "formula")]),
        to("bell", EQ, "eq", &[("band", "bell")]),
        to("low shelf", EQ, "eq", &[("band", "low shelf")]),
        to("high shelf", EQ, "eq", &[("band", "high shelf")]),
        to("exact splitter", SPLITTER, "splitter", &[("sum", "exact")]),
        to("Linkwitz-Riley splitter", SPLITTER, "splitter", &[("sum", "Linkwitz-Riley")]),
        to("linear-phase splitter", SPLITTER, "splitter", &[("sum", "linear phase")]),
        under("Nimbus granularizer", "granularizer", NIMBUS, "nimbus", &[("mode", "granularizer")]),
        under("Nimbus pitch shifter", "pitch shifter", NIMBUS, "nimbus", &[("mode", "pitch shifter")]),
        under("Nimbus looping delay", "looping delay", NIMBUS, "nimbus", &[("mode", "looping delay")]),
        under("Nimbus spectral madness", "spectral madness", NIMBUS, "nimbus", &[("mode", "spectral madness")]),
        to("soft clipper", DISTORTION, "distortion", &[("shape", "soft")]),
        to("hard clipper", DISTORTION, "distortion", &[("shape", "hard")]),
        to("wavefolder", DISTORTION, "distortion", &[("shape", "fold")]),
        to("lopsided shaper", DISTORTION, "distortion", &[("shape", "lopsided")]),
        to("tube shaper", DISTORTION, "distortion", &[("shape", "tube")]),
        to("soft knee clipper", DISTORTION, "distortion", &[("shape", "soft knee")]),
        to("diode clipper", DISTORTION, "distortion", &[("shape", "diode")]),
        to("diode sine shaper", DISTORTION, "distortion", &[("shape", "diode sine")]),
        to("linear wavefolder", DISTORTION, "distortion", &[("shape", "linear fold")]),
        to("sine wavefolder", DISTORTION, "distortion", &[("shape", "sine fold")]),
        to("zero square shaper", DISTORTION, "distortion", &[("shape", "zero square")]),
        to("asymmetric shaper", DISTORTION, "distortion", &[("shape", "asymmetric")]),
        to("rectifier", DISTORTION, "distortion", &[("shape", "rectify")]),
        to("sine shaper", DISTORTION, "distortion", &[("shape", "sine shaper")]),
        to("stomp box", DISTORTION, "distortion", &[("shape", "stomp box")]),
        to("tape saturator", DISTORTION, "distortion", &[("shape", "tape")]),
        to("and", GATES, "logic", &[("operator", "and")]),
        to("or", GATES, "logic", &[("operator", "or")]),
        to("xor", GATES, "logic", &[("operator", "xor")]),
        to("nand", GATES, "logic", &[("operator", "and"), ("invert", "on")]),
        to("nor", GATES, "logic", &[("operator", "or"), ("invert", "on")]),
        to("xnor", GATES, "logic", &[("operator", "xor"), ("invert", "on")]),
        to("not", GATES, "logic", &[("operator", "a"), ("invert", "on")]),
        to("min", MATH, "math", &[("operator", "min")]),
        to("max", MATH, "math", &[("operator", "max")]),
        to("difference", MATH, "math", &[("operator", "difference")]),
        to("absolute value", MATH, "math", &[("operator", "absolute value")]),
        to("crossfade", MATH, "math", &[("operator", "crossfade")]),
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
            Self::Kind(kind) => kind.category,
            Self::Shortcut(shortcut) => shortcut.category,
        }
    }

    pub fn description(&self) -> String {
        match self {
            Self::Kind(kind) => description_of(kind.name).to_string(),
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
/// or not.
pub fn entry(key: &str) -> Option<Entry> {
    shortcuts()
        .iter()
        .find(|shortcut| shortcut.key == key)
        .map(Entry::Shortcut)
        .or_else(|| kinds().iter().find(|kind| kind.insertable && kind.key == key).map(Entry::Kind))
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
