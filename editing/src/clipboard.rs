//! A module copied to a file and pasted from one (docs/controller/dialogs.md, section 4.1): a
//! patch file holding the module as it is, with what moves it, and saying which it is, so that
//! the file may be shared, and pasted into this patch, another instance's, or another player's.

use std::collections::BTreeMap;

use calmsynth_engine::gestures::{self, Insert};
use calmsynth_engine::modules::ControlType;
use calmsynth_engine::{Connection, Document, End, ModuleId};
use calmsynth_patchfile::SavedPatch;

use crate::flows;
use crate::graft::{Graft, Grafted, graft_into, takes_copies};

/// The module and, of a flow, everything within it.
fn whole(document: &Document, module: ModuleId) -> Vec<ModuleId> {
    let mut all = vec![module];
    all.extend(document.within(module));
    all
}

/// The patch a copied module's file holds: the module (a flow with everything within it),
/// everything that moves it (through modulations, straight into an input that is not for sound,
/// or as a metamodule), what moves those in turn, the core modules, and the connections among
/// them. Where its sound comes from and where anything it gives goes are the place's it is
/// pasted into, and are left behind.
pub fn copied(document: &Document, module: ModuleId, name: Option<&str>) -> Result<SavedPatch, String> {
    document.module(module).ok_or("there is no such module")?;
    if document.is_core(module) {
        return Err("a module every patch has is not copied".into());
    }
    if document.module(module).is_some_and(|spec| spec.is_modulation()) {
        return Err("a modulation is a connection's, and is not copied alone".into());
    }
    let own = whole(document, module);
    let mut kept = own.clone();
    let mut next = 0;
    while next < kept.len() {
        let at = kept[next];
        next += 1;
        let modulation = document.module(at).is_some_and(|spec| spec.is_modulation());
        let inputs = document.module(at).map(|spec| spec.inputs()).unwrap_or_default();
        let moving = document
            .connections()
            .map(|(_, c)| c)
            .filter(|c| c.to.module == at)
            .filter(|c| {
                modulation
                    || document.module(c.from.module).is_some_and(|spec| spec.is_modulation())
                    || inputs.get(c.to.port).is_some_and(|input| !input.audio)
            })
            .map(|c| c.from.module)
            .chain(document.governings().map(|(_, g)| g).filter(|g| g.to == at).map(|g| g.from));
        for source in moving.collect::<Vec<_>>() {
            if !document.is_core(source) {
                for one in whole(document, source) {
                    if !kept.contains(&one) {
                        kept.push(one);
                    }
                }
            }
        }
    }
    let mut alone = document.clone();
    // What the module gives to anything that does not come with it is left behind.
    let leaving: Vec<_> = alone
        .connections()
        .filter(|(_, c)| own.contains(&c.from.module) && !kept.contains(&c.to.module))
        .map(|(id, _)| id)
        .collect();
    for id in leaving {
        alone.disconnect(id).map_err(|e| e.to_string())?;
    }
    // A flow holding what comes, but not coming itself, is left.
    for &id in &kept {
        if alone.flow(id).is_some_and(|flow| !kept.contains(&flow)) {
            alone.set_flow(id, None).map_err(|e| e.to_string())?;
        }
    }
    let gone: Vec<ModuleId> =
        document.modules().map(|(id, _)| id).filter(|&id| !kept.contains(&id) && !document.is_core(id)).collect();
    for id in gone {
        if alone.module(id).is_some() {
            alone.remove(id).map_err(|e| e.to_string())?;
        }
    }
    loop {
        let idle: Vec<ModuleId> = alone
            .modules()
            .filter(|&(id, spec)| {
                spec.is_modulation()
                    && (!alone.connections().any(|(_, c)| c.from.module == id)
                        || !alone.connections().any(|(_, c)| c.to == id.port(0)))
            })
            .map(|(id, _)| id)
            .collect();
        if idle.is_empty() {
            break;
        }
        for id in idle {
            alone.remove(id).map_err(|e| e.to_string())?;
        }
    }
    let mut saved = calmsynth_patchfile::save(&alone, name);
    saved.copied = document.name(module).map(str::to_string);
    Ok(saved)
}

/// Writes a copied module's file ([`copied`]), named for the module.
pub fn copy_module(document: &Document, module: ModuleId, path: &str) -> Result<(), String> {
    let saved = copied(document, module, document.name(module))?;
    std::fs::write(path, calmsynth_patchfile::to_text(&saved)).map_err(|e| format!("could not write the file: {e}"))
}

/// A module of `document` that is the one `id` of `from`, by its name, kind, settings, rests,
/// and voicing: what moved a copied module, still here, which the copy is moved by too.
fn same_here(document: &Document, from: &Document, id: ModuleId) -> Option<ModuleId> {
    let spec = from.module(id)?;
    let (here, other) = document.modules().find(|&(here, _)| document.name(here) == from.name(id))?;
    let alike = other.name() == spec.name()
        && !from.is_flow(id)
        && format!("{:?}", other.settings()) == format!("{:?}", spec.settings())
        && document.rests_of(here) == from.rests_of(id)
        && document.voicing(here) == from.voicing(id)
        && document.tempo_synced(here) == from.tempo_synced(id)
        && document.stacked(here) == from.stacked(id);
    alike.then_some(here)
}

/// Pastes the module of a copied module's file where `place` says, as a module inserted there
/// is joined. What moved it moves the new one too: the same module here where one is still
/// alike, and otherwise brought from the file with it. The first line said is where it went
/// ([`where_pasted`]).
pub fn paste(document: &mut Document, saved: &SavedPatch, place: Insert) -> Result<Grafted, String> {
    let name = saved.copied.as_deref().ok_or("that file is a whole patch, not a copied module")?;
    let from = calmsynth_patchfile::load(saved)?;
    let module = from
        .modules()
        .find(|&(id, _)| from.name(id) == Some(name))
        .map(|(id, _)| id)
        .ok_or_else(|| format!("that file has no module called {name}"))?;
    let own = whole(&from, module);
    let flow = from.is_flow(module);
    let into = gestures::flow_for(document, place);
    // A flow goes in free, with all within it, and is joined by its sound controls; any other
    // module is joined as one inserted from a patch.
    let how = if flow { Insert::Free } else { place };
    let grafted = graft_into(document, &from, &own, Graft::Insert(how), Some(into))?;
    // Where each of the file's modules is here: those added so far, and the core modules.
    let mut here: BTreeMap<ModuleId, ModuleId> = grafted.added.clone();
    let new = here[&module];
    let mut through = grafted.through;
    if flow {
        through =
            calmsynth_engine::flows::interface(document, new).iter().any(|face| face.kind == ControlType::SoundIn);
        flows::join_flow(document, new, place)?;
    }
    let mut said = vec![where_pasted(document, place, through).to_string()];
    for (id, spec) in from.modules().filter(|(id, _)| from.is_core(*id)) {
        if let Some((core, _)) =
            document.modules().find(|&(core, other)| document.is_core(core) && other.name() == spec.name())
        {
            here.insert(id, core);
        }
    }
    let joined: Vec<ModuleId> = here.keys().copied().collect();
    // What moves it: found here, or brought.
    let mut found = Vec::new();
    for (id, spec) in from.modules() {
        if !spec.is_modulation()
            && !here.contains_key(&id)
            && let Some(same) = same_here(document, &from, id)
        {
            here.insert(id, same);
            found.push(id);
        }
    }
    // A modulation of what was found, and one of such a modulation, is there already, where it
    // is anywhere.
    let mut there: Vec<ModuleId> = found.clone();
    loop {
        let more: Vec<ModuleId> = from
            .modules()
            .filter(|&(id, spec)| {
                spec.is_modulation()
                    && !here.contains_key(&id)
                    && !there.contains(&id)
                    && from.connections().any(|(_, c)| c.from.module == id && there.contains(&c.to.module))
            })
            .map(|(id, _)| id)
            .collect();
        if more.is_empty() {
            break;
        }
        there.extend(more);
    }
    let brought: Vec<ModuleId> =
        from.modules().map(|(id, _)| id).filter(|id| !here.contains_key(id) && !there.contains(id)).collect();
    for id in brought {
        let added = add_copy(document, &from, id)?;
        let flow = from.flow(id).and_then(|flow| here.get(&flow).copied()).or(into);
        document.set_flow(added, flow).map_err(|e| e.to_string())?;
        here.insert(id, added);
    }
    // The connections of what moves it, as they were: those among the modules joined already,
    // and into what was found, are made.
    let connections: Vec<Connection> = from.connections().map(|(_, c)| c).collect();
    for c in connections {
        let made_already = joined.contains(&c.from.module) && joined.contains(&c.to.module);
        let into_the_place = from.is_core(c.from.module) && own.contains(&c.to.module);
        if made_already || into_the_place || found.contains(&c.to.module) {
            continue;
        }
        let map = |end: End| here.get(&end.module).map(|m| m.port(end.port));
        let (Some(a), Some(b)) = (map(c.from), map(c.to)) else { continue };
        match document.connect_side(a, b, c.side) {
            Ok(made) => {
                document.set_combines(made.id, c.combines).map_err(|e| e.to_string())?;
                if c.delayed && !made.delayed {
                    document.set_delayed(made.id, true).map_err(|e| e.to_string())?;
                }
            }
            Err(calmsynth_engine::EditError::AlreadyConnected) => {}
            Err(error) => {
                let name = |id| document.name(id).unwrap_or_default().to_string();
                said.push(format!("{} does not reach {}: {error}.", name(a.module), name(b.module)));
            }
        }
    }
    for (_, governing) in from.governings() {
        if let (Some(&a), Some(&b)) = (here.get(&governing.from), here.get(&governing.to))
            && own.contains(&governing.to)
            && !own.contains(&governing.from)
        {
            let _ = document.govern(a, b);
        }
    }
    Ok(Grafted { made: vec![new], said, through, added: BTreeMap::new() })
}

/// Where a module pasted went, as it is said, so that the rules are learnt (Rory, 6 December
/// 2026): "before" and "after" only where the sound now goes through it.
fn where_pasted(document: &Document, place: Insert, through: bool) -> &'static str {
    match place {
        Insert::Between(_) => "Pasted between",
        Insert::Beside(_) => "Pasted beside",
        Insert::Before(end) => {
            let sound = document
                .module(end.module)
                .and_then(|spec| spec.inputs().get(end.port).map(|input| input.audio))
                .unwrap_or(false);
            if !sound || takes_copies(document, end) {
                "Pasted as modulator"
            } else if through {
                "Pasted before"
            } else {
                "Pasted into"
            }
        }
        Insert::Leaving(_) if through => "Pasted after",
        Insert::Leaving(_) => "Pasted beside",
        Insert::Free => "Pasted",
    }
}

/// Adds a copy of a module of another patch, free, with its settings, rests, and voicing.
fn add_copy(document: &mut Document, from: &Document, id: ModuleId) -> Result<ModuleId, String> {
    let spec = from.spec(id).ok_or("that patch has no such module")?;
    let was = from.name(id).unwrap_or_default();
    let taken = document.modules().any(|(m, _)| document.name(m) == Some(was));
    let name = if spec.is_modulation() {
        document.first_free_name(spec.short_name())
    } else if taken {
        document.first_free_name(was.trim_end_matches(|c: char| c.is_ascii_digit()))
    } else {
        was.to_string()
    };
    let inputs = spec.inputs();
    let added = document.add_named(spec, name);
    if let Some(voicing) = from.voicing(id) {
        let _ = document.set_voicing(added, voicing);
    }
    if from.tempo_synced(id) == Some(true) {
        let _ = document.set_tempo_synced(added, true);
    }
    if from.stacked(id) > 1 {
        let _ = document.set_stacked(added, from.stacked(id));
    }
    for (port, input) in inputs.iter().enumerate() {
        let rest = from.rest_set(id.port(port)).unwrap_or(input.rest);
        document.set_rest(added.port(port), rest).map_err(|e| e.to_string())?;
    }
    Ok(added)
}
