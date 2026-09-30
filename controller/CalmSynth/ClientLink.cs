using System.Collections.Concurrent;
using System.Net.Sockets;
using System.Threading.Channels;

namespace Lightspeed.CalmSynth;

/// <summary>What the client listener tells the program, drained on its
/// ticker beside the plugins' events.</summary>
internal abstract record ClientEvent
{
    public sealed record Greeted(int Client, uint Protocol) : ClientEvent;
    public sealed record Asked(int Client, ClientRequest Request) : ClientEvent;
    public sealed record Left(int Client) : ClientEvent;
}

internal interface IClientLink : IDisposable
{
    bool TryRead(out ClientEvent? item);
    bool Send(int client, ToClient message);
}

/// <summary>Listens on the clients' socket, beside the plugins': a client,
/// such as the command line, asks for instances and sends requests for
/// them, which the program passes on. Like <see cref="Link"/> it owns only
/// transport, hands what it hears to the program through a channel, and
/// stops without blocking the program's thread.</summary>
internal sealed class ClientLink : IClientLink
{
    private readonly CancellationTokenSource _stop = new();
    private readonly Channel<ClientEvent> _events = Channel.CreateBounded<ClientEvent>(256);
    private readonly ConcurrentDictionary<int, Channel<byte[]>> _outgoing = new();
    private readonly string _path;
    private Socket? _listener;
    private int _next;

    public ClientLink(string path)
    {
        _path = path;
        _ = Run();
    }

    public bool TryRead(out ClientEvent? item) => _events.Reader.TryRead(out item);

    public bool Send(int client, ToClient message) =>
        _outgoing.TryGetValue(client, out var channel)
        && channel.Writer.TryWrite(Framing.Frame(message));

    private async Task Run()
    {
        var token = _stop.Token;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(_path)!);
            if (File.Exists(_path))
                File.Delete(_path);
            _listener = new Socket(AddressFamily.Unix, SocketType.Stream, ProtocolType.Unspecified);
            _listener.Bind(new UnixDomainSocketEndPoint(_path));
            _listener.Listen(16);
            while (!token.IsCancellationRequested)
            {
                var socket = await _listener.AcceptAsync(token).ConfigureAwait(false);
                _ = Serve(Interlocked.Increment(ref _next), socket, token);
            }
        }
        // A client that cannot connect says so itself; the controller goes on
        // serving its plugins.
        catch (Exception e) when (e is IOException or SocketException or UnauthorizedAccessException
                                      or OperationCanceledException or ObjectDisposedException) { }
    }

    private async Task Serve(int client, Socket socket, CancellationToken token)
    {
        var outgoing = Channel.CreateBounded<byte[]>(64);
        _outgoing[client] = outgoing;
        var stream = new NetworkStream(socket, ownsSocket: false);
        var writer = Write(stream, outgoing, token);
        try
        {
            var frames = new Frames();
            var buffer = new byte[64 * 1024];
            while (true)
            {
                var count = await stream.ReadAsync(buffer, token).ConfigureAwait(false);
                if (count == 0)
                    break;
                frames.Push(buffer.AsSpan(0, count));
                while (frames.NextFromClient() is { } message)
                {
                    ClientEvent heard = message switch
                    {
                        ClientHello hello => new ClientEvent.Greeted(client, hello.Protocol),
                        ClientRequest request => new ClientEvent.Asked(client, request),
                        _ => throw new InvalidDataException("a client sent what is not a message"),
                    };
                    await _events.Writer.WriteAsync(heard, token).ConfigureAwait(false);
                }
            }
        }
        catch (Exception e) when (e is IOException or SocketException or InvalidDataException
                                      or System.Text.Json.JsonException or OperationCanceledException
                                      or ObjectDisposedException) { }
        finally
        {
            _outgoing.TryRemove(client, out _);
            outgoing.Writer.TryComplete();
            try { await writer.ConfigureAwait(false); }
            catch (Exception e) when (e is IOException or SocketException or OperationCanceledException
                                          or ObjectDisposedException) { }
            socket.Dispose();
            if (!token.IsCancellationRequested)
                _events.Writer.TryWrite(new ClientEvent.Left(client));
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
