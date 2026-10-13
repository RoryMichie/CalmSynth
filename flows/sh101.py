"""Writes flows/sh101.batch.txt, the Roland SH-101 (flows/README.md, section N).
python flows/build.py sh101 builds flows/sh101.calmflow."""

import math

from analog import Flow, q

# The laws, each written once and used in the knob's description too.
RATE_LOW, RATE_HIGH = 0.1, 30          # the modulator's rate, hertz
ATTACK_LOW, ATTACK_HIGH = 0.0015, 4    # the envelope's attack, seconds
FALL_LOW, FALL_HIGH = 0.002, 10        # its decay and release, seconds to fall 60 dB
Q_LAW = "0.5 * 800 ^ (x ^ 1.5)"        # the resonance knob's Q, as the Juno-106's
# The passband a ladder loses as its feedback k rises, 1 / (1 + k), with k = (4 Q - 1) / (Q + 1)
# the ladder module's own (docs/modules/filters/ladder.md, section 3), in dB, from where it is at
# the knob's 0, a Q of 0.5 and a k of 2/3; LOSS_SHARE of it, the rest taken as made up.
LOSS_SHARE = 0.5
AT_ZERO = 20 * math.log10(5 / 3)
BASS_LOSS = f"{LOSS_SHARE} * ({AT_ZERO:.4f} - 20 * log10(1 + (4 * ({Q_LAW}) - 1) / (({Q_LAW}) + 1)))"
OUT_DB = 0                             # the flow's level, set by measuring the default sound

f = Flow("SH-101", "sh",
         "A Roland SH-101: one oscillator giving a pulse, a saw, and a sub oscillator a square or a narrow pulse an octave or two down, and noise, mixed into the four-pole low pass; one envelope for the filter and the amplifier, started by the keys or repeated by the modulator; and the modulator, a triangle, square, random steps, or noise, moving the pitch, the pulse's width, and the cutoff. Laid out as its panel is, left to right: Modulator, VCO, Source mixer, VCF, VCA, Envelope. It played one note at a time: set the patch mono, with glide, its glide the portamento (glide by time 0 for none).")

# ---- The envelopes, made first: one restarted by every key, one only by a key after none ----
ENV_ATTRS = (("attack", 0), ("decay", 0), ("sustain", 0), ("release", 0))
env_each = f.module("envelope", "env each key", "per-voice")
env_first = f.module("envelope", "env first key", "per-voice")
for e in (env_each, env_first):
    for port, value in ENV_ATTRS:
        f.set(e, port, value)
    f.say("setting", q(e), q("decay shape"), "exponential")
    f.say("setting", q(e), q("release shape"), "exponential")
f.say("setting", q(env_each), "retrigger", q("every note"))
f.say("setting", q(env_each), q("retrigger on glide"), "on")
f.say("setting", q(env_first), "retrigger", q("first note"))
f.say("setting", q(env_first), q("retrigger on glide"), "off")
# The envelope heard, which the trigger chooses (below).
env = f.gain("env")

# ---- Modulator: one for the whole instrument ----
MOD = "Modulator"
rate = f.knob("lfo rate", MOD, "Modulator rate", f"From 0 to 10: from {RATE_LOW} to {RATE_HIGH} hertz in equal ratios. At {{value}}, {{{RATE_LOW} * {RATE_HIGH / RATE_LOW:g} ^ (value / 10)}} Hz.", 4)
waveform = f.switch("lfo waveform", MOD, "Modulator waveform", "The modulator's wave: a triangle, a smooth rise and fall; a square, a trill between two places; random, a new step at each cycle; or noise, a fast random hiss, a growl on the pitch or the filter.", "triangle, square, random, noise", 1)
lfo_tri = f.module("triangle", "lfo triangle")
lfo_sq = f.module("square", "lfo square")
lfo_rnd = f.module("sample and hold", "lfo random")
for osc in (lfo_tri, lfo_sq, lfo_rnd):
    f.set(osc, "frequency", 0)
    f.law(rate, f"{RATE_LOW} * {RATE_HIGH / RATE_LOW:g} ^ x", osc, "frequency", name=f"{osc.removeprefix('sh ')} rate law")
lfo_noise = f.module("white noise", "lfo noise")
f.say("setting", q(lfo_noise), "stereo off")
lfo = f.gain("lfo")
for option, (src, label) in enumerate(((lfo_tri, "triangle"), (lfo_sq, "square"), (lfo_rnd, "random"), (lfo_noise, "noise")), 1):
    g = f.gain(f"lfo {label} heard", src)
    f.opens(waveform, option, g)
    f.connect(g, "audio", lfo, "audio")

# ---- VCO ----
VCO = "VCO"
saw, saw_b, pulse = f.pulse_pair("vco")
sub = f.wave_osc("sub", ["if(x < 0.5, 1, -1)",
                         # The narrow pulse, a quarter of the cycle high, its offset taken away.
                         "if(x < 0.25, 1.5, -0.5)"])
noise = f.module("white noise", "noise", "per-voice")
f.say("setting", q(noise), "stereo off")
pitched = (saw, saw_b, sub)

vco_mod = f.knob("vco mod", VCO, "VCO modulation", "From 0 to 10: how far the modulator bends the pitch, a vibrato at 1 or 2 and a siren at 10. At {value}, {12 * (value / 10) ^ 2} semitones either way.", 0)
bend = f.gain("vco mod depth", lfo)
f.set(bend, "amplitude", 0)
f.law(vco_mod, "x ^ 2", bend, "amplitude", "adds")
for osc in pitched:
    f.mod(bend, "audio", osc, "pitch", -12, 12)
rng = f.switch("range", VCO, "VCO range", "The octave, in feet as organ stops are: 8' plays the key as written, 16' an octave below, 4' and 2' one and two above.", "16', 8', 4', 2'", 2)
for osc in pitched:
    f.mod(rng, "choice", osc, "pitch", -12, 24)

pw = f.knob("pw", VCO, "VCO pulse width", "From 0 to 10: the pulse's width, from a square at 0 to 5 percent at 10 by hand, or swung that far and back by the modulator, or that far at the envelope's top, as the PW source says. At {value}, by hand, {50 - 4.5 * value} percent.", 0)
pw_src = f.switch("pw source", VCO, "VCO PW source", "What sets the pulse's width: the modulator, swinging it; manual, the pulse width knob alone; or the envelope, narrowing it as the envelope rises.", "LFO, manual, envelope", 2)
# The width's narrowing, 0 to 1, by the source, times the knob.
swing = f.summing("pw swing")
f.mod(lfo, "audio", swing, "value", 0, 1)
by_lfo = f.gain("pw by lfo", swing, "out")
f.opens(pw_src, 1, by_lfo)
by_hand = f.summing("pw by hand")
f.mod(pw_src, "option 2", by_hand, "value", 0, 1)
narrowing = f.gain("pw narrowing")
f.connect(by_lfo, "audio", narrowing, "audio")
f.connect(by_hand, "out", narrowing, "audio")
# The envelope as the source: its level.
by_env = f.gain("pw by env", env)
f.opens(pw_src, 3, by_env)
f.connect(by_env, "audio", narrowing, "audio")
f.set(narrowing, "amplitude", 0)
f.law(pw, "x", narrowing, "amplitude", "adds")
f.mod(narrowing, "audio", saw_b, "phase", 0.45, -0.45)

# ---- Source mixer ----
MIX = "Source mixer"
pulse_level = f.knob("pulse level", MIX, "pulse", "From 0 to 10: the pulse, its width the VCO's. At {value}, {10 * value} percent.", 0)
saw_level = f.knob("saw level", MIX, "sawtooth", "From 0 to 10: the sawtooth. At {value}, {10 * value} percent.", 10)
sub_level = f.knob("sub level", MIX, "sub osc", "From 0 to 10: the sub oscillator, as loud as the saw at 10. At {value}, {10 * value} percent.", 0)
sub_type = f.switch("sub type", MIX, "sub osc type", "The sub oscillator: a square an octave down; a square two octaves down; or a narrow pulse, a quarter of its cycle, two octaves down.", "1 oct down, 2 oct down, 2 oct down pulse", 1)
noise_level = f.knob("noise level", MIX, "noise", "From 0 to 10: white noise, beside the oscillator, as loud as the saw by its peak at 10. At {value}, {10 * value} percent.", 0)
# The sub: 24 semitones down, 12 back up for the first type; its second frame, the narrow pulse, for the third.
f.set(sub, "pitch", -24)
f.mod(sub_type, "option 1", sub, "pitch", 0, 12, "adds")
f.mod(sub_type, "option 3", sub, "frame", 0, 1, "adds")
mix = f.gain("mixer")
for source, level, scale in ((pulse, pulse_level, 1), (saw, saw_level, 1), (sub, sub_level, 1), (noise, noise_level, 1)):
    g = f.gain(f"mix {source.removeprefix('sh ')}", source)
    f.set(g, "amplitude", 0)
    f.law(level, f"{scale} * x", g, "amplitude", "adds")
    f.connect(g, "audio", mix, "audio")

# ---- VCF: the four-pole ladder, its cutoff summed in octaves ----
VCF = "VCF"
vcf = f.module("ladder low pass 24 dB", "vcf")
f.connect(mix, "audio", vcf, "audio")
cutoff = f.octaves("cutoff octaves", vcf, "cutoff", 20)
freq = f.knob("vcf freq", VCF, "VCF frequency", "From 0 to 10, each step an octave: at {value}, {20 * 2 ^ value} Hz before the envelope, modulator, and keyboard move it.", 6)
f.mod(freq, "value", cutoff, "x", 0, 10)
res = f.knob("vcf res", VCF, "VCF resonance", "From 0 to 10: a peak at the cutoff, ringing longest at 10, as near to whistling on its own as the ladder comes; as it rises the bass beneath the peak thins, as a ladder's does. At {value}, a Q of {0.5 * 800 ^ ((value / 10) ^ 1.5)}, the passband {0.5 * (4.437 - 20 * log10(1 + (4 * (0.5 * 800 ^ ((value / 10) ^ 1.5)) - 1) / ((0.5 * 800 ^ ((value / 10) ^ 1.5)) + 1)))} dB.", 0)
f.set(vcf, "Q", 0)
f.law(res, Q_LAW, vcf, "Q")
env_amount = f.knob("vcf env", VCF, "VCF envelope", "From 0 to 10: how far the envelope opens the cutoff, up to 10 octaves at 10. At {value}, {value} octaves at the envelope's top.", 4)
env_depth = f.gain("vcf env depth", env)
f.set(env_depth, "amplitude", 0)
f.law(env_amount, "x", env_depth, "amplitude", "adds")
f.mod(env_depth, "audio", cutoff, "x", -10, 10)
vcf_mod = f.knob("vcf mod", VCF, "VCF modulation", "From 0 to 10: how far the modulator moves the cutoff, up to 4 octaves either way at 10. At {value}, {0.4 * value} octaves.", 0)
lfo_depth = f.gain("vcf mod depth", lfo)
f.set(lfo_depth, "amplitude", 0)
f.law(vcf_mod, "x", lfo_depth, "amplitude", "adds")
f.mod(lfo_depth, "audio", cutoff, "x", -4, 4)
kybd = f.knob("vcf kybd", VCF, "VCF keyboard", "From 0 to 10: how far the cutoff follows the keys, fully at 10, so the resonance rings in tune. At {value}, {10 * value} percent.", 5)
tracking = f.gain("vcf tracking")
f.connect("note", "pitch", tracking, "audio")
f.set(tracking, "amplitude", 0)
f.law(kybd, "x", tracking, "amplitude", "adds")
f.mod(tracking, "audio", cutoff, "x", -1 / 12, 1 / 12)

# ---- VCA ----
VCA = "VCA"
vca_mode = f.switch("vca mode", VCA, "VCA", "Whether the envelope shapes the loudness, env, or the key alone opens and closes it, gate, as an organ's.", "env, gate", 1)
gate = f.module("envelope", "gate", "per-voice")
for port, value in (("attack", 0.002), ("decay", 0), ("sustain", 1), ("release", 0.005)):
    f.set(gate, port, value)
shape = f.module("dry wet", "vca shape")
f.connect(env, "audio", shape, "dry")
f.connect(gate, "level", shape, "wet")
f.set(shape, "dry level", 0)
f.set(shape, "wet level", 0)
f.mod(vca_mode, "option 1", shape, "dry level", 0, 1, "adds")
f.mod(vca_mode, "option 2", shape, "wet level", 0, 1, "adds")
# The ladder module keeps its passband whatever the Q; the 101's loses it as the resonance rises,
# so the bass thins and the peak stands out of it rather than over it.
thin = f.gain("vcf passband", vcf)
loss = f.module("function", "vcf passband law")
f.say("setting", q(loss), "formula", q(BASS_LOSS))
f.mod(res, "value", loss, "x", 0, 1)
qx = lambda x: 0.5 * 800 ** (x ** 1.5)
lost = [LOSS_SHARE * (AT_ZERO - 20 * math.log10(1 + (4 * qx(k / 2048) - 1) / (qx(k / 2048) + 1))) for k in range(2049)]
f.mod(loss, "out", thin, "dB", min(lost), max(lost))
vca = f.gain("vca", thin)
f.mod(shape, "audio", vca, "amplitude", -1, 1)
f.set(vca, "dB", OUT_DB)
f.connect(vca, "audio", "voice sum", "audio")

# ---- Envelope (the panel's last section; its trigger chooses which envelope is heard) ----
ENV = "Envelope"
trigger = f.switch("env trigger", ENV, "Envelope trigger", "What starts the envelope: gate and trigger, every key, even one played while another is held; LFO, the modulator's square starting it again at each rise while a key is held; or gate, only a key played after every key was let go, so a line played legato runs on through one envelope.", "gate and trigger, LFO, gate", 1)
# The gate both envelopes follow: 1, or for LFO 0.5 and half the square, 1 while it is high and 0 while low.
gate_in = f.summing("env gate")
f.mod(trigger, "option 1", gate_in, "value", 0, 1)
f.mod(trigger, "option 3", gate_in, "value", 0, 1)
f.mod(trigger, "option 2", gate_in, "value", 0, 0.5)
pulses = f.gain("env gate lfo", lfo_sq)
f.opens(trigger, 2, pulses)
f.mod(pulses, "audio", gate_in, "value", -0.5, 0.5)
for e in (env_each, env_first):
    f.mod(gate_in, "out", e, "gate", -1, 1)
# The envelope heard: every key's for gate and trigger, the first key's for LFO and gate.
heard_each = f.gain("env each heard", env_each, "level")
f.opens(trigger, 1, heard_each)
heard_first = f.gain("env first heard", env_first, "level")
f.set(heard_first, "amplitude", 0)
f.mod(trigger, "option 2", heard_first, "amplitude", 0, 1, "adds")
f.mod(trigger, "option 3", heard_first, "amplitude", 0, 1, "adds")
for g in (heard_each, heard_first):
    f.connect(g, "audio", env, "audio")

attack = f.knob("env attack", ENV, "A", f"Attack, from 0 to 10: from 1.5 milliseconds to {ATTACK_HIGH:g} seconds to rise. At {{value}}, {{{ATTACK_LOW} * {ATTACK_HIGH / ATTACK_LOW:g} ^ (value / 10)}} seconds.", 0)
decay = f.knob("env decay", ENV, "D", f"Decay, from 0 to 10: from 2 milliseconds to {FALL_HIGH:g} seconds to fall to the sustain. At {{value}}, {{{FALL_LOW} * {FALL_HIGH / FALL_LOW:g} ^ (value / 10)}} seconds, as a fall of 60 dB.", 5)
sustain = f.knob("env sustain", ENV, "S", "Sustain, from 0 to 10: where the envelope stays while the key is held. At {value}, {10 * value} percent.", 6)
release = f.knob("env release", ENV, "R", f"Release, from 0 to 10: from 2 milliseconds to {FALL_HIGH:g} seconds to fall after the key. At {{value}}, {{{FALL_LOW} * {FALL_HIGH / FALL_LOW:g} ^ (value / 10)}} seconds, as a fall of 60 dB.", 3)
for e in (env_each, env_first):
    tag = "each" if e == env_each else "first"
    f.law(attack, f"{ATTACK_LOW} * {ATTACK_HIGH / ATTACK_LOW:g} ^ x", e, "attack", name=f"attack law {tag}")
    f.law(decay, f"{FALL_LOW} * {FALL_HIGH / FALL_LOW:g} ^ x", e, "decay", name=f"decay law {tag}")
    f.law(sustain, "x", e, "sustain", name=f"sustain law {tag}")
    f.law(release, f"{FALL_LOW} * {FALL_HIGH / FALL_LOW:g} ^ x", e, "release", name=f"release law {tag}")

f.write("flows/sh101.batch.txt")
