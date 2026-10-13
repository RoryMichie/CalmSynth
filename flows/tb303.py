"""Writes flows/tb303.batch.txt, the Roland TB-303 Bass Line (flows/README.md, section N).
python flows/build.py tb303 builds flows/tb303.calmflow."""

import math

from analog import Flow, q

# The laws, each written once and used in the knob's description too.
CUTOFF_LOW, CUTOFF_HIGH = 300, 2500        # the cutoff knob's travel at env mod 0
CUTOFF_OCTAVES = math.log2(CUTOFF_HIGH / CUTOFF_LOW)
PEAK_RATIO = 0.675                         # where the diode ladder's resonance peaks, of its cutoff (measured)
ENV_SWEEP = 4.5                            # octaves the envelope reaches at its top, env mod 10
ENV_DIP = 1                                # octaves env mod 10 takes off the base
DECAY_SHORT, DECAY_LONG = 0.2, 2.0         # the filter envelope's decay, a fall of 60 dB
ACCENT_DB = 7                              # an accented note louder by so much, accent 10
ACCENT_SWEEP = 3                           # octaves a full capacitor adds at resonance 0
ACCENT_VELOCITY = 0.85                     # an accent from this velocity up, MIDI 108
RES_MOST = 0.95                            # the diode ladder's resonance at 10
CAP_TAU, CAP_TAU_ADDED = 0.005, 0.1         # the capacitor's time constant in seconds at resonance 0, and what 10 adds,
                                           # as a pot in series with its resistor adds in a straight line
SWEEP_DEEPER = 2                           # the accent sweep's depth at resonance 10, over at 0, less one
MAKEUP = 7                                 # the VCA's gain, in dB, for a level near the other flows'
AMP_DECAY = 3                              # the amplifier's fixed decay, a fall of 60 dB

f = Flow("TB-303", "tb",
         "A Roland TB-303 Bass Line: one oscillator, saw or square, into the four-pole diode ladder, its cutoff swept by a decaying envelope, and accents that make a note louder, snap its envelope short, and push the cutoff up through a capacitor that charges higher the more accents follow one another. The knobs are the 303's, in its order: tuning, waveform, cutoff frequency, resonance, env mod, decay, accent. "
         f"It played one note at a time and slid between notes played overlapping: set the patch mono, with glide, glide by time 0.06, and glide always off, so a note slides only from a key still held and a note after a gap starts at its own pitch. A note of velocity {ACCENT_VELOCITY} or more, MIDI 108 and up, is accented.")

# ---- The oscillator: a saw, or the square the 303 makes from it ----
osc = f.wave_osc("vco", ["2 * x - 1",
                        # The transistor shaper's square: high while the saw is low, its top
                        # sloping down as the saw rises, its bottom flat; the slope makes the
                        # even harmonics, about 25 dB below the first.
                        "if(x < 0.5, 1 - 0.8 * x, -0.8)"])

TUNING = "Tuning"
tuning = f.knob("tuning", TUNING, "Tuning", "From -12 to 12 semitones, turned smoothly: at {value}, the notes {value} semitones from where they are written.", 0, low=-12, high=12, unit="semitones")
f.mod(tuning, "value", osc, "pitch", -12, 12)

WAVE = "Waveform"
wave = f.switch("waveform", WAVE, "Waveform", "Saw, bright and buzzing, every harmonic; or square, hollower, made from the saw by a transistor, its top sloped so it keeps a little of the even harmonics.", "saw, square", 1)
f.mod(wave, "choice", osc, "frame", 0, 1)

# ---- Accent: a velocity of 0.85 or more ----
accent_flag = f.module("function", "accented")
f.setting(accent_flag, "formula", f"if(x >= {ACCENT_VELOCITY}, 1, 0)")
# Straight, not by a modulation: a modulation from the note, outside the flow, is not saved with it.
f.connect("note", "velocity", accent_flag, "x")
ACCENT = "Accent"
accent = f.knob("accent", ACCENT, "Accent", f"From 0 to 10: what an accented note, velocity {ACCENT_VELOCITY} or more, adds: it is louder, at {{value}} by {{{ACCENT_DB / 10} * value}} dB, its filter envelope falls in the shortest decay, and the cutoff is pushed up through a capacitor, at {{value}} about {{0.2 * value}} octaves for one accent, higher the more accents follow one another as the resonance slows the capacitor: at resonance 10, four in a row climb half as far again as one.", 5)
# The accent's amount for this note: 0 unaccented, the knob from 0 to 1 accented.
amount = f.gain("accent amount", accent_flag, "out")
f.set(amount, "amplitude", 0)
f.law(accent, "x", amount, "amplitude", "adds")

# ---- The filter envelope (the MEG): an exponential decay from each note ----
DECAY = "Decay"
meg = f.module("envelope", "meg", "per-voice")
f.say("setting", q(meg), "mode", q("one-shot"))
f.say("setting", q(meg), q("decay shape"), "exponential")
f.say("setting", q(meg), q("release shape"), "exponential")
for port, value in (("attack", 0.003), ("decay", DECAY_SHORT), ("sustain", 0), ("release", 0.05)):
    f.set(meg, port, value)
decay = f.knob("decay", DECAY, "Decay", f"From 0 to 10: how long the filter envelope takes to fall, from {DECAY_SHORT} to {DECAY_LONG} seconds as a fall of 60 dB. At {{value}}, {{{DECAY_SHORT} * {DECAY_LONG / DECAY_SHORT} ^ (value / 10)}} seconds. An accented note always falls in {DECAY_SHORT}.", 5)
# The decay above the shortest, opened only for a note not accented.
longer = f.summing("decay longer")
f.law(decay, f"{DECAY_SHORT} * {DECAY_LONG / DECAY_SHORT} ^ x - {DECAY_SHORT}", longer, "value")
unaccented = f.gain("decay unaccented", longer, "out")
f.mod(accent_flag, "out", unaccented, "amplitude", 0, -1, "adds")
f.mod(unaccented, "audio", meg, "decay", -1, 1)

# ---- The filter: the diode ladder, its cutoff summed in octaves from 300 Hz ----
vcf = f.module("diode ladder 24 dB", "vcf")
f.connect(osc, "audio", vcf, "audio")
# The knob says where the resonance peaks, which the ladder puts at 0.675 of its cutoff.
octaves = f.octaves("cutoff octaves", vcf, "cutoff", round(CUTOFF_LOW / PEAK_RATIO, 1))
CUTOFF = "Cutoff frequency"
cutoff = f.knob("cutoff", CUTOFF, "Cutoff frequency", f"From 0 to 10, where the resonance peaks, {CUTOFF_LOW} Hz to {CUTOFF_HIGH} Hz in equal ratios with env mod at 0; env mod lowers it a little. At {{value}}, {{{CUTOFF_LOW} * {CUTOFF_HIGH / CUTOFF_LOW} ^ (value / 10) * 2 ^ (0 - {ENV_DIP / 10} * env_mod)}} Hz before the envelope opens it.", 5)
f.mod(cutoff, "value", octaves, "x", 0, CUTOFF_OCTAVES)
RES = "Resonance"
res = f.knob("resonance", RES, "Resonance", "From 0 to 10: a peak at the cutoff that rings as the envelope sweeps it, never quite whistling on its own; it also slows the accent's capacitor, so accents in a row climb further. At {value}, the ladder's feedback at " + f"{{{round(RES_MOST * 16 / 10, 3)} * value}}, of the ladder's most, 16.", 5)
f.set(vcf, "resonance", 0)
f.law(res, f"{RES_MOST} * x", vcf, "resonance")
ENV = "Env mod"
envmod = f.knob("env mod", ENV, "Env mod", f"From 0 to 10: how far the envelope sweeps the cutoff, up to {ENV_SWEEP} octaves at 10; turning it up lowers where the sweep starts, by {ENV_DIP} octave at 10, as the 303's two knobs meet. At {{value}}, {{{ENV_SWEEP / 10} * value}} octaves up from {{{ENV_DIP / 10} * value}} down.", 5)
f.mod(envmod, "value", octaves, "x", 0, -ENV_DIP)
depth = f.gain("env depth", meg, "level")
f.set(depth, "amplitude", 0)
f.law(envmod, "x", depth, "amplitude", "adds")
f.mod(depth, "audio", octaves, "x", -ENV_SWEEP, ENV_SWEEP)

# ---- The accent sweep: the envelope, accented, charging a capacitor shared by every note ----
sweep_in = f.gain("accent sweep in", meg, "level")
f.mod(amount, "audio", sweep_in, "amplitude", -1, 1)
cap = f.module("low pass 6 dB", "accent capacitor", "global")
f.connect(sweep_in, "audio", cap, "audio")
f.set(cap, "cutoff", 0)
f.law(res, f"1 / ({2 * math.pi} * ({CAP_TAU} + {CAP_TAU_ADDED} * x))", cap, "cutoff", name="capacitor law")
# The slower capacitor rises less for one accent; the resonance deepens the sweep to make up,
# so one accent climbs about as far at any resonance and accents in a row climb further.
sweep_depth = f.gain("accent sweep depth", cap)
f.set(sweep_depth, "amplitude", 0)
f.law(res, f"1 + {SWEEP_DEEPER} * x", sweep_depth, "amplitude", "adds", name="sweep depth law")
f.mod(sweep_depth, "audio", octaves, "x", -ACCENT_SWEEP, ACCENT_SWEEP)

# ---- The amplifier: a fixed decay the gate cuts, louder for an accent ----
amp = f.module("envelope", "amp env", "per-voice")
f.say("setting", q(amp), q("decay shape"), "exponential")
f.say("setting", q(amp), q("release shape"), "exponential")
for port, value in (("attack", 0.002), ("decay", AMP_DECAY), ("sustain", 0), ("release", 0.01)):
    f.set(amp, port, value)
vca = f.gain("vca", vcf)
f.mod(amp, "level", vca, "amplitude", 0, 1)
f.mod(amount, "audio", vca, "dB", -ACCENT_DB, ACCENT_DB)
f.set(vca, "dB", MAKEUP)
f.connect(vca, "audio", "voice sum", "audio")

f.write("flows/tb303.batch.txt")
