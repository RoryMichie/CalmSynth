using System.Text.Json.Serialization;
using Lightspeed.Core;
using Lightspeed.Files;
using Srui;

// The loader reads this one attribute rather than scanning every type.
[assembly: ProgramAssembly(typeof(Lightspeed.CalmSynth.CalmSynthEntry))]

namespace Lightspeed.CalmSynth;

/// <summary>
/// CalmSynth - The interface to CalmSynth, a patch tree for every instance that connects
/// </summary>
public sealed class CalmSynthEntry : IProgramEntry
{
    /// <inheritdoc/>
    public IEnumerable<ProgramDefinition> Programs(ProgramServices services) =>
        new[] { CalmSynthProgram.Create(services.Index) };
}

public static class CalmSynthProgram
{
    public const string ProgramName = "CalmSynth";

    /// <summary>The registration: what the launcher lists and what the
    /// shell builds an instance from. Tests call the overload with a link
    /// of their own and hand the result to <c>ShellTestUi</c>.</summary>
    public static ProgramDefinition Create(FileIndexService index) =>
        Create(() => new Link(Framing.SocketPath), index);

    internal static ProgramDefinition Create(Func<ILink> link, FileIndexService? index = null) => new()
    {
        Name = ProgramName,
        Tagline = "The interface to CalmSynth, a patch tree for every instance that connects",
        SettingsKey = "calmsynth",
        // One controller: it owns the socket every plugin connects to.
        SingleInstance = true,
        Build = context => _ = new Instance(context, link(), index),
    };

    /// <summary>An instance of CalmSynth connected to this controller: its
    /// connection, what it is called, and its patch.</summary>
    private sealed class Connected(int connection, string name, PatchView view)
    {
        public int Connection { get; } = connection;
        public string Name { get; } = name;
        public PatchView View { get; } = view;
    }

    /// <summary>The controller while its task is open: it listens for as
    /// long as it lives, and each plugin that connects is a tree of its
    /// patch, named for the instance, so that Tab goes from one instance to
    /// the next. The listener's events are drained on a ticker, never
    /// pushed; the link holds no widget.</summary>
    private sealed class Instance
    {
        private readonly ProgramContext _context;
        private readonly SruiApp _app;
        private readonly ILink _link;
        private readonly FileDialogs? _files;
        private readonly List<Connected> _instances = [];
        private readonly Label _status;
        private int _unnamed;

        public Instance(ProgramContext context, ILink link, FileIndexService? index)
        {
            _context = context;
            _app = context.App;
            _link = link;
            _files = index is null ? null : new FileDialogs(_app, index, context.Shell.Bindings);
            _status = new Label(_app, "No instances connected");
            _app.StartTicker(20).Tick += Drain;
            context.Hosted.Closed += _link.Dispose;
        }

        /// <summary>Takes up what the listener has heard, a few at a time so
        /// that a busy plugin still yields to the keyboard.</summary>
        private void Drain()
        {
            var readings = new List<(Connected Instance, Reading Reading)>();
            for (var i = 0; i < 32 && _link.TryRead(out var heard); i++)
            {
                switch (heard)
                {
                    case LinkEvent.Read read when Find(read.Connection) is { } instance:
                        readings.Add((instance, read.Reading));
                        break;
                    case LinkEvent.Arrived arrived:
                        var name = arrived.Hello.Name ?? $"Instance {++_unnamed}";
                        var connection = arrived.Connection;
                        var view = new PatchView(
                            _app, message => _link.Send(connection, message), arrived.Hello.Catalogue,
                            _files, _context.Shell.Bindings,
                            _context.Settings(CalmSynthJsonContext.Default.CalmSynthSettings));
                        _instances.Add(new Connected(connection, name, view));
                        view.MakeTree(_app, name);
                        _status.Hidden = true;
                        _status.Name = "No instances connected";
                        break;
                    case LinkEvent.Patched patched when Find(patched.Connection) is { } instance:
                        instance.View.Apply(patched.Patch.Patch);
                        break;
                    case LinkEvent.Replied replied when Find(replied.Connection) is { } instance:
                        instance.View.Replied(replied.Reply);
                        break;
                    case LinkEvent.Informed informed when Find(informed.Connection) is { } instance:
                        instance.View.Inform(informed.Info);
                        break;
                    case LinkEvent.Left left when Find(left.Connection) is { } gone:
                        _instances.Remove(gone);
                        gone.View.RemoveTree();
                        _status.Hidden = _instances.Count > 0;
                        break;
                    // Shown and not announced: a plugin tries again every second.
                    case LinkEvent.Refused refused:
                        _status.Name = $"A plugin was refused: {refused.Error}";
                        break;
                    case LinkEvent.Failed failed:
                        _status.Name = $"Could not listen: {failed.Error}";
                        break;
                }
            }
            Say(readings);
        }

        /// <summary>Says what probes read in one pass: a line for each
        /// probe, the latest reading of each of its voices in it.</summary>
        private void Say(List<(Connected Instance, Reading Reading)> readings)
        {
            if (readings.Count == 0)
                return;
            var probes = _instances
                .SelectMany(instance => (instance.View.Patch?.Modules ?? [])
                    .Where(module => Readings.Reads(module) is not null)
                    .Select(module => new Readings.Placed(instance.View.Patch?.Name ?? instance.Name, module)))
                .ToList();
            foreach (var byProbe in readings.GroupBy(r => (r.Instance, r.Reading.Module)))
            {
                var probe = probes.FirstOrDefault(placed =>
                    placed.Probe.Id == byProbe.Key.Module
                    && byProbe.Key.Instance.View.Patch?.Modules.Contains(placed.Probe) == true);
                if (probe is null)
                    continue;
                var latest = byProbe
                    .GroupBy(r => r.Reading.Voice)
                    .Select(voice => voice.Last().Reading)
                    .OrderBy(reading => reading.Voice)
                    .ToList();
                _app.Announce(Readings.Say(probe, latest, probes));
            }
        }

        private Connected? Find(int connection) =>
            _instances.FirstOrDefault(instance => instance.Connection == connection);
    }
}

/// <summary>The program's settings document. Source-generated JSON,
/// like every document in Lightspeed: no reflection over user data.</summary>
public sealed class CalmSynthSettings
{
    public int Opened { get; set; }

    /// <summary>Where a patch was last saved or opened.</summary>
    public string? PatchFolder { get; set; }
}

[JsonSourceGenerationOptions(WriteIndented = true)]
[JsonSerializable(typeof(CalmSynthSettings))]
public sealed partial class CalmSynthJsonContext : JsonSerializerContext
{
}
