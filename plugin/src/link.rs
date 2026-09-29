//! The link to the controller: a thread of the plugin's own, which connects to the controller's
//! socket, tries again once a second while it cannot, and carries requests to the editing side
//! and the patch back. It is never the audio thread, and it takes the editing side's lock only
//! for as long as a request takes.

use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use calmsynth_patchfile::SavedPatch;
use calmsynth_protocol::{self as protocol, Frames, FromController, FromPlugin};
use uds_windows::UnixStream;

use crate::editing::Editing;

/// What the plugin and its link share.
pub struct Shared {
    pub editing: Mutex<Option<Editing>>,
    /// Set when the plugin goes, for the link to stop.
    pub stopping: AtomicBool,
    /// Names this instance to the controller.
    pub instance: String,
    /// A patch the host has loaded, until `initialize` takes it up.
    pub loaded: Mutex<Option<SavedPatch>>,
}

impl Shared {
    /// The patch as the host saves it: one loaded and not yet taken up, or the one playing, or
    /// before anything has been built, the one the plugin starts with.
    pub fn saved(&self) -> SavedPatch {
        if let Some(loaded) = self.loaded.lock().expect("never poisoned").as_ref() {
            return loaded.clone();
        }
        match self.editing.lock().expect("never poisoned").as_ref() {
            Some(editing) => calmsynth_patchfile::save(&editing.document, editing.name.as_deref()),
            None => calmsynth_patchfile::save(&crate::patch::patch(), None),
        }
    }
}

/// How long the link waits on the socket before looking at whether it should stop, and at what
/// the audio thread has handed back.
const LOOK: Duration = Duration::from_millis(100);

/// Runs until the plugin stops it, connecting to the controller's socket at `path`.
pub fn run(shared: Arc<Shared>, path: std::path::PathBuf) {
    while !shared.stopping.load(Ordering::Relaxed) {
        drop_returned(&shared);
        if let Ok(stream) = UnixStream::connect(&path) {
            crate::log("connected to the controller");
            converse(&shared, stream);
            crate::log("the controller's connection ended");
        }
        // Not listening, or the connection ended: look again in a second, a little at a time. A
        // controller that refuses the plugin at once, as one of another protocol does, is then
        // tried once a second and not as fast as the socket allows.
        for _ in 0..10 {
            if shared.stopping.load(Ordering::Relaxed) {
                return;
            }
            std::thread::sleep(LOOK);
            drop_returned(&shared);
        }
    }
}

fn drop_returned(shared: &Shared) {
    if let Some(editing) = shared.editing.lock().expect("never poisoned").as_mut() {
        editing.drop_returned();
    }
}

/// Talks to one connected controller until it goes or the plugin stops.
fn converse(shared: &Shared, mut stream: UnixStream) {
    if stream.set_read_timeout(Some(LOOK)).is_err() {
        return;
    }
    let hello = FromPlugin::Hello(protocol::Hello {
        protocol: protocol::PROTOCOL,
        synth: "CalmSynth".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        instance: shared.instance.clone(),
        name: shared
            .editing
            .lock()
            .expect("never poisoned")
            .as_ref()
            .and_then(|editing| editing.name.clone()),
        catalogue: crate::editing::catalogue()
            .into_iter()
            .map(|kind| protocol::Kind {
                key: kind.key.into(),
                title: kind.title.into(),
                category: kind.category.into(),
                description: kind.description.into(),
            })
            .collect(),
    });
    if stream.write_all(&protocol::frame(&hello)).is_err() {
        return;
    }
    let mut sent_revision = None;
    let mut frames = Frames::new();
    let mut buffer = vec![0u8; 64 * 1024];
    while !shared.stopping.load(Ordering::Relaxed) {
        // The patch whenever it has changed, by a request or otherwise.
        let outgoing = {
            let mut editing = shared.editing.lock().expect("never poisoned");
            let Some(editing) = editing.as_mut() else {
                std::thread::sleep(LOOK);
                continue;
            };
            editing.drop_returned();
            (sent_revision != Some(editing.revision)).then(|| {
                sent_revision = Some(editing.revision);
                FromPlugin::Patch(editing.patch())
            })
        };
        if let Some(patch) = outgoing {
            if stream.write_all(&protocol::frame(&patch)).is_err() {
                return;
            }
        }
        match stream.read(&mut buffer) {
            Ok(0) => return,
            Ok(read) => frames.push(&buffer[..read]),
            Err(error) if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
        while let Some(message) = frames.next::<FromController>() {
            let Ok(FromController::Request(request)) = message else {
                crate::log("the controller sent what is not a message");
                return;
            };
            let reply = {
                let mut editing = shared.editing.lock().expect("never poisoned");
                match editing.as_mut() {
                    Some(editing) => editing.apply(request),
                    None => protocol::Reply {
                        id: request.id,
                        revision: 0,
                        error: Some("the synthesizer is not running yet".into()),
                        made: None,
                    },
                }
            };
            if stream
                .write_all(&protocol::frame(&FromPlugin::Reply(reply)))
                .is_err()
            {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use calmsynth_engine::{EngineConfig, Planner};
    use calmsynth_protocol::{Command, Request};
    use uds_windows::UnixListener;

    use super::*;

    /// Reads messages from the plugin until one comes that `wanted` accepts.
    fn until(
        stream: &mut UnixStream,
        frames: &mut Frames,
        wanted: impl Fn(&FromPlugin) -> bool,
    ) -> FromPlugin {
        let mut buffer = [0u8; 4096];
        loop {
            while let Some(message) = frames.next::<FromPlugin>() {
                let message = message.unwrap();
                if wanted(&message) {
                    return message;
                }
            }
            let read = stream.read(&mut buffer).unwrap();
            assert!(read > 0, "the plugin went");
            frames.push(&buffer[..read]);
        }
    }

    #[test]
    fn a_controller_hears_the_patch_and_changes_it() {
        let path = std::env::temp_dir().join(format!("calmsynth-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();

        let config = EngineConfig {
            sample_rate: 48_000.0,
        };
        let (to_audio, mut plans) = rtrb::RingBuffer::new(8);
        let (_finished, returned) = rtrb::RingBuffer::new(8);
        let shared = Arc::new(Shared {
            editing: Mutex::new(Some(Editing {
                document: crate::patch::patch(),
                planner: Planner::new(config),
                revision: 0,
                name: None,
                to_audio,
                returned,
            })),
            stopping: AtomicBool::new(false),
            instance: "test".into(),
            loaded: Mutex::new(None),
        });
        let link = {
            let (shared, path) = (Arc::clone(&shared), path.clone());
            std::thread::spawn(move || run(shared, path))
        };

        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut frames = Frames::new();
        let hello = until(&mut stream, &mut frames, |_| true);
        assert!(
            matches!(&hello, FromPlugin::Hello(hello) if hello.instance == "test" && hello.protocol == protocol::PROTOCOL)
        );
        let first = until(&mut stream, &mut frames, |m| {
            matches!(m, FromPlugin::Patch(_))
        });
        let FromPlugin::Patch(first) = first else {
            unreachable!()
        };
        assert_eq!((first.revision, first.patch.voices), (0, 16));

        let ask = |stream: &mut UnixStream, id, command| {
            let request = FromController::Request(Request { id, command });
            stream.write_all(&protocol::frame(&request)).unwrap();
        };
        ask(&mut stream, 1, Command::SetVoices { voices: 8 });
        let reply = until(&mut stream, &mut frames, |m| {
            matches!(m, FromPlugin::Reply(_))
        });
        assert_eq!(
            reply,
            FromPlugin::Reply(protocol::Reply {
                id: 1,
                revision: 1,
                error: None,
                made: None,
            })
        );
        let changed = until(&mut stream, &mut frames, |m| {
            matches!(m, FromPlugin::Patch(_))
        });
        let FromPlugin::Patch(changed) = changed else {
            unreachable!()
        };
        assert_eq!((changed.revision, changed.patch.voices), (1, 8));
        assert!(plans.pop().is_ok(), "a new plan went to the audio thread");

        ask(&mut stream, 2, Command::RemoveModule { module: 999 });
        let refused = until(&mut stream, &mut frames, |m| {
            matches!(m, FromPlugin::Reply(_))
        });
        assert_eq!(
            refused,
            FromPlugin::Reply(protocol::Reply {
                id: 2,
                revision: 1,
                error: Some("there is no such module".into()),
                made: None,
            })
        );
        assert!(plans.pop().is_err(), "a refusal builds no plan");

        shared.stopping.store(true, Ordering::Relaxed);
        link.join().unwrap();
        let _ = std::fs::remove_file(&path);
    }
}
