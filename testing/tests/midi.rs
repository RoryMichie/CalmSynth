//! MIDI beyond the keys: the pitch wheel bending every note by the note's bend range, the mod
//! wheel, channel pressure, and each key's pressure on the note's outputs, a random number and an
//! order for each note, the MIDI controller module, and the note timing, what a host's score says
//! of a note.

use calmsynth_engine::modules::{
    Envelope, EnvelopeMode, Gain, MidiController, NoteSignals, NoteTimingSignal, Retrigger, SummedVoices, TimingReads,
};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EditError, EngineConfig, Event, ModuleSpec, NoteTiming, Played};
use calmsynth_engine::polyphony::Polyphony;
use calmsynth_render::render;
use calmsynth_testing::assert_same_bits;

const CONFIG: EngineConfig = EngineConfig::at(48_000.0);

fn at(at: usize, played: Played) -> Event {
    Event { at, played }
}

fn pressed(when: usize, key: u8) -> Event {
    at(when, Played::Pressed { key, velocity: 1.0 })
}

fn released(when: usize, key: u8) -> Event {
    at(when, Played::Released { key })
}

/// Each voice's `port` of a note set as `note`, added up over the voices; a long envelope beside
/// it, heard at nothing, keeps a voice sounding a second after its key is up.
fn summed(note: NoteSignals, port: usize, played: &[Event], samples: usize) -> Vec<f32> {
    let mut patch = Document::new();
    let signals = patch.add(note);
    let end = patch.add(SummedVoices { amplitude: 1.0 });
    let tail = patch.add(Envelope {
        attack: 0.0,
        decay: 0.0,
        sustain: 1.0,
        release: 1.0,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: Default::default(),
    });
    let silent = patch.add(Gain { amplitude: 0.0 });
    let output = patch.output();
    patch.connect(signals.port(port), end.port(0)).unwrap();
    patch.connect(tail.port(0), silent.port(Gain::AUDIO)).unwrap();
    patch.connect(silent.port(0), end.port(0)).unwrap();
    patch.connect(end.port(0), output.port(0)).unwrap();
    render(&patch, CONFIG, &[samples], played).left
}

fn signal(port: usize, played: &[Event], samples: usize) -> Vec<f32> {
    summed(NoteSignals::default(), port, played, samples)
}

#[test]
fn the_pitch_wheel_bends_every_note_by_the_bend_range() {
    let played = [pressed(0, 69), at(100, Played::Bend { value: 0.5 }), at(200, Played::Bend { value: -1.0 })];
    let pitch = signal(NoteSignals::PITCH, &played, 300);
    assert_eq!(pitch[50], 0.0);
    assert!((pitch[150] - 1.0).abs() < 1e-5, "{}", pitch[150]);
    assert!((pitch[250] + 2.0).abs() < 1e-5, "{}", pitch[250]);
    let wide = NoteSignals { bend_range: 12.0, ..NoteSignals::default() };
    let pitch = summed(wide, NoteSignals::PITCH, &played, 300);
    assert!((pitch[150] - 6.0).abs() < 1e-4, "{}", pitch[150]);
    let bend = signal(NoteSignals::PITCH_BEND, &played, 300);
    assert_eq!((bend[50], bend[150], bend[250]), (0.0, 0.5, -1.0));
}

#[test]
fn the_bend_range_is_a_setting_of_the_note_from_0_to_48_semitones() {
    let note = NoteSignals::default();
    assert_eq!(note.bend_range(), Some(2.0));
    let wide = note.with_setting("bend range", &SettingChange::Number(24.0)).unwrap();
    assert_eq!(wide.bend_range(), Some(24.0));
    assert_eq!(note.with_setting("bend range", &SettingChange::Number(49.0)).err(), Some(EditError::OutOfRange));
    let mut patch = Document::new();
    let id = patch.add(note);
    assert_eq!(patch.bend_range(), 2.0);
    patch.replace(id, wide).unwrap();
    assert_eq!(patch.bend_range(), 24.0);
}

#[test]
fn the_mod_wheel_glides_to_its_value_and_takes_its_fine_part() {
    let wheel = |number: u8, value: u8| Played::Controller { channel: 3, number, value };
    let played = [pressed(0, 60), at(100, wheel(1, 127)), at(1000, wheel(1, 64)), at(2000, wheel(33, 127))];
    let heard = signal(NoteSignals::MOD_WHEEL, &played, 3000);
    assert_eq!(heard[50], 0.0);
    // A few milliseconds on the way, then there.
    assert!(heard[150] > 0.0 && heard[150] < 1.0, "{}", heard[150]);
    assert_eq!(heard[900], 1.0);
    assert!((heard[1900] - 64.0 / 127.0).abs() < 1e-6, "{}", heard[1900]);
    assert!((heard[2900] - (64.0 + 127.0 / 128.0) / 127.0).abs() < 1e-6, "{}", heard[2900]);
}

#[test]
fn the_mod_wheel_starts_where_the_note_says_until_it_is_moved() {
    let note = NoteSignals { wheel_start: 0.75, ..NoteSignals::default() };
    let played = [pressed(0, 60), at(1000, Played::Controller { channel: 1, number: 1, value: 0 })];
    let heard = summed(note, NoteSignals::MOD_WHEEL, &played, 2000);
    assert_eq!(heard[50], 0.75);
    assert_eq!(heard[1900], 0.0);
    // A setting from 0 to 1.
    assert!(note.with_setting("mod wheel at start", &SettingChange::Number(1.0)).is_ok());
    assert_eq!(note.with_setting("mod wheel at start", &SettingChange::Number(1.5)).err(), Some(EditError::OutOfRange));
}

#[test]
fn channel_pressure_reaches_every_note_and_key_pressure_only_its_own() {
    let played = [
        pressed(0, 60),
        pressed(0, 64),
        at(100, Played::Aftertouch { value: 0.5 }),
        at(100, Played::KeyPressure { key: 64, value: 0.25 }),
        // Pressed again, a key's pressure starts from nothing.
        released(1000, 64),
        pressed(1000, 64),
    ];
    let aftertouch = signal(NoteSignals::AFTERTOUCH, &played, 2000);
    assert_eq!(aftertouch[900], 1.0, "both notes hear it");
    let pressure = signal(NoteSignals::PRESSURE, &played, 2000);
    assert_eq!(pressure[900], 0.25, "only the one key's");
    assert_eq!(pressure[1900], 0.0);
}

#[test]
fn each_note_draws_its_own_random_number_the_same_every_time() {
    let played = [pressed(0, 60), released(100, 60), pressed(200, 62), released(300, 62)];
    let first = signal(NoteSignals::RANDOM, &played, 2000);
    let (a, b) = (first[50], first[250] - first[50]);
    assert!((-1.0..1.0).contains(&a) && (-1.0..1.0).contains(&b), "{a} {b}");
    assert_ne!(a, b);
    let again = signal(NoteSignals::RANDOM, &played, 2000);
    assert_same_bits(&first, &again);
    // A thousand notes spread over -1 to 1.
    let many: Vec<Event> = (0..1000).flat_map(|k| [pressed(2 * k, 60), released(2 * k + 1, 60)]).collect();
    let mut patch = Document::new();
    let note = patch.add(NoteSignals::default());
    patch.set_voicing(note, calmsynth_engine::Voicing::Global).unwrap();
    let output = patch.output();
    patch.connect(note.port(NoteSignals::RANDOM), output.port(0)).unwrap();
    let heard = render(&patch, CONFIG, &[2000], &many).left;
    let drawn: Vec<f32> = (0..1000).map(|k| heard[2 * k]).collect();
    let mean = drawn.iter().sum::<f32>() / 1000.0;
    assert!(mean.abs() < 0.1, "{mean}");
    assert!(drawn.iter().any(|&r| r < -0.9) && drawn.iter().any(|&r| r > 0.9));
}

#[test]
fn a_note_s_order_counts_the_keys_held_or_the_voices_sounding() {
    // Three keys in turn, all let go, and a fourth while the three ring on.
    let played = [
        pressed(0, 60),
        pressed(10, 64),
        pressed(20, 67),
        released(100, 60),
        released(100, 64),
        released(100, 67),
        pressed(200, 72),
    ];
    let held = signal(NoteSignals::ORDER, &played, 300);
    assert_eq!(held[5], 1.0);
    assert_eq!(held[50], 6.0, "1, 2, and 3");
    assert_eq!(held[250], 7.0, "the three still sounding, and the fourth from 1");
    let sounding = NoteSignals { order_sounding: true, ..NoteSignals::default() };
    let counted = summed(sounding, NoteSignals::ORDER, &played, 300);
    assert_eq!(counted[250], 10.0, "the fourth is the fourth sounding");
}

#[test]
fn a_midi_controller_follows_its_number_and_channel() {
    let heard = |controller: MidiController| {
        let mut patch = Document::new();
        let midi = patch.add(controller);
        let output = patch.output();
        patch.connect(midi.port(0), output.port(0)).unwrap();
        let cc = |channel, number, value| Played::Controller { channel, number, value };
        let played = [at(0, cc(2, 11, 127)), at(1000, cc(5, 11, 0)), at(2000, cc(5, 2, 127))];
        render(&patch, CONFIG, &[3000], &played).left
    };
    let any = heard(MidiController { number: 11, channel: None });
    assert_eq!((any[900], any[1900]), (1.0, 0.0), "the latest on any channel");
    let two = heard(MidiController { number: 11, channel: Some(2) });
    assert_eq!((two[900], two[1900]), (1.0, 1.0), "channel 2 alone");
    let breath = heard(MidiController { number: 2, channel: Some(5) });
    assert_eq!((breath[1900], breath[2900]), (0.0, 1.0));
    let spec = MidiController::default();
    let changed = spec.with_setting("controller", &SettingChange::Choice(74)).unwrap();
    let changed = changed.with_setting("channel", &SettingChange::Choice(16)).unwrap();
    let names: Vec<_> = changed.settings().into_iter().map(|s| format!("{:?}", s.value)).collect();
    assert!(names[0].contains("chosen: 74") && names[1].contains("chosen: 16"), "{names:?}");
}

/// A patch of the note timing alone, straight to the output: what is heard is what it gives,
/// the voices added.
fn note_timing(reads: TimingReads) -> Document {
    let mut patch = Document::new();
    let timing = patch.add(NoteTimingSignal { reads });
    let output = patch.output();
    patch.connect(timing.port(0), output.port(0)).unwrap();
    patch
}

fn told(when: usize, length: f32, song: f32, section: f32, next: f32) -> Event {
    at(when, Played::Timing { timing: NoteTiming { length, song, section, next } })
}

#[test]
fn note_timing_gives_each_voice_what_the_host_said_of_its_note() {
    // A minim at the start, then a quaver three minims in, a minim into its section, each said
    // just before its key: the second note takes nothing of the first's.
    let played = [
        told(0, 1.0, 0.0, 0.0, 3.0),
        pressed(0, 60),
        released(400, 60),
        told(1000, 0.25, 3.0, 1.0, 0.25),
        pressed(1000, 64),
        released(1400, 64),
    ];
    let heard = |reads| render(&note_timing(reads), CONFIG, &[2000], &played).left;
    let length = heard(TimingReads::Length);
    assert_eq!((length[10], length[1010]), (1.0, 0.25));
    let song = heard(TimingReads::Song);
    assert_eq!((song[10], song[1010]), (0.0, 3.0));
    let section = heard(TimingReads::Section);
    assert_eq!((section[10], section[1010]), (0.0, 1.0));
    let next = heard(TimingReads::Next);
    assert_eq!((next[10], next[1010]), (3.0, 0.25));

    // Two notes held together each keep their own, whatever is said after they began: the output
    // is the two added while both sound, and the second's alone once the first is let go, which
    // nothing here holds past its key.
    let together = [
        told(0, 1.0, 0.0, 0.0, 0.5),
        pressed(0, 60),
        told(100, 0.5, 0.5, 0.5, 0.5),
        pressed(100, 64),
        told(150, 2.0, 9.0, 9.0, 2.0),
        released(300, 60),
    ];
    let left = render(&note_timing(TimingReads::Length), CONFIG, &[600], &together).left;
    assert_eq!((left[50], left[200], left[500]), (1.0, 1.5, 0.5));

    // The same in any blocks.
    let whole = render(&note_timing(TimingReads::Length), CONFIG, &[600], &together);
    let cut = render(&note_timing(TimingReads::Length), CONFIG, &[1, 99, 7, 193, 300], &together);
    assert_same_bits(&whole.left, &cut.left);

    // What is not a number, or is below nothing, is nothing.
    let unsound = [told(0, f32::NAN, -1.0, f32::INFINITY, 0.5), pressed(0, 60)];
    for reads in [TimingReads::Length, TimingReads::Song, TimingReads::Section] {
        assert_eq!(render(&note_timing(reads), CONFIG, &[100], &unsound).left[50], 0.0);
    }

    let spec = NoteTimingSignal::default();
    let changed = spec.with_setting("reads", &SettingChange::Choice(3)).unwrap();
    assert!(format!("{:?}", changed.settings()[0].value).contains("chosen: 3"));
}

#[test]
fn note_timing_is_a_crotchet_at_the_start_until_a_host_says() {
    let played = [pressed(0, 60)];
    let heard = |reads| render(&note_timing(reads), CONFIG, &[100], &played).left[50];
    assert_eq!(heard(TimingReads::Length), 0.5);
    assert_eq!(heard(TimingReads::Song), 0.0);
    assert_eq!(heard(TimingReads::Section), 0.0);
    assert_eq!(heard(TimingReads::Next), 0.5);
}

/// A mono patch with glide moves its one voice to a key played legato, and the voice's note is
/// then the new note's, its timing with it; the key let go, it goes back to the note still held,
/// and that note's timing.
#[test]
fn note_timing_moves_with_a_mono_note_played_legato() {
    let mut patch = note_timing(TimingReads::Length);
    patch.set_polyphony(Polyphony::MonoGlide).unwrap();
    let played = [
        told(0, 1.0, 0.0, 0.0, 1.0),
        pressed(0, 60),
        told(200, 0.25, 1.0, 1.0, 0.25),
        pressed(200, 64),
        released(400, 64),
    ];
    let left = render(&patch, CONFIG, &[600], &played).left;
    assert_eq!((left[100], left[300], left[500]), (1.0, 0.25, 1.0));
}

#[test]
fn the_wheels_and_pressures_are_the_same_in_any_blocks() {
    let played = [
        pressed(0, 60),
        pressed(40, 64),
        at(70, Played::Bend { value: 0.3 }),
        at(90, Played::Controller { channel: 1, number: 1, value: 90 }),
        at(130, Played::Aftertouch { value: 0.7 }),
        at(150, Played::KeyPressure { key: 60, value: 0.4 }),
        released(400, 60),
        pressed(500, 67),
    ];
    for port in [
        NoteSignals::PITCH,
        NoteSignals::MOD_WHEEL,
        NoteSignals::PITCH_BEND,
        NoteSignals::AFTERTOUCH,
        NoteSignals::PRESSURE,
        NoteSignals::RANDOM,
        NoteSignals::ORDER,
    ] {
        let mut patch = Document::new();
        let note = patch.add(NoteSignals::default());
        let end = patch.add(SummedVoices { amplitude: 1.0 });
        let output = patch.output();
        patch.connect(note.port(port), end.port(0)).unwrap();
        patch.connect(end.port(0), output.port(0)).unwrap();
        let whole = render(&patch, CONFIG, &[1000], &played).left;
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 300, 603], &played).left;
        assert_same_bits(&whole, &cut);
    }
}
