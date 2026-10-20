using Lightspeed.CalmSynth;
using Srui;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>The room editor of an object-based kit: where things are said
/// to be from the listener, the cursor moved over the plan, and an object
/// picked up, carried, and put down by the kit's inputs.</summary>
public sealed class RoomEditorTests
{
    private sealed class FakeLink : ILink
    {
        public Queue<LinkEvent> Heard { get; } = new();
        public List<Command> Sent { get; } = [];
        public bool TryRead(out LinkEvent? item) => Heard.TryDequeue(out item);
        public bool Send(int connection, FromController message)
        {
            Sent.Add(((Request)message).Command);
            return true;
        }
        public void Dispose() { }
    }

    private const uint Kit = 2;

    private static Input Number(string name, float rest) => new(name, false, false, rest, "metres", 0.1f, true, Combines.Adds);

    /// <summary>A kit of five by four metres, its listener at 2.5, 1, 1.2
    /// facing north, its first object a placed bar of oak at 2.5, 2.5, 0.8
    /// and its second off.</summary>
    private static Module Objects() => new(Kit, "objects", "object-based kit", "", false, false, Voicing.Global, true,
        [
            Number("width", 5), Number("depth", 4), Number("height", 3),
            Number("listener x", 2.5f), Number("listener y", 1), Number("listener z", 1.2f), Number("listener facing", 0),
            Number("object 1 x", 2.5f), Number("object 1 y", 2.5f), Number("object 1 z", 0.8f),
            Number("object 2 x", 1), Number("object 2 y", 1), Number("object 2 z", 1),
            new Input("repair", false, false, 0, "", 1, true, Combines.Adds),
        ],
        [new Output("audio", true, true, -1, 1)],
        [
            new Setting("object 1", new ChoiceValue(1, ["off", "placed", "one for each key", "launched only"])),
            new Setting("object 1 shape", new ChoiceValue(2, ["ball", "shell", "bar"])),
            new Setting("object 1 material", new ChoiceValue(1, ["steel", "oak"])),
            new Setting("object 2", new ChoiceValue(0, ["off", "placed", "one for each key", "launched only"])),
        ]);

    private static Module Output() => new(1, "output", "output", "", true, false, Voicing.Global, true,
        [new Input("audio", true, true, 0, "", 0, true, Combines.Adds)], [], []);

    private static PatchMessage Patch(ulong revision, params Module[] modules) => new(revision, new Patch(
        null, 0, modules, []));

    /// <summary>The controller with one instance, the cursor on its kit,
    /// and the room editor opened.</summary>
    private static (ShellTestUi, FakeLink) Open()
    {
        var link = new FakeLink();
        var ui = new ShellTestUi(CalmSynthProgram.Create(() => link));
        ui.Spawn(CalmSynthProgram.ProgramName);
        link.Heard.Enqueue(new LinkEvent.Arrived(1, new Hello(Framing.Version, "CalmSynth", "0.1.0", "a", "Bass", [])));
        link.Heard.Enqueue(new LinkEvent.Patched(1, Patch(0, Output(), Objects())));
        ui.Wait(50);
        ui.Press("tab");
        ui.Press("down");
        ui.Spoken();
        ui.Press("ctrl+shift+o");
        return (ui, link);
    }

    private static string Heard(ShellTestUi ui) => string.Join(" ", ui.Spoken());

    [Fact]
    public void AThingIsSaidFromTheListenerByHowFarAndWhichWay()
    {
        var room = RoomReading.Of(Objects());
        Assert.Equal("1.5 metres away, ahead, 0.4 below", room.FromListener([2.5, 2.5, 0.8]));
        Assert.Equal("2.0 metres away, 90 degrees right, at its height", room.FromListener([4.5, 1, 1.2]));
        Assert.Equal("1.0 metres away, 45 degrees left of behind, at its height",
            room.FromListener([2.5 - Math.Sqrt(0.5), 1 - Math.Sqrt(0.5), 1.2]));
        // The listener and the placed object are things; an object that is off is not.
        Assert.Equal(["listener", "object 1"], room.Things.Select(t => t.Name));
    }

    [Fact]
    public void ControlShiftOOpensTheRoomOnItsFirstObject()
    {
        var (ui, _) = Open();
        using var _ui = ui;
        var heard = Heard(ui);
        Assert.Contains("Room of objects, 5.0 by 4.0 metres, 3.0 high", heard);
        Assert.Contains("2.5, 2.5, 0.8, object 1", heard);
    }

    [Fact]
    public void TheLettersMoveTheCursorATenthOfAMetreAndWithShiftAMetre()
    {
        var (ui, _) = Open();
        using var _ui = ui;
        ui.Spoken();
        ui.Type('w');
        Assert.Contains("2.5, 2.6, 0.8", Heard(ui));
        ui.Type('D');
        Assert.Contains("3.5, 2.6, 0.8", Heard(ui));
        ui.Type('s');
        Assert.Contains("3.5 metres east, 2.6 north, 0.8 up; 1.89 metres away, 32 degrees right, 0.4 below.", Heard(ui));
    }

    [Fact]
    public void EnterPicksUpAnObjectTheCursorCarriesItAndEnterPutsItDown()
    {
        var (ui, link) = Open();
        using var _ui = ui;
        ui.Spoken();
        ui.Press("enter");
        Assert.Contains("Picked up object 1.", Heard(ui));
        link.Sent.Clear();
        ui.Type('d');
        // Object 1's x, y, and z are its kit's inputs 7, 8, and 9.
        Assert.Equal(
            [new SetRest(Kit, 7, 2.6f), new SetRest(Kit, 8, 2.5f), new SetRest(Kit, 9, 0.8f)],
            link.Sent);
        ui.Press("enter");
        Assert.Contains("Put object 1 down", Heard(ui));
        link.Sent.Clear();
        ui.Type('d');
        Assert.Empty(link.Sent);
    }

    [Fact]
    public void LPutsTheListenerAtTheCursor()
    {
        var (ui, link) = Open();
        using var _ui = ui;
        link.Sent.Clear();
        ui.Type('l');
        Assert.Equal(
            [new SetRest(Kit, 3, 2.5f), new SetRest(Kit, 4, 2.5f), new SetRest(Kit, 5, 0.8f)],
            link.Sent);
        Assert.Contains("The listener is here.", Heard(ui));
    }

    [Fact]
    public void ControlShiftMRepairsTheKitByPulsingItsRepairInput()
    {
        var link = new FakeLink();
        using var ui = new ShellTestUi(CalmSynthProgram.Create(() => link));
        ui.Spawn(CalmSynthProgram.ProgramName);
        link.Heard.Enqueue(new LinkEvent.Arrived(1, new Hello(Framing.Version, "CalmSynth", "0.1.0", "a", "Bass", [])));
        link.Heard.Enqueue(new LinkEvent.Patched(1, Patch(0, Output(), Objects())));
        ui.Wait(50);
        ui.Press("tab");
        ui.Press("down");
        ui.Spoken();
        link.Sent.Clear();
        ui.Press("ctrl+shift+m");
        // The repair input is the kit's 13th.
        Assert.Equal([new SetRest(Kit, 13, 1), new SetRest(Kit, 13, 0)], link.Sent);
        Assert.Contains("Repaired objects.", Heard(ui));
    }
}
