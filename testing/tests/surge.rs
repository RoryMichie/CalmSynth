//! Surge XT's modules, ported (docs/surge.md): each played as a patch plays it, the same whatever
//! the host's blocks with its inputs moved as it plays, heard, and finite; and what each adds to
//! Surge's own behaviour beyond what its dsp tests hold (calmsynth_dsp::surge).

/// The classic oscillator's saw into both of the filter block's inputs; the patch, and
/// the block's id.
fn into_block(block: calmsynth_engine::modules::SurgeFilterBlock) -> (Document, ModuleId) {
    use calmsynth_engine::modules::SurgeFilterBlock as B;
    let mut patch = Document::new();
    let saw = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let id = patch.add(block);
    let output = patch.output();
    patch.connect(saw.port(0), id.port(B::FILTER_1)).unwrap();
    patch.connect(saw.port(0), id.port(B::FILTER_2)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

/// The block whole and in odd blocks is the same to the bit, finite, and heard.
fn block_plays_alike(
    block: calmsynth_engine::modules::SurgeFilterBlock,
    played: &[Event],
    what: &str,
) -> (Vec<f32>, Vec<f32>) {
    let (patch, _) = into_block(block);
    let whole = render(&patch, CONFIG, &[24_000], played);
    let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 500, 23_403], played);
    assert_eq!(whole.left, cut.left, "{what}");
    assert_eq!(whole.right, cut.right, "{what}");
    assert!(whole.left.iter().chain(&whole.right).all(|x| x.is_finite()), "{what}");
    assert!(rms(&whole.left) + rms(&whole.right) > 1e-3, "{what}: {}", rms(&whole.left));
    (whole.left, whole.right)
}

/// Every configuration of the filter block, with two filters and a waveshaper, every control
/// moved as it plays, is the same whatever the host's blocks.
#[test]
fn the_filter_block_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::filter_block::Configuration;
    use calmsynth_dsp::surge::filter_types::fut;
    use calmsynth_dsp::surge::waveshapers::Shape;
    use calmsynth_engine::modules::SurgeFilterBlock as B;
    for configuration in Configuration::ALL {
        let mut block = B { configuration, shape: Shape::Soft, feedback: 0.4, ..B::default() };
        block.filters[0].cutoff = 20.0;
        block.filters[0].resonance = 0.4;
        block.filters[1].number = fut::COMB_POS;
        block.filters[1].resonance = 0.5;
        // The (dummy) module id the moves name is the block's, the second module added.
        let (_, id) = into_block(block);
        let played = [
            pressed(0, 48),
            moved(3_001, id, B::CUTOFF_1, -10.0),
            moved(5_000, id, B::CUTOFF_2, 12.0),
            moved(7_000, id, B::FEEDBACK, 0.9),
            moved(9_003, id, B::BALANCE, -0.5),
            moved(11_000, id, B::DRIVE, 12.0),
            moved(12_000, id, B::PAN, 0.4),
            moved(13_000, id, B::WIDTH, 0.8),
            moved(14_000, id, B::RESONANCE_2, 0.95),
            pressed(15_000, 55),
            moved(17_000, id, B::GAIN, 0.5),
            released(20_000, 48),
        ];
        let (left, right) = block_plays_alike(block, &played, &format!("{configuration:?}"));
        if matches!(configuration, Configuration::Stereo | Configuration::Wide) {
            assert_ne!(left, right, "{configuration:?}");
        }
    }
}

/// Every one of Surge's filter types, at each place in the block, plays the same whatever the
/// host's blocks, heard and finite.
#[test]
fn every_filter_type_plays_in_the_filter_block() {
    use calmsynth_dsp::surge::filter_block::Configuration;
    use calmsynth_dsp::surge::filter_types::{MENU, subtypes_of};
    use calmsynth_engine::modules::SurgeFilterBlock as B;
    for surge_type in &MENU[1..] {
        let last = subtypes_of(surge_type.number).len() - 1;
        let mut block = B { configuration: Configuration::Serial2, feedback: 0.3, ..B::default() };
        block.filters[0].number = surge_type.number;
        block.filters[0].subtype = last;
        block.filters[0].cutoff = 15.0;
        block.filters[0].resonance = 0.5;
        block.filters[1].number = surge_type.number;
        block.filters[1].cutoff = 25.0;
        let (_, id) = into_block(block);
        let played = [pressed(0, 48), moved(6_000, id, B::CUTOFF_1, -5.0), released(15_000, 48)];
        block_plays_alike(block, &played, surge_type.name);
    }
}

/// The block's filter is heard: its low pass taken down is quieter, and the gain is the level.
#[test]
fn the_filter_blocks_filter_and_gain_are_heard() {
    use calmsynth_engine::modules::SurgeFilterBlock as B;
    let level = |cutoff: f32, gain: f32| {
        let mut block = B { gain, ..B::default() };
        block.filters[0].cutoff = cutoff;
        let (patch, _) = into_block(block);
        rms(&render(&patch, CONFIG, &[24_000], &[pressed(0, 48)]).left[4_000..])
    };
    assert!(level(-30.0, 1.0) < 0.5 * level(30.0, 1.0), "{} {}", level(-30.0, 1.0), level(30.0, 1.0));
    let ratio = level(30.0, 0.5) / level(30.0, 1.0);
    assert!((ratio - 0.5).abs() < 1e-3, "{ratio}");
}

#[test]
fn the_string_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::string::{Exciter, Interpolation};
    use calmsynth_engine::modules::SurgeString as S;
    for string in [
        S::default(),
        S { exciter: Exciter::ConstantPinkNoise, two_x: true, key_track: true, compensate: true, ..S::default() },
        S {
            exciter: Exciter::BurstSweep,
            interpolation: Interpolation::Linear,
            absolute: true,
            detune: 3.0,
            ..S::default()
        },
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
    let silent =
        render(&alone(S { exciter: Exciter::AudioIn, ..S::default() }).0, CONFIG, &[24_000], &[pressed(0, 57)]).left;
    assert!(rms(&silent[2_000..]) < 1e-6, "{}", rms(&silent[2_000..]));
    let driven = with_fm(S { exciter: Exciter::AudioIn, ..S::default() }, S::AUDIO_IN);
    assert!(rms(&driven[2_000..]) > 1e-2, "{}", rms(&driven[2_000..]));
}

/// The twist oscillator, every engine: the same whatever the blocks with its controls moved, heard,
/// and finite; with the LPG and FM, and panned apart in stereo.
#[test]
fn the_twist_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeTwist as T;
    for engine in 0..16 {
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

fn lfo_with(settings: &[(&str, calmsynth_engine::settings::SettingChange)]) -> std::sync::Arc<dyn ModuleSpec> {
    let mut spec: std::sync::Arc<dyn ModuleSpec> = std::sync::Arc::new(SurgeLfo::default());
    for (name, change) in settings {
        spec = spec.with_setting(name, change).unwrap();
    }
    spec
}

/// `spec`'s output `port` straight into the output; its id.
fn lfo_alone(spec: std::sync::Arc<dyn ModuleSpec>, port: usize) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let id = patch.add_named(spec, "LFO1".into());
    let output = patch.output();
    patch.connect(id.port(port), output.port(0)).unwrap();
    (patch, id)
}

fn lfo_at(rate: f32) -> SurgeLfo {
    let mut lfo = SurgeLfo::default();
    lfo.controls.rate = rate;
    lfo
}

#[test]
fn the_lfo_is_the_same_whatever_the_blocks() {
    type L = SurgeLfo;
    let mut lfo = lfo_at(7.0);
    lfo.controls.attack = 0.05;
    let (patch, module) = lfo_alone(std::sync::Arc::new(lfo), L::LFO);
    plays_alike(
        &patch,
        &[
            pressed(0, 60),
            moved(3_000, module, L::RATE, 13.0),
            moved(7_001, module, L::DEFORM, 0.6),
            pressed(20_000, 67),
            moved(25_000, module, L::AMPLITUDE, -0.5),
            released(30_000, 60),
        ],
    );
}

#[test]
fn every_shape_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::settings::SettingChange;
    // The formula shape is silent, and left out; every other one is a scene LFO.
    for shape in 0..9 {
        let spec =
            lfo_with(&[("shape", SettingChange::Choice(shape)), ("scene LFO", SettingChange::Switch(shape % 2 == 1))]);
        let (patch, module) = lfo_alone(spec, SurgeLfo::LFO);
        let mut played: Vec<Event> =
            (0..16).map(|k| moved(0, module, SurgeLfo::step(k), (k as f32 / 8.0) - 1.0)).collect();
        played.extend([pressed(0, 60), moved(5_000, module, SurgeLfo::RATE, 9.0), released(40_000, 60)]);
        plays_alike(&patch, &played);
    }
}

#[test]
fn a_voice_lfo_begins_again_with_each_note() {
    let (patch, _) = lfo_alone(std::sync::Arc::new(lfo_at(3.0)), SurgeLfo::LFO);
    let out = render(&patch, CONFIG, &[48_000], &[pressed(0, 60), released(20_000, 60), pressed(24_000, 64)]).left;
    assert_eq!(&out[..4_000], &out[24_000..28_000]);
    assert!(rms(&out[..4_000]) > 0.1);
}

#[test]
fn the_step_sequencers_triggers_open_a_gate_for_a_block() {
    use calmsynth_engine::settings::SettingChange;
    let spec = lfo_with(&[("shape", SettingChange::Choice(7)), ("step 2 trigger", SettingChange::Choice(2))]);
    // At 15 Hz a step is 100 blocks, 3,200 samples, a little more as the rate glides to 15.
    let (patch, module) = lfo_alone(spec, SurgeLfo::AMP_TRIGGER);
    let out = render(&patch, CONFIG, &[48_000], &[pressed(0, 60), moved(0, module, SurgeLfo::RATE, 15.0)]).left;
    let open: Vec<usize> = (1..out.len()).filter(|&i| out[i] > 0.5 && out[i - 1] < 0.5).collect();
    // Once round the 16 steps is more than a second: one opening, as step 2 begins.
    assert_eq!(open.len(), 1, "{open:?}");
    let at = open[0];
    assert!((at as i64 - 3_200).abs() <= 160, "{at}");
    assert!(out[at..at + 32].iter().all(|&x| x == 1.0));
    assert_eq!(out[at + 32], 0.0);
}

#[test]
fn splitting_and_removing_mseg_segments_keeps_their_rests() {
    use calmsynth_engine::settings::{Reshape, SettingChange};
    let spec = lfo_with(&[("shape", SettingChange::Choice(8))]);
    let (mut patch, module) = lfo_alone(spec, SurgeLfo::LFO);
    patch.set_rest(module.port(SurgeLfo::level(3)), -0.25).unwrap();
    calmsynth_engine::gestures::reshape(&mut patch, module, Reshape::Split(1)).unwrap();
    let inputs = patch.spec(module).unwrap().inputs();
    assert_eq!(inputs[SurgeLfo::level(4)].rest, -0.25);
    // Segment 1 ran from 1 to 0.5, its control 0.8 putting it 0.9 of the way at halfway.
    assert!((inputs[SurgeLfo::level(2)].rest - 0.55).abs() < 1e-5, "{}", inputs[SurgeLfo::level(2)].rest);
    plays_alike(&patch, &[pressed(0, 60), moved(0, module, SurgeLfo::RATE, 4.0), released(30_000, 60)]);
    calmsynth_engine::gestures::reshape(&mut patch, module, Reshape::Remove(2)).unwrap();
    let inputs = patch.spec(module).unwrap().inputs();
    assert_eq!(inputs[SurgeLfo::level(3)].rest, -0.25);
    assert_eq!(inputs.len(), SurgeLfo::level(4));
}

use calmsynth_engine::modules::{LegacyLadder, SurgeComb, SurgeFilter, SurgeSampleAndHold, VintageLadder};
use calmsynth_engine::modules::{
    Oscillator, SurgeClassic, SurgeEnvelopeModule, SurgeLfo, SurgeWaveshaper, SurgeWavetable,
};
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, ModuleSpec, Played};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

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
    let plain =
        render(&alone(SurgeClassic { retrigger: true, ..SurgeClassic::default() }).0, CONFIG, &[24_000], &played).left;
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
    let (patch, module) = alone(S {
        wide: true,
        voices: 4,
        retrigger: true,
        shape: 5,
        low_cut_on: true,
        high_cut_on: true,
        ..S::default()
    });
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

/// A Surge filter after the classic oscillator's saw; the patch, and the filter's id.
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

/// Every type and subtype of the filter XT plays the same whatever the blocks, its cutoff and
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
        let (patch, module) =
            through(LegacyLadder { subtype, cutoff: 10.0, resonance: 0.3, ..LegacyLadder::default() });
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

/// The comb XT, positive and negative, half and all wet, plays the same whatever the blocks, its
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

/// The sample and hold XT plays the same whatever the blocks, its cutoff and resonance moved as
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

#[test]
fn the_window_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::SurgeWindow;
    type W = SurgeWindow;
    let table = calmsynth_dsp::wavetable::Wavetable::from_harmonics(4, |frame, h| 1.0 / (h as f32 + frame as f32));
    let mut made = W::new(std::sync::Arc::new(table), "made");
    (made.voices, made.wide, made.retrigger, made.low_cut_on, made.high_cut_on) = (3, true, true, true, true);
    let (patch, module) = alone(made);
    let (left, right) = plays_alike(
        &patch,
        &[
            pressed(0, 60),
            moved(3_000, module, W::MORPH, 0.7),
            moved(7_001, module, W::FORMANT, 7.0),
            moved(11_000, module, W::LOW_CUT, 300.0),
            moved(15_000, module, W::HIGH_CUT, 3000.0),
            pressed(20_000, 67),
            released(30_000, 60),
            moved(33_000, module, W::DETUNE, 40.0),
        ],
    );
    assert_ne!(left, right);
}

#[test]
fn the_modern_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::modern::Multitype;
    use calmsynth_engine::modules::SurgeModern;
    type M = SurgeModern;
    for (sub, multitype) in [(false, Multitype::Triangle), (true, Multitype::Sine)] {
        let (patch, module) = alone(M { wide: true, voices: 4, retrigger: true, sub, multitype, ..M::default() });
        let (left, right) = plays_alike(
            &patch,
            &[
                pressed(0, 60),
                moved(3_000, module, M::PULSE, 0.7),
                moved(7_001, module, M::SYNC, 19.0),
                moved(11_000, module, M::THIRD, 0.4),
                moved(15_000, module, M::DETUNE, 60.0),
                pressed(20_000, 67),
                released(30_000, 60),
                moved(33_000, module, M::WIDTH, 0.1),
            ],
        );
        assert_ne!(left, right);
    }
}

#[test]
fn the_alias_oscillator_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::alias::Wave;
    use calmsynth_engine::modules::SurgeAlias;
    type A = SurgeAlias;
    for wave in [Wave::Ramp, Wave::Noise, Wave::AliasMem, Wave::Additive, Wave::Tx4] {
        let (patch, module) = alone(A { wide: true, voices: 3, retrigger: true, wave, ..A::default() });
        let (left, right) = plays_alike(
            &patch,
            &[
                pressed(0, 60),
                moved(3_000, module, A::WRAP, 0.3),
                moved(7_001, module, A::MASK, 0.4),
                moved(11_000, module, A::THRESHOLD, 0.2),
                moved(15_000, module, A::BITCRUSH, 4.5),
                pressed(20_000, 67),
                released(30_000, 60),
                moved(33_000, module, A::DETUNE, 60.0),
            ],
        );
        assert_ne!(left, right, "{wave:?}");
    }
}

/// The Audio In shape plays its audio in input: silent in, a constant out; a sound in, a sound.
#[test]
fn the_alias_oscillators_audio_in_is_heard() {
    use calmsynth_dsp::surge::alias::Wave;
    use calmsynth_engine::modules::SurgeAlias;
    let played = [pressed(0, 57)];
    let (mut patch, module) = alone(SurgeAlias { retrigger: true, wave: Wave::AudioIn, ..SurgeAlias::default() });
    let quiet = render(&patch, CONFIG, &[24_000], &played).left;
    let source = patch.add(Oscillator::ratio(1.37));
    patch.connect(source.port(0), module.port(SurgeAlias::AUDIO_IN)).unwrap();
    let fed = render(&patch, CONFIG, &[24_000], &played).left;
    let spread = |x: &[f32]| {
        x[12_000..].iter().fold(f32::MIN, |a, &b| a.max(b)) - x[12_000..].iter().fold(f32::MAX, |a, &b| a.min(b))
    };
    assert!(spread(&quiet) < 1e-3, "{}", spread(&quiet));
    assert!(spread(&fed) > 0.1, "{}", spread(&fed));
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

/// An oscillator into the waveshaper, which goes to the output; the waveshaper's id.
fn shaped(waveshaper: SurgeWaveshaper) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let source = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let id = patch.add(waveshaper);
    let output = patch.output();
    patch.connect(source.port(0), id.port(SurgeWaveshaper::AUDIO)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

/// Every shape of the waveshaper, its drive moved as it plays, is the same whatever the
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

/// A Surge filter port, played with its cutoff and resonance moved as it plays, and with them at
/// their extremes, is the same whatever the blocks, finite, and heard.
fn a_filter_plays_alike(filter: impl ModuleSpec + Clone + 'static) {
    let (patch, id) = through(filter);
    plays_alike(
        &patch,
        &[
            pressed(0, 48),
            moved(4_000, id, 1, 32.0),
            moved(9_001, id, 2, 0.9),
            pressed(14_000, 60),
            moved(20_000, id, 1, 90.0),
            moved(26_000, id, 2, 1.0),
            moved(30_000, id, 1, -14.0),
            released(36_000, 48),
        ],
    );
}

#[test]
fn the_obxd_filters_are_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::{ObxdFilter, ObxdPoles};
    for (poles, modes) in [(ObxdPoles::Twelve, 5), (ObxdPoles::TwentyFour, 6), (ObxdPoles::Xpander, 15)] {
        for mode in 0..modes {
            a_filter_plays_alike(ObxdFilter { mode, morph: 0.4, ..ObxdFilter::new(poles) });
        }
    }
    a_filter_plays_alike(ObxdFilter { pushed: true, ..ObxdFilter::new(ObxdPoles::Twelve) });
}

#[test]
fn the_warp_filters_are_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::warp::Warp;
    use calmsynth_engine::modules::WarpFilter;
    for warp in [Warp::Cutoff, Warp::Resonance] {
        for response in 0..5 {
            for (stages, saturator) in [(1, 0), (4, 1), (2, 2)] {
                a_filter_plays_alike(WarpFilter { response, stages, saturator, ..WarpFilter::new(warp) });
            }
        }
    }
}

#[test]
fn the_tri_pole_is_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::TriPoleFilter;
    for mode in 0..4 {
        for output in 0..3 {
            a_filter_plays_alike(TriPoleFilter { mode, output, ..TriPoleFilter::default() });
        }
    }
}

#[test]
fn the_cytomic_filters_are_the_same_whatever_the_blocks() {
    use calmsynth_engine::modules::{CascadeSvfFilter, FastSvfFilter};
    for response in 0..9 {
        a_filter_plays_alike(FastSvfFilter { response, gain: 6.0, ..FastSvfFilter::default() });
    }
    for response in 0..6 {
        for (driven, compensated) in [(false, false), (true, false), (false, true), (true, true)] {
            a_filter_plays_alike(CascadeSvfFilter { response, driven, compensated, ..CascadeSvfFilter::default() });
        }
    }
}

/// Two classic oscillators a fifth apart into an combinator of `mode`; the combinator's id.
fn combined(mode: calmsynth_dsp::surge::combinator::Mode) -> (Document, ModuleId) {
    use calmsynth_engine::modules::SurgeCombinator as C;
    let mut patch = Document::new();
    let one = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let two = patch.add(SurgeClassic { retrigger: true, pitch: 7.0, ..SurgeClassic::default() });
    let id = patch.add(C { mode, ..C::default() });
    let output = patch.output();
    patch.connect(one.port(0), id.port(C::AUDIO_1)).unwrap();
    patch.connect(two.port(0), id.port(C::AUDIO_2)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

/// Every mode of the combinator, its level moved as it plays, is the same whatever the host's
/// blocks, heard, and finite; and the modes differ from one another.
#[test]
fn the_combinator_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::combinator::Mode;
    use calmsynth_engine::modules::SurgeCombinator as C;
    let mut heard = Vec::new();
    for mode in Mode::ALL {
        let (patch, module) = combined(mode);
        let (left, _) = plays_alike(
            &patch,
            &[
                pressed(0, 48),
                moved(5_001, module, C::LEVEL, 0.3),
                pressed(12_000, 55),
                released(20_000, 48),
                moved(30_000, module, C::LEVEL, 0.9),
            ],
        );
        heard.push(left);
    }
    // A legacy mode and its correction may agree on some sounds; the rest differ.
    let alike = (0..heard.len())
        .flat_map(|i| (i + 1..heard.len()).map(move |j| (i, j)))
        .filter(|&(i, j)| difference(&heard[i], &heard[j]) < 1.0)
        .count();
    assert!(alike <= 2, "{alike}");
}

/// The noise XT, both generators, mono and stereo, its colour and level moved as it plays, is the
/// same whatever the host's blocks, heard, and finite; stereo's sides differ and mono's do not.
#[test]
fn the_noise_is_the_same_whatever_the_blocks() {
    use calmsynth_dsp::surge::noise::Generator;
    use calmsynth_engine::modules::SurgeNoise as N;
    for generator in [Generator::Legacy, Generator::Tilt] {
        for stereo in [false, true] {
            let (patch, module) = alone(N { generator, stereo, ..N::default() });
            let (left, right) = plays_alike(
                &patch,
                &[
                    pressed(0, 48),
                    moved(5_001, module, N::COLOUR, -0.8),
                    pressed(12_000, 55),
                    moved(15_000, module, N::LEVEL, 0.4),
                    released(20_000, 48),
                    moved(25_000, module, N::COLOUR, 0.9),
                ],
            );
            assert_eq!(left == right, !stereo, "{generator:?}");
        }
    }
}

/// The low cut takes a low sine away and leaves a high one, more so at a steeper slope, and is
/// the same whatever the host's blocks with its frequency moved.
#[test]
fn the_low_cut_cuts_the_lows() {
    use calmsynth_engine::modules::SurgeLowCut as L;
    let through = |slope: usize, ratio: f64| {
        let mut patch = Document::new();
        let sine = patch.add(Oscillator::ratio(ratio));
        let id = patch.add(L { slope, frequency: 400.0 });
        let output = patch.output();
        patch.connect(sine.port(0), id.port(L::AUDIO)).unwrap();
        patch.connect(id.port(0), output.port(0)).unwrap();
        rms(&render(&patch, CONFIG, &[24_000], &[pressed(0, 45)]).left[12_000..])
    };
    // The note is 110 Hz, nearly two octaves below the corner: one stage takes it to about 0.066,
    // four to 2e-5; at 32 times the note nothing is taken.
    let plain = through(0, 32.0);
    assert!(through(0, 1.0) < 0.12 * plain, "{} against {plain}", through(0, 1.0));
    assert!(through(3, 1.0) < 0.001 * plain, "{} against {plain}", through(3, 1.0));
    let mut patch = Document::new();
    let source = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let id = patch.add(L { slope: 2, frequency: 200.0 });
    let output = patch.output();
    patch.connect(source.port(0), id.port(L::AUDIO)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    plays_alike(&patch, &[pressed(0, 40), moved(7_001, id, L::FREQUENCY, 800.0), released(20_000, 40)]);
}

/// The hard clip holds a sound within 8, or 1, and leaves what is within alone.
#[test]
fn the_hard_clip_holds_the_limit() {
    use calmsynth_engine::modules::{Gain, SurgeHardClip as H};
    for (zero_dbfs, limit) in [(false, 8.0f32), (true, 1.0)] {
        let mut patch = Document::new();
        let saw = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
        let gain = patch.add(Gain { amplitude: 100.0 });
        let id = patch.add(H { zero_dbfs });
        let output = patch.output();
        patch.connect(saw.port(0), gain.port(0)).unwrap();
        patch.connect(gain.port(0), id.port(H::AUDIO)).unwrap();
        patch.connect(id.port(0), output.port(0)).unwrap();
        let out = render(&patch, CONFIG, &[12_000], &[pressed(0, 45)]).left;
        let peak = out.iter().fold(0.0f32, |p, x| p.max(x.abs()));
        assert_eq!(peak, limit);
    }
}

/// Twist's harmonics, timbre, morph, and aux mix are labelled and described for each engine, as
/// Surge labels them, the aux mix by its mode; their names, which patches and the host keep, stay.
#[test]
fn twists_controls_are_labelled_by_their_engine() {
    use calmsynth_engine::modules::SurgeTwist;
    use calmsynth_engine::settings::SettingChange;
    let labelled = |engine: usize, pan: usize| {
        let twist = SurgeTwist::default()
            .with_setting("engine", &SettingChange::Choice(engine))
            .unwrap()
            .with_setting("aux mode", &SettingChange::Choice(pan))
            .unwrap();
        twist.inputs()[SurgeTwist::HARMONICS..=SurgeTwist::AUX_MIX]
            .iter()
            .map(|input| (input.name, input.label, input.about))
            .collect::<Vec<_>>()
    };
    let waveforms = labelled(0, 0);
    let names: Vec<_> = waveforms.iter().map(|(name, ..)| *name).collect();
    assert_eq!(names, ["harmonics", "timbre", "morph", "aux mix"]);
    let labels: Vec<_> = waveforms.iter().map(|(_, label, _)| *label).collect();
    assert_eq!(labels, ["detune", "square shape", "saw shape", "sync mix"]);
    assert_eq!(
        labelled(5, 1).iter().map(|(_, label, _)| *label).collect::<Vec<_>>(),
        ["bank", "morph X", "morph Y", "lo-fi pan"]
    );
    for engine in 0..16 {
        let controls = labelled(engine, 0);
        assert!(controls.iter().all(|(name, label, about)| name.len() > 0 && label.len() > 0 && about.len() > 40));
        assert!(controls[3].2.starts_with("AUX here is"));
    }
}
