//! What is played on a patch, from notes written out or a MIDI file, and playing it offline.

use std::path::Path;

use calmsynth_engine::{Document, Engine, EngineConfig, Event, MACROS, Planner, Played, Reading};

/// A key going down or up, at a time in seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timed {
    pub seconds: f64,
    pub played: Played,
}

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

/// How long to go on after the last thing played.
#[derive(Clone, Copy, Debug)]
pub enum Tail {
    Seconds(f64),
    /// Until half a second below -100 dB, or the most given.
    UntilSilent { most: f64 },
}

pub struct Rendered {
    pub rate: u32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    /// How many samples late the engine is, which have been taken off the start, as a host
    /// compensating for it would.
    pub latency: usize,
    pub readings: Vec<Reading>,
}

/// Plays `played` on the patch at `rate` samples a second, with each macro given set from the
/// start, macros numbered from 1.
pub fn render(
    document: &Document,
    rate: u32,
    played: &[Timed],
    macros: &[(usize, f32)],
    tail: Tail,
) -> Result<Rendered, String> {
    const BLOCK: usize = 512;
    let mut events: Vec<Event> = Vec::new();
    for &(number, value) in macros {
        if number == 0 || number > MACROS {
            return Err(format!("macros are numbered from 1 to {MACROS}"));
        }
        events.push(Event {
            at: 0,
            played: Played::Macro {
                index: number - 1,
                value: value.clamp(0.0, 1.0),
            },
        });
    }
    let sample = |seconds: f64| (seconds * f64::from(rate)).round().max(0.0) as usize;
    let mut sorted = played.to_vec();
    sorted.sort_by(|a, b| a.seconds.total_cmp(&b.seconds));
    events.extend(sorted.iter().map(|t| Event {
        at: sample(t.seconds),
        played: t.played,
    }));
    let end = events.last().map_or(0, |e| e.at) + 1;

    let mut engine = Engine::new();
    engine.install(
        Planner::new(EngineConfig {
            sample_rate: f64::from(rate),
        })
        .plan(document),
    );
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut readings = Vec::new();
    let mut pending = events.into_iter().peekable();
    let mut block_events = Vec::new();
    let mut quiet = 0usize;
    let limit = match tail {
        Tail::Seconds(s) => end + sample(s),
        Tail::UntilSilent { most } => end + sample(most),
    };
    let quiet_enough = sample(0.5);
    let mut done = 0;
    while done < limit {
        let block = BLOCK.min(limit - done);
        block_events.clear();
        while let Some(event) = pending.next_if(|e| e.at < done + block) {
            block_events.push(Event {
                at: event.at - done,
                played: event.played,
            });
        }
        let (mut l, mut r) = ([0.0f32; BLOCK], [0.0f32; BLOCK]);
        engine.process(&block_events, &mut l[..block], &mut r[..block]);
        left.extend_from_slice(&l[..block]);
        right.extend_from_slice(&r[..block]);
        readings.extend(engine.take_readings().0);
        done += block;
        if let Tail::UntilSilent { .. } = tail {
            for (l, r) in l[..block].iter().zip(&r[..block]) {
                if l.abs() < 1e-5 && r.abs() < 1e-5 {
                    quiet += 1;
                } else {
                    quiet = 0;
                }
            }
            if done >= end && quiet >= quiet_enough {
                // Keep a little of the silence, so an ending is heard as one.
                let keep = done - quiet + sample(0.1).min(quiet);
                left.truncate(keep);
                right.truncate(keep);
                break;
            }
        }
    }
    // Late as a host would hear it after compensating: from the first sample that is on time.
    let latency = engine.latency();
    left.drain(..latency.min(left.len()));
    right.drain(..latency.min(right.len()));
    Ok(Rendered {
        rate,
        left,
        right,
        latency,
        readings,
    })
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
