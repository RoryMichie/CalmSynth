using System.Buffers.Binary;
using System.Net.Sockets;
using System.Text.Json;
using System.Text.Json.Nodes;
using Lightspeed.CalmSynth;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>The protocol, read against the Rust side's fixtures: every
/// sample message reads as a message and writes back as the same JSON.</summary>
public sealed class ProtocolTests
{
    private static string Fixtures([System.Runtime.CompilerServices.CallerFilePath] string here = "") =>
        Path.GetFullPath(Path.Combine(Path.GetDirectoryName(here)!, "..", "..", "protocol", "fixtures"));

    public static IEnumerable<object[]> Names() =>
        Directory.GetFiles(Fixtures(), "*.json").Select(path => new object[] { Path.GetFileNameWithoutExtension(path) });

    [Theory]
    [MemberData(nameof(Names))]
    public void EveryFixtureReadsAndWritesBackTheSame(string name)
    {
        var text = File.ReadAllText(Path.Combine(Fixtures(), name + ".json"));
        string again;
        if (name.StartsWith("request", StringComparison.Ordinal))
        {
            var message = JsonSerializer.Deserialize(text, ProtocolJsonContext.Default.FromController);
            Assert.NotNull(message);
            again = JsonSerializer.Serialize(message, ProtocolJsonContext.Default.FromController);
        }
        else
        {
            var message = JsonSerializer.Deserialize(text, ProtocolJsonContext.Default.FromPlugin);
            Assert.NotNull(message);
            again = JsonSerializer.Serialize(message, ProtocolJsonContext.Default.FromPlugin);
        }
        Assert.True(Same(JsonNode.Parse(text), JsonNode.Parse(again)), $"{name} wrote back as {again}");
    }

    [Fact]
    public void AModulateRequestIsWhatTheFixtureHolds()
    {
        var text = File.ReadAllText(Path.Combine(Fixtures(), "request-modulate.json"));
        var request = Assert.IsType<Request>(JsonSerializer.Deserialize(text, ProtocolJsonContext.Default.FromController));
        Assert.Equal(new Modulate(new End(2, 0), new End(1, 0), -0.5f, 0.5f), request.Command);
    }

    /// <summary>Two JSON trees alike, numbers compared by value: Rust writes
    /// 0.0 where .NET writes 0.</summary>
    private static bool Same(JsonNode? a, JsonNode? b) => (a, b) switch
    {
        (null, null) => true,
        (JsonObject x, JsonObject y) => x.Count == y.Count
            && x.All(pair => y.TryGetPropertyValue(pair.Key, out var other) && Same(pair.Value, other)),
        (JsonArray x, JsonArray y) => x.Count == y.Count && x.Zip(y).All(pair => Same(pair.First, pair.Second)),
        (JsonValue x, JsonValue y) when x.TryGetValue<double>(out var m) && y.TryGetValue<double>(out var n) => m == n,
        (JsonValue x, JsonValue y) => x.ToJsonString() == y.ToJsonString(),
        _ => false,
    };
}

/// <summary>The listener, over a real socket, with the test as a plugin.</summary>
public sealed class LinkTests
{
    private static byte[] Frame(string json)
    {
        var body = System.Text.Encoding.UTF8.GetBytes(json);
        var framed = new byte[4 + body.Length];
        BinaryPrimitives.WriteUInt32LittleEndian(framed, (uint)body.Length);
        body.CopyTo(framed, 4);
        return framed;
    }

    private static LinkEvent Next(ILink link)
    {
        var until = DateTime.UtcNow.AddSeconds(5);
        while (DateTime.UtcNow < until)
        {
            if (link.TryRead(out var heard) && heard is not null)
                return heard;
            Thread.Sleep(5);
        }
        throw new TimeoutException("the link heard nothing");
    }

    [Fact]
    public void APluginSaysHelloSendsItsPatchAndHearsARequest()
    {
        var path = Path.Combine(Path.GetTempPath(), $"calmsynth-controller-{Environment.ProcessId}.sock");
        using var link = new Link(path);
        using var plugin = new Socket(AddressFamily.Unix, SocketType.Stream, ProtocolType.Unspecified);
        var until = DateTime.UtcNow.AddSeconds(5);
        while (true)
        {
            try { plugin.Connect(new UnixDomainSocketEndPoint(path)); break; }
            catch (SocketException) when (DateTime.UtcNow < until) { Thread.Sleep(10); }
        }
        plugin.Send(Frame("""{"type":"hello","protocol":2,"synth":"CalmSynth","version":"0.1.0","instance":"a","name":"Bass","catalogue":[]}"""));
        plugin.Send(Frame("""{"type":"patch","revision":0,"patch":{"voices":16,"modules":[],"connections":[]}}"""));
        var arrived = Assert.IsType<LinkEvent.Arrived>(Next(link));
        Assert.Equal("Bass", arrived.Hello.Name);
        var patched = Assert.IsType<LinkEvent.Patched>(Next(link));
        Assert.Equal(16u, patched.Patch.Patch.Voices);

        Assert.True(link.Send(arrived.Connection, new Request(1, new SetVoices(8))));
        var header = new byte[4];
        var got = 0;
        while (got < 4) got += plugin.Receive(header, got, 4 - got, SocketFlags.None);
        var body = new byte[BinaryPrimitives.ReadUInt32LittleEndian(header)];
        got = 0;
        while (got < body.Length) got += plugin.Receive(body, got, body.Length - got, SocketFlags.None);
        var json = JsonNode.Parse(body)!;
        Assert.Equal("request", (string?)json["type"]);
        Assert.Equal("set_voices", (string?)json["command"]!["kind"]);
        Assert.Equal(8, (int?)json["command"]!["voices"]);

        plugin.Close();
        Assert.IsType<LinkEvent.Left>(Next(link));
    }
}

/// <summary>What a reader hears, with the link played by the test.</summary>
public sealed class ControllerTests
{
    private sealed class FakeLink : ILink
    {
        public Queue<LinkEvent> Heard { get; } = new();
        public List<(int, FromController)> Sent { get; } = [];
        public bool TryRead(out LinkEvent? item) => Heard.TryDequeue(out item);
        public bool Send(int connection, FromController message) { Sent.Add((connection, message)); return true; }
        public void Dispose() { }
    }

    private static (ShellTestUi, FakeLink) Start()
    {
        var link = new FakeLink();
        var ui = new ShellTestUi(CalmSynthProgram.Create(() => link));
        ui.Spawn(CalmSynthProgram.ProgramName);
        return (ui, link);
    }

    private static Hello Hello(string instance, string name) =>
        new(Framing.Version, "CalmSynth", "0.1.0", instance, name, [new Kind("lfo", "LFO")]);

    private static PatchMessage OnePatch() => new(0, new Patch(16,
        [
            new Module(0, "output", "output", true, false, Voicing.Global, true,
                [new Input("audio", true, true, 0, Combines.Adds)], [], []),
            new Module(1, "osc 1", "oscillator", false, false, Voicing.PerVoice, false,
                [new Input("pitch", true, false, 0, Combines.Adds)], [new Output("audio", true, true, -1, 1)], []),
        ],
        [new Connection(0, new End(1, 0), new End(0, 0), false, Combines.Adds)]));

    /// <summary>The empty controller has nothing focusable, so its label
    /// is not read: only the task's name. What it should say is for the
    /// design of the controller to settle.</summary>
    [Fact]
    public void WithNothingConnectedItSaysOnlyItsName()
    {
        var (ui, _) = Start();
        using var _ui = ui;
        ui.Expect("CalmSynth");
    }

    [Fact]
    public void AnInstanceThatConnectsIsATabWithItsPatch()
    {
        var (ui, link) = Start();
        using var _ui = ui;
        link.Heard.Enqueue(new LinkEvent.Arrived(1, Hello("a", "Bass")));
        link.Heard.Enqueue(new LinkEvent.Patched(1, OnePatch()));
        ui.Wait(50);
        ui.Press("tab");
        ui.Expect("Instances tab control Bass");
        ui.Press("tab");
        ui.Expect("Bass group Patch tree view output 0 collapsed 1 items");
    }

    [Fact]
    public void ARefusedRequestSaysWhy()
    {
        var (ui, link) = Start();
        using var _ui = ui;
        link.Heard.Enqueue(new LinkEvent.Arrived(1, Hello("a", "Bass")));
        link.Heard.Enqueue(new LinkEvent.Replied(1, new Reply(4, 2, "there is no such module", null)));
        ui.Wait(50);
        ui.Expect("there is no such module");
    }

    [Fact]
    public void AnInstanceThatLeavesTakesItsTabWithIt()
    {
        var (ui, link) = Start();
        using var _ui = ui;
        link.Heard.Enqueue(new LinkEvent.Arrived(1, Hello("a", "Bass")));
        link.Heard.Enqueue(new LinkEvent.Arrived(2, Hello("b", "Lead")));
        ui.Wait(50);
        link.Heard.Enqueue(new LinkEvent.Left(1, null));
        ui.Wait(50);
        ui.Press("tab");
        ui.Expect("Instances tab control Lead");
    }
}
