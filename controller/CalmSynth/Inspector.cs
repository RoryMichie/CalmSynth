using System.Globalization;
using Lightspeed.Core;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>What a code module has said of its watched variables, the
/// latest reading of each statistic by what it reads, "watch 2 mean"
/// (engine/src/modules/logic/code.rs), kept whether its inspector is open
/// or not.</summary>
internal sealed class CodeLog
{
    private readonly Dictionary<string, Reading> _latest = [];

    /// <summary>Changed, by a reading taken.</summary>
    public event Action? Changed;

    public void Take(Reading reading)
    {
        _latest[reading.Reads] = reading;
        Changed?.Invoke();
    }

    /// <summary>The latest reading of variable `k`'s statistic `stat`, k
    /// from 1, or null before one came.</summary>
    public Reading? Of(int k, string stat) => _latest.GetValueOrDefault($"watch {k} {stat}");

    /// <summary>Forgets what variable `k` was said to be, as its statistics
    /// are reset.</summary>
    public void Forget(int k)
    {
        foreach (var key in _latest.Keys.Where(key => key.StartsWith($"watch {k} ", StringComparison.Ordinal)).ToList())
            _latest.Remove(key);
        Changed?.Invoke();
    }
}

/// <summary>The inspector of a code module (Alt+E): the variables it
/// watches, each with its value now; tab, and what is known of the one
/// selected; tab again, and Reset, which forgets that variable's
/// statistics and nothing else. Both lists follow the readings as they
/// come, silently, so that what is arrowed to is the latest.</summary>
internal sealed class Inspector
{
    private readonly SruiApp _app;
    private readonly Func<Command, bool> _send;
    private readonly Func<Module?> _module;
    /// <summary>The reset's rest last sent, so that a press before the patch
    /// comes back is still a new rest.</summary>
    private int _presses;
    private readonly Dialog _dialog;
    private readonly ListBox _watched;
    private readonly ListBox _statistics;
    private readonly CodeLog _log;
    private List<Variable> _variables;

    public bool IsOpen { get; private set; } = true;

    public event Action? Closed;

    /// <summary>A watched variable: its number from 1, its name, and the
    /// unit the code reads it in.</summary>
    private sealed record Variable(int Number, string Name, string Unit);

    public Inspector(SruiApp app, Func<Command, bool> send, Func<Module?> module, Module opened, CodeLog log)
    {
        _app = app;
        _send = send;
        _module = module;
        _log = log;
        _variables = Watched(opened);
        _dialog = app.OpenDialog();
        _dialog.Closed += () =>
        {
            IsOpen = false;
            _log.Changed -= Logged;
            Closed?.Invoke();
        };
        _ = new Label(_dialog, $"Inspector of {opened.Name}");
        _watched = new ListBox(_dialog, "Watched", WatchedLines());
        _statistics = new ListBox(_dialog, "Statistics", StatisticLines());
        var reset = new Button(_dialog, "Reset");
        reset.Activated += Reset;
        _log.Changed += Logged;
        _watched.Focus();
        _dialog.AnnounceOpened();
    }

    /// <summary>The variables a code module watches, in its order.</summary>
    private static List<Variable> Watched(Module module)
    {
        var settings = module.Settings.ToDictionary(s => s.Name, s => s.Value);
        var watched = new List<Variable>();
        for (var k = 1; settings.ContainsKey($"variable {k} name"); k++)
        {
            if (settings.GetValueOrDefault($"variable {k} watch") is not SwitchValue { On: true })
                continue;
            var name = settings[$"variable {k} name"] is TextValue text ? text.Text : $"variable {k}";
            var unit = settings.GetValueOrDefault($"variable {k} unit") is ChoiceValue choice && choice.Chosen < choice.Options.Count
                ? choice.Options[(int)choice.Chosen]
                : "none";
            watched.Add(new Variable(k, name, unit));
        }
        return watched;
    }

    private Variable? Selected =>
        _watched.SelectedIndex is var i and >= 0 && i < _variables.Count ? _variables[i] : null;

    private List<string> WatchedLines() => _variables.Count == 0
        ? ["Nothing watched: turn on a variable's watch setting"]
        : _variables.Select(v => _log.Of(v.Number, "value") is { } now ? $"{v.Name}, {Values(now, v.Unit)}" : $"{v.Name}, not heard yet").ToList();

    private List<string> StatisticLines()
    {
        if (Selected is not { } v)
            return ["Nothing watched"];
        if (_log.Of(v.Number, "time") is null)
            return ["Not heard yet: it is heard as the module plays"];
        var lines = new List<string>();
        void Line(string stat, Func<IReadOnlyList<float?>, string> said)
        {
            if (_log.Of(v.Number, stat) is { } reading)
                lines.Add(Sides(reading, said));
        }
        var unit = v.Unit;
        Line("value", n => $"value {Number(n, 0, unit)}");
        Line("range", n => $"lowest {Number(n, 0, unit)}, highest {Number(n, 1, unit)}");
        Line("mean", n => $"mean {Number(n, 0, unit)}");
        Line("deviation", n => $"standard deviation {Number(n, 0, Spread(unit))}");
        Line("rms", n => $"RMS {Number(n, 0, Spread(unit))}{Level(n, 0, unit)}");
        Line("peak", n => $"peak {Number(n, 0, Spread(unit))}{Level(n, 0, unit)}");
        if (_log.Of(v.Number, "rms") is { } rms && _log.Of(v.Number, "peak") is { } peak)
            lines.Add(Sides2(peak, rms, (p, r) => p is > 0 && r is > 0
                ? $"crest factor {Plain(20 * Math.Log10(p.Value / r.Value))} dB"
                : "crest factor none"));
        Line("crossings", n => $"{Plain(n[0])} zero crossings, about {Number(n, 1, "hz")}");
        Line("time", n => $"{Plain(n[0])} seconds, {Plain(n[1])} samples");
        Line("faults", n => $"{Plain(n[0])} not a number, {Plain(n[1])} infinite");
        Line("small", n => $"{Plain(n[0])} subnormal, {Plain(n[1])} outside its range");
        return lines;
    }

    /// <summary>A spread of values in a unit, as a deviation or an RMS is:
    /// a pitch's spread is no pitch.</summary>
    private static string Spread(string unit) => unit == "hz" ? "hz spread" : unit;

    /// <summary>A reading's numbers said: once where both sides are alike,
    /// and each side where they are not.</summary>
    private static string Sides(Reading reading, Func<IReadOnlyList<float?>, string> said)
    {
        var left = said(reading.Left);
        var right = said(reading.Right);
        return left == right ? left : $"left {left}; right {right}";
    }

    private static string Sides2(Reading a, Reading b, Func<float?, float?, string> said)
    {
        var left = said(First(a.Left), First(b.Left));
        var right = said(First(a.Right), First(b.Right));
        return left == right ? left : $"left {left}; right {right}";
    }

    private static float? First(IReadOnlyList<float?> numbers) => numbers.Count > 0 ? numbers[0] : null;

    private static string Values(Reading reading, string unit) => Sides(reading, n => Number(n, 0, unit));

    private static string Plain(double? value)
    {
        if (value is not { } v || double.IsNaN(v))
            return "not a number";
        if (v == 0)
            return "0";
        var magnitude = Math.Abs(v);
        var format = magnitude >= 1000 ? "0" : magnitude >= 1 ? "0.###" : "0.####";
        return magnitude < 0.0001 ? v.ToString("0.###e0", CultureInfo.InvariantCulture) : v.ToString(format, CultureInfo.InvariantCulture);
    }

    /// <summary>A number of a reading in its unit: a frequency with the note
    /// nearest it, a gain with its dB.</summary>
    private static string Number(IReadOnlyList<float?> numbers, int at, string unit)
    {
        var value = at < numbers.Count ? numbers[at] : null;
        if (value is null)
            return "not a number";
        var said = Plain(value);
        return unit switch
        {
            "hz" => value > 0 ? $"{said} hertz, {Note(value.Value)}" : $"{said} hertz",
            "hz spread" => $"{said} hertz",
            "seconds" => $"{said} seconds",
            "samples" => $"{said} samples",
            "db" => $"{said} dB",
            "semitones" => $"{said} semitones",
            "gain" => value > 0 ? $"{said}, {Plain(20 * Math.Log10(value.Value))} dB" : said,
            "none" or "" => said,
            _ => $"{said} {unit}",
        };
    }

    /// <summary>A level's dB beside it, for a plain number or a gain.</summary>
    private static string Level(IReadOnlyList<float?> numbers, int at, string unit) =>
        unit is "none" or "gain" && at < numbers.Count && numbers[at] is > 0 and var value
            ? $", {Plain(20 * Math.Log10(value))} dB"
            : "";

    /// <summary>The note nearest a frequency, and how far off it is in cents.</summary>
    private static string Note(float hertz)
    {
        var semitones = 69 + 12 * Math.Log2(hertz / 440.0);
        var key = (int)Math.Round(semitones);
        if (key is < 0 or > 127)
            return "off the keyboard";
        var cents = (int)Math.Round((semitones - key) * 100);
        var off = cents == 0 ? "" : cents > 0 ? $" plus {cents} cents" : $" minus {-cents} cents";
        return $"{KeyNames.Name(key)}{off}";
    }

    private void Logged()
    {
        if (!IsOpen)
            return;
        Fill(_watched, WatchedLines());
        Fill(_statistics, StatisticLines());
    }

    /// <summary>A list set to `lines` in place, kept out of the reading, so
    /// that a value changing under the cursor is heard when it is arrowed
    /// to and not as it changes.</summary>
    private static void Fill(ListBox list, List<string> lines)
    {
        var changed = false;
        for (var i = 0; i < lines.Count; i++)
        {
            if (i >= list.Items.Count)
            {
                list.Add(lines[i]);
                changed = true;
            }
            else if (list.Items[i].Value != lines[i])
            {
                list.Items[i].Value = lines[i];
                changed = true;
            }
        }
        while (list.Items.Count > lines.Count)
        {
            list.RemoveAt(list.Items.Count - 1);
            changed = true;
        }
        if (changed)
            list.Suppress();
    }

    /// <summary>Forgets the selected variable's statistics: the hidden reset
    /// input set to a rest it has not had, so many presses times 64 and the
    /// variable's number.</summary>
    private void Reset()
    {
        if (Selected is not { } v || _module() is not { } module)
            return;
        var port = module.Inputs.ToList().FindIndex(input => input.Name == "inspector reset");
        if (port < 0)
            return;
        _presses = Math.Max(_presses, (int)Math.Floor(module.Inputs[port].Rest / 64f)) + 1;
        if (_send(new SetRest(module.Id, (uint)port, _presses * 64 + v.Number)))
        {
            _log.Forget(v.Number);
            _app.Announce($"Reset {v.Name}.");
        }
    }

    /// <summary>The patch arrived: the watched variables are read again, and
    /// the dialog closes where its module has gone or is no longer code.</summary>
    public void Patched()
    {
        if (!IsOpen)
            return;
        if (_module() is not { Kind: "logic/code" } module)
        {
            _dialog.Close(nested: true);
            return;
        }
        _variables = Watched(module);
        Logged();
    }
}
