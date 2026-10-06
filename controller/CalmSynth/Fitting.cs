using System.Collections.Concurrent;
using System.Diagnostics;
using System.Text;
using System.Text.Json;

namespace Lightspeed.CalmSynth;

/// <summary>How sure the player is of a parameter's expected value: how
/// far the fit's first candidates stray from it, a share of its range
/// (docs/cli/analysis.md, section 10.3).</summary>
internal enum Confidence { Low, Middle, High }

/// <summary>Something chosen for fitting, by the tree's node it was
/// chosen on.</summary>
internal abstract record FitPick(string Key)
{
    /// <summary>What it is, as said in the setup's list.</summary>
    public abstract string Said { get; }
}

/// <summary>A number: an input's rest, a setting's value, or a
/// modulation's minimum or maximum, by its module's name and its own, with
/// the range it keeps to and where it starts.</summary>
internal sealed record NumberPick(
    string Key, string Module, string What, string Unit, double Low, double High, double Expected, Confidence Confidence)
    : FitPick(Key)
{
    public override string Said =>
        $"{Module} {What}, {Fitting.Number(Low)} to {Fitting.Number(High)}{(Unit.Length > 0 ? " " + Unit : "")}, from {Fitting.Number(Expected)}, {Confidence.ToString().ToLowerInvariant()} confidence";
}

/// <summary>A setting of options, and those it may take.</summary>
internal sealed record ChoicePick(string Key, string Module, string Setting, IReadOnlyList<string> Options) : FitPick(Key)
{
    public override string Said => $"{Module} {Setting}, among {string.Join(", ", Options)}";
}

/// <summary>A wavetable oscillator's table, solved for each candidate.</summary>
internal sealed record TablePick(string Key, string Module, int Frames, double Smooth, bool Levels, double? Until)
    : FitPick(Key)
{
    public override string Said =>
        $"{Module} table, {Frames} frames, smoothing {Fitting.Number(Smooth)}{(Levels ? ", levels free" : "")}{(Until is { } u ? $", until {Fitting.Number(u)} seconds" : "")}";
}

/// <summary>A note and the recording it is fitted to.</summary>
internal sealed record FitTarget(string Note, string File)
{
    public string Said => $"{Note}, {Path.GetFileName(File)}";
}

/// <summary>A fit running: the lines it has said, and how to stop it.</summary>
internal interface IFitJob : IDisposable
{
    /// <summary>A line it has said, taken on the ticker.</summary>
    bool TryRead(out string line);
    /// <summary>Asks it to stop at the end of the generation it is in.</summary>
    void Stop();
    /// <summary>Whether it has ended, its lines all said.</summary>
    bool Ended { get; }
}

/// <summary>What starts a fit: the command line, or the tests' own.</summary>
internal interface IFitRunner
{
    /// <summary>Starts a fit of the instance from the setup file, or says
    /// why it cannot.</summary>
    IFitJob Start(string instance, string setup);
}

/// <summary>The command line's fit, `calmsynth --instance i fit --setup
/// f`, at a low priority so that the host's audio comes first: a line of
/// JSON at a time on its output, read on a thread of its own.</summary>
internal sealed class ProcessFitRunner(string executable) : IFitRunner
{
    public IFitJob Start(string instance, string setup) => new ProcessFitJob(executable, instance, setup);

    private sealed class ProcessFitJob : IFitJob
    {
        private readonly Process _process;
        private readonly ConcurrentQueue<string> _lines = new();
        private volatile bool _ended;

        public ProcessFitJob(string executable, string instance, string setup)
        {
            var start = new ProcessStartInfo(executable)
            {
                RedirectStandardInput = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                UseShellExecute = false,
                CreateNoWindow = true,
                StandardOutputEncoding = Encoding.UTF8,
            };
            foreach (var argument in new[] { "--instance", instance, "fit", "--setup", setup })
                start.ArgumentList.Add(argument);
            _process = Process.Start(start) ?? throw new IOException("the command line did not start");
            try
            {
                _process.PriorityClass = ProcessPriorityClass.BelowNormal;
            }
            catch (Exception error) when (error is InvalidOperationException or System.ComponentModel.Win32Exception)
            {
                // Ended already, or not ours to lower: it runs as it is.
            }
            var errors = new StringBuilder();
            _process.ErrorDataReceived += (_, e) =>
            {
                if (e.Data is { Length: > 0 } text)
                    lock (errors)
                        errors.AppendLine(text);
            };
            _process.BeginErrorReadLine();
            new Thread(() =>
            {
                string? line;
                while ((line = _process.StandardOutput.ReadLine()) is not null)
                    _lines.Enqueue(line);
                _process.WaitForExit();
                // A refusal before the first line, or a crash, is said as the fit's own error.
                if (_process.ExitCode != 0)
                    lock (errors)
                        if (errors.Length > 0)
                        {
                            var text = JsonSerializer.Serialize(errors.ToString().Trim(), FitJsonContext.Default.String);
                            _lines.Enqueue($"{{\"kind\":\"error\",\"message\":{text}}}");
                        }
                _ended = true;
            }) { IsBackground = true, Name = "fit" }.Start();
        }

        public bool TryRead(out string line) => _lines.TryDequeue(out line!);

        public bool Ended => _ended && _lines.IsEmpty;

        public void Stop()
        {
            try
            {
                _process.StandardInput.WriteLine("stop");
                _process.StandardInput.Flush();
            }
            catch (IOException)
            {
                // Ended already.
            }
        }

        public void Dispose()
        {
            try
            {
                if (!_process.HasExited)
                    _process.Kill();
            }
            catch (InvalidOperationException)
            {
            }
            _process.Dispose();
        }
    }
}

[System.Text.Json.Serialization.JsonSerializable(typeof(string))]
internal sealed partial class FitJsonContext : System.Text.Json.Serialization.JsonSerializerContext
{
}

/// <summary>Writing a fit's setup, and finding the command line.</summary>
internal static class Fitting
{
    /// <summary>A number as a player writes it: four figures at most.</summary>
    public static string Number(double value) =>
        value.ToString(Math.Abs(value) >= 1000 ? "0" : "0.###", System.Globalization.CultureInfo.InvariantCulture);

    /// <summary>A share of a parameter's range the fit's first candidates
    /// stray by.</summary>
    public static string Word(Confidence confidence) => confidence switch
    {
        Confidence.Low => "low",
        Confidence.High => "high",
        _ => "middle",
    };

    /// <summary>The setup the command line reads (cli/src/fitjob.rs).</summary>
    public static string Setup(
        IEnumerable<FitPick> picks, IEnumerable<FitTarget> targets, double minutes, bool worst, bool level,
        int threads, string listen)
    {
        using var stream = new MemoryStream();
        using (var json = new Utf8JsonWriter(stream, new JsonWriterOptions { Indented = true }))
        {
            json.WriteStartObject();
            json.WriteStartArray("targets");
            foreach (var target in targets)
            {
                json.WriteStartObject();
                json.WriteString("note", target.Note);
                json.WriteString("file", target.File);
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteStartArray("parameters");
            foreach (var pick in picks.OfType<NumberPick>())
            {
                json.WriteStartObject();
                json.WriteString("module", pick.Module);
                json.WriteString("what", pick.What);
                json.WriteNumber("low", pick.Low);
                json.WriteNumber("high", pick.High);
                json.WriteNumber("expected", pick.Expected);
                json.WriteString("confidence", Word(pick.Confidence));
                json.WriteEndObject();
            }
            json.WriteEndArray();
            json.WriteStartArray("choices");
            foreach (var pick in picks.OfType<ChoicePick>())
            {
                json.WriteStartObject();
                json.WriteString("module", pick.Module);
                json.WriteString("setting", pick.Setting);
                json.WriteStartArray("options");
                foreach (var option in pick.Options)
                    json.WriteStringValue(option);
                json.WriteEndArray();
                json.WriteEndObject();
            }
            json.WriteEndArray();
            if (picks.OfType<TablePick>().FirstOrDefault() is { } table)
            {
                json.WriteStartObject("table");
                json.WriteString("module", table.Module);
                json.WriteNumber("frames", table.Frames);
                json.WriteNumber("smooth", table.Smooth);
                json.WriteBoolean("levels", table.Levels);
                if (table.Until is { } until)
                    json.WriteNumber("until", until);
                json.WriteEndObject();
            }
            json.WriteNumber("minutes", minutes);
            json.WriteBoolean("worst", worst);
            json.WriteBoolean("level", level);
            json.WriteNumber("threads", threads);
            json.WriteString("listen", listen);
            json.WriteEndObject();
        }
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    /// <summary>The command line: where the player said it is, on the
    /// path, or built in the knowledge base's checkout; null where it is in
    /// none.</summary>
    public static string? FindCommandLine(string? said)
    {
        if (said is { Length: > 0 } && File.Exists(said))
            return said;
        foreach (var folder in (Environment.GetEnvironmentVariable("PATH") ?? "").Split(Path.PathSeparator))
        {
            if (folder.Length == 0)
                continue;
            var path = Path.Combine(folder.Trim('"'), "calmsynth.exe");
            if (File.Exists(path))
                return path;
        }
        // Every CalmComputers checkout is in the knowledge base, on every machine.
        const string built = @"C:\CalmComputersCentral\repos\CalmSynth\target\release\calmsynth.exe";
        return File.Exists(built) ? built : null;
    }

    /// <summary>The threads a fit may take: all but two, for the host's
    /// audio.</summary>
    public static int Threads => Math.Max(1, Environment.ProcessorCount - 2);
}
