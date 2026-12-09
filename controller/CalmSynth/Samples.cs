using Srui.Audio;

namespace Lightspeed.CalmSynth;

/// <summary>Samples as the controller finds, decodes, and sends them: the
/// plugin reads only WAV, so the controller decodes whatever Lightspeed can
/// and sends the samples themselves (Rory, 30 September 2026).</summary>
internal static class Samples
{
    /// <summary>Where a missing sample is to be found: in the sample folder
    /// by its relative path, then at its absolute path; null where neither
    /// has a file.</summary>
    public static string? Find(SampleValue sample, string? folder)
    {
        if (folder is not null && sample.Relative is { } relative)
        {
            var inFolder = Path.Combine(folder, relative);
            if (File.Exists(inFolder))
                return inFolder;
        }
        return sample.Absolute is { } absolute && File.Exists(absolute) ? absolute : null;
    }

    /// <summary>The path within the sample folder, or null where the file
    /// is not in it.</summary>
    public static string? Relative(string path, string? folder)
    {
        if (folder is null)
            return null;
        var relative = Path.GetRelativePath(folder, path);
        return relative == path || relative.StartsWith("..", StringComparison.Ordinal) || Path.IsPathRooted(relative)
            ? null
            : relative;
    }

    /// <summary>The message that gives a sampler a decoded file: its
    /// channels in turn, each its frames as little-endian floats, in
    /// base64. A newly chosen WAV brings its root key and first loop from
    /// its smpl chunk, as the plugin's own reader takes them.</summary>
    /// <param name="findRoot">Where the file does not say its root key,
    /// it is looked for (<see cref="FindRoot"/>).</param>
    public static SupplySample Supply(uint module, string path, DecodedAudio audio, string? folder, bool fresh,
        bool findRoot = false)
    {
        var frames = audio.Frames;
        var (channels, data) = Data(audio, frames);
        var (root, looped) = fresh ? Smpl(path, frames) : (null, null);
        if (fresh && findRoot)
            root ??= FindRoot(path, audio);
        return new SupplySample(
            module, Path.GetFileName(path), Path.GetFullPath(path), Relative(path, folder), fresh,
            audio.SampleRate, channels, data, root, looped);
    }

    /// <summary>The root key of a sample whose file does not say it: the
    /// note its name ends with or holds between marks, "Piano C3.wav",
    /// "Rhodes_F#2_soft.wav", as sample libraries name their files,
    /// middle C being C 4; and otherwise the pitch of its sound
    /// (<see cref="Pitch"/>), to the nearest key. Null where neither
    /// says, as for a drum.</summary>
    public static byte? FindRoot(string path, DecodedAudio audio) =>
        NamedKey(Path.GetFileNameWithoutExtension(path))
        ?? (Pitch(audio) is { } hertz && Math.Round(69 + 12 * Math.Log2(hertz / 440)) is >= 0 and <= 127 and var key
            ? (byte)key : null);

    /// <summary>The key a file's name says: a letter A to G, a sharp or
    /// flat or none, and an octave from -1 to 9, standing as a word of
    /// its own between spaces, underscores, hyphens, dots, or brackets.
    /// The last such word is taken, since a name says its instrument
    /// first. A lone letter is no key: "Kick A" is the first of two
    /// kicks.</summary>
    public static byte? NamedKey(string name)
    {
        var match = System.Text.RegularExpressions.Regex.Matches(name,
            @"(?<![A-Za-z0-9#])([A-Ga-g])(#|s|b|♯|♭)?(-1|[0-9])(?![A-Za-z0-9#])").LastOrDefault();
        if (match is null)
            return null;
        var letter = "C D EF G A B".IndexOf(char.ToUpperInvariant(match.Groups[1].Value[0]));
        var alter = match.Groups[2].Value switch { "#" or "s" or "♯" => 1, "b" or "♭" => -1, _ => 0 };
        var key = (int.Parse(match.Groups[3].Value) + 1) * 12 + letter + alter;
        return key is >= 0 and <= 127 ? (byte)key : null;
    }

    /// <summary>The pitch of a recording in hertz, or null where it has
    /// none that can be told: a drum, a noise, a chord. Yin (de Cheveigné
    /// and Kawahara, 2002) on both channels added, over a fifth of a
    /// second from where the sound has passed its loudest tenth of a
    /// second by, so that the strike is behind it: for each period from
    /// 2000 Hz down to 30 Hz, how unlike itself the sound is that much
    /// later, over the mean of that for the shorter periods; the first
    /// period where that dips under 0.15 and has stopped falling is the
    /// pitch's, placed between samples by a parabola through its
    /// neighbours. With no dip under 0.15 there is no pitch.</summary>
    public static double? Pitch(DecodedAudio audio)
    {
        var (rate, channels, frames) = (audio.SampleRate, audio.Channels, audio.Frames);
        if (rate <= 0 || channels <= 0)
            return null;
        var longest = rate / 30;
        var shortest = Math.Max(2, rate / 2000);
        var window = rate / 5;
        if (frames < window + longest + 2)
            window = frames - longest - 2;
        if (window < longest)
            return null;
        float At(int frame)
        {
            var sum = 0f;
            for (var c = 0; c < channels; c++)
                sum += audio.Samples[frame * channels + c];
            return sum;
        }
        // Where it is loudest, by tenths of a second, and a tenth on.
        var tenth = Math.Max(1, rate / 10);
        var (loudest, most) = (0, 0.0);
        for (var from = 0; from + tenth <= frames; from += tenth)
        {
            var energy = 0.0;
            for (var f = from; f < from + tenth; f++)
                energy += At(f) * At(f);
            if (energy > most)
                (loudest, most) = (from, energy);
        }
        if (most <= 0)
            return null;
        var start = Math.Clamp(loudest + tenth, 0, frames - window - longest - 1);
        var mono = new float[window + longest + 1];
        for (var i = 0; i < mono.Length; i++)
            mono[i] = At(start + i);
        var unlike = new double[longest + 1];
        var running = 0.0;
        unlike[0] = 1;
        for (var lag = 1; lag <= longest; lag++)
        {
            var sum = 0.0;
            for (var i = 0; i < window; i++)
            {
                var difference = mono[i] - mono[i + lag];
                sum += difference * difference;
            }
            running += sum;
            unlike[lag] = running > 0 ? sum * lag / running : 1;
        }
        for (var lag = shortest; lag < longest; lag++)
        {
            if (unlike[lag] >= 0.15)
                continue;
            while (lag + 1 < longest && unlike[lag + 1] < unlike[lag])
                lag++;
            var (before, here, after) = (unlike[lag - 1], unlike[lag], unlike[lag + 1]);
            var bend = before - 2 * here + after;
            var period = lag + (bend > 0 ? 0.5 * (before - after) / bend : 0);
            return rate / period;
        }
        return null;
    }

    /// <summary>How much of a file a preview plays, in seconds: a
    /// one-shot whole and a loop for long enough to know it, without a
    /// long recording being sent whole at every move of the cursor.</summary>
    public const int MostPreviewed = 20;

    /// <summary>A decoded file's start as a preview carries it: its rate,
    /// its channels, and their audio.</summary>
    public static (double Rate, uint Channels, string Data) Preview(DecodedAudio audio)
    {
        var (channels, data) = Data(audio, (int)Math.Min(audio.Frames, (long)audio.SampleRate * MostPreviewed));
        return (audio.SampleRate, channels, data);
    }

    /// <summary>The first frames of a decoded file's first two channels,
    /// the channels in turn, each its frames as little-endian floats, in
    /// base64.</summary>
    private static (uint Channels, string Data) Data(DecodedAudio audio, int frames)
    {
        var channels = Math.Min(audio.Channels, 2);
        var bytes = new byte[channels * frames * sizeof(float)];
        var span = System.Runtime.InteropServices.MemoryMarshal.Cast<byte, float>(bytes.AsSpan());
        for (var c = 0; c < channels; c++)
            for (var f = 0; f < frames; f++)
                span[c * frames + f] = audio.Samples[f * audio.Channels + c];
        if (!BitConverter.IsLittleEndian)
            throw new PlatformNotSupportedException("samples are sent little-endian");
        return ((uint)channels, Convert.ToBase64String(bytes));
    }

    /// <summary>A WAV's root key and first loop, from its smpl chunk: the
    /// MIDI unity note at byte 12, the loop count at 28, and the first
    /// loop's start and inclusive end at 44 and 48. Nothing for another
    /// kind of file, or one without the chunk.</summary>
    public static (byte? Root, IReadOnlyList<ulong>? Looped) Smpl(string path, int frames)
    {
        try
        {
            var bytes = File.ReadAllBytes(path);
            if (bytes.Length < 12 || bytes[0] != 'R' || bytes[1] != 'I' || bytes[2] != 'F' || bytes[3] != 'F')
                return (null, null);
            var at = 12;
            while (at + 8 <= bytes.Length)
            {
                var id = System.Text.Encoding.ASCII.GetString(bytes, at, 4);
                var size = (int)BitConverter.ToUInt32(bytes, at + 4);
                var body = at + 8;
                if (id == "smpl" && body + 36 <= bytes.Length)
                {
                    var key = BitConverter.ToUInt32(bytes, body + 12);
                    byte? root = key < 128 ? (byte)key : null;
                    IReadOnlyList<ulong>? looped = null;
                    if (BitConverter.ToUInt32(bytes, body + 28) > 0 && body + 52 <= bytes.Length)
                    {
                        var start = (ulong)BitConverter.ToUInt32(bytes, body + 44);
                        var end = (ulong)BitConverter.ToUInt32(bytes, body + 48) + 1;
                        if (start < end && end <= (ulong)frames)
                            looped = [start, end];
                    }
                    return (root, looped);
                }
                at = body + size + (size & 1);
            }
        }
        catch (IOException)
        {
        }
        return (null, null);
    }
}
