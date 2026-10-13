"""Writes flows/prophet5.batch.txt, the Sequential Circuits Prophet-5, Rev 3 (flows/prophet5.README.md).
python flows/build.py prophet5 builds flows/prophet5.calmflow."""

from analog import Flow, q

f = Flow("Prophet-5", "prophet",
         "A Sequential Circuits Prophet-5, Rev 3: two oscillators a voice, A with a saw and a pulse and sync to B, B with a saw, a triangle, and a pulse, and a low frequency mode that makes it an LFO; noise; the four-pole low pass; two envelopes; and Poly-Mod, the filter envelope and oscillator B moving A's pitch, A's pulse width, and the cutoff at audio rate, in each voice. Laid out as its panel is, left to right: Poly-Mod, LFO, Oscillator A, Oscillator B, Mixer, Filter, Filter envelope, Amplifier envelope. It had five voices: set the patch to five to play it as one. Glide and unison are the patch's.")


def fan(fn, out, targets, low, high, combines=None):
    """One output modulating several inputs alike."""
    for to, inp in targets:
        f.mod(fn, out, to, inp, low, high, combines)


def semitone_knob(name, category, label, description, rest, targets, low=-24, high=24, quantized=True):
    """A pitch knob in semitones, into each target's pitch; quantized, it steps by whole semitones."""
    k = f.knob(name, category, label, description, rest, low=low, high=high, unit="semitones")
    fn = f.module("function", f"{name} law")
    f.say("setting", q(fn), "range any")
    f.say("setting", q(fn), "formula", q("round(x)" if quantized else "x"))
    f.mod(k, "value", fn, "x", low, high)
    fan(fn, "out", targets, -1, 1)
    return k


def on_off(name, category, label, description, rest):
    return f.switch(name, category, label, description, "off, on", rest)


# ---------------------------------------------------------------- the voices' oscillators
# Made first, so every section below can reach them.
a_saw, a_read, a_pulse = f.pulse_pair("osc a")
b_saw, b_read, b_pulse = f.pulse_pair("osc b")
b_tri = f.wave_osc("osc b tri", ["1 - 4 * abs(x - 0.5)"])
A_PITCH = [(a_saw, "pitch"), (a_read, "pitch")]
B_PITCH = [(b_saw, "pitch"), (b_read, "pitch"), (b_tri, "pitch")]

# Oscillator B's waves as switched, the one signal Poly-Mod and the mixer both take.
B = "Oscillator B"
b_wave = f.gain("osc b wave")
b_saw_on = on_off("osc b saw", B, "oscillator B saw", "The saw, on or off. Several waves on are summed.", 2)
b_tri_on = on_off("osc b tri on", B, "oscillator B triangle", "The triangle, soft and nearly pure, on or off.", 1)
b_pulse_on = on_off("osc b pulse on", B, "oscillator B pulse", "The pulse, on or off; its width is oscillator B's pulse width.", 1)
for src, sw in ((b_saw, b_saw_on), (b_tri, b_tri_on), (b_pulse, b_pulse_on)):
    g = f.gain(f"osc b {src.split()[-1]} on", src)
    f.opens(sw, 2, g)
    f.connect(g, "audio", b_wave, "audio")

# ---------------------------------------------------------------- Poly-Mod
PM = "Poly-Mod"
fenv = f.module("envelope", "filter env")
aenv = f.module("envelope", "amp env")
for env in (fenv, aenv):
    f.say("setting", q(env), q("decay shape"), "exponential")
    f.say("setting", q(env), q("release shape"), "exponential")
pm_env_amt = f.knob("pm filter env", PM, "Poly-Mod filter envelope", "From 0 to 10: how much of the filter envelope goes into Poly-Mod, whatever the filter's own envelope amount. Into frequency A it sweeps the pitch up by {0.4 * value} octaves at the envelope's top; into the filter, the cutoff as far.", 0)
pm_b_amt = f.knob("pm osc b", PM, "Poly-Mod oscillator B", "From 0 to 10: how much of oscillator B, its waves as switched, goes into Poly-Mod, at audio rate in each voice. Into frequency A it is frequency modulation, oscillator B swinging A's pitch {0.4 * value} octaves either way, clangorous and inharmonic unless B is a whole multiple of A; into the filter, a growl at B's pitch.", 0)
pm_env = f.gain("pm env depth", fenv, "level")
f.set(pm_env, "amplitude", 0)
f.law(pm_env_amt, "x", pm_env, "amplitude", "adds")
pm_b = f.gain("pm b depth", b_wave)
f.set(pm_b, "amplitude", 0)
f.law(pm_b_amt, "x", pm_b, "amplitude", "adds")
pm = f.gain("poly mod")
f.connect(pm_env, "audio", pm, "audio")
f.connect(pm_b, "audio", pm, "audio")
pm_freq_on = on_off("pm freq a", PM, "Poly-Mod frequency A", "On, Poly-Mod moves oscillator A's pitch, in octaves: up to 4 at 10.", 1)
pm_pw_on = on_off("pm pw a", PM, "Poly-Mod PW A", "On, Poly-Mod moves oscillator A's pulse width, up to 45 percent of the cycle at 10.", 1)
pm_filter_on = on_off("pm filter", PM, "Poly-Mod filter", "On, Poly-Mod moves the cutoff, in octaves: up to 4 at 10.", 1)
pm_freq = f.gain("pm to freq a", pm)
f.opens(pm_freq_on, 2, pm_freq)
fan(pm_freq, "audio", A_PITCH, -48, 48)
pm_pw = f.gain("pm to pw a", pm)
f.opens(pm_pw_on, 2, pm_pw)
f.mod(pm_pw, "audio", a_read, "phase", -0.45, 0.45)
pm_filter = f.gain("pm to filter", pm)
f.opens(pm_filter_on, 2, pm_filter)

# ---------------------------------------------------------------- LFO (wheel-mod)
LFO = "LFO"
waves = {}
for shape in ("saw", "triangle", "square"):
    o = f.module(shape, f"lfo {shape}")
    f.set(o, "frequency", 0)
    waves[shape] = o
rate = f.knob("lfo frequency", LFO, "LFO frequency", "From 0 to 10: from 0.1 to 20 Hz in equal ratios. At {value}, {0.1 * 200 ^ (value / 10)} Hz, shared by every voice.", 4)
rate_fn = f.law(rate, "0.1 * 200 ^ x", waves["saw"], "frequency")
for shape in ("triangle", "square"):
    f.mod(rate_fn, "out", waves[shape], "frequency", 0.1, 20)
lfo_sum = f.gain("lfo waves")
for shape, rest in (("saw", 1), ("triangle", 2), ("square", 1)):
    sw = on_off(f"lfo {shape} on", LFO, f"LFO {shape}", "On or off; several on are summed." if shape != "saw" else "A rising ramp, on or off; several waves on are summed.", rest)
    g = f.gain(f"lfo {shape} level", waves[shape])
    f.opens(sw, 2, g)
    f.connect(g, "audio", lfo_sum, "audio")
lfo_noise = f.module("white noise", "lfo noise", "global")
f.say("setting", q(lfo_noise), "stereo off")
mix_knob = f.knob("lfo source mix", LFO, "LFO source mix", "From 0 to 10: what the modulation wheel sends, from the LFO alone at 0 to noise alone at 10. At {value}, {10 * (10 - value)} percent LFO and {10 * value} percent noise.", 0)
lfo_part = f.gain("lfo part", lfo_sum)
f.set(lfo_part, "amplitude", 0)
f.law(mix_knob, "1 - x", lfo_part, "amplitude", "adds")
noise_part = f.gain("lfo noise part", lfo_noise)
f.set(noise_part, "amplitude", 0)
f.law(mix_knob, "x", noise_part, "amplitude", "adds", name="lfo noise law")
# The wheel: nothing at rest, the source at full at the wheel's top, in each voice.
wheel = f.gain("wheel", voicing="per-voice")
f.connect(lfo_part, "audio", wheel, "audio")
f.connect(noise_part, "audio", wheel, "audio")
f.set(wheel, "amplitude", 0)
# The note's wheel comes in by a plain connection: a modulation from the note belongs to the
# patch, not the flow, and would be left behind when the flow is saved.
wheel_in = f.gain("mod wheel")
f.connect("note", "mod wheel", wheel_in, "audio")
f.mod(wheel_in, "audio", wheel, "amplitude", -1, 1, "adds")
WHEEL = "Nothing until the modulation wheel is raised, the depth being the wheel's."
dests = (("freq a", "frequency A", f"On, the modulation wheel bends oscillator A's pitch, up to an octave either way at its top. {WHEEL}", A_PITCH, 12),
         ("freq b", "frequency B", f"On, the modulation wheel bends oscillator B's pitch, up to an octave either way at its top. {WHEEL}", B_PITCH, 12),
         ("pw a", "PW A", f"On, the modulation wheel swings oscillator A's pulse width, up to 40 percent of the cycle either way at its top. {WHEEL}", [(a_read, "phase")], 0.4),
         ("pw b", "PW B", f"On, the modulation wheel swings oscillator B's pulse width, up to 40 percent of the cycle either way at its top. {WHEEL}", [(b_read, "phase")], 0.4),
         ("filter", "filter", f"On, the modulation wheel moves the cutoff, up to 3 octaves either way at its top. {WHEEL}", None, 3))
wheel_filter = None
for key, label, desc, targets, depth in dests:
    sw = on_off(f"lfo {key}", LFO, f"LFO {label}", desc, 1)
    g = f.gain(f"wheel to {key}", wheel)
    f.opens(sw, 2, g)
    if targets:
        fan(g, "audio", targets, -depth, depth)
    else:
        wheel_filter = g

# ---------------------------------------------------------------- Oscillator A
A = "Oscillator A"
semitone_knob("osc a freq", A, "oscillator A frequency", "From -24 to 24 semitones, in whole semitones as the Prophet's knob steps: at {value}, {round(value)} semitones from the key.", 0, A_PITCH)
a_saw_on = on_off("osc a saw", A, "oscillator A saw", "The saw, on or off.", 2)
a_pulse_on = on_off("osc a pulse", A, "oscillator A pulse", "The pulse, on or off; with the saw too, both are heard.", 1)
PW_DESC = "From 0 to 10: a square at 5, narrowing towards either end, to 5 percent of the cycle at 0 and 95 at 10, which sound alike. At {value}, {5 + 9 * value} percent."
a_pw = f.knob("osc a pw", A, "oscillator A pulse width", PW_DESC, 5)
f.set(a_read, "phase", 0)
f.law(a_pw, "0.05 + 0.9 * x", a_read, "phase")
a_sync_on = on_off("osc a sync", A, "oscillator A sync", "On, oscillator A starts its cycle afresh with each of B's, so it plays at B's pitch and A's frequency sets its harmonics: sweep A for the tearing sync sound.", 1)
for osc in (a_saw, a_read):
    f.say("setting", q(osc), "sync", "hard")
sync = f.gain("sync", b_saw, "phase")
f.opens(a_sync_on, 2, sync)
for osc in (a_saw, a_read):
    f.connect(sync, "audio", osc, "sync")
a_wave = f.gain("osc a wave")
for src, sw in ((a_saw, a_saw_on), (a_pulse, a_pulse_on)):
    g = f.gain(f"osc a {src.split()[-1]} on", src)
    f.opens(sw, 2, g)
    f.connect(g, "audio", a_wave, "audio")

# ---------------------------------------------------------------- Oscillator B
semitone_knob("osc b freq", B, "oscillator B frequency", "From -24 to 24 semitones, in whole semitones as the Prophet's knob steps: at {value}, {round(value)} semitones from the key.", 0, B_PITCH)
semitone_knob("osc b fine", B, "oscillator B fine", "A semitone either way, to detune B against A: at {value}, {100 * value} cents.", 0.08, B_PITCH, low=-1, high=1, quantized=False)
b_pw = f.knob("osc b pw", B, "oscillator B pulse width", PW_DESC, 5)
f.set(b_read, "phase", 0)
f.law(b_pw, "0.05 + 0.9 * x", b_read, "phase")
b_lo = on_off("osc b lo", B, "oscillator B low frequency", "On, oscillator B drops 6 octaves, below hearing: an LFO in each voice for Poly-Mod, about 6.9 Hz from A 4 with the keyboard off and frequency at 0, from 1.7 to 27 Hz over the frequency's travel.", 1)
f.mod(b_lo, "option 2", b_saw, "pitch", 0, -72)
f.mod(b_lo, "option 2", b_read, "pitch", 0, -72)
f.mod(b_lo, "option 2", b_tri, "pitch", 0, -72)
b_kb = on_off("osc b kbd", B, "oscillator B keyboard", "Off, oscillator B ignores the keys and stays where its frequency puts it from A 4, a drone, or in low frequency an LFO at one rate for every key.", 2)
unkey = f.gain("osc b unkeyed")
f.connect("note", "pitch", unkey, "audio")
f.opens(b_kb, 1, unkey)
fan(unkey, "audio", B_PITCH, 1, -1)

# ---------------------------------------------------------------- Mixer
MX = "Mixer"
noise = f.module("white noise", "noise", "per-voice")
f.say("setting", q(noise), "stereo off")
mixer = f.gain("mixer")
for src, label, rest, scale in ((a_wave, "oscillator A", 7, 0.6), (b_wave, "oscillator B", 7, 0.6), (noise, "noise", 0, 0.4)):
    key = label.replace("oscillator ", "osc ").lower()
    k = f.knob(f"mix {key}", MX, f"mixer {label}", f"From 0 to 10: how much {label} goes into the filter. With both oscillators past about 7 the filter is pushed into a little saturation.", rest)
    g = f.gain(f"mix {key} level", src)
    f.set(g, "amplitude", 0)
    f.law(k, f"{scale} * x", g, "amplitude", "adds")
    f.connect(g, "audio", mixer, "audio")

# ---------------------------------------------------------------- Filter
FL = "Filter"
vcf = f.module("ladder low pass 24 dB", "vcf")
f.connect(mixer, "audio", vcf, "audio")
cut = f.octaves("cutoff octaves", vcf, "cutoff", 20)
cutoff = f.knob("cutoff", FL, "filter cutoff", "From 0 to 10, each step an octave: at {value}, {20 * 2 ^ value} Hz at A 4 before the envelope, keyboard, and modulation move it.", 7)
f.mod(cutoff, "value", cut, "x", 0, 10)
res = f.knob("resonance", FL, "filter resonance", "From 0 to 10: a peak at the cutoff, ringing on its own near 10. At {value}, a Q of {0.5 * 800 ^ ((value / 10) ^ 1.5)}.", 0)
f.set(vcf, "Q", 0)
f.law(res, "0.5 * 800 ^ (x ^ 1.5)", vcf, "Q")
env_amt = f.knob("env amount", FL, "filter envelope amount", "From 0 to 10: how far the filter envelope opens the cutoff, an octave a step. At {value}, {value} octaves at the envelope's top.", 4)
env_depth = f.gain("filter env depth", fenv, "level")
f.set(env_depth, "amplitude", 0)
f.law(env_amt, "x", env_depth, "amplitude", "adds")
f.mod(env_depth, "audio", cut, "x", -10, 10)
f.mod(pm_filter, "audio", cut, "x", -4, 4)
f.mod(wheel_filter, "audio", cut, "x", -3, 3)
kbd = f.switch("keyboard", FL, "filter keyboard", "How far the cutoff follows the keys: off; half, half an octave for each octave; or full, so the resonance whistles in tune.", "off, half, full", 3)
tracking = f.gain("keyboard tracking")
f.connect("note", "pitch", tracking, "audio")
f.set(tracking, "amplitude", 0)
f.mod(kbd, "option 2", tracking, "amplitude", 0, 0.5, "adds")
f.mod(kbd, "option 3", tracking, "amplitude", 0, 1, "adds")
f.mod(tracking, "audio", cut, "x", -1 / 12, 1 / 12)
# A little drive: the ladder's tanh meets the mixer's sum as it is, so two oscillators at 10 lean into it.

# ---------------------------------------------------------------- the envelopes
for env, cat, word in ((fenv, "Filter envelope", "filter"), (aenv, "Amplifier envelope", "amplifier")):
    key = word.split()[0]
    rests = (0, 5, 3, 4) if key == "filter" else (0, 5, 8, 4)
    k = f.knob(f"{key} attack", cat, f"{word} attack", "From 0 to 10: from 1 millisecond to 10 seconds in equal ratios. At {value}, {0.001 * 10000 ^ (value / 10)} seconds.", rests[0])
    f.law(k, "0.001 * 10000 ^ x", env, "attack")
    k = f.knob(f"{key} decay", cat, f"{word} decay", "From 0 to 10: from 1 millisecond to 10 seconds to fall to the sustain, in equal ratios. At {value}, {0.001 * 10000 ^ (value / 10)} seconds, as a fall of 60 dB.", rests[1])
    f.law(k, "0.001 * 10000 ^ x", env, "decay")
    k = f.knob(f"{key} sustain", cat, f"{word} sustain", "From 0 to 10: where the envelope stays while the key is held. At {value}, {10 * value} percent.", rests[2])
    f.law(k, "x", env, "sustain")
    k = f.knob(f"{key} release", cat, f"{word} release", "From 0 to 10: from 1 millisecond to 10 seconds after the key, in equal ratios. At {value}, {0.001 * 10000 ^ (value / 10)} seconds, as a fall of 60 dB.", rests[3])
    f.law(k, "0.001 * 10000 ^ x", env, "release")
    for port in ("attack", "decay", "sustain", "release"):
        f.set(env, port, 0)

vca = f.gain("vca", vcf)
f.mod(aenv, "level", vca, "amplitude", 0, 1)
f.set(vca, "dB", 1.5)
f.connect(vca, "audio", "voice sum", "audio")

f.write("flows/prophet5.batch.txt")
