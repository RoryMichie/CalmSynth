using System.Globalization;
using Lightspeed.Core;
using Lightspeed.Files;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>What the wavetable editor remembers from one opening to the
/// next: the formulas last typed, which are long to type again after a
/// slip.</summary>
internal sealed class TableMemory
{
    public string Wave { get; set; } = "";
    public string Amplitude { get; set; } = "";
    public string Phase { get; set; } = "";
    public string SortFormula { get; set; } = "";
    public string PreRoll { get; set; } = "0";
    /// <summary>A resample's length, in minims while TempoSync is on and
    /// in seconds otherwise: Serum's bar to begin with.</summary>
    public string ResampleLength { get; set; } = "2";
    public bool TempoSync { get; set; } = true;
    public ResampleNormalize Normalize { get; set; } = ResampleNormalize.Table;

    /// <summary>The second table the formulas may read, and its name as
    /// the button says it; none to begin with.</summary>
    public SecondTable? Second { get; set; }
    public string SecondName { get; set; } = "none";
}

/// <summary>A list of the wavetable editor's, which carries its commands
/// so that the palette finds them from either list, and gives Delete to
/// its owner.</summary>
internal sealed class TableList : ListBox, ICommandOwner
{
    public CommandSet Commands { get; }

    /// <summary>Delete was pressed on the item under the cursor.</summary>
    public event Action? Deleted;

    public TableList(IWidgetContainer parent, string name, IReadOnlyList<string> items, bool numbered, CommandSet commands)
        : base(parent, name, items, numbered: numbered, activateItems: true)
    {
        Commands = commands;
    }

    protected override bool OnInput(in InputEvent input)
    {
        if (Commands.TryHandle(input))
            return true;
        if (input.Kind == InputKind.DeleteForward)
        {
            Post(() => Deleted?.Invoke());
            return true;
        }
        return base.OnInput(input);
    }

    public override bool ReservesKey(KeyCombo combo) =>
        Commands.Reserves(combo) || base.ReservesKey(combo);
}

/// <summary>The wavetable editor: a wavetable oscillator's table as two
/// lists, its frames and the harmonics of the frame the cursor is on, and
/// commands that change it by formula, by sorting, by playing the patch
/// into it, and frame by frame. The plugin does the work and holds the
/// table: the editor asks, and shows what the plugin read back.</summary>
internal sealed class WavetableEditor
{
    /// <summary>The most frames a table has, as the plugin has it.</summary>
    private const int MostFrames = 1024;

    /// <summary>How many harmonics a frame has.</summary>
    private const int Harmonics = 1024;

    /// <summary>How many places a curve is read at: every eighth from -1
    /// to 1.</summary>
    private const int Points = 17;

    /// <summary>How the module reads its frames, which sets what the lines
    /// say; a module's kind, and so this, does not change while the editor
    /// is open.</summary>
    private readonly TableReads _reads;

    private readonly SruiApp _app;
    private readonly Func<Command, ulong?> _ask;
    private readonly Func<Module?> _module;
    /// <summary>The patch's modules, for a second table from another.</summary>
    private readonly Func<IReadOnlyList<Module>> _modules;
    private readonly FileDialogs? _files;
    /// <summary>Makes the preview of the recording under the cursor in a
    /// file dialog a recording is chosen in, as a sampler's has.</summary>
    private readonly Func<PatchView.FilePreview>? _preview;
    private readonly CalmSynthSettings _settings;
    private readonly TableMemory _memory;
    private readonly uint _id;
    private readonly Dialog _dialog;
    private readonly Label _title;
    private readonly TableList _frames;
    private readonly TableList _harmonics;
    private TableReading _table;
    /// <summary>The frame whose harmonics the second list shows, from 1.</summary>
    private uint _shown;
    /// <summary>The latest reading asked for: an earlier one's answer is
    /// stale, and is passed over.</summary>
    private ulong? _reading;
    /// <summary>Requests of the editor's awaiting their replies.</summary>
    private readonly HashSet<ulong> _mine = [];
    private ulong? _saving;
    /// <summary>An import asked for, and what follows it once the table is
    /// in: its frequencies lined up and an MSEG to play it through, or
    /// nothing.</summary>
    private (ulong Request, AfterImport? Then)? _importing;
    /// <summary>The request that renames the table, until its reply: the
    /// name is in the dialog's title, which the cursor is never on, so the
    /// outcome is said.</summary>
    private ulong? _renaming;
    /// <summary>Whether the reading is held from a dialog's closing until
    /// the table it changed has been read back.</summary>
    private bool _held;
    /// <summary>Whether the line under the cursor is to be said when the
    /// table is next read back, changed or not: the outcome of a change
    /// asked for by a key alone.</summary>
    private bool _say;
    /// <summary>Where the frames' cursor goes when the table is next read
    /// back: a frame moved takes the cursor with it.</summary>
    private int? _landing;

    public bool IsOpen { get; private set; } = true;

    /// <summary>The dialog closed, by Escape or because its module went.</summary>
    public event Action? Closed;

    public WavetableEditor(
        SruiApp app, Func<Command, ulong?> ask, Func<Module?> module, uint id, TableReading table,
        FileDialogs? files, CommandBindings? bindings, CalmSynthSettings settings, TableMemory memory,
        Func<IReadOnlyList<Module>>? modules = null, Func<PatchView.FilePreview>? preview = null)
    {
        _preview = preview;
        _app = app;
        _ask = ask;
        _module = module;
        _modules = modules ?? (() => []);
        _id = id;
        _table = table;
        _files = files;
        _settings = settings;
        _memory = memory;
        _dialog = app.OpenDialog();
        _dialog.Closed += () =>
        {
            IsOpen = false;
            Release();
            Closed?.Invoke();
        };
        _reads = table.ReadsAs;
        _title = new Label(_dialog, Title(table));
        var commands = new CommandSet(bindings, "CalmSynth wavetable");
        _frames = new TableList(_dialog, "Frames",
            Enumerable.Range(0, table.Frames.Count).Select(i => FrameLine(table, i)).ToList(), numbered: true, commands);
        // A curve is read at its points, not by its harmonics, which say nothing of how it shapes.
        _harmonics = new TableList(_dialog, _reads == TableReads.Curve ? "Points" : "Harmonics",
            Enumerable.Range(1, SecondCount).Select(h => SecondLine(table, h)).ToList(), numbered: false, commands);
        _shown = table.Frame?.Frame ?? 1;
        _frames.SelectedIndex = (int)_shown - 1;
        _frames.Changed += Read;
        _frames.Activated += _harmonics.Focus;
        _frames.Deleted += () => Edit(new RemoveEdit(Frame, Frame));
        _harmonics.Activated += () =>
        {
            if (_reads == TableReads.Curve)
                _app.Announce(PointsAreRead);
            else
                EditHarmonic();
        };
        _harmonics.Deleted += () =>
        {
            if (_reads == TableReads.Curve)
                _app.Announce(PointsAreRead);
            else
                Edit(new HarmonicEdit(Frame, Harmonic, 0, 0));
        };
        AddCommands(commands);
        _frames.Focus();
        _dialog.AnnounceOpened();
    }

    // ── What is said ──

    private static string Title(TableReading table) => table.ReadsAs switch
    {
        TableReads.Response => $"Filter table {table.Name}",
        TableReads.Curve => $"Shaper table {table.Name}",
        _ => $"Wavetable {table.Name}",
    };

    /// <summary>What Enter or Delete on a curve's point says: a curve is
    /// changed by formula.</summary>
    internal const string PointsAreRead =
        "A curve's points are read, not set: change it with a wave formula, Ctrl+F, where u is the input from -1 to 1.";

    /// <summary>How many lines the second list has: a curve's points, or a
    /// frame's harmonics.</summary>
    private int SecondCount => _reads == TableReads.Curve ? Points : Harmonics;

    /// <summary>Frame i's line, from 0: in words, for a filter or shaper
    /// table, or by its measures.</summary>
    internal static string FrameLine(TableReading table, int i) =>
        table.Said is { } said && i < said.Count ? said[i] : FrameLine(table.Frames[i]);

    /// <summary>The second list's line h, from 1: a curve's point, a
    /// response's harmonic, or a wave's harmonic.</summary>
    internal static string SecondLine(TableReading table, int h) => table.ReadsAs switch
    {
        TableReads.Curve => PointLine(table.Frame, h),
        TableReads.Response => ResponseLine(table.Frame, h, table.Reference ?? 24),
        _ => HarmonicLine(table.Frame, h),
    };

    /// <summary>A curve's point: the input, every eighth from -1 to 1, and
    /// what comes out.</summary>
    internal static string PointLine(FrameReading? frame, int point)
    {
        var input = -1 + (point - 1) / 8.0;
        var output = frame?.Points is { } points && point <= points.Count ? points[point - 1] : 0;
        return $"at {Short(input)}, {Short(output, 3)}";
    }

    /// <summary>A response's harmonic: its number, where it is against the
    /// cutoff, and its gain in dB, to a tenth.</summary>
    internal static string ResponseLine(FrameReading? frame, int harmonic, float reference)
    {
        var amplitude = frame is not null && harmonic <= frame.Amplitudes.Count ? frame.Amplitudes[harmonic - 1] : 0;
        var gain = amplitude > 0 ? Decibels(amplitude) : "nothing";
        return $"{harmonic}, {Short(harmonic / reference, 3)} times the cutoff, {gain}";
    }

    /// <summary>An amplitude as dB, to a tenth: "-3.0 dB", "+6.0 dB".</summary>
    internal static string Decibels(double amplitude)
    {
        var db = Math.Round(20 * Math.Log10(amplitude), 1);
        return db == 0 ? "0.0 dB" : db.ToString("+0.0;-0.0", CultureInfo.InvariantCulture) + " dB";
    }

    /// <summary>A number to so many figures that count, four unless said.</summary>
    internal static string Short(double value, int figures = 4)
    {
        if (value == 0 || !double.IsFinite(value))
            return "0";
        var decimals = Math.Clamp(figures - 1 - (int)Math.Floor(Math.Log10(Math.Abs(value))), 0, 12);
        return Math.Round(value, decimals).ToString("0.############", CultureInfo.InvariantCulture);
    }

    /// <summary>A frame's line: how bright it is, its peak, and how many
    /// harmonics it has, each to three figures; its place among the frames
    /// is the list's to say, and follows the words and not a number.</summary>
    internal static string FrameLine(FrameMeasure frame) =>
        frame.Peak == 0
            ? "silent"
            : $"brightness {Short(frame.Brightness, 3)}, peak {Short(frame.Peak, 3)}, "
              + $"{frame.Harmonics} {(frame.Harmonics == 1 ? "harmonic" : "harmonics")}";

    /// <summary>A harmonic's line: its number, which typed digits find, its
    /// amplitude, and its phase where it has one, to a thousandth of a
    /// cycle.</summary>
    internal static string HarmonicLine(FrameReading? frame, int harmonic)
    {
        var amplitude = frame is not null && harmonic <= frame.Amplitudes.Count ? frame.Amplitudes[harmonic - 1] : 0;
        var phase = frame is not null && harmonic <= frame.Phases.Count ? Math.Round(frame.Phases[harmonic - 1], 3) : 0;
        var line = $"{harmonic}, {Short(amplitude)}";
        return amplitude != 0 && phase != 0 && phase != 1
            ? $"{line}, phase {phase.ToString("0.###", CultureInfo.InvariantCulture)}"
            : line;
    }

    // ── What the plugin says ──

    /// <summary>A reply: true where it answers a request of the editor's,
    /// which the patch tree then leaves alone.</summary>
    public bool Replied(Reply reply)
    {
        if (!_mine.Remove(reply.Id))
            return false;
        if (reply.Error is { } error)
        {
            _say = false;
            _landing = null;
            Release();
            _app.Announce(error);
        }
        else if (_importing is { } pending && pending.Then is { } then && reply.Id == pending.Request)
        {
            Ask(then);
        }
        if (_importing?.Request == reply.Id)
            _importing = null;
        else if (reply.Id == _saving)
        {
            _app.Announce("Saved.");
        }
        else if (reply.Id == _renaming)
        {
            _app.Announce("Renamed.");
        }
        else if (reply.Table is { } table && reply.Id == _reading)
        {
            Show(table);
        }
        if (reply.Id == _saving)
            _saving = null;
        if (reply.Id == _renaming)
            _renaming = null;
        return true;
    }

    /// <summary>The patch changed, by the editor's hand or another's: the
    /// table is read again, and the editor closes where its module has
    /// gone or is a wavetable oscillator no longer.</summary>
    public void Patched()
    {
        if (!IsOpen)
            return;
        if (_module() is not { } module || !module.Settings.Any(setting => setting.Value is TableValue))
        {
            _dialog.Close(nested: true);
            return;
        }
        Read();
    }

    /// <summary>The frame the frames' cursor is on, from 1.</summary>
    private uint Frame => (uint)Math.Max(_frames.SelectedIndex, 0) + 1;

    /// <summary>The harmonic the harmonics' cursor is on, from 1.</summary>
    private uint Harmonic => (uint)Math.Max(_harmonics.SelectedIndex, 0) + 1;

    private ulong? Ask(Command command)
    {
        var id = _ask(command);
        if (id is { } sent)
            _mine.Add(sent);
        else
            _app.Announce("The synth has gone.");
        return id;
    }

    /// <summary>Asks for the table again, with the harmonics of the frame
    /// the cursor is on, or of the frame it is about to land on.</summary>
    private void Read() =>
        _reading = Ask(new ReadTable(_id, _landing is { } landing ? (uint)landing + 1 : Frame));

    /// <summary>Puts a reading into the two lists: lines change in place,
    /// so that the reader hears what changed under the cursor and not the
    /// list again.</summary>
    private void Show(TableReading table)
    {
        _table = table;
        if (_title.Name != Title(table))
            _title.Name = Title(table);
        for (var i = 0; i < table.Frames.Count; i++)
        {
            var line = FrameLine(table, i);
            if (i >= _frames.Items.Count)
                _frames.Add(line);
            else if (_frames.Items[i].Value != line)
                _frames.Items[i].Value = line;
        }
        while (_frames.Items.Count > table.Frames.Count)
            _frames.RemoveAt(_frames.Items.Count - 1);
        if (_landing is { } landing)
        {
            _frames.SelectedIndex = landing;
            _landing = null;
        }
        if (table.Frame is { } frame)
        {
            _shown = frame.Frame;
            for (var h = 1; h <= SecondCount; h++)
            {
                var line = SecondLine(table, h);
                if (_harmonics.Items[h - 1].Value != line)
                    _harmonics.Items[h - 1].Value = line;
            }
        }
        // The lines were written on the items themselves, which the list is told of.
        _frames.SelectedIndex = _frames.SelectedIndex;
        _harmonics.SelectedIndex = _harmonics.SelectedIndex;
        if (_say)
        {
            _say = false;
            (_harmonics.IsFocused ? _harmonics : _frames).RereadItem();
        }
        Release();
    }

    private void Release()
    {
        if (!_held)
            return;
        _held = false;
        _app.ReleaseReading();
    }

    // ── Changes ──

    /// <summary>Asks for a change by a key alone: its outcome is the line
    /// under the cursor, said once the table has been read back.</summary>
    private void Edit(TableEdit edit)
    {
        if (Ask(new EditTable(_id, edit)) is not null)
            _say = true;
    }

    /// <summary>Asks for a change as its dialog closes: the reading is
    /// held until the table has been read back, so the list is heard once,
    /// as it has become.</summary>
    private void EditAndGo(Command command)
    {
        if (Ask(command) is null)
            return;
        _app.HoldReading();
        _held = true;
    }

    /// <summary>A whole number in a box, from <paramref name="least"/> to
    /// <paramref name="most"/>, or null with the reason said.</summary>
    private uint? Whole(EditBox box, int least, int most)
    {
        if (uint.TryParse(box.Text.Trim(), NumberStyles.None, CultureInfo.InvariantCulture, out var value)
            && value >= least && value <= most)
            return value;
        _app.Announce($"{box.Name}: a whole number from {least} to {most}.");
        return null;
    }

    private double? Number(EditBox box, string unit = "")
    {
        if (Values.Parse(box.Text, unit) is { } value)
            return value;
        _app.Announce($"{box.Name}: not a number.");
        return null;
    }

    /// <summary>What F1 says in a formula's box: the names it may use.</summary>
    private const string FormulaHelp =
        "Arithmetic with plus, minus, times, divide, percent for the remainder, and caret for a power; "
        + "brackets; comparisons, each 1 or 0; and, or, not. "
        + "Functions: sin, cos, tan, asin, acos, atan, atan2, sinh, cosh, tanh, in radians; exp, ln, log2, log10, sqrt, pow; "
        + "abs, sign, floor, ceil, round, frac, mod; min, max, clamp, lerp; if of a test, then, otherwise; db of decibels. "
        + "Numbers: pi, tau, e, and rand, drawn afresh from minus 1 to 1. "
        + "Everywhere: frame, the frame's number; frames, how many there are; z, from 0 at the first frame made to 1 at the last; "
        + "amp of h and phase of h, any harmonic as it is, or amp of h comma frame in another frame. "
        + "With a second table chosen by the Second table button: wave2 of x, amp2 of h, and phase2 of h read it, and w2, a2, and p2 "
        + "are it where the formula is; its frame is the one as far through its frames as this one is through those made, "
        + "or amp2 of h comma frame. ";

    /// <summary>Said first, where the box has snippets beside it.</summary>
    private const string SnippetsHelp =
        "Alt+S goes to the snippets, formulas ready made: Enter on one puts it in the box. ";

    private const string WaveHelp = SnippetsHelp + FormulaHelp
        + "A wave formula gives each sample: x is its place in the cycle, from 0 up to 1; w is the wave as it is there; "
        + "wave of x is the wave anywhere else. A sine is sin(tau * x).";

    private const string HarmonicsHelp = SnippetsHelp + FormulaHelp
        + "An amplitude formula gives each harmonic's amplitude, where 1 is full scale: h is its number, a its amplitude as it is, "
        + "p its phase as it is. A saw is 1 / h; a square is if(h % 2 == 1, 1 / h, 0). "
        + "A phase formula gives its phase in cycles: 0 is a sine, 0.25 a cosine. Left blank, the phases stay as they are.";

    private const string ShaperHelp = SnippetsHelp + FormulaHelp
        + "A shaper's wave formula gives its curve: u is the input, from -1 to 1, and the formula what comes out; "
        + "w is the curve as it is there. Straight through is u; a soft clip is tanh(3 * u) / tanh(3).";

    private const string ResponseHelp = SnippetsHelp + FormulaHelp
        + "An amplitude formula gives each harmonic's gain, where 1 is 0 dB: r is its frequency over the cutoff, "
        + "so 1 is the cutoff and 2 an octave above; a is its gain as it is; db of x is x decibels as a gain. "
        + "A low pass is 1 / sqrt(1 + r ^ 4). With the cutoff at 440 hertz and key tracking at 1, r is the note's harmonic, "
        + "so a comb's teeth fall on the note; a vowel wants the cutoff at 1 kilohertz and no key tracking, so that r is kilohertz. "
        + "A phase formula gives each phase in cycles, heard only in original phase; left blank, the phases stay as they are.";

    private const string SortHelp = FormulaHelp
        + "A formula about a frame gives the number the frames are put in order of: peak, rms, crest, brightness, harmonics, "
        + "highest, dc, and odd are the frame's measures.";

    /// <summary>The boxes every formula's dialog ends with: the first and
    /// last frame it makes, which start as the whole table (Rory, 1 November
    /// 2026: the first frame should be 1 by default, and the last the
    /// table's last).</summary>
    private (EditBox First, EditBox Last) Range(Dialog dialog) => (
        new EditBox(dialog, "First frame", "1"),
        new EditBox(dialog, "Last frame", _table.Frames.Count.ToString(CultureInfo.InvariantCulture)));

    /// <summary>How many frames a snippet over the frames makes where the
    /// range was one frame: z in steps of a sixty-third.</summary>
    private const int SpreadFrames = 64;

    /// <summary>A snippet chosen: one over the frames, with a range of one
    /// frame, would make nothing of them, so the last frame becomes the
    /// 64th, and that is said.</summary>
    private void Spread(Snippet snippet, (EditBox First, EditBox Last)? range)
    {
        if (!snippet.OverTheFrames || range is not var (first, last) || first.Text.Trim() != last.Text.Trim())
            return;
        var to = SpreadFrames.ToString(CultureInfo.InvariantCulture);
        last.ReplaceRange(0, last.Length, to);
        _app.Announce($"Last frame {to}, for a formula over the frames.");
    }

    private void WaveFormula()
    {
        var dialog = _app.OpenDialog();
        var shaper = _reads == TableReads.Curve;
        var formula = new EditBox(dialog, "Wave formula", _memory.Wave) { KeyHelp = shaper ? ShaperHelp : WaveHelp };
        (EditBox, EditBox)? range = null;
        Snippets.Beside(dialog, shaper ? Snippets.Shaper : Snippets.Wave, formula, chosen: snippet => Spread(snippet, range));
        SecondTableButton(dialog);
        range = Range(dialog);
        var (first, last) = range.Value;
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            _memory.Wave = formula.Text.Trim();
            if (Whole(first, 1, MostFrames) is not { } from || Whole(last, (int)from, MostFrames) is not { } to)
                return;
            dialog.Close();
            EditAndGo(new EditTable(_id, new FormulaEdit(TableAbout.Wave, from, to, _memory.Wave, With: With(_memory.Wave))));
        };
        _app.SetPrimary(ok);
        formula.Focus();
        dialog.AnnounceOpened();
    }

    private void HarmonicFormula()
    {
        var dialog = _app.OpenDialog();
        var response = _reads == TableReads.Response;
        var help = response ? ResponseHelp : HarmonicsHelp;
        var amplitude = new EditBox(dialog, "Amplitude formula", _memory.Amplitude) { KeyHelp = help };
        var phase = new EditBox(dialog, "Phase formula", _memory.Phase) { KeyHelp = help };
        (EditBox, EditBox)? range = null;
        Snippets.Beside(dialog, response ? Snippets.Response : Snippets.Harmonics, amplitude, phase, snippet => Spread(snippet, range));
        SecondTableButton(dialog);
        range = Range(dialog);
        var (first, last) = range.Value;
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            _memory.Amplitude = amplitude.Text.Trim();
            _memory.Phase = phase.Text.Trim();
            if (Whole(first, 1, MostFrames) is not { } from || Whole(last, (int)from, MostFrames) is not { } to)
                return;
            dialog.Close();
            EditAndGo(new EditTable(_id, new FormulaEdit(
                TableAbout.Harmonics, from, to, _memory.Amplitude, _memory.Phase.Length == 0 ? null : _memory.Phase,
                With(_memory.Amplitude, _memory.Phase))));
        };
        _app.SetPrimary(ok);
        amplitude.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>What frames are sorted by, as the list has them, and each
    /// one's formula; the last is the player's own.</summary>
    private static readonly (string Name, string Key)[] Sorts =
    [
        ("brightness", "brightness"),
        ("level", "rms"),
        ("peak", "peak"),
        ("crest", "crest"),
        ("number of harmonics", "harmonics"),
        ("highest harmonic", "highest"),
        ("odd share", "odd"),
        ("first harmonic", "amp(1)"),
        ("formula", ""),
    ];

    private void Sort()
    {
        var dialog = _app.OpenDialog();
        var by = new ListBox(dialog, "Sort by", Sorts.Select(sort => sort.Name).ToList());
        var greatest = new CheckBox(dialog, "Greatest first");
        var formula = new EditBox(dialog, "Formula", _memory.SortFormula) { KeyHelp = SortHelp };
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            _memory.SortFormula = formula.Text.Trim();
            var key = Sorts[Math.Max(by.SelectedIndex, 0)].Key;
            if (key.Length == 0)
                key = _memory.SortFormula;
            if (key.Length == 0)
            {
                _app.Announce("Formula: type what the frames are sorted by.");
                return;
            }
            dialog.Close();
            EditAndGo(new EditTable(_id, new SortEdit(1, (uint)_table.Frames.Count, key, greatest.Checked)));
        };
        _app.SetPrimary(ok);
        by.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>The key a resampling plays and a frame is heard at: C 3
    /// until the player says another.</summary>
    private byte Note => (byte)Math.Clamp(_settings.WavetableNote ?? 48, 0, 127);

    /// <summary>Resamples the patch as Serum does: one key held at a rate
    /// where its period is a frame, frame after frame a period each. The
    /// length is in minims with tempo sync, at F0 and the tempo that makes
    /// them last as long, 2 being Serum's bar; in seconds without it, the
    /// key the one whose periods last nearest.</summary>
    private void Resample()
    {
        var dialog = _app.OpenDialog();
        var length = new EditBox(dialog, "Length", _memory.ResampleLength);
        var synced = new CheckBox(dialog, "Tempo sync, length in minims") { Checked = _memory.TempoSync };
        var frames = new EditBox(dialog, "Frames", "256");
        var preRoll = new EditBox(dialog, "Pre-roll seconds", _memory.PreRoll);
        var normalize = new ListBox(dialog, "Normalize", ["each frame", "whole table", "off"])
        {
            SelectedIndex = (int)_memory.Normalize,
        };
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            if (Number(length) is not { } asked || Whole(frames, 1, MostFrames) is not { } count)
                return;
            if (PreRollOf(preRoll.Text) is not { } before)
            {
                _app.Announce("Pre-roll seconds: a number of seconds, such as 3.5, or a range to draw from, such as 2-8.");
                return;
            }
            _memory.ResampleLength = length.Text.Trim();
            _memory.TempoSync = synced.Checked;
            _memory.Normalize = (ResampleNormalize)Math.Max(normalize.SelectedIndex, 0);
            _memory.PreRoll = preRoll.Text.Trim();
            dialog.Close();
            if (before.Drawn)
                _app.Announce($"Pre-roll {before.Seconds.ToString("0.###", CultureInfo.InvariantCulture)} seconds.");
            EditAndGo(new EditTable(_id, new ResampleEdit(asked, synced.Checked, count, 0.8f,
                before.Seconds > 0 ? before.Seconds : null, _memory.Normalize)));
        };
        _app.SetPrimary(ok);
        length.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>A pre-roll from its box: seconds, nothing for none, or a
    /// range "a-b" drawn from at random, saying it was drawn; null where it
    /// is none of these. 60 seconds at most, as the plugin takes.</summary>
    internal static (double Seconds, bool Drawn)? PreRollOf(string text, Random? random = null)
    {
        text = text.Trim();
        if (text.Length == 0)
            return (0, false);
        static double? Seconds(string part) =>
            Values.Parse(part, "seconds") is { } value && value >= 0 && value <= 60 ? value : null;
        var dash = text.IndexOf('-', 1);
        if (dash < 0)
            return Seconds(text) is { } exact ? (exact, false) : null;
        if (Seconds(text[..dash]) is not { } low || Seconds(text[(dash + 1)..]) is not { } high || high < low)
            return null;
        return (low + (random ?? Random.Shared).NextDouble() * (high - low), true);
    }

    private void Resize()
    {
        var dialog = _app.OpenDialog();
        var frames = new EditBox(dialog, "Frames", _table.Frames.Count.ToString(CultureInfo.InvariantCulture));
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            if (Whole(frames, 1, MostFrames) is not { } count)
                return;
            dialog.Close();
            EditAndGo(new EditTable(_id, new ResizeEdit(count)));
        };
        _app.SetPrimary(ok);
        frames.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>Every frame, or the one in the list, brought toward a slope:
    /// the tilt that creeps in when a table is resampled over and over taken
    /// out, and what is finer than the width kept.</summary>
    private void Flatten()
    {
        var dialog = _app.OpenDialog();
        var slope = new EditBox(dialog, "Slope in dB an octave", "-6");
        var amount = new EditBox(dialog, "Amount", "1");
        var width = new EditBox(dialog, "Width in octaves", "0.5");
        var only = new CheckBox(dialog, "This frame only");
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            if (Number(slope) is not { } s || Number(amount) is not { } a || Number(width) is not { } w)
                return;
            if (s < -48 || s > 48)
            {
                _app.Announce("Slope: from -48 to 48 dB an octave; -6 is a saw's.");
                return;
            }
            if (a < 0 || a > 1)
            {
                _app.Announce("Amount: from 0 to 1.");
                return;
            }
            if (w < 0 || w > 4)
            {
                _app.Announce("Width: from 0 to 4 octaves.");
                return;
            }
            dialog.Close();
            var (first, last) = only.Checked ? (Frame, Frame) : (1u, (uint)_table.Frames.Count);
            EditAndGo(new EditTable(_id, new FlattenEdit(first, last, s, a, w)));
        };
        _app.SetPrimary(ok);
        slope.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>The table called something else: what the patch shows it
    /// as, and what a file saved from here is first named. Nothing is sent
    /// where the name is as it was.</summary>
    private void Rename()
    {
        var dialog = _app.OpenDialog();
        var name = new EditBox(dialog, "Name", _table.Name);
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            var text = name.Text.Trim();
            if (text.Length == 0)
            {
                _app.Announce("Name: a name has something in it.");
                return;
            }
            dialog.Close();
            if (text == _table.Name || Ask(new EditTable(_id, new RenameEdit(text))) is not { } sent)
                return;
            _renaming = sent;
            _app.HoldReading();
            _held = true;
        };
        _app.SetPrimary(ok);
        name.Focus();
        dialog.AnnounceOpened();
    }

    private void EditHarmonic()
    {
        var (frame, harmonic) = (Frame, Harmonic);
        var reading = _table.Frame is { } shown && shown.Frame == frame ? shown : null;
        var at = (int)harmonic - 1;
        var dialog = _app.OpenDialog();
        var was = reading is not null && at < reading.Amplitudes.Count ? reading.Amplitudes[at] : 0;
        // A response's harmonic is a gain, set in dB; nothing below -120 dB.
        var response = _reads == TableReads.Response;
        var amplitude = response
            ? new EditBox(dialog, "Gain in dB", was > 0 ? Short(Math.Round(20 * Math.Log10(was), 2)) : "-120")
            : new EditBox(dialog, "Amplitude", Short(was));
        var phase = new EditBox(dialog, "Phase",
            Short(reading is not null && at < reading.Phases.Count ? Math.Round(reading.Phases[at], 3) : 0));
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            if (Number(amplitude) is not { } loud || Number(phase) is not { } turned)
                return;
            if (response)
                loud = loud <= -120 ? 0 : Math.Pow(10, loud / 20);
            dialog.Close();
            EditAndGo(new EditTable(_id, new HarmonicEdit(frame, harmonic, loud, turned)));
        };
        _app.SetPrimary(ok);
        amplitude.Focus();
        dialog.AnnounceOpened();
    }

    private void Move(int by)
    {
        var from = (int)Frame;
        var to = from + by;
        if (to < 1 || to > _table.Frames.Count)
        {
            _app.Announce(by < 0 ? "Already first." : "Already last.");
            return;
        }
        if (Ask(new EditTable(_id, new MoveEdit((uint)from, (uint)to))) is not null)
            _landing = to - 1;
    }

    /// <summary>Plays the frame under the cursor: the oscillator's frame
    /// is put there, as Serum's editor puts it, and a note played on the
    /// instance.</summary>
    private void Hear()
    {
        if (_module() is not { } module)
            return;
        var port = module.Inputs.ToList().FindIndex(input => input.Name == "frame");
        if (port < 0)
        {
            _app.Announce("This oscillator has no frame to set.");
            return;
        }
        var position = _table.Frames.Count > 1 ? (float)(Frame - 1) / (_table.Frames.Count - 1) : 0;
        if (Ask(new SetRest(_id, (uint)port, position)) is null)
            return;
        Ask(new Play([new PlayedNote(0, Note, 0.8f), new PlayedNote(0.75, Note, null)]));
    }

    // ── The second table ──

    private static readonly System.Text.RegularExpressions.Regex ReadsSecond =
        new(@"\b(wave2|amp2|phase2|w2|a2|p2)\b", System.Text.RegularExpressions.RegexOptions.IgnoreCase);

    /// <summary>The second table, for formulas that read it: one that does
    /// not is sent without, so that a second table gone from the patch
    /// refuses only what needs it.</summary>
    private SecondTable? With(params string[] formulas) =>
        formulas.Any(formula => ReadsSecond.IsMatch(formula)) ? _memory.Second : null;

    /// <summary>The button after the snippets that says which second table
    /// the formulas read, and chooses another (Rory, 1 November 2026: import
    /// a second wavetable into the formula dialog, as Serum masks out
    /// harmonics from another or merges two).</summary>
    private void SecondTableButton(Dialog dialog)
    {
        var button = new Button(dialog, SecondLabel());
        button.Activated += () => ChooseSecond(button);
    }

    private string SecondLabel() => $"Second table: {_memory.SecondName}";

    /// <summary>For a test, the file chosen as a second table in place of
    /// the open dialog.</summary>
    internal static string? TestSecondPath;

    /// <summary>A list of what the second table may be: none, each other
    /// module in the patch with a table, by its name and its table's, and a
    /// file, opened where this kind of table was last opened.</summary>
    private void ChooseSecond(Button button)
    {
        void Set(SecondTable? second, string name)
        {
            _memory.Second = second;
            _memory.SecondName = name;
            button.Name = SecondLabel();
        }
        var options = new List<(string Label, SecondTable? Chosen, Action Choose)> { ("None", null, () => Set(null, "none")) };
        foreach (var module in _modules())
            if (module.Id != _id && module.Settings.Select(setting => setting.Value).OfType<TableValue>().FirstOrDefault() is { } table)
            {
                var second = new SecondTableOfModule(module.Id);
                options.Add(($"{module.Name}, {table.Name}", second, () => Set(second, module.Name)));
            }
        options.Add(("From a file", null, () =>
        {
            void Opened(string path)
            {
                SetTableFolder(Path.GetDirectoryName(path));
                Set(new SecondTableFromFile(path), Path.GetFileNameWithoutExtension(path));
            }
            if (TestSecondPath is { } chosen)
            {
                Opened(chosen);
                return;
            }
            if (!HasFiles())
                return;
            _files!.PushOpenFile(Folder(TableFolder), path =>
            {
                if (path is not null)
                    Opened(path);
            });
        }));
        var dialog = _app.OpenDialog();
        var current = _memory.Second is SecondTableFromFile
            ? options.Count - 1
            : options.FindIndex(option => option.Chosen is not null && option.Chosen == _memory.Second);
        var list = new ListBox(dialog, "", [.. options.Select(option => option.Label)], activateItems: true)
        {
            SelectedIndex = current >= 0 ? current : 0,
        };
        list.Activated += () =>
        {
            var picked = list.SelectedIndex;
            dialog.Close();
            _app.Post(() => options[picked].Choose());
        };
        list.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>Where this kind of table was last opened or saved: an
    /// oscillator's, a filter table's, or a shaper table's.</summary>
    private string? TableFolder => _reads switch
    {
        TableReads.Response => _settings.FilterTableFolder ?? _settings.WavetableFolder,
        TableReads.Curve => _settings.ShaperTableFolder ?? _settings.WavetableFolder,
        _ => _settings.WavetableFolder,
    };

    private void SetTableFolder(string? folder)
    {
        switch (_reads)
        {
            case TableReads.Response: _settings.FilterTableFolder = folder; break;
            case TableReads.Curve: _settings.ShaperTableFolder = folder; break;
            default: _settings.WavetableFolder = folder; break;
        }
    }

    private static string Folder(string? remembered) =>
        remembered is { } folder && Directory.Exists(folder)
            ? folder
            : Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);

    private bool HasFiles()
    {
        if (_files is not null)
            return true;
        _app.Announce("Files cannot be browsed here.");
        return false;
    }

    private void Save()
    {
        if (!HasFiles())
            return;
        _files!.PushSaveFile(Folder(TableFolder), _table.Name + ".wav", path =>
        {
            if (path is null)
                return;
            if (!path.EndsWith(".wav", StringComparison.OrdinalIgnoreCase))
                path += ".wav";
            SetTableFolder(Path.GetDirectoryName(path));
            _saving = Ask(new SaveTable(_id, path));
        });
    }

    private void Open()
    {
        if (!HasFiles())
            return;
        _files!.PushOpenFile(Folder(TableFolder), path =>
        {
            if (path is null)
                return;
            SetTableFolder(Path.GetDirectoryName(path));
            // Once the file dialog has closed, as a dialog closing ends a held reading.
            _app.Post(() => EditAndGo(new LoadWavetable(_id, path)));
        });
    }

    /// <summary>A recording cut into frames, a period to each: the file,
    /// then its pitch, which is found where the box is left blank.</summary>
    private void Slice()
    {
        if (!HasFiles())
            return;
        var heard = _preview?.Invoke();
        _files!.PushOpenFile(Folder(_settings.SampleOpenFolder), path =>
        {
            heard?.Stop();
            if (path is null)
                return;
            _settings.SampleOpenFolder = Path.GetDirectoryName(path);
            _app.Post(() => SliceDialog(path));
        }, configure: heard is null ? null : heard.Follow);
    }

    private void SliceDialog(string path)
    {
        var dialog = _app.OpenDialog();
        var hertz = new EditBox(dialog, "Pitch in hertz", "")
        {
            KeyHelp = "The pitch of the recording, whose period becomes a frame. Left blank, it is found from the sound.",
        };
        var frames = new EditBox(dialog, "Most frames", "256");
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            double? pitch = null;
            if (hertz.Text.Trim().Length > 0)
            {
                if (Number(hertz, "Hz") is not { } said)
                    return;
                pitch = said;
            }
            if (Whole(frames, 1, MostFrames) is not { } most)
                return;
            dialog.Close();
            EditAndGo(new EditTable(_id, new SliceEdit(path, pitch, most)));
        };
        _app.SetPrimary(ok);
        hertz.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>Ctrl+V: the file on Lightspeed's file clipboard as the
    /// table, or a recording imported into it, a filter or shaper table's,
    /// or cut into frames, an oscillator's; asked which where it could be
    /// more than one (Rory, 19 October 2026).</summary>
    private void Paste()
    {
        var clipboard = FileClipboard.Shared;
        if (clipboard.IsEmpty)
        {
            _app.Announce("Nothing on the file clipboard. Copy a file in an explorer tab.");
            return;
        }
        var path = clipboard.Paths[0];
        var name = Path.GetFileName(path);
        if (!File.Exists(path))
        {
            _app.Announce(Directory.Exists(path) ? $"{name} is a folder." : $"{name} is gone.");
            return;
        }
        var extension = Path.GetExtension(path);
        var options = new List<(string Label, Action Paste)>();
        if (extension.Equals(".wav", StringComparison.OrdinalIgnoreCase) || extension.Equals(".wt", StringComparison.OrdinalIgnoreCase))
            options.Add(("Wavetable", () =>
            {
                _settings.WavetableFolder = Path.GetDirectoryName(path);
                EditAndGo(new LoadWavetable(_id, path));
            }));
        if (extension.Equals(".wav", StringComparison.OrdinalIgnoreCase))
        {
            _settings.SampleOpenFolder = Path.GetDirectoryName(path);
            options.Add(_reads == TableReads.Wave
                ? ("Cut a recording into frames", () => SliceDialog(path))
                : ("Import recording", () => ImportDialog(path)));
        }
        if (options.Count == 0)
        {
            _app.Announce($"A table takes no {name}.");
            return;
        }
        if (options.Count == 1)
        {
            options[0].Paste();
            return;
        }
        var dialog = _app.OpenDialog();
        var list = new ListBox(dialog, $"Paste {name}", [.. options.Select(o => o.Label)], activateItems: true) { SelectedIndex = 0 };
        list.Activated += () =>
        {
            var picked = list.SelectedIndex;
            dialog.Close();
            _app.Post(() => options[picked].Paste());
        };
        list.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>A recording into a filter or shaper table: the file, then a
    /// dialog of how to slice it, how many frames, its pitch for slicing by
    /// pitch, and what follows: the frequencies lined up, a filter table's,
    /// and an MSEG that plays the file through on each note.</summary>
    private void ImportAudio()
    {
        if (_reads == TableReads.Wave)
        {
            _app.Announce("Import audio is a filter table's or a shaper table's; for an oscillator, cut a recording into frames.");
            return;
        }
        if (TestImportPath is { } chosen)
        {
            ImportDialog(chosen);
            return;
        }
        if (!HasFiles())
            return;
        var heard = _preview?.Invoke();
        _files!.PushOpenFile(Folder(_settings.SampleOpenFolder), path =>
        {
            heard?.Stop();
            if (path is null)
                return;
            _settings.SampleOpenFolder = Path.GetDirectoryName(path);
            _app.Post(() => ImportDialog(path));
        }, configure: heard is null ? null : heard.Follow);
    }

    /// <summary>A recording into the table, chosen elsewhere: pasted from
    /// Lightspeed's file clipboard onto the module, the editor opening for
    /// it.</summary>
    internal void ImportFrom(string path)
    {
        if (_reads == TableReads.Wave)
        {
            _app.Announce("Import audio is a filter table's or a shaper table's; for an oscillator, cut a recording into frames.");
            return;
        }
        _app.Post(() => ImportDialog(path));
    }

    /// <summary>The file a test imports, in the file dialog's place.</summary>
    internal static string? TestImportPath;

    private void ImportDialog(string path)
    {
        var filter = _reads == TableReads.Response;
        var dialog = _app.OpenDialog();
        Slicing[] ways = filter
            ? [Slicing.Envelope, Slicing.TrueEnvelope, Slicing.Time, Slicing.Pitch]
            : [Slicing.Time, Slicing.Pitch];
        string[] names = filter
            ? [
                "envelope, the vowels without the pitch, for speech and singing",
                "true envelope, on the voice's peaks, its level steady as the pitch moves, slower to make",
                "by time, any sound",
                "by pitch, a held note",
            ]
            : ["by time, any sound", "by pitch, a held note"];
        var slicing = new ListBox(dialog, "Slicing", names) { SelectedIndex = 0 };
        var frames = new EditBox(dialog, "Frames", "256")
        {
            KeyHelp = "From 1 to 1024. For envelopes, about four to a window follow all there is to follow: 2.5 seconds at a window of 2048 samples wants about 200.",
        };
        // For envelopes, the window each slice is read through: shorter follows consonants
        // sooner, longer resolves a low voice's harmonics.
        uint[] windows = [1024, 2048, 4096];
        var window = filter
            ? new ListBox(dialog, "Window, for envelopes",
                ["1024 samples, sharpest on consonants", "2048 samples, for low voices", "4096 samples, smoothest"])
            { SelectedIndex = 0 }
            : null;
        var hertz = new EditBox(dialog, "Pitch in hertz, for slicing by pitch", "")
        {
            KeyHelp = "The pitch of the recording, whose period becomes a frame. Left blank, it is found from the sound.",
        };
        var lineUp = filter ? new CheckBox(dialog, "Line up frequencies", true) : null;
        var through = new CheckBox(dialog, "Play through the file on each note", true);
        var ok = new Button(dialog, "OK");
        ok.Activated += () =>
        {
            var way = ways[Math.Clamp(slicing.SelectedIndex, 0, ways.Length - 1)];
            double? pitch = null;
            if (way == Slicing.Pitch && hertz.Text.Trim().Length > 0)
            {
                if (Number(hertz, "Hz") is not { } said)
                    return;
                pitch = said;
            }
            if (Whole(frames, 1, MostFrames) is not { } count)
                return;
            dialog.Close();
            var then = lineUp?.Checked == true || through.Checked
                ? new AfterImport(_id, path, way, pitch, lineUp?.Checked == true, through.Checked)
                : null;
            var length = window is null ? 4096u : windows[Math.Clamp(window.SelectedIndex, 0, windows.Length - 1)];
            if (Ask(new EditTable(_id, new ImportEdit(path, way, count, pitch, length))) is not { } sent)
                return;
            _importing = (sent, then);
            _app.HoldReading();
            _held = true;
        };
        _app.SetPrimary(ok);
        slicing.Focus();
        dialog.AnnounceOpened();
    }

    private void AddCommands(CommandSet commands)
    {
        void Add(string name, KeyCombo? binding, Action execute) => commands.Add(new Lightspeed.Core.Command
        {
            Name = name,
            Category = "Wavetable",
            Binding = binding,
            Execute = execute,
        });

        Add("Wave formula", KeyCombo.WithCtrl(Key.Char('f')), WaveFormula);
        Add("Harmonic formula", KeyCombo.WithCtrl(Key.Char('h')), HarmonicFormula);
        Add("Sort frames", KeyCombo.WithCtrl(Key.Char('t')), Sort);
        Add("Resample patch", KeyCombo.WithCtrl(Key.Char('r')), Resample);
        Add("Hear frame", KeyCombo.WithCtrl(Key.Char('p')), Hear);
        Add("Duplicate frame", KeyCombo.WithCtrl(Key.Char('d')), () => Edit(new DuplicateEdit(Frame)));
        Add("Move frame earlier", KeyCombo.WithCtrl(Key.Up), () => Move(-1));
        Add("Move frame later", KeyCombo.WithCtrl(Key.Down), () => Move(1));
        Add("Frame count", KeyCombo.WithCtrl(Key.Char('l')), Resize);
        Add("Normalize", KeyCombo.WithCtrl(Key.Char('n')), () => Edit(new NormalizeEdit(false)));
        Add("Normalize each frame", KeyCombo.CtrlShift(Key.Char('n')), () => Edit(new NormalizeEdit(true)));
        Add("Flatten", null, Flatten);
        Add("Undo", KeyCombo.WithCtrl(Key.Char('z')), () =>
        {
            if (_table.Undo == 0)
                _app.Announce("Nothing to undo.");
            else
                Edit(new UndoEdit());
        });
        Add("Rename wavetable", KeyCombo.Plain(Key.F(2)), Rename);
        Add("Open wavetable", KeyCombo.WithCtrl(Key.Char('o')), Open);
        Add("Save wavetable", KeyCombo.WithCtrl(Key.Char('s')), Save);
        Add("Cut a recording into frames", null, Slice);
        Add("Import audio", KeyCombo.WithCtrl(Key.Char('i')), ImportAudio);
        Add("Paste file", KeyCombo.WithCtrl(Key.Char('v')), Paste);
    }
}
