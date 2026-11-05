//! The patch a new instance starts with.

use calmsynth_engine::Document;

/// What a new instance starts with: the player's init patch, with what it says of itself and where it has
/// its macros, or the default patch where none is set. Where the one set cannot be read it is
/// the default patch, and why goes to the log, there being nobody yet to tell. The effect starts
/// from its own patch, the host's input straight through, the init patch being an instrument's.
pub fn starting(effect: bool) -> (Document, calmsynth_patchfile::About, Vec<(usize, f32)>) {
    if effect {
        return (calmsynth_editing::effect_patch(), Default::default(), Vec::new());
    }
    let (document, saved, unreadable) = calmsynth_editing::init_patch(calmsynth_protocol::init_patch_path().as_deref());
    if let Some(error) = unreadable {
        crate::log(&format!("the init patch could not be read: {error}"));
    }
    let about = saved.as_ref().map(|saved| saved.about()).unwrap_or_default();
    let macros = saved.map(|saved| saved.macros()).unwrap_or_default();
    (document, about, macros)
}

#[cfg(test)]
mod tests {
    use calmsynth_engine::{Engine, EngineConfig, Event, Planner, Played};

    use super::*;

    /// The default patch, which a machine with no init patch set starts with.
    fn patch() -> Document {
        calmsynth_editing::default_patch()
    }

    #[test]
    fn a_note_sounds_while_its_key_is_held_at_a_quarter_and_stops_when_it_is_not() {
        let mut engine = Engine::new();
        let config = EngineConfig::at(48_000.0);
        engine.install(Planner::new(config).plan(&patch()));
        let played = [
            Event { at: 0, played: Played::Pressed { key: 57, velocity: 0.1 } },
            Event { at: 4800, played: Played::Released { key: 57 } },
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
    fn the_effect_starts_with_its_input_straight_through_keys_or_none() {
        let (document, _, macros) = starting(true);
        assert!(macros.is_empty());
        let config = EngineConfig::at(48_000.0);
        let mut engine = Engine::new();
        engine.set_safety(true);
        engine.install(Planner::new(config).plan(&document));
        let sent: Vec<Vec<f32>> =
            (0..2).map(|side| (0..4800).map(|n| 0.5 * ((n * (side + 1)) as f32 * 0.01).sin()).collect()).collect();
        let input: Vec<&[f32]> = sent.iter().map(Vec::as_slice).collect();
        let played = [Event { at: 2400, played: Played::Pressed { key: 57, velocity: 1.0 } }];
        let (mut left, mut right) = (vec![0.0; 4800], vec![0.0; 4800]);
        engine.process_with_input(&played, &input, &mut left, &mut right, &calmsynth_engine::Serial);
        assert_eq!(left, sent[0]);
        assert_eq!(right, sent[1]);
    }

    #[test]
    fn the_patch_plays_a_chord_below_full_scale() {
        let config = EngineConfig::at(48_000.0);
        let mut engine = Engine::new();
        engine.install(Planner::new(config).plan(&patch()));
        let played = [48, 55, 60, 64].map(|key| Event { at: 0, played: Played::Pressed { key, velocity: 1.0 } });
        let (mut left, mut right) = (vec![0.0; 48_000], vec![0.0; 48_000]);
        engine.process(&played, &mut left, &mut right);
        let loudest = left.iter().chain(&right).fold(0.0f32, |most, sample| most.max(sample.abs()));
        assert!(left.iter().chain(&right).all(|sample| sample.is_finite()));
        assert!(loudest > 0.25 && loudest <= 1.0, "the loudest is {loudest}");
    }
}
