using System.Globalization;
using System.Text;
using System.Text.Json;
using Lightspeed.Core;
using Lightspeed.Files;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>Import sample to model (docs/controller/dialogs.md, section
/// 14): a recording chosen in the file browser, imitated by the command
/// line's `imitate` (docs/cli/imitate.md), whose patch then replaces this
/// one, or waits for Open model where this one is unsaved. What the command
/// line found is the report, shown by Show report.</summary>
internal sealed partial class PatchView
{
    /// <summary>For the tests, which have no file browser: the recording
    /// Import sample to model takes, without asking.</summary>
    internal static string? TestImitatePath;

    /// <summary>For the tests: where the imitation is written, in place of
    /// the player's own folder of them.</summary>
    internal static string? TestImitateFolder;

    /// <summary>The recordings `imitate` reads, by extension.</summary>
    internal static readonly HashSet<string> ImitateExtensions = new(StringComparer.OrdinalIgnoreCase)
    {
        ".wav", ".wave", ".aif", ".aiff", ".aifc", ".flac", ".mp3", ".mp2", ".ogg", ".oga", ".opus", ".webm", ".m4a", ".caf",
    };

    /// <summary>The threads an imitation plays its patches on: two thirds of
    /// the processors. Playing patches gains little from a core's second
    /// thread, and past about that many they slow one another more than they
    /// add.</summary>
    internal static int ImitateThreads => Math.Max(1, Environment.ProcessorCount * 2 / 3);

    /// <summary>The imitation running: the job, the recording's name, the
    /// patch it writes, and what it has said.</summary>
    private (IJob Job, string Name, string Patch, StringBuilder Said)? _imitating;

    /// <summary>What plays an imitation: the words the list says, the
    /// command line's name for it, and the short name a patch file takes
    /// after the recording's.</summary>
    internal static readonly (string Said, string Engine, string Short)[] ImitateEngines =
    [
        ("Best of all: each tried, the nearest kept", "best", ""),
        ("Additive: its own partials, each following its level and pitch through time", "additive", "additive"),
        ("Physical models: mallet, bow, breath", "physical", "physical"),
        ("FM: the classic FM kit", "fm", "FM"),
        ("Analog: basic waves through a filter", "analog", "analog"),
        ("Wavetable: a wavetable of its harmonics, for a sound of one pitch", "wavetable", "wavetable"),
        ("Noise: white noise shaped by its spectrum, for wind, fire, whooshes, and blasts", "noise", "noise"),
        ("Sound script kit: the nearest blueprint, a rough sketch of a sound effect", "kit", "kit"),
        ("Layers: an oscillator to each tone that moves and another engine for the rest, for blasters, zaps, and chirps", "layers", "layers"),
        ("Sequence: each note of a jingle on a key of its own, and all of them in a sequencer", "sequence", "sequence"),
    ];

    /// <summary>The last recording modelled, by which engine, and which
    /// version; Remodel again makes the next version of it.</summary>
    private (string Recording, int Engine, int Seed, IReadOnlyList<string> Note)? _lastImitation;

    /// <summary>The last model made: its recording's name and its patch,
    /// which Open model opens.</summary>
    private (string Name, string Patch)? _model;

    private void AddImitateCommands(CommandSet commands)
    {
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Import sample to model",
            Category = "Patch",
            Execute = ImportSampleToModel,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Remodel again",
            Category = "Patch",
            Execute = RemodelAgain,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Open model",
            Category = "Patch",
            Execute = OpenModel,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Audition models",
            Category = "Patch",
            Binding = KeyCombo.CtrlShift(Key.Char('a')),
            Execute = AuditionModels,
        });
        commands.Add(new Lightspeed.Core.Command
        {
            Name = "Make an instrument from a note",
            Category = "Patch",
            Binding = KeyCombo.CtrlShift(Key.Char('i')),
            Execute = InstrumentFromNote,
        });
    }

    /// <summary>Asks for a recording, then what plays it, and models it.</summary>
    private void ImportSampleToModel()
    {
        if (_imitating is not null)
        {
            App.Announce("Still modelling; wait for it.");
            return;
        }
        if (TestImitatePath is { } test)
        {
            AskEngine(test);
            return;
        }
        if (Files is null)
        {
            App.Announce("Files cannot be browsed here.");
            return;
        }
        // The file under the cursor heard as a sampler's is, Ctrl+Up and
        // Ctrl+Down louder and quieter.
        var heard = new FilePreview(this, samples: true, kinds: ImitateExtensions);
        var start = Folder(Settings.ImitateFolder ?? Settings.SampleOpenFolder);
        var cursor = Settings.ImitateCursor;
        DirectoryPane? shown = null;
        Files.PushOpenFile(start, path =>
        {
            heard.Stop();
            // Where the dialog is left, for the next: on the file chosen, or where Escape found it.
            if (path is null)
            {
                if (shown is not null)
                {
                    Settings.ImitateFolder = shown.CurrentDirectory;
                    Settings.ImitateCursor = shown.SelectedItem is { } entry ? shown.FullPathOf(entry) : null;
                }
                return;
            }
            Settings.ImitateFolder = Path.GetDirectoryName(path);
            Settings.ImitateCursor = path;
            AfterClosing(() => AskEngine(path));
        }, configure: pane =>
        {
            shown = pane;
            if (cursor is not null && string.Equals(Path.GetDirectoryName(cursor), Path.TrimEndingDirectorySeparator(start), StringComparison.OrdinalIgnoreCase)
                && (File.Exists(cursor) || Directory.Exists(cursor)))
                pane.RevealPath(cursor);
            heard.Follow(pane);
        });
    }

    /// <summary>The engine list, at the one last chosen.</summary>
    private void AskEngine(string recording)
    {
        if (!ImitateExtensions.Contains(Path.GetExtension(recording)))
        {
            App.Announce($"{Path.GetFileName(recording)} is not a recording CalmSynth reads: WAV, AIFF, FLAC, MP3, Ogg, Opus, M4A, or CAF.");
            return;
        }
        var chosen = Math.Clamp(Settings.ImitateEngine ?? 0, 0, ImitateEngines.Length - 1);
        var dialog = app.OpenDialog();
        var engines = new ListBox(dialog, "Model with", [.. ImitateEngines.Select(engine => engine.Said)], activateItems: true)
        {
            SelectedIndex = chosen,
        };
        // Tab goes on from the list to the modelling settings, each kept
        // between runs; Enter anywhere models with them.
        _ = new Label(dialog, "Modelling settings");
        var kind = new ListBox(dialog, "Sound type", [.. ImitateKinds.Select(k => k.Said)])
        {
            SelectedIndex = Math.Clamp(Settings.ImitateKind ?? 0, 0, ImitateKinds.Length - 1),
        };
        var detail = new ListBox(dialog, "Detail", [.. ImitateDetails.Select(d => d.Said)])
        {
            SelectedIndex = Math.Clamp(Settings.ImitateDetail ?? 1, 0, ImitateDetails.Length - 1),
        };
        var effort = new ListBox(dialog, "Fitting effort", [.. ImitateEfforts.Select(e => e.Said)])
        {
            SelectedIndex = Math.Clamp(Settings.ImitateEffort ?? 1, 0, ImitateEfforts.Length - 1),
        };
        var length = new Slider(dialog, "Length follows pitch, additive", Settings.ImitateLengthFollowsPitch ?? 0, 0, 100, 5, 25, "%");
        var tone = new CheckBox(dialog, "Match its tone through time, all but additive", Settings.ImitateToneMatch ?? true);
        var formants = new CheckBox(dialog, "Keep its tone colour in place at other keys", Settings.ImitateFixedFormants ?? true);
        var loop = new CheckBox(dialog, "Loop or fade on past the recording's end", Settings.ImitateLoopPastEnd ?? true);
        var room = new CheckBox(dialog, "Room reverb on the synth engines", Settings.ImitateRoom ?? true);
        var pick = new CheckBox(dialog, "Pick one instrument from it first", Settings.ImitatePickPart ?? false);
        var register = new CheckBox(dialog, "Use NSynth table for timbre accuracy", Settings.ImitateRegister ?? true);
        var reset = new Button(dialog, "Reset settings");
        var model = new Button(dialog, "Model");
        void Keep()
        {
            Settings.ImitateEngine = engines.SelectedIndex;
            Settings.ImitateKind = kind.SelectedIndex;
            Settings.ImitateDetail = detail.SelectedIndex;
            Settings.ImitateEffort = effort.SelectedIndex;
            Settings.ImitateLengthFollowsPitch = length.Number;
            Settings.ImitateToneMatch = tone.Checked;
            Settings.ImitateFixedFormants = formants.Checked;
            Settings.ImitateLoopPastEnd = loop.Checked;
            Settings.ImitateRoom = room.Checked;
            Settings.ImitatePickPart = pick.Checked;
            Settings.ImitateRegister = register.Checked;
        }
        var started = false;
        void Start()
        {
            if (started)
                return;
            started = true;
            Keep();
            var picked = engines.SelectedIndex;
            dialog.Close();
            if (pick.Checked)
                Separate(recording, picked);
            else
                Imitate(recording, picked, 1);
        }
        reset.Activated += () =>
        {
            kind.SelectedIndex = 0;
            detail.SelectedIndex = 1;
            effort.SelectedIndex = 1;
            length.Number = 0;
            tone.Checked = formants.Checked = loop.Checked = room.Checked = true;
            pick.Checked = false;
            register.Checked = true;
            app.Announce("Settings reset.");
        };
        // Only the settings the engine under the cursor uses are in the tab
        // ring; the rest are kept as they are, hidden.
        void ShowFor()
        {
            var engine = ImitateEngines[Math.Clamp(engines.SelectedIndex, 0, ImitateEngines.Length - 1)].Engine;
            var additive = engine is "best" or "additive" or "layers";
            kind.Hidden = engine == "sequence";
            length.Hidden = formants.Hidden = loop.Hidden = register.Hidden = !additive;
            tone.Hidden = engine is not ("best" or "physical" or "fm" or "analog" or "wavetable" or "kit");
            room.Hidden = engine is "additive" or "sequence";
        }
        ShowFor();
        engines.Changed += ShowFor;
        engines.Activated += Start;
        model.Activated += Start;
        dialog.Closed += () =>
        {
            if (!started)
                Keep();
        };
        app.SetPrimary(model);
        engines.Focus();
        dialog.AnnounceOpened();
    }

    /// <summary>The modelling settings' lists: what each says, and what it
    /// adds to `imitate`.</summary>
    internal static readonly (string Said, string? Kind)[] ImitateKinds =
    [
        ("Guess", null),
        ("Struck or plucked", "struck"),
        ("Bowed", "bowed"),
        ("Blown", "blown"),
        ("Pure tone", "tone"),
    ];

    internal static readonly (string Said, int Modes)[] ImitateDetails =
    [
        ("Light: fewer partials, less CPU", 32),
        ("Normal", 64),
        ("Fine: more partials", 128),
        ("Finest: the most partials, the most CPU", 256),
    ];

    internal static readonly (string Said, int Budget)[] ImitateEfforts =
    [
        ("Quick", 100),
        ("Normal", 300),
        ("Thorough: slower", 800),
    ];

    /// <summary>What the modelling settings add to `imitate`: only what is
    /// not its own default.</summary>
    private List<string> ImitateSettingArguments()
    {
        var arguments = new List<string>();
        var kind = ImitateKinds[Math.Clamp(Settings.ImitateKind ?? 0, 0, ImitateKinds.Length - 1)].Kind;
        if (kind is not null)
            arguments.AddRange(["--kind", kind]);
        var modes = ImitateDetails[Math.Clamp(Settings.ImitateDetail ?? 1, 0, ImitateDetails.Length - 1)].Modes;
        if (modes != 64)
            arguments.AddRange(["--modes", modes.ToString(CultureInfo.InvariantCulture)]);
        var budget = ImitateEfforts[Math.Clamp(Settings.ImitateEffort ?? 1, 0, ImitateEfforts.Length - 1)].Budget;
        if (budget != 300)
            arguments.AddRange(["--budget", budget.ToString(CultureInfo.InvariantCulture)]);
        var length = Math.Clamp(Settings.ImitateLengthFollowsPitch ?? 0, 0, 100);
        if (length > 0)
            arguments.AddRange(["--length-follows-pitch", (length / 100).ToString("0.##", CultureInfo.InvariantCulture)]);
        if (Settings.ImitateToneMatch == false)
            arguments.Add("--no-tone-match");
        if (Settings.ImitateFixedFormants == false)
            arguments.Add("--formants-move");
        if (Settings.ImitateLoopPastEnd == false)
            arguments.Add("--no-loop");
        if (Settings.ImitateRoom == false)
            arguments.Add("--no-room");
        if (Settings.ImitateRegister == false)
            arguments.Add("--no-register");
        return arguments;
    }

    /// <summary>The last recording again, by the same engine, as another
    /// version: each press a new seed, and a new patch beside the last.</summary>
    private void RemodelAgain()
    {
        if (_imitating is not null)
        {
            App.Announce("Still modelling; wait for it.");
            return;
        }
        if (_lastImitation is not var (recording, engine, seed, note))
        {
            App.Announce("Nothing modelled yet; Import sample to model first.");
            return;
        }
        Imitate(recording, engine, seed + 1, note);
    }

    /// <summary>Where imitations are written, one patch file a recording,
    /// kept so that the player can open one again.</summary>
    private static string ImitateFolder() =>
        TestImitateFolder
        ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "CalmSynth", "Imitations");

    /// <summary>Runs `imitate` on the recording; the patch replaces this
    /// one when it ends, on the ticker.</summary>
    /// <remarks><paramref name="note"/> is what else to ask for a
    /// sequence's note: its pitch, and that it goes on while held.</remarks>
    private void Imitate(string recording, int engine, int seed, IReadOnlyList<string>? note = null)
    {
        var name = Path.GetFileName(recording);
        var runner = CommandLine;
        if (runner is null)
        {
            if (Fitting.FindCommandLine(Settings.CommandLine) is not { } exe)
            {
                App.Announce("calmsynth.exe is not found.");
                return;
            }
            runner = new ProcessCommandLine(exe);
        }
        string patch;
        try
        {
            var folder = ImitateFolder();
            Directory.CreateDirectory(folder);
            var stem = Path.GetFileNameWithoutExtension(recording);
            if (ImitateEngines[engine].Short is { Length: > 0 } engineName)
                stem += " " + engineName;
            if (seed > 1)
                stem += " " + seed.ToString(CultureInfo.InvariantCulture);
            patch = Path.Combine(folder, stem + Extension);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            App.Announce($"The folder for imitations could not be made: {error.Message}");
            return;
        }
        IJob job;
        try
        {
            job = runner.Run(
            [
                "imitate", recording, "--out", patch, "--force",
                "--engine", ImitateEngines[engine].Engine,
                "--seed", seed.ToString(CultureInfo.InvariantCulture),
                "--threads", ImitateThreads.ToString(CultureInfo.InvariantCulture),
                .. ImitateSettingArguments(),
                // Best's others are kept, to be heard beside the nearest, and
                // a sequence's notes, to make instruments of.
                .. ImitateEngines[engine].Engine is "best" or "sequence"
                    ? ["--auditions", Path.Combine(ImitateFolder(), "Auditions")]
                    : Array.Empty<string>(),
                .. note ?? [],
            ]);
        }
        catch (Exception error) when (error is IOException or System.ComponentModel.Win32Exception or InvalidOperationException)
        {
            App.Announce($"The command line did not start: {error.Message}");
            return;
        }
        _imitating = (job, name, patch, new StringBuilder());
        _lastImitation = (recording, engine, seed, note ?? []);
        App.Announce(seed > 1 ? $"Modelling {name} again, version {seed}." : $"Modelling {name}.");
    }

    /// <summary>Takes up what the imitation has said, on the ticker; when
    /// it ends well, opens its patch in place of this one, unless this one
    /// is unsaved, and keeps what it said as the report.</summary>
    private void TakeImitation()
    {
        if (_imitating is not var (job, name, patch, said))
            return;
        while (job.TryRead(out var line))
            said.AppendLine(line);
        if (!job.Ended)
            return;
        _imitating = null;
        var failure = job.Failure;
        job.Dispose();
        if (failure is not null || !File.Exists(patch))
        {
            var why = (failure ?? "it made no patch").Split('\n')[0].Trim();
            App.Announce($"Not modelled: {why}");
            return;
        }
        // What it found, without its steps as it went.
        var all = said.ToString().Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
        var lines = all.Where(line => !IsImitateStep(line)).ToList();
        var auditions = ReadAuditions(all);
        var models = auditions.Count(audition => audition.Patch is not null);
        if (models > 1)
            _auditions = (name, auditions);
        var notes = ReadNotes(all);
        if (notes.Count > 0)
            _notes = (name, notes);
        _report = ImitateReport($"Model of {name}", lines);
        // The player may have gone on editing while it ran, and nothing
        // undoes a patch opened over theirs: unsaved, theirs is left, and
        // the model waits for Open model. No dialog asks here, as it would
        // open under whatever they were typing.
        _model = (name, patch);
        var waits = _unsaved;
        if (!waits)
            OpenModelNow(patch);
        var verdict = lines.FirstOrDefault(line => line.Contains(" apart on average", StringComparison.Ordinal));
        var kept = lines.FirstOrDefault(line => line.StartsWith("Kept ", StringComparison.Ordinal));
        var spoken = $"Modelled {name}.";
        if (kept is not null)
            spoken += " " + kept;
        // How many notes, and where they are: by sequence, the first thing to know of the patch.
        if (lines.FirstOrDefault(line => line.Contains(" notes were found in it, ", StringComparison.Ordinal)
                || (line.StartsWith("It has ", StringComparison.Ordinal) && line.Contains(" notes: ", StringComparison.Ordinal))) is { } found)
            spoken += " " + found;
        if (verdict is not null)
            spoken += " " + verdict;
        if (waits)
            spoken += " Your patch has unsaved changes, so it is still open; Open model opens the model.";
        if (models > 1)
            spoken += $" {models} models to audition, Ctrl+Shift+A.";
        if (notes.Count > 0)
            spoken += " Make an instrument from a note, Ctrl+Shift+I.";
        App.Announce(spoken);
    }

    private void OpenModelNow(string patch) =>
        _loading = SendAndGo(new LoadPatch(patch)) ? _requests : null;

    /// <summary>The last model made, in place of the patch, asked first
    /// over unsaved changes.</summary>
    private void OpenModel()
    {
        if (_model is not var (name, patch))
        {
            App.Announce("Nothing modelled yet; Import sample to model first.");
            return;
        }
        if (_unsaved)
            App.Confirm($"Open the model of {name}? Unsaved changes are lost.", () => AfterClosing(() => OpenModelNow(patch)));
        else
            OpenModelNow(patch);
    }

    /// <summary>Whether a line is one of `imitate`'s steps as it goes, not
    /// something it found.</summary>
    private static bool IsImitateStep(string line) =>
        line.StartsWith("Fitting", StringComparison.Ordinal) && !line.StartsWith("Fitting brought", StringComparison.Ordinal)
        || line is "Finding its modes." or "Measuring the patch against it." or "Listening for what the modes leave out."
        || line.StartsWith("Trying ", StringComparison.Ordinal)
        || line.StartsWith("Sweeping ", StringComparison.Ordinal)
        || line.StartsWith("Measuring ", StringComparison.Ordinal)
        || line == "Listening for what the partials leave out."
        || line is "Finding its notes." or "Taking its notes apart." or "Following what moves in it." or "Finding what plays the rest." or "Balancing its layers." or "Matching its tone through time."
        || line.StartsWith(AuditionLine, StringComparison.Ordinal)
        || line.StartsWith(NoteLine, StringComparison.Ordinal)
        || line.StartsWith("Made ", StringComparison.Ordinal);

    /// <summary>The lines as a report: a node to each.</summary>
    private static Report ImitateReport(string title, IReadOnlyList<string> lines)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream))
        {
            json.WriteStartArray();
            foreach (var line in lines)
            {
                json.WriteStartObject();
                json.WriteString("text", line);
                json.WriteStartArray("children");
                json.WriteEndArray();
                json.WriteEndObject();
            }
            json.WriteEndArray();
        }
        using var document = JsonDocument.Parse(stream.ToArray());
        return new Report(title, document.RootElement.Clone());
    }
}
