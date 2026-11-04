//! Surge XT's EQ and tone effects, ported (docs/surge.md): each played after the SXT classic
//! oscillator's saw as a patch plays it, the same whatever the host's blocks with its inputs moved
//! as it plays, heard, and finite; and what each does to the sound that its dsp tests do not hold
//! (calmsynth_dsp::surge).

use calmsynth_engine::modules::{
    SurgeClassic, SurgeConditioner, SurgeDistortion, SurgeEq, SurgeExciter, SurgeGraphicEq, SurgeNeuron,
    SurgeTreemonster, SurgeWaveshaperEffect,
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

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The effect after the SXT classic oscillator's saw; the patch, and the effect's id.
fn through(effect: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let id = patch.add(effect);
    let output = patch.output();
    patch.connect(saw.port(0), id.port(0)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

/// Two notes and a release, with `moves` made as they play.
fn played(moves: &[(usize, ModuleId, usize, f32)]) -> Vec<Event> {
    let mut events = vec![pressed(0, 48), pressed(20_000, 55), released(30_000, 48)];
    events.extend(moves.iter().map(|&(at, module, input, value)| moved(at, module, input, value)));
    events.sort_by_key(|e| e.at);
    events
}

/// The patch rendered whole and in odd blocks is the same to the bit, finite, and heard; its
/// left channel.
fn plays_alike(patch: &Document, played: &[Event]) -> Vec<f32> {
    let whole = render(patch, CONFIG, &[48_000], played);
    let cut = render(patch, CONFIG, &[1, 31, 32, 33, 500, 47_403], played);
    assert_eq!(whole.left, cut.left);
    assert_eq!(whole.right, cut.right);
    assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite()));
    assert!(rms(&whole.left) > 1e-3, "{}", rms(&whole.left));
    whole.left
}

#[test]
fn the_eq_is_the_same_whatever_the_blocks() {
    type E = SurgeEq;
    for on in [[true; 3], [false, true, false]] {
        let (patch, m) = through(SurgeEq { on, ..SurgeEq::default() });
        plays_alike(
            &patch,
            &played(&[
                (5_000, m, E::band(1), 12.0),
                (9_001, m, E::band(1) + 1, 2_000.0),
                (13_000, m, E::band(0), -9.0),
                (17_000, m, E::band(1) + 2, 0.3),
                (25_000, m, E::GAIN, -6.0),
                (27_000, m, E::MIX, 0.5),
            ]),
        );
    }
}

#[test]
fn the_eq_lifts_what_it_boosts() {
    let level = |gain: f32| {
        let mut eq = SurgeEq::default();
        eq.bands[1].gain = gain;
        let (patch, _) = through(eq);
        rms(&render(&patch, CONFIG, &[24_000], &[pressed(0, 48)]).left[12_000..])
    };
    assert!(level(12.0) > 1.5 * level(0.0), "{} {}", level(12.0), level(0.0));
}

#[test]
fn the_graphic_eq_is_the_same_whatever_the_blocks() {
    type G = SurgeGraphicEq;
    let mut on = [true; 11];
    on[3] = false;
    let (patch, m) = through(SurgeGraphicEq { on, ..SurgeGraphicEq::default() });
    plays_alike(
        &patch,
        &played(&[
            (5_000, m, G::band(5), 12.0),
            (9_001, m, G::band(0), -24.0),
            (13_000, m, G::band(10), 6.0),
            (25_000, m, G::GAIN, -6.0),
        ]),
    );
}

#[test]
fn the_conditioner_is_the_same_whatever_the_blocks() {
    type C = SurgeConditioner;
    let mut conditioner = SurgeConditioner::default();
    conditioner.switches.side_cut = true;
    let (patch, m) = through(conditioner);
    plays_alike(
        &patch,
        &played(&[
            (5_000, m, C::THRESHOLD, -24.0),
            (9_001, m, C::BASS, 9.0),
            (13_000, m, C::WIDTH, 0.0),
            (17_000, m, C::SIDE_CUT, 300.0),
            (21_000, m, C::ATTACK, 1.0),
            (25_000, m, C::BALANCE, -0.5),
            (27_000, m, C::GAIN, -6.0),
        ]),
    );
}

#[test]
fn the_distortion_is_the_same_whatever_the_blocks() {
    type D = SurgeDistortion;
    for model in 0..8 {
        let (patch, m) = through(SurgeDistortion { model, post_cut: model % 2 == 0, ..SurgeDistortion::default() });
        plays_alike(
            &patch,
            &played(&[
                (5_000, m, D::DRIVE, 18.0),
                (9_001, m, D::FEEDBACK, 0.5),
                (13_000, m, D::PRE_GAIN, 9.0),
                (17_000, m, D::PRE_HIGH_CUT, 1_000.0),
                (21_000, m, D::POST_FREQUENCY, 2_000.0),
                (25_000, m, D::GAIN, -6.0),
                (27_000, m, D::FEEDBACK, -0.7),
            ]),
        );
    }
}

#[test]
fn the_waveshaper_effect_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::waveshapers::Shape;
    type W = SurgeWaveshaperEffect;
    for shape in [Shape::None, Shape::Soft, Shape::FullWave, Shape::WestFold, Shape::Fuzz, Shape::Cheby3] {
        let (patch, m) = through(SurgeWaveshaperEffect { shape, cuts: [true; 4], ..SurgeWaveshaperEffect::default() });
        plays_alike(
            &patch,
            &played(&[
                (5_000, m, W::DRIVE, 12.0),
                (9_001, m, W::BIAS, 0.3),
                (13_000, m, W::PRE_HIGH_CUT, 2_000.0),
                (17_000, m, W::POST_LOW_CUT, 300.0),
                (21_000, m, W::GAIN, -6.0),
                (25_000, m, W::MIX, 0.5),
            ]),
        );
    }
}

#[test]
fn the_exciter_is_the_same_whatever_the_blocks() {
    type E = SurgeExciter;
    let (patch, m) = through(SurgeExciter::default());
    plays_alike(
        &patch,
        &played(&[
            (5_000, m, E::DRIVE, 1.0),
            (9_001, m, E::TONE, 0.1),
            (13_000, m, E::ATTACK, 0.003),
            (17_000, m, E::RELEASE, 0.3),
            (25_000, m, E::MIX, 1.0),
        ]),
    );
}

#[test]
fn the_neuron_is_the_same_whatever_the_blocks() {
    type N = SurgeNeuron;
    for (lfo_wave, lfo_runs) in [(0, true), (5, true), (6, false), (4, true)] {
        let neuron = SurgeNeuron { lfo_wave, lfo_runs, ..SurgeNeuron::default() };
        let (patch, m) = through(neuron);
        plays_alike(
            &patch,
            &played(&[
                (2_000, m, N::COMB, 300.0),
                (2_001, m, N::LFO_DEPTH, 0.8),
                (2_002, m, N::LFO_RATE, 6.0),
                (5_000, m, N::SQUASH, 0.9),
                (9_001, m, N::STAB, 0.9),
                (13_000, m, N::BIAS, 0.7),
                (17_000, m, N::SEPARATION, 7.0),
                (21_000, m, N::LFO_PHASE, 0.6),
                (25_000, m, N::WIDTH, 6.0),
                (27_000, m, N::GAIN, -6.0),
            ]),
        );
    }
}

#[test]
fn the_treemonster_is_the_same_whatever_the_blocks() {
    type T = SurgeTreemonster;
    for (low_cut_on, high_cut_on) in [(true, true), (false, false)] {
        let (patch, m) = through(SurgeTreemonster { low_cut_on, high_cut_on, ..SurgeTreemonster::default() });
        plays_alike(
            &patch,
            &played(&[
                (1_000, m, T::THRESHOLD, -60.0),
                (5_000, m, T::PITCH, -12.0),
                (9_001, m, T::RING, 0.1),
                (13_000, m, T::SPEED, 0.9),
                (17_000, m, T::HIGH_CUT, 2_000.0),
                (21_000, m, T::WIDTH, -1.0),
                (25_000, m, T::MIX, 0.5),
            ]),
        );
    }
}

#[test]
fn the_bonsai_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::bonsai::{Bias, Clip};
    use calmsynth_engine::modules::SurgeBonsai as T;
    for (mono_bass, bias, clip) in [
        (false, Bias::Tilt, Clip::Gentle),
        (true, Bias::PullMids, Clip::Normal),
        (false, Bias::PullMids, Clip::Hard),
        (true, Bias::Tilt, Clip::Harsh),
    ] {
        let (patch, m) = through(T { mono_bass, bias, clip, ..T::default() });
        plays_alike(
            &patch,
            &played(&[
                (1_000, m, T::BASS_BOOST, 12.0),
                (5_000, m, T::SATURATION, 1.0),
                (9_001, m, T::NOISE_GAIN, 12.0),
                (13_000, m, T::DULL, 0.8),
                (17_000, m, T::BASS_DISTORT, 1.0),
                (21_000, m, T::GAIN_IN, 6.0),
                (25_000, m, T::MIX, 0.5),
            ]),
        );
    }
}
