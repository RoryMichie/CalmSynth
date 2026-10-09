//! How long a block takes, where every signal is at audio rate.
//!
//! cargo bench -p calmsynth-render
//!
//! The patch is played with every one of its 32 voices sounding. A voice is three oscillators
//! at once, twice, and three times the note's frequency, into the gain that ends the voice,
//! which an envelope modifies, and four modulators, each a slow oscillator connected to an
//! oscillator's phase. It is measured three ways: with the modulators per voice, with the
//! modulators global, and with the modulators per voice and each voice's first oscillator also
//! modulating itself, which puts it on a cycle and so runs it one sample at a time.
//!
//! The engine runs at the rate a host's oversampling would give it, 48 kHz times the factor.
//! Bringing the output back down is the host's work and is not in these figures.
//!
//! What matters for a plugin is the worst block, not the usual one, so the worst is reported
//! beside the median. On a desktop the worst is mostly the operating system taking the thread
//! away; it is the floor under the worst that the engine answers for.

use std::hint::black_box;
use std::time::{Duration, Instant};

use calmsynth_engine::modules::{Envelope, EnvelopeCurves, EnvelopeMode, Oscillator, Retrigger, SummedVoices};
use calmsynth_engine::{Document, Engine, EngineConfig, Event, Planner, Played, Voicing};

const HOST_RATE: f64 = 48_000.0;
const HOST_BLOCK: usize = 64;
const VOICES: usize = 32;
const OSCILLATORS: usize = 3;
const MODULATORS: usize = 4;
const BLOCKS: usize = 4000;

fn patch(modulators: Voicing, with_cycle: bool) -> Document {
    let mut patch = Document::new();
    patch.set_voices(VOICES).unwrap();
    let output = patch.output();
    let envelope = patch.add(Envelope {
        attack: 0.01,
        decay: 0.2,
        sustain: 0.7,
        release: 0.3,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let end_of_voice = patch.add(SummedVoices { amplitude: 0.01 });
    let modified = end_of_voice.port(SummedVoices::AMPLITUDE);
    patch.connect(envelope.port(0), modified).unwrap();
    patch.connect(end_of_voice.port(0), output.port(0)).unwrap();
    let oscillators: Vec<_> = (1..=OSCILLATORS)
        .map(|ratio| {
            let oscillator = patch.add(Oscillator::ratio(ratio as f64));
            let heard = end_of_voice.port(SummedVoices::AUDIO);
            patch.connect(oscillator.port(0), heard).unwrap();
            oscillator
        })
        .collect();
    for modulator in 0..MODULATORS {
        let source = patch.add(Oscillator::hertz(0.5 + modulator as f64));
        patch.set_voicing(source, modulators).unwrap();
        let target = oscillators[modulator % OSCILLATORS].port(Oscillator::PHASE);
        patch.modulate(source.port(0), target, -0.02, 0.02).unwrap();
    }
    if with_cycle {
        let own_phase = oscillators[0].port(Oscillator::PHASE);
        let closing = patch
            .modulate(oscillators[0].port(0), own_phase, -0.15, 0.15)
            .unwrap();
        assert!(closing.to.delayed);
    }
    patch
}

fn measure(name: &str, patch: &Document, factor: usize) {
    let config = EngineConfig {
        sample_rate: HOST_RATE * factor as f64,
    };
    let mut engine = Engine::new();
    engine.install(Planner::new(config).plan(patch));
    let mut left = vec![0.0f32; HOST_BLOCK * factor];
    let mut right = left.clone();
    let chord: Vec<Event> = (0..VOICES as u8)
        .map(|voice| Event {
            at: 0,
            played: Played::Pressed {
                key: 36 + voice,
                velocity: 0.8,
            },
        })
        .collect();

    engine.process(&chord, &mut left, &mut right);
    assert_eq!(engine.sounding(), VOICES);
    for _ in 0..BLOCKS / 4 {
        engine.process(&[], black_box(&mut left), black_box(&mut right));
    }
    let mut times: Vec<Duration> = (0..BLOCKS)
        .map(|_| {
            let start = Instant::now();
            engine.process(&[], black_box(&mut left), black_box(&mut right));
            start.elapsed()
        })
        .collect();
    black_box((&left, &right));
    times.sort_unstable();

    let real = Duration::from_secs_f64(HOST_BLOCK as f64 / HOST_RATE);
    let share = |time: Duration| 100.0 * time.as_secs_f64() / real.as_secs_f64();
    println!(
        "{name}, factor {factor}: median {:.1} percent of the block's real time, 99th \
         percentile {:.1}, worst {:.1}",
        share(times[BLOCKS / 2]),
        share(times[BLOCKS * 99 / 100]),
        share(times[BLOCKS - 1]),
    );
}

fn main() {
    println!(
        "Blocks of {HOST_BLOCK} samples at {HOST_RATE} Hz. {VOICES} voices sounding, each of \
         {OSCILLATORS} oscillators, {MODULATORS} modulators, and an envelope. Every signal at \
         audio rate. One thread."
    );
    for factor in [1, 2, 4, 8] {
        measure(
            "Modulators per voice",
            &patch(Voicing::PerVoice, false),
            factor,
        );
    }
    for factor in [1, 2, 4, 8] {
        measure("Modulators global", &patch(Voicing::Global, false), factor);
    }
    for factor in [1, 2, 4, 8] {
        measure(
            "Modulators per voice, and a cycle in every voice",
            &patch(Voicing::PerVoice, true),
            factor,
        );
    }
}
