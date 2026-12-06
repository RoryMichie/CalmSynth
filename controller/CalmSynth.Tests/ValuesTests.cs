using Lightspeed.CalmSynth;
using Xunit;

namespace CalmSynth.Tests;

/// <summary>What a box that takes a number reads: a number, a fraction, or
/// a note, which is a value by the unit asked for.</summary>
public sealed class ValuesTests
{
    [Theory]
    [InlineData("0.25", 0.25)]
    [InlineData(" -3 ", -3)]
    [InlineData("1e3", 1000)]
    [InlineData("1/8", 0.125)]
    [InlineData("-3 / 2", -1.5)]
    [InlineData("0.5/2", 0.25)]
    // A number alone is never a key by its MIDI number.
    [InlineData("60", 60)]
    public void ANumberOrAFractionIsItsValueInAnyUnit(string text, double value)
    {
        Assert.Equal(value, Values.Parse(text));
        Assert.Equal(value, Values.Parse(text, "Hz"));
    }

    [Theory]
    [InlineData("A4", 0)]
    [InlineData("c4", -9)]
    [InlineData("C3", -21)]
    [InlineData("e2", -29)]
    [InlineData("C#4", -8)]
    [InlineData("d flat 4", -8)]
    [InlineData("Bb3", -11)]
    [InlineData("b3", -10)]
    public void ANoteIsItsSemitonesFromTheAAboveMiddleC(string text, double semitones)
    {
        Assert.Equal(semitones, Values.Parse(text));
        Assert.Equal(semitones, Values.Parse(text, "semitones"));
        Assert.Equal(semitones, Values.Parse(text, "dB"));
    }

    [Fact]
    public void ANoteIsItsFrequencyInHertzAndOneCycleOfItInSeconds()
    {
        Assert.Equal(440, Values.Parse("A4", "Hz"));
        Assert.Equal(0.44, Values.Parse("A4", "kHz"));
        Assert.Equal(220, Values.Parse("a3", "Hz")!.Value, 9);
        Assert.Equal(261.6256, Values.Parse("C4", "Hz")!.Value, 4);
        Assert.Equal(1 / 440.0, Values.Parse("A4", "seconds"));
        Assert.Equal(1000 / 440.0, Values.Parse("A4", "milliseconds"));
    }

    [Theory]
    [InlineData("")]
    [InlineData("c")]
    [InlineData("h4")]
    [InlineData("1/0")]
    [InlineData("1/")]
    [InlineData("1/2/3")]
    [InlineData("c4/2")]
    [InlineData("C40")]
    [InlineData("NaN")]
    [InlineData("Infinity")]
    public void AnythingElseIsNoValue(string text) => Assert.Null(Values.Parse(text, "Hz"));
}
