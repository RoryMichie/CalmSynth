using Lightspeed.CalmSynth;
using Srui;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>The analysis commands: each asks what it needs, runs the
/// command line in the background, and shows what it said as a tree.</summary>
public sealed partial class PatchTreeTests
{
    /// <summary>The command line the test plays: the arguments it was run
    /// with, and the lines it says, put by the test.</summary>
    private sealed class FakeCommandLine : ICommandLine, IJob
    {
        public List<IReadOnlyList<string>> Runs { get; } = [];
        public Queue<string> Lines { get; } = new();
        public bool Ended { get; set; }
        public string? Failure { get; set; }

        public IJob Run(IReadOnlyList<string> arguments)
        {
            Runs.Add(arguments);
            return this;
        }

        public bool TryRead(out string line) => Lines.TryDequeue(out line!);
        public void Stop() { }
        public void Dispose() { }
    }

    private const string Tree = """
        [{"text":"played: 1.10 seconds at 48000 Hz"},
         {"text":"level: peak -6.0 dB left, -6.0 dB right; RMS -9.0 dB"},
         {"text":"envelope","children":[{"text":"begins at 0.0 ms"},{"text":"dB from the peak, by time from the onset","children":[{"text":"10.0 ms -1.0"},{"text":"20.0 ms -2.0"}]}]}]
        """;

    private static (ShellTestUi, FakeCommandLine) StartWithCommandLine()
    {
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var (ui, _) = Start();
        return (ui, fake);
    }

    private static void Palette(ShellTestUi ui, string command)
    {
        ui.Press("ctrl+shift+p");
        ui.Type(command);
        ui.Press("enter");
    }

    [Fact]
    public void AnalyzeAsksTheNoteRunsTheCommandLineAndShowsTheReportAsATree()
    {
        var (ui, fake) = StartWithCommandLine();
        try
        {
            using var _ui = ui;
            Palette(ui, "analyze");
            ui.Expect("Note edit selected C 3");
            ui.Press("enter");
            ui.Expect("Analysing.", "Bass tree view osc 1 (6)");
            Assert.Equal(["--instance", "a", "analyze", "--notes", "48:1", "--tree"], fake.Runs[0]);
            fake.Lines.Enqueue(Tree);
            fake.Ended = true;
            ui.Wait(50);
            ui.Expect("Analysis of Bass at C 3 tree view played: 1.10 seconds at 48000 Hz");
            ui.Press("down");
            ui.Press("down");
            ui.Expect("envelope collapsed (2)");
            ui.Press("right");
            ui.Press("down");
            ui.Expect("dB from the peak, by time from the onset collapsed (2)");
            // Escape closes it; Show report opens it again, as it was.
            ui.Press("escape");
            Palette(ui, "show report");
            ui.Expect("Analysis of Bass at C 3 tree view played: 1.10 seconds at 48000 Hz");
        }
        finally
        {
            CalmSynthProgram.TestCommandLine = null;
        }
    }

    [Fact]
    public void TapRunsOnThePortUnderTheCursor()
    {
        var (ui, fake) = StartWithCommandLine();
        try
        {
            using var _ui = ui;
            ui.Press("right");
            ui.Press("down");
            ui.Expect("pitch 0 semitones (1)");
            Palette(ui, "tap");
            ui.Press("enter");
            ui.Expect("Tapping.", "Bass tree view pitch 0 semitones (1)");
            Assert.Equal(["--instance", "a", "analyze", "--tap", "osc 1 pitch in", "--notes", "48:1", "--tree"], fake.Runs[0]);
        }
        finally
        {
            CalmSynthProgram.TestCommandLine = null;
        }
    }

    [Fact]
    public void ARefusalIsSaidAndNoReportShown()
    {
        var (ui, fake) = StartWithCommandLine();
        try
        {
            using var _ui = ui;
            Palette(ui, "analyze");
            ui.Press("enter");
            fake.Failure = "no instance is called \"a\"\nsecond line";
            fake.Ended = true;
            ui.Wait(50);
            ui.Expect("Not measured: no instance is called \"a\"");
            Palette(ui, "show report");
            ui.Expect("No report yet.", "Bass tree view osc 1 (6)");
        }
        finally
        {
            CalmSynthProgram.TestCommandLine = null;
        }
    }

    [Fact]
    public void CompareAsksARecordingThenTheNoteWithItsOptions()
    {
        PatchView.TestTargetPath = "target.wav";
        var (ui, fake) = StartWithCommandLine();
        try
        {
            using var _ui = ui;
            Palette(ui, "compare");
            ui.Expect("Note edit selected C 3");
            ui.Press("tab");
            ui.Press("tab");
            ui.Expect("Line up the starts check box checked");
            ui.Press("space");
            ui.Press("tab");
            ui.Press("tab");
            ui.Expect("OK button");
            ui.Press("enter");
            ui.Expect("Comparing.", "Bass tree view osc 1 (6)");
            Assert.Equal(
                ["--instance", "a", "compare", "--against", "target.wav", "--notes", "48:1", "--tree", "--no-align"],
                fake.Runs[0]);
        }
        finally
        {
            PatchView.TestTargetPath = null;
            CalmSynthProgram.TestCommandLine = null;
        }
    }

    [Fact]
    public void DifferTakesTwoRecordingsAndNoInstance()
    {
        PatchView.TestTargetPath = "a.wav";
        var (ui, fake) = StartWithCommandLine();
        try
        {
            using var _ui = ui;
            Palette(ui, "differ");
            ui.Expect("Comparing.", "Bass tree view osc 1 (6)");
            Assert.Equal(["differ", "a.wav", "--against", "a.wav", "--tree"], fake.Runs[0]);
        }
        finally
        {
            PatchView.TestTargetPath = null;
            CalmSynthProgram.TestCommandLine = null;
        }
    }
}

/// <summary>A report saved and read back is the same tree.</summary>
public sealed class ReportTests
{
    [Fact]
    public void AReportIsSavedWithItsTitleAndReadBack()
    {
        var report = Report.Parse("Analysis of Bass at C 3", """[{"text":"a","children":[{"text":"b"}]},{"text":"c"}]""");
        Assert.NotNull(report);
        var path = Path.Combine(Path.GetTempPath(), $"calmsynth-report-test-{Environment.ProcessId}.json");
        File.WriteAllText(path, report.Json());
        var read = Report.Read(path);
        File.Delete(path);
        Assert.NotNull(read);
        Assert.Equal("Analysis of Bass at C 3", read.Title);
        var tree = read.Tree();
        Assert.Equal(["a", "c"], tree.Select(n => n.Value));
        Assert.Equal("b", tree[0].Children[0].Value);
        Assert.Null(Report.Parse("x", "{\"not\": \"a tree\"}"));
    }
}
