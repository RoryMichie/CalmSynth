//! The steps an import makes a patch by: each one of the command line's own edits, with its
//! names and values as a batch line has them, so that the command line can carry them out straight
//! (`build` in cli/src/app.rs) and write the same steps as a batch beside the patch, and the two
//! make the same patch. The Serum, DX7, and Surge XT imports share them (docs/cli/import.md,
//! import-dx7.md, import-surge.md).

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
