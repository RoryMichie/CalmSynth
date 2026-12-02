//! A Surge XT patch, as the patch module reads it, made into a CalmSynth patch: the steps that
//! build it on the saw patch (calmsynth_steps::Step, each one of the command line's own edits), and
//! a report of what was made of each part and what was stood in for or left out.
//! docs/cli/import-surge.md says what is made; docs/surge.md, sections 5 and 6, the plan.
//!
//! One scene alone is made straight in the patch, its note the patch's and its voices summed by
//! the patch's voice sum (`alone`); two are each a flow with voices of its own ("Scene A"), summed
//! where the scene's sound leaves its flow. Either way the note has Surge's polyphony, glide, and
//! bend range, and an oversampler at 2x ("A Oversampler") governs the oscillators, the mixer's
//! gains, and the filter block, as Surge runs them at twice the host's rate, the scene's envelopes
//! and LFOs beside them. After the voices come the scene's low cut and hard clip, its inserts, and
//! the mix, with the sends, the global effects, the master volume, and the master hard clip.
//!
//! Every level is made as a gain where Surge has one, and the last step tidies the patch
//! (calmsynth_editing::tidy, docs/engine/tidy.md), which folds each into the minimixer of the
//! module it trims and takes out those at rest.
//!
//! Every parameter that an input stands for is a `Target`: the module, the input, and how Surge's
//! value becomes the input's (`Conv`). Rests are set through it, and so is every routing
//! (modulation.rs): where the conversion is a straight line, a modulation adds the depth through
//! it; where it bends, a function between the source and the input makes the bend exact.

mod effects;
mod lfo;
mod modulation;
mod oscillators;

use crate::patch::{Param, Patch};
use calmsynth_steps::Step;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub use calmsynth_steps::number;

/// A number as a formula has it: to seven figures, all a Surge parameter's float holds, so that
/// 0.08571399748325348 is 0.085714.
pub fn figures(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return number(v);
    }
    let scale = 10f64.powi(6 - v.abs().log10().floor() as i32);
    number((v * scale).round() / scale)
}

/// `a + c x` as a formula has it, with nothing that does nothing: "x", "0.5 * x", "0.2 - 3 * x".
pub fn line(a: f64, c: f64) -> String {
    let (a, c) = (figures(a).parse::<f64>().unwrap_or(a), figures(c).parse::<f64>().unwrap_or(c));
    let slope = match c.abs() {
        0.0 => String::new(),
        1.0 => "x".to_string(),
        steep => format!("{} * x", figures(steep)),
    };
    match (a == 0.0, slope.is_empty(), c < 0.0) {
        (_, true, _) => figures(a),
        (true, false, false) => slope,
        (true, false, true) => format!("-{slope}"),
        (false, false, false) => format!("{} + {slope}", figures(a)),
        (false, false, true) => format!("{} - {slope}", figures(a)),
    }
}

/// Where Surge keeps its wavetables, and a folder for the files an import writes.
pub struct Places {
    /// Folders a wavetable is looked for in by its name, in order.
    pub tables: Vec<PathBuf>,
    pub scratch: PathBuf,
}

impl Places {
    /// Surge's folders as it is installed (C:\ProgramData\Surge XT), beside a portable Surge's
    /// CLAP (SURGE_CLAP's SurgeXTData), and a checkout of Surge's source (CalmComputersCentral's
    /// repos\surge), each that is there; and a scratch folder.
    pub fn usual(scratch: PathBuf) -> Places {
        let mut roots = Vec::new();
        if let Some(clap) = std::env::var_os("SURGE_CLAP") {
            if let Some(folder) = Path::new(&clap).parent() {
                roots.push(folder.join("SurgeXTData"));
            }
        }
        let program_data =
            std::env::var_os("PROGRAMDATA").map(PathBuf::from).unwrap_or_else(|| "C:\\ProgramData".into());
        roots.push(program_data.join("Surge XT"));
        roots.push(PathBuf::from(r"C:\CalmComputersCentral\repos\surge\resources\data"));
        let mut tables = Vec::new();
        for root in roots {
            for sub in ["wavetables", "wavetables_3rdparty"] {
                let folder = root.join(sub);
                if folder.is_dir() {
                    tables.push(folder);
                }
            }
        }
        Places { tables, scratch }
    }
}

pub struct Import {
    /// The batch, a command to a line: the steps as the command line writes them.
    pub batch: Vec<String>,
    pub steps: Vec<Step>,
    pub report: Vec<String>,
    /// The macros' values in the patch, by number from 1, which a patch file does not keep.
    pub macros: Vec<(usize, f32, String)>,
}

/// How a Surge parameter's value becomes an input's: `natural(v)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Conv {
    /// scale v + offset.
    Line(f64, f64),
    /// 2^(scale v): log2 seconds to seconds, a rate to hertz.
    Exp2(f64),
    /// Semitones from 440 Hz to hertz.
    Hertz,
    /// Surge's amp_to_linear, v^3, held at 0 below.
    Cube,
    /// Decibels to a gain.
    Gain,
}

impl Conv {
    pub fn natural(self, v: f64) -> f64 {
        match self {
            Conv::Line(scale, offset) => scale * v + offset,
            Conv::Exp2(scale) => (scale * v).exp2(),
            Conv::Hertz => 440.0 * (v / 12.0).exp2(),
            Conv::Cube => v.max(0.0).powi(3),
            Conv::Gain => 10f64.powf(v / 20.0),
        }
    }

    /// The input's change for a change of Surge's value by d, multiplying where the
    /// conversion bends: a formula of `u`, Surge's change, for a function to work out.
    fn ratio_formula(self, rest: f64) -> Option<String> {
        match self {
            Conv::Line(..) => None,
            Conv::Exp2(scale) if scale == 1.0 => Some("2 ^ (u)".into()),
            Conv::Exp2(scale) => Some(format!("2 ^ ({} * (u))", figures(scale))),
            Conv::Hertz => Some("2 ^ ((u) / 12)".into()),
            Conv::Gain => Some("10 ^ ((u) / 20)".into()),
            Conv::Cube if rest > 1e-6 => Some(format!("(max({} + (u), 0) / {}) ^ 3", figures(rest), figures(rest))),
            Conv::Cube => None,
        }
    }

    fn ratio(self, rest: f64, u: f64) -> f64 {
        match self {
            Conv::Line(..) => 1.0,
            Conv::Exp2(scale) => (scale * u).exp2(),
            Conv::Hertz => (u / 12.0).exp2(),
            Conv::Gain => 10f64.powf(u / 20.0),
            Conv::Cube => ((rest + u).max(0.0) / rest).powi(3),
        }
    }
}

/// An input a Surge parameter sets, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub module: String,
    pub input: String,
    pub conv: Conv,
    /// Added to Surge's value before the conversion, as an oscillator's pitch takes the scene's.
    pub base: f64,
    /// Where Surge's DSP holds the value as modulated, in Surge's units before the base, where it
    /// holds it at all: the routings' curves hold the sum there before converting.
    pub hold: Option<(f64, f64)>,
}

/// The place of a parameter in `Patch::params`, by streaming name.
pub fn index(name: &str) -> usize {
    crate::patch::param_index(name).unwrap_or_else(|| panic!("no Surge parameter {name}"))
}

/// A choice setting's option by its index, as a module of `kind` offers it once the settings
/// `before` (each a choice by its index) are made: the names the command line takes.
pub fn option(kind: &str, before: &[(&str, usize)], setting: &str, chosen: usize) -> String {
    use calmsynth_engine::settings::{SettingChange, SettingValue};
    let Some(entry) = calmsynth_engine::kinds::entry(kind) else { return chosen.to_string() };
    let mut spec = entry.make();
    for &(name, at) in before {
        if let Ok(changed) = spec.with_setting(name, &SettingChange::Choice(at)) {
            spec = changed;
        }
    }
    spec.settings()
        .into_iter()
        .find(|s| s.name == setting)
        .and_then(|s| match s.value {
            SettingValue::Choice { options, .. } => options.get(chosen.min(options.len().saturating_sub(1))).copied(),
            _ => None,
        })
        .map(str::to_string)
        .unwrap_or_else(|| chosen.to_string())
}

/// What the import builds as it goes.
pub(crate) struct Builder<'a> {
    pub patch: &'a Patch,
    pub places: &'a Places,
    pub steps: Vec<Step>,
    pub report: Vec<String>,
    names: BTreeSet<String>,
    /// Every input a parameter sets, by the parameter's place.
    pub targets: BTreeMap<usize, Vec<Target>>,
    /// Each scene made: its flow where it has one, its oversampler, and its note.
    pub scenes: [Option<SceneMade>; 2],
    /// The modulators made for routings, by a key of their source: (module, output).
    pub sources: BTreeMap<String, (String, String)>,
    /// Wavetables written for the oscillators, counted.
    pub written: usize,
    /// The oscillators made that take FM.
    pub fm_capable: BTreeSet<String>,
    /// Whether one scene alone plays, made straight in the patch with the patch's own note and
    /// voice sum, with no flow (`alone`).
    pub alone: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct SceneMade {
    pub letter: char,
    /// The scene's flow, of its own voices, where two scenes play; one scene alone is the patch.
    pub flow: Option<String>,
    /// The oversampler that governs what Surge runs at twice the rate.
    pub over: String,
    pub note: String,
}

impl SceneMade {
    /// A module of this scene's called so: "A Osc 1".
    pub fn name(&self, part: &str) -> String {
        format!("{} {part}", self.letter)
    }

    /// The flow a module of the scene's is made in, where it has one.
    pub fn within(&self) -> Option<&str> {
        self.flow.as_deref()
    }
}

impl<'a> Builder<'a> {
    pub fn step(&mut self, step: Step) {
        self.steps.push(step);
    }

    pub fn say(&mut self, s: impl Into<String>) {
        self.report.push(s.into());
    }

    pub fn taken(&self, name: &str) -> bool {
        self.names.contains(&name.to_lowercase())
    }

    /// Inserts a module, into a flow where one is named.
    pub fn add(&mut self, kind: &str, name: &str, flow: Option<&str>) {
        let step = match flow {
            Some(flow) => Step::InsertInto { kind: kind.into(), name: name.into(), flow: flow.into() },
            None => Step::Insert { kind: kind.into(), name: name.into() },
        };
        self.step(step);
        self.names.insert(name.to_lowercase());
    }

    /// Inserts a module of a scene's voice that Surge runs at twice the host's rate, an oscillator,
    /// a ring, the noise, a mixer's gain, or the filter block: governed by the scene's oversampler.
    pub fn add_fast(&mut self, kind: &str, name: &str, made: &SceneMade) {
        self.add(kind, name, made.within());
        self.connect(&made.over, "meta", name, "meta");
    }

    pub fn voicing(&mut self, module: &str, per_voice: bool) {
        self.step(Step::Voicing { module: module.into(), per_voice });
    }

    pub fn set(&mut self, module: &str, input: &str, v: f64) {
        self.step(Step::Set { module: module.into(), input: input.into(), value: v });
    }

    pub fn setting(&mut self, module: &str, setting: &str, v: &str) {
        self.step(Step::Setting { module: module.into(), setting: setting.into(), value: v.into() });
    }

    pub fn connect(&mut self, from: &str, out: &str, to: &str, input: &str) {
        self.step(Step::Connect { from: from.into(), output: out.into(), to: to.into(), input: input.into() });
    }

    #[allow(clippy::too_many_arguments)]
    pub fn modulate(&mut self, from: &str, out: &str, to: &str, input: &str, lo: f64, hi: f64, name: &str) {
        self.step(Step::Modulate {
            from: from.into(),
            output: out.into(),
            to: to.into(),
            input: input.into(),
            minimum: lo,
            maximum: hi,
            name: name.into(),
        });
        self.names.insert(name.to_lowercase());
    }

    /// A name not yet taken, from a stem: the stem, or "stem 2", "stem 3".
    pub fn fresh(&self, stem: &str) -> String {
        if !self.taken(stem) {
            return stem.to_string();
        }
        (2..).map(|k| format!("{stem} {k}")).find(|n| !self.taken(n)).expect("a free name")
    }

    /// The parameter by streaming name.
    pub fn p(&self, name: &str) -> &'a Param {
        &self.patch.params[index(name)]
    }

    /// Sets an input from a parameter, and keeps it as the parameter's target for routings.
    pub fn target(&mut self, param: &str, module: &str, input: &str, conv: Conv) {
        self.target_from(param, module, input, conv, 0.0);
    }

    /// As `target`, Surge's value taken with `base` added before the conversion.
    pub fn target_from(&mut self, param: &str, module: &str, input: &str, conv: Conv, base: f64) {
        let v = self.p(param).value.f() as f64;
        self.set(module, input, conv.natural(v + base));
        self.mark(param, module, input, conv, base);
    }

    /// Keeps an input as a parameter's target, its rest set otherwise.
    pub fn mark(&mut self, param: &str, module: &str, input: &str, conv: Conv, base: f64) {
        self.targets.entry(index(param)).or_default().push(Target {
            module: module.into(),
            input: input.into(),
            conv,
            base,
            hold: None,
        });
    }

    /// Holds a parameter's last target where Surge's DSP holds its value as modulated.
    pub fn hold(&mut self, param: &str, lo: f64, hi: f64) {
        if let Some(t) = self.targets.get_mut(&index(param)).and_then(|t| t.last_mut()) {
            t.hold = Some((lo, hi));
        }
    }
}

/// Makes the steps and report for a patch.
pub fn import(patch: &Patch, places: &Places) -> Import {
    let mut b = Builder {
        patch,
        places,
        steps: Vec::new(),
        report: Vec::new(),
        names: ["note", "voice sum", "master", "midi notes"].iter().map(|s| s.to_string()).collect(),
        targets: BTreeMap::new(),
        scenes: [None, None],
        sources: BTreeMap::new(),
        written: 0,
        fm_capable: BTreeSet::new(),
        alone: alone(patch),
    };
    b.build();
    // Surge keeps a bipolar macro's value as what it gives out, -1 to 1 (it saves the target and
    // loads by `init`, not `set_target01`); ours is the host's 0 to 1, given out as 2 v - 1.
    // Read as the host's, Hat Open's Pananorama at 0.0016 was -1, its conditioner hard left.
    let host = |m: usize| {
        let v = patch.macros[m].value;
        if patch.macros[m].bipolar { (v + 1.0) / 2.0 } else { v }
    };
    let macros = (0..8)
        .map(|m| (m + 1, host(m), patch.macros[m].label.clone()))
        // A bipolar macro left unset sits in the middle, 0.5, so even one at 0 is set.
        .filter(|(m, v, _)| *v != 0.0 || patch.macros[m - 1].bipolar)
        .collect();
    let batch = b.steps.iter().map(Step::line).collect();
    Import { batch, steps: b.steps, report: b.report, macros }
}

/// The module made for a voice (0 to 5) or scene (6 to 11) LFO of a scene, made the first time
/// a routing asks for it: None where it cannot be made.
pub(crate) fn lfo_source(b: &mut Builder, s: usize, made: &SceneMade, lfo: usize) -> Option<String> {
    lfo::make(b, s, made, lfo)
}

/// A MIDI key by name, middle C (60) C4.
fn key_name(key: i32) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    format!("{}{}", NAMES[key.rem_euclid(12) as usize], key.div_euclid(12) - 1)
}

/// The scenes a patch plays, by its scene mode: the active scene alone, or both.
pub fn scenes_played(patch: &Patch) -> Vec<usize> {
    let mode = patch.param("scenemode").map_or(0, |p| p.value.i());
    let active = patch.param("scene_active").map_or(0, |p| p.value.i()).clamp(0, 1) as usize;
    match mode {
        0 => vec![active],
        _ => vec![0, 1],
    }
}

/// Whether the patch is one scene and nothing more, and so made with no flow: one scene made
/// (the other not played, or muted), not a key split, and nothing routed from the channel's
/// aftertouch or the pitch bend, which are the patch's own note's and are heard by the effects
/// only from a note for all voices. With a flow the scene has a note of its own for its voices and
/// the patch's is for all voices; alone, the patch's note is the scene's, per voice, and the mod
/// wheel and the pedal, the other sources for all voices, are MIDI controllers.
pub fn alone(patch: &Patch) -> bool {
    let made = scenes_played(patch).into_iter().filter(|&s| !patch.scene(s).param("volume").deactivated).count();
    let split = patch.param("scenemode").is_some_and(|p| p.value.i() == 1);
    made == 1 && !split && !patch.routings.iter().any(|r| r.source == 4 || r.source == 5)
}

impl Builder<'_> {
    fn build(&mut self) {
        let patch = self.patch;
        let name = if patch.name.is_empty() { "Surge XT patch".to_string() } else { patch.name.clone() };
        self.step(Step::Name(name.clone()));
        let author = if patch.author.is_empty() {
            "from Surge XT".to_string()
        } else {
            format!("{} (from Surge XT)", patch.author)
        };
        self.step(Step::Author(author));
        self.say(format!("\"{name}\", a Surge XT patch of revision {}.", patch.revision));
        // The saw patch's oscillator goes. Two scenes each sum their own voices where their flows
        // end, and the voice sum stays, unheard, as every patch has one; one scene's are summed by it.
        self.step(Step::Remove("waves1".into()));
        self.step(Step::Disconnect { from: "voice sum".into(), to: "master".into() });
        if self.alone {
            self.set("voice sum", "amplitude", 1.0);
        } else {
            // The patch's own note is for all voices: the wheels, the pressures, and the pedal, as
            // Surge's scene-level sources are, heard by the scenes' voices and the effects alike.
            self.voicing("note", false);
        }

        if patch.tuning.as_ref().is_some_and(|t| !t.scale.trim().is_empty() || !t.mapping.trim().is_empty()) {
            self.say("Tuning: the patch's scale and keyboard mapping are left out; it plays in equal temperament.");
        }
        if patch.daw.mpe_enabled {
            self.say("MPE: on in Surge; each note's own bend and timbre are not made, the channel's being heard.");
        }
        let mode = self.p("scenemode").value.i();
        match mode {
            3 => self.say("Scene mode Channel Split: both scenes play every channel."),
            _ => {}
        }
        let mut outs = Vec::new();
        for s in scenes_played(patch) {
            if let Some(out) = self.scene(s) {
                outs.push((s, out));
            }
        }
        // The mix of the scenes, after their inserts, where the sends are taken.
        let mix = "Mix".to_string();
        self.add("gain", &mix, None);
        self.voicing(&mix, false);
        for (_, out) in &outs {
            self.connect(&out.0, &out.1, &mix, "audio");
        }
        let after = self.sends_and_globals(&outs, &mix);
        self.master(&after);
        modulation::routings(self);
        // Each level was made as a gain where Surge has it: tidied, it is its neighbour's minimixer.
        self.step(Step::Tidy);
    }

    /// One scene: its flows, note, oscillators, mixer, filter block, envelopes, and what follows
    /// its voices up to its inserts. Gives its sound's last module and output, None where it is
    /// silent.
    fn scene(&mut self, s: usize) -> Option<(String, String)> {
        let patch = self.patch;
        let letter = if s == 0 { 'A' } else { 'B' };
        let sv = patch.scene(s);
        if sv.param("volume").deactivated {
            self.say(format!("Scene {letter}: muted in Surge, left out."));
            return None;
        }
        // Two scenes are each a flow with voices of its own; one alone is the patch, its note the
        // patch's.
        let (flow, note) = if self.alone {
            (None, "note".to_string())
        } else {
            let flow = format!("Scene {letter}");
            self.add("flow", &flow, None);
            self.setting(&flow, "voicing", "its own voices");
            let note = format!("Scene {letter} note");
            // The note a flow given voices of its own makes is the first free "noteN": "note1", as
            // the last scene's was renamed.
            self.step(Step::Rename { module: "note1".into(), name: note.clone() });
            self.names.insert(note.to_lowercase());
            (Some(flow), note)
        };
        // Surge runs a voice from its oscillators to its filter block's output at twice the
        // host's rate: an oversampler governs them (docs/engine/metamodules.md, section 5.1).
        let over = format!("{letter} Oversampler");
        self.add("oversampler", &over, flow.as_deref());
        self.setting(&over, "oversampling", "2x");
        let made = SceneMade { letter, flow, over, note };
        self.scenes[s] = Some(made.clone());
        self.voices(s, &made);
        if self.p("scenemode").value.i() == 1 {
            self.split(s, &made);
        }

        let block = made.name("Filter block");
        self.add_fast("filter block", &block, &made);
        oscillators::scene(self, s, &made, &block);
        self.filter_block(s, &made, &block);
        // After the voices: the low cut, the hard clip, the inserts. One scene alone is summed by
        // the patch's voice sum, at an amplitude of 1.
        let mut last = (block.clone(), "audio".to_string());
        if self.alone {
            self.connect(&block, "audio", "voice sum", "audio");
            last = ("voice sum".into(), "audio".into());
        }
        if !sv.param("lowcut").deactivated {
            let cut = made.name("Low cut");
            self.add("low cut", &cut, None);
            self.voicing(&cut, false);
            let slope = sv.param("lowcut").deform_type.clamp(0, 3) as usize;
            self.setting(&cut, "slope", &option("low cut", &[], "slope", slope));
            self.target(&format!("{}_lowcut", letter.to_ascii_lowercase()), &cut, "frequency", Conv::Hertz);
            self.connect(&last.0, &last.1, &cut, "audio");
            last = (cut, "audio".into());
        }
        let clip = sv.data().hardclip;
        if clip == 1 || clip == 2 {
            let name = made.name("Hard clip");
            self.add("hard clip", &name, None);
            self.voicing(&name, false);
            self.setting(&name, "level", &option("hard clip", &[], "level", (clip - 1) as usize));
            self.connect(&last.0, &last.1, &name, "audio");
            last = (name, "audio".into());
        }
        let inserts: &[usize] = if s == 0 { &[0, 1, 8, 9] } else { &[2, 3, 10, 11] };
        for &slot in inserts {
            if let Some(out) = effects::slot(self, slot, &last) {
                last = out;
            }
        }
        Some(last)
    }

    /// The scene note's polyphony, glide, and bend range, as Surge's play mode and portamento.
    fn voices(&mut self, s: usize, made: &SceneMade) {
        let sv = self.patch.scene(s);
        let note = made.note.clone();
        let letter = made.letter;
        let limit = self.p("polylimit").value.i().clamp(1, 64);
        let porta = sv.param("portamento");
        let glide = porta.value.f() > -7.999;
        let seconds = (porta.value.f() as f64).exp2();
        let mode = sv.param("polymode").value.i();
        let polyphony = match mode {
            1 => "mono retriggering",
            2 | 4 => "mono with glide",
            3 => {
                self.say(format!(
                    "Scene {letter}: Mono FP (fingered portamento) made mono with glide, its envelopes not begun again on a legato note."
                ));
                "mono with glide"
            }
            5 => {
                self.say(format!("Scene {letter}: Latch made poly; keys are not latched."));
                ""
            }
            _ => "",
        };
        if polyphony.is_empty() {
            let voices = if limit == 1 { "1 voice".to_string() } else { format!("{limit} voices") };
            self.setting(&note, "polyphony", &voices);
            if glide {
                self.setting(&note, "smart glide", "from the last note");
            }
        } else {
            self.setting(&note, "polyphony", polyphony);
        }
        if glide {
            self.setting(&note, "glide by", "time");
            self.setting(&note, "glide time", &number(seconds));
            // Surge glides from the last note after any gap.
            self.setting(&note, "glide always", "on");
            if porta.porta_constrate {
                self.say(format!("Scene {letter}: portamento's constant rate made a constant time."));
            }
            if porta.porta_curve != 0 {
                self.say(format!("Scene {letter}: portamento's curve made straight."));
            }
        }
        let up = sv.param("pbrange_up");
        let down = sv.param("pbrange_dn");
        let range = |p: &Param| p.value.i() as f64 * if p.extend_range { 0.01 } else { 1.0 };
        self.setting(&note, "bend range", &number(range(up).clamp(0.0, 48.0)));
        if range(up) != range(down) {
            self.say(format!(
                "Scene {letter}: pitch bend {} up and {} down made {} both ways.",
                range(up),
                range(down),
                range(up)
            ));
        }
    }

    /// Key split: the scene's note plays the MIDI notes below the split key (scene A) or from it
    /// up (scene B), by its cables (docs/engine/voices.md, section 2.2): each key's gate let
    /// through by a comparator on its pitch.
    fn split(&mut self, s: usize, made: &SceneMade) {
        let key = self.p("splitkey").value.i() as f64;
        let edge = key - 69.0 - 0.5;
        let compare = made.name("Key split");
        self.add("comparator", &compare, made.within());
        self.setting(&compare, "hysteresis", "0");
        if s == 0 {
            self.set(&compare, "a", edge);
            self.connect("MIDI notes", "pitch", &compare, "b");
        } else {
            self.connect("MIDI notes", "pitch", &compare, "a");
            self.set(&compare, "b", edge);
        }
        let gate = made.name("Split gate");
        self.add("gain", &gate, made.within());
        self.connect("MIDI notes", "gate", &gate, "audio");
        let name = self.fresh(&format!("{compare} to gate"));
        self.modulate(&compare, "out", &gate, "amplitude", 0.0, 1.0, &name);
        self.step(Step::Combines { modulation: name, multiplies: true });
        self.connect(&gate, "audio", &made.note, "gate in");
        for part in ["pitch", "velocity", "pressure"] {
            self.connect("MIDI notes", part, &made.note, &format!("{part} in"));
        }
        let side = if s == 0 { "below" } else { "from" };
        self.say(format!("Scene {}: plays the keys {side} {} (Key Split).", made.letter, key_name(key as i32)));
    }

    /// The filter block of a scene, and its two envelopes.
    fn filter_block(&mut self, s: usize, made: &SceneMade, block: &str) {
        let patch = self.patch;
        let sv = patch.scene(s);
        let l = made.letter.to_ascii_lowercase();
        let n = |name: &str| format!("{l}_{name}");
        let config = sv.param("fb_config").value.i().clamp(0, 7) as usize;
        self.setting(block, "configuration", &option("filter block", &[], "configuration", config));
        let root = sv.param("ktrkroot").value.i() as f64;
        for f in 0..2 {
            let fv = sv.filter(f);
            let number_of = fv.param("type").value.i().max(0) as usize;
            let place = calmsynth_dsp::surge::filter_types::menu_place(number_of).unwrap_or(0);
            let type_setting = format!("filter {} type", f + 1);
            let subtype_setting = format!("filter {} subtype", f + 1);
            if fv.param("type").deactivated {
                self.setting(block, &type_setting, &option("filter block", &[], &type_setting, 0));
                continue;
            }
            self.setting(block, &type_setting, &option("filter block", &[], &type_setting, place));
            let sub = fv.param("subtype").value.i().max(0) as usize;
            let before = [(type_setting.as_str(), place)];
            self.setting(block, &subtype_setting, &option("filter block", &before, &subtype_setting, sub));
            let keytrack = fv.param("keytrack").value.f() as f64;
            self.setting(block, &format!("filter {} key tracking", f + 1), &number(keytrack));
            let cutoff = format!("cutoff {}", f + 1);
            // Surge counts the key tracking from its root, the block from 440 Hz.
            self.target_from(&n(&format!("filter{}_cutoff", f + 1)), block, &cutoff, Conv::Line(1.0, 0.0), 0.0);
            if keytrack != 0.0 {
                // Surge's key is the scene's pitch: the note with the scene's pitch and octave.
                let sp = sv.param("pitch");
                let scene_shift = sp.value.f() as f64 * if sp.extend_range { 12.0 } else { 1.0 }
                    + 12.0 * sv.param("octave").value.i() as f64;
                let shift = keytrack * (69.0 - root + scene_shift);
                let v = fv.param("cutoff").value.f() as f64;
                self.set(block, &cutoff, v + shift);
                if let Some(t) = self.targets.get_mut(&index(&n(&format!("filter{}_cutoff", f + 1)))) {
                    if let Some(t) = t.last_mut() {
                        t.base = shift;
                    }
                }
            }
            if f == 0 || !sv.param("f2_link_resonance").value.b() {
                self.target(
                    &n(&format!("filter{}_resonance", f + 1)),
                    block,
                    &format!("resonance {}", f + 1),
                    Conv::Line(1.0, 0.0),
                );
            }
            // Key tracking routed: the block's own is a setting, so what the routings add is a
            // modulation from the note's pitch into the cutoff, resting at nothing, whose ends
            // the routings move: Surge's cutoff takes keytrack times (its pitch less the root),
            // the pitch here running from -69 at the lowest key to 58 at the highest, so a
            // keytrack moved by k moves the ends k (shift - root) and k (127 + shift - root).
            // Fifths 6's amp envelope takes its key tracking from -1 to 0.4, 26 semitones of
            // cutoff that ours, without it, left bright (the sweep, 5 November 2026).
            let keytrack_param = n(&format!("filter{}_keytrack", f + 1));
            if patch.routings.iter().any(|r| r.target == index(&keytrack_param) && !r.muted) {
                let sp = sv.param("pitch");
                let scene_shift = sp.value.f() as f64 * if sp.extend_range { 12.0 } else { 1.0 }
                    + 12.0 * sv.param("octave").value.i() as f64;
                let (a, z) = (scene_shift - root, 127.0 + scene_shift - root);
                let name = self.fresh(&format!("{} key tracking to cutoff {}", made.letter, f + 1));
                self.modulate(&made.note, "pitch", block, &cutoff, 0.0, 0.0, &name);
                self.mark(&keytrack_param, &name, "minimum", Conv::Line(a, 0.0), 0.0);
                self.mark(&keytrack_param, &name, "maximum", Conv::Line(z, 0.0), 0.0);
            }
            // FEG Mod Amount: the filter envelope into the cutoff by so many semitones; a routing
            // onto the amount moves the modulation's maximum, Surge's envmod times the envelope.
            let envmod_param = n(&format!("filter{}_envmod", f + 1));
            let envmod = fv.param("envmod").value.f() as f64;
            let routed = patch.routings.iter().any(|r| r.target == index(&envmod_param) && !r.muted);
            if envmod != 0.0 || routed {
                let env = made.name("Filter EG");
                self.envelope(s, made, 1, &env);
                let name = self.fresh(&format!("{} FEG to cutoff {}", made.letter, f + 1));
                self.modulate(&env, "level", block, &cutoff, 0.0, envmod, &name);
                self.mark(&envmod_param, &name, "maximum", Conv::Line(1.0, 0.0), 0.0);
            }
        }
        self.setting(block, "filter 2 offset", if sv.param("f2_cf_is_offset").value.b() { "on" } else { "off" });
        self.setting(block, "link resonance", if sv.param("f2_link_resonance").value.b() { "on" } else { "off" });
        if !patch.correctly_tuned_comb {
            self.setting(block, "legacy comb tuning", "on");
        }
        let ws = sv.param("ws_type");
        if !ws.deactivated {
            let shape = ws.value.i().max(0) as usize;
            self.setting(block, "waveshaper type", &option("filter block", &[], "waveshaper type", shape));
            let ext = if sv.param("ws_drive").extend_range { 2.0 } else { 1.0 };
            self.target(&n("ws_drive"), block, "drive", Conv::Line(ext, 0.0));
        }
        self.target(&n("f_balance"), block, "balance", Conv::Line(1.0, 0.0));
        let ext = if sv.param("feedback").extend_range { 4.0 } else { 1.0 };
        self.target(&n("feedback"), block, "feedback", Conv::Line(ext, 0.0));
        self.target(&n("volume"), block, "volume", Conv::Cube);
        self.target(&n("pan"), block, "pan", Conv::Line(1.0, 0.0));
        self.target(&n("pan2"), block, "width", Conv::Line(1.0, 0.0));
        // The amp: the gain rests at VCA Gain, multiplied by the amp envelope, and by the
        // velocity's part where Velocity > VCA Gain is not 0.
        self.target(&n("vca_level"), block, "gain", Conv::Gain);
        let env = made.name("Amp EG");
        self.envelope(s, made, 0, &env);
        let name = self.fresh(&format!("{} amp EG to gain", made.letter));
        self.modulate(&env, "level", block, "gain", 0.0, 1.0, &name);
        self.step(Step::Combines { modulation: name, multiplies: true });
        let velsense = sv.param("vca_velsense").value.f() as f64;
        if velsense != 0.0 {
            // Gain times 10^(velsense (1 - velocity) / 20).
            let f = format!("{} velocity to gain", made.letter);
            let formula = format!("10 ^ ({} * (1 - x) / 20)", number(velsense));
            self.function(&f, &formula, made.within());
            let at = |x: f64| 10f64.powf(velsense * (1.0 - x) / 20.0);
            let name = self.fresh(&format!("{f} in"));
            self.modulate(&made.note, "velocity", &f, "x", 0.0, 1.0, &name);
            let (lo, hi) = (at(0.0).min(at(1.0)), at(0.0).max(at(1.0)));
            let name = self.fresh(&format!("{f} out"));
            self.modulate(&f, "out", block, "gain", lo, hi, &name);
            self.step(Step::Combines { modulation: name, multiplies: true });
        }
    }

    /// A function of `x` from 0 to 1, made where asked.
    pub fn function(&mut self, name: &str, formula: &str, flow: Option<&str>) {
        self.add("function", name, flow);
        self.setting(name, "range", "0 to 1");
        self.setting(name, "formula", formula);
    }

    /// The amp (0) or filter (1) envelope as an envelope XT, once.
    pub fn envelope(&mut self, s: usize, made: &SceneMade, which: usize, name: &str) {
        if self.taken(name) {
            return;
        }
        let ev = self.patch.scene(s).env(which);
        let l = made.letter.to_ascii_lowercase();
        let n = |p: &str| format!("{l}_env{}_{p}", which + 1);
        self.add("envelope xt", name, made.within());
        let analog = ev.param("mode").value.i() == 1;
        self.setting(name, "mode", if analog { "analog" } else { "digital" });
        if !analog {
            let shape = |p: &str| ev.param(p).value.i().clamp(0, 2) as usize;
            self.setting(name, "attack shape", &option("envelope xt", &[], "attack shape", shape("attack_shape")));
            self.setting(name, "decay shape", &option("envelope xt", &[], "decay shape", shape("decay_shape")));
            self.setting(name, "release shape", &option("envelope xt", &[], "release shape", shape("release_shape")));
        }
        for stage in ["attack", "decay", "release"] {
            self.target(&n(stage), name, stage, Conv::Exp2(1.0));
        }
        self.target(&n("sustain"), name, "sustain", Conv::Line(1.0, 0.0));
        if ev.param("release").temposync || ev.param("attack").temposync || ev.param("decay").temposync {
            self.say(format!("{name}: tempo sync not made; its times are taken as seconds."));
        }
    }

    /// The sends and their returns, and the global effects, after the mix: gives the last
    /// module and output.
    fn sends_and_globals(&mut self, outs: &[(usize, (String, String))], mix: &str) -> (String, String) {
        let patch = self.patch;
        let bypass = patch.param("fx_bypass").map_or(0, |p| p.value.i());
        // fxb_all_fx 0, fxb_no_sends 1, fxb_scene_fx_only 2, fxb_no_fx 3.
        let sum = "FX sum".to_string();
        self.add("gain", &sum, None);
        self.voicing(&sum, false);
        self.connect(mix, "audio", &sum, "audio");
        let sends = [(4usize, 0usize), (5, 1), (12, 2), (13, 3)];
        for (slot, k) in sends {
            let kind = patch.fx(slot).kind();
            if kind == 0 || bypass != 0 || patch.param("fx_disable").is_some_and(|p| p.value.i() & (1 << slot) != 0) {
                continue;
            }
            let send = format!("Send {}", k + 1);
            self.add("gain", &send, None);
            self.voicing(&send, false);
            let mut any = false;
            for (s, out) in outs {
                let level = patch.scene(*s).param(&format!("send_fx_{}", k + 1));
                if level.value.f() == 0.0
                    && !patch
                        .routings
                        .iter()
                        .any(|r| r.target == index(&format!("{}_send_fx_{}", if *s == 0 { 'a' } else { 'b' }, k + 1)))
                {
                    continue;
                }
                any = true;
                let g = format!("{} to send {}", if *s == 0 { 'A' } else { 'B' }, k + 1);
                self.add("gain", &g, None);
                self.voicing(&g, false);
                let l = if *s == 0 { 'a' } else { 'b' };
                self.target(&format!("{l}_send_fx_{}", k + 1), &g, "amplitude", Conv::Cube);
                self.connect(&out.0, &out.1, &g, "audio");
                self.connect(&g, "audio", &send, "audio");
            }
            if !any {
                self.step(Step::Remove(send.clone()));
                continue;
            }
            let last =
                effects::slot(self, slot, &(send.clone(), "audio".into())).unwrap_or((send.clone(), "audio".into()));
            let ret = format!("Return {}", k + 1);
            self.add("gain", &ret, None);
            self.voicing(&ret, false);
            self.target(&format!("volume_FX{}", k + 1), &ret, "amplitude", Conv::Cube);
            self.connect(&last.0, &last.1, &ret, "audio");
            self.connect(&ret, "audio", &sum, "audio");
        }
        let mut last = (sum, "audio".to_string());
        if bypass == 0 || bypass == 1 {
            for slot in [6usize, 7, 14, 15] {
                if let Some(out) = effects::slot(self, slot, &last) {
                    last = out;
                }
            }
        }
        if bypass == 3 {
            self.say("FX bypass: all effects off, so none are made.");
        }
        last
    }

    /// The master volume and hard clip, into the output.
    fn master(&mut self, last: &(String, String)) {
        let volume = "Master volume";
        self.add("gain", volume, None);
        self.voicing(volume, false);
        // Surge's init_default_values passes over the global volume (and a preset below revision
        // 17 has its volume taken out as it loads), so a preset that does not stream it keeps
        // whatever the player had. 0 dB here, not the -2.03 dB the defaults have from Init Saw:
        // with it, every such preset rendered 2.03 dB below Surge's (the sweep, 5 November 2026).
        let streamed = self.p("volume").streamed;
        self.target_from("volume", volume, "dB", Conv::Line(1.0, 0.0), 0.0);
        if !streamed {
            self.set(volume, "dB", 0.0);
        }
        self.connect(&last.0, &last.1, volume, "audio");
        let clip = self.patch.hardclip;
        if clip == 1 || clip == 2 {
            let name = "Master hard clip";
            self.add("hard clip", name, None);
            self.voicing(name, false);
            self.setting(name, "level", &option("hard clip", &[], "level", (clip - 1) as usize));
            self.connect(volume, "audio", name, "audio");
            self.connect(name, "audio", "master", "audio");
        } else {
            self.connect(volume, "audio", "master", "audio");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_give_surge_s_units() {
        assert!((Conv::Exp2(1.0).natural(-2.0) - 0.25).abs() < 1e-12);
        assert!((Conv::Hertz.natural(12.0) - 880.0).abs() < 1e-9);
        assert!((Conv::Cube.natural(0.5) - 0.125).abs() < 1e-12);
        assert!((Conv::Gain.natural(-6.0) - 0.501187).abs() < 1e-5);
        assert_eq!(Conv::Line(12.0, 1.0).natural(0.5), 7.0);
        // A bend's ratio is the conversion's own: rest times ratio is the value modulated.
        for conv in [Conv::Exp2(1.0), Conv::Hertz, Conv::Gain, Conv::Cube] {
            let (rest, u) = (0.7, 0.3);
            let whole = conv.natural(rest + u);
            assert!((conv.natural(rest) * conv.ratio(rest, u) - whole).abs() < 1e-9 * whole.max(1.0), "{conv:?}");
        }
    }

    #[test]
    fn options_are_named_as_the_modules_offer_them() {
        assert_eq!(option("filter block", &[], "configuration", 7), "wide");
        assert_eq!(option("hard clip", &[], "level", 1), "0 dBFS");
    }
}
