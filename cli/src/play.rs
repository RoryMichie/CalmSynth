//! What is played on a patch, from notes written out or a MIDI file, and playing it offline.

use std::path::Path;

use calmsynth_engine::Played;
pub use calmsynth_render::notes::{Rendered, Tail, Timed, render};

/// A key by its name, C4 being 60 and A4 440 Hz, with sharps as # and flats as b; or its number.
pub fn key(name: &str) -> Result<u8, String> {
    let name = name.trim();
    if let Ok(number) = name.parse::<i32>() {
        return u8::try_from(number)
            .ok()
            .filter(|&k| k < 128)
            .ok_or_else(|| format!("key {number} is not from 0 to 127"));
    }
    let bad = || format!("\"{name}\" is not a note, such as C4, F#2, Bb3, or a key number");
    let mut chars = name.chars();
    let letter = chars.next().ok_or_else(bad)?;
    let mut semitone: i32 = match letter.to_ascii_uppercase() {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return Err(bad()),
    };
    let mut rest = chars.as_str();
    loop {
        if let Some(after) = rest.strip_prefix('#') {
            semitone += 1;
            rest = after;
        } else if let Some(after) = rest.strip_prefix('b') {
            semitone -= 1;
            rest = after;
        } else {
            break;
        }
    }
    let octave: i32 = rest.parse().map_err(|_| bad())?;
    let number = (octave + 1) * 12 + semitone;
    u8::try_from(number)
        .ok()
        .filter(|&k| k < 128)
        .ok_or_else(|| format!("{name} is beyond the keys MIDI has"))
}

/// Notes written out: steps one after another, each a chord of keys joined by + or a rest
/// written _, and each held for `length` seconds, or for the seconds after a colon; `gap`
/// seconds of nothing between steps. "C3+E3+G3 F3+A3+C4:2 _ G2".
pub fn notes(text: &str, length: f64, gap: f64, velocity: f32) -> Result<Vec<Timed>, String> {
    let mut timed = Vec::new();
    let mut at = 0.0;
    for step in text.split_whitespace() {
        let (keys, held) = match step.split_once(':') {
            Some((keys, held)) => (
                keys,
                held.parse::<f64>()
                    .ok()
                    .filter(|h| *h > 0.0 && h.is_finite())
                    .ok_or_else(|| format!("\"{held}\" is not a length in seconds"))?,
            ),
            None => (step, length),
        };
        if keys != "_" {
            for name in keys.split('+') {
                let key = key(name)?;
                timed.push(Timed {
                    seconds: at,
                    played: Played::Pressed { key, velocity },
                });
                timed.push(Timed {
                    seconds: at + held,
                    played: Played::Released { key },
                });
            }
        }
        at += held + gap;
    }
    if timed.is_empty() {
        return Err("no notes to play".into());
    }
    Ok(timed)
}

/// The notes of a MIDI file, every track and channel together, timed by its tempo map.
pub fn midi(path: &Path) -> Result<Vec<Timed>, String> {
    use midly::{MetaMessage, MidiMessage, Timing, TrackEventKind};
    let bytes =
        std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let smf = midly::Smf::parse(&bytes).map_err(|error| format!("not a MIDI file: {error}"))?;
    // Every event with its tick counted from the start; tempo changes in any track apply to all.
    let mut events = Vec::new();
    for track in &smf.tracks {
        let mut tick: u64 = 0;
        for event in track {
            tick += u64::from(event.delta.as_int());
            events.push((tick, event.kind));
        }
    }
    events.sort_by_key(|(tick, _)| *tick);
    let mut timed = Vec::new();
    let (mut seconds, mut last_tick) = (0.0, 0u64);
    let mut beat_seconds = 0.5;
    for (tick, kind) in events {
        let per_tick = match smf.header.timing {
            Timing::Metrical(per_beat) => beat_seconds / f64::from(per_beat.as_int().max(1)),
            Timing::Timecode(fps, sub) => 1.0 / (f64::from(fps.as_f32()) * f64::from(sub.max(1))),
        };
        seconds += (tick - last_tick) as f64 * per_tick;
        last_tick = tick;
        match kind {
            TrackEventKind::Meta(MetaMessage::Tempo(tempo)) => {
                beat_seconds = f64::from(tempo.as_int()) / 1e6;
            }
            TrackEventKind::Midi { message, .. } => match message {
                MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => timed.push(Timed {
                    seconds,
                    played: Played::Pressed {
                        key: key.as_int(),
                        velocity: f32::from(vel.as_int()) / 127.0,
                    },
                }),
                MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                    timed.push(Timed {
                        seconds,
                        played: Played::Released { key: key.as_int() },
                    })
                }
                _ => {}
            },
            _ => {}
        }
    }
    if timed.is_empty() {
        return Err("the MIDI file has no notes".into());
    }
    Ok(timed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_named_as_midi_numbers_them() {
        assert_eq!(key("C4"), Ok(60));
        assert_eq!(key("A4"), Ok(69));
        assert_eq!(key("a4"), Ok(69));
        assert_eq!(key("F#2"), Ok(42));
        assert_eq!(key("Bb3"), Ok(58));
        assert_eq!(key("C-1"), Ok(0));
        assert_eq!(key("64"), Ok(64));
        assert!(key("H2").is_err());
        assert!(key("C10").is_err());
    }

    #[test]
    fn steps_follow_one_another_and_chords_sound_together() {
        let played = notes("C3+E3 _:0.5 G3:2", 1.0, 0.25, 0.5).unwrap();
        let pressed: Vec<_> = played
            .iter()
            .filter_map(|t| match t.played {
                Played::Pressed { key, .. } => Some((key, t.seconds)),
                _ => None,
            })
            .collect();
        assert_eq!(pressed, [(48, 0.0), (52, 0.0), (55, 2.0)]);
        let last = played.iter().map(|t| t.seconds).fold(0.0, f64::max);
        assert_eq!(last, 4.0);
    }
}
