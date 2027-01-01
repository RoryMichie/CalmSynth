//! Noise and sample and hold.

use calmsynth_engine::modules::{Noise, NoiseColour, Retrigger, SampleAndHold};
use calmsynth_engine::{Document, EngineConfig, Event, Played, Voicing};
use calmsynth_render::render;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn noise(colour: NoiseColour, stereo: bool, samples: usize) -> [Vec<f32>; 2] {
    let mut patch = Document::new();
    let noise = patch.add(Noise { colour, stereo });
    let output = patch.output();
    patch.connect(noise.port(0), output.port(0)).unwrap();
    let rendered = render(&patch, CONFIG, &[samples], &[pressed(0, 60)]);
    [rendered.left, rendered.right]
}

fn root_mean_square(samples: &[f32]) -> f64 {
    (samples.iter().map(|&s| f64::from(s) * f64::from(s)).sum::<f64>() / samples.len() as f64).sqrt()
}

/// How bright a noise is: the loudness of its first difference, which stresses the highs by 6 dB
/// an octave, against its own. White is the brightest, then pink, then brown.
fn high_to_low(samples: &[f32]) -> f64 {
    let difference: Vec<f32> = samples.windows(2).map(|w| w[1] - w[0]).collect();
    root_mean_square(&difference) / root_mean_square(samples)
}

#[test]
fn every_colour_is_as_loud_as_white() {
    let white = root_mean_square(&noise(NoiseColour::White, false, 480_000)[0]);
    assert!((white - 1.0 / 3f64.sqrt()).abs() < 0.01, "white {white}");
    for colour in [NoiseColour::Pink, NoiseColour::Brown] {
        let rms = root_mean_square(&noise(colour, false, 480_000)[0]);
        println!("{colour:?}: {rms}, {:.3} of white", rms / white);
        assert!((rms / white - 1.0).abs() < 0.05, "{colour:?} {rms}");
    }
}

#[test]
fn the_colours_darken_from_white_to_pink_to_brown() {
    let [white, pink, brown] = [NoiseColour::White, NoiseColour::Pink, NoiseColour::Brown]
        .map(|colour| high_to_low(&noise(colour, false, 96_000)[0]));
    assert!(white > pink && pink > brown, "{white} {pink} {brown}");
}

#[test]
fn stereo_noise_differs_between_channels_and_mono_does_not() {
    let [left, right] = noise(NoiseColour::White, true, 4800);
    assert!(left.iter().zip(&right).filter(|(l, r)| l == r).count() < 10);
    let [left, right] = noise(NoiseColour::White, false, 4800);
    assert_eq!(left, right);
}

/// White noise, one channel, at a density.
fn thinned(density: f32, samples: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let noise = patch.add(Noise { colour: NoiseColour::White, stereo: false });
    let output = patch.output();
    patch.set_rest(noise.port(Noise::DENSITY), density).unwrap();
    patch.connect(noise.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[samples], &[pressed(0, 60)]).left
}

#[test]
fn a_density_thins_the_noise_to_clicks() {
    // At 1 it is the noise of a patch that does not say, to the bit.
    assert_eq!(thinned(1.0, 4800), noise(NoiseColour::White, false, 4800)[0]);
    // At 0.01 a sample in a hundred sounds, 4800 of 480,000 give or take (a deviation of 69), and
    // those lie evenly to full scale: a mean size of a half, and some near 1.
    let sparse = thinned(0.01, 480_000);
    let sounding: Vec<f32> = sparse.iter().copied().filter(|&s| s != 0.0).collect();
    assert!((4400..5200).contains(&sounding.len()), "{}", sounding.len());
    let mean = sounding.iter().map(|s| f64::from(s.abs())).sum::<f64>() / sounding.len() as f64;
    assert!((mean - 0.5).abs() < 0.03, "{mean}");
    assert!(sounding.iter().any(|s| s.abs() > 0.95) && sounding.iter().all(|s| s.abs() <= 1.0));
    // Its loudness is the square root of the density of the whole's.
    let half = root_mean_square(&thinned(0.5, 480_000));
    assert!((half - (0.5f64 / 3.0).sqrt()).abs() < 0.01, "{half}");
    assert!(thinned(0.0, 4800).iter().all(|&s| s == 0.0));
}

fn held(frequency: f32, retrigger: Retrigger, played: &[Event], samples: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let hold = patch.add(SampleAndHold { retrigger, ..SampleAndHold::hertz(frequency) });
    patch.set_voicing(hold, Voicing::Global).unwrap();
    let output = patch.output();
    patch.connect(hold.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[samples], played).left
}

/// Where the value changes.
fn changes(samples: &[f32]) -> Vec<usize> {
    samples.windows(2).enumerate().filter(|(_, w)| w[0] != w[1]).map(|(at, _)| at + 1).collect()
}

#[test]
fn sample_and_hold_draws_frequency_times_a_second_and_holds_between() {
    // 100 Hz at 48 kHz: a new value every 480 samples, and none between.
    let samples = held(100.0, Retrigger::Never, &[pressed(0, 60)], 4800);
    let changed = changes(&samples);
    assert_eq!(changed.len(), 9, "{changed:?}");
    for pair in changed.windows(2) {
        assert!((479..=481).contains(&(pair[1] - pair[0])), "{changed:?}");
    }
    assert!(samples.iter().all(|s| (-1.0..1.0).contains(s)));
    // A negative frequency draws as often.
    assert_eq!(changes(&held(-100.0, Retrigger::Never, &[pressed(0, 60)], 4800)).len(), 9);
}

#[test]
fn sample_and_hold_draws_at_a_note_as_its_retrigger_says() {
    let played = [pressed(0, 60), pressed(1000, 64)];
    // At 1 Hz nothing is drawn by the count in 2000 samples: only a note draws.
    let every = held(1.0, Retrigger::EveryNote, &played, 2000);
    assert_eq!(changes(&every), [1000]);
    let first = held(1.0, Retrigger::FirstNote, &played, 2000);
    assert!(changes(&first).is_empty());
    let never = held(1.0, Retrigger::Never, &played, 2000);
    assert!(changes(&never).is_empty());
}

#[test]
fn two_electra_noises_in_a_patch_play_noise_of_their_own() {
    use calmsynth_engine::modules::electra::ElectraNoiseModule;
    // White, each alone and the two together: noise of their own adds 3 dB, the same noise 6.
    let heard = |count: usize| {
        let mut patch = Document::new();
        let output = patch.output();
        for _ in 0..count {
            let noise = patch.add(ElectraNoiseModule { colour: 0, ..ElectraNoiseModule::default() });
            patch.connect(noise.port(0), output.port(0)).unwrap();
        }
        root_mean_square(&render(&patch, CONFIG, &[96_000], &[pressed(0, 60)]).left)
    };
    let louder = 20.0 * (heard(2) / heard(1)).log10();
    assert!((louder - 3.01).abs() < 0.3, "{louder}");
}
