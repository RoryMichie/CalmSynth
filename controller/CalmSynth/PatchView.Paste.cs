using Lightspeed.Files;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>Ctrl+V on anything but a copied module: the file on Lightspeed's file clipboard, copied in an
/// explorer tab, put where the cursor is: a wavetable, a filter or shaper
/// table, or a recording imported into one; a sample; a MIDI clip; a .ccm
/// file into a code module; and,
/// anywhere, a flow; and on a core module, such as the voice sum, what
/// replaces the whole patch: a patch, a Serum preset, or a DX7 voice, so that
/// nothing pasted on a module throws the patch away (Rory). One thing to
/// do with it is done at once; more are offered as a list, the cursor's
/// own first (Rory, 19 October 2026: so that Lightspeed's tabs and search
/// stand in for a sampler's file browser). A table or a sample, slow to
/// load, holds the reading until it is in, and leaves the cursor on its
/// line, as choosing it there does.</summary>
internal sealed partial class PatchView
{
    /// <summary>The clipboard pasted from: the one Lightspeed shares between
    /// its tabs, or a test's.</summary>
    internal FileClipboard Clipboard { get; set; } = FileClipboard.Shared;

    /// <summary>What a sample setting decodes, as the controller decodes
    /// whatever Lightspeed plays (Samples.cs).</summary>
    private static readonly HashSet<string> AudioExtensions =
        new(StringComparer.OrdinalIgnoreCase) { ".wav", ".flac", ".mp3", ".ogg", ".opus" };

    /// <summary>What a table loads, and what its import reads: the plugin
    /// reads WAV, and Serum's and Surge's tables.</summary>
    private static readonly HashSet<string> TableExtensions =
        new(StringComparer.OrdinalIgnoreCase) { ".wav", ".wt" };

    private void PasteFile()
    {
        if (Clipboard.IsEmpty)
        {
            app.Announce("Nothing on the file clipboard. Copy a file in an explorer tab.");
            return;
        }
        var path = Clipboard.Paths[0];
        if (!File.Exists(path))
        {
            app.Announce(Directory.Exists(path) ? $"{Path.GetFileName(path)} is a folder." : $"{Path.GetFileName(path)} is gone.");
            return;
        }
        var options = PasteOptions(path);
        var name = Path.GetFileName(path);
        if (options.Count == 0)
        {
            app.Announce(ReplacesPatch(Path.GetExtension(path))
                ? $"{name} replaces the patch: paste it on the voice sum or another core module."
                : $"Nothing here takes {name}.");
            return;
        }
        if (options.Count == 1)
        {
            options[0].Paste();
            return;
        }
        AskChoice($"Paste {name}", [.. options.Select(o => o.Label)], 0, picked => options[picked].Paste());
    }

    /// <summary>What the file can be here, the module under the cursor's
    /// first and then the patch's, each with what pasting it as that does.</summary>
    internal IReadOnlyList<(string Label, Action Paste)> PasteOptions(string path)
    {
        var options = new List<(string, Action)>();
        var extension = Path.GetExtension(path);
        if (Cursor is { } node && ModuleOf(node) is { } module)
        {
            if (TableExtensions.Contains(extension))
                foreach (var setting in module.Settings.Where(s => s.Value is TableValue))
                    options.Add((setting.Name == "table" ? "Wavetable" : $"Wavetable, {setting.Name}", () =>
                    {
                        settings.WavetableFolder = Path.GetDirectoryName(path);
                        SendFolders();
                        // Held until the table is in, and then on its line.
                        SendAndGo(setting.Name == "table"
                            ? new LoadWavetable(module.Id, path)
                            : new LoadTableInto(module.Id, setting.Name, path), SettingKey(module, setting));
                    }));
            // A filter or shaper table also takes a recording, cut into frames by its import.
            var table = TableModule(node);
            if (extension.Equals(".wav", StringComparison.OrdinalIgnoreCase)
                && _patch?.Modules.FirstOrDefault(m => m.Id == table) is { Kind: "filter table" or "shaper table" })
                options.Add(("Import recording into the table", () =>
                {
                    settings.SampleOpenFolder = Path.GetDirectoryName(path);
                    if (Send(new ReadTable(table, 1)))
                    {
                        _opening = (_requests, table);
                        _importing = path;
                    }
                }));
            if (AudioExtensions.Contains(extension))
                foreach (var setting in module.Settings)
                    if (setting.Value is SampleValue sample)
                        options.Add((module.Kind == "convolver" ? "Impulse response" : "Sample", () =>
                        {
                            settings.SampleOpenFolder = Path.GetDirectoryName(path);
                            OfferSampleFolder(path, () =>
                            {
                                // The reading is held from here until the sample is in, the
                                // cursor on its line by then, as when the sample is chosen there.
                                Decode(module.Id, path, fresh: !sample.Missing, asked: true);
                                if (_nodes.TryGetValue(SettingKey(module, setting), out var line))
                                    _tree?.SelectNode(line);
                            });
                        }));
            if (module.Kind == "DSP code" && extension.Equals(".ccm", StringComparison.OrdinalIgnoreCase))
                options.Add(("Code", () =>
                {
                    settings.CodeFolder = Path.GetDirectoryName(path);
                    SendAndGo(new LoadCode(module.Id, path), node.Key);
                }));
            if (module.Kind == "polyphonic sequencer" && IsMidi(extension))
                options.Add(("MIDI clip", () =>
                {
                    settings.ClipFolder = Path.GetDirectoryName(path);
                    Send(new ImportMidiClip(module.Id, path), node.Key);
                }));
        }
        if (extension.Equals(FlowExtension, StringComparison.OrdinalIgnoreCase))
            options.Add(("Insert flow", () => SendInsertFlow(path)));
        // What replaces the patch, on a core module alone.
        if (Cursor is { } at && ModuleOf(at) is { Core: false })
            return options;
        if (extension.Equals(Extension, StringComparison.OrdinalIgnoreCase))
            options.Add(("Open patch", () =>
            {
                Remember(path);
                settings.Browsed = path;
                settings.OpenFolder = settings.OpenCursor = null;
                _loading = SendAndGo(new LoadPatch(path)) ? _requests : null;
            }));
        if (extension.Equals(".fxp", StringComparison.OrdinalIgnoreCase))
            options.Add(("Import Serum, Surge or Electra preset", () => ImportSerumFrom(path)));
        if (IsDx7(path))
            options.Add(("Import DX7 sysex", () => ImportDx7From(path)));
        return options;
    }

    /// <summary>The key of a setting's line in the tree.</summary>
    private static string SettingKey(Module module, Setting setting) => $"m{module.Id}s{setting.Name}";

    private static bool ReplacesPatch(string extension) =>
        extension.Equals(Extension, StringComparison.OrdinalIgnoreCase)
        || extension.Equals(".fxp", StringComparison.OrdinalIgnoreCase)
        || extension.Equals(".syx", StringComparison.OrdinalIgnoreCase);

    private static bool IsMidi(string extension) =>
        extension.Equals(".mid", StringComparison.OrdinalIgnoreCase)
        || extension.Equals(".midi", StringComparison.OrdinalIgnoreCase);
}
