//! Surge XT's modulated-delay effects, each its own module in the Surge XT category (docs/surge.md):
//! each fed an SXT classic oscillator's saw as a patch plays it, the same whatever the host's
//! blocks with its inputs moved as it plays, heard, and finite.

use calmsynth_engine::modules::{
    SurgeChorus, SurgeClassic, SurgeDelay, SurgeEnsemble, SurgeFlanger, SurgeFloatyDelay, SurgePhaser, SurgeRotary,
};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

fn moved(at: usize, module: ModuleId, input: usize, value: f32) -> Event {
    Event { at, played: Played::Rest { input: module.port(input), value } }
}

/// A saw into `effect`, into the output; the effect's id.
fn through(effect: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let source = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let id = patch.add(effect);
    let output = patch.output();
    patch.connect(source.port(0), id.port(0)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The patch rendered whole and in odd blocks is the same to the bit, finite, and heard; its left
/// and right.
fn plays_alike(patch: &Document, played: &[Event]) -> (Vec<f32>, Vec<f32>) {
    let whole = render(patch, CONFIG, &[72_000], played);
    let cut = render(patch, CONFIG, &[1, 31, 32, 33, 500, 71_403], played);
    assert_eq!(whole.left, cut.left);
    assert_eq!(whole.right, cut.right);
    assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite()));
    assert!(rms(&whole.left) > 1e-3, "{}", rms(&whole.left));
    (whole.left, whole.right)
}

#[test]
fn the_delay_is_the_same_whatever_the_blocks() {
    type D = SurgeDelay;
    use calmsynth_dsp::surge::delay::{Clipping, LineMode};
    for (left_mode, right_mode, clipping, linked) in [
        (LineMode::Tape, LineMode::Tape, Clipping::Soft, false),
        (LineMode::Clean, LineMode::Clean, Clipping::Tanh, false),
        (LineMode::Clean, LineMode::Tape, Clipping::Hard18, true),
        (LineMode::Tape, LineMode::Clean, Clipping::Off, false),
    ] {
        let mut made = D { left_mode, right_mode, clipping, linked, ..D::default() };
        made.controls.depth = 30.0;
        made.controls.rate = 3.0;
        let (patch, module) = through(made);
        let (left, right) = plays_alike(
            &patch,
            &[
                pressed(0, 57),
                moved(3_001, module, D::LEFT, 0.07),
                moved(9_000, module, D::FEEDBACK, -0.9),
                moved(15_000, module, D::RIGHT, 0.031),
                released(20_000, 57),
                moved(24_000, module, D::CROSSFEED, 0.7),
                moved(30_000, module, D::LOW_CUT, 0.0),
                moved(36_000, module, D::CHANNEL, -0.5),
                moved(40_000, module, D::WIDTH, 12.0),
            ],
        );
        assert!(rms(&left[50_000..]) > 1e-3, "the echoes ring after the note");
        assert_ne!(left, right);
    }
}

#[test]
fn the_chorus_is_the_same_whatever_the_blocks() {
    type C = SurgeChorus;
    let (patch, module) = through(C::default());
    let (left, right) = plays_alike(
        &patch,
        &[
            pressed(0, 57),
            moved(5_001, module, C::TIME, 0.004),
            moved(9_000, module, C::RATE, 3.0),
            moved(15_000, module, C::FEEDBACK, 0.9),
            moved(20_000, module, C::DEPTH, 0.8),
            moved(24_000, module, C::LOW_CUT, 0.0),
            moved(30_000, module, C::HIGH_CUT, 30_000.0),
            moved(36_000, module, C::WIDTH, -6.0),
            released(40_000, 57),
        ],
    );
    assert_ne!(left, right);
}

#[test]
fn the_flanger_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::flanger::{Mode, Wave};
    type F = SurgeFlanger;
    for (mode, wave) in [
        (Mode::Classic, Wave::Sine),
        (Mode::Doppler, Wave::Triangle),
        (Mode::ArpMix, Wave::Noise),
        (Mode::ArpSolo, Wave::Square),
        (Mode::Classic, Wave::SampleAndHold),
        (Mode::Doppler, Wave::Saw),
    ] {
        let (patch, module) = through(F { mode, wave, ..F::default() });
        plays_alike(
            &patch,
            &[
                pressed(0, 57),
                moved(5_001, module, F::RATE, 4.0),
                moved(9_000, module, F::FEEDBACK, 0.8),
                moved(15_000, module, F::VOICES, 2.5),
                moved(20_000, module, F::SPACING, 7.0),
                moved(24_000, module, F::BASE_PITCH, 600.0),
                moved(30_000, module, F::MIX, -0.6),
                moved(36_000, module, F::WIDTH, 6.0),
                released(40_000, 57),
            ],
        );
    }
}

#[test]
fn the_phaser_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::phaser::{Modes, Wave};
    type P = SurgePhaser;
    for (stages, wave, stopped, tone) in [
        (4, Wave::Sine, false, true),
        (1, Wave::Triangle, false, false),
        (16, Wave::Noise, false, true),
        (7, Wave::SampleAndHold, true, true),
        (2, Wave::Square, false, true),
        (6, Wave::Ramp, false, true),
        (3, Wave::Saw, true, false),
    ] {
        let mut made = P { modes: Modes { stages, wave, stopped, tone }, ..P::default() };
        made.controls.depth = 0.8;
        made.controls.rate = 3.0;
        let (patch, module) = through(made);
        plays_alike(
            &patch,
            &[
                pressed(0, 57),
                moved(5_001, module, P::FEEDBACK, 0.7),
                moved(9_000, module, P::CENTER, -0.4),
                moved(15_000, module, P::STEREO, 1.0),
                moved(20_000, module, P::SPREAD, 0.6),
                moved(24_000, module, P::TONE, -0.5),
                moved(30_000, module, P::PHASE, 0.7),
                moved(33_000, module, P::SHARPNESS, 0.9),
                moved(36_000, module, P::WIDTH, 6.0),
                released(40_000, 57),
            ],
        );
    }
}

#[test]
fn the_rotary_speaker_is_the_same_whatever_the_blocks() {
    type R = SurgeRotary;
    for (model, driven) in [(0, false), (1, true), (3, true), (5, true), (6, true), (7, true)] {
        let mut made = R { model, driven, ..R::default() };
        (made.controls.doppler, made.controls.tremolo, made.controls.rotor_rate) = (0.6, 0.5, 0.7);
        let (patch, module) = through(made);
        let (left, right) = plays_alike(
            &patch,
            &[
                pressed(0, 57),
                moved(5_001, module, R::HORN_RATE, 6.5),
                moved(9_000, module, R::DRIVE, 0.6),
                moved(15_000, module, R::DOPPLER, 1.0),
                moved(20_000, module, R::ROTOR_RATE, 1.3),
                moved(30_000, module, R::MIX, 0.8),
                moved(36_000, module, R::WIDTH, 6.0),
                released(40_000, 57),
            ],
        );
        assert_ne!(left, right);
    }
}

#[test]
fn the_floaty_delay_is_the_same_whatever_the_blocks() {
    type F = SurgeFloatyDelay;
    for playrate in [1.0f32, -1.5, 2.0] {
        let mut made = F::default();
        made.controls.playrate = playrate;
        made.controls.pitch_depth = 0.4;
        made.controls.filter_depth = 0.5;
        made.controls.time = 0.12;
        made.controls.mix = 0.6;
        made.controls.warp_width = 0.5;
        let (patch, module) = through(made);
        let (left, right) = plays_alike(
            &patch,
            &[
                pressed(0, 57),
                moved(5_001, module, F::WARP_RATE, 3.0),
                moved(9_000, module, F::FEEDBACK, 0.8),
                moved(15_000, module, F::CUTOFF, 2_000.0),
                moved(20_000, module, F::PLAYRATE, 0.5),
                moved(24_000, module, F::TIME, 0.05),
                moved(30_000, module, F::LOW_CUT, 200.0),
                moved(33_000, module, F::RESONANCE, 0.9),
                released(40_000, 57),
            ],
        );
        assert!(rms(&left[40_500..43_000]) > 1e-4, "the echoes ring after the note");
        assert_ne!(left, right);
    }
}

#[test]
fn the_ensemble_is_the_same_whatever_the_blocks() {
    type E = SurgeEnsemble;
    for kind in [0, 1, 2, 6] {
        let (patch, module) = through(E { kind, ..E::default() });
        let (left, right) = plays_alike(
            &patch,
            &[
                pressed(0, 57),
                moved(5_001, module, E::RATE2, 8.0),
                moved(9_000, module, E::FEEDBACK, 0.7),
                moved(15_000, module, E::CLOCK, 12.0),
                moved(20_000, module, E::SATURATION, 0.8),
                moved(24_000, module, E::INPUT_FILTER, 3_000.0),
                moved(30_000, module, E::OUTPUT_FILTER, 30_000.0),
                moved(33_000, module, E::WIDTH, 0.5),
                released(40_000, 57),
            ],
        );
        assert_ne!(left, right);
    }
}
