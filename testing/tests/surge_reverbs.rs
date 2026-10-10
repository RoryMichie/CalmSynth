//! Surge XT's reverbs (Rory, 5 October 2026): the classic, the lush, and the spring, each fed
//! the note's gate less itself a sample later, an impulse, as a patch plays it: the same whatever
//! the host's blocks, with inputs moved as it plays; heard, and falling away; and the spring
//! rung by a knock alone. And Nimbus, Clouds, in each of its modes, fed a saw.

use calmsynth_engine::modules::{
    Delay, Math, MathOperator, Nimbus, NoteSignals, Oscillator, Reverb1, Reverb2, Shape, SpringReverb,
};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize) -> Event {
    Event {
        at,
        played: Played::Pressed { key: 60, velocity: 1.0 },
    }
}

fn moved(at: usize, module: ModuleId, input: usize, value: f32) -> Event {
    Event {
        at,
        played: Played::Rest {
            input: module.port(input),
            value,
        },
    }
}

/// An impulse at each key into `reverb`, into the output; the reverb's id.
fn through(reverb: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let later = patch.add(Delay { time: 0.0, longest: 0.01 });
    let difference = patch.add(Math { operator: MathOperator::Difference });
    patch.set_voicing(note, Voicing::Global).unwrap();
    patch.connect(note.port(NoteSignals::GATE), difference.port(0)).unwrap();
    patch.connect(note.port(NoteSignals::GATE), later.port(Delay::AUDIO)).unwrap();
    patch.connect(later.port(0), difference.port(1)).unwrap();
    let module = patch.add(reverb);
    let output = patch.output();
    patch.connect(difference.port(0), module.port(0)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The patch rendered whole and in odd blocks is the same to the bit, heard, finite, and
/// quieter in its second second than its first.
fn plays_alike(patch: &Document, played: &[Event]) {
    let whole = render(patch, CONFIG, &[96_000], played);
    let cut = render(patch, CONFIG, &[1, 31, 32, 33, 500, 95_403], played);
    assert_eq!(whole.left, cut.left);
    assert_eq!(whole.right, cut.right);
    assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite()));
    let (first, second) = (rms(&whole.left[2_400..48_000]), rms(&whole.left[72_000..96_000]));
    assert!(first > 1e-4, "{first}");
    assert!(second < first, "{second} after {first}");
}

#[test]
fn the_classic_reverb_is_the_same_whatever_the_blocks() {
    type R = Reverb1;
    let (patch, module) = through(Reverb1 { mix: 1.0, ..Reverb1::default() });
    plays_alike(
        &patch,
        &[
            pressed(0),
            moved(5_000, module, R::DECAY, 1.0),
            moved(9_001, module, R::PEAK_GAIN, 6.0),
            moved(13_000, module, R::DAMPING, 4_000.0),
            moved(20_000, module, R::WIDTH, 0.5),
        ],
    );
}

#[test]
fn the_lush_reverb_is_the_same_whatever_the_blocks() {
    type R = Reverb2;
    let (patch, module) = through(Reverb2 { mix: 1.0, ..Reverb2::default() });
    plays_alike(
        &patch,
        &[
            pressed(0),
            moved(5_000, module, R::SIZE, 1.5),
            moved(9_001, module, R::DECAY, 1.0),
            moved(13_000, module, R::MODULATION, 0.004),
            moved(20_000, module, R::LOW_DAMPING, 600.0),
        ],
    );
}

#[test]
fn the_spring_is_the_same_whatever_the_blocks_with_chaos_and_a_knock() {
    type S = SpringReverb;
    let (patch, module) = through(SpringReverb { mix: 1.0, chaos: 0.5, ..SpringReverb::default() });
    plays_alike(
        &patch,
        &[
            pressed(0),
            moved(3_000, module, S::KNOCK, 1.0),
            moved(3_500, module, S::KNOCK, 0.0),
            moved(9_001, module, S::SPIN, 0.9),
            moved(13_000, module, S::SIZE, 0.8),
        ],
    );
}

#[test]
fn a_knock_alone_rings_the_spring() {
    // No sound put in: the spring with nothing connected to its audio, knocked once.
    let mut patch = Document::new();
    let module = patch.add(SpringReverb { mix: 1.0, ..SpringReverb::default() });
    let output = patch.output();
    patch.connect(module.port(0), output.port(0)).unwrap();
    let quiet = render(&patch, CONFIG, &[24_000], &[pressed(0)]).left;
    assert!(quiet.iter().all(|&x| x == 0.0));
    let knocked = render(
        &patch,
        CONFIG,
        &[24_000],
        &[pressed(0), moved(1_000, module, SpringReverb::KNOCK, 1.0)],
    )
    .left;
    assert!(rms(&knocked[1_000..]) > 1e-3, "{}", rms(&knocked[1_000..]));
}

#[test]
fn nimbus_is_the_same_whatever_the_blocks_in_every_mode() {
    type N = Nimbus;
    for mode in 0..4 {
        // A saw, all voices', into Nimbus, wholly wet.
        let mut patch = Document::new();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let module = patch.add(Nimbus { mix: 1.0, density: 0.4, size: 0.4, reverb: 0.3, feedback: 0.3, spread: 0.5, ..Nimbus::default() });
        let output = patch.output();
        patch.connect(saw.port(0), module.port(0)).unwrap();
        patch.connect(module.port(0), output.port(0)).unwrap();
        let changed = patch
            .module(module)
            .unwrap()
            .with_setting("mode", &SettingChange::Choice(mode))
            .unwrap();
        patch.replace(module, changed).unwrap();
        let played = [
            pressed(0),
            moved(10_000, module, N::PITCH, 7.0),
            moved(20_000, module, N::TRIGGER, 1.0),
            moved(20_500, module, N::TRIGGER, 0.0),
            moved(30_000, module, N::FREEZE, 1.0),
            moved(40_001, module, N::TEXTURE, 0.8),
            moved(50_000, module, N::POSITION, 0.2),
        ];
        let whole = render(&patch, CONFIG, &[60_000], &played);
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 500, 59_403], &played);
        assert_eq!(whole.left, cut.left, "mode {mode}");
        assert_eq!(whole.right, cut.right, "mode {mode}");
        assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite() && x.abs() <= 1.0), "mode {mode}");
        assert!(rms(&whole.left[4_800..60_000]) > 1e-3, "mode {mode}: {}", rms(&whole.left[4_800..60_000]));
    }
}
