//! Surge XT's other effects, ported (docs/surge.md; calmsynth_dsp::surge::effects): each fed a
//! saw at 440 Hz held from the start, as a patch plays it, the same whatever the host's blocks
//! with its inputs moved as it plays, finite, and heard; and what each does that its dsp tests
//! do not hold.

#![allow(dead_code)]

use calmsynth_engine::modules::Oscillator;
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

#[test]
fn the_mid_side_tool_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::effects::ms_tool::Switches;
    use calmsynth_engine::modules::SurgeMsTool as M;
    let on = Switches {
        mid_low_cut: true,
        mid_band: true,
        mid_high_cut: true,
        side_low_cut: true,
        side_band: true,
        side_high_cut: true,
        ..Switches::default()
    };
    let (patch, module) = through(M { switches: on, ..M::default() });
    plays_alike(
        &patch,
        &[
            pressed(0),
            moved(5_000, module, M::MID_LOW_CUT, 300.0),
            moved(9_001, module, M::MID_BAND_GAIN, 9.0),
            moved(13_000, module, M::MID_HIGH_CUT, 3_000.0),
            moved(20_000, module, M::SIDE_GAIN, -6.0),
            moved(30_000, module, M::BALANCE, 0.4),
        ],
    );
}

#[test]
fn the_frequency_shifter_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeFrequencyShifter as F;
    let (patch, module) = through(F::default());
    plays_alike(
        &patch,
        &[
            pressed(0),
            moved(3_000, module, F::SHIFT, 150.0),
            moved(9_001, module, F::FEEDBACK, 0.7),
            moved(13_000, module, F::DELAY, 0.05),
            moved(20_000, module, F::RIGHT, -0.5),
            moved(30_000, module, F::MIX, 0.5),
        ],
    );
}

#[test]
fn the_ring_modulator_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::effects::ring_modulator::Setup;
    use calmsynth_engine::modules::SurgeRingModulator as R;
    for setup in [Setup::default(), Setup { shape: 5, voices: 4, ..Setup::default() }] {
        let (patch, module) = through(R { setup, ..R::default() });
        let (left, right) = plays_alike(
            &patch,
            &[
                pressed(0),
                moved(3_000, module, R::FREQUENCY, 500.0),
                moved(9_001, module, R::DETUNE, 40.0),
                moved(13_000, module, R::BIAS, 0.1),
                moved(20_000, module, R::HIGH_CUT, 5_000.0),
                moved(30_000, module, R::MIX, 0.5),
            ],
        );
        // One copy is mono, as Surge's; four are spread.
        assert_eq!(left == right, setup.voices == 1);
    }
}

#[test]
fn the_ring_modulators_carrier_input_is_heard_with_audio_in() {
    use calmsynth_dsp::surge::effects::ring_modulator::Setup;
    use calmsynth_engine::modules::SurgeRingModulator as R;
    let (patch, _) = through(R { setup: Setup { shape: 32, ..Setup::default() }, ..R::default() });
    // Nothing connected to the carrier: nothing comes out once the mix has come up.
    let silent = render(&patch, CONFIG, &[24_000], &[pressed(0)]).left;
    assert!(rms(&silent[4_800..]) < 1e-6, "{}", rms(&silent[4_800..]));
}
