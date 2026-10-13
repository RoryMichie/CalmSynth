using System.Globalization;
using Lightspeed.Core;
using Lightspeed.Files;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>One instance's patch as the controller shows it, and what the
/// user's gestures ask of it: the tree's nodes, what is open, and which
/// connections were last followed.</summary>
internal sealed partial class PatchView(
    SruiApp app, Func<FromController, bool> send, IReadOnlyList<Kind> catalogue,
    FileDialogs? files, CommandBindings? bindings, CalmSynthSettings settings,
    Func<string, Srui.Audio.DecodedAudio> decode)
{
    private Dictionary<string, PatchNode> _nodes = [];
    // What the part of this class in another file reaches the constructor's by.
    private SruiApp App => app;
    private CalmSynthSettings Settings => settings;
    private FileDialogs? Files => files;
    private readonly List<PatchNode> _roots = [];
    private readonly Dictionary<uint, long> _followed = [];
    private long _follows;
    private ulong _requests;
    /// <summary>The request that saves the patch, until its reply: the
    /// one outcome no widget shows, so it is said.</summary>
    private ulong? _saving;
    /// <summary>The request that loads a patch, until its reply; and
    /// whether the next patch is a loaded one, whose modules are numbered
    /// afresh, so nothing is kept of the tree before it.</summary>
    private ulong? _loading;
    private bool _fresh;
    /// <summary>A load by the next or previous patch, until its reply; the
    /// file stepped to while it was loading, loaded after it in place of
    /// any between; and whether the next patch is a stepped one, whose
    /// name was said as the key was pressed, so the tree is not read.</summary>
    private ulong? _stepping;
    private (string Path, int Voice)? _stepNext;
    private bool _stepped;
    /// <summary>Whether the patch has changed since it was last saved,
    /// opened, or initialized, which initializing asks about.</summary>
    private bool _unsaved;
    /// <summary>The request that sets or resets the init patch, until its
    /// reply, with what to say of it.</summary>
    private (ulong Request, string Said)? _initPatch;
    /// <summary>A mute or a solo, until the patch after its reply: the
    /// request, what to say of it, and the modules silenced before it, so
    /// that those it silences are named; and whether its reply has come.</summary>
    private (ulong Request, string Lead, HashSet<uint> Before)? _silencing;
    private bool _silencingAnswered;
    /// <summary>Whether the reading is held from a dialog closing until
    /// the patch that answers it puts the cursor where the player is
    /// going: otherwise the tree reads the module they were on, and then
    /// the one they are taken to.</summary>
    private bool _held;
    /// <summary>The last request the reading is held for, and whether its
    /// reply has come: the patch after that reply releases it.</summary>
    private ulong? _heldFor;
    private bool _answered;
    /// <summary>The ends of a connection just asked for, the side of its
    /// input, and the links there were before it: when a modulation
    /// appears between them, its dialog opens. An insert before a
    /// parameter asks for one too (Rory, 2 October 2026), from the module
    /// it makes, which is not known until its reply.</summary>
    private (End? From, End To, Side Side, HashSet<uint> Before)? _asking;
    /// <summary>A patch being read from a file to choose modules of, until
    /// its reply: the request, the file, and what is done with the names
    /// chosen, and the names to check at first.</summary>
    private (ulong Request, string Path, Action<IReadOnlyList<string>> Done, IReadOnlyList<string> Checked)? _choosing;
    /// <summary>An insert from a patch, until its reply: the request, the
    /// file and the names, kept among the recent where it succeeds, and the
    /// recent entry it was made from, forgotten where it no longer can be.</summary>
    private (ulong Request, string Path, IReadOnlyList<string> Names, RecentGraft? From)? _grafting;
    /// <summary>After an insert from a patch before a parameter: the input,
    /// and the connections there before, so that each modulation made is
    /// asked about in turn.</summary>
    private (End To, HashSet<uint> Before)? _askingAll;
    /// <summary>What an insert from a patch said, to be said once the
    /// player is on the new module.</summary>
    private string? _toSay;
    /// <summary>For the tests, which have no file browser: the patch file
    /// that "From a patch" takes, without asking.</summary>
    internal static string? TestPatchPath;

    /// <summary>The Serum preset the browser gives, for tests.</summary>
    internal static string? TestPresetPath;
    /// <summary>The DX7 sysex the browser gives, for tests.</summary>
    internal static string? TestSysexPath;
    /// <summary>The links as last built.</summary>
    private List<PatchLink> _links = [];
    private Patch? _patch;
    private PatchTree? _tree;
    /// <summary>Where the cursor goes when the next patch arrives: the
    /// module an insert made, or where to stand after a delete.</summary>
    private string? _landing;
    /// <summary>Values nudged and sent, by node, until a patch shows
    /// them: a nudge before the patch comes back counts from here.</summary>
    private readonly Dictionary<string, double> _nudged = [];
    /// <summary>Where the host has each macro, by its number from 1, from 0
    /// to 1, as the plugin last said; a macro not here is at 0.</summary>
    private readonly Dictionary<uint, float> _macros = [];
    /// <summary>Macros the player set and has not yet heard back, whose
    /// arrival is said as a nudged rest's is; the host's moves are not.</summary>
    private readonly HashSet<uint> _macrosSet = [];
    /// <summary>The port a Shift press started a connection from.</summary>
    private PatchNode? _from;
    /// <summary>The module a Shift press was on, where it started nothing:
    /// said only if the player then goes elsewhere with Shift held, as
    /// Shift on a module is pressed for other things, Shift and Tab
    /// among them.</summary>
    private PatchNode? _pressedOn;

    public IReadOnlyList<PatchNode> Roots => _roots;

    /// <summary>The patch as it last came, or null before the first.</summary>
    public Patch? Patch => _patch;

    /// <summary>What the instance is called until the patch names it.</summary>
    private string _unnamed = "";

    /// <summary>The tree over this patch, named for its instance: by the
    /// patch where the player has named it, and <paramref name="name"/>
    /// until then.</summary>
    public PatchTree MakeTree(IWidgetContainer parent, string name)
    {
        _unnamed = name;
        _tree = new PatchTree(parent, _patch?.Name ?? name, this, bindings);
        // On the note, the first module, and not the velocity add above it.
        if (_roots.Count > FirstLanding)
            _tree.SelectNode(_roots[FirstLanding]);
        AddCommands(_tree.Commands);
        AddFlowCommands(_tree.Commands);
        SendFolders();
        return _tree;
    }

    /// <summary>Tells the plugin where wavetables and samples are kept, for
    /// the host's parameters that choose among them: at the start, and
    /// whenever a folder changes; nothing where neither is known.</summary>
    private void SendFolders()
    {
        if (settings.WavetableFolder is null && settings.SampleFolder is null)
            return;
        send(new Request(++_requests, new SetFolders(settings.WavetableFolder, settings.SampleFolder)));
    }

    /// <summary>How the instance is running, as it last said.</summary>
    private Info? _info;

    /// <summary>Whether the instance fell further behind in its last second
    /// than a driver's buffers cover.</summary>
    private bool _over;

    /// <summary>How far behind an instance may fall before it is said, in
    /// seconds. A slow block that the quick ones after it make up is covered
    /// by the audio a driver holds ahead and is never heard; lateness that
    /// piles up past this is more than most drivers hold.</summary>
    public const float MostDebt = 0.010f;

    /// <summary>The instance says how it is running, once a second. Falling
    /// behind by more than <see cref="MostDebt"/> is said, without being
    /// asked for: once when it first happens, and not again until a second
    /// has passed without it, so that a patch too heavy for the machine is
    /// not said every second.</summary>
    public void Inform(Info info)
    {
        _info = info;
        var over = info.WorstDebt > MostDebt;
        if (over && !_over)
            app.Announce(OverLine(_tree?.Name ?? _patch?.Name, info));
        _over = over;
    }

    /// <summary>What is said of falling behind: how far, and where in the
    /// sound the worst block fell, from the first of the voices then
    /// sounding, with how many there were.</summary>
    public static string OverLine(string? name, Info info)
    {
        var behind = (1000 * info.WorstDebt).ToString("0", CultureInfo.InvariantCulture);
        var where = info.WorstAfter is { } after
            ? $", {after.ToString("0.##", CultureInfo.InvariantCulture)} seconds into the sound, "
              + (info.WorstSounding == 1 ? "1 voice" : $"{info.WorstSounding} voices")
            : ", with nothing sounding";
        var named = string.IsNullOrEmpty(name) ? "" : $"{name}: ";
        return $"{named}fell {behind} milliseconds behind{where}.";
    }

    /// <summary>What the instance last said of how it runs, a line to a
    /// fact, the numbers first, and then who the patch is credited to and
    /// what it is: "description", then its lines, or "no description".</summary>
    public static IReadOnlyList<string> InfoLines(Info info, Patch? patch)
    {
        static string Percent(float share) => (100 * share).ToString("0.#", CultureInfo.InvariantCulture);
        var pool = !info.ThreadPool
            ? "no thread pool from the host"
            : info.Tasks == 1 ? "thread pool, 1 task" : $"thread pool, {info.Tasks} tasks";
        IReadOnlyList<string> described = patch?.Description is { } description
            ? ["description", .. description.Split('\n')]
            : ["no description"];
        return
        [
            $"load {Percent(info.Load)} percent, worst block {Percent(info.WorstLoad)}",
            $"behind at most {(1000 * info.WorstDebt).ToString("0.#", CultureInfo.InvariantCulture)} milliseconds",
            pool,
            $"{info.Sounding} of {info.Voices} voices sounding",
            $"memory {(info.Memory / 1048576.0).ToString("0.0", CultureInfo.InvariantCulture)} megabytes",
            $"{info.SampleRate.ToString("0", CultureInfo.InvariantCulture)} hertz, blocks up to {info.LargestBlock} samples",
            $"latency {info.Latency} samples",
            $"{info.Blocks} blocks in the last second",
            info.Host == "" ? "host unnamed" : $"host {info.Host}",
            (patch?.Author, patch?.AuthorTag) switch
            {
                ({ } author, { } tag) => $"author {author}, tag {tag}",
                ({ } author, null) => $"author {author}",
                (null, { } tag) => $"author's tag {tag}",
                _ => "no author",
            },
            .. described,
        ];
    }

    private void ShowInfo()
    {
        if (_info is not { } info)
        {
            app.Announce("The instance hasn't said how it runs yet.");
            return;
        }
        var dialog = app.OpenDialog();
        var list = new ListBox(dialog, "Instance information", InfoLines(info, _patch));
        list.Focus();
        dialog.AnnounceOpened();
    }

    public void RemoveTree()
    {
        _tree?.Remove();
        _tree = null;
    }

    // ── The wavetable editor ──

    /// <summary>The wavetable editor, while it is open.</summary>
    private WavetableEditor? _editor;

    /// <summary>The request that reads a table for the editor to open
    /// with, and the module it is of, until its reply: the editor opens
    /// once there is a table to show, so that it is heard once, whole.</summary>
    private (ulong Request, uint Module)? _opening;

    /// <summary>The formulas last typed in the editor.</summary>
    private readonly TableMemory _tableMemory = new();

    /// <summary>Whether the node is in a module that has a wavetable.</summary>
    private bool HasTable(PatchNode node) =>
        _patch?.Modules.FirstOrDefault(m => m.Id == TableModule(node)) is { } module
        && module.Settings.Any(setting => setting.Value is TableValue);

    private void EditWavetable()
    {
        if (Cursor is not { } node || !HasTable(node))
            return;
        var module = TableModule(node);
        if (Send(new ReadTable(module, 1)))
            _opening = (_requests, module);
    }

    private void OpenEditor(uint module, TableReading table)
    {
        _editor = new WavetableEditor(
            app,
            command => send(new Request(++_requests, command)) ? _requests : null,
            () => _patch?.Modules.FirstOrDefault(m => m.Id == module),
            module, table, files, bindings, settings, _tableMemory);
        _editor.Closed += () => _editor = null;
    }

    // ── What the plugin says ──

    public void Apply(Patch patch, bool unsaved = false)
    {
        var first = _patch is null;
        _patch = patch;
        _unsaved = unsaved;
        // A nudge is heard as the value it came to, and not the whole line.
        var cursor = _tree?.SelectedNode;
        var nudged = cursor is not null && _nudged.ContainsKey(cursor.Key);
        var before = cursor?.Value;
        // A stepped patch was named as the key was pressed; one stepped past is not heard at all.
        var passed = _fresh && _stepping is not null;
        if (_fresh && (_stepped || passed))
            app.Quiet();
        if (_fresh)
        {
            _nodes = [];
            _followed.Clear();
            _nudged.Clear();
            // A patch loaded is numbered afresh: nothing chosen for fitting is kept.
            _picks.Clear();
        }
        if (InFlow is { } inFlow)
        {
            if (patch.Modules.FirstOrDefault(m => m.Id == inFlow && m.Kind == "flow") is not { } flow)
            {
                FlowGone?.Invoke();
                return;
            }
            if (_tree is { } flowTree && $"{flow.Name} in {patch.Name ?? _unnamed}" is var flowName && flowTree.Name != flowName)
                flowTree.Name = flowName;
        }
        else if (_tree is { } tree && (patch.Name ?? _unnamed) is var name && tree.Name != name)
            tree.Name = name;
        // A mute or a solo is said as what it did, not as the line it changed.
        string? silencing = null;
        if (_silencing is var (_, lead, silencedBefore) && _silencingAnswered)
        {
            _silencing = null;
            _silencingAnswered = false;
            var newly = patch.Modules.Where(m => m.Silenced && !silencedBefore.Contains(m.Id)).Select(m => m.Name).ToList();
            silencing = newly.Count == 0 ? lead : $"{lead.TrimEnd('.')}; silenced {Listed(newly)}.";
            _tree?.Suppress();
        }
        else if ((_fresh || first) && SilencingOnOpening(patch) is { } opening)
            _toSay = _toSay is null ? opening : $"{_toSay} {opening}";
        Build();
        if (_pinning)
        {
            _pinning = false;
            _tree?.Suppress();
        }
        if (silencing is not null)
            app.Announce(silencing);
        if (nudged && cursor!.Value != before && cursor.Said is { } said && _tree is { } nudging)
        {
            nudging.Suppress();
            app.Announce(said);
        }
        // On the note, the first module, and not the velocity add above it:
        // for the first patch and for one loaded.
        if ((_fresh || first) && _roots.Count > FirstLanding)
            _tree?.SelectNode(_roots[FirstLanding]);
        else if (_landing is { } key && _nodes.TryGetValue(key, out var node))
            _tree?.SelectNode(node);
        // A cursor whose node has gone would be re-seated on the first root,
        // the velocity add: on the note instead.
        else if (cursor is not null && !_nodes.ContainsKey(cursor.Key) && _roots.Count > FirstLanding)
            _tree?.SelectNode(_roots[FirstLanding]);
        _landing = null;
        if (_fresh)
            _stepped = false;
        _fresh = false;
        if (passed)
            _toSay = null;
        if (_answered)
            Release();
        if (_asking is ({ } from, var to, var side, var existed))
        {
            _asking = null;
            if (_links.FirstOrDefault(l => l.From == from && l.To == to && l.Side == side && l.Modulation is not null
                                           && !existed.Contains(l.Connection)) is { Modulation: { } made } link)
                AskRange(link, made);
        }
        if (_askingAll is var (target, existing))
        {
            _askingAll = null;
            AskRanges(new Queue<PatchLink>(_links.Where(l => l.To == target && l.Modulation is not null
                                                             && !existing.Contains(l.Connection))));
        }
        // Said before the new module is read, as every announcement is, and neither cut short.
        if (_toSay is { } toSay)
        {
            _toSay = null;
            app.Announce(toSay);
        }
        SupplyMissing(patch);
        _editor?.Patched();
    }

    /// <summary>Macros the host or the controller moved: their lines change
    /// and nothing is said, as for rests.</summary>
    public void MoveMacros(IReadOnlyList<MacroValue> macros)
    {
        var mine = false;
        foreach (var moved in macros)
        {
            _macros[moved.Number] = moved.Value;
            mine |= _macrosSet.Remove(moved.Number);
        }
        if (_patch is null)
            return;
        // Said as its value alone where the player set it, as a nudged rest
        // is, and not at all where the host moved it.
        var cursor = _tree?.SelectedNode;
        var before = cursor?.Value;
        _tree?.Suppress();
        Build();
        if (mine && cursor is { Part: Part.MacroValue, Said: { } said } && cursor.Value != before)
        {
            _tree?.Suppress();
            app.Announce(said);
        }
    }

    /// <summary>A macro module's number, from 1, and whether its range is
    /// -1 to 1; null for any other module.</summary>
    private static (uint Number, bool Bipolar)? MacroOf(Module module)
    {
        if (module.Kind != "macro"
            || module.Settings.FirstOrDefault(s => s.Name == "macro")?.Value is not WholeValue number)
            return null;
        var bipolar = module.Settings.FirstOrDefault(s => s.Name == "range")?.Value is ChoiceValue { Chosen: 1 };
        return ((uint)number.Value, bipolar);
    }

    /// <summary>A macro as its module gives it out: 2 v - 1 for -1 to 1.</summary>
    private double Heard(uint number, bool bipolar)
    {
        var host = (double)_macros.GetValueOrDefault(number);
        return Math.Round(bipolar ? 2 * host - 1 : host, 6);
    }

    /// <summary>Sets a macro from what its module is to give out.</summary>
    private SetMacro MacroAt(uint number, bool bipolar, double heard)
    {
        _macrosSet.Add(number);
        return new(number, (float)(bipolar ? (heard + 1) / 2 : heard));
    }

    /// <summary>Rests the host moved: the patch is as it was but for them,
    /// so their lines change and nothing is said, a lane moving a rest
    /// being no news each time it does.</summary>
    public void MoveRests(IReadOnlyList<RestMoved> rests)
    {
        if (_patch is not { } patch)
            return;
        var modules = patch.Modules.ToList();
        foreach (var moved in rests)
        {
            var at = modules.FindIndex(module => module.Id == moved.Module);
            if (at < 0 || moved.Port >= modules[at].Inputs.Count)
                continue;
            var inputs = modules[at].Inputs.ToList();
            inputs[(int)moved.Port] = inputs[(int)moved.Port] with { Rest = moved.Value };
            modules[at] = modules[at] with { Inputs = inputs };
        }
        _patch = patch with { Modules = modules };
        _tree?.Suppress();
        Build();
    }

    public void Replied(Reply reply)
    {
        // The wavetable editor's own requests are its to hear of.
        if (_editor is { } editor && editor.Replied(reply))
            return;
        if (_opening is var (request, module) && reply.Id == request)
        {
            _opening = null;
            if (reply.Error is { } refused)
                app.Announce(refused);
            else if (reply.Table is { } table)
                OpenEditor(module, table);
            return;
        }
        if (_choosing is var (reading, path, chosen, ticked) && reply.Id == reading)
        {
            _choosing = null;
            if (reply.Error is { } unread)
                app.Announce(unread);
            else if (reply.Read is { } other)
                ChooseModules(other, Path.GetFileNameWithoutExtension(path), chosen, ticked);
            DoneReading();
            return;
        }
        // A recent entry whose file or modules have gone is forgotten, and that is said.
        var forgotten = FlowReplied(reply);
        if (_grafting is var (grafting, from, names, recent) && reply.Id == grafting)
        {
            _grafting = null;
            if (reply.Error is null)
                RecentFromPatches.Record(from, names);
            else if (recent is not null && (!File.Exists(recent.Path)
                     || reply.Error.StartsWith("that patch has no module called", StringComparison.Ordinal)))
            {
                RecentFromPatches.Forget(recent);
                forgotten = true;
            }
        }
        if (reply.Said is { Count: > 0 } lines && reply.Error is null)
            _toSay = string.Join(" ", lines);
        if (reply.Id == _heldFor)
            _answered = true;
        if (_silencing?.Request == reply.Id)
        {
            if (reply.Error is null)
                _silencingAnswered = true;
            else
                _silencing = null;
        }
        if (reply.Error is { } error)
        {
            _landing = null;
            _nudged.Clear();
            _asking = null;
            Release();
            app.Announce(forgotten ? $"{error.TrimEnd('.')}. Entry removed." : error);
        }
        else if (reply.Made is { } made)
        {
            _landing = $"m{made}";
            if (_asking is { From: null } asking)
                _asking = asking with { From = new End(made, 0) };
        }
        else if (reply.Id == _saving)
        {
            app.Announce("Saved.");
        }
        else if (_initPatch is var (initRequest, initSaid) && reply.Id == initRequest)
        {
            app.Announce(initSaid);
        }
        else if (reply.Id == _rendering)
        {
            app.Announce("Rendered.");
        }
        else if (_removing is var (removing, said) && reply.Id == removing)
        {
            app.Announce(said);
        }
        if (_removing?.Request == reply.Id)
            _removing = null;
        if (reply.Id == _saving)
            _saving = null;
        if (_initPatch?.Request == reply.Id)
            _initPatch = null;
        if (reply.Id == _rendering)
            _rendering = null;
        if (reply.Id == _loading)
        {
            _fresh = reply.Error is null;
            _loading = null;
        }
        if (reply.Id == _stepping)
        {
            _stepping = null;
            _stepped = reply.Error is null;
            if (_stepNext is var (next, voice))
            {
                // Stepped past while it loaded: its report is not said, and the newest is loaded.
                _stepNext = null;
                _toSay = null;
                LoadStepped(next, voice);
            }
        }
    }

    // ── Muting and soloing ──

    /// <summary>What a module's line says after its name of its bypass,
    /// mute, and solo: bypassed, then muted, soloed, both, or silenced by
    /// another's.</summary>
    private static string Silencing(Module module) => (module.Bypassed ? ", bypassed" : "") + Silenced(module);

    private static string Silenced(Module module) => (module.Muted, module.Soloed, module.Silenced) switch
    {
        (true, true, _) => ", muted, soloed",
        (true, false, _) => ", muted",
        (false, true, _) => ", soloed",
        (false, false, true) => ", silenced",
        _ => "",
    };

    /// <summary>Names joined as a reader hears a list: "VA1", "VA1 and
    /// noise1", "VA1, VA2, and noise1".</summary>
    private static string Listed(IReadOnlyList<string> names) => names.Count switch
    {
        0 => "",
        1 => names[0],
        2 => $"{names[0]} and {names[1]}",
        _ => string.Join(", ", names.Take(names.Count - 1)) + ", and " + names[^1],
    };

    /// <summary>The module under the cursor, for a mute or a solo, or why
    /// there is none: a connection belongs to the module it is listed
    /// under, and is not it.</summary>
    private Module? SilencingTarget(string verb)
    {
        if (Cursor is { Part: not Part.Connection } node && ModuleOf(node) is { } module)
            return module;
        app.Announce($"Can only {verb} a module.");
        return null;
    }

    /// <summary>Sends a mute or a solo, to be said once the patch after it
    /// shows what it silenced: `lead`, and the modules newly silenced.</summary>
    private void SendSilencing(Command command, string lead)
    {
        var before = _patch?.Modules.Where(m => m.Silenced).Select(m => m.Id).ToHashSet() ?? [];
        if (Send(command))
            _silencing = (_requests, lead, before);
    }

    /// <summary>What a patch opened has muted, soloed, and bypassed, to be
    /// said as it opens, so that a patch saved soloed is not a puzzle of
    /// silence.</summary>
    private static string? SilencingOnOpening(Patch patch)
    {
        var soloed = patch.Modules.Where(m => m.Soloed).Select(m => m.Name).ToList();
        var muted = patch.Modules.Where(m => m.Muted).Select(m => m.Name).ToList();
        var bypassed = patch.Modules.Where(m => m.Bypassed).Select(m => m.Name).ToList();
        var parts = new List<string>();
        if (soloed.Count > 0)
            parts.Add($"{Listed(soloed)} soloed");
        if (muted.Count > 0)
            parts.Add($"{Listed(muted)} muted");
        if (bypassed.Count > 0)
            parts.Add($"{Listed(bypassed)} bypassed");
        return parts.Count == 0 ? null : string.Join("; ", parts) + ".";
    }

    // ── Building the tree ──

    private static string Number(double value) => value.ToString("0.####", CultureInfo.InvariantCulture);

    /// <summary>A number and its unit, which is singular at one either
    /// way: "1 semitone", "-1 cycle", "1 Hz".</summary>
    private static string WithUnit(double value, string unit)
    {
        if (unit.Length == 0)
            return Number(value);
        if (Math.Abs(value) == 1 && unit.Length > 1 && unit.EndsWith('s'))
            unit = unit[..^1];
        return $"{Number(value)} {unit}";
    }

    /// <summary>What a pair comes to at middle C: its ends are at A0 and C8,
    /// keys 21 and 108, and a key between takes the geometric line where
    /// both ends are above nothing, and the straight line otherwise and for
    /// decibels, which are a logarithm already. The instrument kit's rule
    /// (docs/modules/kits/instrument-kit.md, section 4), kept here beside it.</summary>
    internal static double AtMiddleC(double bass, double treble, string unit)
    {
        const double along = (60.0 - 21.0) / (108.0 - 21.0);
        var at = unit != "dB" && bass > 0 && treble > 0
            ? bass * Math.Pow(treble / bass, along)
            : bass + (treble - bass) * along;
        // To three figures: it is worked out, not set, and is heard to place
        // the pair, where its ends are heard exactly.
        if (at == 0 || !double.IsFinite(at))
            return 0;
        var scale = Math.Pow(10, 2 - Math.Floor(Math.Log10(Math.Abs(at))));
        return Math.Round(at * scale) / scale;
    }

    private void Build()
    {
        if (_patch is not { } patch)
            return;
        var modules = patch.Modules.ToDictionary(module => module.Id);
        var into = patch.Connections.ToLookup(c => (c.To.Module, c.To.Port));
        var outOf = patch.Connections.ToLookup(c => (c.From.Module, c.From.Port));

        // A modulation between one source and one input is shown as one
        // connection between them; any other is a module like the rest. One
        // that hears another modulation, or is heard by one as its signal,
        // is a module too: each end of a connection shown is a port shown.
        bool Modulates(uint id) => modules.TryGetValue(id, out var module) && module.Modulation;
        var links = new List<PatchLink>();
        var through = new Dictionary<uint, PatchLink>();
        foreach (var module in patch.Modules.Where(m => m.Modulation))
        {
            var signal = into[(module.Id, 0u)].ToList();
            var onward = outOf[(module.Id, 0u)].ToList();
            if (signal.Count != 1 || onward.Count != 1 || module.Inputs.Count < 3
                || Modulates(signal[0].From.Module)
                || (Modulates(onward[0].To.Module) && onward[0].To.Port == 0))
                continue;
            var link = new PatchLink(
                onward[0].Id, signal[0].From, onward[0].To, onward[0].Combines, onward[0].Delayed,
                module.Id, module.Inputs[1].Rest, module.Inputs[2].Rest, onward[0].Side);
            through[module.Id] = link;
            links.Add(link);
        }
        // Modulations that move one another's ends round in a ring have no
        // input to be listed under: the first found on the way to one is
        // a module, and the rest are then listed under it.
        foreach (var id in through.Keys.ToList())
        {
            var (at, steps) = (id, 0);
            while (through.TryGetValue(at, out var next) && steps <= through.Count)
                (at, steps) = (next.To.Module, steps + 1);
            if (steps > through.Count)
            {
                links.Remove(through[id]);
                through.Remove(id);
            }
        }
        _links = links;
        // The rest are as they are. One into a minimum or maximum of a
        // modulation shown as a connection is kept, as that modulation's.
        links.InsertRange(0, patch.Connections
            .Where(c => !through.ContainsKey(c.From.Module) && (!through.ContainsKey(c.To.Module) || c.To.Port != 0))
            .Select(c => new PatchLink(c.Id, c.From, c.To, c.Combines, c.Delayed, null, 0, 0, c.Side)));

        string Called(End end, bool input)
        {
            if (!modules.TryGetValue(end.Module, out var module))
                return $"module {end.Module}";
            // A control seen from outside its flow is the flow's, by its label.
            if (module.Face is { } face && module.Flow != InFlow && end.Port == 0
                && modules.TryGetValue(module.Flow!.Value, out var flow))
                return $"{flow.Name} {face.Label}";
            var ports = input ? module.Inputs.Select(i => i.Name).ToList() : module.Outputs.Select(o => o.Name).ToList();
            return ports.Count > 1 && end.Port < ports.Count ? $"{module.Name} {ports[(int)end.Port]}" : module.Name;
        }

        // The minimum or maximum of a modulation shown as a connection.
        string EndName(End end) => end.Port == 1 ? "minimum" : "maximum";

        // What a connection arrives at, from its output's side: an input, a
        // side of one, or an end of the modulation between two others.
        string Target(PatchLink link)
        {
            if (through.TryGetValue(link.To.Module, out var moved))
                return $"{EndName(link.To)} of {Called(moved.From, input: false)} to {Target(moved)}";
            var text = Called(link.To, input: true);
            return link.Side switch
            {
                Side.Left => text + " left",
                Side.Right => text + " right",
                _ => text,
            };
        }

        // The units a connection's numbers are in: its input's, or for one
        // into a modulation's minimum or maximum, those of what that moves.
        string UnitOf(End to) =>
            through.TryGetValue(to.Module, out var moved) ? UnitOf(moved.To)
            : modules.TryGetValue(to.Module, out var target) && to.Port < target.Inputs.Count
                ? target.Inputs[(int)to.Port].Unit
            : "";

        // The key of the node a connection is listed under at its input:
        // the input's, or its side's; and for one into a modulation's
        // minimum or maximum, where that modulation is listed.
        string HomeKey(PatchLink link)
        {
            if (through.TryGetValue(link.To.Module, out var moved))
                return HomeKey(moved);
            var key = $"m{link.To.Module}i{link.To.Port}";
            return link.Side switch
            {
                Side.Left => key + "L",
                Side.Right => key + "R",
                _ => key,
            };
        }

        string Describe(PatchLink link, bool underOutput)
        {
            var text = underOutput ? Target(link) : Called(link.From, input: false);
            // Beside the input of the modulation it moves, it says which, by
            // that one's modulator, and which end.
            if (!underOutput && through.TryGetValue(link.To.Module, out var moves))
                text += $" to {Called(moves.From, input: false)} {EndName(link.To)}";
            if (link.Modulation is not null)
            {
                // A multiplier is a plain number, whatever the input's unit.
                var unit = link.Combines == Combines.Adds ? UnitOf(link.To) : "";
                var how = link.Combines == Combines.Adds ? "adds" : "times";
                // A range: its unit is plural whatever its ends.
                var range = $"{Number(link.Minimum)} to {Number(link.Maximum)}";
                text += unit.Length == 0 ? $", {how} {range}" : $", {how} {range} {unit}";
            }
            else if (link.Combines == Combines.Multiplies)
            {
                text += ", multiplies";
            }
            if (link.Delayed)
                text += ", delayed";
            if (link.Modulation is { } modulation && modules.TryGetValue(modulation, out var pinned) && pinned.Pinned)
                text += ", pinned";
            // Into an input its module is not listening to, as it is set.
            if (modules.TryGetValue(link.To.Module, out var into) && link.To.Port < into.Inputs.Count
                && !into.Inputs[(int)link.To.Port].Used)
                text += ", not used";
            return text;
        }

        var kept = new Dictionary<string, PatchNode>();
        _exposedDescriptions.Clear();
        PatchNode Node(string key, Part part, uint module, string text)
        {
            if (!_nodes.TryGetValue(key, out var node))
                node = new PatchNode(key);
            node.Part = part;
            node.Module = module;
            // Typed letters find modules, ports, and settings: a connection
            // carries the name of the module it leads to, and landing on it
            // was taken for landing on the module (Rory, 30 September 2026).
            // The velocity add is skipped too, so that typing m finds an
            // MSEG and not it.
            node.SkipsTypeahead = part is Part.Connection or Part.Side or Part.VelocityAdd;
            if (node.Value != text)
                node.Value = text;
            MarkPick(node);
            node.Children.Clear();
            kept[key] = node;
            return node;
        }

        // The connections of an output, or of one side of an input or both,
        // those most lately followed first. After a modulation at an input
        // come the connections that move its minimum and maximum, and after
        // each of those its own.
        List<PatchNode> Connections(string portKey, Module module, uint port, bool output, Side side = Side.Both)
        {
            var mine = links
                .Where(l => output
                    ? l.From.Module == module.Id && l.From.Port == port
                    : l.To.Module == module.Id && l.To.Port == port && l.Side == side)
                .Select((link, order) => (link, order))
                .OrderByDescending(pair => _followed.GetValueOrDefault(pair.link.Connection))
                .ThenBy(pair => pair.order)
                .Select(pair => pair.link);
            var nodes = new List<PatchNode>();
            void Add(PatchLink link)
            {
                var node = Node($"{portKey}c{link.Connection}", Part.Connection, module.Id, Describe(link, output));
                node.Port = port;
                node.Link = link;
                node.Far = output
                    ? through.ContainsKey(link.To.Module) ? $"{HomeKey(link)}c{through[link.To.Module].Connection}" : HomeKey(link)
                    : $"m{link.From.Module}o{link.From.Port}";
                nodes.Add(node);
                if (output || link.Modulation is not { } modulation)
                    return;
                foreach (var moving in links.Where(l => l.To.Module == modulation).OrderBy(l => l.To.Port))
                    Add(moving);
            }
            foreach (var link in mine)
                Add(link);
            return nodes;
        }

        _roots.Clear();
        // First, and belonging to no module: what the instance adds to the
        // velocity of every note the host plays (Rory, 3 October 2026, for
        // testing from a keyboard whose velocity cannot be set).
        if (InFlow is null)
        {
            var add = Node("velocity-add", Part.VelocityAdd, NoModule, $"MIDI velocity add {patch.VelocityAdd}");
            add.Said = patch.VelocityAdd.ToString(CultureInfo.InvariantCulture);
            Arrived(add.Key, patch.VelocityAdd);
            _roots.Add(add);
        }
        // A module's line and everything inside it.
        PatchNode ModuleNode(Module module)
        {
            var root = Node($"m{module.Id}", Part.Module, module.Id, module.Name + Silencing(module) + (module.Pinned ? ", pinned" : ""));
            if (module.Kind == "flow")
            {
                FlowLines(root, module, patch, Node, Connections, ModuleNode);
                return root;
            }
            // Ports and settings in a category go under a node of it, after
            // the module's own, in the order the categories first appear
            // (Rory, 1 October 2026, for kits with many ports); inside it, a
            // name that begins with the category is spoken without it.
            var categories = new List<PatchNode>();
            List<PatchNode> Under(string category)
            {
                if (category.Length == 0)
                    return root.Children;
                var branch = categories.FirstOrDefault(c => c.Value == category);
                if (branch is null)
                {
                    branch = Node($"m{module.Id}g{category}", Part.Category, module.Id, category);
                    categories.Add(branch);
                }
                return branch.Children;
            }
            static string Within(string category, string name) =>
                category.Length > 0 && name.Length > category.Length + 1
                && name.StartsWith(category + " ", StringComparison.Ordinal)
                    ? name[(category.Length + 1)..]
                    : name;
            for (var i = 0; i < module.Outputs.Count; i++)
            {
                var output = module.Outputs[i];
                var key = $"m{module.Id}o{i}";
                var node = Node(key, Part.Output, module.Id, $"{Within(output.Category, output.Name)} out");
                node.Port = (uint)i;
                node.Children.AddRange(Connections(key, module, (uint)i, output: true));
                Under(output.Category).Add(node);
            }
            // A macro module's macro, where the host has it, as the module gives
            // it out, set and nudged as a rest is (Rory, 7 October 2026).
            if (MacroOf(module) is var (number, bipolar))
            {
                var heard = Heard(number, bipolar);
                var node = Node($"m{module.Id}value", Part.MacroValue, module.Id, $"value {Number(heard)}");
                node.Said = Number(heard);
                Arrived(node.Key, heard);
                root.Children.Add(node);
            }
            // A parameter with a bass end and a treble end, "bass hardness" and
            // "treble hardness" in one category, is one line, "hardness", saying
            // what it comes to at middle C, with its ends inside it as "bass" and
            // "treble" (Rory, 3 October 2026, for the instrument kit's pairs).
            var pairs = new Dictionary<string, PatchNode>();
            PatchNode? PairOf(Input input, string shown, out string end)
            {
                end = "";
                foreach (var (mine, other) in new[] { ("bass ", "treble "), ("treble ", "bass ") })
                {
                    if (input.Audio || !shown.StartsWith(mine, StringComparison.Ordinal) || shown.Length == mine.Length)
                        continue;
                    var what = shown[mine.Length..];
                    var twin = module.Inputs.FirstOrDefault(i => i.Used && !i.Audio && i.Category == input.Category
                        && Within(i.Category, i.Name) == other + what);
                    if (twin is null)
                        return null;
                    end = mine.TrimEnd();
                    var pairKey = $"{input.Category}/{what}";
                    if (!pairs.TryGetValue(pairKey, out var pair))
                    {
                        var (bass, treble) = mine == "bass " ? (input, twin) : (twin, input);
                        pair = Node($"m{module.Id}q{pairKey}", Part.Pair, module.Id,
                            $"{what} {WithUnit(AtMiddleC(bass.Rest, treble.Rest, input.Unit), input.Unit)} at C 4");
                        pairs[pairKey] = pair;
                        Under(input.Category).Add(pair);
                    }
                    return pair;
                }
                return null;
            }
            for (var i = 0; i < module.Inputs.Count; i++)
            {
                var input = module.Inputs[i];
                // Not listened to as the module is set: kept, and not shown.
                if (!input.Used)
                    continue;
                var key = $"m{module.Id}i{i}";
                var shown = Within(input.Category, input.Name);
                var pair = PairOf(input, shown, out var end);
                if (pair is not null)
                    shown = end;
                // A choice control's input is said as the option it rests on, wherever it is shown.
                var value = i == 0 && module.Face is { Kind: FaceKind.Choice, Options: { Count: > 0 } options }
                    ? options[Math.Clamp((int)Math.Round(input.Rest) - 1, 0, options.Count - 1)]
                    : WithUnit(input.Rest, input.Unit);
                var text = (input.Audio ? $"{shown} in" : $"{shown} {value}") + (input.Pinned ? ", pinned" : "");
                var node = Node(key, Part.Input, module.Id, text);
                node.Port = (uint)i;
                node.Said = input.Audio ? null : value;
                Arrived(key, input.Rest);
                node.Children.AddRange(Connections(key, module, (uint)i, output: false));
                // A parameter with two channels has its left and right inside
                // it, each a place to connect to that side alone (Rory, 30
                // September 2026); the rest is the input's, for both. An input
                // for sound shows them only where something is so connected.
                var sided = links.Any(l => l.To.Module == module.Id && l.To.Port == i && l.Side != Side.Both);
                if (input.Stereo && (!input.Audio || sided))
                    foreach (var side in new[] { Side.Left, Side.Right })
                    {
                        var sideKey = key + (side == Side.Left ? "L" : "R");
                        var branch = Node(sideKey, Part.Side, module.Id, side == Side.Left ? "left" : "right");
                        branch.Port = (uint)i;
                        branch.Side = side;
                        branch.Children.AddRange(Connections(sideKey, module, (uint)i, output: false, side));
                        node.Children.Add(branch);
                    }
                (pair?.Children ?? Under(input.Category)).Add(node);
            }
            if (!module.VoicingFixed)
                root.Children.Add(Node($"m{module.Id}v", Part.Voicing, module.Id, $"voicing {Spoken(module.Voicing)}"));
            foreach (var setting in module.Settings)
            {
                var node = Node($"m{module.Id}s{setting.Name}", Part.Setting, module.Id,
                    $"{Within(setting.Category, setting.Name)} {Spoken(setting.Value)}" + (setting.Pinned ? ", pinned" : ""));
                node.Setting = setting.Name;
                node.Said = setting.Value is WholeValue said ? Spoken(said) : null;
                if (setting.Value is WholeValue whole)
                    Arrived(node.Key, whole.Value);
                Under(setting.Category).Add(node);
            }
            root.Children.AddRange(categories);
            return root;
        }
        foreach (var module in Ordered(patch.Modules.Where(m => !through.ContainsKey(m.Id) && m.Flow == InFlow).ToList(),
                     ShownLinks(links, modules), through))
            _roots.Add(ModuleNode(module));
        // The polyphony, after the modules, and belonging to none of them; a flow opened
        // has none of its own.
        if (InFlow is not null)
        {
            FlowSettingLines(patch, Node);
            _nodes = kept;
            _tree?.Refresh();
            return;
        }
        var polyphony = Node("poly", Part.Polyphony, NoModule, $"polyphony {Spoken(patch)}");
        var smart = patch.Mono is null && patch.PolyGlide.Mode != SmartGlide.Off;
        if (patch.Mono is null)
        {
            polyphony.Children.Add(Node("poly-held", Part.Held, NoModule,
                $"notes held {(patch.Held is { } held ? held.ToString(CultureInfo.InvariantCulture) : "all")}"));
            polyphony.Children.Add(Node("poly-smart", Part.SmartGlide, NoModule,
                $"smart glide {SmartGlides[(int)patch.PolyGlide.Mode]}"));
        }
        // The chord window, for the modes that make chords.
        if (smart && patch.PolyGlide.Mode != SmartGlide.FromLast)
        {
            var window = Math.Round(patch.PolyGlide.Window * 1000, 3);
            var node = Node("poly-window", Part.ChordWindow, NoModule,
                $"chord window {WithUnit(window, "milliseconds")}");
            node.Said = WithUnit(window, "milliseconds");
            Arrived(node.Key, window);
            polyphony.Children.Add(node);
        }
        // The glide, for a mono patch with glide, and a poly patch with smart glide.
        if (patch.Mono == Mono.Glide || smart)
        {
            var glide = patch.Glide;
            polyphony.Children.Add(Node("poly-by", Part.GlideBy, NoModule,
                glide.By == GlideBy.Time ? "glide by time" : "glide by rate"));
            var (amount, unit) = glide.By == GlideBy.Time ? (glide.Time, "seconds") : (glide.Rate, "semitones per second");
            var node = Node("poly-glide", Part.Glide, NoModule,
                $"glide {(glide.By == GlideBy.Time ? "time" : "rate")} {WithUnit(amount, unit)}");
            node.Said = WithUnit(amount, unit);
            Arrived(node.Key, amount);
            polyphony.Children.Add(node);
            var halfway = Node("poly-halfway", Part.GlideHalfway, NoModule,
                $"glide halfway {Number(glide.Halfway)}");
            halfway.Said = Number(glide.Halfway);
            Arrived(halfway.Key, glide.Halfway);
            polyphony.Children.Add(halfway);
            polyphony.Children.Add(Node("poly-always", Part.GlideAlways, NoModule,
                    glide.Always ? "glide always on" : "glide always off"));
        }
        // Last, for every polyphony: how long a key's release is held back.
        {
            var milliseconds = Math.Round(patch.ReleaseHold * 1000, 3);
            var hold = Node("poly-release-hold", Part.ReleaseHold, NoModule,
                $"release hold {WithUnit(milliseconds, "milliseconds")}");
            hold.Said = WithUnit(milliseconds, "milliseconds");
            Arrived(hold.Key, milliseconds);
            polyphony.Children.Add(hold);
        }
        // What becomes of the notes before, the spares they ring and fade in, and the fade.
        {
            var old = patch.OldNotes == OldNotes.RingOut ? "ring out" : "fade out";
            polyphony.Children.Add(Node("poly-old-notes", Part.OldNotes, NoModule, $"old notes {old}"));
            var spares = Node("poly-spares", Part.Spares, NoModule,
                $"spares {patch.Spares.ToString(CultureInfo.InvariantCulture)}");
            spares.Said = patch.Spares.ToString(CultureInfo.InvariantCulture);
            Arrived(spares.Key, patch.Spares);
            polyphony.Children.Add(spares);
            var milliseconds = Math.Round(patch.FadeTime * 1000, 3);
            var fade = Node("poly-fade-time", Part.FadeTime, NoModule,
                $"fade time {WithUnit(milliseconds, "milliseconds")}");
            fade.Said = WithUnit(milliseconds, "milliseconds");
            Arrived(fade.Key, milliseconds);
            polyphony.Children.Add(fade);
        }
        _roots.Add(polyphony);
        _nodes = kept;
        _tree?.Refresh();
    }

    /// <summary>The modules in the order of the roots, so that modules
    /// connected to one another are near one another (Rory, 2 October
    /// 2026). Sound flows downward: a module comes after everything that
    /// feeds it, what feeds its sound first and then what moves its
    /// parameters, in the order of its inputs, so that its modulators are
    /// directly above it. The note is first. It is a walk back from the
    /// output, depth first, over the connections that are not delayed, a
    /// module placed where the walk first comes to it. A module the walk
    /// does not reach, as it leads nowhere or only back round a cycle,
    /// comes directly below the last of what feeds it, and at the bottom
    /// where nothing placed does. The order is the patch's alone, and
    /// changes only when its connections do.</summary>
    internal static List<Module> Ordered(
        IReadOnlyList<Module> shown, IReadOnlyList<PatchLink> links, IReadOnlyDictionary<uint, PatchLink> through)
    {
        var byId = shown.ToDictionary(module => module.Id);
        var feeders = new Dictionary<uint, List<(bool Parameter, uint Port, uint Connection, uint From)>>();
        foreach (var link in links)
        {
            // One into the minimum or maximum of a modulation shown as a
            // connection feeds what that modulation moves.
            var (to, delayed) = (link.To, link.Delayed);
            for (var steps = 0; steps <= through.Count && through.TryGetValue(to.Module, out var moved); steps++)
                (to, delayed) = (moved.To, delayed || moved.Delayed);
            if (delayed || link.From.Module == to.Module || !byId.ContainsKey(link.From.Module)
                || !byId.TryGetValue(to.Module, out var target))
                continue;
            if (!feeders.TryGetValue(to.Module, out var mine))
                feeders[to.Module] = mine = [];
            var parameter = to.Port < target.Inputs.Count && !target.Inputs[(int)to.Port].Audio;
            mine.Add((parameter, to.Port, link.Connection, link.From.Module));
        }
        foreach (var mine in feeders.Values)
            mine.Sort();

        // After everything that feeds it, from `start` back; without
        // recursion, as a patch may be a chain of thousands.
        var reached = new HashSet<uint>();
        void Walk(uint start, List<uint> order)
        {
            if (!reached.Add(start))
                return;
            var walking = new Stack<(uint Module, int Next)>();
            walking.Push((start, 0));
            while (walking.Count > 0)
            {
                var (module, next) = walking.Pop();
                if (feeders.TryGetValue(module, out var mine) && next < mine.Count)
                {
                    walking.Push((module, next + 1));
                    if (reached.Add(mine[next].From))
                        walking.Push((mine[next].From, 0));
                }
                else
                {
                    order.Add(module);
                }
            }
        }

        var order = new List<uint>();
        if (shown.FirstOrDefault(module => module is { Core: true, Kind: "note" }) is { } note)
            Walk(note.Id, order);
        if (shown.FirstOrDefault(module => module is { Core: true, Kind: "output" }) is { } output)
            Walk(output.Id, order);
        var unreached = new List<uint>();
        foreach (var module in shown)
            Walk(module.Id, unreached);
        // Each of the rest below the last of what feeds it, after those
        // put there before it; its own feeders among the rest are placed
        // by then, the walk having put them first.
        var below = new HashSet<uint>();
        foreach (var module in unreached)
        {
            var at = feeders.TryGetValue(module, out var mine) ? mine.Max(feeder => order.IndexOf(feeder.From)) : -1;
            if (at < 0)
            {
                order.Add(module);
                continue;
            }
            for (at++; at < order.Count && below.Contains(order[at]); at++)
            {
            }
            order.Insert(at, module);
            below.Add(module);
        }
        return [.. order.Select(id => byId[id])];
    }

    /// <summary>A nudged value is forgotten once the patch has it.</summary>
    private void Arrived(string key, double value)
    {
        if (_nudged.TryGetValue(key, out var sent) && sent == value)
            _nudged.Remove(key);
    }

    /// <summary>What the nodes that belong to no module give as their
    /// module, which is no module's number.</summary>
    private const uint NoModule = uint.MaxValue;

    /// <summary>The polyphony's list, in Rory's order: mono with glide,
    /// mono retriggering, then 2 voices and more.</summary>
    private static readonly string[] Polyphonies =
        ["mono with glide", "mono retriggering", .. Enumerable.Range(2, 63).Select(n => $"{n} voices")];

    /// <summary>Smart glide's list, in the order of its modes.</summary>
    private static readonly string[] SmartGlides = ["off", "retargeting", "nearest", "from the last note"];

    private static string Spoken(Patch patch) => patch.Mono switch
    {
        Mono.Glide => Polyphonies[0],
        Mono.Retrigger => Polyphonies[1],
        _ => patch.Voices == 1 ? "1 voice" : $"{patch.Voices} voices",
    };

    private static string Spoken(Voicing voicing) => voicing switch
    {
        Voicing.PerVoice => "per voice",
        Voicing.Global => "all voices",
        _ => "follows its inputs",
    };

    private static string Spoken(SettingValue value) => value switch
    {
        NumberValue number => WithUnit(number.Value, number.Unit),
        WholeValue whole => whole.Value.ToString(CultureInfo.InvariantCulture),
        ChoiceValue choice when choice.Chosen < choice.Options.Count => choice.Options[(int)choice.Chosen],
        SwitchValue @switch => @switch.On ? "on" : "off",
        TableValue table => table.Name,
        SampleValue sample => sample.Missing ? $"{sample.Name}, missing" : sample.Name,
        KeyValue key => KeyNames.Name(key.Value),
        FormulaValue formula => formula.Text,
        TextValue text => text.Text.Length == 0 ? "none" : text.Text,
        _ => "",
    };

    private Module? ModuleOf(PatchNode node) => _patch?.Modules.FirstOrDefault(m => m.Id == node.Module);

    /// <summary>What Describe says on a node: an input, output, or setting's
    /// own description, or its module's where the part has none; nothing
    /// outside a module.</summary>
    internal string Description(PatchNode node)
    {
        if (ModuleOf(node) is not { } module)
            return "";
        if (_exposedDescriptions.TryGetValue(node.Key, out var exposedAbout))
            return exposedAbout;
        // A flow's own description, where its maker wrote one.
        if (module.Kind == "flow" && node.Part == Part.Module
            && module.Settings.FirstOrDefault(s => s.Name == "description")?.Value is TextValue { Text.Length: > 0 } about)
            return about.Text;
        if (module.Face is { Description.Length: > 0 } face && node.Port == 0
            && node.Part is Part.Input or Part.Output && node.Key.StartsWith($"m{module.Id}", StringComparison.Ordinal))
            return face.Description;
        var part = node.Part switch
        {
            Part.Input or Part.Side when node.Port < module.Inputs.Count => module.Inputs[(int)node.Port].Description,
            // A pair's is its bass end's, which says what the pair is.
            Part.Pair when node.Children.FirstOrDefault(c => c.Part == Part.Input) is { } bass
                && bass.Port < module.Inputs.Count => module.Inputs[(int)bass.Port].Description,
            Part.Output when node.Port < module.Outputs.Count => module.Outputs[(int)node.Port].Description,
            Part.Setting => module.Settings.FirstOrDefault(s => s.Name == node.Setting)?.Description ?? "",
            _ => "",
        };
        return part.Length > 0 ? part : module.Description;
    }

    // ── Gestures ──

    /// <summary>A request sent as its dialog closes, whose answer changes
    /// what the player comes back to: an insert takes them to the new
    /// module, a value box leaves them on the new value. The reading is
    /// held until the patch after the last such request's reply, so the
    /// tree is read once, as it has become, and not first as it was.</summary>
    private bool SendAndGo(Command command)
    {
        if (!Send(command))
            return false;
        app.HoldReading();
        _held = true;
        _heldFor = _requests;
        _answered = false;
        return true;
    }

    private void Release()
    {
        if (!_held)
            return;
        _held = false;
        _heldFor = null;
        _answered = false;
        app.ReleaseReading();
    }

    private bool Send(Command command, string? landing = null)
    {
        _landing = landing;
        if (send(new Request(++_requests, command)))
            return true;
        _landing = null;
        app.Announce("The synth has gone.");
        return false;
    }

    /// <summary>Into a connection: to the port at its other end, which is
    /// put first among that port's connections from now on, and on this
    /// one's.</summary>
    public void Follow(PatchNode connection)
    {
        if (connection.Far is not { } far || connection.Link is not { } link)
            return;
        if (!_nodes.TryGetValue(far, out var port))
        {
            app.Announce("That input is not used as its module is set.");
            return;
        }
        _followed[link.Connection] = ++_follows;
        Build();
        _tree?.SelectNode(port);
    }

    /// <summary>Whether a connection can start or end on the node: an
    /// output, an input or one side of it, or a modulation, whose minimum
    /// and maximum are inputs as any other.</summary>
    private static bool Connects(PatchNode node) =>
        node.Part is Part.Output or Part.Input or Part.Side
        || node is { Part: Part.Connection, Link.Modulation: not null };

    /// <summary>Shift pressed. Where nothing can be connected, it says so
    /// at once (Rory, 30 September 2026), but on a module only once the
    /// player has gone elsewhere with Shift held.</summary>
    public void StartConnection(PatchNode? node)
    {
        _from = null;
        _pressedOn = null;
        if (node is null)
            return;
        if (Connects(node))
            _from = node;
        else if (node.Part == Part.Module)
            _pressedOn = node;
        else
            app.Announce(node.Part switch
            {
                Part.Connection => "A plain connection can't be modulated.",
                Part.Category => "Not a port; the ports are inside.",
                Part.Pair => "Not a port; its bass and treble are inside.",
                _ => "Settings can't be modulated.",
            });
    }

    public void FinishConnection(PatchNode? node)
    {
        var (from, pressedOn) = (_from, _pressedOn);
        _from = null;
        _pressedOn = null;
        if (pressedOn is not null && node is not null && !ReferenceEquals(pressedOn, node))
            app.Announce("Can only connect from an input, an output, or a modulation.");
        if (from is null || node is null || ReferenceEquals(from, node) || !_nodes.ContainsKey(from.Key))
            return;
        // From an output to a module: its one audio input, where it has one in use and no other
        // (Rory, 4 October 2026). From a module it stays refused, there being many outputs.
        if (from.Part == Part.Output && node.Part == Part.Module && ModuleOf(node) is { } target)
        {
            var audio = target.Inputs.Select((input, port) => (input, port))
                .Where(pair => pair.input.Audio && pair.input.Used).ToList();
            if (audio.Count == 1)
                Connect(new End(from.Module, from.Port), new End(target.Id, (uint)audio[0].port), Side.Both, afterDialog: false);
            else
                app.Announce(audio.Count == 0
                    ? $"{target.Name} has no audio input; nothing connected."
                    : $"{target.Name} has {audio.Count} audio inputs; end on one of them.");
            return;
        }
        if (!Connects(node))
        {
            app.Announce("Not a port; nothing connected.");
            return;
        }
        if (from.Part == Part.Output && node.Part == Part.Output)
        {
            app.Announce("Both are outputs; nothing connected.");
            return;
        }
        if (from.Part != Part.Output && node.Part != Part.Output)
        {
            app.Announce(from.Part == Part.Connection || node.Part == Part.Connection
                ? "Neither is an output; nothing connected."
                : "Both are inputs; nothing connected.");
            return;
        }
        var (output, input) = from.Part == Part.Output ? (from, node) : (node, from);
        var source = new End(output.Module, output.Port);
        // A modulation: which of its two inputs, its minimum or its maximum.
        if (input is { Part: Part.Connection, Link.Modulation: { } modulation })
        {
            AskChoice("Modulate", ["minimum", "maximum"], 1, picked =>
                Connect(source, new End(modulation, picked == 0 ? 1u : 2u), Side.Both, afterDialog: true));
            return;
        }
        Connect(source, new End(input.Module, input.Port), input.Part == Part.Side ? input.Side : Side.Both, afterDialog: false);
    }

    /// <summary>Asks for a connection. A modulation made by it is asked
    /// about as soon as it is there. After a dialog, the reading is held
    /// until then, so the tree is not read between the two dialogs.</summary>
    private void Connect(End from, End to, Side side, bool afterDialog)
    {
        var command = new Connect(from, to, side);
        if (afterDialog ? SendAndGo(command) : Send(command))
            _asking = (from, to, side, [.. _links.Select(l => l.Connection)]);
    }

    public void Delete(PatchNode node)
    {
        switch (node.Part)
        {
            case Part.Connection when node.Link is { } link:
                Send(new RemoveConnection(link.Connection), node.Parent?.Key);
                break;
            case Part.Module:
                if (ModuleOf(node) is { Core: true })
                {
                    app.Announce($"{node.Value} is always there; it cannot be deleted.");
                    return;
                }
                var at = _roots.IndexOf(node);
                var next = at + 1 < _roots.Count ? _roots[at + 1] : at > 0 ? _roots[at - 1] : null;
                Send(new RemoveModule(node.Module), next?.Key);
                break;
            case Part.Category when PointOf(node) is var (module, point):
                // The points after it take its number and those that follow, so the node the
                // cursor is on is the next point's, or, of the last, gone: said, as the line
                // may be the same.
                if (Send(new RemovePoint(module.Id, point), node.Key))
                    _removing = (_requests, $"Point {point} removed.");
                break;
        }
    }

    /// <summary>The request that removes a point, and what to say when it
    /// is done: the point after takes its number, so the line the cursor
    /// is on may not change.</summary>
    private (ulong Request, string Said)? _removing;

    /// <summary>The module and the point the node is, or is in: a point is a
    /// category of its module, with its start, length, and curve inside it,
    /// "point 3" of an MSEG or "remap point 3" of a wavetable oscillator's
    /// remap curve.</summary>
    private (Module Module, uint Point)? PointOf(PatchNode node)
    {
        var category = node.Part == Part.Category ? node : node.Parent is { Part: Part.Category } parent ? parent : null;
        if (category?.Value is not { } named || ModuleOf(category) is not { } module)
            return null;
        var prefix = module.Kind switch
        {
            "MSEG" => "point ",
            "wavetable oscillator" => "remap point ",
            _ => null,
        };
        if (prefix is null || !named.StartsWith(prefix, StringComparison.Ordinal)
            || !uint.TryParse(named[prefix.Length..], NumberStyles.None, CultureInfo.InvariantCulture, out var point))
            return null;
        return (module, point);
    }

    public void Edit(PatchNode node)
    {
        if (_patch is { } patch)
            switch (node.Part)
            {
                case Part.Polyphony:
                    var chosen = patch.Mono switch
                    {
                        Mono.Glide => 0,
                        Mono.Retrigger => 1,
                        // Poly of 1 voice is in no place in the list.
                        _ => patch.Voices >= 2 ? (int)patch.Voices : -1,
                    };
                    AskChoice("", Polyphonies, chosen, picked => SendAndGo(picked switch
                    {
                        0 => new SetMono(Mono.Glide),
                        1 => new SetMono(Mono.Retrigger),
                        _ => new SetVoices((uint)picked),
                    }));
                    return;
                case Part.Held:
                    // All, or from 1 to one short of the voices: as many as the voices is all.
                    var counts = Enumerable.Range(1, Math.Max(0, (int)patch.Voices - 1)).ToList();
                    string[] options = ["all", .. counts.Select(n => n.ToString(CultureInfo.InvariantCulture))];
                    var standing = patch.Held is { } held && held < patch.Voices ? (int)held : 0;
                    AskChoice("", options, standing, picked =>
                        SendAndGo(new SetHeld(picked == 0 ? null : (uint)picked)));
                    return;
                case Part.SmartGlide:
                    AskChoice("", SmartGlides, (int)patch.PolyGlide.Mode, picked =>
                        SendAndGo(new SetPolyGlide(patch.PolyGlide with { Mode = (SmartGlide)picked })));
                    return;
                case Part.ChordWindow:
                    AskNumber(Math.Round(patch.PolyGlide.Window * 1000, 3), value =>
                    {
                        if (value < 0)
                        {
                            app.Announce("Not below 0.");
                            return false;
                        }
                        SendAndGo(new SetPolyGlide(patch.PolyGlide with { Window = value / 1000 }));
                        return true;
                    });
                    return;
                case Part.VelocityAdd:
                    AskNumber(patch.VelocityAdd, value =>
                    {
                        if (value < -127 || value > 127 || value != Math.Round(value))
                        {
                            app.Announce("A whole number from -127 to 127.");
                            return false;
                        }
                        SendAndGo(new SetVelocityAdd((int)value));
                        return true;
                    });
                    return;
                case Part.ReleaseHold:
                    AskNumber(Math.Round(patch.ReleaseHold * 1000, 3), value =>
                    {
                        if (value < 0)
                        {
                            app.Announce("Not below 0.");
                            return false;
                        }
                        SendAndGo(new SetReleaseHold(value / 1000));
                        return true;
                    });
                    return;
                case Part.OldNotes:
                    // No dialog: heard changing where the player is, as a switch is.
                    Send(new SetOldNotes(patch.OldNotes == OldNotes.RingOut ? OldNotes.FadeOut : OldNotes.RingOut));
                    return;
                case Part.Spares:
                    AskNumber(patch.Spares, value =>
                    {
                        if (value < 1 || value > 32 || value != Math.Round(value))
                        {
                            app.Announce("A whole number from 1 to 32.");
                            return false;
                        }
                        SendAndGo(new SetSpares((uint)value));
                        return true;
                    });
                    return;
                case Part.FadeTime:
                    AskNumber(Math.Round(patch.FadeTime * 1000, 3), value =>
                    {
                        if (value < 0.1 || value > 50)
                        {
                            app.Announce("From 0.1 to 50.");
                            return false;
                        }
                        SendAndGo(new SetFadeTime(value / 1000));
                        return true;
                    });
                    return;
                case Part.GlideBy:
                    // No dialog: heard changing where the player is, as a switch is.
                    Send(new SetGlide(patch.Glide with
                    {
                        By = patch.Glide.By == GlideBy.Time ? GlideBy.Rate : GlideBy.Time,
                    }));
                    return;
                case Part.GlideAlways:
                    // No dialog: heard changing where the player is, as a switch is.
                    Send(new SetGlide(patch.Glide with { Always = !patch.Glide.Always }));
                    return;
                case Part.GlideHalfway:
                    AskNumber(patch.Glide.Halfway, value =>
                    {
                        if (value < 0 || value > 1)
                        {
                            app.Announce("From 0 to 1.");
                            return false;
                        }
                        SendAndGo(new SetGlide(patch.Glide with { Halfway = value }));
                        return true;
                    });
                    return;
                case Part.Glide:
                    var byTime = patch.Glide.By == GlideBy.Time;
                    AskNumber(byTime ? patch.Glide.Time : patch.Glide.Rate, value =>
                    {
                        if (value < 0)
                        {
                            app.Announce("Not below 0.");
                            return false;
                        }
                        SendAndGo(new SetGlide(byTime ? patch.Glide with { Time = value } : patch.Glide with { Rate = value }));
                        return true;
                    });
                    return;
            }
        if (ModuleOf(node) is not { } module)
            return;
        switch (node.Part)
        {
            case Part.Input when node.Port == 0 && module.Face is { Kind: FaceKind.Choice, Options: { Count: > 0 } options }:
                AskChoice("", options, Math.Clamp((int)Math.Round(module.Inputs[0].Rest) - 1, 0, options.Count - 1),
                    picked => SendAndGo(new SetRest(module.Id, 0, picked + 1)));
                break;
            case Part.Input when module.Inputs[(int)node.Port] is { Audio: false } input:
                AskNumber(input.Rest, value =>
                {
                    SendAndGo(new SetRest(module.Id, node.Port, (float)value));
                    return true;
                });
                break;
            case Part.Setting when module.Face is { Kind: FaceKind.Wavetable } && node.Setting == "chosen"
                                   && module.Settings.FirstOrDefault(s => s.Name == "chosen")?.Value is ChoiceValue table:
                ChooseTable(module, table);
                break;
            case Part.Setting when module.Settings.FirstOrDefault(s => s.Name == node.Setting) is { } setting:
                EditSetting(module, setting);
                break;
            case Part.MacroValue when MacroOf(module) is var (number, bipolar):
                AskNumber(Heard(number, bipolar), value =>
                {
                    if (value < (bipolar ? -1 : 0) || value > 1)
                    {
                        app.Announce(bipolar ? "From -1 to 1." : "From 0 to 1.");
                        return false;
                    }
                    SendAndGo(MacroAt(number, bipolar, value));
                    return true;
                });
                break;
            case Part.Connection when node.Link is { Modulation: { } modulation } link:
                AskRange(link, modulation);
                break;
            case Part.Voicing:
                // Per voice, then all voices, then as its inputs are, and round.
                Send(new SetVoicing(module.Id, module.Voicing switch
                {
                    Voicing.PerVoice => Voicing.Global,
                    Voicing.Global => Voicing.Follow,
                    _ => Voicing.PerVoice,
                }));
                break;
        }
    }

    private void EditSetting(Module module, Setting setting)
    {
        // By a dialog, which the reading is held across.
        void Change(SettingChange value) => SendAndGo(new SetSetting(module.Id, setting.Name, value));
        switch (setting.Value)
        {
            case NumberValue number:
                AskNumber(number.Value, value =>
                {
                    Change(new NumberChange(value));
                    return true;
                });
                break;
            case WholeValue whole:
                AskNumber(whole.Value, value =>
                {
                    if (value != Math.Floor(value) || value < whole.Least || value > whole.Most)
                    {
                        app.Announce($"From {whole.Least} to {whole.Most}.");
                        return false;
                    }
                    Change(new WholeChange((long)value));
                    return true;
                });
                break;
            case ChoiceValue choice:
                AskChoice("", choice.Options, (int)choice.Chosen, chosen => Change(new ChoiceChange((uint)chosen)));
                break;
            case KeyValue key:
                AskText(setting.Name, KeyNames.Name(key.Value), text =>
                {
                    if (KeyNames.FromName(text) is { } chosen)
                        Change(new WholeChange(chosen));
                    else
                        app.Announce("Not a key. Type a note and octave, such as C 4, C sharp 4, or D flat 4, or a MIDI number.");
                });
                break;
            case TextValue text:
                AskText(setting.Name, text.Text, typed => Change(new TextChange(typed)));
                break;
            case FormulaValue formula:
                // One that cannot be read is refused in the plugin's words, back in the tree.
                AskText(null, formula.Text, text => Change(new FormulaChange(text)), Snippets.For(formula.About));
                break;
            case SwitchValue @switch:
                // No dialog: the switch is heard changing where the player is.
                Send(new SetSetting(module.Id, setting.Name, new SwitchChange(!@switch.On)));
                break;
            case TableValue:
                if (files is null)
                {
                    app.Announce("Files cannot be browsed here.");
                    return;
                }
                files.PushOpenFile(Folder(settings.WavetableFolder), path =>
                {
                    if (path is null)
                        return;
                    settings.WavetableFolder = Path.GetDirectoryName(path);
                    SendFolders();
                    // A table setting of its own name, a flow's wavetable control's "table 2",
                    // is loaded by that name.
                    AfterClosing(() => SendAndGo(setting.Name == "table"
                        ? new LoadWavetable(module.Id, path)
                        : new LoadTableInto(module.Id, setting.Name, path)));
                });
                break;
            case SampleValue sample:
                if (files is null)
                {
                    app.Announce("Files cannot be browsed here.");
                    return;
                }
                files.PushOpenFile(Folder(settings.SampleOpenFolder), path =>
                {
                    if (path is null)
                        return;
                    settings.SampleOpenFolder = Path.GetDirectoryName(path);
                    // A missing sample found by hand keeps its settings; any other is
                    // newly chosen, and plays whole from what its file says.
                    AfterClosing(() => OfferSampleFolder(path, () => Decode(module.Id, path, fresh: !sample.Missing, asked: true)));
                });
                break;
        }
    }

    // ── Samples ──

    /// <summary>Decodes finished on their own thread, taken up on the
    /// ticker, as nothing here may be touched from another thread.</summary>
    private readonly System.Collections.Concurrent.ConcurrentQueue<Action> _decoded = new();

    /// <summary>The missing samples already looked for, by module and
    /// name, so that each is looked for, or said missing, once.</summary>
    private readonly HashSet<(uint, string)> _sought = [];

    /// <summary>Whether the sample folder has been offered this session:
    /// once, so that declining it is not asked again at every sample.</summary>
    private bool _offered;

    /// <summary>A file decoded off the ticker's thread and sent to the
    /// module, or why it could not be. Where the player asked for it, the
    /// reading is held from now, the dialog that chose the file having
    /// closed, until the patch with the sample in it: read while the file
    /// was decoding, the tree said the sample it was about to lose, "none"
    /// for a sampler's first (Rory, 30 September 2026).</summary>
    private void Decode(uint module, string path, bool fresh, bool asked = false)
    {
        if (asked)
        {
            app.HoldReading();
            _held = true;
            _heldFor = null;
            _answered = false;
        }
        var folder = settings.SampleFolder;
        Task.Run(() =>
        {
            try
            {
                var supply = Samples.Supply(module, path, decode(path), folder, fresh);
                _decoded.Enqueue(() => SendAndGo(supply));
            }
            catch (Exception error) when (error is Srui.Audio.AudioException or IOException or UnauthorizedAccessException)
            {
                _decoded.Enqueue(() =>
                {
                    if (asked)
                        Release();
                    app.Announce($"{Path.GetFileName(path)} could not be read.");
                });
            }
        });
    }

    /// <summary>Takes up decodes that have finished.</summary>
    public void TakeDecoded()
    {
        while (_decoded.TryDequeue(out var then))
            then();
        TakeFit();
        TakeMeasure();
    }

    /// <summary>With no sample folder yet, offers the chosen file's own,
    /// once a session, before going on; Escape goes on as Not now does.</summary>
    private void OfferSampleFolder(string path, Action then)
    {
        if (settings.SampleFolder is not null || _offered || Path.GetDirectoryName(path) is not { } folder)
        {
            then();
            return;
        }
        _offered = true;
        AskChoice("Sample folder", [$"Use {folder}", "Not now"], 0, picked =>
        {
            if (picked == 0)
            {
                settings.SampleFolder = folder;
                SendFolders();
            }
            then();
        }, dismissed: then);
    }

    /// <summary>The changed samples already said, by module and name.</summary>
    private readonly HashSet<(uint, string)> _changedSaid = [];

    /// <summary>Looks for each missing sample the patch has, once: in the
    /// sample folder, then at its path, and says the ones found nowhere;
    /// and says, once, each sample found changed since the patch was saved.</summary>
    private void SupplyMissing(Patch patch)
    {
        foreach (var module in patch.Modules)
            foreach (var setting in module.Settings)
            {
                if (setting.Value is SampleValue { Changed: true } altered && _changedSaid.Add((module.Id, altered.Name)))
                    app.Announce($"{altered.Name} in {module.Name} has changed since the patch was saved.");
                if (setting.Value is not SampleValue { Missing: true } sample || !_sought.Add((module.Id, sample.Name)))
                    continue;
                if (Samples.Find(sample, settings.SampleFolder) is { } path)
                    Decode(module.Id, path, fresh: false);
                else
                    app.Announce($"{sample.Name} is missing from {module.Name}. Press Enter on its sample to find it.");
            }
    }

    private void ChooseSampleFolder()
    {
        if (files is null)
        {
            app.Announce("Files cannot be browsed here.");
            return;
        }
        files.PushPickFolder(Folder(settings.SampleFolder), folder =>
        {
            if (folder is not null)
            {
                settings.SampleFolder = folder;
                SendFolders();
            }
        });
    }

    /// <summary>A remembered folder where it still exists, and Documents
    /// otherwise.</summary>
    private static string Folder(string? remembered) =>
        remembered is { } folder && Directory.Exists(folder)
            ? folder
            : Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);

    // ── Dialogs ──

    /// <summary>A number, in a box holding the one it replaces. <paramref
    /// name="done"/> says whether the number was taken; the dialog stays
    /// open on one that was not.</summary>
    /// <summary>What a nudge of the node would change, or null where
    /// nothing can be nudged: an input's rest by its nudge, or a whole
    /// number by one.</summary>
    private (double From, double Step, Func<double, Command> Change, WholeValue? Whole)? Nudging(PatchNode node)
    {
        // The chord window: by a millisecond, and not below nothing.
        if (node.Part == Part.ChordWindow && _patch is { } windowed)
            return (_nudged.GetValueOrDefault(node.Key, Math.Round(windowed.PolyGlide.Window * 1000, 3)), 1,
                value => new SetPolyGlide(windowed.PolyGlide with { Window = value / 1000 }),
                new WholeValue(0, 0, long.MaxValue));
        // The velocity add: by one, from -127 to 127.
        if (node.Part == Part.VelocityAdd && _patch is { } added)
            return (_nudged.GetValueOrDefault(node.Key, added.VelocityAdd), 1,
                value => new SetVelocityAdd((int)value), new WholeValue(0, -127, 127));
        // The release hold: by a millisecond, and not below nothing.
        if (node.Part == Part.ReleaseHold && _patch is { } held)
            return (_nudged.GetValueOrDefault(node.Key, Math.Round(held.ReleaseHold * 1000, 3)), 1,
                value => new SetReleaseHold(value / 1000), new WholeValue(0, 0, long.MaxValue));
        // The spares: by one, from 1 to 32.
        if (node.Part == Part.Spares && _patch is { } spared)
            return (_nudged.GetValueOrDefault(node.Key, spared.Spares), 1,
                value => new SetSpares((uint)value), new WholeValue(0, 1, 32));
        // The fade time: by half a millisecond, from 1 to 50; finer by typing it.
        if (node.Part == Part.FadeTime && _patch is { } faded)
            return (_nudged.GetValueOrDefault(node.Key, Math.Round(faded.FadeTime * 1000, 3)), 0.5,
                value => new SetFadeTime(value / 1000), new WholeValue(0, 1, 50));
        // The glide: by a hundredth of a second, or a semitone a second, and not below nothing.
        if (node.Part == Part.Glide && _patch?.Glide is { } glide)
        {
            var byTime = glide.By == GlideBy.Time;
            return (_nudged.GetValueOrDefault(node.Key, byTime ? glide.Time : glide.Rate), byTime ? 0.01 : 1,
                value => new SetGlide(byTime ? glide with { Time = value } : glide with { Rate = value }),
                new WholeValue(0, 0, long.MaxValue));
        }
        // The glide's halfway: by a twentieth, from 0 to 1.
        if (node.Part == Part.GlideHalfway && _patch?.Glide is { } bent)
            return (_nudged.GetValueOrDefault(node.Key, bent.Halfway), 0.05,
                value => new SetGlide(bent with { Halfway = value }), new WholeValue(0, 0, 1));
        if (ModuleOf(node) is not { } module)
            return null;
        // A macro: by a twentieth, within its range.
        if (node.Part == Part.MacroValue && MacroOf(module) is var (number, bipolar))
            return (_nudged.GetValueOrDefault(node.Key, Heard(number, bipolar)), 0.05,
                value => MacroAt(number, bipolar, value), new WholeValue(0, bipolar ? -1 : 0, 1));
        if (node.Part == Part.Input && module.Inputs[(int)node.Port] is { Nudge: > 0 } input)
            return (_nudged.GetValueOrDefault(node.Key, input.Rest), input.Nudge,
                value => new SetRest(module.Id, node.Port, (float)value), null);
        if (node.Part == Part.Setting && module.Settings.FirstOrDefault(s => s.Name == node.Setting) is
            { Value: WholeValue whole } setting)
            return (_nudged.GetValueOrDefault(node.Key, whole.Value), 1,
                value => new SetSetting(module.Id, setting.Name, new WholeChange((long)value)), whole);
        return null;
    }

    private void Nudge(int direction)
    {
        if (Cursor is not { } node)
            return;
        if (Nudging(node) is not var (from, step, change, whole))
        {
            app.Announce("Can only nudge a number.");
            return;
        }
        // Rounded, so that tenths added up stay tenths.
        var to = Math.Round(from + direction * step, 6);
        if (whole is not null && (to < whole.Least || to > whole.Most))
        {
            app.Announce(direction > 0 ? $"{whole.Most} is the most." : $"{whole.Least} is the least.");
            return;
        }
        if (Send(change(to)))
            _nudged[node.Key] = to;
    }

    private void AskNumber(double current, Func<double, bool> done)
    {
        var dialog = app.OpenDialog();
        var box = new EditBox(dialog, null, Number(current));
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            if (!double.TryParse(box.Text.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var value))
                app.Announce("Not a number.");
            else if (done(value))
            {
                dialog.Close();
                // Closing ends a hold, and the value was sent before it, as the check and the
                // sending are one: hold again, across the close.
                if (_held)
                    app.HoldReading();
            }
        };
        app.SetPrimary(ok);
        box.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>One of a list. It is unnamed where the node Enter was
    /// pressed on names it, and named where a key opened it. <paramref
    /// name="dismissed"/> is what Escape does, where it does anything.</summary>
    private void AskChoice(
        string name, IReadOnlyList<string> options, int chosen, Action<int> done, Action? dismissed = null)
    {
        var dialog = app.OpenDialog();
        var list = new ListBox(dialog, name, options, activateItems: true);
        if (chosen >= 0 && chosen < options.Count)
            list.SelectedIndex = chosen;
        if (dismissed is not null)
            dialog.Dismissed += () => app.Post(dismissed);
        list.Activated += () =>
        {
            var picked = list.SelectedIndex;
            dialog.Close();
            done(picked);
        };
        list.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>The catalogue as a tree: a category is a path, "filters/ladder",
    /// and each step of it a branch, made where it first comes; the kinds
    /// under each in the catalogue's order.</summary>
    internal static List<KindNode> KindTree(IEnumerable<Kind> kinds)
    {
        var roots = new List<KindNode>();
        foreach (var kind in kinds)
        {
            var level = roots;
            foreach (var step in kind.Category.Split('/'))
            {
                var branch = level.FirstOrDefault(n => n.Kind is null && n.Value == step);
                if (branch is null)
                {
                    branch = new KindNode(step, null, []);
                    level.Add(branch);
                }
                level = branch.Children;
            }
            level.Add(new KindNode(kind.Title, kind, []));
        }
        return roots;
    }

    /// <summary>A kind of module, from a tree of the catalogue's categories
    /// and the kinds in each. Enter on a kind takes it, and on a category
    /// opens it; Alt+Space says what the kind under the cursor is.</summary>
    private void AskKind(Action<Kind> done, Func<string, IReadOnlyList<string>, bool>? fromPatch = null,
        Action<string>? flow = null)
    {
        var dialog = app.OpenDialog();
        var roots = KindTree(catalogue);
        void Graft(string path, IReadOnlyList<string> names, RecentGraft? recent)
        {
            if (fromPatch!(path, names))
                _grafting = (_requests, path, names, recent);
        }
        // Last, what was inserted from patches before, each named for its patch first, so that
        // typing the patch's name finds it (Rory, 5 October 2026).
        if (fromPatch is not null && RecentFromPatches.Load() is { Count: > 0 } recents)
            roots.Add(new KindNode("From patches", null,
                [.. recents.Select(r => new KindNode(r.Title, null, []) { Recent = r })]));
        // Last of all, the flows saved or inserted before, each by its file's name, read afresh
        // when chosen.
        if (flow is not null && RecentFlows.Load() is { Count: > 0 } flows)
            roots.Add(new KindNode("My flows", null,
                [.. flows.Select(path => new KindNode(RecentFlows.Title(path), null, []) { FlowPath = path })]));
        var tree = new TreeView<KindNode>(dialog, "Module", roots, activateItems: true, showsExpansion: false);
        // Tab reaches modules of another patch instead (docs/controller/dialogs.md, sections 1 and 4).
        if (fromPatch is not null)
        {
            var other = new Button(dialog, "From a patch");
            other.Activated += () =>
            {
                dialog.Close();
                PickPatch(path => ReadForChoosing(path, names => Graft(path, names, null)));
            };
        }
        // And a flow, from the recent flows or a file, in the same place.
        if (flow is not null)
        {
            var button = new Button(dialog, "Flow");
            button.Activated += () =>
            {
                dialog.Close();
                PickFlowFile(saving: false, "", path => AfterClosing(() => flow(path)));
            };
        }
        // Shift+Enter on a recent entry chooses again, with its modules checked.
        tree.BindKey(KeyCombo.WithShift(Key.Enter), KeyPhase.Press, () =>
        {
            if (tree.SelectedNode?.Recent is not { } recent)
                return;
            // The reading opens above this dialog before it closes, so the tree is not read
            // between.
            ReadForChoosing(recent.Path, names => Graft(recent.Path, names, null), recent.Modules);
            dialog.Close();
        });
        tree.Activated += () =>
        {
            switch (tree.SelectedNode)
            {
                case { Recent: { } recent }:
                    dialog.Close();
                    Graft(recent.Path, recent.Modules, recent);
                    break;
                case { FlowPath: { } path }:
                    dialog.Close();
                    flow!(path);
                    break;
                case { Kind: { } kind }:
                    dialog.Close();
                    done(kind);
                    break;
                case { Children: [var first, ..] } category:
                    category.Expanded = true;
                    tree.SelectNode(first);
                    break;
            }
        };
        // Delete takes an entry out of the recent, for good.
        tree.BindKey(KeyCombo.Plain(Key.Delete), KeyPhase.Press, () =>
        {
            if (tree.SelectedNode is not { Parent: { } category } node || (node.Recent is null && node.FlowPath is null))
                return;
            if (node.Recent is { } recent)
                RecentFromPatches.Forget(recent);
            else
                RecentFlows.Forget(node.FlowPath!);
            var at = category.Children.IndexOf(node);
            category.Children.RemoveAt(at);
            app.Announce("Removed.");
            if (category.Children.Count == 0)
            {
                roots.Remove(category);
                tree.Refresh();
                tree.SelectNode(roots[^1]);
            }
            else
            {
                tree.Refresh();
                tree.SelectNode(category.Children[Math.Min(at, category.Children.Count - 1)]);
            }
        });
        tree.BindKey(KeyCombo.WithAlt(Key.Space), KeyPhase.Press, () =>
        {
            if (tree.SelectedNode?.Kind is { } kind)
                app.Announce(kind.Description);
            else if (tree.SelectedNode?.Recent is { } recent)
                app.Announce(recent.Path);
            else if (tree.SelectedNode?.FlowPath is { } path)
                app.Announce(path);
        });
        tree.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>A modulation's minimum and maximum, which are the resting
    /// values of its module's second and third inputs, and its operator:
    /// whether it adds to what it moves or multiplies it.</summary>
    private void AskRange(PatchLink link, uint modulation, Action? after = null)
    {
        var dialog = app.OpenDialog();
        if (after is not null)
            dialog.Closed += () => AfterClosing(after);
        var minimum = new EditBox(dialog, "minimum", Number(link.Minimum));
        var maximum = new EditBox(dialog, "maximum", Number(link.Maximum));
        var operators = new ListBox(dialog, "operator", ["adds", "multiplies"]);
        operators.SelectedIndex = link.Combines == Combines.Adds ? 0 : 1;
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            if (!double.TryParse(minimum.Text.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var low)
                || !double.TryParse(maximum.Text.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var high))
            {
                app.Announce("Not a number.");
                return;
            }
            dialog.Close();
            if (low != link.Minimum)
                SendAndGo(new SetRest(modulation, 1, (float)low));
            if (high != link.Maximum)
                SendAndGo(new SetRest(modulation, 2, (float)high));
            var combines = operators.SelectedIndex == 1 ? Combines.Multiplies : Combines.Adds;
            if (combines != link.Combines)
                SendAndGo(new SetCombines(link.Connection, combines));
        };
        app.SetPrimary(ok);
        minimum.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>Each modulation an insert from a patch made before a
    /// parameter, asked about in turn as one made alone is.</summary>
    private void AskRanges(Queue<PatchLink> links)
    {
        if (links.TryDequeue(out var link) && link.Modulation is { } modulation)
            AskRange(link, modulation, links.Count > 0 ? () => AskRanges(links) : null);
    }

    /// <summary>A patch file to choose modules of, from the browser.</summary>
    private void PickPatch(Action<string> then)
    {
        if (TestPatchPath is { } path)
        {
            then(path);
            return;
        }
        if (files is null)
        {
            app.Announce("Files cannot be browsed here.");
            return;
        }
        files.PushOpenFile(PatchFolder, picked =>
        {
            if (picked is null)
                return;
            Remember(picked);
            // Within the file dialog's delivery, before it closes: what this opens stands
            // above it, and it closes with that.
            then(picked);
        });
    }

    private void ReadForChoosing(string path, Action<IReadOnlyList<string>> done, IReadOnlyList<string>? ticked = null)
    {
        if (!Send(new ReadPatch(path)))
            return;
        _choosing = (_requests, path, done, ticked ?? []);
        // Said while the patch is read, and opened inside this call, so that the dialog whose
        // choice began the read stays open under it and nothing beneath is read in between: the
        // chooser opens above it, and the whole of it closes at once, as Lightspeed's transfers
        // do (Rory, 5 October 2026: the tree was read between the file and the chooser).
        var dialog = app.OpenDialog();
        _ = new Label(dialog, $"Reading {Path.GetFileNameWithoutExtension(path)}.");
        var cancel = new Button(dialog, "Cancel");
        cancel.Activated += () =>
        {
            _choosing = null;
            _reading = null;
            dialog.Close();
        };
        app.SetCancel(cancel);
        dialog.AnnounceOpened();
        _reading = dialog;
    }

    /// <summary>The dialog said while a patch is read for choosing, until
    /// the chooser opens above it or the read is refused.</summary>
    private Dialog? _reading;

    /// <summary>Closes the reading dialog: under the chooser, it closes with
    /// it; alone, the tree is read again.</summary>
    private void DoneReading()
    {
        _reading?.Close();
        _reading = null;
    }

    /// <summary>The modules of a patch read from a file, each with what it
    /// is joined to inside it, to choose from: Space checks one, Shift+Space
    /// it and everything that feeds it, back to the beginning, and Enter
    /// takes what is checked, or the module under the cursor where nothing
    /// is. The note, the voice sum, the output, and modulations are not
    /// listed; what joins them comes with what is chosen.</summary>
    private void ChooseModules(Patch patch, string named, Action<IReadOnlyList<string>> done, IReadOnlyList<string> ticked)
    {
        var byId = patch.Modules.ToDictionary(m => m.Id);
        string Name(uint id) => byId.TryGetValue(id, out var m) ? m.Name : "?";
        // Through a modulation, what moved it.
        uint Source(uint id)
        {
            for (var steps = 0; steps < byId.Count && byId.TryGetValue(id, out var m) && m.Modulation; steps++)
            {
                if (patch.Connections.FirstOrDefault(c => c.To == new End(id, 0)) is not { } feeding)
                    break;
                id = feeding.From.Module;
            }
            return id;
        }
        // Where a modulation's output goes.
        IEnumerable<End> Targets(Connection c) => byId.TryGetValue(c.To.Module, out var m) && m.Modulation
            ? patch.Connections.Where(d => d.From.Module == c.To.Module).SelectMany(Targets)
            : [c.To];
        string InputName(End end) => byId.TryGetValue(end.Module, out var m) && end.Port < m.Inputs.Count
            ? m.Inputs[(int)end.Port].Name : "?";
        var roots = new List<ChoiceNode>();
        var nodes = new Dictionary<uint, ChoiceNode>();
        foreach (var module in patch.Modules.Where(m => !m.Core && !m.Modulation))
        {
            var node = new ChoiceNode($"{module.Name}, {module.Kind}", module);
            foreach (var c in patch.Connections.Where(c => c.To.Module == module.Id))
                node.Children.Add(new ChoiceNode($"{InputName(c.To)} from {Name(Source(c.From.Module))}", null));
            foreach (var c in patch.Connections.Where(c => Source(c.From.Module) == module.Id && c.From.Module == module.Id))
                foreach (var to in Targets(c))
                    node.Children.Add(new ChoiceNode($"to {Name(to.Module)} {InputName(to)}", null));
            roots.Add(node);
            nodes[module.Id] = node;
        }
        if (roots.Count == 0)
        {
            app.Announce($"{named} has nothing to insert.");
            return;
        }
        var dialog = app.OpenDialog();
        var tree = new ChoiceTree(dialog, $"Modules of {named}", roots);
        foreach (var node in roots.Where(n => ticked.Contains(n.Module!.Name)))
            tree.SetChecked(node, true);
        // A module and everything that feeds it, through modulations, but for the modules every
        // patch has.
        List<ChoiceNode> Chain(Module from)
        {
            var found = new List<ChoiceNode>();
            var going = new Stack<uint>([from.Id]);
            var seen = new HashSet<uint>();
            while (going.TryPop(out var at))
            {
                if (!seen.Add(at))
                    continue;
                if (nodes.TryGetValue(at, out var node))
                    found.Add(node);
                foreach (var c in patch.Connections.Where(c => c.To.Module == at))
                    if (byId.TryGetValue(c.From.Module, out var m) && !m.Core)
                        going.Push(m.Id);
            }
            return found;
        }
        tree.BindKey(KeyCombo.WithShift(Key.Space), KeyPhase.Press, () =>
        {
            if (tree.SelectedNode?.Module is not { } module)
                return;
            tree.SpaceTaken = true;
            var chain = Chain(module);
            var check = !tree.IsChecked(tree.SelectedNode);
            foreach (var node in chain)
                tree.SetChecked(node, check);
            // Said once, with how many, and not again as the line under the cursor changes.
            tree.Suppress();
            var others = chain.Count - 1;
            var more = others == 0 ? "" : others == 1 ? " and 1 more" : $" and {others} more";
            app.Announce($"{module.Name}{more} {(check ? "checked" : "not checked")}");
        });
        tree.Activated += () =>
        {
            // In the patch's own order, so that the same modules are always named the same
            // among the recent.
            var chosen = roots.Where(tree.IsChecked).Select(n => n.Module!.Name).ToList();
            if (chosen.Count == 0 && tree.SelectedNode?.Module is { } under)
                chosen.Add(under.Name);
            if (chosen.Count == 0)
            {
                app.Announce("Nothing chosen.");
                return;
            }
            // Sent as the chooser closes, in the same tick, as a kind chosen is: the insert
            // holds the reading there, so the tree is read once, after what the insert says.
            // Posted after closing, the tick that closed read the tree as it was first (Rory, 5
            // October 2026).
            dialog.Close();
            done(chosen);
        };
        tree.Focus();
        dialog.AnnounceOpened();
    }

    // ── Commands ──

    private PatchNode? Cursor => _tree?.SelectedNode;


    private void AddCommands(CommandSet commands)
    {
        // Each speaks why where it cannot be done, rather than refusing its key without a word.
        void AddInsert(string name, char key, Func<PatchNode, (Place? Where, string Why)> place) =>
            commands.Add(new Lightspeed.Core.Command
            {
                Name = name,
                Category = "Patch",
                Binding = KeyCombo.WithCtrl(Key.Char(key)),
                Execute = () =>
                {
                    if (Cursor is not { } node)
                        return;
                    var (where, why) = place(node);
                    if (where is null)
                        app.Announce(why);
                    else
                    {
                        // Before a parameter the new module modulates it, and the
                        // modulation is asked about as one made with Shift is.
                        var parameter = where is Before before
                                        && _patch?.Modules.FirstOrDefault(m => m.Id == before.Module) is { } module
                                        && before.Port < module.Inputs.Count && !module.Inputs[(int)before.Port].Audio
                            ? new End(before.Module, before.Port)
                            : null;
                        AskKind(kind =>
                        {
                            if (SendAndGo(new Insert(where, kind.Key, where is Free ? InFlow : null)) && parameter is { } to)
                                _asking = (null, to, Side.Both, [.. _links.Select(l => l.Connection)]);
                        }, (path, names) =>
                        {
                            if (!SendAndGo(new InsertFrom(path, names, where)))
                                return false;
                            // Every end chosen modulates it, each asked about in turn.
                            if (parameter is { } to)
                                _askingAll = (to, [.. _links.Select(l => l.Connection)]);
                            return true;
                        }, path => SendInsertFlow(path, where));
                    }
                },
            });

        AddInsert("Insert between", 't', node => node switch
        {
            { Part: Part.Connection, Link.Modulation: not null } => (null, "Can't insert into a modulation."),
            { Part: Part.Connection, Link: { } link } => (new Between(link.Connection), ""),
            _ => (null, "Can only insert into a connection."),
        });
        AddInsert("Insert before", 'b', node =>
        {
            // Before any input: one for sound threads the new module into the sound, and a
            // parameter is modulated by it.
            const string why = "Can only insert before an input.";
            if (ModuleOf(node) is not { } module)
                return (null, why);
            if (node.Part == Part.Input)
                return (new Before(module.Id, node.Port), "");
            // On a module, its one input for sound, if it has only one.
            var sound = module.Inputs.Select((input, port) => (input, port)).Where(p => p.input.Audio).ToList();
            return node.Part == Part.Module && sound.Count == 1
                ? (new Before(module.Id, (uint)sound[0].port), "")
                : (null, why);
        });
        AddInsert("Insert beside", 'e', node => node switch
        {
            { Part: Part.Connection } => (null, "Can only insert beside a module."),
            _ when ModuleOf(node) is { Core: true } core => (null, $"Can't insert beside the {core.Name}."),
            _ when ModuleOf(node) is { } module => (new Beside(module.Id), ""),
            _ => (null, "Can only insert beside a module."),
        });
        AddInsert("Insert free", 'f', _ => (new Free(), ""));
        foreach (var (name, key, direction) in new[] { ("Nudge up", Key.Up, 1), ("Nudge down", Key.Down, -1) })
            commands.Add(new Lightspeed.Core.Command
            {
                Name = name,
                Category = "Patch",
                Binding = KeyCombo.WithCtrl(key),
                Execute = () => Nudge(direction),
            });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Split point",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('l')),
            Execute = () =>
            {
                // On a point of an MSEG, or anything in it: a new point halfway along its
                // segment, which takes the next number, and the cursor goes to it.
                if (Cursor is { } node && PointOf(node) is var (module, point))
                    Send(new SplitPoint(module.Id, point), $"m{module.Id}gpoint {point + 1}");
                else
                    app.Announce("Can only split a point of an MSEG or a remap curve.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Remove point",
            Category = "Patch",
            Execute = () =>
            {
                if (Cursor is { } node && PointOf(node) is var (_, point)
                    && (node.Part == Part.Category ? node : node.Parent) is { } category)
                    Delete(category);
                else
                    app.Announce("Can only remove a point of an MSEG or a remap curve.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Clear from patches",
            Category = "Patch",
            Execute = () =>
            {
                var count = RecentFromPatches.Load().Count;
                if (count == 0)
                    app.Announce("From patches is empty.");
                else
                    app.Confirm($"Clear all {count} entries in From patches? This cannot be undone.", () =>
                    {
                        RecentFromPatches.Clear();
                        app.Announce("Cleared.");
                    });
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Replace",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('r')),
            Execute = () =>
            {
                if (Cursor is not { } node)
                    return;
                if (node.Part == Part.Connection || ModuleOf(node) is not { } module)
                    app.Announce("Can only replace a module.");
                else if (module.Core)
                    app.Announce($"The {module.Name} can't be replaced.");
                else
                    AskKind(kind => SendAndGo(new Replace(module.Id, kind.Key)),
                        (path, names) => SendAndGo(new ReplaceFrom(path, names, module.Id)),
                        path => SendFlow(new InsertFlow(path, Replace: module.Id), path));
            },
        });
        // A copy with its settings and connections, each to the same module as the
        // original's (Rory, 6 October 2026); the cursor goes to it, as after an insert.
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Duplicate",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('c')),
            Execute = () =>
            {
                if (Cursor is not { } node)
                    return;
                if (node.Part == Part.Connection || ModuleOf(node) is not { } module)
                    app.Announce("Can only duplicate a module.");
                else if (module.Core)
                    app.Announce($"The {module.Name} can't be duplicated.");
                else
                    SendAndGo(new Duplicate(module.Id));
            },
        });
        // Lightspeed closes a task on the same key: off a wavetable oscillator the command is
        // not enabled, so the key falls through and closes as it does everywhere.
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Edit wavetable",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('w')),
            Execute = EditWavetable,
            Enabled = () => Cursor is { } node && HasTable(node),
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Choose for fitting",
            Category = "Patch",
            // Ctrl, not Space alone, which typeahead has (Rory, 6 October 2026); marking, as
            // Ctrl+Space marks a file in Lightspeed's browser.
            Binding = KeyCombo.WithCtrl(Key.Space),
            Execute = ChooseForFit,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Fit",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('a')),
            Execute = SetUpFit,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Set command line",
            Category = "Patch",
            Execute = () =>
            {
                if (files is null)
                {
                    app.Announce("Files cannot be browsed here.");
                    return;
                }
                files.PushOpenFile(Folder(Path.GetDirectoryName(settings.CommandLine)), path =>
                {
                    if (path is not null)
                        settings.CommandLine = path;
                });
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Describe",
            Category = "Patch",
            Binding = KeyCombo.WithAlt(Key.Space),
            Execute = () =>
            {
                if (Cursor is { } node && Description(node) is { Length: > 0 } text)
                    app.Announce(text);
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Save patch",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('s')),
            Execute = SavePatchFile,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Open patch",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('o')),
            Execute = OpenPatchFile,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Next patch",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char(']')),
            Execute = () => Step(1),
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Previous patch",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('[')),
            Execute = () => Step(-1),
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Initialize",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('n')),
            Execute = InitializePatch,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Set as init patch",
            Category = "Patch",
            Execute = () =>
            {
                if (Send(new SetInitPatch()))
                    _initPatch = (_requests, "Set as init patch.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Reset init patch",
            Category = "Patch",
            Execute = () =>
            {
                if (Send(new ResetInitPatch()))
                    _initPatch = (_requests, "Init patch reset to the default wavetable sine.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Import Serum preset",
            Category = "Patch",
            Execute = ImportSerumPreset,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Import DX7 sysex",
            Category = "Patch",
            Execute = ImportDx7Sysex,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Render patch",
            Category = "Patch",
            Binding = KeyCombo.CtrlShift(Key.Char('r')),
            Execute = RenderPatch,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Set author",
            Category = "Patch",
            Execute = AskAuthor,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Set description",
            Category = "Patch",
            Execute = AskDescription,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Choose sample folder",
            Category = "Patch",
            Execute = ChooseSampleFolder,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Instance information",
            Category = "Patch",
            Binding = KeyCombo.WithCtrl(Key.Char('i')),
            Execute = ShowInfo,
        });
        // The measures (docs/controller/dialogs.md, section 11): palette only, until the keys
        // are chosen.
        commands.Add(new Lightspeed.Core.Command { Name = "Analyze", Category = "Analysis", Execute = Analyze });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Tap",
            Category = "Analysis",
            Execute = Tap,
            Enabled = () => TapOf(Cursor) is not null,
        });
        commands.Add(new Lightspeed.Core.Command { Name = "Compare with a recording", Category = "Analysis", Execute = Compare });
        commands.Add(new Lightspeed.Core.Command { Name = "Differ two recordings", Category = "Analysis", Execute = Differ });
        commands.Add(new Lightspeed.Core.Command { Name = "Partials", Category = "Analysis", Execute = Partials });
        commands.Add(new Lightspeed.Core.Command { Name = "Movement", Category = "Analysis", Execute = Movement });
        commands.Add(new Lightspeed.Core.Command { Name = "Show report", Category = "Analysis", Execute = ShowLastReport });
        commands.Add(new Lightspeed.Core.Command { Name = "Open report", Category = "Analysis", Execute = OpenReport });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Rename instance",
            Category = "Patch",
            Binding = KeyCombo.Plain(Key.F(3)),
            Execute = () => AskText("Instance name", _tree?.Name ?? "", name => SendAndGo(new RenameInstance(name))),
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Rename",
            Category = "Patch",
            Binding = KeyCombo.Plain(Key.F(2)),
            Execute = () =>
            {
                if (Cursor is { } node && ModuleOf(node) is { } module)
                    AskName(module);
            },
            Enabled = () => Cursor is { } node && ModuleOf(node) is not null,
        });
        // Muting and soloing (Rory, 5 October 2026, at a tester's ask): F5 and F6 on the
        // module, Shift with each for every module.
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Mute",
            Category = "Patch",
            Binding = KeyCombo.Plain(Key.F(5)),
            Execute = () =>
            {
                if (SilencingTarget("mute") is { } module)
                    SendSilencing(new SetMuted(module.Id, !module.Muted), module.Muted ? "Unmuted." : "Muted.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Solo",
            Category = "Patch",
            Binding = KeyCombo.Plain(Key.F(6)),
            Execute = () =>
            {
                if (SilencingTarget("solo") is { } module)
                    SendSilencing(new SetSoloed(module.Id, !module.Soloed), module.Soloed ? "Unsoloed." : "Soloed.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Unmute all",
            Category = "Patch",
            Binding = KeyCombo.WithShift(Key.F(5)),
            Execute = () =>
            {
                var count = _patch?.Modules.Count(m => m.Muted) ?? 0;
                if (count == 0)
                    app.Announce("Nothing is muted.");
                else
                    SendSilencing(new ClearMutes(), count == 1 ? "Unmuted 1 module." : $"Unmuted {count} modules.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Unsolo all",
            Category = "Patch",
            Binding = KeyCombo.WithShift(Key.F(6)),
            Execute = () =>
            {
                var count = _patch?.Modules.Count(m => m.Soloed) ?? 0;
                if (count == 0)
                    app.Announce("Nothing is soloed.");
                else
                    SendSilencing(new ClearSolos(), count == 1 ? "Unsoloed 1 module." : $"Unsoloed {count} modules.");
            },
        });
        // Bypass beside them (Rory, 12 October 2026): F7, Shift for every module.
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Bypass",
            Category = "Patch",
            Binding = KeyCombo.Plain(Key.F(7)),
            Execute = () =>
            {
                if (SilencingTarget("bypass") is { } module)
                    SendSilencing(new SetBypassed(module.Id, !module.Bypassed), module.Bypassed ? "Unbypassed." : "Bypassed.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Unbypass all",
            Category = "Patch",
            Binding = KeyCombo.WithShift(Key.F(7)),
            Execute = () =>
            {
                var count = _patch?.Modules.Count(m => m.Bypassed) ?? 0;
                if (count == 0)
                    app.Announce("Nothing is bypassed.");
                else
                    SendSilencing(new ClearBypasses(), count == 1 ? "Unbypassed 1 module." : $"Unbypassed {count} modules.");
            },
        });
    }

    // ── Patch files ──

    public const string Extension = ".calmsynth";

    private string PatchFolder => Folder(settings.PatchFolder);

    private void Remember(string path) => settings.PatchFolder = Path.GetDirectoryName(path);

    /// <summary>The patch to a file the plugin writes, credited to the
    /// player where it credits no one or them already, and asked where it
    /// credits another (Rory, 5 October 2026).</summary>
    private void SavePatchFile()
    {
        if (files is null)
        {
            app.Announce("Files cannot be browsed here.");
            return;
        }
        var theirs = new Credit(_patch?.Author, _patch?.AuthorTag);
        var mine = new Credit(Kept(settings.Author), Kept(settings.AuthorTag));
        // A tag set with no author credits only a patch that credits no one.
        if (mine.Name is null)
        {
            SaveCredited(theirs.Name is null && theirs.Tag is null ? mine : theirs);
            return;
        }
        if (theirs.Name is null || theirs.Name == mine.Name)
        {
            SaveCredited(mine);
            return;
        }
        AskChoice("Author", [$"Keep {theirs.Name}", $"Change to {mine.Name}"], 0,
            picked => SaveCredited(picked == 0 ? theirs : mine));
    }

    /// <summary>The file dialog, its name the patch's and the author's tag
    /// after it (Rory, 5 October 2026); a patch with no name takes the
    /// file's, the tag taken off its end.</summary>
    private void SaveCredited(Credit credit)
    {
        var suggested = (_tree?.Name ?? "patch") + (credit.Tag is { } tag ? $" {tag}" : "");
        files!.PushSaveFile(PatchFolder, suggested + Extension, path =>
        {
            if (path is null)
                return;
            if (!path.EndsWith(Extension, StringComparison.OrdinalIgnoreCase))
                path += Extension;
            Remember(path);
            if (_patch?.Name is null && NameOfFile(path, credit.Tag) is { } name && !Send(new RenameInstance(name)))
                return;
            if (credit != new Credit(_patch?.Author, _patch?.AuthorTag) && !Send(new SetAuthor(credit.Name, credit.Tag)))
                return;
            _saving = Send(new SavePatch(path)) ? _requests : null;
        });
    }

    /// <summary>A patch's name from its file's: the file name without its
    /// extension, and without the tag where it ends with a space and the
    /// tag; null where nothing is left.</summary>
    internal static string? NameOfFile(string path, string? tag)
    {
        var name = Path.GetFileNameWithoutExtension(path).Trim();
        if (tag is not null && name.EndsWith(" " + tag, StringComparison.OrdinalIgnoreCase))
            name = name[..^(tag.Length + 1)].TrimEnd();
        return name.Length > 0 ? name : null;
    }

    /// <summary>Who a patch is credited to, in full and by tag.</summary>
    private sealed record Credit(string? Name, string? Tag);

    private static string? Kept(string? text) => string.IsNullOrWhiteSpace(text) ? null : text.Trim();

    /// <summary>The player's author and tag, in one dialog, each box
    /// holding what is set; an empty box clears it.</summary>
    private void AskAuthor()
    {
        var dialog = app.OpenDialog();
        var author = new EditBox(dialog, "Author", settings.Author ?? "");
        var tag = new EditBox(dialog, "Tag", settings.AuthorTag ?? "");
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            dialog.Close();
            settings.Author = Kept(author.Text);
            settings.AuthorTag = Kept(tag.Text);
        };
        app.SetPrimary(ok);
        author.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>The patch's description, in a box of many lines holding it
    /// as it is; an empty box clears it. Enter makes a new line, so OK is
    /// tabbed to.</summary>
    private void AskDescription()
    {
        var dialog = app.OpenDialog();
        var box = new EditBox(dialog, "Description", (_patch?.Description ?? "").Replace("\n", "\r\n"), multiline: true);
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            dialog.Close();
            var description = string.IsNullOrWhiteSpace(box.Text) ? null : box.Text.Replace("\r\n", "\n");
            if (description != _patch?.Description)
                Send(new SetDescription(description));
        };
        app.SetPrimary(ok);
        box.Focus();
        dialog.AnnounceOpened();
    }

    private void OpenPatchFile()
    {
        if (files is null)
        {
            app.Announce("Files cannot be browsed here.");
            return;
        }
        files.PushOpenFile(PatchFolder, path =>
        {
            if (path is null)
                return;
            Remember(path);
            settings.Browsed = path;
            AfterClosing(() => _loading = SendAndGo(new LoadPatch(path)) ? _requests : null);
        });
    }

    /// <summary>The init patch in place of this one, as a file is opened,
    /// asked first where the patch has changed since it was last saved,
    /// opened, or initialized, as nothing undoes it.</summary>
    private void InitializePatch()
    {
        void Go() => _loading = SendAndGo(new Initialize()) ? _requests : null;
        if (_unsaved)
            app.Confirm("Initialize? Unsaved changes are lost.", () => AfterClosing(Go));
        else
            Go();
    }

    /// <summary>A Serum 1 preset made into the patch by the import, as a
    /// patch file is opened; what it stood in for is the patch's
    /// description.</summary>
    private void ImportSerumPreset()
    {
        void Import(string path)
        {
            settings.Browsed = path;
            AfterClosing(() => _loading = SendAndGo(new ImportSerum(path)) ? _requests : null);
        }
        if (TestPresetPath is { } chosen)
        {
            Import(chosen);
            return;
        }
        if (files is null)
        {
            app.Announce("Files cannot be browsed here.");
            return;
        }
        files.PushOpenFile(Folder(settings.SerumFolder), path =>
        {
            if (path is null)
                return;
            settings.SerumFolder = Path.GetDirectoryName(path);
            Import(path);
        });
    }

    /// <summary>The first voice of a file of DX7 sysex, a bank's 32 or a
    /// single voice, made into the patch by the import, its name said; the
    /// next and previous patch then step through the file's voices before
    /// the folder's other files of sysex (Rory, 13 October 2026).</summary>
    private void ImportDx7Sysex()
    {
        void Import(string path)
        {
            // A file with no voice goes to the plugin all the same, which says why it is refused.
            var names = Dx7Sysex.Names(path);
            settings.Browsed = path;
            settings.BrowsedVoice = 1;
            AfterClosing(() =>
            {
                if (names.Count > 0)
                    app.Announce(names[0]);
                _loading = SendAndGo(new ImportDx7(path, 1)) ? _requests : null;
            });
        }
        if (TestSysexPath is { } chosen)
        {
            Import(chosen);
            return;
        }
        if (files is null)
        {
            app.Announce("Files cannot be browsed here.");
            return;
        }
        files.PushOpenFile(Folder(settings.Dx7Folder), path =>
        {
            if (path is null)
                return;
            settings.Dx7Folder = Path.GetDirectoryName(path);
            Import(path);
        });
    }

    // ── Stepping through a folder ──

    /// <summary>The next or previous file of the browsed one's kind in its
    /// folder, in the order a reader expects, "Bass 2" before "Bass 10",
    /// and round from the last to the first; in DX7 sysex, the next or
    /// previous voice of the file first, and on from its last voice to the
    /// next file's first, or from its first to the previous file's last.
    /// Its name is said at once, a voice's by the voice's name, and the
    /// file's before it where the step leaves the file, and it loads, a
    /// patch as Open patch loads one and a Serum preset or a DX7 voice as
    /// the import does; while one loads, the newest stepped to waits, and
    /// those between are never loaded. A browsed file since gone steps from
    /// where it stood. Unsaved changes are asked about first, as for
    /// Initialize, unless a step is already loading over them.</summary>
    private void Step(int by)
    {
        var browsed = settings.Browsed;
        var folder = browsed is null ? null : Path.GetDirectoryName(browsed);
        if (browsed is null || folder is null || !Directory.Exists(folder))
        {
            app.Announce("No folder to browse.");
            return;
        }
        // Within a file of DX7 voices, the next or previous voice.
        if (IsDx7(browsed) && File.Exists(browsed))
        {
            var voices = Dx7Sysex.Names(browsed);
            var within = Math.Clamp(settings.BrowsedVoice ?? 1, 1, Math.Max(1, voices.Count)) + by;
            if (within >= 1 && within <= voices.Count)
            {
                StepTo(browsed, within, voices[within - 1]);
                return;
            }
        }
        var kind = Path.GetExtension(browsed);
        var files = Directory.EnumerateFiles(folder)
            .Where(file => string.Equals(Path.GetExtension(file), kind, StringComparison.OrdinalIgnoreCase))
            .Order(Comparer<string>.Create(InReadingOrder))
            .ToList();
        var at = files.FindIndex(file => string.Equals(file, browsed, StringComparison.OrdinalIgnoreCase));
        if (at >= 0 && files.Count == 1 && !(IsDx7(browsed) && Dx7Sysex.Names(browsed).Count > 1))
        {
            app.Announce(IsDx7(browsed) ? "Only one voice in the folder."
                : IsSerum(browsed) ? "Only one preset in the folder." : "Only one patch in the folder.");
            return;
        }
        if (files.Count == 0)
        {
            app.Announce("No folder to browse.");
            return;
        }
        // Gone from the folder: the next is the first after where it stood.
        var next = at >= 0
            ? files[((at + by) % files.Count + files.Count) % files.Count]
            : files[by > 0
                ? files.FindIndex(file => InReadingOrder(file, browsed) > 0) is >= 0 and var after ? after : 0
                : files.FindLastIndex(file => InReadingOrder(file, browsed) < 0) is >= 0 and var before ? before : files.Count - 1];
        if (!IsDx7(next))
        {
            StepTo(next, 0, Path.GetFileNameWithoutExtension(next));
            return;
        }
        // Into another file of DX7 voices: its first going on, its last going back.
        var names = Dx7Sysex.Names(next);
        var voice = by > 0 ? 1 : Math.Max(1, names.Count);
        var name = names.Count >= voice ? names[voice - 1] : "";
        var file = Path.GetFileNameWithoutExtension(next);
        var same = string.Equals(next, browsed, StringComparison.OrdinalIgnoreCase);
        StepTo(next, voice, same ? name : name.Length == 0 ? file : $"{file}, {name}");
    }

    /// <summary>Steps to a file, and a voice of it where it is DX7 sysex
    /// (0 where not), saying the name given; asked first over unsaved
    /// changes.</summary>
    private void StepTo(string next, int voice, string said)
    {
        void Go()
        {
            settings.Browsed = next;
            settings.BrowsedVoice = voice > 0 ? voice : null;
            app.Announce(said);
            if (_stepping is null)
                LoadStepped(next, voice);
            else
                _stepNext = (next, voice);
        }
        if (_unsaved && _stepping is null)
            app.Confirm($"Load {said}? Unsaved changes are lost.", () => AfterClosing(Go));
        else
            Go();
    }

    private static bool IsDx7(string path) =>
        string.Equals(Path.GetExtension(path), ".syx", StringComparison.OrdinalIgnoreCase);

    private static bool IsSerum(string path) =>
        !IsDx7(path) && !string.Equals(Path.GetExtension(path), Extension, StringComparison.OrdinalIgnoreCase);

    private void LoadStepped(string path, int voice)
    {
        Command command = IsDx7(path) ? new ImportDx7(path, (uint)Math.Max(1, voice))
            : IsSerum(path) ? new ImportSerum(path) : new LoadPatch(path);
        if (Send(command))
            _loading = _stepping = _requests;
    }

    /// <summary>Paths in the order a reader expects: letters without regard
    /// to case, and a run of digits by its number, so "Bass 2" comes before
    /// "Bass 10"; ordinal where nothing else tells them apart.</summary>
    internal static int InReadingOrder(string a, string b)
    {
        int i = 0, j = 0;
        while (i < a.Length && j < b.Length)
        {
            if (char.IsAsciiDigit(a[i]) && char.IsAsciiDigit(b[j]))
            {
                int startA = i, startB = j;
                while (i < a.Length && char.IsAsciiDigit(a[i]))
                    i++;
                while (j < b.Length && char.IsAsciiDigit(b[j]))
                    j++;
                var digitsA = a[startA..i].TrimStart('0');
                var digitsB = b[startB..j].TrimStart('0');
                var byNumber = digitsA.Length != digitsB.Length
                    ? digitsA.Length.CompareTo(digitsB.Length)
                    : string.CompareOrdinal(digitsA, digitsB);
                if (byNumber != 0)
                    return byNumber;
                continue;
            }
            var byLetter = char.ToUpperInvariant(a[i]).CompareTo(char.ToUpperInvariant(b[j]));
            if (byLetter != 0)
                return byLetter;
            i++;
            j++;
        }
        var byLength = (a.Length - i).CompareTo(b.Length - j);
        return byLength != 0 ? byLength : string.CompareOrdinal(a, b);
    }

    // ── Rendering ──

    /// <summary>The request that renders the patch to a file, until its
    /// reply: the outcome is a file, which no widget shows, so it is said.</summary>
    private ulong? _rendering;

    /// <summary>The key a rendering holds: C 3 until the player says
    /// another.</summary>
    private byte RenderNote => (byte)Math.Clamp(settings.RenderNote ?? 48, 0, 127);

    /// <summary>How long a rendering's key is held, at most, in seconds,
    /// as the plugin has it.</summary>
    private const double MostRendered = 600;

    /// <summary>The patch played away from the host into a WAV file the
    /// plugin writes: the note and how long it is held, then where the
    /// file goes, which starts in the folder the last rendering went to,
    /// named for the instance and the note.</summary>
    private void RenderPatch()
    {
        if (files is null)
        {
            app.Announce("Files cannot be browsed here.");
            return;
        }
        AskNoteAndSeconds(null, (key, held) =>
        {
            var name = $"{_tree?.Name ?? "patch"} {KeyNames.Name(key)}.wav";
            files.PushSaveFile(Folder(settings.RenderFolder), name, path =>
            {
                if (path is null)
                    return;
                if (!path.EndsWith(".wav", StringComparison.OrdinalIgnoreCase))
                    path += ".wav";
                settings.RenderFolder = Path.GetDirectoryName(path);
                _rendering = Send(new Render(key, held, 0.8f, path)) ? _requests : null;
            });
        });
    }

    /// <summary>The note and how long it is held, as a rendering or a
    /// measure asks them: the note starts as the one last rendered, which it
    /// then becomes; <paramref name="more"/> adds what else a dialog asks,
    /// after the seconds.</summary>
    private void AskNoteAndSeconds(Action<Dialog>? more, Action<byte, double> then)
    {
        var dialog = app.OpenDialog();
        var note = new EditBox(dialog, "Note", KeyNames.Name(RenderNote));
        var seconds = new EditBox(dialog, "Seconds", "1")
        {
            KeyHelp = "How long the key is held. The sound goes on after it until the patch is silent, 30 seconds at most.",
        };
        more?.Invoke(dialog);
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            if (KeyNames.FromName(note.Text) is not { } key)
            {
                app.Announce("Note: a note and octave, such as C 3 or F sharp 2, or a MIDI number.");
                return;
            }
            if (!double.TryParse(seconds.Text.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var held)
                || !(held > 0 && held <= MostRendered))
            {
                app.Announce($"Seconds: a number above 0, {Number(MostRendered)} at most.");
                return;
            }
            settings.RenderNote = key;
            dialog.Close();
            then(key, held);
        };
        app.SetPrimary(ok);
        note.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>Runs <paramref name="then"/> once the file dialog that
    /// called back has closed, in the same tick. Lightspeed's file dialogs
    /// deliver the path and then close, and a dialog closing ends a held
    /// reading: held in the callback, the tree was read at once as it was,
    /// and then again as the plugin's answer made it, so a table loaded
    /// was heard first by the old one's name (Rory, 29 September 2026).
    /// Held after the close, it is withheld as a hold after any other
    /// dialog is.</summary>
    private void AfterClosing(Action then) => app.Post(then);

    private void AskName(Module module) =>
        AskText("Name", module.Name, name => SendAndGo(new Rename(module.Id, name)));

    /// <summary>Words, in a box holding the ones they replace; nothing is
    /// sent where they are unchanged. Where the words are a formula, its
    /// snippets are in a list beside the box.</summary>
    private void AskText(string? name, string current, Action<string> done, IReadOnlyList<Snippet>? snippets = null)
    {
        var dialog = app.OpenDialog();
        var box = new EditBox(dialog, name, current);
        if (snippets is not null)
            Snippets.Beside(dialog, snippets, box);
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            dialog.Close();
            var text = box.Text.Trim();
            if (text != current)
                done(text);
        };
        app.SetPrimary(ok);
        box.Focus();
        dialog.AnnounceOpened();
    }
}
