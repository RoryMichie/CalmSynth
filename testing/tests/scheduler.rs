//! The engine gives the same samples however the stream is cut into blocks, and the same samples
//! as the reference.

use calmsynth_engine::modules::{Oscillator, Pan};
use calmsynth_engine::{Document, EngineConfig};
use calmsynth_render::{render, render_as_planned};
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

/// An oscillator modulating its own phase, with a second oscillator modulating the first from
/// outside the cycle, a delay on one of two ways out, and the other way panned.
fn feedback_patch() -> Document {
    let mut patch = Document::new();
    let modulator = patch.add(Oscillator::hertz(3.0));
    let oscillator = patch.add(Oscillator::hertz(220.0));
    let late = patch.add(TestOnlyDelay { samples: 45 });
    let aside = patch.add(Pan { pan: -0.5 });
    let output = patch.output();
    let phase = oscillator.port(Oscillator::PHASE);
    patch
        .modulate(modulator.port(0), phase, -0.05, 0.05)
        .unwrap();
    let feedback = patch
        .modulate(oscillator.port(0), phase, -0.2, 0.2)
        .unwrap();
    assert!(feedback.to.delayed);
    patch.connect(oscillator.port(0), late.port(0)).unwrap();
    patch.connect(late.port(0), output.port(0)).unwrap();
    patch.connect(oscillator.port(0), aside.port(0)).unwrap();
    patch.connect(aside.port(0), output.port(0)).unwrap();
    patch
}

fn reference(patch: &Document, samples: usize, played: &[calmsynth_engine::Event]) -> Vec<f32> {
    render_one_sample_at_a_time(patch, CONFIG, samples, played).concat()
}

#[test]
fn the_feedback_patch_makes_a_sound_and_more_of_it_on_the_left() {
    let rendered = render(&feedback_patch(), CONFIG, &[4800], &[]);
    let loudest = |samples: &[f32]| {
        samples
            .iter()
            .fold(0.0f32, |most, sample| most.max(sample.abs()))
    };
    assert!(loudest(&rendered.left) > 1.5);
    assert!(loudest(&rendered.right) > 1.0);
    assert!(loudest(&rendered.right) < loudest(&rendered.left));
}

#[test]
fn the_feedback_patch_is_the_same_in_blocks_of_any_size() {
    let patch = feedback_patch();
    let whole = render(&patch, CONFIG, &[4800], &[]).both();
    for sizes in [
        &[1][..],
        &[32],
        &[31],
        &[33],
        &[64],
        &[480],
        &[7, 1, 100, 32, 3],
    ] {
        let cut = render(&patch, CONFIG, &blocks(4800, sizes), &[]).both();
        assert_same_bits(&whole, &cut);
    }
}

#[test]
fn the_feedback_patch_matches_the_reference() {
    let patch = feedback_patch();
    let engine = render(&patch, CONFIG, &blocks(4800, &[64]), &[]).both();
    assert_same_bits(&engine, &reference(&patch, 4800, &[]));
}

proptest! {
    #[test]
    fn any_patch_is_the_same_in_blocks_of_any_size(
        patch in patches::patch(),
        played in patches::playing(400),
        sizes in prop::collection::vec(1usize..100, 1..6),
    ) {
        // As planned: a module that runs away is built anew where a block ends, so it sounds
        // otherwise in other blocks, by design (unsound.rs).
        let whole = render_as_planned(&patch, CONFIG, &[400], &played).both();
        let cut = render_as_planned(&patch, CONFIG, &blocks(400, &sizes), &played).both();
        assert_same_bits(&whole, &cut);
    }

    #[test]
    fn any_patch_matches_the_reference(
        patch in patches::patch(),
        played in patches::playing(400),
    ) {
        // As planned, as the reference builds nothing anew.
        let engine = render_as_planned(&patch, CONFIG, &blocks(400, &[64]), &played).both();
        assert_same_bits(&engine, &reference(&patch, 400, &played));
    }
}
