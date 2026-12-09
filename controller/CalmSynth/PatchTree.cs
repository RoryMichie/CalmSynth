using Lightspeed.Core;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>What a node of the patch tree stands for.</summary>
internal enum Part
{
    Module,
    Output,
    Input,
    Setting,
    /// <summary>The chain an autostack's stack is played as, as the plugin
    /// words it: to be read, not changed.</summary>
    Chain,
    /// <summary>A category of a module's ports and settings, named by the
    /// module, "operator 3", with them inside it.</summary>
    Category,
    /// <summary>A parameter that has a bass end and a treble end, the two
    /// inputs "bass hardness" and "treble hardness" as one line, "hardness",
    /// saying what it comes to at middle C, with the two ends inside it.</summary>
    Pair,
    /// <summary>Whether the module plays for each voice, for all at
    /// once, or as its inputs do; for a module whose nature does not
    /// settle it.</summary>
    Voicing,
    /// <summary>A metamodule's meta output, with the modules it governs
    /// inside; and a governed module's meta input, with the metamodules
    /// that govern it.</summary>
    MetaOut,
    MetaIn,
    Connection,
    /// <summary>One side of an input with two channels, inside the
    /// input: what is connected to it moves that side alone.</summary>
    Side,
    /// <summary>What the instance adds to the velocity of every note its
    /// host plays, first of the roots: from -127 to 127.</summary>
    VelocityAdd,
    /// <summary>Where the host has a macro module's macro, as the module
    /// gives it out: from 0 to 1, or -1 to 1 where its range says.</summary>
    MacroValue,
    /// <summary>Last of the roots while only the sound is shown: the
    /// modules no connection leads to from the roots, inside it.</summary>
    Lonely,
}

/// <summary>A node of the patch tree. Nodes are kept from one patch to
/// the next by their key, so that a patch arriving changes what they
/// say and not which node the cursor is on: the reader then hears what
/// changed, not the whole node again.</summary>
internal sealed class PatchNode(string key) : TreeNode<PatchNode>("")
{
    public string Key { get; } = key;
    public Part Part { get; set; }

    /// <summary>The module the node belongs to; for a connection, the
    /// module of the port it is listed under.</summary>
    public uint Module { get; set; }

    /// <summary>The port's number among its module's outputs or inputs;
    /// for a connection, that of the port it is listed under.</summary>
    public uint Port { get; set; }

    /// <summary>Which side of its input a side's node is.</summary>
    public Side Side { get; set; }

    public string? Setting { get; set; }

    /// <summary>A connection's link.</summary>
    public PatchLink? Link { get; set; }

    /// <summary>A connection's other end: the key of the port it leads to.</summary>
    public string? Far { get; set; }

    /// <summary>While only the sound is shown, the module a connection
    /// leads to where that module is not a root: it is inside the
    /// connection it was last come to by.</summary>
    public uint? Leads { get; set; }

    /// <summary>Its value alone, "7 semitones", for what can be nudged:
    /// a nudge is heard as this and not the whole line.</summary>
    public string? Said { get; set; }
}

/// <summary>A node of the tree of kinds an insert or a replace asks
/// for: a category, whose kind is null, or a kind of module.</summary>
/// <summary>A line of a patch read from a file, for choosing modules of
/// it to insert: a module, which may be checked, or a line inside it
/// saying what it is joined to.</summary>
internal sealed class ChoiceNode : TreeNode<ChoiceNode>
{
    public ChoiceNode(string text, Module? module) : base(text)
    {
        Module = module;
        Checkable = module is not null;
    }

    public Module? Module { get; }
}

/// <summary>The modules of a patch to choose from. Shift+Space checks a
/// chain itself, and the space it types is then not a toggle as well.</summary>
internal sealed class ChoiceTree(IWidgetContainer parent, string name, IReadOnlyList<ChoiceNode> roots)
    : TreeView<ChoiceNode>(parent, name, roots, activateItems: true, multiSelect: true)
{
    public bool SpaceTaken { get; set; }

    protected override bool OnInput(in InputEvent input)
    {
        if (SpaceTaken && input.IsChar(' '))
        {
            SpaceTaken = false;
            return true;
        }
        return base.OnInput(input);
    }
}

internal sealed class KindNode : TreeNode<KindNode>
{
    public KindNode(string text, Kind? kind, List<KindNode> children) : base(text)
    {
        Kind = kind;
        Children.AddRange(children);
    }

    public Kind? Kind { get; }

    /// <summary>A tag of the list of kinds, whose lines are made as it is
    /// entered (<see cref="KindBrowser"/>), in place of a kind.</summary>
    public KindBranch? Branch { get; init; }

    /// <summary>Modules once inserted from a patch, under "Recent from
    /// patches", in place of a kind.</summary>
    public RecentGraft? Recent { get; init; }

    /// <summary>A flow file once saved or inserted, under "My flows", in
    /// place of a kind.</summary>
    public string? FlowPath { get; init; }
}

/// <summary>A connection as the tree shows it: a plain connection, or a
/// modulation and the two connections through it, as one; and the side
/// of the input it arrives at.</summary>
internal sealed record PatchLink(
    uint Connection, End From, End To, Combines Combines, bool Delayed,
    uint? Modulation, float Minimum, float Maximum, Side Side = Side.Both);

/// <summary>The patch as a tree: modules, then their ports, outputs
/// first, and their settings, then each port's connections, and in a
/// parameter with two channels its left and right, each with its own.
/// Going into a connection goes to the port at its other end, and going
/// out of a port goes to its module, so the tree is walked as a staircase
/// through the patch. A physical Shift held from one node to another
/// connects, moves, or swaps them, as comma, period, and slash choose;
/// Delete deletes; Enter edits.</summary>
internal sealed class PatchTree : TreeView<PatchNode>, ICommandOwner
{
    private readonly PatchView _view;

    public CommandSet Commands { get; }

    /// <summary>Come into, the tree holds nothing of a Shift pressed
    /// before: not one pressed here on an earlier visit, nor the one of
    /// the Shift and Tab that came in.</summary>
    protected override void OnFocusGained()
    {
        base.OnFocusGained();
        _view.ForgetShift();
    }

    public PatchTree(IWidgetContainer parent, string name, PatchView view, CommandBindings? bindings)
        : base(parent, name, [], showsExpansion: false)
    {
        _view = view;
        Commands = new CommandSet(bindings, "CalmSynth patch");
        BindRoots(() => view.Roots);
        // A Shift press reaches the bindings with Shift among its
        // modifiers on some hosts and not on others.
        BindKey(KeyCombo.Plain(Key.Shift), KeyPhase.Press, () => view.StartConnection(SelectedNode));
        BindKey(KeyCombo.WithShift(Key.Shift), KeyPhase.Press, () => view.StartConnection(SelectedNode));
        BindKey(KeyCombo.Plain(Key.Shift), KeyPhase.Release, () => view.FinishConnection(SelectedNode));
        // What Shift does, on the keys beside it (Rory, 5 November 2026);
        // typed letters never needed punctuation.
        BindKey(KeyCombo.Plain(Key.Char(',')), KeyPhase.Press, () => view.SetDragMode(DragMode.Connect));
        BindKey(KeyCombo.Plain(Key.Char('.')), KeyPhase.Press, () => view.SetDragMode(DragMode.Move));
        BindKey(KeyCombo.Plain(Key.Char('/')), KeyPhase.Press, () => view.SetDragMode(DragMode.Swap));
    }

    protected override bool OnInput(in InputEvent input)
    {
        if (Commands.TryHandle(input))
            return true;
        // With Shift held for a connection, the arrows move: there is
        // nothing in the tree to select.
        var kind = input.Kind switch
        {
            InputKind.SelectLineUp => InputKind.MoveUp,
            InputKind.SelectLineDown => InputKind.MoveDown,
            InputKind.SelectLeft => InputKind.MoveLeft,
            InputKind.SelectRight => InputKind.MoveRight,
            InputKind.SelectToLineStart or InputKind.SelectToDocStart => InputKind.MoveToLineStart,
            InputKind.SelectToLineEnd or InputKind.SelectToDocEnd => InputKind.MoveToLineEnd,
            var same => same,
        };
        if (SelectedNode is { } node)
        {
            switch (kind)
            {
                case InputKind.MoveRight when node.Part == Part.Connection:
                    _view.Follow(node);
                    return true;
                // Out of a branch at once, and not first shutting it: a module
                // inside a connection, while only the sound is shown, goes out
                // to that connection, and the connection to its port.
                case InputKind.MoveLeft when node.Parent is { } parent
                                             && (node.Part != Part.Connection || node.Children.Count > 0):
                    SelectNode(parent);
                    return true;
                case InputKind.Activate:
                    _view.Edit(node);
                    return true;
                case InputKind.DeleteForward:
                    _view.Delete(node);
                    return true;
            }
        }
        return kind == input.Kind ? base.OnInput(input) : base.OnInput(InputEvent.Simple(kind));
    }

    public override bool ReservesKey(KeyCombo combo) =>
        Commands.Reserves(combo) || base.ReservesKey(combo);
}
