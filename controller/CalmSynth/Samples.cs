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
    public static SupplySample Supply(uint module, string path, DecodedAudio audio, string? folder, bool fresh)
    {
        var frames = audio.Frames;
        var (channels, data) = Data(audio, frames);
        var (root, looped) = fresh ? Smpl(path, frames) : (null, null);
        return new SupplySample(
            module, Path.GetFileName(path), Path.GetFullPath(path), Relative(path, folder), fresh,
            audio.SampleRate, channels, data, root, looped);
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
