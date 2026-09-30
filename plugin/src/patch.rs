//! The patch a new instance starts with.

use calmsynth_engine::Document;

/// The patch a new instance starts with: calmsynth_editing::starting_patch.
pub fn patch() -> Document {
    calmsynth_editing::starting_patch()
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
