//! Voices: which modules have one for every note, what passes between those and the rest, when a
//! voice begins and ends, and when an envelope begins again.

use calmsynth_engine::modules::{Envelope, Gain, Multiply, Retrigger, Sine};
use calmsynth_engine::{
    Document, EditError, Engine, EngineConfig, Event, Planner, Played, Voicing,
};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    let velocity = 0.8;
    Event {
        at,
        played: Played::Pressed { key, velocity },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
}

fn envelope(retrigger: Retrigger) -> Envelope {
    Envelope {
        attack: 0.005,
        decay: 0.01,
        sustain: 0.5,
        release: 0.01,
        retrigger,
    }
}

/// An oscillator for every voice, straight to the output.
fn bare_patch() -> Document {
    let mut patch = Document::new();
    let oscillator = patch.add(Sine::ratio(1.0));
    patch
        .connect(oscillator.port(0), patch.output().port(0))
        .unwrap();
    patch
}

/// An oscillator and an envelope for every voice, and one slow oscillator for the whole patch
/// that bends the phase of them all.
fn shaped_patch() -> Document {
    let mut patch = Document::new();
    let wobble = patch.add(Sine::hertz(6.0));
    let depth = patch.add(Gain { amount: 0.05 });
    let oscillator = patch.add(Sine::ratio(1.0));
    let envelope = patch.add(envelope(Retrigger::EveryNote));
    let shaped = patch.add(Multiply);
    patch.connect(wobble.port(0), depth.port(0)).unwrap();
    patch.connect(depth.port(0), oscillator.port(0)).unwrap();
    patch.connect(oscillator.port(0), shaped.port(0)).unwrap();
    patch.connect(envelope.port(0), shaped.port(1)).unwrap();
    patch
        .connect(shaped.port(0), patch.output().port(0))
        .unwrap();
    patch
}

#[test]
fn modules_start_as_their_kind_usually_is_and_the_patch_may_say_otherwise() {
    let mut patch = Document::new();
    let played = patch.add(Sine::ratio(1.0));
    let fixed = patch.add(Sine::hertz(5.0));
    assert_eq!(patch.voicing(played), Some(Voicing::PerVoice));
    assert_eq!(patch.voicing(fixed), Some(Voicing::Global));
    patch.set_voicing(fixed, Voicing::PerVoice).unwrap();
    assert_eq!(patch.voicing(fixed), Some(Voicing::PerVoice));

    let output = patch.output();
    assert_eq!(
        patch.set_voicing(output, Voicing::PerVoice),
        Err(EditError::OutputIsGlobal)
    );
    assert_eq!(patch.set_voices(0), Err(EditError::NoSuchNumberOfVoices));
    assert_eq!(patch.set_voices(65), Err(EditError::NoSuchNumberOfVoices));
    patch.set_voices(64).unwrap();
}

#[test]
fn nothing_played_is_silence() {
    let rendered = render(&shaped_patch(), CONFIG, &[1000], &[]);
    assert!(rendered.samples.iter().all(|&sample| sample == 0.0));
}

#[test]
fn a_chord_is_the_sum_of_its_notes() {
    for patch in [bare_patch(), shaped_patch()] {
        let keys = [57, 61, 64];
        let chord: Vec<Event> = keys.iter().map(|&key| pressed(100, key)).collect();
        let together = render(&patch, CONFIG, &[3000], &chord).samples;
        let apart: Vec<Vec<f32>> = keys
            .iter()
            .map(|&key| render(&patch, CONFIG, &[3000], &[pressed(100, key)]).samples)
            .collect();
        let summed: Vec<f32> = (0..3000)
            .map(|sample| (apart[0][sample] + apart[1][sample]) + apart[2][sample])
            .collect();
        assert!(together.iter().any(|&sample| sample.abs() > 0.5));
        assert_same_bits(&together, &summed);
    }
}

#[test]
fn a_voice_with_nothing_to_hold_it_ends_with_its_key() {
    let played = [pressed(0, 69), released(1000, 69)];
    let rendered = render(&bare_patch(), CONFIG, &[2000], &played).samples;
    // The key comes up at sample 1000, and the next chunk begins at 1024.
    assert!(rendered[900..1024].iter().any(|&sample| sample != 0.0));
    assert!(rendered[1024..].iter().all(|&sample| sample == 0.0));
}

#[test]
fn an_envelope_holds_its_voice_until_its_release_has_run_out() {
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(&shaped_patch()));
    let mut block = [0.0; 1000];

    engine.process(&[pressed(0, 69)], &mut block);
    assert_eq!(engine.sounding(), 1);
    engine.process(&[released(0, 69)], &mut block[..200]);
    assert_eq!(engine.sounding(), 1);
    assert!(block[..200].iter().any(|&sample| sample != 0.0));

    // A release of a hundredth of a second falls 80 dB in 640 samples.
    engine.process(&[], &mut block);
    assert_eq!(engine.sounding(), 0);
    engine.process(&[], &mut block);
    assert!(block.iter().all(|&sample| sample == 0.0));
}

#[test]
fn with_every_voice_sounding_a_new_note_takes_the_one_that_has_sounded_longest() {
    let mut patch = bare_patch();
    patch.set_voices(2).unwrap();
    let three = [pressed(0, 57), pressed(500, 61), pressed(1000, 64)];
    let two = [pressed(500, 61), pressed(1000, 64)];
    let taken = render(&patch, CONFIG, &[3000], &three).samples;
    let never_there = render(&patch, CONFIG, &[3000], &two).samples;
    assert_same_bits(&taken[1000..], &never_there[1000..]);

    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(&patch));
    engine.process(&three, &mut [0.0; 3000]);
    assert_eq!(engine.sounding(), 2);
}

/// A global envelope straight to the output, under two keys that overlap: the first held from
/// 0 to 3000, the second from 2000 to 4000.
fn global_envelope(retrigger: Retrigger) -> Vec<f32> {
    let mut patch = Document::new();
    let envelope = patch.add(envelope(retrigger));
    patch.set_voicing(envelope, Voicing::Global).unwrap();
    patch
        .connect(envelope.port(0), patch.output().port(0))
        .unwrap();
    let played = [
        pressed(0, 57),
        pressed(2000, 61),
        released(3000, 57),
        released(4000, 61),
    ];
    render(&patch, CONFIG, &[6000], &played).samples
}

#[test]
fn a_global_envelope_can_begin_again_at_every_note() {
    let level = global_envelope(Retrigger::EveryNote);
    assert!((level[1999] - 0.5).abs() < 0.01);
    assert!(level[2000..2300].iter().any(|&level| level > 0.99));
}

#[test]
fn a_global_envelope_can_begin_again_only_at_the_first_note() {
    let level = global_envelope(Retrigger::FirstNote);
    assert!((level[1999] - 0.5).abs() < 0.01);
    assert!(
        level[2000..3000]
            .iter()
            .all(|&level| level <= level.min(0.51))
    );
    assert!(
        level[2000..3000]
            .iter()
            .all(|&level| (level - 0.5).abs() < 0.01)
    );
}

#[test]
fn a_global_envelope_stays_open_while_any_key_is_held() {
    for retrigger in [Retrigger::EveryNote, Retrigger::FirstNote] {
        let level = global_envelope(retrigger);
        assert!((level[3999] - 0.5).abs() < 0.01, "{retrigger:?}");
        assert!(level[4100] < 0.4, "{retrigger:?}");
        assert_eq!(level[5999], 0.0, "{retrigger:?}");
    }
}

#[test]
fn an_oscillator_starts_its_wave_with_the_note_unless_it_runs_free() {
    let sounded = |free: bool| {
        let mut patch = Document::new();
        let oscillator = patch.add(Sine {
            free,
            ..Sine::ratio(1.0)
        });
        patch
            .connect(oscillator.port(0), patch.output().port(0))
            .unwrap();
        let played = [pressed(0, 69), released(500, 69), pressed(1111, 69)];
        render(&patch, CONFIG, &[2000], &played).samples
    };
    let (reset, free) = (sounded(false), sounded(true));
    assert_same_bits(&reset[..512], &free[..512]);
    assert_same_bits(&reset[1111..1500], &reset[..389]);
    assert!(free[1111] != 0.0);
}

#[test]
fn a_module_added_under_a_held_note_joins_it() {
    let mut patch = bare_patch();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let mut before = [0.0; 1000];
    let mut after = [0.0; 1000];
    engine.install(planner.plan(&patch));
    engine.process(&[pressed(0, 69)], &mut before);

    // The new envelope finds the gate of its voice already open, and opens.
    let envelope = patch.add(envelope(Retrigger::EveryNote));
    patch
        .connect(envelope.port(0), patch.output().port(0))
        .unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut after);

    let unedited = render(&bare_patch(), CONFIG, &[2000], &[pressed(0, 69)]).samples;
    assert_same_bits(&before, &unedited[..1000]);
    let added: Vec<f32> = (0..1000)
        .map(|at| after[at] - unedited[1000 + at])
        .collect();
    assert!(added[0] > 0.0 && added[0] < 0.01);
    assert!((added[239] - 1.0).abs() < 0.01);
    assert!((added[999] - 0.5).abs() < 0.01);
}

#[test]
fn a_change_in_the_number_of_voices_cuts_every_note_off() {
    let mut patch = bare_patch();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let mut block = [0.0; 500];
    engine.install(planner.plan(&patch));
    engine.process(&[pressed(0, 57), pressed(0, 61)], &mut block);
    assert_eq!(engine.sounding(), 2);

    patch.set_voices(8).unwrap();
    engine.install(planner.plan(&patch));
    assert_eq!(engine.sounding(), 0);
    engine.process(&[], &mut block);
    assert!(block.iter().all(|&sample| sample == 0.0));
}
