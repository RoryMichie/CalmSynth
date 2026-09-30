using System.Globalization;

namespace Lightspeed.CalmSynth;

/// <summary>Keys of the keyboard by name, as dsp/src/pitch.rs names them:
/// middle C, key 60, is C 4, and sharps are spoken in words.</summary>
internal static class KeyNames
{
    private static readonly string[] Notes =
        ["C", "C sharp", "D", "D sharp", "E", "F", "F sharp", "G", "G sharp", "A", "A sharp", "B"];

    /// <summary>"A 4" for 69, "C sharp 5" for 73, "C -1" for 0.</summary>
    public static string Name(int key) =>
        $"{Notes[key % 12]} {(key / 12 - 1).ToString(CultureInfo.InvariantCulture)}";

    /// <summary>A key from its name, or written "C#4", "Db4", "d flat 4",
    /// or as its MIDI number; null where it is none of these or off the
    /// keyboard.</summary>
    public static byte? FromName(string name)
    {
        var text = name.Trim().ToLowerInvariant();
        if (text.Length == 0)
            return null;
        if (int.TryParse(text, NumberStyles.Integer, CultureInfo.InvariantCulture, out var number))
            return number is >= 0 and < 128 ? (byte)number : null;
        int note;
        switch (text[0])
        {
            case 'c': note = 0; break;
            case 'd': note = 2; break;
            case 'e': note = 4; break;
            case 'f': note = 5; break;
            case 'g': note = 7; break;
            case 'a': note = 9; break;
            case 'b': note = 11; break;
            default: return null;
        }
        var rest = text[1..].TrimStart();
        foreach (var (words, by) in new[] { ("sharp", 1), ("#", 1), ("flat", -1), ("b", -1) })
        {
            if (!rest.StartsWith(words, StringComparison.Ordinal))
                continue;
            var after = rest[words.Length..].TrimStart();
            // A flat written "b" must be followed by the octave, so that "b" alone is B.
            if (words == "b" && !(after.Length > 0 && (after[0] == '-' || char.IsAsciiDigit(after[0]))))
                continue;
            note += by;
            rest = after;
            break;
        }
        if (!int.TryParse(rest.Trim(), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture, out var octave))
            return null;
        var key = (octave + 1) * 12 + note;
        return key is >= 0 and < 128 ? (byte)key : null;
    }
}
