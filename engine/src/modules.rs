//! The modules a patch is made of.

use crate::module::{Combines, Input, Module, Numbering};

pub use additive::{
    Algorithm as OperatorAlgorithm, ExcitableMorph, Flutter, Follower as PartialFollower, Imprint, IntervalMode,
    Intervals, Lag, LiveResynthesis, Loudest, LoudestShape, Magnet, MagnetTargets, NotHarmonic, Operators,
    OtherSpectralDelay, PartialCompressor, Phase, PhaseShape, Phasing, Resynthesis, ResynthesisLocking, Saturator,
    SpectralDelay, Stack as PartialStack, SyncPartials, SyncShape,
};
pub use additive::{
    Choose, ChooseMode, Envelopes, EnvelopesShape, FilterShape, HarmonicShape, Harmonics, Level, LevelShape,
    Mix as PartialMix, ModeBody, ModePartials, Morph as PartialMorph, NotchSpacing, Notches, NotchesShape, Numbers,
    PartialFilter, PartialResponse, PartialShape, Placing, Render, Shaper, SidebandModulation, Sidebands, Spread,
    SpreadShape, Stretch, StretchShape, Tilt, TiltShape, WavetablePartials,
};
pub use calmsynth_dsp::crossover::Split;
pub use calmsynth_dsp::eq::Band as EqResponse;
pub use calmsynth_dsp::filter_table::Phase as FilterTablePhase;
pub use calmsynth_dsp::ladder::LadderResponse;
pub use calmsynth_dsp::mallet::BlowShape;
pub use calmsynth_dsp::oversample::Factor as Oversampling;
pub use calmsynth_dsp::shaper::Shape as DistortionShape;
pub use calmsynth_dsp::shaper_table::Overflow;
pub use calmsynth_dsp::spectral_compressor::Mode as SpectralMode;
pub use calmsynth_dsp::superfilter::{Point as SuperfilterPoint, Response as SuperfilterResponse};
pub use calmsynth_dsp::svf::Response;
pub use calmsynth_dsp::tube::Mouth as TubeMouth;
pub use core::{MOST_BEND, MidiNotes, Modulation, NoteSignals, Output, SummedVoices};
pub use debugging::{Probe, ProbeReads, ProbeWhen};
pub use distortion::{Crusher, Distortion, Pickup, ShaperTable, default_shaper_table};
pub use effects::{
    Autotune, BufferGlitch, Chorus, Compressor, Convolver, Delay, Echo, Erosion, ErosionMode, Flanger,
    FrequencyShifter, Granulator, HallReverb, MOST_TAPS, Multiband, MultibandBand, Nimbus, Phaser, PitchShifter,
    PlateReverb, QuadChorusEffect, Reverb, Reverb1, Reverb2, SpectralCompressor, SpectralMatch, SpectralWay,
    SpreadPhaserEffect, SpringReverb, Supertap, SweepFlangerEffect, Tap, Tape, TapeMachine, Texture, TextureMode,
    ThreeBandCompressor, UnisonEffect, Vocoder, compressed, raised,
};
pub use filters::BandReject;
pub use filters::TriPoleFilter;
pub use filters::WarpFilter;
pub use filters::{CascadeSvfFilter, FastSvfFilter};
pub use filters::{
    ChamberlinFilter, Comb, CombReverbFilter, DigitalLadderFilter, DiodeLadder, Disperser, DistortedCombFilter, EqBand,
    FeedbackCombFilter, Filter, Formant, Korg35, Ladder, LoopedLowPassFilter, MOST_STRINGS, ModeFormula, Resonator,
    ResonatorKind, RingModulator, SaturatingLadderFilter, ScreamFilter, Splitter, StagePhaserFilter, StaticPhaser,
    StringResonator, Superfilter, SuperfilterBand, Tube, VowelFilter,
};
pub use filters::{FilterTable, default_filter_table};
pub use filters::{LegacyLadder, SurgeComb, SurgeFilter, SurgeSampleAndHold, VintageLadder};
pub use filters::{ObxdFilter, ObxdPoles};
pub use flows::{
    CHOICE_FADE_SECONDS, Control, ControlType, Distribution, Flow, MOST_OPTIONS, MOST_SNAPSHOTS, MOST_TARGETS, Morph,
    MorphSpace, MorphTarget, UNITS, unit_index, unit_is_exponential,
};
pub use granular::{GrainRests, Quantize};
pub use kits::{
    Destination, Exciter, FmKit, FmWave, HologramKit, Instrument, InstrumentKit, KitBody, LaunchMode, LauncherSettings,
    MOST_SCRIPT_PARTS, MOST_SCRIPT_POINTS, ObjectKit, Operator, Part, PianoKit, ScriptPart, ScriptPoint, SoundScript,
    blueprints, dx7, objects, presets,
};
pub use logic::{
    CodeModule, CodeReset, CodeSource, CodeUnit, Comparator, Counter, FUNCTION_PLACES, FlipFlop, Function,
    FunctionRange, Logic, LogicOperator, Lookup, MOST_ENTRIES, MOST_VARIABLES, Map, Math, MathOperator,
    ProbabilityGate, Variable, VariableKind, VariableType, library_from, library_text,
};
pub use meta::{Compander, MidSideProcessor, Oversampler, StackFunction, Stacker, TimeMultiplier, Undersampler};
pub use specials::{
    ClaspSlope, ClaspWiring, CombMotion, CombPattern, CombSigns, FilterClasp, FilterWheel, InterleaverSmoothing,
    SampleInterleaver, SpectralWaves, Ultracomb, WavesComb, WavesMode, WavesWater, WavesWave, WheelKind, Whipcrack,
};
pub use surge::SurgeAlias;
pub use surge::SurgeChorus;
pub use surge::SurgeCombulator;
pub use surge::SurgeConvolution;
pub use surge::SurgeDelay;
pub use surge::SurgeEnsemble;
pub use surge::SurgeFlanger;
pub use surge::SurgeFloatyDelay;
pub use surge::SurgeFrequencyShifter;
pub use surge::SurgeModern;
pub use surge::SurgeMsTool;
pub use surge::SurgePhaser;
pub use surge::SurgeResonator;
pub use surge::SurgeRingModulator;
pub use surge::SurgeRotary;
pub use surge::SurgeString;
pub use surge::SurgeVocoder;
pub use surge::SurgeWindow;
pub use surge::{
    SurgeChow, SurgeClassic, SurgeEnvelopeModule, SurgeFm2, SurgeFm3, SurgeLfo, SurgeSampleHold, SurgeSine, SurgeTape,
    SurgeTwist, SurgeWaveshaper, SurgeWavetable,
};
// Surge XT's EQ and tone effects.
pub use mixing::{
    BinauralPan, DcBlocker, DryWet, Gain, HOST_INPUT_CHANNELS_TAKEN, HOST_INPUT_PORTS, HostInputSignals, Imager,
    MidSideJoin, MidSideSplit, Pan, PhaseInverter, Width,
};
pub use modulators::{
    Alternator, AlternatorOrder, Constant, Envelope, EnvelopeCurves, EnvelopeMode, Follower, Lorenz, Macro,
    MidiController, NoteTimingSignal, StageShape, TimingReads,
};
pub use notes::{
    ArpMode, Arpeggiator, Chord, PitchDetector, PolySequencer, Root, SequencedNote, Stack, Step, StepKind, StepSequencer,
    TransportSignals,
};
/// The polyphonic sequencer's and the stack's bounds, by the paths the clip import and the engine
/// name them.
pub use notes::{polyphonic_sequencer as sequencer, stack};
pub use oscillators::{
    ALIASED, Bow, Breath, BreathKind, FrameInterpolation, GranularOscillator, HoldSource, Mallet, Mseg, MsegCurve,
    MsegMode, MsegPoint, MsegRange, MsegRelease, Noise, NoiseColour, Oscillator, SampleAndHold, Sampler, Shape,
    Smoothing, SpreadMode, SyncMode, SyncSmoothing, WavetableOscillator,
};
pub use surge::SurgeBonsai;
pub use surge::SurgeFilterBlock;
pub use surge::{SurgeCombinator, SurgeHardClip, SurgeLowCut, SurgeNoise};
pub use surge::{
    SurgeConditioner, SurgeDistortion, SurgeEq, SurgeExciter, SurgeGraphicEq, SurgeNeuron, SurgeTreemonster,
    SurgeWaveshaperEffect,
};

mod additive;
pub mod airwindows;
mod core;
mod debugging;
mod distortion;
mod dynamics;
mod effects;
mod filters;
mod flows;
mod granular;
mod kits;
mod logic;
mod meta;
mod mixing;
mod modulators;
mod notes;
mod oscillators;
mod random;
mod specials;
mod surge;
pub mod electra;

/// Whether two runs of samples are alike in every bit.
pub(crate) fn same(a: &[f32], b: &[f32]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// When an oscillator goes back to the start of its wave, or an envelope that is already open
/// begins again. It matters most to a global module, which hears every key, and to a voice that is
/// taken for a new note while its key is still held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Retrigger {
    /// Never: an oscillator runs free, and nothing a key does moves it. Not for envelopes.
    Never,
    /// Whenever a key is pressed.
    EveryNote,
    /// Only when a key is pressed and none was held.
    FirstNote,
    /// Whenever the module's trigger input opens, and never for a key: a sample played when an
    /// envelope ends, or a wave begun on each step of a rhythm. Not for envelopes.
    Trigger,
}

impl Retrigger {
    /// Whether a key pressed, `first` where none was held before it, sends an oscillator back to
    /// the start of its wave.
    pub fn restarts(self, first: bool) -> bool {
        match self {
            Self::Never | Self::Trigger => false,
            Self::EveryNote => true,
            Self::FirstNote => first,
        }
    }

    /// As the setting chooses it, from [`crate::settings::options::OSCILLATOR_RETRIGGERS`].
    pub(crate) fn for_oscillator(chosen: usize) -> Self {
        [Self::Never, Self::EveryNote, Self::FirstNote, Self::Trigger][chosen]
    }

    /// Where it is in [`crate::settings::options::OSCILLATOR_RETRIGGERS`].
    pub(crate) fn oscillator_choice(self) -> usize {
        match self {
            Self::Never => 0,
            Self::EveryNote => 1,
            Self::FirstNote => 2,
            Self::Trigger => 3,
        }
    }

    /// As the setting of a source that always begins with a note unless told otherwise chooses
    /// it, from [`crate::settings::options::SOURCE_RETRIGGERS`].
    pub(crate) fn for_source(chosen: usize) -> Self {
        [Self::EveryNote, Self::FirstNote, Self::Trigger][chosen]
    }

    /// Where it is in [`crate::settings::options::SOURCE_RETRIGGERS`].
    pub(crate) fn source_choice(self) -> usize {
        match self {
            Self::EveryNote | Self::Never => 0,
            Self::FirstNote => 1,
            Self::Trigger => 2,
        }
    }

    /// The trigger input: a gate resting closed, what is connected adding, in use only while the
    /// module is begun again by it. Last among a module's inputs, so that the rest keep their
    /// numbers.
    pub(crate) fn input(self) -> Input {
        Input::gate("trigger", 0.0, Combines::Adds).used(self == Self::Trigger)
    }

    /// `module`, of `voices` voices, begun again by its trigger at its input `port`, where it is
    /// retriggered so; otherwise as it is.
    pub(crate) fn wrap(self, module: Box<dyn Module>, port: usize, numbering: Numbering) -> Box<dyn Module> {
        if self == Self::Trigger {
            crate::module::Triggered::wrap(module, port, numbering.count, numbering.hears_numbers(port))
        } else {
            module
        }
    }

    /// What [`Retrigger::wrap`] allocates.
    pub(crate) fn memory(self, voices: usize) -> usize {
        if self == Self::Trigger { crate::module::Triggered::memory(voices) } else { 0 }
    }
}

#[cfg(test)]
mod ticks {
    use super::*;
    use crate::module::{Buffer, Inputs, LANES, Layout, MACROS, Numbering, Outputs, Voices};
    use crate::module::{EngineConfig, ModuleSpec, Note};

    /// Each kind that ticks gives, a sample at a time by its tick, the same bits as by its process
    /// over spans of one sample, over inputs that wander and leap, with its state carried on.
    fn ticks_as_it_processes(spec: &dyn ModuleSpec) {
        assert!(spec.ticks(), "{}", spec.name());
        let config = EngineConfig::at(48_000.0);
        let (inputs, outputs) = (spec.inputs(), spec.outputs());
        let in_channels: Vec<usize> = inputs.iter().map(|input| input.signal.channels()).collect();
        let out_channels: Vec<usize> = outputs.iter().map(|output| output.signal.channels()).collect();
        let (in_firsts, out_firsts) =
            (Layout::firsts(in_channels.iter().copied(), 1), Layout::firsts(out_channels.iter().copied(), 1));
        let (in_count, out_count) = (in_channels.iter().sum::<usize>(), out_channels.iter().sum::<usize>());
        let mut processed = spec.build(&config, Numbering::all(1));
        let mut ticked = spec.build(&config, Numbering::all(1));
        let mut in_buffers: Vec<Buffer> = vec![[0.0; crate::module::CHUNK]; in_count];
        let mut out_buffers: Vec<Buffer> = vec![[0.0; crate::module::CHUNK]; out_count];
        let (notes, macros) = ([Note::NONE], [0.0f32; MACROS]);
        let mut seed = 12345u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as f32 / (1 << 24) as f32
        };
        for sample in 0..2000 {
            let at = sample % crate::module::CHUNK;
            // Inputs near their rests, now and then far off, as a loop hears them.
            let values: Vec<f32> = (0..in_count)
                .map(|n| if next() < 0.05 { next() * 40.0 - 20.0 } else { next() * 0.01 + 0.001 * n as f32 })
                .collect();
            for (buffer, &value) in in_buffers.iter_mut().zip(&values) {
                buffer[at] = value;
            }
            processed.process(
                &Voices::new(&[0], &notes, &macros),
                Inputs::new(&in_buffers, Layout::new(&in_firsts, 1), at, at + 1),
                Outputs::new(&mut out_buffers, Layout::new(&out_firsts, 1), at, at + 1),
            );
            let lanes: Vec<[f32; LANES]> = values.iter().map(|&value| [value; LANES]).collect();
            let mut out = vec![[0.0f32; LANES]; out_count];
            ticked.tick_lanes(&[0], &notes, &lanes, &mut out);
            for (channel, value) in out.iter().enumerate() {
                assert_eq!(
                    value[0].to_bits(),
                    out_buffers[channel][at].to_bits(),
                    "{} sample {sample} output {channel}",
                    spec.name()
                );
            }
        }
    }

    #[test]
    fn the_kinds_that_tick_tick_as_they_process() {
        ticks_as_it_processes(&Gain { amplitude: 1.0 });
        ticks_as_it_processes(&DryWet { dry: 1.0, wet: 0.5 });
        ticks_as_it_processes(&Modulation { lowest: -1.0, highest: 1.0, minimum: 0.0, maximum: 0.5 });
        ticks_as_it_processes(&crate::modules::Delay { time: 0.01, longest: 0.2 });
    }
}
