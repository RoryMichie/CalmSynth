//! What is played on a patch, from notes written out or a MIDI file, and playing it offline.

use std::path::Path;

use calmsynth_engine::Played;
pub use calmsynth_render::notes::{Rendered, Tail, Timed, Trace, render, render_with_input};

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
    u8::try_from(number).ok().filter(|&k| k < 128).ok_or_else(|| format!("{name} is beyond the keys MIDI has"))
}

/// Notes written out: steps one after another, each a chord of keys joined by + or a rest
/// written _, and each held for `length` seconds, or for the seconds after a colon; `gap`
/// seconds of nothing between steps. "C3+E3+G3 F3+A3+C4:2 _ G2". A step ending in * is played
/// with the sustain pedal down: the pedal goes down as the first of a run of marked steps
/// begins, and comes up as the step after the last of them would begin, so "C3* E3* G3" holds
/// C3 and E3 until G3 is played; the mark may come before a length or after it, "C3*:2" or
/// "C3:2*". The velocity is from 0 to 1, and any other is refused.
pub fn notes(text: &str, length: f64, gap: f64, velocity: f32) -> Result<Vec<Timed>, String> {
    if !(0.0..=1.0).contains(&velocity) {
        return Err(format!("a velocity is from 0 to 1, a share of the hardest, and {velocity} is not"));
    }
    let mut timed = Vec::new();
    let mut at = 0.0;
    let mut pedal = false;
    for step in text.split_whitespace() {
        // The mark may come before the length as well as after it: "C3*:2" as "C3:2*".
        let unmarked = step.replacen("*:", ":", 1);
        let (step, marked) = match unmarked.strip_suffix('*') {
            Some(step) => (step, true),
            None => (unmarked.as_str(), unmarked.len() != step.len()),
        };
        if marked != pedal {
            pedal = marked;
            timed.push(Timed { seconds: at, played: Played::Pedal { down: marked } });
        }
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
                timed.push(Timed { seconds: at, played: Played::Pressed { key, velocity } });
                timed.push(Timed { seconds: at + held, played: Played::Released { key } });
            }
        }
        at += held + gap;
    }
    // The pedal up where the phrase ends, the gap after the last step not counted, which it
    // already is unless held to the end: so a phrase ending in a rest is played to its end, as
    // the render plays to its last event.
    let end = (at - gap).max(0.0);
    if pedal || timed.iter().all(|t| t.seconds < end) {
        timed.push(Timed { seconds: if pedal { at } else { end }, played: Played::Pedal { down: false } });
    }
    if !timed.iter().any(|t| matches!(t.played, Played::Pressed { .. })) {
        return Err("no notes to play".into());
    }
    Ok(timed)
}

/// The notes of a MIDI file, every track and channel together, timed by its tempo map, with
/// the sustain pedal, controller 64, down from 64 up.
pub fn midi(path: &Path) -> Result<Vec<Timed>, String> {
    use midly::{MetaMessage, MidiMessage, Timing, TrackEventKind};
    let bytes = std::fs::read(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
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
            TrackEventKind::Midi { channel, message } => match message {
                MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => timed.push(Timed {
                    seconds,
                    played: Played::Pressed { key: key.as_int(), velocity: f32::from(vel.as_int()) / 127.0 },
                }),
                MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                    timed.push(Timed { seconds, played: Played::Released { key: key.as_int() } })
                }
                MidiMessage::Controller { controller, value } if controller.as_int() == 64 => {
                    timed.push(Timed { seconds, played: Played::Pedal { down: value.as_int() >= 64 } })
                }
                MidiMessage::Controller { controller, value } => timed.push(Timed {
                    seconds,
                    played: Played::Controller {
                        channel: channel.as_int() + 1,
                        number: controller.as_int(),
                        value: value.as_int(),
                    },
                }),
                MidiMessage::PitchBend { bend } => timed.push(Timed {
                    seconds,
                    played: Played::Bend { value: ((f32::from(bend.0.as_int()) - 8192.0) / 8192.0).clamp(-1.0, 1.0) },
                }),
                MidiMessage::ChannelAftertouch { vel } => {
                    timed.push(Timed { seconds, played: Played::Aftertouch { value: f32::from(vel.as_int()) / 127.0 } })
                }
                MidiMessage::Aftertouch { key, vel } => timed.push(Timed {
                    seconds,
                    played: Played::KeyPressure { key: key.as_int(), value: f32::from(vel.as_int()) / 127.0 },
                }),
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

    #[test]
    fn a_run_of_marked_steps_is_played_with_the_pedal_down() {
        let played = notes("C3* E3:0.5* G3 C4*", 1.0, 0.0, 0.5).unwrap();
        let pedal: Vec<_> = played
            .iter()
            .filter_map(|t| match t.played {
                Played::Pedal { down } => Some((t.seconds, down)),
                _ => None,
            })
            .collect();
        // Down as C3 begins, up as G3 begins, down again as C4 begins, and up at the end.
        assert_eq!(pedal, [(0.0, true), (1.5, false), (2.5, true), (3.5, false)]);
        assert!(notes("*", 1.0, 0.0, 0.5).is_err());
        // The mark before the length is the same step.
        assert_eq!(notes("C3*:0.5 G3", 1.0, 0.0, 0.5), notes("C3:0.5* G3", 1.0, 0.0, 0.5));
    }

    #[test]
    fn a_phrase_ending_in_a_rest_lasts_to_the_end_of_the_rest() {
        let ends =
            |text: &str, gap: f64| notes(text, 1.0, gap, 0.5).unwrap().iter().map(|t| t.seconds).fold(0.0, f64::max);
        assert_eq!(ends("C3:0.25 _:3", 0.0), 3.25);
        assert_eq!(ends("C3:0.25 _:3", 0.5), 3.75);
        // A phrase ending in a note ends with it, as before.
        assert_eq!(ends("C3:0.25", 0.5), 0.25);
    }

    #[test]
    fn a_velocity_outside_0_to_1_is_refused() {
        assert!(notes("C3", 1.0, 0.0, 1.0).is_ok());
        assert!(notes("C3", 1.0, 0.0, 0.0).is_ok());
        assert!(notes("C3", 1.0, 0.0, 127.0).is_err());
        assert!(notes("C3", 1.0, 0.0, -0.1).is_err());
    }
}

/// A WAV file as what the host sends in (`--input`): its sample rate, and its channels in order
/// onto the plugin's, the main input's left and right, then each sidechain's, then the track's
/// channels 1 and 2 (`calmsynth_engine::HOST_INPUT_CHANNELS`); one channel is heard on both of
/// the main input's, and any past the tenth are refused.
pub fn input(path: &Path) -> Result<(u32, Vec<Vec<f32>>), String> {
    let reader = hound::WavReader::open(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let spec = reader.spec();
    let samples: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => {
            reader.into_samples::<f32>().collect::<Result<_, _>>().map_err(|error| error.to_string())?
        }
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
            reader
                .into_samples::<i32>()
                .map(|s| s.map(|s| s as f32 * scale))
                .collect::<Result<_, _>>()
                .map_err(|error| error.to_string())?
        }
    };
    let count = usize::from(spec.channels.max(1));
    if count > calmsynth_engine::HOST_INPUT_CHANNELS {
        return Err(format!(
            "{} has {count} channels, and the plugin takes {}: the main input, three sidechains, and channels 1 and 2, two each",
            path.display(),
            calmsynth_engine::HOST_INPUT_CHANNELS
        ));
    }
    let mut channels: Vec<Vec<f32>> =
        (0..count).map(|channel| samples.iter().skip(channel).step_by(count).copied().collect()).collect();
    if count == 1 {
        channels.push(channels[0].clone());
    }
    Ok((spec.sample_rate, channels))
}
