//! The editing side: the patch, the planner, and turning a controller's request into an edit, a
//! new plan for the audio thread, and a reply. It lives behind a lock that only the host's main
//! thread and the link to the controller take; the audio thread never does.

use std::sync::Arc;

use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::about::Part;
use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::polyphony::{Glide, GlideBy, PolyGlide, Polyphony, SmartGlide};
use calmsynth_engine::settings::{SettingChange, SettingValue};
use calmsynth_engine::{
    Combines, ConnectionId, Document, End, Handover, ModuleId, Planner, Signal, Voicing,
};
use calmsynth_protocol as protocol;

/// The kinds of module a controller can insert, each category's together, the categories in
/// their order: a key a request names it by, what it is called, and how a new one is made.
/// calmsynth_engine::kinds is the list.
pub fn catalogue() -> Vec<calmsynth_engine::kinds::Entry> {
    calmsynth_engine::kinds::catalogue()
}

/// What the editing side sends the audio thread, in the order it was done: a new plan, or a
/// rest set, which needs none.
pub enum ToAudio {
    Plan(Box<Handover>),
    Rest { input: End, value: f32 },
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
                    self.send(ToAudio::Rest { input, value });
                    (None, None)
                }
                Err(error) => (Some(error.to_string()), None),
            }
        } else {
            let mut edited = self.document.clone();
            match edit(&mut edited, request.command) {
                Ok(made) => {
                    self.document = edited;
                    self.revision += 1;
                    let handover = self.planner.plan(&self.document);
                    self.send(ToAudio::Plan(handover));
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
    /// name saved with it.
    pub fn replace_with(&mut self, saved: &calmsynth_patchfile::SavedPatch) -> Result<(), String> {
        if self.to_audio.slots() == 0 {
            return Err("the synthesizer is busy".into());
        }
        self.document = calmsynth_patchfile::load(saved)?;
        self.name = saved.name.clone();
        self.revision += 1;
        let handover = self.planner.plan(&self.document);
        self.send(ToAudio::Plan(handover));
        Ok(())
    }

    /// Sends to the audio thread, where a slot has been seen to be free.
    fn send(&mut self, item: ToAudio) {
        if self.to_audio.push(item).is_err() {
            unreachable!("a slot was free and only this side pushes");
        }
    }

    /// The patch as the protocol has it.
    pub fn patch(&self) -> protocol::PatchMessage {
        let document = &self.document;
        let modules = document
            .modules()
            .map(|(id, spec)| protocol::Module {
                id: id.number(),
                name: document.name(id).unwrap_or_default().to_string(),
                kind: spec.name().to_string(),
                description: calmsynth_engine::kinds::description_of(spec.name()).to_string(),
                core: spec.is_core(),
                modulation: spec.is_modulation(),
                voicing_fixed: spec.voicing_is_fixed(),
                settings: spec.settings().into_iter().map(|each| setting(spec.name(), each)).collect(),
                voicing: match document.voicing(id).expect("the document's own module") {
                    Voicing::PerVoice => protocol::Voicing::PerVoice,
                    Voicing::Global => protocol::Voicing::Global,
                    Voicing::Follow => protocol::Voicing::Follow,
                },
                inputs: spec
                    .inputs()
                    .into_iter()
                    .enumerate()
                    .map(|(port, input)| protocol::Input {
                        name: input.name.to_string(),
                        stereo: input.signal == Signal::Stereo,
                        audio: input.audio,
                        rest: document.rest(id.port(port)).unwrap_or(input.rest),
                        unit: input.unit.into(),
                        used: input.used,
                        nudge: input.nudge(),
                        usually: combines(input.usually),
                        description: about(spec.name(), Part::Input, input.name),
                    })
                    .collect(),
                outputs: spec
                    .outputs()
                    .into_iter()
                    .map(|output| protocol::Output {
                        name: output.name.to_string(),
                        stereo: output.signal == Signal::Stereo,
                        audio: output.audio,
                        lowest: output.lowest,
                        highest: output.highest,
                        description: about(spec.name(), Part::Output, output.name),
                    })
                    .collect(),
            })
            .collect();
        let connections = document
            .connections()
            .map(|(id, connection)| protocol::Connection {
                id: id.number(),
                from: end(connection.from),
                to: end(connection.to),
                delayed: connection.delayed,
                combines: combines(connection.combines),
            })
            .collect();
        protocol::PatchMessage {
            revision: self.revision,
            patch: protocol::Patch {
                name: self.name.clone(),
                voices: document.voices() as u32,
                mono: match document.polyphony() {
                    Polyphony::Poly(_) => None,
                    Polyphony::MonoGlide => Some(protocol::Mono::Glide),
                    Polyphony::MonoRetrigger => Some(protocol::Mono::Retrigger),
                },
                glide: {
                    let glide = document.glide();
                    protocol::Glide {
                        by: match glide.by {
                            GlideBy::Time => protocol::GlideBy::Time,
                            GlideBy::Rate => protocol::GlideBy::Rate,
                        },
                        time: glide.time,
                        rate: glide.rate,
                    }
                },
                held: document.held().map(|held| held as u32),
                release_hold: document.release_hold(),
                poly_glide: {
                    let glide = document.poly_glide();
                    protocol::PolyGlide {
                        mode: match glide.mode {
                            SmartGlide::Off => protocol::SmartGlide::Off,
                            SmartGlide::Retarget => protocol::SmartGlide::Retarget,
                            SmartGlide::Nearest => protocol::SmartGlide::Nearest,
                        },
                        window: glide.window,
                    }
                },
                modules,
                connections,
            },
        }
    }
}

fn combines(combines: Combines) -> protocol::Combines {
    match combines {
        Combines::Adds => protocol::Combines::Adds,
        Combines::Multiplies => protocol::Combines::Multiplies,
    }
}

fn end(end: End) -> protocol::End {
    protocol::End {
        module: end.module.number(),
        port: end.port as u32,
    }
}

fn engine_end(end: protocol::End) -> End {
    ModuleId::from_number(end.module).port(end.port as usize)
}

/// What one part of a module of the kind `kind` is, or nothing where it is not yet written.
fn about(kind: &str, which: Part, part: &str) -> String {
    calmsynth_engine::about::part(kind, which, part).unwrap_or_default().to_string()
}

fn setting(kind: &str, setting: calmsynth_engine::settings::Setting) -> protocol::Setting {
    protocol::Setting {
        name: setting.name.to_string(),
        description: about(kind, Part::Setting, setting.name),
        value: match setting.value {
            SettingValue::Number { value, unit } => protocol::SettingValue::Number {
                value,
                unit: unit.to_string(),
            },
            SettingValue::Whole { value, least, most } => {
                protocol::SettingValue::Whole { value, least, most }
            }
            SettingValue::Choice { chosen, options } => protocol::SettingValue::Choice {
                chosen: chosen as u32,
                options: options.iter().map(|option| option.to_string()).collect(),
            },
            SettingValue::Switch(on) => protocol::SettingValue::Switch { on },
            SettingValue::Table { name } => protocol::SettingValue::Table { name },
        },
    }
}

/// Makes the change a command asks for, or says in words why not; an insert says which module
/// it made.
fn edit(document: &mut Document, command: protocol::Command) -> Result<Option<ModuleId>, String> {
    use protocol::Command;
    let words = |error: calmsynth_engine::EditError| error.to_string();
    let module = ModuleId::from_number;
    let done =
        |result: Result<(), calmsynth_engine::EditError>| result.map(|()| None).map_err(words);
    match command {
        Command::Connect { from, to } => done(gestures::connect(
            document,
            engine_end(from),
            engine_end(to),
        )),
        Command::Modulate {
            from,
            to,
            minimum,
            maximum,
        } => done(
            document
                .modulate(engine_end(from), engine_end(to), minimum, maximum)
                .map(drop),
        ),
        Command::RemoveConnection { connection } => done(gestures::remove_connection(
            document,
            ConnectionId::from_number(connection),
        )),
        Command::RemoveModule { module: id } => done(gestures::remove_module(document, module(id))),
        Command::Insert { place, module_kind } => {
            let entry = calmsynth_engine::kinds::entry(&module_kind)
                .ok_or_else(|| format!("there is no kind of module called {module_kind}"))?;
            let (title, make) = (entry.title(), || entry.make());
            // Between, and before an input for sound, the sound goes through it, so it must have
            // an input for sound; before a parameter it modulates, and needs none.
            let through = match place {
                protocol::Place::Between { .. } => true,
                protocol::Place::Before { module: id, port } => document
                    .module(module(id))
                    .and_then(|spec| spec.inputs().get(port as usize).map(|input| input.audio))
                    .unwrap_or(true),
                _ => false,
            };
            let made = make();
            let made = made.threaded().unwrap_or(made);
            if through && !made.inputs().iter().any(|input| input.audio && input.used) {
                return Err(format!(
                    "The {title} has no sound input; insert it beside or free instead."
                ));
            }
            let how = match place {
                protocol::Place::Between { connection } => {
                    Insert::Between(ConnectionId::from_number(connection))
                }
                protocol::Place::Before { module: id, port } => {
                    Insert::Before(module(id).port(port as usize))
                }
                protocol::Place::Beside { module: id } => Insert::Beside(module(id)),
                protocol::Place::Free => Insert::Free,
            };
            gestures::insert(document, how, make())
                .map(Some)
                .map_err(words)
        }
        Command::Rename { module: id, name } => done(document.rename(module(id), &name)),
        Command::Replace {
            module: id,
            module_kind,
        } => {
            let entry = calmsynth_engine::kinds::entry(&module_kind)
                .ok_or_else(|| format!("there is no kind of module called {module_kind}"))?;
            gestures::replace(document, module(id), entry.make())
                .map(Some)
                .map_err(words)
        }
        Command::RenameInstance { .. } => Err("the instance is named elsewhere".into()),
        Command::SetRest {
            module: id,
            port,
            value,
        } => done(document.set_rest(module(id).port(port as usize), value)),
        Command::SetSetting {
            module: id,
            setting,
            value,
        } => {
            let change = match value {
                protocol::SettingChange::Number { value } => SettingChange::Number(value),
                protocol::SettingChange::Whole { value } => SettingChange::Whole(value),
                protocol::SettingChange::Choice { chosen } => {
                    SettingChange::Choice(chosen as usize)
                }
                protocol::SettingChange::Switch { on } => SettingChange::Switch(on),
            };
            change_setting(document, module(id), &setting, &change)
        }
        Command::LoadWavetable { module: id, path } => {
            let bytes = std::fs::read(&path)
                .map_err(|error| format!("could not read the file: {error}"))?;
            let table =
                Wavetable::from_file_bytes(&bytes, None).map_err(|error| error.to_string())?;
            let name = std::path::Path::new(&path).file_stem().map_or_else(
                || "wavetable".to_string(),
                |stem| stem.to_string_lossy().into_owned(),
            );
            change_setting(
                document,
                module(id),
                "table",
                &SettingChange::Table(Arc::new(table), name),
            )
        }
        Command::LoadPatch { path } => {
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("could not read the file: {error}"))?;
            *document = calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&text)?)?;
            Ok(None)
        }
        Command::SavePatch { .. } => Err("the patch is saved elsewhere".into()),
        Command::SetCombines {
            connection,
            combines,
        } => done(document.set_combines(
            ConnectionId::from_number(connection),
            match combines {
                protocol::Combines::Adds => Combines::Adds,
                protocol::Combines::Multiplies => Combines::Multiplies,
            },
        )),
        Command::SetDelayed {
            connection,
            delayed,
        } => done(document.set_delayed(ConnectionId::from_number(connection), delayed)),
        Command::SetVoicing {
            module: id,
            voicing,
        } => done(document.set_voicing(
            module(id),
            match voicing {
                protocol::Voicing::PerVoice => Voicing::PerVoice,
                protocol::Voicing::Global => Voicing::Global,
                protocol::Voicing::Follow => Voicing::Follow,
            },
        )),
        Command::SetVoices { voices } => done(document.set_voices(voices as usize)),
        Command::SetMono { mono } => done(document.set_polyphony(match mono {
            protocol::Mono::Glide => Polyphony::MonoGlide,
            protocol::Mono::Retrigger => Polyphony::MonoRetrigger,
        })),
        Command::SetHeld { held } => done(document.set_held(held.map(|held| held as usize))),
        Command::SetReleaseHold { seconds } => done(document.set_release_hold(seconds)),
        Command::SetPolyGlide { poly_glide } => done(document.set_poly_glide(PolyGlide {
            mode: match poly_glide.mode {
                protocol::SmartGlide::Off => SmartGlide::Off,
                protocol::SmartGlide::Retarget => SmartGlide::Retarget,
                protocol::SmartGlide::Nearest => SmartGlide::Nearest,
            },
            window: poly_glide.window,
        })),
        Command::SetGlide { glide } => done(document.set_glide(Glide {
            by: match glide.by {
                protocol::GlideBy::Time => GlideBy::Time,
                protocol::GlideBy::Rate => GlideBy::Rate,
            },
            time: glide.time,
            rate: glide.rate,
        })),
    }
}

fn change_setting(
    document: &mut Document,
    module: ModuleId,
    name: &str,
    change: &SettingChange,
) -> Result<Option<ModuleId>, String> {
    let words = |error: calmsynth_engine::EditError| error.to_string();
    let spec = document
        .module(module)
        .ok_or_else(|| words(calmsynth_engine::EditError::NoSuchModule))?;
    let changed = spec.with_setting(name, change).map_err(words)?;
    document.replace(module, changed).map_err(words)?;
    Ok(None)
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
        };
        (editing, plans)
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
            Ok(ToAudio::Rest { input: sent, value }) => assert_eq!((sent, value), (input, 7.0)),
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
    fn what_has_no_sound_input_is_not_inserted_where_sound_would_go_through_it() {
        let (mut editing, _plans) = editing();
        let output = module_called(&editing.patch(), "output").id;
        let reply = ask(
            &mut editing,
            protocol::Command::Insert {
                place: protocol::Place::Before {
                    module: output,
                    port: 0,
                },
                module_kind: "va".into(),
            },
        );
        assert_eq!(
            reply.error.as_deref(),
            Some("The VA oscillator has no sound input; insert it beside or free instead.")
        );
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
