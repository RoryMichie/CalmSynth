//! Voices: which modules have one for every note, what passes between those and the rest, when a
//! voice begins and ends, and when an envelope begins again.

use calmsynth_engine::modules::{
    Envelope, EnvelopeCurves, EnvelopeMode, Gain, NoteSignals, Oscillator, Retrigger, SummedVoices,
};
use calmsynth_engine::polyphony::{OldNotes, fade_gain};
use calmsynth_engine::{Document, Engine, EngineConfig, Event, ModuleSpec, Planner, Played, Voicing, random_of};
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn pressed(at: usize, key: u8) -> Event {
    let velocity = 0.8;
    Event { at, played: Played::Pressed { key, velocity } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

fn envelope(retrigger: Retrigger) -> Envelope {
    Envelope {
        attack: 0.005,
        decay: 0.01,
        sustain: 0.5,
        release: 0.01,
        retrigger,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    }
}

fn is_silent(samples: &[f32]) -> bool {
    samples.iter().all(|&sample| sample == 0.0)
}

/// An oscillator for every voice, straight to the output.
fn bare_patch() -> Document {
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator::ratio(1.0));
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    patch
}

/// A voice as Rory set it out: two oscillators an octave apart, the upper one turned down, both
/// into the gain that ends the voice, which an envelope modifies. One slow oscillator for the
/// whole patch bends the phase of them all. `quieter` is what the gain that turns the upper
/// oscillator down is told to be.
fn voice_patch(quieter: Voicing) -> Document {
    let mut patch = Document::new();
    let wobble = patch.add(Oscillator::hertz(6.0));
    let oscillator = patch.add(Oscillator::ratio(1.0));
    let octave = patch.add(Oscillator::ratio(2.0));
    let turned_down = patch.add(Gain { amplitude: 0.25 });
    let envelope = patch.add(envelope(Retrigger::EveryNote));
    let end = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.set_voicing(turned_down, quieter).unwrap();
    for bent in [oscillator, octave] {
        patch.modulate(wobble.port(0), bent.port(Oscillator::PHASE), -0.05, 0.05).unwrap();
    }
    patch.connect(octave.port(0), turned_down.port(0)).unwrap();
    patch.connect(oscillator.port(0), end.port(0)).unwrap();
    patch.connect(turned_down.port(0), end.port(0)).unwrap();
    patch.connect(envelope.port(0), end.port(SummedVoices::AMPLITUDE)).unwrap();
    patch.connect(end.port(0), output.port(0)).unwrap();
    patch
}

/// A chord, and each of its notes by itself added together.
fn together_and_apart(patch: &Document) -> (Vec<f32>, Vec<f32>) {
    let keys = [57, 61, 64];
    let chord: Vec<Event> = keys.iter().map(|&key| pressed(100, key)).collect();
    let together = render(patch, CONFIG, &[3000], &chord).both();
    let apart: Vec<Vec<f32>> =
        keys.iter().map(|&key| render(patch, CONFIG, &[3000], &[pressed(100, key)]).both()).collect();
    let summed = (0..together.len()).map(|sample| (apart[0][sample] + apart[1][sample]) + apart[2][sample]).collect();
    (together, summed)
}

#[test]
fn nothing_played_is_silence() {
    let rendered = render(&voice_patch(Voicing::Follow), CONFIG, &[1000], &[]);
    assert!(is_silent(&rendered.both()));
}

#[test]
fn a_chord_is_the_sum_of_its_notes() {
    for patch in [bare_patch(), voice_patch(Voicing::Follow)] {
        let (together, apart) = together_and_apart(&patch);
        assert!(together.iter().any(|&sample| sample.abs() > 0.5));
        assert_same_bits(&together, &apart);
    }
}

/// The sum's own minimixer in use, its input turned down or moved by a modulation for every
/// voice, as velocity: the chord is still its notes added together. Until 10 December 2026 a
/// chord of n notes was n times as loud again, sixteen times one note for four (Rory heard it
/// as clicks and "an extra sum somewhere" in a sampler whose velocity went to the sum's input).
#[test]
fn a_chord_is_the_sum_of_its_notes_with_the_sums_minimixer_in_use() {
    use calmsynth_engine::minimixer::Role;
    let mut patch = voice_patch(Voicing::Follow);
    let sum = patch.modules().find(|(_, spec)| spec.sums_voices()).map(|(id, _)| id).unwrap();
    let port = patch.module(sum).unwrap().minimixer().unwrap().port(Role::InputAmplitude).unwrap();
    patch.set_rest(sum.port(port), 0.5).unwrap();
    assert!(patch.minimixer_in_use(sum).is_some());
    let (together, apart) = together_and_apart(&patch);
    assert!(together.iter().any(|&sample| sample.abs() > 0.25));
    for (sample, (&chord, &notes)) in together.iter().zip(&apart).enumerate() {
        assert!((chord - notes).abs() < 1e-4, "sample {sample}: the chord {chord}, its notes {notes}");
    }
    // And the reference, which plays a sample at a time, agrees.
    let chord: Vec<Event> = [57, 61, 64].iter().map(|&key| pressed(100, key)).collect();
    let [left, right] = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 3000, &chord);
    let planned = render(&patch, CONFIG, &[3000], &chord);
    assert_same_bits(&planned.left, &left);
    assert_same_bits(&planned.right, &right);
}

#[test]
fn a_gain_told_to_be_global_before_the_sum_gives_one_signal_which_the_sum_adds_once() {
    // The fault Rory heard in the first chords example: told to be global, the gain hears every
    // voice's upper oscillator at once, and until 4 October 2026 gave the lot to every voice, so
    // that a chord was louder than its notes added together. What it gives is one signal, and
    // the sum now adds one signal once (Document::connections_played): the chord is its notes
    // added together again, to within the order of the adding.
    let (together, apart) = together_and_apart(&voice_patch(Voicing::Global));
    assert!(together.iter().any(|&sample| sample.abs() > 0.5));
    for (sample, (&chord, &notes)) in together.iter().zip(&apart).enumerate() {
        assert!((chord - notes).abs() < 1e-4, "sample {sample}: the chord {chord}, its notes {notes}");
    }
}

/// An oscillator for all voices connected to the summed voices' sound is one signal, and the
/// sum adds it once, as it is: the same with three keys down, with one, and with none, where
/// until 4 October 2026 every sounding voice heard it and the sum added it once for each, so
/// that it was silent with no key down and three times as loud under a chord (Rory: the voice
/// sum's job is not to multiply, the rule for the whole engine).
#[test]
fn sound_for_all_voices_into_the_sum_is_added_once_whatever_is_played() {
    let mut patch = Document::new();
    let drone = patch.add(Oscillator::hertz(220.0));
    patch.set_voicing(drone, Voicing::Global).unwrap();
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(drone.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    let none = render(&patch, CONFIG, &[3000], &[]).both();
    assert!(none.iter().any(|&sample| sample.abs() > 0.5), "it does not sound with no key down");
    let one = render(&patch, CONFIG, &[3000], &[pressed(100, 57)]).both();
    let chord: Vec<Event> = [57, 61, 64].iter().map(|&key| pressed(100, key)).collect();
    let three = render(&patch, CONFIG, &[3000], &chord).both();
    assert_same_bits(&none, &one);
    assert_same_bits(&none, &three);
}

/// A drone for all voices into a sum whose amplitude and dB rest as given, the sum into the
/// output; with the patch, the drone and the sum.
fn drone_into_the_sum(amplitude: f32, db: f32) -> (Document, calmsynth_engine::ModuleId, calmsynth_engine::ModuleId) {
    let mut patch = Document::new();
    let drone = patch.add(Oscillator::hertz(220.0));
    patch.set_voicing(drone, Voicing::Global).unwrap();
    let sum = patch.add(SummedVoices { amplitude });
    patch.set_rest(sum.port(SummedVoices::DB), db).unwrap();
    patch.connect(drone.port(0), sum.port(SummedVoices::AUDIO)).unwrap();
    patch.connect(sum.port(0), patch.output().port(0)).unwrap();
    (patch, drone, sum)
}

/// Sound that is already one signal goes through the sum's amplitude and dB, once: a drone into
/// a sum at a quarter and 6 dB down is the drone times a quarter times half, whatever is played,
/// where until 27 November 2026 the sum's gain did not touch it (Rory: "it should still 'go
/// through' the voice sum (the amplitude and db values, if they are there), it just shouldn't get
/// any louder if it's already one thing").
#[test]
fn sound_for_all_voices_goes_through_the_sums_gain_once() {
    let (plain, _, _) = drone_into_the_sum(1.0, 0.0);
    let (turned_down, _, _) = drone_into_the_sum(0.25, -6.0);
    let as_it_is = render(&plain, CONFIG, &[3000], &[]).both();
    let chord: Vec<Event> = [57, 61, 64].iter().map(|&key| pressed(100, key)).collect();
    let gain = 0.25 * 10f32.powf(-6.0 / 20.0);
    for played in [Vec::new(), vec![pressed(100, 57)], chord] {
        let heard = render(&turned_down, CONFIG, &[3000], &played).both();
        assert!(heard.iter().any(|&sample| sample.abs() > 0.05));
        for (n, (&heard, &plain)) in heard.iter().zip(&as_it_is).enumerate() {
            assert!((heard - plain * gain).abs() < 1e-6, "sample {n}: {heard} beside {}", plain * gain);
        }
    }
    // As the reference has it, and the same in any blocks.
    let played = [pressed(100, 57), pressed(700, 64), released(1500, 57)];
    let engine = render(&turned_down, CONFIG, &[64; 40], &played);
    let cut = render(&turned_down, CONFIG, &[1, 31, 33, 7, 500, 64, 3, 997, 924], &played);
    assert_same_bits(&engine.both(), &cut.both());
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&turned_down, CONFIG, 2560, &played);
    assert_same_bits(&engine.left, &reference[0]);
}

/// With an envelope on the sum's amplitude, such sound follows the newest voice's: nothing
/// before a note, the envelope's shape while one sounds, and nothing once the last has ended.
/// And a rest set while playing reaches it as it reaches the voices.
#[test]
fn sound_for_all_voices_follows_the_newest_voices_amplitude() {
    let (mut patch, _, sum) = drone_into_the_sum(1.0, 0.0);
    let shaped = patch.add(envelope(Retrigger::EveryNote));
    patch.modulate(shaped.port(0), sum.port(SummedVoices::AMPLITUDE), 0.0, 1.0).unwrap();
    let combines = patch.connections().find(|(_, c)| c.to == sum.port(SummedVoices::AMPLITUDE)).unwrap();
    patch.set_combines(combines.0, calmsynth_engine::Combines::Multiplies).unwrap();
    let played = [pressed(1000, 57), released(3000, 57)];
    let out = render(&patch, CONFIG, &[64; 100], &played);
    let most = |from: usize, to: usize| out.left[from..to].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert_eq!(most(0, 1000), 0.0, "before the note");
    assert!(most(1500, 3000) > 0.3 && most(1500, 3000) < 0.7, "held at the sustain: {}", most(1500, 3000));
    assert_eq!(most(5000, 6400), 0.0, "after the note has ended");
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 6400, &played);
    assert_same_bits(&out.left, &reference[0]);
    // A rest set while playing: the drone falls to a half with the sum's amplitude.
    let (patch, _, sum) = drone_into_the_sum(1.0, 0.0);
    let set = [Event { at: 0, played: Played::Rest { input: sum.port(SummedVoices::AMPLITUDE), value: 0.5 } }];
    let out = render(&patch, CONFIG, &[64; 100], &set);
    let late = out.left[4800..6400].iter().fold(0.0f32, |m, s| m.max(s.abs()));
    assert!((late - 0.5).abs() < 0.02, "{late}");
    let reference = calmsynth_testing::reference::render_one_sample_at_a_time(&patch, CONFIG, 6400, &set);
    assert_same_bits(&out.left, &reference[0]);
}

/// A patch saved before the sum's gain touched such sound is made what it played: the drone
/// straight to what the sum fed, as loud as it was whatever the sum's amplitude.
#[test]
fn a_patch_kept_past_its_sum_sounds_as_it_did() {
    let (mut patch, drone, sum) = drone_into_the_sum(0.25, -6.0);
    let (plain, _, _) = drone_into_the_sum(1.0, 0.0);
    patch.keep_past_the_sums();
    let output = patch.output();
    assert!(patch.connections().any(|(_, c)| c.from.module == drone && c.to.module == output));
    assert!(!patch.connections().any(|(_, c)| c.from.module == drone && c.to.module == sum));
    let kept = render(&patch, CONFIG, &[3000], &[pressed(100, 57)]).both();
    let was = render(&plain, CONFIG, &[3000], &[pressed(100, 57)]).both();
    assert_same_bits(&kept, &was);
}

#[test]
fn a_voice_with_nothing_to_hold_it_ends_with_its_key() {
    let played = [pressed(0, 69), released(1000, 69)];
    let rendered = render(&bare_patch(), CONFIG, &[2000], &played);
    // The key comes up at sample 1000, and the next chunk begins at 1024.
    for channel in [rendered.left, rendered.right] {
        assert!(!is_silent(&channel[900..1024]));
        assert!(is_silent(&channel[1024..]));
    }
}

#[test]
fn an_envelope_holds_its_voice_until_its_release_has_run_out() {
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(&voice_patch(Voicing::Follow)));
    let (mut left, mut right) = ([0.0; 1000], [0.0; 1000]);

    engine.process(&[pressed(0, 69)], &mut left, &mut right);
    assert_eq!(engine.sounding(), 1);
    engine.process(&[released(0, 69)], &mut left[..200], &mut right[..200]);
    assert_eq!(engine.sounding(), 1);
    assert!(!is_silent(&left[..200]));

    // A release of a hundredth of a second falls 80 dB in 640 samples.
    engine.process(&[], &mut left, &mut right);
    assert_eq!(engine.sounding(), 0);
    engine.process(&[], &mut left, &mut right);
    assert!(is_silent(&left) && is_silent(&right));
}

#[test]
fn fading_out_with_every_voice_sounding_the_note_that_has_sounded_longest_fades_in_the_fade_time() {
    let mut patch = bare_patch();
    patch.set_voices(2).unwrap();
    patch.set_old_notes(Some(OldNotes::FadeOut));
    let three = [pressed(0, 57), pressed(500, 61), pressed(1000, 64)];
    let two = [pressed(500, 61), pressed(1000, 64)];
    let alone = render(&patch, CONFIG, &[3000], &[pressed(0, 57)]).left;
    let taken = render(&patch, CONFIG, &[3000], &three).left;
    let never_there = render(&patch, CONFIG, &[3000], &two).left;
    // 3 ms at 48 kHz: the first note down half a cosine, just below full to nothing.
    let fade = 144;
    for n in 0..fade {
        let expected = alone[1000 + n] * fade_gain(n as u32, fade as u32);
        let heard = taken[1000 + n] - never_there[1000 + n];
        assert!((heard - expected).abs() < 1e-5, "at {n}: {heard} for {expected}");
    }
    assert_same_bits(&taken[1000 + fade..], &never_there[1000 + fade..]);

    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(&patch));
    engine.process(&three, &mut [0.0; 3000], &mut [0.0; 3000]);
    assert_eq!(engine.sounding(), 2, "the faded note is let go");
}

#[test]
fn ringing_out_a_note_taken_from_full_voices_is_let_go_as_its_key_would_be() {
    // Two voices, three keys: the first is let go when the third comes, and rings out through
    // its release beside the others as if its key had come up then.
    let mut patch = voice_patch(Voicing::Follow);
    patch.set_voices(2).unwrap();
    assert_eq!(patch.old_notes(), OldNotes::RingOut);
    let taken = render(&patch, CONFIG, &[4000], &[pressed(0, 57), pressed(500, 61), pressed(1000, 64)]).both();
    let by_hand = [pressed(0, 57), pressed(500, 61), released(1000, 57), pressed(1000, 64)];
    assert_same_bits(&taken, &render(&patch, CONFIG, &[4000], &by_hand).both());
}

#[test]
fn fading_out_every_note_ringing_fades_when_a_note_begins() {
    // A note let go and ringing in its release fades out in the fade time when the next begins.
    let mut patch = voice_patch(Voicing::Follow);
    patch.set_old_notes(Some(OldNotes::FadeOut));
    let played = [pressed(0, 57), released(500, 57), pressed(510, 61)];
    let both = render(&patch, CONFIG, &[2000], &played).left;
    let ringing = render(&patch, CONFIG, &[2000], &played[..2]).left;
    let second = render(&patch, CONFIG, &[2000], &[pressed(510, 61)]).left;
    for n in 0..144usize {
        let expected = ringing[510 + n] * fade_gain(n as u32, 144);
        assert!((both[510 + n] - second[510 + n] - expected).abs() < 1e-5, "at {n}");
    }
    assert_same_bits(&both[700..], &second[700..]);
}

#[test]
fn a_note_beyond_those_held_releases_the_one_held_longest_as_its_key_would() {
    let unlimited = voice_patch(Voicing::Follow);
    let mut one_held = unlimited.clone();
    one_held.set_held(Some(1)).unwrap();
    let held = render(&one_held, CONFIG, &[4000], &[pressed(0, 57), pressed(1000, 61)]).both();
    let by_hand = [pressed(0, 57), released(1000, 57), pressed(1000, 61)];
    assert_same_bits(&held, &render(&unlimited, CONFIG, &[4000], &by_hand).both());
    // The first note rings out through its release, and is not cut.
    let second_alone = render(&unlimited, CONFIG, &[4000], &[pressed(1000, 61)]).both();
    assert!(held[1000..1300].iter().zip(&second_alone[1000..1300]).any(|(a, b)| a != b));
}

#[test]
fn more_notes_taken_at_once_than_there_are_spares_cuts_the_one_fading_longest() {
    let mut patch = bare_patch();
    patch.set_voices(1).unwrap();
    patch.set_old_notes(Some(OldNotes::FadeOut));
    patch.set_spares(4).unwrap();
    let played: Vec<Event> = (0..8u8).map(|n| pressed(10 * usize::from(n), 50 + n)).collect();
    let mut engine = Engine::new();
    engine.install(Planner::new(CONFIG).plan(&patch));
    let (mut left, mut right) = (vec![0.0; 100], vec![0.0; 100]);
    engine.process(&played, &mut left, &mut right);
    assert!(left.iter().all(|sample| sample.is_finite()));
    assert_eq!(engine.sounding(), 1 + 4);
    engine.process(&[], &mut [0.0; 1000], &mut [0.0; 1000]);
    assert_eq!(engine.sounding(), 1, "every taken note has faded and gone");
}

/// A global envelope straight to the output, under two keys that overlap: the first held from
/// 0 to 3000, the second from 2000 to 4000.
fn global_envelope(retrigger: Retrigger) -> Vec<f32> {
    let mut patch = Document::new();
    let envelope = patch.add(envelope(retrigger));
    let output = patch.output();
    patch.set_voicing(envelope, Voicing::Global).unwrap();
    patch.connect(envelope.port(0), output.port(0)).unwrap();
    let played = [pressed(0, 57), pressed(2000, 61), released(3000, 57), released(4000, 61)];
    render(&patch, CONFIG, &[6000], &played).left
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
    assert!(level[2000..3000].windows(2).all(|pair| pair[1] <= pair[0]));
    assert!(level[2000..3000].iter().all(|&level| (level - 0.5).abs() < 0.01));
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
        let oscillator = patch.add(Oscillator {
            retrigger: if free { Retrigger::Never } else { Retrigger::EveryNote },
            ..Oscillator::ratio(1.0)
        });
        let output = patch.output();
        patch.connect(oscillator.port(0), output.port(0)).unwrap();
        let played = [pressed(0, 69), released(500, 69), pressed(1111, 69)];
        render(&patch, CONFIG, &[2000], &played).left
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
    let (mut before, mut after, mut right) = ([0.0; 1000], [0.0; 1000], [0.0; 1000]);
    engine.install(planner.plan(&patch));
    engine.process(&[pressed(0, 69)], &mut before, &mut right);

    // The new envelope finds the gate of its voice already open, and opens.
    let envelope = patch.add(envelope(Retrigger::EveryNote));
    let output = patch.output();
    patch.connect(envelope.port(0), output.port(0)).unwrap();
    engine.install(planner.plan(&patch));
    engine.process(&[], &mut after, &mut right);

    let unedited = render(&bare_patch(), CONFIG, &[2000], &[pressed(0, 69)]).left;
    assert_same_bits(&before, &unedited[..1000]);
    let added: Vec<f32> = (0..1000).map(|at| after[at] - unedited[1000 + at]).collect();
    assert!(added[0] > 0.0 && added[0] < 0.01);
    assert!((added[239] - 1.0).abs() < 0.01);
    assert!((added[999] - 0.5).abs() < 0.01);
}

#[test]
fn a_change_in_the_number_of_voices_cuts_every_note_off() {
    let mut patch = bare_patch();
    let mut planner = Planner::new(CONFIG);
    let mut engine = Engine::new();
    let (mut left, mut right) = ([0.0; 500], [0.0; 500]);
    engine.install(planner.plan(&patch));
    engine.process(&[pressed(0, 57), pressed(0, 61)], &mut left, &mut right);
    assert_eq!(engine.sounding(), 2);

    patch.set_voices(8).unwrap();
    engine.install(planner.plan(&patch));
    assert_eq!(engine.sounding(), 0);
    engine.process(&[], &mut left, &mut right);
    assert!(is_silent(&left) && is_silent(&right));
}

#[test]
fn the_note_module_sends_each_voice_s_own_velocity_gate_and_key() {
    let signal = |port: usize, voicing: Voicing| {
        let mut patch = Document::new();
        let note = patch.add(NoteSignals::default());
        patch.set_voicing(note, voicing).unwrap();
        let end = patch.add(SummedVoices { amplitude: 1.0 });
        let output = patch.output();
        let heard = if voicing == Voicing::PerVoice {
            patch.connect(note.port(port), end.port(0)).unwrap();
            end
        } else {
            note
        };
        let from = if voicing == Voicing::PerVoice { 0 } else { port };
        patch.connect(heard.port(from), output.port(0)).unwrap();
        let played = [
            Event { at: 0, played: Played::Pressed { key: 69, velocity: 0.25 } },
            Event { at: 100, played: Played::Pressed { key: 81, velocity: 0.5 } },
            released(200, 69),
        ];
        render(&patch, CONFIG, &[300], &played).left
    };
    // Per voice, summed: each voice's own, added.
    let velocity = signal(NoteSignals::VELOCITY, Voicing::PerVoice);
    assert_eq!((velocity[50], velocity[150]), (0.25, 0.75));
    let gate = signal(NoteSignals::GATE, Voicing::PerVoice);
    assert_eq!((gate[150], gate[250]), (2.0, 1.0));
    let key = signal(NoteSignals::KEY, Voicing::PerVoice);
    assert_eq!((key[50], key[150]), (0.0, 12.0));
    // Global: the note most lately pressed, and a gate open while any key is held.
    let velocity = signal(NoteSignals::VELOCITY, Voicing::Global);
    assert_eq!((velocity[50], velocity[150]), (0.25, 0.5));
    let gate = signal(NoteSignals::GATE, Voicing::Global);
    assert_eq!(gate[250], 1.0);
}

/// What the note's random output, or its second, gives at sample 50 of each of four notes, a
/// note to every 100 samples, each let go before the next; the engine given `time_seed`.
fn randoms(port: usize, note: NoteSignals, time_seed: u64) -> Vec<f32> {
    let mut patch = Document::new();
    let note = patch.add(note);
    let sum = patch.add(SummedVoices { amplitude: 1.0 });
    let output = patch.output();
    patch.connect(note.port(port), sum.port(0)).unwrap();
    patch.connect(sum.port(0), output.port(0)).unwrap();
    let played: Vec<Event> = (0..4u8)
        .flat_map(|n| {
            let at = usize::from(n) * 100;
            [Event { at, played: Played::Pressed { key: 60 + n, velocity: 1.0 } }, released(at + 90, 60 + n)]
        })
        .collect();
    let mut engine = Engine::new();
    engine.set_time_seed(time_seed);
    engine.install(Planner::new(CONFIG).plan(&patch));
    let (mut left, mut right) = (vec![0.0; 400], vec![0.0; 400]);
    engine.process(&played, &mut left, &mut right);
    (0..4).map(|n| left[n * 100 + 50]).collect()
}

/// The note's random values (engine/src/modules/core/note.rs): fixed, the same at every load from the
/// patch's seed, seed 0 drawing what there was before seeds; by time, from the number the plugin
/// gives the engine; and a second value apart from the first.
#[test]
fn the_notes_random_values_follow_the_seed() {
    let plain = NoteSignals::default();
    let before: Vec<f32> = (0..4).map(random_of).collect();
    let at_zero = randoms(NoteSignals::RANDOM, plain, 12345);
    assert_eq!(at_zero, before, "seed 0, fixed, draws as before and pays no heed to the clock");
    let seven = NoteSignals { seed: 7, ..plain };
    let at_seven = randoms(NoteSignals::RANDOM, seven, 0);
    assert_ne!(at_seven, before);
    assert_eq!(at_seven, randoms(NoteSignals::RANDOM, seven, 99));
    let by_time = NoteSignals { seed_by_time: true, ..plain };
    let first = randoms(NoteSignals::RANDOM, by_time, 1);
    assert_eq!(first, randoms(NoteSignals::RANDOM, by_time, 1));
    assert_ne!(first, randoms(NoteSignals::RANDOM, by_time, 2));
    let second = randoms(NoteSignals::RANDOM_2, plain, 0);
    assert_ne!(second, before);
    assert!(second.iter().chain(&before).all(|value| (-1.0..=1.0).contains(value)));
    use calmsynth_engine::settings::SettingChange;
    assert!(plain.with_setting("seed", &SettingChange::Number(1.5)).is_err());
    assert!(plain.with_setting("seed", &SettingChange::Number(-1.0)).is_err());
    assert!(plain.with_setting("seed", &SettingChange::Number(42.0)).is_ok());
}

/// A modulation from every voice into a global module brings the newest sounding voice's value,
/// not the voices summed: what moves one thing for the whole patch is one value, as Serum,
/// Vital, and Phase Plant have it, and a sum grew with every note held (an imported preset's LFO
/// on its EQ's gain, 16 LU louder under a chord of three). Sound into a global module is still
/// the sum.
#[test]
fn a_modulation_from_every_voice_into_a_global_module_brings_the_newest_voice() {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let gain = patch.add(Gain { amplitude: 1.0 });
    patch.set_voicing(gain, Voicing::Global).unwrap();
    patch.set_rest(gain.port(Gain::AUDIO), 1.0).unwrap();
    patch.modulate(note.port(NoteSignals::VELOCITY), gain.port(Gain::AMPLITUDE), 0.0, 1.0).unwrap();
    let output = patch.output();
    patch.connect(gain.port(0), output.port(0)).unwrap();
    let pressed_at = |at: usize, key: u8, velocity: f32| Event { at, played: Played::Pressed { key, velocity } };
    let played = [
        pressed_at(0, 69, 0.25),
        pressed_at(100, 81, 0.5),
        pressed_at(200, 57, 0.125),
        released(300, 57),
        released(400, 69),
        released(400, 81),
    ];
    let heard = render(&patch, CONFIG, &[600], &played).left;
    // Each newest in turn; the newest let go and ended, the newest still sounding; then none.
    assert_eq!((heard[50], heard[150], heard[250], heard[350], heard[500]), (0.25, 0.5, 0.125, 0.5, 0.0));
}

/// A global oscillator at a fixed frequency, which goes back to its start as `retrigger` says,
/// with a key pressed at 0, another at 300 while the first is held, both released at 600, and a
/// key pressed again at 1111.
fn global_oscillator(retrigger: Retrigger) -> Vec<f32> {
    let mut patch = Document::new();
    let oscillator = patch.add(Oscillator { retrigger, ..Oscillator::hertz(100.0) });
    patch.set_voicing(oscillator, Voicing::Global).unwrap();
    let output = patch.output();
    patch.connect(oscillator.port(0), output.port(0)).unwrap();
    let played = [pressed(0, 60), pressed(300, 64), released(600, 60), released(600, 64), pressed(1111, 60)];
    render(&patch, CONFIG, &[2000], &played).left
}

#[test]
fn a_global_oscillator_goes_back_to_its_start_with_every_note_the_first_note_or_never() {
    let (never, every, first) = (
        global_oscillator(Retrigger::Never),
        global_oscillator(Retrigger::EveryNote),
        global_oscillator(Retrigger::FirstNote),
    );
    // All three start together.
    assert_same_bits(&never[..300], &every[..300]);
    assert_same_bits(&first[..300], &every[..300]);
    // Every note starts the wave again at the second key; the first note does not, as a key
    // was held; free running never does.
    assert_same_bits(&every[300..600], &every[..300]);
    assert_same_bits(&first[300..600], &never[300..600]);
    assert!(every[300..600] != never[300..600]);
    // At the key pressed with none held, the first note starts it again too.
    assert_same_bits(&first[1111..1400], &every[..289]);
    assert!(never[1111..1400] != every[..289]);
}

#[test]
fn a_release_held_back_is_heard_as_the_key_coming_up_so_much_later() {
    let plain = voice_patch(Voicing::Follow);
    let mut holding = plain.clone();
    holding.set_release_hold(0.05).unwrap();
    // 50 ms at 48 kHz is 2400 samples.
    let held = render(&holding, CONFIG, &[64; 100], &[pressed(0, 57), released(1000, 57)]).both();
    let later = render(&plain, CONFIG, &[6400], &[pressed(0, 57), released(3400, 57)]).both();
    assert_same_bits(&held, &later);
}

#[test]
fn a_key_pressed_again_while_its_release_is_held_back_is_released_first() {
    let plain = voice_patch(Voicing::Follow);
    let mut holding = plain.clone();
    holding.set_release_hold(0.05).unwrap();
    let played = [pressed(0, 57), released(1000, 57), pressed(2000, 57), released(3000, 57)];
    let held = render(&holding, CONFIG, &[8000], &played).both();
    let by_hand = [pressed(0, 57), released(2000, 57), pressed(2000, 57), released(5400, 57)];
    assert_same_bits(&held, &render(&plain, CONFIG, &[8000], &by_hand).both());
}

fn pedal(at: usize, down: bool) -> Event {
    Event { at, played: Played::Pedal { down } }
}

#[test]
fn a_release_under_the_pedal_is_heard_when_the_pedal_comes_up() {
    let patch = voice_patch(Voicing::Follow);
    let under = [pedal(0, true), pressed(0, 57), released(1000, 57), pedal(3400, false)];
    let held = render(&patch, CONFIG, &[64; 100], &under).both();
    let later = render(&patch, CONFIG, &[6400], &[pressed(0, 57), released(3400, 57)]).both();
    assert_same_bits(&held, &later);
    // Two keys kept come up together, in the order of their keys, as one pressed then does.
    let two =
        [pedal(0, true), pressed(0, 60), pressed(0, 57), released(500, 60), released(1000, 57), pedal(2000, false)];
    let by_hand = [pressed(0, 60), pressed(0, 57), released(2000, 57), released(2000, 60)];
    assert_same_bits(
        &render(&patch, CONFIG, &[100; 40], &two).both(),
        &render(&patch, CONFIG, &[4000], &by_hand).both(),
    );
}

#[test]
fn a_key_pressed_again_under_the_pedal_is_released_first() {
    let patch = voice_patch(Voicing::Follow);
    let played =
        [pedal(0, true), pressed(0, 57), released(1000, 57), pressed(2000, 57), pedal(3000, false), released(3500, 57)];
    let by_hand = [pressed(0, 57), released(2000, 57), pressed(2000, 57), released(3500, 57)];
    assert_same_bits(
        &render(&patch, CONFIG, &[8000], &played).both(),
        &render(&patch, CONFIG, &[8000], &by_hand).both(),
    );
}

#[test]
fn the_pedal_with_nothing_to_keep_changes_nothing() {
    let patch = voice_patch(Voicing::Follow);
    let pedalled = [
        pedal(0, false),
        pressed(0, 57),
        pedal(500, true),
        pedal(600, true),
        pedal(800, false),
        released(1000, 57),
        pedal(1500, false),
    ];
    assert_same_bits(
        &render(&patch, CONFIG, &[4000], &pedalled).both(),
        &render(&patch, CONFIG, &[4000], &[pressed(0, 57), released(1000, 57)]).both(),
    );
}

#[test]
fn a_release_held_back_and_due_under_the_pedal_is_kept() {
    let plain = voice_patch(Voicing::Follow);
    let mut holding = plain.clone();
    holding.set_release_hold(0.05).unwrap();
    // Due at 3400, under the pedal, so heard at 5000.
    let played = [pressed(0, 57), pedal(500, true), released(1000, 57), pedal(5000, false)];
    assert_same_bits(
        &render(&holding, CONFIG, &[8000], &played).both(),
        &render(&plain, CONFIG, &[8000], &[pressed(0, 57), released(5000, 57)]).both(),
    );
}

#[test]
fn the_note_module_says_while_the_pedal_is_down() {
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    let output = patch.output();
    patch.connect(note.port(NoteSignals::PEDAL), output.port(0)).unwrap();
    let played = [pressed(0, 57), pedal(100, true), pedal(300, false), released(400, 57)];
    let left = render(&patch, CONFIG, &[500], &played).left;
    assert!(left[..100].iter().all(|&s| s == 0.0));
    assert!(left[100..300].iter().all(|&s| s == 1.0));
    assert!(left[300..500].iter().all(|&s| s == 0.0));
}

#[test]
fn in_a_mono_patch_a_key_pressed_within_the_hold_is_legato() {
    use calmsynth_engine::polyphony::Polyphony;
    let mut plain = voice_patch(Voicing::Follow);
    plain.set_polyphony(Polyphony::MonoGlide).unwrap();
    let mut holding = plain.clone();
    holding.set_release_hold(0.05).unwrap();
    let detached = [pressed(0, 57), released(1000, 57), pressed(1500, 60), released(3000, 60)];
    let overlapping = [pressed(0, 57), pressed(1500, 60), released(1500, 57), released(5400, 60)];
    let held = render(&holding, CONFIG, &[6000], &detached).both();
    assert_same_bits(&held, &render(&plain, CONFIG, &[6000], &overlapping).both());
}

#[test]
fn an_envelope_told_to_begins_again_when_its_note_glides() {
    use calmsynth_engine::polyphony::Polyphony;
    // An envelope straight to the output, attack 48 samples, decay 480 to half, in a mono patch
    // with glide; the second key pressed while the first is held, legato.
    let level = |on_glide: bool| {
        let mut patch = Document::new();
        patch.set_polyphony(Polyphony::MonoGlide).unwrap();
        let shape =
            Envelope { attack: 0.001, hold: 0.0, retrigger_on_glide: on_glide, ..envelope(Retrigger::EveryNote) };
        let envelope = patch.add(shape);
        let output = patch.output();
        patch.connect(envelope.port(0), output.port(0)).unwrap();
        render(&patch, CONFIG, &[4000], &[pressed(0, 57), pressed(2000, 60)]).left
    };
    let (carries_on, begins_again) = (level(false), level(true));
    assert_same_bits(&carries_on[..2000], &begins_again[..2000]);
    assert!(carries_on[2000..2200].iter().all(|&level| (level - 0.5).abs() < 0.01));
    assert!(begins_again[2000..2200].iter().any(|&level| level > 0.99));
}

fn note_on(at: usize, key: u8, note: u32) -> Event {
    Event { at, played: Played::PressedNote { key, velocity: 0.8, note } }
}

fn note_off(at: usize, key: u8, note: u32) -> Event {
    Event { at, played: Played::ReleasedNote { key, note } }
}

/// Two renderings added together, sample by sample.
fn added(one: &[f32], other: &[f32]) -> Vec<f32> {
    one.iter().zip(other).map(|(a, b)| a + b).collect()
}

fn assert_close(heard: &[f32], wanted: &[f32]) {
    assert!(wanted.iter().any(|&sample| sample.abs() > 0.25));
    for (sample, (&heard, &wanted)) in heard.iter().zip(wanted).enumerate() {
        assert!((heard - wanted).abs() < 1e-4, "sample {sample}: heard {heard}, wanted {wanted}");
    }
}

/// Two notes on one key, each known by the number its host gave it (CLAP's note id): the one
/// ending lets go its own voice and leaves the other's sounding, so the two are each as it
/// would be alone. A key knows nothing of which note is which, and until 10 December 2026 the
/// first note's end let go both (Rory: "a more intimate system than midi ... so that we can
/// send note offs for our notes but not others").
#[test]
fn a_numbered_note_ending_lets_go_its_own_voice_and_not_another_on_its_key() {
    let patch = voice_patch(Voicing::Follow);
    let two = [note_on(0, 57, 1), note_on(500, 57, 2), note_off(1000, 57, 1), note_off(3000, 57, 2)];
    let first = render(&patch, CONFIG, &[6000], &[pressed(0, 57), released(1000, 57)]).both();
    let second = render(&patch, CONFIG, &[6000], &[pressed(500, 57), released(3000, 57)]).both();
    assert_close(&render(&patch, CONFIG, &[6000], &two).both(), &added(&first, &second));
    // The later note ending first leaves the earlier.
    let two = [note_on(0, 57, 1), note_on(500, 57, 2), note_off(1000, 57, 2), note_off(3000, 57, 1)];
    let first = render(&patch, CONFIG, &[6000], &[pressed(0, 57), released(3000, 57)]).both();
    let second = render(&patch, CONFIG, &[6000], &[pressed(500, 57), released(1000, 57)]).both();
    assert_close(&render(&patch, CONFIG, &[6000], &two).both(), &added(&first, &second));
    // By keys alone, the first end is the end of both.
    let keys = [pressed(0, 57), pressed(500, 57), released(1000, 57), released(3000, 57)];
    let both = added(
        &render(&patch, CONFIG, &[6000], &[pressed(0, 57), released(1000, 57)]).both(),
        &render(&patch, CONFIG, &[6000], &[pressed(500, 57), released(1000, 57)]).both(),
    );
    assert_close(&render(&patch, CONFIG, &[6000], &keys).both(), &both);
}

/// A numbered note beside the key pressed with no number, as one played by hand over one a
/// host plays: each ends by itself, whichever is first.
#[test]
fn a_numbered_note_and_its_key_pressed_with_no_number_end_apart() {
    let patch = voice_patch(Voicing::Follow);
    let short = render(&patch, CONFIG, &[6000], &[pressed(0, 57), released(1000, 57)]).both();
    let long = render(&patch, CONFIG, &[6000], &[pressed(500, 57), released(3000, 57)]).both();
    let wanted = added(&short, &long);
    let numbered_first = [note_on(0, 57, 9), pressed(500, 57), note_off(1000, 57, 9), released(3000, 57)];
    assert_close(&render(&patch, CONFIG, &[6000], &numbered_first).both(), &wanted);
    let key_first = [pressed(0, 57), note_on(500, 57, 9), released(1000, 57), note_off(3000, 57, 9)];
    assert_close(&render(&patch, CONFIG, &[6000], &key_first).both(), &wanted);
}

/// Where no two notes hold one key, a numbered note is its key going down and coming up, to
/// the bit; and so is a number that began no note, ending the key pressed with none.
#[test]
fn numbered_notes_alone_on_their_keys_are_their_keys() {
    let patch = voice_patch(Voicing::Follow);
    let numbered = [note_on(0, 57, 1), note_on(200, 61, 2), note_off(1000, 57, 1), note_off(1500, 61, 2)];
    let keys = [pressed(0, 57), pressed(200, 61), released(1000, 57), released(1500, 61)];
    let wanted = render(&patch, CONFIG, &[4000], &keys).both();
    assert_same_bits(&render(&patch, CONFIG, &[80; 50], &numbered).both(), &wanted);
    let unknown = [pressed(0, 57), pressed(200, 61), note_off(1000, 57, 77), note_off(1500, 61, 78)];
    assert_same_bits(&render(&patch, CONFIG, &[4000], &unknown).both(), &wanted);
    // The same number on another key is another note.
    let same = [note_on(0, 57, 1), note_on(200, 61, 1), note_off(1000, 57, 1), note_off(1500, 61, 1)];
    assert_same_bits(&render(&patch, CONFIG, &[4000], &same).both(), &wanted);
}

/// The one note's end is held back by the release hold, and kept under the pedal, as a key's.
#[test]
fn a_numbered_note_ending_beside_another_is_held_back_and_kept_under_the_pedal() {
    let plain = voice_patch(Voicing::Follow);
    let alone = |up: usize| render(&plain, CONFIG, &[9000], &[pressed(0, 57), released(up, 57)]).both();
    let other = |up: usize| render(&plain, CONFIG, &[9000], &[pressed(500, 57), released(up, 57)]).both();
    let two = [note_on(0, 57, 1), note_on(500, 57, 2), note_off(1000, 57, 1), note_off(4000, 57, 2)];
    // A hold of 0.05 seconds is 2400 samples.
    let mut holding = plain.clone();
    holding.set_release_hold(0.05).unwrap();
    assert_close(&render(&holding, CONFIG, &[60; 150], &two).both(), &added(&alone(3400), &other(6400)));
    // Under the pedal from 800 to 2500, the first ends as the pedal comes up.
    let pedalled = [two[0], two[1], pedal(800, true), two[2], pedal(2500, false), two[3]];
    assert_close(&render(&plain, CONFIG, &[9000], &pedalled).both(), &added(&alone(2500), &other(4000)));
    // And both: due at 3400 under the pedal, heard at 5000 when it comes up; the other's, the
    // key's own, is due at 6400, after it.
    let both = [two[0], two[1], pedal(800, true), two[2], two[3], pedal(5000, false)];
    assert_close(&render(&holding, CONFIG, &[9000], &both).both(), &added(&alone(5000), &other(6400)));
}

/// A mono patch plays the key, which is held while any note holds it: one of two notes on it
/// ending changes nothing, to the bit.
#[test]
fn in_a_mono_patch_a_key_is_held_while_any_numbered_note_holds_it() {
    use calmsynth_engine::polyphony::Polyphony;
    let mut patch = voice_patch(Voicing::Follow);
    patch.set_polyphony(Polyphony::MonoGlide).unwrap();
    let two = [note_on(0, 57, 1), note_on(500, 57, 2), note_off(1000, 57, 1), note_off(3000, 57, 2)];
    let keys = [pressed(0, 57), pressed(500, 57), released(3000, 57)];
    assert_same_bits(
        &render(&patch, CONFIG, &[6000], &two).both(),
        &render(&patch, CONFIG, &[6000], &keys).both(),
    );
}
