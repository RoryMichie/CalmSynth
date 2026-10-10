//! Mono patches: legato with glide, and retriggering (Rory, 29 September 2026).

use calmsynth_engine::modules::{Envelope, EnvelopeCurves, EnvelopeMode, NoteSignals, Retrigger};
use calmsynth_engine::polyphony::{Glide, GlideBy, Polyphony};
use calmsynth_engine::{Document, End, EngineConfig, Event, Played};
use calmsynth_render::render;
use calmsynth_testing::reference::render_one_sample_at_a_time;

const CONFIG: EngineConfig = EngineConfig {
    sample_rate: 48_000.0,
};

fn pressed(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Pressed { key, velocity: 1.0 },
    }
}

fn released(at: usize, key: u8) -> Event {
    Event {
        at,
        played: Played::Released { key },
    }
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
    assert!(first.is_none(), "the engine and the reference differ from {first:?}: {:?} against {:?}", first.map(|f| &left[f..(f + 4).min(left.len())]), first.map(|f| &reference[f..(f + 4).min(reference.len())]));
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
    Glide {
        by: GlideBy::Time,
        time: seconds,
        rate: 24.0,
    }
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
