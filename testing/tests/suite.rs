//! Every file of testing/tests as one test program, a module to each (Rory, 10 December 2026).
//! As ninety-four programs of their own, which is what Cargo makes of the files of a tests
//! folder, each carried a copy of the whole engine and of its debug information: 30 GB of
//! target\debug, and most of the time the suite took was linking them. Cargo.toml turns that
//! off (`autotests = false`) and names this file as the one test. The files are where they
//! were, each found by its path, so that what a file includes or keeps beside it, a proptest's
//! regressions among them, is where it was.
//!
//! One file's tests: `cargo test -p calmsynth-testing --test suite effects::`.

#[path = "about.rs"]
mod about;
#[path = "additive.rs"]
mod additive;
#[path = "airwindows.rs"]
mod airwindows;
#[path = "allocation.rs"]
mod allocation;
#[path = "autotune.rs"]
mod autotune;
#[path = "clipboard.rs"]
mod clipboard;
#[path = "code.rs"]
mod code;
#[path = "convolver.rs"]
mod convolver;
#[path = "document.rs"]
mod document;
#[path = "dx7.rs"]
mod dx7;
#[path = "edits.rs"]
mod edits;
#[path = "effects.rs"]
mod effects;
#[path = "envelope.rs"]
mod envelope;
#[path = "filter.rs"]
mod filter;
#[path = "filter_table.rs"]
mod filter_table;
#[path = "flows.rs"]
mod flows;
#[path = "fm.rs"]
mod fm;
#[path = "foley.rs"]
mod foley;
#[path = "forgetting.rs"]
mod forgetting;
#[path = "gestures.rs"]
mod gestures;
#[path = "glide.rs"]
mod glide;
#[path = "glitch.rs"]
mod glitch;
#[path = "grafting.rs"]
mod grafting;
#[path = "granular.rs"]
mod granular;
#[path = "groups.rs"]
mod groups;
#[path = "halves.rs"]
mod halves;
#[path = "hologram.rs"]
mod hologram;
#[path = "host_input.rs"]
mod host_input;
#[path = "instrument.rs"]
mod instrument;
#[path = "kinds.rs"]
mod kinds;
#[path = "kit.rs"]
mod kit;
#[path = "latency.rs"]
mod latency;
#[path = "logic.rs"]
mod logic;
#[path = "metamodules.rs"]
mod metamodules;
#[path = "midi.rs"]
mod midi;
#[path = "minimixer.rs"]
mod minimixer;
#[path = "modulators.rs"]
mod modulators;
#[path = "mono.rs"]
mod mono;
#[path = "mseg.rs"]
mod mseg;
#[path = "noise.rs"]
mod noise;
#[path = "notes.rs"]
mod notes;
#[path = "objects.rs"]
mod objects;
#[path = "piano.rs"]
mod piano;
#[path = "pitch_detector.rs"]
mod pitch_detector;
#[path = "probe.rs"]
mod probe;
#[path = "programs.rs"]
mod programs;
#[path = "randomize.rs"]
mod randomize;
#[path = "rendering.rs"]
mod rendering;
#[path = "rests.rs"]
mod rests;
#[path = "safety.rs"]
mod safety;
#[path = "sampler.rs"]
mod sampler;
#[path = "saving.rs"]
mod saving;
#[path = "scheduler.rs"]
mod scheduler;
#[path = "sequencers.rs"]
mod sequencers;
#[path = "settings.rs"]
mod settings;
#[path = "shaper_table.rs"]
mod shaper_table;
#[path = "shards.rs"]
mod shards;
#[path = "signals.rs"]
mod signals;
#[path = "silence.rs"]
mod silence;
#[path = "snippets.rs"]
mod snippets;
#[path = "sound_script.rs"]
mod sound_script;
#[path = "specials.rs"]
mod specials;
#[path = "spectral.rs"]
mod spectral;
#[path = "spectral_match.rs"]
mod spectral_match;
#[path = "splitter.rs"]
mod splitter;
#[path = "stack_chain.rs"]
mod stack_chain;
#[path = "stacked.rs"]
mod stacked;
#[path = "standing.rs"]
mod standing;
#[path = "steady.rs"]
mod steady;
#[path = "stereo.rs"]
mod stereo;
#[path = "superfilter.rs"]
mod superfilter;
#[path = "supertap.rs"]
mod supertap;
#[path = "surge.rs"]
mod surge;
#[path = "surge_effects.rs"]
mod surge_effects;
#[path = "surge_effects_chow.rs"]
mod surge_effects_chow;
#[path = "surge_effects_filters.rs"]
mod surge_effects_filters;
#[path = "surge_effects_vocoder.rs"]
mod surge_effects_vocoder;
#[path = "surge_eq_tone.rs"]
mod surge_eq_tone;
#[path = "surge_modulation.rs"]
mod surge_modulation;
#[path = "surge_reverbs.rs"]
mod surge_reverbs;
#[path = "table_import.rs"]
mod table_import;
#[path = "table_readings.rs"]
mod table_readings;
#[path = "tables.rs"]
mod tables;
#[path = "tape.rs"]
mod tape;
#[path = "taps.rs"]
mod taps;
#[path = "tempo.rs"]
mod tempo;
#[path = "tidy.rs"]
mod tidy;
#[path = "triggers.rs"]
mod triggers;
#[path = "tuned.rs"]
mod tuned;
#[path = "unsound.rs"]
mod unsound;
#[path = "voices.rs"]
mod voices;
#[path = "wavetable.rs"]
mod wavetable;
#[path = "wind.rs"]
mod wind;
#[path = "zones.rs"]
mod zones;
