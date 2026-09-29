using System.Text.Json.Serialization;
using Lightspeed.Core;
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
        new[] { CalmSynthProgram.Create() };
}

public static class CalmSynthProgram
{
    public const string ProgramName = "CalmSynth";

    /// <summary>The registration: what the launcher lists and what the
    /// shell builds an instance from. Tests call the overload with a link
    /// of their own and hand the result to <c>ShellTestUi</c>.</summary>
    public static ProgramDefinition Create() => Create(() => new Link(Framing.SocketPath));

    internal static ProgramDefinition Create(Func<ILink> link) => new()
    {
        Name = ProgramName,
        Tagline = "The interface to CalmSynth, one tab for every instance that connects",
        SettingsKey = "calmsynth",
        // One controller: it owns the socket every plugin connects to.
        SingleInstance = true,
        Build = context => _ = new Instance(context, link()),
    };

    /// <summary>An instance of CalmSynth connected to this controller: its
    /// connection, what it is called, and its patch as it last sent it.</summary>
    private sealed class Connected(int connection, string name)
    {
        public int Connection { get; } = connection;
        public string Name { get; } = name;
        public PatchMessage? Patch { get; set; }
        public TreeView? Tree { get; set; }
    }

    /// <summary>The controller while its task is open: it listens for as
    /// long as it lives, and each plugin that connects is a tab showing its
    /// patch as a tree. The listener's events are drained on a ticker, never
    /// pushed; the link holds no widget.</summary>
    private sealed class Instance
    {
        private readonly SruiApp _app;
        private readonly ILink _link;
        private readonly List<Connected> _instances = [];
        private readonly Label _status;
        private TabControl? _tabs;
        private readonly List<Group> _panels = [];
        private int _unnamed;

        public Instance(ProgramContext context, ILink link)
        {
            _app = context.App;
            _link = link;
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
                        _instances.Add(new Connected(arrived.Connection, name));
                        Rebuild();
                        break;
                    case LinkEvent.Patched patched when Find(patched.Connection) is { } instance:
                        instance.Patch = patched.Patch;
                        instance.Tree?.SetRoots(Nodes(patched.Patch.Patch));
                        break;
                    case LinkEvent.Replied { Reply.Error: { } error }:
                        _app.Announce(error);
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
                instance.Tree = new TreeView(
                    panel, "Patch", instance.Patch is { } patch ? Nodes(patch.Patch) : []);
                _panels.Add(panel);
            }
            _tabs.AttachPanels([.. _panels]);
        }

        /// <summary>A patch as a tree: each module, with its inputs and
        /// outputs under it, and then the connections.</summary>
        private static List<TreeNode> Nodes(Patch patch)
        {
            string Called(uint id) =>
                patch.Modules.FirstOrDefault(module => module.Id == id) is { } module
                    ? $"{module.Name} {module.Id}"
                    : $"module {id}";
            var modules = patch.Modules.Select(module => new TreeNode(
                $"{module.Name} {module.Id}",
                [
                    .. module.Inputs.Select(input => new TreeNode(
                        $"input {input.Name}, rests at {input.Rest}")),
                    .. module.Outputs.Select(output => new TreeNode(
                        $"output {output.Name}, {output.Lowest} to {output.Highest}")),
                ]));
            var connections = new TreeNode(
                "connections",
                [
                    .. patch.Connections.Select(connection => new TreeNode(
                        $"{Called(connection.From.Module)} output {connection.From.Port} to "
                        + $"{Called(connection.To.Module)} input {connection.To.Port}, "
                        + (connection.Combines == Combines.Adds ? "adds" : "multiplies")
                        + (connection.Delayed ? ", delayed" : ""))),
                ]);
            return [.. modules, connections];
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
