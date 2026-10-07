using System.Text;
using System.Text.Json;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>A report the command line said as a tree (`--tree`): the
/// controller's title for it, and its nodes, each its text and the nodes
/// under it. Shown as a tree, saved as JSON with its title, and read back
/// (docs/controller/dialogs.md, section 11).</summary>
internal sealed class Report(string title, JsonElement nodes)
{
    public string Title { get; } = title;

    /// <summary>The nodes, an array of objects of `text` and `children`.</summary>
    public JsonElement Nodes { get; } = nodes;

    /// <summary>The command line's output, an array of nodes; null where it
    /// is not one.</summary>
    public static Report? Parse(string title, string json)
    {
        try
        {
            using var document = JsonDocument.Parse(json);
            return document.RootElement.ValueKind == JsonValueKind.Array
                ? new Report(title, document.RootElement.Clone())
                : null;
        }
        catch (JsonException)
        {
            return null;
        }
    }

    /// <summary>A saved report, an object of `title` and `nodes`; null where
    /// the file is not one.</summary>
    public static Report? Read(string path)
    {
        try
        {
            using var document = JsonDocument.Parse(File.ReadAllBytes(path));
            var root = document.RootElement;
            if (root.ValueKind != JsonValueKind.Object
                || !root.TryGetProperty("nodes", out var nodes) || nodes.ValueKind != JsonValueKind.Array)
                return null;
            var title = root.TryGetProperty("title", out var t) && t.ValueKind == JsonValueKind.String ? t.GetString() : null;
            return new Report(title is { Length: > 0 } ? title : Path.GetFileNameWithoutExtension(path), nodes.Clone());
        }
        catch (Exception error) when (error is JsonException or IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    /// <summary>The report as it is saved.</summary>
    public string Json()
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream, new JsonWriterOptions { Indented = true }))
        {
            json.WriteStartObject();
            json.WriteString("title", Title);
            json.WritePropertyName("nodes");
            Nodes.WriteTo(json);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>The nodes as a tree view's.</summary>
    public List<TreeNode> Tree() => Nodes.EnumerateArray().Select(Node).ToList();

    private static TreeNode Node(JsonElement element)
    {
        var text = element.TryGetProperty("text", out var t) && t.ValueKind == JsonValueKind.String ? t.GetString() ?? "" : "";
        var children = element.TryGetProperty("children", out var c) && c.ValueKind == JsonValueKind.Array
            ? c.EnumerateArray().Select(Node).ToArray()
            : [];
        return new TreeNode(text, children);
    }
}
