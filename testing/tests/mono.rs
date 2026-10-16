//! Mono patches: legato with glide, and retriggering (Rory, 29 September 2026); the glide's
//! curve, and gliding always.

use calmsynth_engine::modules::{Envelope, EnvelopeCurves, EnvelopeMode, NoteSignals, Retrigger};
use calmsynth_engine::polyphony::{Glide, GlideBy, Polyphony};
use calmsynth_engine::{Document, End, EngineConfig, Event, Played};
use calmsynth_render::render;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig { sample_rate: 48_000.0 };

fn pressed(at: usize, key: u8) -> Event {
    Event { at, played: Played::Pressed { key, velocity: 1.0 } }
}

fn released(at: usize, key: u8) -> Event {
    Event { at, played: Played::Released { key } }
}

fn mono(polyphony: Polyphony, glide: Glide) -> Document {
    let mut patch = Document::new();
    patch.set_polyphony(polyphony).unwrap();
    patch.set_glide(glide).unwrap();
    patch
}

fn heard(patch: &mut Document, from: End, played: &[Event], samples: usize) -> Vec<f32> {
    let output = patch.output();
    patch.connect(from, output.port(0)).unwrap();
    let left = render(patch, CONFIG, &[samples], played).left;
    // The reference agrees, bit for bit.
    let [reference, _] = render_one_sample_at_a_time(patch, CONFIG, samples, played);
    let first = left.iter().zip(&reference).position(|(a, b)| a.to_bits() != b.to_bits());
    assert!(
        first.is_none(),
        "the engine and the reference differ from {first:?}: {:?} against {:?}",
        first.map(|f| &left[f..(f + 4).min(left.len())]),
        first.map(|f| &reference[f..(f + 4).min(reference.len())])
    );
    left
}

/// Where the one voice's pitch is, gliding, in semitones from the A at 440 Hz.
fn key(polyphony: Polyphony, glide: Glide, played: &[Event], samples: usize) -> Vec<f32> {
    let mut patch = mono(polyphony, glide);
    let note = patch.add(NoteSignals::default());
    heard(&mut patch, note.port(NoteSignals::PITCH), played, samples)
}

#[test]
fn the_key_jumps_where_the_pitch_glides() {
    let played = [pressed(0, 60), pressed(1000, 72)];
    let mut patch = mono(Polyphony::MonoGlide, by_time(0.01));
    let note = patch.add(NoteSignals::default());
    let key = heard(&mut patch, note.port(NoteSignals::KEY), &played, 1600);
    assert_eq!((key[999], key[1000], key[1100]), (-9.0, 3.0, 3.0));
    let pitch = self::key(Polyphony::MonoGlide, by_time(0.01), &played, 1600);
    assert!(pitch[1100] > -9.0 && pitch[1100] < 3.0, "{}", pitch[1100]);
}

fn by_time(seconds: f64) -> Glide {
    Glide { by: GlideBy::Time, time: seconds, rate: 24.0, ..Glide::default() }
}

fn bent(seconds: f64, halfway: f64) -> Glide {
    Glide { halfway, ..by_time(seconds) }
}

fn always(seconds: f64) -> Glide {
    Glide { always: true, ..by_time(seconds) }
}

/// The glide's curve as the formula has it, worked here and not by the engine's code:
/// (e^(k u) - 1) / (e^k - 1), k = 2 ln((1 - h) / h).
fn share(u: f64, halfway: f64) -> f64 {
    let k = 2.0 * ((1.0 - halfway) / halfway).ln();
    ((k * u).exp() - 1.0) / (k.exp() - 1.0)
}

#[test]
fn a_bent_glide_follows_the_curve_and_arrives_exactly() {
    // Middle C to the C above in 0.02 s: 960 samples, 30 chunks from the chunk after the key.
    let played = [pressed(0, 60), pressed(1000, 72)];
    for halfway in [0.05, 0.2, 0.8, 0.95] {
        let key = key(Polyphony::MonoGlide, bent(0.02, halfway), &played, 3000);
        let first = 1024;
        for chunk in 0..30 {
            let expected = -9.0 + 12.0 * share((chunk + 1) as f64 / 30.0, halfway);
            let at = key[first + 32 * chunk];
            assert!((f64::from(at) - expected).abs() < 1e-3, "{halfway} at chunk {chunk}: {at} against {expected}");
        }
        // Halfway through its time it is so far of the way.
        assert!((f64::from(key[first + 32 * 14]) - (-9.0 + 12.0 * halfway)).abs() < 1e-3);
        // Arrived on the thirtieth, exactly the key, and stays.
        assert!(key[first + 29 * 32..].iter().all(|&k| k == 3.0), "{halfway}");
    }
    // Below a half it hangs back; above, it leaves at once.
    let low = key(Polyphony::MonoGlide, bent(0.02, 0.2), &played, 1600);
    let high = key(Polyphony::MonoGlide, bent(0.02, 0.8), &played, 1600);
    assert!(low[1024 + 32 * 5] < -8.0 && high[1024 + 32 * 5] > -6.0);
}

#[test]
fn a_bent_glide_by_rate_takes_the_rates_time() {
    // An octave at 24 semitones a second: half a second, 750 chunks, bent.
    let glide = Glide { by: GlideBy::Rate, rate: 24.0, ..bent(0.0, 0.25) };
    let played = [pressed(0, 60), pressed(1000, 72)];
    let key = key(Polyphony::MonoGlide, glide, &played, 1024 + 750 * 32 + 64);
    let halfway = 1024 + 374 * 32;
    assert!((f64::from(key[halfway]) - (-9.0 + 12.0 * 0.25)).abs() < 1e-3, "{}", key[halfway]);
    assert!(key[1024 + 748 * 32] < 3.0);
    assert_eq!(key[1024 + 749 * 32], 3.0);
}

#[test]
fn a_bent_glide_and_always_are_the_same_in_any_blocks() {
    let played = [
        pressed(0, 60),
        pressed(1000, 72),
        released(1500, 60),
        released(1500, 72),
        pressed(2100, 55),
        pressed(2900, 62),
    ];
    let glide = Glide { always: true, ..bent(0.02, 0.3) };
    let mut patch = mono(Polyphony::MonoGlide, glide);
    let note = patch.add(NoteSignals::default());
    let output = patch.output();
    patch.connect(note.port(NoteSignals::PITCH), output.port(0)).unwrap();
    let whole = render(&patch, CONFIG, &[4000], &played).left;
    let blocks = [1, 7, 31, 33, 100, 64, 513, 3, 1000, 2248];
    assert_eq!(blocks.iter().sum::<usize>(), 4000);
    let cut = render(&patch, CONFIG, &blocks, &played).left;
    assert!(whole.iter().zip(&cut).all(|(a, b)| a.to_bits() == b.to_bits()));
}

#[test]
fn always_glides_from_a_finished_note() {
    // Middle C let go at 500 and gone; the C above at 1000 sets out from middle C.
    let played = [pressed(0, 60), released(500, 60), pressed(1000, 72)];
    let key = key(Polyphony::MonoGlide, always(0.01), &played, 3000);
    assert_eq!(key[1000], -9.0);
    let first = 1024;
    assert!((key[first] - (-9.0 + 12.0 / 15.0)).abs() < 1e-3, "{}", key[first]);
    assert!(key[first + 14 * 32..].iter().all(|&k| k == 3.0));
    // Without it, the note jumps.
    let jumped = self::key(Polyphony::MonoGlide, by_time(0.01), &played, 1200);
    assert_eq!(jumped[1000], 3.0);
}

#[test]
fn always_glides_from_where_a_note_let_go_mid_glide_has_got_to() {
    // 60, then 72 legato at 100, gliding 15 chunks from the chunk at 128; both let go at 300,
    // and the pitch goes on gliding: at 320, seven chunks of fifteen, where 67 sets out from.
    let played = [pressed(0, 60), pressed(100, 72), released(300, 60), released(300, 72), pressed(320, 67)];
    let key = key(Polyphony::MonoGlide, always(0.01), &played, 1200);
    let there = -9.0 + 12.0 * 7.0 / 15.0;
    assert!((key[320] - there).abs() < 1e-4, "{}", key[320]);
    assert!((key[352] - (there + (-2.0 - there) / 15.0)).abs() < 1e-3, "{}", key[352]);
    assert!(key[352 + 14 * 32..].iter().all(|&k| k == -2.0));
    assert!(key[352 + 13 * 32] != -2.0);
}

#[test]
fn always_jumps_on_the_first_note_and_glides_after_any_silence() {
    let played = [pressed(0, 60), released(100, 60), pressed(96_000, 72)];
    let key = key(Polyphony::MonoGlide, always(0.01), &played, 96_100);
    assert_eq!(key[0], -9.0, "the first note has nothing to set out from");
    assert_eq!(key[96_000], -9.0, "two seconds of silence later, it still glides");
    // Retriggering glides gliding always, and only then.
    let played = [pressed(0, 60), released(100, 60), pressed(1000, 72)];
    let retriggered = self::key(Polyphony::MonoRetrigger, always(0.01), &played, 1100);
    assert_eq!(retriggered[1000], -9.0);
    let retriggered = self::key(Polyphony::MonoRetrigger, by_time(0.01), &played, 1100);
    assert_eq!(retriggered[1000], 3.0);
}

#[test]
fn a_note_that_glides_always_is_a_new_note() {
    // An envelope attacks again at a note after a gap, as at any note begun, while the pitch
    // glides beneath it.
    let played = [pressed(0, 60), released(500, 60), pressed(1500, 72)];
    let mut patch = mono(Polyphony::MonoGlide, always(0.01));
    let envelope = patch.add(Envelope {
        attack: 0.001,
        decay: 0.001,
        sustain: 0.5,
        release: 0.001,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    let level = heard(&mut patch, envelope.port(Envelope::LEVEL), &played, 2000);
    assert!(level[1500..1600].iter().any(|&l| l >= 1.0));
}

#[test]
fn legato_glides_to_a_key_pressed_while_another_is_held() {
    // Middle C, then the C above while it is held, gliding in 0.01 s: 480 samples, 15 chunks.
    let played = [pressed(0, 60), pressed(1000, 72)];
    let key = key(Polyphony::MonoGlide, by_time(0.01), &played, 3000);
    assert!((key[999] - -9.0).abs() < 1e-4);
    // It moves from the first chunk after the key, a fifteenth of the way each chunk, and
    // arrives on the fifteenth.
    let first = 1024;
    assert!((key[first] - (-9.0 + 12.0 / 15.0)).abs() < 1e-3, "{}", key[first]);
    assert!((key[first + 7 * 32] - (-9.0 + 12.0 * 8.0 / 15.0)).abs() < 1e-3);
    assert!((key[first + 14 * 32] - 3.0).abs() < 1e-4);
    assert!(key[first + 14 * 32..].iter().all(|&k| (k - 3.0).abs() < 1e-4));
    // Steady within a chunk.
    assert!(key[first..first + 32].iter().all(|&k| k == key[first]));
}

#[test]
fn a_key_after_silence_does_not_glide() {
    let played = [pressed(0, 60), released(500, 60), pressed(1000, 72)];
    let key = key(Polyphony::MonoGlide, by_time(0.01), &played, 1200);
    assert!((key[1000] - 3.0).abs() < 1e-4);
}

#[test]
fn retriggering_jumps_and_letting_go_goes_back_to_the_key_still_held() {
    let played = [pressed(0, 60), pressed(1000, 72), released(2000, 72)];
    // Each retriggered note is a voice of its own, the one before fading out in 3 ms (144
    // samples), so the key heard summed over the voices is the new one's once the fade is done.
    let key = key(Polyphony::MonoRetrigger, by_time(0.01), &played, 3000);
    assert!((key[1240] - 3.0).abs() < 1e-4);
    assert!((key[2240] - -9.0).abs() < 1e-4);
    // And with glide, it glides back.
    let key = self::key(Polyphony::MonoGlide, by_time(0.01), &played, 3000);
    assert!((key[2000] - 3.0).abs() < 1e-4);
    assert!(key[2100] < 2.0 && key[2100] > -9.0);
    assert!((key[2999] - -9.0).abs() < 1e-4);
}

/// An envelope that opens in 48 samples and sustains at a half, its level heard.
fn envelope_under(polyphony: Polyphony, played: &[Event]) -> Vec<f32> {
    let mut patch = mono(polyphony, by_time(0.01));
    let envelope = patch.add(Envelope {
        attack: 0.001,
        decay: 0.001,
        sustain: 0.5,
        release: 0.01,
        retrigger: Retrigger::EveryNote,
        mode: EnvelopeMode::Gated,
        hold: 0.0,
        retrigger_on_glide: false,
        curves: EnvelopeCurves::EXPONENTIAL,
    });
    heard(&mut patch, envelope.port(Envelope::LEVEL), played, 3000)
}

#[test]
fn legato_does_not_retrigger_and_retriggering_does() {
    let played = [pressed(0, 60), pressed(1000, 72)];
    // Legato: settled at the sustain level, and it stays there.
    let legato = envelope_under(Polyphony::MonoGlide, &played);
    assert!(legato[900..3000].iter().all(|&l| (l - 0.5).abs() < 1e-3));
    // Retriggering: it attacks again, up to full.
    let again = envelope_under(Polyphony::MonoRetrigger, &played);
    assert!(again[1000..1100].iter().any(|&l| l >= 1.0));
}

#[test]
fn a_mono_patch_plays_one_note_at_a_time() {
    // Three keys at once: one voice, the latest key.
    let played = [pressed(0, 60), pressed(0, 64), pressed(0, 67)];
    let mut patch = mono(Polyphony::MonoRetrigger, by_time(0.0));
    let note = patch.add(NoteSignals::default());
    let gate = heard(&mut patch, note.port(NoteSignals::GATE), &played, 100);
    assert_eq!(gate[50], 1.0);
    assert!((key(Polyphony::MonoRetrigger, by_time(0.0), &played, 600)[300] - -2.0).abs() < 1e-4);
}

#[test]
fn a_retriggered_note_fades_the_one_before_out_and_does_not_cut_it() {
    // Middle C, then the C above: the C's voice fades down half a cosine over the fade time,
    // 144 samples at 3 ms, beside the new note's, where cutting it clicked.
    use calmsynth_engine::polyphony::{FADE_TIME, fade_gain, fade_samples};
    let played = [pressed(0, 60), pressed(1000, 72)];
    let key = key(Polyphony::MonoRetrigger, by_time(0.0), &played, 1600);
    let length = fade_samples(FADE_TIME, CONFIG.sample_rate);
    assert_eq!(length, 144);
    for done in 0..length {
        let fading = -9.0 * fade_gain(done, length);
        let at = key[1000 + done as usize];
        assert!((at - (3.0 + fading)).abs() < 1e-3, "{done}: {at}");
    }
    assert!((key[1000 + length as usize] - 3.0).abs() < 1e-4);
}

#[test]
fn retriggering_and_gliding_always_each_note_begins_afresh_and_glides_from_the_last() {
    // C, then the C an octave up while it is held, then let go: gliding always, the new voice
    // sets out from the C; without, it is at its key at once. The old voice has faded by 1200.
    let played = [pressed(0, 60), pressed(1000, 72), released(3000, 72), released(3000, 60)];
    let always = Glide { always: true, ..by_time(0.01) };
    let gliding = key(Polyphony::MonoRetrigger, always, &played, 3500);
    let jumping = key(Polyphony::MonoRetrigger, by_time(0.01), &played, 3500);
    assert_eq!(jumping[1200], 3.0);
    assert!(gliding[1200] > -9.0 && gliding[1200] < 3.0, "{}", gliding[1200]);
    assert_eq!(gliding[2500], 3.0);
}

#[test]
fn a_key_played_again_takes_the_voice_still_sounding_it_where_the_note_says() {
    use calmsynth_engine::modules::{Oscillator, Shape};
    use calmsynth_engine::settings::SettingChange;
    // A saw under an envelope with a long release; the C let go and played again while it rings.
    let played = [
        pressed(0, 60),
        released(1000, 60),
        pressed(2000, 60),
        pressed(2000, 64),
        released(4000, 60),
        released(4000, 64),
    ];
    let patch = |reuse: bool| {
        let mut patch = Document::new();
        patch.set_polyphony(Polyphony::Poly(8)).unwrap();
        let note = patch.group_note(None).unwrap();
        let changed = patch
            .module(note)
            .unwrap()
            .with_setting("reuse old voice if key is played again", &SettingChange::Switch(reuse))
            .unwrap();
        patch.replace(note, changed).unwrap();
        let saw = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
        let envelope = patch.add(Envelope {
            attack: 0.001,
            decay: 0.0,
            sustain: 1.0,
            release: 0.5,
            hold: 0.0,
            retrigger: Retrigger::EveryNote,
            mode: EnvelopeMode::Gated,
            retrigger_on_glide: false,
            curves: EnvelopeCurves::default(),
        });
        let gain = patch.add(calmsynth_engine::modules::Gain { amplitude: 1.0 });
        patch.connect(saw.port(0), gain.port(calmsynth_engine::modules::Gain::AUDIO)).unwrap();
        patch.connect(envelope.port(Envelope::LEVEL), gain.port(calmsynth_engine::modules::Gain::AMPLITUDE)).unwrap();
        (patch, gain)
    };
    let (mut reusing, gain) = patch(true);
    let reused = heard(&mut reusing, gain.port(0), &played, 5000);
    let (mut fresh, gain) = patch(false);
    let fresh = heard(&mut fresh, gain.port(0), &played, 5000);
    // The same until the C is played again; then the old C's ring is gone into the new one.
    calmsynth_testing::assert_same_bits(&reused[..2000], &fresh[..2000]);
    assert_ne!(reused[2000..2400], fresh[2000..2400]);
    // In any blocks alike.
    let cut = render(&reusing, CONFIG, &[1, 31, 32, 33, 1999, 2904], &played).left;
    calmsynth_testing::assert_same_bits(&cut, &reused);
}

#[test]
fn a_voice_reused_is_no_first_note_so_a_first_note_oscillator_runs_on() {
    use calmsynth_engine::modules::{Oscillator, Shape};
    use calmsynth_engine::settings::SettingChange;
    // The C alone, let go, and played again while its voice rings: no key held, but its voice
    // taken again, so an oscillator restarting at a first note runs on as one never restarting
    // does, and not as one restarting at every note.
    let played = [pressed(0, 60), released(1000, 60), pressed(2000, 60), released(4000, 60)];
    let heard_with = |retrigger: Retrigger, reuse: bool| {
        let mut patch = Document::new();
        patch.set_polyphony(Polyphony::Poly(8)).unwrap();
        let note = patch.group_note(None).unwrap();
        let changed = patch
            .module(note)
            .unwrap()
            .with_setting("reuse old voice if key is played again", &SettingChange::Switch(reuse))
            .unwrap();
        patch.replace(note, changed).unwrap();
        let saw = patch.add(Oscillator { retrigger, ..Oscillator::ratio(1.0).shaped(Shape::Saw) });
        let envelope = patch.add(Envelope {
            attack: 0.001,
            decay: 0.0,
            sustain: 1.0,
            release: 0.5,
            hold: 0.0,
            retrigger: Retrigger::EveryNote,
            mode: EnvelopeMode::Gated,
            retrigger_on_glide: false,
            curves: EnvelopeCurves::default(),
        });
        let gain = patch.add(calmsynth_engine::modules::Gain { amplitude: 1.0 });
        patch.connect(saw.port(0), gain.port(calmsynth_engine::modules::Gain::AUDIO)).unwrap();
        patch.connect(envelope.port(Envelope::LEVEL), gain.port(calmsynth_engine::modules::Gain::AMPLITUDE)).unwrap();
        let mut patch = patch;
        let heard = heard(&mut patch, gain.port(0), &played, 5000);
        let cut = render(&patch, CONFIG, &[1, 31, 32, 33, 1999, 2904], &played).left;
        calmsynth_testing::assert_same_bits(&cut, &heard);
        heard
    };
    let first = heard_with(Retrigger::FirstNote, true);
    calmsynth_testing::assert_same_bits(&first, &heard_with(Retrigger::Never, true));
    assert_ne!(first[2000..2400], heard_with(Retrigger::EveryNote, true)[2000..2400]);
    // Not reusing, the C played again takes a voice of its own, a first note, and restarts.
    calmsynth_testing::assert_same_bits(
        &heard_with(Retrigger::FirstNote, false),
        &heard_with(Retrigger::EveryNote, false),
    );
}
