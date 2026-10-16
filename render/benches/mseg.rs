//! What an MSEG costs, beside the VA oscillator it may stand in for.
//!
//! cargo bench -p calmsynth-render --bench mseg
//!
//! Every patch is one module for each of 32 voices, straight into the summed voices, all
//! voices sounding, in blocks of 64 samples at 48 kHz on one thread. The same voice with a VA
//! oscillator in the MSEG's place is measured first, and with nothing in its place, so that what
//! the module itself costs is the difference.
//!
//! It is the grounds for what engine/src/modules/oscillators/mseg.rs says of the MSEG's cost, and
//! for the savings beside its code (a segment's inputs found once while the voice is in it, a
//! halfway turned into its bend only when its bits change, the next point by a comparison).
//! Nanoseconds a sample a voice, the empty voice taken off:
//!
//! * a triangle, square, and saw drawn: 4.2, 4.1, and 4.0, where the VA oscillator's are 6.8,
//!   6.2, and 5.0;
//! * 2, 8, 64, and 1024 linear points a second long with key tracking: 4.2, 4.9, 11.2, and 46.4,
//!   and 1024 free of the keyboard 4.5, so about 20 ns a point passed, for the corrected sample
//!   either side;
//! * by curve, at 8 points: linear, square, slow start/end, fast start, and fast end about 5.0
//!   to 5.3, curved 11.0 (an exponential a sample), steps 7.4, formula 8.1;
//! * 8 points on keys from 24, 60, and 96: 4.4, 7.9, and 22.3; 64 points: 8.0, 23.3, and 37.7;
//! * a point moved by a modulator: what any modulation costs, about 1.3 ns, and nothing in the
//!   MSEG.
//!
//! Its memory is three inputs a point, 128 bytes each a voice: 1.4 KB a voice more than the empty
//! voice with 2 points, 3.9 with 8, 27.5 with 64, and 432.5 with 1024.
//!
//! Each line gives the median, 99th percentile, and worst block as a share of the block's real
//! time, and the median again as nanoseconds for one sample of one voice, less the empty
//! voice's.

use std::hint::black_box;
use std::sync::Arc;
use std::time::{Duration, Instant};

use calmsynth_engine::modules::{
    Mseg, MsegCurve, MsegMode, MsegPoint, Oscillator, Retrigger, Shape, SummedVoices,
};
use calmsynth_engine::{Document, Engine, EngineConfig, Event, ModuleId, ModuleSpec, Planner, Played, Voicing};

const RATE: f64 = 48_000.0;
const BLOCK: usize = 64;
const VOICES: usize = 32;
const WARM_UP: usize = 500;
const BLOCKS: usize = 4000;

/// The voice every patch here is: the summed voices into the output, turned well down.
fn voice() -> (Document, ModuleId) {
    let mut patch = Document::new();
    patch.set_voices(VOICES).unwrap();
    let output = patch.output();
    let end = patch.add(SummedVoices { amplitude: 0.01 });
    patch.connect(end.port(0), output.port(0)).unwrap();
    (patch, end)
}

/// A voice of one module into the summed voices.
fn of(spec: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let (mut patch, end) = voice();
    let module = patch.add(spec);
    patch.connect(module.port(0), end.port(SummedVoices::AUDIO)).unwrap();
    (patch, module)
}

/// A loop a second long of so many points, each as long as the others, alternately at -1 and 1,
/// every one by the curve given.
fn zigzag(points: usize, curve: MsegCurve) -> Mseg {
    let length = 1.0 / points as f32;
    Mseg::triangle().with_points(
        (0..points)
            .map(|k| MsegPoint::new(if k % 2 == 0 { -1.0 } else { 1.0 }, length).curved(curve))
            .collect(),
    )
}

/// The same, each segment's curve the formula t^2, as the editing side hands it to the engine:
/// its table.
fn formulas(points: usize) -> Mseg {
    let table: Arc<[f32]> = (0..=calmsynth_dsp::mseg::TABLE)
        .map(|n| {
            let t = n as f32 / calmsynth_dsp::mseg::TABLE as f32;
            t * t
        })
        .collect();
    let drawn = zigzag(points, MsegCurve::Formula);
    let with_formulas = drawn
        .points
        .iter()
        .map(|point| MsegPoint {
            formula: Some((Arc::from("t^2"), Arc::clone(&table))),
            ..point.clone()
        })
        .collect();
    drawn.with_points(with_formulas)
}

struct Times {
    median: Duration,
    high: Duration,
    worst: Duration,
}

/// Plays the patch with every voice held, on keys from `lowest` up a semitone at a time.
fn measure(patch: &Document, lowest: u8) -> Times {
    let config = EngineConfig { sample_rate: RATE };
    let mut engine = Engine::new();
    engine.install(Planner::new(config).plan(patch));
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
    let chord: Vec<Event> = (0..VOICES as u8)
        .map(|voice| Event {
            at: 0,
            played: Played::Pressed {
                key: lowest + voice,
                velocity: 0.8,
            },
        })
        .collect();
    engine.process(&chord, &mut left, &mut right);
    assert_eq!(engine.sounding(), VOICES);
    for _ in 0..WARM_UP {
        engine.process(&[], black_box(&mut left), black_box(&mut right));
    }
    let mut times: Vec<Duration> = (0..BLOCKS)
        .map(|_| {
            let start = Instant::now();
            engine.process(&[], black_box(&mut left), black_box(&mut right));
            start.elapsed()
        })
        .collect();
    assert!(left.iter().chain(&right).all(|sample| sample.is_finite()));
    times.sort_unstable();
    Times {
        median: times[BLOCKS / 2],
        high: times[BLOCKS * 99 / 100],
        worst: times[BLOCKS - 1],
    }
}

fn report(name: &str, patch: &Document, lowest: u8, empty: Duration) {
    // The best of three runs' medians, as the machine's other work only ever adds.
    let times = (0..3)
        .map(|_| measure(patch, lowest))
        .min_by_key(|times| times.median)
        .expect("three runs");
    let real = BLOCK as f64 / RATE;
    let share = |time: Duration| 100.0 * time.as_secs_f64() / real;
    let each = (times.median.as_secs_f64() - empty.as_secs_f64()) * 1e9 / (BLOCK * VOICES) as f64;
    println!(
        "{name}: median {:.2} percent, 99th percentile {:.2}, worst {:.2}; {each:.1} ns a sample \
         a voice",
        share(times.median),
        share(times.high),
        share(times.worst),
    );
}

fn main() {
    println!(
        "Blocks of {BLOCK} samples at {RATE} Hz, {VOICES} voices sounding, one module a voice, \
         one thread. Keys from 36 up unless said."
    );
    let empty = (0..3)
        .map(|_| measure(&voice().0, 36).median)
        .min()
        .expect("three runs");
    report("Nothing in the voice", &voice().0, 36, empty);

    println!("\nThe VA oscillator, for comparison.");
    for (name, shape) in [
        ("sine", Shape::Sine),
        ("triangle", Shape::Triangle),
        ("saw", Shape::Saw),
        ("square", Shape::Square),
    ] {
        report(&format!("VA {name}"), &of(Oscillator::ratio(1.0).shaped(shape)).0, 36, empty);
    }

    println!("\nThe MSEG drawing the same waves, a loop a second long with key tracking.");
    report("MSEG triangle, 2 linear points", &of(zigzag(2, MsegCurve::Linear)).0, 36, empty);
    report("MSEG square, 2 square points", &of(zigzag(2, MsegCurve::Square)).0, 36, empty);
    let saw = Mseg::triangle().with_points(vec![MsegPoint::new(-1.0, 1.0), MsegPoint::new(1.0, 0.0)]);
    report("MSEG saw, a line and a point of no length", &of(saw).0, 36, empty);

    println!("\nBy how many points, all linear.");
    for points in [2, 8, 64, 1024] {
        report(&format!("{points} points"), &of(zigzag(points, MsegCurve::Linear)).0, 36, empty);
    }

    // What many points cost is the points passed, not the points there are: the same thousand,
    // for every voice still, but a second long as they are written.
    let (mut patch, module) = of(Mseg {
        tracking: false,
        ..zigzag(1024, MsegCurve::Linear)
    });
    patch.set_voicing(module, Voicing::PerVoice).unwrap();
    report("1024 points, free of the keyboard, a second long", &patch, 36, empty);
    println!("And the memory of the whole patch, every voice's:");
    for points in [2, 8, 64, 1024] {
        let plan = Planner::new(EngineConfig { sample_rate: RATE }).plan(&of(zigzag(points, MsegCurve::Linear)).0);
        let empty = Planner::new(EngineConfig { sample_rate: RATE }).plan(&voice().0);
        println!(
            "{points} points: {:.1} KB a voice more than the empty voice",
            (plan.plan().memory() - empty.plan().memory()) as f64 / 1024.0 / VOICES as f64
        );
    }

    println!("\nBy curve, 8 points.");
    for (name, curve) in [
        ("linear", MsegCurve::Linear),
        ("square", MsegCurve::Square),
        ("slow start/end", MsegCurve::SlowStartEnd),
        ("fast start", MsegCurve::FastStart),
        ("fast end", MsegCurve::FastEnd),
        ("curved", MsegCurve::Curved),
        ("steps", MsegCurve::Steps),
    ] {
        let (mut patch, module) = of(zigzag(8, curve));
        if curve == MsegCurve::Curved {
            for point in 0..8 {
                patch.set_rest(module.port(Mseg::halfway(point)), 0.2).unwrap();
            }
        }
        report(name, &patch, 36, empty);
    }
    report("formula", &of(formulas(8)).0, 36, empty);

    println!("\nBy pitch, 8 and 64 linear points: the higher the note, the more points a sample passes.");
    for points in [8, 64] {
        for (name, lowest) in [("keys from 24", 24), ("keys from 60", 60), ("keys from 96", 96)] {
            report(&format!("{points} points, {name}"), &of(zigzag(points, MsegCurve::Linear)).0, lowest, empty);
        }
    }

    println!("\nWith its points moved, 8 linear points, each mover a sine for every voice.");
    let moved = |ports: &dyn Fn(usize) -> Vec<usize>| {
        let (mut patch, module) = of(zigzag(8, MsegCurve::Linear));
        let mover = patch.add(Oscillator::hertz(3.0));
        patch.set_voicing(mover, Voicing::PerVoice).unwrap();
        for point in 0..8 {
            for port in ports(point) {
                patch.modulate(mover.port(0), module.port(port), 0.0, 0.05).unwrap();
            }
        }
        patch
    };
    let (mut patch, _) = of(zigzag(8, MsegCurve::Linear));
    let mover = patch.add(Oscillator::hertz(3.0));
    patch.set_voicing(mover, Voicing::PerVoice).unwrap();
    report("the mover alone, connected to nothing", &patch, 36, empty);
    report("every start moved", &moved(&|point| vec![Mseg::start(point)]), 36, empty);
    report("every length moved", &moved(&|point| vec![Mseg::length(point)]), 36, empty);
    report(
        "every start and length moved",
        &moved(&|point| vec![Mseg::start(point), Mseg::length(point)]),
        36,
        empty,
    );
    let (mut patch, module) = of(zigzag(8, MsegCurve::Linear));
    let mover = patch.add(Oscillator::hertz(3.0));
    patch.set_voicing(mover, Voicing::PerVoice).unwrap();
    patch.modulate(mover.port(0), module.port(Mseg::SPEED), 1.0, 1.01).unwrap();
    report("the speed moved", &patch, 36, empty);

    println!("\nAs a modulator: free of the keyboard, one for all voices, at 2 Hz.");
    let lfo = |mode: MsegMode| {
        let (mut patch, end) = voice();
        let carrier = patch.add(Oscillator::ratio(1.0));
        patch.connect(carrier.port(0), end.port(SummedVoices::AUDIO)).unwrap();
        let drawn = patch.add(Mseg {
            tracking: false,
            retrigger: Retrigger::Never,
            mode,
            speed: 2.0,
            ..zigzag(8, MsegCurve::SlowStartEnd)
        });
        patch.modulate(drawn.port(0), carrier.port(Oscillator::PHASE), -0.02, 0.02).unwrap();
        patch
    };
    let (mut patch, end) = voice();
    let carrier = patch.add(Oscillator::ratio(1.0));
    patch.connect(carrier.port(0), end.port(SummedVoices::AUDIO)).unwrap();
    let sine = patch.add(Oscillator::hertz(2.0));
    patch.modulate(sine.port(0), carrier.port(Oscillator::PHASE), -0.02, 0.02).unwrap();
    report("a VA sine moving a sine's phase", &patch, 36, empty);
    report("a looping MSEG moving a sine's phase", &lfo(MsegMode::Loop), 36, empty);
    report("a oneshot MSEG, at its end, moving a sine's phase", &lfo(MsegMode::Oneshot), 36, empty);
}
