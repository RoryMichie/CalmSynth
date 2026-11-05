"""Writes flows/juno106.batch.txt, the Roland Juno-106 (flows/README.md, section 3).
python flows/build.py juno106 builds flows/juno106.calmflow."""

from analog import Flow, q

f = Flow("Juno-106", "juno",
         "A Roland Juno-106: one oscillator a voice giving a saw, a pulse with its width moved by hand or by the LFO, a square an octave down, and noise; a high pass, the four-pole low pass, an envelope, a VCA, and the chorus, laid out as its panel is, left to right: LFO, DCO, HPF, VCF, VCA, ENV, Chorus. It had six voices: set the patch to six to play it as one.")

# ---- The LFO: one triangle for every voice; each voice brings it in over its delay ----
LFO = "LFO"
lfo = f.module("triangle", "lfo")
f.set(lfo, "frequency", 0)
rate = f.knob("lfo rate", LFO, "LFO rate", "From 0 to 10: at {value}, {0.1 * 200 ^ (value / 10)} Hz, a triangle shared by every voice.", 3)
f.law(rate, "0.1 * 200 ^ x", lfo, "frequency")
delay = f.knob("lfo delay", LFO, "LFO delay time", "From 0 to 10: how long the LFO takes to come in after a key, up to 3 seconds. At {value}, {3 * (value / 10) ^ 2} seconds.", 0)
fade = f.module("envelope", "lfo delay env")
for port, value in (("attack", 0), ("decay", 0), ("sustain", 1), ("release", 0.2)):
    f.set(fade, port, value)
f.law(delay, "0.001 + 3 * x ^ 2", fade, "attack")
lfo_voice = f.gain("lfo voice", lfo, voicing="per-voice")
f.mod(fade, "level", lfo_voice, "amplitude", 0, 1)

# ---- The DCO ----
DCO = "DCO"
saw, saw_b, pulse = f.pulse_pair("dco")
sub = f.wave_osc(f"sub", ["if(x < 0.5, 1, -1)"])
f.set(sub, "pitch", -12)
# The sub is a flip-flop on the DCO, so locked to the saw, its edges halfway between the saw's
# resets: a quarter of its own cycle on. Aligned with the resets, a sub as loud as the saw would
# sum to a saw an octave down exactly (Rory, 6 November 2026).
f.set(sub, "phase", 0.25)
noise = f.module("white noise", "noise", "per-voice")
pitched = (saw, saw_b, sub)

rng = f.switch("range", DCO, "DCO range", "The octave, in feet as organ stops are: 8' plays the key as written, 16' an octave below, 4' an octave above.", "16', 8', 4'", 2)
for osc in pitched:
    f.mod(rng, "choice", osc, "pitch", -12, 12)
dco_lfo = f.knob("dco lfo", DCO, "DCO LFO", "From 0 to 10: how far the LFO bends the pitch, a vibrato at 1 or 2 and a siren at 10. At {value}, {12 * (value / 10) ^ 2} semitones either way.", 0)
bend = f.gain("dco lfo depth", lfo_voice)
f.set(bend, "amplitude", 0)
f.law(dco_lfo, "x ^ 2", bend, "amplitude", "adds")
for osc in pitched:
    f.mod(bend, "audio", osc, "pitch", -12, 12)

pwm = f.knob("pwm", DCO, "DCO PWM", "From 0 to 10: the pulse's width, from a square at 0 to 5 percent at 10 by hand, or swung that far and back by the LFO. At {value}, by hand, {50 - 4.5 * value} percent.", 0)
pwm_mode = f.switch("pwm mode", DCO, "DCO PWM mode", "Whether the PWM slider sets the width by hand or how far the LFO swings it.", "LFO, manual", 2)
# The width's narrowing, 0 to 1: the LFO brought to 0 to 1, or 1 by hand, times the slider.
swing = f.summing("pwm swing")
f.mod(lfo, "audio", swing, "value", 0, 1)
by_lfo = f.gain("pwm by lfo", swing, "out")
f.opens(pwm_mode, 1, by_lfo)
by_hand = f.summing("pwm by hand")
f.mod(pwm_mode, "option 2", by_hand, "value", 0, 1)
narrowing = f.gain("pwm narrowing")
f.connect(by_lfo, "audio", narrowing, "audio")
f.connect(by_hand, "out", narrowing, "audio")
f.set(narrowing, "amplitude", 0)
f.law(pwm, "x", narrowing, "amplitude", "adds")
f.mod(narrowing, "audio", saw_b, "phase", 0.45, -0.45)

saw_on = f.switch("saw on", DCO, "DCO saw", "The saw, on or off.", "off, on", 2)
pulse_on = f.switch("pulse on", DCO, "DCO pulse", "The pulse, on or off; its width is the PWM's.", "off, on", 1)
sub_level = f.knob("sub level", DCO, "DCO sub osc", "From 0 to 10: a square an octave below, as loud as the saw at 10.", 0)
noise_level = f.knob("noise level", DCO, "DCO noise", "From 0 to 10: white noise, beside the oscillator.", 0)
mix = f.gain("mixer")
for source, out, switch, level, scale in ((saw, "audio", saw_on, None, 1), (pulse, "audio", pulse_on, None, 1),
                                         (sub, "audio", None, sub_level, 1), (noise, "audio", None, noise_level, 0.6)):
    g = f.gain(f"mix {source.removeprefix('juno ')}", source, out)
    if switch:
        f.opens(switch, 2, g)
    else:
        f.set(g, "amplitude", 0)
        f.law(level, f"{scale} * x", g, "amplitude", "adds")
    f.connect(g, "audio", mix, "audio")
f.set(mix, "amplitude", 1)

# ---- The HPF: four places, the first lifting the bass ----
HPF = "HPF"
hpf_pos = f.switch("hpf", HPF, "HPF frequency", "The high pass, in four places: 0 lifts the bass below about 100 hertz, 1 is flat, 2 cuts below about 240 hertz, and 3 below about 720.", "0, 1, 2, 3", 2)
hpf = f.module("high pass 6 dB", "hpf")
f.connect(mix, "audio", hpf, "audio")
cuts = f.module("map", "hpf cutoffs")
f.say("setting", q(cuts), "entries 4")
for entry, out in enumerate((10, 10, 240, 720), 1):
    f.set(cuts, f"entry {entry} in", entry)
    f.set(cuts, f"entry {entry} out", out)
f.mod(hpf_pos, "choice", cuts, "in", 1, 4)
f.set(hpf, "cutoff", 0)
f.mod(cuts, "out", hpf, "cutoff", 10, 720)
boost = f.module("low shelf", "bass boost")
f.connect(hpf, "audio", boost, "audio")
f.set(boost, "frequency", 100)
f.set(boost, "gain", 0)
f.mod(hpf_pos, "option 1", boost, "gain", 0, 6)

# ---- The VCF: a four-pole low pass, its cutoff summed in octaves ----
VCF = "VCF"
vcf = f.module("ladder low pass 24 dB", "vcf")
f.connect(boost, "audio", vcf, "audio")
cutoff = f.octaves("cutoff octaves", vcf, "cutoff", 20)
freq = f.knob("vcf freq", VCF, "VCF frequency", "From 0 to 10, each step an octave: at {value}, {20 * 2 ^ value} Hz before the envelope, LFO, and keyboard move it.", 6)
f.mod(freq, "value", cutoff, "x", 0, 10)
res = f.knob("vcf res", VCF, "VCF resonance", "From 0 to 10: a peak at the cutoff, ringing on its own near 10. At {value}, a Q of {0.5 * 800 ^ ((value / 10) ^ 1.5)}.", 0)
f.set(vcf, "Q", 0)
f.law(res, "0.5 * 800 ^ (x ^ 1.5)", vcf, "Q")
env = f.module("envelope", "env")
for port in ("attack", "decay", "sustain", "release"):
    f.set(env, port, 0)
f.say("setting", q(env), q("decay shape"), "exponential")
f.say("setting", q(env), q("release shape"), "exponential")
polarity = f.switch("vcf env polarity", VCF, "VCF envelope polarity", "Whether the envelope opens the filter, normal, or closes it, inverted.", "normal, inverted", 1)
env_amount = f.knob("vcf env", VCF, "VCF envelope", "From 0 to 10: how far the envelope moves the cutoff, up to 10 octaves at 10. At {value}, {value} octaves at the envelope's top.", 4)
env_depth = f.gain("vcf env depth", env, "level")
f.set(env_depth, "amplitude", 0)
f.mod(polarity, "option 1", env_depth, "amplitude", 0, 1, "adds")
f.mod(polarity, "option 2", env_depth, "amplitude", 0, -1, "adds")
f.law(env_amount, "x", env_depth, "amplitude", "multiplies")
f.mod(env_depth, "audio", cutoff, "x", -10, 10)
vcf_lfo = f.knob("vcf lfo", VCF, "VCF LFO", "From 0 to 10: how far the LFO moves the cutoff, up to 4 octaves either way at 10. At {value}, {0.4 * value} octaves.", 0)
lfo_depth = f.gain("vcf lfo depth", lfo_voice)
f.set(lfo_depth, "amplitude", 0)
f.law(vcf_lfo, "x", lfo_depth, "amplitude", "adds")
f.mod(lfo_depth, "audio", cutoff, "x", -4, 4)
kybd = f.knob("vcf kybd", VCF, "VCF keyboard", "From 0 to 10: how far the cutoff follows the keys, fully at 10, so the resonance whistles in tune. At {value}, {10 * value} percent.", 5)
tracking = f.gain("vcf tracking")
f.connect("note", "pitch", tracking, "audio")
f.set(tracking, "amplitude", 0)
f.law(kybd, "x", tracking, "amplitude", "adds")
f.mod(tracking, "audio", cutoff, "x", -1 / 12, 1 / 12)

# ---- The VCA ----
VCA = "VCA"
vca_mode = f.switch("vca mode", VCA, "VCA mode", "Whether the envelope shapes the loudness, or the key alone opens and closes it, gate, as an organ's.", "envelope, gate", 1)
gate = f.module("envelope", "gate")
for port, value in (("attack", 0.002), ("decay", 0), ("sustain", 1), ("release", 0.005)):
    f.set(gate, port, value)
shape = f.module("dry wet", "vca shape")
f.connect(env, "level", shape, "dry")
f.connect(gate, "level", shape, "wet")
f.set(shape, "dry level", 0)
f.set(shape, "wet level", 0)
f.mod(vca_mode, "option 1", shape, "dry level", 0, 1, "adds")
f.mod(vca_mode, "option 2", shape, "wet level", 0, 1, "adds")
vca = f.gain("vca", vcf)
f.mod(shape, "audio", vca, "amplitude", -1, 1)
level = f.knob("vca level", VCA, "VCA level", "From 0 to 10: how loud, as it comes at 5. At {value}, {20 * log10(value / 5 + 0.000001)} dB.", 5)
f.law(level, "2 * x", vca, "amplitude", "multiplies")

# ---- The envelope ----
ENV = "ENV"
attack = f.knob("env attack", ENV, "ENV attack", "From 0 to 10: from 1.5 milliseconds to 3 seconds. At {value}, {0.0015 * 2000 ^ (value / 10)} seconds.", 0)
f.law(attack, "0.0015 * 2000 ^ x", env, "attack")
decay = f.knob("env decay", ENV, "ENV decay", "From 0 to 10: from 1.5 milliseconds to 12 seconds to fall to the sustain. At {value}, {0.0015 * 8000 ^ (value / 10)} seconds, as a fall of 60 dB.", 5)
f.law(decay, "0.0015 * 8000 ^ x", env, "decay")
sustain = f.knob("env sustain", ENV, "ENV sustain", "From 0 to 10: where the envelope stays while the key is held. At {value}, {10 * value} percent.", 6)
f.law(sustain, "x", env, "sustain")
release = f.knob("env release", ENV, "ENV release", "From 0 to 10: from 1.5 milliseconds to 12 seconds after the key. At {value}, {0.0015 * 8000 ^ (value / 10)} seconds, as a fall of 60 dB.", 4)
f.law(release, "0.0015 * 8000 ^ x", env, "release")

# ---- The voices, then the chorus ----
f.connect(vca, "audio", "voice sum", "audio")
CH = "Chorus"
chorus = f.switch("chorus", CH, "chorus", "The Juno's chorus: off; I, slow and wide; II, quicker and deeper; or I and II together, a fast shimmer.", "off, I, II, I and II", 2)
out = f.gain("out")
dry = f.gain("chorus off", "voice sum")
f.opens(chorus, 1, dry)
f.connect(dry, "audio", out, "audio")
for option, (label, hertz, centre, depth) in enumerate((("I", 0.513, 3.5, 1.85), ("II", 0.863, 3.5, 1.85), ("I and II", 9.75, 3.5, 0.2)), 2):
    c = f.module("chorus", f"chorus {label}")
    f.connect("voice sum", "audio", c, "audio")
    f.set(c, "rate", hertz)
    f.set(c, "delay", centre)
    f.set(c, "depth", depth)
    f.set(c, "mix", 0.5)
    f.say("setting", q(c), "copies 1")
    g = f.gain(f"chorus {label} level", c, amplitude=1.5)
    f.opens(chorus, option, g)
    f.connect(g, "audio", out, "audio")
f.connect(out, "audio", "master", "audio")

f.write("flows/juno106.batch.txt")
