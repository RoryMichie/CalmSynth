//! The patch a new instance starts with, and the table a new wavetable oscillator plays.

use std::sync::Arc;

use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::Document;
use calmsynth_engine::modules::{NoteSignals, Oscillator, Shape, SummedVoices};

/// The patch a new instance starts with, as bare as a patch can be (Rory, 29 September 2026): a
/// saw that follows the keyboard, straight into the end of the voice, with no envelope, so a note
/// sounds while its key is held. The voice sum's gain rests at a quarter, so that four notes
/// together can never pass full scale, where REAPER mutes a track. The note module is there as
/// every patch has one.
pub fn patch() -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    patch.add(NoteSignals);
    let oscillator = patch.add(Oscillator::ratio(1.0).shaped(Shape::Saw));
    let end_of_voice = patch.add(SummedVoices { gain: 0.25 });
    patch
        .connect(oscillator.port(0), end_of_voice.port(SummedVoices::AUDIO))
        .expect("the patch's own ports");
    patch
        .connect(end_of_voice.port(0), output.port(0))
        .expect("the patch's own ports");
    patch
}

pub fn table() -> Arc<Wavetable> {
    let frames = 64;
    Arc::new(Wavetable::from_harmonics(frames, |frame, harmonic| {
        let along = frame as f32 / (frames - 1) as f32;
        let h = harmonic as f32;
        let saw = 2.0 / (std::f32::consts::PI * h);
        if harmonic == 1 {
            1.0 + (saw - 1.0) * (2.0 * along).min(1.0)
        } else if along <= 0.5 {
            saw * 2.0 * along
        } else if harmonic % 2 == 0 {
            saw * (2.0 - 2.0 * along)
        } else {
            saw * (1.0 + (2.0 * along - 1.0))
        }
    }))
}

#[cfg(test)]
mod tests {
    use calmsynth_engine::{Engine, EngineConfig, Event, Planner, Played};

    use super::*;

    #[test]
    fn a_note_sounds_while_its_key_is_held_at_a_quarter_and_stops_when_it_is_not() {
        let mut engine = Engine::new();
        let config = EngineConfig {
            sample_rate: 48_000.0,
        };
        engine.install(Planner::new(config).plan(&patch()));
        let played = [
            Event {
                at: 0,
                played: Played::Pressed {
                    key: 57,
                    velocity: 0.1,
                },
            },
            Event {
                at: 4800,
                played: Played::Released { key: 57 },
            },
        ];
        let (mut left, mut right) = (vec![0.0; 9600], vec![0.0; 9600]);
        engine.process(&played, &mut left, &mut right);
        let loudest = left[..4800].iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!((0.2..=0.26).contains(&loudest), "the loudest is {loudest}");
        // Voices are let go where a chunk begins, so the note may sound one chunk past its
        // release, and no more.
        assert!(left[4800 + calmsynth_engine::CHUNK..].iter().all(|&s| s == 0.0));
    }

    #[test]
    fn the_patch_plays_a_chord_below_full_scale() {
        let config = EngineConfig {
            sample_rate: 48_000.0,
        };
        let mut engine = Engine::new();
        engine.install(Planner::new(config).plan(&patch()));
        let played = [48, 55, 60, 64].map(|key| Event {
            at: 0,
            played: Played::Pressed { key, velocity: 1.0 },
        });
        let (mut left, mut right) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        engine.process(&played, &mut left, &mut right);
        let loudest = left
            .iter()
            .chain(&right)
            .fold(0.0f32, |most, sample| most.max(sample.abs()));
        assert!(left.iter().chain(&right).all(|sample| sample.is_finite()));
        assert!(loudest > 0.25 && loudest <= 1.0, "the loudest is {loudest}");
    }
}
