//! A MIDI clip made a polyphonic sequencer's notes: the palette's Import MIDI clip, on a polyphonic
//! sequencer or anything in it (`import_midi_clip`, protocol/PROTOCOL.md), and `calmsynth clip
//! <module> <file>`, which say how many notes, over how many beats, on how many channels. Every
//! track and channel's notes together, each a note on paired with the first note off of its key and
//! channel after it, by beats, from a fixed root of middle C, velocities over 127; past
//! [`MOST_NOTES`], the first are kept and the rest said to be left out. The sequencer keeps its
//! timing (`import_midi_clip` in lib.rs).

use std::sync::Arc;

use calmsynth_engine::modules::sequencer::{LONGEST_LOOP, MOST_NOTES, SHORTEST_NOTE};
use calmsynth_engine::modules::{PolySequencer, Root, SequencedNote};

/// The root an imported clip's semitones count from: middle C.
pub const CLIP_ROOT: u8 = 60;

/// The notes of a MIDI file as a polyphonic sequencer's: each
/// note's start and length in beats, by the file's ticks a beat (a file timed by frames taken
/// at 120 beats a minute), its pitch from middle C, and its velocity; the loop the whole bars
/// that hold them, by the file's first time signature or four beats a bar. A note still held at
/// the file's end ends there. With what is to be said of it.
pub fn sequencer_from_midi(bytes: &[u8]) -> Result<(PolySequencer, String), String> {
    use midly::{MetaMessage, MidiMessage, Timing, TrackEventKind};
    let smf = midly::Smf::parse(bytes).map_err(|error| format!("not a MIDI file: {error}"))?;
    let beats_a_tick = match smf.header.timing {
        Timing::Metrical(per_beat) => 1.0 / f64::from(per_beat.as_int().max(1)),
        Timing::Timecode(fps, sub) => 2.0 / (f64::from(fps.as_f32()) * f64::from(sub.max(1))),
    };
    let mut events = Vec::new();
    for track in &smf.tracks {
        let mut tick: u64 = 0;
        for event in track {
            tick += u64::from(event.delta.as_int());
            events.push((tick, event.kind));
        }
    }
    events.sort_by_key(|(tick, _)| *tick);
    let mut bar = 4.0;
    let mut seen_signature = false;
    // The notes begun and not yet ended, by channel and key, oldest first.
    let mut open: Vec<(u8, u8, f64, f32)> = Vec::new();
    let mut notes: Vec<(f64, f64, u8, f32)> = Vec::new();
    let mut end = 0.0f64;
    for (tick, kind) in events {
        let beats = tick as f64 * beats_a_tick;
        end = end.max(beats);
        match kind {
            TrackEventKind::Meta(MetaMessage::TimeSignature(numerator, denominator, ..)) if !seen_signature => {
                seen_signature = true;
                bar = f64::from(numerator) * 4.0 / f64::from(1u32 << denominator.min(6));
            }
            TrackEventKind::Midi { channel, message } => match message {
                MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                    open.push((channel.as_int(), key.as_int(), beats, f32::from(vel.as_int()) / 127.0));
                }
                MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                    if let Some(at) = open.iter().position(|&(c, k, ..)| c == channel.as_int() && k == key.as_int()) {
                        let (_, key, start, velocity) = open.remove(at);
                        notes.push((start, beats - start, key, velocity));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    for (_, key, start, velocity) in open {
        notes.push((start, end - start, key, velocity));
    }
    if notes.is_empty() {
        return Err("the MIDI file has no notes".into());
    }
    notes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    let found = notes.len();
    notes.truncate(MOST_NOTES);
    let last = notes.iter().map(|&(start, length, ..)| start + length).fold(0.0, f64::max);
    let bars = libm::ceil(last / bar - 1e-9).max(1.0);
    let loop_length = (bars * bar).clamp(bar.max(0.25), LONGEST_LOOP);
    let sequenced: Vec<SequencedNote> = notes
        .iter()
        .filter(|&&(start, ..)| start < loop_length)
        .map(|&(start, length, key, velocity)| SequencedNote {
            start,
            length: length.clamp(SHORTEST_NOTE, loop_length),
            semitones: i32::from(key) - i32::from(CLIP_ROOT),
            velocity,
        })
        .collect();
    let count = sequenced.len();
    let sequencer =
        PolySequencer { notes: Arc::from(sequenced), loop_length, root: Root::Fixed(CLIP_ROOT), with_host: false };
    let beats = if loop_length == 1.0 { "1 beat".to_string() } else { format!("{loop_length} beats") };
    let mut said = format!("{count} notes over {beats}, on {} channels.", sequencer.channels());
    if found > count {
        said.push_str(&format!(" {} notes past the first {MOST_NOTES} were left out.", found - count));
    }
    Ok((sequencer, said))
}

#[cfg(test)]
mod tests {
    use super::*;
    use midly::num::{u4, u7, u15, u28};
    use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

    /// A file of 96 ticks a beat, in 3/4: these notes, each (tick, key, velocity, ticks long),
    /// by note on and note off, on channels one and two by turns; the last left held.
    fn file(notes: &[(u32, u8, u8, Option<u32>)]) -> Vec<u8> {
        let mut events: Vec<(u32, TrackEventKind<'static>)> =
            vec![(0, TrackEventKind::Meta(MetaMessage::TimeSignature(3, 2, 24, 8)))];
        for (n, &(tick, key, vel, length)) in notes.iter().enumerate() {
            let channel = u4::new(n as u8 % 2);
            events.push((
                tick,
                TrackEventKind::Midi { channel, message: MidiMessage::NoteOn { key: u7::new(key), vel: u7::new(vel) } },
            ));
            if let Some(length) = length {
                events.push((
                    tick + length,
                    TrackEventKind::Midi {
                        channel,
                        message: MidiMessage::NoteOff { key: u7::new(key), vel: u7::new(0) },
                    },
                ));
            }
        }
        let end = events.iter().map(|(tick, _)| *tick).max().unwrap_or(0) + 48;
        events.push((end, TrackEventKind::Meta(MetaMessage::EndOfTrack)));
        events.sort_by_key(|(tick, _)| *tick);
        let mut last = 0;
        let track: Vec<TrackEvent<'static>> = events
            .into_iter()
            .map(|(tick, kind)| {
                let delta = u28::new(tick - last);
                last = tick;
                TrackEvent { delta, kind }
            })
            .collect();
        let smf = Smf { header: Header::new(Format::SingleTrack, Timing::Metrical(u15::new(96))), tracks: vec![track] };
        let mut bytes = Vec::new();
        smf.write_std(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn a_clip_s_notes_are_placed_by_beats_from_middle_c_in_whole_bars() {
        // C for a beat, E from half a beat for a beat, and G held from the fourth beat to the end.
        let bytes = file(&[(0, 60, 127, Some(96)), (48, 64, 64, Some(96)), (288, 67, 100, None)]);
        let (sequencer, said) = sequencer_from_midi(&bytes).unwrap();
        assert_eq!(sequencer.root, Root::Fixed(60));
        let notes: Vec<(f64, f64, i32)> =
            sequencer.notes.iter().map(|note| (note.start, note.length, note.semitones)).collect();
        assert_eq!(notes, [(0.0, 1.0, 0), (0.5, 1.0, 4), (3.0, 0.5, 7)]);
        assert_eq!(sequencer.notes[1].velocity, 64.0 / 127.0);
        // Three beats a bar: the G ends in the second.
        assert_eq!(sequencer.loop_length, 6.0);
        assert_eq!(sequencer.channels(), 2);
        assert_eq!(said, "3 notes over 6 beats, on 2 channels.");
    }

    #[test]
    fn a_file_that_is_not_midi_or_has_no_notes_is_refused() {
        assert!(sequencer_from_midi(b"not a file").is_err());
        assert_eq!(sequencer_from_midi(&file(&[])).unwrap_err(), "the MIDI file has no notes");
    }
}
