//! Renders the improviser to a MIDI file, for listening in a DAW: the left hand on channel 1, the
//! right on 2, the player's notes (if heard) on 3, each its own track, and the chords as markers.
//! Beside it, a .txt of what it did.
//!
//! cargo run -p calmsynth-improviser --example midi -- --out x.mid [--seconds 90] [--seed 1]
//!     [--bpm 100] [--steer played.mid] [--adventure 0.4] [--chord-beats 4] [--restlessness 0.4]
//!     [--deferral 4] [--deja-vu 0.4] [--heard] [--no-echoes] [--no-keys] [--no-cadences]
//!     [--no-lines] [--no-voice-leading] [--no-phrases] [--key C|Am|F#...]
//!     [--left-pulse 0.6] [--right-pulse 0.35] [--left-density 1] [--right-density 2]
//!     [--left-flurry 0.2] [--right-flurry 0.5]
//!     [--left-gestures b,s,st,br,p,m] [--right-gestures b,s,st,br,p,m]
//!
//! A steering file's notes are played to it as the player's, at their times in that file.

use std::collections::BTreeMap;

use calmsynth_improviser::{Improviser, Key, NoteEvent, Part, Settings, theory::NAMES};
use midly::num::{u4, u7, u15, u24, u28};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};

const PPQ: u16 = 480;

fn parse_key(s: &str) -> Key {
    let minor = s.ends_with('m');
    let name = s.trim_end_matches('m');
    let flats = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
    let sharps = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let tonic = flats
        .iter()
        .position(|n| n.eq_ignore_ascii_case(name))
        .or_else(|| sharps.iter().position(|n| n.eq_ignore_ascii_case(name)))
        .unwrap_or_else(|| panic!("no key {s}")) as u8;
    Key { tonic, minor }
}

/// A MIDI file's notes as (seconds, key, velocity or none for its end), by its first tempo.
fn read_steering(path: &str) -> Vec<(f64, u8, Option<f64>)> {
    let bytes = std::fs::read(path).expect("read the steering file");
    let smf = Smf::parse(&bytes).expect("parse the steering file");
    let Timing::Metrical(ppq) = smf.header.timing else { panic!("timecode files are not read") };
    let mut tempo = 500_000.0;
    for track in &smf.tracks {
        for e in track {
            if let TrackEventKind::Meta(MetaMessage::Tempo(t)) = e.kind {
                tempo = t.as_int() as f64;
            }
        }
    }
    let seconds_per_tick = tempo / 1e6 / ppq.as_int() as f64;
    let mut notes = Vec::new();
    for track in &smf.tracks {
        let mut ticks = 0u64;
        for e in track {
            ticks += e.delta.as_int() as u64;
            let t = ticks as f64 * seconds_per_tick;
            if let TrackEventKind::Midi { message, .. } = e.kind {
                match message {
                    MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                        notes.push((t, key.as_int(), Some(vel.as_int() as f64 / 127.0)))
                    }
                    MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                        notes.push((t, key.as_int(), None))
                    }
                    _ => {}
                }
            }
        }
    }
    notes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.is_some().cmp(&b.2.is_some())));
    notes
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut i = 0;
    while i < args.len() {
        let name = args[i].trim_start_matches("--").to_string();
        if matches!(
            name.as_str(),
            "heard" | "no-echoes" | "no-keys" | "no-cadences" | "no-lines" | "no-voice-leading" | "no-phrases"
        ) {
            flags.insert(name, "true".into());
            i += 1;
        } else {
            flags.insert(name, args.get(i + 1).cloned().unwrap_or_default());
            i += 2;
        }
    }
    let num = |name: &str, default: f64| flags.get(name).map(|v| v.parse::<f64>().expect(name)).unwrap_or(default);
    let gestures = |name: &str, default: [f64; 6]| -> [f64; 6] {
        flags.get(name).map_or(default, |v| {
            let w: Vec<f64> = v.split(',').map(|x| x.parse().expect(name)).collect();
            [w[0], w[1], w[2], w[3], w[4], w[5]]
        })
    };

    let mut s = Settings::default();
    s.adventure = num("adventure", s.adventure);
    s.chord_beats = num("chord-beats", s.chord_beats);
    s.restlessness = num("restlessness", s.restlessness);
    s.longest_deferral = num("deferral", s.longest_deferral);
    s.deja_vu = num("deja-vu", s.deja_vu);
    s.player_heard = flags.contains_key("heard");
    s.echoes = !flags.contains_key("no-echoes");
    s.follows_keys = !flags.contains_key("no-keys");
    s.cadences = !flags.contains_key("no-cadences");
    s.lines = !flags.contains_key("no-lines");
    s.voice_leading = !flags.contains_key("no-voice-leading");
    s.phrases = !flags.contains_key("no-phrases");
    if let Some(k) = flags.get("key") {
        s.key = parse_key(k);
    }
    s.left.pulse = num("left-pulse", s.left.pulse);
    s.right.pulse = num("right-pulse", s.right.pulse);
    s.left.density = num("left-density", s.left.density);
    s.right.density = num("right-density", s.right.density);
    s.left.flurry = num("left-flurry", s.left.flurry);
    s.right.flurry = num("right-flurry", s.right.flurry);
    s.left.gestures = gestures("left-gestures", s.left.gestures);
    s.right.gestures = gestures("right-gestures", s.right.gestures);

    let seconds = num("seconds", 90.0);
    let bpm = num("bpm", 100.0);
    let seed = num("seed", 1.0) as u64;
    let out_path = flags.get("out").cloned().unwrap_or_else(|| "improvised.mid".into());
    let steering = flags.get("steer").map(|p| read_steering(p)).unwrap_or_default();

    let mut imp = Improviser::new(s, seed);
    let mut events: Vec<NoteEvent> = Vec::new();
    let mut log = imp.take_log();
    // 1024ths of a second, so that the steps add up exactly.
    let step = 1.0 / 1024.0;
    let mut steps = 0u64;
    let mut next = 0;
    while (steps as f64) * step < seconds {
        let t = steps as f64 * step;
        while next < steering.len() && steering[next].0 <= t {
            let (_, key, velocity) = steering[next];
            match velocity {
                Some(v) => imp.key_down(key, v),
                None => imp.key_up(key),
            }
            next += 1;
        }
        imp.advance(step, bpm, &mut events);
        log.extend(imp.take_log());
        steps += 1;
    }
    // Whatever still sounds ends at the close.
    let mut sounding = [None::<Part>; 128];
    for e in &events {
        sounding[e.note as usize] = if e.on { Some(e.part) } else { None };
    }
    for (note, part) in sounding.iter().enumerate() {
        if let Some(part) = part {
            events.push(NoteEvent { time: seconds, note: note as u8, velocity: 0.0, on: false, part: *part });
        }
    }

    let ticks = |seconds: f64| (seconds * bpm / 60.0 * PPQ as f64).round() as u64;
    let mut tracks: Vec<Vec<TrackEvent>> = Vec::new();
    // The chords, as markers.
    let mut markers: Vec<(u64, Vec<u8>)> = Vec::new();
    for line in &log {
        if let Some(rest) = line.strip_prefix("beat ")
            && let Some((beat, what)) = rest.split_once(": ")
            && let Ok(b) = beat.parse::<f64>()
        {
            markers.push(((b * PPQ as f64).round() as u64, what.as_bytes().to_vec()));
        }
    }
    let mut conductor = vec![TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new((60e6 / bpm) as u32))),
    }];
    let mut last = 0;
    for (at, text) in &markers {
        conductor.push(TrackEvent {
            delta: u28::new((at.saturating_sub(last)) as u32),
            kind: TrackEventKind::Meta(MetaMessage::Marker(text)),
        });
        last = (*at).max(last);
    }
    conductor.push(TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::EndOfTrack) });
    tracks.push(conductor);
    let names: [(&[u8], Part, u8); 3] =
        [(b"left hand", Part::Left, 0), (b"right hand", Part::Right, 1), (b"player", Part::Player, 2)];
    for (name, part, channel) in names {
        let mut track =
            vec![TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::TrackName(name)) }];
        let mut last = 0;
        let mut mine: Vec<&NoteEvent> = events.iter().filter(|e| e.part == part).collect();
        mine.sort_by(|a, b| a.time.total_cmp(&b.time).then(a.on.cmp(&b.on)));
        for e in mine {
            let at = ticks(e.time);
            let message = if e.on {
                MidiMessage::NoteOn {
                    key: u7::new(e.note),
                    vel: u7::new(((e.velocity * 127.0).round() as u8).clamp(1, 127)),
                }
            } else {
                MidiMessage::NoteOff { key: u7::new(e.note), vel: u7::new(0) }
            };
            track.push(TrackEvent {
                delta: u28::new(at.saturating_sub(last) as u32),
                kind: TrackEventKind::Midi { channel: u4::new(channel), message },
            });
            last = at.max(last);
        }
        track.push(TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::EndOfTrack) });
        tracks.push(track);
    }
    let smf = Smf { header: Header::new(Format::Parallel, Timing::Metrical(u15::new(PPQ))), tracks };
    smf.save(&out_path).expect("write the MIDI file");
    let txt = std::path::Path::new(&out_path).with_extension("txt");
    std::fs::write(&txt, log.join("\n") + "\n").expect("write the log");
    let _ = NAMES;
    // How often each hand plays, counting the notes within 60 ms of each other as one.
    let beats = seconds * bpm / 60.0;
    for part in [Part::Left, Part::Right] {
        let mut onsets: Vec<f64> = events.iter().filter(|e| e.on && e.part == part).map(|e| e.time).collect();
        onsets.sort_by(f64::total_cmp);
        let gestures = onsets.windows(2).filter(|w| w[1] - w[0] > 0.06).count() + 1;
        println!("{part:?}: {} notes, {:.2} gestures a beat", onsets.len(), gestures as f64 / beats);
    }
    println!(
        "{} notes, {} chords: {} and {}",
        events.iter().filter(|e| e.on).count(),
        markers.len(),
        out_path,
        txt.display()
    );
}
