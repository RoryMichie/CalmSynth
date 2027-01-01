//! The editing side: the patch, the planner, and turning a controller's request into an edit, a
//! new plan for the audio thread, and a reply. It lives behind a lock that only the host's main
//! thread and the link to the controller take; the audio thread never does.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_editing::Surroundings;
use calmsynth_engine::{Document, End, Handover, ModuleId, Planner, Played};
use calmsynth_protocol as protocol;

use crate::params::{Params, SavedSlot};

/// What the editing side sends the audio thread, in the order it was done: a new plan, or a
/// rest set, which needs none; with the host's slot for the rest where it has one and the host
/// is to be told.
pub enum ToAudio {
    Plan(Box<Handover>),
    Rest {
        input: End,
        value: f32,
        slot: Option<usize>,
    },
    /// A sample for a module that is playing one, in its place, with no new plan
    /// (`Engine::set_sample`): no note is cut.
    Sample {
        module: ModuleId,
        sample: Arc<calmsynth_dsp::sample::Prepared>,
    },
}

/// What the audio thread has finished with and hands back, to be dropped on the editing side:
/// a plan another took the place of, or a reference to a sample another took the place of.
pub enum Finished {
    Plan(#[allow(dead_code, reason = "held only to be dropped")] Box<Handover>),
    Sample(#[allow(dead_code, reason = "held only to be dropped")] Arc<calmsynth_dsp::sample::Prepared>),
}

/// The patch and what builds its plans, with the ends of the two queues to and from the audio
/// thread.
pub struct Editing {
    pub document: Document,
    pub planner: Planner,
    /// Counts the patch's changes.
    pub revision: u64,
    /// The revision at which the patch was last saved to a file, opened, initialized, or loaded
    /// by the host: where it is the revision, nothing would be lost by initializing.
    pub saved_revision: u64,
    /// The init patch's file: `protocol::init_patch_path`, but in tests.
    pub init_path: Option<std::path::PathBuf>,
    /// What the player called the instance, saved with the patch.
    pub name: Option<String>,
    /// Who made the patch and what it is, saved with it, and taken from a patch file loaded as
    /// the name is not.
    pub about: calmsynth_patchfile::About,
    /// What the instance adds to the velocity of every note its host plays, from -127 to 127,
    /// read by the audio thread (link::Shared::velocity_add); the instance's, not the patch's.
    pub velocity_add: Arc<AtomicI32>,
    /// The limiter and the level tone, read by the audio thread (link::Shared::safety).
    pub safety: Arc<crate::safety::Settings>,
    /// The host's tempo, as the bits of an f32, written by the audio thread
    /// (link::Shared::tempo), for an edit that plays the patch.
    pub tempo: Arc<AtomicU32>,
    /// New plans and rests set, to the audio thread, in order: a plan carries every rest set
    /// before it was built, and a rest set after it reaches the audio thread after it.
    pub to_audio: rtrb::Producer<ToAudio>,
    /// Plans and samples the audio thread has finished with, to be dropped here.
    pub returned: rtrb::Consumer<Finished>,
    /// Keys a client plays, to the audio thread.
    pub to_play: rtrb::Producer<crate::playing::ToPlay>,
    /// How many samples late the patch's output is by its latest plan, which the host is told
    /// of when it differs from what it was last told (link::Shared::restart_if_later).
    pub latency: usize,
    /// The host's parameters, given to the patch's parts.
    pub params: Arc<Params>,
    /// Rests the host has moved since the link last told the controller.
    pub moved: Vec<protocol::RestMoved>,
    /// What each wavetable oscillator's table was before each change an editor made to it, the
    /// latest last, for undoing.
    pub tables_before: TablesBefore,
    /// What the last randomize moved, for Undo randomize; empty where there is nothing to undo.
    pub last_roll: Vec<calmsynth_editing::randomize::Change>,
    /// The controller's library folder: where the .ccm files `#! use` names are read from, for
    /// code sent without them, after a loaded .ccm file's own folder.
    pub code_folder: Option<std::path::PathBuf>,
    /// The patch as it was before files were tried in its place (`hold_patch`), until it is
    /// let go of or had back (`release_patch`).
    pub held: Option<Held>,
}

/// A patch kept while files are tried in its place: what `release_patch` puts back.
pub struct Held {
    document: Document,
    about: calmsynth_patchfile::About,
    /// Whether it had changed since it was last saved, which it has again once it is back.
    unsaved: bool,
    tables_before: TablesBefore,
    last_roll: Vec<calmsynth_editing::randomize::Change>,
    /// Where every macro was, the first at 0; a file tried moves them to where it has them.
    macros: Vec<f32>,
}

/// A module's tables before their changes, each with its name, the latest last.
pub type TablesBefore = HashMap<ModuleId, Vec<(Arc<Wavetable>, String)>>;

/// How many changes to one table can be undone. A table before a change is shared with the
/// engine for as long as it is played, and costs its memory after: 2 MB for 256 frames.
const MOST_UNDONE: usize = 32;

/// Plays a patch away from the host, one key held for so many seconds and let go, until it is
/// silent, and writes what it played to a WAV file: at the rate and with the macros of where
/// the patch is played.
pub fn render(
    document: &Document,
    surroundings: &Surroundings,
    key: u8,
    seconds: f64,
    velocity: f32,
    path: &str,
) -> Result<(), String> {
    calmsynth_render::notes::held_to_file(
        document,
        surroundings.sample_rate.round() as u32,
        &surroundings.macros,
        surroundings.tempo,
        key,
        velocity,
        seconds,
        std::path::Path::new(path),
    )
}

/// What a value from the host turned out to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Nothing: no slot, or refused.
    Nothing,
    /// A rest moved: the patch is otherwise as it was, and `moved` has it for the controller.
    Rest,
    /// A setting changed, or a file loaded: an edit, with a new plan.
    Setting,
}

impl Editing {
    /// Drops the plans and samples the audio thread has handed back.
    pub fn drop_returned(&mut self) {
        while self.returned.pop().is_ok() {}
    }

    /// Where the patch is played, for an edit that plays it: at the host's rate and tempo, with
    /// the macros given, each its number from 1 and where it is.
    pub fn surroundings(&self, macros: Vec<(usize, f32)>) -> Surroundings {
        Surroundings {
            sample_rate: self.planner.config().sample_rate,
            macros,
            tempo: f32::from_bits(self.tempo.load(Ordering::Relaxed)),
        }
    }

    /// Gives a module the table an edit made, or says why the edit made none: the table it had
    /// is kept for undoing, unless this is an undoing; a new plan goes to the audio thread.
    pub fn install_table(
        &mut self,
        id: u64,
        module: ModuleId,
        made: Result<(Arc<Wavetable>, String), String>,
        undoing: bool,
    ) -> protocol::Reply {
        let done = (|| {
            let (table, name) = made?;
            if self.to_audio.slots() == 0 {
                return Err("the synthesizer is busy; try again".to_string());
            }
            let before = calmsynth_editing::table_of(&self.document, module)?;
            let mut edited = self.document.clone();
            calmsynth_editing::set_table(&mut edited, module, table, name)?;
            Ok((edited, before))
        })();
        let error = match done {
            Ok((edited, before)) => {
                self.document = edited;
                self.revision += 1;
                let handover = self.planner.plan(&self.document);
                self.latency = handover.plan().latency();
                self.send(ToAudio::Plan(handover));
                self.params.reconcile(&self.document);
                if !undoing {
                    self.keep_before(module, before);
                }
                None
            }
            Err(error) => Some(error),
        };
        protocol::Reply { id, revision: self.revision, error, made: None, table: None, said: Vec::new(), read: None }
    }

    /// Puts a roll on the patch, heard already off the lock (link::randomized), or says why
    /// there is none; what it moved is kept for Undo randomize.
    pub fn install_roll(
        &mut self,
        id: u64,
        rolled: Result<Vec<calmsynth_editing::randomize::Change>, String>,
    ) -> protocol::Reply {
        let done = rolled.and_then(|changes| {
            let mut edited = self.document.clone();
            calmsynth_editing::randomize::apply(&mut edited, &changes)?;
            Ok((edited, changes))
        });
        let error = match done {
            Ok((edited, changes)) => self.commit(edited).map(|()| self.last_roll = changes).err(),
            Err(error) => Some(error),
        };
        self.reply(id, error)
    }

    /// Takes the last roll off the patch, keeping every edit since.
    fn undo_roll(&mut self, id: u64) -> protocol::Reply {
        if self.last_roll.is_empty() {
            return self.reply(id, Some("nothing has been randomized".into()));
        }
        let mut edited = self.document.clone();
        let error = match calmsynth_editing::randomize::undo(&mut edited, &self.last_roll) {
            Ok(()) => self.commit(edited).map(|()| self.last_roll.clear()).err(),
            Err(error) => Some(error),
        };
        self.reply(id, error)
    }

    /// Plays an edited patch in place of this one: a new revision and a new plan.
    fn commit(&mut self, edited: Document) -> Result<(), String> {
        if self.to_audio.slots() == 0 {
            return Err("the synthesizer is busy; try again".to_string());
        }
        self.document = edited;
        self.revision += 1;
        let handover = self.planner.plan(&self.document);
        self.latency = handover.plan().latency();
        self.send(ToAudio::Plan(handover));
        self.params.reconcile(&self.document);
        Ok(())
    }

    /// Keeps the patch as it stands, unless one is kept already, for files to be tried in its
    /// place.
    fn hold(&mut self) {
        if self.held.is_some() {
            return;
        }
        self.held = Some(Held {
            document: self.document.clone(),
            about: self.about.clone(),
            unsaved: self.unsaved(),
            tables_before: self.tables_before.clone(),
            last_roll: self.last_roll.clone(),
            macros: (0..calmsynth_engine::MACROS).map(|index| self.params.macro_value(index)).collect(),
        });
    }

    /// Lets go of the patch held, playing it again in place of what was tried where `restore`:
    /// as it was, unsaved if it was, its macros where they were, and what could be undone in
    /// it still to undo. With none held, nothing happens. Whether a patch was put back.
    pub fn release(&mut self, restore: bool) -> Result<bool, String> {
        let Some(held) = self.held.take() else { return Ok(false) };
        if !restore {
            return Ok(false);
        }
        if self.to_audio.slots() == 0 {
            self.held = Some(held);
            return Err("the synthesizer is busy; try again".to_string());
        }
        self.document = held.document;
        self.about = held.about;
        self.tables_before = held.tables_before;
        self.last_roll = held.last_roll;
        self.revision += 1;
        // A revision behind is never the revision again, so the patch stays unsaved until saved.
        self.saved_revision = if held.unsaved { self.revision - 1 } else { self.revision };
        let handover = self.planner.plan(&self.document);
        self.latency = handover.plan().latency();
        self.send(ToAudio::Plan(handover));
        self.params.reconcile(&self.document);
        for (index, value) in held.macros.into_iter().enumerate() {
            if self.params.macro_value(index) != value {
                self.params.move_macro(index, value);
            }
        }
        Ok(true)
    }

    /// A reply that says only whether the request was carried out.
    fn reply(&self, id: u64, error: Option<String>) -> protocol::Reply {
        protocol::Reply { id, revision: self.revision, error, made: None, table: None, said: Vec::new(), read: None }
    }

    /// Carries out a request, and says what became of it.
    pub fn apply(&mut self, mut request: protocol::Request) -> protocol::Reply {
        // Code sent without its library has the files it uses read from the .ccm file's own
        // folder, where it comes from one, and then the library folder.
        let read = |text: &str, beside: Option<&std::path::Path>| -> Vec<protocol::CodeFile> {
            let folders: Vec<&std::path::Path> = beside.into_iter().chain(self.code_folder.as_deref()).collect();
            calmsynth_patchfile::read_library(text, &folders)
                .into_iter()
                .map(|(name, text)| protocol::CodeFile { name, text })
                .collect()
        };
        match &mut request.command {
            protocol::Command::SetSetting { value: protocol::SettingChange::Code { text, library }, .. }
                if library.is_empty() =>
            {
                *library = read(text, None);
            }
            protocol::Command::LoadCode { path, library, .. } if library.is_empty() => {
                if let Ok(text) = std::fs::read_to_string(&*path) {
                    let ccm = calmsynth_patchfile::ccm::parse(&text).unwrap_or_default();
                    *library = read(&format!("{}\n{}", ccm.code, ccm.spectrum), std::path::Path::new(&*path).parent());
                }
            }
            _ => {}
        }
        // A Serum preset is imported into a patch file beside the import's others, which is then
        // loaded as any is; the import's report is in the file, as its description.
        if let protocol::Command::ImportSerum { path } = &request.command {
            let preset = std::path::Path::new(path);
            let stem = preset.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "preset".into());
            let folder = std::env::temp_dir().join("calmsynth-import");
            let made = std::fs::create_dir_all(&folder)
                .map_err(|error| format!("could not make {}: {error}", folder.display()))
                .and_then(|()| {
                    let out = folder.join(format!("{stem}.calmsynth"));
                    // A preset made wrongly must not take the host down with it: whatever the
                    // import trips on is a refusal.
                    // A Surge XT or Electra X preset, told by its plugin id, comes the same way.
                    std::panic::catch_unwind(|| {
                        if calmsynth_cli::is_surge_preset(preset) {
                            calmsynth_cli::import_surge_quietly(preset, &out)
                        } else if calmsynth_cli::is_electra_preset(preset) {
                            calmsynth_cli::import_electra_quietly(preset, &out)
                        } else {
                            calmsynth_cli::import_serum_quietly(preset, &out)
                        }
                    })
                    .unwrap_or_else(|_| {
                        Err(format!("{} could not be read as a Serum, Surge XT, or Electra X preset", preset.display()))
                    })
                    .map(|_| out)
                });
            return match made {
                Ok(out) => self.apply(protocol::Request {
                    id: request.id,
                    command: protocol::Command::LoadPatch { path: out.to_string_lossy().into_owned() },
                }),
                Err(error) => protocol::Reply {
                    id: request.id,
                    revision: self.revision,
                    error: Some(error),
                    made: None,
                    table: None,
                    said: Vec::new(),
                    read: None,
                },
            };
        }
        // A DX7 voice likewise, from the voice's number in its file.
        if let protocol::Command::ImportDx7 { path, voice } = &request.command {
            let file = std::path::Path::new(path);
            let folder = std::env::temp_dir().join("calmsynth-import");
            let made = std::panic::catch_unwind(|| calmsynth_cli::import_dx7_quietly(file, *voice as usize, &folder))
                .unwrap_or_else(|_| Err(format!("{} could not be read as DX7 sysex", file.display())));
            return match made {
                Ok((out, _, _)) => self.apply(protocol::Request {
                    id: request.id,
                    command: protocol::Command::LoadPatch { path: out.to_string_lossy().into_owned() },
                }),
                Err(error) => protocol::Reply {
                    id: request.id,
                    revision: self.revision,
                    error: Some(error),
                    made: None,
                    table: None,
                    said: Vec::new(),
                    read: None,
                },
            };
        }
        // Reading a table changes nothing, and neither does writing it to a file.
        if let protocol::Command::ReadTable { module, frame } = &request.command {
            let module = ModuleId::from_number(*module);
            let undo = self.tables_before.get(&module).map_or(0, Vec::len) as u32;
            let (error, table) = match calmsynth_editing::read_table(&self.document, module, *frame, undo) {
                Ok(table) => (None, Some(table)),
                Err(error) => (Some(error), None),
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table,
                said: Vec::new(),
                read: None,
            };
        }
        // Reading a patch from a file, to choose modules of it, changes nothing.
        if let protocol::Command::ReadPatch { path } = &request.command {
            let (error, read) = match calmsynth_editing::read_patch(path) {
                Ok(document) => {
                    let message = calmsynth_editing::patch_message(&document, None, 0, 0);
                    (None, Some(Box::new(message.patch)))
                }
                Err(error) => (Some(error), None),
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read,
            };
        }
        if let protocol::Command::SaveCode { module, path } = &request.command {
            let error = calmsynth_editing::save_code(&self.document, ModuleId::from_number(*module), path).err();
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        if let protocol::Command::CopyModule { module, path } = &request.command {
            let error = calmsynth_editing::copy_module(&self.document, ModuleId::from_number(*module), path).err();
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        if let protocol::Command::SaveTable { module, path } = &request.command {
            let error = calmsynth_editing::save_table(&self.document, ModuleId::from_number(*module), path).err();
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        // A table's change keeps the table before it, and an undoing gives that back.
        if let protocol::Command::EditTable { module, edit } = &request.command {
            let module = ModuleId::from_number(*module);
            if matches!(edit, protocol::TableEdit::Undo) {
                // Taken from what is kept only once there is room to send the plan.
                let before = if self.to_audio.slots() == 0 {
                    Err("the synthesizer is busy; try again".to_string())
                } else {
                    self.tables_before.get_mut(&module).and_then(Vec::pop).ok_or_else(|| "nothing to undo".to_string())
                };
                return self.install_table(request.id, module, before, true);
            }
            let made = calmsynth_editing::made_table(&self.document, module, edit, &self.surroundings(Vec::new()));
            return self.install_table(request.id, module, made, false);
        }
        // Saving changes nothing.
        if let protocol::Command::SavePatch { path } = &request.command {
            // A file keeps where the host has the macros, which the host's state keeps apart.
            let params = &self.params;
            let saved = self.saved().with_macros(&self.document, |number| params.macro_value(number - 1));
            let error = std::fs::write(path, calmsynth_patchfile::to_text(&saved))
                .err()
                .map(|error| format!("could not write the file: {error}"));
            if error.is_none() {
                self.saved_revision = self.revision;
            }
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        // The init patch is the patch saved without the instance's name, which initializing
        // keeps; setting it is a save, and forgetting it changes nothing here.
        if matches!(request.command, protocol::Command::SetInitPatch | protocol::Command::ResetInitPatch) {
            let error = match (&request.command, self.init_path.clone()) {
                (_, None) => Some("there is no local application data folder for the init patch".to_string()),
                (protocol::Command::SetInitPatch, Some(path)) => {
                    let params = &self.params;
                    let saved = calmsynth_patchfile::save(&self.document, None)
                        .with_about(&self.about)
                        .with_macros(&self.document, |number| params.macro_value(number - 1));
                    let written = path
                        .parent()
                        .map_or(Ok(()), std::fs::create_dir_all)
                        .and_then(|()| std::fs::write(&path, calmsynth_patchfile::to_text(&saved)));
                    match written {
                        Ok(()) => {
                            self.saved_revision = self.revision;
                            None
                        }
                        Err(error) => Some(format!("could not write the init patch: {error}")),
                    }
                }
                (_, Some(path)) => match std::fs::remove_file(&path) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        Some(format!("could not forget the init patch: {error}"))
                    }
                    _ => None,
                },
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        // A roll is heard here as the patch stands, with every macro at 0; the link hears it from
        // a copy with the lock let go (link::randomized).
        if let Some(rolled) =
            calmsynth_editing::randomize::requested(&self.document, &request.command, &self.surroundings(Vec::new()))
        {
            return self.install_roll(request.id, rolled);
        }
        if let protocol::Command::UndoRandomize = &request.command {
            return self.undo_roll(request.id);
        }
        // Rendering changes nothing. The link renders from a copy with the lock let go
        // (link::rendered); here it is done as the patch stands, with every macro at 0.
        if let protocol::Command::Render { key, seconds, velocity, path } = &request.command {
            let error = render(&self.document, &self.surroundings(Vec::new()), *key, *seconds, *velocity, path).err();
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        // Playing changes nothing in the patch.
        if let protocol::Command::Play { notes } = &request.command {
            let error = if notes.len() > self.to_play.slots() {
                Some(format!("{} keys are too many to play at once; {} can wait", notes.len(), self.to_play.slots()))
            } else {
                for note in notes {
                    let key = note.key & 0x7F;
                    let played = match (note.pedal, note.velocity) {
                        (Some(down), _) => Played::Pedal { down },
                        (None, Some(velocity)) => Played::Pressed { key, velocity: velocity.clamp(0.0, 1.0) },
                        (None, None) => Played::Released { key },
                    };
                    let _ = self.to_play.push(crate::playing::ToPlay::Note { seconds: note.seconds, played });
                }
                None
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        if let protocol::Command::StopNotes = &request.command {
            let error = self
                .to_play
                .push(crate::playing::ToPlay::Stop)
                .err()
                .map(|_| "the synthesizer is busy; try again".to_string());
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        // The controller's folders change nothing in the patch: the host's parameters follow.
        if let protocol::Command::SetFolders { wavetables, samples, code } = &request.command {
            self.code_folder = code.as_ref().map(std::path::PathBuf::from);
            self.params.set_folders(wavetables.as_deref(), samples.as_deref());
            self.params.reconcile(&self.document);
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error: None,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        // The safety is the instance's: the audio thread takes it up at its next block.
        if let protocol::Command::SetSafety { limiter, tone } = &request.command {
            self.safety.set(*limiter, *tone);
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error: None,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        // Naming the instance changes nothing the audio thread plays.
        // What is added to the host's velocities is the instance's, not the patch's: nothing
        // is built anew, and the next block has it.
        // A macro is the host's: it is set where the host keeps it, and the host is told, with
        // nothing built anew.
        if let protocol::Command::SetMacro { number, value } = &request.command {
            let error = match (*number as usize).checked_sub(1) {
                Some(index) if index < calmsynth_engine::MACROS && value.is_finite() => {
                    self.params.move_macro(index, *value);
                    None
                }
                Some(index) if index < calmsynth_engine::MACROS => Some("a macro is a number from 0 to 1".to_string()),
                _ => Some(format!("a macro is numbered from 1 to {}", calmsynth_engine::MACROS)),
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        if let protocol::Command::SetVelocityAdd { add } = &request.command {
            let error = if !(-127..=127).contains(add) {
                Some("a velocity add is from -127 to 127".to_string())
            } else {
                self.velocity_add.store(*add, Ordering::Relaxed);
                self.bump_kept();
                None
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        if let protocol::Command::RenameInstance { name } = &request.command {
            let name = name.trim();
            let error = if name.is_empty() {
                Some("a name has something in it".to_string())
            } else {
                self.name = Some(name.to_string());
                self.bump_kept();
                None
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        if let protocol::Command::SetAuthor { author, tag } = &request.command {
            let kept = |text: &Option<String>| {
                text.as_deref().map(str::trim).filter(|text| !text.is_empty()).map(str::to_string)
            };
            self.about.author = kept(author);
            self.about.tag = kept(tag);
            self.revision += 1;
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error: None,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        if let protocol::Command::SetDescription { description } = &request.command {
            self.about.description = calmsynth_patchfile::About::kept_description(description.as_deref());
            self.revision += 1;
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error: None,
                made: None,
                table: None,
                said: Vec::new(),
                read: None,
            };
        }
        // A patch held for files to be tried in its place, and let go of or had back.
        if let protocol::Command::HoldPatch = &request.command {
            self.hold();
            return self.reply(request.id, None);
        }
        if let protocol::Command::ReleasePatch { restore } = &request.command {
            let error = self.release(*restore).err();
            return self.reply(request.id, error);
        }
        // What is to be said of an insert from a patch.
        let mut said = Vec::new();
        let (error, made) = if self.to_audio.slots() == 0 {
            // A plan built must be installed, so none is built that cannot be sent.
            (Some("the synthesizer is busy; try again".to_string()), None)
        } else if let Some(taken) = calmsynth_editing::supply_while_playing(&mut self.document, &request.command) {
            // A sample for a sampler that is playing one, as when its audio is edited: the
            // document takes it, and the audio thread reads on in it from where each note
            // is, with no new plan and no note cut (Rory, 11 December 2026).
            match (taken, &request.command) {
                (Ok(sample), protocol::Command::SupplySample { module, .. }) => {
                    self.revision += 1;
                    self.send(ToAudio::Sample { module: ModuleId::from_number(*module), sample });
                    (None, None)
                }
                (Ok(_), _) => (None, None),
                (Err(error), _) => (Some(error), None),
            }
        } else if let protocol::Command::SetRest { module: id, port, value } = request.command {
            // A knob turned: the document takes it, and the audio thread moves to it from where
            // it is, with no new plan and no note cut.
            let input = ModuleId::from_number(id).port(port as usize);
            self.ready_minimixer(input);
            match self.document.set_rest(input, value) {
                Ok(()) => {
                    self.revision += 1;
                    let slot = self.params.note_rest(input.module, input.port, value);
                    self.send(ToAudio::Rest { input, value, slot });
                    (None, None)
                }
                Err(error) => (Some(error.to_string()), None),
            }
        } else {
            // A table loaded over another can be undone as an editor's change can; a patch
            // loaded numbers its modules afresh, so nothing kept is its.
            let loaded_over = match &request.command {
                protocol::Command::LoadWavetable { module, .. } => {
                    let module = ModuleId::from_number(*module);
                    calmsynth_editing::table_of(&self.document, module).ok().map(|before| (module, before))
                }
                _ => None,
            };
            let loads_patch =
                matches!(request.command, protocol::Command::LoadPatch { .. } | protocol::Command::Initialize);
            let mut edited = self.document.clone();
            let outcome = match request.command {
                protocol::Command::Initialize => {
                    Ok(calmsynth_editing::initialized(&mut edited, self.init_path.as_deref()))
                }
                command => calmsynth_editing::edit_saying(&mut edited, command, &Default::default()),
            };
            match outcome {
                Ok(calmsynth_editing::Edited { made, said: told, about, macros }) => {
                    said = told;
                    if let Some(about) = about {
                        self.about = about;
                    }
                    self.document = edited;
                    self.revision += 1;
                    let handover = self.planner.plan(&self.document);
                    self.latency = handover.plan().latency();
                    self.send(ToAudio::Plan(handover));
                    self.params.reconcile(&self.document);
                    if loads_patch {
                        self.saved_revision = self.revision;
                        self.tables_before.clear();
                        self.last_roll.clear();
                        // The host's macros go where the file had them, and the host is told.
                        for (number, value) in macros {
                            if (1..=calmsynth_engine::MACROS).contains(&number) && value.is_finite() {
                                self.params.move_macro(number - 1, value);
                            }
                        }
                    }
                    // The tables of modules that have gone are let go.
                    let document = &self.document;
                    self.tables_before.retain(|module, _| document.module(*module).is_some());
                    if let Some((module, before)) = loaded_over {
                        self.keep_before(module, before);
                    }
                    (None, made.map(ModuleId::number))
                }
                Err(error) => (Some(error), None),
            }
        };
        protocol::Reply { id: request.id, revision: self.revision, error, made, table: None, said, read: None }
    }

    /// Counts a change that initializing keeps, the instance's own: a patch as saved before it
    /// is as saved after.
    fn bump_kept(&mut self) {
        if self.saved_revision == self.revision {
            self.saved_revision += 1;
        }
        self.revision += 1;
    }

    /// Names the instance after the host's track, where the player has not named it: it has no
    /// name, or the name it has is `before`, which the track gave it last. Says whether it took
    /// the name. Like a renaming by hand, it is the instance's own, and a patch as saved before
    /// it is as saved after.
    pub fn name_from_track(&mut self, name: &str, before: Option<&str>) -> bool {
        match self.name.as_deref() {
            Some(now) if now == name => return true,
            Some(now) if Some(now) != before => return false,
            _ => {}
        }
        self.name = Some(name.to_string());
        self.bump_kept();
        true
    }

    /// Whether the patch has changed since it was last saved, opened, initialized, or loaded.
    pub fn unsaved(&self) -> bool {
        self.saved_revision != self.revision
    }

    /// Keeps what a module's table was before a change, for undoing, the oldest let go where
    /// there are more than [`MOST_UNDONE`].
    fn keep_before(&mut self, module: ModuleId, before: (Arc<Wavetable>, String)) {
        let kept = self.tables_before.entry(module).or_default();
        kept.push(before);
        if kept.len() > MOST_UNDONE {
            kept.remove(0);
        }
    }

    /// Plays a saved patch in place of this one, as the host loading its state does, with the
    /// name saved with it, and the host's slots as they were saved with it.
    pub fn replace_with(&mut self, saved: &calmsynth_patchfile::SavedPatch, slots: &[SavedSlot]) -> Result<(), String> {
        if self.to_audio.slots() == 0 {
            return Err("the synthesizer is busy".into());
        }
        self.document = calmsynth_patchfile::load(saved)?;
        // The host's patch is the patch now: one held from before it is not to come back.
        self.held = None;
        self.tables_before.clear();
        self.last_roll.clear();
        self.name = saved.name.clone();
        self.about = saved.about();
        self.revision += 1;
        self.saved_revision = self.revision;
        let handover = self.planner.plan(&self.document);
        self.latency = handover.plan().latency();
        self.send(ToAudio::Plan(handover));
        self.params.restore(slots, &self.document);
        self.params.reconcile(&self.document);
        Ok(())
    }

    /// Takes up a value the host set for slot `slot`, from 0 to 1: a rest into the document,
    /// and to the audio thread unless `engine_has_it`, as it does when the value came through
    /// it; a setting as an edit, with a new plan, or a file loaded.
    pub fn hear_host(&mut self, slot: usize, x: f32, engine_has_it: bool) -> Heard {
        if let Some((input, value)) = self.params.rest_target(slot, x) {
            // The engine had no minimixer to set where it was not yet played; it is now.
            let readied = self.ready_minimixer(input);
            if self.document.set_rest(input, value).is_err() {
                return Heard::Nothing;
            }
            if (!engine_has_it || readied) && self.to_audio.slots() > 0 {
                self.send(ToAudio::Rest { input, value, slot: None });
            }
            self.moved.push(protocol::RestMoved { module: input.module.number(), port: input.port as u32, value });
            return Heard::Rest;
        }
        let Some(change) = self.params.host_change(slot, x) else {
            crate::log(&format!("the host set slot {slot} to {x}, which nothing has"));
            return Heard::Nothing;
        };
        if self.to_audio.slots() == 0 {
            crate::log(&format!("the host set slot {slot} to {x}, but the audio thread is behind"));
            return Heard::Nothing;
        }
        crate::log(&format!("the host set slot {slot} to {x}: {change:?}"));
        let mut edited = self.document.clone();
        match calmsynth_editing::edit(&mut edited, change.command()) {
            Ok(_) => {
                self.document = edited;
                let handover = self.planner.plan(&self.document);
                self.latency = handover.plan().latency();
                self.send(ToAudio::Plan(handover));
                self.params.reconcile(&self.document);
                Heard::Setting
            }
            Err(error) => {
                crate::log(&format!("the host's setting was refused: {error}"));
                // The value the host holds is put back to what the setting is.
                self.params.reconcile(&self.document);
                Heard::Nothing
            }
        }
    }

    /// The rests the host has moved since last asked, each once, as the controller is told.
    pub fn take_moved(&mut self) -> Vec<protocol::RestMoved> {
        let mut moved: Vec<protocol::RestMoved> = Vec::new();
        for rest in self.moved.drain(..) {
            match moved.iter_mut().find(|m| m.module == rest.module && m.port == rest.port) {
                Some(m) => m.value = rest.value,
                None => moved.push(rest),
            }
        }
        moved
    }

    /// The host's slots as its state saves them.
    pub fn saved_slots(&self) -> Vec<SavedSlot> {
        self.params.saved(&self.document)
    }

    /// Sends to the audio thread, where a slot has been seen to be free.
    /// Builds the modules anew, with the rings at their ports, as the cure for a module whose
    /// state is not a number (calmsynth_engine::Engine::take_unsound). The document is as it
    /// was, so the controller is told nothing of the patch; the player hears of it by the
    /// engine's reading. Where no plan can be sent, nothing is done: the engine tells again in
    /// a second.
    pub fn renew(&mut self, modules: Vec<ModuleId>) {
        if modules.is_empty() || self.to_audio.slots() == 0 {
            return;
        }
        for &module in &modules {
            self.planner.renew(module);
            let name = self.document.name(module).map_or_else(|| format!("module {}", module.number()), str::to_string);
            crate::log(&format!("{name} was not a number: built anew"));
        }
        let handover = self.planner.plan(&self.document);
        self.latency = handover.plan().latency();
        self.send(ToAudio::Plan(handover));
    }

    /// Before a rest is set on an input of a minimixer not yet played (engine/src/minimixer.rs):
    /// has it played from now on, by a new plan built with its rests where they were, so that the
    /// rest set after it is heard moving there from where it was, as any knob turned is. Says
    /// whether it sent a plan. Only where there is room for the plan and the rest after it.
    fn ready_minimixer(&mut self, input: calmsynth_engine::End) -> bool {
        let mixer = self.document.module(input.module).and_then(|spec| spec.minimixer());
        if mixer.is_none_or(|mixer| mixer.role(input.port).is_none()) || self.to_audio.slots() < 2 {
            return false;
        }
        if !self.document.play_minimixer(input.module) {
            return false;
        }
        let handover = self.planner.plan(&self.document);
        self.latency = handover.plan().latency();
        self.send(ToAudio::Plan(handover));
        true
    }

    fn send(&mut self, item: ToAudio) {
        if self.to_audio.push(item).is_err() {
            unreachable!("a slot was free and only this side pushes");
        }
    }

    /// The patch as the protocol has it.
    pub fn patch(&self) -> protocol::PatchMessage {
        let mut message = calmsynth_editing::patch_message(
            &self.document,
            self.name.as_deref(),
            self.velocity_add.load(Ordering::Relaxed),
            self.revision,
        );
        message.patch.author = self.about.author.clone();
        message.patch.author_tag = self.about.tag.clone();
        message.patch.description = self.about.description.clone();
        message.unsaved = self.unsaved();
        message
    }

    /// The patch as a file keeps it, with its name, author, and description.
    pub fn saved(&self) -> calmsynth_patchfile::SavedPatch {
        calmsynth_patchfile::save(&self.document, self.name.as_deref()).with_about(&self.about)
    }
}

#[cfg(test)]
mod tests {
    use calmsynth_engine::EngineConfig;
    use calmsynth_engine::modules::WavetableOscillator;

    use super::*;

    fn editing() -> (Editing, rtrb::Consumer<ToAudio>) {
        let (to_audio, plans) = rtrb::RingBuffer::new(16);
        let (_finished, returned) = rtrb::RingBuffer::new(16);
        // The saw patch, and a wavetable oscillator for the settings.
        let mut document = calmsynth_editing::saw_patch();
        document.add(WavetableOscillator::ratio(calmsynth_engine::kinds::default_table(), 1.0));
        let editing = Editing {
            document,
            planner: Planner::new(EngineConfig::at(48_000.0)),
            revision: 0,
            saved_revision: 0,
            init_path: None,
            name: None,
            about: Default::default(),
            velocity_add: Arc::new(AtomicI32::new(0)),
            safety: Default::default(),
            tempo: Arc::new(AtomicU32::new(120.0f32.to_bits())),
            to_audio,
            returned,
            to_play: rtrb::RingBuffer::new(16).0,
            latency: 0,
            params: Arc::new(Params::default()),
            moved: Vec::new(),
            tables_before: TablesBefore::new(),
            last_roll: Vec::new(),
            held: None,
            code_folder: None,
        };
        editing.params.reconcile(&editing.document);
        (editing, plans)
    }

    #[test]
    fn keys_played_go_to_the_audio_thread_and_change_nothing() {
        let (mut editing, mut plans) = editing();
        let (to_play, mut played) = rtrb::RingBuffer::new(4);
        editing.to_play = to_play;
        let note = |seconds, velocity| protocol::PlayedNote { seconds, key: 60, velocity, pedal: None };
        let reply = ask(&mut editing, protocol::Command::Play { notes: vec![note(0.0, Some(0.5)), note(1.0, None)] });
        assert_eq!((reply.error, reply.revision), (None, 0));
        assert!(plans.pop().is_err(), "playing builds no plan");
        assert_eq!(
            played.pop(),
            Ok(crate::playing::ToPlay::Note { seconds: 0.0, played: Played::Pressed { key: 60, velocity: 0.5 } })
        );
        assert!(played.pop().is_ok());
        let too_many = ask(&mut editing, protocol::Command::Play { notes: vec![note(0.0, None); 5] });
        assert!(too_many.error.is_some());
        assert!(played.pop().is_err(), "a refusal sends nothing");
        let stopped = ask(&mut editing, protocol::Command::StopNotes);
        assert_eq!(stopped.error, None);
        assert_eq!(played.pop(), Ok(crate::playing::ToPlay::Stop));
    }

    fn ask(editing: &mut Editing, command: protocol::Command) -> protocol::Reply {
        editing.apply(protocol::Request { id: 1, command })
    }

    fn module_called<'a>(patch: &'a protocol::PatchMessage, name: &str) -> &'a protocol::Module {
        patch
            .patch
            .modules
            .iter()
            .find(|module| module.name == name)
            .unwrap_or_else(|| panic!("no module called {name}"))
    }

    #[test]
    fn a_value_from_the_host_moves_a_rest_or_changes_a_setting_and_a_load_keeps_the_slots() {
        let (mut editing, mut plans) = editing();
        let params = Arc::clone(&editing.params);
        let slot_named = |name: &str| {
            let table = params.table.lock().unwrap();
            table
                .slots
                .iter()
                .position(|entry| entry.as_ref().is_some_and(|e| e.name == name))
                .unwrap_or_else(|| panic!("no slot called {name}"))
        };
        // A rest, through the audio thread: into the document, and no message back to it.
        let pitch = slot_named("waves1 pitch");
        assert_eq!(editing.hear_host(pitch, 0.75, true), Heard::Rest);
        let va = editing.document.modules().find(|(id, _)| editing.document.name(*id) == Some("waves1")).unwrap().0;
        assert_eq!(editing.document.rest(va.port(0)), Some(24.0));
        assert!(plans.pop().is_err(), "the engine had it already");
        // The same on the main thread, when nothing is processing: the audio thread is told.
        assert_eq!(editing.hear_host(pitch, 0.25, false), Heard::Rest);
        assert!(matches!(plans.pop(), Ok(ToAudio::Rest { value, slot: None, .. }) if value == -24.0));
        // The controller is told of the rest once, at its last value.
        assert_eq!(editing.take_moved(), vec![protocol::RestMoved { module: va.number(), port: 0, value: -24.0 }]);
        assert!(editing.take_moved().is_empty());
        // A setting: an edit, a new plan, and the slots follow the module's new ports.
        let shape = slot_named("waves1 shape");
        assert_eq!(editing.hear_host(shape, 1.0, true), Heard::Setting);
        assert!(matches!(plans.pop(), Ok(ToAudio::Plan(_))));
        let table = params.table.lock().unwrap();
        assert_eq!(table.slots[shape].as_ref().unwrap().text(params.value(shape)), "square");
        drop(table);
        // Saved and loaded as the host's state, the slots find their modules by name.
        let saved = calmsynth_patchfile::save(&editing.document, None);
        let slots = editing.saved_slots();
        editing.replace_with(&saved, &slots).unwrap();
        assert_eq!(slot_named("waves1 pitch"), pitch);
        assert_eq!(slot_named("waves1 shape"), shape);
        assert_eq!(params.value(pitch), 0.25);
    }

    #[test]
    fn an_edit_that_changes_the_latency_is_kept_for_the_host() {
        let (mut editing, _plans) = editing();
        assert_eq!(editing.latency, 0);
        let patch = editing.patch();
        let output = module_called(&patch, "master").id;
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                flow: None,
                place: protocol::Place::Before { module: output, port: 0 },
                module_kind: "linear-phase splitter".into(),
            },
        );
        assert_eq!(reply.error, None);
        assert_eq!(editing.latency, 960, "0.02 s at 48 kHz");
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                flow: None,
                place: protocol::Place::Free,
                module_kind: "linear-phase splitter".into(),
            },
        );
        assert_eq!(reply.error, None);
        assert_eq!(editing.latency, 960, "a free splitter is not on the way to the output");
    }

    #[test]
    fn a_randomize_is_undone_keeping_an_edit_since_and_only_once() {
        let (mut editing, _plans) = editing();
        let patch = editing.patch();
        let saw = module_called(&patch, "waves1").id;
        let phase = |editing: &Editing| {
            editing.document.rest(ModuleId::from_number(saw).port(calmsynth_engine::modules::Oscillator::PHASE))
        };
        let was = phase(&editing);
        let reply = ask(
            &mut editing,
            protocol::Command::Randomize {
                module: saw,
                category: Vec::new(),
                amount: 1.0,
                seed: 4,
                may_be_silent: true,
            },
        );
        assert_eq!(reply.error, None);
        assert_ne!(phase(&editing), was);
        assert!(
            module_called(&editing.patch(), "waves1")
                .inputs
                .iter()
                .any(|i| i.name == "pitch" && i.pinned && i.randomized)
        );
        // An edit since is kept.
        ask(&mut editing, protocol::Command::Rename { module: saw, name: "lead".into() });
        assert_eq!(ask(&mut editing, protocol::Command::UndoRandomize).error, None);
        assert_eq!(phase(&editing), was);
        assert_eq!(editing.document.name(ModuleId::from_number(saw)), Some("lead"));
        assert!(ask(&mut editing, protocol::Command::UndoRandomize).error.is_some());
    }

    #[test]
    fn insert_free_makes_an_lfo_and_says_which() {
        let (mut editing, _plans) = editing();
        let reply = ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "va".into() },
        );
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        let lfo = module_called(&patch, "free waves1");
        assert_eq!(reply.made, Some(lfo.id));
        assert_eq!(lfo.kind, "basic waves");
    }

    #[test]
    fn a_connection_to_one_side_is_made_by_a_modulation_and_the_patch_says_which_side() {
        let (mut editing, _plans) = editing();
        let lfo = ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "va".into() },
        )
        .made
        .expect("the LFO");
        let va = module_called(&editing.patch(), "waves1").id;
        let from = protocol::End { module: lfo, port: 0 };
        // Its pitch has two channels: the LFO moves the left alone.
        let reply = ask(
            &mut editing,
            protocol::Command::Connect { from, to: protocol::End { module: va, port: 0 }, side: protocol::Side::Left },
        );
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        let into_pitch = patch
            .patch
            .connections
            .iter()
            .find(|connection| connection.to == protocol::End { module: va, port: 0 })
            .expect("a connection into the pitch");
        assert_eq!(into_pitch.side, protocol::Side::Left);
        assert!(module_called(&patch, "mod1").modulation);
        // A modulation's minimum has one channel, and no sides.
        let modulation = module_called(&patch, "mod1").id;
        let refused = ask(
            &mut editing,
            protocol::Command::Connect {
                from,
                to: protocol::End { module: modulation, port: 1 },
                side: protocol::Side::Right,
            },
        );
        assert_eq!(refused.error.as_deref(), Some("that input has one channel, and no left or right"));
    }

    #[test]
    fn a_shortcut_inserts_its_kind_with_its_choice_made() {
        let (mut editing, _plans) = editing();
        let reply = ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "saw".into() },
        );
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        let saw = module_called(&patch, "free waves1");
        assert_eq!(saw.kind, "basic waves");
        let shape = saw.settings.iter().find(|s| s.name == "shape").unwrap();
        assert!(
            matches!(&shape.value, protocol::SettingValue::Choice { chosen, options } if options[*chosen as usize] == "saw")
        );
    }

    #[test]
    fn the_instance_is_named_and_the_name_is_saved_but_plays_nothing_new() {
        let (mut editing, mut plans) = editing();
        let reply = ask(&mut editing, protocol::Command::RenameInstance { name: " Bass ".into() });
        assert_eq!((reply.error, reply.revision), (None, 1));
        assert_eq!(editing.patch().patch.name.as_deref(), Some("Bass"));
        assert!(plans.pop().is_err(), "a name builds no plan");
        let refused = ask(&mut editing, protocol::Command::RenameInstance { name: "  ".into() });
        assert!(refused.error.is_some());
        assert_eq!(editing.patch().patch.name.as_deref(), Some("Bass"));
    }

    #[test]
    fn the_hosts_track_names_an_instance_the_player_has_not() {
        let (mut editing, mut plans) = editing();
        assert!(editing.name_from_track("Piano", None));
        assert_eq!(editing.patch().patch.name.as_deref(), Some("Piano"));
        assert!(!editing.unsaved(), "a name is the instance's, and leaves a saved patch saved");
        assert!(plans.pop().is_err(), "a name builds no plan");
        // The track renamed renames it, the name being the track's.
        assert!(editing.name_from_track("Grand Piano", Some("Piano")));
        assert_eq!(editing.patch().patch.name.as_deref(), Some("Grand Piano"));
        // A name the player gave is kept, whatever the track is called after.
        ask(&mut editing, protocol::Command::RenameInstance { name: "Keys".into() });
        assert!(!editing.name_from_track("Upright", Some("Grand Piano")));
        assert_eq!(editing.patch().patch.name.as_deref(), Some("Keys"));
    }

    #[test]
    fn a_macro_set_by_the_controller_is_set_where_the_host_keeps_it_and_builds_no_plan() {
        let (mut editing, mut plans) = editing();
        let reply = ask(&mut editing, protocol::Command::SetMacro { number: 3, value: 0.75 });
        assert_eq!((reply.error, reply.revision), (None, 0), "not an edit to the patch");
        assert_eq!(editing.params.macro_value(2), 0.75);
        assert!(editing.params.take_macro_to_tell(2), "the host is told");
        assert!(plans.pop().is_err(), "a macro builds no plan");
        let past = ask(&mut editing, protocol::Command::SetMacro { number: 3, value: 2.0 });
        assert_eq!(past.error, None);
        assert_eq!(editing.params.macro_value(2), 1.0, "held to 1");
        for number in [0, calmsynth_engine::MACROS as u32 + 1] {
            let refused = ask(&mut editing, protocol::Command::SetMacro { number, value: 0.5 });
            assert_eq!(refused.error.as_deref(), Some("a macro is numbered from 1 to 1024"));
        }
        let refused = ask(&mut editing, protocol::Command::SetMacro { number: 3, value: f32::NAN });
        assert_eq!(refused.error.as_deref(), Some("a macro is a number from 0 to 1"));
    }

    #[test]
    fn the_safety_reaches_the_audio_thread_and_changes_nothing_else() {
        let (mut editing, mut plans) = editing();
        let shared = Arc::clone(&editing.safety);
        assert!(shared.limiting() && shared.tone() == protocol::Tone::Off, "limited, no tone, until told");
        let reply = ask(&mut editing, protocol::Command::SetSafety { limiter: false, tone: protocol::Tone::Own });
        assert_eq!((reply.error, reply.revision), (None, 0));
        assert!(!shared.limiting() && shared.tone() == protocol::Tone::Own);
        assert!(plans.pop().is_err(), "the safety builds no plan");
    }

    #[test]
    fn a_velocity_add_reaches_the_audio_thread_and_the_patch_message_and_builds_no_plan() {
        let (mut editing, mut plans) = editing();
        let shared = Arc::clone(&editing.velocity_add);
        let reply = ask(&mut editing, protocol::Command::SetVelocityAdd { add: -20 });
        assert_eq!((reply.error, reply.revision), (None, 1));
        assert_eq!(shared.load(Ordering::Relaxed), -20, "what the audio thread reads");
        assert_eq!(editing.patch().patch.velocity_add, -20);
        assert!(plans.pop().is_err(), "a velocity add builds no plan");
        for add in [128, -128] {
            let refused = ask(&mut editing, protocol::Command::SetVelocityAdd { add });
            assert_eq!(refused.error.as_deref(), Some("a velocity add is from -127 to 127"));
            assert_eq!(refused.revision, 1);
        }
        assert_eq!(shared.load(Ordering::Relaxed), -20);
        // A patch loaded over it is the patch's; the add is the instance's, and stays.
        let saved = calmsynth_patchfile::save(&calmsynth_editing::saw_patch(), None);
        let reply = ask(
            &mut editing,
            protocol::Command::LoadPatch {
                path: {
                    let path =
                        std::env::temp_dir().join(format!("calmsynth-velocity-{}.calmsynth", std::process::id()));
                    std::fs::write(&path, calmsynth_patchfile::to_text(&saved)).unwrap();
                    path.to_string_lossy().into_owned()
                },
            },
        );
        assert_eq!(reply.error, None);
        assert_eq!(editing.patch().patch.velocity_add, -20);
    }

    /// An instance's init patch in a folder of the test's own, not the player's.
    fn with_init_folder(name: &str) -> (Editing, rtrb::Consumer<ToAudio>, std::path::PathBuf) {
        let (mut editing, plans) = editing();
        let folder = std::env::temp_dir().join(format!("calmsynth-init-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        editing.init_path = Some(folder.join("init.calmsynth"));
        (editing, plans, folder)
    }

    #[test]
    fn initializing_with_no_init_patch_set_loads_the_wavetable_sine_and_keeps_the_instance() {
        let (mut editing, mut plans, folder) = with_init_folder("none");
        ask(&mut editing, protocol::Command::RenameInstance { name: "Bass".into() });
        ask(&mut editing, protocol::Command::SetVelocityAdd { add: 10 });
        let reply = ask(&mut editing, protocol::Command::Initialize);
        assert_eq!((reply.error, reply.said.len()), (None, 0));
        assert!(plans.pop().is_ok(), "the patch is planned");
        let patch = editing.patch();
        let kinds: Vec<&str> = patch.patch.modules.iter().map(|module| module.kind.as_str()).collect();
        assert!(kinds.contains(&"wavetable") && !kinds.contains(&"basic waves"), "{kinds:?}");
        assert_eq!(module_called(&patch, "WT1").kind, "wavetable");
        assert_eq!((patch.patch.name.as_deref(), patch.patch.velocity_add), (Some("Bass"), 10));
        assert!(!patch.unsaved);
        assert!(!folder.exists(), "initializing writes nothing");
    }

    #[test]
    fn the_patch_set_as_init_is_what_initializing_loads_until_it_is_reset() {
        let (mut editing, _plans, folder) = with_init_folder("set");
        ask(&mut editing, protocol::Command::RenameInstance { name: "Pad".into() });
        ask(&mut editing, protocol::Command::SetAuthor { author: Some("Rory".into()), tag: Some("CC".into()) });
        let set = ask(&mut editing, protocol::Command::SetInitPatch);
        assert_eq!(set.error, None);
        let saved =
            calmsynth_patchfile::from_text(&std::fs::read_to_string(folder.join("init.calmsynth")).unwrap()).unwrap();
        assert_eq!(saved.name, None, "the instance's name is not the init patch's");
        let set_up = editing.patch().patch;
        let modules =
            |patch: &protocol::Patch| patch.modules.iter().map(|module| module.name.clone()).collect::<Vec<_>>();

        // Changed and initialized, it is the init patch again, credited as it was.
        ask(&mut editing, protocol::Command::SetAuthor { author: None, tag: None });
        let insert = ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "envelope".into() },
        );
        assert_eq!(insert.error, None);
        assert_ne!(modules(&editing.patch().patch), modules(&set_up));
        let reply = ask(&mut editing, protocol::Command::Initialize);
        assert_eq!(reply.error, None);
        let back = editing.patch().patch;
        assert_eq!(modules(&back), modules(&set_up));
        assert_eq!((back.author.as_deref(), back.author_tag.as_deref()), (Some("Rory"), Some("CC")));
        assert_eq!(back.name.as_deref(), Some("Pad"));

        // Reset, the default patch is the init patch, and resetting twice is no fault.
        assert_eq!(ask(&mut editing, protocol::Command::ResetInitPatch).error, None);
        assert_eq!(ask(&mut editing, protocol::Command::ResetInitPatch).error, None);
        assert!(!folder.join("init.calmsynth").exists());
        ask(&mut editing, protocol::Command::Initialize);
        assert_eq!(module_called(&editing.patch(), "WT1").kind, "wavetable");
        assert_eq!(editing.patch().patch.author, None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn an_init_patch_that_cannot_be_read_gives_the_wavetable_sine_and_says_so() {
        let (mut editing, _plans, folder) = with_init_folder("broken");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("init.calmsynth"), "not a patch").unwrap();
        let reply = ask(&mut editing, protocol::Command::Initialize);
        assert_eq!(reply.error, None);
        assert_eq!(reply.said, [calmsynth_editing::INIT_UNREADABLE]);
        assert_eq!(module_called(&editing.patch(), "WT1").kind, "wavetable");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_patch_is_unsaved_once_changed_and_saved_once_saved_opened_or_initialized() {
        let (mut editing, _plans, folder) = with_init_folder("unsaved");
        assert!(!editing.patch().unsaved, "as it was made");
        // The instance's own, which initializing keeps, is no change.
        ask(&mut editing, protocol::Command::RenameInstance { name: "Lead".into() });
        ask(&mut editing, protocol::Command::SetVelocityAdd { add: 5 });
        assert!(!editing.patch().unsaved);
        ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "envelope".into() },
        );
        assert!(editing.patch().unsaved);
        // Renaming a changed patch leaves it changed.
        ask(&mut editing, protocol::Command::RenameInstance { name: "Lead 2".into() });
        assert!(editing.patch().unsaved);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("lead.calmsynth").to_string_lossy().into_owned();
        assert_eq!(ask(&mut editing, protocol::Command::SavePatch { path: file.clone() }).error, None);
        assert!(!editing.patch().unsaved);
        ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "envelope".into() },
        );
        assert_eq!(ask(&mut editing, protocol::Command::LoadPatch { path: file }).error, None);
        assert!(!editing.patch().unsaved);
        ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "envelope".into() },
        );
        ask(&mut editing, protocol::Command::Initialize);
        assert!(!editing.patch().unsaved);
        ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "envelope".into() },
        );
        assert_eq!(ask(&mut editing, protocol::Command::SetInitPatch).error, None);
        assert!(!editing.patch().unsaved, "set as the init patch, initializing loses nothing");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_patch_held_comes_back_as_it_was_once_files_have_been_tried_in_its_place() {
        let (mut editing, mut plans) = editing();
        let file = std::env::temp_dir().join(format!("calmsynth-held-{}.calmsynth", std::process::id()));
        let file = file.to_string_lossy().into_owned();
        assert_eq!(ask(&mut editing, protocol::Command::SavePatch { path: file.clone() }).error, None);
        let plain = editing.patch().patch.modules.len();
        ask(
            &mut editing,
            protocol::Command::Insert { flow: None, place: protocol::Place::Free, module_kind: "envelope".into() },
        );
        let changed = editing.patch().patch.modules.len();
        assert!(changed > plain && editing.patch().unsaved);

        // Held, and a file tried over it: the file's patch plays, saved as any opened is.
        assert_eq!(ask(&mut editing, protocol::Command::HoldPatch).error, None);
        assert_eq!(ask(&mut editing, protocol::Command::LoadPatch { path: file.clone() }).error, None);
        assert_eq!((editing.patch().patch.modules.len(), editing.patch().unsaved), (plain, false));
        // Held again while one is held: the first stays the one held.
        assert_eq!(ask(&mut editing, protocol::Command::HoldPatch).error, None);
        while plans.pop().is_ok() {}
        assert_eq!(ask(&mut editing, protocol::Command::ReleasePatch { restore: true }).error, None);
        assert!(plans.pop().is_ok(), "the patch put back is planned");
        assert_eq!((editing.patch().patch.modules.len(), editing.patch().unsaved), (changed, true));
        // Let go of, there is nothing to put back.
        let before = editing.revision;
        assert_eq!(ask(&mut editing, protocol::Command::ReleasePatch { restore: true }).error, None);
        assert_eq!(editing.revision, before);

        // Kept instead: what was tried stays, and nothing comes back after.
        ask(&mut editing, protocol::Command::HoldPatch);
        ask(&mut editing, protocol::Command::LoadPatch { path: file.clone() });
        assert_eq!(ask(&mut editing, protocol::Command::ReleasePatch { restore: false }).error, None);
        ask(&mut editing, protocol::Command::ReleasePatch { restore: true });
        assert_eq!((editing.patch().patch.modules.len(), editing.patch().unsaved), (plain, false));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_serum_preset_named_in_calmsynth_test_fxp_is_imported_and_played() {
        // Serum's presets are not the repository's to keep, so one is named from outside.
        let Some(preset) = std::env::var_os("CALMSYNTH_TEST_FXP") else { return };
        let (mut editing, mut plans) = editing();
        let reply = ask(&mut editing, protocol::Command::ImportSerum { path: preset.to_string_lossy().into_owned() });
        assert_eq!(reply.error, None);
        assert!(reply.said.is_empty(), "nothing is said");
        assert!(editing.patch().patch.description.is_some(), "the report is the description");
        assert!(plans.pop().is_ok(), "the patch made is planned");
    }

    #[test]
    fn a_dx7_voice_is_imported_from_a_bank_by_its_number_and_played() {
        let (mut editing, mut plans) = editing();
        let mut voices = vec![calmsynth_cli::dx7::Voice::init(); 32];
        voices[10].data[145..155].copy_from_slice(b"E.PIANO  1");
        let bank = std::env::temp_dir().join(format!("calmsynth-bank-{}.syx", std::process::id()));
        std::fs::write(&bank, calmsynth_cli::dx7::bank_dump(&voices)).unwrap();
        let path = bank.to_string_lossy().into_owned();
        let reply = ask(&mut editing, protocol::Command::ImportDx7 { path: path.clone(), voice: 11 });
        assert_eq!(reply.error, None);
        assert!(reply.said.is_empty(), "nothing is said: {:?}", reply.said);
        let description = editing.patch().patch.description.unwrap_or_default();
        assert!(
            description.starts_with("E.PIANO  1: algorithm 1, carriers 1,"),
            "the report is the description: {description}"
        );
        assert!(plans.pop().is_ok(), "the patch made is planned");
        // A voice the file does not hold is refused, and nothing changes.
        let before = editing.revision;
        let reply = ask(&mut editing, protocol::Command::ImportDx7 { path, voice: 33 });
        assert!(
            reply.error.as_deref().is_some_and(|e| e.ends_with("holds 32 voices, not a voice 33")),
            "{:?}",
            reply.error
        );
        assert_eq!(reply.revision, before);
        let _ = std::fs::remove_file(&bank);
    }

    #[test]
    fn a_serum_preset_that_cannot_be_read_is_refused_and_changes_nothing() {
        let (mut editing, mut plans) = editing();
        let before = editing.revision;
        let missing = std::env::temp_dir().join(format!("calmsynth-no-preset-{}.fxp", std::process::id()));
        let reply = ask(&mut editing, protocol::Command::ImportSerum { path: missing.to_string_lossy().into_owned() });
        assert!(reply.error.as_deref().is_some_and(|e| e.starts_with("could not read")), "{:?}", reply.error);
        assert_eq!(reply.revision, before);
        assert!(plans.pop().is_err(), "nothing was planned");
        let junk = std::env::temp_dir().join(format!("calmsynth-junk-{}.fxp", std::process::id()));
        std::fs::write(&junk, b"not a preset").unwrap();
        let reply = ask(&mut editing, protocol::Command::ImportSerum { path: junk.to_string_lossy().into_owned() });
        assert!(reply.error.is_some());
        assert_eq!(reply.revision, before);
    }

    #[test]
    fn a_patch_is_saved_to_a_file_and_loaded_from_it_and_a_bad_one_refused() {
        let (mut editing, mut plans) = editing();
        let _ = ask(&mut editing, protocol::Command::RenameInstance { name: "Bass".into() });
        let path = std::env::temp_dir().join(format!("calmsynth-test-{}.calmsynth", std::process::id()));
        let path_text = path.to_string_lossy().into_owned();
        let saved = ask(&mut editing, protocol::Command::SavePatch { path: path_text.clone() });
        assert_eq!((saved.error, saved.revision), (None, 1));
        assert!(plans.pop().is_err(), "saving builds no plan");
        let before = calmsynth_patchfile::save(&editing.document, None);

        // Changed, then loaded back as it was saved.
        let wavetable = module_called(&editing.patch(), "WT1").id;
        let _ = ask(&mut editing, protocol::Command::RemoveModule { module: wavetable });
        let _ = ask(&mut editing, protocol::Command::RenameInstance { name: "Lead".into() });
        let loaded = ask(&mut editing, protocol::Command::LoadPatch { path: path_text.clone() });
        assert_eq!(loaded.error, None);
        assert_eq!(calmsynth_patchfile::save(&editing.document, None), before);
        assert_eq!(editing.name.as_deref(), Some("Lead"), "the instance keeps its name");
        while plans.pop().is_ok() {}

        std::fs::write(&path, "not a patch").unwrap();
        let refused = ask(&mut editing, protocol::Command::LoadPatch { path: path_text });
        assert!(refused.error.unwrap().starts_with("this is not a CalmSynth patch"));
        assert_eq!(calmsynth_patchfile::save(&editing.document, None), before);
        assert!(plans.pop().is_err(), "a refusal builds no plan");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_patch_file_keeps_where_the_host_had_its_macros_and_puts_them_back() {
        let (mut editing, mut plans) = editing();
        // Macro 3, numbered from 0 here.
        editing.document.add(calmsynth_engine::modules::Macro::new(2));
        editing.params.move_macro(2, 0.6);
        editing.params.move_macro(5, 0.9);
        let _ = editing.params.take_macro_to_tell(2);
        let path = std::env::temp_dir().join(format!("calmsynth-macros-{}.calmsynth", std::process::id()));
        let path_text = path.to_string_lossy().into_owned();
        let saved = ask(&mut editing, protocol::Command::SavePatch { path: path_text.clone() });
        assert_eq!(saved.error, None);
        let written = calmsynth_patchfile::from_text(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written.macros(), [(3, 0.6)], "only the macros the patch reads");

        editing.params.move_macro(2, 0.0);
        let _ = editing.params.take_macro_to_tell(2);
        let loaded = ask(&mut editing, protocol::Command::LoadPatch { path: path_text.clone() });
        assert_eq!(loaded.error, None);
        assert_eq!(editing.params.macro_value(2), 0.6);
        assert!(editing.params.take_macro_to_tell(2), "the host is told");
        while plans.pop().is_ok() {}

        // A file saved before macros were kept leaves the host's where they are.
        let mut old = written;
        old.macros.clear();
        std::fs::write(&path, calmsynth_patchfile::to_text(&old)).unwrap();
        editing.params.move_macro(2, 0.2);
        let _ = ask(&mut editing, protocol::Command::LoadPatch { path: path_text });
        assert_eq!(editing.params.macro_value(2), 0.2);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_author_is_saved_with_the_patch_and_comes_from_a_patch_loaded() {
        let (mut editing, mut plans) = editing();
        let reply = ask(
            &mut editing,
            protocol::Command::SetAuthor {
                author: Some(" Rory A. Michie (CalmComputers) ".into()),
                tag: Some("CC".into()),
            },
        );
        assert_eq!((reply.error, reply.revision), (None, 1));
        assert!(plans.pop().is_err(), "an author builds no plan");
        let patch = editing.patch().patch;
        assert_eq!(
            (patch.author.as_deref(), patch.author_tag.as_deref()),
            (Some("Rory A. Michie (CalmComputers)"), Some("CC"))
        );
        let path = std::env::temp_dir().join(format!("calmsynth-author-{}.calmsynth", std::process::id()));
        let path_text = path.to_string_lossy().into_owned();
        let _ = ask(&mut editing, protocol::Command::SavePatch { path: path_text.clone() });
        let written = calmsynth_patchfile::from_text(&std::fs::read_to_string(&path).unwrap());
        assert_eq!(written.unwrap().author_tag.as_deref(), Some("CC"));

        // Another's patch loaded brings its author, where the instance keeps its name.
        let _ = ask(&mut editing, protocol::Command::RenameInstance { name: "Bass".into() });
        let write = |saved: calmsynth_patchfile::SavedPatch| {
            std::fs::write(&path, calmsynth_patchfile::to_text(&saved)).unwrap();
        };
        write(calmsynth_patchfile::save(&calmsynth_editing::saw_patch(), Some("Drops")).with_about(
            &calmsynth_patchfile::About {
                author: Some("StaticMaster".into()),
                tag: Some("SM".into()),
                description: None,
            },
        ));
        let _ = ask(&mut editing, protocol::Command::LoadPatch { path: path_text.clone() });
        let patch = editing.patch().patch;
        assert_eq!(
            (patch.name.as_deref(), patch.author.as_deref(), patch.author_tag.as_deref()),
            (Some("Bass"), Some("StaticMaster"), Some("SM"))
        );

        // One that names no author leaves none, and a blank clears either.
        write(calmsynth_patchfile::save(&calmsynth_editing::saw_patch(), None));
        let _ = ask(&mut editing, protocol::Command::LoadPatch { path: path_text });
        assert_eq!(editing.about, calmsynth_patchfile::About::default());
        let _ =
            ask(&mut editing, protocol::Command::SetAuthor { author: Some("Someone".into()), tag: Some("  ".into()) });
        assert_eq!(editing.about.tag, None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_description_is_saved_with_the_patch_and_a_patch_loaded_brings_its_own_or_none() {
        let (mut editing, mut plans) = editing();
        let set = |editing: &mut Editing, text: Option<&str>| {
            ask(editing, protocol::Command::SetDescription { description: text.map(str::to_string) })
        };
        let reply = set(&mut editing, Some("\r\nA bass for drops.  \r\n\r\nIts wobble is macro 1.\r\n  \r\n"));
        assert_eq!((reply.error, reply.revision), (None, 1));
        assert!(plans.pop().is_err(), "a description builds no plan");
        assert!(editing.patch().unsaved, "a description is a change to save");
        assert_eq!(
            editing.patch().patch.description.as_deref(),
            Some("A bass for drops.\n\nIts wobble is macro 1."),
            "kept with newlines alone, the blank line within it kept and those around it gone"
        );
        let path = std::env::temp_dir().join(format!("calmsynth-described-{}.calmsynth", std::process::id()));
        let path_text = path.to_string_lossy().into_owned();
        let _ = ask(&mut editing, protocol::Command::SavePatch { path: path_text.clone() });
        let written = calmsynth_patchfile::from_text(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written.description.as_deref(), Some("A bass for drops.\n\nIts wobble is macro 1."));

        // One loaded with none clears it; loaded with one, brings it; and a blank clears it.
        std::fs::write(
            &path,
            calmsynth_patchfile::to_text(&calmsynth_patchfile::save(&calmsynth_editing::saw_patch(), None)),
        )
        .unwrap();
        let _ = ask(&mut editing, protocol::Command::LoadPatch { path: path_text.clone() });
        assert_eq!(editing.patch().patch.description, None);
        std::fs::write(&path, calmsynth_patchfile::to_text(&written)).unwrap();
        let _ = ask(&mut editing, protocol::Command::LoadPatch { path: path_text });
        assert_eq!(editing.patch().patch.description.as_deref(), Some("A bass for drops.\n\nIts wobble is macro 1."));
        set(&mut editing, Some(" \n "));
        assert_eq!(editing.about.description, None);
        set(&mut editing, Some("Again."));
        set(&mut editing, None);
        assert_eq!(editing.about.description, None);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_rest_set_builds_no_plan_and_goes_to_the_audio_thread_as_it_is() {
        let (mut editing, mut plans) = editing();
        let va = module_called(&editing.patch(), "waves1").id;
        let reply = ask(&mut editing, protocol::Command::SetRest { module: va, port: 0, value: 7.0 });
        assert_eq!((reply.error, reply.revision), (None, 1));
        let input = ModuleId::from_number(va).port(0);
        assert_eq!(editing.document.rest(input), Some(7.0));
        match plans.pop() {
            Ok(ToAudio::Rest { input: sent, value, slot }) => {
                assert_eq!((sent, value), (input, 7.0));
                // The host's slot for the rest goes with it, so that the host is told.
                let slot = slot.expect("the pitch has a slot");
                let table = editing.params.table.lock().unwrap();
                assert_eq!(table.slots[slot].as_ref().unwrap().name, "waves1 pitch");
                assert_eq!(editing.params.value(slot), (7.0 + 48.0) / 96.0);
            }
            _ => panic!("the rest, and no plan"),
        }
        assert!(plans.pop().is_err());
        let refused = ask(&mut editing, protocol::Command::SetRest { module: va, port: 99, value: 1.0 });
        assert!(refused.error.is_some());
        assert!(plans.pop().is_err(), "a refusal sends nothing");
    }

    #[test]
    fn a_rest_set_on_a_minimixer_not_yet_played_sends_a_plan_first_and_the_rest_after() {
        let (mut editing, mut plans) = editing();
        let va = module_called(&editing.patch(), "waves1").id;
        let module = ModuleId::from_number(va);
        let shape = editing.document.module(module).unwrap().minimixer().unwrap();
        let port = shape.port(calmsynth_engine::minimixer::Role::OutputDb).unwrap();
        let reply = ask(&mut editing, protocol::Command::SetRest { module: va, port: port as u32, value: -6.0 });
        assert_eq!(reply.error, None);
        assert!(matches!(plans.pop(), Ok(ToAudio::Plan(_))), "the plan with the minimixer played");
        assert!(matches!(plans.pop(), Ok(ToAudio::Rest { value, .. }) if value == -6.0));
        assert!(plans.pop().is_err());
        // Played now, the next is a rest alone.
        ask(&mut editing, protocol::Command::SetRest { module: va, port: port as u32, value: -3.0 });
        assert!(matches!(plans.pop(), Ok(ToAudio::Rest { value, .. }) if value == -3.0));
        assert!(plans.pop().is_err());
    }

    #[test]
    fn a_module_is_replaced_and_the_reply_says_by_which() {
        let (mut editing, _plans) = editing();
        let va = module_called(&editing.patch(), "waves1").id;
        let reply = ask(&mut editing, protocol::Command::Replace { module: va, module_kind: "wavetable".into() });
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        assert_eq!(reply.made, Some(module_called(&patch, "WT2").id));
        assert!(patch.patch.modules.iter().all(|m| m.name != "waves1"));
    }

    #[test]
    fn before_a_parameter_what_has_no_sound_input_is_inserted_to_modulate_it() {
        let (mut editing, _plans) = editing();
        let va = module_called(&editing.patch(), "waves1").id;
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                flow: None,
                place: protocol::Place::Before { module: va, port: 0 },
                module_kind: "va".into(),
            },
        );
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        let lfo = module_called(&patch, "waves2");
        assert_eq!(reply.made, Some(lfo.id));
        assert_eq!(lfo.voicing, protocol::Voicing::Global);
        assert!(patch.patch.modules.iter().any(|m| m.modulation));
    }

    #[test]
    fn what_has_no_sound_input_is_not_inserted_into_a_connection_and_joins_an_input() {
        let (mut editing, _plans) = editing();
        let patch = editing.patch();
        let output = module_called(&patch, "master").id;
        let into_output = patch
            .patch
            .connections
            .iter()
            .find(|connection| connection.to.module == output)
            .expect("something feeds the output")
            .id;
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                flow: None,
                place: protocol::Place::Between { connection: into_output },
                module_kind: "va".into(),
            },
        );
        assert_eq!(
            reply.error.as_deref(),
            Some("Basic waves has no sound input; insert it before an input, beside, or free instead.")
        );
        // Before the output's input, it joins what is there.
        let before = editing.patch().patch.connections.len();
        let joined = ask(
            &mut editing,
            protocol::Command::Insert {
                flow: None,
                place: protocol::Place::Before { module: output, port: 0 },
                module_kind: "va".into(),
            },
        );
        assert_eq!(joined.error, None);
        let patch = editing.patch();
        assert_eq!(patch.patch.connections.len(), before + 1);
        assert!(
            patch
                .patch
                .connections
                .iter()
                .any(|connection| { Some(connection.from.module) == joined.made && connection.to.module == output })
        );
        let gain = ask(
            &mut editing,
            protocol::Command::Insert {
                flow: None,
                place: protocol::Place::Before { module: output, port: 0 },
                module_kind: "gain".into(),
            },
        );
        assert_eq!(gain.error, None);
    }

    #[test]
    fn a_setting_is_changed_and_a_bad_one_refused() {
        let (mut editing, _plans) = editing();
        let wavetable = module_called(&editing.patch(), "WT1").id;
        let reply = ask(
            &mut editing,
            protocol::Command::SetSetting {
                module: wavetable,
                setting: "unison".into(),
                value: protocol::SettingChange::Whole { value: 3 },
            },
        );
        assert_eq!(reply.error, None);
        let unison = module_called(&editing.patch(), "WT1")
            .settings
            .iter()
            .find(|setting| setting.name == "unison")
            .unwrap()
            .value
            .clone();
        assert_eq!(unison, protocol::SettingValue::Whole { value: 3, least: 1, most: 16 });
        let refused = ask(
            &mut editing,
            protocol::Command::SetSetting {
                module: wavetable,
                setting: "unison".into(),
                value: protocol::SettingChange::Whole { value: 99 },
            },
        );
        assert_eq!(refused.error.as_deref(), Some("that setting does not go so far"));
    }

    #[test]
    fn a_table_is_read_and_changed_and_each_change_can_be_undone() {
        use protocol::{Command, TableAbout, TableEdit};
        let (mut editing, mut plans) = editing();
        let wavetable = module_called(&editing.patch(), "WT1").id;
        let read = |editing: &mut Editing, frame| {
            ask(editing, Command::ReadTable { module: wavetable, frame }).table.expect("a table")
        };
        let change = |editing: &mut Editing, edit| ask(editing, Command::EditTable { module: wavetable, edit });
        let before = read(&mut editing, Some(1));
        assert_eq!((before.frames.len(), before.undo, editing.revision), (64, 0, 0));
        assert_eq!(before.frame.as_ref().map(|frame| frame.amplitudes.len()), Some(1));
        assert!(plans.pop().is_err(), "reading builds no plan");

        let resized = change(&mut editing, TableEdit::Resize { frames: 2 });
        assert_eq!((resized.error, resized.revision), (None, 1));
        assert!(matches!(plans.pop(), Ok(ToAudio::Plan(_))));
        let squared = change(
            &mut editing,
            TableEdit::Formula {
                about: TableAbout::Harmonics,
                first: 1,
                last: 1,
                formula: "if(h % 2 == 1, 1 / h, 0)".into(),
                phase: None,
                with: None,
            },
        );
        assert_eq!((squared.error, squared.revision), (None, 2));
        let after = read(&mut editing, Some(1));
        assert_eq!((after.frames.len(), after.undo), (2, 2));
        assert_eq!(after.frames[0].highest, 999);

        // A change refused keeps nothing to undo, and builds no plan.
        while plans.pop().is_ok() {}
        let refused = change(&mut editing, TableEdit::Remove { first: 1, last: 2 });
        assert_eq!((refused.error.as_deref(), refused.revision), (Some("a table keeps at least one frame"), 2));
        assert!(plans.pop().is_err());
        assert_eq!(read(&mut editing, None).undo, 2);

        // Undone one at a time, the latest first, each a change of the patch.
        let undone = change(&mut editing, TableEdit::Undo);
        assert_eq!((undone.error, undone.revision), (None, 3));
        let once = read(&mut editing, Some(1));
        assert_eq!((once.frames.len(), once.undo, once.frames[0].highest), (2, 1, 1));
        assert_eq!(change(&mut editing, TableEdit::Undo).error, None);
        let twice = read(&mut editing, Some(1));
        assert_eq!((twice.frames, twice.frame, twice.undo), (before.frames, before.frame, 0));
        let nothing = change(&mut editing, TableEdit::Undo);
        assert_eq!((nothing.error.as_deref(), nothing.revision), (Some("nothing to undo"), 4));

        // The patch played into its own table, at the planner's rate.
        let resampled = change(
            &mut editing,
            TableEdit::Resample {
                length: 2.0,
                tempo_sync: true,
                frames: 4,
                velocity: 0.8,
                pre_roll: None,
                normalize: protocol::ResampleNormalize::EachFrame,
                seed: None,
            },
        );
        assert_eq!(resampled.error, None);
        let played = read(&mut editing, None);
        assert_eq!((played.name.as_str(), played.frames.len(), played.undo), ("resampled", 4, 1));

        // A module that has gone takes its tables with it, and one with no table has none.
        let gone = ask(&mut editing, Command::RemoveModule { module: wavetable });
        assert_eq!(gone.error, None);
        assert!(editing.tables_before.is_empty());
        let va = module_called(&editing.patch(), "waves1").id;
        let undone = ask(&mut editing, Command::EditTable { module: va, edit: TableEdit::Undo });
        assert_eq!(undone.error.as_deref(), Some("nothing to undo"));
        let none = ask(&mut editing, Command::ReadTable { module: va, frame: None });
        assert_eq!((none.error.as_deref(), none.table), (Some("that module has no wavetable"), None));
    }

    #[test]
    fn a_table_is_renamed_and_the_name_it_had_comes_back_by_undo() {
        use protocol::{Command, TableEdit};
        let (mut editing, _plans) = editing();
        let wavetable = module_called(&editing.patch(), "WT1").id;
        let name = |editing: &mut Editing| {
            let read = ask(editing, Command::ReadTable { module: wavetable, frame: None });
            let table = read.table.expect("a table");
            (table.name, table.undo)
        };
        let change = |editing: &mut Editing, edit| ask(editing, Command::EditTable { module: wavetable, edit });
        let (before, _) = name(&mut editing);
        let renamed = change(&mut editing, TableEdit::Rename { name: "vowel a".into() });
        assert_eq!((renamed.error, renamed.revision), (None, 1));
        assert_eq!(name(&mut editing), ("vowel a".to_string(), 1));
        // The patch names it so, for the tree and for a file saved.
        let setting = module_called(&editing.patch(), "WT1").settings[0].value.clone();
        assert_eq!(setting, protocol::SettingValue::Table { name: "vowel a".into() });
        let refused = change(&mut editing, TableEdit::Rename { name: " ".into() });
        assert_eq!((refused.error.as_deref(), refused.revision), (Some("a name has something in it"), 1));
        assert_eq!(change(&mut editing, TableEdit::Undo).error, None);
        assert_eq!(name(&mut editing), (before, 0));
    }

    #[test]
    fn the_patch_is_rendered_to_a_file_and_is_as_it_was() {
        use protocol::Command;
        let (mut editing, mut plans) = editing();
        let path = std::env::temp_dir().join(format!("calmsynth-render-{}.wav", std::process::id()));
        let render = |editing: &mut Editing, key, seconds| {
            ask(editing, Command::Render { key, seconds, velocity: 0.8, path: path.to_string_lossy().into_owned() })
        };
        let reply = render(&mut editing, 45, 0.25);
        assert_eq!((reply.error, reply.revision), (None, 0));
        assert!(plans.pop().is_err(), "a rendering builds no plan for the audio thread");
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let wav = calmsynth_dsp::files::read_wav_sample(&bytes).unwrap();
        // At the planner's rate, both channels: the key held a quarter of a second, and, the
        // saw patch having no envelope, a tenth of a second of the silence after it, the
        // sound stopping within a chunk of the key.
        assert_eq!((wav.rate, wav.channels.len()), (48_000.0, 2));
        let length = wav.channels[0].len();
        assert!((16_800..=16_832).contains(&length), "{length}");
        let loudest = |samples: &[f32]| samples.iter().fold(0.0f32, |most, s| most.max(s.abs()));
        assert!(loudest(&wav.channels[0][..12_000]) > 0.1);
        assert_eq!(loudest(&wav.channels[1][12_032..]), 0.0);

        // What cannot be played is refused, and nothing written.
        let refused = render(&mut editing, 45, 0.0);
        assert_eq!(refused.error.as_deref(), Some("a key is held for more than 0 and at most 600 seconds"));
        assert_eq!(render(&mut editing, 200, 1.0).error.as_deref(), Some("keys are numbered from 0 to 127"));
        assert!(!path.exists());
    }

    #[test]
    fn a_wavetable_is_loaded_from_a_file_and_takes_its_name() {
        let (mut editing, _plans) = editing();
        // A Surge .wt of one frame of 256 samples, a sine.
        let mut file = b"vawt".to_vec();
        file.extend(256u32.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(0u16.to_le_bytes());
        for n in 0..256 {
            let x = (std::f32::consts::TAU * n as f32 / 256.0).sin();
            file.extend(x.to_le_bytes());
        }
        let path = std::env::temp_dir().join(format!("calmsynth-test-{}.wt", std::process::id()));
        std::fs::write(&path, &file).unwrap();
        let wavetable = module_called(&editing.patch(), "WT1").id;
        let reply = ask(
            &mut editing,
            protocol::Command::LoadWavetable { module: wavetable, path: path.to_string_lossy().into_owned() },
        );
        let _ = std::fs::remove_file(&path);
        assert_eq!(reply.error, None);
        let table = module_called(&editing.patch(), "WT1").settings[0].value.clone();
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        assert_eq!(table, protocol::SettingValue::Table { name: stem });
    }
    #[test]
    fn a_sample_for_a_sampler_that_plays_one_goes_to_the_audio_thread_with_no_plan() {
        use base64::Engine as _;
        use calmsynth_engine::modules::Sampler;
        use calmsynth_engine::samples::{SampleAudio, SampleReference};
        let (mut editing, mut plans) = editing();
        let audio = Arc::new(SampleAudio::new(vec![vec![0.5; 480]], 48_000.0, None, None));
        let sampler = editing.document.add(Sampler::playing(audio, SampleReference::default()));
        let supply = |fresh: bool| protocol::Request {
            id: 1,
            command: protocol::Command::SupplySample {
                module: sampler.number(),
                name: "edited.wav".into(),
                absolute: None,
                relative: None,
                fresh,
                rate: 48_000.0,
                channels: 1,
                data: base64::engine::general_purpose::STANDARD
                    .encode([0.25f32; 960].iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>()),
                root: None,
                looped: None,
            },
        };
        // Its audio edited: the document has it, and the audio thread is sent the sample alone.
        let generation = editing.document.generation(sampler);
        let reply = editing.apply(supply(false));
        assert_eq!((reply.error, reply.revision), (None, 1));
        assert_eq!(editing.document.generation(sampler), generation);
        let carried = editing.document.spec(sampler).unwrap().samples();
        assert_eq!(carried[0].audio.as_ref().unwrap().channels[0].len(), 960);
        assert!(matches!(plans.pop(), Ok(ToAudio::Sample { module, sample }) if module == sampler && sample.frames() == 960.0));
        assert!(plans.pop().is_err(), "and no plan");
        // A sample newly chosen is a setting changed, and a plan.
        assert_eq!(editing.apply(supply(true)).error, None);
        assert!(matches!(plans.pop(), Ok(ToAudio::Plan(_))));
    }

}
