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
                ["imitate", PatchView.TestImitatePath, "--out", patch, "--force", "--engine", "best", "--seed", "1", "--threads", fake.Runs[0][10], "--auditions", Path.Combine(folder, "Auditions")],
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
                ["imitate", PatchView.TestImitatePath, "--out", second, "--force", "--engine", "best", "--seed", "2", "--threads", fake.Runs[1][10], "--auditions", Path.Combine(folder, "Auditions")],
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
                fake.Runs[0].Skip(11).SkipLast(2));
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

    /// <summary>Only the settings of the engine under the cursor are tabbed
    /// to: FM passes over the additive ones, and additive over tone
    /// matching and the room.</summary>
    [Fact]
    public void OnlyTheChosenEnginesSettingsAreShown()
    {
        var folder = ImitateFolderForTest() + "-shown";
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
            ui.Press("down");
            ui.Press("down");
            ui.Press("down");
            ui.Expect("FM: the classic FM kit");
            for (var i = 0; i < 4; i++)
                ui.Press("tab");
            ui.Expect("Match its tone through time, all but additive check box checked");
            ui.Press("tab");
            ui.Expect("Room reverb on the synth engines check box checked");
            ui.Press("tab");
            ui.Expect("Pick one instrument from it first check box not checked");
            ui.Press("tab");
            ui.Expect("Reset settings button");
            ui.Press("shift+tab");
            ui.Press("shift+tab");
            ui.Press("shift+tab");
            ui.Press("shift+tab");
            ui.Press("shift+tab");
            ui.Press("shift+tab");
            ui.Press("shift+tab");
            ui.Press("up");
            ui.Press("up");
            ui.Expect("Additive: its own partials, each following its level and pitch through time");
            for (var i = 0; i < 5; i++)
                ui.Press("tab");
            ui.Expect("Keep its tone colour in place at other keys check box checked");
            ui.Press("tab");
            ui.Expect("Loop or fade on past the recording's end check box checked");
            ui.Press("tab");
            ui.Expect("Pick one instrument from it first check box not checked");
        }
        finally
        {
            PatchView.TestImitatePath = null;
            PatchView.TestImitateFolder = null;
            CalmSynthProgram.TestCommandLine = null;
            Directory.Delete(folder, recursive: true);
        }
    }

    /// <summary>The last modelling setting, unchecked, keeps a struck
    /// sound's harmonics as recorded at every key, and is remembered.</summary>
    [Fact]
    public void TheRegisterCanBeLeftOut()
    {
        var folder = ImitateFolderForTest() + "-register";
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
            for (var i = 0; i < 10; i++)
                ui.Press("tab");
            ui.Expect("Use NSynth table for timbre accuracy check box checked");
            ui.Press("space");
            ui.Press("enter");
            ui.Expect("Modelling bell.wav.", "Bass tree view osc 1 (6)");
            Assert.Equal(["--no-register"], fake.Runs[0].Skip(11).SkipLast(2));
            var settings = ui.Shell.Settings.Get("calmsynth", CalmSynthJsonContext.Default.CalmSynthSettings);
            Assert.False(settings.ImitateRegister);
        }
        finally
        {
            PatchView.TestImitatePath = null;
            PatchView.TestImitateFolder = null;
            CalmSynthProgram.TestCommandLine = null;
            Directory.Delete(folder, recursive: true);
        }
    }

    /// <summary>What each engine made is heard as the cursor comes onto it,
    /// from the file the command line kept, with nothing loaded; Space plays
    /// it again, and Enter opens the one chosen.</summary>
    [Fact]
    public void WhatEachEngineMadeIsAuditionedAndTheOneChosenOpened()
    {
        var folder = ImitateFolderForTest() + "-audition";
        Directory.CreateDirectory(folder);
        PatchView.TestImitatePath = Path.Combine(folder, "blaster.wav");
        PatchView.TestImitateFolder = folder;
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var decoded = new System.Collections.Concurrent.ConcurrentQueue<string>();
        var link = new FakeLink();
        using var ui = new ShellTestUi(CalmSynthProgram.Create(() => link, decode: path =>
        {
            decoded.Enqueue(path);
            return new Srui.Audio.DecodedAudio([path.EndsWith("noise.wav", StringComparison.Ordinal) ? 0.25f : 0.5f], 1, 44_100);
        }));
        try
        {
            ui.Spawn(CalmSynthProgram.ProgramName);
            link.Heard.Enqueue(new LinkEvent.Arrived(1, new Hello(Framing.Version, "CalmSynth", "0.1.0", "a", "Bass", [new Kind("lfo", "LFO", ["modulators"], "An LFO.")])));
            link.Heard.Enqueue(new LinkEvent.Patched(1, new PatchMessage(1, ThePatch())));
            ui.Wait(50);
            ui.Drain();
            ui.Press("ctrl+shift+i");
            ui.Expect("No notes to choose from yet; Import sample to model a jingle with Sequence first.", "Bass tree view lfo 1 (6)");
            ui.Drain();
            Palette(ui, "audition models");
            ui.Expect("Nothing to audition yet; Import sample to model with Best of all first.", "Bass tree view lfo 1 (6)");
            ui.Drain();
            Palette(ui, "import sample to model");
            ui.Press("enter");
            var patch = Path.Combine(folder, "blaster.calmsynth");
            string Wav(string engine) => Path.Combine(folder, $"blaster {engine}.wav");
            string Line(string engine, double db) => "Audition: " + System.Text.Json.JsonSerializer.Serialize(new
            {
                engine, db, key = "C 4", patch = Path.Combine(folder, $"blaster {engine}.calmsynth"), wav = Wav(engine), said = new[] { $"Made by {engine}." },
            });
            fake.Lines.Enqueue("It has 2 notes: the sequence engine gives each a key of its own.");
            fake.Lines.Enqueue("It is very close: 2.9 dB apart on average, band by band and moment by moment.");
            fake.Lines.Enqueue("Audition: " + System.Text.Json.JsonSerializer.Serialize(new { engine = "recording", wav = Wav("recording") }));
            fake.Lines.Enqueue(Line("layers", 2.93));
            fake.Lines.Enqueue(Line("noise", 3.5));
            foreach (var (note, key, pitch) in new[] { (1, "C 4", (string?)null), (2, "C#4", "B 2") })
                fake.Lines.Enqueue("Note: " + System.Text.Json.JsonSerializer.Serialize(new { note, key, pitch, hertz = pitch is null ? (double?)null : 122.5, wav = Wav($"note {note}") }));
            File.WriteAllText(patch, "{}");
            fake.Ended = true;
            ui.Until(() => link.Sent.Any(command => command is LoadPatch), "the model opened");
            ui.Expect("Modelled blaster.wav. It has 2 notes: the sequence engine gives each a key of its own. It is very close: 2.9 dB apart on average, band by band and moment by moment. 2 models to audition, Ctrl+Shift+A. Make an instrument from a note, Ctrl+Shift+I.");
            ui.Drain();
            Assert.Equal(new LoadPatch(patch), link.Sent[^1]);
            int Plays() => link.Sent.Count(command => command is PreviewSample);
            ui.Press("ctrl+shift+a");
            ui.Expect("Auditions of blaster.wav list Layers, 2.9 dB apart, plays as recorded at C4");
            ui.Until(() => Plays() == 1, "the nearest played");
            ui.Press("down");
            ui.Expect("Noise, 3.5 dB apart, plays as recorded at C4");
            ui.Until(() => Plays() == 2, "the next played");
            ui.Press("space");
            ui.Until(() => Plays() == 3, "played again");
            ui.Press("up");
            ui.Until(() => Plays() == 4, "the nearest played again");
            // Each decoded once, and no patch loaded to hear any.
            Assert.Equal([Wav("layers"), Wav("noise")], decoded);
            ui.Press("home");
            ui.Drain();
            ui.Press("enter");
            ui.Expect("That is the recording; choose a model to open.");
            ui.Press("end");
            ui.Press("enter");
            ui.Wait(50);
            Assert.Equal(new LoadPatch(Path.Combine(folder, "blaster noise.calmsynth")), link.Sent.OfType<LoadPatch>().Last());
            Assert.Contains(link.Sent, command => command is StopPreview);
            // A sequence's notes are heard the same way, and the one chosen modelled by additive.
            ui.Drain();
            var before = Plays();
            ui.Press("ctrl+shift+i");
            ui.Expect("Notes of blaster.wav list Note 1, no pitch, on C4 in the sequence");
            ui.Until(() => Plays() == before + 1, "the first note played");
            ui.Press("down");
            ui.Expect("Note 2, about B2, on C#4 in the sequence");
            ui.Until(() => Plays() == before + 2, "the second note played");
            fake.Ended = false;
            ui.Press("enter");
            ui.Until(() => fake.Runs.Count == 2, "the note modelled");
            Assert.Equal(["imitate", Wav("note 2"), "--out", Path.Combine(folder, "blaster note 2 additive.calmsynth"), "--force", "--engine", "additive"], fake.Runs[1].Take(7));
            Assert.Equal(["--tuned", "122.5", "--sustain"], fake.Runs[1].TakeLast(3));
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

    /// <summary>Pick one instrument from it first: the recording is taken
    /// apart, each part heard as the cursor comes onto it, and the one chosen
    /// modelled by the engine chosen.</summary>
    [Fact]
    public void AnInstrumentPickedFromARecordingIsModelledByItself()
    {
        var folder = ImitateFolderForTest() + "-parts";
        Directory.CreateDirectory(folder);
        PatchView.TestImitatePath = Path.Combine(folder, "jingle.wav");
        PatchView.TestImitateFolder = folder;
        var fake = new FakeCommandLine();
        CalmSynthProgram.TestCommandLine = fake;
        var link = new FakeLink();
        using var ui = new ShellTestUi(CalmSynthProgram.Create(() => link, decode: path => new Srui.Audio.DecodedAudio([0.5f], 1, 44_100)));
        try
        {
            ui.Spawn(CalmSynthProgram.ProgramName);
            link.Heard.Enqueue(new LinkEvent.Arrived(1, new Hello(Framing.Version, "CalmSynth", "0.1.0", "a", "Bass", [new Kind("lfo", "LFO", ["modulators"], "An LFO.")])));
            link.Heard.Enqueue(new LinkEvent.Patched(1, new PatchMessage(1, ThePatch())));
            ui.Wait(50);
            ui.Drain();
            Palette(ui, "import sample to model");
            for (var i = 0; i < 9; i++)
                ui.Press("tab");
            ui.Expect("Pick one instrument from it first check box not checked");
            ui.Press("space");
            ui.Press("enter");
            ui.Expect("Finding the instruments in jingle.wav.", "Bass tree view lfo 1 (6)");
            var parts = Path.Combine(folder, "Parts", "jingle");
            Assert.Equal(["separate", PatchView.TestImitatePath, "--out", parts, "--threads"], fake.Runs[0].Take(5));
            string Wav(string name) => Path.Combine(parts, $"jingle {name}.wav");
            string Line(int part, string name, string said) => "Part: " + System.Text.Json.JsonSerializer.Serialize(new { part, name, said, share = 0.4, wav = Wav(name.ToLowerInvariant()) });
            fake.Lines.Enqueue("Finding its notes.");
            fake.Lines.Enqueue(Line(1, "Bass", "Bass, C2 to G2, 14 notes, 40 percent of the sound"));
            fake.Lines.Enqueue(Line(2, "Lead", "Lead, C5 to C6, 16 notes, 20 percent of the sound"));
            fake.Lines.Enqueue(Line(3, "Everything else", "Everything else, 5 percent of the sound"));
            fake.Lines.Enqueue("2 instruments found in jingle.wav.");
            fake.Ended = true;
            int Plays() => link.Sent.Count(command => command is PreviewSample);
            ui.Wait(50);
            ui.Expect("2 instruments in jingle.wav list Bass, C2 to G2, 14 notes, 40 percent of the sound");
            ui.Until(() => Plays() == 1, "the bass played");
            ui.Press("down");
            ui.Expect("Lead, C5 to C6, 16 notes, 20 percent of the sound");
            ui.Until(() => Plays() == 2, "the lead played");
            ui.Press("home");
            ui.Expect("Whole recording");
            ui.Press("down");
            ui.Press("down");
            fake.Ended = false;
            ui.Press("enter");
            ui.Until(() => fake.Runs.Count == 2, "the lead modelled");
            Assert.Equal(["imitate", Wav("lead"), "--out", Path.Combine(folder, "jingle lead.calmsynth"), "--force", "--engine", "best"], fake.Runs[1].Take(7));
            var settings = ui.Shell.Settings.Get("calmsynth", CalmSynthJsonContext.Default.CalmSynthSettings);
            Assert.True(settings.ImitatePickPart);
        }
        finally
        {
            PatchView.TestImitatePath = null;
            PatchView.TestImitateFolder = null;
            CalmSynthProgram.TestCommandLine = null;
            Directory.Delete(folder, recursive: true);
        }
    }
}
