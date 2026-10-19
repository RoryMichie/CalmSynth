using System.Text.Json;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>A formula ready to be put in a box: its name, which the list
/// says, its formula, and for a harmonic formula the phase formula that
/// goes with it, where it has one.</summary>
internal sealed record Snippet(string Name, string Formula, string? Phase = null);

/// <summary>The snippets beside a formula's box, by the kind of formula.
/// They are snippets.json, which is built into the program, and which the
/// Rust side's tests run through the formula language, every one.</summary>
internal static class Snippets
{
    private sealed record Book(Snippet[] Harmonics, Snippet[] Wave, Snippet[] Response, Snippet[] Shaper, Snippet[] Curve, Snippet[] Ratios, Snippet[] Levels, Snippet[] Function);

    private static readonly Book All = Load();

    /// <summary>For a formula setting, by what it is a formula of: the curve
    /// of an MSEG's segment, of t; a resonator's modes, of n, where they
    /// are or how strongly each sounds; or a function module's function of
    /// x.</summary>
    public static IReadOnlyList<Snippet> For(FormulaAbout about) => about switch
    {
        FormulaAbout.ModeRatio => All.Ratios,
        FormulaAbout.ModeLevel => All.Levels,
        FormulaAbout.Function => All.Function,
        _ => All.Curve,
    };

    /// <summary>For a wavetable's harmonic formulas: an amplitude and its phase.</summary>
    public static IReadOnlyList<Snippet> Harmonics => All.Harmonics;

    /// <summary>For a wavetable's wave formula, of x.</summary>
    public static IReadOnlyList<Snippet> Wave => All.Wave;

    /// <summary>For a filter table's harmonic formulas: a response, of r.</summary>
    public static IReadOnlyList<Snippet> Response => All.Response;

    /// <summary>For a shaper table's wave formula: a curve, of u.</summary>
    public static IReadOnlyList<Snippet> Shaper => All.Shaper;

    /// <summary>For the curve of an MSEG's segment, of t.</summary>
    public static IReadOnlyList<Snippet> Curve => All.Curve;

    private static Book Load()
    {
        using var stream = typeof(Snippets).Assembly.GetManifestResourceStream("snippets.json")
            ?? throw new InvalidOperationException("snippets.json is not built into the program.");
        return JsonSerializer.Deserialize<Book>(stream, new JsonSerializerOptions { PropertyNameCaseInsensitive = true })
            ?? throw new InvalidOperationException("snippets.json is empty.");
    }

    /// <summary>The list beside a formula's box, made after it so that Tab
    /// from the box reaches it, and Alt+S from anywhere in the dialog. Enter
    /// on a snippet puts its formula in the box in place of what was there,
    /// and its phase in the phase box where there is one, blank where the
    /// snippet leaves the phases as they are; and goes to the box, which
    /// reads the formula. Control+Z in a box brings back what it held.</summary>
    public static ListBox Beside(IWidgetContainer dialog, IReadOnlyList<Snippet> snippets, EditBox formula, EditBox? phase = null)
    {
        var list = new ListBox(dialog, "Snippets", snippets.Select(snippet => snippet.Name).ToList(), activateItems: true);
        list.AddShortcut(KeyCombo.WithAlt(Key.Char('s')));
        list.Activated += () =>
        {
            var snippet = snippets[Math.Max(list.SelectedIndex, 0)];
            Put(formula, snippet.Formula);
            if (phase is not null)
                Put(phase, snippet.Phase ?? "");
            formula.Focus();
        };
        return list;
    }

    /// <summary>As an edit of the box and not a new text, so that it can be undone.</summary>
    private static void Put(EditBox box, string text) => box.ReplaceRange(0, box.Length, text);
}
