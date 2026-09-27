//! The engine gives the same samples however the stream is cut into blocks, and the same samples
//! as the reference.

use calmsynth_engine::modules::{Gain, Sine};
use calmsynth_engine::{Document, EngineConfig};
use calmsynth_render::render;
use calmsynth_testing::reference::render_one_sample_at_a_time;
use calmsynth_testing::{TestOnlyDelay, assert_same_bits, patches};
use proptest::prelude::*;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

/// Block sizes adding up to `samples`, going round `sizes` for as long as it takes.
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

/// An oscillator modulating its own phase through a gain, with a second oscillator modulating
/// the first from outside the cycle, and a delay on the way out.
fn feedback_patch() -> Document {
    let mut patch = Document::new();
    let modulator = patch.add(Sine::hertz(3.0));
    let depth = patch.add(Gain { amount: 0.05 });
    let oscillator = patch.add(Sine::hertz(220.0));
    let feedback = patch.add(Gain { amount: 0.2 });
    let late = patch.add(TestOnlyDelay { samples: 45 });
    let output = patch.output();
    patch.connect(modulator.port(0), depth.port(0)).unwrap();
    patch.connect(depth.port(0), oscillator.port(0)).unwrap();
    patch.connect(oscillator.port(0), feedback.port(0)).unwrap();
    assert!(
        patch
            .connect(feedback.port(0), oscillator.port(0))
            .unwrap()
            .delayed
    );
    patch.connect(oscillator.port(0), late.port(0)).unwrap();
    patch.connect(late.port(0), output.port(0)).unwrap();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    patch
}

#[test]
fn the_feedback_patch_makes_a_sound() {
    let rendered = render(&feedback_patch(), CONFIG, &[4800], &[]);
    let loudest = rendered
        .samples
        .iter()
        .fold(0.0f32, |loudest, sample| loudest.max(sample.abs()));
    assert!(loudest > 1.0, "the loudest sample is {loudest}");
}

#[test]
fn the_feedback_patch_is_the_same_in_blocks_of_any_size() {
    let patch = feedback_patch();
    let whole = render(&patch, CONFIG, &[4800], &[]).samples;
    for sizes in [
        &[1][..],
        &[32],
        &[31],
        &[33],
        &[64],
        &[480],
        &[7, 1, 100, 32, 3],
    ] {
        let cut = render(&patch, CONFIG, &blocks(4800, sizes), &[]).samples;
        assert_same_bits(&whole, &cut);
    }
}

#[test]
fn the_feedback_patch_matches_the_reference() {
    let patch = feedback_patch();
    let engine = render(&patch, CONFIG, &blocks(4800, &[64]), &[]).samples;
    assert_same_bits(
        &engine,
        &render_one_sample_at_a_time(&patch, CONFIG, 4800, &[]),
    );
}

proptest! {
    #[test]
    fn any_patch_is_the_same_in_blocks_of_any_size(
        patch in patches::patch(),
        played in patches::playing(400),
        sizes in prop::collection::vec(1usize..100, 1..6),
    ) {
        let whole = render(&patch, CONFIG, &[400], &played).samples;
        let cut = render(&patch, CONFIG, &blocks(400, &sizes), &played).samples;
        assert_same_bits(&whole, &cut);
    }

    #[test]
    fn any_patch_matches_the_reference(
        patch in patches::patch(),
        played in patches::playing(400),
    ) {
        let engine = render(&patch, CONFIG, &blocks(400, &[64]), &played).samples;
        let reference = render_one_sample_at_a_time(&patch, CONFIG, 400, &played);
        assert_same_bits(&engine, &reference);
    }
}
