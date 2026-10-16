"""Writes flows/minimoog.batch.txt, the calmsynth batch that builds the Minimoog flow
(flows/README.md): python flows/minimoog.py, then
calmsynth new x.calmsynth; calmsynth batch flows/minimoog.batch.txt --patch x.calmsynth;
calmsynth save-flow Minimoog flows/minimoog.calmflow --patch x.calmsynth."""

lines = []
def say(*parts):
    lines.append(" ".join(parts))
def q(text):
    return '"' + text + '"'

F = "Minimoog"
say("# The Minimoog Model D as a flow, its panel's sections as categories, left to right.")
say("insert flow free --name", F)
say("setting", F, "description", q("A Minimoog Model D: three oscillators, a mixer with noise, the 24 dB ladder filter, and two contours, laid out as its panel is, left to right: Controllers, Oscillator Bank, Mixer, Modifiers, Output. It was a monophonic instrument with glide: set the patch to mono with glide to play it as one."))
say("setting", F, "version 3")

def module(kind, name, place="free"):
    say("insert", q(kind), place, "--name", q(name), "--flow", F)

def control(name, category, label, description, kind="number", unit=None, low=None, high=None, options=None, rest=None,
            fitted=None):
    """fitted, "low", "middle", or "high", chooses a number for the controller's fitter at that
    confidence."""
    module("control", name)
    say("setting", q(name), "type", q(kind))
    say("setting", q(name), "label", q(label))
    say("setting", q(name), "category", q(category))
    say("setting", q(name), "description", q(description))
    if kind == "number":
        if unit:
            say("setting", q(name), "unit", unit)
        say("setting", q(name), "lowest", "--", str(low))
        say("setting", q(name), "highest", "--", str(high))
        if rest is not None:
            say("set", q(name), "value", "--", str(rest))
        if fitted:
            say("setting", q(name), "fitted", q(fitted + " confidence"))
    elif kind == "choice":
        say("setting", q(name), "options", q(options))
        if rest is not None:
            say("set", q(name), "choice", str(rest))

def mod(frm, out, to, inp, low, high, name, combines=None):
    say("modulate", "--name", q(name), q(frm), q(out), q(to), q(inp), "--", str(low), str(high))
    if combines:
        say("combines", q(name), combines)

# ---- Sound ----
waves12 = ["1 - 4 * abs(x - 0.5)",                         # triangle
           "0.5 * (1 - 4 * abs(x - 0.5)) + 0.5 * (2 * x - 1)", # tri-saw
           "2 * x - 1",                                     # reverse saw
           "if(x < 0.5, 1, -1)",                            # square
           "if(x < 0.3, 1, -1) + 0.4",                      # wide pulse
           "if(x < 0.1, 1, -1) + 0.8"]                      # narrow pulse
waves3 = ["1 - 4 * abs(x - 0.5)", "2 * x - 1", "1 - 2 * x",
          "if(x < 0.5, 1, -1)", "if(x < 0.3, 1, -1) + 0.4", "if(x < 0.1, 1, -1) + 0.8"]
for n, waves in ((1, waves12), (2, waves12), (3, waves3)):
    osc = f"moog osc {n}"
    module("wavetable", osc)
    say("voicing", q(osc), "per-voice")
    say("setting", q(osc), q("key tracking"), "1")
    say("setting", q(osc), "retrigger", q("free running"))
    say("setting", q(osc), "interpolation", q("instant step"))
    for frame, wave in enumerate(waves, 1):
        say("table wave", q(osc), q(wave), "--frames", str(frame))
    mix = f"moog mix {n}"
    module("gain", mix)
    say("connect", q(osc), "audio", q(mix), "audio")
module("white noise", "moog white")
module("pink noise", "moog pink")
for colour in ("white", "pink"):
    say("voicing", q(f"moog {colour}"), "per-voice")
    module("gain", f"moog {colour} level")
    say("connect", q(f"moog {colour}"), "audio", q(f"moog {colour} level"), "audio")
module("gain", "moog mix noise")
say("connect", q("moog white level"), "audio", q("moog mix noise"), "audio")
say("connect", q("moog pink level"), "audio", q("moog mix noise"), "audio")
module("ladder low pass 24 dB", "moog filter")
for source in ("moog mix 1", "moog mix 2", "moog mix 3", "moog mix noise"):
    say("connect", q(source), "audio", q("moog filter"), "audio")
module("gain", "moog vca")
say("connect", q("moog filter"), "audio", q("moog vca"), "audio")
module("gain", "moog volume")
say("connect", q("moog vca"), "audio", q("moog volume"), "audio")
say("connect", q("moog volume"), "audio", q("voice sum"), "audio")
module("envelope", "moog filter contour")
module("envelope", "moog loudness contour")
for env in ("moog filter contour", "moog loudness contour"):
    say("set", q(env), "attack 0")
    say("set", q(env), "decay 0")
    say("set", q(env), "sustain 0")
    say("set", q(env), "release 0.01")
    say("setting", q(env), q("decay shape"), "exponential")
    say("setting", q(env), q("release shape"), "exponential")
mod("moog loudness contour", "level", "moog vca", "amplitude", 0, 1, "moog vca by contour")

# ---- Controllers ----
CTRL = "Controllers"
control("moog tune", CTRL, "tune", "The whole instrument up or down, in semitones, for every oscillator.", unit="semitones", low=-2, high=2, rest=0)
control("moog modulation mix", CTRL, "modulation mix", "What the modulation wheel sends, from oscillator 3 alone at 0 to noise alone at 10. At {value}, {10 * (10 - value)} percent oscillator 3 and {10 * value} percent noise. The modulation switches say where it goes.", low=0, high=10, rest=0)

# ---- Oscillator bank ----
OB = "Oscillator Bank"
control("moog osc mod", OB, "oscillator modulation", "On, the modulation wheel bends oscillators 1 and 2 by the modulation mix, up to 7 semitones either way at the wheel's top: vibrato from oscillator 3 in its LO range, or a rough warble from noise.", kind="choice", options="off, on", rest=1)
ranges = "LO, 32', 16', 8', 4', 2'"
for n in (1, 2, 3):
    cat = f"{OB}, Oscillator {n}"
    lower = f"oscillator {n}"
    rng = f"moog range {n}"
    control(rng, cat, f"{lower} range", "The octave, in feet as organ stops are: 32' two octaves below 8', which plays the key as written, 2' two octaves above; LO is far below hearing, " + ("for oscillator 3 an LFO of about 7 hertz." if n == 3 else "a slow wobble rather than a note."), kind="choice", options=ranges, rest=4 if n != 3 else 3)
    rmap = f"moog range map {n}"
    module("map", rmap)
    say("setting", q(rmap), "entries 6")
    for entry, (inn, out) in enumerate(zip(range(1, 7), (-72, -24, -12, 0, 12, 24)), 1):
        say("set", q(rmap), q(f"entry {entry} in"), str(inn))
        say("set", q(rmap), q(f"entry {entry} out"), "--", str(out))
    mod(rng, "choice", rmap, "in", 1, 6, f"moog range in {n}")
    mod(rmap, "out", f"moog osc {n}", "pitch", -72, 24, f"moog range pitch {n}")
    mod("moog tune", "value", f"moog osc {n}", "pitch", -2, 2, f"moog tune pitch {n}")
    if n != 1:
        freq = f"moog frequency {n}"
        control(freq, cat, f"{lower} frequency", "The oscillator against oscillator 1, in semitones, 7 either way: a little for a beating chorus, 7 for a fifth.", unit="semitones", low=-7, high=7, rest=0.08 if n == 2 else 0)
        mod(freq, "value", f"moog osc {n}", "pitch", -7, 7, f"moog frequency pitch {n}")
    wave = f"moog waveform {n}"
    names = "triangle, tri-saw, reverse saw, square, wide pulse, narrow pulse" if n != 3 else "triangle, reverse saw, saw, square, wide pulse, narrow pulse"
    control(wave, cat, f"{lower} waveform", "The shape the oscillator plays. The saws are the brightest, the triangle the softest, the narrow pulse thin and nasal.", kind="choice", options=names, rest=3 if n != 3 else 4)
    mod(wave, "choice", f"moog osc {n}", "frame", 0, 1, f"moog waveform frame {n}")
cat3 = f"{OB}, Oscillator 3"
control("moog osc 3 control", cat3, "oscillator 3 control", "On, oscillator 3 follows the keyboard as the others do; off, it stays where its range and frequency put it whatever the key, as a drone, or in LO as an LFO for the modulation wheel.", kind="choice", options="off, on", rest=2)
module("gain", "moog osc 3 keyboard")
say("connect note pitch", q("moog osc 3 keyboard"), "audio")
mod("moog osc 3 control", "option 1", "moog osc 3 keyboard", "amplitude", 0, 1, "moog osc 3 keyboard off")
mod("moog osc 3 keyboard", "audio", "moog osc 3", "pitch", 1, -1, "moog osc 3 unkeyed")

# ---- Modulation ----
module("dry wet", "moog mod mix")
say("connect", q("moog osc 3"), "audio", q("moog mod mix"), "dry")
say("connect", q("moog white"), "audio", q("moog mod mix"), "wet")
say("set", q("moog mod mix"), q("dry level"), "0")
say("set", q("moog mod mix"), q("wet level"), "0")
mod("moog modulation mix", "value", "moog mod mix", "dry level", 1, 0, "moog mod dry", "adds")
mod("moog modulation mix", "value", "moog mod mix", "wet level", 0, 1, "moog mod wet", "adds")
module("gain", "moog wheel")
say("connect", q("moog mod mix"), "audio", q("moog wheel"), "audio")
mod("note", "mod wheel", "moog wheel", "amplitude", 0, 1, "moog wheel amount")
module("gain", "moog osc mod amount")
say("connect", q("moog wheel"), "audio", q("moog osc mod amount"), "audio")
mod("moog osc mod", "option 2", "moog osc mod amount", "amplitude", 0, 1, "moog osc mod on")
for n in (1, 2):
    mod("moog osc mod amount", "audio", f"moog osc {n}", "pitch", -7, 7, f"moog osc mod pitch {n}")

# ---- Mixer ----
MX = "Mixer"
for n in (1, 2, 3):
    vol = f"moog volume {n}"
    sw = f"moog switch {n}"
    control(vol, MX, f"oscillator {n} volume", "Into the filter, from 0 to 10. Past about 5, with two or three oscillators up, the filter is driven into saturation, as on the Model D.".replace("{n}", str(n)), low=0, high=10, rest={1: 8, 2: 6, 3: 0}[n],
            fitted="middle" if n == 1 else None)
    control(sw, MX, f"oscillator {n} on", "On or off into the mixer.", kind="choice", options="off, on", rest=2 if n != 3 else 1)
    mod(vol, "value", f"moog mix {n}", "amplitude", 0, 1.2, f"moog mix level {n}")
    mod(sw, "option 2", f"moog mix {n}", "amplitude", 0, 1, f"moog mix on {n}")
control("moog noise volume", MX, "noise volume", "Into the filter, from 0 to 10.", low=0, high=10, rest=0)
control("moog noise on", MX, "noise on", "On or off into the mixer.", kind="choice", options="off, on", rest=1)
control("moog noise colour", MX, "noise colour", "White noise is even over every frequency and hisses; pink falls 3 dB an octave and rushes.", kind="choice", options="white, pink", rest=1)
mod("moog noise volume", "value", "moog mix noise", "amplitude", 0, 1.2, "moog noise level")
mod("moog noise on", "option 2", "moog mix noise", "amplitude", 0, 1, "moog noise switch")
mod("moog noise colour", "option 1", "moog white level", "amplitude", 0, 1, "moog noise white")
mod("moog noise colour", "option 2", "moog pink level", "amplitude", 0, 1, "moog noise pink")

# ---- Modifiers: the filter ----
FL = "Modifiers, Filter"
module("function", "moog cutoff octaves")
say("setting", q("moog cutoff octaves"), "range any")
say("setting", q("moog cutoff octaves"), "formula", q("2 ^ x"))
say("set", q("moog filter"), "cutoff 1000")
mod("moog cutoff octaves", "out", "moog filter", "cutoff", 0.5, 2, "moog cutoff from octaves", "multiplies")
control("moog cutoff", FL, "filter cutoff", "From -5 to 5, each step an octave: at {value}, {1000 * 2 ^ value} Hz before the contour and the keyboard move it.", low=-5, high=5, rest=0, fitted="low")
mod("moog cutoff", "value", "moog cutoff octaves", "x", -5, 5, "moog cutoff knob")
module("function", "moog emphasis curve")
say("setting", q("moog emphasis curve"), "range any")
say("setting", q("moog emphasis curve"), "formula", q("0.5 * 60 ^ (x / 10)"))
say("set", q("moog filter"), "Q 0")
control("moog emphasis", FL, "filter emphasis", "From 0 to 10: the filter's resonance, a peak at the cutoff that whistles near the top. At {value}, a Q of {0.5 * 60 ^ (value / 10)}.", low=0, high=10, rest=3, fitted="middle")
mod("moog emphasis", "value", "moog emphasis curve", "x", 0, 10, "moog emphasis knob")
# Out into the Q unchanged: a modulation maps the curve's own ends onto themselves.
mod("moog emphasis curve", "out", "moog filter", "Q", 0.5 * 60 ** -0.1, 0.5 * 60 ** 0.1, "moog emphasis Q", "adds")
control("moog contour amount", FL, "filter amount of contour", "From 0 to 10: how far the filter contour opens the cutoff, up to 5 octaves at 10. At {value}, {value / 2} octaves at the contour's top.", low=0, high=10, rest=6, fitted="middle")
module("gain", "moog contour depth")
say("connect", q("moog filter contour"), "level", q("moog contour depth"), "audio")
mod("moog contour amount", "value", "moog contour depth", "amplitude", 0, 1, "moog contour amount knob")
mod("moog contour depth", "audio", "moog cutoff octaves", "x", -5, 5, "moog contour octaves")
control("moog keyboard 1", FL, "filter keyboard control 1", "On, the cutoff follows the keyboard by a third, an octave up the keys moving it a third of an octave. With control 2 too, it follows the keyboard fully.", kind="choice", options="off, on", rest=2)
control("moog keyboard 2", FL, "filter keyboard control 2", "On, the cutoff follows the keyboard by two thirds. With control 1 too, it follows fully, so the emphasis whistles in tune.", kind="choice", options="off, on", rest=1)
module("gain", "moog keyboard tracking")
say("set", q("moog keyboard tracking"), "amplitude 0")
say("connect note pitch", q("moog keyboard tracking"), "audio")
mod("moog keyboard 1", "option 2", "moog keyboard tracking", "amplitude", 0, 1 / 3, "moog keyboard third", "adds")
mod("moog keyboard 2", "option 2", "moog keyboard tracking", "amplitude", 0, 2 / 3, "moog keyboard two thirds", "adds")
mod("moog keyboard tracking", "audio", "moog cutoff octaves", "x", -1 / 12, 1 / 12, "moog keyboard octaves")
control("moog filter mod", FL, "filter modulation", "On, the modulation wheel moves the cutoff by the modulation mix, up to 2 octaves either way at the wheel's top.", kind="choice", options="off, on", rest=1)
module("gain", "moog filter mod amount")
say("connect", q("moog wheel"), "audio", q("moog filter mod amount"), "audio")
mod("moog filter mod", "option 2", "moog filter mod amount", "amplitude", 0, 1, "moog filter mod on")
mod("moog filter mod amount", "audio", "moog cutoff octaves", "x", -2, 2, "moog filter mod octaves")

# ---- Modifiers: the contours ----
for which, env, defaults in (("filter", "moog filter contour", (0.005, 0.4, 3)), ("loudness", "moog loudness contour", (0.002, 0.5, 8))):
    cat = f"Modifiers, {which.capitalize()} contour"
    a, d, s = defaults
    control(f"moog {which} attack", cat, f"{which} contour attack", "From a millisecond to 10 seconds: how long the contour takes to rise at a key.", unit="seconds", low=0.001, high=10, rest=a, fitted="middle")
    control(f"moog {which} decay", cat, f"{which} contour decay", "From 4 milliseconds to 35 seconds: how long it takes to fall 60 dB to the sustain, and, with the decay switch on, after the key is let go.", unit="seconds", low=0.004, high=35, rest=d, fitted="middle")
    control(f"moog {which} sustain", cat, f"{which} contour sustain", "From 0 to 10: where the contour stays while the key is held. At {value}, {10 * value} percent.", low=0, high=10, rest=s, fitted="middle")
    mod(f"moog {which} attack", "value", env, "attack", 0.001, 10, f"moog {which} attack time")
    mod(f"moog {which} decay", "value", env, "decay", 0.004, 35, f"moog {which} decay time")
    mod(f"moog {which} sustain", "value", env, "sustain", 0, 1, f"moog {which} sustain level")
    rel = f"moog {which} release"
    module("gain", rel)
    say("connect", q(f"moog {which} decay"), "value", q(rel), "audio")
control("moog decay switch", "Modifiers", "decay", "On, both contours fall after the key is let go as their decays say; off, the sound stops almost at once.", kind="choice", options="off, on", rest=1)
for which, env in (("filter", "moog filter contour"), ("loudness", "moog loudness contour")):
    rel = f"moog {which} release"
    mod("moog decay switch", "option 2", rel, "amplitude", 0, 1, f"moog {which} release on")
    mod(rel, "audio", env, "release", -1, 1, f"moog {which} release time", "adds")

# ---- Output ----
control("moog output volume", "Output", "volume", "From 0 to 10, of what the Minimoog gives out.", low=0, high=10, rest=7)
mod("moog output volume", "value", "moog volume", "amplitude", 0, 1, "moog output level")

open("flows/minimoog.batch.txt", "w", encoding="utf-8").write("\n".join(lines) + "\n")
