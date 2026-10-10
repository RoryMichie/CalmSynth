# Distorted comb

## 1. What it is

A comb fed back on itself and driven into a hard clip, Serum's Dist.Comb types as its code builds them (reference/serum-filter.md, section 4): the sound and the comb's last output go round two lines a period of the frequency long, what comes back is driven hard into a clip, its offset taken away, quieted by a gate when no sound comes in, and shaped by the Chamberlin filter's stage. The Serum import makes Dist.Comb 1 LP to 2 BP with it. A new one has nested lines and a low pass. Its short name is "dcomb".

Code: engine/src/modules/filter.rs (`DistortedCombFilter`) over dsp/src/chamberlin.rs (`DistortedComb`).

## 2. Ports

Inputs, each one channel, what is connected adding:

* audio.
* cutoff: hertz, rests at 2000: the stage's.
* Q: the stage's, as the Chamberlin filter's, rests at 0.7. Serum's is the 12 dB types' at 0.15 of its resonance.
* frequency: hertz, rests at 110: the comb's, its lines 2 rate / frequency + 1 samples at the doubled rate long. Serum's Var on its cutoff's scale.
* gain: rests at 0.5, held to -1 to 1: the lines' allpass gain. Serum's 0.99 r, or 1 less it for the 2s.
* feedback: rests at 0.25, held to 0 to 2: how much of the comb's output comes back, and the drive into the clip is 32 times it. Serum's 4/3 (0.3 d^2 + 0.0625), or 4/3 (0.75 d^2 + 0.25) for the 2s.
* damping: rests at 0.5, held to 0 to 1: filtered lines' one-pole coefficient. Serum's cutoff knob as it is. Hidden with nested lines, which do not use it.
* dry, wet: plain multipliers, rest at 0 and 1.

Settings: lines, nested (Serum's Dist.Comb 1) or filtered (Dist.Comb 2); response, low pass or band pass (LP or BP). Output: audio. Voicing: follows its inputs.

## 3. How it works

Twice a sample, as Serum runs it once a voice sample at twice the rate, the two averaged; x the sound as it came:

```text
u = clamp(clamp(feedback s) + x)                       held to 1 either way
nested:   a = A[n - D];  t = g a + u;  v = B[n - D] - g t;  B[n] = g v + t;  z = v - g u;  A[n] = z
filtered: two lines in a row, each: read = L[n - D]; low += (read - low) damping;
          offset += (low - offset) 0.01; out = low - offset - g in; L[n] = g out + in
h = clamp(32 feedback z) less a tracker of it at 4 Hz
level = |level + x| / 2;  gate = 0.125 above -96 dB, sinking to 0.005 below
s = gate h
out = clamp(wet (the stage's low or band of s, two steps brought back to the rate)) + dry x
```

## 4. Tests

* dsp/src/chamberlin.rs: each form, fed a sine, sounds and stays within 1.
* testing/tests/kinds.rs: the same bits in any blocks, every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Measured against Serum: on the init patch's saw at C3, within 1.3 to 10 dB heard; the high resonances furthest.

## 5. Open

* At high resonance the loop runs near chaos and the hard clip makes small differences grow, so a match of the sound's character is all that holds there; at what point it parts from Serum's is not read.
