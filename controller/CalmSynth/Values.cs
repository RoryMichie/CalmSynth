using System.Globalization;

namespace Lightspeed.CalmSynth;

/// <summary>A value as typed into a box that takes a number: a number, a
/// fraction, or a note.</summary>
internal static class Values
{
    /// <summary>The number <paramref name="text"/> says, or null where it
    /// says none: a number, "0.25"; a fraction, "1/7"; or a note as
    /// <see cref="KeyNames.FromName"/> reads one, "C4", "f sharp 2", "Db3",
    /// which is a value by the <paramref name="unit"/> of what is asked for:
    /// in Hz or kHz the note's frequency, in seconds or milliseconds the
    /// time of one cycle of it, and in anything else its semitones from the
    /// A above middle C, as the engine counts a key and a pitch (C4 is -9).</summary>
    public static double? Parse(string text, string unit = "")
    {
        text = text.Trim();
        if (Plain(text) is { } number)
            return number;
        var slash = text.IndexOf('/');
        if (slash >= 0)
            return Plain(text[..slash]) is { } over && Plain(text[(slash + 1)..]) is { } under && under != 0
                ? over / under
                : null;
        // A number alone is a number, and never a key by its MIDI number.
        if (text.Length == 0 || !char.IsAsciiLetter(text[0]) || KeyNames.FromName(text) is not { } key)
            return null;
        var semitones = key - 69.0;
        var hertz = 440 * Math.Pow(2, semitones / 12);
        return unit switch
        {
            "Hz" => hertz,
            "kHz" => hertz / 1000,
            "seconds" => 1 / hertz,
            "milliseconds" => 1000 / hertz,
            _ => semitones,
        };
    }

    public static bool TryParse(string text, string unit, out double value)
    {
        var parsed = Parse(text, unit);
        value = parsed ?? 0;
        return parsed is not null;
    }

    private static double? Plain(string text) =>
        double.TryParse(text.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var value)
        && double.IsFinite(value) ? value : null;
}
