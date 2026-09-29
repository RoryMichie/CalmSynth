using System.Buffers.Binary;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Lightspeed.CalmSynth;

// The controller's side of the protocol between CalmSynth plugins and this
// program. protocol\PROTOCOL.md in the CalmSynth repository is the
// specification; the Rust crate beside it is the other side; both sides'
// tests read protocol\fixtures, a sample of every message, so that neither
// drifts unseen.

/// <summary>Everything a plugin sends.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "type")]
[JsonDerivedType(typeof(Hello), "hello")]
[JsonDerivedType(typeof(PatchMessage), "patch")]
[JsonDerivedType(typeof(Reply), "reply")]
public abstract record FromPlugin;

/// <summary>The first message a plugin sends.</summary>
public sealed record Hello(uint Protocol, string Synth, string Version, string Instance, string? Name)
    : FromPlugin;

/// <summary>The whole patch, after the hello and after every change.</summary>
public sealed record PatchMessage(ulong Revision, Patch Patch) : FromPlugin;

/// <summary>What became of a request: an error in words to be spoken, or
/// null where it was done.</summary>
public sealed record Reply(ulong Id, ulong Revision, string? Error) : FromPlugin;

public sealed record Patch(uint Voices, IReadOnlyList<Module> Modules, IReadOnlyList<Connection> Connections);

public sealed record Module(
    uint Id, string Name, Voicing Voicing, IReadOnlyList<Input> Inputs, IReadOnlyList<Output> Outputs);

[JsonConverter(typeof(JsonStringEnumConverter<Voicing>))]
public enum Voicing
{
    [JsonStringEnumMemberName("per_voice")] PerVoice,
    [JsonStringEnumMemberName("global")] Global,
    [JsonStringEnumMemberName("follow")] Follow,
}

public sealed record Input(string Name, bool Stereo, float Rest, Combines Usually);

public sealed record Output(string Name, bool Stereo, float Lowest, float Highest);

[JsonConverter(typeof(JsonStringEnumConverter<Combines>))]
public enum Combines
{
    [JsonStringEnumMemberName("adds")] Adds,
    [JsonStringEnumMemberName("multiplies")] Multiplies,
}

public sealed record End(uint Module, uint Port);

public sealed record Connection(uint Id, End From, End To, bool Delayed, Combines Combines);

/// <summary>Everything a controller sends.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "type")]
[JsonDerivedType(typeof(Request), "request")]
public abstract record FromController;

public sealed record Request(ulong Id, Command Command) : FromController;

/// <summary>A change to the patch.</summary>
[JsonPolymorphic(TypeDiscriminatorPropertyName = "kind")]
[JsonDerivedType(typeof(Connect), "connect")]
[JsonDerivedType(typeof(Disconnect), "disconnect")]
[JsonDerivedType(typeof(Modulate), "modulate")]
[JsonDerivedType(typeof(Remove), "remove")]
[JsonDerivedType(typeof(SetCombines), "set_combines")]
[JsonDerivedType(typeof(SetDelayed), "set_delayed")]
[JsonDerivedType(typeof(SetVoices), "set_voices")]
public abstract record Command;

public sealed record Connect(End From, End To) : Command;
public sealed record Disconnect(uint Connection) : Command;
public sealed record Modulate(End From, End To, float Minimum, float Maximum) : Command;
public sealed record Remove(uint Module) : Command;
public sealed record SetCombines(uint Connection, Combines Combines) : Command;
public sealed record SetDelayed(uint Connection, bool Delayed) : Command;
public sealed record SetVoices(uint Voices) : Command;

[JsonSourceGenerationOptions(PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(FromPlugin))]
[JsonSerializable(typeof(FromController))]
public sealed partial class ProtocolJsonContext : JsonSerializerContext
{
}

/// <summary>Framing: four bytes of length, little-endian, then UTF-8 JSON.</summary>
public static class Framing
{
    /// <summary>The protocol's version.</summary>
    public const uint Version = 1;

    /// <summary>The longest frame either side sends.</summary>
    public const int MostFrame = 16 * 1024 * 1024;

    /// <summary>Where the controller listens.</summary>
    public static string SocketPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CalmSynth", "controller.sock");

    public static byte[] Frame(FromController message)
    {
        var json = JsonSerializer.SerializeToUtf8Bytes(message, ProtocolJsonContext.Default.FromController);
        var framed = new byte[4 + json.Length];
        BinaryPrimitives.WriteUInt32LittleEndian(framed, (uint)json.Length);
        json.CopyTo(framed, 4);
        return framed;
    }
}

/// <summary>Takes bytes as they arrive, in pieces of any size, and gives
/// back whole messages from a plugin.</summary>
public sealed class Frames
{
    private readonly List<byte> _buffer = [];

    public void Push(ReadOnlySpan<byte> bytes)
    {
        foreach (var b in bytes)
            _buffer.Add(b);
    }

    /// <summary>The next whole message, if one has arrived. Throws on a
    /// frame too long, or one that is not a message.</summary>
    public FromPlugin? Next()
    {
        if (_buffer.Count < 4)
            return null;
        Span<byte> header = stackalloc byte[4];
        for (var i = 0; i < 4; i++)
            header[i] = _buffer[i];
        var length = BinaryPrimitives.ReadUInt32LittleEndian(header);
        if (length > Framing.MostFrame)
            throw new InvalidDataException($"a frame of {length} bytes is too long");
        if (_buffer.Count < 4 + (int)length)
            return null;
        var body = _buffer.GetRange(4, (int)length).ToArray();
        _buffer.RemoveRange(0, 4 + (int)length);
        return JsonSerializer.Deserialize(body, ProtocolJsonContext.Default.FromPlugin)
            ?? throw new InvalidDataException("a frame is not a message");
    }
}
