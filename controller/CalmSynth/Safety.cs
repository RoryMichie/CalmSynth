using System.Globalization;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>What the limiter has caught, in every instance, since the
/// controller started or the history was last reset: newest first, each
/// line its time and what was said of it (Rory, 9 November 2026: "show what
/// it's caught and when"). Kept whether the warnings are said or not.</summary>
internal sealed class SafetyLog
{
    /// <summary>The most kept; older lines go.</summary>
    public const int Most = 500;

    private readonly List<string> _lines = [];

    /// <summary>Changed, by a line added or the history reset.</summary>
    public event Action? Changed;

    public IReadOnlyList<string> Lines => _lines;

    public void Add(DateTime at, string said)
    {
        _lines.Insert(0, $"{at.ToString("HH:mm:ss", CultureInfo.InvariantCulture)}, {said}");
        if (_lines.Count > Most)
            _lines.RemoveAt(_lines.Count - 1);
        Changed?.Invoke();
    }

    public void Clear()
    {
        _lines.Clear();
        Changed?.Invoke();
    }
}

/// <summary>The safety dialog (Alt+Shift+L; docs/controller/dialogs.md, section
/// 13): whether what the limiter catches is said, whether the limiter is
/// on, and the level tone, each for every instance and kept between runs;
/// then the history of what it caught, and Reset, which clears the history
/// and nothing else. A box changed takes effect at once.</summary>
internal sealed class SafetyDialog
{
    private readonly Dialog _dialog;
    private readonly ListBox _caught;
    private readonly SafetyLog _log;

    public SafetyDialog(SruiApp app, CalmSynthSettings settings, SafetyLog log, Action changed)
    {
        _log = log;
        _dialog = app.OpenDialog();
        _ = new Label(_dialog, "Safety");
        var silence = new CheckBox(_dialog, "Silence warnings", settings.SilenceLimiterWarnings);
        var off = new CheckBox(_dialog, "Turn off the limiter", settings.LimiterOff);
        var tone = new CheckBox(_dialog, "Level tone", settings.LevelTone != Tone.Off);
        var own = new CheckBox(_dialog, "Level tone on its own output", settings.LevelTone == Tone.Own);
        _caught = new ListBox(_dialog, "Caught", Lines());
        var reset = new Button(_dialog, "Reset");
        silence.Toggled += on => settings.SilenceLimiterWarnings = on;
        off.Toggled += on =>
        {
            settings.LimiterOff = on;
            changed();
        };
        void SetTone()
        {
            settings.LevelTone = !tone.Checked ? Tone.Off : own.Checked ? Tone.Own : Tone.Main;
            changed();
        }
        tone.Toggled += _ => SetTone();
        own.Toggled += _ => SetTone();
        reset.Activated += () =>
        {
            _log.Clear();
            app.Announce("History cleared.");
        };
        _log.Changed += Logged;
        _dialog.Closed += () => _log.Changed -= Logged;
        silence.Focus();
        _dialog.AnnounceOpened();
    }

    private List<string> Lines() => _log.Lines.Count == 0 ? ["Nothing caught"] : [.. _log.Lines];

    /// <summary>The history kept up as lines come, silently, so that what
    /// is arrowed to is the latest.</summary>
    private void Logged()
    {
        var lines = Lines();
        var changed = false;
        for (var i = 0; i < lines.Count; i++)
        {
            if (i >= _caught.Items.Count)
            {
                _caught.Add(lines[i]);
                changed = true;
            }
            else if (_caught.Items[i].Value != lines[i])
            {
                _caught.Items[i].Value = lines[i];
                changed = true;
            }
        }
        while (_caught.Items.Count > lines.Count)
        {
            _caught.RemoveAt(_caught.Items.Count - 1);
            changed = true;
        }
        if (changed)
            _caught.Suppress();
    }
}
