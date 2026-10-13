"""Writes flows/odyssey.batch.txt, the ARP Odyssey (flows/odyssey.README.md).
python flows/build.py odyssey builds flows/odyssey.calmflow."""

from analog import Flow, q

# The output's level in dB, where the default sound reads about -20 LUFS at C3.
OUT_DB = 2.5
# Each mixer slider's share at 10: two oscillators well up meet the rev 3 ladder's saturation.
MIX_SCALE = 0.5

f = Flow("Odyssey", "arp",
         "An ARP Odyssey: an LFO giving a sine and a square; a sample and hold of VCO-1 and noise, clocked by the LFO or the keys, with a lag; two oscillators, each a saw and a pulse with frequency modulation and pulse width modulation, VCO-2 synced to VCO-1 at a switch; a mixer of noise or the ring modulator and each oscillator's saw or square; a high pass; the low pass, rev 1's two-pole or rev 3's four-pole ladder; an AR and an ADSR envelope, the LFO repeating them at a switch; and the VCA, laid out as its panel is, left to right: LFO, Sample and hold, VCO-1, VCO-2, Mixer, HPF, VCF, AR envelope, ADSR envelope, Envelope trigger, VCA. The Odyssey was duophonic, its two oscillators split between the lowest and highest keys held; here both oscillators play on every voice: set the patch to mono, its glide the portamento, to play it as one.")


def fan(frm, out, targets, low, high, combines=None):
    for to, inp in targets:
        f.mod(frm, out, to, inp, low, high, combines)


def chooser(name, switch, sources):
    """A gain summing the sources, each heard only while the switch rests on its option."""
    total = f.gain(name)
    for option, (src, out, label, *scale) in enumerate(sources, 1):
        g = f.gain(f"{name} {label}", src, out, amplitude=scale[0] if scale else None)
        f.opens(switch, option, g)
        f.connect(g, "audio", total, "audio")
    return total


def depth(name, frm, knob, formula, out="audio"):
    """A gain passing what it hears by the knob's law, nothing at 0."""
    g = f.gain(name, frm, out)
    f.set(g, "amplitude", 0)
    f.law(knob, formula, g, "amplitude", "adds", name=f"{name.removeprefix(f.prefix + ' ')} law")
    return g


# ---------------------------------------------------------------- LFO: one for every voice
LFO = "LFO"
speed = f.knob("lfo speed", LFO, "LFO speed", "From 0 to 10: from 0.2 to 20 hertz, the Odyssey's range, in equal ratios. At {value}, {0.2 * 100 ^ (value / 10)} Hz, shared by every voice.", 4)
lfo = {}
for shape in ("sine", "square", "saw"):
    # The saw is not on the panel: its fall, at the square's rise, is the sample and hold's clock.
    osc = f.module(shape, f"lfo {shape}")
    f.set(osc, "frequency", 0)
    f.law(speed, "0.2 * 100 ^ x", osc, "frequency", name=f"lfo {shape} speed law")
    lfo[shape] = osc

# ---------------------------------------------------------------- the noise generator, white or pink
white = f.module("white noise", "white noise", "per-voice")
pink = f.module("pink noise", "pink noise", "per-voice")
for n in (white, pink):
    f.say("setting", q(n), "stereo off")

# ---------------------------------------------------------------- the oscillators, made first
v1_saw, v1_saw_b, v1_pulse = f.pulse_pair("vco1")
v2_saw, v2_saw_b, v2_pulse = f.pulse_pair("vco2")
VCO1 = [(v1_saw, "pitch"), (v1_saw_b, "pitch")]
VCO2 = [(v2_saw, "pitch"), (v2_saw_b, "pitch")]

# ---------------------------------------------------------------- the envelopes, made first
adsr = f.module("envelope", "adsr")
ar = f.module("envelope", "ar")
for env in (adsr, ar):
    for port in ("attack", "decay", "sustain", "release"):
        f.set(env, port, 0)
    f.say("setting", q(env), q("decay shape"), "exponential")
    f.say("setting", q(env), q("release shape"), "exponential")
f.set(ar, "sustain", 1)

# ---------------------------------------------------------------- Sample and hold
SH = "Sample and hold"
sh_osc = f.switch("sh vco1", SH, "S/H mixer VCO-1 wave", "Which of VCO-1's waves the sample and hold's mixer hears: the saw or the square.", "saw, square", 1)
sh_osc_level = f.knob("sh vco1 level", SH, "S/H mixer VCO-1", "From 0 to 10: how much of VCO-1 the sample and hold takes. Sampled by a slow clock, an oscillator gives steps in a pattern that follows the two rates. At {value}, {10 * value} percent.", 0)
sh_noise_level = f.knob("sh noise level", SH, "S/H mixer noise", "From 0 to 10: how much noise the sample and hold takes, random steps. At {value}, {10 * value} percent.", 10)
sh_clock = f.switch("sh trigger", SH, "S/H trigger", "What clocks the sample and hold: the LFO, a new step at each rise of its square, or the keyboard, a new step at each key.", "LFO, keyboard", 1)
lag = f.knob("sh lag", SH, "S/H lag", "From 0 to 10: how smoothly the held steps glide one into the next, from sharp steps at 0 to a glide of about a third of a second at 10. At {value}, a time constant of {1000 * 0.00016 * 2000 ^ (value / 10)} milliseconds.", 0)

v1_wave_for_sh = chooser("sh vco1 wave", sh_osc, ((v1_saw, "audio", "saw"), (v1_pulse, "audio", "square")))
sh_in = f.gain("sh mixer")
g = depth("sh vco1 part", v1_wave_for_sh, sh_osc_level, "x")
f.connect(g, "audio", sh_in, "audio")
noise_for_sh = f.gain("sh noise")  # the noise generator's colour, below, opens one of white or pink into it
g = depth("sh noise part", noise_for_sh, sh_noise_level, "x")
f.connect(g, "audio", sh_in, "audio")
sh = f.module("sample and hold", "sh", "per-voice")
f.say("setting", q(sh), "source input")
f.say("setting", q(sh), "retrigger", q("every note"))
f.set(sh, "frequency", 0)
f.connect(sh_in, "audio", sh, "audio")
# The clock: the LFO's saw brought to a phase of 0 to 1, so the hold takes a value where it
# falls back, as the square rises; held still, at the keyboard, only a key takes one.
clock = f.gain("sh clock", lfo["saw"])
f.opens(sh_clock, 1, clock)
f.mod(clock, "audio", sh, "phase", 0, 1)
smooth = f.module("low pass 6 dB", "sh lag filter")
f.connect(sh, "audio", smooth, "audio")
f.set(smooth, "cutoff", 0)
f.law(lag, "1 / (6.2832 * 0.00016 * 2000 ^ x)", smooth, "cutoff")
sh_out = smooth

# ---------------------------------------------------------------- VCO-1 and VCO-2
def vco(n, targets, read, rest_coarse, rest_fine):
    cat = f"VCO-{n}"
    coarse = f.knob(f"vco{n} coarse", cat, f"VCO-{n} coarse", "From -36 to 36 semitones, three octaves either way of the key, a slider and not stepped: at {value}, {value} semitones.", rest_coarse, low=-36, high=36, unit="semitones")
    fan(coarse, "value", targets, -36, 36)
    fine = f.knob(f"vco{n} fine", cat, f"VCO-{n} fine", "A semitone either way: at {value}, {100 * value} cents.", rest_fine, low=-1, high=1, unit="semitones")
    fan(fine, "value", targets, -1, 1)
    kb = f.switch(f"vco{n} kbd", cat, f"VCO-{n} keyboard", "On, the oscillator follows the keys; drone, it ignores them and stays where coarse and fine put it from A 4, 440 hertz.", "on, drone", 1)
    unkey = f.gain(f"vco{n} unkeyed")
    f.connect("note", "pitch", unkey, "audio")
    f.opens(kb, 2, unkey)
    fan(unkey, "audio", targets, 1, -1)
    # FM: the LFO's sine or square, and the sample and hold or the ADSR.
    fm1_src = f.switch(f"vco{n} fm1 source", cat, f"VCO-{n} FM LFO wave", "Which of the LFO's waves the first FM slider bends the pitch with: the sine, a vibrato, or the square, a trill.", "sine, square", 1)
    fm1 = f.knob(f"vco{n} fm1", cat, f"VCO-{n} FM LFO", "From 0 to 10: how far the LFO bends the pitch, up to an octave either way at 10, vibrato low on the slider. At {value}, {12 * (value / 10) ^ 2} semitones.", 0)
    wave = chooser(f"vco{n} fm1 wave", fm1_src, ((lfo["sine"], "audio", "sine"), (lfo["square"], "audio", "square")))
    g = depth(f"vco{n} fm1 depth", wave, fm1, "x ^ 2")
    fan(g, "audio", targets, -12, 12)
    fm2_src = f.switch(f"vco{n} fm2 source", cat, f"VCO-{n} FM S/H or ADSR", "Which the second FM slider bends the pitch with: the sample and hold, random steps either way, or the ADSR, up at its top.", "S/H, ADSR", 1)
    fm2 = f.knob(f"vco{n} fm2", cat, f"VCO-{n} FM S/H or ADSR", "From 0 to 10: how far the sample and hold or the ADSR bends the pitch, up to three octaves at 10. At {value}, {36 * (value / 10) ^ 2} semitones.", 0)
    src = f.gain(f"vco{n} fm2 wave")
    g = f.gain(f"vco{n} fm2 sh", sh_out)
    f.opens(fm2_src, 1, g)
    f.connect(g, "audio", src, "audio")
    g = f.gain(f"vco{n} fm2 adsr", adsr, "level")
    f.opens(fm2_src, 2, g)
    f.connect(g, "audio", src, "audio")
    g = depth(f"vco{n} fm2 depth", src, fm2, "x ^ 2")
    fan(g, "audio", targets, -36, 36)
    # The pulse's width, and its modulation by the LFO's sine or the ADSR.
    pw = f.knob(f"vco{n} pw", cat, f"VCO-{n} pulse width", "From 0 to 10, heard on the square: a square at 0, narrowing to 5 percent at 10. At {value}, {50 - 4.5 * value} percent.", 0)
    f.set(read, "phase", 0.5)
    f.law(pw, "0 - 0.45 * x", read, "phase")
    pwm_src = f.switch(f"vco{n} pwm source", cat, f"VCO-{n} PWM source", "What swings the pulse's width: the LFO's sine, either way, or the ADSR, narrowing it at its top.", "LFO, ADSR", 1)
    pwm = f.knob(f"vco{n} pwm", cat, f"VCO-{n} PWM", "From 0 to 10: how far the LFO or the ADSR moves the width, up to 40 percent of the cycle at 10. At {value}, {4 * value} percent.", 0)
    src = chooser(f"vco{n} pwm wave", pwm_src, ((lfo["sine"], "audio", "lfo"), (adsr, "level", "adsr")))
    g = depth(f"vco{n} pwm depth", src, pwm, "x")
    f.mod(g, "audio", read, "phase", 0.4, -0.4)
    return cat


vco(1, VCO1, v1_saw_b, 0, 0)
cat2 = vco(2, VCO2, v2_saw_b, 0, 0.08)
sync_on = f.switch("vco2 sync", cat2, "VCO-2 sync", "On, VCO-2 starts its cycle afresh with each of VCO-1's, so it plays at VCO-1's pitch and its own coarse sets its harmonics: sweep it for the tearing sync sound.", "off, on", 1)
for osc in (v2_saw, v2_saw_b):
    f.say("setting", q(osc), "sync", "hard")
sync = f.gain("sync", v1_saw, "phase")
f.opens(sync_on, 2, sync)
for osc in (v2_saw, v2_saw_b):
    f.connect(sync, "audio", osc, "sync")

# ---------------------------------------------------------------- Mixer
MX = "Mixer"
colour = f.switch("noise colour", MX, "noise generator", "The noise's colour, in the mixer and the sample and hold alike: white, bright and hissing, or pink, falling 3 dB an octave, a rushing.", "white, pink", 1)
for option, n in enumerate((white, pink), 1):
    # Pink is brought up to white's loudness.
    g = f.gain(f"noise {('white', 'pink')[option - 1]}", n, amplitude=(1, 1.5)[option - 1])
    f.opens(colour, option, g)
    f.connect(g, "audio", noise_for_sh, "audio")
noise = noise_for_sh
ring_src = f.switch("mix noise ring", MX, "mixer noise or ring mod", "What the first slider brings in: the noise, or the ring modulator, VCO-1's square times VCO-2's, the sums and differences of their pitches, metallic and clangorous.", "noise, ring mod", 1)
ring = f.gain("ring", v2_pulse)
f.mod(v1_pulse, "audio", ring, "amplitude", -1, 1)
# Each brought to about a saw's loudness at the same slider.
first = chooser("mix first", ring_src, ((noise, "audio", "noise", 0.6), (ring, "audio", "ring", 0.55)))
mixer = f.gain("mixer")
f.set(mixer, "amplitude", MIX_SCALE)
first_level = f.knob("mix noise ring level", MX, "mixer noise or ring mod level", "From 0 to 10: how loud the noise or the ring modulator is. At {value}, {10 * value} percent.", 0)
g = depth("mix first level", first, first_level, "x")
f.connect(g, "audio", mixer, "audio")
for n, saw, pulse, rest in ((1, v1_saw, v1_pulse, 10), (2, v2_saw, v2_pulse, 0)):
    sw = f.switch(f"mix vco{n} wave", MX, f"mixer VCO-{n} wave", f"Which of VCO-{n}'s waves the mixer hears: the saw or the square, its width the pulse width's.", "saw, square", 1)
    wave = chooser(f"mix vco{n}", sw, ((saw, "audio", "saw"), (pulse, "audio", "square")))
    lev = f.knob(f"mix vco{n} level", MX, f"mixer VCO-{n} level", f"From 0 to 10: how loud VCO-{n} is. At {{value}}, {{10 * value}} percent.", rest)
    g = depth(f"mix vco{n} level", wave, lev, "x")
    f.connect(g, "audio", mixer, "audio")

# ---------------------------------------------------------------- HPF
HPF = "HPF"
hpf = f.module("high pass 6 dB", "hpf")
f.connect(mixer, "audio", hpf, "audio")
hp = f.knob("hpf cutoff", HPF, "HPF cutoff", "From 0 to 10: a gentle high pass, without resonance, thinning the sound from below, from 16 hertz at 0, which passes everything, to 16 kilohertz at 10. At {value}, {16 * 1000 ^ (value / 10)} Hz.", 0)
f.set(hpf, "cutoff", 0)
f.law(hp, "16 * 1000 ^ x", hpf, "cutoff")

# ---------------------------------------------------------------- VCF
VCF = "VCF"
rev = f.switch("vcf type", VCF, "VCF type", "The filter: rev 1, the first Odyssey's two-pole low pass, 12 dB an octave, smoother and brighter; or rev 3, the later four-pole ladder, 24 dB an octave, darker, and screaming at high resonance.", "rev 1 12 dB, rev 3 24 dB", 2)
two = f.module("low pass", "vcf rev1")
four = f.module("ladder low pass 24 dB", "vcf rev3")
octs = f.module("function", "cutoff octaves")
f.say("setting", q(octs), "range any")
f.say("setting", q(octs), "formula", q("2 ^ x"))
vcf_out = f.gain("vcf out")
for filt, option in ((two, 1), (four, 2)):
    f.connect(hpf, "audio", filt, "audio")
    f.set(filt, "cutoff", 20)
    f.mod(octs, "out", filt, "cutoff", 0.5, 2, "multiplies")
    g = f.gain(f"vcf {('rev1', 'rev3')[option - 1]} heard", filt)
    f.opens(rev, option, g)
    f.connect(g, "audio", vcf_out, "audio")
cut = f.knob("vcf cutoff", VCF, "VCF cutoff", "From 0 to 10, each step an octave: at {value}, {20 * 2 ^ value} Hz before the keyboard, the modulation, and the envelope move it.", 6)
f.mod(cut, "value", octs, "x", 0, 10)
res = f.knob("vcf res", VCF, "VCF resonance", "From 0 to 10: a peak at the cutoff; rev 3 rings close to oscillating at 10, rev 1 rings more gently. At {value}, a Q of {0.5 * 800 ^ ((value / 10) ^ 1.5)} on rev 3 and {0.7 * 40 ^ ((value / 10) ^ 1.5)} on rev 1.", 0)
f.set(four, "Q", 0)
f.law(res, "0.5 * 800 ^ (x ^ 1.5)", four, "Q", name="vcf rev3 Q law")
f.set(two, "Q", 0)
f.law(res, "0.7 * 40 ^ (x ^ 1.5)", two, "Q", name="vcf rev1 Q law")
kybd = f.knob("vcf kybd", VCF, "VCF keyboard CV", "From 0 to 10: how far the cutoff follows the keys, fully at 10, so the resonance whistles in tune. At {value}, {10 * value} percent.", 5)
track = f.gain("vcf tracking")
f.connect("note", "pitch", track, "audio")
f.set(track, "amplitude", 0)
f.law(kybd, "x", track, "amplitude", "adds")
f.mod(track, "audio", octs, "x", -1 / 12, 1 / 12)
mod_src = f.switch("vcf mod source", VCF, "VCF modulation S/H or LFO", "What the modulation slider moves the cutoff with: the sample and hold, random steps, or the LFO's sine, a wah.", "S/H, LFO", 1)
mod_amt = f.knob("vcf mod", VCF, "VCF modulation", "From 0 to 10: how far the sample and hold or the LFO moves the cutoff, up to 4 octaves either way at 10. At {value}, {0.4 * value} octaves.", 0)
src = chooser("vcf mod wave", mod_src, ((sh_out, "audio", "sh"), (lfo["sine"], "audio", "lfo")))
g = depth("vcf mod depth", src, mod_amt, "x")
f.mod(g, "audio", octs, "x", -4, 4)
env_src = f.switch("vcf env source", VCF, "VCF envelope ADSR or AR", "Which envelope the envelope slider moves the cutoff with: the ADSR or the AR.", "ADSR, AR", 1)
env_amt = f.knob("vcf env", VCF, "VCF envelope", "From 0 to 10: how far the envelope raises the cutoff at its top, an octave a step. At {value}, {value} octaves.", 3)
src = chooser("vcf env wave", env_src, ((adsr, "level", "adsr"), (ar, "level", "ar")))
g = depth("vcf env depth", src, env_amt, "x")
f.mod(g, "audio", octs, "x", -10, 10)

# ---------------------------------------------------------------- the envelopes' panels
ATTACK = "From 0 to 10: from 2 milliseconds to 5 seconds to rise. At {value}, {0.002 * 2500 ^ (value / 10)} seconds."
FALL = "From 0 to 10: from 10 milliseconds to 10 seconds{to}. At {{value}}, {{0.01 * 1000 ^ (value / 10)}} seconds, as a fall of 60 dB."
AR = "AR envelope"
a = f.knob("ar attack", AR, "AR attack", ATTACK, 0)
f.law(a, "0.002 * 2500 ^ x", ar, "attack")
r = f.knob("ar release", AR, "AR release", FALL.format(to=" to fall after the key"), 2)
f.law(r, "0.01 * 1000 ^ x", ar, "release")
AD = "ADSR envelope"
a = f.knob("adsr attack", AD, "ADSR attack", ATTACK, 0)
f.law(a, "0.002 * 2500 ^ x", adsr, "attack")
d = f.knob("adsr decay", AD, "ADSR decay", FALL.format(to=" to fall to the sustain"), 5)
f.law(d, "0.01 * 1000 ^ x", adsr, "decay")
s = f.knob("adsr sustain", AD, "ADSR sustain", "From 0 to 10: where the envelope stays while the key is held. At {value}, {10 * value} percent.", 7)
f.law(s, "x", adsr, "sustain")
r = f.knob("adsr release", AD, "ADSR release", FALL.format(to=" to fall after the key"), 4)
f.law(r, "0.01 * 1000 ^ x", adsr, "release")

# ---------------------------------------------------------------- Envelope trigger
TR = "Envelope trigger"
repeat = f.switch("env trigger", TR, "envelope trigger", "What starts both envelopes: the keyboard, once a key; or LFO repeat, the LFO's square starting them again at each rise while the key is held.", "keyboard, LFO repeat", 1)
trig = f.summing("env gate")
# Keyboard: 1. LFO repeat: 0.5 and half the square, 1 while it is high and 0 while low. A gain
# closed gives 0, which a modulation of -0.5 to 0.5 passes as 0.
f.mod(repeat, "option 1", trig, "value", 0, 1)
f.mod(repeat, "option 2", trig, "value", 0, 0.5)
pulses = f.gain("env gate lfo", lfo["square"])
f.opens(repeat, 2, pulses)
f.mod(pulses, "audio", trig, "value", -0.5, 0.5)
for env in (adsr, ar):
    f.mod(trig, "out", env, "gate", -1, 1)

# ---------------------------------------------------------------- VCA
VCA = "VCA"
vca_src = f.switch("vca env", VCA, "VCA envelope", "Which envelope shapes the loudness: the AR or the ADSR.", "AR, ADSR", 2)
vca = f.gain("vca", vcf_out)
f.set(vca, "amplitude", 0)
drone = f.knob("vca gain", VCA, "VCA gain", "From 0 to 10: opens the VCA whatever the envelope, a drone while a voice sounds, the envelope rising from it to full; open at 10. At {value}, {10 * value} percent.", 0)
f.law(drone, "x", vca, "amplitude", "adds")
# The envelope fills what the drone leaves, so the VCA opens no further than full.
for option, env in ((1, ar), (2, adsr)):
    label = ('ar', 'adsr')[option - 1]
    g = f.gain(f"vca {label}", env, "level")
    f.opens(vca_src, option, g)
    f.law(drone, "1 - x", g, "amplitude", "multiplies", name=f"vca {label} room law")
    f.mod(g, "audio", vca, "amplitude", -1, 1, "adds")
out = f.gain("out", vca)
f.set(out, "dB", OUT_DB)
f.connect(out, "audio", "voice sum", "audio")

f.write("flows/odyssey.batch.txt")
