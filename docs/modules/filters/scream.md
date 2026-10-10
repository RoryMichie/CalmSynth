# Scream

## 1. What it is

An allpass fed back on itself and driven into a hard clip, Serum's Scream types as its code builds them (reference/serum-filter.md, section 4): half the sound and the scream's last output go through a second-order allpass that turns the phase over around a frequency, what comes back is driven hard into a clip, its offset taken away, quieted by a gate when no sound comes in, and shaped by the Chamberlin filter's stage. The Serum import makes Scream LP and BP with it. A new one has a low pass. Its short name is "scream".

Code: engine/src/modules/filter.rs (`ScreamFilter`) over dsp/src/chamberlin.rs (`Scream`).

## 2. Ports

Inputs, each one channel, what is connected adding:

* audio.
* cutoff: hertz, rests at 2000: the stage's.
* Q: the stage's, as the Chamberlin filter's, rests at 0.7. Serum's is the 12 dB types' at half its resonance.
* frequency: hertz, rests at 300: where the allpass turns the phase. Serum's Var, the effects filter's law over 2 pi.
* feedback: rests at 0.5, held to 0 to 2: how much comes back, and the drive into the clip is 10 times it. Serum's drive, 0.7 (1 - (1 - d)^3) + 0.3.
* dry, wet: plain multipliers, rest at 0 and 1.

Settings: response, low pass or band pass (LP or BP). Output: audio. Voicing: follows its inputs.

## 3. How it works

Twice a sample, as Serum runs it once a voice sample at twice the rate, the two averaged; x half the sound:

```text
u = clamp(clamp(feedback s) + x)                      held to 1 either way
y = b0 u + b1 u' + u'' - b1 y' - b0 y''               RBJ's allpass, Q 0.5: alpha = sin w
    b0 = (1 - alpha) / (1 + alpha),  b1 = -2 cos w / (1 + alpha),  w = 2 pi frequency / (2 rate)
h = clamp(10 feedback y) less a tracker of it at 4 Hz
level = 0.95 level + |0.05 x|;  gate = 0.13 above 0.001, sinking to 0.08 below
s = gate h
out = clamp(wet (the stage's low or band of s, two steps brought back to the rate)) + 2 dry x
```

## 4. Tests

* dsp/src/chamberlin.rs: each response, fed a sine, sounds and stays within 1.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Measured against Serum: on the init patch's saw at C3, within 0.0 to 0.3 dB heard with no drive and 1.6 to 3.6 with a drive of 0.7.

## 5. Open

* Driven hard, the loop runs near chaos and the hard clip makes small differences grow; where the 1.6 to 3.6 dB with drive comes from is not read.
