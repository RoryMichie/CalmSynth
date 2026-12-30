using System.Buffers.Binary;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Lightspeed.CalmSynth;

// The controller's side of the protocol between CalmSynth plugins and this
// program. protocol\PROTOCOL.md in the CalmSynth repository is the
// specification; the Rust crate beside it is the other side; both sides'
// tests read protocol\fixtures, a sample of every message, so that neither
// drifts unseen.

/// <summary>Everything a plugin sends.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "type")]
[JsonDerivedType(typeof(Hello), "hello")]
[JsonDerivedType(typeof(PatchMessage), "patch")]
[JsonDerivedType(typeof(Reply), "reply")]
[JsonDerivedType(typeof(Info), "info")]
[JsonDerivedType(typeof(Reading), "reading")]
[JsonDerivedType(typeof(RestsMessage), "rests")]
[JsonDerivedType(typeof(MacrosMessage), "macros")]
public abstract record FromPlugin;

/// <summary>Macros whose values changed since the last, by the host's hand
/// or the controller's, each where the host has it, from 0 to 1: every one
/// not at 0 when the controller connects, then each that moves.</summary>
public sealed record MacrosMessage(IReadOnlyList<MacroValue> Macros) : FromPlugin;

/// <summary>Rests the host moved, by automation or its own controls, since
/// the last: the patch is as it was but for these, so no patch comes and the
/// revision does not move.</summary>
public sealed record RestsMessage(IReadOnlyList<RestMoved> Rests) : FromPlugin;

/// <summary>One rest the host moved: the module, the input, and its value
/// now, in the input's units.</summary>
public sealed record RestMoved(uint Module, uint Port, float Value);

/// <summary>The first message a plugin sends, with the kinds of module it
/// can insert, alphabetical by title, and every tag they have.</summary>
public sealed record Hello(
    uint Protocol, string Synth, string Version, string Instance, string? Name, IReadOnlyList<Kind> Catalogue,
    IReadOnlyList<Tag>? Tags = null)
    : FromPlugin;

/// <summary>A kind of module: the key a request names it by, what to call
/// it, the tags the list of kinds finds it by (what it does first, where it
/// came from last), what it is, for a player who asks, and the facts said
/// after that, one to a line ("Origin: Surge XT").</summary>
public sealed record Kind(
    string Key, string Title, IReadOnlyList<string> Tags, string Description,
    IReadOnlyList<string>? Details = null);

/// <summary>A tag kinds are found by: its name, what it means, and whether
/// the list has it at the top, as what a kind does.</summary>
public sealed record Tag(string Name, string Description, bool Top);

/// <summary>The whole patch, after the hello and after every change; and
/// whether it has changed since it was last saved, opened, initialized, or
/// loaded by the host.</summary>
public sealed record PatchMessage(ulong Revision, Patch Patch, bool Unsaved = false) : FromPlugin;

/// <summary>What became of a request: an error in words to be spoken, or
/// null where it was done; and the module an insert made.</summary>
public sealed record Reply(
    ulong Id, ulong Revision, string? Error, uint? Made,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] TableReading? Table = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? Said = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] Patch? Read = null) : FromPlugin;

/// <summary>A wavetable as an editor shows it: its name, what every frame
/// measures, how many changes can be undone, and, where one was asked
/// for, a frame's harmonics.</summary>
public sealed record TableReading(
    string Name, IReadOnlyList<FrameMeasure> Frames, uint Undo,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] FrameReading? Frame = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] TableReads ReadsAs = TableReads.Wave,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] float? Reference = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? Said = null);

/// <summary>How a module reads its table's frames: as waves an oscillator
/// plays, as filter responses (a filter table's, harmonic h the gain at h /
/// Reference times the cutoff), or as curves from input to output (a shaper
/// table's). Said holds each frame in words for the last two.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<TableReads>))]
public enum TableReads
{
    [JsonStringEnumMemberName("wave")] Wave,
    [JsonStringEnumMemberName("response")] Response,
    [JsonStringEnumMemberName("curve")] Curve,
}

/// <summary>What one frame measures: its peak and RMS; how far its wave
/// sits from nothing; its brightness, the mean of its harmonics' numbers
/// by their power; how many harmonics are within 60 dB of its loudest and
/// the highest of them; and the share of its power in odd harmonics.</summary>
public sealed record FrameMeasure(
    float Peak, float Rms, float Dc, float Brightness, uint Harmonics, uint Highest, float Odd);

/// <summary>One frame's harmonics, the first first, as far as the last
/// that sounds: amplitudes, where 1 is a sine of full scale, and phases
/// in cycles, where 0 is a sine and a quarter a cosine.</summary>
public sealed record FrameReading(uint Frame, IReadOnlyList<float> Amplitudes, IReadOnlyList<float> Phases,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<float>? Points = null);

/// <summary>How the instance is running, once a second: what the host set
/// it up with, and since the last, how many blocks it made and the time
/// they took as a share of the time they sounded for, the mean and the
/// worst block's, 1 being all of it.</summary>
public sealed record Info(
    string Host, double SampleRate, uint LargestBlock, uint Latency, bool ThreadPool, uint Tasks,
    uint Voices, uint Sounding, ulong Memory, ulong Blocks, float Load, float WorstLoad,
    IReadOnlyList<MacroValue>? Macros = null,
    // How long sound had been being made when the worst block began, in seconds from the
    // first of the voices then sounding, and how many were sounding; nothing where none was.
    float? WorstAfter = null, uint WorstSounding = 0,
    // The furthest behind the instance fell, in seconds: each block adds the time it took less
    // the time it sounds for, never below 0, so only lateness that piles up grows.
    float WorstDebt = 0,
    // The loudest sample the host sent on each input port since the last, the main input and
    // then the three sidechains, then the track's channels 1 and 2; empty where the plugin has
    // none.
    IReadOnlyList<float>? Inputs = null,
    // Said once, soon after the instance first runs: the player has just added it, and the host
    // has loaded no state into it.
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool JustAdded = false) : FromPlugin;

/// <summary>A macro not at 0: its number, from 1, and its value, from 0
/// to 1.</summary>
public sealed record MacroValue(uint Number, float Value);

/// <summary>What a module told the player, such as a probe's reading:
/// the voice it is about, from 0, or null for a global module; the sample
/// it was made at; what it measured, in the words of the module's setting;
/// and each channel's one number, or lowest and highest for a range, null
/// being infinite or not a number.</summary>
public sealed record Reading(
    uint Module, uint? Voice, ulong Time, string Reads, IReadOnlyList<float?> Left, IReadOnlyList<float?> Right)
    : FromPlugin;

/// <summary>A patch, and what the player called the instance, null until
/// they have; and what the instance adds to the velocity of every note its
/// host plays, from -127 to 127, the instance's and not the patch's; and
/// who made the patch, in full and by the tag their files end with, and
/// what it is, its lines parted by newlines, each null where the patch does
/// not say.</summary>
public sealed record Patch(
    string? Name, int VelocityAdd,
    IReadOnlyList<Module> Modules,
    IReadOnlyList<Connection> Connections,
    string? Author = null, string? AuthorTag = null,
    string? Description = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<Governing>? Governings = null);

/// <summary>A metamodule governing a module: from the meta output of the
/// one to the meta input of the other, numbered among the connections, so
/// that RemoveConnection and SetDelayed take it.</summary>
public sealed record Governing(
    uint Id, uint From, uint To,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Delayed = false);

/// <summary>How a resampled table is brought to full scale: each frame
/// to its own peak, the whole table by one gain, or not at all.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<ResampleNormalize>))]
public enum ResampleNormalize
{
    [JsonStringEnumMemberName("each_frame")] EachFrame,
    [JsonStringEnumMemberName("table")] Table,
    [JsonStringEnumMemberName("off")] Off,
}

// Muted, soloed, and bypassed are the player's; silenced is a module not
// muted itself whose every connection a solo or a mute elsewhere silences,
// so that nothing of it is heard.
public sealed record Module(
    uint Id, string Name, string Kind, string Description, bool Core, bool Modulation, Voicing Voicing, bool VoicingFixed,
    IReadOnlyList<Input> Inputs, IReadOnlyList<Output> Outputs, IReadOnlyList<Setting> Settings,
    bool Muted = false, bool Soloed = false, bool Silenced = false, bool Bypassed = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] uint? Flow = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] Face? Face = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Pinned = false,
    // What it governs where it is a metamodule, "time" for a time multiplier.
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Governs = null,
    // Of an autostack, the chain its stack is played as, in words.
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Chain = null,
    // An oscillator, a kit, or an exciter, which makes sound rather than works on it.
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool MakesSound = false);

/// <summary>A control as its flow shows it outside (docs/engine/flows.md):
/// its label, its categories outermost first, what it carries, its
/// description with its formulas worked out, a choice's options, and where
/// its maker chose it for the fitter. Its port outside is its first: its
/// input, or its output for Out.</summary>
public sealed record Face(
    string Label, FaceKind Kind, string Description,
    // Rust leaves an empty list out and refuses a null one: a patch relayed
    // to a client leaves them out too.
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? Category = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? Options = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] uint? Exposes = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Part = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? ShownBy = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? ShownOn = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] FaceFit? Fit = null);

/// <summary>What the fitter chooses at first of a flow's control: how sure
/// its maker is of the rest, "low", "middle", or "high", and the range the
/// fit keeps to.</summary>
public sealed record FaceFit(string Confidence, float Lowest, float Highest);

[JsonConverter(typeof(JsonStringEnumConverter<FaceKind>))]
public enum FaceKind
{
    [JsonStringEnumMemberName("number")] Number,
    [JsonStringEnumMemberName("choice")] Choice,
    [JsonStringEnumMemberName("sound_in")] SoundIn,
    [JsonStringEnumMemberName("out")] Out,
    [JsonStringEnumMemberName("exposed")] Exposed,
    [JsonStringEnumMemberName("wavetable")] Wavetable,
    [JsonStringEnumMemberName("section")] Section,
}

[JsonConverter(typeof(JsonStringEnumConverter<Voicing>))]
public enum Voicing
{
    [JsonStringEnumMemberName("per_voice")] PerVoice,
    [JsonStringEnumMemberName("global")] Global,
    [JsonStringEnumMemberName("follow")] Follow,
    [JsonStringEnumMemberName("per_input_note")] PerInputNote,
}

// Each part's description is what it is, for a player who asks; empty where
// it is not yet written. Its category is what the tree groups it under,
// "operator 3", or empty for none; a name that begins with its category is
// spoken without it inside the category. Randomized is whether Randomize
// rolls it outside a flow, and pinned whether the player keeps it from that
// (docs/engine/randomize.md). Across is the category it is shown under the
// other way round, a superfilter's snapshot where its category is its filter,
// or null for none (docs/controller/tree.md, section 4.1). Options, where it
// is a choice rather than a number, is what each value is called from 0, a
// minimixer's auto gain off, measured, or static; null for a number. Takes is
// the one kind whose module it takes, "wavetable" for a wavetable oscillator's
// copy FM, which Insert before makes without asking; null for any other.
// Follows is the setting it is shown after, which is then shown among the
// inputs, straight before the first in use that follows it; null for none.
public sealed record Input(string Name, bool Stereo, bool Audio, float Rest, string Unit, float Nudge, bool Used, Combines Usually, string Description = "", string Category = "",
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Randomized = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Pinned = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Across = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? Options = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Label = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Partials = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Takes = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Follows = null)
{
    /// <summary>What it is called to the player: the label a setting gave it, Twist's
    /// harmonics being "detune" with one engine and "bank" with another, or else its name,
    /// which commands still name it by.</summary>
    [JsonIgnore]
    public string Shown => Label is { Length: > 0 } label ? label : Name;
}

public sealed record Output(string Name, bool Stereo, bool Audio, float Lowest, float Highest, string Description = "", string Category = "",
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Partials = false);

/// <summary>A module's setting. Unused, it is kept but not in use as the
/// module's other settings stand, and is not shown; a number setting with
/// a nudge is moved by Ctrl+Up and Ctrl+Down so far.</summary>
public sealed record Setting(string Name, SettingValue Value, string Description = "", string Category = "",
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Randomized = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Pinned = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Unused = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] double Nudge = 0);

/// <summary>A setting's value, and what else it can be.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(NumberValue), "number")]
[JsonDerivedType(typeof(WholeValue), "whole")]
[JsonDerivedType(typeof(ChoiceValue), "choice")]
[JsonDerivedType(typeof(SwitchValue), "switch")]
[JsonDerivedType(typeof(TableValue), "table")]
[JsonDerivedType(typeof(SampleValue), "sample")]
[JsonDerivedType(typeof(KeyValue), "key")]
[JsonDerivedType(typeof(FormulaValue), "formula")]
[JsonDerivedType(typeof(TextValue), "text")]
[JsonDerivedType(typeof(CodeValue), "code")]
public abstract record SettingValue;

/// <summary>The code module's code, of several lines; why it does not
/// compile with the variables as they now stand, null where it does; and
/// every conversion of units compiling made, by line, left out where there
/// are none. Set by a CodeChange.</summary>
public sealed record CodeValue(
    string Text,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Problem = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? Conversions = null) : SettingValue;

/// <summary>Words of the player's: a control's label, category, or
/// description; set by a TextChange.</summary>
public sealed record TextValue(string Text) : SettingValue;

/// <summary>A formula as the player typed it, and what it is a formula of,
/// left out where it is a curve; set by a FormulaChange.</summary>
public sealed record FormulaValue(
    string Text,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] FormulaAbout About = FormulaAbout.Curve) : SettingValue;

/// <summary>What a formula setting is a formula of, which says what it may
/// name, and so which snippets are offered beside its box: the curve of an
/// MSEG's segment, of t; where a resonator's modes are, of n, the mode's
/// number; how strongly each of them sounds, of n likewise; or a function
/// module's function of its input, x.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<FormulaAbout>))]
public enum FormulaAbout
{
    [JsonStringEnumMemberName("curve")] Curve,
    [JsonStringEnumMemberName("mode_ratio")] ModeRatio,
    [JsonStringEnumMemberName("mode_level")] ModeLevel,
    [JsonStringEnumMemberName("function")] Function,
    /// <summary>An autostack's function of the copy, k, the member, m, and how many copies there are, n.</summary>
    [JsonStringEnumMemberName("copies")] Copies,
}

/// <summary>A key of the keyboard, as MIDI numbers keys, spoken by its
/// name; set by a WholeChange.</summary>
public sealed record KeyValue(byte Value) : SettingValue;

public sealed record NumberValue(double Value, string Unit) : SettingValue;
public sealed record WholeValue(long Value, long Least, long Most) : SettingValue;
public sealed record ChoiceValue(uint Chosen, IReadOnlyList<string> Options) : SettingValue;
public sealed record SwitchValue(bool On) : SettingValue;
public sealed record TableValue(string Name) : SettingValue;
/// <summary>A sample, by its file's name; whether the plugin found no audio
/// for it, for the controller to find and send; whether what was found
/// differs from what the patch was saved with; and where it was found,
/// absolutely and within the controller's sample folder.</summary>
public sealed record SampleValue(
    string Name,
    bool Missing,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Changed = false,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Absolute = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Relative = null) : SettingValue;

/// <summary>A new value for a setting; a table is changed by loading one.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(NumberChange), "number")]
[JsonDerivedType(typeof(WholeChange), "whole")]
[JsonDerivedType(typeof(ChoiceChange), "choice")]
[JsonDerivedType(typeof(SwitchChange), "switch")]
[JsonDerivedType(typeof(FormulaChange), "formula")]
[JsonDerivedType(typeof(TextChange), "text")]
[JsonDerivedType(typeof(CodeChange), "code")]
public abstract record SettingChange;

/// <summary>Code; code that does not compile is refused in the words of why,
/// its line first.</summary>
/// <summary>Code, and the library files its <c>#! use</c> lines name, and
/// those they name, as the controller found them: left out where there are
/// none, the module keeping its own copies.</summary>
public sealed record CodeChange(
    string Text,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<CodeFile>? Library = null) : SettingChange;

/// <summary>A file of functions code may use, by the name <c>#! use</c>
/// gives it.</summary>
public sealed record CodeFile(string Name, string Text);

public sealed record TextChange(string Text) : SettingChange;

public sealed record FormulaChange(string Text) : SettingChange;

public sealed record NumberChange(double Value) : SettingChange;
public sealed record WholeChange(long Value) : SettingChange;
public sealed record ChoiceChange(uint Chosen) : SettingChange;
public sealed record SwitchChange(bool On) : SettingChange;

[JsonConverter(typeof(JsonStringEnumConverter<Combines>))]
public enum Combines
{
    [JsonStringEnumMemberName("adds")] Adds,
    [JsonStringEnumMemberName("multiplies")] Multiplies,
}

public sealed record End(uint Module, uint Port);

/// <summary>Where an instance plays its level tone, a sine whose pitch
/// follows how loud its output is: nowhere, mixed into its main output, or
/// on its second output alone.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<Tone>))]
public enum Tone
{
    [JsonStringEnumMemberName("off")] Off,
    [JsonStringEnumMemberName("main")] Main,
    [JsonStringEnumMemberName("own")] Own,
}

/// <summary>Which channels of its input a connection arrives at: both,
/// which is not written, or the left or the right alone, of an input with
/// two.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<Side>))]
public enum Side
{
    [JsonStringEnumMemberName("both")] Both,
    [JsonStringEnumMemberName("left")] Left,
    [JsonStringEnumMemberName("right")] Right,
}

public sealed record Connection(
    uint Id, End From, End To, bool Delayed, Combines Combines,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] Side Side = Side.Both);

/// <summary>Everything a controller sends.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "type")]
[JsonDerivedType(typeof(Request), "request")]
public abstract record FromController;

public sealed record Request(ulong Id, Command Command) : FromController;

/// <summary>Where an insert puts the new module.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Between), "between")]
[JsonDerivedType(typeof(Before), "before")]
[JsonDerivedType(typeof(Leaving), "leaving")]
[JsonDerivedType(typeof(Beside), "beside")]
[JsonDerivedType(typeof(Free), "free")]
[JsonDerivedType(typeof(Meta), "meta")]
public abstract record Place;

public sealed record Between(uint Connection) : Place;
public sealed record Before(uint Module, uint Port) : Place;
public sealed record Leaving(uint Module, uint Port) : Place;
public sealed record Beside(uint Module) : Place;
public sealed record Free : Place;
/// <summary>By a meta connection with a module: a metamodule made applies to
/// it, and any other module made is applied to by it.</summary>
public sealed record Meta(uint Module) : Place;

/// <summary>A change to the patch.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Connect), "connect")]
[JsonDerivedType(typeof(Modulate), "modulate")]
[JsonDerivedType(typeof(Govern), "govern")]
[JsonDerivedType(typeof(RemoveConnection), "remove_connection")]
[JsonDerivedType(typeof(RemoveModule), "remove_module")]
[JsonDerivedType(typeof(SwapModules), "swap_modules")]
[JsonDerivedType(typeof(MoveModule), "move_module")]
[JsonDerivedType(typeof(MoveConnection), "move_connection")]
[JsonDerivedType(typeof(SwapConnections), "swap_connections")]
[JsonDerivedType(typeof(Insert), "insert")]
[JsonDerivedType(typeof(SplitPoint), "split_point")]
[JsonDerivedType(typeof(RemovePoint), "remove_point")]
[JsonDerivedType(typeof(Rename), "rename")]
[JsonDerivedType(typeof(SetMuted), "set_muted")]
[JsonDerivedType(typeof(SetSoloed), "set_soloed")]
[JsonDerivedType(typeof(ClearMutes), "clear_mutes")]
[JsonDerivedType(typeof(ClearSolos), "clear_solos")]
[JsonDerivedType(typeof(SetBypassed), "set_bypassed")]
[JsonDerivedType(typeof(ClearBypasses), "clear_bypasses")]
[JsonDerivedType(typeof(Replace), "replace")]
[JsonDerivedType(typeof(Duplicate), "duplicate")]
[JsonDerivedType(typeof(SaveFlow), "save_flow")]
[JsonDerivedType(typeof(InsertFlow), "insert_flow")]
[JsonDerivedType(typeof(UpdateFlow), "update_flow")]
[JsonDerivedType(typeof(MakeFlow), "make_flow")]
[JsonDerivedType(typeof(DissolveFlow), "dissolve_flow")]
[JsonDerivedType(typeof(Randomize), "randomize")]
[JsonDerivedType(typeof(SetControls), "set_controls")]
[JsonDerivedType(typeof(RandomizePatch), "randomize_patch")]
[JsonDerivedType(typeof(UndoRandomize), "undo_randomize")]
[JsonDerivedType(typeof(SetPinned), "set_pinned")]
[JsonDerivedType(typeof(RenameInstance), "rename_instance")]
[JsonDerivedType(typeof(SetAuthor), "set_author")]
[JsonDerivedType(typeof(SetDescription), "set_description")]
[JsonDerivedType(typeof(SetVelocityAdd), "set_velocity_add")]
[JsonDerivedType(typeof(SetMacro), "set_macro")]
[JsonDerivedType(typeof(SetSafety), "set_safety")]
[JsonDerivedType(typeof(SavePatch), "save_patch")]
[JsonDerivedType(typeof(LoadPatch), "load_patch")]
[JsonDerivedType(typeof(ReadPatch), "read_patch")]
[JsonDerivedType(typeof(Initialize), "initialize")]
[JsonDerivedType(typeof(SetInitPatch), "set_init_patch")]
[JsonDerivedType(typeof(ResetInitPatch), "reset_init_patch")]
[JsonDerivedType(typeof(ImportSerum), "import_serum")]
[JsonDerivedType(typeof(ImportDx7), "import_dx7")]
[JsonDerivedType(typeof(ImportMidiClip), "import_midi_clip")]
[JsonDerivedType(typeof(AfterImport), "after_import")]
[JsonDerivedType(typeof(InsertFrom), "insert_from")]
[JsonDerivedType(typeof(ReplaceFrom), "replace_from")]
[JsonDerivedType(typeof(Render), "render")]
[JsonDerivedType(typeof(Preview), "preview")]
[JsonDerivedType(typeof(PreviewSample), "preview_sample")]
[JsonDerivedType(typeof(SetPreviewGain), "set_preview_gain")]
[JsonDerivedType(typeof(StopPreview), "stop_preview")]
[JsonDerivedType(typeof(HoldPatch), "hold_patch")]
[JsonDerivedType(typeof(ReleasePatch), "release_patch")]
[JsonDerivedType(typeof(SetRest), "set_rest")]
[JsonDerivedType(typeof(SetFolders), "set_folders")]
[JsonDerivedType(typeof(SetSetting), "set_setting")]
[JsonDerivedType(typeof(LoadWavetable), "load_wavetable")]
[JsonDerivedType(typeof(LoadTableInto), "load_table_into")]
[JsonDerivedType(typeof(EditTable), "edit_table")]
[JsonDerivedType(typeof(ReadTable), "read_table")]
[JsonDerivedType(typeof(SaveTable), "save_table")]
[JsonDerivedType(typeof(LoadCode), "load_code")]
[JsonDerivedType(typeof(SaveCode), "save_code")]
[JsonDerivedType(typeof(CopyModule), "copy_module")]
[JsonDerivedType(typeof(Paste), "paste")]
[JsonDerivedType(typeof(LoadSample), "load_sample")]
[JsonDerivedType(typeof(SupplySample), "supply_sample")]
[JsonDerivedType(typeof(SetCombines), "set_combines")]
[JsonDerivedType(typeof(SetDelayed), "set_delayed")]
[JsonDerivedType(typeof(SetVoicing), "set_voicing")]
[JsonDerivedType(typeof(Play), "play")]
[JsonDerivedType(typeof(StopNotes), "stop_notes")]
public abstract record Command;

public sealed record Connect(
    End From, End To,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] Side Side = Side.Both) : Command;
public sealed record Modulate(
    End From, End To, float Minimum, float Maximum,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] Side Side = Side.Both) : Command;
/// <summary>A metamodule's meta output to a module's meta input.</summary>
public sealed record Govern(uint From, uint To) : Command;
public sealed record RemoveConnection(uint Connection) : Command;
public sealed record RemoveModule(uint Module) : Command;
/// <summary>Two modules trade places in the sound; what moves each, and
/// what its sound moves, stay with it.</summary>
public sealed record SwapModules(uint A, uint B) : Command;
/// <summary>A module taken out of where it is in the sound and put between
/// or before, as an insert's place.</summary>
public sealed record MoveModule(uint Module, Place Place) : Command;
/// <summary>One end of a connection as the tree shows it moved: From,
/// another output, or To, another input on Side.</summary>
public sealed record MoveConnection(
    uint Connection,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] End? From = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] End? To = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] Side Side = Side.Both) : Command;
/// <summary>Two connections as the tree shows them trade where they come
/// from.</summary>
public sealed record SwapConnections(uint A, uint B) : Command;
/// <summary>A new module of a kind, where the place says, into Flow where
/// it is given and otherwise into the flow its place is in.</summary>
public sealed record Insert(
    Place Place, string ModuleKind,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] uint? Flow = null) : Command;
/// <summary>A flow and everything within it written to a flow file.</summary>
public sealed record SaveFlow(uint Module, string Path) : Command;
/// <summary>The flow a flow file holds, added into Flow or the patch; the
/// reply's made is the flow.</summary>
public sealed record InsertFlow(
    string Path,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] uint? Flow = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] Place? Place = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] uint? Replace = null) : Command;
/// <summary>What a flow holds, replaced by what its file holds now, each
/// control kept by its label; the reply's said says what changed.</summary>
public sealed record UpdateFlow(uint Module) : Command;
/// <summary>A new flow holding these modules; the reply's made is it.</summary>
public sealed record MakeFlow(IReadOnlyList<uint> Modules) : Command
{
    public bool Equals(MakeFlow? other) => other is not null && Modules.SequenceEqual(other.Modules);
    public override int GetHashCode() => Modules.Count;
}
/// <summary>A module rolled (docs/engine/randomize.md): a flow's controls,
/// or one category's, each the maker lets be randomized and the player has
/// not pinned; any other module's inputs, settings, and modulations, but
/// what is pinned. Each is moved Amount of the way towards what is drawn
/// from Seed. The roll is heard first, and drawn again where it is far
/// louder, or silent unless MayBeSilent.</summary>
public sealed record Randomize(
    uint Module,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<string>? Category,
    float Amount, ulong Seed,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool MayBeSilent = false) : Command
{
    public bool Equals(Randomize? other) =>
        other is not null && Module == other.Module && Amount == other.Amount && Seed == other.Seed
        && MayBeSilent == other.MayBeSilent && (Category ?? []).SequenceEqual(other.Category ?? []);
    public override int GetHashCode() => HashCode.Combine(Module, Amount, Seed);
}
/// <summary>Every module of the patch itself rolled as Randomize rolls one.</summary>
public sealed record RandomizePatch(float Amount, ulong Seed,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool MayBeSilent = false) : Command;
/// <summary>What the last randomize moved, set back, edits since kept.</summary>
public sealed record UndoRandomize : Command;
/// <summary>A module pinned against Randomize, or unpinned, or one of its
/// inputs or settings by name.</summary>
public sealed record SetPinned(
    uint Module,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Part,
    bool Pinned) : Command;
/// <summary>A control and what it is set to: a rest, or a wavetable
/// control's table chosen.</summary>
public sealed record ControlValue(uint Module, float Value);
/// <summary>Controls set back where a randomize found them.</summary>
public sealed record SetControls(IReadOnlyList<ControlValue> Values) : Command
{
    public bool Equals(SetControls? other) => other is not null && Values.SequenceEqual(other.Values);
    public override int GetHashCode() => Values.Count;
}
/// <summary>Everything a flow holds out into the flow around it, and the
/// flow deleted.</summary>
public sealed record DissolveFlow(uint Module) : Command;
/// <summary>Splits a point of an MSEG in two, by its number as its ports
/// name it, from 1; the new point is the next number. A superfilter's
/// filter, or across, its snapshot.</summary>
public sealed record SplitPoint(uint Module, uint Point,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Across = false) : Command;
/// <summary>Takes a point of an MSEG out, by its number; a superfilter's
/// filter, or across, its snapshot.</summary>
public sealed record RemovePoint(uint Module, uint Point,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingDefault)] bool Across = false) : Command;
public sealed record Rename(uint Module, string Name) : Command;
public sealed record SetMuted(uint Module, bool Muted) : Command;
public sealed record SetSoloed(uint Module, bool Soloed) : Command;
public sealed record ClearMutes : Command;
public sealed record ClearSolos : Command;
public sealed record SetBypassed(uint Module, bool Bypassed) : Command;
public sealed record ClearBypasses : Command;
public sealed record Replace(uint Module, string ModuleKind) : Command;
/// <summary>A copy of a module, connected to the same modules; the reply's
/// made is the copy.</summary>
public sealed record Duplicate(uint Module) : Command;
public sealed record RenameInstance(string Name) : Command;
/// <summary>Credits the patch to an author, in full, with the tag their
/// patch files end with; a null clears either.</summary>
public sealed record SetAuthor(string? Author, string? Tag) : Command;
/// <summary>Describes the patch, its lines parted by newlines; a null, or
/// nothing but spaces, clears it.</summary>
public sealed record SetDescription(string? Description) : Command;
/// <summary>What the instance adds to the velocity of every note its host
/// plays, from -127 to 127; the instance's, not the patch's.</summary>
public sealed record SetVelocityAdd(int Add) : Command;
/// <summary>Sets macro Number, from 1, where the host has it, from 0 to 1,
/// and the host is told; the host's, not the patch's.</summary>
public sealed record SetMacro(uint Number, float Value) : Command;
/// <summary>The instance's safety, as the safety dialog sets it: whether
/// the limiter limits, and where the level tone plays (since version 56).</summary>
public sealed record SetSafety(bool Limiter, Tone Tone) : Command;
public sealed record SavePatch(string Path) : Command;
public sealed record LoadPatch(string Path) : Command;
/// <summary>A patch read from a file, changing nothing, to choose modules
/// of: the reply's Read.</summary>
public sealed record ReadPatch(string Path) : Command;
/// <summary>Replaces the patch with the player's init patch, or the default
/// wavetable sine where none is set, as a file is opened; where the init
/// patch cannot be read, the reply's said says so.</summary>
public sealed record Initialize : Command;
/// <summary>The patch, as it stands, made the init patch.</summary>
public sealed record SetInitPatch : Command;
/// <summary>The init patch forgotten, the default wavetable sine again.</summary>
public sealed record ResetInitPatch : Command;

/// <summary>Replaces the patch with one the import makes from a Serum 1
/// preset, the import's report its description.</summary>
public sealed record ImportSerum(string Path) : Command;
/// <summary>Replaces the patch with one the import makes from a voice of a
/// file of DX7 sysex, by its number from 1, the import's report its
/// description.</summary>
public sealed record ImportDx7(string Path, uint Voice) : Command;
/// <summary>Fills a polyphonic sequencer with the notes of a MIDI file, the
/// reply's said saying what it took.</summary>
public sealed record ImportMidiClip(uint Module, string Path) : Command;
/// <summary>What follows an import on a filter or shaper table: its
/// frequencies lined up, and an MSEG that plays the file through on each
/// note.</summary>
public sealed record AfterImport(uint Module, string Path, Slicing Slicing,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] double? Hertz,
    bool LineUp, bool PlayThrough) : Command;

/// <summary>How a recording is cut into frames: by time, 2048 samples a
/// frame; by pitch, a period a frame; or as spectral envelopes.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<Slicing>))]
public enum Slicing
{
    [JsonStringEnumMemberName("time")] Time,
    [JsonStringEnumMemberName("pitch")] Pitch,
    [JsonStringEnumMemberName("envelope")] Envelope,
    [JsonStringEnumMemberName("true_envelope")] TrueEnvelope,
}
/// <summary>Modules of a patch in a file, by their names there, added with
/// the connections among them and joined where the place says, each that
/// feeds nothing chosen joined there.</summary>
public sealed record InsertFrom(string Path, IReadOnlyList<string> Modules, Place Place) : Command
{
    public bool Equals(InsertFrom? other) =>
        other is not null && Path == other.Path && Modules.SequenceEqual(other.Modules) && Place == other.Place;
    public override int GetHashCode() => HashCode.Combine(Path, Place);
}
/// <summary>As InsertFrom, in place of a module.</summary>
public sealed record ReplaceFrom(string Path, IReadOnlyList<string> Modules, uint Module) : Command
{
    public bool Equals(ReplaceFrom? other) =>
        other is not null && Path == other.Path && Modules.SequenceEqual(other.Modules) && Module == other.Module;
    public override int GetHashCode() => HashCode.Combine(Path, Module);
}
/// <summary>The patch played away from the host, one key held for so many
/// seconds and let go, until it is silent, and written to a WAV file: at
/// the instance's rate, with its macros where they are.</summary>
public sealed record Render(byte Key, double Seconds, float Velocity, string Path) : Command;

/// <summary>A file's patch played for the player to hear before it is
/// opened, one key held and let go, beside the instance's own sound: a
/// patch file, a Serum or Surge XT preset, or DX7 sysex (its voice, from
/// 1), in place of any preview being made or heard. Nothing in the patch
/// changes, and a file that cannot be read is heard as nothing.</summary>
public sealed record Preview(string Path, uint Voice, byte Key, float Gain) : Command;
/// <summary>A sample played for the player to hear before it is chosen,
/// once at its own pitch, beside the instance's own sound and in place of
/// any preview being made or heard: its audio as <see cref="SupplySample"/>
/// carries it, the channels in turn, each its frames as little-endian
/// floats, in base64.</summary>
public sealed record PreviewSample(double Rate, uint Channels, string Data, float Gain) : Command;
/// <summary>How loud the preview being heard is, from 0 to 1.</summary>
public sealed record SetPreviewGain(float Gain) : Command;
/// <summary>Ends the preview being made or heard.</summary>
public sealed record StopPreview : Command;
/// <summary>The patch kept as it stands, with whether it is unsaved, so
/// that files can be tried in its place, each loaded as any is; one
/// already held stays the one held.</summary>
public sealed record HoldPatch : Command;
/// <summary>The patch held let go of: put back in place of whatever was
/// loaded since, or, without <paramref name="Restore"/>, what is loaded
/// kept.</summary>
public sealed record ReleasePatch(bool Restore) : Command;
public sealed record SetRest(uint Module, uint Port, float Value) : Command;

/// <summary>Where the controller keeps wavetables and samples, each a
/// folder or null for none: the plugin lists the files in them for the host,
/// as a parameter of each wavetable oscillator and sampler that chooses
/// among them. Nothing in the patch changes.</summary>
/// <summary>Where wavetables, samples, and code's library are kept: the
/// plugin reads the files code's <c>#! use</c> lines name from a loaded .ccm
/// file's own folder and then the library folder, Code.</summary>
public sealed record SetFolders(
    string? Wavetables,
    string? Samples,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Code = null) : Command;
public sealed record SetSetting(uint Module, string Setting, SettingChange Value) : Command;
public sealed record LoadWavetable(uint Module, string Path) : Command;
/// <summary>A wavetable read from a file into one of a module's table
/// settings by name: a flow's wavetable control's "table 2".</summary>
public sealed record LoadTableInto(uint Module, string Setting, string Path) : Command;

/// <summary>A change to a wavetable oscillator's table.</summary>
public sealed record EditTable(uint Module, TableEdit Edit) : Command;
/// <summary>Reads a wavetable oscillator's table: what every frame
/// measures, and the harmonics of Frame, from 1, where one is named. The
/// reply's Table is what was read; nothing in the patch changes.</summary>
public sealed record ReadTable(
    uint Module,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] uint? Frame = null) : Command;
/// <summary>Writes a wavetable oscillator's table to a WAV file, as Serum
/// writes one.</summary>
public sealed record SaveTable(uint Module, string Path) : Command;

/// <summary>Reads a .ccm file into a code module, its connections and
/// rests following its variables by name; the library files it uses are
/// read by the plugin from the file's own folder and then the library
/// folder.</summary>
public sealed record LoadCode(
    uint Module,
    string Path,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] IReadOnlyList<CodeFile>? Library = null) : Command;

/// <summary>Writes a module to a file as it is, with what moves it, to be
/// pasted or shared.</summary>
public sealed record CopyModule(uint Module, string Path) : Command;

/// <summary>Adds the module of a file CopyModule wrote, joined where the
/// place says; Remove, a module cut from this patch, goes in the same
/// edit.</summary>
public sealed record Paste(
    string Path,
    Place Place,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] uint? Remove = null) : Command;

/// <summary>Writes a code module to a .ccm file.</summary>
public sealed record SaveCode(uint Module, string Path) : Command;

/// <summary>What a table formula gives: a wave, sample by sample, or the
/// harmonics' amplitudes.</summary>
[JsonConverter(typeof(JsonStringEnumConverter<TableAbout>))]
public enum TableAbout
{
    [JsonStringEnumMemberName("wave")] Wave,
    [JsonStringEnumMemberName("harmonics")] Harmonics,
}

/// <summary>A change to a table. Frames and harmonics are numbered from
/// 1, as a formula numbers them.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(FormulaEdit), "formula")]
[JsonDerivedType(typeof(HarmonicEdit), "harmonic")]
[JsonDerivedType(typeof(SortEdit), "sort")]
[JsonDerivedType(typeof(DuplicateEdit), "duplicate")]
[JsonDerivedType(typeof(RemoveEdit), "remove")]
[JsonDerivedType(typeof(MoveEdit), "move")]
[JsonDerivedType(typeof(ResizeEdit), "resize")]
[JsonDerivedType(typeof(NormalizeEdit), "normalize")]
[JsonDerivedType(typeof(FlattenEdit), "flatten")]
[JsonDerivedType(typeof(ResampleEdit), "resample")]
[JsonDerivedType(typeof(SliceEdit), "slice")]
[JsonDerivedType(typeof(ImportEdit), "import")]
[JsonDerivedType(typeof(RenameEdit), "rename")]
[JsonDerivedType(typeof(UndoEdit), "undo")]
public abstract record TableEdit;

/// <summary>Frames First to Last made from a formula: of a wave, each
/// sample from its x; or of harmonics, each one's amplitude, and its phase
/// from Phase, or as it was where there is none. With is a second table
/// the formulas may read (wave2, amp2, phase2, w2, a2, p2).</summary>
public sealed record FormulaEdit(
    TableAbout About, uint First, uint Last, string Formula,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] string? Phase = null,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] SecondTable? With = null) : TableEdit;

/// <summary>A second table for a table formula to read: another module's,
/// as it is now, or a WAV file's.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "from")]
[JsonDerivedType(typeof(SecondTableOfModule), "module")]
[JsonDerivedType(typeof(SecondTableFromFile), "file")]
public abstract record SecondTable;
public sealed record SecondTableOfModule(uint Module) : SecondTable;
public sealed record SecondTableFromFile(string Path) : SecondTable;
public sealed record HarmonicEdit(uint Frame, uint Harmonic, double Amplitude, double Phase) : TableEdit;
/// <summary>Frames First to Last in the order of what Key, a formula
/// about a frame, gives for each.</summary>
public sealed record SortEdit(uint First, uint Last, string Key, bool Descending) : TableEdit;
public sealed record DuplicateEdit(uint Frame) : TableEdit;
public sealed record RemoveEdit(uint First, uint Last) : TableEdit;
public sealed record MoveEdit(uint From, uint To) : TableEdit;
public sealed record ResizeEdit(uint Frames) : TableEdit;
public sealed record NormalizeEdit(bool Each) : TableEdit;
/// <summary>Frames First to Last brought toward a slope of Slope dB an
/// octave, each harmonic measured against it over Width octaves about it
/// and moved Amount of the way, from 0 to 1.</summary>
public sealed record FlattenEdit(uint First, uint Last, double Slope, double Amount, double Width) : TableEdit;
/// <summary>The patch played as Serum resamples it, one key held at a
/// rate where its period is a frame, so many frames a period each: Length
/// in minims with TempoSync, at F0, and in seconds without; with a
/// pre-roll, the patch first runs that many seconds in silence, so that
/// what runs freely is met where it has got to; brought to full scale as
/// Normalize says.</summary>
public sealed record ResampleEdit(
    double Length,
    bool TempoSync,
    uint Frames,
    float Velocity,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] double? PreRoll = null,
    ResampleNormalize Normalize = ResampleNormalize.Table) : TableEdit;
/// <summary>A WAV file cut into periods, a frame to each: its period
/// from Hertz, or found where there is none.</summary>
public sealed record SliceEdit(
    string Path,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] double? Hertz,
    uint Frames) : TableEdit;
/// <summary>A filter or shaper table's table from a WAV file, so many
/// frames of it, sliced as asked.</summary>
public sealed record ImportEdit(string Path, Slicing Slicing, uint Frames,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] double? Hertz = null,
    uint Window = 4096) : TableEdit;
/// <summary>The table called something else, its frames as they are.</summary>
public sealed record RenameEdit(string Name) : TableEdit;
public sealed record UndoEdit : TableEdit;

/// <summary>A WAV file read by the plugin into a sampler, newly chosen.</summary>
public sealed record LoadSample(uint Module, string Path) : Command;
/// <summary>A sample's audio, decoded here, for a sampler: newly chosen
/// where Fresh, taking its root key and loop from Root and Looped; or the
/// sample the module has, found again, its settings kept. Data is the
/// channels in turn, each its frames as 32-bit floats, little-endian, in
/// base64; Looped is the loop's first frame and the frame after its last.</summary>
public sealed record SupplySample(
    uint Module, string Name, string? Absolute, string? Relative, bool Fresh,
    double Rate, uint Channels, string Data, byte? Root, IReadOnlyList<ulong>? Looped) : Command;
public sealed record SetCombines(uint Connection, Combines Combines) : Command;
public sealed record SetDelayed(uint Connection, bool Delayed) : Command;
public sealed record SetVoicing(uint Module, Voicing Voicing) : Command;
/// <summary>Keys played on the instance, each so many seconds after the
/// audio thread takes the request up; a velocity of null releases.</summary>
public sealed record Play(IReadOnlyList<PlayedNote> Notes) : Command;
public sealed record StopNotes : Command;
/// <summary>A key going down or up at a time, or, with Pedal given, the
/// sustain pedal going down (true) or coming up (false) then, the key and
/// velocity not read.</summary>
public sealed record PlayedNote(
    double Seconds,
    byte Key,
    float? Velocity,
    [property: JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)] bool? Pedal = null);

/// <summary>What a client, such as the command line, sends on the
/// controller's second socket.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "type")]
[JsonDerivedType(typeof(ClientHello), "client_hello")]
[JsonDerivedType(typeof(ClientRequest), "request")]
public abstract record FromClient;

public sealed record ClientHello(uint Protocol) : FromClient;

/// <summary>A request for one instance, named as its hello named it.</summary>
public sealed record ClientRequest(string Instance, ulong Id, Command Command) : FromClient;

/// <summary>What the controller sends a client.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "type")]
[JsonDerivedType(typeof(InstanceList), "instances")]
[JsonDerivedType(typeof(ClientReply), "reply")]
[JsonDerivedType(typeof(ClientRefused), "refused")]
public abstract record ToClient;

/// <summary>Every instance connected, in answer to a client's hello.</summary>
public sealed record InstanceList(IReadOnlyList<ConnectedInstance> Instances) : ToClient;

/// <summary>An instance as a client sees it: the name its hello gave it,
/// what the controller calls it, its patch, and how it last said it was
/// running.</summary>
public sealed record ConnectedInstance(string Instance, string Name, PatchMessage Patch, Info? Info);

/// <summary>What became of a client's request, with the patch after it.</summary>
public sealed record ClientReply(string Instance, Reply Reply, PatchMessage Patch) : ToClient;

public sealed record ClientRefused(string Error) : ToClient;

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(FromPlugin))]
[JsonSerializable(typeof(FromController))]
[JsonSerializable(typeof(FromClient))]
[JsonSerializable(typeof(ToClient))]
public sealed partial class ProtocolJsonContext : JsonSerializerContext
{
}

/// <summary>Framing: four bytes of length, little-endian, then UTF-8 JSON.</summary>
public static class Framing
{
    /// <summary>The protocol's version.</summary>
    public const uint Version = 68;

    /// <summary>The longest frame either side sends: a sample's audio goes
    /// in one.</summary>
    public const int MostFrame = 256 * 1024 * 1024;

    /// <summary>Where the controller listens.</summary>
    public static string SocketPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CalmSynth", "controller.sock");

    /// <summary>Where the controller listens for clients, such as the
    /// command line.</summary>
    public static string ClientSocketPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CalmSynth", "client.sock");

    public static byte[] Frame(ToClient message) =>
        Framed(JsonSerializer.SerializeToUtf8Bytes(message, ProtocolJsonContext.Default.ToClient));

    private static byte[] Framed(byte[] json)
    {
        var framed = new byte[4 + json.Length];
        BinaryPrimitives.WriteUInt32LittleEndian(framed, (uint)json.Length);
        json.CopyTo(framed, 4);
        return framed;
    }

    public static byte[] Frame(FromController message) =>
        Framed(JsonSerializer.SerializeToUtf8Bytes(message, ProtocolJsonContext.Default.FromController));
}

/// <summary>Takes bytes as they arrive, in pieces of any size, and gives
/// back whole messages from a plugin.</summary>
public sealed class Frames
{
    private readonly List<byte> _buffer = [];

    public void Push(ReadOnlySpan<byte> bytes)
    {
        foreach (var b in bytes)
            _buffer.Add(b);
    }

    /// <summary>The next whole message, if one has arrived. Throws on a
    /// frame too long, or one that is not a message.</summary>
    public FromPlugin? Next() =>
        Body() is { } body
            ? JsonSerializer.Deserialize(body, ProtocolJsonContext.Default.FromPlugin)
              ?? throw new InvalidDataException("a frame is not a message")
            : null;

    /// <summary>The next whole message from a client, as <see cref="Next"/>.</summary>
    public FromClient? NextFromClient() =>
        Body() is { } body
            ? JsonSerializer.Deserialize(body, ProtocolJsonContext.Default.FromClient)
              ?? throw new InvalidDataException("a frame is not a message")
            : null;

    private byte[]? Body()
    {
        if (_buffer.Count < 4)
            return null;
        Span<byte> header = stackalloc byte[4];
        for (var i = 0; i < 4; i++)
            header[i] = _buffer[i];
        var length = BinaryPrimitives.ReadUInt32LittleEndian(header);
        if (length > Framing.MostFrame)
            throw new InvalidDataException($"a frame of {length} bytes is too long");
        if (_buffer.Count < 4 + (int)length)
            return null;
        var body = _buffer.GetRange(4, (int)length).ToArray();
        _buffer.RemoveRange(0, 4 + (int)length);
        return body;
    }
}
