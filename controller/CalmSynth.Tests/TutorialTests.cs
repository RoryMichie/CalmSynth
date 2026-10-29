using Lightspeed.CalmSynth;
using Srui;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>Guided tutorials: a tutorial opened and read a line at a time,
/// each step checked by the command line, what is left in a box.</summary>
public sealed partial class PatchTreeTests
{
    /// <summary>The command line as the tutorial runs it: each run answered
    /// by what the test says for its subcommand, the arguments kept.</summary>
    private sealed class TutorialCommandLine : ICommandLine
    {
        public List<IReadOnlyList<string>> Runs { get; } = [];
        public Dictionary<string, Queue<string>> Answers { get; } = new();

        public void Answer(string subcommand, string said)
        {
            if (!Answers.TryGetValue(subcommand, out var queue))
                Answers[subcommand] = queue = new Queue<string>();
            queue.Enqueue(said);
        }

        public IJob Run(IReadOnlyList<string> arguments)
        {
            Runs.Add(arguments);
            var at = arguments.ToList().IndexOf("tutorial");
            var subcommand = arguments[at + 1];
            var said = Answers.TryGetValue(subcommand, out var queue) && queue.Count > 0 ? queue.Dequeue() : "";
            return new Said(said);
        }

        private sealed class Said(string text) : IJob
        {
            private readonly Queue<string> _lines = new(text.Split('\n'));
            public bool TryRead(out string line) => _lines.TryDequeue(out line!);
            public void Stop() { }
            public bool Ended => true;
            public string? Failure => null;
            public void Dispose() { }
        }
    }

    private const string Steps = """
        {"title":"Acid Bass","steps":2,"lines":[{"text":"Acid Bass","heading":true},{"text":"From very little.","heading":false},{"text":"An envelope on the amplitude.","heading":false,"step":1,"starts":true},{"text":"A filter.","heading":false,"step":2}]}
        """;

    private static string Checked(bool done, string[] hints, string renames = "") =>
        $$"""{"step":1,"done":{{(done ? "true" : "false")}},"hints":[{{string.Join(",", hints.Select(h => $"\"{h}\""))}}],"renames":[{{renames}}]}""";

    private static (ShellTestUi, FakeLink, TutorialCommandLine) StartTutorial()
    {
        var fake = new TutorialCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        PatchView.TestTutorialPath = @"c:\factory\tutorials\bass\Acid Bass.md";
        var (ui, link) = Start();
        fake.Answer("steps", Steps);
        ui.Press("ctrl+g");
        ui.Wait(50);
        return (ui, link, fake);
    }

    private static void EndTutorial()
    {
        CalmSynthProgram.TestCommandLine = null;
        PatchView.TestTutorialPath = null;
    }

    [Fact]
    public void ATutorialIsReadALineAtATimeAndAStepThatStartsAfreshPutsItsPatchInPlace()
    {
        var (ui, _, fake) = StartTutorial();
        try
        {
            using var _ui = ui;
            ui.Expect("Acid Bass");
            Assert.Equal(["tutorial", "steps", @"c:\factory\tutorials\bass\Acid Bass.md", "--json"], fake.Runs[0]);
            ui.Press("ctrl+enter");
            ui.Expect("From very little.");
            ui.Press("ctrl+enter");
            ui.Wait(50);
            ui.Expect("Patch replaced. An envelope on the amplitude.");
            Assert.Equal(["--instance", "a", "tutorial", "begin", @"c:\factory\tutorials\bass\Acid Bass.md", "1"], fake.Runs[1]);
        }
        finally
        {
            EndTutorial();
        }
    }

    [Fact]
    public void AStepNotDoneShowsWhatIsLeftAndADoneOneGoesOn()
    {
        var (ui, _, fake) = StartTutorial();
        try
        {
            using var _ui = ui;
            ui.Press("ctrl+enter");
            ui.Press("ctrl+enter");
            ui.Wait(50);
            fake.Answer("check", Checked(false, ["Insert a free envelope, and name it amp env", "Set amp env's release, in seconds, to 0.02"]));
            ui.Press("ctrl+enter");
            ui.Wait(50);
            Assert.Equal(["--instance", "a", "tutorial", "check", @"c:\factory\tutorials\bass\Acid Bass.md", "1", "--json"], fake.Runs[2]);
            ui.Expect("Acid Bass, step 1 of 2 edit read only multi line An envelope on the amplitude.");
            // The hints are lines of the box, the number last on its line.
            ui.Press("down");
            ui.Press("down");
            ui.Expect("Insert a free envelope, and name it amp env");
            ui.Press("down");
            ui.Expect("Set amp env's release, in seconds, to 0.02");
            ui.Press("escape");
            fake.Answer("check", Checked(true, []));
            ui.Press("ctrl+enter");
            ui.Wait(50);
            ui.Expect("A filter.");
        }
        finally
        {
            EndTutorial();
        }
    }

    [Fact]
    public void SkippingAStepPutsItsEndInPlaceAndGoesOn()
    {
        var (ui, _, fake) = StartTutorial();
        try
        {
            using var _ui = ui;
            ui.Press("ctrl+enter");
            ui.Press("ctrl+enter");
            ui.Wait(50);
            ui.Press("ctrl+shift+enter");
            ui.Wait(50);
            Assert.Equal(["--instance", "a", "tutorial", "end", @"c:\factory\tutorials\bass\Acid Bass.md", "1"], fake.Runs[2]);
            ui.Expect("A filter.");
            fake.Answer("check", Checked(true, []));
            ui.Press("ctrl+enter");
            ui.Wait(50);
            ui.Expect("End of Acid Bass.");
        }
        finally
        {
            EndTutorial();
        }
    }

    [Fact]
    public void ModulesOfTheRightKindsAreGivenTheTutorialsNamesAndTheStepCheckedAgain()
    {
        var (ui, link, fake) = StartTutorial();
        try
        {
            using var _ui = ui;
            ui.Press("ctrl+enter");
            ui.Press("ctrl+enter");
            ui.Wait(50);
            fake.Answer("check", Checked(false, ["Rename osc 1 to saw"], """{"from":"osc 1","to":"saw"}"""));
            fake.Answer("check", Checked(true, []));
            ui.Press("ctrl+enter");
            ui.Wait(50);
            ui.Wait(50);
            var rename = Assert.IsType<Rename>(link.Sent.Last(c => c is Rename));
            Assert.Equal("saw", rename.Name);
            Assert.Equal(4, fake.Runs.Count);
            ui.Expect("A filter.");
        }
        finally
        {
            EndTutorial();
        }
    }

    [Fact]
    public void HintsOnALineThatIsNoStepsShowTheLineAlone()
    {
        var (ui, _, fake) = StartTutorial();
        try
        {
            using var _ui = ui;
            ui.Press("ctrl+/");
            ui.Expect("Acid Bass edit read only multi line Acid Bass");
            Assert.Single(fake.Runs);
        }
        finally
        {
            EndTutorial();
        }
    }

    [Fact]
    public void WithNoTutorialOpenTheKeysSaySo()
    {
        var (ui, _) = Start();
        using var _ui = ui;
        ui.Press("ctrl+enter");
        ui.Expect("No tutorial is open; Ctrl+G opens one.");
    }
}
