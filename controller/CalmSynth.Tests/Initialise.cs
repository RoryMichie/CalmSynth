using System.Runtime.CompilerServices;
using Lightspeed.CalmSynth;

namespace CalmSynth.Tests;

internal static class Initialise
{
    /// <summary>No test reads or writes the player's own list of what was
    /// recently inserted from patches.</summary>
    [ModuleInitializer]
    internal static void KeepRecentApart()
    {
        RecentFromPatches.TestPath = Path.Combine(Path.GetTempPath(), $"calmsynth-recent-{Environment.ProcessId}.json");
        RecentFlows.TestPath = Path.Combine(Path.GetTempPath(), $"calmsynth-recent-flows-{Environment.ProcessId}.json");
        KindLists.TestPath = Path.Combine(Path.GetTempPath(), $"calmsynth-module-lists-{Environment.ProcessId}.json");
    }
}
