using Lightspeed.Core;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>Flows (CalmSynth's docs/engine/flows.md, docs/controller/tree.md,
/// section 12): a flow is shown as its controls, by their labels, under
/// their categories; opened, it is a tree of its own beside its instance's,
/// whose roots are what it holds.</summary>
internal sealed partial class PatchView
{
    /// <summary>The flow this view shows the inside of, or null for the
    /// instance's own tree.</summary>
    public uint? InFlow { get; init; }

    /// <summary>Called when the flow this view shows is gone from the
    /// patch, for the program to take its tree away.</summary>
    public Action? FlowGone { get; set; }

    /// <summary>Asks the program to open a flow as a tree of its own.</summary>
    public Action<uint>? OpenFlow { get; set; }

    /// <summary>Asks the program to close this view, a flow opened, and go
    /// back to its instance's tree.</summary>
    public Action? CloseFlow { get; set; }

    /// <summary>Where this view's requests are numbered from, so that the
    /// replies to an instance's views can be told apart.</summary>
    public ulong RequestBase
    {
        get => _requestBase;
        init => _requests = _requestBase = value;
    }

    private readonly ulong _requestBase;

    /// <summary>What each line an exposed control shows says on Alt+Space, by
    /// its key, where the control's maker described it.</summary>
    private readonly Dictionary<string, string> _exposedDescriptions = [];

    /// <summary>The tree over this view, while it has one.</summary>
    public PatchTree? Tree => _tree;

    /// <summary>The root the cursor lands on first: the note, below the
    /// velocity add, in an instance's tree; the first module in a flow's.</summary>
    private int FirstLanding => InFlow is null ? 1 : 0;

    public const string FlowExtension = ".calmflow";

    /// <summary>The links as the roots of this view are ordered by: a
    /// module within a flow shown here stands for that flow.</summary>
    private List<PatchLink> ShownLinks(List<PatchLink> links, Dictionary<uint, Module> modules) =>
        [.. links.Select(link => link with
        {
            From = link.From with { Module = ShownAs(link.From.Module, modules) },
            To = link.To with { Module = ShownAs(link.To.Module, modules) },
        })];

    /// <summary>The root of this view a module is shown in: itself, or the
    /// flow shown here that holds it.</summary>
    private uint ShownAs(uint id, Dictionary<uint, Module> modules)
    {
        var at = id;
        for (var steps = 0; steps < modules.Count && modules.TryGetValue(at, out var module); steps++)
        {
            if (module.Flow == InFlow)
                return at;
            if (module.Flow is not { } around)
                return id;
            at = around;
        }
        return id;
    }

    /// <summary>A flow's lines: each of its controls, by its label and
    /// value, under its categories, categories within categories; then the
    /// flow's own settings. A control's line is its port outside, keyed as
    /// that port, so that every gesture on a port works on it.</summary>
    private void FlowLines(
        PatchNode root, Module flow, Patch patch,
        Func<string, Part, uint, string, PatchNode> node,
        Func<string, Module, uint, bool, Side, List<PatchNode>> connections,
        Func<Module, PatchNode> moduleNode)
    {
        var branches = new Dictionary<string, PatchNode>();
        List<PatchNode> Under(IReadOnlyList<string>? path)
        {
            var children = root.Children;
            var key = "";
            foreach (var category in path ?? [])
            {
                key += "/" + category;
                if (!branches.TryGetValue(key, out var branch))
                {
                    branch = node($"m{flow.Id}g{key}", Part.Category, flow.Id, category);
                    branches[key] = branch;
                    children.Add(branch);
                }
                children = branch.Children;
            }
            return children;
        }
        var controls = patch.Modules.Where(m => m.Flow == flow.Id && m.Face is not null).ToList();
        // What each choice of the flow rests on, by its label: what shows and hides the rest.
        var resting = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var choice in controls.Where(c => c.Face!.Kind == FaceKind.Choice && c.Inputs.Count > 0))
            if (choice.Face!.Options is { Count: > 0 } options)
                resting[choice.Face.Label] = options[Math.Clamp((int)Math.Round(choice.Inputs[0].Rest) - 1, 0, options.Count - 1)];
        bool Shown(Face face) =>
            string.IsNullOrWhiteSpace(face.ShownBy) || !resting.TryGetValue(face.ShownBy.Trim(), out var on)
            || (face.ShownOn ?? []).Contains(on, StringComparer.OrdinalIgnoreCase);
        static string PathOf(IReadOnlyList<string>? path) => string.Join("/", path ?? []);
        // A section names a category: its description is said on the category, and while its
        // condition does not hold, everything in the category is hidden.
        var sections = controls.Where(c => c.Face!.Kind == FaceKind.Section).Select(c => c.Face!).ToList();
        var hidden = sections.Where(s => !Shown(s)).Select(s => PathOf(s.Category)).Where(p => p.Length > 0).ToList();
        bool InHidden(IReadOnlyList<string>? path) =>
            PathOf(path) is var at && hidden.Any(h => at == h || at.StartsWith(h + "/", StringComparison.OrdinalIgnoreCase));
        foreach (var control in controls)
        {
            var face = control.Face!;
            if (face.Kind == FaceKind.Section || !Shown(face) || InHidden(face.Category))
                continue;
            // Inside its category, a label that begins with the category's name is said without
            // it, as a port's is: "oscillator 1 range" under Oscillator 1 is "range".
            var label = face.Category is { Count: > 0 } path ? Within(path[^1], face.Label) : face.Label;
            PatchNode line;
            if (face.Kind == FaceKind.Wavetable)
            {
                var chosen = control.Settings.FirstOrDefault(s => s.Name == "chosen")?.Value as ChoiceValue;
                var option = chosen is not null && chosen.Chosen < chosen.Options.Count ? chosen.Options[(int)chosen.Chosen] : "";
                var choice = node($"m{control.Id}schosen", Part.Setting, control.Id, $"{label} {option}" + Pinned(control));
                choice.Setting = "chosen";
                Under(face.Category).Add(choice);
                continue;
            }
            if (face.Kind == FaceKind.Exposed)
            {
                if (Exposed(face, label, patch, moduleNode) is not { } shown)
                    continue;
                Under(face.Category).Add(shown);
                continue;
            }
            if (face.Kind == FaceKind.Out)
            {
                var key = $"m{control.Id}o0";
                line = node(key, Part.Output, control.Id, $"{label} out");
                line.Children.AddRange(connections(key, control, 0, true, Side.Both));
            }
            else
            {
                var key = $"m{control.Id}i0";
                var input = control.Inputs.Count > 0 ? control.Inputs[0] : null;
                var said = (face.Kind, input) switch
                {
                    (FaceKind.Number, { } number) => WithUnit(number.Rest, number.Unit),
                    (FaceKind.Choice, { } choice) when face.Options is { Count: > 0 } options =>
                        options[Math.Clamp((int)Math.Round(choice.Rest) - 1, 0, options.Count - 1)],
                    _ => null,
                };
                line = node(key, Part.Input, control.Id, (said is null ? $"{label} in" : $"{label} {said}") + Pinned(control));
                line.Said = said;
                line.Children.AddRange(connections(key, control, 0, false, Side.Both));
            }
            line.Port = 0;
            Under(face.Category).Add(line);
        }
        foreach (var section in sections.Where(s => s.Description.Length > 0))
            if (branches.TryGetValue("/" + PathOf(section.Category), out var branch))
                _exposedDescriptions[branch.Key] = section.Description;
    }

    /// <summary>A flow opened: its own settings, its description, version,
    /// and file, as lines after what it holds, to be changed there.</summary>
    private void FlowSettingLines(Patch patch, Func<string, Part, uint, string, PatchNode> node)
    {
        if (InFlow is not { } id || patch.Modules.FirstOrDefault(m => m.Id == id) is not { } flow)
            return;
        foreach (var setting in flow.Settings)
        {
            var line = node($"m{flow.Id}s{setting.Name}", Part.Setting, flow.Id, $"{setting.Name} {Spoken(setting.Value)}");
            line.Setting = setting.Name;
            _roots.Add(line);
        }
    }

    /// <summary>What Flow information says of a flow, a line to a fact: its
    /// name, description, version, file, voicing, oversampling, and how many
    /// controls it shows.</summary>
    internal static IReadOnlyList<string> FlowInformation(Module flow, Patch patch)
    {
        string Setting(string name) => flow.Settings.FirstOrDefault(s => s.Name == name)?.Value switch
        {
            TextValue { Text.Length: > 0 } text => text.Text,
            WholeValue whole => whole.Value.ToString(System.Globalization.CultureInfo.InvariantCulture),
            ChoiceValue choice when choice.Chosen < choice.Options.Count => choice.Options[(int)choice.Chosen],
            _ => "none",
        };
        var controls = patch.Modules.Count(m => m.Flow == flow.Id && m.Face is { Kind: not FaceKind.Section });
        return
        [
            flow.Name,
            $"description {Setting("description")}",
            $"version {Setting("version")}",
            $"file {Setting("file")}",
            $"voicing {Setting("voicing")}",
            $"oversampling {Setting("oversampling")}",
            controls == 1 ? "1 control" : $"{controls} controls",
        ];
    }

    /// <summary>Flow information: the flow under the cursor, or else the
    /// flow opened, in a list.</summary>
    private void ShowFlowInformation()
    {
        if (_patch is not { } patch)
            return;
        var flow = Cursor is { } node && ModuleOf(node) is { } module
            ? module.Kind == "flow" ? module
            : module.Flow is { } holder && holder != InFlow ? patch.Modules.FirstOrDefault(m => m.Id == holder) : null
            : null;
        flow ??= InFlow is { } opened ? patch.Modules.FirstOrDefault(m => m.Id == opened) : null;
        if (flow is not { Kind: "flow" })
        {
            app.Announce("Can only show a flow's information.");
            return;
        }
        var dialog = app.OpenDialog();
        var list = new ListBox(dialog, "Flow information", FlowInformation(flow, patch));
        list.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>What an exposed control shows, by its label: the whole module
    /// it names, its lines inside as the module's own; or the one input or
    /// setting of it, as that line is. Null where it names nothing there.</summary>
    private PatchNode? Exposed(Face face, string label, Patch patch, Func<Module, PatchNode> moduleNode)
    {
        if (face.Exposes is not { } id || patch.Modules.FirstOrDefault(m => m.Id == id) is not { } target)
            return null;
        var whole = moduleNode(target);
        if (string.IsNullOrEmpty(face.Part))
        {
            whole.Value = label;
            if (face.Description.Length > 0)
                _exposedDescriptions[whole.Key] = face.Description;
            return whole;
        }
        var input = target.Inputs.Select((each, port) => (each, port)).FirstOrDefault(p => p.each.Name == face.Part);
        var key = input.each is not null ? $"m{id}i{input.port}" : $"m{id}s{face.Part}";
        var line = Find(whole, key);
        if (line is null)
            return null;
        var said = line.Said ?? (line.Part == Part.Setting && target.Settings.FirstOrDefault(s => s.Name == face.Part) is { } setting
            ? Spoken(setting.Value)
            : null);
        line.Value = said is null ? $"{label} in" : $"{label} {said}";
        if (face.Description.Length > 0)
            _exposedDescriptions[line.Key] = face.Description;
        return line;
    }

    private static PatchNode? Find(PatchNode node, string key)
    {
        if (node.Key == key)
            return node;
        foreach (var child in node.Children)
            if (Find(child, key) is { } found)
                return found;
        return null;
    }

    /// <summary>The module whose wavetable a line's Alt+E edits: a flow's
    /// wavetable control's oscillator, for its line; otherwise the line's
    /// own module.</summary>
    private uint TableModule(PatchNode node) =>
        ModuleOf(node) is { Face: { Kind: FaceKind.Wavetable, Exposes: { } target } } ? target : node.Module;

    /// <summary>A flow's wavetable control chosen: custom leaves the
    /// oscillator's own table and asks for a file to load into it; anything
    /// else is sent as the choice, which puts that table in.</summary>
    private void ChooseTable(Module control, ChoiceValue choice)
    {
        var custom = choice.Options.Count - 1;
        AskChoice("", choice.Options, (int)choice.Chosen, picked =>
        {
            if (picked != custom)
            {
                SendAndGo(new SetSetting(control.Id, "chosen", new ChoiceChange((uint)picked)));
                return;
            }
            if (control.Face?.Exposes is not { } target)
                return;
            if (files is null)
            {
                app.Announce("Files cannot be browsed here.");
                return;
            }
            files.PushOpenFile(Folder(settings.WavetableFolder), path =>
            {
                if (path is null)
                    return;
                settings.WavetableFolder = Path.GetDirectoryName(path);
                AfterClosing(() =>
                {
                    Send(new SetSetting(control.Id, "chosen", new ChoiceChange((uint)custom)));
                    SendAndGo(new LoadWavetable(target, path));
                });
            });
        });
    }

    /// <summary>", pinned" for a control the player has pinned against
    /// Randomize.</summary>
    private static string Pinned(Module control) =>
        control.Settings.FirstOrDefault(s => s.Name == "pinned")?.Value is SwitchValue { On: true } ? ", pinned" : "";

    /// <summary>A label without the name of the category it is in, where it
    /// begins with it and has more, case aside.</summary>
    internal static string Within(string category, string label) =>
        label.Length > category.Length + 1 && label.StartsWith(category + " ", StringComparison.OrdinalIgnoreCase)
            ? label[(category.Length + 1)..]
            : label;

    /// <summary>The flow the cursor is on or in: a flow's line, or a line
    /// of one; null, said why, where it is on none.</summary>
    private Module? FlowAtCursor(string verb)
    {
        if (Cursor is not { } node || _patch is not { } patch)
            return null;
        var module = ModuleOf(node);
        if (module is { Kind: "flow" })
            return module;
        // A control's line belongs to the flow it is shown in.
        if (module?.Flow is { } flow && module.Flow != InFlow
            && patch.Modules.FirstOrDefault(m => m.Id == flow) is { Kind: "flow" } holder)
            return holder;
        app.Announce($"Can only {verb} a flow.");
        return null;
    }

    /// <summary>For the tests: what Randomize draws from, in place of the clock.</summary>
    internal static ulong? TestSeed;

    /// <summary>A pin sent, until the patch with it: the line it changes is
    /// not read again, "Pinned." saying it.</summary>
    private bool _pinning;

    private double RandomAmount => Math.Clamp(settings.RandomizeAmount ?? 0.3, 0, 1);

    /// <summary>Where the cursor's randomize acts (docs/engine/randomize.md):
    /// a flow and the path of a category of it, empty for the whole flow; a
    /// module, its category empty; or null for the whole patch. On a flow's
    /// line, the whole flow; on a category of one, that category; on a
    /// control's line, the category it is in; on a modulation's connection,
    /// the modulation; on any other module's line or a line within it, the
    /// module. Whole, the flow the cursor is in or has opened, and otherwise
    /// the patch.</summary>
    private (Module? Module, IReadOnlyList<string> Category) RandomTarget(bool whole)
    {
        if (_patch is not { } patch)
            return (null, []);
        Module? FlowOf(uint id) => patch.Modules.FirstOrDefault(m => m.Id == id && m.Kind == "flow");
        var node = Cursor;
        var module = node is null ? null : ModuleOf(node);
        if (module is { Kind: "flow" } && FlowOf(module.Id) is { } flow)
        {
            if (whole || node!.Part != Part.Category)
                return (flow, []);
            var key = $"m{flow.Id}g/";
            return (flow, node.Key.StartsWith(key, StringComparison.Ordinal) ? node.Key[key.Length..].Split('/') : []);
        }
        if (module?.Flow is { } holder && holder != InFlow && FlowOf(holder) is { } outer)
            return (outer, whole ? [] : module.Face?.Category ?? []);
        if (InFlow is { } inFlow && FlowOf(inFlow) is { } opened && (whole || module?.Face is not null))
            return (opened, whole ? [] : module!.Face!.Category ?? []);
        if (whole)
            return (null, []);
        if (node is { Part: Part.Connection, Link.Modulation: { } modulation })
            return (patch.Modules.FirstOrDefault(m => m.Id == modulation), []);
        return (module, []);
    }

    private void RandomizeHere(bool whole, bool full)
    {
        if (_patch is null)
            return;
        var (module, category) = RandomTarget(whole);
        var seed = TestSeed ?? (ulong)DateTime.UtcNow.Ticks;
        var amount = full ? 1 : (float)RandomAmount;
        var silent = settings.RandomizeMayBeSilent;
        if (module is null && (whole || Cursor is null))
        {
            if (Send(new RandomizePatch(amount, seed, silent)))
                _toSay = "Randomized patch.";
            return;
        }
        if (module is null || module.Core)
        {
            app.Announce("Nothing here to randomize.");
            return;
        }
        if (Send(new Randomize(module.Id, category.Count == 0 ? null : category, amount, seed, silent)))
            _toSay = category.Count == 0 ? $"Randomized {module.Name}." : $"Randomized {category[^1]}.";
    }

    /// <summary>What the line under the cursor pins: a flow's control, by
    /// its own setting; an input or a setting Randomize rolls, by its name;
    /// a modulation, from its connection; or a module, from its own line.
    /// Null, said why, where it is none of those.</summary>
    private Command? PinHere(out bool pinned)
    {
        pinned = false;
        if (Cursor is not { } node || ModuleOf(node) is not { } module || _patch is not { } patch)
        {
            app.Announce("Nothing here to pin.");
            return null;
        }
        if (module.Face is { Kind: FaceKind.Number or FaceKind.Choice or FaceKind.Wavetable }
            && module.Settings.FirstOrDefault(s => s.Name == "pinned")?.Value is SwitchValue control)
        {
            pinned = control.On;
            return new SetSetting(module.Id, "pinned", new SwitchChange(!control.On));
        }
        switch (node.Part)
        {
            case Part.Input when node.Port < module.Inputs.Count && module.Inputs[(int)node.Port] is { Randomized: true } input:
                pinned = input.Pinned;
                return new SetPinned(module.Id, input.Name, !input.Pinned);
            case Part.Setting when module.Settings.FirstOrDefault(s => s.Name == node.Setting) is { Randomized: true } setting:
                pinned = setting.Pinned;
                return new SetPinned(module.Id, setting.Name, !setting.Pinned);
            case Part.Connection when node.Link?.Modulation is { } id && patch.Modules.FirstOrDefault(m => m.Id == id) is { } modulation:
                pinned = modulation.Pinned;
                return new SetPinned(modulation.Id, null, !modulation.Pinned);
            case Part.Module when module is { Core: false } && module.Kind != "flow":
                pinned = module.Pinned;
                return new SetPinned(module.Id, null, !module.Pinned);
        }
        app.Announce("Randomize leaves this as it is.");
        return null;
    }

    private void AddFlowCommands(CommandSet commands)
    {
        foreach (var (name, combo, whole, full) in new[]
                 {
                     ("Randomize", KeyCombo.WithAlt(Key.Char('r')), false, false),
                     ("Randomize fully", KeyCombo.AltShift(Key.Char('r')), false, true),
                     ("Randomize whole", new KeyCombo(Key.Char('r'), true, true, false), true, false),
                     ("Randomize whole fully", new KeyCombo(Key.Char('r'), true, true, true), true, true),
                 })
            commands.Add(new Lightspeed.Core.Command
            {
                Name = name,
                Category = "Randomize",
                Binding = combo,
                Execute = () => RandomizeHere(whole, full),
            });
        foreach (var (name, full) in new[] { ("Randomize patch", false), ("Randomize patch fully", true) })
            commands.Add(new Lightspeed.Core.Command
            {
                Name = name,
                Category = "Randomize",
                Execute = () =>
                {
                    var amount = full ? 1 : (float)RandomAmount;
                    if (Send(new RandomizePatch(amount, TestSeed ?? (ulong)DateTime.UtcNow.Ticks, settings.RandomizeMayBeSilent)))
                        _toSay = "Randomized patch.";
                },
            });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Undo randomize",
            Category = "Randomize",
            Execute = () =>
            {
                if (Send(new UndoRandomize()))
                    _toSay = "Randomize undone.";
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Set randomize amount",
            Category = "Randomize",
            Execute = () => AskNumber(RandomAmount, value =>
            {
                if (value < 0 || value > 1)
                {
                    app.Announce("From 0 to 1.");
                    return false;
                }
                settings.RandomizeAmount = value;
                return true;
            }),
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Allow silent randomize",
            Category = "Randomize",
            Execute = () =>
            {
                settings.RandomizeMayBeSilent = !settings.RandomizeMayBeSilent;
                app.Announce(settings.RandomizeMayBeSilent ? "Silent rolls allowed." : "Silent rolls refused.");
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Pin",
            Category = "Randomize",
            Binding = KeyCombo.WithAlt(Key.Char('p')),
            Execute = () =>
            {
                if (PinHere(out var pinned) is { } pin && Send(pin))
                {
                    _toSay = pinned ? "Unpinned." : "Pinned.";
                    _pinning = true;
                }
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Open flow",
            Category = "Flows",
            Execute = () =>
            {
                // The tree it was opened from is not read again on the way to the flow's.
                if (FlowAtCursor("open") is { } flow && OpenFlow is { } open)
                {
                    app.Quiet();
                    open(flow.Id);
                }
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Flow information",
            Category = "Flows",
            Execute = ShowFlowInformation,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Close flow",
            Category = "Flows",
            Execute = () =>
            {
                if (InFlow is null || CloseFlow is not { } close)
                {
                    app.Announce("Only a flow opened can be closed.");
                    return;
                }
                app.Quiet();
                close();
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Make flow",
            Category = "Flows",
            Execute = MakeFlowOf,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Dissolve flow",
            Category = "Flows",
            Execute = () =>
            {
                if (FlowAtCursor("dissolve") is { } flow)
                    SendAndGo(new DissolveFlow(flow.Id));
            },
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Save flow",
            Category = "Flows",
            Execute = SaveFlowFile,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Update flow",
            Category = "Flows",
            Execute = () =>
            {
                if (FlowAtCursor("update") is { } flow)
                    SendAndGo(new UpdateFlow(flow.Id));
            },
        });
    }

    /// <summary>The modules of this view to choose from, as an insert from
    /// a patch chooses; those chosen are made a flow, and the cursor goes
    /// to it.</summary>
    private void MakeFlowOf()
    {
        if (_patch is not { } patch)
            return;
        var shown = patch with { Modules = [.. patch.Modules.Where(m => m.Flow == InFlow)] };
        ChooseModules(shown, "this patch", names =>
        {
            var ids = names
                .Select(name => patch.Modules.FirstOrDefault(m => m.Name == name && m.Flow == InFlow)?.Id)
                .OfType<uint>()
                .ToList();
            SendAndGo(new MakeFlow(ids));
        }, Cursor is { } node && ModuleOf(node) is { Core: false, Modulation: false } under ? [under.Name] : []);
    }

    private string FlowFolder => Folder(settings.FlowFolder ?? settings.PatchFolder);

    /// <summary>For the tests, which have no file browser: the flow file
    /// that Save flow and Insert flow take, without asking.</summary>
    internal static string? TestFlowPath;

    private void PickFlowFile(bool saving, string suggested, Action<string> then)
    {
        if (TestFlowPath is { } path)
        {
            then(path);
            return;
        }
        if (files is null)
        {
            app.Announce("Files cannot be browsed here.");
            return;
        }
        void Picked(string? picked)
        {
            if (picked is null)
                return;
            if (saving && !picked.EndsWith(FlowExtension, StringComparison.OrdinalIgnoreCase))
                picked += FlowExtension;
            settings.FlowFolder = Path.GetDirectoryName(picked);
            then(picked);
        }
        if (saving)
            files.PushSaveFile(FlowFolder, suggested + FlowExtension, Picked);
        else
            files.PushOpenFile(FlowFolder, Picked);
    }

    private void SaveFlowFile()
    {
        if (FlowAtCursor("save") is not { } flow)
            return;
        PickFlowFile(saving: true, flow.Name, path =>
        {
            _saving = Send(new SaveFlow(flow.Id, path)) ? _requests : null;
            if (_saving is { } request)
                _flowFile = (request, path);
        });
    }

    /// <summary>A flow saved or inserted, until its reply: the request and
    /// the file, kept among the recent flows where it succeeds, and
    /// forgotten where an insert finds it gone.</summary>
    private (ulong Request, string Path)? _flowFile;

    /// <summary>The flow a file holds now, joined where the place says, its
    /// sound through its sound in and out controls: free, into this view's
    /// flow or the patch; elsewhere, into the flow its place is in.</summary>
    private void SendInsertFlow(string path, Place? place = null)
    {
        var free = place is null or Free;
        SendFlow(new InsertFlow(path, free ? InFlow : null, free ? null : place), path);
    }

    /// <summary>A flow's insert or replace sent, its file kept among the
    /// recent once it is done.</summary>
    private void SendFlow(InsertFlow command, string path)
    {
        if (SendAndGo(command))
            _flowFile = (_requests, path);
    }

    /// <summary>The recent flows kept by a reply: one saved or inserted put
    /// first, and one whose file has gone forgotten, which is said.</summary>
    private bool FlowReplied(Reply reply)
    {
        if (_flowFile is not var (request, path) || reply.Id != request)
            return false;
        _flowFile = null;
        if (reply.Error is null)
        {
            RecentFlows.Record(path);
            return false;
        }
        if (File.Exists(path))
            return false;
        RecentFlows.Forget(path);
        return true;
    }

}
