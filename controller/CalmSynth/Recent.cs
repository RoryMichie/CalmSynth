using System.Text.Json;
using System.Text.Json.Serialization;

namespace Lightspeed.CalmSynth;

/// <summary>Modules once inserted from a patch: the file, and the names
/// chosen in it, in the patch's own order.</summary>
public sealed class RecentGraft
{
    public string Path { get; set; } = "";
    public List<string> Modules { get; set; } = [];

    /// <summary>The patch's name and then the modules', "lead VA1,
    /// filter1", so that typing the patch's name finds it.</summary>
    [JsonIgnore]
    public string Title => $"{System.IO.Path.GetFileNameWithoutExtension(Path)} {string.Join(", ", Modules)}";

    public bool Same(string path, IReadOnlyList<string> modules) =>
        string.Equals(System.IO.Path.GetFullPath(Path), System.IO.Path.GetFullPath(path), StringComparison.OrdinalIgnoreCase)
        && Modules.Order(StringComparer.Ordinal).SequenceEqual(modules.Order(StringComparer.Ordinal));
}

public sealed class RecentDocument
{
    public List<RecentGraft> Recent { get; set; } = [];
}

[JsonSourceGenerationOptions(WriteIndented = true, PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(RecentDocument))]
internal sealed partial class RecentJsonContext : JsonSerializerContext
{
}

/// <summary>"From patches", first "Recent from patches" (Rory, 5 October 2026): what was
/// inserted from another patch, newest first, kept in a file of its own
/// beside the controller's socket so that the command line reads the same
/// list. Only an insert that succeeded is kept, and every one is, until
/// the player deletes it or clears them all.</summary>
internal static class RecentFromPatches
{
    /// <summary>For the tests: the file, in place of the one in
    /// %LOCALAPPDATA%\CalmSynth.</summary>
    internal static string? TestPath;

    private static string FilePath => TestPath ?? System.IO.Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CalmSynth", "recent-from-patches.json");

    /// <summary>The list, or nothing where the file is missing or unreadable.</summary>
    public static List<RecentGraft> Load()
    {
        try
        {
            var json = File.ReadAllBytes(FilePath);
            return JsonSerializer.Deserialize(json, RecentJsonContext.Default.RecentDocument)?.Recent ?? [];
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException)
        {
            return [];
        }
    }

    /// <summary>Puts this first, taking out the same modules of the same
    /// file where they were already.</summary>
    public static void Record(string path, IReadOnlyList<string> modules)
    {
        var recent = Load();
        recent.RemoveAll(r => r.Same(path, modules));
        recent.Insert(0, new RecentGraft { Path = path, Modules = [.. modules] });
        Save(recent);
    }

    public static void Forget(RecentGraft graft)
    {
        var recent = Load();
        if (recent.RemoveAll(r => r.Same(graft.Path, graft.Modules)) > 0)
            Save(recent);
    }

    public static void Clear() => Save([]);

    private static void Save(List<RecentGraft> recent)
    {
        try
        {
            var path = FilePath;
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
            var writing = path + ".writing";
            File.WriteAllBytes(writing, JsonSerializer.SerializeToUtf8Bytes(
                new RecentDocument { Recent = recent }, RecentJsonContext.Default.RecentDocument));
            File.Move(writing, path, overwrite: true);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // A list of conveniences: not kept is not worth interrupting the player for.
        }
    }
}

public sealed class RecentFlowsDocument
{
    public List<string> Flows { get; set; } = [];
}

[JsonSourceGenerationOptions(WriteIndented = true, PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(RecentFlowsDocument))]
internal sealed partial class RecentFlowsJsonContext : JsonSerializerContext
{
}

/// <summary>Flow files once inserted or saved, newest first, by their
/// paths, kept beside the recent from patches. Each is read afresh when it
/// is chosen, so the flow inserted is the file as it is now.</summary>
internal static class RecentFlows
{
    /// <summary>For the tests: the file, in place of the one in
    /// %LOCALAPPDATA%\CalmSynth.</summary>
    internal static string? TestPath;

    private static string FilePath => TestPath ?? System.IO.Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CalmSynth", "recent-flows.json");

    /// <summary>What a flow is called in the list: its file's name without
    /// the extension.</summary>
    public static string Title(string path) => System.IO.Path.GetFileNameWithoutExtension(path);

    public static List<string> Load()
    {
        try
        {
            var json = File.ReadAllBytes(FilePath);
            return JsonSerializer.Deserialize(json, RecentFlowsJsonContext.Default.RecentFlowsDocument)?.Flows ?? [];
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException)
        {
            return [];
        }
    }

    private static bool Same(string a, string b) =>
        string.Equals(System.IO.Path.GetFullPath(a), System.IO.Path.GetFullPath(b), StringComparison.OrdinalIgnoreCase);

    /// <summary>Puts this first, taking it out where it was already.</summary>
    public static void Record(string path)
    {
        var recent = Load();
        recent.RemoveAll(other => Same(other, path));
        recent.Insert(0, path);
        Save(recent);
    }

    public static void Forget(string path)
    {
        var recent = Load();
        if (recent.RemoveAll(other => Same(other, path)) > 0)
            Save(recent);
    }

    private static void Save(List<string> recent)
    {
        try
        {
            var path = FilePath;
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
            var writing = path + ".writing";
            File.WriteAllBytes(writing, JsonSerializer.SerializeToUtf8Bytes(
                new RecentFlowsDocument { Flows = recent }, RecentFlowsJsonContext.Default.RecentFlowsDocument));
            File.Move(writing, path, overwrite: true);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // A list of conveniences: not kept is not worth interrupting the player for.
        }
    }
}

public sealed class KindListsDocument
{
    public List<string> Favourites { get; set; } = [];
    public List<string> Recent { get; set; } = [];
}

[JsonSourceGenerationOptions(WriteIndented = true, PropertyNamingPolicy = JsonKnownNamingPolicy.SnakeCaseLower)]
[JsonSerializable(typeof(KindListsDocument))]
internal sealed partial class KindListsJsonContext : JsonSerializerContext
{
}

/// <summary>The player's own tags of the list of kinds (docs/controller/dialogs.md,
/// section 1.4): their favourites, by key, in the order they were added, and
/// the kinds they inserted most recently, newest first, the last twenty;
/// kept on this machine beside the recent from patches.</summary>
internal static class KindLists
{
    /// <summary>How many recently inserted kinds are kept.</summary>
    public const int RecentKept = 20;

    /// <summary>For the tests: the file, in place of the one in
    /// %LOCALAPPDATA%\CalmSynth.</summary>
    internal static string? TestPath;

    private static string FilePath => TestPath ?? System.IO.Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "CalmSynth", "module-lists.json");

    public static KindListsDocument Load()
    {
        try
        {
            var json = File.ReadAllBytes(FilePath);
            return JsonSerializer.Deserialize(json, KindListsJsonContext.Default.KindListsDocument) ?? new();
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException)
        {
            return new();
        }
    }

    /// <summary>Adds a kind to the favourites, or takes it out where it was
    /// there; whether it is a favourite now.</summary>
    public static bool ToggleFavourite(string key)
    {
        var lists = Load();
        var now = !lists.Favourites.Remove(key);
        if (now)
            lists.Favourites.Add(key);
        Save(lists);
        return now;
    }

    /// <summary>Puts a kind first among the recently inserted.</summary>
    public static void Inserted(string key)
    {
        var lists = Load();
        lists.Recent.Remove(key);
        lists.Recent.Insert(0, key);
        if (lists.Recent.Count > RecentKept)
            lists.Recent.RemoveRange(RecentKept, lists.Recent.Count - RecentKept);
        Save(lists);
    }

    private static void Save(KindListsDocument lists)
    {
        try
        {
            var path = FilePath;
            Directory.CreateDirectory(System.IO.Path.GetDirectoryName(path)!);
            var writing = path + ".writing";
            File.WriteAllBytes(writing, JsonSerializer.SerializeToUtf8Bytes(lists, KindListsJsonContext.Default.KindListsDocument));
            File.Move(writing, path, overwrite: true);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // A list of conveniences: not kept is not worth interrupting the player for.
        }
    }
}
