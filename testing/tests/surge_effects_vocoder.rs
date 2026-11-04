//! Surge XT's vocoder and convolution, ported (docs/surge.md; calmsynth_dsp::surge::effects):
//! each fed a saw at 440 Hz held from the start, as a patch plays it, the same whatever the host's
//! blocks with its inputs moved as it plays, finite, and heard; and what each does that its dsp
//! tests do not hold.

#![allow(dead_code)]

use std::sync::Arc;

use calmsynth_dsp::surge::effects::convolution::Switches;
use calmsynth_engine::modules::{Oscillator, SurgeConvolution, SurgeVocoder};
use calmsynth_engine::samples::{SampleAudio, SampleReference};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize) -> Event {
    Event { at, played: Played::Pressed { key: 69, velocity: 1.0 } }
}

fn moved(at: usize, module: ModuleId, input: usize, value: f32) -> Event {
    Event { at, played: Played::Rest { input: module.port(input), value } }
}

/// A global saw at 440 Hz into `effect`'s first input, into the output; the effect's id.
fn through(effect: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(Oscillator::hertz(440.0));
    patch.set_voicing(saw, Voicing::Global).unwrap();
    let module = patch.add(effect);
    let output = patch.output();
    patch.connect(saw.port(0), module.port(0)).unwrap();
    patch.connect(module.port(0), output.port(0)).unwrap();
    (patch, module)
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The patch rendered whole and in odd blocks is the same to the bit, finite, and heard; its
/// left and right.
fn plays_alike(patch: &Document, played: &[Event]) -> (Vec<f32>, Vec<f32>) {
    let whole = render(patch, CONFIG, &[48_000], played);
    let cut = render(patch, CONFIG, &[1, 31, 32, 33, 500, 47_403], played);
    assert_eq!(whole.left, cut.left);
    assert_eq!(whole.right, cut.right);
    assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite()));
    assert!(rms(&whole.left) > 1e-3, "{}", rms(&whole.left));
    (whole.left, whole.right)
}

/// The saw into the vocoder's carrier and a second saw an octave and a fifth up into its
/// modulator.
fn vocoded(vocoder: SurgeVocoder) -> (Document, ModuleId) {
    let (mut patch, module) = through(vocoder);
    let modulator = patch.add(Oscillator::hertz(1320.0));
    patch.set_voicing(modulator, Voicing::Global).unwrap();
    patch.connect(modulator.port(0), module.port(SurgeVocoder::MODULATOR)).unwrap();
    (patch, module)
}

#[test]
fn the_vocoder_is_the_same_whatever_the_blocks() {
    type V = SurgeVocoder;
    for input in 0..4 {
        let (patch, module) = vocoded(V { input, ..V::default() });
        plays_alike(
            &patch,
            &[
                pressed(0),
                moved(5_000, module, V::ENV_FOLLOW, 0.8),
                moved(9_001, module, V::Q, 0.5),
                moved(13_000, module, V::CENTER, 0.4),
                moved(20_000, module, V::RANGE, -0.3),
                moved(30_000, module, V::MIN_FREQUENCY, 300.0),
                moved(31_000, module, V::GATE, -40.0),
            ],
        );
    }
}

#[test]
fn the_vocoder_without_a_modulator_is_silent() {
    let (patch, _) = through(SurgeVocoder::default());
    let out = render(&patch, CONFIG, &[24_000], &[pressed(0)]);
    assert!(out.left.iter().all(|&x| x == 0.0));
}

/// A decaying noise of `frames` at 44.1 kHz, its two sides different, as a room's response is.
fn room(frames: usize) -> SurgeConvolution {
    let mut x = 0x2545_f491_4f6c_dd1du64;
    let mut side = || {
        (0..frames)
            .map(|n| {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let noise = (x >> 40) as f32 / (1u64 << 24) as f32 * 2.0 - 1.0;
                noise * (-4.0 * n as f32 / frames as f32).exp()
            })
            .collect::<Vec<f32>>()
    };
    let channels = vec![side(), side()];
    let audio = Arc::new(SampleAudio::new(channels, 44_100.0, None, None));
    SurgeConvolution::with(audio, SampleReference { name: "room.wav".into(), ..SampleReference::default() })
}

#[test]
fn the_convolution_is_the_same_whatever_the_blocks() {
    type C = SurgeConvolution;
    let on = Switches { tilt: true, low_cut: true, high_cut: true };
    for (size, reverse) in [(1.0, false), (1.5, true)] {
        let mut convolution = room(30_000);
        (convolution.switches, convolution.size, convolution.reverse) = (on, size, reverse);
        (convolution.reverse_from, convolution.start, convolution.mix) = (0.2, 0.1, 0.7);
        let (patch, module) = through(convolution);
        plays_alike(
            &patch,
            &[
                pressed(0),
                moved(5_000, module, C::PRE_DELAY, 0.05),
                moved(9_001, module, C::TILT_SLOPE, 6.0),
                moved(13_000, module, C::LOW_CUT, 200.0),
                moved(20_000, module, C::HIGH_CUT, 5_000.0),
                moved(30_000, module, C::MIX, 1.0),
            ],
        );
    }
}

/// With no response the sound passes as it is, to the bit.
#[test]
fn the_convolution_without_a_response_passes_the_sound() {
    let (patch, _) = through(SurgeConvolution::empty());
    let out = render(&patch, CONFIG, &[4_800], &[pressed(0)]);
    let mut alone = Document::new();
    let saw = alone.add(Oscillator::hertz(440.0));
    alone.set_voicing(saw, Voicing::Global).unwrap();
    let output = alone.output();
    alone.connect(saw.port(0), output.port(0)).unwrap();
    let expected = render(&alone, CONFIG, &[4_800], &[pressed(0)]);
    assert_eq!(out.left, expected.left);
}
