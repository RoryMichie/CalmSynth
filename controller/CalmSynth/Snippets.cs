using System.Text.Json;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>A formula ready to be put in a box: its name, which the list
/// says, its formula, and for a harmonic formula the phase formula that
/// goes with it, where it has one.</summary>
internal sealed record Snippet(string Name, string Formula, string? Phase = null)
{
    private static readonly System.Text.RegularExpressions.Regex OverFrames =
        new(@"\b(z|frame|frames)\b", System.Text.RegularExpressions.RegexOptions.IgnoreCase);

    /// <summary>Whether it makes something of the frames, by z or by the
    /// frame's number, and so needs more than one to be heard.</summary>
    public bool OverTheFrames => OverFrames.IsMatch(Formula) || (Phase is { } phase && OverFrames.IsMatch(phase));
}

/// <summary>Snippets that belong together, in the order the list has them:
/// new waves first, then what changes what is there.</summary>
internal sealed record SnippetGroup(string Group, Snippet[] Snippets);

/// <summary>The snippets beside a formula's box, by the kind of formula.
/// They are snippets.json, which is built into the program, and which the
/// Rust side's tests run through the formula language, every one.</summary>
internal static class Snippets
{
    private sealed record Book(
        SnippetGroup[] Harmonics, SnippetGroup[] Wave, SnippetGroup[] Response, SnippetGroup[] Shaper,
        SnippetGroup[] Curve, SnippetGroup[] Ratios, SnippetGroup[] Levels, SnippetGroup[] Function);

    private static readonly Book All = Load();

    /// <summary>For a formula setting, by what it is a formula of: the curve
    /// of an MSEG's segment, of t; a resonator's modes, of n, where they
    /// are or how strongly each sounds; or a function module's function of
    /// x.</summary>
    public static IReadOnlyList<SnippetGroup> For(FormulaAbout about) => about switch
    {
        FormulaAbout.ModeRatio => All.Ratios,
        FormulaAbout.ModeLevel => All.Levels,
        FormulaAbout.Function => All.Function,
        // An autostack's function of k, m, and n has no snippets yet.
        FormulaAbout.Copies => [],
        _ => All.Curve,
    };

    /// <summary>For a wavetable's harmonic formulas: an amplitude and its phase.</summary>
    public static IReadOnlyList<SnippetGroup> Harmonics => All.Harmonics;

    /// <summary>For a wavetable's wave formula, of x.</summary>
    public static IReadOnlyList<SnippetGroup> Wave => All.Wave;

    /// <summary>For a filter table's harmonic formulas: a response, of r.</summary>
    public static IReadOnlyList<SnippetGroup> Response => All.Response;

    /// <summary>For a shaper table's wave formula: a curve, of u.</summary>
    public static IReadOnlyList<SnippetGroup> Shaper => All.Shaper;

    /// <summary>For the curve of an MSEG's segment, of t.</summary>
    public static IReadOnlyList<SnippetGroup> Curve => All.Curve;

    private static Book Load()
    {
        using var stream = typeof(Snippets).Assembly.GetManifestResourceStream("snippets.json")
            ?? throw new InvalidOperationException("snippets.json is not built into the program.");
        return JsonSerializer.Deserialize<Book>(stream, new JsonSerializerOptions { PropertyNameCaseInsensitive = true })
            ?? throw new InvalidOperationException("snippets.json is empty.");
    }

    /// <summary>The list beside a formula's box, made after it so that Tab
    /// from the box reaches it, and Alt+S from anywhere in the dialog. Where
    /// the snippets are in more than one group, the list is grouped: Right
    /// and Left go to the next group and the previous, and the group is said
    /// on crossing into it. Enter on a snippet puts its formula in the box in
    /// place of what was there, and its phase in the phase box where there
    /// is one, blank where the snippet leaves the phases as they are; tells
    /// <paramref name="chosen"/>, where there is one; and goes to the box,
    /// which reads the formula. Control+Z in a box brings back what it held.</summary>
    public static ListBox<ListItem> Beside(
        IWidgetContainer dialog, IReadOnlyList<SnippetGroup> groups, EditBox formula, EditBox? phase = null,
        Action<Snippet>? chosen = null)
    {
        var snippets = groups.SelectMany(group => group.Snippets).ToList();
        ListBox<ListItem> list = groups.Count > 1
            ? new GroupedListBox(dialog, "Snippets",
                groups.Select(group => new ListGroup(group.Group, group.Snippets.Select(snippet => snippet.Name).ToList())).ToList(),
                activateItems: true)
            : new ListBox(dialog, "Snippets", snippets.Select(snippet => snippet.Name).ToList(), activateItems: true);
        list.AddShortcut(KeyCombo.WithAlt(Key.Char('s')));
        list.Activated += () =>
        {
            var snippet = snippets[Math.Max(list.SelectedIndex, 0)];
            Put(formula, snippet.Formula);
            if (phase is not null)
                Put(phase, snippet.Phase ?? "");
            chosen?.Invoke(snippet);
            formula.Focus();
        };
        return list;
    }

    /// <summary>As an edit of the box and not a new text, so that it can be undone.</summary>
    private static void Put(EditBox box, string text) => box.ReplaceRange(0, box.Length, text);
}
