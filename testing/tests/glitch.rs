//! The buffer glitch: at its rests it is Buffr Glitch, sample for sample; exact, it holds a pitch
//! that whole samples cannot, the tone's low pass included; the feedback fades it; and its
//! release holds the voice.

use calmsynth_engine::modules::{BufferGlitch, Oscillator, Shape};
use calmsynth_engine::settings::SettingChange;
use calmsynth_engine::{Document, EngineConfig, Event, ModuleId, Played, Voicing};
use calmsynth_render::render;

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

/// A source for all voices into a glitch, and the source's own patch.
fn glitching(source: Oscillator, glitch: BufferGlitch) -> (Document, Document, ModuleId) {
    let make = |glitch: Option<BufferGlitch>| {
        let mut patch = Document::new();
        let heard = patch.add(source);
        let output = patch.output();
        patch.set_voicing(heard, Voicing::Global).unwrap();
        let Some(glitch) = glitch else {
            patch.connect(heard.port(0), output.port(0)).unwrap();
            return (patch, heard);
        };
        let effect = patch.add(glitch);
        patch.connect(heard.port(0), effect.port(BufferGlitch::AUDIO)).unwrap();
        patch.connect(effect.port(0), output.port(0)).unwrap();
        (patch, effect)
    };
    let (patch, effect) = make(Some(glitch));
    (patch, make(None).0, effect)
}

/// Buffr Glitch's ring buffer, line for line (plugins/buffr_glitch/src/buffer.rs), for one
/// channel, its crossfade in seconds as it means.
fn buffr(input: &[f32], frequency: f32, crossfade: f32, rate: f32) -> Vec<f32> {
    let period = (frequency.recip() * rate).ceil() as usize;
    let mut buffer = vec![0.0f32; period];
    let crossfade_length = ((crossfade * rate).ceil() as usize).min(period);
    let (mut pos, mut status) = (0usize, 0u8);
    input
        .iter()
        .map(|&x| {
            match status {
                0 => buffer[pos] = x,
                1 if pos < crossfade_length => {
                    let t = pos as f32 / (crossfade_length - 1).max(1) as f32;
                    buffer[pos] = x * (1.0 - t).sqrt() + buffer[pos] * t.sqrt();
                }
                _ => {}
            }
            let result = buffer[pos];
            pos += 1;
            if pos == period {
                pos = 0;
                status = if status == 0 && crossfade_length > 0 { 1 } else { 2 };
            }
            result
        })
        .collect()
}

#[test]
fn at_its_rests_it_is_buffr_glitch_sample_for_sample() {
    let source = Oscillator::hertz(331.7).shaped(Shape::Saw);
    let mut glitch = BufferGlitch::default();
    glitch.attack = 0.0;
    let (patch, alone, _) = glitching(source, glitch);
    let played = [pressed(100, 60)];
    let heard = render(&patch, CONFIG, &[20_000], &played);
    let input = render(&alone, CONFIG, &[20_000], &[]);
    let frequency = (440.0 * 2f64.powf((60.0 - 69.0) / 12.0)) as f32;
    for channel in [&heard.left, &heard.right] {
        let expected = buffr(&input.left[100..], frequency, 0.002, 48_000.0);
        assert_eq!(&channel[100..], &expected[..]);
        assert!(channel[..100].iter().all(|&s| s == 0.0));
    }
}

/// How far the sound's pitch is from `hertz`, in hertz: by how far its phase at `hertz` moves
/// from one stretch of it to another a tenth of a second later.
fn off_by(sound: &[f32], from: usize, hertz: f64) -> f64 {
    let phase = |at: usize| {
        let w = std::f64::consts::TAU * hertz / 48_000.0;
        let (mut s, mut c) = (0.0, 0.0);
        for n in at..at + 2400 {
            s += f64::from(sound[n]) * (w * n as f64).sin();
            c += f64::from(sound[n]) * (w * n as f64).cos();
        }
        s.atan2(c)
    };
    let mut moved = phase(from + 4800) - phase(from);
    while moved > std::f64::consts::PI {
        moved -= std::f64::consts::TAU;
    }
    while moved < -std::f64::consts::PI {
        moved += std::f64::consts::TAU;
    }
    // A phase that falls behind is a pitch above; sin is taken against the sound, so the sign
    // turns over.
    -moved / std::f64::consts::TAU / 0.1
}

#[test]
fn exact_it_holds_a_high_note_that_whole_samples_leave_flat() {
    // C 6, 1046.5 Hz: a period of 45.87 samples, which whole samples make 46, 1043.5 Hz.
    let hertz = 440.0 * 2f64.powf(15.0 / 12.0);
    let mut glitch = BufferGlitch::default();
    glitch.attack = 0.0;
    let (patch, _, effect) = glitching(Oscillator::hertz(hertz), glitch);
    let played = [pressed(0, 84)];
    let whole = render(&patch, CONFIG, &[48_000], &played).left;
    let mut exact = patch.clone();
    let changed = exact.module(effect).unwrap().with_setting("tuning", &SettingChange::Choice(1)).unwrap();
    exact.replace(effect, changed).unwrap();
    let exact = render(&exact, CONFIG, &[48_000], &played).left;
    let (flat, held) = (off_by(&whole, 30_000, hertz), off_by(&exact, 30_000, hertz));
    assert!((flat + 3.0).abs() < 0.5, "whole samples, {flat} Hz off");
    assert!(held.abs() < 0.05, "exact, {held} Hz off");
    // A low pass in the loop delays it; the period is shortened by as much, so it stays in tune.
    let mut dark = patch.clone();
    let changed = dark.module(effect).unwrap().with_setting("tuning", &SettingChange::Choice(1)).unwrap();
    dark.replace(effect, changed).unwrap();
    dark.set_rest(effect.port(BufferGlitch::TONE), 15_000.0).unwrap();
    let dark = render(&dark, CONFIG, &[48_000], &played).left;
    let held = off_by(&dark, 2000, hertz);
    assert!(held.abs() < 0.2, "through the tone, {held} Hz off");
}

#[test]
fn feedback_fades_it_and_its_release_holds_the_voice() {
    let source = Oscillator::hertz(331.7).shaped(Shape::Saw);
    let mut glitch = BufferGlitch::default();
    glitch.feedback = 0.5;
    let (patch, _, _) = glitching(source, glitch);
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 60), released(12_000, 60)]).left;
    let peak = |s: &[f32]| s.iter().fold(0.0f32, |p, x| p.max(x.abs()));
    // Halved each time round, 184 samples: after 20 times round, a millionth.
    assert!(peak(&heard[200..400]) > 0.1);
    assert!(peak(&heard[4000..12_000]) < 1e-5);
    let (patch, _, _) = glitching(source, BufferGlitch::default());
    let heard = render(&patch, CONFIG, &[24_000], &[pressed(0, 60), released(12_000, 60)]).left;
    // Its release is 13.8 ms to fall 60 dB; the voice is let go once it has, at a chunk.
    assert!(peak(&heard[12_000..12_100]) > 0.1);
    assert!(heard[13_000..].iter().all(|&s| s == 0.0));
}
