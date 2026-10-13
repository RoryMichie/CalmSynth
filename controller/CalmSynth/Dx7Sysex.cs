namespace Lightspeed.CalmSynth;

/// <summary>The voices a file of DX7 sysex holds, by name, in the order the
/// plugin's import reads them (CalmSynth's dx7/src/lib.rs, <c>read</c>):
/// every single voice dump and every bank dump among its messages, in
/// order; or, with no sysex, 4096 bytes as a bank, 155 or 156 as a voice,
/// or 128 as one packed. Read here so that a voice's name is said as the
/// key that steps to it is pressed, before the plugin has made it.</summary>
internal static class Dx7Sysex
{
    private const int VoiceSize = 155;
    private const int PackedSize = 128;
    private const int BankVoices = 32;
    private const int BankSize = BankVoices * PackedSize;

    /// <summary>The voices' names; none where the file is not DX7 sysex.</summary>
    public static IReadOnlyList<string> Names(byte[] file)
    {
        var names = new List<string>();
        void Bank(ReadOnlySpan<byte> data)
        {
            for (var k = 0; k < BankVoices; k++)
                names.Add(Name(data.Slice(k * PackedSize + 118, 10)));
        }
        if (file.Length == 0 || file[0] != 0xF0)
        {
            switch (file.Length)
            {
                case BankSize: Bank(file); break;
                case VoiceSize or VoiceSize + 1: names.Add(Name(file.AsSpan(145, 10))); break;
                case PackedSize: names.Add(Name(file.AsSpan(118, 10))); break;
            }
            return names;
        }
        var at = 0;
        while (at < file.Length)
        {
            if (file[at] != 0xF0)
            {
                at++;
                continue;
            }
            var end = Array.IndexOf(file, (byte)0xF7, at);
            if (end < 0)
                break;
            var message = file.AsSpan(at, end - at + 1);
            var yamaha = message.Length > 6 && message[1] == 0x43 && (message[2] & 0xF0) == 0;
            if (yamaha && message[3] == 0x00 && message.Length >= 6 + VoiceSize + 2)
                names.Add(Name(message.Slice(6 + 145, 10)));
            else if (yamaha && message[3] == 0x09 && message.Length >= 6 + BankSize + 2)
                Bank(message.Slice(6, BankSize));
            at = end + 1;
        }
        return names;
    }

    /// <summary>The voices of the file at a path; none where it cannot be
    /// read.</summary>
    public static IReadOnlyList<string> Names(string path)
    {
        try
        {
            return Names(File.ReadAllBytes(path));
        }
        catch (IOException)
        {
            return [];
        }
        catch (UnauthorizedAccessException)
        {
            return [];
        }
    }

    /// <summary>A name as the DX7 stores it, ten characters padded with
    /// spaces, as it is said: what is not printable a space, runs of spaces
    /// one, and none at either end.</summary>
    private static string Name(ReadOnlySpan<byte> letters)
    {
        var text = new string([.. letters.ToArray().Select(b => b is >= 32 and < 127 ? (char)b : ' ')]);
        return string.Join(' ', text.Split(' ', StringSplitOptions.RemoveEmptyEntries));
    }
}
