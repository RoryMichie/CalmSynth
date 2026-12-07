using System.Globalization;
using Lightspeed.Core;
using Srui;

namespace Lightspeed.CalmSynth;

/// <summary>What has happened lately in an object-based kit's room, as
/// the kit reports it (docs/object-based-kit.md, section 9.2): how many
/// pieces are about and how many things are moving, how broken each
/// object is, and the latest hits and breaks, oldest first, in words.</summary>
internal sealed class KitLog
{
    /// <summary>How many happenings are kept.</summary>
    public const int Most = 60;

    private const string Untouched = "Nothing broken yet, nothing moving";

    /// <summary>The room as it stands: pieces about, things moving, and
    /// each object that is broken.</summary>
    public string State => _damage.Count == 0
        ? _tally
        : $"{_tally}; {string.Join("; ", _damage.OrderBy(d => d.Key).Select(d => $"{Called(d.Key, _names)} {d.Value}"))}";

    /// <summary>What each object the player has named is called, by its
    /// number, as the kit's settings stood at the last reading taken.</summary>
    private IReadOnlyDictionary<int, string>? _names;

    /// <summary>The names the player has given a kit's objects, by their
    /// numbers: its settings "object 2 name" that are not empty (Rory, 8
    /// December 2026).</summary>
    internal static Dictionary<int, string> Names(Module? module)
    {
        var names = new Dictionary<int, string>();
        foreach (var setting in module?.Settings ?? [])
            if (setting.Value is TextValue { Text.Length: > 0 } text
                && setting.Name.StartsWith("object ", StringComparison.Ordinal)
                && setting.Name.EndsWith(" name", StringComparison.Ordinal)
                && int.TryParse(setting.Name.AsSpan(7, setting.Name.Length - 12), NumberStyles.None, CultureInfo.InvariantCulture, out var k))
                names[k] = text.Text;
        return names;
    }

    /// <summary>What object `k` is called: its name where the player has
    /// given it one, and "object 2" otherwise.</summary>
    internal static string Called(int k, IReadOnlyDictionary<int, string>? names) =>
        names is not null && names.TryGetValue(k, out var name) ? name : $"object {k}";

    public List<string> Lines { get; } = [];
    private int _counted;
    private string _tally = Untouched;

    /// <summary>How broken each broken object is, in words, by its number.</summary>
    private readonly Dictionary<int, string> _damage = [];

    /// <summary>How broken object `k` is, in words, or null where it is
    /// whole.</summary>
    public string? DamageOf(int k) => _damage.TryGetValue(k, out var damage) ? damage : null;

    /// <summary>A damage reading in words: how broken, at the worst, and
    /// for a keyed object how many keys and which is worst; null for whole.</summary>
    internal static string? Damage(float extent, int keys, int worst)
    {
        var percent = (int)Math.Round(extent * 100);
        if (percent <= 0 && keys == 0)
            return null;
        var broken = $"{percent} percent broken";
        return keys switch
        {
            0 => broken,
            1 when worst >= 0 => $"broken at {KeyNames.Name(worst)}, {percent} percent",
            _ when worst >= 0 => $"{keys} keys broken, the worst {KeyNames.Name(worst)} at {percent} percent",
            _ => broken,
        };
    }

    /// <summary>Changed, by a reading taken.</summary>
    public event Action? Changed;

    private static readonly string[] Surfaces =
        ["the floor", "the ceiling", "the north wall", "the east wall", "the south wall", "the west wall"];

    /// <summary>What a body is called by its code (calmsynth_dsp's
    /// World::code), with its key where it is a key's object.</summary>
    internal static string Who(int code, int key, IReadOnlyDictionary<int, string>? names = null) => code switch
    {
        >= 1 and <= 6 when key >= 0 => $"{Called(code, names)} at {KeyNames.Name(key)}",
        >= 1 and <= 6 => Called(code, names),
        >= 101 and <= 106 => $"a piece of {Called(code - 100, names)}",
        201 => "the ball",
        202 => "the stick",
        >= 301 and <= 306 => Surfaces[code - 301],
        _ => "something",
    };

    private static string Speed(float speed) => speed.ToString(speed < 10 ? "0.0" : "0", CultureInfo.InvariantCulture);

    /// <summary>A reading of the kit's, in words; null for one it does not
    /// make.</summary>
    internal static string? Say(Reading reading, IReadOnlyDictionary<int, string>? names = null)
    {
        string Who(int code, int key) => KitLog.Who(code, key, names);
        int Left(int i) => i < reading.Left.Count && reading.Left[i] is { } v ? (int)Math.Round(v) : 0;
        float Right(int i) => i < reading.Right.Count && reading.Right[i] is { } v ? v : 0;
        var (one, other, speed, key) = (Left(0), Left(1), Right(0), (int)Math.Round(Right(1)));
        var keyOne = one is >= 1 and <= 6 ? key : -1;
        var keyOther = keyOne < 0 && other is >= 1 and <= 6 ? key : -1;
        return reading.Reads switch
        {
            "hit" => $"{Who(one, keyOne)} hit {Who(other, keyOther)} at {Speed(speed)} metres a second",
            "dented" => $"{Who(one, key)} dented at {Speed(speed)} metres a second",
            "cracked" => other > 0
                ? $"{Who(one, key)} cracked at {Speed(speed)} metres a second, {Pieces(other)} off"
                : $"{Who(one, key)} cracked at {Speed(speed)} metres a second",
            "shattered" => $"{Who(one, key)} shattered at {Speed(speed)} metres a second, {Pieces(other)} off",
            "held" => Held(one, other, speed, key, names),
            "aims" => $"launcher {one} {(speed >= 1.5f ? "throws" : "strikes")} {Called(other, names)}, which is off",
            _ => null,
        };
    }

    /// <summary>An object made smaller than it says, in words: its number,
    /// why (1 to fit inside another, 2 to the room, 3 to the heaviest), how
    /// big it was made, in metres, and the object it fits inside.</summary>
    private static string Held(int k, int why, float metres, int within, IReadOnlyDictionary<int, string>? names)
    {
        var size = (metres * 100).ToString(metres < 0.1f ? "0.##" : "0.#", CultureInfo.InvariantCulture);
        var held = $"{Called(k, names)} held to {size} centimetres across";
        return why switch
        {
            1 => $"{held}, so that they fit inside {Called(within, names)}",
            2 => $"{held}, half the room's least measure",
            3 => $"{held}, so that it weighs no more than the kit's heaviest",
            _ => held,
        };
    }

    private static string Pieces(int n) => n == 1 ? "a piece" : $"{n} pieces";

    /// <summary>Takes a reading of the kit's.</summary>
    public void Take(Reading reading, IReadOnlyDictionary<int, string>? names = null)
    {
        _names = names;
        if (reading.Reads == "room")
        {
            var pieces = reading.Left.Count > 0 && reading.Left[0] is { } p ? (int)p : 0;
            var moving = reading.Left.Count > 1 && reading.Left[1] is { } m ? (int)m : 0;
            _tally = $"{(pieces == 0 ? "No pieces" : Pieces(pieces))} about, {(moving == 0 ? "nothing" : moving.ToString(CultureInfo.InvariantCulture))} moving";
            if (_tally.StartsWith("a piece", StringComparison.Ordinal))
                _tally = "A piece" + _tally[7..];
        }
        else if (reading.Reads == "damage")
        {
            float Value(IReadOnlyList<float?> side, int i) => i < side.Count && side[i] is { } v ? v : 0;
            var k = (int)Math.Round(Value(reading.Left, 0));
            var said = Damage(Value(reading.Left, 1), (int)Math.Round(Value(reading.Right, 0)), (int)Math.Round(Value(reading.Right, 1)));
            if (said is null)
                _damage.Remove(k);
            else
                _damage[k] = said;
        }
        else if (Say(reading, names) is { } line)
        {
            _counted++;
            Lines.Add($"{_counted}: {line}");
            if (Lines.Count > Most)
                Lines.RemoveAt(0);
        }
        else
            return;
        Changed?.Invoke();
    }

    /// <summary>Forgets what has happened, as a patch loaded afresh does.</summary>
    public void Clear()
    {
        Lines.Clear();
        _counted = 0;
        _tally = Untouched;
        _damage.Clear();
        Changed?.Invoke();
    }
}

/// <summary>Something in an object-based kit's room that has a place:
/// the listener, a placed or keyed object, or a throwing launcher, by its
/// name and the inputs of its three coordinates.</summary>
internal sealed record RoomThing(string Name, string What, int X, int Y, int Z, int Object = 0);

/// <summary>The room of an object-based kit (docs/object-based-kit.md,
/// section 9.2), read from the module as the patch has it: its size, the
/// listener, and everything placed.</summary>
internal sealed class RoomReading
{
    public double Width { get; init; } = 5;
    public double Depth { get; init; } = 4;
    public double Height { get; init; } = 3;
    public double[] Listener { get; init; } = [2.5, 1, 1.2];
    /// <summary>Degrees from north toward east.</summary>
    public double Facing { get; init; }
    public IReadOnlyList<RoomThing> Things { get; init; } = [];
    public IReadOnlyList<double[]> Places { get; init; } = [];

    /// <summary>The input of the module called `name`, by its place among
    /// the module's inputs, or -1.</summary>
    private static int Port(Module module, string name)
    {
        for (var i = 0; i < module.Inputs.Count; i++)
            if (module.Inputs[i].Name == name)
                return i;
        return -1;
    }

    private static string Chosen(Module module, string name) =>
        module.Settings.FirstOrDefault(s => s.Name == name)?.Value is ChoiceValue choice
        && choice.Chosen < choice.Options.Count
            ? choice.Options[(int)choice.Chosen]
            : "";

    public static RoomReading Of(Module module)
    {
        double Rest(string name) => Port(module, name) is var p and >= 0 ? module.Inputs[p].Rest : 0;
        var things = new List<RoomThing>();
        var places = new List<double[]>();
        var names = KitLog.Names(module);
        void Add(string name, string what, string prefix, int k = 0)
        {
            var (x, y, z) = (Port(module, $"{prefix}x"), Port(module, $"{prefix}y"), Port(module, $"{prefix}z"));
            if (x < 0 || y < 0 || z < 0)
                return;
            things.Add(new RoomThing(name, what, x, y, z, k));
            places.Add([module.Inputs[x].Rest, module.Inputs[y].Rest, module.Inputs[z].Rest]);
        }
        Add("listener", "the microphones", "listener ");
        for (var k = 1; ; k++)
        {
            var role = Chosen(module, $"object {k}");
            if (role == "")
                break;
            if (role is "placed" or "one for each key")
            {
                var what = $"{Chosen(module, $"object {k} shape")} of {Chosen(module, $"object {k} material")}";
                Add(KitLog.Called(k, names), role == "placed" ? what : $"{what}, one for each key, middle C's here", $"object {k} ", k);
            }
        }
        for (var j = 1; ; j++)
        {
            var mode = Chosen(module, $"launcher {j}");
            if (mode == "")
                break;
            if (mode == "throw")
                Add($"launcher {j}", "throws from here", $"launcher {j} ");
        }
        return new RoomReading
        {
            Width = Rest("width"),
            Depth = Rest("depth"),
            Height = Rest("height"),
            Listener = [Rest("listener x"), Rest("listener y"), Rest("listener z")],
            Facing = Rest("listener facing"),
            Things = things,
            Places = places,
        };
    }

    internal static string Metres(double x) => x.ToString("0.0#", CultureInfo.InvariantCulture);

    /// <summary>Where `at` is from the listener, as the listener hears it:
    /// how far, which way from where it faces, and how far above or below,
    /// "2 metres ahead, 30 degrees left, 0.4 below".</summary>
    public string FromListener(double[] at)
    {
        var (dx, dy, dz) = (at[0] - Listener[0], at[1] - Listener[1], at[2] - Listener[2]);
        var away = Math.Sqrt(dx * dx + dy * dy);
        string level = Math.Abs(dz) < 0.05 ? "at its height" : dz > 0 ? $"{Metres(dz)} above" : $"{Metres(-dz)} below";
        if (away < 0.05)
            return $"at the listener, {level}";
        var bearing = Math.Atan2(dx, dy) * 180 / Math.PI - Facing;
        bearing = ((bearing % 360) + 540) % 360 - 180;
        var round = (int)Math.Round(bearing);
        var way = Math.Abs(round) switch
        {
            <= 5 => "ahead",
            >= 175 => "behind",
            _ when round < 0 => Math.Abs(round) > 90 ? $"{180 - Math.Abs(round)} degrees left of behind" : $"{-round} degrees left",
            _ => round > 90 ? $"{180 - round} degrees right of behind" : $"{round} degrees right",
        };
        return $"{Metres(away)} metres away, {way}, {level}";
    }

    /// <summary>The thing within 30 cm of `at`, nearest first, or none.</summary>
    public int? Near(double[] at)
    {
        int? best = null;
        var nearest = 0.3;
        for (var i = 0; i < Places.Count; i++)
        {
            var p = Places[i];
            var d = Math.Sqrt(Math.Pow(p[0] - at[0], 2) + Math.Pow(p[1] - at[1], 2) + Math.Pow(p[2] - at[2], 2));
            if (d <= nearest)
                (best, nearest) = (i, d);
        }
        return best;
    }
}

/// <summary>The plan of the room, a cursor on it: W, A, X, and D move it
/// north, west, south, and east, R and F up and down, a tenth of a metre a
/// press or a metre with Shift; S says where it is in full; Enter picks up
/// what is under it and puts it down again; L puts the listener there; O
/// goes to the next thing in the room. It is a list of one line, where the
/// cursor is and what is there, so that the line is said as it changes.</summary>
internal sealed class RoomPlan : ListBox
{
    private readonly RoomEditor _editor;

    public RoomPlan(IWidgetContainer parent, RoomEditor editor)
        : base(parent, "Plan", [editor.Here])
    {
        _editor = editor;
        KeyHelp =
            "The room seen from above. W, A, X, and D move the cursor north, west, south, and east, and R and F up and down: "
            + "a tenth of a metre a press, or a metre with Shift. S says where it is, from the room's corner and from the listener. "
            + "Enter picks up what is under the cursor, which then moves with it, and Enter again puts it down. "
            + "L moves the listener to the cursor, K takes the cursor to the listener, and O and Shift+O go to the next and the last thing in the room. "
            + "Home takes the cursor down to the floor.";
    }

    /// <summary>The line says where the cursor is now.</summary>
    private void Say()
    {
        if (Items[0].Value != _editor.Here)
            Items[0].Value = _editor.Here;
    }

    public override bool ReservesKey(KeyCombo combo)
    {
        if (!combo.Ctrl && !combo.Alt && combo.Key.IsChar(out var c) && "wasdxrflko".Contains(char.ToLowerInvariant(c)))
            return true;
        return base.ReservesKey(combo);
    }

    protected override bool OnInput(in InputEvent input)
    {
        if (input.Kind == InputKind.TypeChar && input.Ch < 0x10000)
        {
            var c = (char)input.Ch;
            var far = char.IsUpper(c);
            var step = far ? 1.0 : 0.1;
            switch (char.ToLowerInvariant(c))
            {
                case 'w': _editor.Move(0, step, 0); return Moved();
                case 'x': _editor.Move(0, -step, 0); return Moved();
                case 'a': _editor.Move(-step, 0, 0); return Moved();
                case 'd': _editor.Move(step, 0, 0); return Moved();
                case 'r': _editor.Move(0, 0, step); return Moved();
                case 'f': _editor.Move(0, 0, -step); return Moved();
                case 's': Announce(_editor.Where()); return true;
                case 'l': Announce(_editor.ListenHere()); return true;
                case 'k': _editor.GoToListener(); return Moved();
                case 'o': _editor.NextThing(far ? -1 : 1); return Moved();
            }
            return false;
        }
        if (input.Kind == InputKind.Activate)
        {
            Announce(_editor.PickOrPut());
            Say();
            return true;
        }
        if (input.Kind is InputKind.MoveToLineStart or InputKind.MoveToDocStart)
        {
            _editor.Floor();
            return Moved();
        }
        return base.OnInput(input);
    }

    private bool Moved()
    {
        Say();
        return true;
    }
}

/// <summary>The room editor (docs/object-based-kit.md, section 9.2): a
/// dialog of the room's plan, with a cursor, and a list of the things in
/// it. What it moves it moves by the kit's inputs, so a move is an edit of
/// the patch as any other is, undone as one.</summary>
internal sealed class RoomEditor
{
    private readonly SruiApp _app;
    private readonly Func<Command, bool> _send;
    private readonly Func<Module?> _module;
    private readonly uint _id;
    private readonly Dialog _dialog;
    private readonly RoomPlan _plan;
    private readonly ListBox _things;
    private readonly ListBox _recent;
    private readonly KitLog _log;
    private RoomReading _room;
    private readonly double[] _cursor;
    /// <summary>What is being carried, by its place in the things.</summary>
    private int? _carrying;
    private int _next;

    public bool IsOpen { get; private set; } = true;

    public event Action? Closed;

    public RoomEditor(SruiApp app, Func<Command, bool> send, Func<Module?> module, uint id, Module opened, KitLog log)
    {
        _log = log;
        _app = app;
        _send = send;
        _module = module;
        _id = id;
        _room = RoomReading.Of(opened);
        // The cursor begins on the first object, or in the middle of the room.
        _cursor = _room.Places.Count > 1 ? (double[])_room.Places[1].Clone() : [_room.Width / 2, _room.Depth / 2, 0];
        _dialog = app.OpenDialog();
        _dialog.Closed += () =>
        {
            IsOpen = false;
            Closed?.Invoke();
        };
        _ = new Label(_dialog, $"Room of {opened.Name}, {RoomReading.Metres(_room.Width)} by {RoomReading.Metres(_room.Depth)} metres, {RoomReading.Metres(_room.Height)} high");
        _plan = new RoomPlan(_dialog, this);
        _things = new ListBox(_dialog, "Things", ThingLines(), activateItems: true);
        _things.Activated += () =>
        {
            if (_things.SelectedIndex is var i and >= 0 && i < _room.Places.Count)
            {
                Array.Copy(_room.Places[i], _cursor, 3);
                _plan.Focus();
            }
        };
        // What has happened, oldest first, the room's state first: a line added below the cursor
        // is not heard until the cursor goes to it, End to the latest.
        _recent = new ListBox(_dialog, "Recent", RecentLines());
        _log.Changed += Logged;
        _dialog.Closed += () => _log.Changed -= Logged;
        _plan.Focus();
        _dialog.AnnounceOpened();
    }

    private List<string> RecentLines() => [_log.State, .. _log.Lines];

    private void Logged()
    {
        if (!IsOpen)
            return;
        SetThings();
        var lines = RecentLines();
        // Lines that went off the top shift what is under the cursor: the list is set again
        // whole, and the cursor kept on the same happening where it still is.
        var shifted = _recent.Items.Count == lines.Count && lines.Count > KitLog.Most;
        if (shifted || _recent.Items.Count > lines.Count)
        {
            var at = _recent.SelectedIndex;
            _recent.SetItems(lines);
            _recent.SelectedIndex = Math.Clamp(at - (shifted ? 1 : 0), 0, lines.Count - 1);
            return;
        }
        if (_recent.Items[0].Value != lines[0])
            _recent.Items[0].Value = lines[0];
        for (var i = _recent.Items.Count; i < lines.Count; i++)
            _recent.Add(lines[i]);
    }

    private List<string> ThingLines() =>
        _room.Things.Select((thing, i) =>
            (thing.Object > 0 ? _log.DamageOf(thing.Object) : null) is { } damage
                ? $"{thing.Name}, {thing.What}, {damage}, {_room.FromListener(_room.Places[i])}"
                : $"{thing.Name}, {thing.What}, {_room.FromListener(_room.Places[i])}").ToList();

    /// <summary>The patch arrived: the room is read again, and the dialog
    /// closes where its module has gone or is no longer a kit.</summary>
    public void Patched()
    {
        if (!IsOpen)
            return;
        if (_module() is not { } module || module.Kind != "object-based")
        {
            _dialog.Close(nested: true);
            return;
        }
        _room = RoomReading.Of(module);
        SetThings();
    }

    /// <summary>The Things list as the room and its damage stand.</summary>
    private void SetThings()
    {
        var lines = ThingLines();
        for (var i = 0; i < lines.Count; i++)
        {
            if (i >= _things.Items.Count)
                _things.Add(lines[i]);
            else if (_things.Items[i].Value != lines[i])
                _things.Items[i].Value = lines[i];
        }
        while (_things.Items.Count > lines.Count)
            _things.RemoveAt(_things.Items.Count - 1);
    }

    /// <summary>What the plan's value says: where the cursor is, and what
    /// is under it or carried.</summary>
    public string Here
    {
        get
        {
            var at = $"{RoomReading.Metres(_cursor[0])}, {RoomReading.Metres(_cursor[1])}, {RoomReading.Metres(_cursor[2])}";
            if (_carrying is { } carried && carried < _room.Things.Count)
                return $"{at}, carrying {_room.Things[carried].Name}";
            var outside = _cursor[0] < 0 || _cursor[1] < 0 || _cursor[2] < 0
                || _cursor[0] > _room.Width || _cursor[1] > _room.Depth || _cursor[2] > _room.Height;
            var near = _room.Near(_cursor) is { } i ? $", {_room.Things[i].Name}" : "";
            return $"{at}{near}{(outside ? ", outside the room" : "")}";
        }
    }

    public string Where()
    {
        var near = _room.Near(_cursor) is { } i ? $"{_room.Things[i].Name}, {_room.Things[i].What}. " : "";
        return $"{near}{RoomReading.Metres(_cursor[0])} metres east, {RoomReading.Metres(_cursor[1])} north, "
            + $"{RoomReading.Metres(_cursor[2])} up; {_room.FromListener(_cursor)}.";
    }

    public void Move(double east, double north, double up)
    {
        _cursor[0] = Math.Round(_cursor[0] + east, 2);
        _cursor[1] = Math.Round(_cursor[1] + north, 2);
        _cursor[2] = Math.Round(_cursor[2] + up, 2);
        Carry();
    }

    public void Floor()
    {
        _cursor[2] = 0;
        Carry();
    }

    /// <summary>What is carried goes where the cursor is.</summary>
    private void Carry()
    {
        if (_carrying is not { } i || i >= _room.Things.Count)
            return;
        var thing = _room.Things[i];
        _send(new SetRest(_id, (uint)thing.X, (float)_cursor[0]));
        _send(new SetRest(_id, (uint)thing.Y, (float)_cursor[1]));
        _send(new SetRest(_id, (uint)thing.Z, (float)_cursor[2]));
    }

    public string PickOrPut()
    {
        if (_carrying is { } carried)
        {
            _carrying = null;
            return $"Put {_room.Things[carried].Name} down at {Here}.";
        }
        if (_room.Near(_cursor) is not { } i)
            return "Nothing here to pick up.";
        _carrying = i;
        Array.Copy(_room.Places[i], _cursor, 3);
        return $"Picked up {_room.Things[i].Name}.";
    }

    public string ListenHere()
    {
        if (_room.Things.FirstOrDefault(t => t.Object == 0 && t.Name == "listener") is not { } listener)
            return "This kit has no listener.";
        _send(new SetRest(_id, (uint)listener.X, (float)_cursor[0]));
        _send(new SetRest(_id, (uint)listener.Y, (float)_cursor[1]));
        _send(new SetRest(_id, (uint)listener.Z, (float)_cursor[2]));
        return "The listener is here.";
    }

    public void GoToListener() => Array.Copy(_room.Listener, _cursor, 3);

    public void NextThing(int by)
    {
        if (_room.Places.Count == 0)
            return;
        _next = ((_next + by) % _room.Places.Count + _room.Places.Count) % _room.Places.Count;
        Array.Copy(_room.Places[_next], _cursor, 3);
    }
}
