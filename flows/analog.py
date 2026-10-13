"""What the analog flows share (flows/README.md): a Flow writes the calmsynth batch that builds
one, a line at a time, and has the pieces an analog panel is made of: knobs in the panel's
numbers worked into natural units by a function, choices whose options open gains, oscillators
whose pulse is two saws apart in phase, and a cutoff summed in octaves.

Each analog flow is a script beside this one: python flows/<name>.py writes
flows/<name>.batch.txt, which flows/build.py builds into flows/<name>.calmflow."""

import math


def q(text):
    return '"' + str(text) + '"'


def num(value):
    """A number as the command line takes it, a minus behind --."""
    text = repr(float(value)) if isinstance(value, float) else str(value)
    return text


def evaluate(formula, x):
    return eval(formula.replace("^", "**"), {"sqrt": math.sqrt, "exp": math.exp, "log": math.log, "log10": math.log10, "abs": abs, "min": min, "max": max}, {"x": x})


def declared(formula, low, high):
    """The lowest and highest a function's formula gives over its range, as the function
    declares them, so a modulation from it by these ends passes its numbers unchanged."""
    values = [evaluate(formula, low + (high - low) * k / 2048) for k in range(2049)]
    return min(values), max(values)


class Flow:
    def __init__(self, name, prefix, description, version=1):
        self.name = name
        self.prefix = prefix
        self.lines = []
        self.say(f"# {name} as a flow (flows/README.md).")
        self.say("insert flow free --name", q(name))
        self.say("setting", q(name), "description", q(description))
        self.say("setting", q(name), "version", str(version))

    # ---- lines ----
    def say(self, *parts):
        self.lines.append(" ".join(parts))

    def n(self, name):
        """A module's name within the flow, the flow's prefix before it."""
        return f"{self.prefix} {name}"

    def module(self, kind, name, voicing=None):
        full = self.n(name)
        self.say("insert", q(kind), "free --name", q(full), "--flow", q(self.name))
        if voicing:
            self.say("voicing", q(full), voicing)
        return full

    def set(self, module, port, value):
        self.say("set", q(module), q(port), "--", num(value))

    def setting(self, module, name, value):
        self.say("setting", q(module), q(name), q(value) if isinstance(value, str) else "--", "" if isinstance(value, str) else num(value))

    def connect(self, frm, out, to, inp):
        self.say("connect", q(frm), q(out), q(to), q(inp))

    def mod(self, frm, out, to, inp, low, high, combines=None):
        name = f"{frm} {out} to {to} {inp}"
        self.taken = getattr(self, "taken", set())
        base, count = name, 1
        while name in self.taken:
            count += 1
            name = f"{base} {count}"
        self.taken.add(name)
        self.say("modulate --name", q(name), q(frm), q(out), q(to), q(inp), "--", num(low), num(high))
        if combines:
            self.say("combines", q(name), combines)
        return name

    # ---- controls ----
    def control(self, name, category, label, description, kind="number", unit=None, low=0, high=10, options=None, rest=None, shown_by=None, shown_on=None):
        full = self.module("control", f"{name} control")
        self.say("setting", q(full), "type", q(kind))
        self.say("setting", q(full), "label", q(label))
        self.say("setting", q(full), "category", q(category))
        self.say("setting", q(full), "description", q(description))
        if shown_by:
            self.say("setting", q(full), q("shown by"), q(shown_by))
            self.say("setting", q(full), q("shown on"), q(shown_on))
        if kind == "number":
            if unit:
                self.say("setting", q(full), "unit", unit)
            self.say("setting", q(full), "lowest", "--", num(low))
            self.say("setting", q(full), "highest", "--", num(high))
            if rest is not None:
                self.set(full, "value", rest)
        elif kind == "choice":
            self.say("setting", q(full), "options", q(options))
            if rest is not None:
                self.set(full, "choice", rest)
        return full

    def knob(self, name, category, label, description, rest, low=0, high=10, unit=None, **more):
        """A panel's number, in its own numbers."""
        return self.control(name, category, label, description, low=low, high=high, unit=unit, rest=rest, **more)

    def switch(self, name, category, label, description, options, rest, **more):
        return self.control(name, category, label, description, kind="choice", options=options, rest=rest, **more)

    # ---- laws ----
    def law(self, control, formula, to, inp, combines="adds", name=None, low=0, high=10):
        """The control's number, brought to x from 0 to 1 over low to high, worked by the formula
        into the input in its own units, added (or multiplied) as the formula gives it. The input's
        rest is left as it is: set it to 0 to have the formula alone."""
        fn = self.module("function", name or f"{control.removeprefix(self.prefix + ' ')} law")
        self.say("setting", q(fn), "formula", q(formula))
        self.mod(control, "value", fn, "x", 0, 1)
        lo, hi = declared(formula, 0, 1)
        self.mod(fn, "out", to, inp, lo, hi, combines)
        return fn

    def octaves(self, name, to, inp, base):
        """A sum in octaves: a function of x, 2 ^ x, over any range, multiplying the input,
        which rests at `base`. What is modulated into the function's x adds in octaves, as an
        analog synthesizer sums its control voltages."""
        fn = self.module("function", name)
        self.say("setting", q(fn), "range any")
        self.say("setting", q(fn), "formula", q("2 ^ x"))
        self.set(to, inp, base)
        self.mod(fn, "out", to, inp, 0.5, 2, "multiplies")
        return fn

    def gain(self, name, frm=None, out="audio", amplitude=None, voicing=None):
        g = self.module("gain", name, voicing)
        if frm:
            self.connect(frm, out, g, "audio")
        if amplitude is not None:
            self.set(g, "amplitude", amplitude)
        return g

    def summing(self, name, voicing=None):
        """A constant resting at 0, what is modulated onto it adding: a summing point."""
        c = self.module("constant", name, voicing)
        self.set(c, "value", 0)
        return c

    def opens(self, choice, option, gain):
        """The gain heard only while the choice rests on the option: its amplitude multiplied by
        the option's level."""
        self.mod(choice, f"option {option}", gain, "amplitude", 0, 1)

    # ---- oscillators ----
    def wave_osc(self, name, waves, voicing="per-voice", retrigger="free running"):
        """A wavetable oscillator of a frame each for the waves (formulas of x, one cycle),
        stepped between at once, following the key, running free as analog oscillators do."""
        osc = self.module("wavetable", name, voicing)
        self.say("setting", q(osc), q("key tracking"), "1")
        self.say("setting", q(osc), "retrigger", q(retrigger))
        if len(waves) > 1:
            self.say("setting", q(osc), "interpolation", q("instant step"))
        for frame, wave in enumerate(waves, 1):
            self.say("table wave", q(osc), q(wave), "--frames", str(frame))
        return osc

    def pulse_pair(self, name, voicing="per-voice"):
        """A saw and a pulse of one oscillator: the saw, a rising ramp, and the pulse, that saw
        less a second read w of a cycle on, by its phase input, which the width moves. Both
        reads step alike from the same start, so they stay locked; the pulse is high for the
        width's share of the cycle, swings 2 as the saw does, and has no offset:
            saw(t) - saw(t + w) = 2 - 2w for t within w of the cycle's end, -2w elsewhere.
        Returns the saw, the second read (whose phase rests at 0.5, a square, the width less
        than 0.5 narrowing the pulse's low part), and the pulse, a gain summing them."""
        saw = self.wave_osc(f"{name} saw", ["2 * x - 1"], voicing)
        other = self.wave_osc(f"{name} saw b", ["2 * x - 1"], voicing)
        self.set(other, "phase", 0.5)
        flip = self.gain(f"{name} saw b flipped", other, amplitude=-1)
        pulse = self.gain(f"{name} pulse")
        self.connect(saw, "audio", pulse, "audio")
        self.connect(flip, "audio", pulse, "audio")
        return saw, other, pulse

    def write(self, path):
        open(path, "w", encoding="utf-8").write("\n".join(self.lines) + "\n")
