"""Writes flows/cs80.batch.txt, the Yamaha CS-80 (flows/cs80.README.md).
python flows/build.py cs80 builds flows/cs80.calmflow."""

from analog import Flow, q

f = Flow("CS-80", "cs",
         "A Yamaha CS-80: two whole channels a voice, I and II, each a VCO of pulse, saw, noise, and a sine mixed in after the filters, a high pass and a low pass in series with the CS-80's envelope of initial and attack levels, and a VCA; touch response to velocity and to pressure, the sub oscillator, the ring modulator, keyboard scaling, master brilliance and resonance, and the chorus or tremolo after the voices. The ribbon is the patch's pitch bend and portamento its glide. It had eight voices: set the patch to eight to play it as one.")

laws = {}


def law(control, formula, to, inp, combines="adds"):
    """analog.py's law, its function named afresh each time a control has more than one."""
    short = control.removeprefix("cs ")
    laws[short] = laws.get(short, 0) + 1
    name = f"{short} law" if laws[short] == 1 else f"{short} law {laws[short]}"
    return f.law(control, formula, to, inp, combines, name=name)


def depth_gain(name, frm, out, knob, formula, voicing=None):
    """A gain at 0, the knob's law opening it: what comes in, scaled by the knob."""
    g = f.gain(name, frm, out, amplitude=0, voicing=voicing)
    law(knob, formula, g, "amplitude")
    return g


ATTACK = "0.001 * 3000 ^ x"       # 1 ms to 3 s
FALL = "0.01 * 1000 ^ x"          # 10 ms to 10 s, a fall of 60 dB
ATTACK_SAYS = "From 0 to 10: from 1 millisecond to 3 seconds. At {value}, {0.001 * 3000 ^ (value / 10)} seconds."
FALL_SAYS = "From 0 to 10: from 10 milliseconds to 10 seconds, as a fall of 60 dB. At {value}, {0.01 * 1000 ^ (value / 10)} seconds."

# ---- Touch response: velocity (initial) and pressure (after), each voice its own ----
TOUCH = "Touch response"
# The note's outputs are connected, not modulated: a flow file keeps only connections from the note.
# Key pressure and channel pressure summed, whichever the keyboard sends.
touch = f.gain("touch after", voicing="per-voice")
f.connect("note", "pressure", touch, "audio")
f.connect("note", "aftertouch", touch, "audio")
i_bril = f.knob("initial brilliance", TOUCH, "initial brilliance", "From 0 to 10: how much a harder key opens both channels' filters. At {value}, {0.3 * value} octaves at full velocity.", 3)
i_level = f.knob("initial level", TOUCH, "initial level", "From 0 to 10: how much a softer key is quieter. At {value}, a key at half velocity {1.2 * value} dB below one at full, and at the softest {2.4 * value} dB.", 3)
a_bril = f.knob("after brilliance", TOUCH, "after brilliance", "From 0 to 10: how far pressing into a key opens its filters. At {value}, {0.3 * value} octaves at full pressure.", 0)
a_level = f.knob("after level", TOUCH, "after level", "From 0 to 10: how much louder pressing into a key makes it. At {value}, {1.2 * value} dB at full pressure.", 0)
a_pitch = f.knob("after pitch", TOUCH, "after pitch", "From 0 to 10: how far pressing into a key bends it up. At {value}, {0.2 * value} semitones at full pressure.", 0)
a_speed = f.knob("after speed", TOUCH, "after speed", "From 0 to 10: how much pressing into a key quickens the sub oscillator, the newest key's pressure for all. At {value}, {2 ^ (0.3 * value)} times at full pressure.", 0)
a_mod = f.knob("after modulation", TOUCH, "after modulation", "From 0 to 10: how much pressing into a key brings in the sub oscillator on the pitch, beside its VCO depth. At {value}, up to {0.1 * value} semitones either way at full pressure.", 0)

# Velocity on the cutoff (added in octaves) and on the level (in dB, from the softest up to 0 at full).
vel_bril = depth_gain("initial brilliance depth", None, None, i_bril, "x", "per-voice")
f.connect("note", "velocity", vel_bril, "audio")
vel_level = depth_gain("initial level depth", None, None, i_level, "x", "per-voice")
f.connect("note", "velocity", vel_level, "audio")
after_bril = depth_gain("after brilliance depth", touch, "audio", a_bril, "x", "per-voice")
after_level = depth_gain("after level depth", touch, "audio", a_level, "x", "per-voice")
after_pitch = depth_gain("after pitch depth", touch, "audio", a_pitch, "x", "per-voice")
after_speed = depth_gain("after speed depth", touch, "audio", a_speed, "x", "per-voice")
after_mod = depth_gain("after mod depth", touch, "audio", a_mod, "x", "per-voice")

# ---- Sub oscillator: one for every voice, each voice bringing it in over its delay ----
SUB = "Sub oscillator"
speed = f.knob("sub speed", SUB, "sub oscillator speed", "From 0 to 10: from 0.1 to 50 hertz. At {value}, {0.1 * 500 ^ (value / 10)} Hz.", 5)
function = f.switch("sub function", SUB, "sub oscillator function", "The sub oscillator's wave: a sine, a saw rising or falling, a square, random steps held, or noise, random steps smoothed.", "sine, saw up, saw down, square, random, noise", 1)
quicken = f.module("function", "sub speed octaves")
f.say("setting", q(quicken), "range any")
f.say("setting", q(quicken), "formula", q("2 ^ x"))
f.mod(after_speed, "audio", quicken, "x", -3, 3)
sub_sum = f.gain("sub out")
waves = []
for option, (label, kind, shape) in enumerate((("sine", "sine", None), ("saw up", "saw", None), ("saw down", "saw", None),
                                              ("square", "square", None), ("random", "sample and hold", None), ("noise", "sample and hold", None)), 1):
    osc = f.module(kind, f"sub {label}")
    f.set(osc, "frequency", 0)
    law(speed, "0.1 * 500 ^ x", osc, "frequency")
    f.mod(quicken, "out", osc, "frequency", 0.5, 2, "multiplies")
    src = osc
    if label == "saw down":
        src = f.gain("sub saw flipped", osc, amplitude=-1)
    if label == "noise":
        smooth = f.module("low pass 6 dB", "sub noise smoothing")
        f.connect(osc, "audio", smooth, "audio")
        f.set(smooth, "cutoff", 0)
        law(speed, "0.1 * 500 ^ x", smooth, "cutoff")
        f.mod(quicken, "out", smooth, "cutoff", 0.5, 2, "multiplies")
        src = f.gain("sub noise level", smooth, amplitude=2)
    g = f.gain(f"sub {label} on", src)
    f.opens(function, option, g)
    f.connect(g, "audio", sub_sum, "audio")
delay = f.knob("sub delay", SUB, "sub oscillator delay", "From 0 to 10: how long the sub oscillator takes to come in after a key, up to 3 seconds. At {value}, {3 * (value / 10) ^ 2} seconds.", 0)
fade = f.module("envelope", "sub delay env")
for port, value in (("attack", 0), ("decay", 0), ("sustain", 1), ("release", 0.02)):
    f.set(fade, port, value)
law(delay, "0.001 + 3 * x ^ 2", fade, "attack")
sub_voice = f.gain("sub voice", sub_sum, voicing="per-voice")
f.mod(fade, "level", sub_voice, "amplitude", 0, 1)
vco_depth = f.knob("sub vco", SUB, "sub oscillator VCO", "From 0 to 10: how far the sub oscillator bends the pitch, a vibrato at 1 or 2 and a siren at 10. At {value}, {12 * (value / 10) ^ 2} semitones either way.", 0)
vcf_depth = f.knob("sub vcf", SUB, "sub oscillator VCF", "From 0 to 10: how far the sub oscillator moves both channels' filters. At {value}, {0.4 * value} octaves either way.", 0)
vca_depth = f.knob("sub vca", SUB, "sub oscillator VCA", "From 0 to 10: how far the sub oscillator moves the loudness. At {value}, {1.2 * value} dB either way.", 0)
sub_vco = depth_gain("sub vco depth", sub_voice, "audio", vco_depth, "x ^ 2", "per-voice")
f.mod(after_mod, "audio", sub_vco, "amplitude", -1 / 12, 1 / 12, "adds")
sub_vcf = depth_gain("sub vcf depth", sub_voice, "audio", vcf_depth, "x", "per-voice")
sub_vca = depth_gain("sub vca depth", sub_voice, "audio", vca_depth, "x", "per-voice")

# ---- The pitch every oscillator shares, in semitones, a voice's own ----
pitch = f.summing("pitch", "per-voice")
f.mod(sub_vco, "audio", pitch, "value", -12, 12)
f.mod(after_pitch, "audio", pitch, "value", -2, 2)

noise = f.module("white noise", "noise", "per-voice")
mixer = f.gain("mixer", voicing="per-voice")

# ---- The two channels ----
defaults = {
    "I": dict(feet=2, pwm=0, pw=0, square=1, saw=2, noise=0, sine=0, hpf=0, hpf_res=0, lpf=6, lpf_res=2, il=4, al=4,
              fa=3, fd=5, fr=5, bril=0, level=10, a=1, d=5, s=8, r=4),
    "II": dict(feet=2, pwm=0, pw=0, square=2, saw=1, noise=0, sine=0, hpf=0, hpf_res=0, lpf=6, lpf_res=2, il=4, al=4,
               fa=3, fd=5, fr=5, bril=0, level=10, a=1, d=5, s=8, r=4),
}
channels = []
for index, ch in enumerate(("I", "II")):
    d = defaults[ch]
    lo = ch.lower()
    VCO, VCF, VCA = f"Channel {ch}, VCO", f"Channel {ch}, VCF", f"Channel {ch}, VCA"
    saw, saw_b, pulse = f.pulse_pair(f"{lo} vco")
    sine = f.wave_osc(f"{lo} sine", ["sin(tau * x)"])
    pitched = (saw, saw_b, sine)
    feet = f.switch(f"{lo} feet", VCO, f"{ch} feet", "The octave, in feet as organ stops are: 8' plays the key as written, 16' an octave below, 4' and 2' one and two above.", "16', 8', 4', 2'", d["feet"])
    for osc in pitched:
        f.mod(feet, "choice", osc, "pitch", -12, 24)
        f.mod(pitch, "out", osc, "pitch", -1, 1)
    # The pulse's width: PW narrows it by hand, the PWM sine swings it.
    pwm = f.knob(f"{lo} pwm", VCO, f"{ch} PWM", "From 0 to 10: the speed of the sine that swings the pulse's width, 0 holding it still. At {value}, {if(value > 0, 0.1 * 100 ^ (value / 10), 0)} Hz.", d["pwm"])
    pw = f.knob(f"{lo} pw", VCO, f"{ch} PW", "From 0 to 10: the pulse's width, a square at 0 and 5 percent at 10. At {value}, {50 - 4.5 * value} percent.", d["pw"])
    law(pw, "0 - 0.45 * x", saw_b, "phase")
    swing = f.module("sine", f"{lo} pwm sine")
    f.set(swing, "frequency", 0)
    law(pwm, "0.1 * 100 ^ x", swing, "frequency")
    swing_depth = depth_gain(f"{lo} pwm depth", swing, "audio", pwm, "min(1, 20 * x) * 0.2")
    f.mod(swing_depth, "audio", saw_b, "phase", -1, 1)
    square_on = f.switch(f"{lo} square", VCO, f"{ch} square", "The pulse, on or off; its width is PW's, swung by PWM.", "off, on", d["square"])
    saw_on = f.switch(f"{lo} saw", VCO, f"{ch} sawtooth", "The sawtooth, on or off.", "off, on", d["saw"])
    noise_level = f.knob(f"{lo} noise", VCO, f"{ch} noise", "From 0 to 10: white noise, beside the oscillator, about as loud as the saw at 10.", d["noise"])
    sine_level = f.knob(f"{lo} sine level", VCO, f"{ch} sine", "From 0 to 10: a sine at the oscillator's pitch, mixed in after the filters, so it stays pure as they close; as loud as the saw at 10.", d["sine"])
    mix = f.gain(f"{lo} vco mix")
    for source, switch in ((saw, saw_on), (pulse, square_on)):
        g = f.gain(f"{source.removeprefix('cs ')} on", source)
        f.opens(switch, 2, g)
        f.connect(g, "audio", mix, "audio")
    n = depth_gain(f"{lo} noise level", noise, "audio", noise_level, "1.2 * x")
    f.connect(n, "audio", mix, "audio")

    # ---- VCF: a high pass then a low pass, both moved by one sum in octaves ----
    hpf = f.module("high pass", f"{lo} hpf")
    lpf = f.module("low pass", f"{lo} lpf")
    f.connect(mix, "audio", hpf, "audio")
    f.connect(hpf, "audio", lpf, "audio")
    octaves = f.module("function", f"{lo} cutoff octaves")
    f.say("setting", q(octaves), "range any")
    f.say("setting", q(octaves), "formula", q("2 ^ x"))
    for filt, label, rest in ((hpf, "HPF", d["hpf"]), (lpf, "LPF", d["lpf"])):
        short = label.lower()
        cut = f.knob(f"{lo} {short} cutoff", VCF, f"{ch} {label} cutoff", "From 0 to 10, each step an octave: at {value}, {20 * 2 ^ value} Hz at A 4, following the keys, before the envelope, brilliance, and touch move it.", rest)
        f.set(filt, "cutoff", 0)
        law(cut, "20 * 2 ^ (10 * x)", filt, "cutoff")
        f.mod(octaves, "out", filt, "cutoff", 0.5, 2, "multiplies")
        f.say("setting", q(filt), q("key tracking"), "1")
        res = f.knob(f"{lo} {short} res", VCF, f"{ch} {label} resonance", "From 0 to 10: a peak at the cutoff. At {value}, a Q of {0.5 * 60 ^ (value / 10)}.", d[f"{short}_res"])
        f.set(filt, "Q", 0)
        law(res, "0.5 * 60 ^ x", filt, "Q")
    # The envelope: from IL below the cutoff up to AL above it over the attack, down to the
    # cutoff over the decay, held there, and back to IL over the release:
    #     octaves = -IL + IL * held + AL * peak
    # held rising over the attack and falling over the release, peak rising over the attack and
    # falling over the decay.
    il = f.knob(f"{lo} il", VCF, f"{ch} IL", "From 0 to 10, the initial level: how far below the cutoff the envelope starts, and returns to after the key. At {value}, {0.5 * value} octaves below.", d["il"])
    al = f.knob(f"{lo} al", VCF, f"{ch} AL", "From 0 to 10, the attack level: how far above the cutoff the attack takes it, before the decay brings it to the cutoff. At {value}, {0.5 * value} octaves above.", d["al"])
    fa = f.knob(f"{lo} vcf attack", VCF, f"{ch} VCF attack", ATTACK_SAYS, d["fa"])
    fd = f.knob(f"{lo} vcf decay", VCF, f"{ch} VCF decay", FALL_SAYS, d["fd"])
    fr = f.knob(f"{lo} vcf release", VCF, f"{ch} VCF release", FALL_SAYS, d["fr"])
    held = f.module("envelope", f"{lo} vcf held")
    peak = f.module("envelope", f"{lo} vcf peak")
    for env, sustain in ((held, 1), (peak, 0)):
        for port in ("attack", "decay", "release"):
            f.set(env, port, 0)
        f.set(env, "sustain", sustain)
        f.say("setting", q(env), q("decay shape"), "exponential")
        f.say("setting", q(env), q("release shape"), "exponential")
        law(fa, ATTACK, env, "attack")
    law(fd, FALL, peak, "decay")
    law(fd, FALL, peak, "release")
    law(fr, FALL, held, "release")
    law(il, "0 - 5 * x", octaves, "x")
    held_depth = depth_gain(f"{lo} il depth", held, "level", il, "x")
    f.mod(held_depth, "audio", octaves, "x", -5, 5)
    peak_depth = depth_gain(f"{lo} al depth", peak, "level", al, "x")
    f.mod(peak_depth, "audio", octaves, "x", -5, 5)

    # ---- VCA: the filtered sound and the sine, shaped ----
    bril = f.knob(f"{lo} brilliance", VCA, f"{ch} brilliance", "From -5 to 5: this channel's cutoffs. At {value}, {0.5 * value} octaves.", d["bril"], low=-5, high=5)
    f.mod(bril, "value", octaves, "x", -2.5, 2.5)
    f.mod(vel_bril, "audio", octaves, "x", -3, 3)
    f.mod(after_bril, "audio", octaves, "x", -3, 3)
    f.mod(sub_vcf, "audio", octaves, "x", -4, 4)

    sine_g = depth_gain(f"{lo} sine level gain", sine, "audio", sine_level, "x")
    vca = f.gain(f"{lo} vca", lpf)
    f.connect(sine_g, "audio", vca, "audio")
    env = f.module("envelope", f"{lo} vca env")
    for port in ("attack", "decay", "sustain", "release"):
        f.set(env, port, 0)
    f.say("setting", q(env), q("decay shape"), "exponential")
    f.say("setting", q(env), q("release shape"), "exponential")
    f.mod(env, "level", vca, "amplitude", 0, 1)
    level = f.knob(f"{lo} level", VCA, f"{ch} level", "From 0 to 10: this channel's loudness, at full at 10. At {value}, {20 * log10(value / 10 + 0.000001)} dB.", d["level"])
    law(level, "x", vca, "amplitude", "multiplies")
    for knob, port, formula, says in ((d["a"], "attack", ATTACK, ATTACK_SAYS), (d["d"], "decay", FALL, FALL_SAYS), (None, "sustain", "x", None), (d["r"], "release", FALL, FALL_SAYS)):
        if port == "sustain":
            k = f.knob(f"{lo} vca sustain", VCA, f"{ch} VCA sustain", "From 0 to 10: where the loudness stays while the key is held. At {value}, {20 * log10(value / 10 + 0.000001)} dB.", d["s"])
        else:
            k = f.knob(f"{lo} vca {port}", VCA, f"{ch} VCA {port}", says, knob)
        law(k, formula, env, port)
    # Velocity, pressure, the sub oscillator, and the scaling, in dB.
    f.mod(vel_level, "audio", vca, "dB", -24, 24)
    law(i_level, "0 - 24 * x", vca, "dB")
    f.mod(after_level, "audio", vca, "dB", -12, 12)
    f.mod(sub_vca, "audio", vca, "dB", -12, 12)
    f.connect(vca, "audio", mixer, "audio")
    channels.append(dict(pitched=pitched, filters=(hpf, lpf), octaves=octaves, vca=vca))

# ---- Mixer, master, and keyboard scaling: made after the channels, as the panel has them, and joined to them ----
MIX = "Mixer"
volumes = [f.knob("volume i", MIX, "channel I volume", "From 0 to 10: channel I's loudness in the mix. At {value}, {20 * log10(value / 10 + 0.000001)} dB from the top.", 8),
           f.knob("volume ii", MIX, "channel II volume", "From 0 to 10: channel II's loudness in the mix. At {value}, {20 * log10(value / 10 + 0.000001)} dB from the top.", 6)]
detune = f.knob("detune", MIX, "detune", "From -5 to 5: channel II against channel I. At {value}, {5 * value} cents.", 1, low=-5, high=5)
MASTER = "Master"
m_bril = f.knob("master brilliance", MASTER, "brilliance", "From -5 to 5: every filter's cutoff, both channels'. At {value}, {0.5 * value} octaves.", 0, low=-5, high=5)
m_res = f.knob("master resonance", MASTER, "resonance", "From -5 to 5: every filter's resonance, both channels', in equal ratios. At {value}, the Q times {2 ^ (value / 2.5)}.", 0, low=-5, high=5)
SCALE = "Keyboard scaling"
k_bril_low = f.knob("scaling brilliance low", SCALE, "brilliance low", "From -5 to 5: the cutoffs below C 4, growing to the bottom. At {value}, {0.6 * value} octaves at C 0.", 0, low=-5, high=5)
k_bril_high = f.knob("scaling brilliance high", SCALE, "brilliance high", "From -5 to 5: the cutoffs above C 4, growing to the top. At {value}, {0.6 * value} octaves at C 8.", 0, low=-5, high=5)
k_level_low = f.knob("scaling level low", SCALE, "level low", "From -5 to 5: the loudness below C 4, growing to the bottom. At {value}, {2.4 * value} dB at C 0.", 0, low=-5, high=5)
k_level_high = f.knob("scaling level high", SCALE, "level high", "From -5 to 5: the loudness above C 4, growing to the top. At {value}, {2.4 * value} dB at C 8.", 0, low=-5, high=5)
# The key from C 4: x is 0 there and 1 four octaves either way.
key = f.gain("scaling key", voicing="per-voice")
f.connect("note", "pitch", key, "audio")
key_offset = f.summing("scaling key offset")
f.set(key_offset, "value", 9 / 48)
below = f.module("function", "scaling below")
above = f.module("function", "scaling above")
for fn, formula in ((below, "max(0, 0 - x)"), (above, "max(0, x)")):
    f.say("setting", q(fn), "range", "--", q("-1 to 1"))
    f.say("setting", q(fn), "formula", q(formula))
    f.mod(key, "audio", fn, "x", -1 / 48, 1 / 48)
    f.mod(key_offset, "out", fn, "x", -1, 1)
BIPOLAR = "(x - 0.5) * 2"
k_bl = depth_gain("scaling brilliance low depth", below, "out", k_bril_low, BIPOLAR, "per-voice")
k_bh = depth_gain("scaling brilliance high depth", above, "out", k_bril_high, BIPOLAR, "per-voice")
k_ll = depth_gain("scaling level low depth", below, "out", k_level_low, BIPOLAR, "per-voice")
k_lh = depth_gain("scaling level high depth", above, "out", k_level_high, BIPOLAR, "per-voice")


for index, c in enumerate(channels):
    if index == 1:
        for osc in c["pitched"]:
            f.mod(detune, "value", osc, "pitch", -0.25, 0.25)
    for filt in c["filters"]:
        law(m_res, "2 ^ ((x - 0.5) * 4)", filt, "Q", "multiplies")
    f.mod(m_bril, "value", c["octaves"], "x", -2.5, 2.5)
    f.mod(k_bl, "audio", c["octaves"], "x", -3, 3)
    f.mod(k_bh, "audio", c["octaves"], "x", -3, 3)
    law(volumes[index], "x", c["vca"], "amplitude", "multiplies")
    f.mod(k_ll, "audio", c["vca"], "dB", -12, 12)
    f.mod(k_lh, "audio", c["vca"], "dB", -12, 12)

f.set(mixer, "dB", -5.5)
f.connect(mixer, "audio", "voice sum", "audio")

# ---- Ring modulator, after the voices: the sound times a sine whose speed an envelope sweeps ----
RING = "Ring modulator"
r_speed = f.knob("ring speed", RING, "ring modulator speed", "From 0 to 10: the sine's frequency, from 1 to 500 hertz. At {value}, {500 ^ (value / 10)} Hz before the envelope.", 5)
r_mod = f.knob("ring modulation", RING, "ring modulator modulation", "From 0 to 10: how much of the sound is ring modulated, none at 0 and all of it at 10. At {value}, {10 * value} percent.", 0)
r_depth = f.knob("ring depth", RING, "ring modulator depth", "From 0 to 10: how far the attack and decay sweep the speed up. At {value}, {0.6 * value} octaves at the envelope's top.", 0)
r_attack = f.knob("ring attack", RING, "ring modulator attack", ATTACK_SAYS, 0)
r_decay = f.knob("ring decay", RING, "ring modulator decay", FALL_SAYS, 5)
ring_env = f.module("envelope", "ring env", "global")
for port in ("attack", "decay", "sustain", "release"):
    f.set(ring_env, port, 0)
f.set(ring_env, "release", 0.01)
f.say("setting", q(ring_env), "retrigger", q("first note"))
f.say("setting", q(ring_env), q("decay shape"), "exponential")
law(r_attack, ATTACK, ring_env, "attack")
law(r_decay, FALL, ring_env, "decay")
ring_sine = f.module("sine", "ring sine")
f.set(ring_sine, "frequency", 0)
law(r_speed, "500 ^ x", ring_sine, "frequency")
sweep = f.module("function", "ring sweep octaves")
f.say("setting", q(sweep), "range any")
f.say("setting", q(sweep), "formula", q("2 ^ x"))
sweep_depth = depth_gain("ring sweep depth", ring_env, "level", r_depth, "x")
f.mod(sweep_depth, "audio", sweep, "x", -6, 6)
f.mod(sweep, "out", ring_sine, "frequency", 0.5, 2, "multiplies")
ring_out = f.gain("ring out")
dry = f.gain("ring dry", "voice sum", amplitude=1)
law(r_mod, "0 - x", dry, "amplitude", "adds")
ringed = f.gain("ring wet", "voice sum", amplitude=0)
law(r_mod, "x", ringed, "amplitude", "adds")
f.mod(ring_sine, "audio", ringed, "amplitude", -1, 1, "multiplies")
f.connect(dry, "audio", ring_out, "audio")
f.connect(ringed, "audio", ring_out, "audio")

# ---- Chorus and tremolo, after the voices ----
CT = "Master, Chorus and tremolo"
ct = f.switch("chorus tremolo", CT, "chorus tremolo", "Off; chorus, a delayed copy swinging beside the sound; or tremolo, the loudness swinging.", "off, chorus, tremolo", 2)
ct_speed = f.knob("ct speed", CT, "chorus tremolo speed", "From 0 to 10: from 0.2 to 10 hertz. At {value}, {0.2 * 50 ^ (value / 10)} Hz.", 3)
ct_depth = f.knob("ct depth", CT, "chorus tremolo depth", "From 0 to 10: the chorus's swing, up to 5 milliseconds either way, or the tremolo's, down to silence at its trough at 10. At {value}, {0.5 * value} milliseconds, or the trough {20 * log10(1 - value / 10 + 0.000001)} dB.", 5)
out = f.gain("out")
off = f.gain("ct off", ring_out)
f.opens(ct, 1, off)
f.connect(off, "audio", out, "audio")
chorus = f.module("chorus", "chorus")
f.connect(ring_out, "audio", chorus, "audio")
f.set(chorus, "rate", 0)
law(ct_speed, "0.2 * 50 ^ x", chorus, "rate")
f.set(chorus, "delay", 7)
f.set(chorus, "depth", 0)
law(ct_depth, "5 * x", chorus, "depth")
f.set(chorus, "mix", 0.5)
f.say("setting", q(chorus), "copies 1")
ch_level = f.gain("chorus level", chorus, amplitude=1.4)
f.opens(ct, 2, ch_level)
f.connect(ch_level, "audio", out, "audio")
trem_sine = f.module("sine", "tremolo sine")
f.set(trem_sine, "frequency", 0)
law(ct_speed, "0.2 * 50 ^ x", trem_sine, "frequency")
# The tremolo's level: 1 - depth / 2 + depth / 2 * sine, from 1 down to 1 - depth.
trem_level = f.summing("tremolo level")
f.set(trem_level, "value", 1)
law(ct_depth, "0 - x / 2", trem_level, "value")
trem_swing = depth_gain("tremolo swing", trem_sine, "audio", ct_depth, "x / 2")
f.mod(trem_swing, "audio", trem_level, "value", -1, 1)
trem = f.gain("tremolo", ring_out)
f.mod(trem_level, "out", trem, "amplitude", -1, 1, "multiplies")
f.opens(ct, 3, trem)
f.connect(trem, "audio", out, "audio")
volume = f.knob("master volume", MASTER, "volume", "From 0 to 10: the whole instrument's loudness, as it comes at 7. At {value}, {40 * log10(value / 7 + 0.000001)} dB.", 7)
law(volume, "(x / 0.7) ^ 2", out, "amplitude", "multiplies")
f.connect(out, "audio", "master", "audio")

f.write("flows/cs80.batch.txt")
