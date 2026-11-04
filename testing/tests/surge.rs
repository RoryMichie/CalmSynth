//! Surge XT's modules, ported (docs/surge.md): each played as a patch plays it, the same whatever
//! the host's blocks with its inputs moved as it plays, heard, and finite; and what each adds to
//! Surge's own behaviour beyond what its dsp tests hold (calmsynth_dsp::surge).

use calmsynth_engine::modules::{Oscillator, SurgeClassic};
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


/// A saw from the classic oscillator through `filter` into the output; the filter's id.
fn through(filter: impl ModuleSpec + 'static) -> (Document, ModuleId) {
    let mut patch = Document::new();
    let saw = patch.add(SurgeClassic { retrigger: true, ..SurgeClassic::default() });
    let id = patch.add(filter);
    let output = patch.output();
    patch.connect(saw.port(0), id.port(0)).unwrap();
    patch.connect(id.port(0), output.port(0)).unwrap();
    (patch, id)
}

/// A Surge filter port, played with its cutoff and resonance moved as it plays, and with them at
/// their extremes, is the same whatever the blocks, finite, and heard.
fn a_filter_plays_alike(filter: impl ModuleSpec + Clone + 'static) {
    let (patch, id) = through(filter);
    plays_alike(
        &patch,
        &[
            pressed(0, 48),
            moved(4_000, id, 1, 3_000.0),
            moved(9_001, id, 2, 0.9),
            pressed(14_000, 60),
            moved(20_000, id, 1, 60_000.0),
            moved(26_000, id, 2, 1.0),
            moved(30_000, id, 1, 200.0),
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
