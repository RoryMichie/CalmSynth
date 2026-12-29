//! A patch as a file: JSON, in the words the controller speaks, with its wavetables inside it so
//! that a patch can be passed on whole.
//!
//! A module is saved as its kind, its name, its voicing, its settings by name, and the rests of
//! its parameters by name; it is loaded as a module of that kind as it is first made, with those
//! settings and rests put on it. Every module is what its settings and rests say, and nothing
//! more, so this is all a patch needs; a connection is saved by the names of the modules and ports
//! at its ends. A setting that is a choice is saved as the option's words, so that a list of
//! options can grow without a saved patch changing its meaning.
//!
//! A wavetable is saved once however many modules play it, exactly as it is kept: the spectrum of
//! each frame, as [`Wavetable::to_saved`] writes it, compressed with zlib, in base64. A patch saved
//! and loaded again sounds the same to the bit.

#![forbid(unsafe_code)]

use calmsynth_engine::polyphony::{FADE_TIME, Glide, GlideBy};
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use calmsynth_dsp::wavetable::Wavetable;
use calmsynth_engine::samples::{CarriedSample, SampleAudio, SampleChange, SampleReference};
use calmsynth_engine::settings::{FormulaAbout, SettingChange, SettingValue};
use calmsynth_engine::{Combines, Document, End, ModuleId, ModuleSpec, PinPart, Side, Voicing};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

fn usual_voices() -> usize {
    Document::USUAL_VOICES
}

fn usual_spares() -> usize {
    calmsynth_engine::SPARE_VOICES
}

fn usual_fade() -> f64 {
    FADE_TIME
}

pub mod ccm;
mod migrate;

pub use migrate::{input_now, migrated, module_now};

/// The version of the format, which a file carries as its first field. It goes up when what a
/// saved name or number means changes, and [`migrate`] then has a step from the format before:
/// 2 since 2 October 2026, when a gain's "gain" became its "amplitude", the drives went into
/// dB, and an envelope's halfways became shares and its stages timed unless they say; and 3
/// since later that day, when the names the synthesizer gives modules lost the space before
/// their numbers, "VA1", and a wavetable oscillator became "WT" and a Korg 35 "korg"; and 4
/// since 4 October 2026, when an instrument kit's sympathetic level came to be in dB beside its
/// strings; and 5 since 5 October 2026, when the output came to be called "master"; and 6 since 10 October
/// 2026, when the wavetable oscillator's detune and blend laws were named for what they do; and 7
/// since 14 October 2026, when how the notes become voices, the polyphony and all with it, came to
/// be the note module's settings (docs/ideas.md, section 2.6), where it had been the patch's own;
/// and 8 since the same day, when every patch came to have MIDI notes (section 2); and 9 since 5
/// November 2026, when a kind was saved by its category and name, "filters/surge xt/korg 35";
/// and 10 since 9 November 2026, when by its name and origin, "Korg 35 (Surge XT)"; and 11 since
/// 10 November 2026, when an Airwindows effect came to hear its parameters in the plugin's own
/// units; and 12 since 27 November 2026, when sound that is already one signal, a kit's whole
/// output or a module's for all voices, came to go through the summed voices' amplitude and dB
/// where it had been played past them; and 13 since 28 November 2026, when an attack, a release,
/// and a smoothing came to be time constants, the seconds to go 63 percent of the way, where
/// they had been the seconds to go 60 dB of it; and 14 since 5 December 2026, when a DSP code
/// module's input came to take sound only where it says so.
pub const FORMAT: u32 = 15;

/// What a patch says of itself: who made it, in full, the tag their patch files end with, and
/// what the patch is, in lines the player wrote or an import's report. Any may be absent. It
/// belongs to the patch, as its file has it, where the name is the instance's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub author: Option<String>,
    pub tag: Option<String>,
    pub description: Option<String>,
}

impl About {
    /// A description as it is kept: its lines parted by newlines alone, each without spaces at
    /// its end, and without blank lines before or after them; none where nothing is left.
    pub fn kept_description(text: Option<&str>) -> Option<String> {
        let lines: Vec<&str> = text.unwrap_or("").lines().map(str::trim_end).collect();
        let first = lines.iter().position(|line| !line.is_empty())?;
        let last = lines.iter().rposition(|line| !line.is_empty())?;
        Some(lines[first..=last].join("\n"))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPatch {
    /// The format's version: [`FORMAT`].
    pub calmsynth: u32,
    /// What the player called the instance, where they have.
    #[serde(default)]
    pub name: Option<String>,
    /// Who made the patch, in full, where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// The short tag the author's patch files end with, such as "CC", where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_tag: Option<String>,
    /// What the patch is, its lines parted by newlines, where it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    // How the notes became voices, as formats before 7 kept it, the patch's own: read and never
    // written, as format 7 keeps it on the note module, where the migration moves it.
    #[serde(default = "usual_voices", skip_serializing)]
    pub voices: usize,
    /// Mono, and how, or absent where the patch is poly.
    #[serde(default, skip_serializing)]
    pub mono: Option<SavedMono>,
    /// How a mono patch with glide glides; the usual glide where absent.
    #[serde(default, skip_serializing)]
    pub glide: SavedGlide,
    /// The most notes held at once, or absent for all.
    #[serde(default, skip_serializing)]
    pub held: Option<usize>,
    /// Seconds a key's release is held back, absent for none.
    #[serde(default, skip_serializing)]
    pub release_hold: f64,
    /// What becomes of the notes before when one begins, "ring out" or "fade out", absent where
    /// the patch follows its polyphony.
    #[serde(default, skip_serializing)]
    pub old_notes: Option<String>,
    /// The voices beyond the patch's own, absent for the usual 8.
    #[serde(default = "usual_spares", skip_serializing)]
    pub spares: usize,
    /// Seconds a note faded out takes, absent for the usual 3 ms.
    #[serde(default = "usual_fade", skip_serializing)]
    pub fade_time: f64,
    /// Smart poly glide, absent for off.
    #[serde(default, skip_serializing)]
    pub poly_glide: Option<SavedPolyGlide>,
    pub modules: Vec<SavedModule>,
    pub connections: Vec<SavedConnection>,
    /// What each metamodule governs (docs/engine/metamodules.md), absent where none does, so a
    /// patch from before metamodules reads as it did.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub governs: Vec<SavedGoverning>,
    #[serde(default)]
    pub tables: Vec<SavedTable>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<SavedSample>,
    /// Where the host had each macro the patch reads when it was saved, absent in a patch saved
    /// before macros were kept, and in one saved where there is no host.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub macros: Vec<SavedMacro>,
    /// Of a file holding a copied module (docs/controller/dialogs.md, section 4.1), the name of
    /// that module; absent in a patch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copied: Option<String>,
}

impl SavedPatch {
    /// Who made the patch and what it is, as the file says.
    pub fn about(&self) -> About {
        About { author: self.author.clone(), tag: self.author_tag.clone(), description: self.description.clone() }
    }

    /// Each macro's value, numbered from 1, from 0 to 1 as the host has it.
    pub fn macros(&self) -> Vec<(usize, f32)> {
        self.macros.iter().map(|m| (m.number, m.value)).collect()
    }

    /// Keeps where the host has each macro the patch reads, as `value` gives it by its number
    /// from 1.
    pub fn with_macros(mut self, document: &Document, value: impl Fn(usize) -> f32) -> Self {
        self.macros = document
            .macros_read()
            .into_iter()
            .map(|(index, _)| SavedMacro { number: index + 1, value: value(index + 1) })
            .collect();
        self
    }

    /// Credits and describes the patch as `about` says.
    pub fn with_about(mut self, about: &About) -> Self {
        self.author = about.author.clone();
        self.author_tag = about.tag.clone();
        self.description = about.description.clone();
        self
    }
}

/// A macro as the host had it: its number from 1, and its value from 0 to 1, which a macro
/// whose range is -1 to 1 gives out as 2 value - 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedMacro {
    pub number: usize,
    pub value: f32,
}

/// A sample, kept by where it was found (Rory, 30 September 2026): its file's absolute path (one
/// within the user's own folder from ~, [`portable_path`]), its
/// path within the controller's sample folder, and the hash of its audio, in 16 hexadecimal
/// digits; and the audio itself where a module embeds it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedSample {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absolute: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio: Option<SavedAudio>,
}

/// A sample's audio: its rate, its channels, and its frames, each channel's 32-bit floats in
/// turn, little-endian, compressed with zlib, in base64.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedAudio {
    pub rate: f64,
    pub channels: usize,
    pub data: String,
}

/// Smart poly glide: "retarget", "nearest", or "from last", and the chord window in seconds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPolyGlide {
    pub mode: String,
    pub window: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedMono {
    Glide,
    Retrigger,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedGlide {
    /// "time" or "rate".
    pub by: String,
    /// Seconds a glide takes, measured by time.
    pub time: f64,
    /// Semitones a second, measured by rate.
    pub rate: f64,
    /// How far the pitch has gone halfway through, 0 to 1; absent for a straight line, 0.5.
    #[serde(default = "straight", skip_serializing_if = "is_straight")]
    pub halfway: f64,
    /// Whether a mono note after a gap glides from the last; absent for not.
    #[serde(default, skip_serializing_if = "is_false")]
    pub always: bool,
}

fn straight() -> f64 {
    calmsynth_engine::polyphony::STRAIGHT
}

fn is_straight(halfway: &f64) -> bool {
    *halfway == calmsynth_engine::polyphony::STRAIGHT
}

impl Default for SavedGlide {
    fn default() -> Self {
        let glide = Glide::default();
        Self {
            by: glide_by_word(glide.by),
            time: glide.time,
            rate: glide.rate,
            halfway: glide.halfway,
            always: glide.always,
        }
    }
}

fn glide_by_word(by: GlideBy) -> String {
    match by {
        GlideBy::Time => "time",
        GlideBy::Rate => "rate",
    }
    .into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedModule {
    /// The kind, as the engine names it, its shortname: "basic waves",
    /// "Korg 35 (Surge XT)".
    pub kind: String,
    pub name: String,
    pub voicing: SavedVoicing,
    /// Each setting by its name: a number, a whole number, the words of the option chosen, true
    /// or false, or for a wavetable an object of the name it was given and its place in the
    /// patch's tables.
    #[serde(default)]
    pub settings: Map<String, Value>,
    /// The rest of each parameter by its name, in its own units, and of each input for sound
    /// that does not rest at silence.
    #[serde(default)]
    pub rests: Map<String, Value>,
    /// Muted or soloed by the player, written only where it is (Rory, 5 October 2026), so a
    /// patch with neither reads as it did.
    #[serde(default, skip_serializing_if = "is_false")]
    pub muted: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub soloed: bool,
    /// Bypassed by the player, written only where it is.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bypassed: bool,
    /// Pinned whole against Randomize, written only where it is; and each input or setting by
    /// its name the player has pinned or unpinned unlike its default (docs/engine/randomize.md,
    /// section 2), written only where there are any.
    #[serde(default, skip_serializing_if = "is_false")]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub pins: Map<String, Value>,
    /// Whether it follows the host's tempo, written only where it does, so a patch from before
    /// tempo sync reads as it did.
    #[serde(default, skip_serializing_if = "is_false")]
    pub tempo_sync: bool,
    /// How many of it are played in a row (engine/src/stacked.rs), written only where more than
    /// one, so a patch from before autostack reads as it did.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub autostack: u32,
    /// The name of the flow that holds it, left out for a module of the patch itself, so a
    /// patch with no flows reads as it did (docs/engine/flows.md).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flow: Option<String>,
}

fn is_false(x: &bool) -> bool {
    !*x
}

fn one() -> u32 {
    1
}

fn is_one(x: &u32) -> bool {
    *x == 1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedVoicing {
    PerVoice,
    Global,
    Follow,
    PerInputNote,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedConnection {
    /// The module's name, and the output's.
    pub from: (String, String),
    /// The module's name, and the input's.
    pub to: (String, String),
    /// The side of the input that hears it, or nothing for both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<SavedSide>,
    pub delayed: bool,
    pub combines: SavedCombines,
}

/// A metamodule governing a module: from the meta output of the one to the meta input of the
/// other, each by its name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedGoverning {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delayed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedSide {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedCombines {
    Adds,
    Multiplies,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedTable {
    /// [`Wavetable::to_saved`], compressed with zlib, in base64. One saved before compression,
    /// which begins "cswt" where zlib never begins so, is read as it is.
    pub data: String,
}

/// A table as a patch file keeps it.
pub fn saved_table(table: &Wavetable) -> SavedTable {
    SavedTable { data: BASE64.encode(compress(&table.to_saved())) }
}

/// At zlib's fastest: on the plugin's starting table, 3.2 ms and 71.7 percent of the table,
/// against 66 ms and 71.1 percent at its best (30 September 2026), and the host saves often.
fn compress(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(bytes).expect("writing to memory");
    encoder.finish().expect("writing to memory")
}

fn decompress(bytes: &[u8]) -> Result<Vec<u8>, std::io::Error> {
    if bytes.starts_with(b"cswt") {
        return Ok(bytes.to_vec());
    }
    use std::io::Read;
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(bytes).read_to_end(&mut out)?;
    Ok(out)
}

/// A module of the kind the engine names, as it is first made, for a loaded patch to put its
/// settings and rests on; or nothing for a kind this synthesizer does not have. The output is not
/// among them: every document makes its own, and a loaded patch takes that one.
pub fn blank(kind: &str) -> Option<Arc<dyn ModuleSpec>> {
    use calmsynth_engine::kinds::{by_name, renamed};
    by_name(kind).or_else(|| renamed(old_kind(kind)).and_then(by_name)).map(|kind| (kind.make)())
}

/// What a kind a patch names by an older name still was called before kinds had shortnames (5
/// November 2026), for [`calmsynth_engine::kinds::renamed`] to take on to its shortname: itself,
/// unless it was renamed before then.
pub(crate) fn old_kind(kind: &str) -> &str {
    match kind {
        // Called "oscillator" until 29 September 2026.
        "oscillator" => "VA oscillator",
        // Called "follower" until 30 September 2026.
        "follower" => "level follower",
        // Called "worst interpolator" until 3 November 2026.
        "worst interpolator" => "sample interleaver",
        // Surge XT's modules were called "SXT ..." until 5 November 2026.
        "SXT classic oscillator" => "classic oscillator",
        "SXT sine oscillator" => "sine oscillator",
        "SXT wavetable oscillator" => "wavetable oscillator XT",
        "SXT S&H noise oscillator" => "S&H noise oscillator",
        "SXT FM2 oscillator" => "FM2 oscillator",
        "SXT FM3 oscillator" => "FM3 oscillator",
        "SXT window oscillator" => "window oscillator",
        "SXT modern oscillator" => "modern oscillator",
        "SXT string oscillator" => "string oscillator",
        "SXT twist oscillator" => "twist oscillator",
        "SXT alias oscillator" => "alias oscillator",
        "SXT EQ" => "EQ XT",
        "SXT graphic EQ" => "graphic EQ",
        "SXT conditioner" => "conditioner",
        "SXT distortion" => "distortion XT",
        "SXT waveshaper effect" => "waveshaper effect",
        "SXT exciter" => "exciter",
        "SXT neuron" => "neuron",
        "SXT treemonster" => "treemonster",
        "SXT bonsai" => "bonsai",
        "SXT waveshaper" => "waveshaper",
        "SXT envelope" => "envelope XT",
        "SXT mid-side tool" => "mid-side tool",
        "SXT frequency shifter" => "frequency shifter XT",
        "SXT ring modulator" => "ring modulator XT",
        "SXT tape" => "tape XT",
        "SXT chow" => "chow",
        "SXT resonator" => "resonator XT",
        "SXT combulator" => "combulator",
        "SXT vocoder" => "vocoder XT",
        "SXT convolution" => "convolution",
        "SXT sample and hold" => "sample and hold XT",
        "SXT comb" => "comb XT",
        "SXT filter" => "filter XT",
        "SXT LFO" => "LFO",
        "SXT filter block" => "filter block",
        "SXT delay" => "delay XT",
        "SXT chorus" => "chorus XT",
        "SXT flanger" => "flanger XT",
        "SXT phaser" => "phaser XT",
        "SXT rotary speaker" => "rotary speaker",
        "SXT floaty delay" => "floaty delay",
        "SXT ensemble" => "ensemble",
        "SXT combinator" => "combinator",
        "SXT noise" => "noise XT",
        "SXT low cut" => "low cut",
        "SXT hard clip" => "hard clip",
        kind => kind,
    }
}

/// The user's own folder, where the system names one.
fn home() -> Option<String> {
    std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).ok().filter(|home| !home.is_empty())
}

/// A path as a file passed on may hold it: one within the user's own folder begins with ~
/// instead, so that the file does not say who the user is; any other as it is. Letter case and
/// which way the separators lean do not matter in telling.
pub fn portable_path(path: &str) -> String {
    let Some(home) = home() else { return path.to_string() };
    let home = home.trim_end_matches(['/', '\\']);
    let plain = |c: u8| if c == b'\\' { b'/' } else { c.to_ascii_lowercase() };
    let within = path.len() > home.len()
        && path.bytes().zip(home.bytes()).all(|(a, b)| plain(a) == plain(b))
        && matches!(path.as_bytes()[home.len()], b'/' | b'\\');
    if within { format!("~{}", &path[home.len()..]) } else { path.to_string() }
}

/// A path a file holds as this machine has it: ~ at its start is the user's own folder.
pub fn local_path(path: &str) -> String {
    match (path.strip_prefix('~'), home()) {
        (Some(rest), Some(home)) if rest.starts_with(['/', '\\']) => {
            format!("{}{rest}", home.trim_end_matches(['/', '\\']))
        }
        _ => path.to_string(),
    }
}

/// The patch as a file would hold it.
pub fn save(document: &Document, name: Option<&str>) -> SavedPatch {
    let mut tables: Vec<Arc<Wavetable>> = Vec::new();
    let mut table_index = |table: &Arc<Wavetable>| match tables.iter().position(|t| Arc::ptr_eq(t, table)) {
        Some(index) => index,
        None => {
            tables.push(Arc::clone(table));
            tables.len() - 1
        }
    };
    // A sample is saved once for all the modules that play it, known by its hash where it has
    // one, and embedded where any of them embeds it.
    let mut samples: Vec<(SampleReference, Option<Arc<SampleAudio>>, bool)> = Vec::new();
    let mut sample_index = |carried: &CarriedSample| {
        let same = |(reference, _, _): &(SampleReference, _, _)| match (reference.hash, carried.reference.hash) {
            (Some(a), Some(b)) => a == b,
            _ => *reference == carried.reference,
        };
        match samples.iter().position(same) {
            Some(index) => {
                let entry = &mut samples[index];
                entry.2 |= carried.embedded;
                if entry.1.is_none() {
                    entry.1 = carried.audio.clone();
                }
                index
            }
            None => {
                samples.push((carried.reference.clone(), carried.audio.clone(), carried.embedded));
                samples.len() - 1
            }
        }
    };
    let module_name = |id: ModuleId| document.name(id).unwrap_or_default().to_string();
    let modules = document
        .modules()
        .map(|(id, spec)| {
            let spec_tables = spec.tables();
            let spec_samples = spec.samples();
            let mut settings = Map::new();
            for setting in spec.settings() {
                let value = match setting.value {
                    SettingValue::Number { value, .. } => Value::from(value),
                    SettingValue::Whole { value, .. } => Value::from(value),
                    SettingValue::Choice { chosen, options } => Value::from(options[chosen]),
                    SettingValue::Switch(on) => Value::from(on),
                    SettingValue::Key { value } => Value::from(value),
                    SettingValue::Formula { text, .. } => Value::from(text),
                    // A flow's file is a path on this machine.
                    SettingValue::Text { text } if setting.name == "file" && document.is_flow(id) => {
                        Value::from(portable_path(&text))
                    }
                    SettingValue::Text { text } => Value::from(text),
                    SettingValue::Code { text, .. } => Value::from(text),
                    SettingValue::Table { name } => {
                        let Some((_, table)) = spec_tables.iter().find(|(n, _)| *n == setting.name) else {
                            continue;
                        };
                        let mut object = Map::new();
                        object.insert("name".into(), Value::from(name));
                        object.insert("table".into(), Value::from(table_index(table)));
                        Value::Object(object)
                    }
                    SettingValue::Sample { name, .. } => {
                        let Some(carried) = spec_samples.iter().find(|c| c.setting == setting.name) else {
                            continue;
                        };
                        // A module with no sample yet saves only its name.
                        let mut object = Map::new();
                        object.insert("name".into(), Value::from(name));
                        if carried.audio.is_some() || carried.reference.hash.is_some() {
                            object.insert("sample".into(), Value::from(sample_index(carried)));
                        }
                        Value::Object(object)
                    }
                };
                settings.insert(setting.name.to_string(), value);
            }
            let mut rests = Map::new();
            for (port, input) in spec.inputs().iter().enumerate() {
                // Sound rests at silence, and is saved only where it does not; a minimixer's input
                // only where it is moved, as every module has eleven (engine/src/minimixer.rs).
                let rest = document.rest(id.port(port)).unwrap_or(input.rest);
                let unmoved = rest.to_bits() == input.rest.to_bits();
                if (!input.audio || rest.to_bits() != 0)
                    && !(input.category == calmsynth_engine::minimixer::CATEGORY && unmoved)
                {
                    rests.insert(input.name.to_string(), Value::from(rest));
                }
            }
            SavedModule {
                kind: spec.name().to_string(),
                name: module_name(id),
                voicing: match document.voicing(id).expect("the document's own module") {
                    Voicing::PerVoice => SavedVoicing::PerVoice,
                    Voicing::Global => SavedVoicing::Global,
                    Voicing::Follow => SavedVoicing::Follow,
                    Voicing::PerInputNote => SavedVoicing::PerInputNote,
                },
                settings,
                rests,
                muted: document.muted(id),
                soloed: document.soloed(id),
                bypassed: document.bypassed(id),
                pinned: document.pinned(id, &PinPart::Module),
                pins: document
                    .pins_set(id)
                    .into_iter()
                    .filter_map(|(part, pinned)| match part {
                        PinPart::Input(name) | PinPart::Setting(name) => Some((name, Value::from(pinned))),
                        PinPart::Module => None,
                    })
                    .collect(),
                tempo_sync: document.tempo_synced(id) == Some(true),
                autostack: document.stacked(id) as u32,
                flow: document.flow(id).map(module_name),
            }
        })
        .collect();
    let port_name = |end: End, input: bool| {
        let spec = document.module(end.module).expect("the document's own module");
        let name = if input {
            spec.inputs().get(end.port).map(|i| i.name)
        } else {
            spec.outputs().get(end.port).map(|o| o.name)
        };
        name.unwrap_or_default().to_string()
    };
    let connections = document
        .connections()
        .map(|(_, connection)| SavedConnection {
            from: (module_name(connection.from.module), port_name(connection.from, false)),
            to: (module_name(connection.to.module), port_name(connection.to, true)),
            side: match connection.side {
                Side::Both => None,
                Side::Left => Some(SavedSide::Left),
                Side::Right => Some(SavedSide::Right),
            },
            delayed: connection.delayed,
            combines: match connection.combines {
                Combines::Adds => SavedCombines::Adds,
                Combines::Multiplies => SavedCombines::Multiplies,
            },
        })
        .collect();
    let governs = document
        .governings()
        .map(|(_, governing)| SavedGoverning {
            from: module_name(governing.from),
            to: module_name(governing.to),
            delayed: governing.delayed,
        })
        .collect();
    SavedPatch {
        copied: None,
        calmsynth: FORMAT,
        name: name.map(str::to_string),
        author: None,
        author_tag: None,
        description: None,
        voices: usual_voices(),
        mono: None,
        glide: SavedGlide::default(),
        held: None,
        release_hold: 0.0,
        old_notes: None,
        spares: usual_spares(),
        fade_time: usual_fade(),
        poly_glide: None,
        modules,
        connections,
        governs,
        tables: tables.iter().map(|table| saved_table(table)).collect(),
        samples: samples
            .iter()
            .map(|(reference, audio, embedded)| SavedSample {
                name: reference.name.clone(),
                absolute: reference.absolute.as_deref().map(portable_path),
                relative: reference.relative.clone(),
                hash: reference.hash.map(|hash| format!("{hash:016x}")),
                audio: audio.as_ref().filter(|_| *embedded).map(|audio| {
                    let bytes: Vec<u8> = audio
                        .channels
                        .iter()
                        .flat_map(|channel| channel.iter().flat_map(|s| s.to_le_bytes()))
                        .collect();
                    SavedAudio {
                        rate: audio.rate,
                        channels: audio.channels.len(),
                        data: BASE64.encode(compress(&bytes)),
                    }
                }),
            })
            .collect(),
        macros: Vec::new(),
    }
}

/// Finds a sample's audio at its absolute path, as a WAV file, as the plugin and the command line
/// find one without the controller; none where there is no file there or it cannot be read.
pub fn sample_at_path(reference: &SampleReference) -> Option<Arc<SampleAudio>> {
    let bytes = std::fs::read(reference.absolute.as_ref()?).ok()?;
    let wav = calmsynth_dsp::files::read_wav_sample(&bytes).ok()?;
    Some(Arc::new(SampleAudio::new(wav.channels, wav.rate, wav.root, wav.looped)))
}

/// A saved sample as a reference and, where the patch embeds it or `find` finds it, its audio.
fn loaded_sample(
    n: usize,
    saved: &SavedSample,
    find: &dyn Fn(&SampleReference) -> Option<Arc<SampleAudio>>,
) -> Result<(SampleReference, Option<Arc<SampleAudio>>), String> {
    let hash = match &saved.hash {
        Some(digits) => {
            Some(u64::from_str_radix(digits, 16).map_err(|_| format!("sample {n}'s hash is not hexadecimal"))?)
        }
        None => None,
    };
    let reference = SampleReference {
        name: saved.name.clone(),
        absolute: saved.absolute.as_deref().map(local_path),
        relative: saved.relative.clone(),
        hash,
    };
    let audio = match &saved.audio {
        Some(audio) => {
            let bytes = BASE64.decode(&audio.data).map_err(|_| format!("sample {n} is not base64"))?;
            let bytes = decompress(&bytes).map_err(|_| format!("sample {n} is damaged"))?;
            let floats: Vec<f32> =
                bytes.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
            if audio.channels == 0 || floats.len() % audio.channels != 0 {
                return Err(format!("sample {n} is damaged"));
            }
            let frames = floats.len() / audio.channels;
            let channels = floats.chunks_exact(frames.max(1)).map(<[f32]>::to_vec).collect();
            Some(Arc::new(SampleAudio::new(channels, audio.rate, None, None)))
        }
        None => find(&reference),
    };
    Ok((reference, audio))
}

/// A patch from a file, with [`blank`] for its kinds of module, and samples not embedded found
/// at their absolute paths ([`sample_at_path`]). Where it cannot be read, why, in words to be
/// spoken.
pub fn load(saved: &SavedPatch) -> Result<Document, String> {
    load_finding(saved, blank, &sample_at_path)
}

/// A patch from a file, with `blank` for its kinds of module; tests add kinds of their own.
pub fn load_with(saved: &SavedPatch, blank: impl Fn(&str) -> Option<Arc<dyn ModuleSpec>>) -> Result<Document, String> {
    load_finding(saved, blank, &sample_at_path)
}

/// A patch from a file, with `blank` for its kinds of module and `find` for the audio of its
/// samples that are not embedded. A sample not found leaves its module silent, knowing where the
/// sample was, for the controller to supply.
pub fn load_finding(
    saved: &SavedPatch,
    blank: impl Fn(&str) -> Option<Arc<dyn ModuleSpec>>,
    find: &dyn Fn(&SampleReference) -> Option<Arc<SampleAudio>>,
) -> Result<Document, String> {
    if saved.calmsynth > FORMAT {
        return Err(format!(
            "this patch is from a newer CalmSynth, format {}; this one reads format {FORMAT}",
            saved.calmsynth
        ));
    }
    // Before format 12, sound that was already one signal was played past the summed voices,
    // untouched by their amplitude and dB. Which sound that is comes of how the patch's modules
    // settle, per voice or not, which only the document knows; so this one step is taken on the
    // document once it is made, below, and not on the file (`migrate`).
    let past_the_sums = saved.calmsynth < 12;
    // One saved in an earlier format is brought to this one first, and read as this one.
    let saved = &*migrated(saved);
    let tables = saved
        .tables
        .iter()
        .enumerate()
        .map(|(n, table)| {
            let bytes = BASE64.decode(&table.data).map_err(|_| format!("wavetable {n} is not base64"))?;
            let bytes = decompress(&bytes).map_err(|_| format!("wavetable {n} is damaged"))?;
            Wavetable::from_saved(&bytes).map(Arc::new).map_err(|error| format!("wavetable {n}: {error}"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let samples = saved
        .samples
        .iter()
        .enumerate()
        .map(|(n, sample)| loaded_sample(n, sample, find))
        .collect::<Result<Vec<_>, String>>()?;

    let mut document = Document::new();
    let mut ids: Vec<(String, ModuleId)> = Vec::new();
    let mut output_taken = false;
    for module in &saved.modules {
        let what = |error: &dyn std::fmt::Display| format!("{}: {error}", module.name);
        if ids.iter().any(|(name, _)| *name == module.name) {
            return Err(format!("two modules are called {}", module.name));
        }
        let id = if module.kind == "output" {
            if output_taken {
                return Err("there are two outputs".into());
            }
            if !module.settings.is_empty() {
                return Err(what(&"the output has no settings"));
            }
            output_taken = true;
            let output = document.output();
            document.rename(output, &module.name).map_err(|e| what(&e))?;
            output
        } else {
            let mut spec = blank(&module.kind)
                .ok_or_else(|| format!("{} is a {}, which this CalmSynth does not have", module.name, module.kind))?;
            // The file has the settings in alphabetical order; they are set in the order the
            // kind lists them, which is the order that makes sense of them: the instrument kit's
            // "preset" first, which starts the kit afresh, and then what the file changed of
            // it. A setting one choice of another offers and the rest do not, as the splitter's
            // latency is linear phase's alone, or that the kind does not list yet, is put off
            // until the others are set, and only then is one the module does not offer an error.
            let listed: Vec<&'static str> = spec.settings().iter().map(|s| s.name).collect();
            let mut waiting: Vec<(String, Value)> = Vec::new();
            for pass in 0..2 {
                let settings: Vec<(String, Value)> = if pass == 0 {
                    let mut settings: Vec<(String, Value)> =
                        module.settings.iter().map(|(n, v)| (n.clone(), v.clone())).collect();
                    // A wavetable oscillator saved before it had a choice of interpolation
                    // crossfaded, which a new one no longer does.
                    if module.kind == "wavetable" && !module.settings.contains_key("interpolation") {
                        settings.push(("interpolation".into(), Value::from("crossfade")));
                    }
                    // And one saved before it had a choice of random seed drew by note, which a
                    // new one no longer does.
                    if module.kind == "wavetable" && !module.settings.contains_key("random seed") {
                        settings.push(("random seed".into(), Value::from("by note")));
                    }
                    // And one saved before it had a rebuild time rebuilt every 7 ms, where a new
                    // one rebuilds every 3.
                    if module.kind == "wavetable" && !module.settings.contains_key("rebuild time") {
                        settings.push((
                            "rebuild time".into(),
                            Value::from(calmsynth_engine::modules::WavetableOscillator::OLD_REBUILD_MILLISECONDS),
                        ));
                    }
                    // An object-based kit saved before it had postprocessing gave out what the
                    // room gave, where a new one limits and softens it.
                    if module.kind == "object-based" && !module.settings.contains_key("postprocessing") {
                        settings.push(("postprocessing".into(), Value::from("none")));
                    }
                    settings.sort_by_key(|(name, _)| listed.iter().position(|&l| l == name).unwrap_or(usize::MAX));
                    settings
                } else {
                    // In the order the module lists them now that the first pass has set it up,
                    // as a flow's wavetable control lists how many tables before each table;
                    // choices last, as their options may be named by what comes before, and
                    // a numbered part the module does not list yet ("table 2") after its count.
                    let listed: Vec<&'static str> = spec.settings().iter().map(|s| s.name).collect();
                    let mut settings = std::mem::take(&mut waiting);
                    settings.sort_by_key(|(name, value)| {
                        let place = listed.iter().position(|&l| l == name).unwrap_or(usize::MAX - 1);
                        (value.is_string() && !name.starts_with("table "), place)
                    });
                    settings
                };
                for (name, value) in &settings {
                    if SETTINGS_NOW_INPUTS.contains(&(module.kind.as_str(), name.as_str())) {
                        continue;
                    }
                    let (name, value) = &renamed(module, name, value);
                    let Some(setting) = spec.settings().into_iter().find(|s| s.name == name) else {
                        if pass == 0 {
                            waiting.push((name.to_string(), value.clone()));
                            continue;
                        }
                        return Err(what(&format!("there is no setting called {name}")));
                    };
                    // Likewise a choice the module does not offer yet, as an FM kit's operator
                    // fed back from an operator the file adds further on.
                    if pass == 0
                        && let SettingValue::Choice { options, .. } = &setting.value
                        && let Some(words) = value.as_str()
                        && !options.contains(&words)
                    {
                        waiting.push((name.to_string(), value.clone()));
                        continue;
                    }
                    let change = change(name, value, &setting.value, &tables, &samples).map_err(|e| what(&e))?;
                    let Some(change) = change else {
                        continue;
                    };
                    spec = spec.with_setting(name, &change).map_err(|e| what(&format!("{name}, {e}")))?;
                }
            }
            document.add_named(compiled(spec), module.name.clone())
        };
        let voicing = match module.voicing {
            SavedVoicing::PerVoice => Voicing::PerVoice,
            SavedVoicing::Global => Voicing::Global,
            SavedVoicing::Follow => Voicing::Follow,
            SavedVoicing::PerInputNote => Voicing::PerInputNote,
        };
        if Some(voicing) != document.voicing(id) {
            document.set_voicing(id, voicing).map_err(|e| what(&e))?;
        }
        document.set_muted(id, module.muted).map_err(|e| what(&e))?;
        document.set_soloed(id, module.soloed).map_err(|e| what(&e))?;
        document.set_bypassed(id, module.bypassed).map_err(|e| what(&e))?;
        if module.pinned {
            document.set_pinned(id, PinPart::Module, true).map_err(|e| what(&e))?;
        }
        // A pin on a part the module no longer has is let go.
        for (name, pinned) in &module.pins {
            let is_input = document.module(id).is_some_and(|spec| spec.inputs().iter().any(|i| &i.name == name));
            let part = if is_input { PinPart::Input(name.clone()) } else { PinPart::Setting(name.clone()) };
            let _ = document.set_pinned(id, part, pinned.as_bool().unwrap_or(false));
        }
        if module.tempo_sync {
            document.set_tempo_synced(id, true).map_err(|e| what(&format!("{}, {e}", calmsynth_engine::TEMPO_SYNC)))?;
        }
        if module.autostack != 1 {
            document
                .set_stacked(id, module.autostack as usize)
                .map_err(|e| what(&format!("{}, {e}", calmsynth_engine::AUTOSTACK)))?;
        }
        let inputs = document.module(id).expect("added above").inputs();
        for (name, value) in &upgraded(module) {
            // The frequency the upgrade gives an old oscillator is for those that have one; a
            // sampler with its key tracking off has a pitch and no frequency.
            if name == "frequency"
                && !module.rests.contains_key("frequency")
                && !inputs.iter().any(|input| input.name == "frequency")
            {
                continue;
            }
            let port = inputs
                .iter()
                .position(|input| input.name == name)
                .ok_or_else(|| what(&format!("there is no input called {name}")))?;
            let rest = value.as_f64().ok_or_else(|| what(&format!("{name} is not a number")))?;
            document.set_rest(id.port(port), rest as f32).map_err(|e| what(&e))?;
        }
        ids.push((module.name.clone(), id));
    }
    // Each module into its flow, once every flow is made.
    for module in &saved.modules {
        let Some(flow) = &module.flow else {
            continue;
        };
        let find = |name: &String| ids.iter().find(|(each, _)| each == name).map(|&(_, id)| id);
        let id = find(&module.name).expect("made above");
        let flow_id = find(flow).ok_or_else(|| format!("{}: its flow, {flow}, is not in the patch", module.name))?;
        document.set_flow(id, Some(flow_id)).map_err(|e| format!("{}: {flow}: {e}", module.name))?;
    }

    let end = |document: &Document, (module, port): &(String, String), input: bool| -> Result<End, String> {
        let id = ids
            .iter()
            .find(|(name, _)| name == module)
            .map(|&(_, id)| id)
            .ok_or_else(|| format!("a connection names {module}, which is not in the patch"))?;
        let spec = document.module(id).expect("added above");
        let names: Vec<&str> = if input {
            spec.inputs().iter().map(|i| i.name).collect()
        } else {
            spec.outputs().iter().map(|o| o.name).collect()
        };
        // A port renamed since a patch was saved is found by its old name too.
        let port = RENAMED_PORTS
            .iter()
            .find(|&&(kind, was, _)| kind == spec.name() && was == port)
            .map_or(port.as_str(), |&(_, _, is)| is);
        let port_number = names
            .iter()
            .position(|name| *name == port)
            .ok_or_else(|| format!("{module} has no {} called {port}", if input { "input" } else { "output" }))?;
        Ok(id.port(port_number))
    };
    for connection in &saved.connections {
        let gone = ids
            .iter()
            .find(|(name, _)| *name == connection.to.0)
            .and_then(|&(_, id)| document.module(id))
            .is_some_and(|spec| GONE_INPUTS.contains(&(spec.name(), connection.to.1.as_str())));
        if gone {
            continue;
        }
        let (from, to) = (end(&document, &connection.from, false)?, end(&document, &connection.to, true)?);
        let what = |error: &dyn std::fmt::Display| {
            format!("{} {} to {} {}: {error}", connection.from.0, connection.from.1, connection.to.0, connection.to.1)
        };
        let side = match connection.side {
            None => Side::Both,
            Some(SavedSide::Left) => Side::Left,
            Some(SavedSide::Right) => Side::Right,
        };
        let made = document.connect_side(from, to, side).map_err(|e| what(&e))?;
        // Set at once, so that every cycle is delayed where it was when the patch was saved.
        if made.delayed != connection.delayed {
            document.set_delayed(made.id, connection.delayed).map_err(|e| what(&e))?;
        }
        let combines = match connection.combines {
            SavedCombines::Adds => Combines::Adds,
            SavedCombines::Multiplies => Combines::Multiplies,
        };
        document.set_combines(made.id, combines).map_err(|e| what(&e))?;
    }
    if past_the_sums {
        document.keep_past_the_sums();
    }
    for governing in &saved.governs {
        let module = |name: &String| {
            ids.iter()
                .find(|(other, _)| other == name)
                .map(|&(_, id)| id)
                .ok_or_else(|| format!("no module called {name}"))
        };
        let what = |error: &dyn std::fmt::Display| format!("{} governing {}: {error}", governing.from, governing.to);
        let made = document.govern(module(&governing.from)?, module(&governing.to)?).map_err(|e| what(&e))?;
        if made.delayed != governing.delayed {
            document.set_delayed(made.id, governing.delayed).map_err(|e| what(&e))?;
        }
    }
    Ok(document)
}

/// A module's rests as they are read now: those of inputs that were settings or are gone, and a
/// sampler's start offset, as above and below. An oscillator saved on 29 September 2026 before it had
/// a frequency played its pitch, in semitones from 440 Hz, with no key tracking; it has the
/// frequency that pitch was, so that it sounds as it did.
fn upgraded(module: &SavedModule) -> Map<String, Value> {
    let mut rests = module.rests.clone();
    // A multiband compressor's ratio, upward ratio, attack, and release were shared by its bands
    // until 4 October 2026, when each band was given its own: each band takes the shared one.
    if module.kind == "multiband compressor" {
        let bands = module.settings.get("bands").and_then(Value::as_u64).unwrap_or(3);
        for name in MULTIBAND_SHARED {
            if let Some(value) = rests.remove(*name) {
                for band in 1..=bands {
                    rests.entry(format!("band {band} {name}")).or_insert_with(|| value.clone());
                }
            }
        }
    }
    for &(kind, name) in GONE_INPUTS {
        if kind == module.kind {
            rests.remove(name);
        }
    }
    for &(kind, name) in SETTINGS_NOW_INPUTS {
        if kind == module.kind && !rests.contains_key(name) {
            if let Some(value) = module.settings.get(name) {
                rests.insert(name.into(), value.clone());
            }
        }
    }
    // A sampler's start offset was seconds after its start point, which it has become.
    if module.kind == "sampler" {
        if let Some(offset) = rests.remove("start offset").and_then(|v| v.as_f64()) {
            let start = rests.get("start point").and_then(Value::as_f64).unwrap_or(0.0);
            rests.insert("start point".into(), Value::from(start + offset));
        }
    }
    // A sound script's part's "place", where along its body it is pushed, became its strike
    // point where it is struck and its contact point where something goes along it, on 7
    // December 2026, with the setting above.
    if module.kind == "sound script" {
        let places: Vec<String> =
            rests.keys().filter(|name| name.starts_with("part ") && name.ends_with(" place")).cloned().collect();
        for was in places {
            let part = &was[..was.len() - " place".len()];
            let kind = module.settings.get(&format!("{part} kind")).and_then(Value::as_str);
            let is = format!("{part} {}", if kind.is_none_or(|kind| kind == "struck") { "strike point" } else { "contact point" });
            if let Some(value) = rests.remove(&was) {
                rests.entry(is).or_insert(value);
            }
        }
        // And a part's values as they are called now (8 December 2026), a point's time and
        // value being called as they were.
        let values: Vec<String> = rests.keys().filter(|name| script_part(name).is_some()).cloned().collect();
        for was in values {
            let Some((part, what)) = script_part(&was) else { continue };
            if what.starts_with("point ") {
                continue;
            }
            let kind = module.settings.get(&format!("{part} kind")).and_then(Value::as_str);
            let is = format!("{part} {}", script_value(kind, what));
            if is != was {
                if let Some(value) = rests.remove(&was) {
                    rests.entry(is).or_insert(value);
                }
            }
        }
    }
    // An input renamed since the patch was saved rests where it did under its old name.
    for &(kind, was, is) in RENAMED_PORTS {
        if kind == module.kind && !rests.contains_key(is) {
            if let Some(value) = rests.remove(was) {
                rests.insert(is.into(), value);
            }
        }
    }
    let untracked = module.settings.get("key tracking").and_then(Value::as_f64) == Some(0.0);
    if untracked && !rests.contains_key("frequency") {
        if let Some(pitch) = rests.get("pitch").and_then(Value::as_f64) {
            let hertz = 440.0 * 2f64.powf(pitch / 12.0);
            rests.insert("frequency".into(), Value::from(hertz as f32));
        }
    }
    rests
}

/// A sound script's part, "part 2", and what of it a name says after: "part 2 point 3 curve" is
/// "part 2" and "point 3 curve".
fn script_part(name: &str) -> Option<(&str, &str)> {
    let rest = name.strip_prefix("part ")?;
    let digits = rest.find(' ')?;
    rest[..digits].parse::<u32>().ok()?;
    let part = "part ".len() + digits;
    Some((&name[..part], &name[part + 1..]))
}

/// One of a sound script's part's values as it is called now, for a part of `kind`. The kit's
/// names were made plainer on 8 December 2026, the day after it was made (Rory: they sound a bit
/// stilted and archaic), and two things called one name were told apart: a blast's length
/// became its duration, a dropped part's being how long the thing is; and a rolling part's
/// flaw its flat spots, a body's flaw being its beating.
fn script_value<'a>(kind: Option<&str>, was: &'a str) -> &'a str {
    match was {
        "pace" => "rate",
        "density" => "rate",
        "uneven" => "variation",
        "eccentric" => "off centre",
        "alternate" => "tick-tock",
        "least speed" => "minimum speed",
        "most speed" => "maximum speed",
        "exponent" => "size spread",
        "flaw" => "flat spots",
        "friction falls over" => "slip range",
        "turns" => "rotation speed",
        "shudders at" => "wobble speed",
        "least" => "smallest bubble",
        "most" => "largest bubble",
        "length" if kind == Some("blast") => "duration",
        "across" => "opening size",
        "gust pace" => "gust rate",
        "steepness" => "loudness growth",
        other => other,
    }
}

/// A sound script's setting as it is called now, and its choice as it is called now (8 December
/// 2026, as [`script_value`]); and its "place", where it is heard, which became "surroundings"
/// on 7 December 2026, the day it was made: a part's place along its body was called the same,
/// and Rory could not tell what the setting did.
fn script_setting(module: &SavedModule, name: &str, value: &Value) -> (String, Value) {
    let top = match name {
        "place" => "surroundings",
        "trees to the hectare" => "tree density",
        "directions" => "angle convention",
        "housing open" => "housing openness",
        "housing mount" => "housing coupling",
        "housing boxy" => "housing resonance",
        other => other,
    };
    let Some((part, what)) = script_part(top) else {
        return (top.to_string(), value.clone());
    };
    let words = value.as_str();
    if what.starts_with("point ") {
        if let Some(point) = what.strip_suffix(" sets").or_else(|| what.strip_suffix(" action")) {
            let kind = module.settings.get(&format!("{part} kind")).and_then(Value::as_str);
            let does = words.map(|was| if was == "fires" { "trigger" } else { script_value(kind, was) });
            return (format!("{part} {point} action"), does.map_or_else(|| value.clone(), Value::from));
        }
        if what.ends_with(" curve") {
            let curve = words.map(|was| match was {
                "held" => "hold",
                "straight" => "linear",
                "even in ratio" => "exponential",
                "eased" => "smooth",
                other => other,
            });
            return (name.to_string(), curve.map_or_else(|| value.clone(), Value::from));
        }
        return (name.to_string(), value.clone());
    }
    let now = match what {
        "held" => "damping",
        "flaw" => "beating",
        "meets" => "striker material",
        "mass" => "striker mass",
        "radius" => "striker radius",
        "even" => "normalize",
        "follows" => "speed to loudness",
        "housed" => "in housing",
        other => other,
    };
    (format!("{part} {now}"), value.clone())
}

/// A setting as it is called now, where a patch saved on 29 September 2026 called it otherwise: an
/// oscillator's "runs free" switch and an envelope's "begins again" became "retrigger".
fn renamed(module: &SavedModule, name: &str, value: &Value) -> (String, Value) {
    let kind = module.kind.as_str();
    if kind == "sound script" {
        return script_setting(module, name, value);
    }
    // The instrument kit's "instrument" became "preset" on 3 October 2026, at Rory's word that
    // a list of presets is what it is, and its soundboard's "modes" and "aspect" took the
    // soundboard's name, as its inputs did.
    if kind == "instrument" {
        let now = match name {
            "instrument" => "preset",
            "modes" => "soundboard modes",
            "aspect" => "soundboard aspect",
            other => other,
        };
        return (now.to_string(), value.clone());
    }
    // The wavetable oscillator's warp choices became "warp mode" and "spectral warp mode" on 5
    // October 2026, at Rory's asking, when each went beside its amount in a category of its own:
    // the setting and the input had had one name.
    if kind == "wavetable" {
        let now = match name {
            "warp" => "warp mode",
            "spectral warp" => "spectral warp mode",
            other => other,
        };
        return (now.to_string(), value.clone());
    }
    match (name, value) {
        ("runs free", Value::Bool(free)) => {
            ("retrigger".into(), Value::from(if *free { "free running" } else { "every note" }))
        }
        ("begins again", _) => ("retrigger".into(), value.clone()),
        _ => (name.to_string(), value.clone()),
    }
}

/// A formula setting's formula as the table the engine plays, which knows no formulas: a
/// curve's along its segment, a resonator's for each mode's number, and a function's from -1
/// to 1.
pub fn formula_table(text: &str, about: FormulaAbout) -> Result<Vec<f32>, calmsynth_wavetables::FormulaError> {
    match about {
        FormulaAbout::Curve => calmsynth_wavetables::curve(text),
        FormulaAbout::ModeRatio | FormulaAbout::ModeLevel => calmsynth_wavetables::modes(text, about.places()),
        FormulaAbout::Function => calmsynth_wavetables::function(text),
        FormulaAbout::Copies => calmsynth_wavetables::copies(text),
    }
}

/// The change that sets a formula worked into `table`: for a function, with the formula as a
/// program for the audio thread beside the table, where it can be one; a formula with `rand` in
/// it cannot, and is the table alone, as every other kind of formula is.
pub fn formula_change(text: &str, about: FormulaAbout, table: Vec<f32>) -> SettingChange {
    let program = (about == FormulaAbout::Function)
        .then(|| {
            calmsynth_wavetables::Formula::parse(text, calmsynth_wavetables::About::Function)
                .and_then(|formula| formula.program())
                .ok()
        })
        .flatten();
    match program {
        Some(program) => SettingChange::Program(Arc::new(program), Arc::from(table), text.to_string()),
        None => SettingChange::Formula(Arc::from(table), text.to_string()),
    }
}

/// Code compiled for a code module as its variables stand, of `text` where it is given and of
/// its own code where not; or why it cannot be, in words to be spoken.
pub fn compile_code(
    source: &calmsynth_engine::modules::CodeSource,
    text: Option<&str>,
    spectrum: Option<&str>,
) -> Result<calmsynth_engine::settings::CompiledCode, String> {
    use calmsynth_engine::modules::{CodeUnit, VariableKind, VariableType};
    use calmsynth_wavetables::code::{
        Curve, Declared, Distribution, Edge, Element, Kind, Measuring, Rounding, Type, Unit,
    };
    let unit = |unit: CodeUnit| match unit {
        CodeUnit::None => Unit::None,
        CodeUnit::Hz => Unit::Hz,
        CodeUnit::Seconds => Unit::Seconds,
        CodeUnit::Samples => Unit::Samples,
        CodeUnit::Db => Unit::Db,
        CodeUnit::Gain => Unit::Gain,
        CodeUnit::Semitones => Unit::Semitones,
        CodeUnit::Cycles => Unit::Cycles,
        CodeUnit::Radians => Unit::Radians,
        CodeUnit::Metres => Unit::Metres,
        CodeUnit::MetresPerSecond => Unit::MetresPerSecond,
        CodeUnit::Milliseconds => Unit::Milliseconds,
        CodeUnit::Octaves => Unit::Octaves,
        CodeUnit::Cents => Unit::Cents,
        CodeUnit::Degrees => Unit::Degrees,
        CodeUnit::Centimetres => Unit::Centimetres,
        CodeUnit::Millimetres => Unit::Millimetres,
    };
    let curve = |chosen: usize| [Curve::Tanh, Curve::Cubic, Curve::Sine, Curve::Hard][chosen.min(3)];
    let rounding =
        |chosen: usize| [Rounding::Nearest, Rounding::Down, Rounding::Up, Rounding::TowardsZero][chosen.min(3)];
    let base: Vec<Declared> = source
        .variables
        .iter()
        .map(|variable| {
            let kind = match variable.kind {
                VariableKind::Input => Kind::Input,
                VariableKind::State => Kind::State,
                VariableKind::Output => Kind::Output,
            };
            let ty = match variable.ty {
                VariableType::Number => Type::Number,
                VariableType::History => Type::History(variable.history),
                VariableType::DelayLine => {
                    Type::Delay { length: variable.history, interpolation: variable.interpolation }
                }
                VariableType::Phase => Type::Phase,
                VariableType::Smoothed => Type::Smoothed {
                    seconds: variable.seconds as f32,
                    release: variable.release.unwrap_or(variable.seconds) as f32,
                },
                VariableType::Array => Type::Array {
                    length: variable.length,
                    columns: variable.columns,
                    interpolation: variable.interpolation,
                    element: {
                        let (low, high) = (variable.low as f32, variable.high as f32);
                        match variable.element {
                            1 => Element::Phase,
                            2 => Element::Clamped { low, high },
                            3 => Element::Wrapped { low, high },
                            4 => Element::Folded { low, high },
                            5 => Element::Saturated { curve: curve(variable.curve), limit: variable.limit as f32 },
                            6 => Element::Whole { rounding: rounding(variable.rounding), modulo: variable.modulo },
                            7 => Element::Smoothed {
                                seconds: variable.seconds as f32,
                                release: variable.release.unwrap_or(variable.seconds) as f32,
                            },
                            8 => Element::Slewed { rise: variable.rise as f32, fall: variable.fall as f32 },
                            _ => Element::Number,
                        }
                    },
                },
                VariableType::Clamped => Type::Clamped { low: variable.low as f32, high: variable.high as f32 },
                VariableType::Wrapped => Type::Wrapped { low: variable.low as f32, high: variable.high as f32 },
                VariableType::Folded => Type::Folded { low: variable.low as f32, high: variable.high as f32 },
                VariableType::Saturated => {
                    Type::Saturated { curve: curve(variable.curve), limit: variable.limit as f32 }
                }
                VariableType::Whole => Type::Whole { rounding: rounding(variable.rounding), modulo: variable.modulo },
                VariableType::Slewed => Type::Slewed { rise: variable.rise as f32, fall: variable.fall as f32 },
                VariableType::Decaying => Type::Decaying { seconds: variable.seconds as f32 },
                VariableType::Timer => Type::Timer,
                VariableType::Integrated => Type::Integrated { leak: variable.seconds as f32 },
                VariableType::Differentiated => Type::Differentiated,
                VariableType::Measured => Type::Measured {
                    measuring: [
                        Measuring::Mean,
                        Measuring::Rms,
                        Measuring::Minimum,
                        Measuring::Maximum,
                        Measuring::Peak,
                    ][variable.statistic.min(4)],
                    length: variable.length,
                    seconds: variable.seconds as f32,
                },
                VariableType::Complex => Type::Complex,
                VariableType::Trigger => Type::Trigger {
                    edge: [Edge::Rising, Edge::Falling, Edge::Either][variable.edge.min(2)],
                    threshold: variable.threshold as f32,
                },
                VariableType::Noise => Type::Noise {
                    distribution: [
                        Distribution::Uniform,
                        Distribution::Gaussian,
                        Distribution::Pink,
                        Distribution::Brown,
                        Distribution::Walk,
                    ][variable.distribution.min(4)],
                    low: variable.low as f32,
                    high: variable.high as f32,
                    speed: variable.speed as f32,
                },
            };
            let declared = Declared::typed(&variable.name, kind, ty).in_unit(unit(variable.unit));
            let declared = if variable.watched && !variable.ty.unwatched() { declared.watched() } else { declared };
            let declared = if kind == Kind::Input { declared.given(unit(variable.given)) } else { declared };
            if variable.ty == VariableType::Array {
                let values = variable
                    .values
                    .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
                    .filter(|value| !value.is_empty())
                    .map(|value| {
                        value
                            .parse::<f32>()
                            .map_err(|_| format!("{}'s values: \"{value}\" is not a number", variable.name))
                    })
                    .collect::<Result<Vec<f32>, String>>()?;
                Ok(declared.beginning(values))
            } else {
                Ok(declared)
            }
        })
        .collect::<Result<Vec<Declared>, String>>()?;
    // Played together, an input or an output is two, its channels.
    let declared: Vec<Declared> = base
        .iter()
        .flat_map(|declared| {
            if source.together && declared.kind != Kind::State {
                vec![
                    Declared { name: format!("{}.left", declared.name), ..declared.clone() },
                    Declared { name: format!("{}.right", declared.name), ..declared.clone() },
                ]
            } else {
                vec![declared.clone()]
            }
        })
        .collect();
    let (code, mut conversions) =
        calmsynth_wavetables::code::compile_using(text.unwrap_or(&source.text), &declared, &source.library)
            .map_err(|error| error.to_string())?;
    let spectrum_text = spectrum.unwrap_or(&source.spectrum);
    let spectrum = if spectrum_text.trim().is_empty() {
        None
    } else {
        // A bin's own names and the window's arrays first, then the module's inputs, held for
        // the window, and its states and arrays, the spectrum's own; its outputs are the sample
        // code's.
        // On bands, the code's sections are bands, as many as there are so many to an octave, and
        // its number is the band's; on bins, the window's bins.
        let (sections, number) = match source.bands {
            Some(per_octave) => (calmsynth_dsp::spectrum::band_count(per_octave.max(1)) as u32, "band"),
            None => (calmsynth_dsp::spectrum::Transforms::new(source.window_bits, source.overlap).bins() as u32, "bin"),
        };
        let own = ["bin", "band", "f", "mag", "phase", "mags", "phases", "channel"];
        if let Some(taken) = base.iter().find(|d| own.contains(&d.name.trim().to_lowercase().as_str())) {
            return Err(format!("spectrum: {} is a name of the spectrum's own; give the variable another", taken.name));
        }
        let mut declared = vec![
            Declared::typed("mags", Kind::State, Type::array(sections)),
            Declared::typed("phases", Kind::State, Type::array(sections)),
        ];
        declared
            .extend(base.iter().filter(|d| d.kind == Kind::Input).map(|d| Declared { watched: false, ..d.clone() }));
        // Which channel the window is of, held with the inputs: 0 the left, 1 the right.
        declared.push(Declared::new("channel", Kind::Input, 0));
        declared.extend([
            Declared::new(number, Kind::Input, 0),
            Declared::new("f", Kind::Input, 0).in_unit(Unit::Hz),
            Declared::new("mag", Kind::Through, 8),
            Declared::new("phase", Kind::Through, 8),
        ]);
        declared
            .extend(base.iter().filter(|d| d.kind == Kind::State).map(|d| Declared { watched: false, ..d.clone() }));
        let (spectrum, more) = calmsynth_wavetables::code::compile_using(spectrum_text, &declared, &source.library)
            .map_err(|error| format!("spectrum, {error}"))?;
        conversions.extend(more.into_iter().map(|c| format!("spectrum, {c}")));
        Some(Arc::new(spectrum))
    };
    Ok(calmsynth_engine::settings::CompiledCode { code: Arc::new(code), conversions: conversions.into(), spectrum })
}

/// The library files `text`'s `#! use` lines name, each `<name>.ccm` in the first of `folders`
/// that has one, the folders above them not looked in (Rory, 4 November 2026): the .ccm file's
/// own folder, where code comes from one, and then the library folder; and those they name in
/// turn, looked for in the same folders, each by its name and its text, in the order first
/// named. A name with no file is left out, for the module's own copy, if it has one, to stand in.
pub fn read_library(text: &str, folders: &[&std::path::Path]) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut missing: Vec<(String, String)> = Vec::new();
    loop {
        let mut all = found.clone();
        all.extend(missing.iter().cloned());
        match calmsynth_wavetables::code::used_files(text, &all) {
            Ok(_) => return found,
            Err((_, name, _)) => {
                let held = folders.iter().find_map(|at| std::fs::read_to_string(at.join(format!("{name}.ccm"))).ok());
                match held {
                    Some(held) => found.push((name, held)),
                    None => missing.push((name, String::new())),
                }
            }
        }
    }
}

/// A module with its code compiled as its variables stand, where it has code still to be
/// compiled; the module as it is otherwise. Code that does not compile is kept, saying why.
pub fn compiled(spec: Arc<dyn ModuleSpec>) -> Arc<dyn ModuleSpec> {
    let Some(source) = spec.code_source().filter(|source| !source.compiled) else {
        return spec;
    };
    let compiled = compile_code(&source, None, None);
    let change = SettingChange::Code { text: source.text, compiled: Some(compiled) };
    spec.with_setting(calmsynth_engine::modules::CodeModule::CODE, &change).unwrap_or(spec)
}

/// A saved setting's value as the change that puts it on a module whose setting is `now`, or
/// none where the setting is to stay as the module is made: a sampler saved with no sample.
fn change(
    name: &str,
    value: &Value,
    now: &SettingValue,
    tables: &[Arc<Wavetable>],
    samples: &[(SampleReference, Option<Arc<SampleAudio>>)],
) -> Result<Option<SettingChange>, String> {
    let wrong = || format!("{name} is not what it should be");
    Ok(Some(match now {
        SettingValue::Number { .. } => SettingChange::Number(value.as_f64().ok_or_else(wrong)?),
        SettingValue::Whole { .. } | SettingValue::Key { .. } => {
            SettingChange::Whole(value.as_i64().ok_or_else(wrong)?)
        }
        // A choice that was a switch when the patch was saved, its first option "off", as an
        // undersampler's antialiasing was on 29 November 2026: off, or the first that is not.
        SettingValue::Choice { options, .. } if value.is_boolean() && options.first() == Some(&"off") => {
            SettingChange::Choice(usize::from(value.as_bool() == Some(true)).min(options.len() - 1))
        }
        SettingValue::Choice { options, .. } => {
            let words = value.as_str().ok_or_else(wrong)?;
            let chosen = options
                .iter()
                .position(|option| *option == words)
                .ok_or_else(|| format!("{name} cannot be {words}"))?;
            SettingChange::Choice(chosen)
        }
        SettingValue::Switch(_) => SettingChange::Switch(value.as_bool().ok_or_else(wrong)?),
        SettingValue::Text { .. } => SettingChange::Text(value.as_str().ok_or_else(wrong)?.to_string()),
        // Code is saved as it was typed, and compiled once the module's variables are loaded.
        SettingValue::Code { .. } => {
            SettingChange::Code { text: value.as_str().ok_or_else(wrong)?.to_string(), compiled: None }
        }
        // A formula is saved as it was typed, and worked out again when the patch is loaded.
        SettingValue::Formula { about, .. } => {
            let text = value.as_str().ok_or_else(wrong)?;
            let table = formula_table(text, *about).map_err(|error| format!("{name}: {error}"))?;
            formula_change(text, *about, table)
        }
        SettingValue::Table { .. } => {
            let table = value
                .get("table")
                .and_then(Value::as_u64)
                .and_then(|n| tables.get(n as usize))
                .ok_or_else(|| format!("{name} names a wavetable the patch does not have"))?;
            let called = value.get("name").and_then(Value::as_str).unwrap_or_default();
            SettingChange::Table(Arc::clone(table), called.to_string())
        }
        SettingValue::Sample { .. } => {
            let Some(index) = value.get("sample") else {
                return Ok(None);
            };
            let (reference, audio) = index
                .as_u64()
                .and_then(|n| samples.get(n as usize))
                .ok_or_else(|| format!("{name} names a sample the patch does not have"))?;
            SettingChange::Sample(SampleChange { audio: audio.clone(), reference: reference.clone(), fresh: false })
        }
    }))
}

/// The patch as the text of a file.
pub fn to_text(saved: &SavedPatch) -> String {
    serde_json::to_string_pretty(saved).expect("a saved patch always serialises")
}

/// A patch from the text of a file.
pub fn from_text(text: &str) -> Result<SavedPatch, String> {
    serde_json::from_str(text).map_err(|error| format!("this is not a CalmSynth patch: {error}"))
}

/// Ports renamed since patches were first saved: the kind, the old name, and the new. A sample
/// and hold's output was "random" until it became an oscillator, on 29 September 2026; a
/// sampler's start offset became its start point on 30 September 2026, its rest the two added.
const RENAMED_PORTS: &[(&str, &str, &str)] = &[
    ("sample and hold", "random", "audio"),
    ("sampler", "start offset", "start point"),
    // The instrument kit's soundboard, 3 October 2026: its inputs take its name, so that
    // "decay" is not beside "bass decay" on the command line.
    ("instrument", "frequency", "soundboard frequency"),
    ("instrument", "decay", "soundboard decay"),
    ("instrument", "top decay", "soundboard top decay"),
    ("instrument", "strike point", "soundboard strike point"),
    ("instrument", "pickup point", "soundboard pickup point"),
    ("instrument", "level", "soundboard level"),
    ("instrument", "strings level", "soundboard strings level"),
];

/// Inputs there are no longer, the kind and the name, whose rests and connections a saved patch
/// is loaded without. A string's brightness, in harmonics, gave way to its top decay on 30
/// September 2026, when its loop's filters were found to put its partials out of tune.
/// A multiband compressor's ratio, upward ratio, attack, and release, shared by its bands until
/// 4 October 2026 and each band's own since: a saved rest is every band's, and a connection to
/// one is lost.
const GONE_INPUTS: &[(&str, &str)] = &[
    ("string", "brightness"),
    ("multiband compressor", "ratio"),
    ("multiband compressor", "upward ratio"),
    ("multiband compressor", "attack"),
    ("multiband compressor", "release"),
];

/// The multiband compressor's inputs that were shared and are each band's.
const MULTIBAND_SHARED: &[&str] = &["ratio", "upward ratio", "attack", "release"];

/// Settings that became inputs, the kind and the name, whose saved value is where the input
/// rests. An envelope's times and sustain were settings until 30 September 2026, and a
/// sampler's points until later that day.
const SETTINGS_NOW_INPUTS: &[(&str, &str)] = &[
    // A sound script's loop time, a setting for an hour on 8 December 2026: an input, so that
    // it follows the host's tempo with the script's length.
    ("sound script", "loop time"),
    ("envelope", "attack"),
    ("envelope", "decay"),
    ("envelope", "sustain"),
    ("envelope", "release"),
    ("sampler", "start point"),
    ("sampler", "end point"),
    ("sampler", "loop start"),
    ("sampler", "loop end"),
    ("sampler", "crossfade"),
];
