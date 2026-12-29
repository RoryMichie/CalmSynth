using Lightspeed.CalmSynth;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>Import sample to model: the recording goes to the command
/// line's imitate, and the patch it makes replaces this one, with what it
/// found as the report.</summary>
public sealed partial class PatchTreeTests
{
    private static string ImitateFolderForTest() =>
        Path.Combine(Path.GetTempPath(), $"calmsynth-imitate-test-{Environment.ProcessId}");

    [Fact]
    public void ImportSampleToModelRunsImitateAndLoadsThePatchItMakes()
    {
        var folder = ImitateFolderForTest();
        Directory.CreateDirectory(folder);
        PatchView.TestImitatePath = Path.Combine(folder, "Marimba C4.flac");
        PatchView.TestImitateFolder = folder;
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var (ui, link) = Start();
        try
        {
            using var _ui = ui;
            Palette(ui, "import sample to model");
            ui.Press("enter");
            ui.Expect("Modelling Marimba C4.flac.", "Bass tree view osc 1 (6)");
            var patch = Path.Combine(folder, "Marimba C4.calmsynth");
            Assert.Equal(
                ["imitate", PatchView.TestImitatePath, "--out", patch, "--force", "--engine", "best", "--seed", "1", "--threads", fake.Runs[0][^1]],
                fake.Runs[0]);
            fake.Lines.Enqueue("Finding its modes.");
            fake.Lines.Enqueue("Its partials are harmonics of 263.78 Hz, 95 percent of it.");
            fake.Lines.Enqueue("Trying the classic FM kit.");
            fake.Lines.Enqueue("It is very close: 1.5 dB apart on average, band by band and moment by moment.");
            fake.Lines.Enqueue("Tried physical models 1.5 dB; the classic FM kit 2.0 dB; basic waves through a filter 4.0 dB.");
            fake.Lines.Enqueue("Kept physical models, the nearest.");
            fake.Lines.Enqueue($"Made {patch}.");
            File.WriteAllText(patch, "{}");
            fake.Ended = true;
            ui.Wait(50);
            ui.Expect("Modelled Marimba C4.flac. Kept physical models, the nearest. It is very close: 1.5 dB apart on average, band by band and moment by moment.");
            Assert.Equal(new LoadPatch(patch), link.Sent[^1]);
            Palette(ui, "show report");
            ui.Expect("Model of Marimba C4.flac tree view Its partials are harmonics of 263.78 Hz, 95 percent of it.");
            ui.Press("escape");
            // Remodel again: the same recording and engine, the next version, a patch of its own.
            fake.Ended = false;
            Palette(ui, "remodel again");
            ui.Expect("Modelling Marimba C4.flac again, version 2.", "Bass tree view osc 1 (6)");
            var second = Path.Combine(folder, "Marimba C4 2.calmsynth");
            Assert.Equal(
                ["imitate", PatchView.TestImitatePath, "--out", second, "--force", "--engine", "best", "--seed", "2", "--threads", fake.Runs[1][^1]],
                fake.Runs[1]);
        }
        finally
        {
            PatchView.TestImitatePath = null;
            PatchView.TestImitateFolder = null;
            CalmSynthProgram.TestCommandLine = null;
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public void AModelWaitsForOpenModelWhereThePatchIsUnsaved()
    {
        var folder = ImitateFolderForTest() + "-unsaved";
        Directory.CreateDirectory(folder);
        PatchView.TestImitatePath = Path.Combine(folder, "bell.wav");
        PatchView.TestImitateFolder = folder;
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var (ui, link) = Start();
        try
        {
            using var _ui = ui;
            Palette(ui, "import sample to model");
            ui.Press("enter");
            ui.Expect("Modelling bell.wav.", "Bass tree view osc 1 (6)");
            // Edited while it runs.
            link.Heard.Enqueue(new LinkEvent.Patched(1, new PatchMessage(1, ThePatch(), Unsaved: true)));
            ui.Wait(50);
            ui.Drain();
            var patch = Path.Combine(folder, "bell.calmsynth");
            File.WriteAllText(patch, "{}");
            fake.Lines.Enqueue("It is close: 3.5 dB apart on average, band by band and moment by moment.");
            fake.Ended = true;
            ui.Wait(50);
            ui.Expect("Modelled bell.wav. It is close: 3.5 dB apart on average, band by band and moment by moment. Your patch has unsaved changes, so it is still open; Open model opens the model.");
            Assert.DoesNotContain(link.Sent, m => m is LoadPatch);
            Palette(ui, "open model");
            ui.Expect("Open the model of bell.wav? Unsaved changes are lost. Yes button alt y");
            ui.Press("escape");
            ui.Drain();
            Assert.DoesNotContain(link.Sent, m => m is LoadPatch);
            Palette(ui, "open model");
            ui.Drain();
            ui.Press("enter");
            ui.Drain();
            Assert.Equal(new LoadPatch(patch), link.Sent[^1]);
        }
        finally
        {
            PatchView.TestImitatePath = null;
            PatchView.TestImitateFolder = null;
            CalmSynthProgram.TestCommandLine = null;
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public void ImportSampleToModelSaysWhyItFailedAndKeepsThePatch()
    {
        var folder = ImitateFolderForTest() + "-fail";
        Directory.CreateDirectory(folder);
        PatchView.TestImitatePath = Path.Combine(folder, "hiss.wav");
        PatchView.TestImitateFolder = folder;
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var (ui, link) = Start();
        try
        {
            using var _ui = ui;
            Palette(ui, "import sample to model");
            ui.Press("enter");
            ui.Expect("Modelling hiss.wav.", "Bass tree view osc 1 (6)");
            var sent = link.Sent.Count;
            fake.Failure = "no modes could be found in it: it is noise, or too quiet\nmore";
            fake.Ended = true;
            ui.Wait(50);
            ui.Expect("Not modelled: no modes could be found in it: it is noise, or too quiet");
            Assert.DoesNotContain(link.Sent.Skip(sent), m => m is LoadPatch);
        }
        finally
        {
            PatchView.TestImitatePath = null;
            PatchView.TestImitateFolder = null;
            CalmSynthProgram.TestCommandLine = null;
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public void TheEngineChosenIsPassedOnAndRemembered()
    {
        var folder = ImitateFolderForTest() + "-fm";
        Directory.CreateDirectory(folder);
        PatchView.TestImitatePath = Path.Combine(folder, "stab.wav");
        PatchView.TestImitateFolder = folder;
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var (ui, _) = Start();
        try
        {
            using var _ui = ui;
            Palette(ui, "import sample to model");
            ui.Press("down");
            ui.Press("down");
            ui.Press("down");
            ui.Expect("FM: the classic FM kit");
            ui.Press("enter");
            ui.Expect("Modelling stab.wav.", "Bass tree view osc 1 (6)");
            Assert.Equal(["--engine", "fm", "--seed", "1"], fake.Runs[0].Skip(5).Take(4));
            Assert.Equal(Path.Combine(folder, "stab FM.calmsynth"), fake.Runs[0][3]);
            var settings = ui.Shell.Settings.Get("calmsynth", CalmSynthJsonContext.Default.CalmSynthSettings);
            Assert.Equal(3, settings.ImitateEngine);
        }
        finally
        {
            PatchView.TestImitatePath = null;
            PatchView.TestImitateFolder = null;
            CalmSynthProgram.TestCommandLine = null;
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public void TheModellingSettingsAreTabbedToPassedOnAndRemembered()
    {
        var folder = ImitateFolderForTest() + "-settings";
        Directory.CreateDirectory(folder);
        PatchView.TestImitatePath = Path.Combine(folder, "bell.wav");
        PatchView.TestImitateFolder = folder;
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var (ui, _) = Start();
        try
        {
            using var _ui = ui;
            Palette(ui, "import sample to model");
            ui.Press("tab");
            ui.Press("down");
            ui.Expect("Struck or plucked");
            ui.Press("tab");
            ui.Press("down");
            ui.Expect("Fine: more partials");
            ui.Press("tab");
            ui.Press("tab");
            ui.Press("right");
            ui.Press("tab");
            ui.Press("space");
            ui.Press("tab");
            ui.Press("tab");
            ui.Press("tab");
            ui.Press("space");
            ui.Press("enter");
            ui.Expect("Modelling bell.wav.", "Bass tree view osc 1 (6)");
            Assert.Equal(
                ["--kind", "struck", "--modes", "128", "--length-follows-pitch", "0.05", "--no-tone-match", "--no-room"],
                fake.Runs[0].Skip(11));
            var settings = ui.Shell.Settings.Get("calmsynth", CalmSynthJsonContext.Default.CalmSynthSettings);
            Assert.Equal(1, settings.ImitateKind);
            Assert.False(settings.ImitateRoom);
        }
        finally
        {
            PatchView.TestImitatePath = null;
            PatchView.TestImitateFolder = null;
            CalmSynthProgram.TestCommandLine = null;
            Directory.Delete(folder, recursive: true);
        }
    }

    [Fact]
    public void RemodelAgainWithNothingModelledSaysSo()
    {
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var (ui, _) = Start();
        try
        {
            using var _ui = ui;
            Palette(ui, "remodel again");
            ui.Expect("Nothing modelled yet; Import sample to model first.", "Bass tree view osc 1 (6)");
            Assert.Empty(fake.Runs);
        }
        finally
        {
            CalmSynthProgram.TestCommandLine = null;
        }
    }

    [Fact]
    public void ImportSampleToModelRefusesWhatIsNotARecording()
    {
        PatchView.TestImitatePath = "notes.txt";
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var (ui, _) = Start();
        try
        {
            using var _ui = ui;
            Palette(ui, "import sample to model");
            ui.Expect("notes.txt is not a recording CalmSynth reads: WAV, AIFF, FLAC, MP3, Ogg, Opus, M4A, or CAF.", "Bass tree view osc 1 (6)");
            Assert.Empty(fake.Runs);
        }
        finally
        {
            PatchView.TestImitatePath = null;
            CalmSynthProgram.TestCommandLine = null;
        }
    }
}
