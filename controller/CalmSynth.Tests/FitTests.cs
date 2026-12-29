using Lightspeed.CalmSynth;
using Srui;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>The fitter in the controller: Ctrl+Space chooses, Ctrl+A sets up and
/// starts, the fit's lines are taken up, and what it found is kept.</summary>
public sealed partial class PatchTreeTests
{
    /// <summary>A fit the test plays: the setup it was given, and the lines
    /// it says, put by the test.</summary>
    private sealed class FakeFit : IFitRunner, IJob
    {
        public string? Instance { get; private set; }
        public string? Setup { get; private set; }
        public Queue<string> Lines { get; } = new();
        public bool Stopped { get; private set; }
        public bool Ended { get; set; }
        public string? Failure => null;

        public IJob Start(string instance, string setup)
        {
            Instance = instance;
            Setup = File.ReadAllText(setup);
            return this;
        }

        public bool TryRead(out string line) => Lines.TryDequeue(out line!);
        public void Stop() => Stopped = true;
        public void Dispose() { }
    }

    [Fact]
    public void CtrlSpaceChoosesAnInputForFittingThroughItsOptionsAndTheTreeSaysItChecked()
    {
        var (ui, _) = Start();
        using var _ui = ui;
        ui.Press("right");
        ui.Press("down");
        ui.Expect("pitch 0 semitones (1)");
        ui.Press("ctrl+space");
        ui.Expect("lowest edit selected -1");
        ui.Press("enter");
        ui.Expect("Bass tree view pitch 0 semitones checked (1)");
        // Space again offers to leave it out.
        ui.Press("ctrl+space");
        ui.Expect("lowest edit selected -1");
        for (var i = 0; i < 5; i++)
            ui.Press("tab");
        ui.Expect("Leave out button");
        ui.Press("enter");
        ui.Expect("Bass tree view pitch 0 semitones (1)");
    }

    [Fact]
    public void NothingChosenIsSaidWhenAFitIsAskedFor()
    {
        var (ui, _) = Start();
        using var _ui = ui;
        ui.Press("ctrl+a");
        ui.Expect("Nothing is chosen to fit.");
    }

    [Fact]
    public void AnInstanceAddedLeavesAFitRunning()
    {
        var fake = new FakeFit();
        PatchView.TestTargetPath = "target.wav";
        CalmSynthProgram.TestFitRunner = fake;
        try
        {
            var (ui, link) = Start();
            using var _ui = ui;
            ui.Press("right");
            ui.Press("down");
            ui.Press("ctrl+space");
            ui.Press("enter");
            ui.Press("ctrl+a");
            ui.Press("space");
            ui.Press("ctrl+a");
            ui.Type("C4:0.95");
            ui.Press("enter");
            ui.Press("enter");
            Assert.Equal("a", fake.Instance);
            link.Heard.Enqueue(new LinkEvent.Arrived(2, new Hello(Framing.Version, "CalmSynth", "0.1.0", "b", "Lead", [])));
            link.Heard.Enqueue(new LinkEvent.Informed(2, JustAdded()));
            ui.Wait(50);
            Assert.True(Assert.Single(ui.Host.Apps).App.HasOpenDialog);
            Assert.False(fake.Stopped);
        }
        finally
        {
            PatchView.TestTargetPath = null;
            CalmSynthProgram.TestFitRunner = null;
        }
    }

    [Fact]
    public void AFitIsSetUpStartedFollowedAndKept()
    {
        var fake = new FakeFit();
        PatchView.TestTargetPath = "target.wav";
        CalmSynthProgram.TestFitRunner = fake;
        try
        {
            var (ui, link) = Start();
            using var _ui = ui;
            ui.Press("right");
            ui.Press("down");
            ui.Press("ctrl+space");
            ui.Press("enter");
            // With no target yet, the setup opens on Add target; a target added, on Start.
            ui.Press("ctrl+a");
            ui.Press("space");
            ui.Press("ctrl+a");
            ui.Type("C4:0.95");
            ui.Press("enter");
            ui.Expect("Start button");
            ui.Press("enter");
            Assert.Equal("a", fake.Instance);
            Assert.Contains("\"what\": \"pitch\"", fake.Setup);
            Assert.Contains("\"note\": \"C4:0.95\"", fake.Setup);
            fake.Lines.Enqueue("""{"kind":"started","parameters":1,"notes":1,"population":4,"budget":100,"combinations":1,"table":null,"pitches":[]}""");
            fake.Lines.Enqueue("""{"kind":"generation","number":1,"evaluations":30,"budget":100,"best":0.5,"heard":4.2,"seconds":1,"parameters":[{"name":"osc 1 pitch","heading":0.4,"best":0.5,"unit":"semitones","spread":0.01,"follows":0.8,"state":"settled"}]}""");
            ui.Wait(50);
            ui.Expect("25 percent; 4.2 dB apart.");
            fake.Lines.Enqueue("""{"kind":"done","stopped":"settled","best":0.1,"evaluations":100,"seconds":3,"parameters":[{"module":"osc 1","what":"pitch","value":0.5,"command":"set \"osc 1\" pitch 0.5"}],"choices":[],"table":null,"notes":[{"note":"C4:0.95","heard_before":9.5,"heard_after":1.25}]}""");
            ui.Wait(50);
            ui.Expect("Done. C4:0.95: heard 1.3 dB apart, from 9.5.", "Keep button");
            ui.Press("enter");
            ui.Expect("Kept.", "Bass tree view pitch 0 semitones checked (1)");
            Assert.Equal(new SetRest(1, 0, 0.5f), link.Sent[^1]);
        }
        finally
        {
            PatchView.TestTargetPath = null;
            CalmSynthProgram.TestFitRunner = null;
        }
    }

    [Fact]
    public void WhatAFlowsMakerChoseForFittingIsChosenWithItsRangeAndConfidence()
    {
        var fake = new FakeFit();
        PatchView.TestTargetPath = "target.wav";
        CalmSynthProgram.TestFitRunner = fake;
        try
        {
            var mini = Mini();
            mini[1] = mini[1] with { Face = mini[1].Face! with { Fit = new FaceFit("high", 0, 10) } };
            Module[] modules =
            [
                .. mini,
                new Module(24, "control3", "control", "A control.", false, false, Voicing.Follow, false, [], [], [],
                    Flow: 20, Face: new Face("pitch", FaceKind.Exposed, "", null, null, 23, "pitch", Fit: new FaceFit("low", -12, 12))),
            ];
            var (ui, _) = Start(modules);
            using var _ui = ui;
            ui.Press("end");
            ui.Press("right");
            ui.Press("right");
            ui.Expect("cutoff 5 checked");
            ui.Press("ctrl+space");
            ui.Expect("lowest edit selected 0");
            ui.Press("escape");
            ui.Press("ctrl+a");
            ui.Press("space");
            ui.Press("ctrl+a");
            ui.Type("C4");
            ui.Press("enter");
            ui.Press("enter");
            Assert.Contains("\"module\": \"control1\",\n      \"what\": \"value\",\n      \"low\": 0,\n      \"high\": 10,\n      \"expected\": 5,\n      \"confidence\": \"high\"", fake.Setup!.ReplaceLineEndings("\n"));
            Assert.Contains("\"module\": \"osc 2\",\n      \"what\": \"pitch\",\n      \"low\": -12,\n      \"high\": 12,\n      \"expected\": 0,\n      \"confidence\": \"low\"", fake.Setup!.ReplaceLineEndings("\n"));
        }
        finally
        {
            PatchView.TestTargetPath = null;
            CalmSynthProgram.TestFitRunner = null;
        }
    }

    [Fact]
    public void AFitStoppedAndDiscardedChangesNothing()
    {
        var fake = new FakeFit();
        PatchView.TestTargetPath = "target.wav";
        CalmSynthProgram.TestFitRunner = fake;
        try
        {
            var (ui, link) = Start();
            using var _ui = ui;
            ui.Press("right");
            ui.Press("down");
            ui.Press("ctrl+space");
            ui.Press("enter");
            ui.Press("ctrl+a");
            ui.Press("space");
            ui.Press("enter");
            ui.Press("enter");
            var sent = link.Sent.Count;
            ui.Press("tab");
            ui.Press("tab");
            ui.Press("tab");
            ui.Expect("Stop and discard button");
            ui.Press("enter");
            ui.Expect("Discarded.", "Bass tree view pitch 0 semitones checked (1)");
            Assert.True(fake.Stopped);
            Assert.Equal(sent, link.Sent.Count);
        }
        finally
        {
            PatchView.TestTargetPath = null;
            CalmSynthProgram.TestFitRunner = null;
        }
    }
}

/// <summary>The command line run as the controller runs it: its refusal
/// comes back as the fit's error line. Where it has not been built, there
/// is nothing to run.</summary>
public sealed class FitRunnerTests
{
    [Fact]
    public void TheCommandLinesRefusalComesBackAsAnErrorLine()
    {
        var exe = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", "target", "release", "calmsynth.exe"));
        if (!File.Exists(exe))
            return;
        var setup = Path.Combine(Path.GetTempPath(), $"calmsynth-fit-test-{Environment.ProcessId}.json");
        File.WriteAllText(setup, Fitting.Setup([], [new FitTarget("C4", "none.wav")], 0.1, false, true, 1, Path.GetTempPath()));
        using var job = new ProcessFitRunner(exe).Start("nobody here", setup);
        var lines = new List<string>();
        var until = DateTime.UtcNow.AddSeconds(20);
        while (!job.Ended && DateTime.UtcNow < until)
        {
            while (job.TryRead(out var line))
                lines.Add(line);
            Thread.Sleep(20);
        }
        while (job.TryRead(out var line))
            lines.Add(line);
        File.Delete(setup);
        Assert.Contains(lines, l => l.Contains("\"kind\":\"error\""));
    }
}
