//! Tidying a patch: the gains, pans, and dry wets that only trim a neighbour's sound are folded
//! into that neighbour's minimixer (docs/engine/minimixer.md), and those that do nothing are taken
//! out, the sound the same (docs/engine/tidy.md). The imports end with it (docs/cli/import.md,
//! section 2), so each makes a level the plain way, a gain where the synth it reads has a level,
//! and need not know what is on either side of it; the command line's `tidy` does it to any patch
//! file.
//!
//! A trim is a gain or a pan. Each one is tried three ways, in order, until nothing more changes:
//!
//! * **Out:** at rest and moved by nothing, it is removed, and what fed it is joined to where it
//!   went.
//! * **Up:** fed by one module's first output for sound and nothing else, that output feeding
//!   nothing else, its level becomes that module's minimixer's output amplitude and dB, or its pan
//!   the output pan; where its sound goes on into a dry wet's wet, the wet amplitude and dB, so
//!   that the dry wet may be folded after it. Into a gain or the voice sum, their own amplitude
//!   and dB.
//! * **Down:** feeding one module's first input for sound and nothing else, that input fed by
//!   nothing else, they become the minimixer's input amplitude, dB, and pan.
//!
//! And a dry wet whose wet is one module's whole sound and whose dry is what that module hears
//! becomes the module's minimixer's dry and wet amplitude.
//!
//! What moved the trim moves the input it became, by the same modulation. An input that already
//! does something takes a level on top of its own where the two multiply or add alike: amplitudes
//! where everything connected to both multiplies, dB where everything adds. Each fold is tried on
//! a copy of the patch and kept only where no other module's voicing changed by it and no
//! connection became delayed; a trim that is muted, soloed, bypassed, stacked, or has a minimixer
//! of its own in use is left alone, as is one whose neighbour is, but for a neighbour muted, which
//! is as silent either way. Nothing within a flow that came from a flow file is touched, so that
//! the flow stays what its file holds. A trim that nothing moves may be folded across a flow's
//! edge, a change of rate, or the sum of the voices, as a level that stays where it is put is the
//! same on either side of each; one that is moved is folded only into a neighbour played as it is,
//! the same voicing, flow, and rate, or, moved by nothing per voice, into a neighbour per voice
//! before it, each voice then taking the level the sum took.

use calmsynth_engine::minimixer::Role;
use calmsynth_engine::settings::SettingValue;
use calmsynth_engine::{Combines, Connection, ConnectionId, Document, End, Governs, ModuleId, Side};

/// How a level combines with another: amplitudes multiply, dB add, and a pan does neither.
#[derive(Clone, Copy, PartialEq)]
enum Law {
    Amplitude,
    Decibels,
    Pan,
}

/// One control of a trim: its own input, how it combines, and the minimixer's input that stands
/// for it after a module and before one.
struct Control {
    port: usize,
    law: Law,
    up: Role,
    down: Role,
}

impl Control {
    /// Where it does nothing.
    fn idle(&self) -> f32 {
        if self.law == Law::Amplitude { 1.0 } else { 0.0 }
    }
}

const GAIN: &str = "gain";
const PAN: &str = "pan";
const DRY_WET: &str = "dry wet";
const VOICE_SUM: &str = "summed voices";

/// The controls of a kind that is a trim; nothing for any other kind.
fn controls(kind: &str) -> Option<Vec<Control>> {
    match kind {
        GAIN => Some(vec![
            Control { port: 1, law: Law::Amplitude, up: Role::OutputAmplitude, down: Role::InputAmplitude },
            Control { port: 2, law: Law::Decibels, up: Role::OutputDb, down: Role::InputDb },
        ]),
        PAN => Some(vec![Control { port: 1, law: Law::Pan, up: Role::OutputPan, down: Role::InputPan }]),
        _ => None,
    }
}

fn kind(document: &Document, id: ModuleId) -> &'static str {
    document.module(id).map_or("", |spec| spec.name())
}

fn into(document: &Document, end: End) -> Vec<(ConnectionId, Connection)> {
    document.connections().filter(|(_, c)| c.to == end).collect()
}

fn out_of(document: &Document, end: End) -> Vec<(ConnectionId, Connection)> {
    document.connections().filter(|(_, c)| c.from == end).collect()
}

/// A connection of sound as `connect` makes one: to both sides, undelayed, adding.
fn plain(c: &Connection) -> bool {
    c.side == Side::Both && !c.delayed && c.combines == Combines::Adds
}

/// Whether a module is played as it is: not soloed, bypassed, or stacked, and not within a flow
/// that came from a file.
fn as_it_is(document: &Document, id: ModuleId) -> bool {
    !document.soloed(id) && !document.bypassed(id) && document.stacked(id) == 1 && !from_a_file(document, id)
}

/// Whether a module is within a flow that a flow file holds (docs/engine/flows.md, section 4).
fn from_a_file(document: &Document, id: ModuleId) -> bool {
    document.flows_around(id).into_iter().any(|flow| {
        document.settings(flow).iter().any(|setting| {
            setting.name == "file" && matches!(&setting.value, SettingValue::Text { text } if !text.trim().is_empty())
        })
    })
}

/// The metamodules that govern a module, in order, and whether each only changes its rate or its
/// time, which a level set once is the same within and without.
fn governors(document: &Document, id: ModuleId) -> (Vec<ModuleId>, bool) {
    let mut by: Vec<ModuleId> = document.governings().filter(|(_, g)| g.to == id).map(|(_, g)| g.from).collect();
    by.sort();
    let mild = by.iter().all(|&meta| {
        matches!(document.module(meta).and_then(|spec| spec.governs()), Some(Governs::Faster(_) | Governs::Time))
    });
    (by, mild)
}

/// Whether an input rests at `idle` and has nothing connected.
fn idle_at(document: &Document, end: End, idle: f32) -> bool {
    document.rest(end) == Some(idle) && into(document, end).is_empty()
}

/// What tells one patch's voicing from another's: which modules are per voice and whose voices
/// each is of, but for `gone`.
fn voicing_of(document: &Document, gone: ModuleId) -> Vec<(ModuleId, bool, Option<ModuleId>)> {
    let per_voice = document.per_voice();
    document
        .modules()
        .filter(|&(id, _)| id != gone)
        .map(|(id, _)| (id, per_voice.contains(&id), document.group_of(id)))
        .collect()
}

/// Keeps a trial where the rest of the patch is voiced as it was.
fn keep(document: &mut Document, trial: Document, gone: ModuleId) -> bool {
    if voicing_of(document, gone) != voicing_of(&trial, gone) {
        return false;
    }
    *document = trial;
    true
}

/// Moves what an input does onto another, in a copy of the patch: the rest, and what is connected.
/// Onto one that does nothing it goes as it is; onto one that does something, on top of it, where
/// the two combine by the law (see the top).
fn carry(document: &Document, trial: &mut Document, from: End, to: End, law: Law) -> bool {
    let idle = if law == Law::Amplitude { 1.0 } else { 0.0 };
    let (Some(mine), Some(theirs)) = (document.rest(from), document.rest(to)) else { return false };
    let coming = into(document, from);
    let rest = if idle_at(document, to, idle) {
        mine
    } else {
        let all =
            |combines: Combines| coming.iter().chain(into(document, to).iter()).all(|(_, c)| c.combines == combines);
        match law {
            Law::Amplitude if all(Combines::Multiplies) => mine * theirs,
            Law::Decibels if all(Combines::Adds) => mine + theirs,
            _ => return false,
        }
    };
    if trial.set_rest(to, rest).is_err() {
        return false;
    }
    let changes: Vec<_> = coming.into_iter().map(|(id, c)| (id, c.from, to, c.side)).collect();
    matches!(trial.reroute(&changes), Ok(delayed) if delayed.is_empty())
}

/// Whether what moves the inputs `moved` of `id` may move inputs of `onto` instead: nothing moves
/// them, or the two are played alike, or `onto` is per voice before a module for all voices that
/// nothing per voice moves.
fn alike(document: &Document, id: ModuleId, moved: &[End], onto: ModuleId, up: bool) -> bool {
    let (mine, mild) = governors(document, id);
    let (theirs, their_mild) = governors(document, onto);
    let movers: Vec<ModuleId> = moved.iter().flat_map(|&end| into(document, end)).map(|(_, c)| c.from.module).collect();
    if movers.is_empty() {
        return mild && their_mild;
    }
    let per_voice = document.per_voice();
    let same_voices =
        per_voice.contains(&id) == per_voice.contains(&onto) && document.group_of(id) == document.group_of(onto);
    let summed_after =
        up && !per_voice.contains(&id) && per_voice.contains(&onto) && !movers.iter().any(|m| per_voice.contains(m));
    mine == theirs
        && (same_voices || summed_after)
        && document.flow(id) == document.flow(onto)
        && document.zone_factor(id) == document.zone_factor(onto)
}

/// Whether a module may take a trim: played as it is, and not one every patch has, but for the
/// voice sum, which is a gain.
fn takes(document: &Document, onto: ModuleId) -> bool {
    as_it_is(document, onto) && (!document.is_core(onto) || kind(document, onto) == VOICE_SUM)
}

/// The port a module's levels are of: a gain's or the voice sum's sound, and otherwise the
/// first output for sound (`output`) or input for sound that its minimixer works on.
fn sound_port(document: &Document, id: ModuleId, output: bool) -> Option<usize> {
    let theirs = kind(document, id);
    if theirs == GAIN || theirs == VOICE_SUM {
        return Some(0);
    }
    let shape = document.module(id)?.minimixer()?;
    if output { shape.output.map(|(port, _)| port) } else { shape.input.map(|(port, _)| port) }
}

/// A trim as the patch has it.
struct Trim {
    id: ModuleId,
    controls: Vec<Control>,
    arriving: Vec<(ConnectionId, Connection)>,
    leaving: Vec<(ConnectionId, Connection)>,
}

/// Takes a module out of a copy of the patch and joins what `arriving` brought to where `leaving`
/// went; false where a join could not be made as it was.
fn take_out(
    trial: &mut Document,
    id: ModuleId,
    arriving: &[(ConnectionId, Connection)],
    leaving: &[(ConnectionId, Connection)],
) -> bool {
    if trial.remove(id).is_err() {
        return false;
    }
    for (_, came) in arriving {
        for (_, went) in leaving {
            match trial.connect_side(came.from, went.to, went.side) {
                // A cycle closed where none was is another patch.
                Ok(made) if !made.delayed => {
                    if trial.set_combines(made.id, went.combines).is_err() {
                        return false;
                    }
                }
                _ => return false,
            }
        }
    }
    true
}

/// Whether a module is one whose own minimixer and state leave it free to be folded away.
fn free(document: &Document, id: ModuleId) -> bool {
    as_it_is(document, id) && !document.muted(id) && document.minimixer_in_use(id).is_none() && !document.is_core(id)
}

impl Trim {
    fn read(document: &Document, id: ModuleId) -> Option<Trim> {
        let controls = controls(kind(document, id))?;
        if !free(document, id) {
            return None;
        }
        let arriving = into(document, id.port(0));
        let leaving = out_of(document, id.port(0));
        // A side or a delay is not carried through a join, nor a sound that multiplies its way in.
        if arriving.iter().any(|(_, c)| !plain(c)) || leaving.iter().any(|(_, c)| c.side != Side::Both || c.delayed) {
            return None;
        }
        Some(Trim { id, controls, arriving, leaving })
    }

    /// Whether a control does something: rests away from where it does nothing, or is moved.
    fn active(&self, document: &Document, control: &Control) -> bool {
        !idle_at(document, self.id.port(control.port), control.idle())
    }

    fn ends(&self) -> Vec<End> {
        self.controls.iter().map(|control| self.id.port(control.port)).collect()
    }

    /// The input of `onto` that a control becomes: its own amplitude or dB where it is a gain or
    /// the voice sum, the minimixer's wet where the trim's sound goes on into a dry wet's wet,
    /// and otherwise the minimixer's output or input.
    fn becomes(&self, document: &Document, control: &Control, onto: ModuleId, up: bool) -> Option<usize> {
        let theirs = kind(document, onto);
        if control.law != Law::Pan && (theirs == GAIN || theirs == VOICE_SUM) {
            return Some(control.port);
        }
        let shape = document.module(onto)?.minimixer()?;
        if !up {
            return shape.port(control.down);
        }
        let into_a_wet =
            matches!(self.leaving[..], [(_, went)] if went.to.port == 1 && kind(document, went.to.module) == DRY_WET);
        let wet = match control.law {
            Law::Amplitude => shape.port(Role::WetAmplitude),
            Law::Decibels => shape.port(Role::WetDb),
            Law::Pan => None,
        };
        let dry_idle = [Role::DryAmplitude, Role::DryDb]
            .into_iter()
            .filter_map(|role| shape.port(role))
            .all(|port| idle_at(document, onto.port(port), 0.0));
        match wet {
            Some(port) if into_a_wet && dry_idle => Some(port),
            _ => shape.port(control.up),
        }
    }

    /// Moves each control that does something onto `onto`, in a copy of the patch.
    fn fold(&self, document: &Document, trial: &mut Document, onto: ModuleId, up: bool) -> bool {
        self.controls.iter().filter(|control| self.active(document, control)).all(|control| {
            self.becomes(document, control, onto, up)
                .is_some_and(|port| carry(document, trial, self.id.port(control.port), onto.port(port), control.law))
        })
    }
}

fn out(document: &mut Document, id: ModuleId) -> bool {
    let Some(trim) = Trim::read(document, id) else { return false };
    if trim.controls.iter().any(|control| trim.active(document, control)) || !governors(document, id).1 {
        return false;
    }
    if trim.arriving.is_empty() || trim.leaving.is_empty() {
        return false;
    }
    // Two sounds added and then multiplying an input are not each multiplying it.
    if trim.arriving.len() > 1 && trim.leaving.iter().any(|(_, c)| c.combines != Combines::Adds) {
        return false;
    }
    let mut trial = document.clone();
    take_out(&mut trial, id, &trim.arriving, &trim.leaving) && keep(document, trial, id)
}

fn up(document: &mut Document, id: ModuleId) -> bool {
    let Some(trim) = Trim::read(document, id) else { return false };
    let [(_, came)] = trim.arriving[..] else { return false };
    let onto = came.from.module;
    let first = sound_port(document, onto, true);
    if onto == id
        || first != Some(came.from.port)
        || out_of(document, came.from).len() != 1
        || trim.leaving.is_empty()
        || !takes(document, onto)
        || !alike(document, id, &trim.ends(), onto, true)
    {
        return false;
    }
    let mut trial = document.clone();
    trim.fold(document, &mut trial, onto, true)
        && take_out(&mut trial, id, &trim.arriving, &trim.leaving)
        && keep(document, trial, id)
}

fn down(document: &mut Document, id: ModuleId) -> bool {
    let Some(trim) = Trim::read(document, id) else { return false };
    let [(_, went)] = trim.leaving[..] else { return false };
    let onto = went.to.module;
    let Some(spec) = document.module(onto) else { return false };
    let first = sound_port(document, onto, false);
    if onto == id
        || first != Some(went.to.port)
        || !plain(&went)
        || into(document, went.to).len() != 1
        || trim.arriving.is_empty()
        || !takes(document, onto)
        || !alike(document, id, &trim.ends(), onto, false)
    {
        return false;
    }
    // The dry is the sound before the input's gain, and auto gain undoes that gain: with either in
    // use the input's gain is not a gain before the module.
    if let Some(shape) = spec.minimixer() {
        let idle = [(Role::DryAmplitude, 0.0), (Role::DryDb, 0.0), (Role::AutoGain, 0.0)]
            .into_iter()
            .filter_map(|(role, idle)| shape.port(role).map(|port| (port, idle)))
            .all(|(port, idle)| idle_at(document, onto.port(port), idle));
        if !idle {
            return false;
        }
    }
    let mut trial = document.clone();
    trim.fold(document, &mut trial, onto, false)
        && take_out(&mut trial, id, &trim.arriving, &trim.leaving)
        && keep(document, trial, id)
}

/// A dry wet folded into the module whose sound is its wet: the module it went into, where it did.
fn mix(document: &mut Document, id: ModuleId) -> Option<ModuleId> {
    if kind(document, id) != DRY_WET || !free(document, id) {
        return None;
    }
    let (dry, wet) = (into(document, id.port(0)), into(document, id.port(1)));
    let leaving = out_of(document, id.port(0));
    let [(_, came)] = wet[..] else { return None };
    let onto = came.from.module;
    let shape = document.module(onto)?.minimixer()?;
    let (heard, _) = shape.input?;
    let hears = into(document, onto.port(heard));
    // The minimixer's dry is what its module hears, before the input's gain.
    let mut dry_from: Vec<(u32, usize)> = dry.iter().map(|(_, c)| (c.from.module.number(), c.from.port)).collect();
    let mut heard_from: Vec<(u32, usize)> = hears.iter().map(|(_, c)| (c.from.module.number(), c.from.port)).collect();
    dry_from.sort();
    heard_from.sort();
    let levels = [id.port(2), id.port(3)];
    if onto == id
        || shape.output.map(|(port, _)| port) != Some(came.from.port)
        || out_of(document, came.from).len() != 1
        || dry.iter().chain(&wet).chain(&hears).any(|(_, c)| !plain(c))
        || leaving.iter().any(|(_, c)| c.side != Side::Both || c.delayed)
        || leaving.is_empty()
        || dry_from != heard_from
        || dry_from.windows(2).any(|pair| pair[0] == pair[1])
        // Muted, its dry would be silent too, where the dry wet's went on.
        || document.muted(onto)
        || !takes(document, onto)
        || document.is_core(onto)
        || !alike(document, id, &levels, onto, true)
    {
        return None;
    }
    // What comes after the mix is not in the wet: the output's gain and pan, and auto gain.
    let after_idle =
        [(Role::OutputAmplitude, 1.0), (Role::OutputDb, 0.0), (Role::OutputPan, 0.0), (Role::AutoGain, 0.0)]
            .into_iter()
            .filter_map(|(role, idle)| shape.port(role).map(|port| (port, idle)))
            .all(|(port, idle)| idle_at(document, onto.port(port), idle));
    let (dry_port, wet_port) = (shape.port(Role::DryAmplitude)?, shape.port(Role::WetAmplitude)?);
    if !after_idle || !idle_at(document, onto.port(dry_port), 0.0) {
        return None;
    }
    let mut trial = document.clone();
    // The dry's level adds, as the minimixer's dry does; the wet's goes on top of what is there.
    let (Some(dry_level), Some(wet_level)) = (document.rest(levels[0]), document.rest(levels[1])) else { return None };
    if trial.set_rest(onto.port(dry_port), dry_level).is_err() {
        return None;
    }
    let changes: Vec<_> =
        into(document, levels[0]).into_iter().map(|(id, c)| (id, c.from, onto.port(dry_port), c.side)).collect();
    if !matches!(trial.reroute(&changes), Ok(delayed) if delayed.is_empty()) {
        return None;
    }
    // A wet level that adds what is connected to it cannot go on top of an amplitude that is
    // moved, nor under one; a wet level at rest multiplies it.
    let wet_to = onto.port(wet_port);
    if idle_at(document, wet_to, 1.0) {
        if !carry(document, &mut trial, levels[1], wet_to, Law::Amplitude) {
            return None;
        }
    } else if into(document, levels[1]).is_empty()
        && into(document, wet_to).iter().all(|(_, c)| c.combines == Combines::Multiplies)
    {
        let theirs = document.rest(wet_to)?;
        if trial.set_rest(wet_to, theirs * wet_level).is_err() {
            return None;
        }
    } else {
        return None;
    }
    for (connection, _) in &dry {
        if trial.disconnect(*connection).is_err() {
            return None;
        }
    }
    (take_out(&mut trial, id, &wet, &leaving) && keep(document, trial, id)).then_some(onto)
}

/// Tidies the patch, and says what was done, a line to each module gone: "Osc A volume: folded
/// into Osc A, after it.".
pub fn tidy(document: &mut Document) -> Vec<String> {
    let mut said = Vec::new();
    let name = |document: &Document, id: ModuleId| document.name(id).unwrap_or("a module").to_string();
    loop {
        let trims: Vec<ModuleId> =
            document.modules().filter(|(_, spec)| controls(spec.name()).is_some()).map(|(id, _)| id).collect();
        let mut changed = false;
        // Out first, everywhere, so that a sum gone leaves its neighbours next to one another.
        for &id in &trims {
            let called = name(document, id);
            if out(document, id) {
                said.push(format!("{called}: at rest, taken out."));
                changed = true;
            }
        }
        if changed {
            continue;
        }
        for &id in &trims {
            let called = name(document, id);
            let neighbour = |document: &Document, up: bool| {
                let end = id.port(0);
                let other = if up {
                    into(document, end).first().map(|(_, c)| c.from.module)
                } else {
                    out_of(document, end).first().map(|(_, c)| c.to.module)
                };
                other.map(|other| name(document, other)).unwrap_or_default()
            };
            let (above, below) = (neighbour(document, true), neighbour(document, false));
            if up(document, id) {
                said.push(format!("{called}: folded into {above}, after it."));
                changed = true;
            } else if down(document, id) {
                said.push(format!("{called}: folded into {below}, before it."));
                changed = true;
            }
        }
        if changed {
            continue;
        }
        let mixes: Vec<ModuleId> =
            document.modules().filter(|(_, spec)| spec.name() == DRY_WET).map(|(id, _)| id).collect();
        for id in mixes {
            let called = name(document, id);
            if let Some(onto) = mix(document, id) {
                said.push(format!("{called}: folded into {}, its dry and wet.", name(document, onto)));
                changed = true;
            }
        }
        if !changed {
            return said;
        }
    }
}
