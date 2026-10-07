using System.Collections.Concurrent;
using System.Net.Sockets;
using System.Threading.Channels;

namespace Lightspeed.CalmSynth;

/// <summary>What the listener tells the program, drained on its ticker.</summary>
internal abstract record LinkEvent
{
    /// <summary>A plugin connected and said hello; <c>Connection</c> names
    /// it from now on.</summary>
    public sealed record Arrived(int Connection, Hello Hello) : LinkEvent;
    public sealed record Patched(int Connection, PatchMessage Patch) : LinkEvent;
    public sealed record Replied(int Connection, Reply Reply) : LinkEvent;
    public sealed record Informed(int Connection, Info Info) : LinkEvent;
    public sealed record Read(int Connection, Reading Reading) : LinkEvent;
    /// <summary>Rests the host moved: the patch is as it was but for them.</summary>
    public sealed record RestsMoved(int Connection, IReadOnlyList<RestMoved> Rests) : LinkEvent;
    /// <summary>Macros moved, by the host or the controller.</summary>
    public sealed record MacrosMoved(int Connection, IReadOnlyList<MacroValue> Macros) : LinkEvent;
    /// <summary>A connection ended, with why where it went wrong.</summary>
    public sealed record Left(int Connection, string? Error) : LinkEvent;
    /// <summary>A plugin refused before its hello was taken, such as one
    /// of another protocol, and why.</summary>
    public sealed record Refused(string Error) : LinkEvent;
    /// <summary>The listener could not listen, or stopped.</summary>
    public sealed record Failed(string Error) : LinkEvent;
}

internal interface ILink : IDisposable
{
    bool TryRead(out LinkEvent? item);
    bool Send(int connection, FromController message);
}

/// <summary>Listens on the controller's socket and serves every plugin that
/// connects. Like Lightspeed's MUD session, it owns only transport state,
/// never an app or a widget: what it hears goes into a bounded channel the
/// program drains on its ticker, and what the program sends goes into a
/// channel for each connection that a writer empties. Disposing it stops
/// everything without blocking the program's thread.</summary>
internal sealed class Link : ILink
{
    private readonly CancellationTokenSource _stop = new();
    private readonly Channel<LinkEvent> _events = Channel.CreateBounded<LinkEvent>(256);
    private readonly ConcurrentDictionary<int, Channel<byte[]>> _outgoing = new();
    private readonly string _path;
    private Socket? _listener;
    private int _next;
    internal Task Completion { get; }

    public Link(string path)
    {
        _path = path;
        Completion = Run();
    }

    public bool TryRead(out LinkEvent? item) => _events.Reader.TryRead(out item);

    public bool Send(int connection, FromController message) =>
        _outgoing.TryGetValue(connection, out var channel)
        && channel.Writer.TryWrite(Framing.Frame(message));

    private async Task Run()
    {
        var token = _stop.Token;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(_path)!);
            // A socket file left behind by a controller that did not close
            // cleanly would refuse the bind.
            if (File.Exists(_path))
                File.Delete(_path);
            _listener = new Socket(AddressFamily.Unix, SocketType.Stream, ProtocolType.Unspecified);
            _listener.Bind(new UnixDomainSocketEndPoint(_path));
            _listener.Listen(16);
            while (!token.IsCancellationRequested)
            {
                var socket = await _listener.AcceptAsync(token).ConfigureAwait(false);
                var connection = Interlocked.Increment(ref _next);
                _ = Serve(connection, socket, token);
            }
        }
        catch (Exception e) when (e is IOException or SocketException or UnauthorizedAccessException)
        {
            if (!token.IsCancellationRequested)
                _events.Writer.TryWrite(new LinkEvent.Failed(e.Message));
        }
        catch (OperationCanceledException) { }
        catch (ObjectDisposedException) { }
    }

    /// <summary>One plugin, from its hello until it goes.</summary>
    private async Task Serve(int connection, Socket socket, CancellationToken token)
    {
        string? error = null;
        var outgoing = Channel.CreateBounded<byte[]>(128);
        Task? writer = null;
        var greeted = false;
        try
        {
            var stream = new NetworkStream(socket, ownsSocket: false);
            var frames = new Frames();
            var buffer = new byte[64 * 1024];
            while (true)
            {
                var count = await stream.ReadAsync(buffer, token).ConfigureAwait(false);
                if (count == 0)
                    break;
                frames.Push(buffer.AsSpan(0, count));
                while (frames.Next() is { } message)
                {
                    if (!greeted)
                    {
                        if (message is not Hello hello)
                            throw new InvalidDataException("a plugin spoke before it said hello");
                        if (hello.Protocol != Framing.Version)
                            throw new InvalidDataException(
                                $"a plugin speaks protocol {hello.Protocol}, and this controller {Framing.Version}");
                        greeted = true;
                        _outgoing[connection] = outgoing;
                        writer = Write(stream, outgoing, token);
                        await _events.Writer.WriteAsync(new LinkEvent.Arrived(connection, hello), token)
                            .ConfigureAwait(false);
                        continue;
                    }
                    LinkEvent heard = message switch
                    {
                        PatchMessage patch => new LinkEvent.Patched(connection, patch),
                        Reply reply => new LinkEvent.Replied(connection, reply),
                        Info info => new LinkEvent.Informed(connection, info),
                        Reading reading => new LinkEvent.Read(connection, reading),
                        RestsMessage rests => new LinkEvent.RestsMoved(connection, rests.Rests),
                        MacrosMessage macros => new LinkEvent.MacrosMoved(connection, macros.Macros),
                        _ => throw new InvalidDataException("a plugin said hello twice"),
                    };
                    await _events.Writer.WriteAsync(heard, token).ConfigureAwait(false);
                }
            }
        }
        catch (Exception e) when (e is IOException or SocketException or InvalidDataException
                                      or System.Text.Json.JsonException)
        {
            if (!token.IsCancellationRequested)
                error = e.Message;
        }
        catch (OperationCanceledException) { }
        catch (ObjectDisposedException) { }
        finally
        {
            _outgoing.TryRemove(connection, out _);
            outgoing.Writer.TryComplete();
            socket.Dispose();
            if (writer is not null)
            {
                try { await writer.ConfigureAwait(false); }
                catch (Exception e) when (e is IOException or SocketException or OperationCanceledException
                                              or ObjectDisposedException) { }
            }
            if (greeted && !token.IsCancellationRequested)
                _events.Writer.TryWrite(new LinkEvent.Left(connection, error));
            else if (error is not null)
                _events.Writer.TryWrite(new LinkEvent.Refused(error));
        }
    }

    private static async Task Write(NetworkStream stream, Channel<byte[]> outgoing, CancellationToken token)
    {
        await foreach (var bytes in outgoing.Reader.ReadAllAsync(token).ConfigureAwait(false))
            await stream.WriteAsync(bytes, token).ConfigureAwait(false);
    }

    public void Dispose()
    {
        if (_stop.IsCancellationRequested)
            return;
        _stop.Cancel();
        _listener?.Dispose();
        try
        {
            if (File.Exists(_path))
                File.Delete(_path);
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }
}
