//! Surge XT's modules, ported (docs/surge.md): each played as a patch plays it, the same whatever
//! the host's blocks with its inputs moved as it plays, heard, and finite; and what each adds to
//! Surge's own behaviour beyond what its dsp tests hold (calmsynth_dsp::surge).

use calmsynth_engine::modules::{Oscillator, SurgeClassic};
use calmsynth_engine::modules::SurgeSampleAndHold;
use calmsynth_engine::modules::SurgeComb;
use calmsynth_engine::modules::VintageLadder;
use calmsynth_engine::modules::LegacyLadder;
use calmsynth_engine::modules::SurgeFilter;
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
