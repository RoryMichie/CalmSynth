//! One sample of every message, kept as JSON in the fixtures directory. Each test checks that the
//! message serialises to its fixture and the fixture reads back as the message; with
//! CALMSYNTH_RECORD=1 set, it writes the fixture instead. The controller's tests read the same
//! files.

use std::path::PathBuf;

use super::*;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(format!("{name}.json"))
}

fn check<T>(name: &str, message: T)
where
    T: Serialize + for<'a> Deserialize<'a> + PartialEq + std::fmt::Debug,
{
    let json = serde_json::to_string_pretty(&message).unwrap() + "\n";
    let path = fixture(name);
    if std::env::var_os("CALMSYNTH_RECORD").is_some() {
        std::fs::write(&path, &json).unwrap();
    }
    let kept = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("no fixture {name}; run with CALMSYNTH_RECORD=1"));
    assert_eq!(
        json.replace("\r\n", "\n"),
        kept.replace("\r\n", "\n"),
        "{name} has drifted"
    );
    let read: T = serde_json::from_str(&kept).unwrap();
    assert_eq!(read, message);
}

fn sample_patch() -> Patch {
    Patch {
        voices: 16,
        modules: vec![
            Module {
                id: 0,
                name: "output".into(),
                voicing: Voicing::Global,
                inputs: vec![Input {
                    name: "audio".into(),
                    stereo: true,
                    rest: 0.0,
                    usually: Combines::Adds,
                }],
                outputs: vec![],
            },
            Module {
                id: 1,
                name: "oscillator".into(),
                voicing: Voicing::PerVoice,
                inputs: vec![
                    Input {
                        name: "pitch".into(),
                        stereo: true,
                        rest: 0.0,
                        usually: Combines::Adds,
                    },
                    Input {
                        name: "phase".into(),
                        stereo: true,
                        rest: 0.0,
                        usually: Combines::Adds,
                    },
                ],
                outputs: vec![Output {
                    name: "audio".into(),
                    stereo: true,
                    lowest: -1.0,
                    highest: 1.0,
                }],
            },
        ],
        connections: vec![Connection {
            id: 0,
            from: End { module: 1, port: 0 },
            to: End { module: 0, port: 0 },
            delayed: false,
            combines: Combines::Adds,
        }],
    }
}

#[test]
fn hello() {
    check(
        "hello",
        FromPlugin::Hello(Hello {
            protocol: PROTOCOL,
            synth: "CalmSynth".into(),
            version: "0.1.0".into(),
            instance: "5f3a9c1e".into(),
            name: Some("Bass".into()),
        }),
    );
}

#[test]
fn patch() {
    check(
        "patch",
        FromPlugin::Patch(PatchMessage {
            revision: 3,
            patch: sample_patch(),
        }),
    );
}

#[test]
fn replies() {
    check(
        "reply-done",
        FromPlugin::Reply(Reply {
            id: 7,
            revision: 4,
            error: None,
        }),
    );
    check(
        "reply-refused",
        FromPlugin::Reply(Reply {
            id: 8,
            revision: 4,
            error: Some("a cycle needs a delayed connection in it".into()),
        }),
    );
}

#[test]
fn requests() {
    let request = |id, command| FromController::Request(Request { id, command });
    let end = |module, port| End { module, port };
    check(
        "request-connect",
        request(
            1,
            Command::Connect {
                from: end(1, 0),
                to: end(0, 0),
            },
        ),
    );
    check(
        "request-disconnect",
        request(2, Command::Disconnect { connection: 0 }),
    );
    check(
        "request-modulate",
        request(
            3,
            Command::Modulate {
                from: end(2, 0),
                to: end(1, 0),
                minimum: -0.5,
                maximum: 0.5,
            },
        ),
    );
    check("request-remove", request(4, Command::Remove { module: 2 }));
    check(
        "request-set-combines",
        request(
            5,
            Command::SetCombines {
                connection: 0,
                combines: Combines::Multiplies,
            },
        ),
    );
    check(
        "request-set-delayed",
        request(
            6,
            Command::SetDelayed {
                connection: 0,
                delayed: true,
            },
        ),
    );
    check(
        "request-set-voices",
        request(7, Command::SetVoices { voices: 8 }),
    );
}

#[test]
fn frames_arrive_in_pieces_of_any_size() {
    let messages = [
        FromPlugin::Reply(Reply {
            id: 1,
            revision: 1,
            error: None,
        }),
        FromPlugin::Patch(PatchMessage {
            revision: 2,
            patch: sample_patch(),
        }),
    ];
    let bytes: Vec<u8> = messages.iter().flat_map(frame).collect();
    for piece in [1, 3, 7, 1000] {
        let mut frames = Frames::new();
        let mut read = Vec::new();
        for chunk in bytes.chunks(piece) {
            frames.push(chunk);
            while let Some(message) = frames.next::<FromPlugin>() {
                read.push(message.unwrap());
            }
        }
        assert_eq!(read, messages, "in pieces of {piece}");
    }
}

#[test]
fn a_frame_too_long_is_refused() {
    let mut frames = Frames::new();
    frames.push(&((MOST_FRAME as u32) + 1).to_le_bytes());
    assert!(matches!(
        frames.next::<FromPlugin>(),
        Some(Err(FrameError::TooLong(_)))
    ));
}
