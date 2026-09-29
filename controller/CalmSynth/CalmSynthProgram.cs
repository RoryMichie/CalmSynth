using System.Text.Json.Serialization;
using Lightspeed.Core;
using Lightspeed.Files;
using Srui;

// The loader reads this one attribute rather than scanning every type.
[assembly: ProgramAssembly(typeof(Lightspeed.CalmSynth.CalmSynthEntry))]

namespace Lightspeed.CalmSynth;

/// <summary>
/// CalmSynth - The interface to CalmSynth, one tab for every instance that connects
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
        Tagline = "The interface to CalmSynth, one tab for every instance that connects",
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
    /// long as it lives, and each plugin that connects is a tab showing its
    /// patch as a tree. The listener's events are drained on a ticker, never
    /// pushed; the link holds no widget.</summary>
    private sealed class Instance
    {
        private readonly ProgramContext _context;
        private readonly SruiApp _app;
        private readonly ILink _link;
        private readonly FileDialogs? _files;
        private readonly List<Connected> _instances = [];
        private readonly Label _status;
        private TabControl? _tabs;
        private readonly List<Group> _panels = [];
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
            for (var i = 0; i < 32 && _link.TryRead(out var heard); i++)
            {
                switch (heard)
                {
                    case LinkEvent.Arrived arrived:
                        var name = arrived.Hello.Name ?? $"Instance {++_unnamed}";
                        var connection = arrived.Connection;
                        var view = new PatchView(
                            _app, message => _link.Send(connection, message), arrived.Hello.Catalogue,
                            _files, _context.Shell.Bindings);
                        _instances.Add(new Connected(connection, name, view));
                        Rebuild();
                        break;
                    case LinkEvent.Patched patched when Find(patched.Connection) is { } instance:
                        instance.View.Apply(patched.Patch.Patch);
                        break;
                    case LinkEvent.Replied replied when Find(replied.Connection) is { } instance:
                        instance.View.Replied(replied.Reply);
                        break;
                    case LinkEvent.Left left when Find(left.Connection) is { } gone:
                        _instances.Remove(gone);
                        Rebuild();
                        break;
                    case LinkEvent.Failed failed:
                        _status.Name = $"Could not listen: {failed.Error}";
                        break;
                }
            }
        }

        private Connected? Find(int connection) =>
            _instances.FirstOrDefault(instance => instance.Connection == connection);

        /// <summary>Builds the tabs again for the instances connected now,
        /// keeping the one that was showing where it is still there. SRUI's
        /// tab control has a fixed list of tabs, so an instance coming or
        /// going makes a new one.</summary>
        private void Rebuild()
        {
            var showing = _tabs is { } tabs && tabs.ActiveIndex >= 0 && tabs.ActiveIndex < _instances.Count + 1
                ? tabs.ActiveTab
                : null;
            _tabs?.Remove();
            foreach (var panel in _panels)
                panel.Remove();
            _panels.Clear();
            _tabs = null;
            _status.Hidden = _instances.Count > 0;
            if (_instances.Count == 0)
                return;
            var names = _instances.Select(instance => instance.Name).ToList();
            var active = Math.Max(0, names.IndexOf(showing ?? ""));
            _tabs = new TabControl(_app, "Instances", names, active);
            foreach (var instance in _instances)
            {
                var panel = new Group(_app, instance.Name);
                instance.View.MakeTree(panel);
                _panels.Add(panel);
            }
            _tabs.AttachPanels([.. _panels]);
        }
    }
}

/// <summary>The program's settings document. Source-generated JSON,
/// like every document in Lightspeed: no reflection over user data.</summary>
public sealed class CalmSynthSettings
{
    public int Opened { get; set; }
}

[JsonSourceGenerationOptions(WriteIndented = true)]
[JsonSerializable(typeof(CalmSynthSettings))]
public sealed partial class CalmSynthJsonContext : JsonSerializerContext
{
}
