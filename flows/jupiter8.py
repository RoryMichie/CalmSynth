"""Writes flows/jupiter8.batch.txt, the Roland Jupiter-8 (flows/jupiter8.README.md).
python flows/build.py jupiter8 builds flows/jupiter8.calmflow."""

from analog import Flow, q, declared

f = Flow("Jupiter-8", "jp",
         "A Roland Jupiter-8: two oscillators a voice, VCO-1 with a triangle, saw, pulse, and square, cross-modulated by VCO-2, and VCO-2 with a sine, saw, pulse, and noise, which can be synced to VCO-1; a pulse width moved by hand, by the LFO, or by ENV-1; a high pass; the low pass at 12 or 24 dB; a VCA with tremolo; and two envelopes that can shorten up the keyboard. Laid out as its panel is, left to right: LFO, VCO modulator, VCO-1, VCO-2, PWM, Source mixer, HPF, VCF, VCA, ENV-1, ENV-2. It had eight voices: set the patch to eight to play it as one. Glide and unison are the patch's.")


def fan(src, out, targets, low, high, combines=None):
    """One output modulating several inputs alike."""
    for to, inp in targets:
        f.mod(src, out, to, inp, low, high, combines)


def opened_by(choice, options, gain):
    """The gain heard while the choice rests on any of the options: its amplitude rests at 0 and
    each option's level adds."""
    f.set(gain, "amplitude", 0)
    for option in options:
        f.mod(choice, f"option {option}", gain, "amplitude", 0, 1, "adds")


def depth(name, frm, control, formula, out="audio"):
    """A gain carrying `frm` scaled by the control's law, from 0."""
    g = f.gain(name, frm, out)
    f.set(g, "amplitude", 0)
    f.law(control, formula, g, "amplitude", "adds")
    return g


# ---------------------------------------------------------------- the envelopes, made first
env1 = f.module("envelope", "env 1")
env2 = f.module("envelope", "env 2")
for env in (env1, env2):
    f.say("setting", q(env), q("decay shape"), "exponential")
    f.say("setting", q(env), q("release shape"), "exponential")
    for port in ("attack", "decay", "sustain", "release"):
        f.set(env, port, 0)

# ---------------------------------------------------------------- LFO
LFO = "LFO"
shapes = (("sine", "sine"), ("saw", "sawtooth"), ("square", "square"), ("sample and hold", "random"))
waves = []
for kind, word in shapes:
    o = f.module(kind, f"lfo {word}")
    f.set(o, "frequency", 0)
    waves.append(o)
rate = f.knob("lfo rate", LFO, "LFO rate", "From 0 to 10: from 0.1 to 30 Hz in equal ratios. At {value}, {0.1 * 300 ^ (value / 10)} Hz, one LFO shared by every voice.", 4)
rate_fn = f.law(rate, "0.1 * 300 ^ x", waves[0], "frequency")
for o in waves[1:]:
    f.mod(rate_fn, "out", o, "frequency", 0.1, 30)
wave = f.switch("lfo wave", LFO, "LFO waveform", "Sine; sawtooth, falling from the top each cycle; square; or random, a new level at random each cycle.", "sine, sawtooth, square, random", 1)
lfo = f.gain("lfo")
for option, o in enumerate(waves, 1):
    g = f.gain(f"lfo {o.split(' ', 2)[2]} level", o)
    if option == 2:
        f.mod(wave, "option 2", g, "amplitude", 0, -1)
    else:
        f.opens(wave, option, g)
    f.connect(g, "audio", lfo, "audio")
delay = f.knob("lfo delay", LFO, "LFO delay time", "From 0 to 10: how long the LFO takes to come in after a key, each voice from its own, up to 5 seconds. At {value}, {5 * (value / 10) ^ 2} seconds.", 0)
fade = f.module("envelope", "lfo delay env")
for port, value in (("attack", 0), ("decay", 0), ("sustain", 1), ("release", 0.05)):
    f.set(fade, port, value)
f.law(delay, "0.001 + 5 * x ^ 2", fade, "attack")
lfo_voice = f.gain("lfo voice", lfo, voicing="per-voice")
f.mod(fade, "level", lfo_voice, "amplitude", 0, 1)

# ---------------------------------------------------------------- the oscillators
# Each VCO is two reads of one table a voice, a pulse apart: the first plays its waveform (VCO-1
# a triangle or a saw, VCO-2 a sine or a saw), and for the pulse and square the second, a saw
# read a width on, is taken from the first, the saw (analog.py, pulse_pair).
v1 = f.wave_osc("vco1", ["1 - 4 * abs(x - 0.5)", "2 * x - 1"])
v1b = f.wave_osc("vco1 b", ["2 * x - 1"])
v2 = f.wave_osc("vco2", ["sin(tau * x)", "2 * x - 1"])
v2b = f.wave_osc("vco2 b", ["2 * x - 1"])
for b in (v1b, v2b):
    f.set(b, "phase", 0.5)
V1_PITCH = [(v1, "pitch"), (v1b, "pitch")]
V2_PITCH = [(v2, "pitch"), (v2b, "pitch")]

# ---------------------------------------------------------------- VCO modulator
VM = "VCO modulator"
vm_lfo = f.knob("vco lfo mod", VM, "VCO modulator LFO mod", "From 0 to 10: how far the LFO bends the pitch, a vibrato at 1 or 2 and a siren at 10. At {value}, {12 * (value / 10) ^ 2} semitones either way.", 0)
vm_env = f.knob("vco env mod", VM, "VCO modulator ENV-1 mod", "From 0 to 10: how far ENV-1 raises the pitch at its top, a blip at 1 or 2 and four octaves at 10; on a synced VCO-2 it sweeps the harmonics. At {value}, {48 * (value / 10) ^ 2} semitones.", 0)
vm_sum = f.gain("vco mod")
f.connect(depth("vco lfo depth", lfo_voice, vm_lfo, "0.25 * x ^ 2"), "audio", vm_sum, "audio")
f.connect(depth("vco env depth", env1, vm_env, "x ^ 2", out="level"), "audio", vm_sum, "audio")
vm_dest = f.switch("vco mod dest", VM, "VCO modulator destination", "Which oscillators the LFO and ENV-1 bend: VCO-1, VCO-2, or both.", "VCO-1, VCO-2, VCO-1 and 2", 3)
to_v1 = f.gain("vco mod to vco1", vm_sum)
opened_by(vm_dest, (1, 3), to_v1)
fan(to_v1, "audio", V1_PITCH, -48, 48)
to_v2 = f.gain("vco mod to vco2", vm_sum)
opened_by(vm_dest, (2, 3), to_v2)
fan(to_v2, "audio", V2_PITCH, -48, 48)

# ---------------------------------------------------------------- VCO-1
V1 = "VCO-1"
noise = f.module("white noise", "noise", "per-voice")
f.say("setting", q(noise), "stereo off")
v2_out = f.gain("vco2 out")   # VCO-2 as switched, which cross mod and the mixer both take
cross = f.knob("cross mod", V1, "VCO-1 cross mod", "From 0 to 10: VCO-2 bends VCO-1's pitch at audio rate, frequency modulation, from a growl to a clang. At {value}, {48 * (value / 10) ^ 2} semitones either way at VCO-2's peak.", 0)
xmod = depth("cross mod depth", v2_out, cross, "x ^ 2")
fan(xmod, "audio", V1_PITCH, -48, 48)
v1_range = f.switch("vco1 range", V1, "VCO-1 range", "The octave, in feet as organ stops are: 8' plays the key as written, 16' an octave below, 4' and 2' one and two above.", "16', 8', 4', 2'", 2)
fan(v1_range, "choice", V1_PITCH, -12, 24)
v1_wave = f.switch("vco1 wave", V1, "VCO-1 waveform", "Triangle; sawtooth; pulse, its width the PWM's; or square.", "triangle, sawtooth, pulse, square", 2)
f.set(v1, "frame", 1)
f.mod(v1_wave, "option 1", v1, "frame", 0, -1, "adds")
v1_out = f.gain("vco1 out", v1)
v1_sub = f.gain("vco1 b taken", v1b)
opened_by(v1_wave, (3, 4), v1_sub)
v1_flip = f.gain("vco1 b flipped", v1_sub, amplitude=-1)
f.connect(v1_flip, "audio", v1_out, "audio")

# ---------------------------------------------------------------- VCO-2
V2 = "VCO-2"
sync_on = f.switch("sync", V2, "VCO-2 sync", "On, VCO-2 starts its cycle afresh with each of VCO-1's, so it plays at VCO-1's pitch and its own range, tune, and the VCO modulator set its harmonics: sweep it with ENV-1 for the tearing sync sound.", "off, on", 1)
for osc in (v2, v2b):
    f.say("setting", q(osc), "sync", "hard")
sync = f.gain("sync", v1, "phase")
f.opens(sync_on, 2, sync)
v2_range = f.switch("vco2 range", V2, "VCO-2 range", "The octave, in feet: 8' plays the key as written, 16' an octave below, 4' and 2' above; low drops it 7 octaves, below hearing, a slow wave for cross mod, still following the keys.", "low, 16', 8', 4', 2'", 3)
ranges = f.module("map", "vco2 ranges")
f.say("setting", q(ranges), "entries 5")
for entry, semis in enumerate((-84, -12, 0, 12, 24), 1):
    f.set(ranges, f"entry {entry} in", entry)
    f.set(ranges, f"entry {entry} out", semis)
f.mod(v2_range, "choice", ranges, "in", 1, 5)
fan(ranges, "out", V2_PITCH, -84, 24)
fine = f.knob("vco2 fine", V2, "VCO-2 fine tune", "From -5 to 5: VCO-2 against VCO-1, a semitone either way at the ends. At {value}, {20 * value} cents.", 0.35, low=-5, high=5)
fan(fine, "value", V2_PITCH, -1, 1)
v2_wave = f.switch("vco2 wave", V2, "VCO-2 waveform", "Sine; sawtooth; pulse, its width the PWM's; or noise, white.", "sine, sawtooth, pulse, noise", 2)
f.set(v2, "frame", 1)
f.mod(v2_wave, "option 1", v2, "frame", 0, -1, "adds")
v2_main = f.gain("vco2 main", v2)
f.mod(v2_wave, "option 4", v2_main, "amplitude", 1, 0)
f.connect(v2_main, "audio", v2_out, "audio")
v2_sub = f.gain("vco2 b taken", v2b)
f.opens(v2_wave, 3, v2_sub)
f.connect(f.gain("vco2 b flipped", v2_sub, amplitude=-1), "audio", v2_out, "audio")
v2_noise = f.gain("vco2 noise", noise)
f.opens(v2_wave, 4, v2_noise)
f.connect(v2_noise, "audio", v2_out, "audio")
for osc in (v2, v2b):
    f.connect(sync, "audio", osc, "sync")

# ---------------------------------------------------------------- PWM
PW = "PWM"
pwm = f.knob("pwm", PW, "PWM", "From 0 to 10: the pulses' width, from a square at 0 to 5 percent at 10, set by hand, swung that far and back by the LFO, or narrowed by ENV-1 as it rises. At {value}, by hand, {50 - 4.5 * value} percent.", 0)
pwm_src = f.switch("pwm source", PW, "PWM source", "What sets the width: the LFO, ENV-1, or the knob by hand.", "LFO, ENV-1, manual", 3)
swing = f.summing("pwm swing")
f.mod(lfo, "audio", swing, "value", 0, 1)
narrowing = f.gain("pwm narrowing")
for option, (src, out) in enumerate(((swing, "out"), (env1, "level")), 1):
    g = f.gain(f"pwm by {('lfo', 'env')[option - 1]}", src, out)
    f.opens(pwm_src, option, g)
    f.connect(g, "audio", narrowing, "audio")
by_hand = f.summing("pwm by hand")
f.mod(pwm_src, "option 3", by_hand, "value", 0, 1)
f.connect(by_hand, "out", narrowing, "audio")
f.set(narrowing, "amplitude", 0)
f.law(pwm, "x", narrowing, "amplitude", "adds")
for b, choice, name in ((v1b, v1_wave, "vco1"), (v2b, v2_wave, "vco2")):
    g = f.gain(f"pwm to {name}", narrowing)
    f.opens(choice, 3, g)
    f.mod(g, "audio", b, "phase", 0.45, -0.45)

# ---------------------------------------------------------------- Source mixer
SM = "Source mixer"
mix = f.knob("source mix", SM, "source mixer", "From 0 to 10: VCO-1 alone at 0, both at full at 5, VCO-2 alone at 10. At {value}, VCO-1 at {100 * min(1, 2 - value / 5)} percent and VCO-2 at {100 * min(1, value / 5)}.", 5)
mixer = f.gain("mixer")
LEVEL = 0.5
for src, formula, name in ((v1_out, "min(1, 2 - 2 * x)", "vco1"), (v2_out, "min(1, 2 * x)", "vco2")):
    g = f.gain(f"mix {name}", src)
    f.set(g, "amplitude", 0)
    f.law(mix, f"{LEVEL} * {formula}", g, "amplitude", "adds", name=f"mix {name} law")
    f.connect(g, "audio", mixer, "audio")

# ---------------------------------------------------------------- HPF
HP = "HPF"
hpf = f.module("high pass 6 dB", "hpf")
f.connect(mixer, "audio", hpf, "audio")
hp = f.knob("hpf cutoff", HP, "HPF cutoff", "From 0 to 10: a high pass without resonance, thinning the bass, from 10 Hz at 0, which is off, to 2 kHz at 10. At {value}, {10 * 200 ^ (value / 10)} Hz.", 0)
f.set(hpf, "cutoff", 0)
f.law(hp, "10 * 200 ^ x", hpf, "cutoff")

# ---------------------------------------------------------------- VCF
VF = "VCF"
slope = f.switch("vcf slope", VF, "VCF slope", "12 dB an octave, brighter and rounder, or 24 dB, the fuller low pass.", "12 dB, 24 dB", 2)
v12 = f.module("ladder low pass 12 dB", "vcf 12")
v24 = f.module("ladder low pass 24 dB", "vcf 24")
vcf_out = f.gain("vcf out")
for option, v in ((1, v12), (2, v24)):
    f.connect(hpf, "audio", v, "audio")
    g = f.gain(f"vcf {('12', '24')[option - 1]} on", v)
    f.opens(slope, option, g)
    f.connect(g, "audio", vcf_out, "audio")
cut = f.octaves("cutoff octaves", v24, "cutoff", 20)
f.set(v12, "cutoff", 20)
f.mod(cut, "out", v12, "cutoff", 0.5, 2, "multiplies")
cutoff = f.knob("vcf cutoff", VF, "VCF cutoff", "From 0 to 10, each step an octave: at {value}, {20 * 2 ^ value} Hz at A 4 before the envelope, LFO, and key follow move it.", 6)
f.mod(cutoff, "value", cut, "x", 0, 10)
res = f.knob("vcf res", VF, "VCF resonance", "From 0 to 10: a peak at the cutoff, ringing on its own near 10. At {value}, a Q of {0.5 * 800 ^ ((value / 10) ^ 1.5)}.", 0)
for v in (v12, v24):
    f.set(v, "Q", 0)
q_fn = f.law(res, "0.5 * 800 ^ (x ^ 1.5)", v24, "Q")
f.mod(q_fn, "out", v12, "Q", *declared("0.5 * 800 ^ (x ^ 1.5)", 0, 1))
env_src = f.switch("vcf env source", VF, "VCF envelope source", "Which envelope moves the cutoff: ENV-1, or ENV-2, the VCA's.", "ENV-1, ENV-2", 1)
env_amt = f.knob("vcf env", VF, "VCF envelope modulation", "From 0 to 10: how far the envelope opens the cutoff, an octave a step. At {value}, {value} octaves at the envelope's top.", 3)
env_depth = f.gain("vcf env depth")
for option, env in ((1, env1), (2, env2)):
    g = f.gain(f"vcf env {option}", env, "level")
    f.opens(env_src, option, g)
    f.connect(g, "audio", env_depth, "audio")
f.set(env_depth, "amplitude", 0)
f.law(env_amt, "x", env_depth, "amplitude", "adds")
f.mod(env_depth, "audio", cut, "x", -10, 10)
vcf_lfo = f.knob("vcf lfo", VF, "VCF LFO modulation", "From 0 to 10: how far the LFO moves the cutoff, up to 4 octaves either way at 10. At {value}, {0.4 * value} octaves.", 0)
f.mod(depth("vcf lfo depth", lfo_voice, vcf_lfo, "x"), "audio", cut, "x", -4, 4)
kf = f.knob("vcf key follow", VF, "VCF key follow", "From 0 to 10: how far the cutoff follows the keys, fully at 10, so the resonance whistles in tune. At {value}, {10 * value} percent.", 5)
tracking = f.gain("vcf tracking")
f.connect("note", "pitch", tracking, "audio")
f.set(tracking, "amplitude", 0)
f.law(kf, "x", tracking, "amplitude", "adds")
f.mod(tracking, "audio", cut, "x", -1 / 12, 1 / 12)

# ---------------------------------------------------------------- VCA
VA = "VCA"
trem_knob = f.knob("vca lfo", VA, "VCA LFO modulation", "From 0 to 10: tremolo, the LFO swinging the loudness, by half either way at 10. At {value}, from {20 * log10(1 - value / 20)} to {20 * log10(1 + value / 20)} dB.", 0)
trem = f.gain("tremolo", vcf_out)
f.mod(depth("tremolo depth", lfo_voice, trem_knob, "x"), "audio", trem, "amplitude", -0.5, 0.5, "adds")
vca = f.gain("vca", trem)
f.mod(env2, "level", vca, "amplitude", 0, 1)
f.set(vca, "dB", -0.8)
lvl = f.knob("vca level", VA, "VCA level", "From 0 to 10: how loud, as it comes at 5. At {value}, {20 * log10(value / 5 + 0.000001)} dB.", 5)
f.law(lvl, "2 * x", vca, "amplitude", "multiplies")
f.connect(vca, "audio", "voice sum", "audio")

# ---------------------------------------------------------------- ENV-1 and ENV-2
KEY = "2 ^ (0 - x / 24)"
for env, cat, rests in ((env1, "ENV-1", (0, 5, 3, 4)), (env2, "ENV-2", (0, 5, 8, 4))):
    key = cat.lower().replace("-", "")
    k = f.knob(f"{key} attack", cat, f"{cat} attack", "From 0 to 10: from 1 millisecond to 5 seconds in equal ratios. At {value}, {0.001 * 5000 ^ (value / 10)} seconds.", rests[0])
    f.law(k, "0.001 * 5000 ^ x", env, "attack")
    k = f.knob(f"{key} decay", cat, f"{cat} decay", "From 0 to 10: from 1 millisecond to 10 seconds to fall to the sustain, in equal ratios. At {value}, {0.001 * 10000 ^ (value / 10)} seconds, as a fall of 60 dB.", rests[1])
    f.law(k, "0.001 * 10000 ^ x", env, "decay")
    k = f.knob(f"{key} sustain", cat, f"{cat} sustain", "From 0 to 10: where the envelope stays while the key is held. At {value}, {10 * value} percent.", rests[2])
    f.law(k, "x", env, "sustain")
    k = f.knob(f"{key} release", cat, f"{cat} release", "From 0 to 10: from 1 millisecond to 10 seconds after the key, in equal ratios. At {value}, {0.001 * 10000 ^ (value / 10)} seconds, as a fall of 60 dB.", rests[3])
    f.law(k, "0.001 * 10000 ^ x", env, "release")
    sw = f.switch(f"{key} key follow", cat, f"{cat} key follow", "On, higher keys shorten the attack, decay, and release and lower keys lengthen them: half as long two octaves above A 4, twice as long two below.", "off, on", 1)
    g = f.gain(f"{key} key", None)
    f.connect("note", "pitch", g, "audio")
    f.opens(sw, 2, g)
    fn = f.module("function", f"{key} key law")
    f.say("setting", q(fn), "range any")
    f.say("setting", q(fn), "formula", q(KEY))
    f.mod(g, "audio", fn, "x", -1, 1)
    lo, hi = declared(KEY, -1, 1)
    for port in ("attack", "decay", "release"):
        f.mod(fn, "out", env, port, lo, hi, "multiplies")

f.write("flows/jupiter8.batch.txt")
