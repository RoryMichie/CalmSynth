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
    private static Module Objects() => new(Kit, "objects", "object-based", "", false, false, Voicing.Global, true,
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
        ui.Press("alt+e");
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

    private static Reading Happened(string reads, float one, float other, float speed, float key) =>
        new(Kit, null, 0, reads, [one, other], [speed, key]);

    [Fact]
    public void AnObjectThePlayerHasNamedIsSaidByItsName()
    {
        var kit = Objects();
        kit = kit with
        {
            Settings =
            [
                .. kit.Settings,
                new Setting("object 1 name", new TextValue("bowl")),
                new Setting("object 2 name", new TextValue("")),
            ],
        };
        var names = KitLog.Names(kit);
        Assert.Equal("bowl", Assert.Single(names).Value);
        Assert.Equal("bowl at C 4 hit the floor at 3.2 metres a second", KitLog.Say(Happened("hit", 1, 301, 3.2f, 60), names));
        Assert.Equal("the stick hit object 2 at 12 metres a second", KitLog.Say(Happened("hit", 202, 2, 12.4f, -1), names));
        Assert.Equal("a piece of bowl hit the west wall at 1.5 metres a second", KitLog.Say(Happened("hit", 101, 306, 1.5f, -1), names));
        // In the room it is the bowl, and still the first object.
        var thing = RoomReading.Of(kit).Things.Single(t => t.Object == 1);
        Assert.Equal("bowl", thing.Name);
    }

    [Fact]
    public void TheKitsHappeningsAreSaidInWords()
    {
        Assert.Equal("object 1 at C 4 hit the floor at 3.2 metres a second",
            KitLog.Say(Happened("hit", 1, 301, 3.2f, 60)));
        Assert.Equal("the stick hit object 2 at 12 metres a second", KitLog.Say(Happened("hit", 202, 2, 12.4f, -1)));
        Assert.Equal("a piece of object 3 hit the west wall at 1.5 metres a second",
            KitLog.Say(Happened("hit", 103, 306, 1.5f, -1)));
        Assert.Equal("object 1 shattered at 15 metres a second, 4 pieces off", KitLog.Say(Happened("shattered", 1, 4, 15, -1)));
        Assert.Equal("object 2 at A 4 cracked at 7.0 metres a second, a piece off", KitLog.Say(Happened("cracked", 2, 1, 7, 69)));
        Assert.Equal("object 1 dented at 20 metres a second", KitLog.Say(Happened("dented", 1, 0, 20, -1)));
    }

    [Fact]
    public void AnObjectMadeSmallerThanItSaysIsSaidWhyAndHowBig()
    {
        Assert.Equal("object 2 held to 0.62 centimetres across, so that they fit inside object 1",
            KitLog.Say(Happened("held", 2, 1, 0.0062f, 1)));
        Assert.Equal("object 1 held to 150 centimetres across, half the room's least measure",
            KitLog.Say(Happened("held", 1, 2, 1.5f, 1)));
        Assert.Equal("object 3 held to 21.3 centimetres across, so that it weighs no more than the kit's heaviest",
            KitLog.Say(Happened("held", 3, 3, 0.213f, 1)));
    }

    [Fact]
    public void ALauncherAimedAtAnObjectThatIsOffIsSaid()
    {
        Assert.Equal("launcher 1 throws object 2, which is off", KitLog.Say(Happened("aims", 1, 2, 2, 0)));
        Assert.Equal("launcher 3 strikes object 1, which is off", KitLog.Say(Happened("aims", 3, 1, 1, 0)));
    }

    [Fact]
    public void TheRecentListHasTheRoomsStateAndItsHappeningsOldestFirst()
    {
        var (ui, link) = Open();
        using var _ui = ui;
        link.Heard.Enqueue(new LinkEvent.Read(1, Happened("hit", 202, 1, 3.2f, -1)));
        link.Heard.Enqueue(new LinkEvent.Read(1, Happened("shattered", 1, 3, 9, -1)));
        link.Heard.Enqueue(new LinkEvent.Read(1, new Reading(Kit, null, 0, "room", [3, 2], [0, 0])));
        ui.Wait(50);
        // Kept, not said.
        Assert.DoesNotContain("shattered", Heard(ui));
        ui.Press("tab");
        ui.Press("tab");
        Assert.Contains("Recent list 3 pieces about, 2 moving", Heard(ui));
        ui.Press("down");
        Assert.Contains("1: the stick hit object 1 at 3.2 metres a second", Heard(ui));
        ui.Press("down");
        Assert.Contains("2: object 1 shattered at 9.0 metres a second, 3 pieces off", Heard(ui));
    }

    [Fact]
    public void DamageIsSaidByHowBrokenAndForKeysWhichIsWorst()
    {
        Assert.Null(KitLog.Damage(0, 0, -1));
        Assert.Equal("40 percent broken", KitLog.Damage(0.4f, 0, -1));
        Assert.Equal("broken at C 4, 25 percent", KitLog.Damage(0.25f, 1, 60));
        Assert.Equal("3 keys broken, the worst A 4 at 90 percent", KitLog.Damage(0.9f, 3, 69));
    }

    [Fact]
    public void ABrokenObjectIsSaidSoInTheThingsAndTheRoomsStateUntilMended()
    {
        var (ui, link) = Open();
        using var _ui = ui;
        link.Heard.Enqueue(new LinkEvent.Read(1, new Reading(Kit, null, 0, "damage", [1, 0.4f], [0, -1])));
        ui.Wait(50);
        ui.Press("tab");
        ui.Press("down");
        Assert.Contains("object 1, bar of oak, 40 percent broken, 1.5 metres away", Heard(ui));
        ui.Press("tab");
        Assert.Contains("Recent list Nothing broken yet, nothing moving; object 1 40 percent broken", Heard(ui));
        link.Heard.Enqueue(new LinkEvent.Read(1, new Reading(Kit, null, 0, "damage", [1, 0], [0, -1])));
        ui.Wait(50);
        ui.Press("shift+tab");
        Assert.Contains("object 1, bar of oak, 1.5 metres away", Heard(ui));
    }

    [Fact]
    public void APatchLoadedAfreshForgetsWhatWasBroken()
    {
        var (ui, link) = Open();
        using var _ui = ui;
        link.Heard.Enqueue(new LinkEvent.Read(1, new Reading(Kit, null, 0, "damage", [1, 0.48f], [0, -1])));
        ui.Wait(50);
        ui.Press("escape");
        ui.Drain();
        link.Sent.Clear();
        ui.Press("ctrl+n");
        ui.Wait(50);
        Assert.Equal(new Initialize(), Assert.Single(link.Sent));
        // The kit loaded afresh is whole, so it has no damage to tell of.
        link.Heard.Enqueue(new LinkEvent.Replied(1, new Reply(1, 1, null, null)));
        link.Heard.Enqueue(new LinkEvent.Patched(1, Patch(1, Output(), Objects())));
        ui.Wait(50);
        ui.Drain();
        ui.Press("down");
        ui.Spoken();
        ui.Press("alt+e");
        ui.Press("tab");
        ui.Press("down");
        Assert.Contains("object 1, bar of oak, 1.5 metres away", Heard(ui));
    }
}
