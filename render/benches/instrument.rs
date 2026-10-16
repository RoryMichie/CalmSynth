//! What the parts of an instrument cost: the resonator by its modes, its kind, and what is moved
//! on it; the mallet; and the string with its places and its unison.
//!
//! cargo bench -p calmsynth-render --bench instrument
//!
//! Every patch is a few modules for each of 32 voices, into the summed voices, all voices
//! sounding, in blocks of 64 samples at 48 kHz on one thread. A resonator is fed noise, the same
//! on both sides, so that it is never at rest; the noise alone is measured first, and what a
//! part costs is its line less the noise's.
//!
//! It is the grounds for what engine/src/modules/filters/resonator.rs says of its cost, beside `Resonator::memory`.
//!
//! Each line gives the median, 99th percentile, and worst block as a share of the block's real
//! time, and the median again as nanoseconds for one sample of one voice, less the empty
//! voice's.

use std::hint::black_box;
use std::time::{Duration, Instant};

use calmsynth_engine::modules::{
    Bow, Breath, BreathKind, Mallet, Noise, NoiseColour, Oscillator, Resonator, ResonatorKind,
    StringResonator, SummedVoices, Tube, TubeMouth,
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
    let end = patch.add(SummedVoices { amplitude: 0.001 });
    patch.connect(end.port(0), output.port(0)).unwrap();
    (patch, end)
}

/// Noise for every voice, the same on both sides or not, into the summed voices or nowhere.
fn noise(patch: &mut Document, stereo: bool) -> ModuleId {
    patch.add(Noise {
        colour: NoiseColour::White,
        stereo,
    })
}

/// A voice of noise into `part` into the summed voices.
fn fed(part: impl ModuleSpec + 'static, stereo: bool) -> (Document, ModuleId) {
    let (mut patch, end) = voice();
    let noise = noise(&mut patch, stereo);
    let part = patch.add(part);
    patch.connect(noise.port(0), part.port(0)).unwrap();
    patch.connect(part.port(0), end.port(SummedVoices::AUDIO)).unwrap();
    (patch, part)
}

fn bar(modes: usize) -> Resonator {
    Resonator::new(ResonatorKind::Bar, modes)
}

struct Times {
    median: Duration,
    high: Duration,
    worst: Duration,
}

/// Plays the patch with every voice held, on keys from 36 up a semitone at a time.
fn measure(patch: &Document) -> Times {
    let config = EngineConfig { sample_rate: RATE };
    let mut engine = Engine::new();
    engine.install(Planner::new(config).plan(patch));
    let (mut left, mut right) = (vec![0.0f32; BLOCK], vec![0.0f32; BLOCK]);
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

fn report(name: &str, patch: &Document, empty: Duration) {
    // The best of three runs' medians, as the machine's other work only ever adds.
    let times = (0..3)
        .map(|_| measure(patch))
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
        "Blocks of {BLOCK} samples at {RATE} Hz, {VOICES} voices sounding, one thread, keys from \
         36 up."
    );
    let empty = (0..3).map(|_| measure(&voice().0).median).min().expect("three runs");
    report("Nothing in the voice", &voice().0, empty);
    for (name, stereo) in [("the same on both sides", false), ("each side its own", true)] {
        let (mut patch, end) = voice();
        let noise = noise(&mut patch, stereo);
        patch.connect(noise.port(0), end.port(SummedVoices::AUDIO)).unwrap();
        report(&format!("Noise alone, {name}"), &patch, empty);
    }

    println!("\nA bar fed noise, by how many modes; less the noise alone for the bar itself.");
    for modes in [1, 4, 8, 24, 64, 256, 1024] {
        report(&format!("{modes} modes"), &fed(bar(modes), false).0, empty);
    }
    println!("And the memory of the whole patch, every voice's:");
    for modes in [8, 24, 64, 1024] {
        let config = EngineConfig { sample_rate: RATE };
        let plan = Planner::new(config).plan(&fed(bar(modes), false).0);
        let without = Planner::new(config).plan(&voice().0);
        println!(
            "{modes} modes: {:.1} KB a voice more than the empty voice",
            (plan.plan().memory() - without.plan().memory()) as f64 / 1024.0 / VOICES as f64
        );
    }

    println!("\nBy kind, 24 modes.");
    for (name, kind) in [
        ("bar", ResonatorKind::Bar),
        ("tine", ResonatorKind::Tine),
        ("membrane", ResonatorKind::Membrane),
        ("plate", ResonatorKind::Plate),
        ("string", ResonatorKind::String),
        ("closed tube", ResonatorKind::ClosedTube),
        ("formula", ResonatorKind::Formula),
    ] {
        report(name, &fed(Resonator::new(kind, 24), false).0, empty);
    }

    println!("\nEach side its own, which is twice the modes, 24 and 64.");
    for modes in [24, 64] {
        report(&format!("{modes} modes, the noise different on each side"), &fed(bar(modes), true).0, empty);
    }

    println!("\nWith an input moved by a sine for every voice, which retunes the modes every 16 samples.");
    let moved = |modes: usize, port: usize, minimum: f32, maximum: f32| {
        let (mut patch, part) = fed(bar(modes), false);
        let mover = patch.add(Oscillator::hertz(5.0));
        patch.set_voicing(mover, Voicing::PerVoice).unwrap();
        patch.modulate(mover.port(0), part.port(port), minimum, maximum).unwrap();
        patch
    };
    let (mut patch, _) = fed(bar(24), false);
    let mover = patch.add(Oscillator::hertz(5.0));
    patch.set_voicing(mover, Voicing::PerVoice).unwrap();
    report("24 modes, the mover alone, connected to nothing", &patch, empty);
    for modes in [24, 64, 256] {
        report(&format!("{modes} modes, the pitch moved"), &moved(modes, Resonator::PITCH, -0.3, 0.3), empty);
    }
    report("24 modes, the decay moved", &moved(24, Resonator::DECAY, 0.0, 1.0), empty);
    report("24 modes, the strike point moved", &moved(24, Resonator::STRIKE_POINT, 0.0, 0.3), empty);
    let (mut patch, part) = fed(Resonator::new(ResonatorKind::Membrane, 24), false);
    let mover = patch.add(Oscillator::hertz(5.0));
    patch.set_voicing(mover, Voicing::PerVoice).unwrap();
    patch.modulate(mover.port(0), part.port(Resonator::STRIKE_POINT), 0.0, 0.3).unwrap();
    report("24 modes of a membrane, the strike point moved", &patch, empty);

    println!("\nStruck by a mallet and left to ring, a decay of 100 seconds.");
    let (mut patch, end) = voice();
    let mallet = patch.add(Mallet::default());
    patch.connect(mallet.port(0), end.port(SummedVoices::AUDIO)).unwrap();
    report("A mallet alone, its blow given", &patch, empty);
    for modes in [24, 64] {
        let (mut patch, end) = voice();
        let mallet = patch.add(Mallet::default());
        let mut ringing = bar(modes);
        (ringing.decay, ringing.top_decay) = (100.0, 100.0);
        let part = patch.add(ringing);
        patch.connect(mallet.port(0), part.port(0)).unwrap();
        patch.connect(part.port(0), end.port(SummedVoices::AUDIO)).unwrap();
        report(&format!("A mallet into {modes} modes"), &patch, empty);
    }
    let (mut patch, end) = voice();
    let part = patch.add(bar(64));
    patch.connect(part.port(0), end.port(SummedVoices::AUDIO)).unwrap();
    report("64 modes at rest, nothing ever put in", &patch, empty);

    println!("\nThe parts that push back, each a cycle of two modules in every voice, run a sample at a time.");
    let blown = |breath: Breath, tube: Tube| {
        let (mut patch, end) = voice();
        let breath = patch.add(breath);
        let tube = patch.add(tube);
        patch.connect(breath.port(0), tube.port(Tube::AUDIO)).unwrap();
        patch.connect(tube.port(Tube::BACK), breath.port(Breath::BACK)).unwrap();
        patch.connect(tube.port(Tube::SOUND), end.port(SummedVoices::AUDIO)).unwrap();
        patch
    };
    report("A reed into a closed tube and back", &blown(Breath::default(), Tube::default()), empty);
    let jet = Breath { kind: BreathKind::Jet, ..Breath::default() };
    let open = Tube { mouth: TubeMouth::Open, ..Tube::default() };
    report("A jet into an open tube and back", &blown(jet, open), empty);
    let (mut patch, end) = voice();
    let bow = patch.add(Bow::default());
    let string = patch.add(StringResonator::default());
    patch.connect(bow.port(0), string.port(StringResonator::AUDIO)).unwrap();
    patch.connect(string.port(0), bow.port(Bow::STRING)).unwrap();
    patch.connect(string.port(0), end.port(SummedVoices::AUDIO)).unwrap();
    report("A bow on a string and back", &patch, empty);

    println!("\nThe string, fed noise the same on both sides.");
    let string = |unison: usize, strike: f32, pickup: f32| StringResonator {
        unison,
        strike,
        pickup,
        ..StringResonator::default()
    };
    report("A string as it was: one, with no places", &fed(string(1, 0.0, 0.0), false).0, empty);
    report("A string with a strike point and a pickup point", &fed(string(1, 0.2, 0.3), false).0, empty);
    report("Three strings in unison", &fed(string(3, 0.0, 0.0), false).0, empty);
    report("Three strings in unison, with both places", &fed(string(3, 0.2, 0.3), false).0, empty);
}
