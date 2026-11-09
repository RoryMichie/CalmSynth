using System.Globalization;

namespace Lightspeed.CalmSynth;

/// <summary>What a probe's reading sounds like. A reading is said as its
/// value, then its voice where the probe tells of every voice; the probe's
/// name goes first only where another probe reads the same way, so that
/// one probe alone is heard as just its numbers (Rory, 30 September 2026),
/// and the instance's name before that where the same name reads the same
/// way in another instance.</summary>
internal static class Readings
{
    /// <summary>A probe, where it is: the instance's name, and the module
    /// as the patch last had it.</summary>
    public sealed record Placed(string Instance, Module Probe);

    /// <summary>What a reading reads where a module was found not a number
    /// and built anew; it has no numbers.</summary>
    public const string Unsound = "not a number";

    /// <summary>What is said of a module found not a number: its name and
    /// what became of it.</summary>
    public static string SayUnsound(Module module) => $"{module.Name} not a number, made anew";

    /// <summary>What a reading reads where the final output went over full
    /// scale, before the engine's limiter caught it; its value is the
    /// loudest peak in dB over full scale (engine/src/safety.rs).</summary>
    public const string Over = "over full scale";

    /// <summary>What is said of the output going over full scale: the
    /// instance, by its patch's name, and by how much at its loudest, to a
    /// tenth of a dB under 10 and to a whole one above (Rory, 21 October
    /// 2026: a message when the final output goes over 0 dB); and whether
    /// the limiter caught it, or was turned off in the safety dialog.</summary>
    public static string SayOver(string instance, Reading reading, bool limited = true)
    {
        var over = reading.Left.Count > 0 ? reading.Left[0] ?? 0f : 0f;
        var amount = over < 10f
            ? over.ToString("0.0", CultureInfo.InvariantCulture)
            : Math.Round(over).ToString(CultureInfo.InvariantCulture);
        return $"{instance}: {amount} dB over full scale, {(limited ? "limited" : "not limited")}";
    }

    /// <summary>The setting a probe's reading is named by.</summary>
    public static string? Reads(Module module) =>
        module.Kind == "debugging/probe"
        && module.Settings.FirstOrDefault(s => s.Name == "reads")?.Value is ChoiceValue choice
        && choice.Chosen < choice.Options.Count
            ? choice.Options[(int)choice.Chosen]
            : null;

    private static bool EveryVoice(Module module) =>
        module.Settings.FirstOrDefault(s => s.Name == "voices")?.Value is ChoiceValue choice
        && choice.Chosen < choice.Options.Count
        && choice.Options[(int)choice.Chosen] == "every voice";

    /// <summary>One line for the readings a probe gave at once, one for
    /// each voice, with <paramref name="probes"/> every probe connected,
    /// this one among them.</summary>
    public static string Say(Placed probe, IReadOnlyList<Reading> readings, IReadOnlyList<Placed> probes)
    {
        var reads = readings[0].Reads;
        var alike = probes.Where(other => Reads(other.Probe) == reads && !ReferenceEquals(other.Probe, probe.Probe)).ToList();
        var told = string.Join("; ", readings.Select(reading =>
        {
            var value = Value(reading);
            return reading.Voice is { } voice && EveryVoice(probe.Probe)
                ? $"{value}, voice {voice + 1}"
                : value;
        }));
        if (alike.Count == 0)
            return told;
        var name = alike.Any(other => other.Probe.Name == probe.Probe.Name)
            ? $"{probe.Instance}, {probe.Probe.Name}"
            : probe.Probe.Name;
        return $"{name}, {told}";
    }

    /// <summary>What a reading measured, both channels in one where they
    /// say the same.</summary>
    public static string Value(Reading reading)
    {
        var left = Channel(reading.Reads, reading.Left);
        var right = Channel(reading.Reads, reading.Right);
        return left == right ? left : $"left {left}, right {right}";
    }

    private static string Channel(string reads, IReadOnlyList<float?> values)
    {
        float? first = values.Count > 0 ? values[0] : null;
        return reads switch
        {
            "range" => $"from {Number(first)} to {Number(values.Count > 1 ? values[1] : null)}",
            "peak" or "RMS" => Decibels(first),
            "note" => NoteName(first),
            "frequency" => first is null ? "not finite" : $"{Number(first)} Hz",
            _ => Number(first),
        };
    }

    /// <summary>A number as it is said: four figures, whole from ten
    /// thousand up; not finite where the plugin sent none.</summary>
    public static string Number(float? value)
    {
        if (value is not { } x)
            return "not finite";
        if (x == 0)
            return "0";
        if (Math.Abs(x) >= 10000)
            return Math.Round(x).ToString("0", CultureInfo.InvariantCulture);
        return x.ToString("G4", CultureInfo.InvariantCulture);
    }

    /// <summary>A size in decibels to a tenth, or silence.</summary>
    public static string Decibels(float? size)
    {
        if (size is not { } x)
            return "not finite";
        if (x == 0)
            return "silence";
        return $"{(20 * Math.Log10(x)).ToString("0.0", CultureInfo.InvariantCulture)} dB";
    }

    private static readonly string[] Names =
        ["C", "C sharp", "D", "D sharp", "E", "F", "F sharp", "G", "G sharp", "A", "A sharp", "B"];

    /// <summary>Semitones from the A at 440 Hz as the note nearest, middle
    /// C being C4, and the cents off it where there are any.</summary>
    public static string NoteName(float? semitones)
    {
        if (semitones is not { } s)
            return "not finite";
        var key = 69 + (double)s;
        var nearest = Math.Round(key);
        var cents = (int)Math.Round((key - nearest) * 100);
        var whole = (int)nearest;
        var octave = (int)Math.Floor(whole / 12.0) - 1;
        var letter = Names[((whole % 12) + 12) % 12];
        var name = letter.Length == 1 ? $"{letter}{octave}" : $"{letter} {octave}";
        return cents switch
        {
            0 => name,
            > 0 => $"{name} plus {cents} cents",
            _ => $"{name} minus {-cents} cents",
        };
    }
}
