//! Smart poly glide: a chord's notes take the voices of the chord before and glide them.

use calmsynth_dsp::pitch::frequency_of_key;
use calmsynth_engine::modules::{Oscillator, SummedVoices};
use calmsynth_engine::polyphony::{Glide, GlideBy, PolyGlide, SmartGlide};
use calmsynth_engine::{Document, Engine, EngineConfig, Event, Planner, Played};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 0.8 },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

/// Eight voices of a sine each into the summed voices, with a release hold of 50 ms (2400
/// samples) and a glide of 0.1 s (4800 samples, 150 chunks), smart glide as `mode` with a window
/// of 50 ms: a chord played from 0 is open until 2400, and one from 2500 takes its voices, held
/// until 3400 by the release hold.
fn patch(mode: SmartGlide) -> Document {
    let mut patch = Document::new();
    patch.set_voices(8).unwrap();
    let sine = patch.add(Oscillator::ratio(1.0));
    let sum = patch.add(SummedVoices { amplitude: 0.2 });
    let output = patch.output();
    patch.connect(sine.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    patch.set_release_hold(0.05).unwrap();
    patch
        .set_glide(Glide {
            by: GlideBy::Time,
            time: 0.1,
            rate: 24.0,
            ..Glide::default()
        })
        .unwrap();
    patch
        .set_poly_glide(PolyGlide { mode, window: 0.05 })
        .unwrap();
    patch
}

/// An engine playing `played` on the patch up to sample `until`.
fn played(patch: &Document, played: &[Event], until: usize) -> Engine {
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(patch));
    let mut events: Vec<Event> = played.iter().filter(|event| event.at < until).copied().collect();
    events.sort_by_key(|event| event.at);
    engine.process(&events, &mut vec![0.0; until], &mut vec![0.0; until]);
    engine
}

/// The key each voice plays, by the voice's number.
fn keys(engine: &Engine) -> Vec<(usize, u8)> {
    engine.voices_sounding().map(|(voice, key, _, _)| (voice, key)).collect()
}

fn semitones(frequency: f64) -> f64 {
    12.0 * (frequency / 440.0).log2() + 69.0
}

#[test]
fn a_chord_takes_the_voices_of_the_chord_before_and_glides_them() {
    let patch = patch(SmartGlide::Retarget);
    let playing = [
        pressed(0, 60),
        pressed(0, 64),
        released(1000, 60),
        released(1000, 64),
        pressed(2500, 62),
        pressed(2600, 67),
    ];
    // Halfway: each voice between where it was and where it is going.
    let halfway = played(&patch, &playing, 2600 + 2400);
    let pitches: Vec<(usize, u8, f64)> = halfway
        .voices_sounding()
        .map(|(voice, key, frequency, _)| (voice, key, semitones(frequency)))
        .collect();
    assert_eq!(pitches.len(), 2, "no voice more: {pitches:?}");
    assert_eq!((pitches[0].0, pitches[0].1), (0, 62));
    assert_eq!((pitches[1].0, pitches[1].1), (1, 67));
    assert!((pitches[0].2 - 61.0).abs() < 0.1, "{pitches:?}");
    assert!((pitches[1].2 - 65.5).abs() < 0.1, "{pitches:?}");
    // Arrived, exactly; and the old keys' releases, heard at 3400, let neither go.
    let arrived = played(&patch, &playing, 2600 + 4800 + 64);
    let frequencies: Vec<f64> = arrived.voices_sounding().map(|(_, _, f, _)| f).collect();
    assert_eq!(frequencies, [frequency_of_key(62), frequency_of_key(67)]);
}

#[test]
fn retargeting_pairs_the_chord_so_far_again_and_nearest_takes_for_good() {
    // Voices at 60 and 64; notes at 63 and then 65.
    let playing = [
        pressed(0, 60),
        pressed(0, 64),
        released(1000, 60),
        released(1000, 64),
        pressed(2500, 63),
        pressed(2600, 65),
    ];
    let retargeting = played(&patch(SmartGlide::Retarget), &playing, 3000);
    assert_eq!(keys(&retargeting), [(0, 63), (1, 65)], "no voices crossing");
    let nearest = played(&patch(SmartGlide::Nearest), &playing, 3000);
    assert_eq!(keys(&nearest), [(0, 65), (1, 63)], "63 took the nearest, 64's voice");
}

#[test]
fn a_note_beyond_the_voices_of_the_chord_before_joins_when_the_glides_have_arrived() {
    let patch = patch(SmartGlide::Retarget);
    let playing = [
        pressed(0, 60),
        released(1000, 60),
        pressed(2500, 62),
        pressed(2510, 65),
    ];
    let gliding = played(&patch, &playing, 2500 + 2400);
    assert_eq!(keys(&gliding), [(0, 62)], "65 waits");
    let arrived = played(&patch, &playing, 2500 + 4800 + 64);
    let sounding: Vec<(usize, u8, f64, bool)> = arrived.voices_sounding().collect();
    assert_eq!(sounding.len(), 2, "{sounding:?}");
    assert_eq!((sounding[1].1, sounding[1].2), (65, frequency_of_key(65)), "at its own pitch");
}

#[test]
fn voices_of_the_chord_before_not_taken_are_let_go_when_their_hold_is_over() {
    let patch = patch(SmartGlide::Retarget);
    let playing = [
        pressed(0, 60),
        pressed(0, 64),
        pressed(0, 67),
        released(1000, 60),
        released(1000, 64),
        released(1000, 67),
        pressed(2500, 62),
    ];
    assert_eq!(played(&patch, &playing, 3000).voices_sounding().count(), 3);
    // The releases are heard at 3400; with nothing to hold them, the voices end at the next chunk.
    assert_eq!(keys(&played(&patch, &playing, 3500)), [(0, 62)]);
}

#[test]
fn from_silence_smart_glide_sounds_as_none() {
    let playing = [pressed(0, 60), pressed(5, 64), pressed(9, 67), released(3000, 64)];
    let smart = render(&patch(SmartGlide::Retarget), CONFIG, &[6000], &playing).both();
    let none = render(&patch(SmartGlide::Off), CONFIG, &[6000], &playing).both();
    assert_same_bits(&smart, &none);
}

#[test]
fn a_voice_released_by_the_notes_held_limit_is_not_taken() {
    let mut patch = patch(SmartGlide::Nearest);
    patch.set_held(Some(2)).unwrap();
    // From silence, three notes start; the third releases the first, held longest.
    let playing = [pressed(0, 60), pressed(5, 64), pressed(9, 67), pressed(3000, 61)];
    let engine = played(&patch, &playing, 3100);
    let sounding: Vec<(usize, u8, f64, bool)> = engine.voices_sounding().collect();
    // 61 is nearest 60, but 60 was released, and with nothing to hold it has ended: 61 takes
    // 64's voice.
    assert!(sounding.iter().all(|&(voice, _, _, _)| voice != 0), "{sounding:?}");
    assert!(sounding.iter().any(|&(voice, key, _, _)| (voice, key) == (1, 61)), "{sounding:?}");
}

#[test]
fn a_key_still_held_keeps_its_note_while_voices_let_go_are_taken() {
    // 64 stays down; 60 and 67 are let go, their releases held back, and 65 and 69 are played.
    // 64 is the nearest to 65, but its key is still held, so its note stays in the new chord.
    let playing = [
        pressed(0, 60),
        pressed(0, 64),
        pressed(0, 67),
        released(1000, 60),
        released(1000, 67),
        pressed(2500, 65),
        pressed(2600, 69),
    ];
    let retargeting = played(&patch(SmartGlide::Retarget), &playing, 3000);
    assert_eq!(keys(&retargeting), [(0, 65), (1, 64), (2, 69)]);
    let nearest = played(&patch(SmartGlide::Nearest), &playing, 3000);
    assert_eq!(keys(&nearest), [(0, 69), (1, 64), (2, 65)]);
}

#[test]
fn with_every_key_still_held_the_chord_takes_them() {
    // Played legato with no key let go yet: the chord takes the keys still down.
    let playing = [
        pressed(0, 60),
        pressed(0, 64),
        pressed(2500, 62),
        pressed(2600, 67),
        released(2700, 60),
        released(2700, 64),
    ];
    let engine = played(&patch(SmartGlide::Retarget), &playing, 3000);
    assert_eq!(keys(&engine), [(0, 62), (1, 67)]);
}

#[test]
fn smart_glide_bends_by_the_glides_curve() {
    // 60's voice taken by 64 at 2500, gliding 150 chunks from the chunk at 2528: on the 75th,
    // at 4896, it is the curve's halfway of the way, and it arrives exactly.
    let mut patch = patch(SmartGlide::Retarget);
    patch.set_glide(Glide { halfway: 0.2, ..patch.glide() }).unwrap();
    let playing = [pressed(0, 60), released(1000, 60), pressed(2500, 64)];
    let halfway = played(&patch, &playing, 4897);
    let pitches: Vec<f64> = halfway.voices_sounding().map(|(_, _, frequency, _)| semitones(frequency)).collect();
    assert_eq!(pitches.len(), 1);
    assert!((pitches[0] - 60.8).abs() < 1e-6, "{pitches:?}");
    let arrived = played(&patch, &playing, 2528 + 150 * 32);
    let frequencies: Vec<f64> = arrived.voices_sounding().map(|(_, _, f, _)| f).collect();
    assert_eq!(frequencies, [frequency_of_key(64)]);
}
