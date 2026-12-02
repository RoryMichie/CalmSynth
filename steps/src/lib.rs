//! The steps an import makes a patch by: each one of the command line's own edits, with its
//! names and values as a batch line has them, so that the command line can carry them out straight
//! (`build` in cli/src/app.rs) and write the same steps as a batch beside the patch, and the two
//! make the same patch. The Serum, DX7, and Surge XT imports share them (docs/cli/import.md,
//! import-dx7.md, import-surge.md).
//!
//! An import of another synth is written with what is here (docs/cli/importing.md): a [`Maker`]
//! to make the steps with, by name, and an [`Import`] to hand the command line, which builds the
//! patch, writes the batch beside it, and makes the report its description. It makes each of the
//! synth's levels, pans, and mixes the plain way, as a gain, a pan, or a dry wet where the synth
//! has one, and ends with [`Maker::tidy`], which folds each into the minimixer of the module it
//! trims (docs/engine/tidy.md); and each bent knob as a function of its formula
//! ([`Maker::function`]).

use std::collections::BTreeSet;

/// Quotes a name or a value for a batch line.
pub fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "'"))
}

/// One step of making the patch: a batch line's command, its names and values as the line has
/// them, so that building from the steps and reading the batch make the same patch.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Name(String),
    Author(String),
    Remove(String),
    /// A module of a kind inserted free, under a name.
    Insert {
        kind: String,
        name: String,
    },
    /// A module of a kind inserted free into a flow, under a name: the Surge import's scenes.
    InsertInto {
        kind: String,
        name: String,
        flow: String,
    },
    /// A module renamed: a flow's own note, made when the flow is given voices of its own.
    Rename {
        module: String,
        name: String,
    },
    Voicing {
        module: String,
        per_voice: bool,
    },
    Set {
        module: String,
        input: String,
        value: f64,
    },
    Setting {
        module: String,
        setting: String,
        value: String,
    },
    Connect {
        from: String,
        output: String,
        to: String,
        input: String,
    },
    /// A connection through a new modulation of this name, its minimum and maximum.
    Modulate {
        from: String,
        output: String,
        to: String,
        input: String,
        minimum: f64,
        maximum: f64,
        name: String,
    },
    /// How what comes through a modulation of this name combines at the input.
    Combines {
        modulation: String,
        multiplies: bool,
    },
    /// The plain connection from one module straight to another, taken away.
    Disconnect {
        from: String,
        to: String,
    },
    Wavetable {
        module: String,
        file: String,
    },
    /// A table made of harmonics by a formula.
    Harmonics {
        module: String,
        formula: String,
    },
    Sample {
        module: String,
        file: String,
    },
    Mono {
        glide: bool,
    },
    GlideTime(f64),
    /// The glide's halfway, how far the pitch has gone halfway through, 0 to 1.
    GlideHalfway(f64),
    /// A note after a gap glides from the last.
    GlideAlways,
    /// Smart glide from the last note: Serum's poly portamento.
    GlideFromLast,
    /// A module muted: a source Serum has off, kept for the player to turn on.
    Mute(String),
    /// A module bypassed: an effect or the filter Serum has off, kept likewise.
    Bypass(String),
    /// The flow a flow file holds, inserted free (docs/engine/flows.md, section 4): the DX7
    /// import's (docs/cli/import-dx7.md).
    InsertFlow {
        file: String,
    },
    /// The patch tidied (docs/engine/tidy.md): the gains and pans that only trim a neighbour
    /// folded into its minimixer, and those at rest taken out. Each import ends with it, so that
    /// it makes a level as a gain and leaves where the level ends up to this.
    Tidy,
}

impl Step {
    /// The batch line that does it.
    pub fn line(&self) -> String {
        match self {
            Step::Name(name) => format!("name -- {}", q(name)),
            Step::Author(author) => format!("author -- {}", q(author)),
            Step::Remove(module) => format!("remove {}", q(module)),
            Step::Insert { kind, name } => format!("insert {} free --name {}", q(kind), q(name)),
            Step::InsertInto { kind, name, flow } => {
                format!("insert {} free --name {} --flow {}", q(kind), q(name), q(flow))
            }
            Step::Rename { module, name } => format!("rename {} {}", q(module), q(name)),
            Step::Voicing { module, per_voice } => {
                format!("voicing {} {}", q(module), if *per_voice { "per-voice" } else { "global" })
            }
            Step::Set { module, input, value } => format!("set {} {} -- {}", q(module), q(input), n(*value)),
            Step::Setting { module, setting, value } => format!("setting {} {} -- {}", q(module), q(setting), q(value)),
            Step::Connect { from, output, to, input } => {
                format!("connect {} {} {} {}", q(from), q(output), q(to), q(input))
            }
            Step::Modulate { from, output, to, input, minimum, maximum, name } => format!(
                "modulate {} {} {} {} --name {} -- {} {}",
                q(from),
                q(output),
                q(to),
                q(input),
                q(name),
                n(*minimum),
                n(*maximum)
            ),
            Step::Combines { modulation, multiplies } => {
                format!("combines {} {}", q(modulation), if *multiplies { "multiplies" } else { "adds" })
            }
            Step::Disconnect { from, to } => format!("disconnect {}", q(&format!("{from} to {to}"))),
            Step::Wavetable { module, file } => format!("wavetable {} {}", q(module), q(file)),
            Step::Harmonics { module, formula } => format!("table harmonics {} {}", q(module), q(formula)),
            Step::Sample { module, file } => format!("sample {} {}", q(module), q(file)),
            Step::Mono { glide } => format!("mono {}", if *glide { "glide" } else { "retrigger" }),
            Step::GlideTime(seconds) => format!("glide time {}", n(*seconds)),
            Step::GlideHalfway(halfway) => format!("glide halfway {}", n(*halfway)),
            Step::GlideAlways => "glide always on".into(),
            Step::GlideFromLast => "smart-glide from-last".into(),
            Step::Mute(module) => format!("mute {}", q(module)),
            Step::Bypass(module) => format!("bypass {}", q(module)),
            Step::InsertFlow { file } => format!("insert-flow {}", q(file)),
            Step::Tidy => "tidy".into(),
        }
    }
}

/// A number as a batch line has it, which the command line reads back.
pub fn number(v: f64) -> String {
    n(v)
}

/// A number as a batch line takes it, with `--` ahead of a negative one where it must be.
pub fn n(v: f64) -> String {
    let v = if v.abs() < 1e-12 { 0.0 } else { v };
    format!("{v}")
}

/// What an import made: the steps, the batch that says them a command to a line, the report of
/// what was made of each part and what was stood in for or left out, and the synth's macros'
/// values, by number from 1, from 0 to 1 as a host has them, with their names, which a patch file
/// does not keep.
#[derive(Clone, Debug)]
pub struct Import {
    pub batch: Vec<String>,
    pub steps: Vec<Step>,
    pub report: Vec<String>,
    pub macros: Vec<(usize, f32, String)>,
}

impl Import {
    pub fn of(steps: Vec<Step>, report: Vec<String>, macros: Vec<(usize, f32, String)>) -> Import {
        Import { batch: steps.iter().map(Step::line).collect(), steps, report, macros }
    }
}

/// What an import makes its steps with: the steps and the report as they grow, and the names
/// taken, so that a module is made once and a new one is named apart from the rest. It begins
/// with the saw patch's names, which the command line builds an import on (`build`): the note,
/// the voice sum, the output "master", MIDI notes, and the saw, "waves1", which an import that
/// has oscillators of its own removes.
#[derive(Clone, Debug)]
pub struct Maker {
    pub steps: Vec<Step>,
    pub report: Vec<String>,
    names: BTreeSet<String>,
}

impl Default for Maker {
    fn default() -> Self {
        Maker {
            steps: Vec::new(),
            report: Vec::new(),
            names: ["note", "voice sum", "master", "midi notes", "waves1"].iter().map(|s| s.to_string()).collect(),
        }
    }
}

impl Maker {
    pub fn step(&mut self, step: Step) {
        self.steps.push(step);
    }

    /// A line of the report.
    pub fn say(&mut self, s: impl Into<String>) {
        self.report.push(s.into());
    }

    /// Whether a module of this name, whatever its case, is made.
    pub fn taken(&self, name: &str) -> bool {
        self.names.contains(&name.to_lowercase())
    }

    /// Takes a name for a module a step makes of itself, as a flow given voices makes its note.
    pub fn claim(&mut self, name: &str) {
        self.names.insert(name.to_lowercase());
    }

    /// A name not yet taken, from a stem: the stem, or "stem 2", "stem 3".
    pub fn fresh(&self, stem: &str) -> String {
        if !self.taken(stem) {
            return stem.to_string();
        }
        (2..).map(|k| format!("{stem} {k}")).find(|n| !self.taken(n)).expect("a free name")
    }

    /// Inserts a module of a kind under a name, into a flow where one is named.
    pub fn add(&mut self, kind: &str, name: &str, flow: Option<&str>) {
        let step = match flow {
            Some(flow) => Step::InsertInto { kind: kind.into(), name: name.into(), flow: flow.into() },
            None => Step::Insert { kind: kind.into(), name: name.into() },
        };
        self.step(step);
        self.claim(name);
    }

    pub fn remove(&mut self, module: &str) {
        self.step(Step::Remove(module.into()));
        self.names.remove(&module.to_lowercase());
    }

    pub fn voicing(&mut self, module: &str, per_voice: bool) {
        self.step(Step::Voicing { module: module.into(), per_voice });
    }

    /// Where an input rests, in its units.
    pub fn set(&mut self, module: &str, input: &str, v: f64) {
        self.step(Step::Set { module: module.into(), input: input.into(), value: v });
    }

    pub fn setting(&mut self, module: &str, setting: &str, v: &str) {
        self.step(Step::Setting { module: module.into(), setting: setting.into(), value: v.into() });
    }

    pub fn connect(&mut self, from: &str, out: &str, to: &str, input: &str) {
        self.step(Step::Connect { from: from.into(), output: out.into(), to: to.into(), input: input.into() });
    }

    /// Has a metamodule govern a module: its meta output to the module's meta input.
    pub fn govern(&mut self, meta: &str, module: &str) {
        self.connect(meta, "meta", module, "meta");
    }

    /// A connection through a new modulation of this name, which gives `lo` where the output is
    /// at its lowest and `hi` where it is at its highest.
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
        self.claim(name);
    }

    /// Whether what comes through a modulation multiplies what its input has, or adds to it.
    pub fn combines(&mut self, modulation: &str, multiplies: bool) {
        self.step(Step::Combines { modulation: modulation.into(), multiplies });
    }

    /// A function of `x` over 0 to 1, by a formula in the language of docs/files/wavetables.md:
    /// how a knob that bends is made, a modulation into its "x" and one out of its "out", whose
    /// lowest and highest are the function's over 0 to 1.
    pub fn function(&mut self, name: &str, formula: &str, flow: Option<&str>) {
        self.add("function", name, flow);
        self.setting(name, "range", "0 to 1");
        self.setting(name, "formula", formula);
    }

    /// Tidies the patch (docs/engine/tidy.md): an import's last step, after which every gain,
    /// pan, and dry wet that only trims one module is that module's minimixer.
    pub fn tidy(&mut self) {
        self.step(Step::Tidy);
    }

    /// What was made, with the synth's macros.
    pub fn finish(self, macros: Vec<(usize, f32, String)>) -> Import {
        Import::of(self.steps, self.report, macros)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_maker_names_apart_and_says_its_steps_as_batch_lines() {
        let mut m = Maker::default();
        assert!(m.taken("Voice Sum") && !m.taken("Osc"));
        m.add("gain", "Osc level", None);
        assert_eq!(m.fresh("Osc level"), "Osc level 2");
        m.function("Cutoff knob", "8 * 2 ^ (11 * x)", Some("Scene"));
        m.modulate("lfo", "out", "Cutoff knob", "x", 0.0, 0.5, "slot 1");
        m.govern("Oversampler", "Osc");
        m.tidy();
        let made = m.finish(vec![(1, 0.5, "Macro 1".into())]);
        assert_eq!(made.batch.len(), made.steps.len());
        assert_eq!(made.batch[1], "insert \"function\" free --name \"Cutoff knob\" --flow \"Scene\"");
        assert_eq!(made.batch[5], "connect \"Oversampler\" \"meta\" \"Osc\" \"meta\"");
        assert_eq!(made.batch.last().map(String::as_str), Some("tidy"));
    }
}
