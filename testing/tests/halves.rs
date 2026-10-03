//! A module of two halves (module::Half): its voice half runs for each voice and its whole half
//! once, fed by the voices summed along a hidden link; the engine gives the same bits as the
//! reference for it, in blocks of any size and on shards side by side; what follows its whole
//! half is global and what follows its voice half is per voice; and a plan made again carries
//! both halves.

use calmsynth_engine::modules::{Gain, Oscillator, Shape, SummedVoices};
use calmsynth_engine::{Document, Engine, EngineConfig, Event, Planner, Played, Serial, Voicing};
use calmsynth_render::{render, render_split};
use calmsynth_testing::reference::render_one_sample_at_a_time;
use calmsynth_testing::{TestOnlyHalves, Threads, assert_same_bits};

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 0.8 },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// Block sizes adding up to `samples`, going round `sizes`.
fn blocks(samples: usize, sizes: &[usize]) -> Vec<usize> {
    let mut blocks = Vec::new();
    let mut left = samples;
    for &size in sizes.iter().cycle() {
        if left == 0 {
            break;
        }
        blocks.push(size.min(left));
        left -= size.min(left);
    }
    blocks
}

/// A saw for each voice into the halves; a slow sine, global, moving the amplitude by a
/// modulation and the offset by another; the whole output into the output, and the own output
/// through a gain, which follows and so is per voice, into the summed voices and the output.
fn halves_patch() -> Document {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator {
        shape: Shape::Saw,
        ..Oscillator::ratio(1.0)
    });
    let halves = patch.add(TestOnlyHalves);
    let slow = patch.add(Oscillator::hertz(3.0));
    patch.set_voicing(slow, Voicing::Global).unwrap();
    let gain = patch.add(Gain { amplitude: 0.5 });
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(saw.port(0), halves.port(TestOnlyHalves::AUDIO)).unwrap();
    patch
        .modulate(slow.port(0), halves.port(TestOnlyHalves::AMPLITUDE), 0.2, 1.0)
        .unwrap();
    patch
        .modulate(slow.port(0), halves.port(TestOnlyHalves::OFFSET), -0.1, 0.1)
        .unwrap();
    patch.connect(halves.port(TestOnlyHalves::AUDIO_OUT), output.port(0)).unwrap();
    patch.connect(halves.port(TestOnlyHalves::OWN), gain.port(Gain::AUDIO)).unwrap();
    patch.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    patch
}

fn played() -> Vec<Event> {
    vec![
        pressed(0, 60),
        pressed(700, 64),
        released(2000, 60),
        pressed(2100, 67),
        pressed(2100, 48),
        released(3500, 64),
        released(5000, 67),
        released(5000, 48),
    ]
}

#[test]
fn a_module_of_two_halves_gives_the_same_bits_as_the_reference() {
    let patch = halves_patch();
    let samples = 6000;
    let reference = render_one_sample_at_a_time(&patch, CONFIG, samples, &played());
    for sizes in [&[64][..], &[1, 7, 32, 100, 3], &[512]] {
        let rendered = render(&patch, CONFIG, &blocks(samples, sizes), &played());
        assert_same_bits(&rendered.left, &reference[0]);
        assert_same_bits(&rendered.right, &reference[1]);
    }
    // Whatever the sounding voices are divided into: the whole half hears them all.
    for tasks in [2, 3] {
        let split = render_split(&patch, CONFIG, &blocks(samples, &[64]), &played(), tasks, &Threads);
        assert_same_bits(&split.left, &reference[0]);
    }
}

/// The whole output is the voices summed, as a gain into the summed voices gives them, plus
/// the offset, which it hears once and not once a voice.
#[test]
fn the_whole_half_hears_the_voices_summed_and_its_own_inputs_once() {
    let mut halves = Document::new();
    let saw = halves.add(Oscillator {
        shape: Shape::Saw,
        ..Oscillator::ratio(1.0)
    });
    let module = halves.add(TestOnlyHalves);
    let output = halves.output();
    halves.connect(saw.port(0), module.port(TestOnlyHalves::AUDIO)).unwrap();
    halves.connect(module.port(TestOnlyHalves::AUDIO_OUT), output.port(0)).unwrap();
    halves.set_rest(module.port(TestOnlyHalves::AMPLITUDE), 0.5).unwrap();
    halves.set_rest(module.port(TestOnlyHalves::OFFSET), 0.25).unwrap();

    let mut parts = Document::new();
    let saw = parts.add(Oscillator {
        shape: Shape::Saw,
        ..Oscillator::ratio(1.0)
    });
    let gain = parts.add(Gain { amplitude: 0.5 });
    let sum = parts.add(SummedVoices { amplitude: 1.0 });
    let output = parts.output();
    parts.connect(saw.port(0), gain.port(Gain::AUDIO)).unwrap();
    parts.connect(gain.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    parts.connect(sum.port(0), output.port(0)).unwrap();

    let played = [pressed(0, 60), pressed(100, 67), pressed(200, 72)];
    let with_halves = render(&halves, CONFIG, &blocks(1000, &[64]), &played);
    let with_parts = render(&parts, CONFIG, &blocks(1000, &[64]), &played);
    for (at, (halves, parts)) in with_halves.left.iter().zip(&with_parts.left).enumerate() {
        assert!(
            (halves - 0.25 - parts).abs() < 1e-6,
            "sample {at}: {halves} with the halves, {parts} with the parts"
        );
    }
    // Three voices, and the offset once: the output is never above three halves plus a quarter.
    assert!(with_halves.left.iter().all(|&sample| sample <= 1.75 + 1e-6));
}

#[test]
fn what_follows_the_whole_half_is_global_and_what_follows_the_voice_half_is_per_voice() {
    let mut patch = Document::new();
    let halves = patch.add(TestOnlyHalves);
    let after_whole = patch.add(Gain { amplitude: 1.0 });
    let after_own = patch.add(Gain { amplitude: 1.0 });
    patch
        .connect(halves.port(TestOnlyHalves::AUDIO_OUT), after_whole.port(Gain::AUDIO))
        .unwrap();
    patch
        .connect(halves.port(TestOnlyHalves::OWN), after_own.port(Gain::AUDIO))
        .unwrap();
    let per_voice = patch.per_voice();
    assert!(per_voice.contains(&halves));
    assert!(per_voice.contains(&after_own));
    assert!(!per_voice.contains(&after_whole));
    // Its voicing is fixed.
    assert!(patch.set_voicing(halves, Voicing::Global).is_err());
}

/// The same bits when the plan is made again half way, the halves carried as they stand.
#[test]
fn a_plan_made_again_carries_both_halves() {
    let patch = halves_patch();
    let whole = render(&patch, CONFIG, &blocks(6000, &[64]), &played());
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    engine.install(planner.plan(&patch));
    let (mut left, mut right) = (vec![0.0f32; 6000], vec![0.0f32; 6000]);
    let events = played();
    let mut done = 0;
    while done < 6000 {
        if done == 3008 {
            engine.install(planner.plan(&patch));
        }
        let block: Vec<Event> = events
            .iter()
            .filter(|event| (done..done + 64).contains(&event.at))
            .map(|event| Event {
                at: event.at - done,
                played: event.played,
            })
            .collect();
        let end = (done + 64).min(6000);
        engine.process_with(&block, &mut left[done..end], &mut right[done..end], &Serial);
        done = end;
    }
    assert_same_bits(&left, &whole.left);
    assert_same_bits(&right, &whole.right);
}
