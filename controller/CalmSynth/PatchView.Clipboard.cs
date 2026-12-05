using System.Runtime.CompilerServices;
using System.Text.Json;
using Lightspeed.Files;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>Ctrl+C, Ctrl+X, and Ctrl+V on modules (Rory, 6 December 2026):
/// the plugin writes the module, as it is, to a patch file that is put on
/// Lightspeed's file clipboard, so that it pastes here, in another
/// instance, or, from an explorer tab, anywhere a file does. A cut module
/// stays where it is until it is pasted; within its instance it is then
/// moved, as a move drop moves it. A connection cut is held by the
/// controller alone, and pasting moves its end.</summary>
internal sealed partial class PatchView
{
    /// <summary>Where copied modules' files are written, a folder to each,
    /// so that each is named for its module.</summary>
    internal string ClipboardFolder { get; set; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "CalmSynth", "clipboard");

    /// <summary>How long a copied module's file is kept.</summary>
    private static readonly TimeSpan ClipKept = TimeSpan.FromDays(7);

    /// <summary>What was copied, or cut and not yet pasted: a module, with
    /// its file, or a connection cut, by its line's key. It lapses when the
    /// file clipboard changes, whatever was put there being newer.</summary>
    private sealed record Held(
        PatchView Source, IReadOnlyList<string> Clipboard, uint? Module, string? Connection, string Name, bool IsCut)
    {
        /// <summary>Of a module copied: it and the duplicates pasting it on
        /// itself has made, each of them itself to the next paste.</summary>
        public HashSet<uint> Selves { get; } = Module is { } copied ? [copied] : [];
    }

    private static readonly ConditionalWeakTable<FileClipboard, Held> Holding = [];

    private Held? Current => Holding.TryGetValue(Clipboard, out var held) && ReferenceEquals(held.Clipboard, Clipboard.Paths)
        ? held
        : null;

    private Held? Cut => Current is { IsCut: true } held ? held : null;

    /// <summary>A paste until its reply: what will be said of it, and, where
    /// it duplicates, what was copied.</summary>
    private (ulong Request, string Said, Held? Duplicating)? _pasting;

    /// <summary>A copy or cut until its file is written.</summary>
    private (ulong Request, string Path, Module Module, bool Cut)? _copying;

    /// <summary>A cut pasted, until its reply.</summary>
    private (ulong Request, Held Cut, bool RemoveAfter)? _pastingCut;

    private void CopyHere(bool cut)
    {
        if (Cursor is not { } node)
            return;
        var verb = cut ? "cut" : "copy";
        if (cut && node is { Part: Part.Connection, Link: not null } && !IsMeta(node))
        {
            Holding.AddOrUpdate(Clipboard, new Held(this, Clipboard.Paths, null, node.Key, "connection", true));
            app.Announce("Cut");
            return;
        }
        if (node.Part == Part.Connection || ModuleOf(node) is not { } module)
        {
            app.Announce(cut ? "Can only cut a module or a connection." : "Can only copy a module.");
            return;
        }
        if (module.Core)
        {
            app.Announce($"The {module.Name} can't be {(cut ? "cut" : "copied")}.");
            return;
        }
        string path;
        try
        {
            ForgetOldClips();
            var folder = Path.Combine(ClipboardFolder, Guid.NewGuid().ToString("N"));
            Directory.CreateDirectory(folder);
            var name = string.Concat(module.Name.Split(Path.GetInvalidFileNameChars())).Trim().TrimEnd('.');
            path = Path.Combine(folder, (name.Length > 0 ? name : "module") + Extension);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            app.Announce($"Could not {verb}: {error.Message}");
            return;
        }
        if (Send(new CopyModule(module.Id, path), node.Key))
            _copying = (_requests, path, module, cut);
    }

    private void ForgetOldClips()
    {
        if (!Directory.Exists(ClipboardFolder))
            return;
        foreach (var folder in Directory.GetDirectories(ClipboardFolder))
            if (DateTime.UtcNow - Directory.GetCreationTimeUtc(folder) > ClipKept)
                try
                {
                    Directory.Delete(folder, recursive: true);
                }
                catch (Exception error) when (error is IOException or UnauthorizedAccessException)
                {
                    // In use: left for another time.
                }
    }

    /// <summary>A copy's file written: onto the file clipboard.</summary>
    private bool CopyReplied(Reply reply)
    {
        if (_copying is not var (request, path, module, cut) || reply.Id != request)
            return false;
        _copying = null;
        Clipboard.SetCopy([path]);
        Holding.AddOrUpdate(Clipboard, new Held(this, Clipboard.Paths, module.Id, null, module.Name, cut));
        app.Announce(cut ? "Cut" : "Copy");
        return true;
    }

    /// <summary>A cut pasted: it is over, and a module cut from another
    /// instance now goes from it. Refused, it is still cut.</summary>
    private void CutPasted(Reply reply)
    {
        if (_pastingCut is not var (request, cut, removeAfter) || reply.Id != request)
            return;
        _pastingCut = null;
        if (reply.Error is not null)
            return;
        Holding.Remove(Clipboard);
        if (removeAfter && cut.Module is { } module)
            cut.Source.Send(new RemoveModule(module));
    }

    /// <summary>A paste answered: said, once it is done. One that only moves
    /// is said as its patch comes (SendSaying).</summary>
    private void Pasted(Reply reply)
    {
        if (_pasting is not var (request, said, duplicating) || reply.Id != request)
            return;
        _pasting = null;
        if (reply.Error is not null)
            return;
        if (reply.Made is { } made)
            duplicating?.Selves.Add(made);
        app.Announce(said);
    }

    private void PasteHere()
    {
        if (Cut is { Connection: { } key } connection)
        {
            PasteConnection(connection, key);
            return;
        }
        if (!Clipboard.IsEmpty && IsCopiedModule(Clipboard.Paths[0]))
            PasteModule(Clipboard.Paths[0]);
        else
            PasteFile();
    }

    private void PasteConnection(Held cut, string key)
    {
        if (Cursor is not { } node)
            return;
        if (!ReferenceEquals(cut.Source, this))
        {
            app.Announce("A connection is pasted only in the tree it was cut from.");
            return;
        }
        if (!_nodes.TryGetValue(key, out var from))
        {
            Holding.Remove(Clipboard);
            app.Announce("The cut connection has gone.");
            return;
        }
        var before = _requests;
        FinishMove(from, node);
        if (_requests == before)
            return;
        _pastingCut = (_requests, cut, false);
        if (_removing?.Request == _requests)
            _removing = (_requests, "Pasted");
    }

    /// <summary>What a paste says: where the module went, so that the rules
    /// of where it goes are learnt by ear (Rory, 6 December 2026).</summary>
    private string PastedWhere(Place place) => place switch
    {
        Between => "Pasted between",
        Leaving => "Pasted after",
        Beside => "Pasted beside",
        // Into a parameter, or an oscillator's copy FM, it modulates.
        Before before when _patch?.Modules.FirstOrDefault(m => m.Id == before.Module) is { } takes
                           && before.Port < takes.Inputs.Count
                           && takes.Inputs[(int)before.Port] is { Audio: false } or { Takes: not null } =>
            "Pasted as modulator",
        Before => "Pasted before",
        _ => "Pasted",
    };

    private static bool IsCopiedModule(string path)
    {
        if (!Path.GetExtension(path).Equals(Extension, StringComparison.OrdinalIgnoreCase) || !File.Exists(path))
            return false;
        try
        {
            using var stream = File.OpenRead(path);
            using var file = JsonDocument.Parse(stream);
            return file.RootElement.ValueKind == JsonValueKind.Object
                   && file.RootElement.TryGetProperty("copied", out _);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or JsonException)
        {
            return false;
        }
    }

    /// <summary>A copied module pasted where the cursor is: into a
    /// connection, before an input or an output's connections, and on a
    /// module before its first input for sound in use, or else, and always
    /// on one that makes sound, beside it; but one so pasted on itself is
    /// duplicated, with modulations of its own (Rory, 6 December 2026),
    /// where beside itself the two would be summed into its one.</summary>
    private void PasteModule(string path)
    {
        if (Cursor is not { } node)
            return;
        var module = ModuleOf(node);
        // What makes sound takes none in on its own line: its inputs for
        // sound are pasted into from their own lines.
        var sound = module is { MakesSound: true } ? null : module?.Inputs.Select((input, port) => (input, port))
            .Where(pair => pair.input.Audio && pair.input.Used).Select(pair => (int?)pair.port).FirstOrDefault();
        (Place? place, var why) = node switch
        {
            { Part: Part.Connection, Link.Modulation: not null } => (null, "Can't paste into a modulation."),
            _ when IsMeta(node) || node.Part is Part.MetaIn or Part.MetaOut => (null, "Can't paste into a meta connection."),
            { Part: Part.Connection, Link: { } link } => (new Between(link.Connection), ""),
            { Part: Part.Input or Part.Side } => (new Before(node.Module, node.Port), ""),
            { Part: Part.Output } => (new Leaving(node.Module, node.Port), ""),
            _ when module is null => ((Place?)null, "Nowhere to paste here."),
            _ when sound is { } port => (new Before(module.Id, (uint)port), ""),
            _ when module.Core => (null, $"Can't paste beside the {module.Name}."),
            _ => (new Beside(module.Id), ""),
        };
        if (place is null)
        {
            app.Announce(why);
            return;
        }
        if (place is Beside && node.Part != Part.Connection
            && Current is { IsCut: false, Module: not null } copy && copy.Clipboard[0] == path
            && copy.Source.InstanceName == InstanceName && copy.Selves.Contains(module!.Id))
        {
            if (SendAndGo(new Duplicate(module.Id)))
                _pasting = (_requests, PastedWhere(place), copy);
            return;
        }
        var cut = Cut is { Module: not null } held && held.Clipboard[0] == path ? held : null;
        var here = cut is not null && cut.Source.InstanceName == InstanceName;
        if (here)
        {
            var moving = _patch?.Modules.FirstOrDefault(m => m.Id == cut!.Module);
            if (moving is null)
            {
                // Deleted since it was cut: its file is pasted as a copy.
                (cut, here) = (null, false);
            }
            else if (module?.Id == moving.Id && node.Part != Part.Connection)
            {
                app.Announce($"That is {moving.Name}, which is cut.");
                return;
            }
            // Into the sound, a module with sound out is moved, keeping all that is its own.
            else if (moving.Outputs.Any(o => o.Audio)
                     && (place is Between
                         || place is Before into && _patch!.Modules.First(m => m.Id == into.Module) is var target
                         && target.Inputs[(int)into.Port].Audio))
            {
                if (SendSaying(new MoveModule(moving.Id, place), PastedWhere(place)))
                    _pastingCut = (_requests, cut!, false);
                return;
            }
        }
        var parameter = place is Before before
                        && _patch?.Modules.FirstOrDefault(m => m.Id == before.Module) is { } takes
                        && before.Port < takes.Inputs.Count && !takes.Inputs[(int)before.Port].Audio
            ? new End(before.Module, before.Port)
            : null;
        if (!SendAndGo(new Paste(path, place, here ? cut!.Module : null)))
            return;
        _pasting = (_requests, PastedWhere(place), null);
        if (cut is not null)
            _pastingCut = (_requests, cut, !here);
        if (parameter is { } to)
            _asking = (null, to, Side.Both, [.. _links.Select(l => l.Connection)]);
    }
}
