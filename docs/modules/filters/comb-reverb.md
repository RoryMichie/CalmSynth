# Comb reverb

## 1. What it is

Serum's Reverb, Combs, and Allpasses filter types as its code builds them (reference/serum-filter.md, section 4): Freeverb's eight combs side by side, each with a low pass in its loop, into its four allpasses, their lengths Freeverb's tunings shrunk to the frequency, so that it is a small room, or a metal box, ringing at pitches the frequency sets. It runs at twice the rate, as Serum's voices do. The Serum import makes Serum's Reverb, Combs, and Allpasses with it. Its short name is "creverb".

Code: engine/src/modules/delays.rs (`CombReverbFilter`) over dsp/src/comb_reverb.rs (`CombReverb`).

## 2. Ports and settings

Inputs, each one channel, what is connected adding:

* audio.
* frequency: hertz, rests at 200, held to 16 to 22,000: every length is its tuning times 64.6 over it, at 88.2 kHz.
* feedback: 0 to 0.999, rests at 0.7: the combs' feedback; with the allpasses alone, their gain.
* damping: 0 to 1, rests at 0.5: each loop's low pass moves by 1 less it of the way a step; at 1 nothing comes round.
* drive: dB, rests at 0, into the soft clip.
* dry, wet: plain multipliers, rest at 1 and 0.25.

Setting: form: combs and allpasses (Serum's Reverb), combs (Serum's Combs), allpasses (Serum's Allpasses). Output: audio. Voicing: follows its inputs.

## 3. How it works

Twice a sample, x the sound through Serum's soft clip:

```text
comb i (1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617):
  y = line[n - c_i];  low += (y - low)(1 - damping);  line[n] = feedback low + x;  sum += y
allpass j (556, 441, 341, 225), u first the sum:
  v = line[n - a_j];  out = v - 0.5 u;  line[n] = u + 0.5 out;  u = out
out = wet u + dry x;  the two steps averaged
c_i = round(tuning 64.6 / frequency 2 rate / 88,200), held to the line
```

With the allpasses alone, each read v is moved by a low as the combs' and less a tracker of its offset, moving 0.01 of the way a step, and the allpasses' gain is the feedback.

## 4. Tests

* dsp/src/comb_reverb.rs: a click first comes back after the shortest comb; the tail lasts longer with more feedback and less with damping; finite with every input at its most in each form.
* testing/tests/kinds.rs: the same bits in blocks of any size, and every part described; testing/tests/allocation.rs: nothing allocated while it plays.
* Against Serum on one saw voice, Reverb, Combs, and Allpasses: within 0.2 to 1.0 dB heard and 0.1 LU at cutoffs from 0.45 up; 1.0 to 2.8 dB and up to 1.9 LU at low cutoffs and high resonance.

## 5. Open

* Serum's lengths follow its cutoff a little more steeply than 64.6 over it: 0.9 percent shorter at 90 Hz and 1 percent longer at 2 kHz, rounded its own way.
* At low cutoffs and high resonance, 1 to 2.8 dB heard apart and our ring up to 1.9 LU louder: not understood.
