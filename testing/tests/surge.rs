//! Surge XT's modules, ported (docs/surge.md): each played as a patch plays it, the same whatever
//! the host's blocks with its inputs moved as it plays, heard, and finite; and what each adds to
//! Surge's own behaviour beyond what its dsp tests hold (calmsynth_dsp::surge).

use calmsynth_engine::modules::{Oscillator, SurgeClassic, SurgeLfo, SurgeWavetable};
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
    let id = patch.add_named(spec, "SXT LFO1".into());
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
        let mut played: Vec<Event> = (0..16).map(|k| moved(0, module, SurgeLfo::step(k), (k as f32 / 8.0) - 1.0)).collect();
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

