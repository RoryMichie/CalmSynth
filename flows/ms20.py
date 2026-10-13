"""Writes flows/ms20.batch.txt, the Korg MS-20 (flows/ms20.README.md).
python flows/build.py ms20 builds flows/ms20.calmflow."""

from analog import Flow, q

# The amplitude at the master volume's 5, where the default sound reads about -21 LUFS; 10 is twice it.
MASTER = 2.8
# The level into the filters, where a VCO at 10 meets the low pass's saturation.
FILTER_IN = 0.3

f = Flow("MS-20", "ms",
         "A Korg MS-20: a modulation generator, two oscillators with a ring modulator, a mixer, the Korg 35 high pass and then low pass with their screaming peaks, a delayed envelope for the pitch, and an envelope with a hold for the filters and the amplifier, laid out as its panel is, left to right: Modulation generator, Frequency modulation, VCO 1, VCO 2, Mixer, High pass filter, Low pass filter, EG 1, EG 2, Master. It was monophonic, with portamento: set the patch to mono, its glide the portamento, to play it as one. The patch panel is not made: what it normals is wired, the modulation generator's ramp and triangle to the pitch and the filters, EG 1 to the pitch, and EG 2 to the filters and the amplifier.")

# ---- The modulation generator: one for every voice, a ramp through a triangle to a ramp, and a pulse ----
MG = "Modulation generator"


def lfo(name, wave):
    """A global wavetable oscillator of 33 frames, the frame following the waveform knob."""
    osc = f.module("wavetable", name, "global")
    f.say("setting", q(osc), q("key tracking"), "0")
    f.say("setting", q(osc), "retrigger", q("free running"))
    f.say("table wave", q(osc), q(wave), "--frames", "1-33")
    f.set(osc, "frequency", 0)
    return osc


# The triangle rises from -1 to 1 over the share z of the cycle and falls over the rest: z = 0 a
# falling ramp, 0.5 a triangle, 1 a rising ramp. The pulse is high while the triangle rises, its
# width following the same knob, held between 2 and 98 percent.
tri = lfo("mg triangle", "if(x < z, 2 * x / max(z, 0.0001) - 1, 1 - 2 * (x - z) / max(1 - z, 0.0001))")
pulse = lfo("mg pulse", "if(x < 0.02 + 0.96 * z, 1, -1)")
shape = f.knob("mg waveform", MG, "MG waveform", "From 0 to 10: the shape, from a falling ramp at 0 through a triangle at 5 to a rising ramp at 10; at {value}, it rises over {10 * value} percent of each cycle. The pulse is high while the triangle rises, {2 + 9.6 * value} percent of each cycle.", 5)
rate = f.knob("mg frequency", MG, "MG frequency", "From 0 to 10: at {value}, {0.1 * 500 ^ (value / 10)} Hz, shared by every voice.", 4)
for osc in (tri, pulse):
    f.mod(shape, "value", osc, "frame", 0, 1)
    f.law(rate, "0.1 * 500 ^ x", osc, "frequency", name=f"{osc.removeprefix('ms ')} frequency law")
which = f.switch("mg output", MG, "MG output", "Which of the generator's two outputs the frequency modulation and the filters hear: the triangle, as the MS-20 has them wired without a cable, or the pulse, standing in for a cable from its pulse output.", "triangle, pulse", 1)
mg = f.gain("mg out")
for option, osc in enumerate((tri, pulse), 1):
    g = f.gain(f"mg {('triangle', 'pulse')[option - 1]} heard", osc)
    f.opens(which, option, g)
    f.connect(g, "audio", mg, "audio")

# ---- The two VCOs ----
V1, V2 = "VCO 1", "VCO 2"
v1_saw, v1_saw_b, v1_pulse = f.pulse_pair("vco1")
v1_tri = f.wave_osc("vco1 triangle", ["1 - 4 * abs(x - 0.5)"])
noise = f.module("white noise", "vco1 noise", "per-voice")
v2_saw, v2_saw_b, v2_square = f.pulse_pair("vco2")
v2_saw_c = f.wave_osc("vco2 saw c", ["2 * x - 1"])
f.set(v2_saw_c, "phase", 0.1)
v2_flip_c = f.gain("vco2 saw c flipped", v2_saw_c, amplitude=-1)
v2_narrow = f.gain("vco2 narrow pulse")
f.connect(v2_saw, "audio", v2_narrow, "audio")
f.connect(v2_flip_c, "audio", v2_narrow, "audio")
vco1 = (v1_saw, v1_saw_b, v1_tri)
vco2 = (v2_saw, v2_saw_b, v2_saw_c)

v1_wave = f.switch("vco1 waveform", V1, "VCO 1 waveform", "The wave: a triangle, the softest; a saw, the brightest; a pulse, its width the pulse width knob's; or white noise, no pitch at all.", "triangle, saw, pulse, white noise", 2)
v1_scale = f.switch("vco1 scale", V1, "VCO 1 scale", "The octave, in feet as organ stops are: 8' plays the key as written, 16' an octave below, 32' two, 4' an octave above.", "32', 16', 8', 4'", 3)
for osc in vco1:
    f.mod(v1_scale, "choice", osc, "pitch", -24, 12)
pw = f.knob("vco1 pw", V1, "VCO 1 pulse width", "From 0 to 10, heard only with the pulse: a square at 0, narrowing to 5 percent at 10. At {value}, {50 - 4.5 * value} percent.", 0)
f.set(v1_saw_b, "phase", 0.5)
f.law(pw, "0 - 0.45 * x", v1_saw_b, "phase")

v2_wave = f.switch("vco2 waveform", V2, "VCO 2 waveform", "The wave: a saw; a square; a narrow pulse, 10 percent; or ring, VCO 1's pulse times VCO 2's square, the sum and difference of their pitches, metallic and clangorous.", "saw, square, narrow pulse, ring", 1)
v2_scale = f.switch("vco2 scale", V2, "VCO 2 scale", "The octave, in feet as organ stops are: 8' plays the key as written, 16' an octave below, 4' an octave above, 2' two.", "16', 8', 4', 2'", 2)
v2_pitch = f.knob("vco2 pitch", V2, "VCO 2 pitch", "VCO 2 against VCO 1, in semitones, an octave either way: a few hundredths for a slow beating, 7 for a fifth.", 0, low=-12, high=12, unit="semitones")
for osc in vco2:
    f.mod(v2_scale, "choice", osc, "pitch", -12, 24)
    f.mod(v2_pitch, "value", osc, "pitch", -12, 12)

# ---- Frequency modulation: the generator and EG 1 bend both VCOs; the portamento is the patch's ----
FM = "Frequency modulation"
eg1 = f.module("envelope", "eg1")
for port, value in (("attack", 0), ("decay", 0), ("sustain", 1), ("release", 0)):
    f.set(eg1, port, value)
f.say("setting", q(eg1), q("release shape"), "exponential")
fm_mg = f.knob("fm mg", FM, "MG amount", "From 0 to 10: how far the modulation generator bends the pitch of both VCOs, up to an octave either way at 10, vibrato low on the knob. At {value}, {12 * (value / 10) ^ 2} semitones.", 0)
mg_bend = f.gain("fm mg depth", mg)
f.set(mg_bend, "amplitude", 0)
f.law(fm_mg, "x ^ 2", mg_bend, "amplitude", "adds")
fm_eg = f.knob("fm eg1", FM, "EG 1 amount", "From 0 to 10: how far EG 1 raises the pitch of both VCOs at its top, up to four octaves at 10. At {value}, {48 * (value / 10) ^ 2} semitones.", 0)
eg_bend = f.gain("fm eg1 depth", eg1, "level")
f.set(eg_bend, "amplitude", 0)
f.law(fm_eg, "x ^ 2", eg_bend, "amplitude", "adds")
for osc in vco1 + vco2:
    f.mod(mg_bend, "audio", osc, "pitch", -12, 12)
    f.mod(eg_bend, "audio", osc, "pitch", -48, 48)

# ---- VCO 1's waves, VCO 2's waves, and the mixer ----
MX = "Mixer"
v1 = f.gain("vco1 level")
for option, (source, label) in enumerate(((v1_tri, "triangle"), (v1_saw, "saw"), (v1_pulse, "pulse"), (noise, "noise")), 1):
    g = f.gain(f"vco1 {label} heard", source)
    f.opens(v1_wave, option, g)
    f.connect(g, "audio", v1, "audio")
ring = f.gain("vco2 ring", v2_square)
f.mod(v1_pulse, "audio", ring, "amplitude", -1, 1)
v2 = f.gain("vco2 level")
for option, (source, label) in enumerate(((v2_saw, "saw"), (v2_square, "square"), (v2_narrow, "narrow"), (ring, "ring")), 1):
    g = f.gain(f"vco2 {label} heard", source)
    f.opens(v2_wave, option, g)
    f.connect(g, "audio", v2, "audio")
for gain, n, rest in ((v1, 1, 10), (v2, 2, 0)):
    level = f.knob(f"vco{n} mix", MX, f"VCO {n} level", f"From 0 to 10: how loud VCO {n} goes into the filters; both well up drive the low pass into its saturation. At {{value}}, {{10 * value}} percent.", rest)
    f.set(gain, "amplitude", 0)
    f.law(level, "x", gain, "amplitude", "adds")

# ---- The filters: the Korg 35 high pass, then the low pass, each cutoff summed in octaves ----
eg2 = f.module("envelope", "eg2")
for port in ("attack", "decay", "sustain", "release", "hold"):
    f.set(eg2, port, 0)
f.say("setting", q(eg2), q("decay shape"), "exponential")
f.say("setting", q(eg2), q("release shape"), "exponential")
previous = None
for key, cat, kind, rest_cut, rest_peak, rest_eg in (("hpf", "High pass filter", "Korg 35 high pass", 0, 0, 0),
                                                     ("lpf", "Low pass filter", "Korg 35 low pass", 6, 3, 3)):
    filt = f.module(kind, key)
    if previous is None:
        # The mixer reaches the filters at under a third of full scale: one VCO at 10 is where
        # the low pass's saturation begins to hold its peak down, both well up drive it hard.
        into = f.gain("filters in", amplitude=FILTER_IN)
        f.connect(v1, "audio", into, "audio")
        f.connect(v2, "audio", into, "audio")
        f.connect(into, "audio", filt, "audio")
    else:
        f.connect(previous, "audio", filt, "audio")
    previous = filt
    word = "high pass" if key == "hpf" else "low pass"
    octs = f.octaves(f"{key} octaves", filt, "cutoff", 20)
    cut = f.knob(f"{key} cutoff", cat, f"{word} cutoff frequency", f"From 0 to 10, each step an octave: at {{value}}, {{20 * 2 ^ value}} Hz before the generator and EG 2 move it. It does not follow the keys.", rest_cut)
    f.mod(cut, "value", octs, "x", 0, 10)
    peak = f.knob(f"{key} peak", cat, f"{word} peak", "From 0 to 10: the resonance, a peak at the cutoff that screams and saturates as it rises, ringing close to self-oscillation at 10. At {value}, a feedback of {1.96 * value / 10} of the 2 at which it would oscillate.", rest_peak)
    f.set(filt, "resonance", 0)
    f.law(peak, "x", filt, "resonance")
    mg_amt = f.knob(f"{key} mg", cat, f"{word} MG/T.EXT", "From 0 to 10: how far the modulation generator moves the cutoff, up to 4 octaves either way at 10. At {value}, {0.4 * value} octaves.", 0)
    mg_depth = f.gain(f"{key} mg depth", mg)
    f.set(mg_depth, "amplitude", 0)
    f.law(mg_amt, "x", mg_depth, "amplitude", "adds")
    f.mod(mg_depth, "audio", octs, "x", -4, 4)
    eg_amt = f.knob(f"{key} eg2", cat, f"{word} EG 2/EXT", "From 0 to 10: how far EG 2 raises the cutoff at its top, an octave a step. At {value}, {value} octaves.", rest_eg)
    eg_depth = f.gain(f"{key} eg2 depth", eg2, "level")
    f.set(eg_depth, "amplitude", 0)
    f.law(eg_amt, "x", eg_depth, "amplitude", "adds")
    f.mod(eg_depth, "audio", octs, "x", -10, 10)

# ---- EG 1: delay, attack, release; its gate opened by a second envelope rising over twice the delay ----
E1 = "EG 1"
wait = f.module("envelope", "eg1 delay")
for port, value in (("attack", 0), ("decay", 0), ("sustain", 1), ("release", 0.001)):
    f.set(wait, port, value)
f.mod(wait, "level", eg1, "gate", 0, 1)
delay = f.knob("eg1 delay", E1, "EG 1 delay time", "From 0 to 10: how long after the key EG 1 waits before it rises, up to 3 seconds. At {value}, {3 * (value / 10) ^ 2} seconds.", 0)
f.law(delay, "6 * x ^ 2", wait, "attack")
a1 = f.knob("eg1 attack", E1, "EG 1 attack time", "From 0 to 10: from half a millisecond to 4 seconds to rise. At {value}, {0.0005 * 8000 ^ (value / 10)} seconds.", 0)
f.law(a1, "0.0005 * 8000 ^ x", eg1, "attack")
r1 = f.knob("eg1 release", E1, "EG 1 release time", "From 0 to 10: from 2 milliseconds to 10 seconds to fall after the key. At {value}, {0.002 * 5000 ^ (value / 10)} seconds, as a fall of 60 dB.", 0)
f.law(r1, "0.002 * 5000 ^ x", eg1, "release")

# ---- EG 2: hold, attack, decay, sustain, release ----
E2 = "EG 2"
h2 = f.knob("eg2 hold", E2, "EG 2 hold time", "From 0 to 10: how long the envelope stays at its top after the attack before it decays, up to 3 seconds. At {value}, {3 * (value / 10) ^ 2} seconds.", 0)
f.law(h2, "3 * x ^ 2", eg2, "hold")
a2 = f.knob("eg2 attack", E2, "EG 2 attack time", "From 0 to 10: from half a millisecond to 4 seconds to rise. At {value}, {0.0005 * 8000 ^ (value / 10)} seconds.", 0)
f.law(a2, "0.0005 * 8000 ^ x", eg2, "attack")
d2 = f.knob("eg2 decay", E2, "EG 2 decay time", "From 0 to 10: from 2 milliseconds to 10 seconds to fall to the sustain. At {value}, {0.002 * 5000 ^ (value / 10)} seconds, as a fall of 60 dB.", 5)
f.law(d2, "0.002 * 5000 ^ x", eg2, "decay")
s2 = f.knob("eg2 sustain", E2, "EG 2 sustain level", "From 0 to 10: where the envelope stays while the key is held. At {value}, {10 * value} percent.", 6)
f.law(s2, "x", eg2, "sustain")
r2 = f.knob("eg2 release", E2, "EG 2 release time", "From 0 to 10: from 2 milliseconds to 10 seconds after the key. At {value}, {0.002 * 5000 ^ (value / 10)} seconds, as a fall of 60 dB.", 3)
f.law(r2, "0.002 * 5000 ^ x", eg2, "release")

# ---- The VCA and the master volume ----
vca = f.gain("vca", previous)
f.mod(eg2, "level", vca, "amplitude", 0, 1)
volume = f.knob("master", "Master", "master volume", "From 0 to 10: how loud, as it comes at 5 and twice at 10. At {value}, {20 * log10(value / 5 + 0.000001)} dB.", 5)
out = f.gain("volume", vca)
f.set(out, "amplitude", 0)
f.law(volume, f"{2 * MASTER} * x", out, "amplitude", "adds")
f.connect(out, "audio", "voice sum", "audio")

f.write("flows/ms20.batch.txt")
