//! Every kind of module the synthesizer has, in one list: what a request names it by, what it is
//! called, whether the player may insert one, and how a new one is made. The plugin's catalogue,
//! the patch file's blanks, and the tests every kind is held to all read it, so that a new kind is
//! added here once and nowhere else.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use calmsynth_dsp::wavetable::Wavetable;

use crate::module::ModuleSpec;
use crate::modules::LegacyLadder;
use crate::modules::SurgeComb;
use crate::modules::SurgeFilter;
use crate::modules::SurgeSampleAndHold;
use crate::modules::SurgeString;
use crate::modules::TriPoleFilter;
use crate::modules::VintageLadder;
use crate::modules::WarpFilter;
use crate::modules::{
    Alternator, AlternatorOrder, Arpeggiator, Autotune, BinauralPan, Bow, Breath, BufferGlitch, ChamberlinFilter,
    Chorus, CodeModule, Comb, CombReverbFilter, Comparator, Compressor, Constant, Control, Convolver, Counter, Crusher,
    DcBlocker, Delay, DigitalLadderFilter, DiodeLadder, Disperser, DistortedCombFilter, Distortion, DistortionShape,
    DryWet, Echo, Envelope, EnvelopeMode, EqBand, EqResponse, Erosion, FeedbackCombFilter, Filter, FilterTable,
    FilterWheel, Flanger, FlipFlop, Flow, FmKit, Follower, Formant, FrameInterpolation, FrequencyShifter, Function,
    Gain, GranularOscillator, Granulator, HallReverb, HostInputSignals, Imager, InstrumentKit, Korg35, Ladder, Logic,
    LogicOperator, LoopedLowPassFilter, Lorenz, Macro, Mallet, Map, Math, MathOperator, MidSideJoin, MidSideSplit,
    MidiController, MidiNotes, Modulation, Morph, Mseg, Multiband, Nimbus, Noise, NoiseColour, NoteSignals, NoteTimingSignal,
    Oscillator,
    Oversampler, Oversampling, Pan, PhaseInverter, Phaser, Pickup, PitchDetector, PitchShifter, PlateReverb,
    PolySequencer, ProbabilityGate, Probe, QuadChorusEffect, Resonator, ResonatorKind, Retrigger, Reverb, Reverb1,
    Reverb2, RingModulator, SampleAndHold, SampleInterleaver, SaturatingLadderFilter, ScreamFilter, ShaperTable,
    SpectralCompressor, SpectralMatch, Splitter, SpreadPhaserEffect, SpringReverb, Stack, StagePhaserFilter,
    StaticPhaser, StepSequencer, StringResonator, SummedVoices, Superfilter, Supertap, SurgeClassic,
    SurgeEnvelopeModule, SurgeFm2, SurgeFm3, SurgeLfo, SurgeSampleHold, SurgeSine, SurgeTwist, SurgeWavetable,
    SweepFlangerEffect, TapeMachine, Texture, ThreeBandCompressor, TimeMultiplier, TransportSignals, Tube,
    UnisonEffect, Vocoder, VowelFilter, WavetableOscillator, Whipcrack, Width,
};
use crate::modules::{
    BandReject, Compander, FilterClasp, MidSideProcessor, SpectralWaves, Stacker, Ultracomb, Undersampler,
};
use crate::modules::{CascadeSvfFilter, FastSvfFilter};
use crate::modules::{ObxdFilter, ObxdPoles};
// Surge XT's EQ and tone effects.
use crate::modules::LiveResynthesis;
use crate::modules::SurgeBonsai;
use crate::modules::{Envelopes, Harmonics, Level, Notches, PartialFilter, Render, Spread, Stretch, Tilt};
use crate::modules::{ExcitableMorph, Magnet, NotHarmonic, OtherSpectralDelay, Saturator, SpectralDelay, SyncPartials};
use crate::modules::{
    Flutter, Imprint, Intervals, Lag, Loudest, Operators, PartialCompressor, PartialFollower, PartialStack, Phase,
    Resynthesis,
};
use crate::modules::{ModePartials, PartialMix, PartialMorph, Sidebands, WavetablePartials};
use crate::modules::{
    SurgeConditioner, SurgeDistortion, SurgeEq, SurgeExciter, SurgeGraphicEq, SurgeNeuron, SurgeTreemonster,
    SurgeWaveshaperEffect,
};
use crate::settings::{SettingChange, SettingValue};

/// A kind of module, by two names (Rory, 5 November 2026): its shortname, which says what it is
/// everywhere, and its title, which the player's list shows; and the tags that list finds it by
/// (Rory, 9 November 2026: browse by tag, not by a tree of categories).
#[derive(Clone, Copy)]
pub struct Kind {
    /// Its shortname: what it is, and where it came from when that is not CalmSynth itself, as
    /// "Korg 35 (Surge XT)". It is what the engine calls it ([`ModuleSpec::name`]), what a saved
    /// patch has, and what a request names; no two kinds have one alike, letter case aside. Where
    /// the list shows it is its tags' business, so it can be tagged anew without being renamed;
    /// a kind renamed puts its old shortname in [`RENAMED`], so that a patch saved before finds
    /// it. The core modules, never in the list: "note", "summed voices".
    pub key: &'static str,
    /// What it is called, before an origin is added to tell it from another called alike
    /// ([`Entry::title`]): "Korg 35".
    pub title: &'static str,
    /// The tags it is found by: first what it does, one of [`FUNCTIONS`], then any of [`TAGS`]
    /// more, then where it came from, one of [`ORIGINS`], and "port" for an Airwindows effect
    /// ported to Rust. None for a core module.
    pub tags: &'static [&'static str],
    /// Whether the player may insert one. The core modules and modulations are made otherwise.
    pub insertable: bool,
    /// A new one, as it is when inserted.
    pub make: fn() -> Arc<dyn ModuleSpec>,
}

/// What a kind does, the first of its tags, and the tags at the top of the player's list. Kits
/// hold a whole way of making sound (engine/src/modules/kits/); physical is physical modelling,
/// what excites and what rings; gates make and route gates and triggers, and transforms change a
/// value; flows are docs/engine/flows.md; notes are sources of notes and what works on notes
/// before they are voices; Rory's specials are modules made for the fun of them.
pub const FUNCTIONS: &[&str] = &[
    "oscillators",
    "kits",
    "physical",
    "additive",
    "filters",
    "distortion",
    "effects",
    "mixing",
    "modulators",
    "gates",
    "transforms",
    "DSP code",
    "notes",
    "flows",
    "metamodules",
    "debugging",
    "Rory's specials",
];

/// Where a kind came from, the last of its tags but "port".
pub const ORIGINS: &[&str] = &["CalmSynth", "Surge XT", "Serum", "Electra X", "Airwindows"];

/// Every tag but Airwindows' own categories, with what it means, which the player's list says of
/// it: [`FUNCTIONS`], what kind of effect, and [`ORIGINS`].
pub const TAGS: &[(&str, &str)] = &[
    ("oscillators", "Oscillators: waves, wavetables, samples, noise, and more, played by the notes or free."),
    ("kits", "Kits: a whole way of making sound in one module."),
    ("physical", "Physical modelling: what excites, a bow, a breath, a mallet, and what rings."),
    ("additive", "Additive: modules that make, change, and render a sound as its partials."),
    ("filters", "Filters, and effects that work as filters do."),
    ("distortion", "Distortion: saturation, clipping, waveshaping, and folding."),
    ("effects", "Effects on a whole sound: reverbs, delays, modulation, dynamics, and more."),
    ("mixing", "Mixing: level, panning, stereo width, and splitting and joining sounds."),
    ("modulators", "Modulators: envelopes, LFOs, macros, and other sources of modulation."),
    ("gates", "Gates: modules that make, combine, divide, and route gates and triggers."),
    ("transforms", "Transforms: modules that change a value, by arithmetic, a formula, or a table."),
    ("DSP code", "DSP code: a module you program, a line of code at a time, run every sample."),
    ("notes", "Notes: sequencers, arpeggiators, and other sources of notes, and what works on notes."),
    ("flows", "Flows: groups of modules saved and shared as one, and their controls."),
    (
        "metamodules",
        "Metamodules: modules that change how other modules are played, joined to them by meta connections.",
    ),
    ("debugging", "Debugging: modules for seeing what a patch does."),
    ("Rory's specials", "Rory's specials: modules made for the fun of them."),
    ("reverb", "Reverbs, and effects of space and ambience."),
    ("delay", "Delays and echoes."),
    ("modulation effects", "Modulation effects: chorus, flanging, phasing, and the like."),
    ("dynamics", "Dynamics: compressors, limiters, gates, and the like."),
    ("pitch", "Effects that move the pitch."),
    ("EQ", "Equalizers."),
    ("tape", "Tape, and its saturation, wobble, and noise."),
    ("lo-fi", "Lo-fi: lowering the bits or the sample rate, and other ways of wearing a sound down."),
    ("granular", "Granular: sound in small grains."),
    ("spectral", "Spectral: effects that work on the frequencies of a sound, as a vocoder does."),
    ("CalmSynth", "Made for CalmSynth."),
    ("Surge XT", "Ported from Surge XT, the free synthesizer."),
    ("Serum", "Made after Xfer Serum's."),
    ("Electra X", "Made after Tone2 Electra X's, with Tone2's leave."),
    ("Airwindows", "Chris Johnson's Airwindows effects."),
    ("port", "Airwindows effects as Surge XT carries them, ported to Rust; the others are Chris's own code."),
];

/// What a tag means, as [`TAGS`] says, or for one of Airwindows' categories, that it is.
pub fn tag_description(tag: &str) -> String {
    TAGS.iter()
        .find(|&&(name, _)| name == tag)
        .map_or_else(|| format!("Airwindows' category {tag}."), |&(_, text)| text.to_string())
}

/// The tags of an Airwindows effect in `category`, one of Airwindows' own in lower case, "amp
/// sims", or of Surge's groups, "saturation"; `port` for one ported to Rust. Its category's
/// nearest of CalmSynth's tags comes first, so that Airwindows' filters are among the filters
/// and its reverbs among the reverbs: "filters" for its filters, biquads, and XYZ filters,
/// "distortion" for its distortion, clipping, saturation, and amp sims, and "effects" for the
/// rest, with "reverb", "dynamics", "pitch", "lo-fi", or "tape" after where one fits. Then its
/// category itself, where that is not already said, then "Airwindows". Made once for each.
pub fn airwindows_tags(category: &str, port: bool) -> &'static [&'static str] {
    static TAGGED: OnceLock<std::sync::Mutex<HashMap<(String, bool), &'static [&'static str]>>> = OnceLock::new();
    let mut tagged = TAGGED.get_or_init(Default::default).lock().expect("never poisoned");
    tagged.entry((category.to_string(), port)).or_insert_with(|| {
        let (function, shared) = match category {
            "filter" | "biquads" | "xyz filters" => ("filters", None),
            "distortion" | "clipping" | "saturation" | "amp sims" => ("distortion", None),
            "ambience" | "reverb" => ("effects", Some("reverb")),
            "dynamics" => ("effects", Some("dynamics")),
            "pitch" => ("effects", Some("pitch")),
            "lo-fi" => ("effects", Some("lo-fi")),
            "tape" => ("effects", Some("tape")),
            _ => ("effects", None),
        };
        let mut tags: Vec<&'static str> = vec![function];
        tags.extend(shared);
        if category != "filter" && !tags.contains(&category) {
            tags.push(Box::leak(category.to_string().into_boxed_str()));
        }
        tags.push("Airwindows");
        if port {
            tags.push("port");
        }
        Box::leak(tags.into_boxed_slice())
    })
}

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
            key: "basic waves",
            title: "basic waves",
            tags: &["oscillators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Oscillator::ratio(1.0)),
        },
        Kind {
            key: "wavetable",
            title: "wavetable",
            tags: &["oscillators", "CalmSynth"],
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
            key: "granular",
            title: "granular",
            tags: &["oscillators", "granular", "CalmSynth"],
            insertable: true,
            make: || Arc::new(GranularOscillator::empty()),
        },
        Kind {
            key: "sampler",
            title: "sampler",
            tags: &["oscillators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(crate::modules::Sampler::empty()),
        },
        Kind {
            key: "MSEG",
            title: "MSEG",
            tags: &["oscillators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Mseg::triangle()),
        },
        Kind {
            key: "noise",
            title: "noise",
            tags: &["oscillators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Noise { colour: NoiseColour::White, stereo: true }),
        },
        Kind {
            key: "sample and hold",
            title: "sample and hold",
            tags: &["oscillators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(SampleAndHold::hertz(2.0)),
        },
        Kind {
            key: "classic (Surge XT)",
            title: "classic",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeClassic::default()),
        },
        Kind {
            key: "modern (Surge XT)",
            title: "modern",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeModern::default()),
        },
        Kind {
            key: "sine (Surge XT)",
            title: "sine",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeSine::default()),
        },
        Kind {
            key: "wavetable (Electra X)",
            title: "wavetable",
            tags: &["oscillators", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraWavetable::new(sine_table(), "sine")),
        },
        Kind {
            key: "noise (Electra X)",
            title: "noise",
            tags: &["oscillators", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraNoiseModule::default()),
        },
        Kind {
            key: "wavetable (Surge XT)",
            title: "wavetable",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeWavetable::new(sine_table(), "sine")),
        },
        Kind {
            key: "window (Surge XT)",
            title: "window",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeWindow::new(sine_table(), "sine")),
        },
        Kind {
            key: "FM2 (Surge XT)",
            title: "FM2",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeFm2::default()),
        },
        Kind {
            key: "FM3 (Surge XT)",
            title: "FM3",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeFm3::default()),
        },
        Kind {
            key: "string (Surge XT)",
            title: "string",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeString::default()),
        },
        Kind {
            key: "twist (Surge XT)",
            title: "twist",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeTwist::default()),
        },
        Kind {
            key: "alias (Surge XT)",
            title: "alias",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeAlias::default()),
        },
        Kind {
            key: "S&H noise (Surge XT)",
            title: "S&H noise",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeSampleHold::default()),
        },
        Kind {
            key: "noise (Surge XT)",
            title: "noise",
            tags: &["oscillators", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeNoise::default()),
        },
        Kind {
            key: "classic FM",
            title: "classic FM",
            tags: &["kits", "CalmSynth"],
            insertable: true,
            make: || Arc::new(FmKit::stack(2)),
        },
        Kind {
            key: "instrument",
            title: "instrument",
            tags: &["kits", "CalmSynth"],
            insertable: true,
            make: || Arc::new(InstrumentKit::piano()),
        },
        Kind {
            key: "grand piano",
            title: "grand piano",
            tags: &["kits", "CalmSynth"],
            insertable: true,
            make: || Arc::new(crate::modules::PianoKit::default()),
        },
        Kind {
            key: "object-based",
            title: "object-based",
            tags: &["kits", "CalmSynth"],
            insertable: true,
            make: || Arc::new(crate::modules::ObjectKit::new()),
        },
        Kind {
            key: "hologram",
            title: "hologram",
            tags: &["kits", "CalmSynth"],
            insertable: true,
            make: || Arc::new(crate::modules::HologramKit::default()),
        },
        Kind {
            key: "sound script",
            title: "sound script",
            tags: &["kits", "CalmSynth"],
            insertable: true,
            make: || Arc::new(crate::modules::SoundScript::new()),
        },
        Kind {
            key: "bow",
            title: "bow",
            tags: &["physical", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Bow::default()),
        },
        Kind {
            key: "breath",
            title: "breath",
            tags: &["physical", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Breath::default()),
        },
        Kind {
            key: "mallet",
            title: "mallet",
            tags: &["physical", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Mallet::default()),
        },
        Kind {
            key: "string",
            title: "string",
            tags: &["physical", "CalmSynth"],
            insertable: true,
            make: || Arc::new(StringResonator::default()),
        },
        Kind {
            key: "tube",
            title: "tube",
            tags: &["physical", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Tube::default()),
        },
        Kind {
            key: "resonator",
            title: "resonator",
            tags: &["physical", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Resonator::new(ResonatorKind::Bar, 24)),
        },
        Kind {
            key: "harmonics",
            title: "harmonics",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Harmonics::default()),
        },
        Kind {
            key: "wavetable (additive)",
            title: "wavetable (additive)",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(WavetablePartials::new(default_table(), "wavetable")),
        },
        Kind {
            key: "resynthesis",
            title: "resynthesis",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Resynthesis::default()),
        },
        Kind {
            key: "live resynthesis",
            title: "live resynthesis",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(LiveResynthesis::default()),
        },
        Kind {
            key: "sync",
            title: "sync",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(SyncPartials::default()),
        },
        Kind {
            key: "modes",
            title: "modes",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(ModePartials::default()),
        },
        Kind {
            key: "FM synth",
            title: "FM synth",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Operators::default()),
        },
        Kind {
            key: "level",
            title: "level",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Level::default()),
        },
        Kind {
            key: "tilt",
            title: "tilt",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Tilt::default()),
        },
        Kind {
            key: "filter (additive)",
            title: "filter (additive)",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PartialFilter::default()),
        },
        Kind {
            key: "notches",
            title: "notches",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Notches::default()),
        },
        Kind {
            key: "inharmonicity",
            title: "inharmonicity",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Stretch::default()),
        },
        Kind {
            key: "envelopes",
            title: "envelopes",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Envelopes::default()),
        },
        Kind {
            key: "spread",
            title: "spread",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Spread::default()),
        },
        Kind {
            key: "flutter",
            title: "flutter",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Flutter::default()),
        },
        Kind {
            key: "phase",
            title: "phase",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Phase::default()),
        },
        Kind {
            key: "loudest",
            title: "loudest",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Loudest::default()),
        },
        Kind {
            key: "saturator",
            title: "saturator",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Saturator::default()),
        },
        Kind {
            key: "spectral echo",
            title: "spectral echo",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(SpectralDelay::default()),
        },
        Kind {
            key: "pitch changer",
            title: "pitch changer",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(NotHarmonic::default()),
        },
        Kind {
            key: "spectral dispersion",
            title: "spectral dispersion",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(OtherSpectralDelay::default()),
        },
        Kind {
            key: "magnet",
            title: "magnet",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Magnet::default()),
        },
        Kind {
            key: "lag",
            title: "lag",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Lag::default()),
        },
        Kind {
            key: "compressor (additive)",
            title: "compressor (additive)",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PartialCompressor::default()),
        },
        Kind {
            key: "stack (additive)",
            title: "stack (additive)",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PartialStack::default()),
        },
        Kind {
            key: "intervals",
            title: "intervals",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Intervals::default()),
        },
        Kind {
            key: "FM",
            title: "FM",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Sidebands::default()),
        },
        Kind {
            key: "mix",
            title: "mix",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PartialMix),
        },
        Kind {
            key: "morph (additive)",
            title: "morph (additive)",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PartialMorph::default()),
        },
        Kind {
            key: "auto morph",
            title: "auto morph",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(ExcitableMorph::default()),
        },
        Kind {
            key: "vocoder (additive)",
            title: "vocoder (additive)",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Imprint::default()),
        },
        Kind {
            key: "follower",
            title: "follower",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PartialFollower::default()),
        },
        Kind {
            key: "render",
            title: "render",
            tags: &["additive", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Render::default()),
        },
        Kind {
            key: "state variable",
            title: "state variable",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Filter::low_pass(1000.0)),
        },
        Kind {
            key: "ladder",
            title: "ladder",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Ladder::low_pass(1000.0)),
        },
        Kind {
            key: "EQ band",
            title: "EQ band",
            tags: &["filters", "EQ", "CalmSynth"],
            insertable: true,
            make: || Arc::new(EqBand { band: EqResponse::Bell, frequency: 1000.0, gain: 0.0, q: 1.0 }),
        },
        Kind {
            key: "band reject",
            title: "band reject",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(BandReject::default()),
        },
        Kind {
            key: "band splitter",
            title: "band splitter",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Splitter::new(3)),
        },
        Kind {
            key: "superfilter",
            title: "superfilter",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Superfilter::default()),
        },
        Kind {
            key: "filter table",
            title: "filter table",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(FilterTable::default()),
        },
        Kind {
            key: "formant",
            title: "formant",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Formant { vowel: 0.0, shift: 0.0 }),
        },
        Kind {
            key: "disperser",
            title: "disperser",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Disperser::default()),
        },
        Kind {
            key: "static phaser",
            title: "static phaser",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(StaticPhaser::default()),
        },
        Kind {
            key: "comb",
            title: "comb",
            tags: &["filters", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Comb::default()),
        },
        Kind {
            key: "filter (Surge XT)",
            title: "filter",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeFilter::default()),
        },
        Kind {
            key: "filter block (Surge XT)",
            title: "filter block",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeFilterBlock::default()),
        },
        Kind {
            key: "low cut (Surge XT)",
            title: "low cut",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeLowCut::default()),
        },
        Kind {
            key: "comb (Surge XT)",
            title: "comb",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeComb::default()),
        },
        Kind {
            key: "sample and hold (Surge XT)",
            title: "sample and hold",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeSampleAndHold::default()),
        },
        Kind {
            key: "diode ladder (Surge XT)",
            title: "diode ladder",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(DiodeLadder { poles: 4, cutoff: 1000.0, resonance: 0.3, tracking: 0.0 }),
        },
        Kind {
            key: "legacy ladder (Surge XT)",
            title: "legacy ladder",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(LegacyLadder::default()),
        },
        Kind {
            key: "vintage ladder (Surge XT)",
            title: "vintage ladder",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(VintageLadder::default()),
        },
        Kind {
            key: "Korg 35 (Surge XT)",
            title: "Korg 35",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || {
                Arc::new(Korg35 { high_pass: false, cutoff: 1000.0, resonance: 0.3, saturation: 1.0, tracking: 0.0 })
            },
        },
        Kind {
            key: "OB-Xd 12 dB (Surge XT)",
            title: "OB-Xd 12 dB",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(ObxdFilter::new(ObxdPoles::Twelve)),
        },
        Kind {
            key: "OB-Xd 24 dB (Surge XT)",
            title: "OB-Xd 24 dB",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(ObxdFilter { mode: 3, ..ObxdFilter::new(ObxdPoles::TwentyFour) }),
        },
        Kind {
            key: "Xpander (Surge XT)",
            title: "Xpander",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(ObxdFilter::new(ObxdPoles::Xpander)),
        },
        Kind {
            key: "tri-pole (Surge XT)",
            title: "tri-pole",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(TriPoleFilter::default()),
        },
        Kind {
            key: "cutoff warp (Surge XT)",
            title: "cutoff warp",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(WarpFilter::new(calmsynth_dsp::surge::warp::Warp::Cutoff)),
        },
        Kind {
            key: "resonance warp (Surge XT)",
            title: "resonance warp",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(WarpFilter::new(calmsynth_dsp::surge::warp::Warp::Resonance)),
        },
        Kind {
            key: "fast SVF (Surge XT)",
            title: "fast SVF",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(FastSvfFilter::default()),
        },
        Kind {
            key: "cascade SVF (Surge XT)",
            title: "cascade SVF",
            tags: &["filters", "Surge XT"],
            insertable: true,
            make: || Arc::new(CascadeSvfFilter::default()),
        },
        Kind {
            key: "filter (Electra X)",
            title: "filter",
            tags: &["filters", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraFilter::default()),
        },
        Kind {
            key: "tone (Electra X)",
            title: "tone",
            tags: &["filters", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraTone::default()),
        },
        Kind {
            key: "distortion (Electra X)",
            title: "distortion",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraDistortion::default()),
        },
        Kind {
            key: "delay (Electra X)",
            title: "delay",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraDelayModule::default()),
        },
        Kind {
            key: "multitap (Electra X)",
            title: "multitap",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraMultitapModule::default()),
        },
        Kind {
            key: "compressor (Electra X)",
            title: "compressor",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraCompressorModule::default()),
        },
        Kind {
            key: "trance gate (Electra X)",
            title: "trance gate",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraGateModule::default()),
        },
        Kind {
            key: "tube amp (Electra X)",
            title: "tube amp",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraTubeModule::default()),
        },
        Kind {
            key: "vocoder (Electra X)",
            title: "vocoder",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraVocoderModule::default()),
        },
        Kind {
            key: "flanger (Electra X)",
            title: "flanger",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraFlangerModule::default()),
        },
        Kind {
            key: "laser (Electra X)",
            title: "laser",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraLaserModule::default()),
        },
        Kind {
            key: "vibrato (Electra X)",
            title: "vibrato",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraVibratoModule::default()),
        },
        Kind {
            key: "rotary (Electra X)",
            title: "rotary",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraRotaryModule::default()),
        },
        Kind {
            key: "hyper unison (Electra X)",
            title: "hyper unison",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraUnisonModule::default()),
        },
        Kind {
            key: "haas (Electra X)",
            title: "haas",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraHaasModule::default()),
        },
        Kind {
            key: "stereo flanger (Electra X)",
            title: "stereo flanger",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraStereoFlangerModule::default()),
        },
        Kind {
            key: "tape delay (Electra X)",
            title: "tape delay",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraTapeModule::default()),
        },
        Kind {
            key: "chorus S (Electra X)",
            title: "chorus S",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraChorusSModule::default()),
        },
        Kind {
            key: "reflections (Electra X)",
            title: "reflections",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraReflectionsModule::default()),
        },
        Kind {
            key: "saturate (Electra X)",
            title: "saturate",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraSaturateModule::default()),
        },
        Kind {
            key: "tremolo (Electra X)",
            title: "tremolo",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraTremoloModule::default()),
        },
        Kind {
            key: "pan (Electra X)",
            title: "pan",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraPanModule::default()),
        },
        Kind {
            key: "reverb (Electra X)",
            title: "reverb",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraReverbModule::default()),
        },
        Kind {
            key: "chorus (Electra X)",
            title: "chorus",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraChorusModule::default()),
        },
        Kind {
            key: "phaser (Electra X)",
            title: "phaser",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraPhaserModule::default()),
        },
        Kind {
            key: "EQ (Electra X)",
            title: "EQ",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraEqModule::default()),
        },
        Kind {
            key: "surround (Electra X)",
            title: "surround",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraSurroundModule::default()),
        },
        Kind {
            key: "resonator (Electra X)",
            title: "resonator",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraResonatorModule::default()),
        },
        Kind {
            key: "gated reverb (Electra X)",
            title: "gated reverb",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraGatedModule::default()),
        },
        Kind {
            key: "noise effect (Electra X)",
            title: "noise effect",
            tags: &["effects", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraHissModule::default()),
        },
        Kind {
            key: "Chamberlin (Serum)",
            title: "Chamberlin",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(ChamberlinFilter::low_pass(1000.0)),
        },
        Kind {
            key: "MG ladder (Serum)",
            title: "MG ladder",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(DigitalLadderFilter::default()),
        },
        Kind {
            key: "German LP (Serum)",
            title: "German LP",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(SaturatingLadderFilter::default()),
        },
        Kind {
            key: "French LP (Serum)",
            title: "French LP",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(LoopedLowPassFilter::default()),
        },
        Kind {
            key: "comb (Serum)",
            title: "comb",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(FeedbackCombFilter::default()),
        },
        Kind {
            key: "distorted comb (Serum)",
            title: "distorted comb",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(DistortedCombFilter::default()),
        },
        Kind {
            key: "reverb comb (Serum)",
            title: "reverb comb",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(CombReverbFilter::default()),
        },
        Kind {
            key: "scream (Serum)",
            title: "scream",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(ScreamFilter::default()),
        },
        Kind {
            key: "stage phaser (Serum)",
            title: "stage phaser",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(StagePhaserFilter::default()),
        },
        Kind {
            key: "vowel (Serum)",
            title: "vowel",
            tags: &["filters", "Serum"],
            insertable: true,
            make: || Arc::new(VowelFilter::default()),
        },
        Kind {
            key: "distortion",
            title: "distortion",
            tags: &["distortion", "CalmSynth"],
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
            key: "bit crusher",
            title: "bit crusher",
            tags: &["distortion", "lo-fi", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Crusher { bits: 8.0, mix: 1.0 }),
        },
        Kind {
            key: "pickup",
            title: "pickup",
            tags: &["distortion", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Pickup::default()),
        },
        Kind {
            key: "shaper table",
            title: "shaper table",
            tags: &["distortion", "CalmSynth"],
            insertable: true,
            make: || Arc::new(ShaperTable::default()),
        },
        Kind {
            key: "waveshaper (Surge XT)",
            title: "waveshaper",
            tags: &["distortion", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeWaveshaper::default()),
        },
        Kind {
            key: "distortion (Surge XT)",
            title: "distortion",
            tags: &["distortion", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeDistortion::default()),
        },
        Kind {
            key: "waveshaper effect (Surge XT)",
            title: "waveshaper effect",
            tags: &["distortion", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeWaveshaperEffect::default()),
        },
        Kind {
            key: "hard clip (Surge XT)",
            title: "hard clip",
            tags: &["distortion", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeHardClip::default()),
        },
        Kind {
            key: "reverb",
            title: "reverb",
            tags: &["effects", "reverb", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Reverb::default()),
        },
        Kind {
            key: "delay",
            title: "delay",
            tags: &["effects", "delay", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Delay { time: 0.25, longest: 1.0 }),
        },
        Kind {
            key: "echo",
            title: "echo",
            tags: &["effects", "delay", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Echo::default()),
        },
        Kind {
            key: "supertap",
            title: "supertap",
            tags: &["effects", "delay", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Supertap::default()),
        },
        Kind {
            key: "chorus",
            title: "chorus",
            tags: &["effects", "modulation effects", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Chorus::default()),
        },
        Kind {
            key: "flanger",
            title: "flanger",
            tags: &["effects", "modulation effects", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Flanger::default()),
        },
        Kind {
            key: "phaser",
            title: "phaser",
            tags: &["effects", "modulation effects", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Phaser::default()),
        },
        Kind {
            key: "compressor",
            title: "compressor",
            tags: &["effects", "dynamics", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Compressor::default()),
        },
        Kind {
            key: "multiband compressor",
            title: "multiband compressor",
            tags: &["effects", "dynamics", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Multiband::default()),
        },
        Kind {
            key: "spectral compressor",
            title: "spectral compressor",
            tags: &["effects", "dynamics", "spectral", "CalmSynth"],
            insertable: true,
            make: || Arc::new(SpectralCompressor::default()),
        },
        Kind {
            key: "spectral match",
            title: "spectral match",
            tags: &["effects", "spectral", "CalmSynth"],
            insertable: true,
            make: || Arc::new(SpectralMatch::default()),
        },
        Kind {
            key: "autotune",
            title: "autotune",
            tags: &["effects", "pitch", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Autotune::default()),
        },
        Kind {
            key: "pitch shifter",
            title: "pitch shifter",
            tags: &["effects", "pitch", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PitchShifter { shift: 12.0, window: 40.0, mix: 0.5 }),
        },
        Kind {
            key: "frequency shifter",
            title: "frequency shifter",
            tags: &["effects", "pitch", "CalmSynth"],
            insertable: true,
            make: || Arc::new(FrequencyShifter { shift: 5.0, mix: 0.5 }),
        },
        Kind {
            key: "erosion",
            title: "erosion",
            tags: &["effects", "lo-fi", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Erosion::default()),
        },
        Kind {
            key: "texture",
            title: "texture",
            tags: &["effects", "dynamics", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Texture::default()),
        },
        Kind {
            key: "ring modulator",
            title: "ring modulator",
            tags: &["effects", "CalmSynth"],
            insertable: true,
            make: || Arc::new(RingModulator::default()),
        },
        Kind {
            key: "convolver",
            title: "convolver",
            tags: &["effects", "reverb", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Convolver::empty()),
        },
        Kind {
            key: "granulator",
            title: "granulator",
            tags: &["effects", "granular", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Granulator::default()),
        },
        Kind {
            key: "buffer glitch",
            title: "buffer glitch",
            tags: &["effects", "CalmSynth"],
            insertable: true,
            make: || Arc::new(BufferGlitch::default()),
        },
        Kind {
            key: "tape",
            title: "tape",
            tags: &["effects", "tape", "CalmSynth"],
            insertable: true,
            make: || Arc::new(TapeMachine::default()),
        },
        Kind {
            key: "vocoder",
            title: "vocoder",
            tags: &["effects", "spectral", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Vocoder::default()),
        },
        Kind {
            key: "classic reverb (Surge XT)",
            title: "classic reverb",
            tags: &["effects", "reverb", "Surge XT"],
            insertable: true,
            make: || Arc::new(Reverb1::default()),
        },
        Kind {
            key: "lush reverb (Surge XT)",
            title: "lush reverb",
            tags: &["effects", "reverb", "Surge XT"],
            insertable: true,
            make: || Arc::new(Reverb2::default()),
        },
        Kind {
            key: "spring reverb (Surge XT)",
            title: "spring reverb",
            tags: &["effects", "reverb", "Surge XT"],
            insertable: true,
            make: || Arc::new(SpringReverb::default()),
        },
        Kind {
            key: "Nimbus (Surge XT)",
            title: "Nimbus",
            tags: &["effects", "granular", "Surge XT"],
            insertable: true,
            make: || Arc::new(Nimbus::default()),
        },
        Kind {
            key: "delay (Surge XT)",
            title: "delay",
            tags: &["effects", "delay", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeDelay::default()),
        },
        Kind {
            key: "floaty delay (Surge XT)",
            title: "floaty delay",
            tags: &["effects", "delay", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeFloatyDelay::default()),
        },
        Kind {
            key: "chorus (Surge XT)",
            title: "chorus",
            tags: &["effects", "modulation effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeChorus::default()),
        },
        Kind {
            key: "ensemble (Surge XT)",
            title: "ensemble",
            tags: &["effects", "modulation effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeEnsemble::default()),
        },
        Kind {
            key: "flanger (Surge XT)",
            title: "flanger",
            tags: &["effects", "modulation effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeFlanger::default()),
        },
        Kind {
            key: "phaser (Surge XT)",
            title: "phaser",
            tags: &["effects", "modulation effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgePhaser::default()),
        },
        Kind {
            key: "rotary speaker (Surge XT)",
            title: "rotary speaker",
            tags: &["effects", "modulation effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeRotary::default()),
        },
        Kind {
            key: "tape (Surge XT)",
            title: "tape",
            tags: &["effects", "tape", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeTape::default()),
        },
        Kind {
            key: "vocoder (Surge XT)",
            title: "vocoder",
            tags: &["effects", "spectral", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeVocoder::default()),
        },
        Kind {
            key: "frequency shifter (Surge XT)",
            title: "frequency shifter",
            tags: &["effects", "pitch", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeFrequencyShifter::default()),
        },
        Kind {
            key: "ring modulator (Surge XT)",
            title: "ring modulator",
            tags: &["effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeRingModulator::default()),
        },
        Kind {
            key: "resonator (Surge XT)",
            title: "resonator",
            tags: &["effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeResonator::default()),
        },
        Kind {
            key: "combulator (Surge XT)",
            title: "combulator",
            tags: &["effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeCombulator::default()),
        },
        Kind {
            key: "convolution (Surge XT)",
            title: "convolution",
            tags: &["effects", "reverb", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeConvolution::empty()),
        },
        Kind {
            key: "EQ (Surge XT)",
            title: "EQ",
            tags: &["effects", "EQ", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeEq::default()),
        },
        Kind {
            key: "graphic EQ (Surge XT)",
            title: "graphic EQ",
            tags: &["effects", "EQ", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeGraphicEq::default()),
        },
        Kind {
            key: "conditioner (Surge XT)",
            title: "conditioner",
            tags: &["effects", "dynamics", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeConditioner::default()),
        },
        Kind {
            key: "exciter (Surge XT)",
            title: "exciter",
            tags: &["effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeExciter::default()),
        },
        Kind {
            key: "chow (Surge XT)",
            title: "chow",
            tags: &["effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeChow::default()),
        },
        Kind {
            key: "neuron (Surge XT)",
            title: "neuron",
            tags: &["effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeNeuron::default()),
        },
        Kind {
            key: "treemonster (Surge XT)",
            title: "treemonster",
            tags: &["effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeTreemonster::default()),
        },
        Kind {
            key: "bonsai (Surge XT)",
            title: "bonsai",
            tags: &["effects", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeBonsai::default()),
        },
        Kind {
            key: "hall reverb (Serum)",
            title: "hall reverb",
            tags: &["effects", "reverb", "Serum"],
            insertable: true,
            make: || Arc::new(HallReverb::default()),
        },
        Kind {
            key: "plate reverb (Serum)",
            title: "plate reverb",
            tags: &["effects", "reverb", "Serum"],
            insertable: true,
            make: || Arc::new(PlateReverb::default()),
        },
        Kind {
            key: "chorus (Serum)",
            title: "chorus",
            tags: &["effects", "modulation effects", "Serum"],
            insertable: true,
            make: || Arc::new(QuadChorusEffect::default()),
        },
        Kind {
            key: "flanger (Serum)",
            title: "flanger",
            tags: &["effects", "modulation effects", "Serum"],
            insertable: true,
            make: || Arc::new(SweepFlangerEffect::default()),
        },
        Kind {
            key: "spread phaser (Serum)",
            title: "spread phaser",
            tags: &["effects", "modulation effects", "Serum"],
            insertable: true,
            make: || Arc::new(SpreadPhaserEffect::default()),
        },
        Kind {
            key: "three-band compressor (Serum)",
            title: "three-band compressor",
            tags: &["effects", "dynamics", "Serum"],
            insertable: true,
            make: || Arc::new(ThreeBandCompressor::default()),
        },
        Kind {
            key: "hyper (Serum)",
            title: "hyper",
            tags: &["effects", "modulation effects", "Serum"],
            insertable: true,
            make: || Arc::new(UnisonEffect::default()),
        },
        Kind {
            key: "gain",
            title: "gain",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Gain { amplitude: 1.0 }),
        },
        Kind {
            key: "pan",
            title: "pan",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Pan { pan: 0.0 }),
        },
        Kind {
            key: "binaural pan",
            title: "binaural pan",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(BinauralPan::default()),
        },
        Kind {
            key: "width",
            title: "width",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Width { width: 1.0, mono_below: 0.0 }),
        },
        Kind {
            key: "imager",
            title: "imager",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Imager::default()),
        },
        Kind {
            key: "dry wet",
            title: "dry wet",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(DryWet { dry: 1.0, wet: 1.0 }),
        },
        Kind {
            key: "mid side split",
            title: "mid side split",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(MidSideSplit),
        },
        Kind {
            key: "mid side join",
            title: "mid side join",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(MidSideJoin),
        },
        Kind {
            key: "phase inverter",
            title: "phase inverter",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PhaseInverter { inverted: [true, true] }),
        },
        Kind {
            key: "DC blocker",
            title: "DC blocker",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(DcBlocker { frequency: 5.0 }),
        },
        Kind {
            key: "host input",
            title: "host input",
            tags: &["mixing", "CalmSynth"],
            insertable: true,
            make: || Arc::new(HostInputSignals::default()),
        },
        Kind {
            key: "combinator (Surge XT)",
            title: "combinator",
            tags: &["mixing", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeCombinator::default()),
        },
        Kind {
            key: "mid-side tool (Surge XT)",
            title: "mid-side tool",
            tags: &["mixing", "Surge XT"],
            insertable: true,
            make: || Arc::new(crate::modules::SurgeMsTool::default()),
        },
        Kind {
            key: "envelope",
            title: "envelope",
            tags: &["modulators", "CalmSynth"],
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
            key: "constant",
            title: "constant",
            tags: &["modulators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Constant::default()),
        },
        Kind {
            key: "macro",
            title: "macro",
            tags: &["modulators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Macro::new(0)),
        },
        Kind {
            key: "MIDI controller",
            title: "MIDI controller",
            tags: &["modulators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(MidiController::default()),
        },
        Kind {
            key: "envelope follower",
            title: "envelope follower",
            tags: &["modulators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Follower { attack: 0.0007, release: 0.007 }),
        },
        Kind {
            key: "round robin",
            title: "round robin",
            tags: &["modulators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Alternator { steps: 2, order: AlternatorOrder::InTurn }),
        },
        Kind {
            key: "note timing",
            title: "note timing",
            tags: &["modulators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(NoteTimingSignal::default()),
        },
        Kind {
            key: "Lorenz",
            title: "Lorenz",
            tags: &["modulators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Lorenz { speed: 1.0 }),
        },
        Kind {
            key: "DX7 LFO",
            title: "DX7 LFO",
            tags: &["modulators", "CalmSynth"],
            insertable: true,
            make: || Arc::new(crate::modules::dx7::Dx7Lfo),
        },
        Kind {
            key: "LFO (Surge XT)",
            title: "LFO",
            tags: &["modulators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeLfo::default()),
        },
        Kind {
            key: "LFO (Electra X)",
            title: "LFO",
            tags: &["modulators", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraLfoModule::default()),
        },
        Kind {
            key: "step LFO (Electra X)",
            title: "step LFO",
            tags: &["modulators", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraStepLfo::default()),
        },
        Kind {
            key: "envelope (Electra X)",
            title: "envelope",
            tags: &["modulators", "Electra X"],
            insertable: true,
            make: || Arc::new(crate::modules::electra::ElectraEnvelopeModule::default()),
        },
        Kind {
            key: "envelope (Surge XT)",
            title: "envelope",
            tags: &["modulators", "Surge XT"],
            insertable: true,
            make: || Arc::new(SurgeEnvelopeModule::default()),
        },
        Kind {
            key: "comparator",
            title: "comparator",
            tags: &["gates", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Comparator { hysteresis: 0.05 }),
        },
        Kind {
            key: "logic gate",
            title: "logic gate",
            tags: &["gates", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Logic { operator: LogicOperator::And, invert: false }),
        },
        Kind {
            key: "arithmetic",
            title: "arithmetic",
            tags: &["transforms", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Math { operator: MathOperator::Min }),
        },
        Kind {
            key: "formula",
            title: "formula",
            tags: &["transforms", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Function::identity()),
        },
        Kind {
            key: "DSP code",
            title: "DSP code",
            tags: &["DSP code", "CalmSynth"],
            insertable: true,
            make: || Arc::new(CodeModule::default()),
        },
        Kind {
            key: "lookup table",
            title: "lookup table",
            tags: &["transforms", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Map::new()),
        },
        Kind {
            key: "clock divider",
            title: "clock divider",
            tags: &["gates", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Counter { count: 2 }),
        },
        Kind {
            key: "flip-flop",
            title: "flip-flop",
            tags: &["gates", "CalmSynth"],
            insertable: true,
            make: || Arc::new(FlipFlop { retrigger: Retrigger::EveryNote }),
        },
        Kind {
            key: "probability gate",
            title: "probability gate",
            tags: &["gates", "CalmSynth"],
            insertable: true,
            make: || Arc::new(ProbabilityGate { probability: 0.5 }),
        },
        Kind {
            key: "step sequencer",
            title: "step sequencer",
            tags: &["notes", "CalmSynth"],
            insertable: true,
            make: || Arc::new(StepSequencer::default()),
        },
        Kind {
            key: "polyphonic sequencer",
            title: "polyphonic sequencer",
            tags: &["notes", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PolySequencer::default()),
        },
        Kind {
            key: "arpeggiator",
            title: "arpeggiator",
            tags: &["notes", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Arpeggiator::default()),
        },
        Kind {
            key: "pitch detector",
            title: "pitch detector",
            tags: &["notes", "CalmSynth"],
            insertable: true,
            make: || Arc::new(PitchDetector::default()),
        },
        Kind {
            key: "stack",
            title: "stack",
            tags: &["notes", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Stack::default()),
        },
        Kind {
            key: "transport",
            title: "transport",
            tags: &["notes", "CalmSynth"],
            insertable: true,
            make: || Arc::new(TransportSignals),
        },
        Kind {
            key: "flow",
            title: "flow",
            tags: &["flows", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Flow::default()),
        },
        Kind {
            key: "control",
            title: "control",
            tags: &["flows", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Control::default()),
        },
        Kind {
            key: "morph",
            title: "morph",
            tags: &["flows", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Morph::default()),
        },
        Kind {
            key: "time multiplier",
            title: "time multiplier",
            tags: &["metamodules", "CalmSynth"],
            insertable: true,
            make: || Arc::new(TimeMultiplier::default()),
        },
        Kind {
            key: "autostack",
            title: "autostack",
            tags: &["metamodules", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Stacker::default()),
        },
        Kind {
            key: "compander",
            title: "compander",
            tags: &["metamodules", "dynamics", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Compander::default()),
        },
        Kind {
            key: "mid side processor",
            title: "mid side processor",
            tags: &["metamodules", "stereo", "CalmSynth"],
            insertable: true,
            make: || Arc::new(MidSideProcessor::default()),
        },
        Kind {
            key: "oversampler",
            title: "oversampler",
            tags: &["metamodules", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Oversampler::default()),
        },
        Kind {
            key: "undersampler",
            title: "undersampler",
            tags: &["metamodules", "lo-fi", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Undersampler::default()),
        },
        Kind {
            key: "probe",
            title: "probe",
            tags: &["debugging", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Probe::default()),
        },
        Kind {
            key: "filter clasp",
            title: "filter clasp",
            tags: &["Rory's specials", "CalmSynth"],
            insertable: true,
            make: || Arc::new(FilterClasp::default()),
        },
        Kind {
            key: "filter wheel",
            title: "filter wheel",
            tags: &["Rory's specials", "CalmSynth"],
            insertable: true,
            make: || Arc::new(FilterWheel::default()),
        },
        Kind {
            key: "sample interleaver",
            title: "sample interleaver",
            tags: &["Rory's specials", "CalmSynth"],
            insertable: true,
            make: || Arc::new(SampleInterleaver::default()),
        },
        Kind {
            key: "spectral waves",
            title: "spectral waves",
            tags: &["Rory's specials", "CalmSynth"],
            insertable: true,
            make: || Arc::new(SpectralWaves::default()),
        },
        Kind {
            key: "ultracomb",
            title: "ultracomb",
            tags: &["Rory's specials", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Ultracomb::default()),
        },
        Kind {
            key: "whipcrack",
            title: "whipcrack",
            tags: &["Rory's specials", "CalmSynth"],
            insertable: true,
            make: || Arc::new(Whipcrack::default()),
        },
        Kind { key: "MIDI notes", title: "MIDI notes", tags: &[], insertable: false, make: || Arc::new(MidiNotes) },
        Kind { key: "note", title: "note", tags: &[], insertable: false, make: || Arc::new(NoteSignals::default()) },
        Kind {
            key: "summed voices",
            title: "summed voices",
            tags: &[],
            insertable: false,
            make: || Arc::new(SummedVoices { amplitude: 1.0 }),
        },
        Kind {
            key: "modulation",
            title: "modulation",
            tags: &[],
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
/// need not type a whole shortname: its shortname; a name it had before ([`renamed`]), so that
/// what worked before still does; or its title, or what the player's list calls it, where only
/// one kind has it. Letter case aside.
pub fn by_key(key: &str) -> Option<&'static Kind> {
    if let Some(kind) = by_name(key).or_else(|| renamed(key).and_then(by_name)) {
        return Some(kind);
    }
    let one = |matches: &dyn Fn(&Kind) -> bool| {
        let mut found = kinds().iter().filter(|kind| matches(kind));
        match (found.next(), found.next()) {
            (Some(kind), None) => Some(kind),
            _ => None,
        }
    };
    one(&|kind| kind.key.eq_ignore_ascii_case(key))
        .or_else(|| one(&|kind| kind.title.eq_ignore_ascii_case(key)))
        .or_else(|| one(&|kind| shown_title(kind.key).is_some_and(|shown| shown.eq_ignore_ascii_case(key))))
        .or_else(|| renamed_ignoring_case(key).and_then(by_name))
}

/// The kinds called `title` (letter case aside), where a request names it and more than one is:
/// for saying which it might mean.
pub fn ambiguous(title: &str) -> Vec<&'static str> {
    let found: Vec<_> =
        kinds().iter().filter(|kind| kind.title.eq_ignore_ascii_case(title)).map(|kind| kind.key).collect();
    if found.len() > 1 { found } else { Vec::new() }
}

impl Kind {
    /// What it does: the first of its tags, one of [`FUNCTIONS`]; nothing for a core module.
    pub fn function(&self) -> &'static str {
        self.tags.first().copied().unwrap_or("")
    }

    /// Where it came from, one of [`ORIGINS`]; nothing for a core module.
    pub fn origin(&self) -> &'static str {
        self.tags.iter().copied().find(|tag| ORIGINS.contains(tag)).unwrap_or("")
    }

    /// Whether it is an Airwindows effect ported to Rust, rather than Chris's own code.
    pub fn is_port(&self) -> bool {
        self.tags.contains(&"port")
    }

    /// What a new one in a patch is named after: its title in lower case, "korg 35".
    pub fn stem(&self) -> &'static str {
        stem(self.key)
    }
}

/// What a new module of the kind `key` is named after, where the module does not say: its
/// title in lower case, "korg 35", made once; the key itself for one that is no kind.
pub fn stem(key: &'static str) -> &'static str {
    static STEMS: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    STEMS
        .get_or_init(|| {
            kinds().iter().map(|kind| (kind.key, &*Box::leak(kind.title.to_lowercase().into_boxed_str()))).collect()
        })
        .get(key)
        .copied()
        .unwrap_or(key)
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

/// As [`renamed`], letter case aside, for what a request typed.
fn renamed_ignoring_case(old: &str) -> Option<&'static str> {
    RENAMED.iter().find(|&&(was, _)| was.eq_ignore_ascii_case(old)).map(|&(_, now)| now)
}

/// A shortcut in the player's list: a kind with some of its settings already chosen, so that
/// typing "saw" finds a VA oscillator playing a saw. It is only a way into the list; what it makes
/// is the kind itself, saved and shown as that kind, with the choices as any other settings. A
/// kind with shortcuts is not in the list itself, as one of them is always what it first makes.
pub struct Shortcut {
    /// What a request names it by, among the kinds' keys, and what the player's list calls it:
    /// "saw", "ladder high pass". No two are called alike, nor as a kind is.
    pub key: &'static str,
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
        format!(
            "A shortcut to the {} module, with {chosen}.\n\n{}",
            Entry::Kind(kind).title(),
            description_of(kind.key)
        )
    }
}

/// Every shortcut, in the order they were added; the player's list sorts them with the kinds.
pub fn shortcuts() -> &'static [Shortcut] {
    const fn to(key: &'static str, of: &'static str, choices: &'static [(&'static str, &'static str)]) -> Shortcut {
        Shortcut { key, of, choices }
    }
    static SHORTCUTS: &[Shortcut] = &[
        to("piano", "instrument", &[("preset", "piano")]),
        to("marimba", "instrument", &[("preset", "marimba")]),
        to("clarinet", "instrument", &[("preset", "clarinet")]),
        to("flute", "instrument", &[("preset", "flute")]),
        to("pan flute", "instrument", &[("preset", "pan flute")]),
        to("bowed string", "instrument", &[("preset", "bowed string")]),
        to("sine", "basic waves", &[("shape", "sine")]),
        to("triangle", "basic waves", &[("shape", "triangle")]),
        to("saw", "basic waves", &[("shape", "saw")]),
        to("square", "basic waves", &[("shape", "square")]),
        to("breath reed", "breath", &[("kind", "reed")]),
        to("breath jet", "breath", &[("kind", "jet")]),
        to("white noise", "noise", &[("colour", "white")]),
        to("pink noise", "noise", &[("colour", "pink")]),
        to("brown noise", "noise", &[("colour", "brown")]),
        to("low pass", "state variable", &[("response", "low pass")]),
        to("band pass", "state variable", &[("response", "band pass")]),
        to("high pass", "state variable", &[("response", "high pass")]),
        to("notch", "state variable", &[("response", "notch")]),
        to("peak", "state variable", &[("response", "peak")]),
        to("low pass 6 dB", "state variable", &[("response", "low pass 6 dB")]),
        to("high pass 6 dB", "state variable", &[("response", "high pass 6 dB")]),
        to("Chamberlin low pass", "Chamberlin (Serum)", &[("response", "low pass")]),
        to("Chamberlin band pass", "Chamberlin (Serum)", &[("response", "band pass")]),
        to("Chamberlin high pass", "Chamberlin (Serum)", &[("response", "high pass")]),
        to("Chamberlin notch", "Chamberlin (Serum)", &[("response", "notch")]),
        to("Chamberlin peak", "Chamberlin (Serum)", &[("response", "peak")]),
        to("Chamberlin low pass 6 dB", "Chamberlin (Serum)", &[("response", "low pass 6 dB")]),
        to("Chamberlin high pass 6 dB", "Chamberlin (Serum)", &[("response", "high pass 6 dB")]),
        to("Chamberlin low band high", "Chamberlin (Serum)", &[("response", "low band high")]),
        to("Chamberlin low peak high", "Chamberlin (Serum)", &[("response", "low peak high")]),
        to("Chamberlin low notch high", "Chamberlin (Serum)", &[("response", "low notch high")]),
        to("Chamberlin band peak notch", "Chamberlin (Serum)", &[("response", "band peak notch")]),
        to("Chamberlin add bass", "Chamberlin (Serum)", &[("response", "add bass")]),
        to("Chamberlin low shelf", "Chamberlin (Serum)", &[("response", "low shelf")]),
        to("Chamberlin bell", "Chamberlin (Serum)", &[("response", "bell")]),
        to("Chamberlin high shelf", "Chamberlin (Serum)", &[("response", "high shelf")]),
        to("Chamberlin low shelf 6 dB", "Chamberlin (Serum)", &[("response", "low shelf 6 dB")]),
        to("Chamberlin high shelf 6 dB", "Chamberlin (Serum)", &[("response", "high shelf 6 dB")]),
        to("ladder low pass 24 dB", "ladder", &[("response", "low pass 24 dB")]),
        to("ladder low pass 12 dB", "ladder", &[("response", "low pass 12 dB")]),
        to("ladder band pass", "ladder", &[("response", "band pass")]),
        to("ladder high pass", "ladder", &[("response", "high pass")]),
        to("Korg 35 low pass", "Korg 35 (Surge XT)", &[("response", "low pass")]),
        to("Korg 35 high pass", "Korg 35 (Surge XT)", &[("response", "high pass")]),
        to("diode ladder 24 dB", "diode ladder (Surge XT)", &[("response", "24 dB")]),
        to("diode ladder 18 dB", "diode ladder (Surge XT)", &[("response", "18 dB")]),
        to("diode ladder 12 dB", "diode ladder (Surge XT)", &[("response", "12 dB")]),
        to("diode ladder 6 dB", "diode ladder (Surge XT)", &[("response", "6 dB")]),
        to("digital ladder 24 dB", "MG ladder (Serum)", &[("response", "low pass 24 dB")]),
        to("digital ladder 18 dB", "MG ladder (Serum)", &[("response", "low pass 18 dB")]),
        to("digital ladder 12 dB", "MG ladder (Serum)", &[("response", "low pass 12 dB")]),
        to("digital ladder 6 dB", "MG ladder (Serum)", &[("response", "low pass 6 dB")]),
        to("scream low pass", "scream (Serum)", &[("response", "low pass")]),
        to("scream band pass", "scream (Serum)", &[("response", "band pass")]),
        to("resonator bar", "resonator", &[("kind", "bar")]),
        to("resonator tine", "resonator", &[("kind", "tine")]),
        to("resonator membrane", "resonator", &[("kind", "membrane")]),
        to("resonator plate", "resonator", &[("kind", "plate")]),
        to("resonator string", "resonator", &[("kind", "string")]),
        to("resonator closed tube", "resonator", &[("kind", "closed tube")]),
        to("resonator formula", "resonator", &[("kind", "formula")]),
        to("bell", "EQ band", &[("band", "bell")]),
        to("low shelf", "EQ band", &[("band", "low shelf")]),
        to("high shelf", "EQ band", &[("band", "high shelf")]),
        to("exact splitter", "band splitter", &[("sum", "exact")]),
        to("Linkwitz-Riley splitter", "band splitter", &[("sum", "Linkwitz-Riley")]),
        to("linear-phase splitter", "band splitter", &[("sum", "linear phase")]),
        to("Nimbus granularizer", "Nimbus (Surge XT)", &[("mode", "granularizer")]),
        to("Nimbus pitch shifter", "Nimbus (Surge XT)", &[("mode", "pitch shifter")]),
        to("Nimbus looping delay", "Nimbus (Surge XT)", &[("mode", "looping delay")]),
        to("Nimbus spectral madness", "Nimbus (Surge XT)", &[("mode", "spectral madness")]),
        to("soft clipper", "distortion", &[("shape", "soft")]),
        to("hard clipper", "distortion", &[("shape", "hard")]),
        to("wavefolder", "distortion", &[("shape", "fold")]),
        to("lopsided shaper", "distortion", &[("shape", "lopsided")]),
        to("tube shaper", "distortion", &[("shape", "tube")]),
        to("soft knee clipper", "distortion", &[("shape", "soft knee")]),
        to("diode clipper", "distortion", &[("shape", "diode")]),
        to("diode sine shaper", "distortion", &[("shape", "diode sine")]),
        to("linear wavefolder", "distortion", &[("shape", "linear fold")]),
        to("sine wavefolder", "distortion", &[("shape", "sine fold")]),
        to("zero square shaper", "distortion", &[("shape", "zero square")]),
        to("asymmetric shaper", "distortion", &[("shape", "asymmetric")]),
        to("rectifier", "distortion", &[("shape", "rectify")]),
        to("sine shaper", "distortion", &[("shape", "sine shaper")]),
        to("stomp box", "distortion", &[("shape", "stomp box")]),
        to("tape saturator", "distortion", &[("shape", "tape")]),
        to("and", "logic gate", &[("operator", "and")]),
        to("or", "logic gate", &[("operator", "or")]),
        to("xor", "logic gate", &[("operator", "xor")]),
        to("nand", "logic gate", &[("operator", "and"), ("invert", "on")]),
        to("nor", "logic gate", &[("operator", "or"), ("invert", "on")]),
        to("xnor", "logic gate", &[("operator", "xor"), ("invert", "on")]),
        to("not", "logic gate", &[("operator", "a"), ("invert", "on")]),
        to("min", "arithmetic", &[("operator", "min")]),
        to("max", "arithmetic", &[("operator", "max")]),
        to("difference", "arithmetic", &[("operator", "difference")]),
        to("absolute value", "arithmetic", &[("operator", "absolute value")]),
        to("crossfade", "arithmetic", &[("operator", "crossfade")]),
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

    /// What the player's list calls it: its title, with where it came from after it where
    /// another is called alike ([`shown_title`]).
    pub fn title(&self) -> &'static str {
        shown_title(self.key()).unwrap_or(self.key())
    }

    /// The kind it is, or makes.
    pub fn kind(&self) -> &'static Kind {
        match self {
            Self::Kind(kind) => kind,
            Self::Shortcut(shortcut) => shortcut.kind(),
        }
    }

    /// The tags the player's list finds it by: its kind's.
    pub fn tags(&self) -> &'static [&'static str] {
        self.kind().tags
    }

    pub fn description(&self) -> String {
        match self {
            Self::Kind(kind) => description_of(kind.key).to_string(),
            Self::Shortcut(shortcut) => shortcut.description(),
        }
    }

    /// What the player's box beside the list says of it after its description, a fact to a
    /// line, "Origin: Surge XT" (docs/controller/dialogs.md, section 1.3): where it came from,
    /// its other tags, what a shortcut chooses, its inputs and outputs, its voicing, its
    /// latency where it has any, and its shortname, made from a new one of it.
    pub fn details(&self) -> Vec<String> {
        let kind = self.kind();
        let made = self.make();
        let mut lines = Vec::new();
        let origin = match kind.origin() {
            "Airwindows" if kind.is_port() => "Airwindows, ported to Rust from Surge XT's".to_string(),
            "Airwindows" => "Airwindows, Chris Johnson's own code".to_string(),
            origin => origin.to_string(),
        };
        lines.push(format!("Origin: {origin}"));
        let others: Vec<_> =
            kind.tags.iter().filter(|tag| !ORIGINS.contains(tag) && **tag != "port").copied().collect();
        lines.push(format!("Tags: {}", others.join(", ")));
        if let Self::Shortcut(shortcut) = self {
            let chosen: Vec<_> = shortcut.choices.iter().map(|(name, option)| format!("{name} {option}")).collect();
            lines.push(format!("Shortcut to: {}, with {}", Entry::Kind(kind).title(), chosen.join(", ")));
        }
        let counted = |audio: usize, other: usize, what: &str| match (audio, other) {
            (0, 0) => "none".to_string(),
            (audio, 0) => format!("{audio} sound"),
            (0, other) => format!("{other} {what}"),
            (audio, other) => format!("{audio} sound, {other} {what}"),
        };
        let inputs: Vec<_> = made.inputs().into_iter().filter(|input| input.used).collect();
        let audio = inputs.iter().filter(|input| input.audio).count();
        lines.push(format!("Inputs: {}", counted(audio, inputs.len() - audio, "parameters")));
        let outputs = made.outputs();
        let audio = outputs.iter().filter(|output| output.audio).count();
        lines.push(format!("Outputs: {}", counted(audio, outputs.len() - audio, "modulation")));
        let settings = made.settings().len();
        if settings > 0 {
            lines.push(format!("Settings: {settings}"));
        }
        lines.push(
            match made.voicing() {
                crate::module::Voicing::PerVoice => "Voicing: per voice",
                crate::module::Voicing::Global => "Voicing: for all voices",
                crate::module::Voicing::Follow => "Voicing: as what feeds it",
                crate::module::Voicing::PerInputNote => "Voicing: per note it is fed",
            }
            .to_string(),
        );
        let latency = made.latency(&crate::module::EngineConfig::at(48_000.0));
        if latency > 0 {
            lines.push(format!("Latency: {latency} samples at 48 kHz, {:.1} ms", latency as f64 / 48.0));
        }
        lines.push(format!("Shortname: {}", self.key()));
        lines
    }

    pub fn make(&self) -> Arc<dyn ModuleSpec> {
        match self {
            Self::Kind(kind) => (kind.make)(),
            Self::Shortcut(shortcut) => shortcut.make(),
        }
    }
}

/// Whether a kind gives only what a host that has the score says (docs/plugin/clap.md, section
/// 3.2): the note timing. An instance in any other host leaves such a kind out of the list it
/// gives a controller (Rory, 15 December 2026); a patch that has one plays in any, the module
/// giving what a note has where nothing is said.
pub fn needs_score(key: &str) -> bool {
    key == "note timing"
}

/// What the player may insert, in the order of their list, alphabetical by what it calls each,
/// letter case aside; a kind with shortcuts given as its shortcuts in its place.
pub fn catalogue() -> Vec<Entry> {
    let mut entries = listed().to_vec();
    entries.sort_by_cached_key(|entry| entry.title().to_lowercase());
    entries
}

/// What the player may insert, in the order of [`kinds`] and then [`shortcuts`], made once.
fn listed() -> &'static [Entry] {
    static LISTED: OnceLock<Vec<Entry>> = OnceLock::new();
    LISTED.get_or_init(|| {
        let mut entries = Vec::new();
        for kind in kinds().iter().filter(|kind| kind.insertable) {
            let mut its = shortcuts().iter().filter(|s| s.of == kind.key).peekable();
            if its.peek().is_none() {
                entries.push(Entry::Kind(kind));
            }
            entries.extend(its.map(Entry::Shortcut));
        }
        entries
    })
}

/// What the player's list calls the kind or shortcut `key` (Rory, 9 November 2026: the origin
/// in brackets only where two are called alike): its title, but where another in the list is
/// called alike, letter case aside, with where it came from after it, "chorus (Surge XT)", "comb
/// (Serum)", or for an Airwindows effect ported to Rust, "Galactic (port)". Of those called
/// alike, the one of CalmSynth's own keeps its title alone, or failing one, Chris's own
/// Airwindows effect. Nothing for what is not in the list.
pub fn shown_title(key: &str) -> Option<&'static str> {
    static SHOWN: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    SHOWN
        .get_or_init(|| {
            let base = |entry: &Entry| match entry {
                Entry::Kind(kind) => kind.title,
                Entry::Shortcut(shortcut) => shortcut.key,
            };
            let mut alike: HashMap<String, Vec<Entry>> = HashMap::new();
            for entry in listed() {
                alike.entry(base(entry).to_lowercase()).or_default().push(*entry);
            }
            let mut shown = HashMap::new();
            for entries in alike.values() {
                let rank = |entry: &Entry| match entry.kind().origin() {
                    "CalmSynth" => 0,
                    "Airwindows" if !entry.kind().is_port() => 1,
                    _ => 2,
                };
                let best = entries.iter().map(rank).min().unwrap_or(2);
                let bare = (best < 2 && entries.iter().filter(|e| rank(e) == best).count() == 1).then_some(best);
                for entry in entries {
                    let title = if entries.len() == 1 || Some(rank(entry)) == bare {
                        base(entry)
                    } else if entry.kind().is_port() {
                        Box::leak(format!("{} (port)", base(entry)).into_boxed_str())
                    } else {
                        Box::leak(format!("{} ({})", base(entry), entry.kind().origin()).into_boxed_str())
                    };
                    shown.insert(entry.key(), title);
                }
            }
            shown
        })
        .get(key)
        .copied()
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

/// The kind, by its key, that alone gives what an input of such a signal takes, where there is
/// one: a wavetable oscillator, for an input that hears an oscillator's copies, its copy FM. An
/// insert before such an input has no kind to choose, so a controller asks for none (Rory, 2
/// December 2026). None for every other signal.
pub fn giving(signal: crate::module::Signal) -> Option<&'static str> {
    (signal == crate::modules::WavetableOscillator::COPIES).then_some("wavetable")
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
    ("VA oscillator", "basic waves"),
    ("wavetable oscillator", "wavetable"),
    ("granular oscillator", "granular"),
    ("sampler", "sampler"),
    ("MSEG", "MSEG"),
    ("noise", "noise"),
    ("sample and hold", "sample and hold"),
    ("classic oscillator", "classic (Surge XT)"),
    ("modern oscillator", "modern (Surge XT)"),
    ("sine oscillator", "sine (Surge XT)"),
    ("wavetable oscillator XT", "wavetable (Surge XT)"),
    ("window oscillator", "window (Surge XT)"),
    ("FM2 oscillator", "FM2 (Surge XT)"),
    ("FM3 oscillator", "FM3 (Surge XT)"),
    ("string oscillator", "string (Surge XT)"),
    ("twist oscillator", "twist (Surge XT)"),
    ("alias oscillator", "alias (Surge XT)"),
    ("S&H noise oscillator", "S&H noise (Surge XT)"),
    ("noise XT", "noise (Surge XT)"),
    ("classic FM kit", "classic FM"),
    ("instrument kit", "instrument"),
    ("object-based kit", "object-based"),
    ("bow", "bow"),
    ("breath", "breath"),
    ("mallet", "mallet"),
    ("string", "string"),
    ("tube", "tube"),
    ("resonator", "resonator"),
    ("filter", "state variable"),
    ("ladder filter", "ladder"),
    ("EQ band", "EQ band"),
    ("band splitter", "band splitter"),
    ("superfilter", "superfilter"),
    ("filter table", "filter table"),
    ("formant filter", "formant"),
    ("disperser", "disperser"),
    ("static phaser", "static phaser"),
    ("comb", "comb"),
    ("filter XT", "filter (Surge XT)"),
    ("filter block", "filter block (Surge XT)"),
    ("low cut", "low cut (Surge XT)"),
    ("comb XT", "comb (Surge XT)"),
    ("sample and hold XT", "sample and hold (Surge XT)"),
    ("diode ladder", "diode ladder (Surge XT)"),
    ("legacy ladder", "legacy ladder (Surge XT)"),
    ("vintage ladder", "vintage ladder (Surge XT)"),
    ("Korg 35", "Korg 35 (Surge XT)"),
    ("OB-Xd 12 dB filter", "OB-Xd 12 dB (Surge XT)"),
    ("OB-Xd 24 dB filter", "OB-Xd 24 dB (Surge XT)"),
    ("Xpander filter", "Xpander (Surge XT)"),
    ("tri-pole filter", "tri-pole (Surge XT)"),
    ("cutoff warp filter", "cutoff warp (Surge XT)"),
    ("resonance warp filter", "resonance warp (Surge XT)"),
    ("fast SVF filter", "fast SVF (Surge XT)"),
    ("cascade SVF filter", "cascade SVF (Surge XT)"),
    ("Chamberlin filter", "Chamberlin (Serum)"),
    ("digital ladder", "MG ladder (Serum)"),
    ("saturating ladder", "German LP (Serum)"),
    ("looped low pass", "French LP (Serum)"),
    ("feedback comb", "comb (Serum)"),
    ("distorted comb", "distorted comb (Serum)"),
    ("comb reverb", "reverb comb (Serum)"),
    ("scream", "scream (Serum)"),
    ("stage phaser", "stage phaser (Serum)"),
    ("vowel filter", "vowel (Serum)"),
    ("distortion", "distortion"),
    ("bit crusher", "bit crusher"),
    ("pickup", "pickup"),
    ("shaper table", "shaper table"),
    ("waveshaper", "waveshaper (Surge XT)"),
    ("distortion XT", "distortion (Surge XT)"),
    ("waveshaper effect", "waveshaper effect (Surge XT)"),
    ("hard clip", "hard clip (Surge XT)"),
    ("reverb", "reverb"),
    ("delay", "delay"),
    ("echo", "echo"),
    ("supertap", "supertap"),
    ("chorus", "chorus"),
    ("flanger", "flanger"),
    ("phaser", "phaser"),
    ("unison effect", "hyper (Serum)"),
    // Serum's Hyper, where it is (Rory, 6 November 2026).
    ("effects/unison", "hyper (Serum)"),
    ("compressor", "compressor"),
    ("multiband compressor", "multiband compressor"),
    ("spectral compressor", "spectral compressor"),
    ("pitch shifter", "pitch shifter"),
    ("frequency shifter", "frequency shifter"),
    ("ring modulator", "ring modulator"),
    ("convolver", "convolver"),
    ("granulator", "granulator"),
    ("buffer glitch", "buffer glitch"),
    ("tape", "tape"),
    ("vocoder", "vocoder"),
    ("classic reverb", "classic reverb (Surge XT)"),
    ("lush reverb", "lush reverb (Surge XT)"),
    ("spring reverb", "spring reverb (Surge XT)"),
    ("nimbus", "Nimbus (Surge XT)"),
    ("delay XT", "delay (Surge XT)"),
    ("floaty delay", "floaty delay (Surge XT)"),
    ("chorus XT", "chorus (Surge XT)"),
    ("ensemble", "ensemble (Surge XT)"),
    ("flanger XT", "flanger (Surge XT)"),
    ("phaser XT", "phaser (Surge XT)"),
    ("rotary speaker", "rotary speaker (Surge XT)"),
    ("tape XT", "tape (Surge XT)"),
    ("vocoder XT", "vocoder (Surge XT)"),
    ("frequency shifter XT", "frequency shifter (Surge XT)"),
    ("ring modulator XT", "ring modulator (Surge XT)"),
    ("resonator XT", "resonator (Surge XT)"),
    ("combulator", "combulator (Surge XT)"),
    ("convolution", "convolution (Surge XT)"),
    ("EQ XT", "EQ (Surge XT)"),
    ("graphic EQ", "graphic EQ (Surge XT)"),
    ("conditioner", "conditioner (Surge XT)"),
    ("exciter", "exciter (Surge XT)"),
    ("chow", "chow (Surge XT)"),
    ("neuron", "neuron (Surge XT)"),
    ("treemonster", "treemonster (Surge XT)"),
    ("bonsai", "bonsai (Surge XT)"),
    ("hall reverb", "hall reverb (Serum)"),
    ("plate reverb", "plate reverb (Serum)"),
    ("quad chorus", "chorus (Serum)"),
    ("sweep flanger", "flanger (Serum)"),
    ("spread phaser", "spread phaser (Serum)"),
    ("three-band compressor", "three-band compressor (Serum)"),
    ("gain", "gain"),
    ("pan", "pan"),
    ("binaural pan", "binaural pan"),
    ("width", "width"),
    ("imager", "imager"),
    ("dry wet", "dry wet"),
    ("mid side split", "mid side split"),
    ("mid side join", "mid side join"),
    ("phase inverter", "phase inverter"),
    ("DC blocker", "DC blocker"),
    ("combinator", "combinator (Surge XT)"),
    ("mid-side tool", "mid-side tool (Surge XT)"),
    ("envelope", "envelope"),
    ("constant", "constant"),
    ("macro", "macro"),
    ("MIDI controller", "MIDI controller"),
    ("level follower", "envelope follower"),
    ("alternator", "round robin"),
    ("Lorenz", "Lorenz"),
    ("DX7 LFO", "DX7 LFO"),
    ("LFO", "LFO (Surge XT)"),
    ("envelope XT", "envelope (Surge XT)"),
    ("comparator", "comparator"),
    ("logic", "logic gate"),
    ("math", "arithmetic"),
    ("function", "formula"),
    ("code", "DSP code"),
    ("map", "lookup table"),
    ("counter", "clock divider"),
    ("flip-flop", "flip-flop"),
    ("probability gate", "probability gate"),
    ("step sequencer", "step sequencer"),
    ("polyphonic sequencer", "polyphonic sequencer"),
    ("arpeggiator", "arpeggiator"),
    ("stack", "stack"),
    ("transport", "transport"),
    ("flow", "flow"),
    ("control", "control"),
    ("morph", "morph"),
    ("probe", "probe"),
    ("filter wheel", "filter wheel"),
    ("sample interleaver", "sample interleaver"),
    ("whipcrack", "whipcrack"),
    ("va", "basic waves"),
    ("wavetable", "wavetable"),
    ("granular", "granular"),
    ("mseg", "MSEG"),
    ("wavetable oscillator xt", "wavetable (Surge XT)"),
    ("fm2 oscillator", "FM2 (Surge XT)"),
    ("fm3 oscillator", "FM3 (Surge XT)"),
    ("s&h noise oscillator", "S&H noise (Surge XT)"),
    ("noise xt", "noise (Surge XT)"),
    ("classic fm", "classic FM"),
    ("instrument", "instrument"),
    ("objects", "object-based"),
    ("ladder", "ladder"),
    ("eq", "EQ band"),
    ("splitter", "band splitter"),
    ("formant", "formant"),
    ("filter xt", "filter (Surge XT)"),
    ("comb xt", "comb (Surge XT)"),
    ("sample and hold xt", "sample and hold (Surge XT)"),
    ("korg 35", "Korg 35 (Surge XT)"),
    ("ob-xd 12 db", "OB-Xd 12 dB (Surge XT)"),
    ("ob-xd 24 db", "OB-Xd 24 dB (Surge XT)"),
    ("xpander", "Xpander (Surge XT)"),
    ("tri-pole", "tri-pole (Surge XT)"),
    ("cutoff warp", "cutoff warp (Surge XT)"),
    ("resonance warp", "resonance warp (Surge XT)"),
    ("fast svf", "fast SVF (Surge XT)"),
    ("cascade svf", "cascade SVF (Surge XT)"),
    ("chamberlin", "Chamberlin (Serum)"),
    ("dladder", "MG ladder (Serum)"),
    ("sladder", "German LP (Serum)"),
    ("looped", "French LP (Serum)"),
    ("fcomb", "comb (Serum)"),
    ("dcomb", "distorted comb (Serum)"),
    ("creverb", "reverb comb (Serum)"),
    ("stages", "stage phaser (Serum)"),
    ("vowel", "vowel (Serum)"),
    ("distortion xt", "distortion (Surge XT)"),
    ("unison", "hyper (Serum)"),
    ("multiband", "multiband compressor"),
    ("ring", "ring modulator"),
    ("delay xt", "delay (Surge XT)"),
    ("chorus xt", "chorus (Surge XT)"),
    ("flanger xt", "flanger (Surge XT)"),
    ("phaser xt", "phaser (Surge XT)"),
    ("tape xt", "tape (Surge XT)"),
    ("vocoder xt", "vocoder (Surge XT)"),
    ("frequency shifter xt", "frequency shifter (Surge XT)"),
    ("ring modulator xt", "ring modulator (Surge XT)"),
    ("resonator xt", "resonator (Surge XT)"),
    ("eq xt", "EQ (Surge XT)"),
    ("graphic eq", "graphic EQ (Surge XT)"),
    ("hall", "hall reverb (Serum)"),
    ("plate", "plate reverb (Serum)"),
    ("quad", "chorus (Serum)"),
    ("sweep", "flanger (Serum)"),
    ("three band", "three-band compressor (Serum)"),
    ("dc blocker", "DC blocker"),
    ("midi controller", "MIDI controller"),
    ("lorenz", "Lorenz"),
    ("dx7 lfo", "DX7 LFO"),
    ("lfo", "LFO (Surge XT)"),
    ("envelope xt", "envelope (Surge XT)"),
    ("wheel", "filter wheel"),
    ("interleaver", "sample interleaver"),
    ("voice sum", "summed voices"),
    // Additive kinds named for what they do (Rory, 9 November 2026).
    ("additive/spectral delay", "spectral echo"),
    ("additive/the other spectral delay", "spectral dispersion"),
    ("additive/absolutely not the harmonic series", "pitch changer"),
    ("additive/stretch", "inharmonicity"),
    ("additive/imprint", "vocoder (additive)"),
    ("additive/excitable morph", "auto morph"),
    ("additive/operators", "FM synth"),
    // Every kind by its own name, its origin after it, rather than a path of categories, which
    // tags took the place of (Rory, 9 November 2026).
    ("oscillators/basic waves", "basic waves"),
    ("oscillators/wavetable", "wavetable"),
    ("oscillators/granular", "granular"),
    ("oscillators/sampler", "sampler"),
    ("oscillators/mseg", "MSEG"),
    ("oscillators/noise", "noise"),
    ("oscillators/sample and hold", "sample and hold"),
    ("oscillators/surge xt/classic", "classic (Surge XT)"),
    ("oscillators/surge xt/modern", "modern (Surge XT)"),
    ("oscillators/surge xt/sine", "sine (Surge XT)"),
    ("oscillators/surge xt/wavetable", "wavetable (Surge XT)"),
    ("oscillators/surge xt/window", "window (Surge XT)"),
    ("oscillators/surge xt/fm2", "FM2 (Surge XT)"),
    ("oscillators/surge xt/fm3", "FM3 (Surge XT)"),
    ("oscillators/surge xt/string", "string (Surge XT)"),
    ("oscillators/surge xt/twist", "twist (Surge XT)"),
    ("oscillators/surge xt/alias", "alias (Surge XT)"),
    ("oscillators/surge xt/s&h noise", "S&H noise (Surge XT)"),
    ("oscillators/surge xt/noise", "noise (Surge XT)"),
    ("kits/classic fm", "classic FM"),
    ("kits/instrument", "instrument"),
    ("kits/object-based", "object-based"),
    ("physical/bow", "bow"),
    ("physical/breath", "breath"),
    ("physical/mallet", "mallet"),
    ("physical/string", "string"),
    ("physical/tube", "tube"),
    ("physical/resonator", "resonator"),
    ("additive/harmonics", "harmonics"),
    ("additive/wavetable", "wavetable (additive)"),
    ("additive/resynthesis", "resynthesis"),
    ("additive/sync", "sync"),
    ("additive/modes", "modes"),
    ("additive/fm synth", "FM synth"),
    ("additive/level", "level"),
    ("additive/tilt", "tilt"),
    ("additive/filter", "filter (additive)"),
    ("additive/notches", "notches"),
    ("additive/inharmonicity", "inharmonicity"),
    ("additive/envelopes", "envelopes"),
    ("additive/spread", "spread"),
    ("additive/flutter", "flutter"),
    ("additive/phase", "phase"),
    ("additive/loudest", "loudest"),
    ("additive/saturator", "saturator"),
    ("additive/spectral echo", "spectral echo"),
    ("additive/pitch changer", "pitch changer"),
    ("additive/spectral dispersion", "spectral dispersion"),
    ("additive/magnet", "magnet"),
    ("additive/lag", "lag"),
    ("additive/compressor", "compressor (additive)"),
    ("additive/stack", "stack (additive)"),
    ("additive/intervals", "intervals"),
    ("additive/fm", "FM"),
    ("additive/mix", "mix"),
    ("additive/morph", "morph (additive)"),
    ("additive/auto morph", "auto morph"),
    ("additive/vocoder", "vocoder (additive)"),
    ("additive/follower", "follower"),
    ("additive/render", "render"),
    ("filters/state variable", "state variable"),
    ("filters/ladder", "ladder"),
    ("filters/eq band", "EQ band"),
    ("filters/band splitter", "band splitter"),
    ("filters/superfilter", "superfilter"),
    ("filters/filter table", "filter table"),
    ("filters/formant", "formant"),
    ("filters/disperser", "disperser"),
    ("filters/static phaser", "static phaser"),
    ("filters/comb", "comb"),
    ("filters/surge xt/filter", "filter (Surge XT)"),
    ("filters/surge xt/filter block", "filter block (Surge XT)"),
    ("filters/surge xt/low cut", "low cut (Surge XT)"),
    ("filters/surge xt/comb", "comb (Surge XT)"),
    ("filters/surge xt/sample and hold", "sample and hold (Surge XT)"),
    ("filters/surge xt/diode ladder", "diode ladder (Surge XT)"),
    ("filters/surge xt/legacy ladder", "legacy ladder (Surge XT)"),
    ("filters/surge xt/vintage ladder", "vintage ladder (Surge XT)"),
    ("filters/surge xt/korg 35", "Korg 35 (Surge XT)"),
    ("filters/surge xt/ob-xd 12 db", "OB-Xd 12 dB (Surge XT)"),
    ("filters/surge xt/ob-xd 24 db", "OB-Xd 24 dB (Surge XT)"),
    ("filters/surge xt/xpander", "Xpander (Surge XT)"),
    ("filters/surge xt/tri-pole", "tri-pole (Surge XT)"),
    ("filters/surge xt/cutoff warp", "cutoff warp (Surge XT)"),
    ("filters/surge xt/resonance warp", "resonance warp (Surge XT)"),
    ("filters/surge xt/fast svf", "fast SVF (Surge XT)"),
    ("filters/surge xt/cascade svf", "cascade SVF (Surge XT)"),
    ("filters/serum/chamberlin", "Chamberlin (Serum)"),
    ("filters/serum/mg ladder", "MG ladder (Serum)"),
    ("filters/serum/german lp", "German LP (Serum)"),
    ("filters/serum/french lp", "French LP (Serum)"),
    ("filters/serum/comb", "comb (Serum)"),
    ("filters/serum/distorted comb", "distorted comb (Serum)"),
    ("filters/serum/reverb comb", "reverb comb (Serum)"),
    ("filters/serum/scream", "scream (Serum)"),
    ("filters/serum/phaser", "stage phaser (Serum)"),
    ("filters/serum/vowel", "vowel (Serum)"),
    ("distortion/distortion", "distortion"),
    ("distortion/bit crusher", "bit crusher"),
    ("distortion/pickup", "pickup"),
    ("distortion/shaper table", "shaper table"),
    ("distortion/surge xt/waveshaper", "waveshaper (Surge XT)"),
    ("distortion/surge xt/distortion", "distortion (Surge XT)"),
    ("distortion/surge xt/waveshaper effect", "waveshaper effect (Surge XT)"),
    ("distortion/surge xt/hard clip", "hard clip (Surge XT)"),
    ("effects/reverb", "reverb"),
    ("effects/delay", "delay"),
    ("effects/echo", "echo"),
    ("effects/supertap", "supertap"),
    ("effects/chorus", "chorus"),
    ("effects/flanger", "flanger"),
    ("effects/phaser", "phaser"),
    ("effects/compressor", "compressor"),
    ("effects/multiband compressor", "multiband compressor"),
    ("effects/spectral compressor", "spectral compressor"),
    ("effects/spectral match", "spectral match"),
    ("effects/autotune", "autotune"),
    ("effects/pitch shifter", "pitch shifter"),
    ("effects/frequency shifter", "frequency shifter"),
    ("effects/ring modulator", "ring modulator"),
    ("effects/convolver", "convolver"),
    ("effects/granulator", "granulator"),
    ("effects/buffer glitch", "buffer glitch"),
    ("effects/tape", "tape"),
    ("effects/vocoder", "vocoder"),
    ("effects/surge xt/classic reverb", "classic reverb (Surge XT)"),
    ("effects/surge xt/lush reverb", "lush reverb (Surge XT)"),
    ("effects/surge xt/spring reverb", "spring reverb (Surge XT)"),
    ("effects/surge xt/nimbus", "Nimbus (Surge XT)"),
    ("effects/surge xt/delay", "delay (Surge XT)"),
    ("effects/surge xt/floaty delay", "floaty delay (Surge XT)"),
    ("effects/surge xt/chorus", "chorus (Surge XT)"),
    ("effects/surge xt/ensemble", "ensemble (Surge XT)"),
    ("effects/surge xt/flanger", "flanger (Surge XT)"),
    ("effects/surge xt/phaser", "phaser (Surge XT)"),
    ("effects/surge xt/rotary speaker", "rotary speaker (Surge XT)"),
    ("effects/surge xt/tape", "tape (Surge XT)"),
    ("effects/surge xt/vocoder", "vocoder (Surge XT)"),
    ("effects/surge xt/frequency shifter", "frequency shifter (Surge XT)"),
    ("effects/surge xt/ring modulator", "ring modulator (Surge XT)"),
    ("effects/surge xt/resonator", "resonator (Surge XT)"),
    ("effects/surge xt/combulator", "combulator (Surge XT)"),
    ("effects/surge xt/convolution", "convolution (Surge XT)"),
    ("effects/surge xt/eq", "EQ (Surge XT)"),
    ("effects/surge xt/graphic eq", "graphic EQ (Surge XT)"),
    ("effects/surge xt/conditioner", "conditioner (Surge XT)"),
    ("effects/surge xt/exciter", "exciter (Surge XT)"),
    ("effects/surge xt/chow", "chow (Surge XT)"),
    ("effects/surge xt/neuron", "neuron (Surge XT)"),
    ("effects/surge xt/treemonster", "treemonster (Surge XT)"),
    ("effects/surge xt/bonsai", "bonsai (Surge XT)"),
    ("effects/serum/hall reverb", "hall reverb (Serum)"),
    ("effects/serum/plate reverb", "plate reverb (Serum)"),
    ("effects/serum/chorus", "chorus (Serum)"),
    ("effects/serum/flanger", "flanger (Serum)"),
    ("effects/serum/phaser", "spread phaser (Serum)"),
    ("effects/serum/three-band compressor", "three-band compressor (Serum)"),
    ("effects/serum/hyper", "hyper (Serum)"),
    ("mixing/gain", "gain"),
    ("mixing/pan", "pan"),
    ("mixing/binaural pan", "binaural pan"),
    ("mixing/width", "width"),
    ("mixing/imager", "imager"),
    ("mixing/dry wet", "dry wet"),
    ("mixing/mid side split", "mid side split"),
    ("mixing/mid side join", "mid side join"),
    ("mixing/phase inverter", "phase inverter"),
    ("mixing/dc blocker", "DC blocker"),
    ("mixing/host input", "host input"),
    ("mixing/surge xt/combinator", "combinator (Surge XT)"),
    ("mixing/surge xt/mid-side tool", "mid-side tool (Surge XT)"),
    ("modulators/envelope", "envelope"),
    ("modulators/constant", "constant"),
    ("modulators/macro", "macro"),
    ("modulators/midi controller", "MIDI controller"),
    ("modulators/level follower", "envelope follower"),
    ("modulators/alternator", "round robin"),
    ("modulators/lorenz", "Lorenz"),
    ("modulators/dx7 lfo", "DX7 LFO"),
    ("modulators/surge xt/lfo", "LFO (Surge XT)"),
    ("modulators/surge xt/envelope", "envelope (Surge XT)"),
    ("logic/comparator", "comparator"),
    ("logic/logic", "logic gate"),
    ("logic/math", "arithmetic"),
    ("logic/function", "formula"),
    ("logic/code", "DSP code"),
    ("logic/map", "lookup table"),
    ("logic/counter", "clock divider"),
    ("logic/flip-flop", "flip-flop"),
    ("logic/probability gate", "probability gate"),
    ("notes/step sequencer", "step sequencer"),
    ("notes/polyphonic sequencer", "polyphonic sequencer"),
    ("notes/arpeggiator", "arpeggiator"),
    ("notes/pitch detector", "pitch detector"),
    ("notes/stack", "stack"),
    ("notes/transport", "transport"),
    ("flows/flow", "flow"),
    ("flows/control", "control"),
    ("flows/morph", "morph"),
    ("debugging/probe", "probe"),
    ("rory's specials/filter wheel", "filter wheel"),
    ("rory's specials/sample interleaver", "sample interleaver"),
    ("rory's specials/whipcrack", "whipcrack"),
];
