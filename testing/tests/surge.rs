//! Surge XT's modules, ported (docs/surge.md): each played as a patch plays it, the same whatever
//! the host's blocks with its inputs moved as it plays, heard, and finite; and what each adds to
//! Surge's own behaviour beyond what its dsp tests hold (calmsynth_dsp::surge).

use calmsynth_engine::modules::{Oscillator, SurgeClassic, SurgeEnvelopeModule, SurgeWaveshaper, SurgeWavetable};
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

/// `module` straight into the output; its id.
fn alone(module: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let id = patch.add(module);
    let output = patch.output();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

fn rms(samples: &[f32]) -> f64 {
    (samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// The patch rendered whole and in odd blocks is the same to the bit, finite, and heard.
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
fn the_classic_oscillator_is_the_same_whatever_the_blocks() {
    type C = SurgeClassic;
    let (patch, module) = alone(C { wide: true, voices: 5, retrigger: true, ..C::default() });
    let (left, right) = plays_alike(
        &patch,
        &[
            pressed(0, 60),
            moved(3_000, module, C::SHAPE, -0.7),
            moved(7_001, module, C::SYNC, 19.0),
            moved(11_000, module, C::SUB, 0.4),
            moved(15_000, module, C::DETUNE, 60.0),
            pressed(20_000, 67),
            released(30_000, 60),
            moved(33_000, module, C::WIDTH1, 0.1),
        ],
    );
    // Wide, its copies are panned apart.
    assert_ne!(left, right);
}

/// A sine into its FM input moves its spectrum; at a depth of 0 it changes nothing. The ratio is
/// not whole: at 2, begun together, each of the saw's jumps falls where the modulator is back where
/// it began, so that the jumps, which are all the FM moves, land where they would without it.
#[test]
fn the_classic_oscillators_fm_input_is_heard() {
    let played = [pressed(0, 57)];
    let make = |depth: f32| {
        let (mut patch, module) = alone(SurgeClassic { retrigger: true, fm_depth: depth, ..SurgeClassic::default() });
        let modulator = patch.add(Oscillator::ratio(1.37));
        patch.connect(modulator.port(0), module.port(SurgeClassic::FM)).unwrap();
        render(&patch, CONFIG, &[24_000], &played).left
    };
    let plain = render(&alone(SurgeClassic { retrigger: true, ..SurgeClassic::default() }).0, CONFIG, &[24_000], &played).left;
    assert_eq!(make(0.0), plain);
    let bent = make(0.5);
    let difference: f64 = bent.iter().zip(&plain).map(|(a, b)| f64::from(a - b).abs()).sum();
    assert!(difference > 100.0, "{difference}");
}

/// `module` with a sine at 1.37 times the note into its FM input, rendered for half a second.
fn with_fm(module: impl ModuleSpec + 'static, fm: usize) -> Vec<f32> {
    let (mut patch, id) = alone(module);
    let modulator = patch.add(Oscillator::ratio(1.37));
    patch.connect(modulator.port(0), id.port(fm)).unwrap();
    render(&patch, CONFIG, &[24_000], &[pressed(0, 57)]).left
}

fn difference(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).map(|(a, b)| f64::from(a - b).abs()).sum()
}

#[test]
fn the_sine_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeSine as S;
    let (patch, module) =
        alone(S { wide: true, voices: 4, retrigger: true, shape: 5, low_cut_on: true, high_cut_on: true, ..S::default() });
    let (left, right) = plays_alike(
        &patch,
        &[
            pressed(0, 60),
            moved(3_000, module, S::FEEDBACK, 0.6),
            moved(7_001, module, S::HIGH_CUT, 2_000.0),
            moved(11_000, module, S::LOW_CUT, 300.0),
            moved(15_000, module, S::DETUNE, 60.0),
            pressed(20_000, 67),
            released(30_000, 60),
            moved(33_000, module, S::FEEDBACK, -0.8),
        ],
    );
    assert_ne!(left, right);
}

#[test]
fn the_sine_oscillators_fm_input_is_heard() {
    use calmsynth_engine::modules::SurgeSine as S;
    let plain = render(&alone(S { retrigger: true, ..S::default() }).0, CONFIG, &[24_000], &[pressed(0, 57)]).left;
    assert_eq!(with_fm(S { retrigger: true, fm_depth: 0.0, ..S::default() }, S::FM), plain);
    let bent = with_fm(S { retrigger: true, fm_depth: 0.3, ..S::default() }, S::FM);
    assert!(difference(&bent, &plain) > 100.0);
}

#[test]
fn the_fm2_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeFm2 as F;
    let (patch, module) = alone(F { retrigger: true, m1_ratio: 3, m2_ratio: 5, m1_amount: 0.3, ..F::default() });
    plays_alike(
        &patch,
        &[
            pressed(0, 60),
            moved(3_000, module, F::M2_AMOUNT, 0.4),
            moved(7_001, module, F::OFFSET, 5.0),
            moved(11_000, module, F::FEEDBACK, -0.5),
            moved(15_000, module, F::PHASE, 0.25),
            pressed(20_000, 67),
            released(30_000, 60),
        ],
    );
    let plain = render(&alone(F { retrigger: true, ..F::default() }).0, CONFIG, &[24_000], &[pressed(0, 57)]).left;
    let bent = with_fm(F { retrigger: true, fm_depth: 0.3, ..F::default() }, F::FM);
    assert!(difference(&bent, &plain) > 100.0);
}

#[test]
fn the_sample_and_hold_noise_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeSampleHold as N;
    let (patch, module) =
        alone(N { wide: true, voices: 3, retrigger: true, low_cut_on: true, high_cut_on: true, ..N::default() });
    let (left, right) = plays_alike(
        &patch,
        &[
            pressed(0, 60),
            moved(3_000, module, N::CORRELATION, 0.6),
            moved(7_001, module, N::SYNC, 19.0),
            moved(11_000, module, N::WIDTH, 0.2),
            moved(13_000, module, N::HIGH_CUT, 3_000.0),
            moved(15_000, module, N::DETUNE, 60.0),
            pressed(20_000, 67),
            released(30_000, 60),
        ],
    );
    assert_ne!(left, right);
    // Its FM takes each sample's steps at that sample, and is the same whatever the blocks too.
    let (mut patch, id) = alone(N { retrigger: true, fm_depth: 0.5, ..N::default() });
    let modulator = patch.add(Oscillator::ratio(1.37));
    patch.connect(modulator.port(0), id.port(N::FM)).unwrap();
    plays_alike(&patch, &[pressed(0, 57), moved(9_000, id, N::SYNC, 7.0)]);
}

#[test]
fn the_fm3_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeFm3 as F;
    let (patch, module) = alone(F { retrigger: true, m2_absolute: true, m1_amount: 0.2, ..F::default() });
    plays_alike(
        &patch,
        &[
            pressed(0, 60),
            moved(3_000, module, F::M1_RATIO, 1.5),
            moved(7_001, module, F::M2_AMOUNT, 0.3),
            moved(9_000, module, F::M2_FREQUENCY, 900.0),
            moved(11_000, module, F::M3_AMOUNT, 0.2),
            moved(13_000, module, F::FEEDBACK, 0.5),
            pressed(20_000, 67),
            released(30_000, 60),
        ],
    );
    let plain = render(&alone(F { retrigger: true, ..F::default() }).0, CONFIG, &[24_000], &[pressed(0, 57)]).left;
    let bent = with_fm(F { retrigger: true, fm_depth: 0.3, ..F::default() }, F::FM);
    assert!(difference(&bent, &plain) > 100.0);
}


#[test]
fn the_wavetable_oscillator_is_the_same_whatever_the_blocks() {
    type W = SurgeWavetable;
    let table = calmsynth_dsp::wavetable::Wavetable::from_harmonics(4, |frame, h| 1.0 / (h as f32 + frame as f32));
    let mut made = W::new(std::sync::Arc::new(table), "made");
    (made.voices, made.wide, made.retrigger) = (3, true, true);
    let (patch, module) = alone(made);
    let (left, right) = plays_alike(
        &patch,
        &[
            pressed(0, 60),
            moved(3_000, module, W::MORPH, 0.7),
            moved(7_001, module, W::FORMANT, 7.0),
            moved(11_000, module, W::SKEW_HORIZONTAL, -0.5),
            moved(15_000, module, W::SATURATE, 0.6),
            pressed(20_000, 67),
            released(30_000, 60),
            moved(33_000, module, W::SKEW_VERTICAL, 0.4),
        ],
    );
    assert_ne!(left, right);
}

/// The envelope on a classic oscillator's sound, as Surge's amp envelope is: the same whatever the
/// blocks, silent before the key and after its release, and letting the voice ring through the
/// release.
#[test]
fn the_envelope_shapes_a_note_and_holds_its_voice() {
    use calmsynth_engine::modules::Gain;
    type E = SurgeEnvelopeModule;
    let mut patch = Document::new();
    let osc = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let envelope = patch.add(E { attack: 0.05, release: 0.2, ..E::default() });
    let product = patch.add(Gain { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(osc.port(0), product.port(Gain::AUDIO)).unwrap();
    patch.connect(envelope.port(0), product.port(Gain::AMPLITUDE)).unwrap();
    patch.connect(product.port(0), output.port(0)).unwrap();
    let played = [pressed(100, 60), moved(5_000, envelope, E::SUSTAIN, 0.4), released(20_000, 60)];
    let (left, _) = plays_alike(&patch, &played);
    assert!(left[..100].iter().all(|&x| x == 0.0));
    assert!(rms(&left[21_000..22_000]) > 1e-3, "the release rings");
    assert!(left[40_000..].iter().all(|&x| x.abs() < 1e-6));
}

/// An oscillator into the SXT waveshaper, which goes to the output; the waveshaper's id.
fn shaped(waveshaper: SurgeWaveshaper) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let source = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let id = patch.add(waveshaper);
    let output = patch.output();
    patch.connect(source.port(0), id.port(SurgeWaveshaper::AUDIO)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

/// Every shape of the SXT waveshaper, its drive moved as it plays, is the same whatever the
/// host's blocks, heard, and finite.
#[test]
fn the_waveshaper_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::waveshapers::Shape;
    for shape in Shape::ALL {
        let (patch, module) = shaped(SurgeWaveshaper { shape, drive: 6.0, smoothing: shape.index() % 2 == 0 });
        let played = [
            pressed(0, 48),
            moved(5_001, module, SurgeWaveshaper::DRIVE, 20.0),
            moved(9_000, module, SurgeWaveshaper::DRIVE, -12.0),
            pressed(12_000, 55),
            released(20_000, 48),
        ];
        let whole = render(&patch, CONFIG, &[24_000], &played);
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 500, 23_403], &played);
        assert_eq!(whole.left, cut.left, "{}", shape.name());
        assert_eq!(whole.right, cut.right, "{}", shape.name());
        assert!(whole.left.iter().all(|x| x.is_finite()), "{}", shape.name());
        assert!(rms(&whole.left) > 1e-3, "{}: {}", shape.name(), rms(&whole.left));
    }
}

/// The waveshaper shapes: hard at 24 dB of drive is a square's loudness, far louder than the saw
/// it is given, and off is the saw again but for the halfbands.
#[test]
fn the_waveshaper_is_heard() {
    use calmsynth_dsp::surge::waveshapers::Shape;
    let played = [pressed(0, 45)];
    let level = |shape: Shape, drive: f32| {
        let (patch, _) = shaped(SurgeWaveshaper { shape, drive, smoothing: true });
        rms(&render(&patch, CONFIG, &[24_000], &played).left[4_000..])
    };
    let plain = level(Shape::None, 0.0);
    let hard = level(Shape::Hard, 24.0);
    assert!(hard > plain * 1.4, "{hard} against {plain}");
    assert!(hard < 1.05, "{hard}");
}

/// The twist oscillator, every engine: the same whatever the blocks with its controls moved, heard,
/// and finite; with the LPG and FM, and panned apart in stereo.
#[test]
fn the_twist_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeTwist as T;
    for engine in 0..7 {
        let (patch, module) = alone(T { engine, retrigger: true, ..T::default() });
        plays_alike(
            &patch,
            &[
                pressed(0, 60),
                moved(3_000, module, T::HARMONICS, 0.2),
                moved(7_001, module, T::TIMBRE, 0.8),
                moved(11_000, module, T::MORPH, 0.3),
                moved(13_000, module, T::AUX_MIX, 0.5),
                pressed(20_000, 67),
                released(30_000, 60),
            ],
        );
    }
    let (patch, module) = alone(T { engine: 4, lpg: true, lpg_decay: 0.7, pan: true, retrigger: true, ..T::default() });
    let (left, right) = plays_alike(
        &patch,
        &[pressed(0, 60), moved(5_000, module, T::LPG_DECAY, 0.8), moved(9_000, module, T::AUX_MIX, 0.9)],
    );
    assert_ne!(left, right);
    let plain = render(&alone(T { retrigger: true, ..T::default() }).0, CONFIG, &[24_000], &[pressed(0, 57)]).left;
    let bent = with_fm(T { retrigger: true, fm: true, fm_depth: 0.3, ..T::default() }, T::FM);
    assert!(difference(&bent, &plain) > 100.0);
}
