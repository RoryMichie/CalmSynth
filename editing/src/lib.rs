//! The edits a controller asks for, made on a patch, and the patch as the protocol has it: what
//! the plugin's editing side does, and what the command line does to a patch file, so that the
//! two cannot drift apart.

#![forbid(unsafe_code)]

mod clipboard;
mod graft;
mod tables;

pub use clipboard::{copied, copy_module, paste};
pub use graft::{Graft, Grafted, graft, graft_into};
pub mod clip;
pub mod flows;
pub mod randomize;
pub mod tidy;
pub use tidy::tidy;

pub use tables::{Surroundings, is_slow, made_table, read_table, save_table, set_table, table_of};

use std::sync::Arc;

use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::about::Part;
use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::modules::{NoteSignals, Oscillator, Shape, SummedVoices};
use calmsynth_engine::samples::{SampleAudio, SampleChange, SampleReference};
use calmsynth_engine::settings::{FormulaAbout, Reshape, SettingChange, SettingValue};
use calmsynth_engine::{Combines, ConnectionId, Document, End, ModuleId, ModuleSpec, Side, Signal, Voicing};
use calmsynth_patchfile::formula_table;
use calmsynth_protocol as protocol;

/// The kinds of module a controller can insert, alphabetical by title: a key a request names it
/// by, what it is called, and how a new one is made. calmsynth_engine::kinds is the list.
pub fn catalogue() -> Vec<calmsynth_engine::kinds::Entry> {
    calmsynth_engine::kinds::catalogue()
}

/// The catalogue as a hello carries it, and every tag its kinds have, alphabetical, letter case
/// aside; made once, as each kind's details come from making one.
pub fn hello_catalogue() -> &'static (Vec<protocol::Kind>, Vec<protocol::Tag>) {
    static MADE: std::sync::OnceLock<(Vec<protocol::Kind>, Vec<protocol::Tag>)> = std::sync::OnceLock::new();
    MADE.get_or_init(|| {
        let kinds: Vec<_> = catalogue()
            .into_iter()
            .map(|entry| protocol::Kind {
                key: entry.key().into(),
                title: entry.title().into(),
                tags: entry.tags().iter().map(|&tag| tag.into()).collect(),
                description: entry.description(),
                details: entry.details(),
            })
            .collect();
        let mut names: Vec<&str> = kinds.iter().flat_map(|kind| kind.tags.iter().map(String::as_str)).collect();
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        let tags = names
            .into_iter()
            .map(|name| protocol::Tag {
                name: name.into(),
                description: calmsynth_engine::kinds::tag_description(name),
                top: calmsynth_engine::kinds::FUNCTIONS.contains(&name),
            })
            .collect();
        (kinds, tags)
    })
}

/// The default patch, what a new instance starts with where the player has set no init patch:
/// a wavetable oscillator playing its sine, following the keyboard, straight into the end of the
/// voice, with no envelope, so a note sounds while its key is held. A sine is what a sound is
/// most often begun from, and a wavetable is what is most often drawn on. The voice sum's
/// amplitude rests at a quarter, so that four notes together can never pass full scale, where
/// REAPER mutes a track. The note module is there as every patch has one.
pub fn default_patch() -> Document {
    bare(calmsynth_engine::kinds::entry("wavetable").expect("a kind of the list").make())
}

/// What the effect starts with (plugin/src/lib.rs): the host's main input straight into the output,
/// after the voice sum, which feeds the output too with nothing yet in it (Rory, 6 November 2026:
/// the input after the voices shows what goes on). What comes in goes out as it came, keys or none.
pub fn effect_patch() -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    patch.add(calmsynth_engine::modules::MidiNotes);
    patch.add(NoteSignals { seed_by_time: true, ..NoteSignals::default() });
    let input = calmsynth_engine::modules::HostInputSignals::default();
    let name = patch.first_free_name(input.short_name());
    let input = patch.add_named(Arc::new(input), name);
    let end_of_voice = patch.add(SummedVoices { amplitude: 0.25 });
    patch.connect(end_of_voice.port(0), output.port(0)).expect("the patch's own ports");
    patch.connect(input.port(0), output.port(0)).expect("the patch's own ports");
    patch
}

/// A saw that follows the keyboard, VA1, straight into the end of the voice: the barest patch
/// with every harmonic, which the tests and the fitter's own checks start from.
pub fn saw_patch() -> Document {
    bare(Arc::new(Oscillator::ratio(1.0).shaped(Shape::Saw)))
}

/// One oscillator into the voice sum, resting at a quarter, and on to the output.
fn bare(oscillator: Arc<dyn ModuleSpec>) -> Document {
    let mut patch = Document::new();
    let output = patch.output();
    // The keys as they come, for what works on notes before they become voices.
    patch.add(calmsynth_engine::modules::MidiNotes);
    // The notes' random values differ each time the instance is made, as a player expects.
    patch.add(NoteSignals { seed_by_time: true, ..NoteSignals::default() });
    let name = patch.first_free_name(oscillator.short_name());
    let oscillator = patch.add_named(oscillator, name);
    let end_of_voice = patch.add(SummedVoices { amplitude: 0.25 });
    patch.connect(oscillator.port(0), end_of_voice.port(SummedVoices::AUDIO)).expect("the patch's own ports");
    patch.connect(end_of_voice.port(0), output.port(0)).expect("the patch's own ports");
    patch
}

/// What is said where the init patch set cannot be read.
pub const INIT_UNREADABLE: &str = "Error while loading init patch; using default wavetable sine instead.";

/// The player's init patch as its file at `path` has it (`protocol::init_patch_path`): none where
/// none is set, and why where the one set cannot be read.
pub fn read_init_patch(path: Option<&std::path::Path>) -> Result<Option<calmsynth_patchfile::SavedPatch>, String> {
    let Some(path) = path else {
        return Ok(None);
    };
    match std::fs::read_to_string(path) {
        Ok(text) => calmsynth_patchfile::from_text(&text).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("could not read {}: {error}", path.display())),
    }
}

/// What a new instance starts with and initializing loads: the player's init patch, or the
/// default patch where none is set; and where the one set cannot be read, the default patch and
/// why not.
pub fn init_patch(
    path: Option<&std::path::Path>,
) -> (Document, Option<calmsynth_patchfile::SavedPatch>, Option<String>) {
    match read_init_patch(path).and_then(|saved| match saved {
        Some(saved) => calmsynth_patchfile::load(&saved).map(|document| Some((document, saved))),
        None => Ok(None),
    }) {
        Ok(Some((document, saved))) => (document, Some(saved), None),
        Ok(None) => (default_patch(), None, None),
        Err(error) => (default_patch(), None, Some(error)),
    }
}

/// The patch initialized from the init patch at `path`, as a patch file loaded is: credited and
/// with its macros where it is the player's, said of where it could not be read.
pub fn initialized(document: &mut Document, path: Option<&std::path::Path>) -> Edited {
    let (initial, saved, unreadable) = init_patch(path);
    *document = initial;
    Edited {
        about: Some(saved.as_ref().map(|saved| saved.about()).unwrap_or_default()),
        macros: saved.map(|saved| saved.macros()).unwrap_or_default(),
        said: unreadable.map(|_| vec![INIT_UNREADABLE.to_string()]).unwrap_or_default(),
        made: None,
    }
}

/// The patch as the protocol has it, with the instance's name, what it adds to the velocity of
/// the notes its host plays, and the count of its changes. It credits no author and describes
/// nothing: a caller that keeps them adds them.
pub fn patch_message(
    document: &Document,
    name: Option<&str>,
    velocity_add: i32,
    revision: u64,
) -> protocol::PatchMessage {
    message(document, name, velocity_add, revision, true)
}

/// The patch as [`patch_message`] has it, for finding modules and ports by name: without what
/// each module, port, and setting is, nor what is silenced, which a batch of thousands of edits
/// would otherwise work out again at every edit.
/// A module's settings as the patch message has them, without what each is.
pub fn settings_of(document: &Document, id: ModuleId) -> Vec<protocol::Setting> {
    let kind = document.module(id).map_or("", |spec| spec.name());
    document.settings(id).into_iter().map(|each| setting(kind, each, false)).collect()
}

pub fn patch_for_lookup(document: &Document, name: Option<&str>) -> protocol::Patch {
    message(document, name, 0, 0, false).patch
}

fn message(
    document: &Document,
    name: Option<&str>,
    velocity_add: i32,
    revision: u64,
    described: bool,
) -> protocol::PatchMessage {
    let about = |kind: &str, which: Part, part: &str| if described { about(kind, which, part) } else { String::new() };
    let silenced = if described { calmsynth_engine::silence::silenced(document).modules } else { Default::default() };
    let modules = document
        .modules()
        .map(|(id, spec)| {
            // What Randomize rolls of it outside a flow (docs/engine/randomize.md): a modulation its
            // minimum and maximum.
            let rolls = calmsynth_engine::rolling::module_rolls(spec);
            protocol::Module {
                pinned: document.pinned(id, &calmsynth_engine::PinPart::Module),
                governs: spec.governs().map(|governs| match governs {
                    calmsynth_engine::Governs::Time => "time".to_string(),
                    calmsynth_engine::Governs::Faster(_) => "oversampling".to_string(),
                    calmsynth_engine::Governs::Slower { .. } => "undersampling".to_string(),
                    calmsynth_engine::Governs::Compand { .. } => "companding".to_string(),
                    calmsynth_engine::Governs::Part { .. } | calmsynth_engine::Governs::Parts => "mid side".to_string(),
                    calmsynth_engine::Governs::Stack => "stacking".to_string(),
                }),
                chain: document.stack_chain(id),
                makes_sound: calmsynth_engine::minimixer::makes_sound(spec.name()),
                muted: document.muted(id),
                soloed: document.soloed(id),
                silenced: silenced.contains(&id),
                bypassed: document.bypassed(id),
                id: id.number(),
                name: document.name(id).unwrap_or_default().to_string(),
                kind: spec.name().to_string(),
                description: if described {
                    calmsynth_engine::kinds::description_of(spec.name()).to_string()
                } else {
                    String::new()
                },
                core: document.is_core(id),
                modulation: spec.is_modulation(),
                flow: document.flow(id).map(ModuleId::number),
                face: document.flow(id).and_then(|flow| flows::face(document, flow, id)).map(|mut face| {
                    if !described {
                        face.description.clear();
                    }
                    face
                }),
                // Within a flow for all voices, the flow says the voicing, and the module cannot.
                voicing_fixed: spec.voicing_is_fixed() || document.for_all_voices(id),
                settings: {
                    let unused = spec.unused_settings_resting(&document.rests_of(id));
                    document
                        .settings(id)
                        .into_iter()
                        .map(|each| {
                            let randomized = rolls && calmsynth_engine::rolling::setting_rolls(&each);
                            let pinned =
                                document.pinned(id, &calmsynth_engine::PinPart::Setting(each.name.to_string()));
                            let nudge = spec.setting_nudge(each.name).unwrap_or(0.0);
                            let unused = unused.contains(&each.name);
                            protocol::Setting {
                                randomized,
                                pinned,
                                unused,
                                nudge,
                                ..setting(spec.name(), each, described)
                            }
                        })
                        .collect()
                },
                voicing: match document.voicing(id).expect("the document's own module") {
                    _ if document.for_all_voices(id) => protocol::Voicing::Global,
                    Voicing::PerVoice => protocol::Voicing::PerVoice,
                    Voicing::Global => protocol::Voicing::Global,
                    Voicing::Follow => protocol::Voicing::Follow,
                    Voicing::PerInputNote => protocol::Voicing::PerInputNote,
                },
                inputs: spec
                    .inputs()
                    .into_iter()
                    .enumerate()
                    .map(|(port, input)| protocol::Input {
                        name: input.name.to_string(),
                        stereo: input.signal == Signal::Stereo,
                        audio: input.audio,
                        rest: document.rest_set(id.port(port)).unwrap_or(input.rest),
                        unit: input.unit.into(),
                        used: input.used,
                        nudge: input.nudge(),
                        usually: combines(input.usually),
                        description: if input.about.is_empty() {
                            about(spec.name(), Part::Input, input.name)
                        } else {
                            input.about.to_string()
                        },
                        category: input.category.to_string(),
                        across: input.across.to_string(),
                        randomized: (rolls && input.rolls()) || (spec.is_modulation() && !input.audio && port > 0),
                        pinned: document.pinned(id, &calmsynth_engine::PinPart::Input(input.name.to_string())),
                        options: input.options.iter().map(|option| (*option).to_string()).collect(),
                        label: input.label.to_string(),
                        follows: input.follows.to_string(),
                        partials: input.signal == Signal::Partials,
                        takes: calmsynth_engine::kinds::giving(input.signal).unwrap_or_default().to_string(),
                    })
                    .collect(),
                outputs: spec
                    .outputs()
                    .into_iter()
                    .enumerate()
                    .map(|(port, output)| {
                        let (lowest, highest) =
                            document.output_range(id.port(port)).unwrap_or((output.lowest, output.highest));
                        protocol::Output {
                            name: output.name.to_string(),
                            stereo: output.signal == Signal::Stereo,
                            audio: output.audio,
                            lowest,
                            highest,
                            description: about(spec.name(), Part::Output, output.name),
                            category: output.category.to_string(),
                            partials: output.signal == Signal::Partials,
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    let connections = document
        .connections()
        .map(|(id, connection)| protocol::Connection {
            id: id.number(),
            from: end(connection.from),
            to: end(connection.to),
            side: match connection.side {
                Side::Both => protocol::Side::Both,
                Side::Left => protocol::Side::Left,
                Side::Right => protocol::Side::Right,
            },
            delayed: connection.delayed,
            combines: combines(connection.combines),
        })
        .collect();
    protocol::PatchMessage {
        revision,
        patch: protocol::Patch {
            name: name.map(str::to_string),
            author: None,
            author_tag: None,
            description: None,
            velocity_add,
            modules,
            connections,
            governings: document
                .governings()
                .map(|(id, governing)| protocol::Governing {
                    id: id.number(),
                    from: governing.from.number(),
                    to: governing.to.number(),
                    delayed: governing.delayed,
                })
                .collect(),
        },
        unsaved: false,
    }
}

fn combines(combines: Combines) -> protocol::Combines {
    match combines {
        Combines::Adds => protocol::Combines::Adds,
        Combines::Multiplies => protocol::Combines::Multiplies,
    }
}

fn end(end: End) -> protocol::End {
    protocol::End { module: end.module.number(), port: end.port as u32 }
}

fn engine_end(end: protocol::End) -> End {
    ModuleId::from_number(end.module).port(end.port as usize)
}

fn engine_side(side: protocol::Side) -> Side {
    match side {
        protocol::Side::Both => Side::Both,
        protocol::Side::Left => Side::Left,
        protocol::Side::Right => Side::Right,
    }
}

/// A file's name, without its folders, as a sample is known by.
fn file_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .map_or_else(|| "sample".to_string(), |name| name.to_string_lossy().into_owned())
}

/// What one part of a module of the kind `kind` is, or nothing where it is not yet written.
fn about(kind: &str, which: Part, part: &str) -> String {
    calmsynth_engine::about::part(kind, which, part).unwrap_or_default().to_string()
}

fn setting(kind: &str, setting: calmsynth_engine::settings::Setting, described: bool) -> protocol::Setting {
    protocol::Setting {
        name: setting.name.to_string(),
        description: if described { about(kind, Part::Setting, setting.name) } else { String::new() },
        category: setting.category.to_string(),
        randomized: false,
        pinned: false,
        unused: false,
        nudge: 0.0,
        value: match setting.value {
            SettingValue::Number { value, unit } => protocol::SettingValue::Number { value, unit: unit.to_string() },
            SettingValue::Whole { value, least, most } => protocol::SettingValue::Whole { value, least, most },
            SettingValue::Choice { chosen, options } => protocol::SettingValue::Choice {
                chosen: chosen as u32,
                options: options.iter().map(|option| option.to_string()).collect(),
            },
            SettingValue::Switch(on) => protocol::SettingValue::Switch { on },
            SettingValue::Table { name } => protocol::SettingValue::Table { name },
            SettingValue::Key { value } => protocol::SettingValue::Key { value },
            SettingValue::Formula { text, about } => protocol::SettingValue::Formula {
                text,
                about: match about {
                    FormulaAbout::Curve => protocol::FormulaAbout::Curve,
                    FormulaAbout::ModeRatio => protocol::FormulaAbout::ModeRatio,
                    FormulaAbout::ModeLevel => protocol::FormulaAbout::ModeLevel,
                    FormulaAbout::Function => protocol::FormulaAbout::Function,
                    FormulaAbout::Copies => protocol::FormulaAbout::Copies,
                },
            },
            SettingValue::Text { text } => protocol::SettingValue::Text { text },
            SettingValue::Code { text, problem, conversions } => {
                protocol::SettingValue::Code { text, problem, conversions }
            }
            SettingValue::Sample { name, missing, changed, absolute, relative } => {
                protocol::SettingValue::Sample { name, missing, changed, absolute, relative }
            }
        },
    }
}

/// Where a protocol's place is, as a gesture has it.
fn insert_at(place: protocol::Place) -> Insert {
    let module = ModuleId::from_number;
    match place {
        protocol::Place::Between { connection } => Insert::Between(ConnectionId::from_number(connection)),
        protocol::Place::Before { module: id, port } => Insert::Before(module(id).port(port as usize)),
        protocol::Place::Leaving { module: id, port } => Insert::Leaving(module(id).port(port as usize)),
        protocol::Place::Beside { module: id } => Insert::Beside(module(id)),
        // Only an insert of a kind goes by a meta connection; anything else is free.
        protocol::Place::Free | protocol::Place::Meta { .. } => Insert::Free,
    }
}

/// A patch read from a file, for choosing modules of it: its samples found where their paths
/// say, or missing.
pub fn read_patch(path: &str) -> Result<Document, String> {
    calmsynth_patchfile::load(&read_saved(path)?)
}

/// A patch read from a file to be played and not kept, for a preview, with each macro's number
/// from 1 and where the file has it, from 0 to 1 as a host would.
pub fn read_patch_to_play(path: &str) -> Result<(Document, Vec<(usize, f32)>), String> {
    let saved = read_saved(path)?;
    Ok((calmsynth_patchfile::load(&saved)?, saved.macros()))
}

/// Fills a polyphonic sequencer with a MIDI file's notes (clip.rs), and says what it took.
fn import_midi_clip(document: &mut Document, id: ModuleId, path: &str) -> Result<String, String> {
    if document.module(id).map(|spec| spec.name()) != Some("polyphonic sequencer") {
        return Err("only a polyphonic sequencer takes a MIDI clip".into());
    }
    let bytes = std::fs::read(path).map_err(|error| format!("could not read {path}: {error}"))?;
    let (mut made, said) = clip::sequencer_from_midi(&bytes)?;
    // Its timing is kept.
    made.with_host = document.module(id).is_some_and(|spec| {
        spec.settings().iter().any(|setting| {
            setting.name == "timing"
                && matches!(setting.value, calmsynth_engine::settings::SettingValue::Choice { chosen: 1, .. })
        })
    });
    document.replace(id, std::sync::Arc::new(made)).map_err(|error| error.to_string())?;
    Ok(said)
}

/// What an edit did: the module an insert made, and what is to be said of it; and of a patch
/// loaded, who made it, what it is, and where its macros were, as its file says, which the caller keeps
/// beside the patch, the macros numbered from 1 and from 0 to 1 as the host has them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edited {
    pub made: Option<ModuleId>,
    pub said: Vec<String>,
    pub about: Option<calmsynth_patchfile::About>,
    pub macros: Vec<(usize, f32)>,
}

/// As [`edit_with`], with what is to be said of the edit: of an insert from a patch, what was
/// renamed and what was lost.
pub fn edit_saying(
    document: &mut Document,
    command: protocol::Command,
    surroundings: &Surroundings,
) -> Result<Edited, String> {
    let edited = edit_saying_waiting(document, command, surroundings)?;
    compile_waiting(document)?;
    Ok(edited)
}

fn edit_saying_waiting(
    document: &mut Document,
    command: protocol::Command,
    surroundings: &Surroundings,
) -> Result<Edited, String> {
    use protocol::Command;
    match command {
        command @ (Command::InsertFrom { .. } | Command::ReplaceFrom { .. }) => {
            let grafted = insert_from(document, command)?;
            Ok(Edited { made: grafted.made.first().copied(), said: grafted.said, about: None, macros: Vec::new() })
        }
        Command::LoadCode { module, path, library } => {
            let text = std::fs::read_to_string(&path).map_err(|error| format!("could not read the file: {error}"))?;
            let mut trial = document.clone();
            let said = load_code(&mut trial, ModuleId::from_number(module), &text, &library)?;
            *document = trial;
            Ok(Edited { said: said.into_iter().collect(), ..Edited::default() })
        }
        Command::Paste { path, place, remove } => {
            let mut trial = document.clone();
            let pasted = clipboard::paste(&mut trial, &read_saved(&path)?, insert_at(place))?;
            if let Some(cut) = remove {
                gestures::remove_module(&mut trial, ModuleId::from_number(cut)).map_err(|e| e.to_string())?;
            }
            *document = trial;
            Ok(Edited { made: pasted.made.first().copied(), said: pasted.said, ..Edited::default() })
        }
        Command::LoadPatch { path } => {
            let saved = read_saved(&path)?;
            *document = calmsynth_patchfile::load(&saved)?;
            Ok(Edited { about: Some(saved.about()), macros: saved.macros(), ..Edited::default() })
        }
        Command::InsertFlow { path, replace: Some(module), .. } => {
            let mut trial = document.clone();
            let grafted = flows::replace_with_flow(&mut trial, &path, ModuleId::from_number(module))?;
            *document = trial;
            Ok(Edited { made: grafted.made.first().copied(), said: grafted.said, ..Edited::default() })
        }
        Command::InsertFlow { path, flow, place, .. } => {
            let mut trial = document.clone();
            // A flow named is where it goes; otherwise the flow its place is in.
            let into = flow.map(|flow| Some(ModuleId::from_number(flow)));
            let place = place.map_or(Insert::Free, insert_at);
            let grafted = flows::insert_flow_at(&mut trial, &path, into, place)?;
            *document = trial;
            Ok(Edited { made: grafted.made.first().copied(), said: grafted.said, ..Edited::default() })
        }
        Command::ImportMidiClip { module, path } => Ok(Edited {
            said: vec![import_midi_clip(document, ModuleId::from_number(module), &path)?],
            ..Edited::default()
        }),
        Command::UpdateFlow { module } => {
            Ok(Edited { said: flows::update_flow(document, ModuleId::from_number(module))?, ..Edited::default() })
        }
        command => Ok(Edited {
            made: edit_waiting(document, command, surroundings)?,
            said: Vec::new(),
            about: None,
            macros: Vec::new(),
        }),
    }
}

/// A patch file, read.
fn read_saved(path: &str) -> Result<calmsynth_patchfile::SavedPatch, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("could not read the file: {error}"))?;
    calmsynth_patchfile::from_text(&text)
}

/// An insert from a patch in a file, its modules found by their names there.
fn insert_from(document: &mut Document, command: protocol::Command) -> Result<Grafted, String> {
    let (path, modules, how) = match command {
        protocol::Command::InsertFrom { path, modules, place } => (path, modules, Graft::Insert(insert_at(place))),
        protocol::Command::ReplaceFrom { path, modules, module } => {
            (path, modules, Graft::Replace(ModuleId::from_number(module)))
        }
        _ => unreachable!("only an insert from a patch"),
    };
    let from = read_patch(&path)?;
    let chosen = modules
        .iter()
        .map(|name| {
            from.modules()
                .find(|&(id, _)| from.name(id) == Some(name.as_str()))
                .map(|(id, _)| id)
                .ok_or_else(|| format!("that patch has no module called {name}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    graft(document, &from, &chosen, how)
}

/// The audio a `SupplySample` request carries: 32-bit floats, least byte first, as base64, each
/// channel whole and in turn.
fn supplied(
    data: &str,
    rate: f64,
    channels: u32,
    root: Option<u8>,
    looped: Option<(u64, u64)>,
) -> Result<SampleAudio, String> {
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| "the sample's audio is not base64".to_string())?;
    let floats: Vec<f32> = bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    let count = channels as usize;
    if count == 0 || floats.is_empty() || floats.len() % count != 0 || !(rate > 0.0) {
        return Err("the sample's audio is not whole".into());
    }
    let frames = floats.len() / count;
    Ok(SampleAudio::new(
        floats.chunks_exact(frames).map(<[f32]>::to_vec).collect(),
        rate,
        root,
        looped.map(|(start, end)| (start as usize, end as usize)),
    ))
}

/// Takes a sample supplied for a module that is playing one already, and is not newly chosen,
/// with no new plan (Rory, 11 December 2026: "otherwise it's going to make all the notes stop
/// whenever there is an edit"): the document has the module with the new audio, its generation
/// what it was, so nothing builds it anew, and what comes back is the sample prepared, for the
/// engine that is playing the patch to be given (`Engine::set_sample`). None for any other
/// request, and for a sample that is to be taken as a setting changed is, by [`edit`]: one
/// newly chosen, or the first a module has.
pub fn supply_while_playing(
    document: &mut Document,
    command: &calmsynth_protocol::Command,
) -> Option<Result<Arc<calmsynth_dsp::sample::Prepared>, String>> {
    let calmsynth_protocol::Command::SupplySample {
        module: id,
        name,
        absolute,
        relative,
        fresh: false,
        rate,
        channels,
        data,
        root,
        looped,
    } = command
    else {
        return None;
    };
    let id = ModuleId::from_number(*id);
    let spec = document.spec(id)?;
    let reference =
        SampleReference { name: name.clone(), absolute: absolute.clone(), relative: relative.clone(), hash: None };
    let audio = match supplied(data, *rate, *channels, *root, *looped) {
        Ok(audio) => audio,
        Err(why) => return Some(Err(why)),
    };
    let change = SampleChange { audio: Some(Arc::new(audio)), reference, fresh: false };
    let (spec, prepared) = spec.with_sample_playing(&change)?;
    Some(document.replace_playing(id, spec).map(|()| prepared).map_err(|error| error.to_string()))
}

/// Makes the change a command asks for, or says in words why not; an insert says which module
/// it made. Where the command plays the patch, it is played as a patch in a file is: at 48 kHz,
/// with every macro at 0.
pub fn edit(document: &mut Document, command: protocol::Command) -> Result<Option<ModuleId>, String> {
    edit_with(document, command, &Surroundings::default())
}

/// As [`edit`], with where the patch is played for a command that plays it.
pub fn edit_with(
    document: &mut Document,
    command: protocol::Command,
    surroundings: &Surroundings,
) -> Result<Option<ModuleId>, String> {
    let made = edit_waiting(document, command, surroundings)?;
    compile_waiting(document)?;
    Ok(made)
}

/// The edit, any code module it adds left to be compiled.
fn edit_waiting(
    document: &mut Document,
    command: protocol::Command,
    surroundings: &Surroundings,
) -> Result<Option<ModuleId>, String> {
    use protocol::Command;
    let words = |error: calmsynth_engine::EditError| error.to_string();
    let module = ModuleId::from_number;
    let done = |result: Result<(), calmsynth_engine::EditError>| result.map(|()| None).map_err(words);
    match command {
        Command::Connect { from, to, side } => {
            done(gestures::connect_side(document, engine_end(from), engine_end(to), engine_side(side)))
        }
        Command::Modulate { from, to, side, minimum, maximum } => done(
            document.modulate_side(engine_end(from), engine_end(to), engine_side(side), minimum, maximum).map(drop),
        ),
        Command::Govern { from, to } => done(document.govern(module(from), module(to)).map(drop)),
        Command::RemoveConnection { connection }
            if document.governing(ConnectionId::from_number(connection)).is_some() =>
        {
            done(document.ungovern(ConnectionId::from_number(connection)))
        }
        Command::RemoveConnection { connection } => {
            done(gestures::remove_connection(document, ConnectionId::from_number(connection)))
        }
        Command::RemoveModule { module: id } => done(gestures::remove_module(document, module(id))),
        Command::SwapModules { a, b } => done(gestures::swap_modules(document, module(a), module(b))),
        Command::MoveModule { module: id, place } => {
            done(gestures::move_module(document, module(id), insert_at(place)))
        }
        Command::MoveConnection { connection, from, to, side } => {
            let end = match (from, to) {
                (Some(from), None) => gestures::NewEnd::From(engine_end(from)),
                (None, Some(to)) => gestures::NewEnd::To(engine_end(to), engine_side(side)),
                _ => return Err("a connection is moved by one end, its from or its to".into()),
            };
            done(gestures::move_connection(document, ConnectionId::from_number(connection), end))
        }
        Command::SwapConnections { a, b } => {
            done(gestures::swap_connections(document, ConnectionId::from_number(a), ConnectionId::from_number(b)))
        }
        Command::SaveFlow { module: id, path } => flows::save_flow(document, module(id), &path).map(|()| None),
        command @ (Command::InsertFlow { .. } | Command::UpdateFlow { .. }) => {
            edit_saying(document, command, surroundings).map(|edited| edited.made)
        }
        Command::MakeFlow { modules } => {
            let modules: Vec<ModuleId> = modules.into_iter().map(module).collect();
            let mut trial = document.clone();
            let made = flows::make_flow(&mut trial, &modules)?;
            *document = trial;
            Ok(Some(made))
        }
        command @ (Command::Randomize { .. } | Command::RandomizePatch { .. }) => {
            let changes = randomize::requested(document, &command, surroundings).expect("a roll is asked for")?;
            let mut trial = document.clone();
            randomize::apply(&mut trial, &changes)?;
            *document = trial;
            Ok(None)
        }
        Command::UndoRandomize => Err("only an instance remembers its last randomize".into()),
        Command::SetPinned { module: id, part, pinned } => {
            let id = module(id);
            let part = match part {
                None => calmsynth_engine::PinPart::Module,
                Some(name) if document.module(id).is_some_and(|spec| spec.inputs().iter().any(|i| i.name == name)) => {
                    calmsynth_engine::PinPart::Input(name)
                }
                Some(name) => calmsynth_engine::PinPart::Setting(name),
            };
            document.set_pinned(id, part, pinned).map(|()| None).map_err(|e| e.to_string())
        }
        Command::SetControls { values } => {
            let values: Vec<(ModuleId, f32)> = values.iter().map(|v| (module(v.module), v.value)).collect();
            let mut trial = document.clone();
            flows::set_controls(&mut trial, &values)?;
            *document = trial;
            Ok(None)
        }
        Command::DissolveFlow { module: id } => {
            let mut trial = document.clone();
            flows::dissolve_flow(&mut trial, module(id))?;
            *document = trial;
            Ok(None)
        }
        // By a meta connection: a metamodule made applies to the module, and any other module
        // made is applied to by it, where it is a metamodule. In the module's flow.
        Command::Insert { place: protocol::Place::Meta { module: with }, module_kind, .. } => {
            let entry = calmsynth_engine::kinds::entry(&module_kind)
                .ok_or_else(|| format!("there is no kind of module called {module_kind}"))?;
            let with = module(with);
            let mut trial = document.clone();
            let spec = entry.make();
            let governs = spec.governs().is_some();
            let name = trial.first_free_name(spec.short_name());
            let made = trial.add_named(spec, name);
            trial.set_flow(made, document.flow(with)).map_err(words)?;
            let (from, to) = if governs { (made, with) } else { (with, made) };
            trial.govern(from, to).map_err(words)?;
            *document = trial;
            Ok(Some(made))
        }
        Command::Insert { place, module_kind, flow } => {
            let entry = calmsynth_engine::kinds::entry(&module_kind)
                .ok_or_else(|| format!("there is no kind of module called {module_kind}"))?;
            let (title, make) = (entry.title(), || entry.make());
            // Between, the sound goes through it, so it must have an input for sound; before an
            // input it needs none, modulating a parameter and joining what an input for sound
            // hears.
            let through = matches!(place, protocol::Place::Between { .. });
            let made = make();
            let made = made.threaded().unwrap_or(made);
            if through && !made.inputs().iter().any(|input| input.audio && input.used) {
                // Titles are names now, not phrases ("basic waves"), so it is not "the" one.
                let mut title = title.to_string();
                if let Some(first) = title.get(..1) {
                    title.replace_range(..1, &first.to_uppercase());
                }
                return Err(format!("{title} has no sound input; insert it before an input, beside, or free instead."));
            }
            if let Some(flow) = flow
                && !document.is_flow(module(flow))
            {
                return Err("that module is not a flow".into());
            }
            let made = gestures::insert(document, insert_at(place), make()).map_err(words)?;
            if let Some(flow) = flow {
                document.set_flow(made, Some(module(flow))).map_err(words)?;
            }
            Ok(Some(made))
        }
        Command::SplitPoint { module: id, point, across } => {
            let point = point_named(point)?;
            let change = if across { Reshape::SplitAcross(point) } else { Reshape::Split(point) };
            done(gestures::reshape(document, module(id), change))
        }
        Command::RemovePoint { module: id, point, across } => {
            let point = point_named(point)?;
            let change = if across { Reshape::RemoveAcross(point) } else { Reshape::Remove(point) };
            done(gestures::reshape(document, module(id), change))
        }
        Command::Rename { module: id, name } => done(document.rename(module(id), &name)),
        Command::SetMuted { module: id, muted } => done(document.set_muted(module(id), muted)),
        Command::SetSoloed { module: id, soloed } => done(document.set_soloed(module(id), soloed)),
        Command::SetBypassed { module: id, bypassed } => done(document.set_bypassed(module(id), bypassed)),
        Command::ClearBypasses => {
            document.clear_bypasses();
            Ok(None)
        }
        Command::ClearMutes => {
            document.clear_mutes();
            Ok(None)
        }
        Command::ClearSolos => {
            document.clear_solos();
            Ok(None)
        }
        Command::Replace { module: id, module_kind } => {
            let entry = calmsynth_engine::kinds::entry(&module_kind)
                .ok_or_else(|| format!("there is no kind of module called {module_kind}"))?;
            gestures::replace(document, module(id), entry.make()).map(Some).map_err(words)
        }
        Command::Duplicate { module: id } => gestures::duplicate(document, module(id)).map(Some).map_err(words),
        Command::RenameInstance { .. } => Err("the instance is named elsewhere".into()),
        Command::SetAuthor { .. } => Err("the author is kept elsewhere".into()),
        Command::SetDescription { .. } => Err("the description is kept elsewhere".into()),
        Command::SetVelocityAdd { .. } => {
            Err("the velocity is added by the plugin, to the notes its host plays".into())
        }
        Command::SetMacro { .. } => Err("a macro is the host's, set through the plugin".into()),
        Command::SetFolders { .. } => Err("the folders are the plugin's to take, not the patch's".into()),
        Command::SetSafety { .. } => Err("the safety is the plugin's, not the patch's".into()),
        Command::SetRest { module: id, port, value } => done(document.set_rest(module(id).port(port as usize), value)),
        Command::SetSetting { module: id, setting, value } => {
            let change = match value {
                protocol::SettingChange::Number { value } => SettingChange::Number(value),
                protocol::SettingChange::Whole { value } => SettingChange::Whole(value),
                protocol::SettingChange::Choice { chosen } => SettingChange::Choice(chosen as usize),
                protocol::SettingChange::Switch { on } => SettingChange::Switch(on),
                protocol::SettingChange::Text { text } => SettingChange::Text(text),
                // A formula is worked out here, into the table the engine plays, and refused
                // in its own words where it cannot be. What it is a formula of is the setting's
                // to say; a setting the module does not offer is a curve's, and refused below.
                protocol::SettingChange::Formula { text } => {
                    let about = document
                        .module(module(id))
                        .and_then(|spec| spec.settings().into_iter().find(|s| s.name == setting))
                        .and_then(|setting| match setting.value {
                            SettingValue::Formula { about, .. } => Some(about),
                            _ => None,
                        })
                        .unwrap_or(FormulaAbout::Curve);
                    let table = formula_table(&text, about).map_err(|error| error.to_string())?;
                    calmsynth_patchfile::formula_change(&text, about, table)
                }
                // Code is compiled here with the module's variables, and refused in its own
                // words where it does not compile.
                // With the library files it was sent, merged into the module's own first.
                protocol::SettingChange::Code { text, library } => {
                    let mut source = document
                        .module(module(id))
                        .and_then(|spec| spec.code_source())
                        .ok_or_else(|| words(calmsynth_engine::EditError::WrongKindOfValue))?;
                    let other = if setting == "spectrum" { source.text.clone() } else { source.spectrum.clone() };
                    let merged = merged_library(&source.library, &library, &text, &other);
                    let changes_library = merged != source.library;
                    source.library = merged;
                    let compiled = if setting == "spectrum" {
                        calmsynth_patchfile::compile_code(&source, None, Some(&text))?
                    } else {
                        calmsynth_patchfile::compile_code(&source, Some(&text), None)?
                    };
                    if changes_library {
                        change_setting(
                            document,
                            module(id),
                            calmsynth_engine::modules::CodeModule::LIBRARY,
                            &SettingChange::Text(calmsynth_engine::modules::library_text(&source.library)),
                        )?;
                    }
                    SettingChange::Code { text, compiled: Some(Ok(compiled)) }
                }
            };
            change_setting(document, module(id), &setting, &change)
        }
        Command::LoadWavetable { module: id, path } => {
            let bytes = std::fs::read(&path).map_err(|error| format!("could not read the file: {error}"))?;
            let table = Wavetable::from_file_bytes(&bytes, None).map_err(|error| error.to_string())?;
            let name = std::path::Path::new(&path)
                .file_stem()
                .map_or_else(|| "wavetable".to_string(), |stem| stem.to_string_lossy().into_owned());
            change_setting(document, module(id), "table", &SettingChange::Table(Arc::new(table), name))
        }
        Command::LoadTableInto { module: id, setting, path } => {
            let bytes = std::fs::read(&path).map_err(|error| format!("could not read the file: {error}"))?;
            let table = Wavetable::from_file_bytes(&bytes, None).map_err(|error| error.to_string())?;
            let name = std::path::Path::new(&path)
                .file_stem()
                .map_or_else(|| "wavetable".to_string(), |stem| stem.to_string_lossy().into_owned());
            change_setting(document, module(id), &setting, &SettingChange::Table(Arc::new(table), name))
        }
        Command::EditTable { module: id, edit } => {
            tables::edit(document, module(id), &edit, surroundings).map(|()| None)
        }
        Command::ReadTable { .. } => Err("a table is read, not changed".into()),
        Command::SaveTable { .. } => Err("a table is saved elsewhere".into()),
        Command::SaveCode { .. } => Err("code is saved elsewhere".into()),
        Command::CopyModule { module: id, path } => clipboard::copy_module(document, module(id), &path).map(|()| None),
        command @ Command::Paste { .. } => edit_saying(document, command, surroundings).map(|edited| edited.made),
        // Loaded where what it says is not wanted; edit_saying says it.
        Command::LoadCode { module: id, path, library } => {
            let text = std::fs::read_to_string(&path).map_err(|error| format!("could not read the file: {error}"))?;
            let mut trial = document.clone();
            load_code(&mut trial, module(id), &text, &library)?;
            *document = trial;
            Ok(None)
        }
        Command::LoadSample { module: id, path } => {
            let bytes = std::fs::read(&path).map_err(|error| format!("could not read the file: {error}"))?;
            let wav = calmsynth_dsp::files::read_wav_sample(&bytes).map_err(|error| error.to_string())?;
            let audio = SampleAudio::new(wav.channels, wav.rate, wav.root, wav.looped);
            let reference =
                SampleReference { name: file_name(&path), absolute: Some(path), relative: None, hash: None };
            change_setting(
                document,
                module(id),
                "sample",
                &SettingChange::Sample(SampleChange { audio: Some(Arc::new(audio)), reference, fresh: true }),
            )
        }
        Command::SupplySample { module: id, name, absolute, relative, fresh, rate, channels, data, root, looped } => {
            let audio = supplied(&data, rate, channels, root, looped)?;
            let reference = SampleReference { name, absolute, relative, hash: None };
            change_setting(
                document,
                module(id),
                "sample",
                &SettingChange::Sample(SampleChange { audio: Some(Arc::new(audio)), reference, fresh }),
            )
        }
        Command::LoadPatch { path } => {
            *document = calmsynth_patchfile::load(&read_saved(&path)?)?;
            Ok(None)
        }
        Command::Initialize | Command::SetInitPatch | Command::ResetInitPatch => {
            Err("the init patch is an instance's".into())
        }
        Command::ReadPatch { .. } => Err("a patch is read elsewhere".into()),
        Command::ImportSerum { .. } => Err("a Serum preset is imported elsewhere".into()),
        Command::ImportDx7 { .. } => Err("DX7 sysex is imported elsewhere".into()),
        Command::ImportMidiClip { module: id, path } => import_midi_clip(document, module(id), &path).map(|_| None),
        Command::AfterImport { module: id, path, slicing, hertz, line_up, play_through } => {
            tables::after_import(document, module(id), &path, slicing, hertz, line_up, play_through).map(|()| None)
        }
        command @ (Command::InsertFrom { .. } | Command::ReplaceFrom { .. }) => {
            Ok(insert_from(document, command)?.made.first().copied())
        }
        Command::SavePatch { .. } => Err("the patch is saved elsewhere".into()),
        Command::Render { .. } => Err("the patch is rendered elsewhere".into()),
        Command::Preview { .. }
        | Command::PreviewSample { .. }
        | Command::SetPreviewGain { .. }
        | Command::StopPreview => Err("a file is previewed on an instance, not a patch".into()),
        Command::HoldPatch | Command::ReleasePatch { .. } => {
            Err("a patch is held on an instance, not a patch file".into())
        }
        Command::Play { .. } | Command::StopNotes => Err("keys are played on an instance, not a patch".into()),
        Command::SetCombines { connection, combines } => done(document.set_combines(
            ConnectionId::from_number(connection),
            match combines {
                protocol::Combines::Adds => Combines::Adds,
                protocol::Combines::Multiplies => Combines::Multiplies,
            },
        )),
        Command::SetDelayed { connection, delayed } => {
            done(document.set_delayed(ConnectionId::from_number(connection), delayed))
        }
        // Within a flow for all voices, the flow says the voicing; the module keeps its own for
        // when the flow is no longer for all voices, but it is not changed meanwhile.
        Command::SetVoicing { module: id, .. } if document.for_all_voices(module(id)) => {
            done(Err(calmsynth_engine::EditError::VoicingByFlow))
        }
        Command::SetVoicing { module: id, voicing } => done(document.set_voicing(
            module(id),
            match voicing {
                protocol::Voicing::PerVoice => Voicing::PerVoice,
                protocol::Voicing::Global => Voicing::Global,
                protocol::Voicing::Follow => Voicing::Follow,
                protocol::Voicing::PerInputNote => Voicing::PerInputNote,
            },
        )),
    }
}

/// A point's place, from 0, from its number as its ports name it, from 1.
fn point_named(point: u32) -> Result<usize, String> {
    (point as usize).checked_sub(1).ok_or_else(|| calmsynth_engine::EditError::NoSuchPoint.to_string())
}

pub(crate) fn change_setting(
    document: &mut Document,
    module: ModuleId,
    name: &str,
    change: &SettingChange,
) -> Result<Option<ModuleId>, String> {
    let words = |error: calmsynth_engine::EditError| error.to_string();
    // The patch's own setting, beside the spec's: it rebuilds nothing.
    if name == calmsynth_engine::TEMPO_SYNC {
        let SettingChange::Switch(on) = change else {
            return Err(words(calmsynth_engine::EditError::WrongKindOfValue));
        };
        return document.set_tempo_synced(module, *on).map(|()| None).map_err(words);
    }
    if name == calmsynth_engine::AUTOSTACK {
        let SettingChange::Whole(count) = change else {
            return Err(words(calmsynth_engine::EditError::WrongKindOfValue));
        };
        let count = usize::try_from(*count).map_err(|_| words(calmsynth_engine::EditError::OutOfRange))?;
        return document.set_stacked(module, count).map(|()| None).map_err(words);
    }
    // A setting that moves the module's inputs, as a superfilter's count of snapshots does,
    // carries their rests and connections with them.
    if gestures::change_setting_moving(document, module, name, change).map_err(words)? {
        recompile(document, module)?;
        return Ok(None);
    }
    let spec = document.module(module).ok_or_else(|| words(calmsynth_engine::EditError::NoSuchModule))?;
    let changed = spec.with_setting(name, change).map_err(words)?;
    let forgotten = spec.forgets_rests(name, change);
    let owns_voices = changed.owns_voices();
    gestures::change_spec(document, module, changed).map_err(words)?;
    for port in forgotten {
        document.forget_rest(module.port(port));
    }
    // A flow given voices of its own is a group (docs/ideas.md, section 2.6), whose notes become
    // voices as a note within it says: one is made where it has none.
    if owns_voices && document.group_note(Some(module)).is_none() {
        let note = document.add(calmsynth_engine::modules::NoteSignals::default());
        document.set_flow(note, Some(module)).map_err(words)?;
    }
    // A flow's wavetable control puts what it chooses into its oscillator.
    flows::apply_wavetable_choice(document, module)?;
    recompile(document, module)?;
    Ok(None)
}

/// Compiles a code module's code as its variables now stand, where a change left it to be,
/// keeping why where it does not compile; nothing for any other module.
fn recompile(document: &mut Document, module: ModuleId) -> Result<(), String> {
    let Some(spec) = document.spec(module) else {
        return Ok(());
    };
    if spec.code_source().is_none_or(|source| source.compiled) {
        return Ok(());
    }
    let compiled = calmsynth_patchfile::compiled(spec);
    document.replace(module, compiled).map_err(|error| error.to_string())
}

/// Compiles every code module an edit left to be compiled: one added, as a new one is made
/// with its code not yet compiled, the engine knowing no languages.
fn compile_waiting(document: &mut Document) -> Result<(), String> {
    let waiting: Vec<ModuleId> = document
        .modules()
        .filter(|(_, spec)| spec.code_source().is_some_and(|source| !source.compiled))
        .map(|(id, _)| id)
        .collect();
    for module in waiting {
        recompile(document, module)?;
    }
    Ok(())
}

/// A code module's library once code is sent with `sent`: each file sent, over the module's of
/// that name, and the module's others; of them, those `text` or `other`, the module's other
/// code, uses, and those they use in turn, in the order first named.
pub fn merged_library(
    held: &[(String, String)],
    sent: &[protocol::CodeFile],
    text: &str,
    other: &str,
) -> Vec<(String, String)> {
    let mut all: Vec<(String, String)> =
        sent.iter().map(|file| (file.name.to_lowercase(), file.text.clone())).collect();
    for (name, held) in held {
        if !all.iter().any(|(n, _)| n == &name.to_lowercase()) {
            all.push((name.to_lowercase(), held.clone()));
        }
    }
    let used = |code: &str| {
        // Every name found, though one be missing: the compile says so.
        let mut found = Vec::new();
        let mut library = all.clone();
        loop {
            match calmsynth_wavetables::code::used_files(code, &library) {
                Ok(names) => {
                    found.extend(names);
                    break;
                }
                Err((_, missing, _)) => library.push((missing, String::new())),
            }
        }
        found
    };
    let mut wanted = used(text);
    wanted.extend(used(other));
    all.into_iter().filter(|(name, _)| wanted.contains(name)).collect()
}

/// Writes a code module to a .ccm file, where each of its inputs rests as the patch has it.
pub fn save_code(document: &Document, module: ModuleId, path: &str) -> Result<(), String> {
    let text = code_file(document, module)?;
    std::fs::write(path, text).map_err(|error| format!("could not write the file: {error}"))
}

/// A code module as a .ccm file says it.
pub fn code_file(document: &Document, module: ModuleId) -> Result<String, String> {
    let spec = document.module(module).ok_or("there is no such module")?;
    let inputs = spec.inputs();
    calmsynth_patchfile::ccm::write(&*spec, |name| {
        let port = inputs.iter().position(|input| input.name == name)?;
        document.rest(module.port(port))
    })
}

/// A .ccm file's code module put in `module`'s place: its connections and rests following the
/// variables by their names, a rest the file says over the one the patch had, and the library
/// files sent over the module's own. What it says: where its code does not compile, why, and
/// each connection that found no port of its name.
pub fn load_code(
    document: &mut Document,
    module: ModuleId,
    text: &str,
    library: &[protocol::CodeFile],
) -> Result<Option<String>, String> {
    let old = document.module(module).ok_or("there is no such module")?;
    let held = old.code_source().ok_or("only a code module loads a .ccm file")?.library;
    let ccm = calmsynth_patchfile::ccm::parse(text)?;
    let built = calmsynth_patchfile::ccm::build(&ccm)?;
    let merged = merged_library(&held, library, &ccm.code, &ccm.spectrum);
    let spec = built
        .spec
        .with_setting(
            calmsynth_engine::modules::CodeModule::LIBRARY,
            &SettingChange::Text(calmsynth_engine::modules::library_text(&merged)),
        )
        .map_err(|error| error.to_string())?;
    let spec = calmsynth_patchfile::compiled(spec);
    // What touched it, and where its inputs rested, by their names.
    let (old_inputs, old_outputs) = (old.inputs(), old.outputs());
    let rested: Vec<(&str, f32)> = old_inputs
        .iter()
        .enumerate()
        .filter_map(|(port, input)| Some((input.name, document.rest_set(module.port(port))?)))
        .collect();
    let touching: Vec<(ConnectionId, calmsynth_engine::Connection)> =
        document.connections().filter(|(_, c)| c.to.module == module || c.from.module == module).collect();
    for &(id, _) in &touching {
        document.disconnect(id).map_err(|error| error.to_string())?;
    }
    let (new_inputs, new_outputs) = (spec.inputs(), spec.outputs());
    for port in 0..old_inputs.len() {
        document.forget_rest(module.port(port));
    }
    document.replace(module, Arc::clone(&spec)).map_err(|error| error.to_string())?;
    let input_port = |name: &str| new_inputs.iter().position(|input| input.name == name);
    for (name, rest) in rested {
        if let Some(port) = input_port(name) {
            document.set_rest(module.port(port), rest).map_err(|error| error.to_string())?;
        }
    }
    for (name, rest) in &built.rests {
        if let Some(port) = input_port(name) {
            document.set_rest(module.port(port), *rest).map_err(|error| error.to_string())?;
        }
    }
    let mut lost = Vec::new();
    for (_, connection) in touching {
        let mut moved = connection;
        if connection.to.module == module {
            let name = old_inputs[connection.to.port].name;
            match input_port(name) {
                Some(port) => moved.to.port = port,
                None => {
                    lost.push(name.to_string());
                    continue;
                }
            }
        }
        if connection.from.module == module {
            let name = old_outputs[connection.from.port].name;
            match new_outputs.iter().position(|output| output.name == name) {
                Some(port) => moved.from.port = port,
                None => {
                    lost.push(name.to_string());
                    continue;
                }
            }
        }
        let made = document.connect_side(moved.from, moved.to, moved.side).map_err(|error| error.to_string())?;
        document.set_combines(made.id, moved.combines).map_err(|error| error.to_string())?;
        if moved.delayed && !made.delayed {
            document.set_delayed(made.id, true).map_err(|error| error.to_string())?;
        }
    }
    let mut said = Vec::new();
    if let Some(SettingValue::Code { problem: Some(problem), .. }) =
        spec.settings().into_iter().find(|s| s.name == "code").map(|s| s.value)
    {
        said.push(format!("The code does not compile: {problem}."));
    }
    if !lost.is_empty() {
        lost.dedup();
        said.push(format!("No port now for the connections of {}.", lost.join(", ")));
    }
    Ok((!said.is_empty()).then(|| said.join(" ")))
}
