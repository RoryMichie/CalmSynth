using Lightspeed.CalmSynth;
using Srui;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>Flows in the tree (CalmSynth's docs/controller/tree.md, section
/// 12): a flow is a root showing its controls by their labels under their
/// categories, and what it holds is not; a choice is chosen by its options;
/// a control says its description; a connection to a control from outside
/// names the flow and the label; a flow opens as a tree of its own, whose
/// inserts go into it; and the flow commands are sent.</summary>
public sealed partial class PatchTreeTests
{
    /// <summary>Mini, a flow, holding a number control, "cutoff", under
    /// Filter, resting at 5; a choice control, "shape", on saw; and an
    /// oscillator, osc 2.</summary>
    private static Module[] Mini() =>
    [
        new Module(20, "Mini", "flows/flow", "A flow.", false, false, Voicing.Global, true, [], [],
            [new Setting("description", new TextValue("A small synthesizer."), "What the flow is."),
                new Setting("voicing", new ChoiceValue(1, ["as its modules", "all voices"]), "Who plays it."),
                new Setting("oversampling", new ChoiceValue(2, ["as the flow around it", "off", "2x", "4x", "8x"]),
                    "How many times the host's rate.")]),
        new Module(21, "control1", "flows/control", "A control.", false, false, Voicing.Follow, false,
            [Parameter("value", 5)], [Out("value", audio: false)], [],
            Flow: 20, Face: new Face("filter cutoff", FaceKind.Number, "Cutoff. 5 is 3200 Hz.", ["Filter"])),
        new Module(22, "control2", "flows/control", "A control.", false, false, Voicing.Follow, false,
            [Parameter("choice", 2, nudge: 1)], [Out("choice", audio: false)], [],
            Flow: 20, Face: new Face("shape", FaceKind.Choice, "", null, ["triangle", "saw", "square"])),
        Osc(23, "osc 2") with { Flow = 20 },
    ];

    [Fact]
    public void AFlowIsARootOfItsControlsAndWhatItHoldsIsNot()
    {
        var (ui, link) = Start(Mini());
        using var _ui = ui;
        ui.Press("end");
        ui.Expect("Mini (2)");
        ui.Press("up");
        ui.Expect("output (1)");
        ui.Press("down");
        ui.Press("right");
        ui.Expect("Filter (1)");
        ui.Press("right");
        ui.Expect("cutoff 5");
        ui.Press("alt+space");
        ui.Expect("edit read only multi line Cutoff. 5 is 3200 Hz.");
        ui.Press("escape");
        ui.Press("left");
        ui.Press("down");
        ui.Expect("shape saw");
        ui.Press("enter");
        ui.Press("down");
        ui.Press("enter");
        Assert.Equal(new SetRest(22, 0, 3), link.Sent[^1]);
    }

    [Fact]
    public void AConnectionToAControlFromOutsideNamesTheFlowAndTheLabel()
    {
        var link = new FakeLink();
        var ui = new ShellTestUi(CalmSynthProgram.Create(() => link));
        using var _ui = ui;
        ui.Spawn(CalmSynthProgram.ProgramName);
        link.Heard.Enqueue(new LinkEvent.Arrived(1, new Hello(Framing.Version, "CalmSynth", "0.1.0", "a", "Bass", [])));
        var patch = ThePatch(Mini());
        patch = patch with { Connections = [.. patch.Connections, new Connection(30, new End(2, 0), new End(21, 0), false, Combines.Adds)] };
        link.Heard.Enqueue(new LinkEvent.Patched(1, new PatchMessage(0, patch)));
        ui.Wait(50);
        ui.Press("tab");
        ui.Press("right");
        ui.Press("right");
        ui.Expect("Mini filter cutoff");
    }

    [Fact]
    public void AFlowOpensAsATreeOfItsOwnWhoseInsertsGoIntoIt()
    {
        var (ui, link) = Start(Mini());
        using var _ui = ui;
        ui.Press("end");
        ui.Press("ctrl+shift+p");
        ui.Type("open flow");
        ui.Press("enter");
        ui.ExpectNoSpeech();
        ui.Wait(50);
        ui.Expect("Mini in Bass tree view control1 (3)");
        ui.Press("ctrl+shift+p");
        ui.Type("insert free");
        ui.Press("enter");
        ui.Press("enter");
        ui.Press("enter");
        Assert.Equal(new Insert(new Free(), "lfo", 20), link.Sent[^1]);
    }

    [Fact]
    public void TheFlowCommandsAreSentForTheFlowUnderTheCursor()
    {
        var (ui, link) = Start(Mini());
        using var _ui = ui;
        // Off a flow, each says why.
        ui.Press("ctrl+shift+p");
        ui.Type("update flow");
        ui.Press("enter");
        ui.Expect("Can only update a flow.", "Bass tree view osc 1 (5)");
        ui.Press("end");
        foreach (var (typed, sent) in new (string, Command)[]
                 {
                     ("update flow", new UpdateFlow(20)),
                     ("dissolve flow", new DissolveFlow(20)),
                 })
        {
            ui.Press("ctrl+shift+p");
            ui.Type(typed);
            ui.Press("enter");
            ui.Wait(50);
            Assert.Equal(sent, link.Sent[^1]);
        }
    }

    [Fact]
    public void MakeFlowChoosesFromTheModulesShownAndSendsThem()
    {
        var (ui, link) = Start(Mini());
        using var _ui = ui;
        // On osc 1, which is checked to begin with.
        ui.Press("ctrl+shift+p");
        ui.Type("make flow");
        ui.Press("enter");
        ui.Wait(50);
        ui.Press("enter");
        Assert.Equal(new MakeFlow([1]), link.Sent[^1]);
    }
}

public sealed partial class PatchTreeTests
{
    [Fact]
    public void AnExposedControlShowsThePartOrTheWholeModuleByItsLabel()
    {
        Module[] exposing =
        [
            .. Mini(),
            new Module(24, "control3", "flows/control", "A control.", false, false, Voicing.Follow, false, [], [], [],
                Flow: 20, Face: new Face("pitch", FaceKind.Exposed, "Osc 2's pitch, as it is.", null, null, 23, "pitch")),
            new Module(25, "control4", "flows/control", "A control.", false, false, Voicing.Follow, false, [], [], [],
                Flow: 20, Face: new Face("second oscillator", FaceKind.Exposed, "", null, null, 23)),
        ];
        var (ui, link) = Start(exposing);
        using var _ui = ui;
        ui.Press("end");
        ui.Expect("Mini (4)");
        ui.Press("right");
        ui.Press("down");
        ui.Press("down");
        ui.Expect("pitch 0 semitones");
        ui.Press("alt+space");
        ui.Expect("edit read only multi line Osc 2's pitch, as it is.");
        ui.Press("escape");
        ui.Press("down");
        ui.Expect("second oscillator (5)");
        ui.Press("up");
        ui.Press("enter");
        ui.Type("3");
        ui.Press("enter");
        Assert.Equal(new SetRest(23, 0, 3), link.Sent[^1]);
    }
}

public sealed partial class PatchTreeTests
{
    [Fact]
    public void TheFlowButtonBrowsesAndMyFlowsListsThoseInsertedForInsertAndReplace()
    {
        var path = Path.Combine(Path.GetTempPath(), $"calmsynth-mini-{Environment.ProcessId}.calmflow");
        PatchView.TestFlowPath = path;
        try
        {
            var (ui, link) = Start();
            using var _ui = ui;
            // The Flow button goes to the file.
            ui.Press("ctrl+f");
            ui.Press("tab");
            ui.Press("tab");
            ui.Expect("Flow button");
            ui.Press("enter");
            ui.Wait(50);
            Assert.Equal(new InsertFlow(path), link.Sent[^1]);
            link.Heard.Enqueue(new LinkEvent.Replied(1, new Reply(1, 1, null, 2)));
            link.Heard.Enqueue(new LinkEvent.Patched(1, new PatchMessage(1, ThePatch())));
            ui.Wait(50);
            Assert.Equal([path], RecentFlows.Load());

            // Then the tree lists it last, under My flows, by its file's name: beside a module,
            // it goes there.
            ui.Press("home");
            ui.Press("down");
            ui.Press("ctrl+e");
            ui.Press("end");
            ui.Expect("My flows (1)");
            ui.Press("right");
            ui.Expect($"calmsynth-mini-{Environment.ProcessId}");
            ui.Press("enter");
            Assert.Equal(new InsertFlow(path, null, new Beside(2)), link.Sent[^1]);
            link.Heard.Enqueue(new LinkEvent.Replied(1, new Reply(2, 2, null, 2)));
            link.Heard.Enqueue(new LinkEvent.Patched(1, new PatchMessage(2, ThePatch())));
            ui.Wait(50);

            // And in place of a module.
            ui.Press("ctrl+r");
            ui.Press("end");
            ui.Press("right");
            ui.Press("enter");
            Assert.Equal(new InsertFlow(path, Replace: 2), link.Sent[^1]);
        }
        finally
        {
            PatchView.TestFlowPath = null;
        }
    }

    [Fact]
    public void AFlowOpenedIsClosedAndAChoiceInsideItIsSaidAsItsOption()
    {
        var (ui, _) = Start(Mini());
        using var _ui = ui;
        ui.Press("end");
        ui.Press("ctrl+shift+p");
        ui.Type("open flow");
        ui.Press("enter");
        ui.Wait(50);
        ui.Expect("Mini in Bass tree view control1 (3)");
        ui.Press("down");
        ui.Press("right");
        ui.Press("down");
        ui.Expect("choice saw");
        ui.Press("ctrl+shift+p");
        ui.Type("close flow");
        ui.Press("enter");
        ui.ExpectNoSpeech();
        ui.Wait(50);
        ui.Expect("Bass tree view Mini (2)");
    }
}

public sealed partial class PatchTreeTests
{
    [Fact]
    public void AWavetableControlChoosesAmongItsTablesByName()
    {
        Module[] tables =
        [
            .. Mini(),
            new Module(26, "control5", "flows/control", "A control.", false, false, Voicing.Follow, false, [], [],
                [new Setting("chosen", new ChoiceValue(0, ["saw", "square", "custom"]))],
                Flow: 20, Face: new Face("wave", FaceKind.Wavetable, "", null, ["saw", "square", "custom"], 23)),
        ];
        var (ui, link) = Start(tables);
        using var _ui = ui;
        ui.Press("end");
        ui.Press("right");
        ui.Press("down");
        ui.Press("down");
        ui.Expect("wave saw");
        ui.Press("enter");
        ui.Press("down");
        ui.Press("enter");
        Assert.Equal(new SetSetting(26, "chosen", new ChoiceChange(1)), link.Sent[^1]);
    }
}

public sealed partial class PatchTreeTests
{
    [Fact]
    public void AControlOrASectionIsShownOnlyWhileItsChoiceIsOnAnOptionThatShowsIt()
    {
        Module[] shown =
        [
            .. Mini(),
            // Shown by the shape, on square alone: the shape rests on saw.
            new Module(27, "control6", "flows/control", "A control.", false, false, Voicing.Follow, false,
                [Parameter("value", 0.5f)], [Out("value", audio: false)], [],
                Flow: 20, Face: new Face("pulse width", FaceKind.Number, "", null, null, ShownBy: "shape", ShownOn: ["square"])),
            // The Filter category, hidden on triangle, and described.
            new Module(28, "control7", "flows/control", "A control.", false, false, Voicing.Follow, false, [], [], [],
                Flow: 20, Face: new Face("filter", FaceKind.Section, "The filter, a ladder.", ["Filter"], ShownBy: "shape", ShownOn: ["saw", "square"])),
        ];
        var (ui, link) = Start(shown);
        using var _ui = ui;
        ui.Press("end");
        ui.Expect("Mini (2)");
        ui.Press("right");
        ui.Expect("Filter (1)");
        ui.Press("alt+space");
        ui.Expect("edit read only multi line The filter, a ladder.");
        ui.Press("escape");
        // On square, the pulse width shows; on triangle, the filter goes.
        link.Heard.Enqueue(new LinkEvent.RestsMoved(1, [new RestMoved(22, 0, 3)]));
        ui.Wait(50);
        ui.Press("left");
        ui.Expect("Mini (3)");
        link.Heard.Enqueue(new LinkEvent.RestsMoved(1, [new RestMoved(22, 0, 1)]));
        ui.Wait(50);
        ui.Press("right");
        ui.Expect("shape triangle");
    }
}

public sealed partial class PatchTreeTests
{
    [Fact]
    public void RandomizeRollsTheFlowOrTheCategoryAndIsUndoneAndAControlIsPinned()
    {
        PatchView.TestSeed = 7;
        try
        {
            Module[] pinnable =
            [
                .. Mini()[..1],
                Mini()[1] with { Settings = [new Setting("pinned", new SwitchValue(false))] },
                .. Mini()[2..],
            ];
            var (ui, link) = Start(pinnable);
            using var _ui = ui;
            ui.Press("end");
            ui.Press("alt+shift+r");
            Assert.Equal(new Randomize(20, null, 1, 7), link.Sent[^1]);
            ui.Press("right");
            ui.Press("alt+r");
            Assert.Equal(new Randomize(20, ["Filter"], 0.3f, 7), link.Sent[^1]);
            ui.Press("ctrl+alt+r");
            Assert.Equal(new Randomize(20, null, 0.3f, 7), link.Sent[^1]);
            ui.Press("ctrl+shift+p");
            ui.Type("undo randomize");
            ui.Press("enter");
            ui.Wait(50);
            Assert.Equal(new UndoRandomize(), link.Sent[^1]);
            ui.Press("right");
            ui.Press("alt+p");
            Assert.Equal(new SetSetting(21, "pinned", new SwitchChange(true)), link.Sent[^1]);
            // Said as what it did, the line not read again with ", pinned" on it.
            var pinnedNow = pinnable.Select(m => m.Id == 21 ? m with { Settings = [new Setting("pinned", new SwitchValue(true))] } : m).ToArray();
            link.Heard.Enqueue(new LinkEvent.Replied(1, new Reply(5, 1, null, null)));
            link.Heard.Enqueue(new LinkEvent.Patched(1, new PatchMessage(1, ThePatch(pinnedNow))));
            ui.Wait(50);
            ui.Expect("Pinned.");
        }
        finally
        {
            PatchView.TestSeed = null;
        }
    }
}

public sealed partial class PatchTreeTests
{
    [Fact]
    public void FlowInformationSaysTheFlowUnderTheCursorOrTheFlowOpened()
    {
        var (ui, link) = Start(Mini());
        using var _ui = ui;
        // Off a flow, outside one, it says why.
        ui.Press("ctrl+shift+p");
        ui.Type("flow information");
        ui.Press("enter");
        ui.Expect("Can only show a flow's information.", "Bass tree view osc 1 (5)");
        ui.Press("end");
        ui.Press("ctrl+shift+p");
        ui.Type("flow information");
        ui.Press("enter");
        ui.Expect("Flow information list Mini");
        ui.Press("down");
        ui.Expect("description A small synthesizer.");
        ui.Press("down");
        ui.Press("down");
        ui.Press("down");
        ui.Expect("voicing all voices");
        ui.Press("down");
        ui.Expect("oversampling 2x");
        ui.Press("escape");
        // Opened, the flow's settings are lines after what it holds, and the command finds it.
        ui.Press("ctrl+shift+p");
        ui.Type("open flow");
        ui.Press("enter");
        ui.Wait(50);
        ui.Press("end");
        ui.Expect("oversampling 2x");
        ui.Press("up");
        ui.Expect("voicing all voices");
        ui.Press("up");
        ui.Expect("description A small synthesizer.");
        ui.Press("ctrl+shift+p");
        ui.Type("flow information");
        ui.Press("enter");
        ui.Expect("Flow information list Mini");
        // The oversampling is chosen as any choice is.
        ui.Press("escape");
        ui.Press("end");
        ui.Expect("oversampling 2x");
        ui.Press("enter");
        ui.Press("down");
        ui.Press("enter");
        Assert.Equal(new SetSetting(20, "oversampling", new ChoiceChange(3)), link.Sent[^1]);
    }
}

public sealed partial class PatchTreeTests
{
    [Fact]
    public void RandomizeRollsAModuleOrThePatchAndAnyPartItRollsIsPinned()
    {
        PatchView.TestSeed = 7;
        try
        {
            var (ui, link) = Start();
            using var _ui = ui;
            var osc = ThePatch().Modules[0] with
            {
                Inputs = [Parameter("pitch", 0, "semitones", 1) with { Randomized = true, Pinned = true }, Parameter("phase", 0, "cycles") with { Randomized = true }],
                Settings = [new Setting("shape", new ChoiceValue(0, ["sine", "saw"]), Randomized: true)],
            };
            link.Heard.Enqueue(new LinkEvent.Patched(1, new PatchMessage(1, ThePatch() with { Modules = [osc, .. ThePatch().Modules.Skip(1)] })));
            ui.Wait(50);
            ui.Press("alt+r");
            Assert.Equal(new Randomize(1, null, 0.3f, 7), link.Sent[^1]);
            // Outside a flow, the whole is the patch.
            ui.Press("ctrl+alt+r");
            Assert.Equal(new RandomizePatch(0.3f, 7), link.Sent[^1]);
            ui.Press("ctrl+shift+p");
            ui.Type("allow silent randomize");
            ui.Press("enter");
            ui.Expect("Silent rolls allowed.", "Bass tree view osc 1 (5)");
            ui.Press("alt+shift+r");
            Assert.Equal(new Randomize(1, null, 1, 7, MayBeSilent: true), link.Sent[^1]);
            ui.Press("ctrl+shift+p");
            ui.Type("allow silent randomize");
            ui.Press("enter");
            ui.Expect("Silent rolls refused.", "Bass tree view osc 1 (5)");
            // A pinned part says so, and is unpinned; one not pinned is pinned.
            ui.Press("right");
            ui.Press("down");
            ui.Expect("pitch 0 semitones, pinned (1)");
            ui.Press("alt+p");
            Assert.Equal(new SetPinned(1, "pitch", false), link.Sent[^1]);
            ui.Press("down");
            ui.Press("alt+p");
            Assert.Equal(new SetPinned(1, "phase", true), link.Sent[^1]);
            // The module itself.
            ui.Press("left");
            ui.Press("alt+p");
            Assert.Equal(new SetPinned(1, null, true), link.Sent[^1]);
            ui.Press("ctrl+shift+p");
            ui.Type("undo randomize");
            ui.Press("enter");
            ui.Wait(50);
            Assert.Equal(new UndoRandomize(), link.Sent[^1]);
        }
        finally
        {
            PatchView.TestSeed = null;
        }
    }
}
