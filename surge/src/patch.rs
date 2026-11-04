//! A Surge XT patch read into what Surge holds in memory once it has loaded it: every parameter by
//! its streaming name, with its value and flags, the modulation routings, the step sequences,
//! MSEGs and formulae of the LFOs, the macros, the oscillators' wavetables and extra settings, the
//! tuning, and the rest a patch carries that bears on its sound; all with Surge's upgrades for
//! older revisions applied (upgrade.rs lists them), so that a revision-9 patch comes out as
//! Surge XT, at revision 31, would play it. Nothing here is CalmSynth's; mapping this onto
//! modules is the importer's.
//!
//! The reading follows SurgePatch::load_patch and load_xml (src/common/SurgePatch.cpp) as Surge's
//! loadRaw runs them, step for step, then each oscillator's and effect's
//! handleStreamingMismatches as update_controls runs them, then loadFx's holding of each effect
//! parameter to its range. Last, each value is given in its parameter's own value type (an
//! effect's or oscillator's by its type): Value::f and Value::i read Surge's union either way, so
//! a float parameter an old patch wrote as an integer's bits reads as the float Surge plays.
//! A chunk is Surge's own: the 'sub3' tag,
//! the XML's size and six wavetable sizes (scene A then B, oscillators 1 to 3, little-endian), the
//! XML, each wavetable (a 12-byte header, then its frames), and an optional zstd-packed block of
//! effect data (the convolution's impulse responses, wavetable snapshots), kept here as it is. A
//! chunk not tagged 'sub3' is read as bare XML, as Surge does.
//!
//! Surge loads a patch two ways, and both are here: as its state (a DAW session; Surge's own
//! default, and what the CLAP host's state load does), or as a preset opened from a file, which
//! takes the patch's name from the file and so does not read the meta name and category, drops
//! the global volume of a patch before revision 17 and the FX bypass of any, and reads no
//! modwheel. Patch::read takes which.
//!
//! What Surge holds is sometimes left over from the patch before, where a patch does not say:
//! a parameter the XML does not name keeps init_default_values' value of whatever type the
//! parameter had, and a few flags and settings keep the last patch's outright. All such are taken
//! here as Surge has them after the patch it starts with, Init Saw (params.rs says how that was
//! read from Surge). The importer should read the flags of a parameter only where they mean
//! something: `deactivated` is true for every parameter that cannot be deactivated, as Surge's
//! clear_flags leaves it, and an oscillator's or effect's abilities are its type's.
//!
//! TinyXML reads an attribute's number as C's sscanf does, from its start for as long as it is a
//! number, so "3.7" is 3 to an integer and "12abc" is 12; att_i and att_f do the same ("nan",
//! which a few MSEGs carry, is no number to it). It also takes what XML 1.0 refuses, an ampersand
//! of no entity and a reference to a control character, which xml_text makes readable.
//!
//! Checked against Surge XT itself on all 3,561 presets it carries, revisions 4 to 31, by
//! `surge-host check` (docs/cli/import-surge.md, section 1.4): every parameter's value and flags,
//! every routing, and the rest agree, but for what Surge takes from the patch before.

mod params;
pub mod upgrade;

pub use params::{ENV_PARAMS, LFO_PARAMS, N_GLOBAL_PARAMS, N_PARAMS, N_SCENE_PARAMS, Spec, specs};

/// The revision Surge XT writes now, SurgeStorage.h's ff_revision, and reads patches up to.
pub const REVISION: i32 = 31;

/// Surge's modulation sources, ModulationSource.h's modsources, by number.
pub const MOD_SOURCES: [&str; 41] = [
    "ms_original",
    "ms_velocity",
    "ms_keytrack",
    "ms_polyaftertouch",
    "ms_aftertouch",
    "ms_pitchbend",
    "ms_modwheel",
    "ms_ctrl1",
    "ms_ctrl2",
    "ms_ctrl3",
    "ms_ctrl4",
    "ms_ctrl5",
    "ms_ctrl6",
    "ms_ctrl7",
    "ms_ctrl8",
    "ms_ampeg",
    "ms_filtereg",
    "ms_lfo1",
    "ms_lfo2",
    "ms_lfo3",
    "ms_lfo4",
    "ms_lfo5",
    "ms_lfo6",
    "ms_slfo1",
    "ms_slfo2",
    "ms_slfo3",
    "ms_slfo4",
    "ms_slfo5",
    "ms_slfo6",
    "ms_timbre",
    "ms_releasevelocity",
    "ms_random_bipolar",
    "ms_random_unipolar",
    "ms_alternate_bipolar",
    "ms_alternate_unipolar",
    "ms_breath",
    "ms_expression",
    "ms_sustain",
    "ms_lowest_key",
    "ms_highest_key",
    "ms_latest_key",
];

pub const MS_CTRL1: u32 = 7;
pub const MS_CTRL7: u32 = 13;
pub const MS_CTRL8: u32 = 14;
pub const MS_AMPEG: u32 = 15;
pub const MS_FILTEREG: u32 = 16;
pub const MS_LFO1: u32 = 17;
pub const MS_SLFO1: u32 = 23;
pub const MS_SLFO6: u32 = 28;
pub const MS_RELEASEVELOCITY: u32 = 30;
pub const MS_BREATH: u32 = 35;
pub const MS_LOWEST_KEY: u32 = 38;
pub const MS_LATEST_KEY: u32 = 40;

/// Oscillator types, SurgeStorage.h's osc_type.
pub const OSC_TYPES: [&str; 12] = [
    "Classic",
    "Sine",
    "Wavetable",
    "S&H Noise",
    "Audio In",
    "FM3",
    "FM2",
    "Window",
    "Modern",
    "String",
    "Twist",
    "Alias",
];
pub const OT_SINE: i32 = 1;
pub const OT_WAVETABLE: i32 = 2;
pub const OT_SHNOISE: i32 = 3;
pub const OT_AUDIOINPUT: i32 = 4;
pub const OT_FM3: i32 = 5;
pub const OT_FM2: i32 = 6;
pub const OT_WINDOW: i32 = 7;
pub const OT_MODERN: i32 = 8;
pub const OT_STRING: i32 = 9;
pub const OT_TWIST: i32 = 10;

/// Effect types, SurgeStorage.h's fx_type.
pub const FX_TYPES: [&str; 32] = [
    "Off",
    "Delay",
    "Reverb 1",
    "Phaser",
    "Rotary Speaker",
    "Distortion",
    "EQ",
    "Frequency Shifter",
    "Conditioner",
    "Chorus",
    "Vocoder",
    "Reverb 2",
    "Flanger",
    "Ring Modulator",
    "Airwindows",
    "Neuron",
    "Graphic EQ",
    "Resonator",
    "CHOW",
    "Exciter",
    "Ensemble",
    "Combulator",
    "Nimbus",
    "Tape",
    "Treemonster",
    "Waveshaper",
    "Mid-Side Tool",
    "Spring Reverb",
    "Bonsai",
    "Audio Input",
    "Floaty Delay",
    "Convolution",
];

/// The FX slots by number, fx1 to fx16 (the streaming prefix is the slot's number), as
/// SurgeStorage.h's fxslot_names has them.
pub const FX_SLOTS: [&str; 16] = [
    "A Insert FX 1",
    "A Insert FX 2",
    "B Insert FX 1",
    "B Insert FX 2",
    "Send FX 1",
    "Send FX 2",
    "Global FX 1",
    "Global FX 2",
    "A Insert FX 3",
    "A Insert FX 4",
    "B Insert FX 3",
    "B Insert FX 4",
    "Send FX 3",
    "Send FX 4",
    "Global FX 3",
    "Global FX 4",
];

/// LFO shapes, SurgeStorage.h's lfo_type.
pub const LFO_TYPES: [&str; 10] =
    ["Sine", "Triangle", "Square", "Ramp", "Noise", "S&H", "Envelope", "Step Seq", "MSEG", "Formula"];
pub const LT_STEPSEQ: i32 = 7;
pub const LT_MSEG: i32 = 8;
pub const LT_FORMULA: i32 = 9;

/// A parameter's value, as Surge's union holds it: an integer (booleans among them) or a float,
/// as the XML's `type` attribute said (0 or 1 an integer, 2 a float) or, without one, as the
/// parameter's type does. i and f read it as the union would either way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Int(i32),
    Float(f32),
}

impl Value {
    pub fn i(self) -> i32 {
        match self {
            Value::Int(i) => i,
            Value::Float(f) => f.to_bits() as i32,
        }
    }

    pub fn f(self) -> f32 {
        match self {
            Value::Float(f) => f,
            Value::Int(i) => f32::from_bits(i as u32),
        }
    }

    /// As a boolean: the union's low byte, as Surge's val.b is.
    pub fn b(self) -> bool {
        self.i() & 0xff != 0
    }
}

/// A parameter as Surge holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub value: Value,
    /// Named in the patch's XML; if not, its value and flags are Surge's defaults (params.rs).
    pub streamed: bool,
    pub temposync: bool,
    pub extend_range: bool,
    pub absolute: bool,
    pub deactivated: bool,
    pub porta_constrate: bool,
    pub porta_gliss: bool,
    pub porta_retrigger: bool,
    /// -1 logarithmic, 0 linear, 1 exponential.
    pub porta_curve: i32,
    pub deform_type: i32,
}

/// Which of Surge's three lists a routing is in: the global one (onto a global parameter, an
/// effect's among them), or a scene's list of scene-level sources or of voice-level ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoutingList {
    Global,
    Scene(usize),
    Voice(usize),
}

/// A modulation routing, a `<modrouting>` under its target parameter's element.
#[derive(Clone, Debug, PartialEq)]
pub struct Routing {
    /// The target, by its place in Patch::params.
    pub target: usize,
    /// The source's number in MOD_SOURCES.
    pub source: u32,
    /// Which output of a source of several (an LFO's).
    pub source_index: i32,
    /// The scene of the source, 0 or 1: the target's own for a scene parameter; for a global
    /// one, as streamed for a source each scene has its own of (LFOs, envelopes, the key
    /// sources), and 0 for one shared.
    pub source_scene: i32,
    pub depth: f32,
    pub muted: bool,
    pub list: RoutingList,
}

impl Routing {
    pub fn source_name(&self) -> &'static str {
        MOD_SOURCES.get(self.source as usize).copied().unwrap_or("?")
    }
}

/// A step sequence: what an LFO plays as Step Seq.
#[derive(Clone, Debug, PartialEq)]
pub struct StepSequence {
    pub steps: [f32; 16],
    pub loop_start: i32,
    pub loop_end: i32,
    pub shuffle: f32,
    /// Bits 0 to 15 retrigger the filter and amp envelopes together at each step, 16 to 31 the
    /// filter's alone, 32 to 47 the amp's alone.
    pub trigmask: u64,
}

/// One segment of an MSEG.
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub duration: f32,
    pub v0: f32,
    /// The value it ends at: the next segment's v0, or the first's for a last segment of a
    /// locked MSEG (rebuildCache sets it so).
    pub nv1: f32,
    pub cpduration: f32,
    pub cpv: f32,
    /// MSEGStorage::segment::Type: 1 linear, 2 quadratic Bézier, 3 S-curve, 4 sine, 5 stairs,
    /// 6 Brownian, 7 square, 8 triangle, 9 hold, 10 sawtooth, 11 none, 12 bump, 13 smooth stairs,
    /// 14 to 21 ratchets of 1 to 8.
    pub kind: i32,
    pub use_deform: bool,
    pub invert_deform: bool,
    pub retrigger_feg: bool,
    pub retrigger_aeg: bool,
}

/// An MSEG, MSEGStorage's streamed part.
#[derive(Clone, Debug, PartialEq)]
pub struct Mseg {
    /// 1 locked (the last segment ends where the first begins), 2 free.
    pub endpoint_mode: i32,
    /// 0 envelope (any length), 1 LFO (one phase unit).
    pub edit_mode: i32,
    /// 1 one-shot, 2 loop, 3 gated loop.
    pub loop_mode: i32,
    /// From 0 to the segment count (the last point), or LOOP_UNSET.
    pub loop_start: i32,
    /// From -1 (point 0) to the segment count less one, or LOOP_UNSET.
    pub loop_end: i32,
    pub h_snap_default: f32,
    pub v_snap_default: f32,
    pub h_snap: f32,
    pub v_snap: f32,
    pub axis_start: f32,
    pub axis_width: f32,
    pub segments: Vec<Segment>,
}

pub const LOOP_UNSET: i32 = -13214;

/// A formula modulator's Lua, as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Formula {
    pub text: String,
    /// 1001, Lua, the only one.
    pub interpreter: i32,
}

/// What an LFO carries besides its parameters. All three of an LFO's shapes are kept, as Surge
/// keeps them, though only the one its shape plays is saved again.
#[derive(Clone, Debug, PartialEq)]
pub struct LfoData {
    pub steps: StepSequence,
    pub mseg: Mseg,
    pub formula: Formula,
    /// 0 unscaled, 1 scaled: whether the extra outputs of a formula follow the amplitude.
    pub extra_amplitude: i32,
    /// The names of its outputs (a formula's), by index.
    pub labels: Vec<(usize, String)>,
}

/// A wavetable as the chunk carries it, its 12-byte header ('vawt', samples per frame, frames,
/// flags) as written, and its frames, 16-bit integers where flags has wtf_int16 (4), else 32-bit
/// floats, as Surge holds them: a sample (flags 1) made to end in three silent frames, as
/// BuildWT pads it, those counted in n_tables.
#[derive(Clone, Debug, PartialEq)]
pub struct Wavetable {
    pub header: [u8; 12],
    /// Samples per frame.
    pub n_samples: u32,
    /// Frames, the padding among them.
    pub n_tables: u16,
    /// As Surge holds them after its upgrades: 1 is a sample, 2 loops a sample, 4 16-bit, 8
    /// 16-bit to full scale, 16 metadata follows, 32 re-sliced in Surge.
    pub flags: u16,
    pub data: Vec<u8>,
    /// Whether Surge builds it: not if a frame is longer than 4,096 samples, or there are more
    /// than 512 frames counting the up to three silent ones Surge pads a sample with. One Surge
    /// refuses leaves the oscillator playing whatever table it had before.
    pub built: bool,
}

/// The silent frames Surge's Wavetable::BuildWT adds to a table of this header and data, if it
/// takes it: a frame of 1 to 4,096 samples, and no more than 512 frames once a sample has the
/// silent frames it ends with made up to three.
fn builds(n_samples: u32, n_tables: u16, flags: u16, data: &[u8]) -> Option<usize> {
    if n_samples == 0 || n_samples > 4096 || n_tables > 512 {
        return None;
    }
    let mut padding = 0;
    if flags & WTF_IS_SAMPLE != 0 {
        let width = if flags & WTF_INT16 != 0 { 2 } else { 4 };
        let n = n_samples as usize;
        let silent = |frame: usize| {
            (0..n).all(|i| {
                let at = (frame * n + i) * width;
                let b = &data[at..at + width];
                if width == 2 {
                    i16::from_le_bytes([b[0], b[1]]) == 0
                } else {
                    f32::from_le_bytes(b.try_into().unwrap()) == 0.0
                }
            })
        };
        let mut trailing = 0;
        while trailing < 3 && trailing < n_tables as usize && silent(n_tables as usize - 1 - trailing) {
            trailing += 1;
        }
        padding = 3 - trailing;
    }
    (n_tables as usize + padding <= 512).then_some(padding)
}

pub const WTF_IS_SAMPLE: u16 = 1;
pub const WTF_LOOP_SAMPLE: u16 = 2;
pub const WTF_INT16: u16 = 4;

/// What an oscillator carries besides its parameters.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct OscData {
    pub wavetable: Option<Wavetable>,
    /// The table's name; "(Patch Wavetable)" or "(Patch Sample)" for one carried unnamed.
    pub wavetable_name: String,
    /// The Lua that made the table, if one did, and its frame count and resolution base.
    pub wavetable_script: String,
    pub wavetable_script_frames: i32,
    pub wavetable_script_res_base: i32,
    /// extraConfig: the oscillator type's settings beyond its seven parameters (Alias's 16
    /// harmonic levels, for one).
    pub extra: Vec<f32>,
}

/// A macro: Surge's custom controllers 1 to 8.
#[derive(Clone, Debug, PartialEq)]
pub struct Macro {
    pub value: f32,
    pub bipolar: bool,
    /// Cut to 19 bytes, as Surge's 20-byte label is.
    pub label: String,
}

/// A tuning carried by the patch: a Scala .scl and, if any, a .kbm, as text.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tuning {
    pub scale: String,
    pub mapping: String,
    pub mapping_name: String,
}

/// A scene's settings outside its parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneData {
    /// MonoVoicePriorityMode: 0 latest note on with highest retriggered (legacy), 1 latest,
    /// 2 highest, 3 lowest.
    pub mono_priority: i32,
    /// MonoVoiceEnvelopeMode: 0 restart from zero, 1 from where it was.
    pub mono_envelope: i32,
    /// PolyVoiceRepeatedKeyMode: 0 a new voice each note on, 1 one voice per key.
    pub poly_repeated_key: i32,
    /// HardClipMode: 1 to +18 dBFS, 2 to 0 dBFS, 3 none.
    pub hardclip: i32,
    /// The modwheel's position, as a state carries it (a preset's is not read).
    pub modwheel: f32,
    pub oscs: [OscData; 3],
    pub lfos: Vec<LfoData>,
}

/// The DAW extra state's settings that bear on sound, where the patch carries it populated.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DawState {
    pub populated: bool,
    pub mpe_enabled: bool,
    pub mpe_timbre_unipolar: bool,
    pub mpe_pitch_bend_range: i32,
    pub mono_pedal_mode: i32,
    pub oddsound_retune_mode: i32,
    pub tuning_application_mode: i32,
    pub scale: Option<String>,
    pub mapping: Option<(String, String)>,
    pub map_channel_to_octave: bool,
    pub transpose_by_tuning_period: bool,
}

/// A patch as Surge holds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    /// The revision it was written at, before the upgrades.
    pub revision: i32,
    pub as_preset: bool,
    /// The meta, as written; Surge reads name and category only of a state.
    pub name: String,
    pub category: String,
    pub comment: String,
    pub author: String,
    pub license: String,
    pub tags: Vec<String>,
    /// Every parameter, in Surge's order (specs() has each one's name and place).
    pub params: Vec<Param>,
    /// In Surge's order of saving: by target, the scene list's then the voice list's.
    pub routings: Vec<Routing>,
    pub scenes: [SceneData; 2],
    pub macros: [Macro; 8],
    /// HardClipMode of the whole: 1 to +18 dBFS, 2 to 0 dBFS.
    pub hardclip: i32,
    /// 0 retunes all, 1 MIDI only (the default from revision 16).
    pub tuning_application_mode: i32,
    pub sustain_as_modulator_only: bool,
    pub tuning: Option<Tuning>,
    /// The tempo the patch was saved at, -1 before revision 23.
    pub tempo: f64,
    pub correctly_tuned_comb: bool,
    pub daw: DawState,
    /// The size of the block of effect data after the wavetables, as the XML claims it.
    pub abs_size: i32,
    /// That block, zstd-packed binn, as the chunk has it: the effects' own data by slot (the
    /// convolution's impulse response) and any wavetable snapshots.
    pub arbitrary_block: Vec<u8>,
}

/// A parameter's place in `Patch::params`, by streaming name.
pub fn param_index(name: &str) -> Option<usize> {
    params::index().get(name).copied()
}

impl Patch {
    /// A parameter by streaming name.
    pub fn param(&self, name: &str) -> Option<&Param> {
        param_index(name).map(|i| &self.params[i])
    }

    fn p(&self, name: &str) -> &Param {
        &self.params[param_index(name).unwrap_or_else(|| panic!("no Surge parameter {name}"))]
    }

    fn pm(&mut self, name: &str) -> &mut Param {
        &mut self.params[param_index(name).unwrap_or_else(|| panic!("no Surge parameter {name}"))]
    }

    /// A scene, 0 for A and 1 for B.
    pub fn scene(&self, scene: usize) -> SceneView<'_> {
        SceneView { patch: self, scene }
    }

    /// An FX slot, 0 to 15 for fx1 to fx16.
    pub fn fx(&self, slot: usize) -> FxView<'_> {
        FxView { patch: self, slot }
    }

    /// The routings onto a parameter.
    pub fn routings_onto(&self, name: &str) -> impl Iterator<Item = &Routing> {
        let i = param_index(name);
        self.routings.iter().filter(move |r| Some(r.target) == i)
    }
}

/// A scene's parameters and data.
pub struct SceneView<'a> {
    pub patch: &'a Patch,
    pub scene: usize,
}

impl<'a> SceneView<'a> {
    fn prefix(&self) -> char {
        if self.scene == 0 { 'a' } else { 'b' }
    }

    /// A scene parameter by its name after the scene's prefix: `volume` for `a_volume`.
    pub fn param(&self, name: &str) -> &'a Param {
        self.patch.p(&format!("{}_{name}", self.prefix()))
    }

    /// An oscillator, 0 to 2.
    pub fn osc(&self, osc: usize) -> GroupView<'a> {
        GroupView { patch: self.patch, prefix: format!("{}_osc{}_", self.prefix(), osc + 1) }
    }

    /// A filter, 0 or 1.
    pub fn filter(&self, filter: usize) -> GroupView<'a> {
        GroupView { patch: self.patch, prefix: format!("{}_filter{}_", self.prefix(), filter + 1) }
    }

    /// An envelope, 0 the amp's and 1 the filter's.
    pub fn env(&self, env: usize) -> GroupView<'a> {
        GroupView { patch: self.patch, prefix: format!("{}_env{}_", self.prefix(), env + 1) }
    }

    /// An LFO, 0 to 5 the voice LFOs, 6 to 11 the scene LFOs.
    pub fn lfo(&self, lfo: usize) -> GroupView<'a> {
        GroupView { patch: self.patch, prefix: format!("{}_lfo{lfo}_", self.prefix()) }
    }

    pub fn data(&self) -> &'a SceneData {
        &self.patch.scenes[self.scene]
    }
}

/// A group of parameters sharing a prefix: an oscillator, filter, envelope or LFO.
pub struct GroupView<'a> {
    pub patch: &'a Patch,
    pub prefix: String,
}

impl<'a> GroupView<'a> {
    /// A parameter by its name after the group's prefix: `type`, `param3`, `cutoff`, `rate`.
    pub fn param(&self, name: &str) -> &'a Param {
        self.patch.p(&format!("{}{name}", self.prefix))
    }
}

/// An FX slot.
pub struct FxView<'a> {
    pub patch: &'a Patch,
    pub slot: usize,
}

impl<'a> FxView<'a> {
    pub fn kind(&self) -> i32 {
        self.patch.p(&format!("fx{}_type", self.slot + 1)).value.i()
    }

    /// Parameter 0 to 11.
    pub fn param(&self, p: usize) -> &'a Param {
        self.patch.p(&format!("fx{}_p{p}", self.slot + 1))
    }
}

// ---- TinyXML's ways of reading an attribute ----

/// An integer as sscanf's %d reads it: leading space, a sign, digits.
fn scan_i(s: &str) -> Option<i32> {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut k = 0;
    if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
        k += 1;
    }
    let digits = b[k..].iter().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return None;
    }
    let n: i64 = t[..k + digits].parse().unwrap_or(if b[0] == b'-' { i64::MIN } else { i64::MAX });
    Some(n.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
}

/// A number as sscanf's %lf reads it: the longest start that is a decimal float.
fn scan_f(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let b = t.as_bytes();
    let mut k = 0;
    if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
        k += 1;
    }
    // "nan" (which Surge has written) is no number to the TinyXML Surge builds: the value before
    // stays. "inf" is taken to be the same.
    let int = b[k..].iter().take_while(|c| c.is_ascii_digit()).count();
    let mut end = k + int;
    let mut frac = 0;
    if end < b.len() && b[end] == b'.' {
        frac = b[end + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        end += 1 + frac;
    }
    if int + frac == 0 {
        return None;
    }
    if end < b.len() && (b[end] == b'e' || b[end] == b'E') {
        let mut e = end + 1;
        if e < b.len() && (b[e] == b'+' || b[e] == b'-') {
            e += 1;
        }
        let d = b[e..].iter().take_while(|c| c.is_ascii_digit()).count();
        if d > 0 {
            end = e + d;
        }
    }
    let num = &t[..end];
    let num = num.strip_suffix('.').unwrap_or(num);
    num.trim_start_matches('+').parse().ok().or(Some(0.0))
}

fn att_i(n: roxmltree::Node, name: &str) -> Option<i32> {
    n.attribute(name).and_then(scan_i)
}

fn att_f(n: roxmltree::Node, name: &str) -> Option<f64> {
    n.attribute(name).and_then(scan_f)
}

/// A boolean as TinyXML's QueryBoolAttribute reads it: starting true, yes or 1, or false, no or
/// 0, in any case.
fn att_b(n: roxmltree::Node, name: &str) -> Option<bool> {
    let v = n.attribute(name)?.to_ascii_lowercase();
    if ["true", "yes", "1"].iter().any(|p| v.starts_with(p)) {
        Some(true)
    } else if ["false", "no", "0"].iter().any(|p| v.starts_with(p)) {
        Some(false)
    } else {
        None
    }
}

/// Where xml_text puts a control character's reference: U+F700 and up.
const CONTROL_STAND_IN: u32 = 0xF700;

/// A text attribute, with any control character xml_text stood in for given back.
fn att_s(n: roxmltree::Node, name: &str) -> Option<String> {
    let v = n.attribute(name)?;
    Some(
        v.chars()
            .map(|c| match c as u32 {
                x if (CONTROL_STAND_IN..CONTROL_STAND_IN + 0x20).contains(&x) => {
                    char::from_u32(x - CONTROL_STAND_IN).unwrap()
                }
                _ => c,
            })
            .collect(),
    )
}

fn child<'a, 'i>(n: roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.has_tag_name(name))
}

fn children<'a, 'i>(n: roxmltree::Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = roxmltree::Node<'a, 'i>> {
    n.children().filter(move |c| c.is_element() && c.has_tag_name(name))
}

/// Base64 as Surge's base64_decode reads it: up to the first character not of the alphabet.
fn base64(s: &str) -> String {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::new();
    let mut quad = Vec::with_capacity(4);
    for c in s.bytes() {
        let Some(v) = val(c) else { break };
        quad.push(v);
        if quad.len() == 4 {
            out.push((quad[0] << 2) | (quad[1] >> 4));
            out.push((quad[1] << 4) | (quad[2] >> 2));
            out.push((quad[2] << 6) | quad[3]);
            quad.clear();
        }
    }
    if quad.len() >= 2 {
        out.push((quad[0] << 2) | (quad[1] >> 4));
    }
    if quad.len() >= 3 {
        out.push((quad[1] << 4) | (quad[2] >> 2));
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A string cut as strxcpy into n bytes cuts it: to n - 1 bytes, kept whole as UTF-8.
fn cut(s: &str, n: usize) -> String {
    let mut end = s.len().min(n - 1);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s[..end].to_string()
}

/// The XML of a chunk as text: UTF-8 if it is, else each byte its own character, as TinyXML's
/// legacy encoding takes bytes as they come; and an ampersand that begins no entity escaped, as
/// TinyXML keeps one as it is where a stricter reader refuses the document.
pub fn xml_text(bytes: &[u8]) -> String {
    let s = match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes.iter().map(|&b| b as char).collect(),
    };
    if !s.contains('&') {
        return s;
    }
    let mut out = String::with_capacity(s.len() + 16);
    let mut rest = s.as_str();
    while let Some(k) = rest.find('&') {
        out.push_str(&rest[..k]);
        let after = &rest[k + 1..];
        let entity = ["amp;", "lt;", "gt;", "quot;", "apos;"].iter().any(|e| after.starts_with(e));
        // A reference to a control character, which XML 1.0 forbids and TinyXML takes, stands
        // as a character of the private use area until att_s gives it back.
        let reference = after.strip_prefix('#').and_then(|r| {
            let end = r.find(';').filter(|&e| e > 0 && e < 9)?;
            let code = match r.strip_prefix('x').or_else(|| r.strip_prefix('X')) {
                Some(h) => u32::from_str_radix(&h[..end - 1], 16).ok()?,
                None => r[..end].parse().ok()?,
            };
            Some((code, end + 2))
        });
        match reference {
            Some((code, len)) if code < 0x20 && ![9, 10, 13].contains(&code) => {
                out.push(char::from_u32(CONTROL_STAND_IN + code).unwrap());
                rest = &after[len..];
                continue;
            }
            Some(_) => out.push('&'),
            None => out.push_str(if entity { "&" } else { "&amp;" }),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

impl Mseg {
    /// createInitVoiceMSEG's: four segments, a gated loop on the third.
    pub fn init_voice() -> Mseg {
        let seg = |v0: f32, cpv: f32, cpd: f32| Segment {
            duration: 1.0,
            v0,
            nv1: 0.0,
            cpduration: cpd,
            cpv,
            kind: 1,
            use_deform: true,
            invert_deform: false,
            retrigger_feg: false,
            retrigger_aeg: false,
        };
        let mut m = Mseg {
            endpoint_mode: 2,
            edit_mode: 0,
            loop_mode: 3,
            loop_start: 2,
            loop_end: 2,
            h_snap_default: 0.125,
            v_snap_default: 0.25,
            h_snap: 0.0,
            v_snap: 0.0,
            axis_start: -1.0,
            axis_width: -1.0,
            segments: vec![seg(0.0, 0.8, 0.5), seg(1.0, 0.8, 0.5), seg(0.5, 0.5, 0.8), seg(0.5, 0.5, 0.8)],
        };
        m.rebuild();
        m
    }

    /// createInitSceneMSEG's: a looped triangle of four segments in one phase unit.
    pub fn init_scene() -> Mseg {
        let seg = |v0: f32, invert: bool| Segment {
            duration: 0.25,
            v0,
            nv1: 0.0,
            cpduration: 0.5,
            cpv: 0.0,
            kind: 1,
            use_deform: true,
            invert_deform: invert,
            retrigger_feg: false,
            retrigger_aeg: false,
        };
        let mut m = Mseg {
            endpoint_mode: 2,
            edit_mode: 1,
            loop_mode: 2,
            loop_start: 0,
            loop_end: 3,
            h_snap_default: 0.125,
            v_snap_default: 0.25,
            h_snap: 0.0,
            v_snap: 0.0,
            axis_start: -1.0,
            axis_width: -1.0,
            segments: vec![seg(0.0, false), seg(1.0, true), seg(0.0, false), seg(-1.0, true)],
        };
        m.rebuild();
        m
    }

    /// What rebuildCache changes of the streamed part: non-finite values replaced, loop points
    /// out of range unset, each segment's nv1 set to the next's v0 (and the last's to the first's
    /// when locked), and control points held within 0 to 1 and -1 to 1.
    fn rebuild(&mut self) {
        for s in &mut self.segments {
            if !s.v0.is_finite() {
                s.v0 = 0.0;
            }
            if !s.cpv.is_finite() {
                s.cpv = 0.0;
            }
            if !s.duration.is_finite() {
                s.duration = 0.1;
            }
            if !s.cpduration.is_finite() {
                s.cpduration = 0.6;
            }
        }
        let n = self.segments.len() as i32;
        if self.loop_start != LOOP_UNSET && (self.loop_start > n || self.loop_start < 0) {
            self.loop_start = LOOP_UNSET;
        }
        if self.loop_end != LOOP_UNSET && (self.loop_end > n - 1 || self.loop_end < -1) {
            self.loop_end = LOOP_UNSET;
        }
        for i in 0..self.segments.len() {
            if i + 1 < self.segments.len() {
                self.segments[i].nv1 = self.segments[i + 1].v0;
            } else if self.endpoint_mode == 1 {
                self.segments[i].nv1 = self.segments[0].v0;
            }
        }
        for s in &mut self.segments {
            s.cpduration = s.cpduration.clamp(0.0, 1.0);
            s.cpv = s.cpv.clamp(-1.0, 1.0);
        }
    }
}

/// createInitFormula's Lua.
pub const INIT_FORMULA: &str = "function init(state)
    -- This function is called when each Formula modulator is created (voice on, etc.)
    -- and allows you to adjust the state with pre-calculated values.
    return state
end

function process(state)
    -- This is the per-block 'process()' function.
    -- You must set the output value for the state and return it.
    -- See the tutorial patches for more info.

    state.output = state.phase * 2 - 1

    return state
end";

impl Patch {
    /// The patch Surge holds before it reads one, after init_default_values (and Init Saw before
    /// it, where something is left over).
    fn init(as_preset: bool) -> Patch {
        let params = specs()
            .iter()
            .map(|s| Param {
                value: s.default,
                streamed: false,
                temposync: false,
                extend_range: s.extend_range,
                absolute: false,
                deactivated: s.deactivated,
                porta_constrate: s.porta.0,
                porta_gliss: s.porta.1,
                porta_retrigger: s.porta.2,
                porta_curve: s.porta.3,
                deform_type: s.deform_type,
            })
            .collect();
        let scene = || SceneData {
            mono_priority: 1,
            mono_envelope: 0,
            poly_repeated_key: 0,
            hardclip: 1,
            modwheel: 0.0,
            oscs: std::array::from_fn(|_| OscData {
                wavetable_script_frames: 10,
                wavetable_script_res_base: 5,
                ..Default::default()
            }),
            lfos: (0..12)
                .map(|l| LfoData {
                    steps: StepSequence { steps: [0.0; 16], loop_start: 0, loop_end: 15, shuffle: 0.0, trigmask: 0 },
                    mseg: if l >= 6 { Mseg::init_scene() } else { Mseg::init_voice() },
                    formula: Formula { text: INIT_FORMULA.to_string(), interpreter: 1001 },
                    extra_amplitude: 0,
                    labels: Vec::new(),
                })
                .collect(),
        };
        let mac = || Macro { value: 0.0, bipolar: false, label: "-".into() };
        Patch {
            revision: 0,
            as_preset,
            name: String::new(),
            category: String::new(),
            comment: String::new(),
            author: String::new(),
            license: String::new(),
            tags: Vec::new(),
            params,
            routings: Vec::new(),
            scenes: [scene(), scene()],
            macros: std::array::from_fn(|_| mac()),
            hardclip: 1,
            tuning_application_mode: 1,
            sustain_as_modulator_only: false,
            tuning: None,
            tempo: -1.0,
            correctly_tuned_comb: true,
            daw: DawState::default(),
            abs_size: 0,
            arbitrary_block: Vec::new(),
        }
    }

    /// Reads a .fxp preset (its chunk) or a bare chunk, as Surge's state (as_preset false) or as a
    /// preset opened from a file (true).
    pub fn read(file: &[u8], as_preset: bool) -> Result<Patch, String> {
        let chunk = crate::fxp_chunk(file).unwrap_or(file);
        let mut patch = Patch::init(as_preset);
        if chunk.len() <= 4 {
            return Err("too short to be a patch".into());
        }
        if &chunk[0..4] != b"sub3" {
            patch.load_xml(&xml_text(chunk))?;
        } else {
            if chunk.len() < 32 {
                return Err("a patch header cut short".into());
            }
            let le = |at: usize| u32::from_le_bytes(chunk[at..at + 4].try_into().unwrap()) as usize;
            let size = le(4);
            if size > chunk.len() - 32 {
                return Err("its XML runs past its end".into());
            }
            patch.load_xml(&xml_text(&chunk[32..32 + size]))?;
            patch.load_wavetables(chunk, 32 + size, std::array::from_fn(|i| le(8 + 4 * i)));
        }
        upgrade::oscillators(&mut patch);
        upgrade::effects(&mut patch);
        upgrade::load_fx(&mut patch);
        upgrade::value_types(&mut patch);
        Ok(patch)
    }

    /// The wavetables after the XML, each oscillator's in turn, and the block of effect data
    /// after them; with load_patch's upgrades of revision 30 and before.
    fn load_wavetables(&mut self, chunk: &[u8], mut at: usize, sizes: [usize; 6]) {
        for (k, &size) in sizes.iter().enumerate() {
            let (sc, osc) = (k / 3, k % 3);
            if size == 0 {
                continue;
            }
            if at + 12 > chunk.len() {
                return;
            }
            let h = &chunk[at..at + 12];
            let n_samples = u32::from_le_bytes(h[4..8].try_into().unwrap());
            let n_tables = u16::from_le_bytes(h[8..10].try_into().unwrap());
            let mut flags = u16::from_le_bytes(h[10..12].try_into().unwrap());
            let width = if flags & WTF_INT16 != 0 { 2 } else { 4 };
            let bytes = width * n_tables as usize * n_samples as usize;
            if bytes > chunk.len() - at - 12 {
                return;
            }
            let mut data = chunk[at + 12..at + 12 + bytes].to_vec();
            let padding = builds(n_samples, n_tables, flags, &data);
            let built = padding.is_some();
            let mut n_tables = n_tables;
            if let Some(pad) = padding {
                data.resize(bytes + pad * width * n_samples as usize, 0);
                n_tables += pad as u16;
            }
            // A table Surge refuses leaves the oscillator the one it had, whose flags are taken
            // as a fresh Surge's (its first factory table's, no sample) for what follows.
            let held = if built { flags } else { 0 };
            let prefix = format!("{}_osc{}_", if sc == 0 { 'a' } else { 'b' }, osc + 1);
            let kind = self.p(&format!("{prefix}type")).value.i();
            let o = &mut self.scenes[sc].oscs[osc];
            if o.wavetable_name.is_empty() {
                o.wavetable_name =
                    if held & WTF_IS_SAMPLE != 0 { "(Patch Sample)" } else { "(Patch Wavetable)" }.to_string();
            }
            if !built {
                self.scenes[sc].oscs[osc].wavetable =
                    Some(Wavetable { header: h.try_into().unwrap(), n_samples, n_tables, flags, data, built });
                at += size;
                continue;
            }
            if self.revision <= 30 && kind == OT_WAVETABLE && flags & WTF_IS_SAMPLE != 0 {
                // A sample read its unison count as a play count before the deform said so,
                // and a count of 7 or more looped for ever.
                let voices = self.pm(&format!("{prefix}param6"));
                voices.deform_type = 1;
                if voices.value.i() >= 7 {
                    flags |= WTF_LOOP_SAMPLE;
                }
            }
            if self.revision <= 30 && kind == OT_WINDOW && flags & WTF_IS_SAMPLE != 0 {
                // Window ignored the flag, so these sounded as wavetables.
                flags &= !(WTF_IS_SAMPLE | WTF_LOOP_SAMPLE);
            }
            self.scenes[sc].oscs[osc].wavetable =
                Some(Wavetable { header: h.try_into().unwrap(), n_samples, n_tables, flags, data, built });
            at += size;
        }
        if at < chunk.len() {
            let rest = &chunk[at..];
            if self.revision <= 28 {
                self.arbitrary_block = rest.to_vec();
            } else if rest.len() >= self.abs_size.max(0) as usize {
                self.arbitrary_block = rest[..self.abs_size.max(0) as usize].to_vec();
            }
        }
    }

    fn load_xml(&mut self, text: &str) -> Result<(), String> {
        let doc = roxmltree::Document::parse_with_options(
            text,
            roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() },
        )
        .map_err(|e| format!("its XML: {e}"))?;
        let patch = child(doc.root(), "patch").ok_or("no <patch>")?;
        let rev = att_i(patch, "revision").unwrap_or(0);
        self.revision = rev;
        if let Some(meta) = child(patch, "meta") {
            let s = |n: &str| att_s(meta, n);
            // A preset takes its name and category from its file; they are kept here as
            // written all the same.
            self.name = s("name").unwrap_or_default();
            self.category = s("category").unwrap_or_default();
            if let Some(c) = s("comment") {
                self.comment = c;
            }
            if let Some(a) = s("author") {
                self.author = a;
            }
            self.license = s("license").unwrap_or_default();
            if let Some(tags) = child(meta, "tags") {
                self.tags = children(tags, "tag").filter_map(|t| att_s(t, "tag")).collect();
            }
        }
        if let Some(ser) = child(patch, "serialization")
            && let Some(v) = att_i(ser, "absSize")
        {
            self.abs_size = v;
        }
        let Some(parameters) = child(patch, "parameters") else {
            return Ok(());
        };
        self.load_params(parameters);
        self.load_nonparam(patch);
        upgrade::patch(self);
        // The filter subtype is held within its type's range.
        for sc in ["a", "b"] {
            for f in 1..=2 {
                let ty = self.p(&format!("{sc}_filter{f}_type")).value.i();
                let count = upgrade::FILTER_SUBCOUNT.get(ty as usize).copied().unwrap_or(0);
                let sub = self.pm(&format!("{sc}_filter{f}_subtype"));
                sub.value = Value::Int(sub.value.i().clamp(0, (count - 1).max(0)));
            }
        }
        self.load_extras(patch);
        Ok(())
    }

    /// The parameters and their routings, as load_xml's first loop reads them.
    fn load_params(&mut self, parameters: roxmltree::Node) {
        let rev = self.revision;
        let elements: Vec<roxmltree::Node> = parameters
            .children()
            .filter(|c| {
                // A preset drops its FX bypass, and its volume before revision 17.
                !(self.as_preset
                    && c.is_element()
                    && (c.has_tag_name("fx_bypass") || (rev < 17 && c.has_tag_name("volume"))))
            })
            .collect();
        let mut cursor: Option<usize> = None;
        for (i, spec) in specs().iter().enumerate() {
            let named = |k: &usize| elements[*k].is_element() && elements[*k].has_tag_name(spec.name.as_str());
            let found =
                cursor.and_then(|c| (c + 1..elements.len()).find(named)).or_else(|| (0..elements.len()).find(named));
            cursor = found;
            let Some(k) = found else { continue };
            let e = elements[k];
            let streamed_type = att_i(e, "type");
            let ty = streamed_type.unwrap_or(spec.valtype);
            let p = &mut self.params[i];
            p.streamed = true;
            if ty == 2 {
                p.value = Value::Float(att_f(e, "value").map_or(spec.default.f(), |d| d as f32));
            } else {
                p.value = Value::Int(att_i(e, "value").unwrap_or(spec.default.i()));
            }
            if att_i(e, "temposync") == Some(1) {
                p.temposync = true;
            }
            for (attr, flag) in [
                ("porta_const_rate", &mut p.porta_constrate),
                ("porta_gliss", &mut p.porta_gliss),
                ("porta_retrigger", &mut p.porta_retrigger),
            ] {
                match att_i(e, attr) {
                    Some(j) => *flag = j == 1,
                    None if spec.has_porta => *flag = false,
                    None => {}
                }
            }
            match att_i(e, "porta_curve") {
                Some(j @ -1..=1) => p.porta_curve = j,
                Some(_) => {}
                None if spec.has_porta => p.porta_curve = 0,
                None => {}
            }
            match att_i(e, "deform_type") {
                Some(j) => p.deform_type = j,
                // type_1, or STEREO for the noise colour: both 0.
                None if spec.has_deform => p.deform_type = 0,
                None => {}
            }
            match att_i(e, "deactivated") {
                Some(j) => p.deactivated = j == 1,
                None if spec.can_deactivate => {
                    let n = spec.name.as_str();
                    let off_by_default = n.contains("_lfo")
                        || n.ends_with("_lowcut")
                        || n.ends_with("_filter1_type")
                        || n.ends_with("_filter2_type")
                        || n.ends_with("_ws_type")
                        || n == "a_volume"
                        || n == "b_volume";
                    p.deactivated = !off_by_default;
                }
                None if rev == 16 && spec.name.starts_with("fx") && spec.scene == 0 => p.deactivated = false,
                None => {}
            }
            let extend = match att_i(e, "extend_range") {
                Some(j) => j == 1,
                None => rev >= 16 && spec.name.ends_with("_drift"),
            };
            p.extend_range = extend;
            // set_extend_range(false) holds an LFO's amplitude at 0 and above.
            if !extend && spec.name.contains("_lfo") && spec.name.ends_with("_magnitude") && p.value.f() < 0.0 {
                p.value = Value::Float(0.0);
            }
            if let Some(j) = att_i(e, "absolute") {
                p.absolute = j == 1;
            }
            if streamed_type.is_some() && ty != 2 {
                continue;
            }
            for mr in children(e, "modrouting") {
                let (Some(mut source), Some(depth)) = (att_i(mr, "source"), att_f(mr, "depth")) else { continue };
                if rev < 9 && source > MS_CTRL7 as i32 {
                    // Room for an eighth macro.
                    source += 1;
                }
                if rev < 21 && spec.name == "volume" {
                    continue;
                }
                let s = source as u32;
                let scene_level = ((s <= MS_CTRL8 || (MS_SLFO1..=MS_SLFO6).contains(&s))
                    && s != 1
                    && s != 2
                    && s != 3
                    && s != MS_RELEASEVELOCITY)
                    || (MS_BREATH..=MS_LATEST_KEY).contains(&s);
                let (list, source_scene) = if spec.scene != 0 {
                    let sc = spec.scene - 1;
                    (if scene_level { RoutingList::Scene(sc) } else { RoutingList::Voice(sc) }, sc as i32)
                } else {
                    let distinct = (MS_LFO1..=MS_SLFO6).contains(&s)
                        || s == MS_AMPEG
                        || s == MS_FILTEREG
                        || (MS_LOWEST_KEY..=MS_LATEST_KEY).contains(&s);
                    let streamed = att_i(mr, "source_scene").unwrap_or(0);
                    (RoutingList::Global, if distinct { streamed } else { 0 })
                };
                let source_index = att_i(mr, "source_index").unwrap_or(0);
                if source <= 0
                    || source >= MOD_SOURCES.len() as i32
                    || !(0..2).contains(&source_scene)
                    || source_index < 0
                {
                    continue;
                }
                self.routings.push(Routing {
                    target: i,
                    source: s,
                    source_index,
                    source_scene,
                    depth: depth as f32,
                    muted: att_i(mr, "muted").is_some_and(|m| m != 0),
                    list,
                });
            }
        }
        // Surge saves a scene parameter's routings from its scene list, then its voice list.
        self.routings.sort_by_key(|r| (r.target, matches!(r.list, RoutingList::Voice(_))));
        // A pitch bend range of an integer type, saved as a float, is read back as one.
        let bits = self.p("a_pbrange_up").value.i() as u32;
        if bits & 0xffff_ff00 != 0 {
            for n in ["a_pbrange_up", "a_pbrange_dn", "b_pbrange_up", "b_pbrange_dn"] {
                let p = self.pm(n);
                p.value = Value::Int(p.value.f() as i32);
            }
        }
    }

    /// The settings of `<nonparamconfig>`: the scenes' voice modes, the hard clipping, the
    /// tuning's application. Without the element the voice modes are left as they were.
    fn load_nonparam(&mut self, patch: roxmltree::Node) {
        self.tuning_application_mode = if self.revision <= 15 { 0 } else { 1 };
        self.hardclip = 1;
        self.sustain_as_modulator_only = false;
        for s in &mut self.scenes {
            s.hardclip = 1;
        }
        let Some(npc) = child(patch, "nonparamconfig") else { return };
        for sc in 0..2 {
            let v = |name: &str| child(npc, &format!("{name}_{sc}")).map(|n| att_i(n, "v"));
            let s = &mut self.scenes[sc];
            s.mono_priority = 1;
            if let Some(Some(x)) = v("monoVoicePrority") {
                s.mono_priority = x;
            }
            s.mono_envelope = 0;
            if let Some(Some(x)) = v("monoVoiceEnvelope") {
                s.mono_envelope = x;
            }
            s.poly_repeated_key = 0;
            if let Some(Some(x)) = v("polyVoiceRepeatedKeyMode") {
                s.poly_repeated_key = x;
            }
        }
        if let Some(x) = child(npc, "tuningApplicationMode").and_then(|n| att_i(n, "v")) {
            self.tuning_application_mode = x;
        }
        if let Some(x) = child(npc, "detachSustainPedalFromVoicing").and_then(|n| att_b(n, "v")) {
            self.sustain_as_modulator_only = x;
        }
        if let Some(h) = child(npc, "hardclipmodes") {
            let valid = |m: i32| (1..=3).contains(&m);
            if let Some(x) = att_i(h, "global").filter(|&m| valid(m)) {
                self.hardclip = x;
            }
            for sc in 0..2 {
                if let Some(x) = att_i(h, &format!("sc{sc}")).filter(|&m| valid(m)) {
                    self.scenes[sc].hardclip = x;
                }
            }
        }
    }

    /// Everything after the parameters, in load_xml's order, but the revision upgrades (in
    /// upgrade::patch, run before) and the MSEG endpoint lock of revisions before 16, here.
    fn load_extras(&mut self, patch: roxmltree::Node) {
        let rev = self.revision;
        if let Some(eod) = child(patch, "extraoscdata") {
            for k in eod.children().filter(|c| c.is_element()) {
                let (Some(os), Some(sc)) = (k.attribute("osc"), k.attribute("scene")) else { continue };
                let (os, sc) = (scan_i(os).unwrap_or(0), scan_i(sc).unwrap_or(0));
                if !(0..2).contains(&sc) || !(0..3).contains(&os) {
                    continue;
                }
                let o = &mut self.scenes[sc as usize].oscs[os as usize];
                if let Some(n) = att_s(k, "wavetable_display_name") {
                    o.wavetable_name = n;
                }
                for (script, frames, res) in [
                    ("wavetable_script", "wavetable_script_nframes", "wavetable_script_res_base"),
                    ("wavetable_formula", "wavetable_formula_nframes", "wavetable_formula_res_base"),
                ] {
                    if let Some(s) = k.attribute(script) {
                        o.wavetable_script = base64(s);
                        if let Some(v) = att_i(k, frames) {
                            o.wavetable_script_frames = v;
                        }
                        if let Some(v) = att_i(k, res) {
                            o.wavetable_script_res_base = v;
                        }
                    }
                }
                if let Some(n) = att_i(k, "extra_n") {
                    o.extra = (0..n.clamp(0, 16))
                        .map(|q| att_f(k, &format!("extra_data_{q}")).map_or(0.0, |d| d as f32))
                        .collect();
                }
            }
        }
        if let Some(ss) = child(patch, "stepsequences") {
            for p in children(ss, "sequence") {
                let (Some(sc), Some(l)) = (att_i(p, "scene"), att_i(p, "i")) else { continue };
                if !(0..2).contains(&sc) || !(0..12).contains(&l) {
                    continue;
                }
                let s = &mut self.scenes[sc as usize].lfos[l as usize].steps;
                if let Some(d) = att_f(p, "shuffle") {
                    s.shuffle = d as f32;
                }
                if let Some(j) = att_i(p, "loop_start") {
                    s.loop_start = j;
                }
                if let Some(j) = att_i(p, "loop_end") {
                    s.loop_end = j;
                }
                if let Some(j) = att_i(p, "trigmask") {
                    s.trigmask = j as i64 as u64;
                }
                for (attr, shift) in [("trigmask_0to15", 0), ("trigmask_16to31", 16), ("trigmask_32to47", 32)] {
                    if let Some(j) = att_i(p, attr) {
                        s.trigmask &= !(0xffffu64 << shift);
                        s.trigmask |= ((j & 0xffff) as u64) << shift;
                    }
                }
                for k in 0..16 {
                    s.steps[k] = att_f(p, &format!("s{k}")).map_or(0.0, |d| d as f32);
                }
            }
        }
        if let Some(ms) = child(patch, "msegs") {
            for p in children(ms, "mseg") {
                let sc = att_i(p, "scene").unwrap_or(0);
                let l = att_i(p, "i").unwrap_or(0);
                if !(0..2).contains(&sc) || !(0..12).contains(&l) {
                    continue;
                }
                let m = &mut self.scenes[sc as usize].lfos[l as usize].mseg;
                read_mseg(m, p);
            }
        }
        if rev < 16 {
            for sc in &mut self.scenes {
                for l in &mut sc.lfos {
                    if l.mseg.edit_mode == 1 {
                        l.mseg.endpoint_mode = 1;
                    }
                }
            }
        }
        if let Some(fs) = child(patch, "formulae") {
            for p in children(fs, "formula") {
                let sc = att_i(p, "scene").unwrap_or(0);
                let l = att_i(p, "i").unwrap_or(0);
                if !(0..2).contains(&sc) || !(0..12).contains(&l) {
                    continue;
                }
                let f = &mut self.scenes[sc as usize].lfos[l as usize].formula;
                f.text = base64(p.attribute("formula").unwrap_or(""));
                f.interpreter = att_i(p, "interpreter").unwrap_or(1001);
            }
        }
        if let Some(el) = child(patch, "extralfo") {
            for l in children(el, "lfo") {
                if let (Some(sc), Some(i), Some(v)) = (att_i(l, "scene"), att_i(l, "i"), att_i(l, "extraAmplitude"))
                    && (0..2).contains(&sc)
                    && (0..12).contains(&i)
                {
                    self.scenes[sc as usize].lfos[i as usize].extra_amplitude = v;
                }
            }
        }
        if let Some(cc) = child(patch, "customcontroller") {
            for p in children(cc, "entry") {
                let Some(c) = att_i(p, "i") else { continue };
                if !(0..8).contains(&c) || att_i(p, "scene").is_some_and(|s| s != 0) {
                    continue;
                }
                let m = &mut self.macros[c as usize];
                if let Some(j) = att_i(p, "bipolar") {
                    m.bipolar = j != 0;
                }
                if let Some(d) = att_f(p, "v") {
                    m.value = d as f32;
                }
                if let Some(l) = att_s(p, "label") {
                    m.label = cut(&l, 20);
                }
            }
        }
        if let Some(lb) = child(patch, "lfobanklabels") {
            for l in children(lb, "label") {
                if let (Some(lfo), Some(idx), Some(sc), Some(v)) =
                    (att_i(l, "lfo"), att_i(l, "idx"), att_i(l, "scene"), att_s(l, "v"))
                    && (0..2).contains(&sc)
                    && (0..12).contains(&lfo)
                    && (0..16).contains(&idx)
                {
                    let labels = &mut self.scenes[sc as usize].lfos[lfo as usize].labels;
                    labels.retain(|(i, _)| *i != idx as usize);
                    let v = cut(&v, 20);
                    if !v.is_empty() {
                        labels.push((idx as usize, v));
                        labels.sort();
                    }
                }
            }
        }
        if let Some(pt) = child(patch, "patchTuning") {
            let mut t = Tuning::default();
            let mut stored = false;
            if let Some(v) = pt.attribute("v") {
                t.scale = base64(v);
                stored = true;
            }
            if let Some(m) = pt.attribute("m") {
                t.mapping = base64(m);
                stored = true;
            }
            if stored {
                t.mapping_name = att_s(pt, "mname").unwrap_or_default();
                self.tuning = Some(t);
            }
        }
        self.tempo =
            if rev < 23 { -1.0 } else { child(patch, "tempoOnSave").and_then(|t| att_f(t, "v")).unwrap_or(120.0) };
        self.load_daw(patch);
        if !self.as_preset
            && let Some(mw) = child(patch, "modwheel")
        {
            for sc in 0..2 {
                if let Some(d) = att_f(mw, &format!("s{sc}")) {
                    self.scenes[sc].modwheel = d as f32;
                }
            }
        }
        self.correctly_tuned_comb = rev >= 14;
        if let Some(comb) = child(patch, "compatability").and_then(|c| child(c, "correctlyTunedCombFilter"))
            && let Some(i) = att_i(comb, "v")
        {
            self.correctly_tuned_comb = i != 0;
        }
    }

    /// The DAW extra state, where populated: its settings that bear on sound, and the MSEG snap
    /// defaults its editor state may carry.
    fn load_daw(&mut self, patch: roxmltree::Node) {
        let Some(de) = child(patch, "dawExtraState") else { return };
        self.daw.populated = att_i(de, "populated").is_some_and(|p| p != 0);
        if !self.daw.populated {
            return;
        }
        if let Some(ed) = child(de, "editor") {
            for sc in 0..2 {
                for lf in 0..12 {
                    let Some(mss) = child(ed, &format!("mseg_state_{sc}_{lf}")) else { continue };
                    let m = &mut self.scenes[sc].lfos[lf].mseg;
                    if let Some(d) = att_f(mss, "hSnapDefault")
                        && m.h_snap_default == 0.125
                    {
                        m.h_snap_default = d as f32;
                    }
                    if let Some(d) = att_f(mss, "vSnapDefault")
                        && m.v_snap_default == 0.25
                    {
                        m.v_snap_default = d as f32;
                    }
                }
            }
        }
        let v = |name: &str| child(de, name).and_then(|n| att_i(n, "v"));
        let d = &mut self.daw;
        if let Some(x) = v("mpeEnabled") {
            d.mpe_enabled = x != 0;
        }
        if let Some(x) = v("mpeTimbreIsUnipolar") {
            d.mpe_timbre_unipolar = x != 0;
        }
        if let Some(x) = v("mpePitchBendRange") {
            d.mpe_pitch_bend_range = x;
        }
        if let Some(x) = v("monoPedalMode") {
            d.mono_pedal_mode = x;
        }
        d.oddsound_retune_mode = v("oddsoundRetuneMode").unwrap_or(0);
        d.tuning_application_mode = v("tuningApplicationMode").unwrap_or(1);
        if v("hasTuning").is_some_and(|x| x != 0) {
            d.scale = child(de, "tuningContents").and_then(|n| n.attribute("v")).map(base64);
        }
        if v("hasMapping").is_some_and(|x| x != 0) {
            let contents = child(de, "mappingContents").and_then(|n| n.attribute("v")).map(base64).unwrap_or_default();
            let name = child(de, "mappingName").and_then(|n| att_s(n, "v")).unwrap_or_default();
            d.mapping = Some((contents, name));
        }
        if let Some(x) = v("mapChannelToOctave") {
            d.map_channel_to_octave = x != 0;
        }
        if let Some(x) = v("transposeByTuningPeriod") {
            d.transpose_by_tuning_period = x != 0;
        }
    }
}

/// msegFromXMLElement: an `<mseg>` over the MSEG the slot holds (its init one), each segment's
/// fields over the one before them where the element leaves them out.
fn read_mseg(m: &mut Mseg, p: roxmltree::Node) {
    let n = att_i(p, "activeSegments").unwrap_or(0).clamp(0, 256) as usize;
    m.endpoint_mode = att_i(p, "endpointMode").unwrap_or(2);
    m.edit_mode = att_i(p, "editMode").unwrap_or(0);
    m.loop_mode = att_i(p, "loopMode").unwrap_or(2);
    m.loop_start = match (att_i(p, "loopStartPoint"), att_i(p, "loopStart")) {
        (Some(v), _) => v,
        (None, Some(v)) => {
            if v < 0 {
                LOOP_UNSET
            } else {
                v
            }
        }
        _ => LOOP_UNSET,
    };
    m.loop_end = match (att_i(p, "loopEndPoint"), att_i(p, "loopEnd")) {
        (Some(v), _) => v,
        (None, Some(v)) => {
            if v < 0 {
                LOOP_UNSET
            } else {
                v
            }
        }
        _ => LOOP_UNSET,
    };
    let f = |name: &str, default: f32| att_f(p, name).map_or(default, |d| d as f32);
    m.h_snap_default = f("hSnapDefault", 0.125);
    m.v_snap_default = f("vSnapDefault", 0.25);
    m.h_snap = f("hSnap", 0.0);
    m.v_snap = f("vSnap", 0.0);
    m.axis_start = f("axisStart", -1.0);
    m.axis_width = f("axisWidth", -1.0);
    let blank = Segment {
        duration: 0.0,
        v0: 0.0,
        nv1: 0.0,
        cpduration: 0.5,
        cpv: 0.0,
        kind: 1,
        use_deform: true,
        invert_deform: false,
        retrigger_feg: false,
        retrigger_aeg: false,
    };
    m.segments.resize(n.max(m.segments.len()), blank.clone());
    if let Some(segs) = child(p, "segments") {
        for (idx, seg) in children(segs, "segment").enumerate() {
            if idx >= m.segments.len() {
                m.segments.push(blank.clone());
            }
            let s = &mut m.segments[idx];
            let g = |name: &str, x: &mut f32| {
                if let Some(d) = att_f(seg, name) {
                    *x = d as f32;
                }
            };
            g("duration", &mut s.duration);
            g("v0", &mut s.v0);
            g("cpduration", &mut s.cpduration);
            g("cpv", &mut s.cpv);
            g("nv1", &mut s.nv1);
            s.kind = att_i(seg, "type").unwrap_or(0);
            s.use_deform = att_i(seg, "useDeform").is_none_or(|v| v != 0);
            s.invert_deform = att_i(seg, "invertDeform").is_some_and(|v| v != 0);
            s.retrigger_feg = att_i(seg, "retriggerFEG").is_some_and(|v| v != 0);
            s.retrigger_aeg = att_i(seg, "retriggerAEG").is_some_and(|v| v != 0);
        }
    }
    m.segments.truncate(n);
    m.rebuild();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scanning_reads_as_sscanf_does() {
        assert_eq!(scan_i("3.7"), Some(3));
        assert_eq!(scan_i(" -12abc"), Some(-12));
        assert_eq!(scan_i("x"), None);
        assert_eq!(scan_f("1.5e2x"), Some(150.0));
        assert_eq!(scan_f("-.25"), Some(-0.25));
        assert_eq!(scan_f("5."), Some(5.0));
        assert_eq!(scan_f("e5"), None);
    }

    #[test]
    fn base64_stops_at_the_padding() {
        assert_eq!(base64("aGVsbG8="), "hello");
        assert_eq!(base64("aGVsbG8gd29ybGQ="), "hello world");
    }

    #[test]
    fn the_list_has_surges_count() {
        assert_eq!(specs().len(), N_PARAMS);
        assert_eq!(specs()[N_GLOBAL_PARAMS].name, "a_octave");
        assert_eq!(specs()[N_PARAMS - 1].name, "character");
    }
}
