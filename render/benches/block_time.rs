//! How long a block takes, where every signal is at audio rate.
//!
//! cargo bench -p calmsynth-render
//!
//! The patch stands in for 32 voices, since the engine has no voices yet. Each voice is three
//! oscillators and four modulators, every modulator an oscillator of its own running at audio
//! rate and reaching an oscillator's phase through a gain. The second patch is the same with
//! each voice's first oscillator also modulating itself, which puts it on a cycle and so runs it
//! and its gain one sample at a time.
//!
//! The engine runs at the rate a host's oversampling would give it, 48 kHz times the factor.
//! Bringing the output back down is the host's work and is not in these figures.
//!
//! What matters for a plugin is the worst block, not the usual one, so the worst is reported
//! beside the median. On a desktop the worst is mostly the operating system taking the thread
//! away; it is the floor under the worst that the engine answers for.

use std::hint::black_box;
use std::time::{Duration, Instant};

use calmsynth_engine::modules::{Gain, Sine};
use calmsynth_engine::{Document, Engine, EngineConfig, Planner};

const HOST_RATE: f64 = 48_000.0;
const HOST_BLOCK: usize = 64;
const VOICES: usize = 32;
const OSCILLATORS: usize = 3;
const MODULATORS: usize = 4;
const BLOCKS: usize = 4000;

fn patch(with_cycles: bool) -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    for voice in 0..VOICES {
        let level = patch.add(Gain { amount: 0.01 });
        patch.connect(level.port(0), output.port(0)).unwrap();
        let oscillators: Vec<_> = (0..OSCILLATORS)
            .map(|oscillator| {
                let frequency = 110.0 * (1.0 + voice as f64 / 12.0) * (1.0 + oscillator as f64);
                let oscillator = patch.add(Sine { frequency });
                patch.connect(oscillator.port(0), level.port(0)).unwrap();
                oscillator
            })
            .collect();
        for modulator in 0..MODULATORS {
            let frequency = 0.5 + modulator as f64 + voice as f64 / 10.0;
            let source = patch.add(Sine { frequency });
            let depth = patch.add(Gain { amount: 0.02 });
            patch.connect(source.port(0), depth.port(0)).unwrap();
            let target = oscillators[modulator % OSCILLATORS];
            patch.connect(depth.port(0), target.port(0)).unwrap();
        }
        if with_cycles {
            let feedback = patch.add(Gain { amount: 0.15 });
            patch
                .connect(oscillators[0].port(0), feedback.port(0))
                .unwrap();
            let closing = patch
                .connect(feedback.port(0), oscillators[0].port(0))
                .unwrap();
            assert!(closing.delayed);
        }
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

    for _ in 0..BLOCKS / 4 {
        engine.process(black_box(&mut block));
    }
    let mut times: Vec<Duration> = (0..BLOCKS)
        .map(|_| {
            let start = Instant::now();
            engine.process(black_box(&mut block));
            start.elapsed()
        })
        .collect();
    black_box(&block);
    times.sort_unstable();

    let real = Duration::from_secs_f64(HOST_BLOCK as f64 / HOST_RATE);
    let modules = patch.modules().count();
    let report = |what: &str, time: Duration| {
        println!(
            "  {what}: {:.0} microseconds, {:.1} percent of the block's real time",
            time.as_secs_f64() * 1e6,
            100.0 * time.as_secs_f64() / real.as_secs_f64(),
        );
    };
    println!("{name}, {modules} modules, oversampling factor {factor}:");
    report("median", times[BLOCKS / 2]);
    report("99th percentile", times[BLOCKS * 99 / 100]);
    report("worst", times[BLOCKS - 1]);
    println!(
        "  {:.2} nanoseconds for one module to make one sample, at the median",
        times[BLOCKS / 2].as_secs_f64() * 1e9 / (modules * HOST_BLOCK * factor) as f64,
    );
}

fn main() {
    println!(
        "Blocks of {HOST_BLOCK} samples at {HOST_RATE} Hz, {VOICES} voices of {OSCILLATORS} \
         oscillators and {MODULATORS} modulators, every signal at audio rate."
    );
    for factor in [1, 2, 4, 8] {
        measure("Without cycles", &patch(false), factor);
    }
    for factor in [1, 2, 4, 8] {
        measure("With a cycle in every voice", &patch(true), factor);
    }
}
