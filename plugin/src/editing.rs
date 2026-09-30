//! The editing side: the patch, the planner, and turning a controller's request into an edit, a
//! new plan for the audio thread, and a reply. It lives behind a lock that only the host's main
//! thread and the link to the controller take; the audio thread never does.

use std::sync::Arc;

use calmsynth_engine::{Document, End, Handover, ModuleId, Planner, Played};
use calmsynth_protocol as protocol;

use crate::params::{Params, SavedSlot};

pub use calmsynth_editing::catalogue;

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
}

/// The patch and what builds its plans, with the ends of the two queues to and from the audio
/// thread.
pub struct Editing {
    pub document: Document,
    pub planner: Planner,
    /// Counts the patch's changes.
    pub revision: u64,
    /// What the player called the instance, saved with the patch.
    pub name: Option<String>,
    /// New plans and rests set, to the audio thread, in order: a plan carries every rest set
    /// before it was built, and a rest set after it reaches the audio thread after it.
    pub to_audio: rtrb::Producer<ToAudio>,
    /// Plans the audio thread has finished with, to be dropped here.
    pub returned: rtrb::Consumer<Box<Handover>>,
    /// Keys a client plays, to the audio thread.
    pub to_play: rtrb::Producer<crate::playing::ToPlay>,
    /// How many samples late the patch's output is by its latest plan, which the host is told
    /// of when it differs from what it was last told (link::Shared::restart_if_later).
    pub latency: usize,
    /// The host's parameters, given to the patch's parts.
    pub params: Arc<Params>,
    /// Rests the host has moved since the link last told the controller.
    pub moved: Vec<protocol::RestMoved>,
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
    /// Drops the plans the audio thread has handed back.
    pub fn drop_returned(&mut self) {
        while self.returned.pop().is_ok() {}
    }

    /// Carries out a request, and says what became of it.
    pub fn apply(&mut self, request: protocol::Request) -> protocol::Reply {
        // Saving changes nothing.
        if let protocol::Command::SavePatch { path } = &request.command {
            let saved = calmsynth_patchfile::save(&self.document, self.name.as_deref());
            let error = std::fs::write(path, calmsynth_patchfile::to_text(&saved))
                .err()
                .map(|error| format!("could not write the file: {error}"));
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
            };
        }
        // Playing changes nothing in the patch.
        if let protocol::Command::Play { notes } = &request.command {
            let error = if notes.len() > self.to_play.slots() {
                Some(format!(
                    "{} keys are too many to play at once; {} can wait",
                    notes.len(),
                    self.to_play.slots()
                ))
            } else {
                for note in notes {
                    let key = note.key & 0x7F;
                    let played = match note.velocity {
                        Some(velocity) => Played::Pressed {
                            key,
                            velocity: velocity.clamp(0.0, 1.0),
                        },
                        None => Played::Released { key },
                    };
                    let _ = self.to_play.push(crate::playing::ToPlay::Note {
                        seconds: note.seconds,
                        played,
                    });
                }
                None
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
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
            };
        }
        // The controller's folders change nothing in the patch: the host's parameters follow.
        if let protocol::Command::SetFolders {
            wavetables,
            samples,
        } = &request.command
        {
            self.params
                .set_folders(wavetables.as_deref(), samples.as_deref());
            self.params.reconcile(&self.document);
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error: None,
                made: None,
            };
        }
        // Naming the instance changes nothing the audio thread plays.
        if let protocol::Command::RenameInstance { name } = &request.command {
            let name = name.trim();
            let error = if name.is_empty() {
                Some("a name has something in it".to_string())
            } else {
                self.name = Some(name.to_string());
                self.revision += 1;
                None
            };
            return protocol::Reply {
                id: request.id,
                revision: self.revision,
                error,
                made: None,
            };
        }
        let (error, made) = if self.to_audio.slots() == 0 {
            // A plan built must be installed, so none is built that cannot be sent.
            (Some("the synthesizer is busy; try again".to_string()), None)
        } else if let protocol::Command::SetRest {
            module: id,
            port,
            value,
        } = request.command
        {
            // A knob turned: the document takes it, and the audio thread moves to it from where
            // it is, with no new plan and no note cut.
            let input = ModuleId::from_number(id).port(port as usize);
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
            let mut edited = self.document.clone();
            match calmsynth_editing::edit(&mut edited, request.command) {
                Ok(made) => {
                    self.document = edited;
                    self.revision += 1;
                    let handover = self.planner.plan(&self.document);
                    self.latency = handover.plan().latency();
                    self.send(ToAudio::Plan(handover));
                    self.params.reconcile(&self.document);
                    (None, made.map(ModuleId::number))
                }
                Err(error) => (Some(error), None),
            }
        };
        protocol::Reply {
            id: request.id,
            revision: self.revision,
            error,
            made,
        }
    }

    /// Plays a saved patch in place of this one, as the host loading its state does, with the
    /// name saved with it, and the host's slots as they were saved with it.
    pub fn replace_with(
        &mut self,
        saved: &calmsynth_patchfile::SavedPatch,
        slots: &[SavedSlot],
    ) -> Result<(), String> {
        if self.to_audio.slots() == 0 {
            return Err("the synthesizer is busy".into());
        }
        self.document = calmsynth_patchfile::load(saved)?;
        self.name = saved.name.clone();
        self.revision += 1;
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
            if self.document.set_rest(input, value).is_err() {
                return Heard::Nothing;
            }
            if !engine_has_it && self.to_audio.slots() > 0 {
                self.send(ToAudio::Rest {
                    input,
                    value,
                    slot: None,
                });
            }
            self.moved.push(protocol::RestMoved {
                module: input.module.number(),
                port: input.port as u32,
                value,
            });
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
            match moved
                .iter_mut()
                .find(|m| m.module == rest.module && m.port == rest.port)
            {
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
    fn send(&mut self, item: ToAudio) {
        if self.to_audio.push(item).is_err() {
            unreachable!("a slot was free and only this side pushes");
        }
    }

    /// The patch as the protocol has it.
    pub fn patch(&self) -> protocol::PatchMessage {
        calmsynth_editing::patch_message(&self.document, self.name.as_deref(), self.revision)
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
        // The starting patch, and a wavetable oscillator for the settings.
        let mut document = crate::patch::patch();
        document.add(WavetableOscillator::ratio(calmsynth_engine::kinds::default_table(), 1.0));
        let editing = Editing {
            document,
            planner: Planner::new(EngineConfig {
                sample_rate: 48_000.0,
            }),
            revision: 0,
            name: None,
            to_audio,
            returned,
            to_play: rtrb::RingBuffer::new(16).0,
            latency: 0,
            params: Arc::new(Params::default()),
            moved: Vec::new(),
        };
        editing.params.reconcile(&editing.document);
        (editing, plans)
    }

    #[test]
    fn keys_played_go_to_the_audio_thread_and_change_nothing() {
        let (mut editing, mut plans) = editing();
        let (to_play, mut played) = rtrb::RingBuffer::new(4);
        editing.to_play = to_play;
        let note = |seconds, velocity| protocol::PlayedNote {
            seconds,
            key: 60,
            velocity,
        };
        let reply = ask(
            &mut editing,
            protocol::Command::Play {
                notes: vec![note(0.0, Some(0.5)), note(1.0, None)],
            },
        );
        assert_eq!((reply.error, reply.revision), (None, 0));
        assert!(plans.pop().is_err(), "playing builds no plan");
        assert_eq!(
            played.pop(),
            Ok(crate::playing::ToPlay::Note {
                seconds: 0.0,
                played: Played::Pressed {
                    key: 60,
                    velocity: 0.5
                }
            })
        );
        assert!(played.pop().is_ok());
        let too_many = ask(
            &mut editing,
            protocol::Command::Play {
                notes: vec![note(0.0, None); 5],
            },
        );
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
        let pitch = slot_named("VA 1 pitch");
        assert_eq!(editing.hear_host(pitch, 0.75, true), Heard::Rest);
        let va = editing.document.modules().find(|(id, _)| editing.document.name(*id) == Some("VA 1")).unwrap().0;
        assert_eq!(editing.document.rest(va.port(0)), Some(24.0));
        assert!(plans.pop().is_err(), "the engine had it already");
        // The same on the main thread, when nothing is processing: the audio thread is told.
        assert_eq!(editing.hear_host(pitch, 0.25, false), Heard::Rest);
        assert!(matches!(plans.pop(), Ok(ToAudio::Rest { value, slot: None, .. }) if value == -24.0));
        // The controller is told of the rest once, at its last value.
        assert_eq!(
            editing.take_moved(),
            vec![protocol::RestMoved { module: va.number(), port: 0, value: -24.0 }]
        );
        assert!(editing.take_moved().is_empty());
        // A setting: an edit, a new plan, and the slots follow the module's new ports.
        let shape = slot_named("VA 1 shape");
        assert_eq!(editing.hear_host(shape, 1.0, true), Heard::Setting);
        assert!(matches!(plans.pop(), Ok(ToAudio::Plan(_))));
        let table = params.table.lock().unwrap();
        assert_eq!(table.slots[shape].as_ref().unwrap().text(params.value(shape)), "square");
        drop(table);
        // Saved and loaded as the host's state, the slots find their modules by name.
        let saved = calmsynth_patchfile::save(&editing.document, None);
        let slots = editing.saved_slots();
        editing.replace_with(&saved, &slots).unwrap();
        assert_eq!(slot_named("VA 1 pitch"), pitch);
        assert_eq!(slot_named("VA 1 shape"), shape);
        assert_eq!(params.value(pitch), 0.25);
    }

    #[test]
    fn an_edit_that_changes_the_latency_is_kept_for_the_host() {
        let (mut editing, _plans) = editing();
        assert_eq!(editing.latency, 0);
        let patch = editing.patch();
        let output = module_called(&patch, "output").id;
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Before { module: output, port: 0 },
                module_kind: "linear-phase splitter".into(),
            },
        );
        assert_eq!(reply.error, None);
        assert_eq!(editing.latency, 960, "0.02 s at 48 kHz");
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Free,
                module_kind: "linear-phase splitter".into(),
            },
        );
        assert_eq!(reply.error, None);
        assert_eq!(editing.latency, 960, "a free splitter is not on the way to the output");
    }

    #[test]
    fn insert_free_makes_an_lfo_and_says_which() {
        let (mut editing, _plans) = editing();
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Free,
                module_kind: "va".into(),
            },
        );
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        let lfo = module_called(&patch, "free VA 1");
        assert_eq!(reply.made, Some(lfo.id));
        assert_eq!(lfo.kind, "VA oscillator");
    }

    #[test]
    fn a_connection_to_one_side_is_made_by_a_modulation_and_the_patch_says_which_side() {
        let (mut editing, _plans) = editing();
        let lfo = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Free,
                module_kind: "va".into(),
            },
        )
        .made
        .expect("the LFO");
        let va = module_called(&editing.patch(), "VA 1").id;
        let from = protocol::End { module: lfo, port: 0 };
        // Its pitch has two channels: the LFO moves the left alone.
        let reply = ask(
            &mut editing,
            protocol::Command::Connect {
                from,
                to: protocol::End { module: va, port: 0 },
                side: protocol::Side::Left,
            },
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
        assert!(module_called(&patch, "mod 1").modulation);
        // A modulation's minimum has one channel, and no sides.
        let modulation = module_called(&patch, "mod 1").id;
        let refused = ask(
            &mut editing,
            protocol::Command::Connect {
                from,
                to: protocol::End {
                    module: modulation,
                    port: 1,
                },
                side: protocol::Side::Right,
            },
        );
        assert_eq!(
            refused.error.as_deref(),
            Some("that input has one channel, and no left or right")
        );
    }

    #[test]
    fn a_shortcut_inserts_its_kind_with_its_choice_made() {
        let (mut editing, _plans) = editing();
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Free,
                module_kind: "saw".into(),
            },
        );
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        let saw = module_called(&patch, "free VA 1");
        assert_eq!(saw.kind, "VA oscillator");
        let shape = saw.settings.iter().find(|s| s.name == "shape").unwrap();
        assert!(
            matches!(&shape.value, protocol::SettingValue::Choice { chosen, options } if options[*chosen as usize] == "saw")
        );
    }

    #[test]
    fn the_instance_is_named_and_the_name_is_saved_but_plays_nothing_new() {
        let (mut editing, mut plans) = editing();
        let reply = ask(
            &mut editing,
            protocol::Command::RenameInstance {
                name: " Bass ".into(),
            },
        );
        assert_eq!((reply.error, reply.revision), (None, 1));
        assert_eq!(editing.patch().patch.name.as_deref(), Some("Bass"));
        assert!(plans.pop().is_err(), "a name builds no plan");
        let refused = ask(
            &mut editing,
            protocol::Command::RenameInstance { name: "  ".into() },
        );
        assert!(refused.error.is_some());
        assert_eq!(editing.patch().patch.name.as_deref(), Some("Bass"));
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
        let wavetable = module_called(&editing.patch(), "wavetable 1").id;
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
    fn a_rest_set_builds_no_plan_and_goes_to_the_audio_thread_as_it_is() {
        let (mut editing, mut plans) = editing();
        let va = module_called(&editing.patch(), "VA 1").id;
        let reply = ask(
            &mut editing,
            protocol::Command::SetRest {
                module: va,
                port: 0,
                value: 7.0,
            },
        );
        assert_eq!((reply.error, reply.revision), (None, 1));
        let input = ModuleId::from_number(va).port(0);
        assert_eq!(editing.document.rest(input), Some(7.0));
        match plans.pop() {
            Ok(ToAudio::Rest {
                input: sent,
                value,
                slot,
            }) => {
                assert_eq!((sent, value), (input, 7.0));
                // The host's slot for the rest goes with it, so that the host is told.
                let slot = slot.expect("the pitch has a slot");
                let table = editing.params.table.lock().unwrap();
                assert_eq!(table.slots[slot].as_ref().unwrap().name, "VA 1 pitch");
                assert_eq!(editing.params.value(slot), (7.0 + 48.0) / 96.0);
            }
            _ => panic!("the rest, and no plan"),
        }
        assert!(plans.pop().is_err());
        let refused = ask(
            &mut editing,
            protocol::Command::SetRest {
                module: va,
                port: 99,
                value: 1.0,
            },
        );
        assert!(refused.error.is_some());
        assert!(plans.pop().is_err(), "a refusal sends nothing");
    }

    #[test]
    fn a_module_is_replaced_and_the_reply_says_by_which() {
        let (mut editing, _plans) = editing();
        let va = module_called(&editing.patch(), "VA 1").id;
        let reply = ask(
            &mut editing,
            protocol::Command::Replace {
                module: va,
                module_kind: "wavetable".into(),
            },
        );
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        assert_eq!(reply.made, Some(module_called(&patch, "wavetable 2").id));
        assert!(patch.patch.modules.iter().all(|m| m.name != "VA 1"));
    }

    #[test]
    fn before_a_parameter_what_has_no_sound_input_is_inserted_to_modulate_it() {
        let (mut editing, _plans) = editing();
        let va = module_called(&editing.patch(), "VA 1").id;
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Before { module: va, port: 0 },
                module_kind: "va".into(),
            },
        );
        assert_eq!(reply.error, None);
        let patch = editing.patch();
        let lfo = module_called(&patch, "VA 2");
        assert_eq!(reply.made, Some(lfo.id));
        assert_eq!(lfo.voicing, protocol::Voicing::Global);
        assert!(patch.patch.modules.iter().any(|m| m.modulation));
    }

    #[test]
    fn what_has_no_sound_input_is_not_inserted_into_a_connection_and_joins_an_input() {
        let (mut editing, _plans) = editing();
        let patch = editing.patch();
        let output = module_called(&patch, "output").id;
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
                place: protocol::Place::Between {
                    connection: into_output,
                },
                module_kind: "va".into(),
            },
        );
        assert_eq!(
            reply.error.as_deref(),
            Some("The VA oscillator has no sound input; insert it before an input, beside, or free instead.")
        );
        // Before the output's input, it joins what is there.
        let before = editing.patch().patch.connections.len();
        let joined = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Before {
                    module: output,
                    port: 0,
                },
                module_kind: "va".into(),
            },
        );
        assert_eq!(joined.error, None);
        let patch = editing.patch();
        assert_eq!(patch.patch.connections.len(), before + 1);
        assert!(patch.patch.connections.iter().any(|connection| {
            Some(connection.from.module) == joined.made && connection.to.module == output
        }));
        let gain = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Before {
                    module: output,
                    port: 0,
                },
                module_kind: "gain".into(),
            },
        );
        assert_eq!(gain.error, None);
    }

    #[test]
    fn a_setting_is_changed_and_a_bad_one_refused() {
        let (mut editing, _plans) = editing();
        let wavetable = module_called(&editing.patch(), "wavetable 1").id;
        let reply = ask(
            &mut editing,
            protocol::Command::SetSetting {
                module: wavetable,
                setting: "unison".into(),
                value: protocol::SettingChange::Whole { value: 3 },
            },
        );
        assert_eq!(reply.error, None);
        let unison = module_called(&editing.patch(), "wavetable 1")
            .settings
            .iter()
            .find(|setting| setting.name == "unison")
            .unwrap()
            .value
            .clone();
        assert_eq!(
            unison,
            protocol::SettingValue::Whole {
                value: 3,
                least: 1,
                most: 16
            }
        );
        let refused = ask(
            &mut editing,
            protocol::Command::SetSetting {
                module: wavetable,
                setting: "unison".into(),
                value: protocol::SettingChange::Whole { value: 99 },
            },
        );
        assert_eq!(
            refused.error.as_deref(),
            Some("that setting does not go so far")
        );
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
        let wavetable = module_called(&editing.patch(), "wavetable 1").id;
        let reply = ask(
            &mut editing,
            protocol::Command::LoadWavetable {
                module: wavetable,
                path: path.to_string_lossy().into_owned(),
            },
        );
        let _ = std::fs::remove_file(&path);
        assert_eq!(reply.error, None);
        let table = module_called(&editing.patch(), "wavetable 1").settings[0]
            .value
            .clone();
        let stem = path.file_stem().unwrap().to_string_lossy().into_owned();
        assert_eq!(table, protocol::SettingValue::Table { name: stem });
    }
}
