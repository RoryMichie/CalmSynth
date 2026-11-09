using Lightspeed.Core;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>A branch of the list of kinds that stands for a tag
/// (docs/controller/dialogs.md, section 1): the kinds it holds, which are
/// those of the branch above it with the tag, the tags chosen on the way
/// to it, never offered again inside it, and what it means.</summary>
internal sealed record KindBranch(
    string Name, IReadOnlyList<Kind> Matching, IReadOnlyList<string> Chosen, string Description);

/// <summary>The list of kinds by tag (Rory, 9 November 2026): a tree that
/// looks like categories but is made as it is walked. At the top, every
/// tag of what a kind does, "all modules", and the player's favourites and
/// recently used; inside a tag, the kinds that have every tag chosen on the
/// way there, alphabetical, and after them each other tag some but not all
/// of them have, alphabetical, its line saying how many it would leave,
/// "Surge XT (17)". A tag is a leaf until it is entered, so that its count
/// is said once and typeahead finds nothing outside the tags chosen.</summary>
internal sealed class KindBrowser
{
    public const string All = "all modules";
    public const string Favourites = "favourites";
    public const string Recent = "recently used";

    private readonly IReadOnlyList<Kind> _kinds;
    private readonly Dictionary<string, Tag> _tags;
    private KindListsDocument _lists;

    public KindBrowser(IReadOnlyList<Kind> kinds, IReadOnlyList<Tag>? tags, KindListsDocument lists)
    {
        _kinds = kinds;
        // A plugin that sent no tags still has each kind's first be what it does.
        _tags = tags?.ToDictionary(tag => tag.Name)
            ?? kinds.SelectMany(kind => kind.Tags.Take(1)).Distinct()
                .ToDictionary(name => name, name => new Tag(name, "", true));
        _lists = lists;
    }

    /// <summary>The player's lists changed: a favourite added or taken out.</summary>
    public void Reload(KindListsDocument lists) => _lists = lists;

    /// <summary>The top of the list: recently used and favourites where
    /// there are any, then "all modules" (Rory, 9 November 2026: "recently
    /// used and favourites should come before all modules, in that order"),
    /// then the tags, alphabetical.</summary>
    public List<KindNode> Roots()
    {
        var roots = new List<KindNode>();
        if (RecentOf(_kinds) is { Count: > 0 } recent)
            roots.Add(Node(Recent, recent, [Recent], "The modules you inserted most recently, newest first."));
        if (FavouritesOf(_kinds) is { Count: > 0 } favourites)
            roots.Add(Node(Favourites, favourites, [Favourites], "The modules you made favourites, with Ctrl+D."));
        roots.Add(Node(All, _kinds, [], "Every module."));
        var tags = new List<KindNode>();
        foreach (var tag in _tags.Values.Where(tag => tag.Top))
            if (_kinds.Where(kind => kind.Tags.Contains(tag.Name)).ToList() is { Count: > 0 } matching)
                tags.Add(Node(tag.Name, matching, [tag.Name], tag.Description));
        tags.Sort((a, b) => string.Compare(a.Branch!.Name, b.Branch!.Name, StringComparison.OrdinalIgnoreCase));
        roots.AddRange(tags);
        return roots;
    }

    /// <summary>A branch for a tag, its line its name and how many kinds
    /// it holds, made empty.</summary>
    public static KindNode Node(string name, IReadOnlyList<Kind> matching, IReadOnlyList<string> chosen, string description) =>
        new($"{name} ({matching.Count})", null, []) { Branch = new KindBranch(name, matching, chosen, description) };

    /// <summary>Makes a branch's lines: its kinds, then the tags that would
    /// narrow them.</summary>
    public void Fill(KindNode node)
    {
        var branch = node.Branch!;
        node.Children.Clear();
        node.Children.AddRange(branch.Matching.Select(kind => new KindNode(kind.Title, kind, [])));
        var narrowing = new List<KindNode>();
        foreach (var name in branch.Matching.SelectMany(kind => kind.Tags).Distinct())
        {
            if (branch.Chosen.Contains(name))
                continue;
            var matching = branch.Matching.Where(kind => kind.Tags.Contains(name)).ToList();
            if (matching.Count < branch.Matching.Count)
                narrowing.Add(Node(name, matching, [.. branch.Chosen, name], DescriptionOf(name)));
        }
        if (!branch.Chosen.Contains(Favourites) && FavouritesOf(branch.Matching) is { Count: > 0 } favourites
            && favourites.Count < branch.Matching.Count)
            narrowing.Add(Node(Favourites, favourites, [.. branch.Chosen, Favourites], "Your favourites among these."));
        if (!branch.Chosen.Contains(Recent) && RecentOf(branch.Matching) is { Count: > 0 } recent
            && recent.Count < branch.Matching.Count)
            narrowing.Add(Node(Recent, recent, [.. branch.Chosen, Recent], "Those of these you inserted most recently."));
        narrowing.Sort((a, b) => string.Compare(a.Branch!.Name, b.Branch!.Name, StringComparison.OrdinalIgnoreCase));
        node.Children.AddRange(narrowing);
    }

    /// <summary>A search of a branch's kinds, or every kind at the top, as a
    /// branch of its own, "search: shimmer (3)": the kinds with every word
    /// typed somewhere in their title, their description, or their tags,
    /// letter case aside; null where none has.</summary>
    public KindNode? Search(KindBranch? within, string text)
    {
        var words = text.Split(' ', StringSplitOptions.RemoveEmptyEntries);
        var kinds = within?.Matching ?? _kinds;
        var found = kinds.Where(kind => words.All(word =>
            kind.Title.Contains(word, StringComparison.OrdinalIgnoreCase)
            || kind.Description.Contains(word, StringComparison.OrdinalIgnoreCase)
            || kind.Tags.Any(tag => tag.Contains(word, StringComparison.OrdinalIgnoreCase)))).ToList();
        if (found.Count == 0)
            return null;
        var name = $"search: {text}";
        return Node(name, found, [.. within?.Chosen ?? [], name], $"The modules found by searching for {text}.");
    }

    /// <summary>What the box beside the list says of a line: a kind's
    /// description, then its details, a fact to a line; a tag's meaning and
    /// how many kinds it holds.</summary>
    public static string About(KindNode? node) => node switch
    {
        { Kind: { } kind } => string.Join("\n", (string[])[kind.Description, "", .. kind.Details ?? []]).Trim(),
        { Branch: { } branch } => $"{branch.Description}\nModules: {branch.Matching.Count}".Trim(),
        _ => "",
    };

    private string DescriptionOf(string tag) =>
        _tags.TryGetValue(tag, out var known) && known.Description.Length > 0 ? known.Description : tag;

    private List<Kind> FavouritesOf(IEnumerable<Kind> kinds) =>
        kinds.Where(kind => _lists.Favourites.Contains(kind.Key)).ToList();

    /// <summary>Those of the kinds inserted recently, newest first.</summary>
    private List<Kind> RecentOf(IEnumerable<Kind> kinds)
    {
        var among = kinds.ToDictionary(kind => kind.Key);
        return _lists.Recent.Where(among.ContainsKey).Select(key => among[key]).ToList();
    }
}

/// <summary>The tree of <see cref="KindBrowser"/>: Right on a tag makes its
/// lines and enters it, and on a kind goes to the first tag after the kinds
/// beside it (Rory, 9 November 2026), so that tags far down a long list are
/// a key away; Left out of a tag forgets its lines, as does every move away
/// from it, so that only the way to the cursor is ever made. It carries
/// the dialog's commands, so the palette finds them and they can be
/// rebound.</summary>
internal sealed class KindTreeView : TreeView<KindNode>, ICommandOwner
{
    private readonly KindBrowser _browser;

    public CommandSet Commands { get; }

    /// <summary>The cursor moved, by the player or by entering a tag.</summary>
    public event Action? Moved;

    public KindTreeView(IWidgetContainer parent, string name, List<KindNode> roots, KindBrowser browser,
        CommandBindings? bindings)
        : base(parent, name, roots, activateItems: true, showsExpansion: false)
    {
        _browser = browser;
        Commands = new CommandSet(bindings, "CalmSynth modules");
        TypeaheadScope = Scope;
    }

    /// <summary>Makes a tag's lines, and goes to the first.</summary>
    public void Enter(KindNode node)
    {
        _browser.Fill(node);
        node.Expanded = true;
        Refresh();
        SelectNode(node.Children[0]);
        Prune();
        Moved?.Invoke();
    }

    /// <summary>Forgets the lines of every tag that is not on the way to
    /// the cursor.</summary>
    public void Prune()
    {
        var keep = new HashSet<KindNode>(ReferenceEqualityComparer.Instance);
        for (var node = SelectedNode?.Parent; node is not null; node = node.Parent)
            keep.Add(node);
        var pruned = false;
        void Walk(IEnumerable<KindNode> nodes)
        {
            foreach (var node in nodes)
            {
                if (node.Branch is null || node.Children.Count == 0)
                    continue;
                if (keep.Contains(node))
                {
                    Walk(node.Children);
                    continue;
                }
                node.Children.Clear();
                node.Expanded = false;
                pruned = true;
            }
        }
        Walk(Roots);
        if (pruned)
            Refresh();
    }

    /// <summary>Typeahead searches inward, then outward (Rory, 9 November
    /// 2026: "anything in this branch? No, ok, anything in the subbranches?
    /// First subbranch no..."): the lines beside the cursor, from it on;
    /// then, breadth first, what is inside each of their tags in turn,
    /// level by level; then the same from the level of each branch the
    /// cursor is in, out to the top. A line is offered once, where it is
    /// first reached, a kind by its title and a tag by its name, so at the
    /// top a kind is found in "recently used" before "favourites" before
    /// "all modules". The tags reached are made for the search, and
    /// forgotten again by the pruning after the landing.</summary>
    private IReadOnlyList<KindNode> Scope(KindNode cursor)
    {
        var result = new List<KindNode>();
        var seen = new HashSet<string>();
        var filled = false;
        static string KeyOf(KindNode node) => node.Branch is { } branch ? "tag:" + branch.Name : "line:" + node.Value;

        // The level's own lines from the one walked from on, as a list's
        // typeahead goes; then what is inside them, from the first down.
        void Breadth(IReadOnlyList<KindNode> level, int start)
        {
            var offered = new HashSet<KindNode>(ReferenceEqualityComparer.Instance);
            for (var i = 0; i < level.Count; i++)
                if (level[(start + i) % level.Count] is var node && seen.Add(KeyOf(node)))
                {
                    result.Add(node);
                    offered.Add(node);
                }
            var queue = new Queue<KindNode>(level.Where(offered.Contains));
            while (queue.TryDequeue(out var node))
            {
                if (node.Branch is not null && node.Children.Count == 0)
                {
                    _browser.Fill(node);
                    filled = true;
                }
                foreach (var child in node.Children)
                    if (seen.Add(KeyOf(child)))
                    {
                        result.Add(child);
                        queue.Enqueue(child);
                    }
            }
        }

        // The cursor's own line is known, and its branches are those walked out of.
        for (var node = cursor.Parent; node is not null; node = node.Parent)
            seen.Add(KeyOf(node));
        var siblings = cursor.Parent?.Children ?? Roots;
        Breadth(siblings, Math.Max(0, IndexIn(siblings, cursor)));
        for (var node = cursor.Parent; node is not null; node = node.Parent)
        {
            var level = node.Parent?.Children ?? Roots;
            Breadth(level, Math.Max(0, IndexIn(level, node)));
        }
        if (filled)
            Refresh();
        return result;
    }

    private static int IndexIn(IReadOnlyList<KindNode> nodes, KindNode node)
    {
        for (var i = 0; i < nodes.Count; i++)
            if (ReferenceEquals(nodes[i], node))
                return i;
        return -1;
    }

    protected override bool OnInput(in InputEvent input)
    {
        if (Commands.TryHandle(input))
            return true;
        if (input.Kind == InputKind.MoveRight && SelectedNode is { } node)
        {
            if (node.Branch is not null)
            {
                Enter(node);
                return true;
            }
            if (node.Kind is not null && node.Parent is { } parent
                && parent.Children.FirstOrDefault(other => other.Branch is not null) is { } tag)
            {
                SelectNode(tag);
                Moved?.Invoke();
                return true;
            }
        }
        var handled = base.OnInput(input);
        if (input.Kind is InputKind.MoveLeft or InputKind.MoveUp or InputKind.MoveDown
            or InputKind.MoveToDocStart or InputKind.MoveToLineStart or InputKind.MoveToDocEnd or InputKind.MoveToLineEnd
            or InputKind.TypeChar)
            Prune();
        if (handled)
            Moved?.Invoke();
        return handled;
    }

    public override bool ReservesKey(KeyCombo combo) =>
        Commands.Reserves(combo) || base.ReservesKey(combo);
}
