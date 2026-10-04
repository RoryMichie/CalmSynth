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

/// <summary>"Recent from patches" (Rory, 5 October 2026): what was last
/// inserted from another patch, newest first, kept in a file of its own
/// beside the controller's socket so that the command line reads the same
/// list. Only an insert that succeeded is kept.</summary>
internal static class RecentFromPatches
{
    /// <summary>How many are kept.</summary>
    public const int Most = 15;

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
        if (recent.Count > Most)
            recent.RemoveRange(Most, recent.Count - Most);
        Save(recent);
    }

    public static void Forget(RecentGraft graft)
    {
        var recent = Load();
        if (recent.RemoveAll(r => r.Same(graft.Path, graft.Modules)) > 0)
            Save(recent);
    }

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
