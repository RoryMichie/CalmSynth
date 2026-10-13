"""Writes flows/obxa.batch.txt, the Oberheim OB-Xa (flows/obxa.README.md).
python flows/build.py obxa builds flows/obxa.calmflow."""

from analog import Flow, q

f = Flow("OB-Xa", "ob",
         "An Oberheim OB-Xa: two oscillators a voice, each a saw and a pulse switched on or off, the second detuned and synced to the first if wished; noise at the filter; a filter of 12 dB, the Oberheim SEM's state-variable sound, or of 24 dB, the four-pole low pass; two envelopes; and an LFO of sine, square, or sample and hold, its depth at rest and from the modulation wheel. Each voice drifts a little from its key, by the voice detune. Laid out as its panel is, left to right: Control, Modulation, Oscillators, Filter, Filter envelope, Volume envelope. It had eight voices: set the patch to eight to play it as one.")


def fan(fn, out, targets, low, high, combines=None):
    """One output modulating several inputs alike."""
    for to, inp in targets:
        f.mod(fn, out, to, inp, low, high, combines)


def pitch_knob(name, category, label, description, rest, targets, low, high, scale=1, unit="semitones"):
    """A pitch knob, its value times the scale in semitones, added into each target's pitch,
    through a function x over any range, which declares -1 to 1 and so passes it unchanged."""
    k = f.knob(name, category, label, description, rest, low=low, high=high, unit=unit)
    fn = f.module("function", f"{name} law")
    f.say("setting", q(fn), "range any")
    f.say("setting", q(fn), "formula", q("x"))
    f.mod(k, "value", fn, "x", low * scale, high * scale)
    fan(fn, "out", targets, -1, 1)
    return k


def on_off(name, category, label, description, rest):
    return f.switch(name, category, label, description, "off, on", rest)


def depth(name, source, out="audio"):
    """A gain resting silent, a knob's law adding to its amplitude."""
    g = f.gain(name, source, out)
    f.set(g, "amplitude", 0)
    return g


# ---------------------------------------------------------------- the voices' oscillators
# Made first, so every section can reach them.
o1_saw, o1_read, o1_pulse = f.pulse_pair("osc 1")
o2_saw, o2_read, o2_pulse = f.pulse_pair("osc 2")
O1 = [(o1_saw, "pitch"), (o1_read, "pitch")]
O2 = [(o2_saw, "pitch"), (o2_read, "pitch")]
READS = [(o1_read, "phase"), (o2_read, "phase")]

# ---------------------------------------------------------------- Control
CTRL = "Control"
wheel_amt = f.knob("wheel depth", CTRL, "modulation wheel depth", "From 0 to 10: how much the modulation wheel adds to the LFO's amount, as the OB-Xa's wheel brings the LFO in. At {value} and the wheel at its top, {10 * value} percent of the depths the Modulation section sets, beside the LFO depth's own.", 0)
lfo_amt = f.knob("lfo depth", CTRL, "LFO depth", "From 0 to 10: how much of the LFO reaches its routes with the wheel down, so it is heard without a wheel. At {value}, {10 * value} percent of the depths the Modulation section sets; the wheel adds to it.", 10)
# The note's wheel comes in by a plain connection: a modulation from the note belongs to the
# patch, not the flow, and would be left behind when the flow is saved.
wheel = depth("mod wheel", "note", "mod wheel")
f.law(wheel_amt, "x", wheel, "amplitude", "adds")
# Each voice's drift: the note's random, -1 to 1, scaled by the knob, into every pitch.
drift_amt = f.knob("voice detune", CTRL, "voice detune", "From 0 to 10: each note sounding a little off its key, as the OB-Xa's voices each drift, by a random amount up to {1.5 * value} cents either way.", 2)
drift = depth("voice drift", "note", "random")
f.law(drift_amt, "x", drift, "amplitude", "adds")
fan(drift, "audio", O1 + O2, -0.15, 0.15)

# ---------------------------------------------------------------- Modulation (LFO)
MOD = "Modulation"
waves = {}
for kind, key in (("sine", "sine"), ("square", "square"), ("sample and hold", "s&h")):
    o = f.module(kind, f"lfo {key}")
    f.set(o, "frequency", 0)
    waves[key] = o
rate = f.knob("lfo rate", MOD, "LFO rate", "From 0 to 10: from 0.1 to 20 Hz in equal ratios. At {value}, {0.1 * 200 ^ (value / 10)} Hz, shared by every voice.", 5)
rate_fn = f.law(rate, "0.1 * 200 ^ x", waves["sine"], "frequency")
for key in ("square", "s&h"):
    f.mod(rate_fn, "out", waves[key], "frequency", 0.1, 20)
shape = f.switch("lfo wave", MOD, "LFO waveform", "The LFO's wave: sine; square; or sample and hold, a random step at each cycle.", "sine, square, sample and hold", 1)
lfo = f.gain("lfo wave sum")
for option, key in enumerate(("sine", "square", "s&h"), 1):
    g = f.gain(f"lfo {key} on", waves[key])
    f.opens(shape, option, g)
    f.connect(g, "audio", lfo, "audio")
# The amount in each voice: the depth at rest and the wheel's, summed.
amount = depth("lfo amount", lfo)
f.say("voicing", q(amount), "per-voice")
f.law(lfo_amt, "x", amount, "amplitude", "adds")
f.mod(wheel, "audio", amount, "amplitude", -1, 1, "adds")

fm_amt = f.knob("lfo freq", MOD, "LFO frequency modulation", "From 0 to 10: how far the LFO bends the oscillators' pitch, by the square of the knob so vibrato sits low on it. At {value}, {12 * (value / 10) ^ 2} semitones either way at the LFO's full amount.", 0)
fm = depth("lfo to freq", amount)
f.law(fm_amt, "x ^ 2", fm, "amplitude", "adds")
fm_which = f.switch("lfo freq osc", MOD, "LFO frequency modulation to", "Which oscillators the LFO bends: both, or oscillator 2 alone, which beats against 1 as it swings.", "oscillators 1 and 2, oscillator 2", 1)
fan(fm, "audio", O2, -12, 12)
fm1 = f.gain("lfo to freq 1", fm)
f.opens(fm_which, 1, fm1)
fan(fm1, "audio", O1, -12, 12)
pwm_amt = f.knob("lfo pwm", MOD, "LFO PWM", "From 0 to 10: how far the LFO swings both oscillators' pulse width. At {value}, {4 * value} percent of the cycle either way at the LFO's full amount.", 0)
pwm = depth("lfo to pw", amount)
f.law(pwm_amt, "x", pwm, "amplitude", "adds")
fan(pwm, "audio", READS, -0.4, 0.4)
fil_amt = f.knob("lfo filter", MOD, "LFO filter", "From 0 to 10: how far the LFO moves the cutoff. At {value}, {0.4 * value} octaves either way at the LFO's full amount.", 0)
fil = depth("lfo to filter", amount)
f.law(fil_amt, "x", fil, "amplitude", "adds")

# ---------------------------------------------------------------- Oscillators
OSC = "Oscillators"
pitch_knob("osc 1 freq", OSC, "oscillator 1 frequency", "From -24 to 24 semitones, over four octaves: at {value}, {value} semitones from the key.", 0, O1, -24, 24)
pitch_knob("osc 2 freq", OSC, "oscillator 2 frequency", "From -24 to 24 semitones, over four octaves: at {value}, {value} semitones from the key.", 0, O2, -24, 24)
pitch_knob("osc 2 detune", OSC, "oscillator 2 detune", "From -50 to 50 cents, to detune oscillator 2 against 1: at {value}, {value} cents.", 6, O2, -50, 50, scale=0.01, unit="none")
sync_on = on_off("sync", OSC, "sync", "On, oscillator 2 starts its cycle afresh with each of oscillator 1's, so it plays at 1's pitch and its own frequency sets its harmonics: sweep oscillator 2 for the tearing sync sound.", 1)
for osc in (o2_saw, o2_read):
    f.say("setting", q(osc), "sync", "hard")
sync = f.gain("sync", o1_saw, "phase")
f.opens(sync_on, 2, sync)
for osc in (o2_saw, o2_read):
    f.connect(sync, "audio", osc, "sync")
switches = {}
for num, saw, pulse in (("1", o1_saw, o1_pulse), ("2", o2_saw, o2_pulse)):
    switches[(num, "saw")] = (on_off(f"osc {num} saw", OSC, f"oscillator {num} saw", "The saw, on or off; with the pulse too, both are heard.", 2), saw)
    switches[(num, "pulse")] = (on_off(f"osc {num} pulse", OSC, f"oscillator {num} pulse", "The pulse, on or off; its width is the pulse width knob's.", 1), pulse)
pw = f.knob("pw", OSC, "pulse width", "From 0 to 10, both oscillators' pulses: a square at 5, narrowing towards either end, to 5 percent of the cycle at 0 and 95 at 10, which sound alike. At {value}, {5 + 9 * value} percent.", 5)
for read in (o1_read, o2_read):
    f.set(read, "phase", 0)
pw_fn = f.law(pw, "0.05 + 0.9 * x", o1_read, "phase")
f.mod(pw_fn, "out", o2_read, "phase", 0.05, 0.95)

# ---------------------------------------------------------------- Filter
FL = "Filter"
mixer = f.gain("mixer")
for (num, wave), (sw, src) in switches.items():
    g = f.gain(f"osc {num} {wave} on", src, amplitude=0)
    f.mod(sw, "option 2", g, "amplitude", 0, 0.5, "adds")
    f.connect(g, "audio", mixer, "audio")
noise = f.module("white noise", "noise", "per-voice")
f.say("setting", q(noise), "stereo off")
noise_amt = f.knob("noise", FL, "noise", "From 0 to 10: white noise mixed in at the filter, as loud as an oscillator at 10.", 0)
noise_g = depth("noise level", noise)
f.law(noise_amt, "0.5 * x", noise_g, "amplitude", "adds")
f.connect(noise_g, "audio", mixer, "audio")

mode = f.switch("filter mode", FL, "filter mode", "12 dB, the two-pole state-variable low pass of the Oberheim SEM, rounder, with a little saturation before it; or 24 dB, the four-pole low pass, steeper and darker below the cutoff.", "12 dB, 24 dB", 2)
sat = f.module("soft clipper", "12 dB drive")
f.connect(mixer, "audio", sat, "audio")
f.set(sat, "drive", 4)
f.say("setting", q(sat), "oversampling", q("2 times"))
svf = f.module("low pass", "12 dB")
f.connect(sat, "audio", svf, "audio")
ladder = f.module("ladder low pass 24 dB", "24 dB")
f.connect(mixer, "audio", ladder, "audio")
cut = f.octaves("cutoff octaves", ladder, "cutoff", 20)
f.set(svf, "cutoff", 20)
f.mod(cut, "out", svf, "cutoff", 0.5, 2, "multiplies")
cutoff = f.knob("cutoff", FL, "cutoff", "From 0 to 10, each step an octave: at {value}, {20 * 2 ^ value} Hz at A 4 before the envelope, keyboard, and LFO move it.", 7)
f.mod(cutoff, "value", cut, "x", 0, 10)
res = f.knob("resonance", FL, "resonance", "From 0 to 10: a peak at the cutoff. At {value}, a Q of {0.5 * 800 ^ ((value / 10) ^ 1.5)} in 24 dB, which rings hard near 10 but never sings on its own; in 12 dB a gentler {0.5 * 20 ^ ((value / 10) ^ 1.5)}, as the SEM never whistles.", 0)
f.set(ladder, "Q", 0)
f.law(res, "0.5 * 800 ^ (x ^ 1.5)", ladder, "Q")
f.set(svf, "Q", 0)
f.law(res, "0.5 * 20 ^ (x ^ 1.5)", svf, "Q", name="resonance 12 dB law")
env_amt = f.knob("env amount", FL, "envelope modulation", "From 0 to 10: how far the filter envelope opens the cutoff, an octave a step. At {value}, {value} octaves at the envelope's top.", 3)
fenv = f.module("envelope", "filter env")
env_depth = depth("filter env depth", fenv, "level")
f.law(env_amt, "x", env_depth, "amplitude", "adds")
f.mod(env_depth, "audio", cut, "x", -10, 10)
f.mod(fil, "audio", cut, "x", -4, 4)
kbd = f.switch("track", FL, "key tracking", "How far the cutoff follows the keys: off; half, half an octave for each octave; or full, so the resonance follows in tune.", "off, half, full", 3)
tracking = depth("key tracking gain", "note", "pitch")
f.mod(kbd, "option 2", tracking, "amplitude", 0, 0.5, "adds")
f.mod(kbd, "option 3", tracking, "amplitude", 0, 1, "adds")
f.mod(tracking, "audio", cut, "x", -1 / 12, 1 / 12)
filtered = f.gain("filtered")
for option, src in ((1, svf), (2, ladder)):
    g = f.gain(f"{src.removeprefix('ob ')} on", src)
    f.opens(mode, option, g)
    f.connect(g, "audio", filtered, "audio")

# ---------------------------------------------------------------- the envelopes
aenv = f.module("envelope", "volume env")
for env, cat, word, rests in ((fenv, "Filter envelope", "filter", (0, 5, 3, 4)), (aenv, "Volume envelope", "volume", (0, 5, 8, 4))):
    f.say("setting", q(env), q("decay shape"), "exponential")
    f.say("setting", q(env), q("release shape"), "exponential")
    k = f.knob(f"{word} attack", cat, f"{word} attack", "From 0 to 10: from 1 millisecond to 10 seconds in equal ratios. At {value}, {0.001 * 10000 ^ (value / 10)} seconds.", rests[0])
    f.law(k, "0.001 * 10000 ^ x", env, "attack")
    k = f.knob(f"{word} decay", cat, f"{word} decay", "From 0 to 10: from 1 millisecond to 10 seconds to fall to the sustain, in equal ratios. At {value}, {0.001 * 10000 ^ (value / 10)} seconds, as a fall of 60 dB.", rests[1])
    f.law(k, "0.001 * 10000 ^ x", env, "decay")
    k = f.knob(f"{word} sustain", cat, f"{word} sustain", "From 0 to 10: where the envelope stays while the key is held. At {value}, {10 * value} percent.", rests[2])
    f.law(k, "x", env, "sustain")
    k = f.knob(f"{word} release", cat, f"{word} release", "From 0 to 10: from 1 millisecond to 10 seconds after the key, in equal ratios. At {value}, {0.001 * 10000 ^ (value / 10)} seconds, as a fall of 60 dB.", rests[3])
    f.law(k, "0.001 * 10000 ^ x", env, "release")
    for port in ("attack", "decay", "sustain", "release"):
        f.set(env, port, 0)

vca = f.gain("vca", filtered)
f.mod(aenv, "level", vca, "amplitude", 0, 1)
f.set(vca, "dB", -0.5)
f.connect(vca, "audio", "voice sum", "audio")

f.write("flows/obxa.batch.txt")
