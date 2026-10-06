//! Patches made to find the engine's limits, each measured and each saved.
//!
//! cargo bench -p calmsynth-render --bench stress
//!
//! Each patch leans on one thing the engine does: the most voices of the widest unison with
//! every wave rebuilt, a whole voice on a cycle, filters moved at audio rate and on cycles of
//! their own, modulation chained deep, a thousand modules, filters ringing down into numbers too
//! small to be normal, every input pushed far past its range, sound fed back on itself until it
//! runs away, and a patch made large by its tables. Each is written to patches/stress as a
//! .calmsynth file, which the controller opens with Ctrl+O, so that it can be played in a host.
//!
//! Blocks are of 64 samples at 48 kHz, on one thread, with numbers too small to be normal
//! flushed to nothing as the plugin flushes them, except where said. For each patch it prints
//! how long planning it took, the size of its file and how long that took to save and load, the
//! median, 99th percentile, and worst block as a share of the block's real time, and whether
//! the output stayed finite, with its peak.

use std::hint::black_box;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use calmsynth_dsp::spectral::SpectralWarp;
use calmsynth_dsp::warp::PhaseWarp;
use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::kinds::default_table;
use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Filter, FrameInterpolation, Gain, Ladder, LadderResponse, Lorenz, Modulation, Oscillator,
    Pan, Response, Retrigger, SampleAndHold, Shape, SummedVoices, WavetableOscillator,
};
use calmsynth_engine::{
    Document, Engine, EngineConfig, Event, ModuleId, Planner, Played, Voicing,
};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;
const WARM_UP: usize = 300;
const MEASURED: usize = 1500;

/// How a patch is played while it is measured.
#[derive(Clone, Copy)]
enum Play {
    /// Every voice pressed at once and held.
    Chord,
    /// A new key every block, so that every block takes a voice from a note still sounding.
    Storm,
    /// One short note, released after half a second, all of the given seconds measured.
    Blip { seconds: f64 },
}

/// Numbers too small to be normal taken as nothing while it lives, as the plugin's audio thread
/// has them.
struct FlushDenormals(u32);

impl FlushDenormals {
    #[allow(deprecated)]
    fn new() -> Self {
        // SAFETY: reads and sets the SSE control register only; bits 15 and 6 are flush to zero
        // and denormals are zero.
        let before = unsafe { std::arch::x86_64::_mm_getcsr() };
        unsafe { std::arch::x86_64::_mm_setcsr(before | 0x8040) };
        Self(before)
    }
}

impl Drop for FlushDenormals {
    #[allow(deprecated)]
    fn drop(&mut self) {
        // SAFETY: puts back what `new` read.
        unsafe { std::arch::x86_64::_mm_setcsr(self.0) };
    }
}

/// The voice every patch here ends with: its sound into the summed voices, turned down by
/// `gain` and shaped by an envelope. Returns the summed voices.
fn voice(patch: &mut Document, voices: usize, gain: f32, release: f64) -> ModuleId {
    patch.set_voices(voices).unwrap();
    let output = patch.output();
    let envelope = patch.add(Envelope {
        attack: 0.005,
        decay: 0.2,
        sustain: 0.8,
        release,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let sum = patch.add(SummedVoices { amplitude: gain });
    patch.connect(envelope.port(0), sum.port(SummedVoices::AMPLITUDE)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    sum
}

/// An LFO for each voice, at `hertz`.
fn lfo(patch: &mut Document, hertz: f64, shape: Shape) -> ModuleId {
    let lfo = patch.add(Oscillator::hertz(hertz).shaped(shape));
    patch.set_voicing(lfo, Voicing::PerVoice).unwrap();
    lfo
}

/// 64 voices of three wavetable oscillators of 16 copies each, every one with a phase warp and
/// a spectral warp, and the frame, both warps, and the detune of each swept by LFOs of its
/// voice, so that every oscillator builds a new wave as often as it may.
fn unison_wall() -> Document {
    wall(FrameInterpolation::Crossfade, None)
}

/// The unison wall read from the table's mipmaps by the audio-rate crossfade, each frame moved
/// by a sine at about 200 Hz, so that every sample of every copy reads two frames.
fn audio_rate_wall() -> Document {
    wall(FrameInterpolation::AudioRateCrossfade, Some(200.0))
}

/// The unison wall, its frames between as `interpolation` says, moved by a sine at
/// `frame_hertz` and a little more for each oscillator where it is given, and otherwise by a
/// slow triangle.
fn wall(interpolation: FrameInterpolation, frame_hertz: Option<f64>) -> Document {
    let mut patch = Document::new();
    let sum = voice(&mut patch, 64, 0.004, 0.3);
    for (n, ratio) in [1.0, 2.0, 0.5].into_iter().enumerate() {
        let oscillator = patch.add(WavetableOscillator {
            table_name: "sine to square".into(),
            unison: 16,
            detune: 0.3,
            spread: 1.0,
            blend: 0.6,
            random_phase: 1.0,
            warp: PhaseWarp::Sync,
            warp_amount: 0.6,
            spectral: SpectralWarp::HarmonicStretch,
            spectral_amount: 0.5,
            interpolation,
            ..WavetableOscillator::ratio(default_table(), ratio)
        });
        patch.connect(oscillator.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
        let sweeps = [
            (WavetableOscillator::FRAME, 0.0, 1.0),
            (WavetableOscillator::WARP, -0.3, 0.3),
            (WavetableOscillator::SPECTRAL, -0.3, 0.3),
            (WavetableOscillator::DETUNE, -0.2, 0.2),
        ];
        for (k, (port, minimum, maximum)) in sweeps.into_iter().enumerate() {
            let sweep = match frame_hertz {
                Some(hertz) if port == WavetableOscillator::FRAME => {
                    lfo(&mut patch, hertz + 37.0 * n as f64, Shape::Sine)
                }
                _ => lfo(&mut patch, 3.0 + (4 * n + k) as f64 * 0.7, Shape::Triangle),
            };
            patch
                .modulate(sweep.port(0), oscillator.port(port), minimum, maximum)
                .unwrap();
        }
    }
    patch
}

/// 64 voices of six sine operators in a ring, each modulating the next one's phase and the
/// last the first's, so that the whole voice is one cycle and runs a sample at a time.
fn fm_ring() -> Document {
    let mut patch = Document::new();
    let sum = voice(&mut patch, 64, 0.01, 0.3);
    let operators: Vec<_> = [1.0, 2.0, 3.0, 5.0, 7.0, 11.0]
        .into_iter()
        .map(|ratio| patch.add(Oscillator::ratio(ratio)))
        .collect();
    for (n, &operator) in operators.iter().enumerate() {
        let next = operators[(n + 1) % operators.len()];
        patch
            .modulate(operator.port(0), next.port(Oscillator::PHASE), -0.2, 0.2)
            .unwrap();
        patch.connect(operator.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    }
    patch
}

/// 64 voices of a saw through four resonant ladders in a row, each ladder's cutoff swept at
/// audio rate by an oscillator following the note and moved again by the ladder's own output,
/// which puts every ladder on a cycle of its own.
fn ladder_stack() -> Document {
    let mut patch = Document::new();
    let sum = voice(&mut patch, 64, 0.01, 0.3);
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let mut sound = saw.port(0);
    for n in 0..4 {
        let ladder = patch.add(Ladder {
            q: 20.0,
            // Four times over, in dB.
            drive: 12.0412,
            ..Ladder::low_pass(800.0 + 400.0 * n as f32)
        });
        patch.connect(sound, ladder.port(Ladder::AUDIO)).unwrap();
        let sweep = patch.add(Oscillator::ratio(1.5 + n as f64 * 0.25));
        patch
            .modulate(sweep.port(0), ladder.port(Ladder::CUTOFF), -600.0, 2000.0)
            .unwrap();
        patch
            .modulate(ladder.port(0), ladder.port(Ladder::CUTOFF), -500.0, 500.0)
            .unwrap();
        sound = ladder.port(0);
    }
    patch.connect(sound, sum.port(SummedVoices::AUDIO)).unwrap();
    patch
}

/// 64 voices of one sine whose pitch is moved by an LFO, whose rate is moved by another, 32
/// deep; the depth of every modulation in the chain is itself moved by a Lorenz attractor of
/// the voice's own.
fn modulation_tower() -> Document {
    let mut patch = Document::new();
    let sum = voice(&mut patch, 64, 0.01, 0.3);
    let carrier = patch.add(Oscillator::ratio(1.0));
    patch.connect(carrier.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    let chaos = patch.add(Lorenz { speed: 2.0 });
    patch.set_voicing(chaos, Voicing::PerVoice).unwrap();
    let mut target = carrier.port(Oscillator::PITCH);
    let mut reach = 2.0;
    for n in 0..32 {
        let modulator = lfo(&mut patch, 0.2 + n as f64 * 0.37, Shape::Sine);
        let made = patch.modulate(modulator.port(0), target, -reach, reach).unwrap();
        patch
            .modulate(
                chaos.port(n % 3),
                made.modulation.port(Modulation::MAXIMUM),
                0.0,
                reach,
            )
            .unwrap();
        target = modulator.port(Oscillator::FREQUENCY);
        reach = 0.5;
    }
    patch
}

/// Sixteen voices of eight oscillators, each through a chain of 60 gains and 60 pans before the
/// summed voices: over a thousand modules, most doing next to nothing, which is the cost of a
/// module and not of its arithmetic, and of planning a large patch.
fn sprawl() -> Document {
    let mut patch = Document::new();
    let sum = voice(&mut patch, 16, 0.05, 0.3);
    for n in 0..8 {
        let oscillator = patch.add(Oscillator::ratio(1.0 + n as f64).shaped(Shape::Saw));
        let mut sound = oscillator.port(0);
        for _ in 0..60 {
            let gain = patch.add(Gain { amplitude: 1.0 });
            patch.connect(sound, gain.port(Gain::AUDIO)).unwrap();
            let pan = patch.add(Pan { pan: 0.0 });
            patch.connect(gain.port(0), pan.port(Pan::AUDIO)).unwrap();
            sound = pan.port(0);
        }
        patch.connect(sound, sum.port(SummedVoices::AUDIO)).unwrap();
    }
    patch
}

/// One short note into 24 resonant state-variable filters and 8 ladders, all after the summed
/// voices and so for the whole patch, with cutoffs from 20 Hz to 2 kHz, left to ring down: they
/// pass through numbers too small to be normal for a long time after the note, the lowest
/// longest, which is slow on the processor unless they are flushed.
fn denormal_tail() -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    patch.set_voices(1).unwrap();
    let envelope = patch.add(Envelope {
        attack: 0.001,
        decay: 0.01,
        sustain: 0.0,
        release: 0.01,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    patch.connect(envelope.port(0), sum.port(SummedVoices::AMPLITUDE)).unwrap();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    patch.connect(saw.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    let mix = patch.add(Gain { amplitude: 0.03 });
    patch.connect(mix.port(0), output.port(0)).unwrap();
    for n in 0..32 {
        let cutoff = 20.0 * 100f32.powf(n as f32 / 31.0);
        let filter = if n % 4 == 3 {
            patch.add(Ladder {
                q: 3.0,
                ..Ladder::low_pass(cutoff)
            })
        } else {
            patch.add(Filter {
                response: Response::BandPass,
                q: 25.0,
                ..Filter::low_pass(cutoff)
            })
        };
        patch.connect(sum.port(0), filter.port(0)).unwrap();
        patch.connect(filter.port(0), mix.port(Gain::AUDIO)).unwrap();
    }
    patch
}

/// 64 voices in which every input is swept at audio rate far past where it may go: pitches 600
/// semitones either way, frames, warps, blends, and spreads from -5 to 5, detune by 100
/// semitones, cutoffs by a million hertz, Q from -100 to 1000, drive from -100 to 100 dB, a Lorenz
/// attractor's speed by a million, and a sample and hold at a megahertz. It must stay finite.
fn extreme_values() -> Document {
    let mut patch = Document::new();
    let sum = voice(&mut patch, 64, 0.005, 0.3);
    let driver = |patch: &mut Document, hertz: f64| {
        patch.add(Oscillator::ratio(hertz / 440.0).shaped(Shape::Square))
    };
    let wild = |patch: &mut Document, target: calmsynth_engine::End, low: f32, high: f32, n: f64| {
        let source = driver(patch, 97.0 + 131.0 * n);
        patch.modulate(source.port(0), target, low, high).unwrap();
    };

    let va = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    wild(&mut patch, va.port(Oscillator::PITCH), -600.0, 600.0, 1.0);
    wild(&mut patch, va.port(Oscillator::PHASE), -1e6, 1e6, 2.0);

    let table = patch.add(WavetableOscillator {
        table_name: "sine to square".into(),
        unison: 16,
        warp: PhaseWarp::Formant,
        spectral: SpectralWarp::InharmonicStretch,
        ..WavetableOscillator::ratio(default_table(), 1.0)
    });
    for (n, port) in [
        WavetableOscillator::FRAME,
        WavetableOscillator::WARP,
        WavetableOscillator::SPECTRAL,
        WavetableOscillator::BLEND,
        WavetableOscillator::SPREAD,
    ]
    .into_iter()
    .enumerate()
    {
        wild(&mut patch, table.port(port), -5.0, 5.0, 3.0 + n as f64);
    }
    wild(&mut patch, table.port(WavetableOscillator::DETUNE), -100.0, 100.0, 9.0);
    wild(&mut patch, table.port(WavetableOscillator::PITCH), -600.0, 600.0, 10.0);

    let filter = patch.add(Filter {
        response: Response::Peak,
        ..Filter::low_pass(1000.0)
    });
    patch.connect(va.port(0), filter.port(Filter::AUDIO)).unwrap();
    patch.connect(table.port(0), filter.port(Filter::AUDIO)).unwrap();
    wild(&mut patch, filter.port(Filter::CUTOFF), -1e6, 1e6, 11.0);
    wild(&mut patch, filter.port(Filter::Q), -100.0, 1000.0, 12.0);

    let ladder = patch.add(Ladder {
        response: LadderResponse::BandPass,
        ..Ladder::low_pass(1000.0)
    });
    patch.connect(filter.port(0), ladder.port(Ladder::AUDIO)).unwrap();
    wild(&mut patch, ladder.port(Ladder::CUTOFF), -1e6, 1e6, 13.0);
    wild(&mut patch, ladder.port(Ladder::Q), -100.0, 1000.0, 14.0);
    wild(&mut patch, ladder.port(Ladder::DRIVE), -100.0, 100.0, 15.0);

    let chaos = patch.add(Lorenz { speed: 1.0 });
    patch.set_voicing(chaos, Voicing::PerVoice).unwrap();
    wild(&mut patch, chaos.port(Lorenz::SPEED), -1e6, 1e6, 16.0);
    patch
        .modulate(chaos.port(Lorenz::X), va.port(Oscillator::FREQUENCY), -1e6, 1e6)
        .unwrap();

    let hold = patch.add(SampleAndHold::hertz(1e6));
    patch.set_voicing(hold, Voicing::PerVoice).unwrap();
    patch.connect(ladder.port(0), hold.port(SampleAndHold::AUDIO)).unwrap();
    patch.connect(hold.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch
}

/// Eight voices of a saw into a gain of 2 whose output comes back into its own input, so that
/// the sound doubles every sample until it is no number at all; after the summed voices, a
/// filter for the whole patch. The note is let go and the voices end: whether the filter is
/// still giving out what is no number, long after, is what this looks for.
fn runaway_feedback() -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    patch.set_voices(8).unwrap();
    let envelope = patch.add(Envelope {
        attack: 0.001,
        decay: 0.05,
        sustain: 0.5,
        release: 0.05,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let sum = patch.add(SummedVoices { amplitude: 0.1 });
    patch.connect(envelope.port(0), sum.port(SummedVoices::AMPLITUDE)).unwrap();
    let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let gain = patch.add(Gain { amplitude: 2.0 });
    patch.connect(saw.port(0), gain.port(Gain::AUDIO)).unwrap();
    let closing = patch.connect(gain.port(0), gain.port(Gain::AUDIO)).unwrap();
    assert!(closing.delayed);
    patch.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    let filter = patch.add(Filter::low_pass(2000.0));
    patch.connect(sum.port(0), filter.port(Filter::AUDIO)).unwrap();
    patch.connect(filter.port(0), output.port(0)).unwrap();
    patch
}

/// Four wavetable oscillators, each with a table of its own of 256 frames and every harmonic,
/// which is what deflate can do least with: a patch whose file is large, for the host to keep
/// in its project and the plugin to load.
fn bloat() -> Document {
    let mut patch = Document::new();
    let sum = voice(&mut patch, 16, 0.01, 0.3);
    for n in 0..4u32 {
        let frames = 256;
        let table = Wavetable::from_harmonics(frames, |frame, harmonic| {
            // A hash of where it is, so that no two bins nor tables are alike.
            let mut x = (frame as u32).wrapping_mul(0x9E37_79B9)
                ^ (harmonic as u32).wrapping_mul(0x85EB_CA6B)
                ^ n.wrapping_mul(0xC2B2_AE35);
            x ^= x >> 15;
            x = x.wrapping_mul(0x2C1B_3C6D);
            x ^= x >> 12;
            (x as f32 / u32::MAX as f32) / harmonic as f32
        });
        let oscillator = patch.add(WavetableOscillator {
            table_name: format!("hash {n}"),
            unison: 8,
            ..WavetableOscillator::ratio(Arc::new(table), 1.0 + n as f64)
        });
        patch.connect(oscillator.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
        let sweep = lfo(&mut patch, 0.3 + n as f64 * 0.1, Shape::Triangle);
        patch
            .modulate(sweep.port(0), oscillator.port(WavetableOscillator::FRAME), 0.0, 1.0)
            .unwrap();
    }
    patch
}

struct Measured {
    median: f64,
    p99: f64,
    worst: f64,
    peak: f32,
    not_finite: usize,
    first_not_finite: Option<f64>,
    not_finite_in_last_second: usize,
}

fn share(time: Duration) -> f64 {
    100.0 * time.as_secs_f64() / (BLOCK as f64 / RATE)
}

fn press(key: u8) -> Event {
    Event {
        at: 0,
        played: Played::Pressed { key, velocity: 0.8 },
    }
}

fn release(key: u8) -> Event {
    Event {
        at: 0,
        played: Played::Released { key },
    }
}

fn measure(patch: &Document, play: Play, flush: bool) -> Measured {
    let _flushed = flush.then(FlushDenormals::new);
    let mut engine = Engine::new();
    engine.install(Planner::new(EngineConfig { sample_rate: RATE }).plan(patch));
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let voices = patch.voices();

    let (warm_up, measured) = match play {
        Play::Chord | Play::Storm => (WARM_UP, MEASURED),
        Play::Blip { seconds } => (0, (seconds * RATE) as usize / BLOCK),
    };
    let mut times = Vec::with_capacity(measured);
    let (mut peak, mut not_finite, mut first_not_finite) = (0.0f32, 0, None);
    let mut not_finite_in_last_second = 0;
    let last_second = measured.saturating_sub(RATE as usize / BLOCK);
    let mut events = Vec::new();
    let mut storm_key = 0u8;
    for block in 0..warm_up + measured {
        events.clear();
        match play {
            Play::Chord if block == 0 => {
                events.extend((0..voices as u8).map(|n| press(24 + n)));
            }
            Play::Storm => {
                events.push(press(24 + storm_key));
                if block >= voices {
                    events.push(release(24 + (storm_key + 84 - voices as u8 % 84) % 84));
                }
                storm_key = (storm_key + 1) % 84;
            }
            Play::Blip { .. } if block == 0 => events.push(press(45)),
            Play::Blip { .. } if block == (0.5 * RATE) as usize / BLOCK => {
                events.push(release(45))
            }
            _ => {}
        }
        let start = Instant::now();
        engine.process(&events, black_box(&mut left), black_box(&mut right));
        let took = start.elapsed();
        if block < warm_up {
            continue;
        }
        times.push(took);
        let measured_block = block - warm_up;
        for &sample in left.iter().chain(&right) {
            if sample.is_finite() {
                peak = peak.max(sample.abs());
            } else {
                not_finite += 1;
                first_not_finite.get_or_insert(block as f64 * BLOCK as f64 / RATE);
                if measured_block >= last_second {
                    not_finite_in_last_second += 1;
                }
            }
        }
    }
    times.sort_unstable();
    let n = times.len();
    Measured {
        median: share(times[n / 2]),
        p99: share(times[n * 99 / 100]),
        worst: share(times[n - 1]),
        peak,
        not_finite,
        first_not_finite,
        not_finite_in_last_second,
    }
}

fn modules_and_connections(patch: &Document) -> (usize, usize) {
    (patch.modules().count(), patch.connections().count())
}

fn report(name: &str, patch: &Document, plays: &[(&str, Play, bool)], folder: &PathBuf) {
    // Given words after `--`, only the patches whose names hold them.
    let wanted: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    if !wanted.is_empty() && !wanted.iter().any(|w| name.contains(w.as_str())) {
        return;
    }
    let (modules, connections) = modules_and_connections(patch);
    let start = Instant::now();
    let handover = Planner::new(EngineConfig { sample_rate: RATE }).plan(patch);
    let planned = start.elapsed();
    drop(handover);

    let start = Instant::now();
    let text = calmsynth_patchfile::to_text(&calmsynth_patchfile::save(patch, Some(name)));
    let saved = start.elapsed();
    let start = Instant::now();
    let loaded = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text).unwrap()).unwrap();
    let loaded_in = start.elapsed();
    assert_eq!(modules_and_connections(&loaded), (modules, connections));
    std::fs::write(folder.join(format!("{name}.calmsynth")), &text).unwrap();

    println!();
    println!("{name}: {modules} modules, {connections} connections, {} voices.", patch.voices());
    println!(
        "Planned in {:.2} ms. File {:.1} KB, saved in {:.1} ms and loaded in {:.1} ms.",
        planned.as_secs_f64() * 1e3,
        text.len() as f64 / 1024.0,
        saved.as_secs_f64() * 1e3,
        loaded_in.as_secs_f64() * 1e3,
    );
    for &(how, play, flush) in plays {
        let m = measure(patch, play, flush);
        let health = if m.not_finite == 0 {
            format!("all finite, peak {:.3}", m.peak)
        } else {
            format!(
                "{} samples not finite, the first at {:.3} s, {} in the last second; finite peak {:.3}",
                m.not_finite,
                m.first_not_finite.unwrap(),
                m.not_finite_in_last_second,
                m.peak
            )
        };
        println!(
            "{how}: median {:.1} percent, 99th percentile {:.1}, worst {:.1}. {health}.",
            m.median, m.p99, m.worst
        );
    }
}

fn main() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("patches")
        .join("stress");
    std::fs::create_dir_all(&folder).unwrap();
    println!(
        "Blocks of {BLOCK} samples at {RATE} Hz, one thread, shares of the block's real time. \
         Files written to {}.",
        folder.display()
    );
    let chord = ("Every voice held", Play::Chord, true);
    let storm = ("A new note every block", Play::Storm, true);

    report("unison wall", &unison_wall(), &[chord, storm], &folder);
    report("audio-rate wall", &audio_rate_wall(), &[chord, storm], &folder);
    report("fm ring", &fm_ring(), &[chord, storm], &folder);
    report("ladder stack", &ladder_stack(), &[chord, storm], &folder);
    report("modulation tower", &modulation_tower(), &[chord, storm], &folder);
    report("sprawl", &sprawl(), &[chord, storm], &folder);
    report(
        "denormal tail",
        &denormal_tail(),
        &[
            ("Ringing down, flushed", Play::Blip { seconds: 60.0 }, true),
            ("Ringing down, not flushed", Play::Blip { seconds: 60.0 }, false),
        ],
        &folder,
    );
    report("extreme values", &extreme_values(), &[chord, storm], &folder);
    report(
        "runaway feedback",
        &runaway_feedback(),
        &[("One note, then three seconds after", Play::Blip { seconds: 3.5 }, true)],
        &folder,
    );
    report("bloat", &bloat(), &[chord], &folder);
}
