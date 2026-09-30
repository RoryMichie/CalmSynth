//! Where the edits go: a patch file, and later a live instance through the controller. Either
//! carries out the protocol's commands, so the command line says what to do the same way to
//! both.

use std::path::{Path, PathBuf};

use calmsynth_engine::Document;
use calmsynth_protocol::{Command, Patch};

pub trait Session {
    /// The patch as it stands.
    fn patch(&self) -> Patch;
    /// Carries out a command, saying which module it made, or in words why not.
    fn apply(&mut self, command: Command) -> Result<Option<u32>, String>;
    /// The patch as the engine plays it, wavetables and all.
    fn document(&mut self) -> Result<Document, String>;
    /// Keeps what was done.
    fn finish(&mut self) -> Result<(), String>;
}

/// A patch file, read whole, edited in memory, and written back once everything asked has been
/// done, so that a batch refused partway leaves the file as it was.
pub struct FileSession {
    path: PathBuf,
    document: Document,
    name: Option<String>,
    changed: bool,
}

impl FileSession {
    pub fn open(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let saved = calmsynth_patchfile::from_text(&text)?;
        Ok(Self {
            path: path.to_path_buf(),
            document: calmsynth_patchfile::load(&saved)?,
            name: saved.name,
            changed: false,
        })
    }

    /// A new patch, the one a new instance starts with, not yet written.
    pub fn new(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            document: calmsynth_editing::starting_patch(),
            name: None,
            changed: true,
        }
    }

    fn text(&self) -> String {
        calmsynth_patchfile::to_text(&calmsynth_patchfile::save(
            &self.document,
            self.name.as_deref(),
        ))
    }
}

impl Session for FileSession {
    fn patch(&self) -> Patch {
        calmsynth_editing::patch_message(&self.document, self.name.as_deref(), 0).patch
    }

    fn apply(&mut self, command: Command) -> Result<Option<u32>, String> {
        match command {
            Command::RenameInstance { name } => {
                let name = name.trim();
                if name.is_empty() {
                    return Err("a name has something in it".into());
                }
                self.name = Some(name.to_string());
            }
            Command::SavePatch { path } => {
                std::fs::write(&path, self.text())
                    .map_err(|error| format!("could not write {path}: {error}"))?;
                return Ok(None);
            }
            command => {
                let mut edited = self.document.clone();
                let made = calmsynth_editing::edit(&mut edited, command)?;
                self.document = edited;
                self.changed = true;
                return Ok(made.map(calmsynth_engine::ModuleId::number));
            }
        }
        self.changed = true;
        Ok(None)
    }

    fn document(&mut self) -> Result<Document, String> {
        Ok(self.document.clone())
    }

    fn finish(&mut self) -> Result<(), String> {
        if self.changed {
            let text = self.text();
            std::fs::write(&self.path, &text)
                .map_err(|error| format!("could not write {}: {error}", self.path.display()))?;
            // Read back as the next run will, with its modules and connections numbered afresh.
            self.document = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text)?)?;
            self.changed = false;
        }
        Ok(())
    }
}
