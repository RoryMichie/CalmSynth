//! How long a block takes, where every signal is at audio rate.
//!
//! cargo bench -p calmsynth-render
//!
//! The patch is played with every one of its 32 voices sounding. A voice is three oscillators
//! at once, twice, and three times the note's frequency, shaped together by one envelope, and
//! four modulators, each a slow oscillator reaching an oscillator's phase through a gain. It is
//! measured three ways: with the modulators per voice, with the modulators global, and with the
//! modulators per voice and each voice's first oscillator also modulating itself, which puts it
//! on a cycle and so runs it and its gain one sample at a time.
//!
//! The engine runs at the rate a host's oversampling would give it, 48 kHz times the factor.
//! Bringing the output back down is the host's work and is not in these figures.
//!
//! What matters for a plugin is the worst block, not the usual one, so the worst is reported
//! beside the median. On a desktop the worst is mostly the operating system taking the thread
//! away; it is the floor under the worst that the engine answers for.

use std::hint::black_box;
use std::time::{Duration, Instant};

use calmsynth_engine::modules::{Envelope, Gain, Multiply, Retrigger, Sine};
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
    let envelope = patch.add(Envelope {
        attack: 0.01,
        decay: 0.2,
        sustain: 0.7,
        release: 0.3,
        retrigger: Retrigger::EveryNote,
    });
    let shaped = patch.add(Multiply);
    let level = patch.add(Gain { amount: 0.01 });
    patch.connect(envelope.port(0), shaped.port(1)).unwrap();
    patch.connect(shaped.port(0), level.port(0)).unwrap();
    patch
        .connect(level.port(0), patch.output().port(0))
        .unwrap();
    let oscillators: Vec<_> = (1..=OSCILLATORS)
        .map(|ratio| {
            let oscillator = patch.add(Sine::ratio(ratio as f64));
            patch.connect(oscillator.port(0), shaped.port(0)).unwrap();
            oscillator
        })
        .collect();
    for modulator in 0..MODULATORS {
        let source = patch.add(Sine::hertz(0.5 + modulator as f64));
        let depth = patch.add(Gain { amount: 0.02 });
        patch.set_voicing(source, modulators).unwrap();
        patch.set_voicing(depth, modulators).unwrap();
        patch.connect(source.port(0), depth.port(0)).unwrap();
        let target = oscillators[modulator % OSCILLATORS];
        patch.connect(depth.port(0), target.port(0)).unwrap();
    }
    if with_cycle {
        let feedback = patch.add(Gain { amount: 0.15 });
        patch.set_voicing(feedback, Voicing::PerVoice).unwrap();
        patch
            .connect(oscillators[0].port(0), feedback.port(0))
            .unwrap();
        let closing = patch
            .connect(feedback.port(0), oscillators[0].port(0))
            .unwrap();
        assert!(closing.delayed);
    }
    patch
}

fn measure(name: &str, patch: &Document, factor: usize) {
    let config = EngineConfig {
        sample_rate: HOST_RATE * factor as f64,
    };
    let mut engine = Engine::new();
    engine.install(Planner::new(config).plan(patch));
    let mut block = vec![0.0f32; HOST_BLOCK * factor];
    let chord: Vec<Event> = (0..VOICES as u8)
        .map(|voice| Event {
            at: 0,
            played: Played::Pressed {
                key: 36 + voice,
                velocity: 0.8,
            },
        })
        .collect();

    engine.process(&chord, &mut block);
    assert_eq!(engine.sounding(), VOICES);
    for _ in 0..BLOCKS / 4 {
        engine.process(&[], black_box(&mut block));
    }
    let mut times: Vec<Duration> = (0..BLOCKS)
        .map(|_| {
            let start = Instant::now();
            engine.process(&[], black_box(&mut block));
            start.elapsed()
        })
        .collect();
    black_box(&block);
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
