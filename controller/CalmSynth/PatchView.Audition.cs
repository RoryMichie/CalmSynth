using System.Globalization;
using System.Text.Json;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>Audition models (docs/controller/dialogs.md, section 14): what
/// every engine made of the last recording modelled, one after another
/// beside the recording, each heard as the cursor comes onto it. The command
/// line kept what each played as it judged them (`imitate --auditions`), so
/// nothing is rendered or loaded to hear one.</summary>
internal sealed partial class PatchView
{
    /// <summary>One thing to hear: the recording, which has no patch, or an
    /// engine's model of it.</summary>
    private sealed record Audition(string Engine, double Db, string Key, string? Patch, string Wav, IReadOnlyList<string> Found)
    {
        public string Said => Patch is null
            ? "Recording, the original"
            : $"{Name}, {Db.ToString("0.0", CultureInfo.InvariantCulture)} dB apart, plays as recorded at {Key}";

        /// <summary>The engine's name as the list of engines has it, before
        /// its colon.</summary>
        public string Name =>
            ImitateEngines.FirstOrDefault(engine => engine.Engine == Engine).Said?.Split(':')[0] ?? Engine;
    }

    private const string AuditionLine = "Audition: ";
    private const string NoteLine = "Note: ";

    /// <summary>One note of a sequence, by itself: which it is, the key that
    /// plays it there, its pitch where it has one, and its sound.</summary>
    private sealed record SequenceNote(int Number, string Key, string? Pitch, double? Hertz, string Wav)
    {
        public string Said => $"Note {Number}, {(Pitch is null ? "no pitch" : $"about {Pitch}")}, on {Key} in the sequence";
    }

    /// <summary>The last sequence's recording and its notes.</summary>
    private (string Name, List<SequenceNote> Each)? _notes;

    private static List<SequenceNote> ReadNotes(IEnumerable<string> lines)
    {
        var found = new List<SequenceNote>();
        foreach (var line in lines)
        {
            if (!line.StartsWith(NoteLine, StringComparison.Ordinal))
                continue;
            try
            {
                using var json = JsonDocument.Parse(line[NoteLine.Length..]);
                var root = json.RootElement;
                string? Key(string name) => root.GetProperty(name).GetString()?.Replace(" ", "", StringComparison.Ordinal);
                found.Add(new SequenceNote(root.GetProperty("note").GetInt32(), Key("key") ?? "", Key("pitch"), root.GetProperty("hertz") is { ValueKind: JsonValueKind.Number } hertz ? hertz.GetDouble() : null, root.GetProperty("wav").GetString() ?? ""));
            }
            catch (Exception error) when (error is JsonException or InvalidOperationException or KeyNotFoundException)
            {
                // As an audition's line.
            }
        }
        return found;
    }

    /// <summary>The list of a sequence's notes, each heard by itself as an
    /// audition is; Enter models the one chosen as an instrument of its own,
    /// by additive, for every key and for chords.</summary>
    private void InstrumentFromNote()
    {
        if (_imitating is not null)
        {
            App.Announce("Still modelling; wait for it.");
            return;
        }
        if (_notes is not var (name, each))
        {
            App.Announce("No notes to choose from yet; Import sample to model a jingle with Sequence first.");
            return;
        }
        var dialog = app.OpenDialog();
        var list = new ListBox(dialog, $"Notes of {name}", [.. each.Select(note => note.Said)], activateItems: true);
        var sustain = new CheckBox(dialog, "Sustain while a key is held", Settings.ImitateNoteSustain ?? true);
        Hearing(dialog, list, [.. each.Select(note => note.Wav)]);
        list.Activated += () =>
        {
            var chosen = each[Math.Clamp(list.SelectedIndex, 0, each.Count - 1)];
            Settings.ImitateNoteSustain = sustain.Checked;
            var note = new List<string>();
            if (chosen.Hertz is { } hertz)
                note.AddRange(["--tuned", hertz.ToString(CultureInfo.InvariantCulture)]);
            if (sustain.Checked)
                note.Add("--sustain");
            dialog.Close();
            AfterClosing(() => Imitate(chosen.Wav, Array.FindIndex(ImitateEngines, engine => engine.Engine == "additive"), 1, note));
        };
    }

    /// <summary>Has a list play the sound of what the cursor is on, from
    /// when it opens: Space again, Ctrl+Up and Ctrl+Down louder and
    /// quieter.</summary>
    private void Hearing(Dialog dialog, ListBox list, IReadOnlyList<string> wavs)
    {
        var heard = new AuditionPlayer(this, wavs);
        list.BindKey(KeyCombo.Plain(Key.Space), KeyPhase.Press, () => heard.Play(list.SelectedIndex));
        list.BindKey(KeyCombo.WithCtrl(Key.Up), KeyPhase.Press, () => heard.Louder(1));
        list.BindKey(KeyCombo.WithCtrl(Key.Down), KeyPhase.Press, () => heard.Louder(-1));
        list.Changed += () => heard.Play(list.SelectedIndex);
        dialog.Closed += heard.Stop;
        list.Focus();
        dialog.AnnounceOpened();
        heard.Play(list.SelectedIndex);
    }

    /// <summary>The last recording's name and what there is to hear of it,
    /// the recording first and then the models, the nearest first.</summary>
    private (string Name, List<Audition> Each)? _auditions;

    /// <summary>What `imitate` said there is to hear, from its lines.</summary>
    private static List<Audition> ReadAuditions(IEnumerable<string> lines)
    {
        var found = new List<Audition>();
        foreach (var line in lines)
        {
            if (!line.StartsWith(AuditionLine, StringComparison.Ordinal))
                continue;
            try
            {
                using var json = JsonDocument.Parse(line[AuditionLine.Length..]);
                var root = json.RootElement;
                string? Text(string name) => root.TryGetProperty(name, out var value) ? value.GetString() : null;
                if (Text("engine") is not { } engine || Text("wav") is not { } wav)
                    continue;
                found.Add(new Audition(
                    engine,
                    root.TryGetProperty("db", out var db) ? db.GetDouble() : 0,
                    (Text("key") ?? "").Replace(" ", "", StringComparison.Ordinal),
                    Text("patch"),
                    wav,
                    root.TryGetProperty("said", out var said) ? [.. said.EnumerateArray().Select(l => l.GetString() ?? "")] : []));
            }
            catch (Exception error) when (error is JsonException or InvalidOperationException)
            {
                // A line this controller does not read is one thing fewer to hear.
            }
        }
        return found;
    }

    /// <summary>The list of what there is to hear. Up and Down play each,
    /// Space plays it again, Ctrl+Up and Ctrl+Down are louder and quieter,
    /// Enter opens the model, asked first over unsaved changes.</summary>
    private void AuditionModels()
    {
        if (_imitating is not null)
        {
            App.Announce("Still modelling; wait for it.");
            return;
        }
        if (_auditions is not var (name, each))
        {
            App.Announce("Nothing to audition yet; Import sample to model with Best of all first.");
            return;
        }
        var dialog = app.OpenDialog();
        var list = new ListBox(dialog, $"Auditions of {name}", [.. each.Select(audition => audition.Said)], activateItems: true)
        {
            // On the nearest model, the recording above it.
            SelectedIndex = Math.Min(1, each.Count - 1),
        };
        Hearing(dialog, list, [.. each.Select(audition => audition.Wav)]);
        list.Activated += () =>
        {
            var chosen = each[Math.Clamp(list.SelectedIndex, 0, each.Count - 1)];
            if (chosen.Patch is not { } patch)
            {
                App.Announce("That is the recording; choose a model to open.");
                return;
            }
            dialog.Close();
            _model = (name, patch);
            _report = ImitateReport($"{chosen.Name} model of {name}", chosen.Found);
            AfterClosing(OpenModel);
        };
    }

    /// <summary>Plays auditions through the instance, as a sample's preview
    /// is played: each file decoded once, on another thread, and kept while
    /// the list is open.</summary>
    private sealed class AuditionPlayer(PatchView view, IReadOnlyList<string> wavs)
    {
        private readonly Dictionary<int, (double Rate, uint Channels, string Data)?> _ready = [];
        private readonly HashSet<int> _decoding = [];
        private int? _wanted;
        private bool _closed;

        /// <summary>The preview's level, but heard where that is off: a list
        /// opened to listen to is not silent.</summary>
        private int _level = view.Settings.PreviewLevel is > 0 and var set && set < PreviewLevels.Length ? set : PreviewLevels.Length - 1;

        public void Play(int index)
        {
            if (_closed || index < 0 || index >= wavs.Count)
                return;
            _wanted = index;
            if (_ready.TryGetValue(index, out var audio))
            {
                Send(audio);
                return;
            }
            // What was sounding stops now and not when this has decoded.
            view.SendUnheard(new StopPreview());
            if (!_decoding.Add(index))
                return;
            var wav = wavs[index];
            Task.Run(() =>
            {
                (double Rate, uint Channels, string Data)? audio = null;
                try
                {
                    audio = Samples.Preview(view.DecodeFile(wav));
                }
                catch (Exception error) when (error is Srui.Audio.AudioException or IOException or UnauthorizedAccessException)
                {
                }
                view._decoded.Enqueue(() =>
                {
                    _ready[index] = audio;
                    if (!_closed && _wanted == index)
                        Send(audio);
                });
            });
        }

        private void Send((double Rate, uint Channels, string Data)? audio)
        {
            if (audio is var (rate, channels, data))
                view.SendUnheard(new PreviewSample(rate, channels, data, PreviewLevels[_level].Gain));
            else
                view.Say("It could not be read.");
        }

        public void Louder(int by)
        {
            _level = Math.Clamp(_level + by, 1, PreviewLevels.Length - 1);
            view.Settings.PreviewLevel = _level;
            view.Say($"Preview {PreviewLevels[_level].Name}");
            view.SendUnheard(new SetPreviewGain(PreviewLevels[_level].Gain));
        }

        public void Stop()
        {
            _closed = true;
            view.SendUnheard(new StopPreview());
        }
    }
}
