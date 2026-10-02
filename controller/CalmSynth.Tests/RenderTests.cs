using Lightspeed.CalmSynth;
using Srui;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>Rendering the patch to a file: the note and the seconds are
/// asked, then where the file goes, and the plugin, played by the test,
/// writes it.</summary>
public sealed class RenderTests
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

    private static PatchMessage Patch() => new(0, new Patch(
        null, 0, 16, null, new Glide(GlideBy.Time, 0.1, 24), null, 0, new PolyGlide(SmartGlide.Off, 0.05),
        [
            new Module(1, "output", "output", "", true, false, Voicing.Global, true,
                [new Input("audio", true, true, 0, "", 0, true, Combines.Adds)], [], []),
        ],
        []));

    /// <summary>The controller with one instance, Bass, and the cursor in
    /// its tree; over a folder where file dialogs open, or over none.</summary>
    private static (ShellTestUi, FakeLink) Start(IndexSandbox? sandbox)
    {
        var link = new FakeLink();
        var ui = sandbox is null
            ? new ShellTestUi(CalmSynthProgram.Create(() => link))
            : new ShellTestUi(null, sandbox.Drives, CalmSynthProgram.Create(() => link, sandbox.Index));
        if (sandbox is not null)
            Settings(ui).RenderFolder = sandbox.Root;
        ui.Spawn(CalmSynthProgram.ProgramName);
        link.Heard.Enqueue(new LinkEvent.Arrived(1, new Hello(Framing.Version, "CalmSynth", "0.1.0", "a", "Bass", [])));
        link.Heard.Enqueue(new LinkEvent.Patched(1, Patch()));
        ui.Wait(50);
        ui.Press("tab");
        return (ui, link);
    }

    private static CalmSynthSettings Settings(ShellTestUi ui) =>
        ui.Shell.Settings.Get("calmsynth", CalmSynthJsonContext.Default.CalmSynthSettings);

    [Fact]
    public void ThePatchIsRenderedAtANoteForSomeSecondsToAFileAndSaidWhenDone()
    {
        using var sandbox = new IndexSandbox();
        var (ui, link) = Start(sandbox);
        using var _ui = ui;
        ui.Press("ctrl+shift+r");
        ui.Expect("Note edit selected C 3");
        ui.Type("a2");
        ui.Press("tab");
        ui.Expect("Seconds edit selected 1 with help");
        ui.Type("1.5");
        ui.Press("enter");
        // Nothing is asked of the plugin until the file is chosen.
        Assert.Empty(link.Sent);
        // The file dialog, in the folder the last rendering went to: the name is there already.
        ui.Press("tab");
        ui.Press("enter");
        Assert.Equal(new Render(45, 1.5, 0.8f, Path.Combine(sandbox.Root, "Bass A 2.wav")), Assert.Single(link.Sent));
        link.Heard.Enqueue(new LinkEvent.Replied(1, new Reply(1, 0, null, null)));
        ui.Wait(50);
        ui.Expect("Rendered.");

        // The note is the one to begin with next time, and the folder is kept.
        Assert.Equal((45, sandbox.Root), (Settings(ui).RenderNote, Settings(ui).RenderFolder));
        ui.Press("ctrl+shift+r");
        ui.Expect("Note edit selected A 2");
    }

    [Fact]
    public void ANoteOrSecondsThatAreNotOnesKeepTheDialogOpenAndSayWhy()
    {
        using var sandbox = new IndexSandbox();
        var (ui, link) = Start(sandbox);
        using var _ui = ui;
        ui.Press("ctrl+shift+r");
        ui.Type("h9");
        ui.Press("enter");
        ui.Expect("Note: a note and octave, such as C 3 or F sharp 2, or a MIDI number.");
        ui.Press("ctrl+a");
        ui.Type("c3");
        ui.Press("tab");
        ui.Type("0");
        ui.Press("enter");
        ui.Expect("Seconds: a number above 0, 600 at most.");
        ui.Press("ctrl+a");
        ui.Type("601");
        ui.Press("enter");
        ui.Expect("Seconds: a number above 0, 600 at most.");
        Assert.Empty(link.Sent);
    }

    [Fact]
    public void ARenderingRefusedSaysWhy()
    {
        using var sandbox = new IndexSandbox();
        var (ui, link) = Start(sandbox);
        using var _ui = ui;
        ui.Press("ctrl+shift+r");
        ui.Press("enter");
        ui.Press("tab");
        ui.Press("enter");
        Assert.Equal(new Render(48, 1, 0.8f, Path.Combine(sandbox.Root, "Bass C 3.wav")), Assert.Single(link.Sent));
        link.Heard.Enqueue(new LinkEvent.Replied(1, new Reply(1, 0, "could not write the file: access is denied", null)));
        ui.Wait(50);
        ui.Expect("could not write the file: access is denied");
    }

    [Fact]
    public void WithoutFilesRenderingSaysSoAndAsksNothing()
    {
        var (ui, link) = Start(null);
        using var _ui = ui;
        ui.Press("ctrl+shift+r");
        ui.Expect("Files cannot be browsed here.");
        Assert.Empty(link.Sent);
    }
}
