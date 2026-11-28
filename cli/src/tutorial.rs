//! Guided tutorials (docs/cli/tutorial.md): a factory tutorial read as lines and steps, each
//! step's patch made by replaying its commands, and a player's patch checked against it, what is
//! left to do said a line to each thing, in the order the tutorial does them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use calmsynth_protocol::{Combines, Connection, FrameMeasure, Module, Patch, SettingValue, Side, Voicing};
use clap::{Parser, Subcommand};
use serde::Serialize;

use crate::app::{self, Action, Line, PlaceArg};
use crate::session::{FileSession, Session};
use crate::show;

#[derive(Subcommand)]
pub enum TutorialArg {
    /// Prints the tutorial's lines, headings and paragraphs, each step's after the paragraph
    /// that is its text.
    Steps {
        file: PathBuf,
        /// As JSON, for the controller.
        #[arg(long)]
        json: bool,
    },
    /// Checks the patch against the tutorial's at the end of a step, from 1: what is left to do,
    /// a line to each thing, in the order the tutorial does them.
    Check {
        file: PathBuf,
        step: usize,
        #[arg(long)]
        json: bool,
    },
    /// Replaces the patch with the tutorial's as a step begins: where the step starts afresh or
    /// from a shipped patch, that one.
    Begin { file: PathBuf, step: usize },
    /// Replaces the patch with the tutorial's at the end of a step, as skipping it does.
    End { file: PathBuf, step: usize },
    /// For every step of each tutorial, what the check says of the patch as the step begins,
    /// and that the step's own patch checks as done. Exits 1 where one does not.
    Test {
        #[arg(required = true)]
        files: Vec<PathBuf>,
    },
}

impl TutorialArg {
    /// Whether it needs a patch to work on.
    pub fn on_patch(&self) -> bool {
        matches!(self, Self::Check { .. } | Self::Begin { .. } | Self::End { .. })
    }
}

/// What needs no patch: reading a tutorial, and testing one.
pub fn run(what: TutorialArg) -> Result<(), String> {
    match what {
        TutorialArg::Steps { file, json } => steps(&file, json),
        TutorialArg::Test { files } => test(&files),
        _ => unreachable!("these work on a patch"),
    }
}

/// What works on a patch: checking it, and putting the tutorial's in its place.
pub fn on_session(session: &mut dyn Session, what: TutorialArg) -> Result<(), String> {
    match what {
        TutorialArg::Check { file, step, json } => {
            let tutorial = read(&file)?;
            let replay = replay(&tutorial)?;
            let stage = replay.end(step)?;
            let user = session.patch();
            let checked = check(&user, &mut |id| session.read_table(id, None).ok().map(|t| t.frames), stage);
            if json {
                let said = Checked { step, done: checked.hints.is_empty(), ..checked };
                println!("{}", serde_json::to_string(&said).map_err(|error| error.to_string())?);
            } else if checked.hints.is_empty() {
                println!("Step {step} is done.");
            } else {
                for hint in &checked.hints {
                    println!("{hint}");
                }
            }
            Ok(())
        }
        TutorialArg::Begin { file, step } => {
            let tutorial = read(&file)?;
            let replay = replay(&tutorial)?;
            put(session, replay.begin(step)?)?;
            println!("The patch is as step {step} begins.");
            Ok(())
        }
        TutorialArg::End { file, step } => {
            let tutorial = read(&file)?;
            let replay = replay(&tutorial)?;
            put(session, replay.end(step)?)?;
            println!("The patch is as step {step} ends.");
            Ok(())
        }
        _ => unreachable!("these need no patch"),
    }
}

/// Puts a stage's patch in place of the session's.
fn put(session: &mut dyn Session, stage: &Stage) -> Result<(), String> {
    let path = std::env::temp_dir().join(format!("calmsynth-tutorial-{}.calmsynth", std::process::id()));
    std::fs::write(&path, &stage.text).map_err(|error| format!("could not write {}: {error}", path.display()))?;
    let quiet = app::QUIET.swap(true, std::sync::atomic::Ordering::Relaxed);
    let loaded = app::edit(session, Action::Load { file: path.clone() });
    app::QUIET.store(quiet, std::sync::atomic::Ordering::Relaxed);
    let _ = std::fs::remove_file(&path);
    loaded?;
    session.finish()
}

// ── Reading ──

/// A tutorial as a player goes through it.
pub struct Tutorial {
    pub title: String,
    pub lines: Vec<Said>,
    pub steps: Vec<Step>,
    /// The factory's folder, which its paths are from.
    root: PathBuf,
    name: String,
}

/// A line of the tutorial: a heading, a paragraph, or an item of a list.
#[derive(Clone, Debug, Serialize)]
pub struct Said {
    pub text: String,
    pub heading: bool,
    /// The step it is the text of, from 1, where commands follow it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
    /// Whether its step starts afresh or from a shipped patch, which `tutorial begin` puts in
    /// place, rather than from the step before.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub starts: bool,
}

pub struct Step {
    /// Each command, with its line in the file.
    pub commands: Vec<(usize, String)>,
}

pub fn read(path: &Path) -> Result<Tutorial, String> {
    let text = std::fs::read_to_string(path).map_err(|error| format!("could not read {}: {error}", path.display()))?;
    // tutorials/<folder>/<tutorial>.md, in the factory.
    let root = std::path::absolute(path)
        .ok()
        .and_then(|full| full.parent().and_then(Path::parent).and_then(Path::parent).map(Path::to_path_buf))
        .filter(|root| root.join("tutorials").is_dir())
        .ok_or_else(|| format!("{} is not in a factory's tutorials folder, tutorials/<folder>/", path.display()))?;
    let mut tutorial = parse(&text);
    tutorial.root = root;
    tutorial.name = path.display().to_string();
    Ok(tutorial)
}

fn parse(text: &str) -> Tutorial {
    let mut lines: Vec<Said> = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let mut block: Option<Vec<(usize, String)>> = None;
    let mut other = false;
    let flush = |paragraph: &mut Vec<String>, lines: &mut Vec<Said>| {
        if !paragraph.is_empty() {
            lines.push(Said { text: plain(&paragraph.join(" ")), heading: false, step: None, starts: false });
            paragraph.clear();
        }
    };
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if let Some(commands) = &mut block {
            if line.starts_with("```") {
                let commands = std::mem::take(commands);
                block = None;
                let starts = commands
                    .first()
                    .is_some_and(|(_, line)| matches!(line.split_whitespace().next(), Some("new" | "load")));
                steps.push(Step { commands });
                let number = steps.len();
                // The line before the commands is the step's text, a heading where no paragraph
                // is under it; commands straight after a step's have a line made for them.
                match lines.last_mut() {
                    Some(last) if last.step.is_none() => {
                        last.step = Some(number);
                        last.starts = starts;
                    }
                    _ => {
                        lines.push(Said { text: format!("Step {number}."), heading: false, step: Some(number), starts })
                    }
                }
            } else if !line.is_empty() && !line.starts_with('#') {
                commands.push((index + 1, line.strip_prefix("calmsynth ").unwrap_or(line).to_string()));
            }
            continue;
        }
        if other {
            if line.starts_with("```") {
                other = false;
            } else if !line.is_empty() {
                lines.push(Said { text: raw.trim_end().to_string(), heading: false, step: None, starts: false });
            }
            continue;
        }
        if let Some(fence) = line.strip_prefix("```") {
            flush(&mut paragraph, &mut lines);
            if fence.trim().split(' ').next() == Some("calmsynth") {
                block = Some(Vec::new());
            } else {
                other = true;
            }
            continue;
        }
        if line.is_empty() {
            flush(&mut paragraph, &mut lines);
            continue;
        }
        if line.starts_with('#') {
            flush(&mut paragraph, &mut lines);
            lines.push(Said {
                text: plain(line.trim_start_matches('#').trim()),
                heading: true,
                step: None,
                starts: false,
            });
            continue;
        }
        if is_item(line) {
            flush(&mut paragraph, &mut lines);
        }
        paragraph.push(line.to_string());
    }
    flush(&mut paragraph, &mut lines);
    let title = lines.iter().find(|line| line.heading).map(|line| line.text.clone()).unwrap_or_default();
    Tutorial { title, lines, steps, root: PathBuf::new(), name: String::new() }
}

/// Whether a line begins an item of a list.
fn is_item(line: &str) -> bool {
    if line.starts_with("- ") || line.starts_with("* ") {
        return true;
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    digits > 0 && line[digits..].starts_with(". ")
}

/// Markdown's marks taken out: code's backticks, emphasis's asterisks, and a link's address.
fn plain(text: &str) -> String {
    let text = text.replace("**", "").replace('`', "");
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find("](").map(|at| open + at) else { break };
        let Some(end) = rest[close..].find(')').map(|at| close + at) else { break };
        out.push_str(&rest[..open]);
        out.push_str(&rest[open + 1..close]);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn steps(file: &Path, json: bool) -> Result<(), String> {
    let tutorial = read(file)?;
    if json {
        #[derive(Serialize)]
        struct Steps<'a> {
            title: &'a str,
            steps: usize,
            lines: &'a [Said],
        }
        let steps = Steps { title: &tutorial.title, steps: tutorial.steps.len(), lines: &tutorial.lines };
        println!("{}", serde_json::to_string(&steps).map_err(|error| error.to_string())?);
        return Ok(());
    }
    for line in &tutorial.lines {
        match line.step {
            Some(step) => println!("step {step}: {}", line.text),
            None => println!("{}", line.text),
        }
    }
    Ok(())
}

// ── Replaying ──

/// Something of a patch that a command changes, by the module's number in the tutorial's patch.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Module(u32),
    Rest(u32, String),
    Setting(u32, String),
    /// From a module's output to a module's input, by their names.
    Connection(u32, String, u32, String),
    Table(u32),
}

/// Where a module of the tutorial's was made.
#[derive(Clone, Debug)]
enum Placed {
    Before(u32, String),
    Leaving(u32, String),
    Beside(u32),
    Free,
    /// In place of a module, by its name, which is gone.
    Replacing(String),
    Elsewhere,
}

#[derive(Clone, Debug)]
struct Made {
    /// The kind as the controller lists it.
    kind: String,
    placed: Placed,
    /// The command that made it, by its place among the tutorial's.
    by: usize,
}

/// The tutorial's patch at a point, and how it came to be.
#[derive(Clone)]
pub struct Stage {
    patch: Patch,
    tables: HashMap<u32, Vec<FrameMeasure>>,
    /// The last command to change each thing, by its place among the tutorial's.
    order: HashMap<Key, usize>,
    made: HashMap<u32, Made>,
    /// The table commands that made each module's table as it is.
    table_commands: HashMap<u32, Vec<String>>,
    /// The patch file.
    text: String,
}

impl Stage {
    /// The patch as the engine plays it.
    #[cfg(test)]
    fn patch_document(&self) -> calmsynth_engine::Document {
        calmsynth_patchfile::load(&calmsynth_patchfile::from_text(&self.text).unwrap()).unwrap()
    }
}

pub struct Replay {
    begins: Vec<Stage>,
    ends: Vec<Stage>,
}

impl Replay {
    fn step(&self, step: usize) -> Result<usize, String> {
        if step == 0 || step > self.ends.len() {
            return Err(format!("the tutorial's steps are 1 to {}", self.ends.len()));
        }
        Ok(step - 1)
    }

    pub fn begin(&self, step: usize) -> Result<&Stage, String> {
        self.step(step).map(|index| &self.begins[index])
    }

    pub fn end(&self, step: usize) -> Result<&Stage, String> {
        self.step(step).map(|index| &self.ends[index])
    }
}

/// Commands that change nothing, as the tutorial runner passes them over.
fn reading(action: &Action) -> bool {
    !app::is_edit(action) || matches!(action, Action::Tutorial { .. })
}

/// Runs the tutorial's commands on a patch, a command at a time, its files found from the
/// factory's folder, as the tutorial runner does: `new` starts afresh, `load` from a shipped
/// patch, `save` is passed over, as is all that changes nothing.
pub fn replay(tutorial: &Tutorial) -> Result<Replay, String> {
    let quiet = app::QUIET.swap(true, std::sync::atomic::Ordering::Relaxed);
    let replayed = replay_here(tutorial);
    app::QUIET.store(quiet, std::sync::atomic::Ordering::Relaxed);
    replayed
}

/// A command's files found from the factory's folder.
fn rooted(action: Action, root: &Path) -> Action {
    match action {
        Action::Wavetable { module, file } => Action::Wavetable { module, file: root.join(file) },
        Action::Sample { module, file } => Action::Sample { module, file: root.join(file) },
        Action::Clip { module, file } => Action::Clip { module, file: root.join(file) },
        Action::InsertFrom { file, modules, replace, place } => {
            Action::InsertFrom { file: root.join(file), modules, replace, place }
        }
        Action::InsertFlow { file, into, place, replace, name } => {
            Action::InsertFlow { file: root.join(file), into, place, replace, name }
        }
        Action::Table { what } => Action::Table { what: what.rooted(root) },
        action => action,
    }
}

fn fresh() -> FileSession {
    FileSession::new(Path::new("tutorial.calmsynth"), calmsynth_editing::default_patch())
}

fn replay_here(tutorial: &Tutorial) -> Result<Replay, String> {
    let mut session = fresh();
    let mut stage = staged(&mut session, HashMap::new(), HashMap::new(), HashMap::new());
    let mut count = 0;
    let (mut begins, mut ends) = (Vec::new(), Vec::new());
    for step in &tutorial.steps {
        let mut begin = stage.clone();
        let mut edited = false;
        for (number, line) in &step.commands {
            count += 1;
            let failed = |error: String| format!("{}, line {number}: {line}: {error}", tutorial.name);
            let words = app::split_words(line).map_err(failed)?;
            // Starting afresh, from a shipped patch, and saving are taken by their words, as
            // the tutorial runner takes them: `new` may name no file.
            let action = match words.first().map(String::as_str) {
                Some("new") => Action::New { file: PathBuf::new(), force: true },
                Some("load") if words.len() > 1 => Action::Load { file: PathBuf::from(&words[1]) },
                Some("save") => continue,
                _ => Line::try_parse_from(words).map_err(|error| failed(error.render().to_string()))?.action,
            };
            match action {
                Action::New { .. } => {
                    session = fresh();
                    stage = staged(&mut session, HashMap::new(), HashMap::new(), HashMap::new());
                }
                Action::Load { file } => {
                    session = FileSession::open(&tutorial.root.join(file)).map_err(failed)?;
                    stage = staged(&mut session, HashMap::new(), HashMap::new(), HashMap::new());
                }
                Action::Batch { .. } => return Err(failed("not inside a tutorial".into())),
                action if reading(&action) => continue,
                action => {
                    let action = rooted(action, &tutorial.root);
                    let before = &stage.patch;
                    let making = made_by(&action, before, count);
                    let table = match &action {
                        Action::Table { what } => Some(table_module(what)),
                        _ => None,
                    };
                    app::edit(&mut session, action).map_err(failed)?;
                    let mut next =
                        staged(&mut session, stage.order.clone(), stage.made.clone(), stage.table_commands.clone());
                    for key in touched(&stage, &next) {
                        next.order.insert(key, count);
                    }
                    for module in &next.patch.modules {
                        if !stage.patch.modules.iter().any(|m| m.id == module.id) {
                            let made = making.clone().unwrap_or(Made {
                                kind: module.kind.clone(),
                                placed: Placed::Elsewhere,
                                by: count,
                            });
                            next.made.insert(module.id, made);
                        }
                    }
                    if let Some(Some(id)) = table.map(|name| show::find_module(&next.patch, &name).ok().map(|m| m.id)) {
                        next.table_commands.entry(id).or_default().push(line.clone());
                    }
                    stage = next;
                    edited = true;
                    continue;
                }
            }
            // Starting afresh, or from a shipped patch, before any edit is where the step begins.
            if !edited {
                begin = stage.clone();
            }
        }
        begins.push(begin);
        ends.push(stage.clone());
    }
    Ok(Replay { begins, ends })
}

/// The patch as the session has it, with what is known of how it came to be.
fn staged(
    session: &mut FileSession,
    order: HashMap<Key, usize>,
    made: HashMap<u32, Made>,
    table_commands: HashMap<u32, Vec<String>>,
) -> Stage {
    let patch = session.patch();
    let tables = tables_of(&patch, &mut |id| session.read_table(id, None).ok().map(|t| t.frames));
    Stage { patch, tables, order, made, table_commands, text: session.text() }
}

fn tables_of(patch: &Patch, read: &mut dyn FnMut(u32) -> Option<Vec<FrameMeasure>>) -> HashMap<u32, Vec<FrameMeasure>> {
    patch
        .modules
        .iter()
        .filter(|m| m.settings.iter().any(|s| matches!(s.value, SettingValue::Table { .. })))
        .filter_map(|m| read(m.id).map(|frames| (m.id, frames)))
        .collect()
}

/// The module a table command works on, by name.
fn table_module(what: &crate::table::TableArg) -> String {
    what.module().to_string()
}

/// How a module that an edit makes is made: its kind as the controller lists it, and where.
fn made_by(action: &Action, patch: &Patch, by: usize) -> Option<Made> {
    let id = |name: &str| show::find_module(patch, name).ok().map(|m| m.id);
    let title = |kind: &str| {
        app::kind_key(kind)
            .ok()
            .and_then(|key| calmsynth_editing::catalogue().into_iter().find(|e| e.key() == key))
            .map_or_else(|| kind.to_string(), |entry| entry.title().to_string())
    };
    match action {
        Action::Insert { kind, place, .. } => {
            let placed = match place {
                PlaceArg::Before { module, input } => id(module).map(|m| Placed::Before(m, input.clone())),
                PlaceArg::Leaving { module, output } => id(module).map(|m| Placed::Leaving(m, output.clone())),
                PlaceArg::Beside { module } => id(module).map(Placed::Beside),
                PlaceArg::Free => Some(Placed::Free),
                PlaceArg::Between { .. } | PlaceArg::Meta { .. } => None,
            };
            Some(Made { kind: title(kind), placed: placed.unwrap_or(Placed::Elsewhere), by })
        }
        Action::Replace { module, kind } => {
            let name = show::find_module(patch, module).ok()?.name.clone();
            Some(Made { kind: title(kind), placed: Placed::Replacing(name), by })
        }
        _ => None,
    }
}

/// Each module's connections, by the names of their ports.
fn connection_key(patch: &Patch, connection: &Connection) -> Option<Key> {
    let from = show::module_by_id(patch, connection.from.module)?;
    let to = show::module_by_id(patch, connection.to.module)?;
    Some(Key::Connection(
        from.id,
        from.outputs.get(connection.from.port as usize)?.name.clone(),
        to.id,
        to.inputs.get(connection.to.port as usize)?.name.clone(),
    ))
}

/// What changed from one stage to the next, the patch numbered alike.
fn touched(before: &Stage, after: &Stage) -> Vec<Key> {
    let mut keys = Vec::new();
    for module in &after.patch.modules {
        let id = module.id;
        let Some(was) = before.patch.modules.iter().find(|m| m.id == id) else {
            keys.push(Key::Module(id));
            keys.extend(module.inputs.iter().map(|i| Key::Rest(id, i.name.clone())));
            keys.extend(module.settings.iter().map(|s| Key::Setting(id, s.name.clone())));
            keys.push(Key::Table(id));
            continue;
        };
        if was.name != module.name
            || was.muted != module.muted
            || was.soloed != module.soloed
            || was.bypassed != module.bypassed
            || was.voicing != module.voicing
            || was.kind != module.kind
        {
            keys.push(Key::Module(id));
        }
        for input in &module.inputs {
            if was.inputs.iter().find(|i| i.name == input.name).is_none_or(|i| i.rest != input.rest) {
                keys.push(Key::Rest(id, input.name.clone()));
            }
        }
        for setting in &module.settings {
            if was.settings.iter().find(|s| s.name == setting.name).is_none_or(|s| s.value != setting.value) {
                keys.push(Key::Setting(id, setting.name.clone()));
            }
        }
        if before.tables.get(&id) != after.tables.get(&id) {
            keys.push(Key::Table(id));
        }
    }
    for module in &before.patch.modules {
        if !after.patch.modules.iter().any(|m| m.id == module.id) {
            keys.push(Key::Module(module.id));
        }
    }
    let described = |stage: &Stage| -> HashMap<Key, (Side, bool, Combines)> {
        stage
            .patch
            .connections
            .iter()
            .filter_map(|c| connection_key(&stage.patch, c).map(|key| (key, (c.side, c.delayed, c.combines))))
            .collect()
    };
    let (was, now) = (described(before), described(after));
    for (key, how) in &now {
        if was.get(key) != Some(how) {
            keys.push(key.clone());
        }
    }
    keys.extend(was.keys().filter(|key| !now.contains_key(key)).cloned());
    keys
}

// ── Checking ──

#[derive(Debug, Default, Serialize)]
pub struct Checked {
    pub step: usize,
    pub done: bool,
    /// What is left to do, the first first.
    pub hints: Vec<String>,
    /// The player's modules whose names are not the tutorial's: each one's name, and the
    /// tutorial's, for the controller to give it.
    pub renames: Vec<Rename>,
}

#[derive(Debug, Serialize)]
pub struct Rename {
    pub from: String,
    pub to: String,
}

/// Whether two numbers are the same, but for rounding: within a hundred-thousandth of the larger.
fn same(a: f64, b: f64) -> bool {
    a == b || (a - b).abs() <= 1e-5 * a.abs().max(b.abs()) || (a - b).abs() <= 1e-9
}

fn same_frames(a: &[FrameMeasure], b: &[FrameMeasure]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            [(a.peak, b.peak), (a.rms, b.rms), (a.dc, b.dc), (a.brightness, b.brightness), (a.odd, b.odd)]
                .iter()
                .all(|&(x, y)| same(f64::from(x), f64::from(y)) || (x - y).abs() < 1e-6)
                && a.harmonics == b.harmonics
                && a.highest == b.highest
        })
}

/// A modulation's ends: what feeds its first input, and the input it goes into, by the modules'
/// numbers and the ports' names.
fn ends(patch: &Patch, modulation: &Module) -> Option<((u32, String), (u32, String))> {
    let into = patch.connections.iter().find(|c| c.to.module == modulation.id && c.to.port == 0)?;
    let out = patch.connections.iter().find(|c| c.from.module == modulation.id)?;
    let from = show::module_by_id(patch, into.from.module)?;
    let to = show::module_by_id(patch, out.to.module)?;
    Some((
        (from.id, from.outputs.get(into.from.port as usize)?.name.clone()),
        (to.id, to.inputs.get(out.to.port as usize)?.name.clone()),
    ))
}

/// What joins the modules that are not modulations: their plain connections, and each
/// modulation as one from what feeds it to the input it goes into.
fn links(patch: &Patch) -> HashSet<Key> {
    let modulation = |id: u32| show::module_by_id(patch, id).is_some_and(|m| m.modulation);
    let mut links: HashSet<Key> = patch
        .connections
        .iter()
        .filter(|c| !modulation(c.from.module) && !modulation(c.to.module))
        .filter_map(|c| connection_key(patch, c))
        .collect();
    for m in patch.modules.iter().filter(|m| m.modulation) {
        if let Some(((from, output), (to, input))) = ends(patch, m) {
            links.insert(Key::Connection(from, output, to, input));
        }
    }
    links
}

/// The player's modules for the tutorial's: the core by their kinds, then by name and kind; then
/// over and over, modulations by their ends and the rest by kind, where one alone could be meant
/// or its connections choose it.
fn matching(user: &Patch, reference: &Patch) -> HashMap<u32, u32> {
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut taken: HashSet<u32> = HashSet::new();
    for r in reference.modules.iter().filter(|m| m.core) {
        if let Some(u) = user.modules.iter().find(|u| u.core && u.kind == r.kind && !taken.contains(&u.id)) {
            map.insert(r.id, u.id);
            taken.insert(u.id);
        }
    }
    for r in reference.modules.iter().filter(|m| !m.core && !m.modulation) {
        if let Some(u) = user
            .modules
            .iter()
            .find(|u| !u.core && !u.modulation && u.name == r.name && u.kind == r.kind && !taken.contains(&u.id))
        {
            map.insert(r.id, u.id);
            taken.insert(u.id);
        }
    }
    let (user_links, reference_links) = (links(user), links(reference));
    loop {
        let mut progress = false;
        for r in reference.modules.iter().filter(|m| m.modulation) {
            if map.contains_key(&r.id) {
                continue;
            }
            let Some(((from, output), (to, input))) = ends(reference, r) else { continue };
            let (Some(&from), Some(&to)) = (map.get(&from), map.get(&to)) else { continue };
            let wanted = ((from, output), (to, input));
            if let Some(u) = user
                .modules
                .iter()
                .find(|u| u.modulation && !taken.contains(&u.id) && ends(user, u).as_ref() == Some(&wanted))
            {
                map.insert(r.id, u.id);
                taken.insert(u.id);
                progress = true;
            }
        }
        let unmatched: Vec<&Module> =
            reference.modules.iter().filter(|m| !m.core && !m.modulation && !map.contains_key(&m.id)).collect();
        for r in &unmatched {
            let rivals = unmatched.iter().filter(|o| o.kind == r.kind).count();
            let candidates: Vec<&Module> = user
                .modules
                .iter()
                .filter(|u| !u.core && !u.modulation && u.kind == r.kind && !taken.contains(&u.id))
                .collect();
            if candidates.is_empty() {
                continue;
            }
            let chosen = if rivals == 1 && candidates.len() == 1 {
                Some(candidates[0])
            } else {
                // How many of its links to modules already matched each has.
                let score = |u: &Module| {
                    reference_links
                        .iter()
                        .filter(|key| {
                            let Key::Connection(from, output, to, input) = key else { return false };
                            let end = |id: &u32| if *id == r.id { Some(u.id) } else { map.get(id).copied() };
                            (*from == r.id || *to == r.id)
                                && match (end(from), end(to)) {
                                    (Some(f), Some(t)) => {
                                        user_links.contains(&Key::Connection(f, output.clone(), t, input.clone()))
                                    }
                                    _ => false,
                                }
                        })
                        .count()
                };
                let scores: Vec<(usize, &Module)> = candidates.iter().map(|u| (score(u), *u)).collect();
                let best = scores.iter().map(|s| s.0).max().unwrap_or(0);
                let mut top = scores.iter().filter(|s| s.0 == best);
                match (top.next(), top.next()) {
                    (Some(&(score, u)), None) if score > 0 => Some(u),
                    _ => None,
                }
            };
            if let Some(u) = chosen {
                map.insert(r.id, u.id);
                taken.insert(u.id);
                progress = true;
                break;
            }
        }
        if !progress {
            break;
        }
    }
    map
}

/// Whether a modulation keeps the name it was made with, "mod2".
fn named_as_made(name: &str) -> bool {
    name.strip_prefix("mod").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// A hint, and where it comes: after what the tutorial did before it.
struct Hint {
    order: usize,
    rank: u8,
    text: String,
}

/// Names and words for the tutorial's modules, as the player's patch has them.
struct Words<'a> {
    user: &'a Patch,
    reference: &'a Patch,
    map: &'a HashMap<u32, u32>,
}

impl Words<'_> {
    /// A module of the tutorial's, by the player's name for it where they have it.
    fn name(&self, id: u32) -> String {
        if let Some(u) = self.map.get(&id).and_then(|u| show::module_by_id(self.user, *u)) {
            return u.name.clone();
        }
        show::module_by_id(self.reference, id).map_or_else(|| format!("module {id}"), |m| m.name.clone())
    }

    /// A modulation in words: its name where it was given one, otherwise its ends.
    fn modulation(&self, patch: &Patch, module: &Module, theirs: bool) -> String {
        if !named_as_made(&module.name) {
            return module.name.clone();
        }
        let name = |id: u32| {
            if theirs {
                show::module_by_id(self.user, id).map_or_else(String::new, |m| m.name.clone())
            } else {
                self.name(id)
            }
        };
        match ends(patch, module) {
            Some(((from, output), (to, input))) => {
                format!("the modulation from {}'s {output} to {}'s {input}", name(from), name(to))
            }
            None => format!("the modulation {}", module.name),
        }
    }

    /// The tutorial's module as a hint names it.
    fn module(&self, module: &Module) -> String {
        if module.modulation { self.modulation(self.reference, module, false) } else { self.name(module.id) }
    }
}

/// The unit of a modulation's depth, which is the input's it goes into.
fn depth_unit(patch: &Patch, modulation: &Module) -> Option<String> {
    let mut modulation = modulation;
    // Onto another modulation's depth, in that one's units.
    for _ in 0..8 {
        let (_, (to, input)) = ends(patch, modulation)?;
        let target = show::module_by_id(patch, to)?;
        if target.modulation && (input == "minimum" || input == "maximum") {
            modulation = target;
            continue;
        }
        return target.inputs.iter().find(|i| i.name == input).map(|i| i.unit.clone());
    }
    None
}

/// An input set to a value: "Set filter's cutoff, in Hz, to 250", the value last. A
/// modulation's depths are in the units of the input it goes into.
fn rest_hint(patch: &Patch, module: &Module, owner: &str, input: &calmsynth_protocol::Input, value: f32) -> String {
    let modulation = module.modulation;
    let unit = match depth_unit(patch, module) {
        Some(unit) if modulation && input.unit.is_empty() && (input.name == "minimum" || input.name == "maximum") => {
            unit
        }
        _ => input.unit.clone(),
    };
    let what = if modulation { format!("the {} of {owner}", input.name) } else { format!("{owner}'s {}", input.name) };
    if let Some(option) = input.options.get(value.max(0.0) as usize).filter(|_| value.fract() == 0.0) {
        return format!("Set {what} to {option}");
    }
    let unit = if unit.is_empty() { String::new() } else { format!(", in {unit},") };
    format!("Set {what}{unit} to {}", show::number(show::single(value)))
}

fn setting_hint(owner: &str, name: &str, value: &SettingValue) -> String {
    match value {
        SettingValue::Number { value, unit } => {
            let unit = if unit.is_empty() { String::new() } else { format!(", in {unit},") };
            format!("Set {owner}'s {name}{unit} to {}", show::number(*value))
        }
        SettingValue::Whole { value, .. } => format!("Set {owner}'s {name} to {value}"),
        SettingValue::Choice { chosen, options } => {
            format!("Set {owner}'s {name} to {}", options.get(*chosen as usize).map_or("?", String::as_str))
        }
        SettingValue::Switch { on } => format!("Turn {owner}'s {name} {}", if *on { "on" } else { "off" }),
        SettingValue::Key { value } => {
            format!("Set {owner}'s {name} to {}", calmsynth_dsp::pitch::key_name(*value))
        }
        SettingValue::Formula { text, .. } => format!("Set {owner}'s {name} to the formula {text}"),
        SettingValue::Text { text } => format!("Set {owner}'s {name} to {text}"),
        SettingValue::Code { text, .. } => format!("Set {owner}'s {name} to the code {}", text.replace('\n', "; ")),
        SettingValue::Table { name: table } => format!("Load the wavetable {table} into {owner}"),
        SettingValue::Sample { name: sample, .. } => format!("Load the sample {sample} into {owner}"),
    }
}

/// Whether two settings are the same, numbers but for rounding.
fn same_setting(a: &SettingValue, b: &SettingValue) -> bool {
    match (a, b) {
        (SettingValue::Number { value: a, .. }, SettingValue::Number { value: b, .. }) => same(*a, *b),
        (SettingValue::Formula { text: a, .. }, SettingValue::Formula { text: b, .. }) => {
            a.split_whitespace().eq(b.split_whitespace())
        }
        (SettingValue::Sample { name: a, .. }, SettingValue::Sample { name: b, .. }) => a == b,
        (a, b) => a == b,
    }
}

fn voicing_words(voicing: Voicing) -> &'static str {
    match voicing {
        Voicing::PerVoice => "per voice",
        Voicing::Global => "for all voices",
        Voicing::Follow => "as its inputs do",
        Voicing::PerInputNote => "per input note",
    }
}

fn side_words(side: Side) -> &'static str {
    match side {
        Side::Both => "",
        Side::Left => "the left of ",
        Side::Right => "the right of ",
    }
}

/// The player's patch against the tutorial's at a stage: what is left to do.
pub fn check(user: &Patch, tables: &mut dyn FnMut(u32) -> Option<Vec<FrameMeasure>>, stage: &Stage) -> Checked {
    let reference = &stage.patch;
    let map = matching(user, reference);
    let words = Words { user, reference, map: &map };
    let mut hints: Vec<Hint> = Vec::new();
    let mut renames = Vec::new();
    let order = |key: &Key| stage.order.get(key).copied().unwrap_or(usize::MAX);
    let matched: HashSet<u32> = map.values().copied().collect();
    // The player's modules a hint already says what to do with: one the tutorial replaces.
    let mut spoken_for: HashSet<u32> = HashSet::new();
    let unmatched_user = |name: &str, spoken_for: &HashSet<u32>| {
        user.modules
            .iter()
            .find(|u| !u.core && u.name == name && !matched.contains(&u.id) && !spoken_for.contains(&u.id))
            .map(|u| u.id)
    };

    for r in &reference.modules {
        let module_order = order(&Key::Module(r.id));
        let made_order = stage.made.get(&r.id).map_or(module_order, |m| m.by);
        let Some(u) = map.get(&r.id).and_then(|u| show::module_by_id(user, *u)) else {
            // Not there yet: how to make it, and what the tutorial does to it after.
            let text = if r.modulation {
                match ends(reference, r) {
                    Some(((from, output), (to, input))) => {
                        let named =
                            if named_as_made(&r.name) { String::new() } else { format!(", and name it {}", r.name) };
                        format!("Modulate {}'s {input} from {}'s {output}{named}", words.name(to), words.name(from))
                    }
                    None => format!("Make the modulation {}", r.name),
                }
            } else if let Some(other) = unmatched_user(&r.name, &spoken_for) {
                spoken_for.insert(other);
                let kind = stage.made.get(&r.id).map_or(r.kind.as_str(), |m| m.kind.as_str());
                format!("Replace {} with a {kind}", r.name)
            } else {
                let made = stage.made.get(&r.id);
                let kind = made.map_or(r.kind.as_str(), |m| m.kind.as_str());
                let placed = made.map_or(Placed::Elsewhere, |m| m.placed.clone());
                match placed {
                    Placed::Replacing(old) => {
                        if let Some(other) = unmatched_user(&old, &spoken_for) {
                            spoken_for.insert(other);
                        }
                        if old == r.name {
                            format!("Replace {old} with a {kind}")
                        } else {
                            format!("Replace {old} with a {kind}, and name it {}", r.name)
                        }
                    }
                    Placed::Before(module, input) => {
                        format!("Insert a {kind} before {}'s {input}, and name it {}", words.name(module), r.name)
                    }
                    Placed::Leaving(module, output) => {
                        format!("Insert a {kind} after {}'s {output}, and name it {}", words.name(module), r.name)
                    }
                    Placed::Beside(module) => {
                        format!("Insert a {kind} beside {}, and name it {}", words.name(module), r.name)
                    }
                    Placed::Free => format!("Insert a free {kind}, and name it {}", r.name),
                    Placed::Elsewhere => format!("Insert a {kind}, and name it {}", r.name),
                }
            };
            let module_order = made_order;
            hints.push(Hint { order: module_order, rank: 0, text });
            // What the tutorial set after making it, or a modulation's depths, set as it is made.
            let owner = words.module(r);
            for input in r.inputs.iter().filter(|i| i.used) {
                let key = Key::Rest(r.id, input.name.clone());
                let at = order(&key);
                if (r.modulation && (input.name == "minimum" || input.name == "maximum"))
                    || (at != usize::MAX && at > module_order)
                {
                    hints.push(Hint { order: at, rank: 4, text: rest_hint(reference, r, &owner, input, input.rest) });
                }
            }
            for setting in r.settings.iter().filter(|s| !s.unused) {
                let at = order(&Key::Setting(r.id, setting.name.clone()));
                if at != usize::MAX && at > module_order {
                    hints.push(Hint { order: at, rank: 3, text: setting_hint(&owner, &setting.name, &setting.value) });
                }
            }
            if let Some(commands) = stage.table_commands.get(&r.id) {
                let at = order(&Key::Table(r.id));
                hints.push(Hint { order: at, rank: 5, text: table_hint(&owner, commands) });
            }
            continue;
        };
        let theirs = if r.modulation { words.modulation(user, u, true) } else { u.name.clone() };
        let owner = theirs.clone();
        if u.name != r.name && !(r.modulation && named_as_made(&r.name)) {
            hints.push(Hint { order: module_order, rank: 1, text: format!("Rename {theirs} to {}", r.name) });
            renames.push(Rename { from: u.name.clone(), to: r.name.clone() });
        }
        for (on, was, yes, no) in [
            (r.muted, u.muted, "Mute", "Unmute"),
            (r.bypassed, u.bypassed, "Bypass", "Stop bypassing"),
            (r.soloed, u.soloed, "Solo", "Unsolo"),
        ] {
            if on != was {
                hints.push(Hint {
                    order: module_order,
                    rank: 6,
                    text: format!("{} {owner}", if on { yes } else { no }),
                });
            }
        }
        if !r.voicing_fixed && r.voicing != u.voicing {
            hints.push(Hint {
                order: module_order,
                rank: 6,
                text: format!("Make {owner} play {}", voicing_words(r.voicing)),
            });
        }
        for setting in r.settings.iter().filter(|s| !s.unused) {
            if matches!(setting.value, SettingValue::Table { .. }) {
                continue;
            }
            let theirs = u.settings.iter().find(|s| s.name == setting.name);
            if theirs.is_none_or(|t| !same_setting(&t.value, &setting.value)) {
                hints.push(Hint {
                    order: order(&Key::Setting(r.id, setting.name.clone())),
                    rank: 3,
                    text: setting_hint(&owner, &setting.name, &setting.value),
                });
            }
        }
        for input in r.inputs.iter().filter(|i| i.used) {
            let theirs = u.inputs.iter().find(|i| i.name == input.name);
            if theirs.is_none_or(|t| !same(f64::from(t.rest), f64::from(input.rest))) {
                hints.push(Hint {
                    order: order(&Key::Rest(r.id, input.name.clone())),
                    rank: 4,
                    text: rest_hint(reference, r, &owner, input, input.rest),
                });
            }
        }
        if let Some(wanted) = stage.tables.get(&r.id) {
            let have = tables(u.id);
            if have.as_deref().is_none_or(|have| !same_frames(have, wanted)) {
                let commands = stage.table_commands.get(&r.id).map(Vec::as_slice).unwrap_or_default();
                hints.push(Hint { order: order(&Key::Table(r.id)), rank: 5, text: table_hint(&owner, commands) });
            }
        }
    }

    // Connections: the tutorial's that the player's patch lacks, or has otherwise, and theirs
    // that the tutorial does not have.
    let user_has: HashMap<Key, &Connection> =
        user.connections.iter().filter_map(|c| connection_key(user, c).map(|key| (key, c))).collect();
    let mut expected: HashSet<Key> = HashSet::new();
    for c in &reference.connections {
        let Some(key) = connection_key(reference, c) else { continue };
        let Key::Connection(from, output, to, input) = &key else { continue };
        let at = order(&key);
        let (from_module, to_module) = (show::module_by_id(reference, *from), show::module_by_id(reference, *to));
        // A modulation's own ends are said by making it.
        let own_end = |module: Option<&Module>| module.is_some_and(|m| m.modulation);
        let (Some(&f), Some(&t)) = (map.get(from), map.get(to)) else {
            // Between modules not there yet: what making them does is said by making them, so
            // only what the tutorial joins after.
            let made_at = |id: &u32| stage.made.get(id).map_or(0, |m| m.by);
            let later = at != usize::MAX && at > made_at(from).max(made_at(to));
            if later && !own_end(from_module) && !own_end(to_module) {
                hints.push(Hint {
                    order: at,
                    rank: 2,
                    text: format!(
                        "Connect {}'s {output} to {}{}'s {input}",
                        words.name(*from),
                        side_words(c.side),
                        words.name(*to)
                    ),
                });
            }
            continue;
        };
        let theirs = Key::Connection(f, output.clone(), t, input.clone());
        expected.insert(theirs.clone());
        let what = format!("the connection from {}'s {output} to {}'s {input}", words.name(*from), words.name(*to));
        match user_has.get(&theirs) {
            None => {
                if own_end(from_module) || own_end(to_module) {
                    continue;
                }
                hints.push(Hint {
                    order: at,
                    rank: 2,
                    text: format!(
                        "Connect {}'s {output} to {}{}'s {input}",
                        words.name(*from),
                        side_words(c.side),
                        words.name(*to)
                    ),
                });
            }
            Some(have) => {
                if have.side != c.side {
                    let side = match c.side {
                        Side::Both => "both sides",
                        Side::Left => "the left side alone",
                        Side::Right => "the right side alone",
                    };
                    hints.push(Hint { order: at, rank: 2, text: format!("Make {what} reach {side}") });
                }
                if have.combines != c.combines {
                    let how = match c.combines {
                        Combines::Adds => "add",
                        Combines::Multiplies => "multiply",
                    };
                    hints.push(Hint { order: at, rank: 2, text: format!("Make {what} {how}") });
                }
                if have.delayed != c.delayed {
                    let on = if c.delayed { "on" } else { "off" };
                    hints.push(Hint { order: at, rank: 2, text: format!("Turn the sample of delay on {what} {on}") });
                }
            }
        }
    }
    let matched_user: HashSet<u32> = map.values().copied().collect();
    let theirs_to_ours: HashMap<u32, u32> = map.iter().map(|(r, u)| (*u, *r)).collect();
    // The commands that make a module not there yet: what they took away is said by making it.
    let making: HashSet<usize> = reference
        .modules
        .iter()
        .filter(|r| !map.contains_key(&r.id))
        .filter_map(|r| stage.made.get(&r.id).map(|m| m.by))
        .collect();
    for c in &user.connections {
        let Some(key) = connection_key(user, c) else { continue };
        let Key::Connection(from, output, to, input) = &key else { continue };
        // A module to be removed takes its connections with it.
        if !matched_user.contains(from) || !matched_user.contains(to) || expected.contains(&key) {
            continue;
        }
        let modulation = |id: &u32| show::module_by_id(user, *id).is_some_and(|m| m.modulation);
        if modulation(from) || modulation(to) {
            // A modulation's own ends, where the modulation is the tutorial's, are its.
            continue;
        }
        let at = match (theirs_to_ours.get(from), theirs_to_ours.get(to)) {
            (Some(&f), Some(&t)) => order(&Key::Connection(f, output.clone(), t, input.clone())),
            _ => usize::MAX,
        };
        if making.contains(&at) {
            continue;
        }
        let name = |id: &u32| show::module_by_id(user, *id).map_or_else(String::new, |m| m.name.clone());
        hints.push(Hint {
            order: at,
            rank: 2,
            text: format!("Disconnect {}'s {output} from {}'s {input}", name(from), name(to)),
        });
    }
    for u in user.modules.iter().filter(|u| !u.core && !matched_user.contains(&u.id) && !spoken_for.contains(&u.id)) {
        let text = if u.modulation {
            format!("Remove {}", words.modulation(user, u, true))
        } else {
            format!("Remove {}", u.name)
        };
        hints.push(Hint { order: usize::MAX, rank: 0, text });
    }

    hints.sort_by_key(|hint| (hint.order, hint.rank));
    let mut seen = HashSet::new();
    let hints = hints.into_iter().map(|hint| hint.text).filter(|text| seen.insert(text.clone())).collect();
    Checked { step: 0, done: false, hints, renames }
}

fn table_hint(owner: &str, commands: &[String]) -> String {
    if commands.is_empty() {
        return format!("Make {owner}'s table the tutorial's");
    }
    let commands: Vec<String> = commands.iter().map(|c| c.strip_prefix("table ").unwrap_or(c).to_string()).collect();
    format!("Make {owner}'s table as the tutorial does, in the wavetable editor: {}", commands.join("; "))
}

// ── Testing ──

fn test(files: &[PathBuf]) -> Result<(), String> {
    let mut failed = 0;
    for file in files {
        let read = read(file).and_then(|tutorial| replay(&tutorial).map(|replay| (tutorial, replay)));
        let (tutorial, replay) = match read {
            Ok(read) => read,
            Err(error) => {
                println!("{}: {error}", file.display());
                failed += 1;
                continue;
            }
        };
        println!("{}", tutorial.title);
        for step in 1..=tutorial.steps.len() {
            let (begin, end) = (replay.begin(step)?, replay.end(step)?);
            let text = tutorial.lines.iter().find(|l| l.step == Some(step)).map_or("", |l| l.text.as_str());
            let short: String = text.chars().take(70).collect();
            println!("  step {step}: {short}");
            let mut begin_tables = |id| begin.tables.get(&id).cloned();
            let hints = check(&begin.patch, &mut begin_tables, end).hints;
            let changes = begin.text != end.text;
            if hints.is_empty() && changes {
                println!("    the step changes the patch, and the check sees nothing to do");
                failed += 1;
            }
            for hint in &hints {
                println!("    {hint}");
            }
            let mut end_tables = |id| end.tables.get(&id).cloned();
            let left = check(&end.patch, &mut end_tables, end).hints;
            if !left.is_empty() {
                println!("    its own patch does not check as done:");
                for hint in &left {
                    println!("      {hint}");
                }
                failed += 1;
            }
        }
    }
    if failed > 0 {
        return Err(format!("{failed} of the steps do not check as they should"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paragraph_before_commands_is_the_steps_text() {
        let tutorial = parse(
            "# Title\n\nOpening.\n\n## 1. First\n\nDo this.\nAnd this.\n\n```calmsynth\nset waves1 pitch 12\n```\n\n\
             A closing comment.\n\n```calmsynth\nrename waves1 osc\n```\n",
        );
        assert_eq!(tutorial.title, "Title");
        let lines: Vec<(&str, bool, Option<usize>)> =
            tutorial.lines.iter().map(|l| (l.text.as_str(), l.heading, l.step)).collect();
        assert_eq!(
            lines,
            [
                ("Title", true, None),
                ("Opening.", false, None),
                ("1. First", true, None),
                ("Do this. And this.", false, Some(1)),
                ("A closing comment.", false, Some(2)),
            ]
        );
        assert_eq!(tutorial.steps[0].commands, [(11, "set waves1 pitch 12".to_string())]);
        assert!(!tutorial.lines[3].starts);
        assert!(parse("Afresh.\n\n```calmsynth\nnew\n```\n").lines[0].starts);
    }

    #[test]
    fn a_heading_alone_before_commands_is_the_steps_text() {
        let tutorial = parse("## 1. First\n\n```calmsynth\nset waves1 pitch 12\n```\n");
        assert_eq!(tutorial.lines[0].text, "1. First");
        assert_eq!(tutorial.lines[0].step, Some(1));
    }

    #[test]
    fn commands_after_commands_have_a_line_made() {
        let tutorial =
            parse("Do this.\n\n```calmsynth\nset waves1 pitch 12\n```\n\n```calmsynth\nset waves1 pitch 7\n```\n");
        assert_eq!(tutorial.lines[1].text, "Step 2.");
        assert_eq!(tutorial.lines[1].step, Some(2));
    }

    /// A tutorial written into a factory of its own.
    fn factory(name: &str, text: &str) -> Tutorial {
        let root = std::env::temp_dir().join(format!("calmsynth-tutorial-{}-{name}", std::process::id()));
        std::fs::create_dir_all(root.join("tutorials").join("bass")).unwrap();
        let path = root.join("tutorials").join("bass").join("Test.md");
        std::fs::write(&path, text).unwrap();
        read(&path).unwrap()
    }

    /// A patch made by a player, by commands.
    fn played(lines: &[&str]) -> FileSession {
        let mut session = fresh();
        let quiet = app::QUIET.swap(true, std::sync::atomic::Ordering::Relaxed);
        for line in lines {
            let action = Line::try_parse_from(app::split_words(line).unwrap()).unwrap().action;
            app::edit(&mut session, action).unwrap();
        }
        app::QUIET.store(quiet, std::sync::atomic::Ordering::Relaxed);
        session
    }

    fn hints(session: &mut FileSession, stage: &Stage) -> Checked {
        let patch = session.patch();
        check(&patch, &mut |id| session.read_table(id, None).ok().map(|t| t.frames), stage)
    }

    const ENVELOPES: &str = "# Test\n\nAn envelope on the amplitude.\n\n```calmsynth\nnew\ninsert envelope free\n\
        rename \"free env1\" \"amp env\"\nmodulate \"amp env\" level \"voice sum\" amplitude 0 1\n\
        set \"amp env\" release 0.02\n```\n\nA filter, and its envelope.\n\n```calmsynth\n\
        insert \"diode ladder 24 dB\" before \"voice sum\" audio\nrename diode1 filter\nset filter cutoff 250\n\
        insert envelope free\nrename \"free env1\" \"filter env\"\nmodulate \"filter env\" level filter cutoff 0 2500\n\
        rename mod2 \"env mod\"\nset \"filter env\" sustain 0\n```\n";

    #[test]
    fn a_player_s_modules_are_found_by_what_they_do() {
        let tutorial = factory("found", ENVELOPES);
        let replay = replay(&tutorial).unwrap();
        // Both envelopes keep the names they were made with, made the other way round; the
        // filter's envelope goes too far.
        let mut session = played(&[
            "insert envelope free",
            "insert \"diode ladder 24 dB\" before \"voice sum\" audio",
            "set diode1 cutoff 250",
            "modulate \"free env1\" level diode1 cutoff 0 2000",
            "set \"free env1\" sustain 0",
            "insert envelope free",
            "modulate \"free env2\" level \"voice sum\" amplitude 0 1",
            "set \"free env2\" release 0.02",
        ]);
        let checked = hints(&mut session, replay.end(2).unwrap());
        assert_eq!(
            checked.hints,
            [
                "Rename free env2 to amp env",
                "Rename diode1 to filter",
                "Rename free env1 to filter env",
                "Set the maximum of the modulation from free env1's level to diode1's cutoff, in Hz, to 2500",
                "Rename the modulation from free env1's level to diode1's cutoff to env mod",
            ]
        );
        let renames: Vec<(&str, &str)> = checked.renames.iter().map(|r| (r.from.as_str(), r.to.as_str())).collect();
        assert_eq!(
            renames,
            [("free env2", "amp env"), ("diode1", "filter"), ("free env1", "filter env"), ("mod1", "env mod")]
        );
    }

    #[test]
    fn what_is_not_there_yet_is_said_in_the_tutorial_s_order() {
        let tutorial = factory("order", ENVELOPES);
        let replay = replay(&tutorial).unwrap();
        let mut session = fresh();
        let checked = hints(&mut session, replay.end(1).unwrap());
        assert_eq!(
            checked.hints,
            [
                "Insert a free envelope, and name it amp env",
                "Modulate voice sum's amplitude from amp env's level",
                "Set the minimum of the modulation from amp env's level to voice sum's amplitude to 0",
                "Set the maximum of the modulation from amp env's level to voice sum's amplitude to 1",
                "Set amp env's release, in seconds, to 0.02",
            ]
        );
        // The split connection an insert makes is the insert's to say.
        let mut session = FileSession::new(Path::new("x.calmsynth"), replay.end(1).unwrap().patch_document());
        let checked = hints(&mut session, replay.end(2).unwrap());
        assert_eq!(checked.hints[0], "Insert a diode ladder 24 dB before voice sum's audio, and name it filter");
        assert!(!checked.hints.iter().any(|hint| hint.starts_with("Disconnect")));
    }

    #[test]
    fn extras_come_last_and_a_step_s_own_patch_is_done() {
        let tutorial = factory("extras", ENVELOPES);
        let replay = replay(&tutorial).unwrap();
        let end = replay.end(1).unwrap();
        let mut session = FileSession::new(Path::new("x.calmsynth"), end.patch_document());
        assert!(hints(&mut session, end).hints.is_empty());
        let quiet = app::QUIET.swap(true, std::sync::atomic::Ordering::Relaxed);
        for line in ["set \"amp env\" release 0.0201", "insert macro free"] {
            let action = Line::try_parse_from(app::split_words(line).unwrap()).unwrap().action;
            app::edit(&mut session, action).unwrap();
        }
        app::QUIET.store(quiet, std::sync::atomic::Ordering::Relaxed);
        assert_eq!(
            hints(&mut session, end).hints,
            ["Set amp env's release, in seconds, to 0.02", "Remove free macro1"]
        );
    }

    #[test]
    fn markdown_marks_are_taken_out() {
        assert_eq!(
            plain("the `set` command, **twice**, as [the book](x.md) says"),
            "the set command, twice, as the book says"
        );
    }

    #[test]
    fn numbers_are_the_same_but_for_rounding() {
        assert!(same(2500.0, 2500.0 + 1e-3));
        assert!(!same(1.5, 1.5001));
        assert!(same(0.0, 0.0));
        assert!(!same(0.0, 0.001));
    }
}
