//! A foley scene (docs/foley.md, section 8) neither allocates nor frees once made, played or
//! begun again, and begun again is the scene it was when it was made.

use calmsynth_dsp::foley::Bearings;
use calmsynth_dsp::foley::body::{Build, Tuning};
use calmsynth_dsp::foley::housing::Housed;
use calmsynth_dsp::foley::outdoors::Standing;
use calmsynth_dsp::foley::scene::{Curve, Kind, LEVEL, OWN, PartSpec, Place, Point, Scene, SceneSpec};
use calmsynth_dsp::material::Material;
use calmsynth_testing::allocation::measure;

const RATE: f64 = 48_000.0;

/// A part of every kind, each going and fired twice, in a housing or not, indoors or out.
fn everything(housed: bool, open: bool) -> SceneSpec {
    let parts: Vec<PartSpec> = Kind::ALL
        .iter()
        .enumerate()
        .map(|(k, kind)| {
            let mut part = PartSpec::new(*kind);
            part.housed = housed && k % 2 == 0;
            part.seed = k as u64;
            part.values[OWN] = match kind {
                Kind::Ticking => 20.0,
                Kind::Crackling | Kind::Liquid => 50.0,
                Kind::Rolling => 0.5,
                Kind::Rubbing => 0.1,
                Kind::Motor => 60.0,
                Kind::Wind => 12.0,
                _ => part.values[OWN],
            };
            if *kind == Kind::Rolling {
                part.values[OWN + 4] = 1.0;
                part.row.push(Point::sets(0.0, OWN + 6, 0.1, Curve::Straight));
                part.row.push(Point::sets(0.4, OWN + 6, 0.9, Curve::Held));
            }
            part.row.extend([Point::fires(0.05), Point::fires(0.2), Point::sets(0.1, LEVEL, -6.0, Curve::Eased)]);
            part
        })
        .collect();
    let place = if open {
        Place::Open { ground: Some(Material::Carpet), standing: Some(Standing::default()) }
    } else {
        Place::default()
    };
    let housing = housed.then(|| (Build::default(), Tuning::default(), Housed::default()));
    SceneSpec { parts, housing, place, bearings: Bearings::Compass }
}

fn play(scene: &mut Scene, samples: usize) -> Vec<[f32; 2]> {
    let mut out = vec![[0.0f32; 2]; samples];
    for frame in &mut out {
        *frame = scene.next();
    }
    out
}

#[test]
fn a_scene_played_and_begun_again_asks_nothing_of_the_allocator() {
    for (housed, open) in [(false, false), (true, true)] {
        let mut scene = Scene::new(RATE, &everything(housed, open));
        let ((), counted) = measure(|| {
            for _ in 0..3 {
                for _ in 0..24_000 {
                    std::hint::black_box(scene.next());
                }
                scene.restart();
            }
        });
        assert_eq!((counted.allocations, counted.frees), (0, 0), "housed {housed}, open {open}");
    }
}

#[test]
fn a_scene_begun_again_is_the_scene_as_it_was_made_to_the_bit() {
    for (housed, open) in [(false, false), (true, false), (false, true), (true, true)] {
        let spec = everything(housed, open);
        let mut scene = Scene::new(RATE, &spec);
        let first = play(&mut scene, 30_000);
        assert!(first.iter().any(|x| x[0] != 0.0), "it plays");
        // Begun again part of the way through, with everything in it ringing.
        scene.restart();
        assert_eq!(first, play(&mut scene, 30_000), "housed {housed}, open {open}");
        scene.restart();
        play(&mut scene, 7001);
        scene.restart();
        assert_eq!(first, play(&mut scene, 30_000), "housed {housed}, open {open}, begun again early");
        assert_eq!(first, play(&mut Scene::new(RATE, &spec), 30_000));
    }
}
