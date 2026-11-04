//! Surge XT's modules, ported (docs/surge.md): each played as a patch plays it, the same whatever
//! the host's blocks with its inputs moved as it plays, heard, and finite; and what each adds to
//! Surge's own behaviour beyond what its dsp tests hold (calmsynth_dsp::surge).

use calmsynth_engine::modules::{Oscillator, SurgeClassic, SurgeEnvelopeModule, SurgeWaveshaper, SurgeWavetable};
use calmsynth_engine::modules::{LegacyLadder, SurgeComb, SurgeFilter, SurgeSampleAndHold, VintageLadder};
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

/// A Surge filter after the SXT classic oscillator's saw; the patch, and the filter's id.
fn through(filter: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let id = patch.add(filter);
    let output = patch.output();
    patch.connect(saw.port(0), id.port(0)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

/// The moves every Surge filter is played through: its cutoff down and up, its resonance up, a
/// second note, a release.
fn filter_moves(module: ModuleId, cutoff: usize, resonance: usize) -> Vec<Event> {
    vec![
        pressed(0, 48),
        moved(5_000, module, cutoff, -20.0),
        moved(9_001, module, resonance, 0.9),
        pressed(20_000, 55),
        moved(25_000, module, cutoff, 30.0),
        released(30_000, 48),
    ]
}

/// Every type and subtype of the SXT filter plays the same whatever the blocks, its cutoff and
/// resonance moved as it plays; a low pass taken down is quieter.
#[test]
fn the_sxt_filter_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::filter::Standard;
    for kind in Standard::ALL {
        for subtype in 0..kind.subtypes() {
            let filter = SurgeFilter { kind, subtype, cutoff: 10.0, resonance: 0.3, ..SurgeFilter::default() };
            let (patch, module) = through(filter);
            plays_alike(&patch, &filter_moves(module, SurgeFilter::CUTOFF, SurgeFilter::RESONANCE));
        }
    }
    let level = |cutoff| {
        let (patch, _) = through(SurgeFilter { cutoff, ..SurgeFilter::default() });
        rms(&render(&patch, CONFIG, &[24_000], &[pressed(0, 48)]).left)
    };
    assert!(level(-30.0) < 0.5 * level(30.0), "{} {}", level(-30.0), level(30.0));
}

/// The legacy ladder at every slope plays the same whatever the blocks, its cutoff and resonance
/// moved as it plays.
#[test]
fn the_legacy_ladder_is_the_same_whatever_the_blocks() {
    for subtype in 0..4 {
        let (patch, module) = through(LegacyLadder { subtype, cutoff: 10.0, resonance: 0.3, ..LegacyLadder::default() });
        plays_alike(&patch, &filter_moves(module, LegacyLadder::CUTOFF, LegacyLadder::RESONANCE));
    }
}

/// The vintage ladder's every model, with and without compensation, plays the same whatever the
/// blocks, its cutoff and resonance moved as it plays.
#[test]
fn the_vintage_ladder_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::ladders::Vintage;
    for model in [Vintage::RungeKutta, Vintage::Huovilainen, Vintage::Huovilainen2010] {
        for compensated in [false, true] {
            let ladder = VintageLadder { model, compensated, cutoff: 10.0, resonance: 0.3, ..VintageLadder::default() };
            let (patch, module) = through(ladder);
            plays_alike(&patch, &filter_moves(module, VintageLadder::CUTOFF, VintageLadder::RESONANCE));
        }
    }
}

/// The SXT comb, positive and negative, half and all wet, plays the same whatever the blocks, its
/// cutoff and resonance moved as it plays.
#[test]
fn the_sxt_comb_is_the_same_whatever_the_blocks() {
    for negative in [false, true] {
        for all_wet in [false, true] {
            let comb = SurgeComb { negative, all_wet, cutoff: 10.0, resonance: 0.3, ..SurgeComb::default() };
            let (patch, module) = through(comb);
            plays_alike(&patch, &filter_moves(module, SurgeComb::CUTOFF, SurgeComb::RESONANCE));
        }
    }
}

/// The SXT sample and hold plays the same whatever the blocks, its cutoff and resonance moved as
/// it plays.
#[test]
fn the_sxt_sample_and_hold_is_the_same_whatever_the_blocks() {
    let (patch, module) = through(SurgeSampleAndHold::default());
    plays_alike(&patch, &filter_moves(module, SurgeSampleAndHold::CUTOFF, SurgeSampleAndHold::RESONANCE));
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

#[test]
fn the_string_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::string::{Exciter, Interpolation};
    use calmsynth_engine::modules::SurgeString as S;
    for string in [
        S::default(),
        S { exciter: Exciter::ConstantPinkNoise, two_x: true, key_track: true, compensate: true, ..S::default() },
        S { exciter: Exciter::BurstSweep, interpolation: Interpolation::Linear, absolute: true, detune: 3.0, ..S::default() },
    ] {
        let (patch, module) = alone(string);
        plays_alike(
            &patch,
            &[
                pressed(0, 60),
                moved(3_000, module, S::STIFFNESS, 0.5),
                moved(7_001, module, S::DECAY1, -0.6),
                moved(11_000, module, S::BALANCE, 0.7),
                moved(13_000, module, S::EXCITER_LEVEL, 0.4),
                moved(15_000, module, S::DETUNE, 6.0),
                pressed(20_000, 67),
                released(30_000, 60),
            ],
        );
    }
    let plain = render(&alone(S { retrigger: true, ..S::default() }).0, CONFIG, &[24_000], &[pressed(0, 57)]).left;
    assert_eq!(with_fm(S { retrigger: true, ..S::default() }, S::FM), plain);
    let bent = with_fm(S { retrigger: true, fm_depth: 1.0, ..S::default() }, S::FM);
    assert!(difference(&bent, &plain) > 100.0);
}

#[test]
fn the_string_oscillators_audio_in_drives_the_strings() {
    use calmsynth_dsp::surge::string::Exciter;
    use calmsynth_engine::modules::SurgeString as S;
    let silent = render(&alone(S { exciter: Exciter::AudioIn, ..S::default() }).0, CONFIG, &[24_000], &[pressed(0, 57)]).left;
    assert!(rms(&silent[2_000..]) < 1e-6, "{}", rms(&silent[2_000..]));
    let driven = with_fm(S { exciter: Exciter::AudioIn, ..S::default() }, S::AUDIO_IN);
    assert!(rms(&driven[2_000..]) > 1e-2, "{}", rms(&driven[2_000..]));
}

/// The twist oscillator, every engine: the same whatever the blocks with its controls moved, heard,
/// and finite; with the LPG and FM, and panned apart in stereo.
#[test]
fn the_twist_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeTwist as T;
    for engine in [0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15] {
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
