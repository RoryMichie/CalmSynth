using System.Globalization;
using System.Text.Json;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>Pick one instrument from it first (docs/controller/dialogs.md,
/// section 14): the recording taken apart by the command line's `separate`
/// (docs/cli/separate.md) into its bass, lead, chords, drums, and the rest,
/// each heard as the cursor comes onto it; the one chosen is modelled by the
/// engine chosen, as a recording of its own.</summary>
internal sealed partial class PatchView
{
    private const string PartLine = "Part: ";

    /// <summary>One instrument taken out: what the list says of it, and its
    /// sound.</summary>
    private sealed record SeparatedPart(string Name, string Said, string Wav);

    /// <summary>The recording being taken apart: the job, its path, the
    /// engine to model the part chosen with, and what it has said.</summary>
    private (IJob Job, string Recording, int Engine, List<string> Said)? _separating;

    /// <summary>Where a recording's parts are written: a folder of its own
    /// among the imitations, by its name.</summary>
    private static string PartsFolder(string recording) =>
        Path.Combine(ImitateFolder(), "Parts", Path.GetFileNameWithoutExtension(recording));

    /// <summary>Runs `separate` on the recording; the list of what it found
    /// opens when it ends, on the ticker.</summary>
    private void Separate(string recording, int engine)
    {
        if (_imitating is not null || _separating is not null)
        {
            App.Announce("Still modelling; wait for it.");
            return;
        }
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
        IJob job;
        try
        {
            job = runner.Run(
            [
                "separate", recording, "--out", PartsFolder(recording),
                "--threads", ImitateThreads.ToString(CultureInfo.InvariantCulture),
            ]);
        }
        catch (Exception error) when (error is IOException or System.ComponentModel.Win32Exception or InvalidOperationException)
        {
            App.Announce($"The command line did not start: {error.Message}");
            return;
        }
        _separating = (job, recording, engine, []);
        App.Announce($"Finding the instruments in {Path.GetFileName(recording)}.");
    }

    /// <summary>What `separate` said it found, from its lines.</summary>
    private static List<SeparatedPart> ReadParts(IEnumerable<string> lines)
    {
        var found = new List<SeparatedPart>();
        foreach (var line in lines)
        {
            if (!line.StartsWith(PartLine, StringComparison.Ordinal))
                continue;
            try
            {
                using var json = JsonDocument.Parse(line[PartLine.Length..]);
                var root = json.RootElement;
                if (root.GetProperty("name").GetString() is { } name
                    && root.GetProperty("said").GetString() is { } said
                    && root.GetProperty("wav").GetString() is { } wav)
                    found.Add(new SeparatedPart(name, said, wav));
            }
            catch (Exception error) when (error is JsonException or InvalidOperationException or KeyNotFoundException)
            {
                // A line this controller does not read is one part fewer to choose from.
            }
        }
        return found;
    }

    /// <summary>Takes up what `separate` has said, on the ticker; when it
    /// ends, lists the recording and what it found in it.</summary>
    private void TakeSeparation()
    {
        if (_separating is not var (job, recording, engine, said))
            return;
        while (job.TryRead(out var line))
            said.Add(line);
        if (!job.Ended)
            return;
        _separating = null;
        var failure = job.Failure;
        job.Dispose();
        var name = Path.GetFileName(recording);
        if (failure is not null)
        {
            App.Announce($"Not taken apart: {failure.Split('\n')[0].Trim()}");
            return;
        }
        var parts = ReadParts(said);
        if (parts.Count == 0)
        {
            App.Announce($"No instruments were found in {name}.");
            return;
        }
        PickPart(recording, engine, parts);
    }

    /// <summary>The list of the recording's parts, the whole recording first.
    /// Up and Down play each, Space plays it again, Ctrl+Up and Ctrl+Down are
    /// louder and quieter, and Enter models the one chosen.</summary>
    private void PickPart(string recording, int engine, List<SeparatedPart> parts)
    {
        var name = Path.GetFileName(recording);
        var all = new List<SeparatedPart> { new("Whole recording", "Whole recording", recording) };
        all.AddRange(parts);
        var instruments = parts.Count(part => part.Name != "Everything else");
        var dialog = app.OpenDialog();
        var list = new ListBox(dialog, $"{instruments} instrument{(instruments == 1 ? "" : "s")} in {name}", [.. all.Select(part => part.Said)], activateItems: true)
        {
            // On the first instrument, the whole recording above it.
            SelectedIndex = 1,
        };
        Hearing(dialog, list, [.. all.Select(part => part.Wav)]);
        list.Activated += () =>
        {
            var chosen = all[Math.Clamp(list.SelectedIndex, 0, all.Count - 1)];
            dialog.Close();
            AfterClosing(() => Imitate(chosen.Wav, engine, 1));
        };
    }
}
