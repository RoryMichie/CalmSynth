using Lightspeed.CalmSynth;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>The package carries the command line, so a path set before
/// it did is forgotten once - unless it is a build made from source.</summary>
public sealed class CommandLineMigrationTests
{
    private static CalmSynthSettings Migrated(string? path, bool already = false)
    {
        var settings = new CalmSynthSettings { CommandLine = path, CommandLineMigrated = already };
        settings.MigrateCommandLine();
        Assert.True(settings.CommandLineMigrated);
        return settings;
    }

    [Fact]
    public void ACopyFetchedSeparatelyIsForgotten() =>
        Assert.Null(Migrated(@"C:\Users\tester\Downloads\calmsynth.exe").CommandLine);

    [Theory]
    [InlineData(@"C:\CalmComputersCentral\repos\CalmSynth\target\release\calmsynth.exe")]
    [InlineData(@"D:\src\calmsynth\target\debug\calmsynth.exe")]
    [InlineData("D:/src/calmsynth/Target/Release/calmsynth.exe")]
    public void ABuildFromSourceStays(string path) =>
        Assert.Equal(path, Migrated(path).CommandLine);

    [Fact]
    public void APathSetAfterTheMigrationStays() =>
        Assert.Equal(@"C:\tools\calmsynth.exe", Migrated(@"C:\tools\calmsynth.exe", already: true).CommandLine);

    [Fact]
    public void NothingSetIsNothingToDo() =>
        Assert.Null(Migrated(null).CommandLine);
}
