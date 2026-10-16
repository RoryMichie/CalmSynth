"""Writes flows/dx7.batch.txt, the calmsynth batch that builds the DX7 flow (flows/README.md,
section 2): python flows/dx7.py, then
calmsynth new x.calmsynth; calmsynth batch flows/dx7.batch.txt --patch x.calmsynth;
calmsynth save-flow DX7 flows/dx7.calmflow --patch x.calmsynth.

Every number is an exposed control, the kit's or the LFO's own input shown by its label, which
costs nothing while the patch plays; every choice is a choice control, its options the panel's
words, into the input by a modulation. The DX7 import (docs/cli/import-dx7.md) sets the numbers
on the kit and the LFO, and the choices on their controls, named "dx7 " and the label."""

lines = []
def say(*parts):
    lines.append(" ".join(parts))
def q(text):
    return '"' + text + '"'

F = "DX7"
KIT = "dx7 kit"
LFO = "dx7 lfo"
say("# The Yamaha DX7 as a flow: a classic FM kit under the DX7's laws and a DX7 LFO, every")
say("# number of a voice a control in the DX7's own numbers, in the order of its panel.")
say("insert flow free --name", F)
say("setting", F, "description", q("A Yamaha DX7: six operators in one of its 32 algorithms, each with its own envelope, output level, keyboard scaling, and frequency, a pitch envelope, and one LFO for every voice, every number as the DX7's panel shows it, 0 to 99 and the like, and what it is in hertz, seconds, or decibels said beside it. Its laws are the DX7's, as Dexed measured them: levels, times, and pitches to the step. calmsynth import makes a patch of it from a DX7 voice or bank."))
say("setting", F, "version 3")

def module(kind, name, place="free"):
    say("insert", q(kind), place, "--name", q(name), "--flow", F)

def control(name, category, label, description, kind="number", unit=None, low=None, high=None, options=None, rest=None):
    module("control", name)
    say("setting", q(name), "type", q(kind))
    say("setting", q(name), "label", q(label))
    say("setting", q(name), "category", q(category))
    say("setting", q(name), "description", "--", q(description))
    if kind == "number":
        if unit:
            say("setting", q(name), "unit", unit)
        say("setting", q(name), "lowest", "--", str(low))
        say("setting", q(name), "highest", "--", str(high))
        if rest is not None:
            say("set", q(name), "value", "--", str(rest))
    elif kind == "choice":
        say("setting", q(name), "options", "--", q(options))
        if rest is not None:
            say("set", q(name), "choice", str(rest))

def mod(frm, out, to, inp, low, high, name):
    say("modulate", "--name", q(name), q(frm), q(out), q(to), q(inp), "--", str(low), str(high))

def number(label, category, description, low, high, rest, port, unit=None, to=KIT, fitted=None):
    """An exposed control: the port of the kit or the LFO itself, shown by the label, resting at
    the DX7's initial voice. It passes nothing, so it costs nothing while the patch plays; the
    port's own range and nudge are the DX7's. low, high, and unit are the port's own. fitted,
    "low", "middle", or "high", chooses it for the controller's fitter at that confidence."""
    name = "dx7 " + label
    module("control", name)
    say("setting", q(name), "type", "exposed")
    say("setting", q(name), "label", q(label))
    say("setting", q(name), "category", q(category))
    say("setting", q(name), "description", "--", q(description))
    say("setting", q(name), "exposes", q(to))
    say("setting", q(name), "part", q(port))
    if fitted:
        say("setting", q(name), "fitted", q(fitted + " confidence"))
    say("set", q(to), q(port), "--", str(rest))

def choice(label, category, description, options, rest, port, to=KIT):
    """A choice control onto a port of the kit or the LFO: option 1 is 0, option 2 is 1, and so on."""
    name = "dx7 " + label
    count = len(options.split(","))
    control(name, category, label, description, kind="choice", options=options, rest=rest)
    say("set", q(to), q(port), "--", "0")
    mod(name, "choice", to, port, 0, count - 1, name + " in")

# ---- The sound ----
module("classic fm", KIT)
say("setting", q(KIT), "laws", "DX7")
say("setting", q(KIT), "grit", "on")
module("dx7 lfo", LFO)
say("connect", q(LFO), "LFO", q(KIT), q("LFO"))
say("connect", q(LFO), "fade", q(KIT), q("LFO fade"))
# Dexed plays a carrier at full an eighth as loud as the kit; through a voice sum at its usual
# quarter, this half makes the flow as loud as Dexed.
module("gain", "dx7 level")
say("set", q("dx7 level"), "amplitude", "--", "0.5")
say("connect", q(KIT), "audio", q("dx7 level"), "audio")
say("connect", q("dx7 level"), "audio", q("voice sum"), "audio")

# The formulas that say a level, a time, or a frequency (docs/engine/flows.md, section 6).
DB = "if({v} >= 20, 0.75 * ({v} - 99), -60 - 1.8 * (19 - {v}))"
FALL = "3824 * 65536 / ((4 + mod(floor({v} * 41 / 64), 4)) * 2 ^ (8 + floor(floor({v} * 41 / 64) / 4))) * 64 / 44100"

# ---- Voice ----
V = "Voice"
number("algorithm", V, "Which of the DX7's 32 algorithms the six operators play in: which are carriers, heard, and which modulate which. 1 is two stacks, 2 into 1 and 6 into 5 into 4 into 3; 5 is three pairs, the electric piano's; 32 is six carriers alone, an organ. Each has one operator with feedback, the top of a stack.", 1, 32, 1, "algorithm")
number("feedback", V, "0 to 7: how much of the feedback operator's own output goes back into it. At 6 a sine has turned to a bright saw; at 7 it is nearly noise. In algorithms 4 and 6 it comes round a loop from the operator below, and there and in 32 it is quieter.", 0, 7, 0, "feedback", fitted="low")
# The Mark I's grit, the kit's own switch shown as it is.
module("control", "dx7 grit")
say("setting", q("dx7 grit"), "type", "exposed")
say("setting", q("dx7 grit"), "label", q("grit"))
say("setting", q("dx7 grit"), "category", q(V))
say("setting", q("dx7 grit"), "description", "--", q("On, the sine and the levels are worked in whole numbers as the DX7 Mark I's chips and Dexed's Mark I engine work them, with Dexed's 16-bit output: a faint noise floor 60 to 90 dB down and a little aliasing, the DX7's own grit. Off, a clean sine."))
say("setting", q("dx7 grit"), "exposes", q(KIT))
say("setting", q("dx7 grit"), "part", q("grit"))
choice("oscillator key sync", V, "On, every operator's wave starts at the beginning of its cycle at each note, so every note begins alike; off, they run on, and notes begin differently.", "off, on", 2, "oscillator key sync")
number("transpose", V, "The whole voice up or down, in semitones, two octaves either way; its keyboard scaling moves with it, as the DX7's transpose moves the keyboard. The DX7 shows it as the key that plays middle C: C3 at 0, C2 at -12.", -24, 24, 0, "pitch", unit="semitones")

# ---- The operators ----
for n in range(1, 7):
    O = f"Operator {n}"
    o = f"operator {n}"
    p = lambda part: f"{o} {part}"
    lab = lambda part: f"{o} {part}"
    var = lambda part: f"operator_{n}_" + part.replace(" ", "_")
    ratio = f"if({var('frequency coarse')} == 0, 0.5, {var('frequency coarse')}) * (1 + {var('frequency fine')} / 100)"
    fixed = f"10 ^ (mod({var('frequency coarse')}, 4) + {var('frequency fine')} / 100)"
    choice(lab("oscillator mode"), O, "Ratio, the operator plays a multiple of the note; fixed, a frequency in hertz whatever the key, as a drum or a bell's clang wants.", "ratio, fixed", 1, p("oscillator mode"))
    number(lab("frequency coarse"), O, f"0 to 31. In ratio mode, the multiple of the note, 0 being a half; fixed, 1, 10, 100, or 1000 hertz, over and over. As set, a ratio of {{{ratio}}}, or fixed, {{{fixed}}} Hz.", 0, 31, 1, p("frequency coarse"))
    number(lab("frequency fine"), O, f"0 to 99. In ratio mode, up to 99 hundredths more of the coarse ratio; fixed, up to just short of ten times its frequency. As set, a ratio of {{{ratio}}}, or fixed, {{{fixed}}} Hz.", 0, 99, 0, p("frequency fine"))
    number(lab("detune"), O, "-7 to 7: the operator a little sharp or flat, about {value} cents around A 440 and more in the bass. Two operators detuned apart beat slowly. A fixed operator only goes up.", -7, 7, 0, p("detune"))
    for r in range(1, 5):
        when = "while the key is held" if r < 4 else "after the key is let go"
        number(lab(f"EG rate {r}"), O, f"0 to 99: how fast the envelope moves to level {r}, {when}. At {{value}}, a fall from the top to silence takes about {{{FALL.format(v='value')}}} seconds; a rise is quicker.", 0, 99, 99, p(f"EG rate {r}"),
               fitted="middle" if r == 2 or (n == 1 and r == 4) else None)
    for r in range(1, 5):
        what = {1: "where the attack goes", 2: "where the first decay goes", 3: "held while the key is", 4: "where the release ends, and where the next note starts from"}[r]
        number(lab(f"EG level {r}"), O, f"0 to 99, {what}. At {{value}}, about {{{DB.format(v='value')}}} dB from the top.", 0, 99, 0 if r == 4 else 99, p(f"EG level {r}"),
               fitted="middle" if n == 1 and r == 3 else None)
    number(lab("break point"), O, "0 to 99: the key where keyboard level scaling begins, 0 being A-1, 39 C3 (middle C), and 99 C8. At {value}, MIDI key {value + 21}.", 0, 99, 39, p("break point"))
    curves = "-LIN, -EXP, +EXP, +LIN"
    choice(lab("left curve"), O, "How the level changes below the break point: falling in a straight line, falling exponentially (slowly, then fast), rising exponentially, or rising in a straight line.", curves, 1, p("left curve"))
    choice(lab("right curve"), O, "How the level changes above the break point: falling in a straight line, falling exponentially (slowly, then fast), rising exponentially, or rising in a straight line.", curves, 1, p("right curve"))
    number(lab("left depth"), O, "0 to 99: how far the level changes below the break point. With a straight curve, about {value * 0.241} dB an octave.", 0, 99, 0, p("left depth"))
    number(lab("right depth"), O, "0 to 99: how far the level changes above the break point. With a straight curve, about {value * 0.241} dB an octave.", 0, 99, 0, p("right depth"))
    number(lab("rate scaling"), O, "0 to 7: how much faster the envelope runs the higher the key, as a piano's top notes die sooner. At {value}, about {2 ^ (floor(value * 29 / 8) / 4)} times as fast at C7 as at A0.", 0, 7, 0, p("rate scaling"))
    number(lab("output level"), O, "0 to 99: the operator's level. As a carrier, how loud it is; as a modulator, how bright it turns the operator it feeds. At {value}, about {" + DB.format(v="value") + "} dB from the top.", 0, 99, 99 if n == 1 else 0, p("output level"), fitted="middle")
    number(lab("velocity sensitivity"), O, "0 to 7: how much the level follows how hard the key is struck. At 0 not at all; at 7 a middling touch is about 10 dB below a hard one, and the softest all but silent.", 0, 7, 0, p("velocity sensitivity"))
    number(lab("amplitude modulation sensitivity"), O, "0 to 3: how much the LFO's amplitude modulation, and the controllers assigned to amplitude, take from this operator: on a carrier, tremolo; on a modulator, a shimmer of brightness.", 0, 3, 0, p("amplitude modulation sensitivity"))

# ---- Pitch EG ----
P = "Pitch EG"
for r in range(1, 5):
    number(f"pitch EG rate {r}", P, f"0 to 99: how fast the pitch moves to level {r}, in octaves at an even speed.", 0, 99, 99, f"pitch EG rate {r}")
for r in range(1, 5):
    number(f"pitch EG level {r}", P, "0 to 99: 50 is the note as played; near 50 each step is about a third of a semitone, and the steps grow to four octaves down at 0 and about four up at 99." + (" The pitch starts here, and ends here after the key is let go." if r == 4 else ""), 0, 99, 50, f"pitch EG level {r}")

# ---- LFO ----
L = "LFO"
choice("LFO wave", L, "The LFO's wave.", "triangle, saw down, saw up, square, sine, sample and hold", 1, "wave", to=LFO)
number("LFO speed", L, "0 to 99: how fast the LFO runs. At {value}, about {if(value < 64, 0.07 + 0.163 * value, 10.5 * 2 ^ ((value - 63) / 15.8))} Hz.", 0, 99, 35, "speed", to=LFO)
number("LFO delay", L, "0 to 99: how long the LFO waits after a key pressed after silence before it fades in. At {value}, about {if(value == 0, 0, 2 ^ 31 / (25190424 * (16 + mod(99 - value, 16)) * 2 ^ (1 + floor((99 - value) / 16))))} seconds, and as long again or less to fade in.", 0, 99, 0, "delay", to=LFO)
number("LFO pitch modulation depth", L, "0 to 99: how much the LFO bends the pitch, by the pitch modulation sensitivity: vibrato.", 0, 99, 0, "LFO pitch modulation depth")
number("LFO amplitude modulation depth", L, "0 to 99: how much the LFO takes from the level of each operator with an amplitude modulation sensitivity: tremolo, or a shimmer of brightness.", 0, 99, 0, "LFO amplitude modulation depth")
choice("LFO key sync", L, "On, the LFO starts from the top of its cycle at a key pressed after silence; off, it runs on. There is one LFO for every voice, as on the DX7.", "off, on", 2, "key sync", to=LFO)
number("LFO pitch modulation sensitivity", L, "0 to 7: how far the LFO's pitch modulation, and the controllers assigned to pitch, reach. At 3 the deepest vibrato is about a semitone and a half either way; at 7 about an octave.", 0, 7, 3, "LFO pitch modulation sensitivity")

# ---- The controllers, the DX7's function settings for the instrument ----
for C, c, wheel in (("Modulation wheel", "modulation wheel", True), ("Aftertouch", "aftertouch", False)):
    what = "the modulation wheel" if wheel else "pressing a held key harder"
    number(f"{c} range", C, f"0 to 99: how far {what} reaches on what it is assigned to. On the DX7 this belongs to the instrument, not the voice; a voice imported keeps it as it is here.", 0, 99, 99 if wheel else 0, f"{c} range")
    choice(f"{c} pitch", C, f"On, {what} brings in vibrato from the LFO, by its pitch modulation sensitivity, whatever the LFO's own depth.", "off, on", 2 if wheel else 1, f"{c} pitch")
    choice(f"{c} amplitude", C, f"On, {what} brings in the LFO's amplitude modulation, on the operators with an amplitude modulation sensitivity.", "off, on", 1, f"{c} amplitude")
    choice(f"{c} EG bias", C, f"On, {what} sets the level of the operators with an amplitude modulation sensitivity: nothing at rest, full at its top.", "off, on", 1, f"{c} EG bias")

open("flows/dx7.batch.txt", "w", encoding="utf-8").write("\n".join(lines) + "\n")
